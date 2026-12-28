"""Measure compact ICC candidates in memory. Never rewrite an input file."""

import argparse
import hashlib
import io
import itertools
import json
from pathlib import Path
import struct

from PIL import Image, ImageChops, ImageCms, __version__, features


ROOT = Path(__file__).resolve().parents[2]
FIXTURES = ROOT / "tests/fixtures/icc"
BASE = "sRGB2014.icc"
PINS = {
    BASE: "384b832de3412066743b52a75ee906b6fb9fb8d9e09e936fc2c43223815c6e0a",
    "sRGB-v4.icc": "c56e1685d888f5edb92fe07f2750f387f8fe8e91b32ff8fb0b56bfbbb9458353",
    "sRGB-v2-micro.icc": "0a8a33aea66a6f154a5642ebe168ef287e73265d9f7b51c42a45e6eedbacda7a",
}


def profile(name):
    directory = ROOT / "assets/icc" if name == BASE else FIXTURES
    data = (directory / name).read_bytes()
    if hashlib.sha256(data).hexdigest() != PINS[name]:
        raise ValueError(f"Unexpected ICC fingerprint for {name}")
    return data


def chunks(data):
    """Return exact top-level chunks including any RIFF padding."""
    if len(data) < 12 or data[:4] != b"RIFF" or data[8:12] != b"WEBP":
        raise ValueError("Expected a WebP container")
    if struct.unpack_from("<I", data, 4)[0] != len(data) - 8:
        raise ValueError("RIFF size mismatch")
    pos = 12
    while pos < len(data):
        if len(data) - pos < 8:
            raise ValueError("Truncated chunk header")
        size = struct.unpack_from("<I", data, pos + 4)[0]
        end = pos + 8 + size + size % 2
        if end > len(data):
            raise ValueError("Truncated chunk")
        yield data[pos:end]
        pos = end


def replace_profile(data, replacement):
    parts = list(chunks(data))
    codes = [part[:4] for part in parts]
    if (
        codes[:2] != [b"VP8X", b"ICCP"]
        or codes.count(b"ICCP") != 1
        or struct.unpack_from("<I", parts[0], 4)[0] != 10
        or parts[0][8] & 0x02
        or not parts[0][8] & 0x20
        or b"ANIM" in codes
        or b"ANMF" in codes
    ):
        raise ValueError("Expected a still WebP with a single signaled ICCP")
    size = struct.unpack_from("<I", parts[1], 4)[0]
    if parts[1][8:8 + size] != profile(BASE):
        raise ValueError("Input must carry Ferrisma's sRGB2014 profile")
    parts[1] = (b"ICCP" + struct.pack("<I", len(replacement))
                + replacement + bytes(len(replacement) % 2))
    body = b"WEBP" + b"".join(parts)
    return b"RIFF" + struct.pack("<I", len(body)) + body


def samples():
    # Cover all neutral values, all 8-bit codes on each axis, and mixtures.
    ramp = [(i, i, i) for i in range(256)]
    axes = [(i, 0, 0) for i in range(256)] + [(0, i, 0) for i in range(256)]
    axes.extend((0, 0, i) for i in range(256))
    grid = list(itertools.product(range(0, 256, 17), repeat=3))
    pixels = ramp + axes + grid
    im = Image.new("RGB", (64, 80))
    im.putdata(pixels)
    return im


def render(rgb, icc, destination):
    source = ImageCms.getOpenProfile(io.BytesIO(icc))
    return ImageCms.profileToProfile(
        rgb, source, destination, outputMode="RGB",
        renderingIntent=ImageCms.Intent.RELATIVE_COLORIMETRIC,
        flags=ImageCms.Flags.NOOPTIMIZE,
    )


def compare(reference, candidate):
    diff = ImageChops.difference(reference, candidate)
    r, g, b = diff.split()
    histogram = ImageChops.lighter(ImageChops.lighter(r, g), b).histogram()
    return {
        "pixels": sum(histogram),
        "changed": sum(histogram[1:]),
        "over_one": sum(histogram[2:]),
        "max_channel_delta": max(i for i, count in enumerate(histogram) if count),
    }


def decoded(data, expected):
    with Image.open(io.BytesIO(data), formats=["WEBP"]) as im:
        if im.info.get("icc_profile") != expected:
            raise ValueError("Decoder did not recover the expected profile")
        return im.convert("RGBA")


def evaluate(data):
    original = profile(BASE)
    rgba = decoded(data, original)
    destinations = {
        "srgb": ImageCms.createProfile("sRGB"),
        "display_p3": ImageCms.getOpenProfile(str(FIXTURES / "DisplayP3-v4.icc")),
    }
    rgb = rgba.convert("RGB")
    reference = {key: render(rgb, original, dst) for key, dst in destinations.items()}
    rows = {}
    for name in PINS:
        if name == BASE:
            continue
        icc = profile(name)
        variant = replace_profile(data, icc)
        other = decoded(variant, icc)
        if other.size != rgba.size or other.tobytes() != rgba.tobytes():
            raise ValueError("Decoded samples or alpha changed")
        del other
        rows[name] = {
            "bytes": len(variant),
            "saved": len(data) - len(variant),
            "destinations": {
                key: compare(reference[key], render(rgb, icc, dst))
                for key, dst in destinations.items()
            },
        }
    return {"size": rgba.size, "original_bytes": len(data), "candidates": rows}


def fixture():
    image = samples()
    image.putalpha(Image.linear_gradient("L").resize(image.size))
    output = io.BytesIO()
    image.save(output, "WEBP", lossless=True, exact=True, icc_profile=profile(BASE))
    return output.getvalue()


def control():
    # A deliberately incorrect source tag must produce a visible difference
    # on this grid. Otherwise an identity path could look like perfect parity.
    image = samples()
    p3 = (FIXTURES / "DisplayP3-v4.icc").read_bytes()
    target = ImageCms.createProfile("sRGB")
    delta = compare(render(image, profile(BASE), target), render(image, p3, target))
    if not delta["over_one"]:
        raise ValueError("Display P3 control was indistinguishable from sRGB")
    return delta


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("webp", type=Path, nargs="*", help="Local Ferrisma still WebPs")
    args = parser.parse_args()
    print(json.dumps({"pillow": __version__, "lcms": ImageCms.core.littlecms_version,
                      "webp": features.version("webp")}))
    print(json.dumps({"case": "control-display-p3", **control()}))
    print(json.dumps({"case": "grid-alpha", **evaluate(fixture())}))
    for path in args.webp:
        print(json.dumps({"case": path.name, **evaluate(path.read_bytes())}))


if __name__ == "__main__":
    main()
