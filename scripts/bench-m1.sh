#!/usr/bin/env bash
# Reproducible Ferrisma single-image measurements.
# Usage: scripts/bench-m1.sh INPUT WIDTH HEIGHT [REPETITIONS]
# Set FERRISMA_PROFILE=strict|assume-srgb|rendered-icc,
# FERRISMA_FILTER=area|lanczos and, for AVIF input,
# FERRISMA_AVIF_DECODER=default|dav1d|libaom. No quality parity with other
# tools is implied.
#
# The run uses the engine's current defaults and prints them to stderr: AVIF
# output through the workspace libavif/AOM writer (the only AVIF encoder since
# rav1e left on 2026-11-15), AVIF input through the dav1d port (the default
# since 2026-11-22, ADR-0031), JPEG XL input through libjxl-rs. Results taken
# before 2026-11-15 encoded with rav1e and are not comparable
# (docs/benchmarks/M1-protocol.md, "rav1e-only").
# Peak RSS comes from GNU time (Linux, KiB) or BSD time -l (macOS, bytes,
# converted to KiB).
set -euo pipefail

if [[ $# -lt 3 || $# -gt 4 ]]; then
  echo "Usage: $0 INPUT WIDTH HEIGHT [REPETITIONS]" >&2
  exit 2
fi

input=$1
width=$2
height=$3
repeats=${4:-5}
profile=${FERRISMA_PROFILE:-strict}
filter=${FERRISMA_FILTER:-lanczos}
quality=${FERRISMA_QUALITY:-80}
speed=${FERRISMA_SPEED:-6}
budget=${FERRISMA_BUDGET_MB:-512}
avif_decoder=${FERRISMA_AVIF_DECODER:-default}

case "$profile" in
  strict) policy_args=() ;;
  assume-srgb) policy_args=(--assume-srgb) ;;
  rendered-icc) policy_args=(--use-rendered-icc) ;;
  *) echo "Invalid FERRISMA_PROFILE" >&2; exit 2 ;;
esac
case "$filter" in
  area) filter_args=(--filter=area) ;;
  lanczos | lanczos3) filter_args=() ;;
  *) echo "Invalid FERRISMA_FILTER" >&2; exit 2 ;;
esac
case "$avif_decoder" in
  default) decoder_args=() ;;
  dav1d | libaom) decoder_args=("--avif-decoder=$avif_decoder") ;;
  *) echo "Invalid FERRISMA_AVIF_DECODER" >&2; exit 2 ;;
esac
for value in "$width" "$height" "$repeats" "$budget"; do
  [[ "$value" =~ ^[1-9][0-9]*$ ]] || { echo "Expected positive integer: $value" >&2; exit 2; }
done
[[ -f "$input" ]] || { echo "Input missing: $input" >&2; exit 2; }
command -v cargo >/dev/null || { echo "Cargo is required" >&2; exit 2; }
[[ -x /usr/bin/time ]] || { echo "/usr/bin/time is required" >&2; exit 2; }
if [[ "$avif_decoder" != default && "$input" != *.avif ]]; then
  echo "FERRISMA_AVIF_DECODER applies to AVIF input only" >&2
  exit 2
fi
if [[ "$avif_decoder" == default ]]; then
  decoder_note="dav1d port (default)"
else
  decoder_note="$avif_decoder port (--avif-decoder)"
fi

repo=$(cd "$(dirname "$0")/.." && pwd)
echo "# Ferrisma M1 performance run (not a libvips/Sharp quality parity claim)" >&2
echo "# git: $(git -C "$repo" rev-parse --short HEAD 2>/dev/null || echo unknown)" >&2
echo "# AVIF encoder: libavif-rs/AOM (workspace); AVIF input decoder: $decoder_note; JPEG XL input: libjxl-rs" >&2
rustc --version >&2
uname -a >&2
(cd "$repo" && cargo build --release --locked -p ferrisma --features cli --bin ferrisma) >&2
bin=${CARGO_TARGET_DIR:-$repo/target}/release/ferrisma
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT

# Runs the command under /usr/bin/time; prints "elapsed_seconds,peak_rss_kib".
timed() {
  if [[ "$(uname)" == Darwin ]]; then
    /usr/bin/time -l "$@" > /dev/null 2> "$scratch/time.txt" || { cat "$scratch/time.txt" >&2; return 1; }
    awk '/ real /{elapsed = $1} /maximum resident set size/{rss = int($1 / 1024)}
      END {printf "%s,%d\n", elapsed, rss}' "$scratch/time.txt"
  else
    /usr/bin/time -f '%e,%M' -o "$scratch/time.txt" "$@" > /dev/null || return 1
    cat "$scratch/time.txt"
  fi
}

# Bash 3.2 (macOS) treats an expanded empty array as unbound under set -u.
args=(${policy_args[@]+"${policy_args[@]}"} ${filter_args[@]+"${filter_args[@]}"}
  ${decoder_args[@]+"${decoder_args[@]}"}
  "--avif-quality=$quality" "--avif-speed=$speed" "--avif-depth=10" "--budget-mb=$budget")
echo "iteration,elapsed_seconds,peak_rss_kib,output_bytes"
for ((i=1; i<=repeats; i++)); do
  timings=$(timed "$bin" "$input" "$scratch/output.avif" "$width" "$height" "${args[@]}") \
    || { echo "ferrisma failed on iteration $i" >&2; exit 1; }
  bytes=$(wc -c < "$scratch/output.avif" | tr -d ' ')
  printf '%s,%s,%s\n' "$i" "$timings" "$bytes"
done
