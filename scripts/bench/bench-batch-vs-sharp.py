#!/usr/bin/env python3
"""Classic batch-processing benchmark suite: Ferrisma vs. Sharp.

See docs/benchmarks/batch-sharp-suite.md for scenario definitions, fairness
tracks (parity vs. Sharp defaults), external corpus caching, and CI interleaved
within-run comparison.

Usage:
  python3 -I scripts/bench/bench-batch-vs-sharp.py fetch-corpus [options]
  python3 -I scripts/bench/bench-batch-vs-sharp.py prepare OUT_DIR [options]
  python3 -I scripts/bench/bench-batch-vs-sharp.py run OUT_DIR [options]
"""

from __future__ import annotations

import argparse
import hashlib
import json
import math
import os
import platform
import re
import shutil
import statistics
import subprocess
import sys
import time
from pathlib import Path

BENCH_DIR = Path(__file__).resolve().parent
REPO_ROOT = BENCH_DIR.parents[1]
SHARP_SCRIPT = BENCH_DIR / "sharp-batch-suite.cjs"
FERRISMA_NODE_SCRIPT = BENCH_DIR / "ferrisma-node-batch-suite.cjs"
NAPI_RS_IMAGE_SCRIPT = BENCH_DIR / "napi-rs-image-batch-suite.cjs"
MAGICK_WASM_SCRIPT = BENCH_DIR / "magick-wasm-batch-suite.cjs"
RUST_DIY_MANIFEST = BENCH_DIR / "rust-diy-bench" / "Cargo.toml"
DEFAULT_EXTERNAL_MANIFEST = BENCH_DIR / "corpus-batch-external.json"

DOG_SRC = (
    REPO_ROOT
    / "codecs/libavif-rs/upstream/libavif/tests/data/dog_exif_extended_xmp_icc.jpg"
)
FLOWER_SRC = (
    REPO_ROOT
    / "codecs/libjxl-rs/tests/data/decode-test/flower.png.im_q85_420.jpg"
)

ALL_SCENARIOS = [
    "thumb-webp",
    "thumb-avif",
    "resize-webp",
    "responsive-fanout",
]


def resolve_target_dir() -> Path:
    raw = os.environ.get("CARGO_TARGET_DIR")
    if raw:
        p = Path(raw)
        return (p if p.is_absolute() else REPO_ROOT / p).resolve()
    return (REPO_ROOT / "target").resolve()


# The build of both native Rust harnesses, Ferrisma's and the Rust DIY stack's:
# the same settings for both, so that neither gains an advantage from the build
# (docs/benchmarks/batch-sharp-suite.md, section 3).
RELEASE_PROFILE_ENV = {
    "CARGO_PROFILE_RELEASE_LTO": "fat",
    "CARGO_PROFILE_RELEASE_CODEGEN_UNITS": "1",
}


def release_build_env() -> dict[str, str]:
    return {**os.environ, **RELEASE_PROFILE_ENV}


def ferrisma_binary() -> Path:
    return resolve_target_dir() / "release" / "examples" / "batch_bench"


def rust_diy_binary() -> Path:
    exe = (
        "ferrisma-rust-diy-bench.exe"
        if platform.system() == "Windows"
        else "ferrisma-rust-diy-bench"
    )
    # Cargo builds a separate workspace into its own `target` directory unless
    # `CARGO_TARGET_DIR` names one for both builds.
    if os.environ.get("CARGO_TARGET_DIR"):
        return resolve_target_dir() / "release" / exe
    return BENCH_DIR / "rust-diy-bench" / "target" / "release" / exe


def default_corpus_cache_dir() -> Path:
    env_val = os.environ.get("FERRISMA_BENCH_CORPUS_DIR", "").strip()
    if env_val:
        return Path(env_val).expanduser().resolve()
    return (Path.home() / ".cache" / "ferrisma-bench-corpus").resolve()


def resolve_sharp_node_modules() -> str:
    env_val = os.environ.get("BENCH_SHARP_NODE_MODULES", "").strip()
    if env_val and (Path(env_val) / "sharp").exists():
        return env_val
    default_cache = Path.home() / ".cache" / "ferrisma-bench-sharp" / "node_modules"
    if (default_cache / "sharp").exists():
        return str(default_cache)
    raise RuntimeError(
        "Sharp node_modules not found. Install Sharp into a local prefix and export "
        "BENCH_SHARP_NODE_MODULES, e.g.:\n"
        "  npm install --prefix /tmp/sharp-bench --save-exact sharp\n"
        "  export BENCH_SHARP_NODE_MODULES=/tmp/sharp-bench/node_modules"
    )


def sharp_env(node_modules: str) -> dict:
    env = os.environ.copy()
    existing = env.get("NODE_PATH", "")
    env["NODE_PATH"] = f"{node_modules}:{existing}" if existing else node_modules
    return env


def load_avg_1m() -> float:
    try:
        return round(os.getloadavg()[0], 2)
    except OSError:
        return -1.0


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def parse_peak_rss_mib(time_stderr: str, system: str) -> float:
    """Parse peak RSS in MiB from macOS `/usr/bin/time -l` or Linux `-v`."""
    if system == "Darwin":
        match = re.search(r"(\d+)\s+maximum resident set size", time_stderr)
        if match:
            # macOS ru_maxrss is in bytes.
            return round(int(match.group(1)) / (1024.0 * 1024.0), 2)
    else:
        match = re.search(
            r"Maximum resident set size \(kbytes\):\s*(\d+)", time_stderr
        )
        if match:
            # Linux ru_maxrss is in KiB.
            return round(int(match.group(1)) / 1024.0, 2)
    return -1.0


def run_with_rss(cmd: list, env: dict | None = None) -> tuple[dict, float]:
    """Run a command under `/usr/bin/time` and return (json, peak_rss_mib)."""
    system = platform.system()
    time_flag = "-l" if system == "Darwin" else "-v"
    wrapped = ["/usr/bin/time", time_flag, *cmd]
    proc = subprocess.run(
        wrapped,
        env=env,
        capture_output=True,
        text=True,
        check=False,
    )
    if proc.returncode != 0:
        raise RuntimeError(
            f"Command failed (exit {proc.returncode}): {' '.join(cmd)}\n"
            f"stderr:\n{proc.stderr}"
        )
    rss_mib = parse_peak_rss_mib(proc.stderr, system)
    return json.loads(proc.stdout), rss_mib


def run_json(cmd: list, env: dict | None = None) -> dict:
    proc = subprocess.run(
        cmd,
        env=env,
        capture_output=True,
        text=True,
        check=False,
    )
    if proc.returncode != 0:
        raise RuntimeError(
            f"Command failed (exit {proc.returncode}): {' '.join(cmd)}\n"
            f"stderr:\n{proc.stderr}"
        )
    return json.loads(proc.stdout)


def verify_dimension_parity(ref_dims: list, cand_dims: list) -> list[str]:
    """Compare output (key -> (width, height)) maps and return any mismatches."""
    ref_map = {d["key"]: (d["width"], d["height"]) for d in ref_dims}
    cand_map = {d["key"]: (d["width"], d["height"]) for d in cand_dims}
    mismatches = []
    all_keys = sorted(set(ref_map) | set(cand_map))
    for key in all_keys:
        if key not in ref_map:
            mismatches.append(f"extra output in candidate: {key} {cand_map[key]}")
        elif key not in cand_map:
            mismatches.append(f"missing output in candidate: {key} {ref_map[key]}")
        elif ref_map[key] != cand_map[key]:
            mismatches.append(
                f"dimension mismatch for {key}: ferrisma={ref_map[key]} vs candidate={cand_map[key]}"
            )
    return mismatches


def interleaved_order(items: list, round_idx: int) -> list:
    """Alternate forward/reverse order per round to cancel temporal host drift."""
    return list(items) if round_idx % 2 == 0 else list(reversed(items))


def aggregate_interleaved_samples(
    samples: list[dict],
    rss_samples: list[float],
    loads_before: list[float],
    loads_after: list[float],
    label: str,
) -> dict:
    """Combine per-round interleaved 1-rep JSON samples into one summary entry."""
    if not samples:
        raise ValueError("samples must not be empty")
    wall_samples = [float(s["median_wall_s"]) for s in samples]
    med_wall = statistics.median(wall_samples)
    valid_rss = [r for r in rss_samples if r >= 0]
    med_rss = round(statistics.median(valid_rss), 2) if valid_rss else -1.0

    last = samples[-1]
    images = int(last["images"])
    outputs = int(last["outputs"])
    total_input_mp = float(last["total_input_mp"])

    merged = dict(last)
    merged["label"] = label
    merged["reps"] = len(samples)
    merged["wall_samples_s"] = [round(w, 6) for w in wall_samples]
    merged["median_wall_s"] = round(med_wall, 6)
    merged["images_per_s"] = round(images / med_wall, 3) if med_wall > 0 else 0.0
    merged["outputs_per_s"] = round(outputs / med_wall, 3) if med_wall > 0 else 0.0
    merged["input_mp_per_s"] = (
        round(total_input_mp / med_wall, 3) if med_wall > 0 else 0.0
    )
    merged["peak_rss_mib"] = med_rss
    merged["peak_rss_samples_mib"] = rss_samples
    merged["load_before"] = loads_before[0] if loads_before else -1.0
    merged["load_after"] = loads_after[-1] if loads_after else -1.0
    merged["loads_per_round"] = list(zip(loads_before, loads_after))
    merged["item_latency_ms"] = {
        key: round(statistics.median(float(s["item_latency_ms"][key]) for s in samples), 3)
        for key in ("p50", "p95", "p99", "max")
    }
    if "stage_median_ms" in last:
        merged["stage_median_ms"] = {
            key: round(
                statistics.median(float(s["stage_median_ms"][key]) for s in samples), 3
            )
            for key in ("open", "decode", "transform", "encode")
        }
    return merged


def fetch_external_corpus(
    manifest_path: Path,
    cache_dir: Path,
    mirror_base_url: str = "",
    retries: int = 3,
) -> list[Path]:
    """Download and SHA-256-verify external high-MP photos outside the Git repo."""
    data = json.loads(manifest_path.read_text(encoding="utf-8"))
    images = data.get("images", [])
    if not images:
        raise RuntimeError(f"No images defined in manifest {manifest_path}")
    cache_dir.mkdir(parents=True, exist_ok=True)
    verified: list[Path] = []
    ua = "ferrisma-bench/1.0 (batch benchmark; +https://github.com/sebastian-software/ferrisma)"

    for item in images:
        filename = item["filename"]
        expected = item["sha256"].lower()
        dest = cache_dir / filename

        if dest.exists():
            actual = sha256_file(dest)
            if actual == expected:
                print(f"  [cached] {filename} ({item.get('megapixels', '?')} MP, sha256 OK)")
                verified.append(dest)
                continue
            print(f"  [stale]  {filename} hash mismatch ({actual[:12]}...), re-fetching")
            dest.unlink()

        candidate_urls = []
        if mirror_base_url:
            candidate_urls.append(f"{mirror_base_url.rstrip('/')}/{filename}")
        candidate_urls.append(item["url"])

        downloaded = False
        last_err = ""
        max_bytes = str(item.get("max_bytes", 50_000_000))
        tmp_path = cache_dir / f".{filename}.part"
        for url in candidate_urls:
            for attempt in range(1, retries + 1):
                if tmp_path.exists():
                    tmp_path.unlink()
                print(f"  [fetch]  {filename} (attempt {attempt}/{retries}) <- {url}")
                proc = subprocess.run(
                    [
                        "curl",
                        "--fail",
                        "--location",
                        "--silent",
                        "--show-error",
                        "--max-filesize",
                        max_bytes,
                        "-A",
                        ua,
                        url,
                        "-o",
                        str(tmp_path),
                    ],
                    capture_output=True,
                    text=True,
                    check=False,
                )
                if proc.returncode == 0 and tmp_path.exists():
                    actual = sha256_file(tmp_path)
                    if actual == expected:
                        tmp_path.replace(dest)
                        print(f"  [ok]     {filename} verified ({actual[:12]}...)")
                        downloaded = True
                        break
                    last_err = f"SHA-256 mismatch for {filename}: expected {expected}, got {actual}"
                    tmp_path.unlink()
                else:
                    last_err = proc.stderr.strip() or f"curl exited {proc.returncode}"
                if attempt < retries:
                    time.sleep(attempt * 5)
            if downloaded:
                break

        if not downloaded:
            raise RuntimeError(f"Failed to fetch {filename}: {last_err}")
        verified.append(dest)

    return verified


def load_verified_external_photos(
    manifest_path: Path, external_dir: Path
) -> list[tuple[str, Path]]:
    """Return any manifest-verified external high-MP photos present in external_dir."""
    if not external_dir.exists() or not manifest_path.exists():
        return []
    data = json.loads(manifest_path.read_text(encoding="utf-8"))
    found = []
    for item in data.get("images", []):
        path = external_dir / item["filename"]
        if path.is_file() and sha256_file(path) == item["sha256"].lower():
            found.append((item["id"], path))
    return found


def generate_starter_corpus(
    out_dir: Path,
    batch_count: int,
    fanout_count: int,
    node_modules: str,
    external_photos: list[tuple[str, Path]] | None = None,
) -> dict:
    """Create deterministic local starter corpora from committed + optional verified external photos."""
    if not DOG_SRC.exists() or not FLOWER_SRC.exists():
        raise RuntimeError(
            f"Required committed photos missing: {DOG_SRC} and/or {FLOWER_SRC}"
        )

    mixed_dir = out_dir / "corpus" / "mixed"
    photos_dir = out_dir / "corpus" / "photos"
    if mixed_dir.exists():
        shutil.rmtree(mixed_dir)
    if photos_dir.exists():
        shutil.rmtree(photos_dir)
    mixed_dir.mkdir(parents=True, exist_ok=True)
    photos_dir.mkdir(parents=True, exist_ok=True)

    ext_list = external_photos or []
    full_sources: list[tuple[str, Path]] = [
        ("dog_12mp", DOG_SRC),
        ("flower_3mp", FLOWER_SRC),
        *ext_list,
    ]

    # Full-res photos corpus for responsive-fanout: include all unique high-MP originals
    # up to fanout_count (or at least all available originals if external photos are loaded).
    effective_fanout = max(fanout_count, len(full_sources)) if ext_list else fanout_count
    for idx in range(effective_fanout):
        tag, src = full_sources[idx % len(full_sources)]
        shutil.copy2(src, photos_dir / f"photo_{idx + 1:02d}_{tag}.jpg")

    # Mixed batch corpus: start with untouched originals (dog 12.2 MP EXIF-6 ICC,
    # flower 3.4 MP untagged, plus any verified 24/42/60 MP external photos), then
    # fill remaining slots with deterministic portrait/landscape crops.
    placed = 0
    for tag, src in full_sources:
        if placed >= batch_count:
            break
        placed += 1
        shutil.copy2(src, mixed_dir / f"img_{placed:03d}_{tag}.jpg")

    remaining = max(0, batch_count - placed)
    if remaining > 0:
        gen_js = r"""
"use strict";
const path = require("node:path");
const sharp = require("sharp");

const [dogSrc, flowerSrc, outDir, countStr, startNumStr] = process.argv.slice(1);
const count = Number(countStr);
const startNum = Number(startNumStr);

// Deterministic variety of portrait, landscape, medium, and small photos.
const specs = [
  { src: dogSrc, w: 1600, h: 1067, label: "dog_land_1600" },
  { src: dogSrc, w: 1067, h: 1600, label: "dog_port_1067" },
  { src: flowerSrc, w: 1600, h: 1067, label: "flower_land_1600" },
  { src: flowerSrc, w: 800, h: 1200, label: "flower_port_800" },
  { src: dogSrc, w: 1200, h: 800, label: "dog_med_1200" },
  { src: flowerSrc, w: 640, h: 427, label: "flower_small_640" },
];

(async () => {
  const metas = new Map();
  for (const s of [dogSrc, flowerSrc]) {
    const m = await sharp(s).metadata();
    const swapped = m.orientation >= 5 && m.orientation <= 8;
    metas.set(s, {
      w: swapped ? m.height : m.width,
      h: swapped ? m.width : m.height,
    });
  }
  for (let i = 0; i < count; i += 1) {
    const spec = specs[i % specs.length];
    const meta = metas.get(spec.src);
    const cw = Math.min(spec.w, meta.w);
    const ch = Math.min(spec.h, meta.h);
    const maxX = Math.max(0, meta.w - cw);
    const maxY = Math.max(0, meta.h - ch);
    const left = maxX === 0 ? 0 : ((i * 397) % (maxX + 1));
    const top = maxY === 0 ? 0 : ((i * 613) % (maxY + 1));
    const num = String(startNum + i).padStart(3, "0");
    const outPath = path.join(outDir, `img_${num}_${spec.label}.jpg`);
    await sharp(spec.src)
      .autoOrient()
      .extract({ left, top, width: cw, height: ch })
      .jpeg({ quality: 90, chromaSubsampling: "4:2:0" })
      .toFile(outPath);
  }
})();
"""
        proc = subprocess.run(
            [
                "node",
                "-e",
                gen_js,
                str(DOG_SRC),
                str(FLOWER_SRC),
                str(mixed_dir),
                str(remaining),
                str(placed + 1),
            ],
            env=sharp_env(node_modules),
            capture_output=True,
            text=True,
            check=False,
        )
        if proc.returncode != 0:
            raise RuntimeError(
                f"Failed generating starter corpus:\n{proc.stderr}"
            )

    manifest = {
        "mixed_dir": str(mixed_dir),
        "mixed_count": len(list(mixed_dir.glob("*.jpg"))),
        "photos_dir": str(photos_dir),
        "photos_count": len(list(photos_dir.glob("*.jpg"))),
        "external_photos_included": [tag for tag, _ in ext_list],
    }
    (out_dir / "corpus" / "manifest.json").write_text(
        json.dumps(manifest, indent=2) + "\n", encoding="utf-8"
    )
    return manifest


def cmd_fetch_corpus(args: argparse.Namespace) -> None:
    manifest_path = Path(args.manifest).resolve()
    cache_dir = (
        Path(args.cache_dir).expanduser().resolve()
        if args.cache_dir
        else default_corpus_cache_dir()
    )
    print(f"Fetching verified external corpus into {cache_dir} (manifest={manifest_path})...")
    files = fetch_external_corpus(
        manifest_path, cache_dir, mirror_base_url=args.mirror_base_url
    )
    print(f"Verified {len(files)} external high-MP photos in {cache_dir}.")


def cmd_prepare(args: argparse.Namespace) -> None:
    out_dir = Path(args.out_dir).resolve()
    out_dir.mkdir(parents=True, exist_ok=True)
    node_modules = resolve_sharp_node_modules()

    if not args.skip_build:
        feature_spec = args.ferrisma_features
        if feature_spec == "no-avif":
            cargo_features = [
                "--no-default-features",
                "--features",
                "jpeg-read,webp-read,webp-write,jpeg-xl-read,jpeg-xl-write,icc",
            ]
        else:
            cargo_features = ["--features", feature_spec]
        print(f"Building Ferrisma release batch_bench harness (features={feature_spec})...")
        subprocess.run(
            [
                "cargo",
                "build",
                "--release",
                "--locked",
                "-p",
                "ferrisma",
                *cargo_features,
                "--example",
                "batch_bench",
            ],
            cwd=REPO_ROOT,
            env=release_build_env(),
            check=True,
        )
        print(f"Built: {ferrisma_binary()}")
        if getattr(args, "include_rust_diy", False):
            print("Building Rust DIY comparator (image + fast_image_resize + webp + ravif)...")
            subprocess.run(
                [
                    "cargo",
                    "build",
                    "--release",
                    "--locked",
                    "--manifest-path",
                    str(RUST_DIY_MANIFEST),
                ],
                cwd=REPO_ROOT,
                env=release_build_env(),
                check=True,
            )
            print(f"Built: {rust_diy_binary()}")

    if args.skip_corpus:
        print("Skipping starter corpus generation (--skip-corpus).")
        return

    external_photos: list[tuple[str, Path]] = []
    if args.external_corpus_dir:
        ext_dir = Path(args.external_corpus_dir).expanduser().resolve()
        manifest_path = Path(args.manifest).resolve()
        external_photos = load_verified_external_photos(manifest_path, ext_dir)
        print(
            f"Loaded {len(external_photos)} verified external high-MP photos from {ext_dir}."
        )

    print(
        f"Generating deterministic starter corpora (mixed={args.batch_count}, photos={args.fanout_count})..."
    )
    manifest = generate_starter_corpus(
        out_dir,
        args.batch_count,
        args.fanout_count,
        node_modules,
        external_photos=external_photos,
    )
    print(json.dumps(manifest, indent=2))


def format_summary_markdown(payload: dict) -> str:
    host = payload["host"]
    exec_mode = payload.get("execution_order", "grouped")
    vers = payload["versions"]
    alt_parts = []
    if "napi_rs_image" in vers:
        alt_parts.append(f"**@napi-rs/image:** `{vers['napi_rs_image']}`")
    if "rust_diy" in vers:
        alt_parts.append(f"**Rust DIY:** `{vers['rust_diy']}`")
    if "magick_wasm" in vers:
        alt_parts.append(f"**magick-wasm:** `{vers['magick_wasm']}`")
    lines = [
        "# Ferrisma vs. Sharp Batch Benchmark Summary",
        "",
        f"- **Timestamp (UTC):** `{payload['timestamp_utc']}`",
        f"- **Host:** `{host['platform']}` (`{host['machine']}`, `{host['cpu_count']}` logical CPUs)",
        f"- **Execution:** `{exec_mode}` | **I/O mode:** `{payload['io']}` | **Reps:** `{payload['reps']}` (+ `{payload['warmup']}` warmup)",
        f"- **Ferrisma:** `{vers.get('ferrisma', 'unknown')}` | **Sharp:** `{vers.get('sharp', 'unknown')}` (libvips `{vers.get('libvips', 'unknown')}`, aom `{vers.get('aom', 'unknown')}`, webp `{vers.get('webp', 'unknown')}`)",
    ]
    if alt_parts:
        lines.append(f"- **Additional comparators:** {' | '.join(alt_parts)}")
    lines.extend(
        [
            "",
            "> Note: `sharp (defaults)` uses gamma-space resizing and JPEG `fastShrinkOnLoad` (not pixel-equivalent to linear-light Lanczos3) and is shown strictly as labeled context. `@napi-rs/image` (`gamma`) resizes in gamma-encoded sRGB without ICC conversion; `magick-wasm` (`linear`) runs ImageMagick 7 linear-RGB Lanczos without embedded-ICC transforms.",
            "",
        ]
    )

    for scenario, block in payload["scenarios"].items():
        lines.append(f"## Scenario: `{scenario}`")
        lines.append("")
        lines.append(
            f"Input: `{block['images']}` images (`{block['total_input_mp']:.2f}` MP total) -> `{block['outputs']}` outputs per pass."
        )
        lines.append("")
        lines.append(
            "| Config | Mode | Median wall (s) | Throughput (img/s) | Outputs/s | Input MP/s | Item p50 / p95 (ms) | Output MiB | Peak RSS (MiB) | Load (before->after) | Dim parity |"
        )
        lines.append(
            "| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |"
        )
        ferr_runs = [r for r in block["runs"] if r["label"].startswith("ferrisma (")]
        if not ferr_runs:
            ferr_runs = [r for r in block["runs"] if r["label"].startswith("ferrisma")]
        best_ferr = min(ferr_runs, key=lambda r: r["median_wall_s"])
        ferr_wall = best_ferr["median_wall_s"]
        for r in block["runs"]:
            out_mib = r["output_bytes"] / (1024.0 * 1024.0)
            rss_str = f"{r['peak_rss_mib']:.1f}" if r["peak_rss_mib"] >= 0 else "n/a"
            ratio = (
                "baseline"
                if r is best_ferr
                else f"{r['median_wall_s'] / ferr_wall:.2f}x wall"
            )
            parity = (
                "OK"
                if not r["dimension_mismatches"]
                else f"MISMATCH ({len(r['dimension_mismatches'])})"
            )
            lines.append(
                f"| `{r['label']}` ({ratio}) | `{r['mode']}` | {r['median_wall_s']:.3f} | "
                f"{r['images_per_s']:.1f} | {r['outputs_per_s']:.1f} | {r['input_mp_per_s']:.1f} | "
                f"{r['item_latency_ms']['p50']:.1f} / {r['item_latency_ms']['p95']:.1f} | "
                f"{out_mib:.2f} | {rss_str} | {r['load_before']:.2f} -> {r['load_after']:.2f} | {parity} |"
            )
        lines.append("")

        ferr = block["runs"][0]
        if ferr.get("stage_median_ms") and ferr["stage_median_ms"]["decode"] > 0:
            st = ferr["stage_median_ms"]
            lines.append(
                f"Ferrisma per-item stage medians: open `{st['open']:.2f} ms`, decode `{st['decode']:.2f} ms`, "
                f"transform `{st['transform']:.2f} ms`, encode `{st['encode']:.2f} ms`; "
                f"peak managed `{ferr['peak_managed_bytes'] / (1024.0 * 1024.0):.1f} MiB`."
            )
            lines.append("")
        elif ferr.get("shared_intermediate_reuses", 0) > 0:
            lines.append(
                f"Ferrisma Recipe stats: decoder requests `{ferr['decoder_requests']}`, "
                f"resize executions `{ferr['resize_executions']}`, "
                f"shared intermediate reuses `{ferr['shared_intermediate_reuses']}`, "
                f"peak managed `{ferr['peak_managed_bytes'] / (1024.0 * 1024.0):.1f} MiB`."
            )
            lines.append("")

    return "\n".join(lines)


def build_candidates_for_scenario(
    scenario: str,
    input_dir: Path,
    out_dir: Path,
    args: argparse.Namespace,
    bin_path: Path,
    s_env: dict,
    effective_threads: int,
    sharp_modes: list[str],
    image_count: int,
) -> list[dict]:
    """Build ordered Ferrisma + Sharp candidate specifications for one scenario."""
    candidates: list[dict] = []

    def ferrisma_base_cmd(fanout_par: int, out_subdir: Path) -> list[str]:
        cmd = [
            str(bin_path),
            "--scenario",
            scenario,
            "--input-dir",
            str(input_dir),
            "--io",
            args.io,
            "--threads",
            str(args.threads),
            "--fanout-parallel",
            str(fanout_par),
            "--webp-quality",
            str(args.webp_quality),
            "--webp-method",
            str(args.webp_method),
            "--avif-quality",
            str(args.ferrisma_avif_quality),
            "--avif-speed",
            str(args.ferrisma_avif_speed),
            "--avif-chroma",
            args.avif_chroma,
            "--avif-depth",
            "8",
        ]
        if args.io == "disk" or args.keep_outputs:
            cmd.extend(["--output-dir", str(out_subdir)])
        return cmd

    if scenario == "responsive-fanout":
        if image_count > 1:
            candidates.append(
                {
                    "id": "ferrisma_recipe_batch",
                    "tool": "ferrisma",
                    "label": f"ferrisma (Recipe batch, {effective_threads}t)",
                    "base_cmd": ferrisma_base_cmd(
                        0, out_dir / "outputs" / scenario / "ferrisma_batch"
                    ),
                    "env": None,
                }
            )
        candidates.append(
            {
                "id": "ferrisma_recipe_1xall",
                "tool": "ferrisma",
                "label": f"ferrisma (Recipe 1xall, {effective_threads}t)",
                "base_cmd": ferrisma_base_cmd(
                    1, out_dir / "outputs" / scenario / "ferrisma_1xall"
                ),
                "env": None,
            }
        )
        if image_count > 1:
            fanout_k = min(4, image_count)
            fanout_t = max(1, effective_threads // fanout_k)
            candidates.append(
                {
                    "id": f"ferrisma_recipe_{fanout_k}x{fanout_t}",
                    "tool": "ferrisma",
                    "label": f"ferrisma (Recipe {fanout_k}x{fanout_t}, {effective_threads}t)",
                    "base_cmd": ferrisma_base_cmd(
                        fanout_k,
                        out_dir / "outputs" / scenario / f"ferrisma_{fanout_k}x{fanout_t}",
                    ),
                    "env": None,
                }
            )
    else:
        candidates.append(
            {
                "id": "ferrisma_engine",
                "tool": "ferrisma",
                "label": f"ferrisma (Engine {effective_threads}t)",
                "base_cmd": ferrisma_base_cmd(
                    1, out_dir / "outputs" / scenario / "ferrisma"
                ),
                "env": None,
            }
        )

    if getattr(args, "include_node", False):
        def ferrisma_node_base_cmd(fanout_par: int, out_subdir: Path) -> list[str]:
            cmd = [
                "node",
                str(FERRISMA_NODE_SCRIPT),
                "--scenario",
                scenario,
                "--input-dir",
                str(input_dir),
                "--io",
                args.io,
                "--threads",
                str(args.threads),
                "--fanout-parallel",
                str(fanout_par),
                "--webp-quality",
                str(args.webp_quality),
                "--webp-method",
                str(args.webp_method),
                "--avif-quality",
                str(args.ferrisma_avif_quality),
                "--avif-speed",
                str(args.ferrisma_avif_speed),
                "--avif-chroma",
                args.avif_chroma,
                "--avif-depth",
                "8",
            ]
            if args.io == "disk" or args.keep_outputs:
                cmd.extend(["--output-dir", str(out_subdir)])
            return cmd

        if scenario == "responsive-fanout":
            candidates.append(
                {
                    "id": "ferrisma_node_recipe_batch",
                    "tool": "ferrisma-node",
                    "label": f"ferrisma-node (Recipe batch, {effective_threads}t)",
                    "base_cmd": ferrisma_node_base_cmd(
                        0,
                        out_dir / "outputs" / scenario / "ferrisma_node_batch",
                    ),
                    "env": None,
                }
            )
        else:
            candidates.append(
                {
                    "id": "ferrisma_node_engine",
                    "tool": "ferrisma-node",
                    "label": f"ferrisma-node (Engine {effective_threads}t)",
                    "base_cmd": ferrisma_node_base_cmd(
                        1, out_dir / "outputs" / scenario / "ferrisma_node"
                    ),
                    "env": None,
                }
            )

    if scenario == "responsive-fanout":
        fanout_k = min(4, image_count)
        fanout_t = max(1, effective_threads // fanout_k)
        sharp_configs = [("1xall", 1, effective_threads)]
        if image_count > 1:
            sharp_configs.append((f"{fanout_k}x{fanout_t}", fanout_k, fanout_t))
    else:
        sharp_configs = [
            ("default 4xauto", 4, 0),
            (f"tuned {effective_threads}x1", effective_threads, 1),
        ]

    for mode in sharp_modes:
        for cfg_name, parallel, threads in sharp_configs:
            out_subdir = (
                out_dir
                / "outputs"
                / scenario
                / f"sharp_{mode}_{cfg_name.replace(' ', '_')}"
            )
            cmd = [
                "node",
                str(SHARP_SCRIPT),
                "--scenario",
                scenario,
                "--input-dir",
                str(input_dir),
                "--io",
                args.io,
                "--mode",
                mode,
                "--parallel",
                str(parallel),
                "--threads",
                str(threads),
                "--webp-quality",
                str(int(round(args.webp_quality))),
                "--webp-effort",
                str(args.webp_method),
                "--avif-quality",
                str(args.sharp_avif_quality),
                "--avif-effort",
                str(args.sharp_avif_effort),
                "--avif-chroma",
                args.avif_chroma,
                "--avif-bitdepth",
                "8",
            ]
            if args.io == "disk" or args.keep_outputs:
                cmd.extend(["--output-dir", str(out_subdir)])
            candidates.append(
                {
                    "id": f"sharp_{mode}_{cfg_name.replace(' ', '_')}",
                    "tool": "sharp",
                    "label": f"sharp {cfg_name}",
                    "base_cmd": cmd,
                    "env": s_env,
                }
            )

    if getattr(args, "include_napi_rs_image", False):
        out_subdir = out_dir / "outputs" / scenario / "napi_rs_image"
        cmd = [
            "node",
            str(NAPI_RS_IMAGE_SCRIPT),
            "--scenario",
            scenario,
            "--input-dir",
            str(input_dir),
            "--io",
            args.io,
            "--parallel",
            str(effective_threads),
            "--webp-quality",
            str(int(round(args.webp_quality))),
            "--avif-quality",
            str(args.ferrisma_avif_quality),
            "--avif-speed",
            str(args.ferrisma_avif_speed),
            "--avif-chroma",
            args.avif_chroma,
        ]
        if args.io == "disk" or args.keep_outputs:
            cmd.extend(["--output-dir", str(out_subdir)])
        candidates.append(
            {
                "id": "napi_rs_image",
                "tool": "napi-rs-image",
                "label": f"@napi-rs/image ({effective_threads}t)",
                "base_cmd": cmd,
                "env": s_env,
            }
        )

    if getattr(args, "include_rust_diy", False):
        diy_bin = rust_diy_binary()
        out_subdir = out_dir / "outputs" / scenario / "rust_diy"
        cmd = [
            str(diy_bin),
            "--scenario",
            scenario,
            "--input-dir",
            str(input_dir),
            "--io",
            args.io,
            "--threads",
            str(effective_threads),
            "--webp-quality",
            str(args.webp_quality),
            "--avif-quality",
            str(float(args.ferrisma_avif_quality)),
            "--avif-speed",
            str(args.ferrisma_avif_speed),
        ]
        if args.io == "disk" or args.keep_outputs:
            cmd.extend(["--output-dir", str(out_subdir)])
        candidates.append(
            {
                "id": "rust_diy",
                "tool": "rust-diy",
                "label": f"rust-diy (image+fir {effective_threads}t)",
                "base_cmd": cmd,
                "env": None,
            }
        )

    if getattr(args, "include_magick_wasm", False):
        out_subdir = out_dir / "outputs" / scenario / "magick_wasm"
        cmd = [
            "node",
            str(MAGICK_WASM_SCRIPT),
            "--scenario",
            scenario,
            "--input-dir",
            str(input_dir),
            "--io",
            args.io,
            "--parallel",
            str(effective_threads),
            "--webp-quality",
            str(int(round(args.webp_quality))),
            "--avif-quality",
            str(args.ferrisma_avif_quality),
        ]
        if args.io == "disk" or args.keep_outputs:
            cmd.extend(["--output-dir", str(out_subdir)])
        candidates.append(
            {
                "id": "magick_wasm",
                "tool": "magick-wasm",
                "label": f"magick-wasm (IM7 {effective_threads}w)",
                "base_cmd": cmd,
                "env": s_env,
            }
        )

    return candidates


def count_supported_images(input_dir: Path) -> int:
    exts = {".jpg", ".jpeg", ".webp", ".avif", ".jxl"}
    return sum(
        1
        for p in input_dir.iterdir()
        if p.is_file() and p.suffix.lower() in exts
    )


def resolve_scenario_input_dir(
    scenario: str,
    out_dir: Path,
    input_dir: str = "",
    fanout_input_dir: str = "",
) -> Path:
    """Resolve input directory for one scenario with optional fan-out override."""
    if scenario == "responsive-fanout" and fanout_input_dir:
        return Path(fanout_input_dir).resolve()
    if input_dir:
        return Path(input_dir).resolve()
    sub = "photos" if scenario == "responsive-fanout" else "mixed"
    return out_dir / "corpus" / sub


def cmd_run(args: argparse.Namespace) -> None:
    out_dir = Path(args.out_dir).resolve()
    out_dir.mkdir(parents=True, exist_ok=True)
    node_modules = resolve_sharp_node_modules()
    s_env = sharp_env(node_modules)

    bin_path = ferrisma_binary()
    if not bin_path.exists():
        raise RuntimeError(
            f"Ferrisma binary not found at {bin_path}. Run 'prepare' first."
        )

    scenarios = [s.strip() for s in args.scenarios.split(",") if s.strip()]
    for s in scenarios:
        if s not in ALL_SCENARIOS:
            raise RuntimeError(f"Unknown scenario '{s}' (valid: {ALL_SCENARIOS})")

    sharp_modes = [m.strip() for m in args.sharp_modes.split(",") if m.strip()]
    cpu_count = os.cpu_count() or 4
    effective_threads = args.threads if args.threads > 0 else cpu_count
    execution_order = "interleaved" if args.interleaved else "grouped"

    payload = {
        "timestamp_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "host": {
            "platform": platform.platform(),
            "system": platform.system(),
            "machine": platform.machine(),
            "cpu_count": cpu_count,
        },
        "execution_order": execution_order,
        "io": args.io,
        "reps": args.reps,
        "warmup": args.warmup,
        "threads": effective_threads,
        "settings": {
            "webp_quality": args.webp_quality,
            "webp_method": args.webp_method,
            "avif_quality_ferrisma": args.ferrisma_avif_quality,
            "avif_speed_ferrisma": args.ferrisma_avif_speed,
            "avif_quality_sharp": args.sharp_avif_quality,
            "avif_effort_sharp": args.sharp_avif_effort,
            "avif_chroma": args.avif_chroma,
        },
        "versions": {},
        "scenarios": {},
    }

    for scenario in scenarios:
        input_dir = resolve_scenario_input_dir(
            scenario,
            out_dir,
            input_dir=args.input_dir,
            fanout_input_dir=args.fanout_input_dir,
        )
        if not input_dir.exists():
            raise RuntimeError(
                f"Input corpus {input_dir} not found. Run 'prepare' first or pass --input-dir / --fanout-input-dir."
            )

        img_count = count_supported_images(input_dir)
        if img_count == 0:
            raise RuntimeError(f"No supported images found in {input_dir}")

        print(
            f"\n=== Scenario: {scenario} (input={input_dir}, n={img_count}, io={args.io}, order={execution_order}) ==="
        )
        candidates = build_candidates_for_scenario(
            scenario,
            input_dir,
            out_dir,
            args,
            bin_path,
            s_env,
            effective_threads,
            sharp_modes,
            img_count,
        )

        runs: list[dict] = []
        if args.interleaved:
            buckets: dict[str, dict] = {
                c["id"]: {
                    "cand": c,
                    "samples": [],
                    "rss": [],
                    "loads_before": [],
                    "loads_after": [],
                }
                for c in candidates
            }
            for round_idx in range(args.reps):
                ordered = interleaved_order(candidates, round_idx)
                direction = "forward" if round_idx % 2 == 0 else "reverse"
                print(f"  -- round {round_idx + 1}/{args.reps} ({direction}) --")
                for cand in ordered:
                    cmd = [*cand["base_cmd"], "--reps", "1", "--warmup", str(args.warmup)]
                    lb = load_avg_1m()
                    res, rss = run_with_rss(cmd, env=cand["env"])
                    la = load_avg_1m()
                    b = buckets[cand["id"]]
                    b["samples"].append(res)
                    b["rss"].append(rss)
                    b["loads_before"].append(lb)
                    b["loads_after"].append(la)
                    print(
                        f"    {cand['label']} [{res['mode']}]: {res['median_wall_s']:.3f}s "
                        f"({res['outputs_per_s']:.1f} out/s, RSS {rss:.1f} MiB)"
                    )

            for cand in candidates:
                b = buckets[cand["id"]]
                entry = aggregate_interleaved_samples(
                    b["samples"],
                    b["rss"],
                    b["loads_before"],
                    b["loads_after"],
                    cand["label"],
                )
                runs.append(entry)
        else:
            for cand in candidates:
                timed_cmd = [
                    *cand["base_cmd"],
                    "--reps",
                    str(args.reps),
                    "--warmup",
                    str(args.warmup),
                ]
                lb = load_avg_1m()
                res = run_json(timed_cmd, env=cand["env"])
                la = load_avg_1m()

                rss_cmd = [*cand["base_cmd"], "--reps", "1", "--warmup", "0"]
                _, rss = run_with_rss(rss_cmd, env=cand["env"])

                entry = {
                    **res,
                    "label": cand["label"],
                    "peak_rss_mib": rss,
                    "load_before": lb,
                    "load_after": la,
                }
                runs.append(entry)
                print(
                    f"  {cand['label']} [{res['mode']}]: {res['median_wall_s']:.3f}s "
                    f"({res['outputs_per_s']:.1f} out/s, RSS {rss:.1f} MiB)"
                )

        # Record versions and verify 100% dimension parity against the primary Ferrisma run.
        ferr_ref = runs[0]
        ferr_dims = ferr_ref["dimensions"]
        for entry in runs:
            if entry["tool"] == "ferrisma":
                payload["versions"]["ferrisma"] = entry["version"]
            elif entry["tool"] == "sharp" and "sharp" not in payload["versions"]:
                payload["versions"]["sharp"] = entry["version"]
                payload["versions"]["libvips"] = entry["versions"].get("vips", "unknown")
                payload["versions"]["aom"] = entry["versions"].get("aom", "unknown")
                payload["versions"]["webp"] = entry["versions"].get("webp", "unknown")
            elif entry["tool"] == "napi-rs-image":
                payload["versions"]["napi_rs_image"] = entry["version"]
            elif entry["tool"] == "rust-diy":
                payload["versions"]["rust_diy"] = entry["version"]
            elif entry["tool"] == "magick-wasm":
                payload["versions"]["magick_wasm"] = entry["version"]
            entry["dimension_mismatches"] = (
                []
                if entry is ferr_ref
                else verify_dimension_parity(ferr_dims, entry["dimensions"])
            )

        payload["scenarios"][scenario] = {
            "input_dir": str(input_dir),
            "images": ferr_ref["images"],
            "outputs": ferr_ref["outputs"],
            "total_input_mp": ferr_ref["total_input_mp"],
            "runs": runs,
        }

    results_path = out_dir / "results.json"
    summary_path = out_dir / "summary.md"
    results_path.write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")
    summary_md = format_summary_markdown(payload)
    summary_path.write_text(summary_md + "\n", encoding="utf-8")

    print(f"\nWrote {results_path}")
    print(f"Wrote {summary_path}\n")
    print(summary_md)


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="Ferrisma vs. Sharp classic batch-processing benchmark suite."
    )
    sub = parser.add_subparsers(dest="command", required=True)

    p_fetch = sub.add_parser(
        "fetch-corpus",
        help="Download and SHA-256-verify external high-MP photos into a local cache (outside Git).",
    )
    p_fetch.add_argument(
        "--manifest",
        default=str(DEFAULT_EXTERNAL_MANIFEST),
        help="Path to external corpus manifest JSON",
    )
    p_fetch.add_argument(
        "--cache-dir",
        default="",
        help="Cache directory for downloaded photos (default: ~/.cache/ferrisma-bench-corpus)",
    )
    p_fetch.add_argument(
        "--mirror-base-url",
        default="",
        help="Optional mirror base URL (e.g. GitHub Release asset download URL) tried before upstream",
    )

    p_prep = sub.add_parser(
        "prepare",
        help="Build release Ferrisma batch_bench and generate deterministic starter corpora.",
    )
    p_prep.add_argument("out_dir", help="Benchmark workspace output directory")
    p_prep.add_argument(
        "--batch-count",
        type=int,
        default=24,
        help="Number of images in the mixed starter batch corpus (default: 24)",
    )
    p_prep.add_argument(
        "--fanout-count",
        type=int,
        default=4,
        help="Number of full-res photos in the responsive-fanout starter corpus (default: 4)",
    )
    p_prep.add_argument(
        "--external-corpus-dir",
        default="",
        help="Optional directory with verified high-MP photos fetched via fetch-corpus",
    )
    p_prep.add_argument(
        "--manifest",
        default=str(DEFAULT_EXTERNAL_MANIFEST),
        help="Manifest used to verify files inside --external-corpus-dir",
    )
    p_prep.add_argument(
        "--ferrisma-features",
        default="cli",
        help="Ferrisma Cargo feature set for batch_bench: 'cli' (default, includes AVIF) or 'no-avif'",
    )
    p_prep.add_argument(
        "--skip-build",
        action="store_true",
        help="Skip cargo build (when binary was built in an earlier CI step)",
    )
    p_prep.add_argument(
        "--skip-corpus",
        action="store_true",
        help="Skip starter corpus generation (when using an external --input-dir / assets repo)",
    )
    p_prep.add_argument(
        "--include-rust-diy",
        action="store_true",
        help="Also build the standalone Rust DIY comparator (image + fast_image_resize + webp + ravif)",
    )

    p_run = sub.add_parser(
        "run", help="Run batch benchmarks and write JSON + Markdown summary."
    )
    p_run.add_argument("out_dir", help="Benchmark workspace output directory")
    p_run.add_argument(
        "--input-dir",
        default="",
        help="Optional custom directory of images to benchmark across selected scenarios",
    )
    p_run.add_argument(
        "--fanout-input-dir",
        default="",
        help="Optional separate directory of full-res photos for responsive-fanout (e.g. ferrisma-assets/batch/high-mp)",
    )
    p_run.add_argument(
        "--scenarios",
        default=",".join(ALL_SCENARIOS),
        help=f"Comma-separated scenarios (default: {','.join(ALL_SCENARIOS)})",
    )
    p_run.add_argument(
        "--sharp-modes",
        default="parity,defaults",
        help="Comma-separated Sharp tracks: parity,defaults (default: parity,defaults)",
    )
    p_run.add_argument(
        "--io",
        choices=["memory", "disk"],
        default="memory",
        help="I/O mode: memory or disk (default: memory)",
    )
    p_run.add_argument(
        "--interleaved",
        action="store_true",
        help="Alternate Ferrisma and Sharp per repetition (recommended on GitHub CI to cancel drift)",
    )
    p_run.add_argument(
        "--include-node",
        action="store_true",
        help="Include Ferrisma Node.js (napi-rs) binding alongside native Rust and Sharp",
    )
    p_run.add_argument(
        "--include-napi-rs-image",
        action="store_true",
        help="Include @napi-rs/image comparator",
    )
    p_run.add_argument(
        "--include-rust-diy",
        action="store_true",
        help="Include standalone Rust DIY (image + fast_image_resize + webp + ravif) comparator",
    )
    p_run.add_argument(
        "--include-magick-wasm",
        action="store_true",
        help="Include @imagemagick/magick-wasm (ImageMagick 7 multi-worker) comparator",
    )
    p_run.add_argument("--threads", type=int, default=0, help="Ferrisma threads (0 = auto)")
    p_run.add_argument("--reps", type=int, default=3, help="Timed repetitions (default: 3)")
    p_run.add_argument("--warmup", type=int, default=1, help="Warmup passes (default: 1)")
    p_run.add_argument("--webp-quality", type=float, default=80.0)
    p_run.add_argument("--webp-method", type=int, default=4)
    p_run.add_argument("--ferrisma-avif-quality", type=int, default=60)
    p_run.add_argument("--ferrisma-avif-speed", type=int, default=6)
    p_run.add_argument("--sharp-avif-quality", type=int, default=50)
    p_run.add_argument("--sharp-avif-effort", type=int, default=4)
    p_run.add_argument("--avif-chroma", choices=["420", "444"], default="420")
    p_run.add_argument(
        "--keep-outputs",
        action="store_true",
        help="Write encoded outputs from the last repetition to OUT_DIR/outputs for inspection/scoring",
    )

    p_qual = sub.add_parser(
        "quality",
        help="Score kept Ferrisma vs. Sharp outputs with SSIMULACRA2 and Butteraugli.",
    )
    p_qual.add_argument("out_dir", help="Benchmark workspace directory containing outputs/")
    p_qual.add_argument(
        "--input-dir",
        default="",
        help="Original input directory used to generate outputs/ (default: OUT_DIR/corpus/mixed)",
    )
    p_qual.add_argument(
        "--scenarios",
        default="thumb-webp,resize-webp,thumb-avif",
        help="Comma-separated single-output scenarios to score (default: thumb-webp,resize-webp,thumb-avif)",
    )
    p_qual.add_argument(
        "--max-images",
        type=int,
        default=24,
        help="Maximum eligible sRGB images to score per scenario (0 = all, default: 24)",
    )
    return parser


def quality_match_binary() -> Path:
    exe = "ferrisma-quality-match.exe" if platform.system() == "Windows" else "ferrisma-quality-match"
    return REPO_ROOT / "scripts" / "bench" / "quality-match" / "target" / "release" / exe


def centered_cover_crop(src_w: int, src_h: int, dst_w: int, dst_h: int) -> tuple[int, int, int, int]:
    """Match Ferrisma/Sharp centered `fit: cover` integer crop rectangle."""
    lhs = src_w * dst_h
    rhs = src_h * dst_w
    if lhs > rhs:
        crop_w = max(1, min(src_w, int(round(src_h * dst_w / dst_h))))
        crop_h = src_h
    elif lhs < rhs:
        crop_w = src_w
        crop_h = max(1, min(src_h, int(round(src_w * dst_h / dst_w))))
    else:
        crop_w, crop_h = src_w, src_h
    x = (src_w - crop_w) // 2
    y = (src_h - crop_h) // 2
    return (x, y, crop_w, crop_h)


def format_quality_markdown(payload: dict) -> str:
    lines = [
        "# Ferrisma vs. Sharp Perceptual Quality Summary (SSIMULACRA2 & Butteraugli)",
        "",
        f"- **Timestamp (UTC):** `{payload['timestamp_utc']}`",
        f"- **Scored images:** `{payload['scored_images']}` (skipped non-sRGB/unsupported ICC: `{payload['skipped_images']}`)",
        "- **Reference:** Independent linear-light `f64` Lanczos3 (`scripts/bench/quality-match`)",
        "",
    ]
    for scenario, block in payload["scenarios"].items():
        lines.append(f"## Scenario: `{scenario}` (`{block['images']}` images)")
        lines.append("")
        lines.append(
            "| Config | Median SSIMULACRA2 | Mean SSIMULACRA2 | Median Butteraugli max | Median Butteraugli 3-norm | Total KiB |"
        )
        lines.append("| --- | ---: | ---: | ---: | ---: | ---: |")
        for cand in block["candidates"]:
            lines.append(
                f"| `{cand['label']}` | {cand['median_ssimulacra2']:.2f} | {cand['mean_ssimulacra2']:.2f} | "
                f"{cand['median_butteraugli_max']:.3f} | {cand['median_butteraugli_3norm']:.3f} | "
                f"{cand['total_bytes'] / 1024.0:.1f} |"
            )
        lines.append("")
    return "\n".join(lines)


def cmd_quality(args: argparse.Namespace) -> None:
    out_dir = Path(args.out_dir).resolve()
    qm_bin = quality_match_binary()
    if not qm_bin.exists():
        print("Building ferrisma-quality-match release binary...")
        subprocess.run(
            [
                "cargo",
                "build",
                "--release",
                "--locked",
                "--manifest-path",
                str(REPO_ROOT / "scripts" / "bench" / "quality-match" / "Cargo.toml"),
            ],
            cwd=REPO_ROOT,
            check=True,
        )

    node_modules = resolve_sharp_node_modules()
    s_env = sharp_env(node_modules)
    input_dir = Path(args.input_dir).resolve() if args.input_dir else (out_dir / "corpus" / "mixed")
    scenarios = [s.strip() for s in args.scenarios.split(",") if s.strip()]

    # Probe image dimensions, EXIF orientation, and ICC profile via Sharp so we
    # score only sRGB-compatible inputs (quality-match assumes sRGB primaries).
    probe_js = (
        "const fs=require('fs'),path=require('path'),sharp=require('sharp');"
        "(async()=>{"
        "const dir=process.argv[1];"
        "const files=fs.readdirSync(dir).filter(f=>/\\.(jpe?g|webp|avif)$/i.test(f)).sort();"
        "const out=[];"
        "for(const f of files){"
        "  const p=path.join(dir,f); const m=await sharp(p).metadata();"
        "  const orient=m.orientation||1; const swap=orient>=5&&orient<=8;"
        "  const uw=swap?m.height:m.width, uh=swap?m.width:m.height;"
        "  const iccDesc=m.icc?Buffer.from(m.icc).toString('latin1'):'';"
        "  const nonSrgb=Boolean(m.icc && !/srgb/i.test(iccDesc));"
        "  out.push({name:f,stem:path.parse(f).name,path:p,w:uw,h:uh,orient,hasAlpha:Boolean(m.hasAlpha),nonSrgb});"
        "}"
        "console.log(JSON.stringify(out));"
        "})();"
    )
    probe = subprocess.run(
        ["node", "-e", probe_js, str(input_dir)],
        env=s_env,
        capture_output=True,
        text=True,
        check=True,
    )
    entries = json.loads(probe.stdout)
    eligible = []
    skipped = 0
    for e in entries:
        if e["nonSrgb"] or e["hasAlpha"] or e["orient"] not in (1, 3, 6, 8):
            skipped += 1
            continue
        eligible.append(e)
    if args.max_images > 0:
        eligible = eligible[: args.max_images]
    if not eligible:
        raise RuntimeError(f"No sRGB opaque images eligible for quality scoring in {input_dir}")

    ref_root = out_dir / "quality_refs"
    ref_root.mkdir(parents=True, exist_ok=True)
    payload = {
        "timestamp_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "input_dir": str(input_dir),
        "scored_images": len(eligible),
        "skipped_images": skipped,
        "scenarios": {},
    }

    for scenario in scenarios:
        ext = "avif" if scenario == "thumb-avif" else "webp"
        scen_out = out_dir / "outputs" / scenario
        if not scen_out.exists():
            raise RuntimeError(
                f"Outputs not found at {scen_out}. Run 'run --keep-outputs' first."
            )
        cand_dirs = [
            ("ferrisma (parity)", scen_out / "ferrisma"),
            ("sharp parity", scen_out / "sharp_parity_default_4xauto"),
            ("sharp defaults", scen_out / "sharp_defaults_default_4xauto"),
        ]
        present = [(lbl, d) for lbl, d in cand_dirs if d.exists()]
        if not present:
            raise RuntimeError(f"No candidate output folders found under {scen_out}")

        ref_dir = ref_root / scenario
        ref_dir.mkdir(parents=True, exist_ok=True)
        scores_by_cand: dict[str, list[tuple[int, float, float, float]]] = {
            lbl: [] for lbl, _ in present
        }

        for e in eligible:
            spec = f"{e['path']}#{e['orient']}" if e["orient"] != 1 else e["path"]
            ref_path = ref_dir / f"{e['stem']}.ref"
            if not ref_path.exists():
                if scenario in ("thumb-webp", "thumb-avif"):
                    cx, cy, cw, ch = centered_cover_crop(e["w"], e["h"], 400, 400)
                    cmd = [
                        str(qm_bin),
                        "ref-crop",
                        spec,
                        str(cx),
                        str(cy),
                        str(cw),
                        str(ch),
                        "400",
                        "400",
                        str(ref_path),
                    ]
                elif scenario == "resize-webp":
                    if e["w"] <= 1200:
                        dst_w, dst_h = e["w"], e["h"]
                    else:
                        dst_w = 1200
                        dst_h = max(1, int(round(e["h"] * 1200.0 / e["w"])))
                    cmd = [str(qm_bin), "ref", spec, str(dst_w), str(dst_h), str(ref_path)]
                else:
                    raise RuntimeError(f"Unsupported scenario for quality scoring: {scenario}")
                subprocess.run(cmd, capture_output=True, text=True, check=True)

            cand_files = [str(d / f"{e['stem']}.{ext}") for _, d in present]
            res = subprocess.run(
                [str(qm_bin), "score-both", str(ref_path), *cand_files],
                capture_output=True,
                text=True,
                check=True,
            )
            for (lbl, _), line in zip(present, res.stdout.strip().splitlines()):
                parts = line.split("\t")
                scores_by_cand[lbl].append(
                    (int(parts[1]), float(parts[2]), float(parts[3]), float(parts[4]))
                )

        cand_summary = []
        for lbl, _ in present:
            rows = scores_by_cand[lbl]
            cand_summary.append(
                {
                    "label": lbl,
                    "images": len(rows),
                    "total_bytes": sum(r[0] for r in rows),
                    "median_ssimulacra2": round(statistics.median(r[1] for r in rows), 3),
                    "mean_ssimulacra2": round(statistics.mean(r[1] for r in rows), 3),
                    "median_butteraugli_max": round(statistics.median(r[2] for r in rows), 4),
                    "median_butteraugli_3norm": round(statistics.median(r[3] for r in rows), 4),
                }
            )
        payload["scenarios"][scenario] = {
            "images": len(eligible),
            "candidates": cand_summary,
        }

    md = format_quality_markdown(payload)
    (out_dir / "quality.json").write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")
    (out_dir / "quality.md").write_text(md, encoding="utf-8")
    print(md)


def main() -> int:
    parser = build_parser()
    args = parser.parse_args()
    if args.command == "fetch-corpus":
        cmd_fetch_corpus(args)
    elif args.command == "prepare":
        cmd_prepare(args)
    elif args.command == "run":
        cmd_run(args)
    elif args.command == "quality":
        cmd_quality(args)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
