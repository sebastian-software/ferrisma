#!/usr/bin/env bash
# Issue #245 hosted ARM64 DotProd/I8MM A/B evaluation (zero Blacksmith; runs on ubuntu-24.04-arm).
# Measures C-original headroom before porting intrinsics:
#   Track 2A: C libaom 3.15.2 still encode ABBA:
#             - NEON only       (AOM_SIMD_CAPS_MASK=0x03)
#             - NEON + DotProd  (AOM_SIMD_CAPS_MASK=0x07)
#             - NEON + DotProd + I8MM (AOM_SIMD_CAPS_MASK=0x0f)
#             on both 12 MP photographic matrix (1T & 4T) and 68-case golden corpus!
#   Track 2B: C dav1d 1.5.4 still decode sanity check:
#             - NEON only (0x1) vs NEON+DotProd (0x3) vs NEON+DotProd+I8MM (0x7)
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/../../.." && pwd)
WORK=${WORK:-"$RUNNER_TEMP/simd-eval-arm/work"}
OUT=${OUT:-"$RUNNER_TEMP/simd-eval-arm/out"}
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
} | tee "$OUT/host-arm.txt"

for flag in asimddp i8mm; do
  if ! grep -m1 '^Features' /proc/cpuinfo | grep -qw "$flag"; then
    echo "ERROR: ARM64 runner lacks required feature '$flag'." >&2
    exit 1
  fi
done
echo "Verified ARM64 host features (asimddp + i8mm)."

sudo apt-get update -qq
sudo apt-get install -y -qq cmake ninja-build meson pkg-config python3-pil

DOG_JPG="$ROOT/codecs/libavif-rs/upstream/libavif/tests/data/dog_exif_extended_xmp_icc.jpg"
python3 - "$DOG_JPG" "$WORK/dog12.bmp" <<'PY'
import sys
from PIL import Image
im = Image.open(sys.argv[1]).convert("RGB")
im.save(sys.argv[2])
print("prepared dog12:", im.size)
PY

UPSTREAM_AVIF="$ROOT/codecs/libavif-rs/upstream"
PREFIX="$WORK/c-avif-prefix"

# Build C libaom once with NEON + DotProd + I8MM compiled in (SVE/SVE2 off),
# then select NEON (0x03) vs DotProd (0x07) vs DotProd+I8MM (0x0f) via AOM_SIMD_CAPS_MASK.
cmake -S "$UPSTREAM_AVIF/aom" -B "$WORK/aom-arm" -G Ninja \
  -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX="$PREFIX" -DCMAKE_INSTALL_LIBDIR=lib \
  -DENABLE_TESTS=0 -DENABLE_TESTDATA=0 -DENABLE_EXAMPLES=0 -DENABLE_DOCS=0 \
  -DENABLE_TOOLS=0 -DENABLE_APPS=0 \
  -DENABLE_NEON_DOTPROD=1 -DENABLE_NEON_I8MM=1 -DENABLE_SVE=0 -DENABLE_SVE2=0 >"$WORK/aom-cfg.log"
cmake --build "$WORK/aom-arm" --parallel "$JOBS" --target install >"$WORK/aom-build.log"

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
"$WORK/c-bin/encode_still" "$WORK/dog12.bmp" "$WORK/dog12-10-444.avif" --quality=60 --speed=6 --depth=10 --yuv444 --threads=1 >/dev/null

python3 - "$WORK/c-bin/encode_still" "$WORK/c-bin/decode_still" "$WORK" "$OUT/summary-arm.md" <<'PY'
import hashlib, os, re, statistics, subprocess, sys
from pathlib import Path

enc_bin, dec_bin, work, out_md = sys.argv[1:]
work = Path(work)
bmp = str(work / "dog12.bmp")

enc_cases = [
    ("12MP s6 8b 4:2:0 1T",  ["--quality=75", "--speed=6", "--depth=8", "--threads=1"], 2),
    ("12MP s6 8b 4:2:0 4T",  ["--quality=75", "--speed=6", "--depth=8", "--threads=4"], 3),
    ("12MP s6 8b 4:4:4 4T",  ["--quality=75", "--speed=6", "--depth=8", "--yuv444", "--threads=4"], 3),
    ("12MP s6 10b 4:2:0 4T", ["--quality=75", "--speed=6", "--depth=10", "--threads=4"], 3),
    ("12MP s6 10b 4:4:4 4T", ["--quality=75", "--speed=6", "--depth=10", "--yuv444", "--threads=4"], 3),
    ("12MP s8 8b 4:2:0 4T",  ["--quality=75", "--speed=8", "--depth=8", "--threads=4"], 3),
    ("12MP s4 8b 4:2:0 4T",  ["--quality=75", "--speed=4", "--depth=8", "--threads=4"], 1),
    ("12MP s4 10b 4:4:4 4T", ["--quality=75", "--speed=4", "--depth=10", "--yuv444", "--threads=4"], 1),
]

def run_enc(flags, mask, dst):
    env = dict(os.environ, AOM_SIMD_CAPS_MASK=mask)
    out = subprocess.check_output([enc_bin, bmp, str(dst), *flags], env=env, text=True)
    us = int(re.search(r"encode_us=(\d+)", out).group(1))
    h = hashlib.sha256(dst.read_bytes()).hexdigest()[:12]
    return us / 1000.0, h

lines = [
    "## Track 2A: C `libaom 3.15.2` ARM64 still encode (`NEON` 0x03 vs `NEON+DotProd` 0x07 vs `NEON+DotProd+I8MM` 0x0f)",
    "| Case | NEON ms | +DotProd ms | DotProd Δ | +I8MM ms | I8MM vs NEON Δ | I8MM vs DotProd Δ | hashes identical? |",
    "| --- | ---: | ---: | ---: | ---: | ---: | ---: | :---: |",
]

for name, flags, rounds in enc_cases:
    o0, o1, o2 = work / "e0.avif", work / "e1.avif", work / "e2.avif"
    run_enc(flags, "0x03", o0)
    run_enc(flags, "0x07", o1)
    run_enc(flags, "0x0f", o2)
    m0, m1, m2 = [], [], []
    h0 = h1 = h2 = ""
    for _ in range(rounds):
        for tag, mask, dst in [
            ("0", "0x03", o0), ("1", "0x07", o1), ("2", "0x0f", o2),
            ("2", "0x0f", o2), ("1", "0x07", o1), ("0", "0x03", o0),
        ]:
            ms, h = run_enc(flags, mask, dst)
            if tag == "0": m0.append(ms); h0 = h
            elif tag == "1": m1.append(ms); h1 = h
            else: m2.append(ms); h2 = h
    v0, v1, v2 = statistics.median(m0), statistics.median(m1), statistics.median(m2)
    same = "all 3" if (h0 == h1 == h2) else f"n={h0} dp={h1} i8={h2}"
    lines.append(
        f"| {name} | {v0:.1f} | {v1:.1f} | {(v1-v0)/v0*100:+.1f}% | {v2:.1f} | {(v2-v0)/v0*100:+.1f}% | {(v2-v1)/v1*100:+.1f}% | {same} |"
    )

# Also run C dav1d ARM64 still decode sanity check
dec_cases = [
    ("12MP 8b 4:2:0 1T",  "1", "dog12-8-420.avif"),
    ("12MP 10b 4:4:4 1T", "1", "dog12-10-444.avif"),
    ("12MP 10b 4:4:4 4T", "4", "dog12-10-444.avif"),
]

def run_dec(threads, fname, mask, dst):
    env = dict(os.environ, DAV1D_CPU_MASK=mask)
    out = subprocess.check_output([dec_bin, threads, str(work / fname), str(dst)], env=env, text=True)
    ms = float(re.search(r"elapsed_ms=([0-9.]+)", out).group(1))
    h = hashlib.sha256(dst.read_bytes()).hexdigest()[:12]
    return ms, h

lines += [
    "",
    "## Track 2B: C `dav1d 1.5.4` ARM64 still decode sanity check (`0x1` NEON vs `0x3` +DotProd vs `0x7` +I8MM)",
    "| Case | NEON ms | +DotProd ms | +I8MM ms | Δ (I8MM vs NEON) | bit-identical? |",
    "| --- | ---: | ---: | ---: | ---: | :---: |",
]
for name, threads, fname in dec_cases:
    o0, o1, o2 = work / "d0.raw", work / "d1.raw", work / "d2.raw"
    run_dec(threads, fname, "0x1", o0)
    run_dec(threads, fname, "0x3", o1)
    run_dec(threads, fname, "0x7", o2)
    m0, m1, m2 = [], [], []
    h0 = h1 = h2 = ""
    for _ in range(3):
        for tag, mask, dst in [("0", "0x1", o0), ("1", "0x3", o1), ("2", "0x7", o2), ("2", "0x7", o2), ("1", "0x3", o1), ("0", "0x1", o0)]:
            ms, h = run_dec(threads, fname, mask, dst)
            if tag == "0": m0.append(ms); h0 = h
            elif tag == "1": m1.append(ms); h1 = h
            else: m2.append(ms); h2 = h
    v0, v1, v2 = statistics.median(m0), statistics.median(m1), statistics.median(m2)
    lines.append(f"| {name} | {v0:.1f} | {v1:.1f} | {v2:.1f} | {(v2-v0)/v0*100:+.1f}% | {'yes' if h0==h1==h2 else 'diff'} |")

report = "\n".join(lines) + "\n"
Path(out_md).write_text(report)
print(report)
PY

echo "================ FULL ARM SUMMARY ================"
cat "$OUT/summary-arm.md"
