#!/usr/bin/env python3
"""Build crisp 1200x800 visual calibration specimens for the Ferrisma homepage.

Encodes 5 distinct-style 1200x800 reference scenes across:
  - Ferrisma's built-in AVIF, WebP, and JPEG XL encoders (Low, Medium, High, Lossless)
  - Classical JPEG via libjpeg-turbo (`cjpeg`) at matching SSIMULACRA 2 tiers (+ q=98 4:4:4)

Scores every output with `scripts/bench/quality-match` (`ssimulacra2 0.5.1`) and
writes both the public image assets (`homepage/public/calibration/`) and
`homepage/app/calibration-data.generated.ts`.
"""
from __future__ import annotations

import concurrent.futures
import json
import os
import re
import shutil
import statistics
import subprocess
import sys
import tempfile
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parent.parent.parent
FERRISMA_BIN = ROOT / "target" / "release" / "ferrisma"
QM_BIN = ROOT / "scripts" / "bench" / "quality-match" / "target" / "release" / "ferrisma-quality-match"
UI_RENDERER = ROOT / "homepage" / "scripts" / "render-ui-specimen.mjs"
BENCH_JSON = ROOT / "docs" / "benchmarks" / "quality-calibration-2026-12-08.json"
PUB_DIR = ROOT / "homepage" / "public" / "calibration"
TS_OUT = ROOT / "homepage" / "app" / "calibration-data.generated.ts"

WIDTH = 1200
HEIGHT = 800

# Classical libjpeg-turbo JPEG settings matched to the same SSIMULACRA 2 bands
# (Low ~60, Medium ~75, High ~85) across these 5 scenes; Lossless uses q=98 4:4:4
# near-lossless because standard web JPEG has no lossless mode.
JPEG_SWEEP = [30, 42, 54, 66, 76, 84, 90, 95]
AVIF_420_SWEEP = [24, 34, 43, 50, 60, 70, 82]
AVIF_444_SWEEP = [30, 42, 52, 62, 70, 82]
WEBP_SWEEP = [26, 40, 47, 62, 78, 86, 93]
JXL_SWEEP = [2.9, 2.5, 2.33, 2.0, 1.7, 1.2, 0.75, 0.4]


def run(cmd: list[str]) -> str:
    res = subprocess.run(cmd, check=True, capture_output=True, text=True)
    return res.stdout


def webp_to_png(src_webp: Path, dst_png: Path) -> None:
    subprocess.run(
        ["ffmpeg", "-y", "-loglevel", "error", "-i", str(src_webp), str(dst_png)],
        check=True,
    )


def score_file(ref_file: Path, candidate: Path, work_dir: Path) -> float:
    target = candidate
    tmp_png: Path | None = None
    tmp_webp: Path | None = None
    if candidate.suffix == ".webp":
        tmp_png = work_dir / f"score-{candidate.stem}-{os.getpid()}-{id(candidate)}.png"
        webp_to_png(candidate, tmp_png)
        target = tmp_png
    elif candidate.suffix == ".jxl":
        tmp_webp = work_dir / f"score-{candidate.stem}-{os.getpid()}-{id(candidate)}.webp"
        tmp_png = work_dir / f"score-{candidate.stem}-{os.getpid()}-{id(candidate)}.png"
        encode_ferrisma(candidate, tmp_webp, ["--webp-lossless", "--webp-level=1"])
        webp_to_png(tmp_webp, tmp_png)
        target = tmp_png
    try:
        out = run([str(QM_BIN), "score", str(ref_file), str(target)])
    finally:
        if tmp_png and tmp_png.exists():
            tmp_png.unlink()
        if tmp_webp and tmp_webp.exists():
            tmp_webp.unlink()
    m = re.search(r"(-?\d+(?:\.\d+)?)\s*$", out.strip())
    if not m:
        raise RuntimeError(f"Could not parse quality-match score from: {out!r}")
    return float(m.group(1))


def encode_ferrisma(src_webp: Path, dst: Path, extra_args: list[str], color_flag: str = "--use-rendered-icc") -> None:
    cmd = [
        str(FERRISMA_BIN),
        str(src_webp),
        str(dst),
        str(WIDTH),
        str(HEIGHT),
        color_flag,
        "--encoder-threads=2",
        *extra_args,
    ]
    subprocess.run(cmd, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)


def encode_cjpeg(src_ppm: Path, dst: Path, quality: int, chroma_444: bool = False) -> None:
    cmd = [
        "cjpeg",
        "-quality",
        str(quality),
        "-optimize",
        "-progressive",
    ]
    if chroma_444:
        cmd += ["-sample", "1x1"]
    cmd += ["-outfile", str(dst), str(src_ppm)]
    subprocess.run(cmd, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)


def png_to_ppm(src_png: Path, dst_ppm: Path) -> None:
    subprocess.run(
        ["ffmpeg", "-y", "-loglevel", "error", "-i", str(src_png), str(dst_ppm)],
        check=True,
    )


def png_to_lossless_webp(src_png: Path, dst_webp: Path) -> None:
    subprocess.run(
        ["cwebp", "-quiet", "-lossless", "-z", "6", str(src_png), "-o", str(dst_webp)],
        check=True,
    )


def prepare_scene_originals(
    specs: list[dict[str, Any]],
    work_dir: Path,
) -> list[dict[str, Any]]:
    prepared: list[dict[str, Any]] = []
    for spec in specs:
        sid = spec["id"]
        orig_webp = PUB_DIR / f"{sid}-original.webp"
        ref_png = work_dir / f"{sid}-ref.png"
        ref_bin = work_dir / f"{sid}.ref"
        src_ppm = work_dir / f"{sid}.ppm"

        if spec["kind"] == "ui":
            run(["node", str(UI_RENDERER), str(ref_png)])
            raw_webp = work_dir / f"{sid}-raw.webp"
            png_to_lossless_webp(ref_png, raw_webp)
            encode_ferrisma(
                raw_webp,
                orig_webp,
                ["--webp-lossless", "--webp-level=6"],
                color_flag="--assume-srgb",
            )
        else:
            src_img = Path(spec["source"])
            if not src_img.exists():
                raise FileNotFoundError(f"Missing specimen source: {src_img}")
            # Resize cleanly in linear light using Ferrisma's Lanczos3 cover resize
            # directly into a lossless WebP reference (bit-identical sRGB pixels).
            subprocess.run(
                [
                    str(FERRISMA_BIN),
                    str(src_img),
                    str(orig_webp),
                    str(WIDTH),
                    str(HEIGHT),
                    "--fit=cover",
                    "--assume-srgb",
                    "--webp-lossless",
                    "--webp-level=6",
                    "--encoder-threads=2",
                ],
                check=True,
                stdout=subprocess.DEVNULL,
            )
            webp_to_png(orig_webp, ref_png)

        run([str(QM_BIN), "ref", str(ref_png), str(WIDTH), str(HEIGHT), str(ref_bin)])
        png_to_ppm(ref_png, src_ppm)

        prepared.append({
            **spec,
            "orig_webp": orig_webp,
            "ref_png": ref_png,
            "ref_bin": ref_bin,
            "src_ppm": src_ppm,
            "original_png_bytes": ref_png.stat().st_size,
            "original_webp_bytes": orig_webp.stat().st_size,
        })
        print(
            f"Prepared {sid}: {WIDTH}x{HEIGHT} "
            f"(PNG {ref_png.stat().st_size // 1024} KB, lossless WebP {orig_webp.stat().st_size // 1024} KB)"
        )
    return prepared


def calibrate_jpeg_tiers(scenes: list[dict[str, Any]], work_dir: Path) -> dict[str, int]:
    """Find median cjpeg quality hitting SSIMULACRA 2 = 60, 75, 85 across the 5 scenes."""
    targets = {"low": 60.0, "medium": 75.0, "high": 85.0}
    per_scene_knobs: dict[str, list[float]] = {k: [] for k in targets}
    for s in scenes:
        pts: list[tuple[int, float]] = []
        for q in JPEG_SWEEP:
            out = work_dir / f"cal-jpg-{s['id']}-q{q}.jpg"
            encode_cjpeg(s["src_ppm"], out, q, chroma_444=False)
            sc = score_file(s["ref_bin"], out, work_dir)
            pts.append((q, sc))
        pts.sort(key=lambda x: x[0])
        for band, tgt in targets.items():
            # Linear interpolation for target crossing
            chosen = float(pts[-1][0])
            for (q0, s0), (q1, s1) in zip(pts, pts[1:]):
                if s0 <= tgt <= s1 and s1 > s0:
                    frac = (tgt - s0) / (s1 - s0)
                    chosen = q0 + frac * (q1 - q0)
                    break
            else:
                if pts[0][1] >= tgt:
                    chosen = float(pts[0][0])
            per_scene_knobs[band].append(chosen)

    result = {band: int(round(statistics.median(vals))) for band, vals in per_scene_knobs.items()}
    print("Calibrated classical JPEG qualities (4:2:0):", result)
    return result


def encode_all_specimens(
    scenes: list[dict[str, Any]],
    table: dict[str, Any],
    jpeg_table: dict[str, int],
    work_dir: Path,
) -> list[dict[str, Any]]:
    tasks: list[tuple[str, str, str, Any]] = []

    def build_one(scene: dict[str, Any], level: str, fmt: str) -> tuple[str, str, str, dict[str, Any]]:
        sid = scene["id"]
        src_webp = scene["orig_webp"]
        ref_bin = scene["ref_bin"]

        if fmt == "avif":
            cfg = table["avif"][level]
            q = cfg["1x"]
            chroma = cfg["chroma"]
            speed = cfg["speed"]
            dst = PUB_DIR / f"{sid}-{level}.avif"
            extra = [f"--avif-quality={q}", f"--avif-speed={speed}", f"--avif-chroma={chroma}"]
            encode_ferrisma(src_webp, dst, extra)
            sc = score_file(ref_bin, dst, work_dir)
            setting = (
                f"q={q}, 4:4:4 lossless, speed {speed}"
                if level == "lossless"
                else f"q={q}, {chroma[0]}:{chroma[1]}:{chroma[2]}, speed {speed}"
            )
            return sid, level, fmt, {
                "src": f"/calibration/{dst.name}",
                "bytes": dst.stat().st_size,
                "ssimulacra2": round(sc, 1),
                "setting": setting,
            }

        if fmt == "webp":
            if level == "lossless":
                tmp_webp = work_dir / f"{sid}-lossless.webp"
                encode_ferrisma(src_webp, tmp_webp, ["--webp-lossless", f"--webp-level={table['webp']['lossless']['level']}"])
                sc = score_file(ref_bin, tmp_webp, work_dir)
                setting = f"VP8L lossless (level {table['webp']['lossless']['level']})"
                # Bit-identical to the lossless original; reuse its URL to avoid duplicate assets.
                return sid, level, fmt, {
                    "src": f"/calibration/{sid}-original.webp",
                    "bytes": tmp_webp.stat().st_size,
                    "ssimulacra2": round(sc, 1),
                    "setting": setting,
                }
            dst = PUB_DIR / f"{sid}-{level}.webp"
            q = table["webp"][level]["1x"]
            m = table["webp"][level]["method"]
            encode_ferrisma(src_webp, dst, [f"--webp-quality={q}", f"--webp-method={m}"])
            sc = score_file(ref_bin, dst, work_dir)
            setting = f"q={q}, 4:2:0, method {m}"
            return sid, level, fmt, {
                "src": f"/calibration/{dst.name}",
                "bytes": dst.stat().st_size,
                "ssimulacra2": round(sc, 1),
                "setting": setting,
            }

        if fmt == "jxl":
            tmp_jxl = work_dir / f"{sid}-{level}.jxl"
            if level == "lossless":
                encode_ferrisma(src_webp, tmp_jxl, ["--jxl-lossless"])
                sc = score_file(ref_bin, tmp_jxl, work_dir)
                setting = f"Modular lossless (effort {table['jxl']['lossless']['effort']})"
                # Bit-identical to the lossless original; reuse its URL while reporting exact .jxl bytes.
                return sid, level, fmt, {
                    "src": f"/calibration/{sid}-original.webp",
                    "bytes": tmp_jxl.stat().st_size,
                    "ssimulacra2": round(sc, 1),
                    "setting": setting,
                }
            preview_webp = PUB_DIR / f"{sid}-{level}-jxl-preview.webp"
            d = table["jxl"][level]["1x"]
            encode_ferrisma(src_webp, tmp_jxl, [f"--jxl-distance={d}"])
            setting = f"VarDCT distance {d:.2f} (XYB)"
            # Decode exact JXL output via Ferrisma into a lossless WebP browser preview
            # (mathematically bit-identical to the decoded JXL pixels).
            encode_ferrisma(tmp_jxl, preview_webp, ["--webp-lossless", "--webp-level=6"])
            sc = score_file(ref_bin, preview_webp, work_dir)
            return sid, level, fmt, {
                "src": f"/calibration/{preview_webp.name}",
                "bytes": tmp_jxl.stat().st_size,
                "ssimulacra2": round(sc, 1),
                "setting": setting,
            }

        if fmt == "jpeg":
            dst = PUB_DIR / f"{sid}-{level}.jpg"
            if level == "lossless":
                encode_cjpeg(scene["src_ppm"], dst, quality=98, chroma_444=True)
                sc = score_file(ref_bin, dst, work_dir)
                setting = "q=98, 4:4:4 (near-lossless; no web lossless JPEG)"
            else:
                q = jpeg_table[level]
                encode_cjpeg(scene["src_ppm"], dst, quality=q, chroma_444=False)
                sc = score_file(ref_bin, dst, work_dir)
                setting = f"libjpeg-turbo q={q}, 4:2:0 progressive"
            return sid, level, fmt, {
                "src": f"/calibration/{dst.name}",
                "bytes": dst.stat().st_size,
                "ssimulacra2": round(sc, 1),
                "setting": setting,
            }

        raise ValueError(f"Unknown format: {fmt}")

    levels = ("low", "medium", "high", "lossless")
    formats = ("jpeg", "webp", "avif", "jxl")
    jobs = [(s, lv, fmt) for s in scenes for lv in levels for fmt in formats]

    results_map: dict[tuple[str, str, str], dict[str, Any]] = {}
    workers = max(2, min(8, os.cpu_count() or 4))
    with concurrent.futures.ThreadPoolExecutor(max_workers=workers) as ex:
        futs = [ex.submit(build_one, s, lv, fmt) for s, lv, fmt in jobs]
        for fut in concurrent.futures.as_completed(futs):
            sid, lv, fmt, info = fut.result()
            results_map[(sid, lv, fmt)] = info
            print(f"  {sid:20s} {lv:8s} {fmt:4s} -> {info['bytes']/1024:6.1f} KB  S2={info['ssimulacra2']:5.1f}")

    scenes_data: list[dict[str, Any]] = []
    for s in scenes:
        sid = s["id"]
        lv_data: dict[str, Any] = {}
        for lv in levels:
            lv_data[lv] = {fmt: results_map[(sid, lv, fmt)] for fmt in formats}
        scenes_data.append({
            "id": sid,
            "title": s["title"],
            "style": s["style"],
            "class": s["class"],
            "note": s["note"],
            "width": WIDTH,
            "height": HEIGHT,
            "focus": s["focus"],
            "originalSrc": f"/calibration/{sid}-original.webp",
            "originalBytes": s["original_png_bytes"],
            "originalWebpBytes": s["original_webp_bytes"],
            "levels": lv_data,
        })
    return scenes_data


def measure_specimen_curves(scenes: list[dict[str, Any]], work_dir: Path) -> dict[str, list[dict[str, Any]]]:
    """Measure median rate-distortion curves across the 5 crisp 1200x800 scenes, including JPEG."""
    sweeps: dict[str, list[Any]] = {
        "jpeg": JPEG_SWEEP,
        "webp": WEBP_SWEEP,
        "avif_420": AVIF_420_SWEEP,
        "avif_444": AVIF_444_SWEEP,
        "jxl": JXL_SWEEP,
    }

    def measure_one(scene: dict[str, Any], enc: str, knob: Any) -> tuple[str, Any, int, float]:
        sid = scene["id"]
        if enc == "jpeg":
            out = work_dir / f"rd-{sid}-jpg-{knob}.jpg"
            encode_cjpeg(scene["src_ppm"], out, int(knob), chroma_444=False)
        elif enc == "webp":
            out = work_dir / f"rd-{sid}-webp-{knob}.webp"
            encode_ferrisma(scene["orig_webp"], out, [f"--webp-quality={knob}"])
        elif enc == "avif_420":
            out = work_dir / f"rd-{sid}-avif420-{knob}.avif"
            encode_ferrisma(scene["orig_webp"], out, [f"--avif-quality={knob}", "--avif-speed=6", "--avif-chroma=420"])
        elif enc == "avif_444":
            out = work_dir / f"rd-{sid}-avif444-{knob}.avif"
            encode_ferrisma(scene["orig_webp"], out, [f"--avif-quality={knob}", "--avif-speed=6", "--avif-chroma=444"])
        elif enc == "jxl":
            out = work_dir / f"rd-{sid}-jxl-{knob}.jxl"
            encode_ferrisma(scene["orig_webp"], out, [f"--jxl-distance={knob}"])
        else:
            raise ValueError(enc)
        sc = score_file(scene["ref_bin"], out, work_dir)
        return enc, knob, out.stat().st_size, sc

    jobs = [(s, enc, k) for enc, ks in sweeps.items() for k in ks for s in scenes]
    grouped: dict[tuple[str, Any], list[tuple[int, float]]] = {}
    workers = max(2, min(8, os.cpu_count() or 4))
    with concurrent.futures.ThreadPoolExecutor(max_workers=workers) as ex:
        futs = [ex.submit(measure_one, s, enc, k) for s, enc, k in jobs]
        for fut in concurrent.futures.as_completed(futs):
            enc, knob, nbytes, sc = fut.result()
            grouped.setdefault((enc, knob), []).append((nbytes, sc))

    curves: dict[str, list[dict[str, Any]]] = {}
    for enc, ks in sweeps.items():
        pts = []
        for k in ks:
            rows = grouped[(enc, k)]
            pts.append({
                "knob": k,
                "medianBytes": round(statistics.median(b for b, _ in rows)),
                "medianScore": round(statistics.median(s for _, s in rows), 1),
                "minScore": round(min(s for _, s in rows), 1),
                "maxScore": round(max(s for _, s in rows), 1),
            })
        pts.sort(key=lambda p: p["medianBytes"])
        curves[enc] = pts
    return curves


def main() -> int:
    if len(sys.argv) < 5:
        print(
            "usage: build-specimens.py <wildlife.jpg> <portrait.jpg> <architecture.jpg> <landscape.jpg>",
            file=sys.stderr,
        )
        return 2

    wildlife_src, portrait_src, arch_src, landscape_src = sys.argv[1:5]

    bench = json.loads(BENCH_JSON.read_text(encoding="utf-8"))
    table = bench["recommended_table"]

    # Clean out previous calibration assets
    if PUB_DIR.exists():
        for old in PUB_DIR.iterdir():
            if old.is_file():
                old.unlink()
    PUB_DIR.mkdir(parents=True, exist_ok=True)

    specs = [
        {
            "id": "wildlife-macro",
            "title": "Wildlife macro",
            "style": "Macro plumage & fine detail",
            "class": "photo",
            "source": wildlife_src,
            "kind": "photo",
            "note": "Razor-sharp macaw feathers, facial skin texture, and vivid red/blue transitions against bokeh — exposes fine-detail smoothing and red-chroma bleed.",
            "focus": {"x": 62, "y": 36, "label": "Eye & feather barbules"},
        },
        {
            "id": "editorial-portrait",
            "title": "Editorial portrait",
            "style": "Natural skin, hair & knit fabric",
            "class": "skin",
            "source": portrait_src,
            "kind": "photo",
            "note": "Window-lit portrait with pores, freckles, backlit flyaway hair, and woven knit texture — reveals waxy skin smoothing and dark-backdrop blocking.",
            "focus": {"x": 62, "y": 38, "label": "Eyes, skin pores & hair"},
        },
        {
            "id": "architecture-detail",
            "title": "Architecture & foliage",
            "style": "High-contrast geometry & masonry",
            "class": "photo",
            "source": arch_src,
            "kind": "photo",
            "note": "Sunlit brick mortar, wrought-iron railings, dark steel mullions, clear blue sky, and crisp tree leaves — exposes DCT blocking and edge ringing.",
            "focus": {"x": 54, "y": 42, "label": "Brickwork, iron & mullions"},
        },
        {
            "id": "twilight-landscape",
            "title": "Twilight landscape",
            "style": "Smooth gradients & water reflection",
            "class": "gradients",
            "source": landscape_src,
            "kind": "photo",
            "note": "Deep indigo-to-amber twilight sky and mirror lake ripples — reveals 8-bit quantization banding and subtle sky posterization.",
            "focus": {"x": 52, "y": 34, "label": "Sky gradient & ridge"},
        },
        {
            "id": "ui-typography",
            "title": "UI & typography",
            "style": "Crisp vector graphics & colored text",
            "class": "text",
            "source": "",
            "kind": "ui",
            "note": "Pixel-sharp analytics UI, 1px hairlines, and red/cyan syntax on dark navy — dramatically exposes 4:2:0 chroma bleed vs AVIF 4:4:4 and JPEG XL XYB.",
            "focus": {"x": 74, "y": 34, "label": "Red/cyan text on dark UI"},
        },
    ]

    with tempfile.TemporaryDirectory(prefix="ferrisma-specimens-") as tmp:
        work_dir = Path(tmp)
        scenes = prepare_scene_originals(specs, work_dir)
        jpeg_table = calibrate_jpeg_tiers(scenes, work_dir)
        scenes_data = encode_all_specimens(scenes, table, jpeg_table, work_dir)
        specimen_curves = measure_specimen_curves(scenes, work_dir)

    ts_payload = {
        "measuredDate": bench["date"],
        "corpusCount": len(bench["corpus"]),
        "specimenCount": len(scenes_data),
        "specimenDimensions": {"width": WIDTH, "height": HEIGHT},
        "classes": ["photo", "skin", "graphics", "text", "gradients"],
        "recommendedTable": table,
        "jpegBaselineTable": {
            "low": jpeg_table["low"],
            "medium": jpeg_table["medium"],
            "high": jpeg_table["high"],
            "nearLossless": 98,
        },
        "summary1x": bench["summary_1x"],
        "densitySummary": bench["density_summary"],
        "curves": specimen_curves,
        "scenes": scenes_data,
    }

    ts_content = (
        "/*\n"
        " * Generated by `homepage/scripts/build-specimens.py` from `docs/benchmarks/quality-calibration-2026-12-08.json`\n"
        " * and the 5 crisp 1200x800 visual specimens (Ferrisma AVIF/WebP/JXL + libjpeg-turbo JPEG baseline).\n"
        " * Do not hand-edit: re-run the generator when an encoder port or specimen set changes.\n"
        " */\n\n"
        f"export const CALIBRATION_DATA = {json.dumps(ts_payload, indent=2)} as const;\n"
    )
    TS_OUT.write_text(ts_content, encoding="utf-8")
    total_bytes = sum(p.stat().st_size for p in PUB_DIR.iterdir() if p.is_file())
    print(f"\nWrote {TS_OUT} and {len(list(PUB_DIR.iterdir()))} assets ({total_bytes / (1024*1024):.2f} MiB) in {PUB_DIR}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
