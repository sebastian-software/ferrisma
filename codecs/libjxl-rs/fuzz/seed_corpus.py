#!/usr/bin/env python3
"""Write the starting corpus of the `djxl` fuzz target.

Usage: fuzz/seed_corpus.py OUT

Copies every JPEG XL file of the port's tests (tests/data) and of the
Ferrisma engine's fixtures (tests/fixtures) into OUT, each followed by the
four flag bytes the target reads from the end of its input (`parse` in
src/lib.rs, upstream's tools/djxl_fuzzer.cc). The flags cycle through four
decoder setups, so that the starting corpus already covers float, 8-, 16-bit
and half-float output, one-shot and streamed input, the output buffer and
the callback, kept orientation, coalescing, boxes and both dispatch targets;
libFuzzer mutates them from there.

Prints the SHA-256 of every seed. Fails if no input is found.
"""
import argparse
import sys
from hashlib import sha256
from pathlib import Path

CODEC = Path(__file__).resolve().parents[1]
ROOT = CODEC.parents[1]


def flags(*fields):
    """Packs (value, bits) pairs in the order the target reads them."""
    word, shift = 0, 0
    for value, bits in fields:
        word |= value << shift
        shift += bits
    return word


# alpha, gray, streaming, JPEG to pixels, callback, keep orientation,
# coalescing (one bit each); data type (3: 0 float, 2 u8, 3 u16, 5 f16);
# endianness (2); alignment (5); boxes (1); scalar path (1); lazy runner (1).
SETUPS = [
    flags((0, 1), (0, 1), (0, 1), (0, 1), (0, 1), (0, 1), (1, 1), (0, 3), (0, 2), (0, 5), (0, 1), (0, 1), (0, 1)),
    flags((1, 1), (0, 1), (1, 1), (0, 1), (1, 1), (0, 1), (1, 1), (2, 3), (0, 2), (0, 5), (1, 1), (0, 1), (1, 1)),
    flags((1, 1), (1, 1), (0, 1), (1, 1), (0, 1), (1, 1), (1, 1), (3, 3), (2, 2), (16, 5), (0, 1), (1, 1), (0, 1)),
    flags((1, 1), (0, 1), (1, 1), (1, 1), (0, 1), (0, 1), (0, 1), (5, 3), (1, 2), (3, 5), (1, 1), (1, 1), (1, 1)),
]


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("out", type=Path, help="corpus directory to fill")
    args = parser.parse_args()

    sources = {}
    for path in sorted((CODEC / "tests" / "data").rglob("*.jxl")):
        sources["port-" + "-".join(path.relative_to(CODEC / "tests" / "data").parts)] = path
    for path in sorted((ROOT / "tests" / "fixtures").rglob("*.jxl")):
        sources["fixture-" + "-".join(path.relative_to(ROOT / "tests" / "fixtures").parts)] = path
    if not sources:
        sys.exit("no JPEG XL inputs found")

    args.out.mkdir(parents=True, exist_ok=True)
    for index, (name, path) in enumerate(sorted(sources.items())):
        seed = path.read_bytes() + SETUPS[index % len(SETUPS)].to_bytes(4, "little")
        (args.out / name).write_bytes(seed)
        print(f"{sha256(seed).hexdigest()}  {name}")


if __name__ == "__main__":
    main()
