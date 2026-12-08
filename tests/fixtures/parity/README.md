# Format-parity fixtures (ADR-0043 D5)

Files for the rows of `tests/format_parity.rs` that had no fixture in the
repository: a property only counts as supported in a format once a real
file carries it. Each file is written by an original tool or derived from a
tracked file by a documented byte patch; nothing here is hand-edited.

| File | What it carries | Made by | SHA-256 |
| --- | --- | --- | --- |
| `rgb-p3-icc.jxl` | 16 x 8 RGB8, lossless, with an embedded ICC profile (`../icc/display-p3-gamma22.icc`, unchanged) instead of an enum color encoding | `cjxl` | `37862bf386c1d596ba2e7b91170262afe5f1a7e0b6054b23066b47291eadec79` |
| `gray-gamma22.icc` | ICC v2.1 monitor profile, color space `GRAY`, PCS XYZ, D50 white, one `kTRC` gamma curve 2.19921875 (u8Fixed8 `0x0233`) | `tools/make.py` | `2c1f8f9ac2b6441d455d78c1d2bc6e2d1b2d6938e0befb7f04828749f0e0aa0a` |
| `gray-gray-icc.jxl` | 16 x 8 gray8, lossless, with `gray-gamma22.icc` embedded | `cjxl` | `bbe930856b34eab670b1560d881f212a39c983f1f75ba08d8c620dd6846a9674` |
| `gray-gray-icc.jpg` | libjxl's `ycbcr-jpeg-gray.jpg` with `gray-gamma22.icc` in an `APP2` segment | `tools/patch.py` | `ace8dd9fed0fc3acc016d87631a0ad077d0b8361bbf43a035bbee4eee7dcc638` |
| `gray-rgb-icc.jpg` | the same gray JPEG with the RGB profile `../icc/paris-srgb.icc` (a mismatch) | `tools/patch.py` | `5429dfa4fa50b73f5e48d50489165d13e5039abb6b2e13b81a3daf9706ca9d45` |
| `rgb-gray-icc.jpg` | `../sample.jpg` (RGB) with `gray-gamma22.icc` (a mismatch) | `tools/patch.py` | `acd5ba2630ce0c7eabaf89bd51ecc2675d98dfbf6803d42012ffd1e0e32bf978` |
| `icc-nclx-12-13-6.avif` | libavif's `paris_icc_exif_xmp.avif` (avifenc: sRGB `prof` plus `nclx` 2/2/6) with the `nclx` primaries and transfer rewritten to 12/13 (Display P3); the AV1 sequence header keeps 2/2 | `tools/patch.py` | `ce4dc0ee2f9dbd85997d74b4dac36962dcb327c59031addb88b3ee7fab608ebf` |
| `rgb-icc-cicp-p3.jpg` | `../sample.jpg` with `../icc/paris-srgb.icc` extended by a `cicp` tag 12/13/0/1 (an sRGB profile whose tag says Display P3) | `tools/patch.py` | `d6611acfd77d0f873710c3d7fec2d90b4af2519f5ba6c061ab810ace9f285484` |
| `premultiplied-alpha.avif` | libavif's `abc_color_irot_alpha_irot.avif` with a `prem` reference (color item 1 to alpha item 2) appended to `iref`, which libavif reads as associated alpha; `iref`, `meta` and the two `iloc` offsets grow by 14 bytes | `tools/patch.py` | `9345ae041868be2737350f7b7ff127bb8bfcf2a0dba048222e35cc5f54fd4ccd` |
| `apple-p3-icc.avif` | 48 x 32 RGB8 lossless identity-matrix AVIF of `../icc/apple-crop.rgb` with `../icc/DisplayP3-v4.icc` embedded (`nclx` 2/2/0) for cross-format Display P3 ICC parity (#211) | `avifenc` + `tag_png.py` | `c453f44397f58c1077dbdcf7ac16b50efc64426d37a2e52afc0bfc224914c01d` |
| `apple-p3-icc.jxl` | 48 x 32 RGB8 lossless JPEG XL of `../icc/apple-crop.rgb` with `../icc/DisplayP3-v4.icc` embedded in a JXL ICC stream (`want_icc = true`) | `ferrisma --jxl-lossless` + `../jxl-color/tools/embed_icc.py` | `60ed0a4de3ac5d0f63177318dd69b036e7cd8261a5b19f561c7c2e07f1981874` |
| `seine-p3-icc.avif` | 48 x 32 RGB8 lossless identity-matrix AVIF of `../icc/seine-crop.rgb` with `../icc/DisplayP3-v4.icc` embedded (`nclx` 2/2/0) | `avifenc` + `tag_png.py` | `7e2cb3c28fc4f2de10a6a2e698c880af14e45f21a4e9befba7fec05399a1fdd0` |
| `seine-p3-icc.jxl` | 48 x 32 RGB8 lossless JPEG XL of `../icc/seine-crop.rgb` with `../icc/DisplayP3-v4.icc` embedded in a JXL ICC stream (`want_icc = true`) | `ferrisma --jxl-lossless` + `../jxl-color/tools/embed_icc.py` | `a932e1e2f284dc11a0b3faedc364dcea1b8dcf616ea10417d84d60305692bb3a` |

## Inputs

`tools/make.py` (standard library only) writes the encoder inputs into a
scratch directory: the 16 x 8 RGB samples (`r = 16x`, `g = 32y`,
`b = 255 - 16x`) as `rgb-16x8.raw`, the 16 x 8 gray samples
(`(16x + 8y) mod 256`) as `gray-16x8.raw`, and the gray profile, which is
also committed here. `cjxl` reads PNM, so the raw samples are wrapped in a
binary PPM or PGM header. `tools/patch.py` derives the JPEG and AVIF files
from tracked files; its docstring lists every changed byte.

## Regeneration

`cjxl` is the original libjxl command-line encoder at the commit the
workspace port is pinned to: `cjxl v0.13.0 a16d32d [_NEON_]`, built from
`codecs/libjxl-rs/upstream/libjxl` (CMake `Release`, AppleClang 21,
skcms) on macOS ARM64, 2026-11-15. From the repository root, with `CJXL`
pointing at that build:

```sh
out=$(mktemp -d)
python3 -I tests/fixtures/parity/tools/make.py "$out"
{ printf 'P6\n16 8\n255\n'; cat "$out/rgb-16x8.raw"; } > "$out/rgb-16x8.ppm"
"$CJXL" "$out/rgb-16x8.ppm" tests/fixtures/parity/rgb-p3-icc.jxl -d 0 -e 7 \
  -x icc_pathname=tests/fixtures/icc/display-p3-gamma22.icc
{ printf 'P5\n16 8\n255\n'; cat "$out/gray-16x8.raw"; } > "$out/gray-16x8.pgm"
cmp "$out/gray-gamma22.icc" tests/fixtures/parity/gray-gamma22.icc
"$CJXL" "$out/gray-16x8.pgm" tests/fixtures/parity/gray-gray-icc.jxl -d 0 -e 7 \
  -x icc_pathname=tests/fixtures/parity/gray-gamma22.icc
python3 -I tests/fixtures/parity/tools/patch.py
shasum -a 256 tests/fixtures/parity/*.*
```

Two runs produced byte-identical files. The gray JPEG XL file keeps its
profile as an ICC stream as well (`original_icc`), and its gray samples are
exactly `gray-16x8.raw` (lossless). libjxl keeps the profile as an ICC
stream (`want_icc`) because it is not byte-identical to the profile libjxl
would generate for an enum encoding; the bridge reports
`ImageInfo::original_icc` for it and no enum DATA encoding.

`premultiplied-alpha.avif` changes only the declared association: its
samples were encoded as straight alpha, so read as premultiplied some color
exceeds its alpha and libavif's step clamps it. The file proves the outcome
class and the report entry (ADR-0043 D5), not color fidelity; the JPEG XL
side's arithmetic is checked bit for bit in `src/jxl_alpha_tests.rs`. The
workspace AVIF writer cannot write associated alpha, so no such AVIF exists
with authored premultiplied samples.

The files are licensed like the repository's own test data; the embedded
profile keeps the provenance recorded in `../icc/README.md`.

### Cross-format Display P3 ICC photographic crops (#211, 2026-12-08)

Regenerate `apple-p3-icc.{avif,jxl}` and `seine-p3-icc.{avif,jxl}` from
`tests/fixtures/icc/{apple,seine}-crop.rgb` with ImageMagick, `avifenc` 1.4.2,
Ferrisma's lossless JPEG XL encoder, and `tests/fixtures/jxl-color/tools/embed_icc.py`:

```sh
out=$(mktemp -d)
for name in apple seine; do
  magick -size 48x32 -depth 8 "rgb:tests/fixtures/icc/${name}-crop.rgb" -strip "PNG24:$out/${name}.png"
  python3 -I tests/fixtures/avif-color/tools/tag_png.py "$out/${name}.png" tests/fixtures/icc/DisplayP3-v4.icc "$out/${name}-p3.png"
  avifenc --codec aom --jobs 1 --speed 6 --depth 8 --yuv 444 --range full --cicp 2/2/0 --lossless "$out/${name}-p3.png" "tests/fixtures/parity/${name}-p3-icc.avif"
  magick -size 48x32 -depth 8 "rgb:tests/fixtures/icc/${name}-crop.rgb" -strip -define webp:lossless=true "$out/${name}.webp"
  cargo run -q --features cli --bin ferrisma -- "$out/${name}.webp" "$out/${name}-srgb.jxl" 48 32 --assume-srgb --jxl-lossless
  python3 -I tests/fixtures/jxl-color/tools/embed_icc.py "$out/${name}-srgb.jxl" tests/fixtures/icc/DisplayP3-v4.icc "tests/fixtures/parity/${name}-p3-icc.jxl"
done
rm -rf "$out"
```

`tests/icc_photo.rs::cross_format_display_p3_icc_photos_agree_across_webp_jxl_and_avif`
verifies `jxl-oxide` recovers the exact embedded `DisplayP3-v4.icc` from both
JPEG XL files and checks WebP, AVIF, and JPEG XL parity against LittleCMS 2.20
and through Area and Lanczos3 resampling.
