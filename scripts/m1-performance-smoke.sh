#!/usr/bin/env bash
# Deterministic performance feasibility smoke on a synthetic SDR image, run by
# .github/workflows/m1-performance-smoke.yml (Linux, libvips and Sharp
# installed). This is NOT a color- or perceptual-quality-matched Sharp/libvips
# benchmark.
#
# Ferrisma runs with the engine's current defaults: AVIF output through the
# workspace libavif/AOM writer (the only AVIF encoder since rav1e left on
# 2026-11-15). Smoke results recorded before that day encoded with rav1e
# (ravif) and are rav1e-only (docs/benchmarks/M1-protocol.md).
#
# It also runs on a developer machine: without libvips the input JPEG comes
# from cjpeg (libjpeg-turbo) and the libvips rows are left out; on macOS peak
# RSS comes from BSD time -l. Rows of such a run are not comparable with the
# workflow's.
set -euo pipefail
export LC_ALL=C

command -v cargo >/dev/null || { echo "Rust cargo required" >&2; exit 2; }
[[ -x /usr/bin/time ]] || { echo "/usr/bin/time required" >&2; exit 2; }
vips_available=0
if command -v vips >/dev/null && command -v vipsthumbnail >/dev/null; then
    vips_available=1
elif ! command -v cjpeg >/dev/null; then
    echo "libvips (vips, vipsthumbnail) or cjpeg required to make the input" >&2
    exit 2
fi

repo_dir=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$repo_dir/target"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
python3 - "$tmp/source.ppm" <<'PY'
from pathlib import Path
import sys

width, height = 1280, 853
with Path(sys.argv[1]).open("wb") as file:
    file.write(f"P6\n{width} {height}\n255\n".encode("ascii"))
    for y in range(height):
        line = bytearray(width * 3)
        for x in range(width):
            i = x * 3
            line[i] = (x * 11 + y * 3) & 255
            line[i + 1] = ((x // 3) ^ (y * 5)) & 255
            line[i + 2] = ((x * x // 71) + y) & 255
        file.write(line)
PY
if [[ $vips_available == 1 ]]; then
    vips copy "$tmp/source.ppm" "$tmp/source.jpg[Q=90]"
    jpeg_maker="vips copy Q=90"
else
    cjpeg -quality 90 -outfile "$tmp/source.jpg" "$tmp/source.ppm"
    jpeg_maker="cjpeg -quality 90 (no libvips; not the workflow's input bytes)"
fi

# Runs a command under /usr/bin/time into the file $1 as "elapsed,peak_rss_kib".
timed() {
    local out=$1
    shift
    if [[ "$(uname)" == Darwin ]]; then
        /usr/bin/time -l "$@" 2> "$out.raw" || { cat "$out.raw" >&2; return 1; }
        awk '/ real /{elapsed = $1} /maximum resident set size/{rss = int($1 / 1024)}
            END {printf "%s,%d\n", elapsed, rss}' "$out.raw" > "$out"
    else
        /usr/bin/time -f '%e,%M' -o "$out" "$@"
    fi
}

{
    echo "# M1 synthetic performance smoke; NOT equivalent image fidelity"
    echo "# Synthetic input: 1280x853 deterministic gradient; JPEG Q=90 ($jpeg_maker)"
    echo "# Output 640x427, 2 iterations each; encoder quality labels not comparable"
    echo "# Ferrisma: git $(git -C "$repo_dir" rev-parse --short HEAD 2>/dev/null || echo unknown);" \
        "AVIF output through libavif-rs/AOM (workspace), speed 10, 10-bit"
    uname -a
    rustc --version
    if [[ $vips_available == 1 ]]; then vips --version; else echo "libvips: not available"; fi
    if [[ -r /proc/cpuinfo ]]; then
        echo "# CPU: $(grep -m1 'model name' /proc/cpuinfo | cut -d: -f2-)"
    else
        echo "# CPU: $(sysctl -n machdep.cpu.brand_string 2>/dev/null || uname -m)"
    fi
} > "$repo_dir/target/m1-benchmark-environment.txt"

(cd "$repo_dir" && cargo build --release --locked -p ferrisma --features cli --bin ferrisma)
bin=${CARGO_TARGET_DIR:-$repo_dir/target}/release/ferrisma
csv="$repo_dir/target/m1-benchmark-smoke.csv"
echo "backend,iteration,elapsed_seconds,peak_rss_kib,output_bytes,comparable_quality" > "$csv"
for iteration in 1 2; do
    timed "$tmp/ferrisma-time" \
        "$bin" \
        "$tmp/source.jpg" "$tmp/ferrisma.avif" 640 427 \
        --assume-srgb --avif-quality=80 --avif-speed=10 --avif-depth=10 --budget-mb=192 \
        > "$tmp/ferrisma-log"
    IFS=, read -r elapsed rss < "$tmp/ferrisma-time"
    bytes=$(wc -c < "$tmp/ferrisma.avif" | tr -d ' ')
    printf 'ferrisma,%s,%s,%s,%s,no\n' "$iteration" "$elapsed" "$rss" "$bytes" >> "$csv"

    # libvips uses a different filter, color pipeline and AV1 encoder.
    # The result is useful as a feasibility comparator only.
    if [[ $vips_available == 0 ]]; then
        echo "libvips not installed; no libvips rows" >&2
    elif timed "$tmp/vips-time" \
        vipsthumbnail "$tmp/source.jpg" --linear --size=640x427 \
        --output="$tmp/vips.avif[Q=80,effort=0]" \
        > "$tmp/vips-log" 2>&1; then
        IFS=, read -r elapsed rss < "$tmp/vips-time"
        bytes=$(wc -c < "$tmp/vips.avif" | tr -d ' ')
        printf 'libvips,%s,%s,%s,%s,no\n' "$iteration" "$elapsed" "$rss" "$bytes" >> "$csv"
    else
        echo "libvips AVIF output unavailable; collecting resize-only PNG baseline:" >&2
        cat "$tmp/vips-log" >&2
        timed "$tmp/vips-png-time" \
            vipsthumbnail "$tmp/source.jpg" --linear --size=640x427 \
            --output="$tmp/vips-resized.png" \
            > "$tmp/vips-png-log" 2>&1
        IFS=, read -r elapsed rss < "$tmp/vips-png-time"
        bytes=$(wc -c < "$tmp/vips-resized.png" | tr -d ' ')
        printf 'libvips-png-resize-only,%s,%s,%s,%s,no\n' \
            "$iteration" "$elapsed" "$rss" "$bytes" >> "$csv"
    fi

    if [[ -n "${M1_SHARP_NODE_MODULES:-}" ]] \
        && NODE_PATH="$M1_SHARP_NODE_MODULES" \
            timed "$tmp/sharp-time" \
            node "$repo_dir/scripts/m1-sharp-smoke.cjs" \
                "$tmp/source.jpg" "$tmp/sharp.avif" \
                > "$tmp/sharp-log" 2>&1; then
        IFS=, read -r elapsed rss < "$tmp/sharp-time"
        bytes=$(wc -c < "$tmp/sharp.avif" | tr -d ' ')
        printf 'sharp-avif,%s,%s,%s,%s,no\n' "$iteration" "$elapsed" "$rss" "$bytes" >> "$csv"
    else
        printf 'sharp-avif,%s,,,,no\n' "$iteration" >> "$csv"
        echo "Sharp AVIF smoke unavailable (see logs); NOT a parity claim" >&2
        if [[ -f "$tmp/sharp-log" ]]; then cat "$tmp/sharp-log" >&2; fi
    fi
done

echo "M1 smoke results (not fair equal-quality performance claims):"
cat "$csv"
