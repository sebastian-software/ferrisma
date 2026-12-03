#!/usr/bin/env python3
"""Record or replay the pinned original one-shot BrotliDecoderDecompress.

Both pristine archive graphs (ordinary and ASan/UBSan) are built from upstream
CMake with their default flags. The actual public encoder produces every
stream; the actual public one-shot entry produces every response. Without
--write the script fails unless both graphs reproduce the checked-in requests
and responses in tools/captures/brotli_one_shot.tsv byte for byte; --write
replaces that capture and its provenance record instead. The Rust probe is
then compiled with stable (debug and release) and the declared minimum
toolchain and must give the same responses, and the capture test runs.
"""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess

from brotli_decoder_binding import verify
from brotli_state_reference import ROOT, PIN
from brotli_stream_reference import sha, execute_observer, write_requests
from brotli_stream_corpus import encoder_requests, extra_encoder_requests
from rust_version import MSRV

CAPTURE = ROOT / "tools/captures/brotli_one_shot.tsv"
RECORD = ROOT / "tools/captures/brotli_one_shot.json"
SIZE_MAX = 18446744073709551615
PAYLOADS = [b"", b"a", b"hello world\n", bytes(range(256)),
    b"time down life left back code data show only site city open just like free work text year over body love form book play live line\n" * 200,
    bytes((i * 97 + i // 13) & 255 for i in range(8192)), b"x" * 65536]


def selected_streams():
    """(index into encoder_requests(), decoded size) of the streams used."""
    chosen = []
    for qi, q in enumerate([0, 1, 4, 9, 11]):
        for wi, w in enumerate([10, 16, 22]):
            for p, payload in enumerate(PAYLOADS):
                index = ((qi * 3 + wi) * 3 + 0) * 7 + p
                if q in [0, 4, 11] and w in [10, 22] and p != 5:
                    chosen.append((index, len(payload)))
    # The incompressible payload makes long requests; two streams suffice.
    for q in [0, 11]:
        chosen.append(((([0, 1, 4, 9, 11].index(q) * 3 + 2) * 3) * 7 + 5, len(PAYLOADS[5])))
    return chosen


def one_shot_requests(streams, extras):
    """Grouped one-shot requests over actual encoder output."""
    rows = []
    def add(group, kind, capacity, data):
        rows.append((group, f"oneshot {kind} {capacity} {data.hex() or '-'}"))
    for data, size in streams:
        big = size == len(PAYLOADS[5])
        add("exact", 0, size, data)
        if not big:
            for extra in [1, 100]:
                add("larger", 0, size + extra, data)
        for capacity in sorted({0, 1, size // 2, size - 1} if not big else {size - 1}):
            if 0 <= capacity < size:
                add("small", 0, capacity, data)
        if not big:
            for n in sorted({1, len(data) // 2, len(data) - 1}):
                if 0 < n < len(data):
                    add("truncated", 0, size + 1, data[:n])
        for tail in ([b"\x00", b"\xff" * 7, b"garbage after the stream", data] if not big else [b"\x00"]):
            add("trailing", 0, size, data + tail)
            if tail == data:
                add("trailing", 0, 2 * size + 1, data + tail)
        if not big and len(data) > 2:
            for position in [0, len(data) // 2, len(data) - 1]:
                for mask in [1, 128]:
                    changed = data[:position] + bytes([data[position] ^ mask]) + data[position + 1:]
                    add("corrupt", 0, size, changed)
    hello = next(data for data, size in streams if size == 12)
    empty = next(data for data, size in streams if size == 0)
    for capacity in [0, 1, 7]:
        add("empty", 0, capacity, b"")
        add("empty", 2, capacity, b"")
    for capacity in [0, 1, SIZE_MAX]:
        add("null", 1, capacity, empty)
        add("null", 1, capacity, hello)
        add("null", 1, capacity, b"")
    # extra_encoder_requests(): 15 streams with metadata blocks, windows 10,
    # 16, 22 and the large windows 25 and 30, then 12 compound-dictionary
    # streams. The one-shot state has neither large windows nor dictionaries.
    _, descriptors = extra_encoder_requests()
    mixed = len(b"first plain frame compressed data and dictionary transforms. " * 100)
    for index, (data, (kind, large, dictionaries)) in enumerate(zip(extras, descriptors)):
        if kind == "mixed":
            add("window" if large else "metadata", 0, mixed, data)
            add("window" if large else "metadata", 0, mixed + 1, data)
        elif index in [15, 19, 23]:
            add("dictionary", 0, 4096, data)
    return rows


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--output", type=Path, required=True)
    p.add_argument("--build-root", type=Path)
    p.add_argument("--write", action="store_true", help="replace the checked-in capture")
    args = p.parse_args()
    out = args.output.resolve()
    out.mkdir(parents=True, exist_ok=False)
    builds = args.build_root.resolve() if args.build_root else out

    def run(label, command, env=None):
        with (out / f"{label}.log").open("w") as log:
            subprocess.run(list(map(str, command)), cwd=ROOT, env=env,
                           stdout=log, stderr=subprocess.STDOUT, check=True)

    expected = {"BrotliDecoderDecompress": "libbrotlidec.a(decode.c.o)",
        "BrotliDecoderDecompressStream": "libbrotlidec.a(decode.c.o)",
        **{f"BrotliDecoderState{name}": "libbrotlidec.a(state.c.o)" for name in ["Init", "Cleanup"]},
        "BrotliDefaultAllocFunc": "libbrotlicommon.a(platform.c.o)",
        "BrotliDefaultFreeFunc": "libbrotlicommon.a(platform.c.o)",
        "BrotliSharedDictionaryCreateInstance": "libbrotlicommon.a(shared_dictionary.c.o)",
        "BrotliSharedDictionaryDestroyInstance": "libbrotlicommon.a(shared_dictionary.c.o)"}
    seed_expected = {**{f"BrotliEncoder{name}": "libbrotlienc.a(encode.c.o)" for name in
        ["Compress", "MaxCompressedSize", "CreateInstance", "DestroyInstance", "SetParameter",
         "CompressStream", "HasMoreOutput", "IsFinished", "PrepareDictionary",
         "AttachPreparedDictionary", "DestroyPreparedDictionary"]}}
    report = {"source_pin": PIN, "source": {}, "gates": {}}
    originals, seeds = {}, {}
    for graph in ["ordinary", "sanitized"]:
        build = builds / f"source-{graph}"
        configure = ["cmake", "-S", ROOT / "tools/oracle/brotli_one_shot", "-B", build,
            "-DCMAKE_BUILD_TYPE=Release", f"-DCMAKE_C_COMPILER={shutil.which('clang')}",
            f"-DCMAKE_CXX_COMPILER={shutil.which('clang++')}",
            f"-DORACLE_SANITIZERS={'ON' if graph == 'sanitized' else 'OFF'}"]
        run(f"{graph}-configure", configure)
        # A changed cached compiler can reset options; configure again before
        # the strict compile-command verification below.
        run(f"{graph}-configure-confirm", configure)
        run(f"{graph}-build", ["cmake", "--build", build, "--target", "brotli_one_shot_oracle",
                               "brotli_one_shot_seed_oracle", "--parallel", "2"])
        originals[graph] = build / "brotli_one_shot_oracle"
        seeds[graph] = build / "brotli_one_shot_seed_oracle"
        report["source"][graph] = {
            "one_shot": verify(originals[graph], graph == "sanitized", "brotli_one_shot.map",
                               ["brotli_one_shot.cc"], expected),
            "seed": verify(seeds[graph], graph == "sanitized", "brotli_one_shot_seed.map",
                           ["brotli_stream.cc"], seed_expected)}

    encodes = encoder_requests()
    chosen = selected_streams()
    extras, _ = extra_encoder_requests()
    encoder_rows = [encodes[index] for index, _ in chosen] + extras
    write_requests(out / "encoder-requests.txt", encoder_rows)
    for graph, binary in seeds.items():
        execute_observer(binary, out / "encoder-requests.txt", out / f"encoder-{graph}.txt")
    assert sha(out / "encoder-ordinary.txt") == sha(out / "encoder-sanitized.txt")
    encoded = (out / "encoder-ordinary.txt").read_text().splitlines()
    assert len(encoded) == len(encoder_rows) and all(row.startswith("1 ") for row in encoded)
    data = [bytes.fromhex(row.split()[1]) if row.split()[1] != "-" else b"" for row in encoded]
    streams = [(stream, size) for stream, (_, size) in zip(data, chosen)]
    grouped = one_shot_requests(streams, data[len(chosen):])
    request_path = out / "requests.txt"
    write_requests(request_path, [request for _, request in grouped])
    for graph, binary in originals.items():
        execute_observer(binary, request_path, out / f"{graph}.txt")
    assert sha(out / "ordinary.txt") == sha(out / "sanitized.txt")
    responses = (out / "ordinary.txt").read_text().splitlines()
    assert len(responses) == len(grouped)
    capture = "".join(f"{group}\t{request}\t{response}\n"
                      for (group, request), response in zip(grouped, responses))
    if args.write:
        CAPTURE.write_text(capture)
    else:
        assert CAPTURE.read_text() == capture, "the original no longer reproduces the checked-in capture"

    for name, toolchain, level in [("debug", "stable", "0"), ("release", "stable", "3"), ("msrv", MSRV, "0")]:
        compiler = ["rustup", "run", toolchain, "rustc", "--edition=2024", "-D", "warnings", "-C", f"opt-level={level}"]
        binary = out / f"rust-{name}"
        run(f"{name}-build", [*compiler, ROOT / "tools/brotli_one_shot_probe.rs", "-o", binary])
        execute_observer(binary, request_path, out / f"rust-{name}.txt")
        assert sha(out / f"rust-{name}.txt") == sha(out / "ordinary.txt"), name
        tests = out / f"{name}-tests"
        run(f"{name}-tests-build", [*compiler, "--test", ROOT / "tests/brotli_one_shot.rs", "-o", tests])
        run(f"{name}-tests", [tests, "--test-threads=2"])
        report["gates"][name] = {"requests": len(grouped), "rust_binary_sha256": sha(binary),
                                 "observation_sha256": sha(out / f"rust-{name}.txt")}
    (out / "clippy.toml").write_text(f'msrv = "{MSRV}"\n')
    run("clippy", ["clippy-driver", "--edition=2024", "--test", ROOT / "tests/brotli_one_shot.rs",
        "-D", "warnings", "-o", out / "clippy-tests"], dict(os.environ, CLIPPY_CONF_DIR=str(out)))

    groups = {}
    for group, _ in grouped:
        groups[group] = groups.get(group, 0) + 1
    record = {"source_pin": PIN, "observer": "tools/oracle/brotli_one_shot.cc",
              "encoder": "tools/oracle/brotli_stream.cc",
              "recorder": "tools/brotli_one_shot_reference.py",
              "source_binary_sha256": report["source"]["ordinary"]["one_shot"]["binary_sha256"],
              "compile_commands_sha256": report["source"]["ordinary"]["one_shot"]["compile_commands_sha256"],
              "both_original_graphs_byte_identical": True,
              "capture_sha256": sha(CAPTURE), "requests": len(grouped), "groups": groups}
    if args.write:
        RECORD.write_text(json.dumps(record, indent=2) + "\n")
    report.update(record=record, observation_sha256=sha(out / "ordinary.txt"))
    report["files"] = {path.name: sha(path) for path in out.iterdir() if path.is_file()}
    (out / "report.json").write_text(json.dumps(report, indent=2) + "\n")
    print(out / "report.json")


if __name__ == "__main__":
    main()
