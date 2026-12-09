#!/usr/bin/env bash
# Standalone libvips CLI comparator for quality-matched AVIF comparisons
# (issue #61, M2 work package 0).
#
# Usage: scripts/bench/vips-avif.sh INPUT OUTPUT WIDTH HEIGHT [key=value ...]
#   quality=50       AVIF Q (0-100; libvips heifsave default is 50)
#   effort=4         AVIF effort (0-9; libvips heifsave default is 4)
#   chroma=444       444 (subsample-mode=off) or 420 (subsample-mode=on)
#   bitdepth=8       8 (default), 10, or 12
#   space=linear     linear: colourspace scrgb before Lanczos3 resize (matches
#                    Ferrisma linear-light resampling); srgb: gamma-space resize
#   icc=convert      convert: apply embedded ICC profile into sRGB via icc_import
#                    (required for non-sRGB ICC inputs); ignore: skip ICC import
#                    (valid only for verified sRGB-tagged inputs, refused when
#                    non_srgb_icc=1)
#   non_srgb_icc=0   set to 1 for non-sRGB ICC inputs so icc=ignore is refused
#   crop=x,y,w,h     upright pixel crop before resize (optional)
#   threads=0        VIPS_CONCURRENCY (0 keeps libvips default / all cores)
#
# Requires `vips` on PATH. Fails with exit code 127 when libvips is absent.
set -euo pipefail
export LC_ALL=C

if [[ $# -lt 4 ]]; then
  echo "usage: vips-avif.sh INPUT OUTPUT WIDTH HEIGHT [key=value ...]" >&2
  exit 2
fi

input=$1
output=$2
width=$3
height=$4
shift 4

quality=50
effort=4
chroma=444
bitdepth=8
space=linear
icc=convert
non_srgb_icc=0
crop=""
threads=0

for arg in "$@"; do
  key=${arg%%=*}
  val=${arg#*=}
  if [[ "$key" == "$arg" ]]; then
    echo "invalid option: $arg" >&2
    exit 2
  fi
  case "$key" in
    quality) quality=$val ;;
    effort) effort=$val ;;
    chroma) chroma=$val ;;
    bitdepth) bitdepth=$val ;;
    space) space=$val ;;
    icc) icc=$val ;;
    non_srgb_icc) non_srgb_icc=$val ;;
    crop) crop=$val ;;
    threads) threads=$val ;;
    *)
      echo "unknown option: $arg" >&2
      exit 2
      ;;
  esac
done

case "$chroma" in
  444) subsample_mode="off" ;;
  420) subsample_mode="on" ;;
  *) echo "chroma must be 444 or 420 (got $chroma)" >&2; exit 2 ;;
esac

case "$space" in
  linear|srgb) ;;
  *) echo "space must be linear or srgb (got $space)" >&2; exit 2 ;;
esac

case "$icc" in
  convert|ignore) ;;
  *) echo "icc must be convert or ignore (got $icc)" >&2; exit 2 ;;
esac

if [[ "$non_srgb_icc" == "1" && "$icc" == "ignore" ]]; then
  echo "refusing icc=ignore on non-sRGB ICC input: apply icc=convert instead" >&2
  exit 2
fi

if ! command -v vips >/dev/null 2>&1; then
  echo "vips CLI is not available on PATH" >&2
  exit 127
fi

if [[ "$threads" -gt 0 ]]; then
  export VIPS_CONCURRENCY="$threads"
fi
export VIPS_NOVECTOR=0

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

# 1. Decode and auto-orient upright.
cur="$tmp/step1.v"
vips autorot "$input" "$cur"

# 2. Optional upright crop before resize.
if [[ -n "$crop" ]]; then
  IFS=, read -r cx cy cw ch <<< "$crop"
  if [[ -z "${cx:-}" || -z "${cy:-}" || -z "${cw:-}" || -z "${ch:-}" || "$cw" -le 0 || "$ch" -le 0 ]]; then
    echo "crop must be x,y,width,height in upright pixels" >&2
    exit 2
  fi
  next="$tmp/step2.v"
  vips extract_area "$cur" "$next" "$cx" "$cy" "$cw" "$ch"
  cur="$next"
fi

# 3. Color profile handling (explicitly convert embedded ICC when requested).
icc_imported=0
if [[ "$icc" == "convert" ]]; then
  if vipsheader -f icc-profile-data "$cur" >/dev/null 2>&1; then
    next="$tmp/step3.v"
    vips icc_import "$cur" "$next" --embedded --pcs xyz --intent relative
    cur="$next"
    icc_imported=1
  fi
fi

# 4. Working color space for resampling.
if [[ "$space" == "linear" ]]; then
  next="$tmp/step4.v"
  vips colourspace "$cur" "$next" scrgb
  cur="$next"
elif [[ "$icc_imported" -eq 1 ]]; then
  next="$tmp/step4.v"
  vips colourspace "$cur" "$next" srgb
  cur="$next"
fi

# 5. Exact-geometry separable Lanczos3 resize.
src_w=$(vipsheader -f width "$cur")
src_h=$(vipsheader -f height "$cur")
scales=$(python3 -c "print(f'{int($width)/int($src_w):.12f} {int($height)/int($src_h):.12f}')")
read -r hscale vscale <<< "$scales"
next="$tmp/step5.v"
vips resize "$cur" "$next" "$hscale" --vscale "$vscale" --kernel lanczos3 --gap 0.0
cur="$next"

# Ensure exact integer target dimensions (guard against 1px rounding).
out_w=$(vipsheader -f width "$cur")
out_h=$(vipsheader -f height "$cur")
if [[ "$out_w" -ne "$width" || "$out_h" -ne "$height" ]]; then
  next="$tmp/step5b.v"
  vips extract_area "$cur" "$next" 0 0 "$width" "$height"
  cur="$next"
fi

# 6. Convert back to sRGB for encoding.
next="$tmp/step6.v"
vips colourspace "$cur" "$next" srgb
cur="$next"

# 7. Encode output (PNG for resize-only ceiling, AVIF via heifsave otherwise).
# Strip metadata/ICC with --keep none to match Ferrisma and Sharp output semantics.
if [[ "${output##*.}" == "png" ]]; then
  vips pngsave "$cur" "$output" --compression 1 --keep none
else
  vips heifsave "$cur" "$output" \
    --compression av1 \
    --Q "$quality" \
    --effort "$effort" \
    --subsample-mode "$subsample_mode" \
    --bitdepth "$bitdepth" \
    --keep none
fi
