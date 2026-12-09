#!/usr/bin/env bash
# Standalone upstream C reference comparator (ImageMagick linear-light Lanczos3
# + libavif avifenc / libaom) for quality-matched AVIF comparisons when Sharp
# or libvips are not installed on the host (issue #61).
#
# Usage: scripts/bench/avifenc-ref.sh INPUT OUTPUT WIDTH HEIGHT [key=value ...]
#   quality=80       avifenc -q (0-100)
#   speed=6          avifenc -s (0-10)
#   chroma=444       444 or 420
#   bitdepth=10      8 or 10 (default 10, matching Ferrisma compare-sharp lane)
#   icc=convert      convert: apply embedded ICC to sRGB2014.icc via LCMS2;
#                    ignore: skip ICC conversion (refused when non_srgb_icc=1)
#   non_srgb_icc=0   set to 1 for non-sRGB ICC inputs so icc=ignore is refused
#   crop=x,y,w,h     upright pixel crop before resize (optional)
#   threads=0        avifenc -j (all when 0)
set -euo pipefail
export LC_ALL=C

if [[ $# -lt 4 ]]; then
  echo "usage: avifenc-ref.sh INPUT OUTPUT WIDTH HEIGHT [key=value ...]" >&2
  exit 2
fi

input=$1
output=$2
width=$3
height=$4
shift 4

quality=80
speed=6
chroma=444
bitdepth=10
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
    speed) speed=$val ;;
    chroma) chroma=$val ;;
    bitdepth) bitdepth=$val ;;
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
  444|420) ;;
  *) echo "chroma must be 444 or 420 (got $chroma)" >&2; exit 2 ;;
esac

case "$bitdepth" in
  8|10) ;;
  *) echo "bitdepth must be 8 or 10 (got $bitdepth)" >&2; exit 2 ;;
esac

case "$icc" in
  convert|ignore) ;;
  *) echo "icc must be convert or ignore (got $icc)" >&2; exit 2 ;;
esac

if [[ "$non_srgb_icc" == "1" && "$icc" == "ignore" ]]; then
  echo "refusing icc=ignore on non-sRGB ICC input: apply icc=convert instead" >&2
  exit 2
fi

for tool in magick avifenc; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    echo "$tool is not available on PATH" >&2
    exit 127
  fi
done

repo=$(cd "$(dirname "$0")/../.." && pwd)
srgb_icc="$repo/assets/icc/sRGB2014.icc"

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

magick_args=("$input" -auto-orient)
if [[ -n "$crop" ]]; then
  IFS=, read -r cx cy cw ch <<< "$crop"
  if [[ -z "${cx:-}" || -z "${cy:-}" || -z "${cw:-}" || -z "${ch:-}" || "$cw" -le 0 || "$ch" -le 0 ]]; then
    echo "crop must be x,y,width,height in upright pixels" >&2
    exit 2
  fi
  magick_args+=(-crop "${cw}x${ch}+${cx}+${cy}" +repage)
fi

if [[ "$icc" == "convert" && -f "$srgb_icc" ]]; then
  profiles=$(magick identify -format '%[profiles]' "$input" 2>/dev/null || true)
  if grep -qi 'icc' <<< "$profiles"; then
    magick_args+=(-profile "$srgb_icc")
  fi
fi

# Linear-light Lanczos3 resize matching Ferrisma's working color space.
magick_args+=(-colorspace RGB -filter Lanczos -resize "${width}x${height}!" -colorspace sRGB -strip)

if [[ "${output##*.}" == "png" ]]; then
  magick "${magick_args[@]}" -depth 8 "PNG24:$output"
  exit 0
fi

# Pass 16-bit PNG when encoding 10-bit AVIF to preserve precision, 8-bit for 8-bit.
png_depth=8
if [[ "$bitdepth" == "10" ]]; then
  png_depth=16
fi
tmp_png="$tmp/resized.png"
magick "${magick_args[@]}" -depth "$png_depth" "PNG24:$tmp_png"

jobs_arg="all"
if [[ "$threads" -gt 0 ]]; then
  jobs_arg="$threads"
fi

avifenc \
  --codec aom \
  --jobs "$jobs_arg" \
  --speed "$speed" \
  --yuv "$chroma" \
  --depth "$bitdepth" \
  --cicp 1/13/6 \
  --range full \
  -q "$quality" \
  "$tmp_png" "$output" >/dev/null
