#!/usr/bin/env python3
"""Write the starting corpus of the `dav1d` and `dav1d-mt` fuzz targets.

Usage: fuzz/seed_corpus.py OUT [--test-data DIR] [--max-len BYTES]

Builds plain IVF seeds matching upstream `dav1d_fuzzer.c`:

  - Offline seeds (always included): extracts AV1 OBU payloads from checked-in
    BSD-2-Clause libavif test files (`codecs/libavif-rs/upstream/libavif/tests/data`)
    and the engine's orientation fixture (`tests/fixtures/orientation/avif-1.avif`)
    and wraps them in standard IVF framing, covering 8-, 10- and 12-bit stills
    plus multi-frame animated AV1 sequences.
  - With `--test-data DIR` (`codecs/libavif-rs/build/deps/dav1d-test-data`,
    fetched by `python3 tools/import_dav1d.py --fetch`): copies every `.ivf`
    stream and every archived `oss-fuzz/` testcase (within `--max-len`) from
    VideoLAN's pinned `dav1d-test-data` repository, verified against
    `provenance/dav1d-test-inputs.json`. Raw `.obu` files (including the
    `argon/` samples) are excluded because the target consumes IVF framing and
    Argon files carry no redistribution license.

Prints the SHA-256 of every written seed. Fails if no seed is produced.
"""
from __future__ import annotations

import argparse
import json
import struct
import sys
from hashlib import sha256
from pathlib import Path

DAV1D_CRATE = Path(__file__).resolve().parents[1]
LIBAVIF = DAV1D_CRATE.parents[1]
ROOT = LIBAVIF.parents[1]
LIBAVIF_DATA = LIBAVIF / "upstream" / "libavif" / "tests" / "data"

STILL_AVIFS = [
    ("fixture-avif-1", ROOT / "tests" / "fixtures" / "orientation" / "avif-1.avif"),
    ("libavif-white-1x1", LIBAVIF_DATA / "white_1x1.avif"),
    ("libavif-colors-sdr-srgb", LIBAVIF_DATA / "colors_sdr_srgb.avif"),
    ("libavif-kodim03-420-8bpc", LIBAVIF_DATA / "io" / "kodim03_yuv420_8bpc.avif"),
    ("libavif-cosmos1650-444-10bpc", LIBAVIF_DATA / "io" / "cosmos1650_yuv444_10bpc_p3pq.avif"),
    ("libavif-weld-12b", LIBAVIF_DATA / "weld_sato_12B_8B_q0.avif"),
    ("libavif-abc-alpha", LIBAVIF_DATA / "abc_color_irot_alpha_irot.avif"),
    ("libavif-paris-icc", LIBAVIF_DATA / "paris_icc_exif_xmp.avif"),
    ("libavif-colors-hdr-rec2020", LIBAVIF_DATA / "colors_hdr_rec2020.avif"),
]

ANIMATED_AVIFS = [
    ("libavif-animated-8bpc", LIBAVIF_DATA / "colors-animated-8bpc.avif"),
    ("libavif-animated-12bpc", LIBAVIF_DATA / "colors-animated-12bpc-keyframes-0-2-3.avif"),
]


def iter_boxes(data: bytes, start: int, end: int):
    pos = start
    while pos + 8 <= end:
        size, btype = struct.unpack_from(">I4s", data, pos)
        hdr = 8
        if size == 1:
            if pos + 16 > end:
                break
            size = struct.unpack_from(">Q", data, pos + 8)[0]
            hdr = 16
        elif size == 0:
            size = end - pos
        if size < hdr or pos + size > end:
            break
        yield btype, pos + hdr, pos + size
        pos += size


def wrap_ivf(frames: list[bytes]) -> bytes:
    header = struct.pack("<4sHH4sHHIII4x", b"DKIF", 0, 32, b"AV01", 0, 0, 30, 1, len(frames))
    parts = [header]
    for pts, frame in enumerate(frames):
        parts.append(struct.pack("<IQ", len(frame), pts))
        parts.append(frame)
    return b"".join(parts)


def extract_primary_item(data: bytes) -> bytes | None:
    for btype, start, end in iter_boxes(data, 0, len(data)):
        if btype != b"meta" or start + 4 > end:
            continue
        pitm = None
        iloc = None
        idat = None
        for mtype, mstart, mend in iter_boxes(data, start + 4, end):
            if mtype == b"pitm" and mstart + 6 <= mend:
                ver = data[mstart]
                fmt = ">H" if ver == 0 else ">I"
                pitm = struct.unpack_from(fmt, data, mstart + 4)[0]
            elif mtype == b"iloc":
                iloc = (mstart, mend)
            elif mtype == b"idat":
                idat = (mstart, mend)
        if pitm is None or iloc is None:
            return None
        pos, limit = iloc
        if pos + 6 > limit:
            return None
        ver = data[pos]
        pos += 4
        b1, b2 = data[pos], data[pos + 1]
        off_sz, len_sz, base_sz = b1 >> 4, b1 & 0xF, b2 >> 4
        idx_sz = (b2 & 0xF) if ver in (1, 2) else 0
        pos += 2
        if ver < 2:
            count = struct.unpack_from(">H", data, pos)[0]
            pos += 2
        else:
            count = struct.unpack_from(">I", data, pos)[0]
            pos += 4

        def read_int(n: int) -> int:
            nonlocal pos
            value = int.from_bytes(data[pos : pos + n], "big") if n else 0
            pos += n
            return value

        for _ in range(count):
            item_id = read_int(2 if ver < 2 else 4)
            construction_method = (read_int(2) & 0xF) if ver in (1, 2) else 0
            dref = read_int(2)
            base_off = read_int(base_sz)
            ext_count = read_int(2)
            chunks = []
            for _ in range(ext_count):
                if ver in (1, 2) and idx_sz:
                    read_int(idx_sz)
                eoff = read_int(off_sz)
                elen = read_int(len_sz)
                if construction_method == 0:
                    chunks.append(data[base_off + eoff : base_off + eoff + elen])
                elif construction_method == 1 and idat is not None:
                    origin = idat[0] + base_off + eoff
                    chunks.append(data[origin : origin + elen])
            if item_id == pitm and dref == 0 and chunks:
                return b"".join(chunks)
    return None


def extract_animated_tracks(data: bytes) -> list[list[bytes]]:
    tracks: list[list[bytes]] = []
    for btype, start, end in iter_boxes(data, 0, len(data)):
        if btype != b"moov":
            continue
        for mtype, mstart, mend in iter_boxes(data, start, end):
            if mtype != b"trak":
                continue
            is_av01 = False
            stsz_sizes: list[int] = []
            stco_offsets: list[int] = []
            stsc_entries: list[tuple[int, int, int]] = []
            for ttype, tstart, tend in iter_boxes(data, mstart, mend):
                if ttype != b"mdia":
                    continue
                for mdtype, mdstart, mdend in iter_boxes(data, tstart, tend):
                    if mdtype != b"minf":
                        continue
                    for mftype, mfstart, mfend in iter_boxes(data, mdstart, mdend):
                        if mftype != b"stbl":
                            continue
                        for stype, sstart, send in iter_boxes(data, mfstart, mfend):
                            if stype == b"stsd":
                                is_av01 = b"av01" in data[sstart:send]
                            elif stype == b"stsz":
                                sample_sz, count = struct.unpack_from(">II", data, sstart + 4)
                                if sample_sz:
                                    stsz_sizes = [sample_sz] * count
                                else:
                                    stsz_sizes = list(
                                        struct.unpack_from(f">{count}I", data, sstart + 12)
                                    )
                            elif stype == b"stco":
                                count = struct.unpack_from(">I", data, sstart + 4)[0]
                                stco_offsets = list(
                                    struct.unpack_from(f">{count}I", data, sstart + 8)
                                )
                            elif stype == b"co64":
                                count = struct.unpack_from(">I", data, sstart + 4)[0]
                                stco_offsets = list(
                                    struct.unpack_from(f">{count}Q", data, sstart + 8)
                                )
                            elif stype == b"stsc":
                                count = struct.unpack_from(">I", data, sstart + 4)[0]
                                for i in range(count):
                                    stsc_entries.append(
                                        struct.unpack_from(">III", data, sstart + 8 + i * 12)
                                    )
            if not is_av01 or not stsz_sizes or not stco_offsets or not stsc_entries:
                continue
            samples: list[bytes] = []
            sample_idx = 0
            for chunk_idx, offset in enumerate(stco_offsets):
                chunk_num = chunk_idx + 1
                samples_per_chunk = stsc_entries[0][1]
                for first_chunk, spc, _ in stsc_entries:
                    if first_chunk <= chunk_num:
                        samples_per_chunk = spc
                pos = offset
                for _ in range(samples_per_chunk):
                    if sample_idx >= len(stsz_sizes):
                        break
                    sz = stsz_sizes[sample_idx]
                    samples.append(data[pos : pos + sz])
                    pos += sz
                    sample_idx += 1
            if samples:
                tracks.append(samples)
    return tracks


def main():
    parser = argparse.ArgumentParser(
        description=__doc__,
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )
    parser.add_argument("out", type=Path, help="corpus directory to fill")
    parser.add_argument(
        "--test-data",
        type=Path,
        help="path to pinned dav1d-test-data (e.g. build/deps/dav1d-test-data)",
    )
    parser.add_argument(
        "--max-len",
        type=int,
        default=524288,
        help="skip seeds larger than this byte limit (default: 524288)",
    )
    args = parser.parse_args()

    seeds: dict[str, bytes] = {}

    for name, path in STILL_AVIFS:
        if not path.is_file():
            sys.exit(f"missing checked-in AVIF fixture: {path}")
        obu = extract_primary_item(path.read_bytes())
        if not obu:
            sys.exit(f"failed to extract primary AV1 item from {path}")
        ivf = wrap_ivf([obu])
        if len(ivf) <= args.max_len:
            seeds[f"{name}.ivf"] = ivf

    for name, path in ANIMATED_AVIFS:
        if not path.is_file():
            sys.exit(f"missing checked-in animated AVIF fixture: {path}")
        tracks = extract_animated_tracks(path.read_bytes())
        if not tracks:
            sys.exit(f"failed to extract animated AV1 track from {path}")
        for idx, samples in enumerate(tracks):
            ivf = wrap_ivf(samples)
            if len(ivf) <= args.max_len:
                suffix = "" if idx == 0 else f"-track{idx}"
                seeds[f"{name}{suffix}.ivf"] = ivf

    if args.test_data is not None:
        test_data = args.test_data.resolve()
        if not test_data.is_dir():
            sys.exit(f"missing dav1d-test-data directory: {test_data}")
        provenance = json.loads(
            (LIBAVIF / "provenance" / "dav1d-test-inputs.json").read_text()
        )["dav1d-test-data"]["files"]
        added = 0
        for rel, expected_sha in sorted(provenance.items()):
            # Exclude raw .obu streams (including argon/) and build metadata.
            if not (rel.endswith(".ivf") or rel.startswith("oss-fuzz/")):
                continue
            if "/argon/" in rel or rel.endswith("meson.build"):
                continue
            src = test_data / rel
            if not src.is_file():
                sys.exit(f"missing pinned dav1d-test-data file: {src}")
            content = src.read_bytes()
            if sha256(content).hexdigest() != expected_sha:
                sys.exit(f"modified pinned dav1d-test-data file: {rel}")
            if len(content) > args.max_len:
                continue
            seed_name = "testdata-" + rel.replace("/", "-")
            seeds[seed_name] = content
            added += 1
        if added == 0:
            sys.exit(f"no usable IVF or oss-fuzz seeds found in {test_data}")

    if not seeds:
        sys.exit("no dav1d seeds produced")

    args.out.mkdir(parents=True, exist_ok=True)
    for name, content in sorted(seeds.items()):
        (args.out / name).write_bytes(content)
        print(f"{sha256(content).hexdigest()}  {name}")


if __name__ == "__main__":
    main()
