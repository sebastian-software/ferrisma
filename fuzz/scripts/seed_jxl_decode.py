#!/usr/bin/env python3
"""Create deterministic framed seed corpus for the root `jxl_decode` fuzz target.

Usage: python3 fuzz/scripts/seed_jxl_decode.py <out_dir>

Reads tracked JPEG XL fixtures from `tests/fixtures/` and
`codecs/libjxl-rs/tests/data/` and prepends the two-byte control prefix
expected by `fuzz/fuzz_targets/jxl_decode.rs`, cycling across diverse pixel
formats, streaming/one-shot modes, callback/buffer output, box decompression,
and SIMD/scalar dispatch.
"""
from __future__ import annotations

import argparse
from hashlib import sha256
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[2]
MAX_INPUT_BYTES = 512 * 1024

# (c0, c1) two-byte control prefixes matching `Options::from_prefix` in jxl_decode.rs:
#   c0: bits 0..2 dtype (0=f32,1=u8,2=u16,3=f16), bit 2 gray, bit 3 alpha,
#       bit 4 streaming, bit 5 callback, bit 6 keep_orientation, bit 7 coalescing
#   c1: bits 0..2 endian/align, bit 2 unpremul, bit 3 spotcolors,
#       bit 4 decompress_boxes, bit 5 jpeg_to_pixels, bit 6 scalar, bit 7 progressive
PREFIXES: tuple[bytes, ...] = (
    bytes([0x80, 0x00]),  # f32 RGB, one-shot, buffer, coalescing, SIMD
    bytes([0xB9, 0x1D]),  # u8 RGBA, streaming, callback, unpremul+spot+boxes, SIMD
    bytes([0xCE, 0x62]),  # u16 GrayA, one-shot, keep_orientation, coalescing, big-endian, jpeg_to_pixels, scalar
    bytes([0x9B, 0xFB]),  # f16 RGBA, streaming, buffer, align=16, unpremul+spot+boxes+jpeg_to_pixels+scalar+progressive
)


def collect_sources(root: Path = ROOT) -> list[tuple[str, Path]]:
    sources: dict[str, Path] = {}
    fixtures_dir = root / "tests" / "fixtures"
    if fixtures_dir.is_dir():
        for path in sorted(fixtures_dir.rglob("*.jxl")):
            name = "fixture-" + "-".join(path.relative_to(fixtures_dir).parts)
            sources[name] = path
    port_data_dir = root / "codecs" / "libjxl-rs" / "tests" / "data"
    if port_data_dir.is_dir():
        for path in sorted(port_data_dir.rglob("*.jxl")):
            name = "port-" + "-".join(path.relative_to(port_data_dir).parts)
            sources[name] = path
    return sorted(sources.items())


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out", type=Path, help="Output corpus directory")
    args = parser.parse_args(argv)

    sources = collect_sources()
    if not sources:
        sys.stderr.write("No JPEG XL fixtures found under tests/fixtures or codecs/libjxl-rs/tests/data\n")
        return 1

    args.out.mkdir(parents=True, exist_ok=True)
    written = 0
    for index, (name, path) in enumerate(sources):
        payload = path.read_bytes()
        if len(payload) > MAX_INPUT_BYTES:
            continue
        seed = PREFIXES[index % len(PREFIXES)] + payload
        dest = args.out / name
        dest.write_bytes(seed)
        written += 1
        print(f"{sha256(seed).hexdigest()}  {name}")

    if written == 0:
        sys.stderr.write("All discovered JPEG XL fixtures exceeded MAX_INPUT_BYTES\n")
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
