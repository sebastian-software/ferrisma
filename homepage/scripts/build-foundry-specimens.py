#!/usr/bin/env python3
"""Record the homepage's linear-light chart and CLI diagnostics.

Usage: python3 -I scripts/build-foundry-specimens.py /path/to/ferrisma

Install the published CLI first (homepage/README.md names the command). The
script needs only the Python standard library. It writes:

- public/specimens/stripes-detail.png   an unscaled detail of the source chart
- public/specimens/linear-light.png     the chart halved by the Ferrisma CLI
- public/specimens/gamma-encoded.png    the chart halved here by averaging the
                                        encoded sRGB values of each pixel pair
- app/diagnostics.json                  real CLI runs on files of this repository

The gamma-encoded picture is an illustration of the arithmetic, not the output
of another library.
"""

import json
import pathlib
import re
import struct
import subprocess
import sys
import tempfile
import zlib

HOMEPAGE = pathlib.Path(__file__).resolve().parent.parent
ROOT = HOMEPAGE.parent
OUT = HOMEPAGE / "public/specimens"
WIDTH, HEIGHT = 1440, 720
FIELDS = [
    ((0, 0, 0), (255, 255, 255)),
    ((255, 0, 0), (0, 255, 0)),
    ((0, 0, 255), (255, 255, 0)),
]


def to_linear(value):
    c = value / 255
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


def to_srgb(light):
    c = light * 12.92 if light <= 0.0031308 else 1.055 * light ** (1 / 2.4) - 0.055
    return round(c * 255)


def light_average(a, b):
    return tuple(to_srgb((to_linear(x) + to_linear(y)) / 2) for x, y in zip(a, b))


def write_png(path, width, height, pixel):
    raw = b"".join(
        b"\0" + b"".join(bytes(pixel(x, y)) for x in range(width)) for y in range(height)
    )

    def chunk(kind, data):
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))

    header = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    path.write_bytes(
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", header)
        + chunk(b"IDAT", zlib.compress(raw, 9))
        + chunk(b"IEND", b"")
    )


def read_png(path):
    """Decode an 8-bit RGB PNG without interlacing."""
    data = path.read_bytes()
    at, idat, header = 8, b"", None
    while at < len(data):
        size = struct.unpack(">I", data[at : at + 4])[0]
        kind, body = data[at + 4 : at + 8], data[at + 8 : at + 8 + size]
        if kind == b"IHDR":
            header = struct.unpack(">IIBBBBB", body)
        if kind == b"IDAT":
            idat += body
        at += size + 12
    width, height, depth, color, _, _, interlace = header
    assert (depth, color, interlace) == (8, 2, 0), header
    raw, stride = zlib.decompress(idat), width * 3
    rows, previous = [], bytearray(stride)
    for y in range(height):
        kind = raw[y * (stride + 1)]
        row = bytearray(raw[y * (stride + 1) + 1 : (y + 1) * (stride + 1)])
        for i in range(stride):
            a = row[i - 3] if i >= 3 else 0
            b = previous[i]
            c = previous[i - 3] if i >= 3 else 0
            if kind == 1:
                row[i] = (row[i] + a) & 255
            elif kind == 2:
                row[i] = (row[i] + b) & 255
            elif kind == 3:
                row[i] = (row[i] + (a + b) // 2) & 255
            elif kind == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                row[i] = (row[i] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        rows.append(row)
        previous = row
    return width, height, rows


def chart(x, y):
    """Three fields of one-pixel stripes, each with a flat patch of their average light."""
    field = min(x * 3 // WIDTH, 2)
    a, b = FIELDS[field]
    left = x - field * WIDTH // 3
    if 140 <= left < 340 and 240 <= y < 480:
        return light_average(a, b)
    return a if x % 2 == 0 else b


def encoded_average(x, y):
    a, b = chart(x * 2, y * 2), chart(x * 2 + 1, y * 2)
    return tuple((p + q + 1) // 2 for p, q in zip(a, b))


def main():
    cli = pathlib.Path(sys.argv[1]).resolve()
    version = subprocess.run([cli, "--version"], capture_output=True, text=True, check=True)
    release = version.stdout.splitlines()[0].split()[1]
    OUT.mkdir(parents=True, exist_ok=True)

    with tempfile.TemporaryDirectory() as folder:
        work = pathlib.Path(folder)

        def run(source, name, arguments):
            (work / name).write_bytes((ROOT / source).read_bytes())
            done = subprocess.run(
                [cli, name, *arguments], capture_output=True, text=True, cwd=work, check=False
            )
            text = done.stdout + done.stderr
            line = re.search(r"^report: (.*)$", text, re.M)
            failure = re.search(r"^failure: .*$", text, re.M)
            error = re.search(r"^error: .*$", text, re.M)
            entry = {
                "source": source,
                "command": " ".join(["ferrisma", name, *arguments]),
                "exit": done.returncode,
            }
            if failure and error:
                entry["error"], entry["failure"] = error[0], failure[0]
            else:
                # Timings change with every run, so the record leaves them out.
                fields = dict(item.split("=", 1) for item in line[1].split())
                entry["report"] = {k: v for k, v in fields.items() if not k.endswith("_us")}
            return entry

        write_png(work / "stripes.png", WIDTH, HEIGHT, chart)
        resize = ["stripes.png", "small.png", str(WIDTH // 2), str(HEIGHT // 2), "--assume-srgb"]
        subprocess.run([cli, *resize], cwd=work, check=True, capture_output=True)
        width, height, rows = read_png(work / "small.png")
        assert (width, height) == (WIDTH // 2, HEIGHT // 2)
        measured = []
        for field, (a, b) in enumerate(FIELDS):
            x = (field * WIDTH // 3 + 60) // 2
            linear = tuple(rows[60][x * 3 : x * 3 + 3])
            assert max(abs(p - q) for p, q in zip(linear, light_average(a, b))) <= 1, linear
            measured.append({"linear": linear, "encoded": encoded_average(x, 60)})
        write_png(
            OUT / "linear-light.png",
            width,
            height,
            lambda x, y: rows[y][x * 3 : x * 3 + 3],
        )
        write_png(OUT / "gamma-encoded.png", width, height, encoded_average)
        write_png(OUT / "stripes-detail.png", 32, 16, lambda x, y: chart(124 + x, 232 + y))

        photo = "homepage/public/recipe/alpine.jpg"
        dog = "codecs/libavif-rs/upstream/libavif/tests/data/dog_exif_extended_xmp_icc.jpg"
        hlg = "tests/fixtures/avif-color/cicp-hlg.avif"
        runs = {
            "untagged": run(photo, "upload.jpg", ["card.webp", "960", "540"]),
            "assumed": run(photo, "upload.jpg", ["card.webp", "960", "540", "--assume-srgb"]),
            "profile": run(dog, "phone.jpg", ["card.webp", "960", "960"]),
            "converted": run(
                dog, "phone.jpg", ["card.webp", "960", "960", "--use-rendered-icc"]
            ),
            "hdr": run(hlg, "hdr.avif", ["card.webp", "24", "16"]),
            "tonemapped": run(hlg, "hdr.avif", ["card.webp", "24", "16", "--hdr=tonemap"]),
            "cmyk": run("tests/fixtures/cmyk.jpg", "print.jpg", ["card.webp", "3", "2"]),
        }
    record = {
        "release": release,
        "chart": {"command": " ".join(["ferrisma", *resize]), "fields": measured},
        "runs": runs,
    }
    (HOMEPAGE / "app/diagnostics.json").write_text(json.dumps(record, indent=2) + "\n")


main()
