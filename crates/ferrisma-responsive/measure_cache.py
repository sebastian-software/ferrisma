"""Run from the workspace root with a release worker on Linux or macOS."""

import base64
import json
import os
from pathlib import Path
import resource
import statistics
import subprocess
import sys
import tempfile
import time

source = Path("codecs/libjxl-rs/tests/data/jpeg-writer/large-progressive.jpg")
request = json.dumps({
    "version": 1,
    "image": base64.b64encode(source.read_bytes()).decode("ascii"),
    "widths": [96, 192, 257],
    "formats": ["webp"],
}).encode()


def run(root, expect_hit):
    start = time.perf_counter()
    raw = subprocess.check_output(
        [sys.argv[1]], input=request, env={**os.environ, "FERRISMA_CACHE_DIR": root}
    )
    elapsed = (time.perf_counter() - start) * 1000
    variants = json.loads(raw)["variants"]
    if [v["width"] for v in variants] != [96, 192, 257]:
        raise ValueError("unexpected widths")
    for variant in variants:
        if variant.pop("cached") is not expect_hit:
            raise ValueError("unexpected cache status")
    return elapsed, variants


cold, warm = [], []
for _ in range(7):
    with tempfile.TemporaryDirectory() as root:
        first, encoded = run(root, False)
        second, reused = run(root, True)
        if encoded != reused:
            raise ValueError("output bytes or processing reports changed")
        cold.append(first)
        warm.append(second)

print(f"median cold {statistics.median(cold):.2f} ms, warm {statistics.median(warm):.2f} ms")
print("max transcode-managed bytes", max(v["report"]["peak_managed_bytes"] for v in encoded))
print("max child RSS (KiB on Linux, bytes on macOS)", resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss)
