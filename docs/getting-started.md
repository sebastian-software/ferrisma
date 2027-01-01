# Getting started

Ferrisma is an experimental Rust image pipeline. See
[current status](status.md) and the [release gates](release-gates.md) for what
remains before 1.0 and the stable API.

## Install the CLI

The [Ferrisma crate on crates.io](https://crates.io/crates/ferrisma)
includes the CLI behind the `cli` feature. That feature covers AVIF, so it needs one
of the [native AVIF targets](supported-matrix.md#native-targets): macOS ARM64,
Linux x86-64 or ARM64 (GNU or musl), or Windows x86-64 MSVC. With Rust 1.99 or
later, install the latest release and check the compiled features:

```sh
cargo install --locked --features cli ferrisma
ferrisma --version
```

Rust applications get all built-in formats (JPEG, PNG, WebP, AVIF, JPEG XL)
and ICC color management out of the box with `default = ["full"]`:

```sh
# Batteries-included default: all formats + ICC
cargo add ferrisma

# Portable bundle: every format + ICC except AVIF (supports panic = "abort" on targets with 64-bit atomics)
cargo add ferrisma --no-default-features --features portable

# Minimal codec-free core (only ferrisma-kernels, #![forbid(unsafe_code)])
cargo add ferrisma --no-default-features
```

Default builds include AVIF (`avif-read`, `avif-write`), which requires
`panic = "unwind"` and one of the 6 supported native 64-bit targets (macOS
ARM64, GNU Linux x86-64/ARM64, Linux musl x86-64/ARM64, or Windows x86-64
MSVC). Follow the [consumer profile requirements](publishing.md#3-consumer-profile-requirements-of-the-avif-packages-209)
when depending on default features or AVIF. For `panic = "abort"`, unsupported
targets, or smaller dependency trees, opt out with `default-features = false`
and enable `portable` or individual codec features (`jpeg-read`, `webp-write`,
etc.). The npm package at 0.0.0 is a name reservation.

## Build the CLI

Ferrisma needs **Rust 1.99 or later** for every feature, AVIF included.
Clone the repository and run from its root. The root toolchain file selects a
pinned nightly as the development default (formatting options, sanitizers,
fuzzing); it is not a requirement, and `cargo +stable` with Rust 1.99 or later
builds the same features. NASM is no longer needed (it was rav1e's, removed
on 2026-11-15).

```sh
git clone https://github.com/sebastian-software/ferrisma.git
cd ferrisma
cargo run --release --features cli -- \
  photo.jpg scaled.avif 1600 900 --assume-srgb --avif-quality=80 --avif-speed=8

cargo run --release --features cli -- \
  photo.jpg scaled.webp 1600 900 --assume-srgb --webp-quality=80 --webp-method=6

cargo run --release --features cli -- \
  drawing.webp resized.webp 800 600 --assume-srgb --webp-lossless --webp-level=6
```

`--version` (or `-V`) prints four lines and exits without reading input: the
package version, the target, the compiled engine features, and the build
identity, which is `unknown` unless `FERRISMA_BUILD_ID` was set at compile
time (`src/cli.rs`, #237).
`--help` (or `-h`) prints the usage on standard output and exits 0.

The exit status is 0 on success, 2 for a wrong command line (an unknown,
repeated or contradictory flag, a value that does not parse or is out of
range) and 1 for a processing error (an unreadable, refused or malformed
input, an exhausted limit, an internal error). An error is one line
`error: <message>` on standard error; when the engine refused or failed,
a second line such as
`failure: kind=unsupported-color reason=color-signal-missing` names the
kind and refusal reason for scripts. See the
[compatibility guide](compatibility.md#cli-units-and-exit-status).

The CLI in this checkout stages the converted image beside the destination,
synchronizes it, and renames it into place. A failed write, sync, or rename
preserves the previous destination. An existing regular file can be
overwritten, including when it is also the input. If the destination is a
symbolic link, the CLI replaces the resolved regular file and keeps the link.
It refuses dangling links, unwritable files, and nonregular targets.
Replacement requires write access to the target file and its directory.
On Unix, new files use the process umask and replacements carry over the
previous file's ordinary permission bits. Ownership, access control lists,
and other metadata come from new file creation. Other hard links continue
to refer to the prior file.

The `cli` feature enables JPEG, still WebP, still PNG, JPEG XL and AVIF input,
AVIF, still WebP, PNG, JPEG (`jpeg-write`) and JPEG XL (`jpeg-xl-write`) output,
and ICC support. The AVIF encoder is the workspace
libavif/AOM writer (`avif-write`; `AvifOptions` in Rust, `--avif-*` on
the command line), the only one since 2026-11-15:
`rav1e`, `--avif-encoder=` and `AvifEncoder` were removed. The separate
[`ferrisma-avif-adapter`](../crates/ferrisma-libavif/README.md) delegates
to the same implementation. `--avif-quality`, `--avif-alpha-quality`,
`--avif-speed`, `--avif-depth` and `--avif-chroma` go unchanged to it on
libavif's scales (quality 0–100 in 64 quantizer steps, speed 0–10, depth 8,
10 or 12), with `avifenc`'s defaults: quality and alpha quality 60, speed 6,
depth following the input (largest of 8, 10 or 12 up to the input's depth),
4:4:4. A quality
tuned for the former rav1e encoder is not comparable: at equal SSIMULACRA2
on the recorded photographs, rav1e 70/80/90 matched roughly libavif
50/55/78 ([evidence](benchmarks/M2-avif-encoder-default-evidence-2026-11-12.md)).
The current `avif-read` uses the same
workspace port through an isolated safe wrapper, decoding AV1 with the port's
dav1d by default since 2026-11-22 (`--avif-decoder=libaom` or
`TransformOptions::with_avif_decoder(AvifDecoder::Libaom)` selects the AOM
reference decoder), so the former `rav1d`/dav1d symbol collision is gone. AVIF reading and writing need a
supported native target (macOS ARM64, GNU Linux x86-64/ARM64, Linux musl x86-64/ARM64, or Windows x86-64 MSVC); like every other
feature they build on Rust 1.99 or later. See the [measured AVIF input trade-off](benchmarks/M2-avif-input.md).

WebP lossy uses libwebp's own quality (`--webp-quality=`, 1–100, default
75) and method (`--webp-method=`, 0–6, default 4). Lossless uses only
`--webp-level=0..9`; the lossy settings and other formats' flags (`--avif-*`,
`--jxl-*`) are refused for that output. For both lossy and lossless WebP,
`--encoder-threads` above 1 (or `0` for automatic) turns on libwebp's
`thread_level` switch (at most 2 threads, with identical output bytes;
lossless uses the extra thread at level 9 and for palette images at level 8).
Still WebP output embeds an sRGB ICC
profile for the rendered samples and drops source EXIF orientation and XMP.
`--max-output-mb` caps the retained file. WebP, PNG, JPEG and JPEG XL check while
collecting encoded bytes. The AVIF writer checks the size of the codec's
output buffer before copying it into the result.

Rust callers can set a shared `CancellationToken` or a monotonic
`Instant` deadline in `TransformOptions`. Ferrisma checks at stage
boundaries and as decoded and transformed rows are delivered, and
returns `ProcessingErrorKind::Cancelled` when either triggers. Codec
calls can finish before the next check. Batch items use their own
options and can share one cancellation token.

JPEG XL input uses the workspace libjxl-rs reference decoder
(`jpeg-xl-read`, part of `cli`), the only JPEG XL reader since 2026-11-15
(the earlier `jxl-oxide` reader and `--jxl-decoder=` were removed):

```sh
cargo run --release --features cli -- \
  photo.jxl scaled.avif 1600 900 --use-rendered-icc
```

Since 2026-11-15 a JPEG XL file whose color is signaled as an enum
encoding (sRGB, Display P3 or linear sRGB; the engine's own JPEG XL output
among them) is read under the default policy, without a flag, like AVIF
`nclx`; only a file with an embedded ICC profile needs
`--use-rendered-icc` (owner decision, #222). Gray and premultiplied input
are accepted in every format that carries them ([format
parity](supported-matrix.md#format-parity-adr-0043)).

The decoder has no region request: it decodes and budgets a complete
F32 input frame for every request, including crops, and reports a full-frame
fallback. The owner accepted the workspace decoder as the default even where
it is slower on 2026-11-13
([ADR-0041](adr/0041-v1-quality-gate-equivalence-with-the-ported-original.md) D1,
[ADR-0032](adr/0032-jpeg-xl-workspace-decoder-input.md)); its speed is
reported against libjxl, the original it ports, and jxl-oxide is context only
(ADR-0041 section 6; a test-only dependency since 2026-11-15). The [jxl-oxide comparison of 2026-11-11](benchmarks/M2-jxl-input-switch.md)
(about 3.6× slower for a full decode and 9.5× slower for a center crop, one
photo recompressed from a JPEG) describes the decoder before its SIMD path and has
not been repeated since; it is superseded as a description of today's
decoder. Since 2026-11-14 the decoder selects its NEON path on AArch64, and
since `7b48bc81` its AVX2 path on x86-64. The
[AArch64 record of 2026-11-14](benchmarks/v1.0-jxl-decode-three-column-2026-11-14.md)
measured it at 1.3–2.9× the time of libjxl's NEON build with one thread on
eight inputs, and at 1.28× and 1.57× on the two inputs measured again after
the render-pipeline changes (one machine; no x86-64 numbers).

Use `--assume-srgb` only when you accept that assumption for the input. For a
supported rendered RGB ICC profile, `--use-rendered-icc` selects the explicit
ICC path. Untagged color is not automatically sRGB; HDR is refused by default
unless you opt in with `--hdr=preserve` or `--hdr=tonemap`, and ambiguous or
contradictory color is rejected. Orientation is applied before crop coordinates;
JPEG and lossless WebP codec internals, as well as AVIF input, may require
full-frame work. The AVIF and WebP encoders materialize output frames. See the
[color contract](design/color-management-contract.md)
and [architecture](architecture.md).

The [supported matrix](supported-matrix.md) lists what each format accepts and
rejects, the default and explicit backends, feature flags, toolchains and
examples of rejected inputs with the error to expect.

For small, whole-image JPEG thumbnails, `--jpeg-shrink-on-load` allows
half-resolution JPEG decoding before the linear-light resize. It applies
to even-sized sequential JPEGs with at least a 2× downscale remaining in
each direction. This changes the rendered samples. The `decoder_work:` line
shows `decode_scaling_requested` and `decode_scaling_achieved`. See the
[measured quality trade-off](adr/0023-decode-side-work-and-scaling-policy.md#2026-12-04-jpeg-half-scale-policy).

## Opt-in HDR handling (PQ and HLG)

By default (`--hdr=refuse`, `HdrPolicy::Refuse`), Ferrisma refuses BT.2100 PQ
(transfer 16) and HLG (transfer 18) inputs with `UnsupportedColor`
(`hdr-transfer`) so HDR dynamic range is never silently discarded
([ADR-0047](adr/0047-hdr-pq-hlg-tone-mapping-and-reference-white.md)). Supported
typed HDR inputs (full-range AVIF `nclx` or JPEG XL enum color with BT.2020,
Display P3, or sRGB D65 primaries) can opt into either end-to-end HDR
preservation or SDR tone mapping:

| Flag | Values | Default | Notes |
| --- | --- | --- | --- |
| `--hdr=` | `refuse`, `preserve`, `tonemap` | `refuse` | `preserve` resamples in optical linear light and writes 10/12-bit HDR AVIF (`nclx` + `clli`) or 10–16-bit HDR JPEG XL (enum CICP + `intensity_target`), refusing WebP and 8/9-bit outputs with `hdr-transfer`; `tonemap` converts into SDR linear-light sRGB and adds `hdr-dynamic-range` to `discarded=` |
| `--hdr-operator=` | `bt2408`, `reinhard`, `hable` | `bt2408` | Requires `--hdr=tonemap`; `bt2408` selects the ITU-R BT.2390 / BT.2408 Hermite EETF spline |
| `--hdr-hlg-mode=` | `display`, `scene` | `display` | Requires `--hdr=tonemap`; `display` applies the ITU-R BT.2100 display OOTF, `scene` skips the display OOTF and anchors 75% HLG at reference white (ignored for PQ) |
| `--hdr-reference-white=` | finite `10.0..=10000.0` (cd/m²) | `203` | Requires `--hdr=tonemap`; ITU-R BT.2408 diffuse reference white |
| `--hdr-peak-nits=` | finite `reference_white..=10000.0` (cd/m²) | unset (`1000` nominal) | Requires `--hdr=tonemap`; when unset, resolves to `1000` cd/m² (raised to `--hdr-reference-white` if higher) for PQ and display-referred HLG, or `reference_white / hlg_inverse_oetf(0.75)` clamped to `reference_white..=10000` for scene-referred HLG |

Passing any `--hdr-operator=`, `--hdr-hlg-mode=`, `--hdr-reference-white=`, or
`--hdr-peak-nits=` flag without `--hdr=tonemap` fails as a usage error (exit
status 2). The `report:` line records `hdr_policy=`, `hdr_tone_mapping=`,
`hdr_output=`, and any dropped HDR dynamic range or metadata (`hdr-dynamic-range`,
`hdr-metadata`) in `discarded=`.

```sh
# Tone-map an HDR AVIF or JPEG XL into SDR WebP or AVIF
cargo run --release --features cli -- \
  hdr.avif sdr.webp 1600 900 --hdr=tonemap --hdr-operator=bt2408 --hdr-reference-white=203

# Preserve PQ or HLG end-to-end into 10-bit AVIF or 10–16-bit JPEG XL
cargo run --release --features cli -- \
  hdr.avif preserved.avif 1600 900 --hdr=preserve --avif-depth=10
```

## Opt-in native AVIF YUV pipeline

By default (`--native-yuv=disabled`, `NativeYuvPolicy::Disabled`), AVIF-to-AVIF
transcodes run through the linear-light RGB pipeline (`execution_path=linear-rgb`).
When gamma-domain processing is acceptable, you can opt into the native planar
YUV path ([ADR-0046](adr/0046-chroma-aware-native-avif-yuv-pipeline.md)) to avoid
the decoded RGB frame and encoder RGB conversion strip:

| Flag | Values | Default | Notes |
| --- | --- | --- | --- |
| `--native-yuv=` | `disabled`, `strict`, `fallback` | `disabled` | `strict` requires eligible 8/10/12-bit 4:2:0, 4:2:2, or 4:4:4 SDR AVIF-to-AVIF with matching depth and `--avif-chroma=`, identity orientation, no ICC transform, opaque or straight alpha, a supported YCbCr matrix, and non-reserved chroma siting (refuses unmet preconditions with `native-yuv-precondition`, odd-origin subsampled crop-only requests with `chroma-phase-requires-resampling`, and non-AVIF input/output with exit status 2); `fallback` uses native YUV when eligible and otherwise routes explicitly to `linear-rgb` |

Aligned crop-only requests forward planes directly (`execution_path=native-yuv-crop`),
and resize requests run chroma-siting-aligned gamma-domain planar resampling
(`execution_path=native-yuv-resize`). The `report:` line records
`execution_path=`, `native_yuv_policy=`, and `avoided_rgb_bytes=`.

```sh
# Crop or resize a 10-bit 4:2:0 SDR AVIF in native planar YUV
cargo run --release --features cli -- \
  photo.avif scaled.avif 1600 900 --avif-chroma=420 --native-yuv=strict
```

For codec source setup and the contributor checks, see [codec development](codecs.md)
and [validation](validation.md).
