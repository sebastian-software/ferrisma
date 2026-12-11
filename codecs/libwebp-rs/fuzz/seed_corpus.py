#!/usr/bin/env python3
"""Write starting corpora for the libwebp-rs cargo-fuzz smoke targets.

Usage: fuzz/seed_corpus.py --target TARGET OUT [--max-len BYTES]

Collects WebP inputs from the pinned upstream test-data submodule
(`upstream/libwebp-test-data/*.webp`, when initialized) and the Ferrisma
engine's checked-in fixtures (`tests/fixtures/**/*.webp`), skipping inputs that
exceed `--max-len` (including any target prefix).

Targets whose `fuzz_target!` takes an `arbitrary` tuple prefix each seed so
`Arbitrary::arbitrary_take_rest` feeds the intact WebP bytes into the trailing
`&[u8]` slice rather than consuming the RIFF header as option fields:
  - `dec_fuzzer`: raw WebP bytes (`&[u8]`)
  - `advanced_api_fuzzer`: 10-byte option prefix (`(u8, [bool; 7], u8, bool)`)
    cycling across one-shot, incremental, cropping, scaling, dithering,
    filtering, threading, and colorspace combinations, followed by WebP bytes
  - `mux_demux_api_fuzzer`: 1-byte `use_mux_api: bool` prefix; emits both
    Demux (`0x00`) and Mux (`0x01`) seeds for each WebP input

Prints the SHA-256 digest of every written seed. Fails if no input is found.
"""

import argparse
from hashlib import sha256
from pathlib import Path
import sys

CODEC = Path(__file__).resolve().parents[1]
ROOT = CODEC.parents[1]

# 10-byte prefixes for `advanced_api_fuzzer`:
#   (factor_u8, [flip, bypass_filtering, no_fancy_upsampling, use_threads,
#    use_cropping, use_scaling, use_dithering], colorspace, incremental)
ADVANCED_API_PREFIXES = [
    # One-shot RGBA, default options
    bytes([128, 0, 0, 0, 0, 0, 0, 0, 1, 0]),
    # Incremental BGRA with threading
    bytes([64, 0, 0, 0, 1, 0, 0, 0, 3, 1]),
    # One-shot YUV with cropping, scaling, dithering, and flip
    bytes([160, 1, 0, 0, 0, 1, 1, 1, 11, 0]),
    # Incremental rgbA with bypass_filtering and no_fancy_upsampling
    bytes([96, 0, 1, 1, 1, 0, 0, 0, 7, 1]),
]

TARGETS = ("dec_fuzzer", "advanced_api_fuzzer", "mux_demux_api_fuzzer")


def collect_sources():
    sources = {}
    test_data = CODEC / "upstream" / "libwebp-test-data"
    if test_data.is_dir():
        for path in sorted(test_data.glob("*.webp")):
            sources["upstream-" + path.name] = path
    fixtures = ROOT / "tests" / "fixtures"
    if fixtures.is_dir():
        for path in sorted(fixtures.rglob("*.webp")):
            rel = "-".join(path.relative_to(fixtures).parts)
            sources["fixture-" + rel] = path
    return sources


def build_seeds(target, sources, max_len):
    seeds = []
    for index, (name, path) in enumerate(sorted(sources.items())):
        data = path.read_bytes()
        if target == "dec_fuzzer":
            if len(data) <= max_len:
                seeds.append((name, data))
        elif target == "advanced_api_fuzzer":
            prefix = ADVANCED_API_PREFIXES[index % len(ADVANCED_API_PREFIXES)]
            if len(prefix) + len(data) <= max_len:
                seeds.append((name, prefix + data))
        elif target == "mux_demux_api_fuzzer":
            if 1 + len(data) <= max_len:
                seeds.append((f"demux-{name}", b"\x00" + data))
                seeds.append((f"mux-{name}", b"\x01" + data))
        else:
            raise ValueError(f"unsupported target: {target}")
    return seeds


def main():
    parser = argparse.ArgumentParser(
        description=__doc__,
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )
    parser.add_argument(
        "--target",
        choices=TARGETS,
        required=True,
        help="fuzz target whose input framing to emit",
    )
    parser.add_argument(
        "--max-len",
        type=int,
        default=65536,
        help="maximum seed length in bytes, including any target prefix (default: 65536)",
    )
    parser.add_argument("out", type=Path, help="corpus directory to fill")
    args = parser.parse_args()

    sources = collect_sources()
    seeds = build_seeds(args.target, sources, args.max_len)
    if not seeds:
        sys.exit(f"no WebP inputs found within --max-len={args.max_len}")

    args.out.mkdir(parents=True, exist_ok=True)
    for name, payload in seeds:
        (args.out / name).write_bytes(payload)
        print(f"{sha256(payload).hexdigest()}  {name}")


if __name__ == "__main__":
    main()
