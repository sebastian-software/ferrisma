#!/usr/bin/env bash
# Issue #245 hosted x86-64 AVX-512 A/B evaluation (zero Blacksmith; runs on ubuntu-24.04).
# Measures:
#   Track 1A: ferrisma-kernels differential tests + microbenchmarks (scalar/avx2/avx512)
#   Track 1B: ferrisma CLI end-to-end ABBA (--kernel-level=avx2 vs --kernel-level=avx512)
#   Track 1C: ferrisma-libjxl skcms-skx tests + ABBA microbenchmark (hsw vs skx)
#   Track 3:  C originals ABBA headroom on 12 MP still images:
#             - C libaom 3.15.2 (AVX2 vs AVX-512 via AOM_SIMD_CAPS_MASK)
#             - C dav1d 1.5.4   (AVX2 vs AVX-512 ICL via DAV1D_CPU_MASK)
#             - C libjxl 0.13.0 (HWY AVX2 vs HWY AVX3/AVX3_DL/AVX3_ZEN4)
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/../../.." && pwd)
WORK=${WORK:-"$RUNNER_TEMP/simd-eval-x86/work"}
OUT=${OUT:-"$RUNNER_TEMP/simd-eval-x86/out"}
JOBS=${JOBS:-$(getconf _NPROCESSORS_ONLN)}
mkdir -p "$WORK" "$OUT"
WORK=$(cd "$WORK" && pwd)
OUT=$(cd "$OUT" && pwd)

{
  echo "=== Host ==="
  uname -a
  lscpu || true
  rustc --version
  cargo --version
} | tee "$OUT/host-x86.txt"

# Fail fast (<1s) if Azure allocated an older non-AVX-512 VM.
for flag in avx512f avx512bw avx512cd avx512dq avx512vl fma; do
  if ! grep -m1 '^flags' /proc/cpuinfo | grep -qw "$flag"; then
    echo "ERROR: runner CPU lacks required AVX-512 flag '$flag'; re-run to land on an AVX-512 host." >&2
    exit 1
  fi
done
echo "Verified AVX-512 host flags (avx512f/bw/cd/dq/vl + fma)."

# --- Track 1A: ferrisma-kernels AVX-512 differential tests & microbenchmarks ---
echo "## Track 1A: ferrisma-kernels AVX-512" | tee "$OUT/summary-x86.md"
(
  cd "$ROOT"
  cargo run --locked --release -p ferrisma-kernels --example detect \
    | tee "$OUT/kernels-detect.txt"
  cargo test --locked --release -p ferrisma-kernels --test differential -- --nocapture \
    | tee "$OUT/kernels-differential.txt"
  cargo run --locked --release -p ferrisma-kernels --example bench \
    | tee "$OUT/kernels-bench.md"
)
{
  echo ""
  echo "### ferrisma-kernels detect"
  echo '```'
  cat "$OUT/kernels-detect.txt"
  echo '```'
  echo ""
  echo "### ferrisma-kernels microbenchmarks"
  cat "$OUT/kernels-bench.md"
} >> "$OUT/summary-x86.md"

# --- Track 1B: Ferrisma CLI end-to-end ABBA (avx2 vs avx512) ---
(
  cd "$ROOT"
  cargo build --locked --release -p ferrisma --features cli --bin ferrisma
)
CLI="$ROOT/target/release/ferrisma"
DOG_JPG="$ROOT/codecs/libavif-rs/upstream/libavif/tests/data/dog_exif_extended_xmp_icc.jpg"
# Create a 12 MP 16-bit PNG fixture once (dog_exif_extended_xmp_icc.jpg is EXIF-6 upright 3024x4032).
"$CLI" "$DOG_JPG" "$WORK/dog12-16bit.png" 3024 4032 --use-rendered-icc --png-depth=16 --png-compression=fastest >/dev/null

python3 - "$CLI" "$DOG_JPG" "$WORK/dog12-16bit.png" "$WORK" "$OUT/engine-abba-x86.md" <<'PY'
import hashlib, re, statistics, subprocess, sys
from pathlib import Path

cli, dog_jpg, dog_png16, work, out_md = sys.argv[1:]
work = Path(work)

cases = [
    ("12MP jpg->webp 1600w lanczos3 1T", dog_jpg, "out.webp", ["1600", "1200", "--use-rendered-icc", "--filter=lanczos3", "--transform-threads=1", "--encoder-threads=1"]),
    ("12MP jpg->webp 1600w lanczos3 4T", dog_jpg, "out.webp", ["1600", "1200", "--use-rendered-icc", "--filter=lanczos3", "--transform-threads=4", "--encoder-threads=1"]),
    ("12MP jpg->png8 1600w lanczos3 1T", dog_jpg, "out.png", ["1600", "1200", "--use-rendered-icc", "--filter=lanczos3", "--png-compression=fastest", "--transform-threads=1"]),
    ("12MP jpg->png8 1600w area 1T",     dog_jpg, "out.png", ["1600", "1200", "--use-rendered-icc", "--filter=area", "--png-compression=fastest", "--transform-threads=1"]),
    ("12MP jpg->png8 1600w sharpen 1T",  dog_jpg, "out.png", ["1600", "1200", "--use-rendered-icc", "--filter=lanczos3", "--sharpen", "--png-compression=fastest", "--transform-threads=1"]),
    ("12MP jpg->png8 1600w sharpen 4T",  dog_jpg, "out.png", ["1600", "1200", "--use-rendered-icc", "--filter=lanczos3", "--sharpen", "--png-compression=fastest", "--transform-threads=4"]),
    ("12MP jpg->png16 1600w lanczos3 1T",dog_jpg, "out.png", ["1600", "1200", "--use-rendered-icc", "--filter=lanczos3", "--png-depth=16", "--png-compression=fastest", "--transform-threads=1"]),
    ("12MP png16->png16 1600w lanczos3 1T", dog_png16, "out.png", ["1600", "1200", "--filter=lanczos3", "--png-depth=16", "--png-compression=fastest", "--transform-threads=1"]),
]

def run_one(inp, outp, extra, level):
    cmd = [cli, inp, str(outp), *extra, f"--kernel-level={level}"]
    res = subprocess.run(cmd, capture_output=True, text=True, check=True)
    m_tr = re.search(r"transform_us=(\d+)", res.stderr + res.stdout)
    m_tot = re.search(r"total_us=(\d+)", res.stderr + res.stdout)
    m_kl = re.search(r"kernel_level=([^\s]+)", res.stderr + res.stdout)
    h = hashlib.sha256(outp.read_bytes()).hexdigest()[:12]
    return int(m_tr.group(1)) / 1000.0, int(m_tot.group(1)) / 1000.0, (m_kl.group(1) if m_kl else "?"), h

lines = [
    "",
    "### Track 1B: Ferrisma CLI end-to-end ABBA (`avx2` vs `avx512`, 3 ABBA rounds = 6 reps)",
    "| Case | avx2 transform ms | avx512 transform ms | transform Δ | avx2 total ms | avx512 total ms | total Δ | bit-identical? |",
    "| --- | ---: | ---: | ---: | ---: | ---: | ---: | :---: |",
]

for name, inp, ext, extra in cases:
    out_a = work / f"a-{ext}"
    out_b = work / f"b-{ext}"
    # Warmup
    run_one(inp, out_a, extra, "avx2")
    run_one(inp, out_b, extra, "avx512")
    tr_a, tr_b, tot_a, tot_b = [], [], [], []
    hash_a = hash_b = ""
    for _ in range(3):
        for lvl, dst in [("avx2", out_a), ("avx512", out_b), ("avx512", out_b), ("avx2", out_a)]:
            tr, tot, kl, h = run_one(inp, dst, extra, lvl)
            if lvl == "avx2":
                tr_a.append(tr); tot_a.append(tot); hash_a = h
            else:
                tr_b.append(tr); tot_b.append(tot); hash_b = h
    ma_tr, mb_tr = statistics.median(tr_a), statistics.median(tr_b)
    ma_tot, mb_tot = statistics.median(tot_a), statistics.median(tot_b)
    d_tr = (mb_tr - ma_tr) / ma_tr * 100.0
    d_tot = (mb_tot - ma_tot) / ma_tot * 100.0
    same = "yes" if hash_a == hash_b else f"diff (`{hash_a}` vs `{hash_b}`)"
    lines.append(f"| {name} | {ma_tr:.2f} | {mb_tr:.2f} | {d_tr:+.1f}% | {ma_tot:.2f} | {mb_tot:.2f} | {d_tot:+.1f}% | {same} |")

report = "\n".join(lines) + "\n"
Path(out_md).write_text(report)
print(report)
PY
cat "$OUT/engine-abba-x86.md" >> "$OUT/summary-x86.md"

# --- Track 1C: ferrisma-libjxl skcms-skx tests & ABBA microbenchmark ---
(
  cd "$ROOT"
  cargo test --locked --release -p ferrisma-libjxl --features skcms-skx --test skcms_transform \
    | tee "$OUT/skcms-skx-test.txt"
  cargo build --locked --release -p ferrisma-libjxl --example bench_skcms
  cp target/release/examples/bench_skcms "$WORK/bench_skcms_hsw"
  cargo build --locked --release -p ferrisma-libjxl --features skcms-skx --example bench_skcms
  cp target/release/examples/bench_skcms "$WORK/bench_skcms_skx"
)
python3 - "$WORK/bench_skcms_hsw" "$WORK/bench_skcms_skx" "$OUT/skcms-abba-x86.md" <<'PY'
import re, statistics, subprocess, sys
from pathlib import Path

bin_hsw, bin_skx, out_md = sys.argv[1:]
def run(b):
    out = subprocess.check_output([b, "5"], text=True)
    res = {}
    for line in out.splitlines():
        if line.startswith("skcms "):
            m = dict(re.findall(r"(\w+)=([^\s]+)", line))
            res[m["case"]] = (float(m["median_ms"]), m["hash"])
    return res

hsw_runs, skx_runs = {}, {}
for _ in range(3):
    for tag, b, store in [("hsw", bin_hsw, hsw_runs), ("skx", bin_skx, skx_runs), ("skx", bin_skx, skx_runs), ("hsw", bin_hsw, hsw_runs)]:
        for k, (ms, h) in run(b).items():
            store.setdefault(k, []).append((ms, h))

lines = [
    "",
    "### Track 1C: `ferrisma-libjxl` `skcms` ABBA (default HSW AVX2 vs `--features skcms-skx` AVX-512, 12.2 MP)",
    "| Case | HSW (AVX2) ms | SKX (AVX-512) ms | Δ | Speedup | bit-identical? |",
    "| --- | ---: | ---: | ---: | ---: | :---: |",
]
for k in sorted(hsw_runs):
    ma = statistics.median(x[0] for x in hsw_runs[k])
    mb = statistics.median(x[0] for x in skx_runs[k])
    ha = hsw_runs[k][0][1]
    hb = skx_runs[k][0][1]
    d = (mb - ma) / ma * 100.0
    lines.append(f"| `{k}` | {ma:.2f} | {mb:.2f} | {d:+.1f}% | {ma/mb:.2f}× | {'yes' if ha == hb else f'diff ({ha} vs {hb})'} |")
report = "\n".join(lines) + "\n"
Path(out_md).write_text(report)
print(report)
PY
cat "$OUT/skcms-abba-x86.md" >> "$OUT/summary-x86.md"

# --- Track 3A & 3B: C libaom 3.15.2 (AVX2 vs AVX-512) & C dav1d 1.5.4 (AVX2 vs AVX-512 ICL) ---
sudo apt-get update -qq
sudo apt-get install -y -qq cmake ninja-build meson nasm pkg-config clang python3-pil

python3 - "$DOG_JPG" "$WORK/dog12.bmp" "$WORK/dog12.ppm" <<'PY'
import sys
from PIL import Image
im = Image.open(sys.argv[1]).convert("RGB")
im.save(sys.argv[2])
im.save(sys.argv[3])
print("prepared dog12:", im.size)
PY

UPSTREAM_AVIF="$ROOT/codecs/libavif-rs/upstream"
PREFIX="$WORK/c-avif-prefix"
cmake -S "$UPSTREAM_AVIF/aom" -B "$WORK/aom-avx512" -G Ninja \
  -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX="$PREFIX" -DCMAKE_INSTALL_LIBDIR=lib \
  -DENABLE_TESTS=0 -DENABLE_TESTDATA=0 -DENABLE_EXAMPLES=0 -DENABLE_DOCS=0 \
  -DENABLE_TOOLS=0 -DENABLE_APPS=0 -DENABLE_AVX512=1 >"$WORK/aom-cfg.log"
cmake --build "$WORK/aom-avx512" --parallel "$JOBS" --target install >"$WORK/aom-build.log"

meson setup "$WORK/dav1d-rel" "$UPSTREAM_AVIF/dav1d" --buildtype=release --default-library=static \
  --prefix="$PREFIX" --libdir=lib -Denable_tools=false -Denable_tests=false -Denable_examples=false >"$WORK/dav1d-cfg.log"
ninja -C "$WORK/dav1d-rel" -j "$JOBS" install >"$WORK/dav1d-build.log"

PKG_CONFIG_PATH="$PREFIX/lib/pkgconfig" cmake -S "$UPSTREAM_AVIF/libavif" -B "$WORK/libavif-rel" -G Ninja \
  -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX="$PREFIX" -DCMAKE_INSTALL_LIBDIR=lib \
  -DCMAKE_PREFIX_PATH="$PREFIX" -DBUILD_SHARED_LIBS=OFF \
  -DAVIF_CODEC_AOM=SYSTEM -DAVIF_CODEC_DAV1D=SYSTEM -DAVIF_LIBYUV=OFF \
  -DAVIF_LIBSHARPYUV=OFF -DAVIF_BUILD_APPS=OFF -DAVIF_BUILD_TESTS=OFF -DAVIF_BUILD_EXAMPLES=OFF >"$WORK/libavif-cfg.log"
cmake --build "$WORK/libavif-rel" --parallel "$JOBS" --target install >"$WORK/libavif-build.log"

mkdir -p "$WORK/c-bin"
python3 - "$ROOT/codecs/libavif-rs/tools/encode_still.c" "$WORK/c-bin/encode_still.c" <<'PY'
import sys
from pathlib import Path
source = Path(sys.argv[1]).read_text()
call = "        if (avifEncoderWrite(encoder, image, &output) != AVIF_RESULT_OK) {\n"
size = '        printf("bytes=%zu\\n", output.size);\n'
source = source.replace("#include <unistd.h>\n", "#include <time.h>\n#include <unistd.h>\n", 1)
source = source.replace(call, "        struct timespec start, stop;\n"
                        "        clock_gettime(CLOCK_MONOTONIC, &start);\n"
                        "        avifResult written = avifEncoderWrite(encoder, image, &output);\n"
                        "        clock_gettime(CLOCK_MONOTONIC, &stop);\n"
                        "        if (written != AVIF_RESULT_OK) {\n")
source = source.replace(size, '        printf("encode_us=%lld bytes=%zu\\n",\n'
                        "               (long long)(stop.tv_sec - start.tv_sec) * 1000000 +\n"
                        "                   (stop.tv_nsec - start.tv_nsec) / 1000,\n"
                        "               output.size);\n")
Path(sys.argv[2]).write_text(source)
PY

cat >"$WORK/c-bin/decode_still.c" <<'EOF'
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include "avif/avif.h"
void dav1d_set_cpu_flags_mask(unsigned mask);
int main(int argc, char **argv) {
    if (argc != 4) return 2;
    int threads = atoi(argv[1]);
    const char *mask = getenv("DAV1D_CPU_MASK");
    if (mask) dav1d_set_cpu_flags_mask((unsigned)strtoul(mask, NULL, 0));
    FILE *f = fopen(argv[2], "rb");
    if (!f) return 3;
    fseek(f, 0, SEEK_END);
    long sz = ftell(f);
    fseek(f, 0, SEEK_SET);
    uint8_t *buf = malloc((size_t)sz);
    if (!buf || fread(buf, 1, (size_t)sz, f) != (size_t)sz) return 4;
    fclose(f);
    struct timespec s0, s1;
    clock_gettime(CLOCK_MONOTONIC, &s0);
    avifDecoder *dec = avifDecoderCreate();
    dec->codecChoice = AVIF_CODEC_CHOICE_DAV1D;
    dec->maxThreads = threads;
    if (avifDecoderSetIOMemory(dec, buf, (size_t)sz) != AVIF_RESULT_OK) return 5;
    if (avifDecoderParse(dec) != AVIF_RESULT_OK) return 6;
    if (avifDecoderNextImage(dec) != AVIF_RESULT_OK) return 7;
    avifRGBImage rgb;
    avifRGBImageSetDefaults(&rgb, dec->image);
    rgb.format = AVIF_RGB_FORMAT_RGB;
    rgb.depth = 8;
    rgb.chromaUpsampling = AVIF_CHROMA_UPSAMPLING_NEAREST;
    if (avifRGBImageAllocatePixels(&rgb) != AVIF_RESULT_OK) return 8;
    if (avifImageYUVToRGB(dec->image, &rgb) != AVIF_RESULT_OK) return 9;
    clock_gettime(CLOCK_MONOTONIC, &s1);
    FILE *out = fopen(argv[3], "wb");
    if (out) {
        for (uint32_t y = 0; y < rgb.height; ++y)
            fwrite(rgb.pixels + (size_t)y * rgb.rowBytes, 1, (size_t)rgb.width * 3, out);
        fclose(out);
    }
    printf("elapsed_ms=%.3f\n",
           (double)(s1.tv_sec - s0.tv_sec) * 1000.0 + (double)(s1.tv_nsec - s0.tv_nsec) / 1e6);
    avifRGBImageFreePixels(&rgb);
    avifDecoderDestroy(dec);
    free(buf);
    return 0;
}
EOF

cc -O2 -I"$PREFIX/include" -o "$WORK/c-bin/encode_still" "$WORK/c-bin/encode_still.c" \
  "$PREFIX/lib/libavif.a" "$PREFIX/lib/libaom.a" "$PREFIX/lib/libdav1d.a" -lstdc++ -lpthread -lm -ldl
cc -O2 -I"$PREFIX/include" -o "$WORK/c-bin/decode_still" "$WORK/c-bin/decode_still.c" \
  "$PREFIX/lib/libavif.a" "$PREFIX/lib/libaom.a" "$PREFIX/lib/libdav1d.a" -lstdc++ -lpthread -lm -ldl

# Generate 12 MP AVIF fixtures for dav1d decode
"$WORK/c-bin/encode_still" "$WORK/dog12.bmp" "$WORK/dog12-8-420.avif" --quality=60 --speed=6 --depth=8 --threads=1 >/dev/null
"$WORK/c-bin/encode_still" "$WORK/dog12.bmp" "$WORK/dog12-8-444.avif" --quality=60 --speed=6 --depth=8 --yuv444 --threads=1 >/dev/null
"$WORK/c-bin/encode_still" "$WORK/dog12.bmp" "$WORK/dog12-10-420.avif" --quality=60 --speed=6 --depth=10 --threads=1 >/dev/null
"$WORK/c-bin/encode_still" "$WORK/dog12.bmp" "$WORK/dog12-10-444.avif" --quality=60 --speed=6 --depth=10 --yuv444 --threads=1 >/dev/null

python3 - "$WORK/c-bin/encode_still" "$WORK/c-bin/decode_still" "$WORK" "$OUT/avif-c-abba-x86.md" <<'PY'
import hashlib, os, re, statistics, subprocess, sys
from pathlib import Path

enc_bin, dec_bin, work, out_md = sys.argv[1:]
work = Path(work)
bmp = str(work / "dog12.bmp")

# C libaom AVX2 (0x1ff) vs AVX-512 (0x3ff)
enc_cases = [
    ("12MP s6 8b 4:2:0 1T", ["--quality=75", "--speed=6", "--depth=8", "--threads=1"]),
    ("12MP s6 8b 4:2:0 4T", ["--quality=75", "--speed=6", "--depth=8", "--threads=4"]),
    ("12MP s6 8b 4:4:4 4T", ["--quality=75", "--speed=6", "--depth=8", "--yuv444", "--threads=4"]),
    ("12MP s6 10b 4:4:4 4T",["--quality=75", "--speed=6", "--depth=10", "--yuv444", "--threads=4"]),
    ("12MP s4 8b 4:2:0 4T", ["--quality=75", "--speed=4", "--depth=8", "--threads=4"]),
]

def run_enc(flags, mask, dst):
    env = dict(os.environ, AOM_SIMD_CAPS_MASK=mask)
    out = subprocess.check_output([enc_bin, bmp, str(dst), *flags], env=env, text=True)
    us = int(re.search(r"encode_us=(\d+)", out).group(1))
    h = hashlib.sha256(dst.read_bytes()).hexdigest()[:12]
    return us / 1000.0, h

lines = [
    "",
    "### Track 3A: C `libaom 3.15.2` still encode ABBA (`AOM_SIMD_CAPS_MASK=0x1ff` AVX2 vs `0x3ff` AVX-512)",
    "| Case | AVX2 ms | AVX-512 ms | Δ | Speedup | bit-identical? |",
    "| --- | ---: | ---: | ---: | ---: | :---: |",
]
for name, flags in enc_cases:
    oa, ob = work / "ea.avif", work / "eb.avif"
    run_enc(flags, "0x1ff", oa)
    run_enc(flags, "0x3ff", ob)
    a_ms, b_ms = [], []
    ha = hb = ""
    for _ in range(2):
        for tag, mask, dst in [("a", "0x1ff", oa), ("b", "0x3ff", ob), ("b", "0x3ff", ob), ("a", "0x1ff", oa)]:
            ms, h = run_enc(flags, mask, dst)
            if tag == "a": a_ms.append(ms); ha = h
            else: b_ms.append(ms); hb = h
    ma, mb = statistics.median(a_ms), statistics.median(b_ms)
    lines.append(f"| {name} | {ma:.1f} | {mb:.1f} | {(mb-ma)/ma*100:+.1f}% | {ma/mb:.2f}× | {'yes' if ha == hb else f'diff ({ha} vs {hb})'} |")

# C dav1d AVX2 (0x2f) vs AVX-512 ICL (0x3f / unset)
dec_cases = [
    ("12MP 8b 4:2:0 1T",  "1", "dog12-8-420.avif"),
    ("12MP 8b 4:2:0 4T",  "4", "dog12-8-420.avif"),
    ("12MP 8b 4:4:4 1T",  "1", "dog12-8-444.avif"),
    ("12MP 10b 4:2:0 1T", "1", "dog12-10-420.avif"),
    ("12MP 10b 4:4:4 1T", "1", "dog12-10-444.avif"),
    ("12MP 10b 4:4:4 4T", "4", "dog12-10-444.avif"),
]

def run_dec(threads, fname, mask, dst):
    env = dict(os.environ)
    if mask is None:
        env.pop("DAV1D_CPU_MASK", None)
    else:
        env["DAV1D_CPU_MASK"] = mask
    out = subprocess.check_output([dec_bin, threads, str(work / fname), str(dst)], env=env, text=True)
    ms = float(re.search(r"elapsed_ms=([0-9.]+)", out).group(1))
    h = hashlib.sha256(dst.read_bytes()).hexdigest()[:12]
    return ms, h

lines += [
    "",
    "### Track 3B: C `dav1d 1.5.4` still decode ABBA (`DAV1D_CPU_MASK=0x2f` AVX2 vs unrestricted AVX-512 ICL)",
    "| Case | AVX2 ms | AVX-512 ICL ms | Δ | Speedup | bit-identical? |",
    "| --- | ---: | ---: | ---: | ---: | :---: |",
]
for name, threads, fname in dec_cases:
    oa, ob = work / "da.raw", work / "db.raw"
    run_dec(threads, fname, "0x2f", oa)
    run_dec(threads, fname, None, ob)
    a_ms, b_ms = [], []
    ha = hb = ""
    for _ in range(3):
        for tag, mask, dst in [("a", "0x2f", oa), ("b", None, ob), ("b", None, ob), ("a", "0x2f", oa)]:
            ms, h = run_dec(threads, fname, mask, dst)
            if tag == "a": a_ms.append(ms); ha = h
            else: b_ms.append(ms); hb = h
    ma, mb = statistics.median(a_ms), statistics.median(b_ms)
    lines.append(f"| {name} | {ma:.1f} | {mb:.1f} | {(mb-ma)/ma*100:+.1f}% | {ma/mb:.2f}× | {'yes' if ha == hb else f'diff ({ha} vs {hb})'} |")

report = "\n".join(lines) + "\n"
Path(out_md).write_text(report)
print(report)
PY
cat "$OUT/avif-c-abba-x86.md" >> "$OUT/summary-x86.md"

# --- Track 3C: C libjxl Highway AVX2 vs AVX-512 (AVX3_DL + AVX3_ZEN4) ---
UPSTREAM_JXL="$ROOT/codecs/libjxl-rs/upstream/libjxl"
if [[ ! -f "$UPSTREAM_JXL/CMakeLists.txt" ]]; then
  git -C "$ROOT" submodule update --init codecs/libjxl-rs/upstream/libjxl
fi
for dep in highway brotli skcms; do
  if [[ -z "$(ls -A "$UPSTREAM_JXL/third_party/$dep" 2>/dev/null)" ]]; then
    git -C "$UPSTREAM_JXL" submodule update --init "third_party/$dep"
  fi
done

JXL_COMMON=(
  -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_POLICY_VERSION_MINIMUM=3.5
  -DCMAKE_C_COMPILER=clang -DCMAKE_CXX_COMPILER=clang++
  -DBUILD_TESTING=OFF -DBUILD_SHARED_LIBS=OFF
  -DJPEGXL_ENABLE_TOOLS=ON -DJPEGXL_ENABLE_DEVTOOLS=OFF -DJPEGXL_ENABLE_BENCHMARK=OFF
  -DJPEGXL_ENABLE_EXAMPLES=OFF -DJPEGXL_ENABLE_DOXYGEN=OFF -DJPEGXL_ENABLE_MANPAGES=OFF
  -DJPEGXL_ENABLE_JNI=OFF -DJPEGXL_ENABLE_SJPEG=OFF -DJPEGXL_ENABLE_OPENEXR=OFF
  -DJPEGXL_ENABLE_SKCMS=ON -DJPEGXL_ENABLE_VIEWERS=OFF -DJPEGXL_ENABLE_PLUGINS=OFF
  -DJPEGXL_ENABLE_FUZZERS=OFF -DJPEGXL_ENABLE_TCMALLOC=OFF -DJPEGXL_BUNDLE_LIBPNG=OFF
  -DHWY_ENABLE_CONTRIB=OFF -DHWY_ENABLE_EXAMPLES=OFF
  -DCMAKE_DISABLE_FIND_PACKAGE_GIF=ON -DCMAKE_DISABLE_FIND_PACKAGE_JPEG=ON
  -DCMAKE_DISABLE_FIND_PACKAGE_PNG=ON -DCMAKE_DISABLE_FIND_PACKAGE_ZLIB=ON
)

cmake -S "$UPSTREAM_JXL" -B "$WORK/jxl-avx2" "${JXL_COMMON[@]}" \
  -DJPEGXL_ENABLE_HWY_AVX3=OFF -DJPEGXL_ENABLE_HWY_AVX3_DL=OFF \
  -DJPEGXL_ENABLE_HWY_AVX3_ZEN4=OFF -DJPEGXL_ENABLE_HWY_AVX3_SPR=OFF >"$WORK/jxl-avx2-cfg.log"
cmake --build "$WORK/jxl-avx2" --parallel "$JOBS" --target cjxl djxl >"$WORK/jxl-avx2-build.log"

cmake -S "$UPSTREAM_JXL" -B "$WORK/jxl-avx512" "${JXL_COMMON[@]}" \
  -DJPEGXL_ENABLE_HWY_AVX3=ON -DJPEGXL_ENABLE_HWY_AVX3_DL=ON \
  -DJPEGXL_ENABLE_HWY_AVX3_ZEN4=ON -DJPEGXL_ENABLE_HWY_AVX3_SPR=OFF >"$WORK/jxl-avx512-cfg.log"
cmake --build "$WORK/jxl-avx512" --parallel "$JOBS" --target cjxl djxl >"$WORK/jxl-avx512-build.log"

"$WORK/jxl-avx2/tools/cjxl" "$WORK/dog12.ppm" "$WORK/dog12-vardct.jxl" -e 7 -d 1 --num_threads=0 >/dev/null 2>&1
"$WORK/jxl-avx2/tools/cjxl" "$WORK/dog12.ppm" "$WORK/dog12-lossless.jxl" -d 0 -e 2 --codestream_level=10 --buffering=0 --num_threads=0 >/dev/null 2>&1

python3 - "$WORK/jxl-avx2/tools" "$WORK/jxl-avx512/tools" "$WORK" "$OUT/jxl-c-abba-x86.md" <<'PY'
import hashlib, re, statistics, subprocess, sys
from pathlib import Path

d_avx2, d_avx512, work, out_md = Path(sys.argv[1]), Path(sys.argv[2]), Path(sys.argv[3]), Path(sys.argv[4])

def parse_mp_ms(stderr, w=4032, h=3024):
    m = re.search(r"([0-9.]+)\s+MP/s", stderr)
    assert m, f"failed to parse MP/s from:\n{stderr}"
    mps = float(m.group(1))
    return (w * h / 1e6) / mps * 1000.0

def run_jxl(tool_dir, cmd_args, check_out=None):
    res = subprocess.run([str(tool_dir / cmd_args[0]), *cmd_args[1:]], capture_output=True, text=True, check=True)
    ms = parse_mp_ms(res.stderr + "\n" + res.stdout)
    h = hashlib.sha256(Path(check_out).read_bytes()).hexdigest()[:12] if check_out else "-"
    return ms, h

cases = [
    ("12MP decode VarDCT 1T",   ["djxl", str(work / "dog12-vardct.jxl"), "--disable_output", "--num_threads=0"], None, 3),
    ("12MP decode VarDCT 4T",   ["djxl", str(work / "dog12-vardct.jxl"), "--disable_output", "--num_threads=4"], None, 3),
    ("12MP decode Lossless 1T", ["djxl", str(work / "dog12-lossless.jxl"), "--disable_output", "--num_threads=0"], None, 3),
    ("12MP decode Lossless 4T", ["djxl", str(work / "dog12-lossless.jxl"), "--disable_output", "--num_threads=4"], None, 3),
    ("12MP encode Lossless e2 1T", ["cjxl", str(work / "dog12.ppm"), "{OUT}", "-d", "0", "-e", "2", "--codestream_level=10", "--buffering=0", "--num_threads=0"], "ll.jxl", 3),
    ("12MP encode VarDCT e7 d1 1T",["cjxl", str(work / "dog12.ppm"), "{OUT}", "-e", "7", "-d", "1", "--num_threads=0"], "vd.jxl", 2),
    ("12MP encode VarDCT e7 d1 4T",["cjxl", str(work / "dog12.ppm"), "{OUT}", "-e", "7", "-d", "1", "--num_threads=4"], "vd4.jxl", 2),
]

lines = [
    "",
    "### Track 3C: C `libjxl` Highway ABBA (AVX2 vs AVX3/AVX3_DL/AVX3_ZEN4)",
    "| Case | HWY AVX2 ms | HWY AVX-512 ms | Δ | Speedup | bit-identical? |",
    "| --- | ---: | ---: | ---: | ---: | :---: |",
]
for name, args_tpl, out_name, rounds in cases:
    def mk(tag):
        if out_name is None:
            return args_tpl, None
        p = str(work / f"{tag}-{out_name}")
        return [p if a == "{OUT}" else a for a in args_tpl], p
    a_args, a_out = mk("avx2")
    b_args, b_out = mk("avx512")
    run_jxl(d_avx2, a_args, a_out)
    run_jxl(d_avx512, b_args, b_out)
    a_ms, b_ms = [], []
    ha = hb = "-"
    for _ in range(rounds):
        for tag, td, args, op in [("a", d_avx2, a_args, a_out), ("b", d_avx512, b_args, b_out), ("b", d_avx512, b_args, b_out), ("a", d_avx2, a_args, a_out)]:
            ms, h = run_jxl(td, args, op)
            if tag == "a": a_ms.append(ms); ha = h
            else: b_ms.append(ms); hb = h
    ma, mb = statistics.median(a_ms), statistics.median(b_ms)
    same = "-" if out_name is None else ("yes" if ha == hb else f"diff ({ha} vs {hb})")
    lines.append(f"| {name} | {ma:.1f} | {mb:.1f} | {(mb-ma)/ma*100:+.1f}% | {ma/mb:.2f}× | {same} |")

report = "\n".join(lines) + "\n"
out_md.write_text(report)
print(report)
PY
cat "$OUT/jxl-c-abba-x86.md" >> "$OUT/summary-x86.md"

echo "================ FULL X86 SUMMARY ================"
cat "$OUT/summary-x86.md"
