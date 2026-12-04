#!/usr/bin/env python3
"""Measure the workspace JPEG XL decoder's full-frame crop fallback."""

import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
DOG = ROOT / "codecs/libavif-rs/upstream/libavif/tests/data/dog_exif_extended_xmp_icc.jpg"
DOG_SHA256 = "fc67748b1f04aba4ae38476adae70bd9c6157ee0d86db1e93c05aca5815b42e4"


def sha256(path):
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def host(out, phase):
    subprocess.run(["bash", HERE / "host.sh", phase], check=True, cwd=ROOT,
                   env={**os.environ, "OUT": str(out)})
    if sys.platform.startswith("linux"):
        with (out / f"host-{phase}.txt").open("a") as record:
            subprocess.run(["vmstat", "1", "5"], check=True, stdout=record)


def main(cli, out):
    cli, out = cli.resolve(), out.resolve()
    out.mkdir(parents=True, exist_ok=True)
    if sha256(DOG) != DOG_SHA256:
        raise SystemExit("The camera JPEG does not match the benchmark corpus")
    local_cli = out / "ferrisma"
    if not local_cli.is_symlink():
        local_cli.symlink_to(cli)
    if local_cli.resolve() != cli:
        raise SystemExit("The benchmark directory points to a different Ferrisma binary")

    plan = {"group": "jxl-full-frame-crop-fallback", "reps": 7, "warmups": 1,
            "input_sha256": {}, "candidates": []}
    for encoding, flag in [("vardct", "--jxl-distance=1"), ("lossless", "--jxl-lossless")]:
        source = f"dog-{encoding}.jxl"
        subprocess.run(["./ferrisma", DOG, source, "3024", "4032", flag,
                        "--use-rendered-icc", "--transform-threads=1",
                        "--encoder-threads=1"], cwd=out, check=True)
        plan["input_sha256"][source] = sha256(out / source)
        for threads in (1, 4):
            for mode in ("full", "crop"):
                lane = f"{encoding}-t{threads}-{mode}"
                output = f"{lane}.webp"
                command = ["./ferrisma", source, output, "756", "1008", "--webp-lossless",
                           f"--transform-threads={threads}", "--encoder-threads=1",
                           "--use-rendered-icc"]
                if mode == "crop":
                    command.append("--crop=756,1008,1512,2016")
                plan["candidates"].append({"id": lane, "cmd": command, "output": output})
    (out / "plan.json").write_text(json.dumps(plan, indent=2) + "\n")
    host(out, "before")
    subprocess.run([sys.executable, "-I", HERE / "run_interleaved.py", "plan.json", "results.json"],
                   cwd=out, check=True)
    host(out, "after")

    result = json.loads((out / "results.json").read_text())
    summary = result["summary"]
    for encoding, mode in [(e, m) for e in ("vardct", "lossless") for m in ("full", "crop")]:
        serial, parallel = (summary[f"{encoding}-t{threads}-{mode}"] for threads in (1, 4))
        if (serial["n"] != plan["reps"] or parallel["n"] != plan["reps"]
                or len(serial.get("output_sha256", [])) != 1
                or serial["output_sha256"] != parallel.get("output_sha256")):
            raise SystemExit(f"Incomplete samples or mismatched output hashes for {encoding}-{mode}")


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
