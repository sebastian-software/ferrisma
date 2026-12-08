# AVIF with an ICC profile and an nclx beside it

Two 16 x 16 AVIF stills that carry both a `colr` of type `prof` (an sRGB
ICC profile) and a `colr` of type `nclx`. They test the engine's policy for
CICP evidence beside a rendered ICC profile (ADR-0015 rule 4, ADR-0016,
review of 2026-11-12). MIAF gives the ICC profile precedence for color
primaries and transfer; since the owner decision of 2026-11-15 (ADR-0015,
last section) the engine follows it: the profile governs, matrix
coefficients and range come from `nclx`, and both files convert under
`UseRenderedIcc` and report `RenderedIcc`
(`color_signal_and_refusals::nclx_beside_an_avif_icc_profile_is_governed_by_the_profile`,
`tests/avif_icc_nclx.rs`). Until then the second file was refused with
`CicpBesideIcc`.

| File | `nclx` (primaries/transfer/matrix, full range) | Expected under `UseRenderedIcc` | SHA-256 |
| --- | --- | --- | --- |
| `icc-nclx-1-13-6.avif` | 1/13/6, full | converts through the profile (`RenderedIcc`) | `21c2e3c3048f2239fe8e755aef9c0cfa1d503c736f350e02c4a0d09ab2685434` |
| `icc-nclx-1-1-6.avif` | 1/1/6, full (BT.709 transfer) | converts through the profile (`RenderedIcc`), the same rows as the first file; refused with `CicpBesideIcc` until 2026-11-15 | `ec7a00ca5d2bd9c40b486df43a69a625d58c6c0d3509a3e4ad84911291ca8dff` |

Both files embed `../icc/paris-srgb.icc` unchanged (596 bytes, SHA-256
`33c34ecfeb998459e0075ba26a0f1ea5042e20e2419c5962e495eba3208576f2`), as
`tools/colr.py` confirms. The pixels are a 16 x 16 crop at (100, 100) of
`../decoder-work/paris-420.jpg`, which derives from libavif's tracked test
photograph `paris_exif_xmp_icc.jpg` (see `../decoder-work/README.md`); the
files inherit that photograph's terms in the libavif repository.

## Regeneration

Written on 2026-11-12 with ImageMagick 7.1.2-35 and `heif-enc` from libheif
1.23.7 with the aom 3.15.3 AV1 encoder. `heif-enc` writes both boxes only with
`--enable-two-colr-boxes`. ImageMagick did not keep the profile in the PNG, so
`tools/tag_png.py` inserts it as an `iCCP` chunk. From the repository root:

```sh
out=$(mktemp -d)
magick tests/fixtures/decoder-work/paris-420.jpg -crop 16x16+100+100 +repage -strip "$out/in.png"
python3 -I tests/fixtures/avif-color/tools/tag_png.py "$out/in.png" tests/fixtures/icc/paris-srgb.icc "$out/tagged.png"
for t in 13 1; do
  heif-enc --enable-two-colr-boxes --colour_primaries 1 --transfer_characteristic "$t" \
    --matrix_coefficients 6 --full_range_flag 1 -q 90 \
    -o "tests/fixtures/avif-color/icc-nclx-1-$t-6.avif" "$out/tagged.png"
done
python3 -I tests/fixtures/avif-color/tools/colr.py tests/fixtures/avif-color/*.avif
shasum -a 256 tests/fixtures/avif-color/*.avif
```

Two runs on the development host produced byte-identical files. Other
encoder versions may produce different bytes. The tests depend only on the
`colr` boxes, which `tools/colr.py` prints:

```text
icc-nclx-1-13-6.avif: prof 596 bytes sha256 33c34ecf...
icc-nclx-1-13-6.avif: nclx 1/13/6 full_range=1
icc-nclx-1-1-6.avif: prof 596 bytes sha256 33c34ecf...
icc-nclx-1-1-6.avif: nclx 1/1/6 full_range=1
```

## `identity-rgb-10bit.avif`

A 6 x 4, 10-bit AVIF of one color (200, 40, 90), coded as RGB with the
identity matrix, so the container carries an explicit `nclx` box (1/13/0, full
range). The AVIF reader tests in `src/codecs/avif.rs` read it and also patch
its `nclx` bytes to check that a container signal contradicting the bitstream
is refused. The workspace writer emits BT.601 YCbCr only, so the file was
written once with ravif 0.13.0 (`Encoder::new().with_quality(90.0)
.with_speed(10).with_bit_depth(Ten).with_internal_color_model(RGB)
.encode_rgb(...)`) on 2026-11-15, when the `ravif` dev-dependency (and with it
rav1e) left the repository. SHA-256
`3fe9252e98d4091e698eb412167aa1b1dda7134fee7673bbb8152d9b57ac9461`. The pixels
are synthetic.

## CICP Display P3 and HLG (#211)

Both files use the repository's synthetic, opaque 24 x 16 orientation
pattern from `../orientation/jpeg-1.rgb`. `identity-display-p3.avif`
stores those RGB8 codes losslessly with the identity matrix and no ICC.
`cicp-hlg.avif` uses 10-bit YUV444 with BT.2020 primaries and the HLG
transfer. Its test exercises transfer signaling and refusal.

| File | `nclx` (primaries/transfer/matrix, full range) | SHA-256 |
| --- | --- | --- |
| `identity-display-p3.avif` | 12/13/0 | `8fea00de7ec5db1951f7a7fc1aeebb2e629e4619a6d43a1e6516d32fc2497a73` |
| `cicp-hlg.avif` | 9/18/9 | `b61c1a0e23aeec5551c5972082d0fcb9b3b8f63fbe610da3840a9606651d0328` |

Regenerate with ImageMagick 7.1.2-36 and libavif 1.4.2 (AOM 3.15.3)
from the repository root:

```sh
out=$(mktemp -d)
fixtures=tests/fixtures/avif-color
source_rgb=tests/fixtures/orientation/jpeg-1.rgb
magick -size 24x16 -depth 8 "rgb:$source_rgb" -strip "PNG24:$out/source.png"
avifenc --codec aom --jobs 1 --speed 6 --depth 8 --yuv 444 --range full \
  --ignore-icc --cicp 12/13/0 --lossless "$out/source.png" "$fixtures/identity-display-p3.avif"
avifenc --codec aom --jobs 1 --speed 6 --depth 10 --yuv 444 --range full \
  --ignore-icc --cicp 9/18/9 --qcolor 90 "$out/source.png" "$fixtures/cicp-hlg.avif"
python3 -I "$fixtures/tools/colr.py" "$fixtures/identity-display-p3.avif" "$fixtures/cicp-hlg.avif"
avifdec --codec aom --depth 8 "$fixtures/identity-display-p3.avif" "$out/p3.png"
magick "$out/p3.png" -depth 8 "rgb:$out/p3.rgb"
cmp "$source_rgb" "$out/p3.rgb"
shasum -a 256 "$fixtures/identity-display-p3.avif" "$fixtures/cicp-hlg.avif"
```

The resize test compares the final sRGB rows through both AV1 backends with
the independent linear-light oracle. The HDR refusal test runs PQ and HLG
AVIF through all three input color policies.

## Extended AVIF HDR CICP and embedded HDR ICC rejection corpus (#211, 2026-12-08)

Additional compact fixtures derived from `../orientation/jpeg-1.rgb` (24 × 16)
using `avifenc` 1.4.2 (`aom` 3.15.3) expand the AVIF HDR refusal corpus across
limited-range HLG, Display P3 HLG, identity-matrix RGB PQ, and embedded ICC
profiles carrying PQ (`9/16/0/1`) or HLG (`9/18/0/1`) `cicp` tags (built by
appending the 12-byte `cicp` tag to `../icc/DisplayP3-v4.icc`):

| File | Color signaling | Expected refusal | SHA-256 |
| --- | --- | --- | --- |
| `cicp-hlg-limited.avif` | `nclx` 9/18/9, limited range (10-bit YUV420) | `HdrTransfer` under every policy | `b93648d4411d3d94df56274de0e3b32d7db7add59ebd5f8475d9e1a4cb518daa` |
| `cicp-p3-hlg.avif` | `nclx` 12/18/6, full range (10-bit YUV444) | `HdrTransfer` under every policy | `360a4413af460d066e0bd40e70c7ba6fae16640f2b26765a1bd20a0d339a4341` |
| `cicp-pq-identity.avif` | `nclx` 9/16/0, full range (10-bit identity RGB) | `HdrTransfer` under every policy | `5466e9e71a19098915971b3530d7fd9157a7169c5bc412546cc3d3fe92a42f9f` |
| `icc-pq.avif` | `prof` 504 B (`DisplayP3-v4.icc` + `cicp` 9/16/0/1) + `nclx` 2/2/6 | `RenderedIccRequiresOptIn` without opt-in; `CicpBesideIcc` under `UseRenderedIcc` | `5f38f7cb90a981a7d78309748f54c01224735dc880556e153636ad68385e6158` |
| `icc-hlg.avif` | `prof` 504 B (`DisplayP3-v4.icc` + `cicp` 9/18/0/1) + `nclx` 2/2/6 | `RenderedIccRequiresOptIn` without opt-in; `CicpBesideIcc` under `UseRenderedIcc` | `d5d830dc3517b6a19183a5824af11eb20ebc5d2b3a70564e41551fb7a3291a09` |

Tested through both `AvifDecoder::Dav1d` and `AvifDecoder::Libaom` under all
three `InputProfilePolicy` values in `tests/color_signal_and_refusals.rs`.
