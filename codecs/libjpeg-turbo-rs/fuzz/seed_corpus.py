#!/usr/bin/env python3
"""Write the starting corpus of the `decode` fuzz target (ADR 0009).

Usage: fuzz/seed_corpus.py OUT [--oracle DIR]

Copies the JPEG inputs of the port's existing tests into OUT, unchanged:

  - every JPEG file in upstream/libjpeg-turbo/testimages, the 12-bit
    monkey12.jpg included as an error path;
  - with --oracle, the in-scope djpeg inputs of tools/bittests.json that
    upstream's CTest suite writes into the oracle's build tree
    (build/oracle/<variant>/libjpeg-turbo): progressive, arithmetic, 4:4:0,
    3x2 sampling, grayscale, optimized Huffman and ICC files; run
    `tools/build_oracle.py --variant release` and
    `tools/bittests.py --run --variant release` first;
  - the JPEG fixtures of the Ferrisma engine in tests/fixtures (CMYK, EXIF
    orientation);
  - four synthetic 640x512 (>= 262,144 pixels) YUV420 JPEGs covering the three
    multi-threaded paths in `src/parallel.rs` (row-aligned DRI, odd-interval
    DRI, non-DRI pipelined, and progressive; issue #499).

The T.83 compliance data is not used: ITU grants no license to redistribute
it, and campaign artifacts upload the corpus (ADR 0002).

Prints the SHA-256 of every seed. Fails if an expected input is missing.
"""
import argparse
import json
import shutil
import struct
import sys
from hashlib import sha256
from pathlib import Path

CODEC = Path(__file__).resolve().parents[1]
ROOT = CODEC.parents[1]
TESTIMAGES = CODEC / "upstream" / "libjpeg-turbo" / "testimages"


def _minimal_tables() -> bytearray:
    buf = bytearray()
    # DQT table 0: all 16s.
    buf += b"\xff\xdb\x00\x43\x00" + bytes([16] * 64)
    # DHT DC table 0: 1-bit code `0` -> symbol 0 (DC diff = 0).
    buf += b"\xff\xc4\x00\x14\x00\x01" + bytes(15) + b"\x00"
    # DHT AC table 0: 1-bit code `0` -> symbol 0x00 (EOB).
    buf += b"\xff\xc4\x00\x14\x10\x01" + bytes(15) + b"\x00"
    return buf


def _build_baseline_640x512(restart_interval: int) -> bytes:
    """Compact valid 640x512 YUV420 baseline JPEG (40x32 = 1,280 MCUs)."""
    width, height = 640, 512
    total_mcus = (width // 16) * (height // 16)
    buf = bytearray(b"\xff\xd8")
    buf += _minimal_tables()
    # SOF0: 8-bit, YUV420 (2x2 luma, 1x1 chroma).
    buf += struct.pack(">HHBHHB", 0xFFC0, 17, 8, height, width, 3)
    buf += bytes([1, 0x22, 0, 2, 0x11, 0, 3, 0x11, 0])
    if restart_interval > 0:
        buf += struct.pack(">HHH", 0xFFDD, 4, restart_interval)
    # SOS: 3 components, tables 0/0.
    buf += bytes([0xFF, 0xDA, 0x00, 12, 3, 1, 0, 2, 0, 3, 0, 0, 63, 0])

    bit_buf = 0
    bit_count = 0
    rst = 0

    def push_zero_bits(count: int) -> None:
        nonlocal bit_buf, bit_count
        bit_buf <<= count
        bit_count += count
        while bit_count >= 8:
            bit_count -= 8
            byte = (bit_buf >> bit_count) & 0xFF
            buf.append(byte)
            if byte == 0xFF:
                buf.append(0x00)
        bit_buf &= (1 << bit_count) - 1

    def flush_ones() -> None:
        nonlocal bit_buf, bit_count
        if bit_count > 0:
            pad = 8 - bit_count
            byte = ((bit_buf << pad) | ((1 << pad) - 1)) & 0xFF
            buf.append(byte)
            if byte == 0xFF:
                buf.append(0x00)
            bit_buf = 0
            bit_count = 0

    for mcu in range(total_mcus):
        # 6 blocks/MCU * (DC=0 `0` + AC EOB `0`) = 12 zero bits.
        push_zero_bits(12)
        if restart_interval > 0 and mcu + 1 < total_mcus and (mcu + 1) % restart_interval == 0:
            flush_ones()
            buf.append(0xFF)
            buf.append(0xD0 + (rst & 7))
            rst = (rst + 1) & 7

    flush_ones()
    buf += b"\xff\xd9"
    return bytes(buf)


def _build_progressive_640x512() -> bytes:
    """Compact valid 640x512 YUV420 progressive JPEG (SOF2, DC + AC scans)."""
    width, height = 640, 512
    mcu_cols, mcu_rows = width // 16, height // 16
    total_mcus = mcu_cols * mcu_rows
    buf = bytearray(b"\xff\xd8")
    buf += _minimal_tables()
    # SOF2: progressive, 8-bit, YUV420.
    buf += struct.pack(">HHBHHB", 0xFFC2, 17, 8, height, width, 3)
    buf += bytes([1, 0x22, 0, 2, 0x11, 0, 3, 0x11, 0])

    # Scan 1: interleaved DC scan (Ss=0, Se=0, Ah=0, Al=0).
    # 6 blocks/MCU * 1 zero bit (`0` = DC diff 0) = 6 zero bits/MCU.
    buf += bytes([0xFF, 0xDA, 0x00, 12, 3, 1, 0, 2, 0, 3, 0, 0, 0, 0])
    dc_bits = total_mcus * 6
    buf += bytes(dc_bits // 8)
    if dc_bits % 8:
        buf.append((1 << (8 - (dc_bits % 8))) - 1)

    # Scans 2..4: non-interleaved AC scans (Ss=1, Se=63, Ah=0, Al=0), one per component.
    # Each block is EOB (`0`), 1 zero bit per block.
    comp_blocks = [
        (1, (width // 8) * (height // 8)),
        (2, mcu_cols * mcu_rows),
        (3, mcu_cols * mcu_rows),
    ]
    for cid, blocks in comp_blocks:
        buf += bytes([0xFF, 0xDA, 0x00, 8, 1, cid, 0, 1, 63, 0])
        buf += bytes(blocks // 8)
        if blocks % 8:
            buf.append((1 << (8 - (blocks % 8))) - 1)

    buf += b"\xff\xd9"
    return bytes(buf)


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("out", type=Path, help="corpus directory to fill")
    parser.add_argument("--oracle", type=Path,
                        help="oracle variant directory whose CTest suite has run")
    args = parser.parse_args()

    seeds = {}
    images = sorted(TESTIMAGES.glob("*.jpg"))
    if not images:
        sys.exit(f"no test images in {TESTIMAGES}; initialize the upstream submodule")
    for path in images:
        seeds[f"testimages-{path.name}"] = path

    if args.oracle:
        build = args.oracle.resolve() / "libjpeg-turbo"
        manifest = json.loads((CODEC / "tools" / "bittests.json").read_text())
        inputs = sorted({case["input"] for case in manifest["cases"]
                         if case["scope"] == "in" and not case["input"].startswith("testimages/")})
        for name in inputs:
            path = build / name
            if not path.is_file():
                sys.exit(f"{path} is missing; run tools/bittests.py --run for this oracle")
            seeds[f"bittest-{name}"] = path

    fixtures = sorted((ROOT / "tests" / "fixtures").rglob("*.jpg"))
    for path in fixtures:
        relative = path.relative_to(ROOT / "tests" / "fixtures")
        seeds["fixture-" + "-".join(relative.parts)] = path

    synthetic = {
        "synth-baseline-dri-row-640x512.jpg": _build_baseline_640x512(40),
        "synth-baseline-dri-odd-640x512.jpg": _build_baseline_640x512(17),
        "synth-baseline-nodri-640x512.jpg": _build_baseline_640x512(0),
        "synth-progressive-640x512.jpg": _build_progressive_640x512(),
    }

    args.out.mkdir(parents=True, exist_ok=True)
    for name, path in sorted(seeds.items()):
        shutil.copyfile(path, args.out / name)
        print(f"{sha256(path.read_bytes()).hexdigest()}  {name}")
    for name, data in sorted(synthetic.items()):
        (args.out / name).write_bytes(data)
        print(f"{sha256(data).hexdigest()}  {name}")


if __name__ == "__main__":
    main()
