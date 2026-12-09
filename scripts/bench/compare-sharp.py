#!/usr/bin/env python3
"""Quality-matched Ferrisma versus Sharp comparison (M2 work package 0).

Usage: python3 -I scripts/bench/compare-sharp.py PHASE OUT_DIR
PHASE is prepare, ceiling, match, time, batch, stages, sweepmatch, sweep,
icc-check or all. See docs/benchmarks/M2-sharp-comparison.md and
docs/benchmarks/corpus-and-comparison.md for the method.

Ferrisma encodes AVIF with its only encoder, the workspace libavif/AOM writer
(report `encoder=libavif/aom`; `libavif-rs/aom` before 2026-11-16). The rav1e-versus-libavif phases
(encoder-match, encoder-check, encoder-time) were retired with rav1e on
2026-11-15; their record is docs/benchmarks/encoder-adoption.md and
docs/benchmarks/M2-avif-encoder-default-evidence-2026-11-12.md.

Environment:
  BENCH_SHARP_NODE_MODULES  node_modules directory containing sharp (required when sharp is in COMPARE_TOOLS)
  COMPARE_TOOLS             comma-separated comparators: ferrisma,sharp,vips,avifenc (default: ferrisma,sharp)
  COMPARE_RETAIN_REJECTED   set to 1 to retain rejected/unbracketed/unavailable cells in rejected-cells.json
                            instead of aborting before timing valid lanes (tolerances are never widened)
  COMPARE_LIBAVIF_DATA      libavif tests/data (default: imported local fixtures)
  COMPARE_LIBJXL_DATA       libjxl decode-test (default: imported local fixtures)
  COMPARE_REPO              Ferrisma checkout to build and measure (default:
                            the checkout containing this script)
  COMPARE_RUNS              timed runs per measurement (default 10)
  COMPARE_MAX_LOAD          wait until the 1-minute load average is below
                            this before every timing run (default 4)

Only `time`, `batch`, `stages` and `sweep` measure time;
matching produces bytes, SSIMULACRA2, and Butteraugli (max + 3-norm) scores without timing them.
"""

import csv
import hashlib
import math
import json
import platform
import re
import shlex
import shutil
import os
import statistics
import subprocess
import sys
import time
from pathlib import Path

BENCH = Path(__file__).resolve().parent
# The Ferrisma checkout whose CLI is measured; defaults to this script's.
REPO = Path(os.environ.get("COMPARE_REPO", BENCH.parents[1])).resolve()


def resolve_target(path, repo):
    path = Path(path)
    return (path if path.is_absolute() else repo / path).resolve()


TARGET_PATH = Path(os.environ.get("CARGO_TARGET_DIR", REPO / "target"))
TARGET = resolve_target(TARGET_PATH, REPO)
if "CARGO_TARGET_DIR" in os.environ:
    os.environ["CARGO_TARGET_DIR"] = str(TARGET)
FERRISMA = TARGET / "release" / "ferrisma"
BATCH = TARGET / "release" / "examples" / "batch"
QM_DIR = BENCH / "quality-match"
QM_TARGET = TARGET if "CARGO_TARGET_DIR" in os.environ else QM_DIR / "target"
QM = QM_TARGET / "release" / "ferrisma-quality-match"
SHARP_AVIF = BENCH / "sharp-avif.cjs"
SHARP_BATCH = BENCH / "sharp-batch.cjs"
VIPS_AVIF = BENCH / "vips-avif.sh"
AVIFENC_REF = BENCH / "avifenc-ref.sh"

# name, source file in the corpus, Ferrisma profile flag, Sharp ICC mode,
# output width, height, EXIF orientation (for the zune-jpeg reference).
IMAGES = [
    ("dog", "dog.jpg", "--use-rendered-icc", "ignore", 1600, 2133, 6),
    ("flower", "flower.jpg", "--assume-srgb", "convert", 1600, 1067, 1),
    ("kodim03", "kodim03.jpg", "--assume-srgb", "convert", 512, 341, 1),
    ("kodim23", "kodim23.jpg", "--assume-srgb", "convert", 512, 341, 1),
]
IMAGE_SET = os.environ.get("COMPARE_IMAGE_SET", "default")
LARGE_CROPS = {"beach-24": "1752,1168,6000,4000", "beach-48": "752,168,8000,6000"}

# Explicit separation of scene, input file, crop, and color-profile identities
# so crop lanes derived from a larger original are never conflated with
# independent photographs or proof of partial decoding (issue #61).
IMAGE_META = {
    "dog": {
        "scene_id": "libavif-dog",
        "input_id": "dog-12.2mp-jpeg-exif6-srgb-icc",
        "crop_id": "full",
        "crop_rect": None,
        "color_profile": "srgb-icc",
        "independent_input_photo": True,
        "derived_from_full_input": False,
        "proves_partial_decode": False,
    },
    "flower": {
        "scene_id": "libjxl-flower",
        "input_id": "flower-3.4mp-jpeg-untagged",
        "crop_id": "full",
        "crop_rect": None,
        "color_profile": "none-assume-srgb",
        "independent_input_photo": True,
        "derived_from_full_input": False,
        "proves_partial_decode": False,
    },
    "kodim03": {
        "scene_id": "kodak-kodim03",
        "input_id": "kodim03-0.39mp-jpeg-q95-from-y4m",
        "crop_id": "full",
        "crop_rect": None,
        "color_profile": "none-assume-srgb",
        "independent_input_photo": True,
        "derived_from_full_input": False,
        "proves_partial_decode": False,
    },
    "kodim23": {
        "scene_id": "kodak-kodim23",
        "input_id": "kodim23-0.39mp-jpeg-q95-from-y4m",
        "crop_id": "full",
        "crop_rect": None,
        "color_profile": "none-assume-srgb",
        "independent_input_photo": True,
        "derived_from_full_input": False,
        "proves_partial_decode": False,
    },
    "mountain": {
        "scene_id": "wikimedia-mountain-he-huan",
        "input_id": "mountain-24mp-jpeg-untagged",
        "crop_id": "full",
        "crop_rect": None,
        "color_profile": "none-assume-srgb",
        "independent_input_photo": True,
        "derived_from_full_input": False,
        "proves_partial_decode": False,
    },
    "deer": {
        "scene_id": "wikimedia-deer-koneswaram",
        "input_id": "deer-24mp-jpeg-untagged",
        "crop_id": "full",
        "crop_rect": None,
        "color_profile": "none-assume-srgb",
        "independent_input_photo": True,
        "derived_from_full_input": False,
        "proves_partial_decode": False,
    },
    "elcito": {
        "scene_id": "wikimedia-veduta-elcito",
        "input_id": "elcito-42.2mp-jpeg-untagged",
        "crop_id": "full",
        "crop_rect": None,
        "color_profile": "none-assume-srgb",
        "independent_input_photo": True,
        "derived_from_full_input": False,
        "proves_partial_decode": False,
    },
    "beach": {
        "scene_id": "wikimedia-beach-volleyball-sunset",
        "input_id": "beach-60.2mp-jpeg-srgb-icc",
        "crop_id": "full",
        "crop_rect": None,
        "color_profile": "srgb-icc",
        "independent_input_photo": True,
        "derived_from_full_input": False,
        "proves_partial_decode": False,
    },
    "beach-24": {
        "scene_id": "wikimedia-beach-volleyball-sunset",
        "input_id": "beach-60.2mp-jpeg-srgb-icc",
        "crop_id": "center-6000x4000-24mp",
        "crop_rect": [1752, 1168, 6000, 4000],
        "color_profile": "srgb-icc",
        "independent_input_photo": False,
        "derived_from_full_input": True,
        "proves_partial_decode": False,
    },
    "beach-48": {
        "scene_id": "wikimedia-beach-volleyball-sunset",
        "input_id": "beach-60.2mp-jpeg-srgb-icc",
        "crop_id": "center-8000x6000-48mp",
        "crop_rect": [752, 168, 8000, 6000],
        "color_profile": "srgb-icc",
        "independent_input_photo": False,
        "derived_from_full_input": True,
        "proves_partial_decode": False,
    },
}

if IMAGE_SET in ("dog", "flower", "kodim03", "kodim23"):
    IMAGES = [image for image in IMAGES if image[0] == IMAGE_SET]
elif IMAGE_SET in ("mountain", "deer", "elcito"):
    # Verified bytes for mountain, deer, and elcito carry EXIF ColorSpace sRGB
    # with no embedded APP2 ICC_PROFILE marker; all three use --assume-srgb.
    IMAGES = [(IMAGE_SET, f"{IMAGE_SET}.jpg", "--assume-srgb", "convert", 1600, 1067, 1)]
elif IMAGE_SET != "default":
    if IMAGE_SET not in ("beach", *LARGE_CROPS):
        sys.exit(f"unknown COMPARE_IMAGE_SET: {IMAGE_SET}")
    height = 1200 if IMAGE_SET == "beach-48" else 1067
    IMAGES = [(IMAGE_SET, "beach.jpg", "--use-rendered-icc", "ignore", 1600, height, 1)]
SMALL = (320, 213)
QUALITY_RANGE = (30, 95)
SUPPORTED_TOOLS = ("ferrisma", "sharp", "vips", "avifenc")
ACTIVE_TOOLS = tuple(t.strip() for t in os.environ.get("COMPARE_TOOLS", "ferrisma,sharp").split(",") if t.strip())
if not ACTIVE_TOOLS or any(t not in SUPPORTED_TOOLS for t in ACTIVE_TOOLS):
    sys.exit(f"COMPARE_TOOLS must be a comma-separated subset of {','.join(SUPPORTED_TOOLS)}")


def run(args, env=None, capture=True):
    merged = dict(os.environ, **(env or {}))
    result = subprocess.run([str(a) for a in args], env=merged, check=True,
                            stdout=subprocess.PIPE if capture else subprocess.DEVNULL, text=True)
    return result.stdout if capture else ""


def node_env(extra=None):
    modules = os.environ.get("BENCH_SHARP_NODE_MODULES")
    if not modules:
        sys.exit("set BENCH_SHARP_NODE_MODULES to a node_modules directory containing sharp")
    env = {"NODE_PATH": modules}
    env.update(extra or {})
    return env


def optional_node_env(extra=None):
    """Return NODE_PATH env when Sharp is configured, or plain extra env otherwise."""
    modules = os.environ.get("BENCH_SHARP_NODE_MODULES")
    env = {"NODE_PATH": modules} if modules else {}
    if extra:
        env.update(extra)
    return env


def sharp_available():
    modules = os.environ.get("BENCH_SHARP_NODE_MODULES")
    if not modules:
        return False
    res = subprocess.run(
        ["node", "-e", "require('sharp')"],
        env=dict(os.environ, NODE_PATH=modules),
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    return res.returncode == 0


def detect_available_tools():
    """Probe local comparator and inspection tools without modifying the host."""
    def version_of(cmd, env=None):
        try:
            merged = dict(os.environ, **(env or {}))
            res = subprocess.run([str(c) for c in cmd], env=merged, capture_output=True, text=True, check=True)
            return (res.stdout.strip() or res.stderr.strip()).splitlines()[0]
        except Exception:
            return None

    sharp_ok = sharp_available()
    sharp_ver = None
    if sharp_ok:
        try:
            sharp_ver = json.loads(run(["node", "-e", "console.log(JSON.stringify(require('sharp').versions))"], env=node_env()))
        except Exception:
            sharp_ok = False
    vips_path = shutil.which("vips")
    vipsthumbnail_path = shutil.which("vipsthumbnail")
    avifenc_path = shutil.which("avifenc")
    magick_path = shutil.which("magick")
    heif_info_path = shutil.which("heif-info")
    ffprobe_path = shutil.which("ffprobe")
    return {
        "ferrisma": {"available": FERRISMA.exists(), "path": str(FERRISMA), "version": version_of([FERRISMA, "--version"]) if FERRISMA.exists() else None},
        "sharp": {"available": sharp_ok, "versions": sharp_ver, "reason": None if sharp_ok else "BENCH_SHARP_NODE_MODULES unset or sharp not installed"},
        "vips": {"available": bool(vips_path), "path": vips_path, "version": version_of([vips_path, "--version"]) if vips_path else None,
                 "vipsthumbnail": vipsthumbnail_path, "reason": None if vips_path else "vips CLI not found on PATH"},
        "avifenc": {"available": bool(avifenc_path and magick_path), "path": avifenc_path,
                    "version": version_of([avifenc_path, "--version"]) if avifenc_path else None,
                    "magick": version_of([magick_path, "--version"]) if magick_path else None},
        "hyperfine": {"available": bool(shutil.which("hyperfine")), "version": version_of(["hyperfine", "--version"])},
        "heif_info": {"available": bool(heif_info_path), "path": heif_info_path},
        "ffprobe": {"available": bool(ffprobe_path), "path": ffprobe_path},
    }


def validate_icc_policy(color_profile, tool, icc_mode):
    """Refuse applying the historical sRGB-only ignore-profile workaround to non-sRGB ICC inputs."""
    if color_profile == "non-srgb-icc":
        if icc_mode == "ignore":
            raise ValueError(
                f"refusing icc=ignore for {tool} on non-sRGB ICC input: "
                "the historical Sharp ignore-profile workaround applies only to verified sRGB profiles"
            )
        if tool == "ferrisma" and icc_mode != "--use-rendered-icc":
            raise ValueError("Ferrisma must use --use-rendered-icc on non-sRGB ICC inputs")


def load1():
    return os.getloadavg()[0]


def wait_for_idle():
    limit = float(os.environ.get("COMPARE_MAX_LOAD", "4"))
    while (load := load1()) >= limit:
        print(f"  load {load:.1f} >= {limit}, waiting 60 s", file=sys.stderr)
        time.sleep(60)
    return load


def ferrisma_cmd(src, out, w, h, flag, quality, threads, chroma="444", speed=6, crop=None, depth=10):
    # The engine's only AVIF encoder, the workspace libavif/AOM writer:
    # --avif-quality is libavif's 0-100 scale, --avif-speed is AOM cpu-used
    # (the flags were --quality/--speed/--chroma until 2026-11-15). The
    # depth stays pinned at 10 by default, matching the recorded runs
    # (the default follows avifenc, 8 bits, since 2026-11-15).
    cmd = [FERRISMA, src, out, w, h, flag, f"--avif-quality={quality}",
           f"--encoder-threads={threads}", f"--transform-threads={threads}", f"--avif-chroma={chroma}", f"--avif-speed={speed}",
           f"--avif-depth={depth}"]
    return [*cmd, f"--crop={crop}"] if crop else cmd


def sharp_cmd(src, out, w, h, icc, quality, threads, chroma="444", extra=()):
    return ["node", SHARP_AVIF, src, out, w, h, f"quality={quality}", f"icc={icc}",
            f"threads={threads}", f"chroma={chroma}", *extra]


def vips_cmd(src, out, w, h, icc, quality, threads, chroma="444", effort=4, bitdepth=8, crop=None, non_srgb_icc=False):
    cmd = [VIPS_AVIF, src, out, w, h, f"quality={quality}", f"effort={effort}",
           f"chroma={chroma}", f"bitdepth={bitdepth}", f"icc={icc}", f"threads={threads}"]
    if non_srgb_icc:
        cmd.append("non_srgb_icc=1")
    if crop:
        cmd.append(f"crop={crop}")
    return cmd


def avifenc_cmd(src, out, w, h, icc, quality, threads, chroma="444", speed=6, bitdepth=10, crop=None, non_srgb_icc=False):
    cmd = [AVIFENC_REF, src, out, w, h, f"quality={quality}", f"speed={speed}",
           f"chroma={chroma}", f"bitdepth={bitdepth}", f"icc={icc}", f"threads={threads}"]
    if non_srgb_icc:
        cmd.append("non_srgb_icc=1")
    if crop:
        cmd.append(f"crop={crop}")
    return cmd


def build_configs(tools, mode="all"):
    configs = []
    specs = [("all-444", 0, "444"), ("one-444", 1, "444"), ("all-420", 0, "420")]
    if mode == "all-444":
        specs = [specs[0]]
    elif mode != "all":
        sys.exit("COMPARE_CONFIGS must be all or all-444")
    for suffix, threads, chroma in specs:
        for tool in tools:
            configs.append((tool, f"{tool}-{suffix}", threads, chroma))
    return configs


# Matched configurations: tool, label, threads (0 = all cores), chroma.
CONFIGS = build_configs(ACTIVE_TOOLS, os.environ.get("COMPARE_CONFIGS", "all"))
TARGETS = os.environ.get("COMPARE_TARGETS", "AB")
if TARGETS not in ("A", "AB"):
    sys.exit("COMPARE_TARGETS must be A or AB")


def config_cmd(tool, threads, chroma, image, corpus, quality, out):
    name, file, flag, icc, w, h, _ = image
    crop = LARGE_CROPS.get(name)
    meta = IMAGE_META.get(name, {})
    color_profile = meta.get("color_profile", "none-assume-srgb")
    non_srgb = color_profile == "non-srgb-icc"
    if tool == "ferrisma":
        validate_icc_policy(color_profile, "ferrisma", flag)
        cmd = ferrisma_cmd(corpus / file, out, w, h, flag, quality, threads, chroma, crop=crop)
        return [*cmd, "--budget-mb=2048"] if name.startswith("beach") or name in ("mountain", "deer", "elcito") else cmd
    if tool == "vips":
        vips_icc = "convert" if non_srgb or icc != "ignore" else "ignore"
        validate_icc_policy(color_profile, "vips", vips_icc)
        return vips_cmd(corpus / file, out, w, h, vips_icc, quality, threads, chroma, crop=crop, non_srgb_icc=non_srgb)
    if tool == "avifenc":
        ref_icc = "convert" if flag == "--use-rendered-icc" or non_srgb else "ignore"
        validate_icc_policy(color_profile, "avifenc", ref_icc)
        return avifenc_cmd(corpus / file, out, w, h, ref_icc, quality, threads, chroma, crop=crop, non_srgb_icc=non_srgb)
    sharp_icc = "convert-two-step" if non_srgb else icc
    validate_icc_policy(color_profile, "sharp", sharp_icc)
    extra = []
    if crop:
        extra.append(f"crop={crop}")
    if non_srgb:
        extra.append("non_srgb_icc=1")
    return sharp_cmd(corpus / file, out, w, h, sharp_icc, quality, threads, chroma, extra=tuple(extra))


def sha256(path):
    digest = hashlib.sha256()
    with open(path, "rb") as f:
        for block in iter(lambda: f.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def verify_corpus_file(path, image_id, manifest_name="corpus.json"):
    manifest = json.loads((BENCH / manifest_name).read_text())
    entry = next(image for image in manifest["images"] if image["id"] == image_id)
    if sha256(path) != entry["sha256"]:
        raise ValueError(f"corpus SHA-256 mismatch: {image_id}: {path}")


def prepare_without_sharp(corpus, refs, small, avif):
    """Prepare Kodak JPEGs, independent references, and 100 small crops without Sharp."""
    for kodak in ("kodim03", "kodim23"):
        run([QM, "topng", avif / f"{kodak}_yuv420_8bpc.y4m", corpus / f"{kodak}-y4m.png"])
        run(["magick", corpus / f"{kodak}-y4m.png", "-sampling-factor", "4:2:0", "-quality", "95",
             corpus / f"{kodak}.jpg"])
    srgb_icc = REPO / "assets/icc/sRGB2014.icc"
    for name, file, flag, _, w, h, orientation in IMAGES:
        src = refs / f"{name}-src.png"
        m_args = ["magick", corpus / file, "-auto-orient"]
        if flag == "--use-rendered-icc" and srgb_icc.exists():
            m_args += ["-profile", srgb_icc]
        m_args += ["-colorspace", "sRGB", "-depth", "8", f"PNG24:{src}"]
        run(m_args)
        run([QM, "ref", src, w, h, refs / f"{name}.ref"])
        run([QM, "ref", f"{corpus / file}#{orientation}", w, h, refs / f"{name}-zune.ref"])
    if IMAGE_SET != "default":
        return
    plan = [("dog.jpg", 6, 50), ("flower.jpg", 1, 40), ("kodim03.jpg", 1, 5), ("kodim23.jpg", 1, 5)]
    n = 0
    for filename, orient, count in plan:
        oriented_png = refs / f"small-src-{Path(filename).stem}.png"
        run(["magick", corpus / filename, "-auto-orient", "-colorspace", "sRGB", "-strip", "-depth", "8",
             f"PNG24:{oriented_png}"])
        dims = run(["magick", "identify", "-format", "%w %h", oriented_png]).strip().split()
        width, height = int(dims[0]), int(dims[1])
        for i in range(count):
            fx = (i * 0.6180339887) % 1.0
            fy = (i * 0.4142135624 + 0.5) % 1.0
            left = int((width - 640) * fx)
            top = int((height - 427) * fy)
            n += 1
            crop_png = refs / "small" / f"small-{n:03d}-crop.png"
            crop_png.parent.mkdir(exist_ok=True)
            run([QM, "extract", oriented_png, left, top, 640, 427, crop_png])
            run(["magick", crop_png, "-sampling-factor", "4:2:0", "-quality", "90", "-strip",
                 small / f"small-{n:03d}.jpg"])
            crop_png.unlink()
        oriented_png.unlink()
    for jpg in sorted(small.glob("*.jpg")):
        png = refs / "small" / (jpg.stem + ".png")
        png.parent.mkdir(exist_ok=True)
        run([QM, "topng", jpg, png])
        run([QM, "ref", png, *SMALL, refs / "small" / (jpg.stem + ".ref")])


def prepare(out):
    corpus = out / "corpus"
    refs = out / "refs"
    small = corpus / "small"
    for d in (corpus, refs, small):
        d.mkdir(parents=True, exist_ok=True)
    if IMAGE_SET.startswith("beach") or IMAGE_SET in ("mountain", "deer", "elcito"):
        prepare_large(corpus, refs)
        return
    avif = Path(os.environ.get("COMPARE_LIBAVIF_DATA", REPO / "codecs/libavif-rs/upstream/libavif/tests/data"))
    jxl = Path(os.environ.get("COMPARE_LIBJXL_DATA", REPO / "codecs/libjxl-rs/tests/data/decode-test"))
    verify_corpus_file(avif / "dog_exif_extended_xmp_icc.jpg", "dog")
    verify_corpus_file(jxl / "flower.png.im_q85_420.jpg", "flower")
    print("building ferrisma CLI, batch example and quality-match", file=sys.stderr)
    build = ["cargo", "build", "--release", "--features", "cli", "--bin", "ferrisma"]
    if IMAGE_SET == "default":
        build += ["--example", "batch"]
    run(build, capture=False)
    run(["cargo", "build", "--release", "--offline", "--manifest-path", QM_DIR / "Cargo.toml"], capture=False)
    (corpus / "dog.jpg").write_bytes((avif / "dog_exif_extended_xmp_icc.jpg").read_bytes())
    (corpus / "flower.jpg").write_bytes((jxl / "flower.png.im_q85_420.jpg").read_bytes())
    verify_corpus_file(corpus / "dog.jpg", "dog")
    verify_corpus_file(corpus / "flower.jpg", "flower")
    use_sharp = "sharp" in ACTIVE_TOOLS or bool(os.environ.get("BENCH_SHARP_NODE_MODULES"))
    if not use_sharp:
        prepare_without_sharp(corpus, refs, small, avif)
        (refs / "reference-decoder.txt").write_text("magick-libjpeg-turbo\n")
        print(f"corpus in {corpus} (prepared without Sharp)", file=sys.stderr)
        return
    env = node_env()
    for kodak in ("kodim03", "kodim23"):
        # y4m -> 8-bit PNG (BT.601 full range) -> JPEG q95 4:2:0 (mozjpeg):
        # the only lossy step before the pipelines; both read the same JPEG.
        run([QM, "topng", avif / f"{kodak}_yuv420_8bpc.y4m", corpus / f"{kodak}-y4m.png"])
        run(["node", "-e", 'require("sharp")(process.argv[1]).jpeg({quality:95,chromaSubsampling:"4:2:0"})'
             '.toFile(process.argv[2])', corpus / f"{kodak}-y4m.png", corpus / f"{kodak}.jpg"], env=env)
    for name, file, _, icc, w, h, orientation in IMAGES:
        # Main reference: libjpeg-turbo-family decode (Sharp's mozjpeg),
        # oriented, sRGB. Second reference: zune-jpeg (Ferrisma's decoder).
        src = refs / f"{name}-src.png"
        run(["node", "-e", 'const [i,o,icc]=process.argv.slice(1);require("sharp")(i,{ignoreIcc:icc==="ignore"})'
             '.autoOrient().toColourspace("srgb").png({compressionLevel:1}).toFile(o)', corpus / file, src, icc], env=env)
        run([QM, "ref", src, w, h, refs / f"{name}.ref"])
        run([QM, "ref", f"{corpus / file}#{orientation}", w, h, refs / f"{name}-zune.ref"])
    (refs / "reference-decoder.txt").write_text("sharp-mozjpeg\n")
    if IMAGE_SET != "default":
        return
    # Many small images: 100 deterministic 640x427 crops of the four photos,
    # JPEG q90 4:2:0, no metadata (so --assume-srgb applies).
    script = r"""
const sharp = require("sharp");
const [corpus, outdir] = process.argv.slice(1);
const plan = [["dog.jpg", 50], ["flower.jpg", 40], ["kodim03.jpg", 5], ["kodim23.jpg", 5]];
(async () => {
  let n = 0;
  for (const [file, count] of plan) {
    const oriented = await sharp(`${corpus}/${file}`).autoOrient().toColourspace("srgb").raw()
      .toBuffer({ resolveWithObject: true });
    const { width, height, channels } = oriented.info;
    for (let i = 0; i < count; i++) {
      const fx = (i * 0.6180339887) % 1, fy = (i * 0.4142135624 + 0.5) % 1;
      const left = Math.floor((width - 640) * fx), top = Math.floor((height - 427) * fy);
      n++;
      await sharp(oriented.data, { raw: { width, height, channels } })
        .extract({ left, top, width: 640, height: 427 })
        .jpeg({ quality: 90, chromaSubsampling: "4:2:0" })
        .toFile(`${outdir}/small-${String(n).padStart(3, "0")}.jpg`);
    }
  }
})();
"""
    run(["node", "-e", script, corpus, small], env=env)
    for jpg in sorted(small.glob("*.jpg")):
        png = refs / "small" / (jpg.stem + ".png")
        png.parent.mkdir(exist_ok=True)
        run([QM, "topng", jpg, png])
        run([QM, "ref", png, *SMALL, refs / "small" / (jpg.stem + ".ref")])
    print(f"corpus in {corpus}", file=sys.stderr)


def prepare_large(corpus, refs):
    source_dir = os.environ.get("COMPARE_LARGE_CORPUS")
    if not source_dir:
        sys.exit("set COMPARE_LARGE_CORPUS to the directory containing the verified large photo")
    is_beach = IMAGE_SET.startswith("beach")
    filename = "ferrisma-beach-volleyball-53458847235.jpg" if is_beach else f"ferrisma-{IMAGE_SET}.jpg"
    image_id = "beach-volleyball-sunset" if is_beach else IMAGE_SET
    manifest = "corpus-large.json" if is_beach else "corpus-photos.json"
    source = Path(source_dir) / filename
    verify_corpus_file(source, image_id, manifest)
    run(["cargo", "build", "--release", "--features", "cli", "--bin", "ferrisma"], capture=False)
    run(["cargo", "build", "--release", "--manifest-path", QM_DIR / "Cargo.toml"], capture=False)
    input_file = corpus / IMAGES[0][1]
    input_file.write_bytes(source.read_bytes())
    verify_corpus_file(input_file, image_id, manifest)
    name, _, _, icc, w, h, orientation = IMAGES[0]
    crop = LARGE_CROPS.get(name, "")
    use_sharp = "sharp" in ACTIVE_TOOLS or bool(os.environ.get("BENCH_SHARP_NODE_MODULES"))
    if not use_sharp:
        decoded = refs / f"{name}-src.png"
        m_args = ["magick", input_file, "-auto-orient", "-colorspace", "sRGB", "-depth", "8", f"PNG24:{decoded}"]
        run(m_args)
        if crop:
            cx, cy, cw, ch = crop.split(",")
            run([QM, "ref-crop", decoded, cx, cy, cw, ch, w, h, refs / f"{name}.ref"])
            run([QM, "ref-crop", f"{input_file}#{orientation}", cx, cy, cw, ch, w, h, refs / f"{name}-zune.ref"])
        else:
            run([QM, "ref", decoded, w, h, refs / f"{name}.ref"])
            run([QM, "ref", f"{input_file}#{orientation}", w, h, refs / f"{name}-zune.ref"])
        (refs / "reference-decoder.txt").write_text("magick-libjpeg-turbo\n")
        return
    # These sources have sRGB profiles or, for Elcito, an explicit sRGB
    # assumption. Ignoring arbitrary embedded profiles would not be valid.
    script = ("const [i,o,c]=process.argv.slice(1);let p=require('sharp')(i,{ignoreIcc:true}).autoOrient();"
              "if(c){const [left,top,width,height]=c.split(',').map(Number);p=p.extract({left,top,width,height});}"
              "p.toColourspace('srgb').png({compressionLevel:1}).toFile(o)")
    for label, src in (("", input_file), ("-zune", refs / f"{name}-zune-source.png")):
        if label:
            run([QM, "topng", f"{input_file}#{orientation}", src])
        decoded = refs / f"{name}{label}-src.png"
        run(["node", "-e", script, src, decoded, crop], env=node_env())
        run([QM, "ref", decoded, w, h, refs / f"{name}{label}.ref"])
    (refs / "reference-decoder.txt").write_text("sharp-mozjpeg\n")


def score(ref, files):
    rows = run([QM, "score", ref, *files]).strip().splitlines()
    scored = [(Path(p).name, int(b), float(s)) for p, b, s in (r.split("\t") for r in rows)]
    if len(scored) != len(files) or any(not math.isfinite(s) for _, _, s in scored):
        raise ValueError("scorer returned missing or non-finite scores")
    return scored


def score_both(ref, files):
    """Score candidates with both SSIMULACRA2 and Butteraugli (max + 3-norm)."""
    rows = run([QM, "score-both", ref, *files]).strip().splitlines()
    scored = []
    for row in rows:
        parts = row.split("\t")
        if len(parts) != 5:
            raise ValueError(f"unexpected score-both row: {row}")
        p, b, s2, ba_max, ba_3 = parts
        vals = (float(s2), float(ba_max), float(ba_3))
        if not all(math.isfinite(v) for v in vals) or vals[1] < 0 or vals[2] < 0:
            raise ValueError("scorer returned non-finite or negative metrics")
        scored.append((Path(p).name, int(b), vals[0], vals[1], vals[2]))
    if len(scored) != len(files):
        raise ValueError("scorer returned missing metric rows")
    return scored


def scorer_limits():
    return json.loads(run([QM, "score-limits"]))


def inspect_avif_semantics(path):
    """Inspect AVIF geometry, depth, chroma, alpha, and CICP with independent tools."""
    info = {"path": str(path), "bytes": Path(path).stat().st_size, "sha256": sha256(path)}
    if shutil.which("heif-info"):
        res = subprocess.run(["heif-info", str(path)], capture_output=True, text=True)
        if res.returncode == 0:
            text = res.stdout
            get = lambda pattern: (m := re.search(pattern, text)) and m.group(1).strip()
            info["heif_info"] = {
                "size": get(r"image:\s*(\d+x\d+)"),
                "colorspace": get(r"colorspace:\s*(.*)"),
                "bit_depth": get(r"bit depth:\s*(\d+)"),
                "alpha": get(r"alpha channel:\s*(\w+)"),
                "cicp": [get(rf"{n}:\s*(\d+)") for n in (
                    "colour primaries", "transfer characteristics",
                    "matrix coefficients", "full range flag",
                )],
            }
    if shutil.which("ffprobe"):
        res = subprocess.run(
            ["ffprobe", "-v", "error", "-show_entries",
             "stream=codec_name,width,height,pix_fmt,color_range,color_space,color_transfer,color_primaries",
             "-of", "json", str(path)],
            capture_output=True, text=True,
        )
        if res.returncode == 0:
            streams = json.loads(res.stdout or "{}").get("streams", [])
            if streams:
                info["ffprobe"] = streams[0]
    return info


def ceiling(out):
    """Resize-only and near-lossless scores: what each pipeline can reach (SSIMULACRA2 + Butteraugli)."""
    corpus, refs, work = out / "corpus", out / "refs", out / "ceiling"
    work.mkdir(parents=True, exist_ok=True)
    has_sharp = "sharp" in ACTIVE_TOOLS and sharp_available()
    has_vips = "vips" in ACTIVE_TOOLS and bool(shutil.which("vips"))
    has_avifenc = "avifenc" in ACTIVE_TOOLS and bool(shutil.which("avifenc"))
    env = node_env() if has_sharp else optional_node_env()
    lines = ["image\tcandidate\tbytes\ts2_vs_ref\tba_max_vs_ref\tba_3norm_vs_ref\ts2_vs_zune_ref\tba_max_vs_zune_ref"]
    for image in IMAGES:
        name, file, flag, icc, w, h, _ = image
        files = []
        if has_sharp:
            for space in ("linear", "srgb", "gamma22"):
                f = work / f"{name}-sharp-{space}.png"
                run(["node", SHARP_AVIF, corpus / file, f, w, h, f"space={space}", f"icc={icc}"], env=env)
                files.append(f)
            f = work / f"{name}-sharp-q100.avif"
            run(sharp_cmd(corpus / file, f, w, h, icc, 100, 0), env=env)
            files.append(f)
        if has_vips:
            f = work / f"{name}-vips-linear.png"
            run(vips_cmd(corpus / file, f, w, h, "convert", 100, 0))
            files.append(f)
            f = work / f"{name}-vips-q100.avif"
            run(vips_cmd(corpus / file, f, w, h, "convert", 100, 0))
            files.append(f)
        if has_avifenc:
            ref_icc = "convert" if flag == "--use-rendered-icc" else "ignore"
            f = work / f"{name}-magick-linear.png"
            run(avifenc_cmd(corpus / file, f, w, h, ref_icc, 100, 0))
            files.append(f)
            f = work / f"{name}-avifenc-q100.avif"
            run(avifenc_cmd(corpus / file, f, w, h, ref_icc, 100, 0))
            files.append(f)
        f = work / f"{name}-ferrisma-q100.avif"
        run(ferrisma_cmd(corpus / file, f, w, h, flag, 100, 0))
        files.append(f)
        main = score_both(refs / f"{name}.ref", [refs / f"{name}-zune.ref", *files])
        zune = score_both(refs / f"{name}-zune.ref", files)
        lines.append(f"{name}\tzune-ref vs ref\t-\t{main[0][2]:.3f}\t{main[0][3]:.4f}\t{main[0][4]:.4f}\t-\t-")
        for (n, b, s, bam, ba3), (_, _, zs, zbam, _) in zip(main[1:], zune):
            lines.append(f"{name}\t{n}\t{b}\t{s:.3f}\t{bam:.4f}\t{ba3:.4f}\t{zs:.3f}\t{zbam:.4f}")
    (out / "ceiling.tsv").write_text("\n".join(lines) + "\n")
    print("\n".join(lines))


def match_fingerprint(out):
    corpus, refs = out / "corpus", out / "refs"
    if not IMAGE_SET.startswith("beach"):
        for name in (image[0] for image in IMAGES if image[0] in ("dog", "flower")):
            verify_corpus_file(corpus / f"{name}.jpg", name)
    else:
        verify_corpus_file(corpus / "beach.jpg", "beach-volleyball-sunset", "corpus-large.json")
    if IMAGE_SET in ("mountain", "deer", "elcito"):
        verify_corpus_file(corpus / f"{IMAGE_SET}.jpg", IMAGE_SET, "corpus-photos.json")
    fp = {
        "image_set": IMAGE_SET,
        "active_tools": list(ACTIVE_TOOLS),
        "inputs": {image[0]: sha256(corpus / image[1]) for image in IMAGES},
        "references": {image[0]: sha256(refs / f"{image[0]}.ref") for image in IMAGES},
        "ferrisma_sha256": sha256(FERRISMA),
        "quality_match_sha256": sha256(QM),
        "sharp_script_sha256": sha256(SHARP_AVIF),
        "vips_script_sha256": sha256(VIPS_AVIF),
        "avifenc_script_sha256": sha256(AVIFENC_REF),
        "harness_sha256": sha256(Path(__file__)),
    }
    if "sharp" in ACTIVE_TOOLS:
        fp["sharp_versions"] = json.loads(run(["node", "-e", "console.log(JSON.stringify(require('sharp').versions))"], env=node_env()))
    else:
        fp["sharp_versions"] = None
    ref_dec_file = refs / "reference-decoder.txt"
    if ref_dec_file.exists():
        fp["reference_decoder"] = ref_dec_file.read_text().strip()
    return fp


def match(out):
    corpus, refs, work = out / "corpus", out / "refs", out / "match"
    work.mkdir(parents=True, exist_ok=True)
    env = node_env() if "sharp" in ACTIVE_TOOLS else optional_node_env()
    provenance_path = out / "match-provenance.json"
    provenance_path.write_text(json.dumps({"status": "incomplete"}) + "\n")
    fingerprint = match_fingerprint(out)
    rows = ["image\ttarget\tconfig\tstatus\ttarget_score\tq_below\tscore_below\tbytes_below\tq_above\tscore_above"
            "\tbytes_above\tbytes_at_target\tq_nearest\tscore_nearest\tencodes\tbutteraugli_max_nearest\tbutteraugli_3norm_nearest"]
    anchors = ["image\tanchor\tbytes\tscore\tbutteraugli_max\tbutteraugli_3norm"]
    for image in IMAGES:
        name, _, _, _, _, _, _ = image
        ref = refs / f"{name}.ref"
        # A: Ferrisma's benchmark setting (quality 80, speed 6, all cores).
        # B: Sharp's default (quality 50, effort 4) when Sharp is active, or
        #    avifenc quality 60 (default) when Sharp is unavailable.
        a = work / f"{name}-anchor-ferrisma-q80.avif"
        run(config_cmd("ferrisma", 0, "444", image, corpus, 80, a))
        anchor_files = [a]
        anchor_labels = ["ferrisma-q80"]
        if "sharp" in ACTIVE_TOOLS:
            b = work / f"{name}-anchor-sharp-q50.avif"
            run(config_cmd("sharp", 0, "444", image, corpus, 50, b), env=env)
            anchor_files.append(b)
            anchor_labels.append("sharp-q50")
        elif "avifenc" in ACTIVE_TOOLS and TARGETS == "AB":
            b = work / f"{name}-anchor-avifenc-q60.avif"
            run(config_cmd("avifenc", 0, "444", image, corpus, 60, b), env=env)
            anchor_files.append(b)
            anchor_labels.append("avifenc-q60")
        anchor_metrics = score_both(ref, anchor_files)
        for lbl, (_, ab, as2, abam, aba3) in zip(anchor_labels, anchor_metrics):
            anchors.append(f"{name}\t{lbl}\t{ab}\t{as2:.3f}\t{abam:.4f}\t{aba3:.4f}")
        target_pairs = [("A", anchor_metrics[0][2])]
        if len(TARGETS) > 1 and len(anchor_metrics) > 1:
            target_pairs.append(("B", anchor_metrics[1][2]))
        for target_name, target in target_pairs:
            for tool, label, threads, chroma in CONFIGS:
                print(f"{name} target {target_name} {target:.3f} {label}", file=sys.stderr)
                cmd = config_cmd(tool, threads, chroma, image, corpus, "{q}", "{out}")
                # All current AVIF encoders (libavif/ferrisma, sharp, vips, avifenc) use integer 0-100 quality.
                step = "1"
                bdir = work / f"{name}-{target_name}-{label}"
                result = run([QM, "bisect", ref, f"{target:.3f}", *QUALITY_RANGE, step,
                              bdir, "--", *cmd], env=env).strip()
                parts = result.split("\t")
                q_nearest = parts[9]
                nearest_file = bdir / f"q{q_nearest}.avif"
                (_, _, _, ba_max, ba_3), = score_both(ref, [nearest_file])
                rows.append(f"{name}\t{target_name}\t{label}\t{result}\t{ba_max:.4f}\t{ba_3:.4f}")
                (out / "matched.tsv").write_text("\n".join(rows) + "\n")
    (out / "anchors.tsv").write_text("\n".join(anchors) + "\n")
    if fingerprint != match_fingerprint(out):
        raise ValueError("matching inputs or tools changed during the run")
    provenance_path.write_text(json.dumps({
        "status": "complete",
        "fingerprint": fingerprint,
        "matched_sha256": sha256(out / "matched.tsv"),
        "scorer_limits": scorer_limits(),
        "image_metadata": {img[0]: IMAGE_META.get(img[0], {}) for img in IMAGES},
        "tool_availability": detect_available_tools(),
    }, indent=2) + "\n")
    print("\n".join(anchors + rows))


def read_tsv(path):
    with open(path) as f:
        return list(csv.DictReader(f, delimiter="\t"))


def hyperfine(cmd, env, runs, json_path):
    run(["hyperfine", "--warmup", "1", "--runs", runs, "--shell=none", "--export-json", json_path,
         shlex.join(map(str, cmd))], env=env)
    result = json.loads(Path(json_path).read_text())["results"][0]
    if "measurements" in result:  # hyperfine 2 schema
        walls = [m["time_wall_clock"]["value"] for m in result["measurements"]]
        cpu = statistics.mean(m["time_cpu"]["value"] for m in result["measurements"])
    else:
        walls = result["times"]
        cpu = result["user"] + result["system"]
    if len(walls) != int(runs) or any(not math.isfinite(w) or w <= 0 for w in walls):
        raise ValueError("invalid or missing Hyperfine wall-time samples")
    if not math.isfinite(cpu) or cpu < 0:
        raise ValueError("invalid Hyperfine CPU time")
    return {"mean_s": statistics.mean(walls), "median_s": statistics.median(walls),
            "p95_s": sorted(walls)[math.ceil(0.95 * len(walls)) - 1],
            "stddev_s": statistics.stdev(walls) if len(walls) > 1 else 0.0,
            "min_s": min(walls), "cpu_s": cpu, "walls": walls}


def peak_rss_kib(cmd, env):
    merged = dict(os.environ, **env)
    if sys.platform == "darwin":
        r = subprocess.run(["/usr/bin/time", "-l", *map(str, cmd)], env=merged, check=True,
                           stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
        line = next(l for l in r.stderr.splitlines() if "maximum resident set size" in l)
        return int(line.split()[0]) // 1024
    r = subprocess.run(["/usr/bin/time", "-f", "%M", *map(str, cmd)], env=merged, check=True,
                       stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
    return int(r.stderr.strip().splitlines()[-1])


def in_process_ms(tool, cmd, env, runs):
    """Pipeline time without process and runtime start-up."""
    if tool == "sharp":
        out = run([*cmd, f"repeat={runs}"], env=env)
        return float(out.split("median_ms=")[1].split()[0])
    if tool in ("vips", "avifenc"):
        return None
    totals = []
    for _ in range(int(runs)):
        out = run(cmd)
        report = next(l for l in out.splitlines() if l.startswith("report:"))
        totals.append(int(report.split("total_us=")[1].split()[0]) / 1000)
    return statistics.median(totals)


def validate_matched(matched):
    for image in IMAGES:
        for _, label, _, _ in CONFIGS:
            key = (image[0], "A", label)
            if key not in matched:
                raise ValueError(f"missing quality match: {key}")
            row = matched[key]
            if row["status"] != "ok":
                raise ValueError(f"quality target not bracketed for {key}: {row['status']}")
            for field in ("target_score", "score_below", "score_above", "score_nearest"):
                try:
                    number = float(row[field])
                except (ValueError, KeyError) as error:
                    raise ValueError(f"invalid {field} for {key}") from error
                if not math.isfinite(number):
                    raise ValueError(f"non-finite {field} for {key}")


def collect_cell_outcomes(matched, available_tools=None):
    """Classify every expected lane without widening tolerances, retaining rejected/unavailable cells."""
    valid = []
    retained = []
    for image in IMAGES:
        name = image[0]
        for tool, label, threads, chroma in CONFIGS:
            key = (name, "A", label)
            if available_tools is not None and not available_tools.get(tool, {}).get("available", False):
                retained.append({
                    "image": name, "target": "A", "config": label, "tool": tool,
                    "status": "unavailable",
                    "reason": available_tools.get(tool, {}).get("reason", f"{tool} unavailable"),
                })
                continue
            if key not in matched:
                retained.append({
                    "image": name, "target": "A", "config": label, "tool": tool,
                    "status": "incomplete", "reason": "missing quality match row",
                })
                continue
            row = matched[key]
            if row.get("status") != "ok":
                retained.append({
                    "image": name, "target": "A", "config": label, "tool": tool,
                    "status": row.get("status", "failed"),
                    "target_score": row.get("target_score"),
                    "q_nearest": row.get("q_nearest"),
                    "score_nearest": row.get("score_nearest"),
                    "reason": f"quality target not bracketed ({row.get('status')}); tolerance not widened",
                })
                continue
            try:
                nums = {k: float(row[k]) for k in ("target_score", "score_below", "score_above", "score_nearest")}
                if not all(math.isfinite(v) for v in nums.values()):
                    raise ValueError("non-finite matching score")
                delta = abs(nums["score_nearest"] - nums["target_score"])
                if delta > 0.5:
                    retained.append({
                        "image": name, "target": "A", "config": label, "tool": tool,
                        "status": "rejected",
                        "target_score": row["target_score"],
                        "q_nearest": row["q_nearest"],
                        "score_nearest": row["score_nearest"],
                        "reason": f"nearest score {nums['score_nearest']:.3f} is {delta:.3f} (> 0.5) SSIMULACRA2 from target; tolerance not widened",
                    })
                    continue
            except (ValueError, KeyError) as exc:
                retained.append({
                    "image": name, "target": "A", "config": label, "tool": tool,
                    "status": "failed", "reason": str(exc),
                })
                continue
            valid.append((image, tool, label, threads, chroma, row))
    return valid, retained


def validate_output_score(row, actual):
    target, nearest = float(row["target_score"]), float(row["score_nearest"])
    if not all(math.isfinite(value) for value in (actual, target, nearest)):
        raise ValueError("non-finite output or matching score")
    if abs(actual - nearest) > 0.1:
        raise ValueError("timed output score differs from matching pass")
    delta = actual - target
    if abs(delta) > 0.5:
        raise ValueError("timed output is more than 0.5 SSIMULACRA2 from the target")
    return delta


def write_timing_provenance(path, provenance, csv_path, expected, actual):
    if actual != expected:
        raise ValueError("timing did not complete every expected lane")
    provenance.update(status="complete", expected_lanes=expected, actual_lanes=actual,
                      csv_sha256=sha256(csv_path))
    path.write_text(json.dumps(provenance, indent=2) + "\n")


def require_current_match(out, matching):
    if (matching.get("status") != "complete" or matching.get("fingerprint") != match_fingerprint(out)
            or matching.get("matched_sha256") != sha256(out / "matched.tsv")):
        raise ValueError("quality matching evidence is incomplete or no longer matches the inputs and tools")


def git_info():
    try:
        commit = run(["git", "rev-parse", "HEAD"]).strip()
        status = run(["git", "status", "--short"]).strip()
        return commit, status
    except Exception:
        return "unknown", "unknown"


def timing(out):
    corpus, work = out / "corpus", out / "time"
    work.mkdir(parents=True, exist_ok=True)
    provenance_path = out / "time-provenance.json"
    provenance_path.write_text(json.dumps({"status": "incomplete"}) + "\n")
    runs = os.environ.get("COMPARE_RUNS", "10")
    retain_rejected = os.environ.get("COMPARE_RETAIN_REJECTED", "0") == "1"
    matching = json.loads((out / "match-provenance.json").read_text())
    require_current_match(out, matching)
    matched = {(r["image"], r["target"], r["config"]): r for r in read_tsv(out / "matched.tsv")}
    tools = detect_available_tools()
    if retain_rejected:
        valid_lanes, retained_cells = collect_cell_outcomes(matched, tools)
    else:
        validate_matched(matched)
        valid_lanes = [(image, tool, label, threads, chroma, matched[(image[0], "A", label)])
                       for image in IMAGES for tool, label, threads, chroma in CONFIGS]
        retained_cells = []
    # Also record known third-party comparators that are not installed on this host.
    for third_party in ("sharp", "vips"):
        if not tools[third_party]["available"]:
            retained_cells.append({
                "image": "*", "target": "A", "config": f"{third_party}-*", "tool": third_party,
                "status": "unavailable", "reason": tools[third_party]["reason"],
            })
    fields = ["image", "target", "config", "quality", "target_score", "score", "score_delta",
              "butteraugli_max", "butteraugli_3norm", "bytes", "input_sha256", "reference_sha256",
              "output_sha256", "command_json", "load_before", "load_after", "runs", "mean_s", "median_s", "p95_s",
              "stddev_s", "min_s", "cpu_s", "cpu_per_wall", "in_process_ms", "peak_rss_kib", "raw_wall_samples_json"]
    commit, git_status = git_info()
    provenance = {
        "status": "incomplete",
        "repository_commit": commit,
        "repository_status": git_status,
        "platform": platform.platform(), "machine": platform.machine(),
        "rustc": run(["rustc", "--version"]).strip(),
        "node": run(["node", "--version"]).strip() if shutil.which("node") else None,
        "hyperfine": run(["hyperfine", "--version"]).strip(),
        "sharp_versions": tools["sharp"]["versions"] if tools["sharp"]["available"] else None,
        "tool_availability": tools,
        "scorer_limits": scorer_limits(),
        "image_metadata": {img[0]: IMAGE_META.get(img[0], {}) for img in IMAGES},
        "ferrisma_sha256": sha256(FERRISMA), "quality_match_sha256": sha256(QM),
        "warmup_runs": 1, "runs": int(runs), "order": "fixed, as listed in CONFIGS",
        "peak_rss": "separate process run", "p95": "nearest rank",
        "rejected_or_incomplete_cells": retained_cells,
    }
    provenance_path.write_text(json.dumps(provenance, indent=2) + "\n")
    path = out / "time.csv"
    semantics_records = []
    expected = len(valid_lanes)
    actual = 0
    with open(path, "w", newline="") as f:
        writer = csv.DictWriter(f, fieldnames=fields)
        writer.writeheader()
        for image, tool, label, threads, chroma, m in valid_lanes:
            name = image[0]
            quality = m["q_nearest"]
            avif = work / f"{name}-{label}.avif"
            if tool == "sharp":
                env = node_env({"UV_THREADPOOL_SIZE": "1"} if threads == 1 else None)
            else:
                env = optional_node_env()
            cmd = config_cmd(tool, threads, chroma, image, corpus, quality, avif)
            before = wait_for_idle()
            stats = hyperfine(cmd, env, runs, work / f"{name}-{label}.json")
            rss = peak_rss_kib(cmd, env)
            inproc = in_process_ms(tool, cmd, env, runs)
            after = load1()
            ref = out / "refs" / f"{name}.ref"
            (_, output_bytes, actual_score, ba_max, ba_3), = score_both(ref, [avif])
            try:
                delta = validate_output_score(m, actual_score)
            except ValueError as exc:
                if not retain_rejected:
                    raise
                retained_cells.append({
                    "image": name, "target": "A", "config": label, "tool": tool,
                    "status": "rejected", "quality": quality,
                    "target_score": m["target_score"], "score": actual_score,
                    "butteraugli_max": ba_max, "butteraugli_3norm": ba_3,
                    "reason": str(exc),
                })
                expected -= 1
                continue
            semantics_records.append({"image": name, "config": label, **inspect_avif_semantics(avif)})
            row = {"image": name, "target": "A", "config": label, "quality": quality,
                   "target_score": m["target_score"], "score": f"{actual_score:.3f}", "score_delta": f"{delta:.3f}",
                   "butteraugli_max": f"{ba_max:.4f}", "butteraugli_3norm": f"{ba_3:.4f}",
                   "bytes": output_bytes,
                   "input_sha256": sha256(corpus / image[1]), "reference_sha256": sha256(ref),
                   "output_sha256": sha256(avif), "command_json": json.dumps([str(c) for c in cmd]),
                   "load_before": f"{before:.2f}", "load_after": f"{after:.2f}", "runs": runs,
                   **{k: f"{v:.4f}" for k, v in stats.items() if k != "walls"},
                   "cpu_per_wall": f"{stats['cpu_s'] / stats['mean_s']:.2f}",
                   "in_process_ms": f"{inproc:.1f}" if inproc is not None else "-",
                   "peak_rss_kib": rss,
                   "raw_wall_samples_json": json.dumps([round(w, 6) for w in stats["walls"]])}
            writer.writerow(row)
            actual += 1
            f.flush()
            print(row, file=sys.stderr)
    (out / "output-semantics.json").write_text(json.dumps(semantics_records, indent=2) + "\n")
    (out / "rejected-cells.json").write_text(json.dumps(retained_cells, indent=2) + "\n")
    provenance["rejected_or_incomplete_cells"] = retained_cells
    require_current_match(out, matching)
    write_timing_provenance(provenance_path, provenance, path, expected, actual)


def small_scores(refs, outputs):
    scores = []
    for avif in sorted(outputs.glob("*.avif")):
        (_, b, s2, ba_max, ba_3), = score_both(refs / "small" / (avif.stem + ".ref"), [avif])
        scores.append((b, s2, ba_max, ba_3))
    return scores


def nearest_rank_p95(values):
    ordered = sorted(values)
    return ordered[math.ceil(0.95 * len(ordered)) - 1]


def batch(out):
    corpus, refs, work = out / "corpus", out / "refs", out / "batch"
    small = corpus / "small"
    work.mkdir(parents=True, exist_ok=True)
    w, h = SMALL
    has_sharp = "sharp" in ACTIVE_TOOLS and sharp_available()
    env = node_env() if has_sharp else {}
    lines = []
    # Target: Ferrisma's batch setting (quality 80, one thread per image, as
    # Engine::transcode_batch runs it), mean score over the set.
    fdir = work / "ferrisma-q80"
    fdir.mkdir(exist_ok=True)
    for jpg in sorted(small.glob("*.jpg")):
        run(ferrisma_cmd(jpg, fdir / (jpg.stem + ".avif"), w, h, "--assume-srgb", 80, 1))
    fs = small_scores(refs, fdir)
    target = statistics.mean(s for _, s, _, _ in fs)
    f_ba_max_mean = statistics.mean(bm for _, _, bm, _ in fs)
    f_ba_max_p95 = nearest_rank_p95([bm for _, _, bm, _ in fs])
    f_ba_3_mean = statistics.mean(b3 for _, _, _, b3 in fs)
    lines.append(
        f"ferrisma q80: images {len(fs)} mean ssimulacra2 {target:.3f} "
        f"(min {min(s for _, s, _, _ in fs):.3f}) "
        f"mean butteraugli_max {f_ba_max_mean:.4f} (p95 {f_ba_max_p95:.4f}, mean 3-norm {f_ba_3_mean:.4f}) "
        f"total bytes {sum(b for b, _, _, _ in fs)}"
    )
    runners = [("ferrisma Engine (all workers) and sequential", [BATCH, small, w, 0, h], {})]
    if has_sharp:
        def sharp_mean(quality, parallel=20, threads=1):
            d = work / f"sharp-q{quality}-p{parallel}-t{threads}"
            run(["node", SHARP_BATCH, small, w, h, f"quality={quality}", f"parallel={parallel}",
                 f"threads={threads}", f"out={d}"], env=env)
            s = small_scores(refs, d)
            return (statistics.mean(x for _, x, _, _ in s), sum(b for b, _, _, _ in s),
                    statistics.mean(bm for _, _, bm, _ in s), statistics.mean(b3 for _, _, _, b3 in s))
        lo, hi = QUALITY_RANGE
        points = {}
        for q in (lo, hi):
            points[q] = sharp_mean(q)
        while hi - lo > 1:
            mid = (lo + hi) // 2
            points[mid] = sharp_mean(mid)
            if points[mid][0] >= target:
                hi = mid
            else:
                lo = mid
        (s_lo, b_lo, _, _), (s_hi, b_hi, bm_hi, b3_hi) = points[lo], points[hi]
        t = (target - s_lo) / (s_hi - s_lo)
        lines.append(f"sharp bracket q{lo} {s_lo:.3f} {b_lo} B, q{hi} {s_hi:.3f} {b_hi} B "
                     f"(butteraugli_max {bm_hi:.4f}, 3-norm {b3_hi:.4f}); "
                     f"interpolated bytes at target {b_lo + t * (b_hi - b_lo):.0f}")
        s_def, b_def, bm_def, b3_def = sharp_mean(hi, parallel=4, threads=0)
        lines.append(f"sharp q{hi} with defaults (4 in flight, all threads): mean score {s_def:.3f} "
                     f"butteraugli_max {bm_def:.4f} 3-norm {b3_def:.4f} total bytes {b_def}")
        quality = hi
        runners += [
            ("sharp defaults: 4 in flight, all threads", ["node", SHARP_BATCH, small, w, h, f"quality={quality}"], env),
            ("sharp 20 in flight, 1 thread each", ["node", SHARP_BATCH, small, w, h, f"quality={quality}",
                                                   "parallel=20", "threads=1"], env),
            ("sharp 10 in flight, 2 threads each", ["node", SHARP_BATCH, small, w, h, f"quality={quality}",
                                                    "parallel=10", "threads=2"], env),
            ("sharp 1 in flight, 1 thread (sequential)", ["node", SHARP_BATCH, small, w, h, f"quality={quality}",
                                                          "parallel=1", "threads=1"], env),
        ]
    else:
        lines.append("sharp batch: unavailable (BENCH_SHARP_NODE_MODULES unset or sharp not installed)")
    # Throughput, three runs each, after the load check.
    runs = int(os.environ.get("COMPARE_BATCH_RUNS", "3"))
    raw_batch = {"ferrisma_q80": {"images": len(fs), "mean_s2": target, "min_s2": min(s for _, s, _, _ in fs),
                                  "mean_ba_max": f_ba_max_mean, "p95_ba_max": f_ba_max_p95,
                                  "mean_ba_3norm": f_ba_3_mean, "total_bytes": sum(b for b, _, _, _ in fs)},
                 "sharp_available": has_sharp, "runs": []}
    for label, cmd, nenv in runners:
        for i in range(runs):
            before = wait_for_idle()
            started = time.monotonic()
            text = run(cmd, env=nenv).strip().replace("\n", " | ")
            wall = time.monotonic() - started
            rss = peak_rss_kib(cmd, nenv)
            after = load1()
            lines.append(f"{label} run {i + 1}: load {before:.2f}->{after:.2f}, wall {wall:.2f} s, "
                         f"peak RSS {rss / 1024:.1f} MiB (separate run): {text}")
            raw_batch["runs"].append({"label": label, "run": i + 1, "load_before": before, "load_after": after,
                                      "wall_s": wall, "peak_rss_kib": rss, "output": text,
                                      "command": [str(c) for c in cmd]})
            print(lines[-1], file=sys.stderr)
    (out / "batch.txt").write_text("\n".join(lines) + "\n")
    (out / "batch.json").write_text(json.dumps(raw_batch, indent=2) + "\n")
    print("\n".join(lines))


def stages(out):
    """Ferrisma's own stage report at the matched setting (target A), recording p50, p95, and raw samples."""
    corpus, work = out / "corpus", out / "stages"
    work.mkdir(parents=True, exist_ok=True)
    runs = int(os.environ.get("COMPARE_RUNS", "10"))
    matched = {(r["image"], r["config"]): r for r in read_tsv(out / "matched.tsv") if r["target"] == "A"}
    keys = ["open_us", "decode_us", "transform_us", "encode_us", "total_us"]
    header = ["image", "config", "runs", "load_before", "load_after"]
    for k in keys:
        base = k.replace("_us", "_ms")
        header += [f"{base}_p50", f"{base}_p95"]
    lines = ["\t".join(header)]
    raw_records = []
    for image in IMAGES:
        for tool, label, threads, chroma in CONFIGS:
            if tool != "ferrisma":
                continue
            m = matched.get((image[0], label))
            if not m or m.get("status") != "ok":
                continue
            cmd = config_cmd(tool, threads, chroma, image, corpus, m["q_nearest"],
                             work / f"{image[0]}-{label}.avif")
            before = wait_for_idle()
            # 1 warmup run to match hyperfine warmup policy
            run(cmd)
            samples = {k: [] for k in keys}
            for _ in range(runs):
                report = next(l for l in run(cmd).splitlines() if l.startswith("report:"))
                fields = dict(kv.split("=") for kv in report.split()[1:])
                for k in keys:
                    samples[k].append(int(fields[k]) / 1000.0)
            after = load1()
            vals = []
            for k in keys:
                vals.append(f"{statistics.median(samples[k]):.1f}")
                vals.append(f"{nearest_rank_p95(samples[k]):.1f}")
            lines.append(f"{image[0]}\t{label}\t{runs}\t{before:.2f}\t{after:.2f}\t" + "\t".join(vals))
            raw_records.append({"image": image[0], "config": label, "quality": m["q_nearest"], "runs": runs,
                                "warmup_runs": 1, "load_before": before, "load_after": after,
                                "command": [str(c) for c in cmd],
                                "samples_ms": {k.replace("_us", "_ms"): samples[k] for k in keys}})
            print(lines[-1], file=sys.stderr)
    (out / "stages.tsv").write_text("\n".join(lines) + "\n")
    (out / "stages-raw.json").write_text(json.dumps(raw_records, indent=2) + "\n")
    print("\n".join(lines))


# Encoder presets around each tool's default (Ferrisma's AOM speed 6, Sharp's
# aom effort 4, upstream avifenc speed 6), all cores, 4:4:4, matched to target A:
# the bytes-versus-time trade-off.
SWEEP_IMAGES = ("flower", "kodim23")
SWEEP_BY_TOOL = {
    "ferrisma": [4, 6, 8, 10],
    "sharp": [0, 2, 4, 6],
    "vips": [0, 2, 4, 6],
    "avifenc": [4, 6, 8, 10],
}
SWEEP = [(tool, preset) for tool in ACTIVE_TOOLS for preset in SWEEP_BY_TOOL[tool]]


def sweep_cmd(image, corpus, tool, preset, quality, path):
    name, file, flag, icc, w, h, _ = image
    if tool == "ferrisma":
        return ferrisma_cmd(corpus / file, path, w, h, flag, quality, 0, speed=preset)
    if tool == "vips":
        return vips_cmd(corpus / file, path, w, h, "convert", quality, 0, effort=preset)
    if tool == "avifenc":
        ref_icc = "convert" if flag == "--use-rendered-icc" else "ignore"
        return avifenc_cmd(corpus / file, path, w, h, ref_icc, quality, 0, speed=preset)
    return sharp_cmd(corpus / file, path, w, h, icc, quality, 0, extra=(f"effort={preset}",))


def sweep_match(out):
    """Bytes and scores (SSIMULACRA2 + Butteraugli) of the preset sweep (no timing; safe under load)."""
    corpus, refs, work = out / "corpus", out / "refs", out / "sweep"
    work.mkdir(parents=True, exist_ok=True)
    targets = {r["image"]: float(r["score"]) for r in read_tsv(out / "anchors.tsv") if r["anchor"] == "ferrisma-q80"}
    rows = ["image\ttool\tpreset\tstatus\ttarget_score\tq_below\tscore_below\tbytes_below\tq_above\tscore_above"
            "\tbytes_above\tbytes_at_target\tq_nearest\tscore_nearest\tencodes\tbutteraugli_max_nearest\tbutteraugli_3norm_nearest"]
    env = node_env() if "sharp" in ACTIVE_TOOLS else optional_node_env()
    for image in (i for i in IMAGES if i[0] in SWEEP_IMAGES):
        name = image[0]
        for tool, preset in SWEEP:
            print(f"{name} {tool} preset {preset}", file=sys.stderr)
            step = "1"
            bdir = work / f"{name}-{tool}-{preset}"
            result = run([QM, "bisect", refs / f"{name}.ref", f"{targets[name]:.3f}", *QUALITY_RANGE, step,
                          bdir, "--",
                          *sweep_cmd(image, corpus, tool, preset, "{q}", "{out}")], env=env).strip()
            q_nearest = result.split("\t")[9]
            (_, _, _, ba_max, ba_3), = score_both(refs / f"{name}.ref", [bdir / f"q{q_nearest}.avif"])
            rows.append(f"{name}\t{tool}\t{preset}\t{result}\t{ba_max:.4f}\t{ba_3:.4f}")
            (out / "sweep-matched.tsv.partial").write_text("\n".join(rows) + "\n")
    (out / "sweep-matched.tsv.partial").replace(out / "sweep-matched.tsv")
    print("\n".join(rows))


def sweep(out):
    """Load-gated timing of the preset sweep at its matched settings."""
    corpus, work = out / "corpus", out / "sweep"
    if not (out / "sweep-matched.tsv").exists():
        sweep_match(out)
    runs = os.environ.get("COMPARE_SWEEP_RUNS", "5")
    images = {i[0]: i for i in IMAGES}
    fields = ["image", "tool", "preset", "status", "target_score", "bytes_at_target", "q_nearest", "score_nearest",
              "butteraugli_max", "butteraugli_3norm", "output_bytes", "output_sha256",
              "load_before", "load_after", "runs", "median_s", "p95_s", "stddev_s", "cpu_per_wall",
              "in_process_ms", "peak_rss_kib", "raw_wall_samples_json"]
    env = node_env() if "sharp" in ACTIVE_TOOLS else optional_node_env()
    rejected = []
    with open(out / "sweep.csv", "w", newline="") as f:
        writer = csv.DictWriter(f, fieldnames=fields)
        writer.writeheader()
        for m in read_tsv(out / "sweep-matched.tsv"):
            if m["status"] != "ok":
                rejected.append({**m, "reason": f"sweep preset not bracketed ({m['status']}); tolerance not widened"})
                continue
            image, tool, preset = images[m["image"]], m["tool"], m["preset"]
            avif = work / f"{m['image']}-{tool}-{preset}.avif"
            timed = sweep_cmd(image, corpus, tool, preset, m["q_nearest"], avif)
            before = wait_for_idle()
            stats = hyperfine(timed, env, runs, work / f"{m['image']}-{tool}-{preset}.json")
            rss = peak_rss_kib(timed, env)
            inproc = in_process_ms(tool, timed, env, runs)
            after = load1()
            (_, out_bytes, actual_s2, ba_max, ba_3), = score_both(out / "refs" / f"{m['image']}.ref", [avif])
            row = {k: m[k] for k in ("image", "tool", "preset", "status", "target_score", "bytes_at_target",
                                     "q_nearest")}
            row.update({
                "score_nearest": f"{actual_s2:.3f}",
                "butteraugli_max": f"{ba_max:.4f}",
                "butteraugli_3norm": f"{ba_3:.4f}",
                "output_bytes": out_bytes,
                "output_sha256": sha256(avif),
                "load_before": f"{before:.2f}", "load_after": f"{after:.2f}", "runs": runs,
                "median_s": f"{stats['median_s']:.4f}", "p95_s": f"{stats['p95_s']:.4f}",
                "stddev_s": f"{stats['stddev_s']:.4f}",
                "cpu_per_wall": f"{stats['cpu_s'] / stats['mean_s']:.2f}",
                "in_process_ms": f"{inproc:.1f}" if inproc is not None else "-",
                "peak_rss_kib": rss,
                "raw_wall_samples_json": json.dumps([round(w, 6) for w in stats["walls"]]),
            })
            writer.writerow(row)
            f.flush()
            print(row, file=sys.stderr)
    (out / "sweep-rejected.json").write_text(json.dumps(rejected, indent=2) + "\n")


def icc_check(out):
    """Non-sRGB ICC behavior check (Display P3 and Adobe RGB) with SSIMULACRA2 + Butteraugli."""
    corpus, work = out / "corpus", out / "icc-check"
    work.mkdir(parents=True, exist_ok=True)
    flower = corpus / "flower.jpg"
    if not flower.exists():
        jxl = Path(os.environ.get("COMPARE_LIBJXL_DATA", REPO / "codecs/libjxl-rs/tests/data/decode-test"))
        verify_corpus_file(jxl / "flower.png.im_q85_420.jpg", "flower")
        corpus.mkdir(parents=True, exist_ok=True)
        flower.write_bytes((jxl / "flower.png.im_q85_420.jpg").read_bytes())
    srgb_icc = REPO / "assets/icc/sRGB2014.icc"
    profiles = [
        ("display-p3", REPO / "tests/fixtures/icc/DisplayP3-v4.icc"),
        ("adobe-rgb", REPO / "tests/fixtures/icc/adobe-rgb-1998.icc"),
    ]
    w, h = 1600, 1067
    results = []
    lines = ["profile\tcandidate\tbytes\tssimulacra2\tbutteraugli_max\tbutteraugli_3norm\tstatus\tnote"]
    for label, icc_path in profiles:
        # Encode a genuine non-sRGB ICC photograph from flower.jpg (sRGB -> wide-gamut ICC).
        tagged_jpg = work / f"flower-{label}.jpg"
        run(["magick", flower, "-profile", srgb_icc, "-profile", icc_path,
             "-sampling-factor", "4:4:4", "-quality", "95", tagged_jpg])
        # Build independent sRGB reference by converting the tagged JPEG back to sRGB via LCMS2,
        # then resizing in linear light with quality-match.
        ref_src = work / f"flower-{label}-ref-srgb.png"
        run(["magick", tagged_jpg, "-profile", srgb_icc, "-colorspace", "sRGB", "-depth", "16", f"PNG48:{ref_src}"])
        ref_path = work / f"flower-{label}.ref"
        run([QM, "ref", ref_src, w, h, ref_path])

        # 1. Ferrisma --use-rendered-icc (proper ICC transform via moxcms -> linear sRGB -> AVIF).
        f_out = work / f"flower-{label}-ferrisma-q80.avif"
        run(ferrisma_cmd(tagged_jpg, f_out, w, h, "--use-rendered-icc", 80, 0))
        (_, fb, fs2, fbm, fb3), = score_both(ref_path, [f_out])
        f_sem = inspect_avif_semantics(f_out)
        results.append({"profile": label, "input_sha256": sha256(tagged_jpg), "reference_sha256": sha256(ref_path),
                        "candidate": "ferrisma-rendered-icc-q80", "bytes": fb, "ssimulacra2": fs2,
                        "butteraugli_max": fbm, "butteraugli_3norm": fb3, "status": "ok",
                        "semantics": f_sem, "note": "moxcms ICC->linear sRGB transform"})
        lines.append(f"{label}\tferrisma-rendered-icc-q80\t{fb}\t{fs2:.3f}\t{fbm:.4f}\t{fb3:.4f}\tok\tmoxcms ICC->linear sRGB")

        # 2. Upstream C avifenc + ImageMagick LCMS2 (icc=convert).
        if shutil.which("avifenc"):
            a_out = work / f"flower-{label}-avifenc-convert-q80.avif"
            run(avifenc_cmd(tagged_jpg, a_out, w, h, "convert", 80, 0, non_srgb_icc=True))
            (_, ab, as2, abm, ab3), = score_both(ref_path, [a_out])
            results.append({"profile": label, "candidate": "avifenc-lcms2-convert-q80", "bytes": ab,
                            "ssimulacra2": as2, "butteraugli_max": abm, "butteraugli_3norm": ab3,
                            "status": "ok", "semantics": inspect_avif_semantics(a_out),
                            "note": "LCMS2 ICC->sRGB + linear resize + avifenc"})
            lines.append(f"{label}\tavifenc-lcms2-convert-q80\t{ab}\t{as2:.3f}\t{abm:.4f}\t{ab3:.4f}\tok\tLCMS2 ICC->sRGB")

        # 3. Negative control: ignoring the non-sRGB ICC profile (proving why Sharp's
        # historical ignore-profile workaround cannot apply generally).
        ignored_png = work / f"flower-{label}-ignored-icc.png"
        run(["magick", tagged_jpg, "-strip", "-colorspace", "RGB", "-filter", "Lanczos",
             "-resize", f"{w}x{h}!", "-colorspace", "sRGB", "-depth", "8", f"PNG24:{ignored_png}"])
        (_, ib, is2, ibm, ib3), = score_both(ref_path, [ignored_png])
        results.append({"profile": label, "candidate": "ignore-icc-negative-control", "bytes": ib,
                        "ssimulacra2": is2, "butteraugli_max": ibm, "butteraugli_3norm": ib3,
                        "status": "rejected-workaround",
                        "note": "ignoring non-sRGB ICC causes severe color shift; refused by harness"})
        lines.append(f"{label}\tignore-icc-negative-control\t{ib}\t{is2:.3f}\t{ibm:.4f}\t{ib3:.4f}\trejected-workaround\tsevere color shift")

        # 4. Verify Ferrisma refuses --assume-srgb when an embedded non-sRGB ICC is present.
        refused = subprocess.run(
            [str(x) for x in ferrisma_cmd(tagged_jpg, work / f"flower-{label}-assume-srgb.avif", w, h, "--assume-srgb", 80, 1)],
            capture_output=True, text=True,
        )
        results.append({"profile": label, "candidate": "ferrisma-assume-srgb-refusal",
                        "status": "refused-as-expected" if refused.returncode != 0 else "unexpected-accept",
                        "exit_code": refused.returncode, "stderr": refused.stderr.strip()})
        lines.append(f"{label}\tferrisma-assume-srgb-refusal\t0\t-\t-\t-\t"
                     f"{'refused-as-expected' if refused.returncode != 0 else 'unexpected-accept'}\t"
                     f"exit={refused.returncode}")

        # 5. Run Sharp and standalone vips when available, or record unavailable honestly.
        if sharp_available():
            senv = node_env()
            for mode, cand_name, note in (
                ("convert-two-step", "sharp-convert-two-step-q80", "Sharp 2-step ICC->sRGB then linear scRGB resize"),
                ("convert", "sharp-convert-1step-q80", "Sharp 1-step pipelineColourspace(scrgb) + embedded ICC"),
            ):
                s_out = work / f"flower-{label}-{cand_name}.avif"
                run(sharp_cmd(tagged_jpg, s_out, w, h, mode, 80, 0, extra=("non_srgb_icc=1",)), env=senv)
                (_, sb, ss2, sbm, sb3), = score_both(ref_path, [s_out])
                results.append({"profile": label, "input_sha256": sha256(tagged_jpg), "reference_sha256": sha256(ref_path),
                                "candidate": cand_name, "bytes": sb, "ssimulacra2": ss2,
                                "butteraugli_max": sbm, "butteraugli_3norm": sb3, "status": "ok",
                                "semantics": inspect_avif_semantics(s_out), "note": note})
                lines.append(f"{label}\t{cand_name}\t{sb}\t{ss2:.3f}\t{sbm:.4f}\t{sb3:.4f}\tok\t{note}")

            # Negative control: Sharp ignoreIcc on non-sRGB ICC (proves why the
            # historical sRGB-only workaround fails on Display P3 / Adobe RGB).
            s_ign = work / f"flower-{label}-sharp-ignore-icc-q80.avif"
            run(sharp_cmd(tagged_jpg, s_ign, w, h, "ignore", 80, 0), env=senv)
            (_, sib, sis2, sibm, sib3), = score_both(ref_path, [s_ign])
            results.append({"profile": label, "input_sha256": sha256(tagged_jpg), "reference_sha256": sha256(ref_path),
                            "candidate": "sharp-ignore-icc-negative-control", "bytes": sib, "ssimulacra2": sis2,
                            "butteraugli_max": sibm, "butteraugli_3norm": sib3, "status": "rejected-workaround",
                            "semantics": inspect_avif_semantics(s_ign),
                            "note": "Sharp ignoreIcc causes severe gamut/color shift on non-sRGB ICC; refused by harness"})
            lines.append(f"{label}\tsharp-ignore-icc-negative-control\t{sib}\t{sis2:.3f}\t{sibm:.4f}\t{sib3:.4f}\t"
                         "rejected-workaround\tSharp ignoreIcc gamut shift")

            s_ref = subprocess.run(
                [str(x) for x in sharp_cmd(tagged_jpg, work / f"flower-{label}-sharp-refused.avif",
                                           w, h, "ignore", 80, 1, extra=("non_srgb_icc=1",))],
                env=dict(os.environ, **senv), capture_output=True, text=True,
            )
            results.append({"profile": label, "candidate": "sharp-ignore-icc-refusal",
                            "status": "refused-as-expected" if s_ref.returncode == 2 else "unexpected-accept",
                            "exit_code": s_ref.returncode, "stderr": s_ref.stderr.strip()})
            lines.append(f"{label}\tsharp-ignore-icc-refusal\t0\t-\t-\t-\t"
                         f"{'refused-as-expected' if s_ref.returncode == 2 else 'unexpected-accept'}\t"
                         f"exit={s_ref.returncode}")
        else:
            results.append({"profile": label, "candidate": "sharp-convert-two-step", "status": "unavailable",
                            "note": "comparator not installed on this host"})
            lines.append(f"{label}\tsharp-convert-two-step\t-\t-\t-\t-\tunavailable\tnot installed on host")

        if shutil.which("vips"):
            v_out = work / f"flower-{label}-vips-convert-q80.avif"
            run(vips_cmd(tagged_jpg, v_out, w, h, "convert", 80, 0, non_srgb_icc=True))
            (_, vb, vs2, vbm, vb3), = score_both(ref_path, [v_out])
            results.append({"profile": label, "input_sha256": sha256(tagged_jpg), "reference_sha256": sha256(ref_path),
                            "candidate": "vips-icc-convert-q80", "bytes": vb, "ssimulacra2": vs2,
                            "butteraugli_max": vbm, "butteraugli_3norm": vb3, "status": "ok",
                            "semantics": inspect_avif_semantics(v_out),
                            "note": "standalone vips icc_import(--pcs xyz)->scrgb resize"})
            lines.append(f"{label}\tvips-icc-convert-q80\t{vb}\t{vs2:.3f}\t{vbm:.4f}\t{vb3:.4f}\tok\tvips icc_import->scrgb")

            v_ref = subprocess.run(
                [str(x) for x in vips_cmd(tagged_jpg, work / f"flower-{label}-vips-refused.avif",
                                          w, h, "ignore", 80, 1, non_srgb_icc=True)],
                capture_output=True, text=True,
            )
            results.append({"profile": label, "candidate": "vips-ignore-icc-refusal",
                            "status": "refused-as-expected" if v_ref.returncode == 2 else "unexpected-accept",
                            "exit_code": v_ref.returncode, "stderr": v_ref.stderr.strip()})
            lines.append(f"{label}\tvips-ignore-icc-refusal\t0\t-\t-\t-\t"
                         f"{'refused-as-expected' if v_ref.returncode == 2 else 'unexpected-accept'}\t"
                         f"exit={v_ref.returncode}")
        else:
            results.append({"profile": label, "candidate": "vips-icc-convert", "status": "unavailable",
                            "note": "comparator not installed on this host"})
            lines.append(f"{label}\tvips-icc-convert\t-\t-\t-\t-\tunavailable\tnot installed on host")

    (out / "icc-check.tsv").write_text("\n".join(lines) + "\n")
    (out / "icc-check.json").write_text(json.dumps(results, indent=2) + "\n")
    print("\n".join(lines))


# The rav1e-versus-libavif phases left with rav1e (2026-11-15).
RETIRED_PHASES = ("encoder-match", "encoder-check", "encoder-time")
RETIRED_MESSAGE = (
    "phase {phase} was retired on 2026-11-15: it compared rav1e against the "
    "libavif/AOM writer, and rav1e is no longer part of Ferrisma. The recorded "
    "results are in docs/benchmarks/encoder-adoption.md and "
    "docs/benchmarks/M2-avif-encoder-default-evidence-2026-11-12.md.")


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    phase, out = sys.argv[1], Path(sys.argv[2]).resolve()
    if phase in RETIRED_PHASES:
        sys.exit(RETIRED_MESSAGE.format(phase=phase))
    out.mkdir(parents=True, exist_ok=True)
    os.chdir(REPO)
    if IMAGE_SET != "default" and phase not in ("prepare", "match", "time", "stages"):
        sys.exit("selected image sets support prepare, match, time and stages only")
    phases = {"prepare": prepare, "ceiling": ceiling, "match": match, "time": timing, "batch": batch,
              "stages": stages, "sweepmatch": sweep_match, "sweep": sweep, "icc-check": icc_check}
    legacy_all = ("prepare", "ceiling", "match", "time", "batch", "stages", "sweepmatch", "sweep", "icc-check")
    for name in (legacy_all if phase == "all" else [phase]):
        if name not in phases:
            sys.exit(__doc__)
        phases[name](out)


if __name__ == "__main__":
    main()
