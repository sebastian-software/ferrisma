# ADR-0018: Feature-gated codec and CMS dependencies, MSRV and lockfile

- **Status:** Accepted
- **Date:** 2026-11-05
- **Last reviewed:** 2026-12-23
- **Supersedes:** None
- **Partially superseded by:** [0031](0031-workspace-libavif-input-experiment.md), experimental AVIF input and its native/nightly toolchain boundary; final adoption gates remain open.
- **Related:** [libavif-rs](../../codecs/libavif-rs), [libjxl-rs](../../codecs/libjxl-rs), [0005](0005-codec-capabilities-and-pixel-contracts.md), [0010](0010-dual-licensing.md), [0012](0012-codec-source-contract.md), [0015](0015-typed-output-color-signals.md), [0017](0017-minimal-public-facade-and-cli.md), [license audit](../license-audit.md); the research notes of 2026-10-31 and 2026-11-05, folded into [this record](#2026-12-03-rationale-moved-from-the-research-notes) on 2026-12-03 and kept at their last commit: [encoder and CMS research](https://github.com/sebastian-software/ferrisma/blob/8e88105c5d9d8bde22ae779688687ac01117c0be/docs/research/2026-10-31-encoder-and-cms-candidates.md), [codec adapter audit](https://github.com/sebastian-software/ferrisma/blob/8e88105c5d9d8bde22ae779688687ac01117c0be/docs/research/codec-adapter-audit.md), [JPEG and WebP evaluation](https://github.com/sebastian-software/ferrisma/blob/8e88105c5d9d8bde22ae779688687ac01117c0be/docs/research/2026-11-05-jpeg-and-webp-codec-evaluation.md), [libwebp port plan](https://github.com/sebastian-software/ferrisma/blob/8e88105c5d9d8bde22ae779688687ac01117c0be/docs/research/2026-11-05-libwebp-port-plan.md)

## Context

The research notes of 2026-10-31 named candidates but chose no dependency. PR #11 then added four optional crates (`ravif`, `avif-decode`, `avif-parse`, `moxcms`), raised the package MSRV to 1.98 and left `Cargo.lock` uncommitted, without a decision record. AGENTS.md requires an ADR before new dependencies. This ADR records that history, current choices, evidence, and open gates. It does not declare any of them release-ready. The dated 2026-11-05 facts below describe the original dependency graph; the amendment log records later replacements.

**Strategic direction.** Ferrisma's AVIF and JPEG XL codecs are meant to come from the sister projects [libavif-rs](../../codecs/libavif-rs) and [libjxl-rs](../../codecs/libjxl-rs): mechanical, reference-equivalent Rust ports of libavif (with libaom, dav1d and SharpYUV) and libjxl. Their state on 2026-11-05:

- **libavif-rs:** complete port with Rust AOM, dav1d and SharpYUV; validated as a whole pipeline on macOS ARM64 and, since 2026-11-06 (`f3b2981`), on GNU Linux x86-64 for six Cargo feature sets. It exposes the original unsafe C ABI, requires nightly Rust and sets `publish = false`.
- **libjxl-rs:** complete public decoder API and decoder C ABI with exact parity against libjxl; thread runners in review; no encoder yet. Its Rust API is provisional (`jxl::jxl` module tree) and the crate is not publishable.
- **libwebp-rs:** exists in the workspace and is adopted for WebP input and output (ADR-0029, ADR-0030).

Verified facts (2026-11-05, `main` at 9291c33):

- `default = []`. Without features the crate has no dependencies and forbids `unsafe`.
- `avif-decode` 3.0.0 declares `rust-version = 1.98`. Because `rust-version` is package-wide, the codec-free core also requires 1.98.
- `avif-decode` uses `rav1d` (unsafe Rust with optional assembly; NASM is needed on x86 hosts) and `avif-parse` 2.1.0 (MPL-2.0). Ferrisma also depends on `avif-parse` **directly** for the dimension preflight.
- Neither `avif-decode` nor `avif-parse` exposes the primary item's `colr`, `irot`, `imir` or `clap` properties or the AV1 sequence-header color configuration. `avif-decode` converts YUV with the bitstream matrix and range.
- `ravif` 0.13 defaults to 10-bit AV1 output (`BitDepth::Auto`) and omits the `colr` box when the values equal its sRGB/BT.709 primaries, BT.601 matrix, full-range default.

## Decision

Keep every codec and CMS behind its own Cargo feature, **enabled by default
through `default = ["full"]` since 2026-12-23** (owner decision; originally
`default = []` off by default), with clean opt-out via
`default-features = false` for the codec-free core (`ferrisma-kernels` only,
`#![forbid(unsafe_code)]`) or `default-features = false, features = ["portable"]`
(or individual features) for `panic = "abort"` and platforms outside AVIF's 6
supported native 64-bit targets:

| Feature | Crate | Role | Status of the choice |
| --- | --- | --- | --- |
| `default` | `["full"]` | Batteries-included default: all built-in formats (JPEG, PNG, WebP, AVIF, JPEG XL) plus ICC | Owner decision 2026-12-23 (previously `default = []`); opt out with `default-features = false` |
| `full` | `["portable", "avif-read", "avif-write"]` | Complete built-in format and ICC bundle (requires `panic = "unwind"` and one of AVIF's 6 supported native 64-bit targets) | Added 2026-12-23 |
| `portable` | `["jpeg-read", "jpeg-write", "webp-read", "webp-write", "png-read", "png-write", "jpeg-xl-read", "jpeg-xl-write", "icc"]` | Every built-in format and ICC feature that does not require `panic = "unwind"` or AVIF's 6-target native constraint; also used for `[package.metadata.docs.rs]` | Added 2026-12-23 |
| `cli` | `["full"]` | Enables the `ferrisma` binary (`[[bin]] required-features = ["cli"]`) with no extra dependencies beyond `full` | Stable CLI capability on supported AVIF targets |
| `jpeg-read` | workspace `ferrisma-libjpeg-turbo` | JPEG input (safe scanlines and codec crop request) | Adopted for engine input; scaled IDCT remains opt-in, ADR-0012/0023/0025 |
| `jpeg-write` | workspace `ferrisma-jpeg-enc` | Still JPEG output (8-bit SDR sRGB, Baseline + Progressive; never default output format) | Adopted 2026-12-21, [ADR-0053](0053-jpeg-output-and-ferrisma-jpeg-enc.md); included in `portable`/`default` since 2026-12-23 |
| `png-read`, `png-write` | workspace `ferrisma-png` | Still PNG input and output (8/16-bit, SDR + HDR `cICP`/`cLLI`/`mDCV`) | Adopted, [ADR-0050](0050-png-codec-and-input-output.md); included in `portable`/`default` since 2026-12-23 |
| `jpeg-xl-read` | workspace `ferrisma-jxl-decoder` → `ferrisma-libjxl` | JPEG XL input with a full-frame fallback; the only JPEG XL reader since 2026-11-15 (named `jpeg-xl-own-read` until then, when `jpeg-xl-read` selected `jxl-oxide` 0.12) | Through an isolated safe wrapper ([ADR-0032](0032-jpeg-xl-workspace-decoder-input.md)); the owner confirmed it as the default on 2026-11-13 and removed jxl-oxide from the runtime on 2026-11-15; x86-64 conformance remains open. `jxl-oxide` is a test-only dev-dependency |
| none (adapter crate) | `ferrisma-avif-adapter` → `ferrisma-libavif` (Rust AOM) | Optional output encoder through `transcode_with`, in an isolated workspace crate (ADR-0024/0026) | **Adopted with gates (a) and (b) waived** by the maintainer: `unsafe` C ABI isolated in the adapter, no native libraries since libavif-rs `8be367f`; stable Rust 1.99+ on supported native targets |
| `avif-read` | workspace `ferrisma-avif-read` → `ferrisma-libavif` / dav1d (default) + AOM | AVIF input, budgeted full-frame RGB fallback (and opt-in native YUV, ADR-0046) | Isolated safe wrapper; stable Rust 1.99+ on the 6 supported native 64-bit targets ([ADR-0031](0031-workspace-libavif-input-experiment.md)); Argon conformance of the dav1d default is recorded (2026-11-23) |
| `avif-write` | workspace `ferrisma-avif-write` → `ferrisma-libavif` / AOM | AVIF output; the only AVIF writer since 2026-11-15 (named `avif-own-write` until then, when `avif-write` selected `rav1e` 0.8 / `avif-serialize` 0.8) | Isolated safe writer bridge ([ADR-0037](0037-selectable-workspace-avif-encoder.md)); stable Rust 1.99+ on the 6 supported native 64-bit targets; rav1e removed by owner decision |
| `icc` | `moxcms` 0.9 | Rendered-ICC → sRGB source adapter | Selected independent LittleCMS fixtures pass (ADR-0023); broader real-image, LUT/intent, and HDR validation remains open |
| `webp-read` | workspace `ferrisma-libwebp` | Still WebP input, lossy and lossless | Adopted, [ADR-0029](0029-webp-still-input.md) |
| `webp-write` | workspace `ferrisma-libwebp` | Still WebP output, lossy and lossless | Adopted, [ADR-0030](0030-still-webp-output-and-format-neutral-encoder-result.md); ICC fixture has a separate license notice |
| `jpeg-xl-write` | workspace `ferrisma-libjxl`: public encoder through the safe `ferrisma-jxl-encoder` bridge (lossy), safe fixed-profile entry point (lossless) | JPEG XL output: lossy VarDCT d0.05 to below 3.0 (default d1.0) or lossless effort 2 | **Experimental**, in `portable`, `default`, and `cli`, stable 1.99, [ADR-0039](0039-jpeg-xl-output-through-the-workspace-encoder.md); license/NOTICE review (#66) open; `jxl-encoder` stays excluded |

Rules that apply to all of them:

1. **Ferrisma owns color and geometry semantics.** Where a crate does not expose what the emitted samples mean, Ferrisma reads the evidence itself. For AVIF, a dependency-free, bounds-checked parser (`codecs/avif_meta.rs`) reads primary-item `colr`, `ispe`, `irot`, `imir`, and `clap`; a same-module helper in the pinned libavif port reads the selected AV1 color samples' sequence headers before pixel decode. Contradictory signals, unsupported transforms and unknown essential properties fail closed ([ADR-0031](0031-workspace-libavif-input-experiment.md)).
2. **Third-party codecs are interim.** _Amended 2026-11-15: jxl-oxide and rav1e left the runtime (ADR-0032, ADR-0037); jxl-oxide is a test-only cross-check, and no third-party codec remains in the runtime._ `avif-decode`, `avif-parse`, `rav1e` and `zune-jpeg` are gone from the graph. WebP input and output use workspace libwebp-rs. Adapters must stay replaceable without public API impact. `rav1d-safe` remains a historical fallback candidate, not the current AVIF reader.
3. **Adoption gates for the sister ports.** Ferrisma switches a codec when the port provides (a) a safe Rust API, or a small isolated adapter crate, because this package forbids `unsafe`; (b) a stable Rust toolchain; (c) a dependency Ferrisma can pin (published crate, pinned git revision, or committed workspace path/version); (d) evidence on Ferrisma's CI targets; and (e) exposed rendered color, orientation and alpha semantics, so that Ferrisma-side parsing such as `avif_meta.rs` becomes unnecessary or is cross-checked.

   The 2026-11-11 AVIF input integration is explicitly experimental while
   gate (b) and full native/conformance evidence remain open; it is not a
   declaration that final selection under ADR-0025 has finished.
4. **License gate.** Strong copyleft stays blocked by `scripts/audit-licenses.py`. MPL-2.0 `avif-parse` was a historical review item for the former AVIF input graph, not a current runtime dependency or an allowlist entry ([license audit](../license-audit.md)). The AGPL-3.0/commercial `jxl-encoder` remains unapproved; JPEG XL output needs its own ADR. The AGPL-3.0/commercial `zenjpeg` and `zenwebp` are unapproved for the same reason.
5. **MSRV.** Declare `rust-version = 1.99` (raised from 1.98 on 2026-11-15, ADR-0040) for the single crate for now, and keep the MSRV CI job. Do not split crates only to lower the core MSRV before a consumer needs it (ADR-0008).
6. **Lockfile.** Commit `Cargo.lock`. The package ships a binary, CI and benchmarks need reproducible dependency versions, and the license inventory must refer to an exact version set.

## Consequences

+ `cargo add ferrisma` works out of the box for JPEG, PNG, WebP, AVIF, JPEG XL, and ICC without listing per-codec features, avoiding runtime `FeatureDisabled` friction for standard consumers.
+ Minimal builds remain one flag away: `default-features = false` keeps only the first-party kernel dependency (`ferrisma-kernels`) and a `#![forbid(unsafe_code)]` engine API; `default-features = false, features = ["portable"]` enables every format except AVIF for `panic = "abort"` or non-AVIF targets; each codec can still be audited, replaced, or dropped independently.
+ Color correctness does not depend on a crate's undocumented conversion choices.
+ A committed lockfile makes CI, license inventory and benchmark results reproducible.
- Default builds pull in AVIF (`avif-read`, `avif-write`), which requires `panic = "unwind"` and one of the 6 supported native 64-bit targets (macOS ARM64, GNU Linux x86-64/ARM64, Linux musl x86-64/ARM64, Windows x86-64 MSVC). Consumers using `panic = "abort"` or other targets must set `default-features = false` (typically with `features = ["portable"]`).
- Library users of the codec-free core still inherit Rust 1.99.
- AVIF input and output reach unsafe generated libavif/AOM code through isolated safe wrappers; the engine crate itself still forbids `unsafe`.
- The former `avif-parse` and `avif-decode` three-pass path is replaced by the independent property check plus libavif's retained selected color samples ([ADR-0031](0031-workspace-libavif-input-experiment.md)).
- The lockfile needs regular updates (Renovate or manual) to pick up fixes.

## Alternatives considered

- **`libavif` or `dav1d` through FFI:** mature and complete, but adds a native toolchain and an unsafe boundary to the core build; reconsider only if pure-Rust decoders cannot meet correctness or coverage.
- **`rav1d-safe` now:** safer than `avif-decode`, but needs its own container assembly and dependency review; kept as a fallback behind the sister ports.
- **Wait for the sister ports before any AVIF/JXL support:** would block M1 on port work (safe API, stable toolchain, encoder) that has its own schedule.
- **Accept `avif-decode`'s color handling as is:** rejected; it silently ignores container color and orientation.
- **Split into `ferrisma-core` and codec crates now:** would lower the core MSRV, but ADR-0008 asks for a demonstrated need first.
- **Keep `Cargo.lock` uncommitted:** conventional for libraries years ago, but current Cargo guidance and the binary target favor committing it.
- **`image-webp` as an interim WebP decoder:** permissive and safe, but without lossy encoding or decode-side cropping, and the libwebp-rs decoder is the first port milestone; deferred unless WebP input is needed earlier.
- **libwebp through FFI (`webpx`):** rejected for the same reasons as libavif through FFI.
- **A JPEG encoder now (`mozjpeg-rs`, BSD-3-Clause, pure Rust):** deferred; M1 output is AVIF and no consumer needs JPEG output. It is the recorded candidate if that changes.

## Validation

- Feature-gated tests per adapter, including real ravif output with and without `colr`, contradictory `nclx`, PQ/HLG classification and the strict AVIF → AVIF facade path.
- CI: scoped feature tests and Clippy on their supported toolchains (including `--no-default-features`, `portable`, `default = ["full"]`, and `--all-features`), an MSRV job at Rust 1.99.0 covering `cli`, `--no-default-features`, and `portable`, fuzz smoke, and the license metadata screen. Since 2026-11-15 `avif-read` and `avif-write` build on stable Rust 1.99+ on the 6 supported native 64-bit targets (no longer nightly-only); workspace-wide all-features is not the component validation contract.

Before **Accepted**: complete transitive license and NOTICE review for the current graph; review native and unsafe code in the selected codec paths; exercise malformed AVIF/ICC and full AV1 conformance where required; and complete final decoder selection under ADR-0025. Historical MPL obligations apply only to distributions containing the former `avif-parse` graph.

## Review when

Review the active dependency graph when libavif-rs or libjxl-rs meets the remaining adoption gates (safe API, stable toolchain, pinnable release), the libjxl-rs encoder lands, another decoder exposes useful planar output and container metadata, a consumer needs an older engine MSRV, a dependency changes license, the adopted libwebp-rs path changes its parity, crop, color or memory contract, or a consumer needs JPEG output or expanded WebP output. The former `avif-decode` MSRV and `avif-parse` MPL triggers apply only if that historical graph is restored.

## Open questions

- Broader ICC validation (LUT profiles, HDR input) is not done: #113.

## 2026-12-03: rationale moved from the research notes

The research notes this record rested on were planning documents and are removed (issue #52). Their decisions are in the table and the rules above. This section keeps what was only in the notes: the alternatives that were examined, the license boundary, the adapter checklist and one correction. Crate and source facts are as read on the date given. Figures marked author-reported were not reproduced here.

### Why WebP comes from a port of libwebp (evaluated 2026-11-05)

On 2026-11-05 no permissively licensed, pure-Rust lossy WebP encoder with parity evidence existed, and no independent lossy WebP encoder existed in C or C++ at all. Independent lossy encoders existed only in Go (`webp-go`, MIT, written from RFC 6386) and in Rust (`zenwebp`, AGPL).

| Rust crate | Version | License | `unsafe` | Verified interface and evidence |
| --- | --- | --- | --- | --- |
| `image-webp` | 0.2.4 (2025-08-27) | MIT OR Apache-2.0 | `#![forbid(unsafe_code)]`, no unsafe dependencies | Decoder: VP8 lossy, VP8L lossless, alpha, animation, ICC/EXIF/XMP chunks; reads from `BufRead + Seek` into a caller buffer; `set_memory_limit` is documented as not covering every allocation. No decode-side crop or scale. Encoder: lossless only. Decode speed 70–100 % of libwebp (author-reported). Rust 1.80. |
| `zenwebp` | 0.4.6 (2026-10-24) | AGPL-3.0-only OR commercial | `#![forbid(unsafe_code)]` | Fork of `image-webp` plus a lossy encoder that follows libwebp's algorithms; bit-exact lossy decode and sizes within 0.02 % of libwebp at method 5 (author-reported). Blocked by the license gate (rule 4). It showed that a Rust port of libwebp's encoder is feasible. |
| `webpx` | 0.4.1 (2026-10-25) | MIT OR Apache-2.0 | FFI | Typed wrapper around libwebp via `libwebp-sys` 0.14; needs a C toolchain; offers decode-side crop and scale and incremental decoding because libwebp does. Outside the pure-Rust preference. |
| `webp` | 0.3.1 (2025-08-29) | MIT OR Apache-2.0 | FFI | Older `libwebp-sys` 0.9 wrapper. |
| `webp-rust`, `webpkit`, `gamut-webp`, `oxideav-webp`, `vaam-image-webp` | 0.1–0.3 | MIT or MIT OR Apache-2.0 | varies | Early lossy VP8 encoders without parity evidence or corpus results. Not candidates. |

| C or C++ implementation | License | Lossy encoder | Decoder | Notes |
| --- | --- | --- | --- | --- |
| libwebp 1.6.0 (Google) | BSD-3-Clause + WebM patent grant | yes, the reference | yes: crop and scale at decode, incremental decoder, planar YUVA output | Plain C, no C++ in the libraries; SIMD in separate files per architecture |
| libvpx VP8 (WebM) | BSD-3-Clause + WebM patent grant | yes, as a video encoder | yes | No WebP container, no VP8L, no alpha; `vp8/encoder` + `vp8/common` + `vpx_dsp` are several times libwebp's size |
| FFmpeg `webp.c`, `vp8.c` | LGPL-2.1-or-later | no; `ff_libwebp_encoder` wraps libwebp | yes | License incompatible with the default dependency policy |
| Wuffs `std/webp`, `std/vp8` (Google) | Apache-2.0 | no | yes | Written in the Wuffs language and transpiled to C; decoder only |

Reasons for the port, as recorded on 2026-11-05:

- libwebp is the only complete lossy WebP encoder with a permissive license, and it is the reference implementation every other tool wraps.
- Its decoder exposes what `image-webp` does not: cropping and scaling at decode (`WebPDecoderConfig.options`), incremental decoding (`WebPIDecoder`) and planar YUVA output (`WebPDecodeYUV`, `WebPINewYUVA`). What a crop saves was to be measured before any claim; the measurement is in [ADR-0029](0029-webp-still-input.md). Scaling at decode runs after full-resolution reconstruction (`src/dec/io_dec.c`, `vp8l_dec.c`, read on 2026-11-05), so it saves output work, not decode work.
- Its size was within what the sister ports had handled. Non-blank, non-comment lines in libwebp 1.6.0: `src/enc` 11,744; `src/dec` 6,073; portable `src/dsp` 8,270; `src/utils` 3,276; public headers 928; `sharpyuv` 1,462; `src/mux` and `src/demux` 3,837; SIMD variants 19,607 (of which 10,402 MIPS/MSA).
- libavif-rs already pinned libwebp 1.6.0 at `4fa21912338357f89e4fd51cf2368325b59e9bd9` for its SharpYUV translation.

**License boundary.** libwebp is BSD-3-Clause with a separate WebM patent grant in `PATENTS`. The port keeps both files ([LICENSE](../../codecs/libwebp-rs/LICENSE), [PATENTS](../../codecs/libwebp-rs/PATENTS)) and enters the MIT OR Apache-2.0 dependency tree as a BSD-3-Clause package; Ferrisma's license does not relicense it. Whether the patent grant covers a translated port or a given distribution is not assessed ([license audit](../license-audit.md), finding 6). `zenwebp` stays blocked by rule 4, and FFmpeg's decoder by its LGPL terms.

**Options that were kept open, and how they ended.** `image-webp` as an interim read-only adapter was to be revisited only if WebP input was needed before the port's decoder; it was not, and ADR-0029 adopted the port. `webpx` (libwebp through FFI) was rejected for the same reasons as libavif through FFI.

The port's own plan, upstream pin, method, oracle configuration and work packages are recorded in the port: [provenance](../../codecs/libwebp-rs/docs/PROVENANCE.md) and its [ADRs](../../codecs/libwebp-rs/docs/adr/README.md). The two planning documents that preceded it said that nothing had been ported and that the repository did not exist; both statements are obsolete.

### Correction: lossy WebP is limited-range BT.601

The 2026-11-05 port plan stated for adoption gate (e) that lossy WebP output is full-range BT.601 Y'CbCr. That was wrong. Lossy WebP (VP8) holds ITU-R BT.601 Y'CbCr 4:2:0 in **limited range** (Y 16 to 235, Cb and Cr 16 to 240), converted with the fixed-point constants of libwebp's `src/dsp/yuv.h` in both directions. The port states this in its [ADR 0010](../../codecs/libwebp-rs/docs/adr/0010-ferrisma-adoption.md) and implements it in `codecs/libwebp-rs/src/dsp/yuv.rs`. Lossless WebP is exact ARGB. Alpha is straight unless a premultiplied mode is chosen. WebP carries no color signal besides an `ICCP` chunk and no orientation besides an `EXIF` chunk.

Ferrisma's adapters never hand the coded Y'CbCr to the engine, so the range is the codec's business and no engine contract changes. `webp-read` asks the port for RGB or straight RGBA, reports the container's ICC profile if there is one and no CICP ([ADR-0029](0029-webp-still-input.md)). `webp-write` gives the port straight sRGB8 rows and embeds an sRGB ICC profile ([ADR-0030](0030-still-webp-output-and-format-neutral-encoder-result.md)).

### JPEG encoder candidates (evaluated 2026-11-05, none adopted)

JPEG stays input-only (the table above). The candidates were recorded for the day a consumer needs JPEG output:

| Crate | Version | License | `unsafe` | Verified interface and evidence |
| --- | --- | --- | --- | --- |
| `mozjpeg-rs` | 0.9.2 (2026-04-17) | BSD-3-Clause | `#![forbid(unsafe_code)]`, safe SIMD via `archmage` | Encoder only; no decoder, no decode feature. Baseline and progressive output byte-identical to C mozjpeg per FFI comparison tests; trellis on by default. Streaming encoder holds one MCU row; `Limits` checked before allocation; cancellation token; ICC/EXIF/XMP embedding. Rust 1.89. The README states that not all code was manually reviewed. |
| `jpeg-encoder` | 0.7.1 (2026-07-27) | (MIT OR Apache-2.0) AND IJG | none by default; optional AVX2 feature adds `unsafe` | Baseline and progressive, optimized Huffman, subsampling, `no_std`; no runtime dependencies. One independent comparison measured roughly 2.6x larger files than mozjpeg at nominal quality 90; nominal qualities are not calibrated, so this is not a quality-matched result. |
| `zenjpeg` (formerly `jpegli-rs`) | 0.8.4 (2026-06-01) | AGPL-3.0-only OR commercial | `#![forbid(unsafe_code)]` | Encoder and decoder with jpegli-class compression (author-reported). Blocked by rule 4; the decoder API is declared prerelease. |
| `jpegli-rs` | 0.12.0 (2026-01-24) | AGPL-3.0-or-later | opt-in `unsafe_simd` | Being renamed to `zenjpeg`; same gate. |

The C and C++ encoders (mozjpeg, libjpeg-turbo, jpegli) are permissive and would need FFI or a port. `mozjpeg-rs` was named as the candidate because its one-MCU-row streaming encoder and its limits checked before allocation match Ferrisma's memory contract on paper. It is a candidate, not a decision: an encoder adopted for good also has to meet the origin rule of [ADR-0025](0025-codec-selection-reference-conformance-and-image-scope.md), which was written a day later.

Two statements of the evaluation no longer hold and are not carried over. It kept `zune-jpeg` as the `jpeg-read` decoder; ADR-0025 chose a libjpeg-turbo port, and the engine uses it since 2026-11-11 (amendment log). It placed jpegli in the libjxl tree; ADR-0025 corrected that on 2026-11-06 (jpegli is the separate `google/jpegli` source).

### AVIF candidates excluded on 2026-10-31

The first adapter audit excluded `zenavif` (Rust AVIF decoder with HDR and YUV metadata): it is AGPL or commercial, so rule 4 applies to it as to `jxl-encoder`, `zenjpeg` and `zenwebp`. `rav1d-safe` was listed for a separate review of AVIF container assembly; it ended as the fallback named in rule 2. The audit's other rows (`zune-jpeg`, `jxl-oxide`, `jxl-rs`) are superseded by the table above.

### Adapter review checklist (2026-10-31)

Before a codec or CMS becomes a Cargo dependency, review:

1. Exact crate and transitive licenses, attribution and MSRV.
2. Native format and sample layout, color and alpha semantics of the **emitted or consumed** pixels.
3. Row and region API, true partial decode, full-frame fallback, and immutable versus mutable buffers.
4. Engine-managed allocations, codec-internal memory, peak RSS, cancellation and failure behavior.
5. Independent format conformance and quality tests. Mismatched default quality settings are not comparative benchmarks.
6. Exposure of format metadata to the planner, with no silent color-profile guessing.

Two cautions from the same notes still apply to any candidate: an iterator or `Write` interface does not prove streaming or a bounded working set, and a usable ICC-transform API does not settle the working color space, PQ/HLG handling or signal precedence (ADR-0015, ADR-0016).

## Amendment log


- 2026-11-05 — Recorded the codec/CMS dependencies, MSRV and lockfile policy introduced with PR #11 and the AVIF color fix.
- 2026-11-05 — Made libavif-rs and libjxl-rs the replacement target for all AVIF/JPEG XL codecs, defined adoption gates and demoted `rav1d-safe` to a fallback.
- 2026-11-05 — Recorded JPEG as input-only, the planned libwebp-rs port as the WebP target with no interim WebP dependency, and `zenjpeg`/`zenwebp` as blocked by the license gate.
- 2026-11-06 — `avif-write` now enables `ravif`'s `asm` and `threading` features (M2 work package 2). `rav1e`'s assembly is bit-identical to its Rust fallbacks on all five images of the [encoder experiment](../research/encoder-experiment/results/2026-11-06-apple-m1-ultra.md) and encodes 2.1–2.4× faster on Apple Silicon. Consequences: the output encoder now links hand-written assembly (compiled with `cc` on aarch64 and NASM on x86-64, so `avif-write` builds need NASM on x86-64 like `avif-read` already did), and `rayon` becomes a runtime dependency of the encoder. No new crate enters the lockfile; `rayon`, `cc` and `nasm-rs` were already present.
- 2026-11-06 — libavif-rs admitted GNU Linux x86-64 (`f3b2981`), which covers Ferrisma's CI target. Gate (d) is now satisfiable for AVIF; gates (a) safe API and (b) stable toolchain remain open, and the libvmaf build requirement is an additional obstacle.
- 2026-11-06 — `avif-write` drives `rav1e` directly through Ferrisma's own sink and writes the container with `avif-serialize`; `ravif` remains only as a dev-dependency for one test fixture. Reason: `ravif` derives AV1 tiles from the thread count and supports neither 4:2:0 nor tile control. The sink keeps `ravif`'s quantizer curve and speed overrides (`src/av1_tuning.rs`, BSD-3-Clause notice retained) because the encoder experiment found `rav1e`'s plain presets 1.6–2× slower at equal SSIMULACRA2; with them the direct path produces byte-identical output to `ravif`.
- 2026-11-06 — `jpeg-read` enables `zune-jpeg`'s `neon` and `x86` features (ADR-0023): runtime-detected SIMD IDCT, upsampling and color conversion inside the decoder, with the decoder's own `unsafe`. Measured on the Apple M1 Ultra: the decode stage of the synthetic 24 and 48 Mpx JPEGs fell by about 20 %. The `icc` adapter now asks moxcms for linear-light sRGB output.
- 2026-11-06 — The maintainer accepted libavif-rs as an encoder now, waiving gates (a) and (b) for it: ADR-0024 adds pluggable encoders and the `crates/ferrisma-libavif` adapter outside the workspace, so the core stays stable and `unsafe`-free. libavif-rs's dav1d port and `rav1d` export the same `dav1d_*` symbols, so the adapter cannot be combined with `avif-read`.
- 2026-11-06 — ADR-0025 sets the final selection rule for the interim codecs: reference implementation or, for decoders, recorded conformance; replacement and removal only after a measurement on Arm and x86-64. JPEG input gains a sister-port target (libjpeg-turbo or jpegli, chosen by measurement) in place of `zune-jpeg`.
- 2026-11-07 — libavif-rs `8be367f` builds its AOM without VMAF tuning, which removes the libvmaf build requirement for AVIF. Gates (a) safe API and (b) stable toolchain remain open.
- 2026-11-10 — ADR-0026 moves the four ports and the existing adapter into the common workspace. Source links now point to their local locations; codec selection, the scoped adapter waiver, and the remaining adoption gates are unchanged.
- 2026-11-11 — `jpeg-read` now selects the workspace `libjpeg-turbo-rs` safe decoder, replacing the original zune table entry and full-frame adapter. The engine no longer depends on `zune-jpeg` at runtime. The existing standalone zune benchmark harness remains for comparison. No JPEG encoder or scaled-IDCT policy is added. The JPEG port already meets the safe API, stable toolchain, local pin, and reference validation gates; native platform and release evidence remain scoped to the codec validation tiers. Review the switch if its output semantics, platform validation, or measured performance diverge from the recorded evidence.
- 2026-11-11 — ADR-0029 adopts still WebP input through the workspace port's safe API. The monorepo path/version and shared lockfile replace the obsolete external revision gate #86 for this use. Decoder color, alpha, orientation and bounded caller-owned output are recorded there; output encoding and animation remain separate.
- 2026-11-11 — ADR-0030 adopts still `webp-write` through the workspace safe encoder API, with a separate ICC profile license notice and a frame/output limit contract.
- 2026-11-11 — ADR-0032 connects the local libjxl-rs decoder experimentally through an independent safe wrapper and explicit `jpeg-xl-own-read` selection. The measured photo-sized full/crop regression keeps jxl-oxide as the default `jpeg-xl-read` backend. The full external conformance and final selection gates remain open.
- 2026-11-11 — [ADR-0031](0031-workspace-libavif-input-experiment.md) replaces the interim `avif-decode`/`avif-parse`/`rav1d` input path with a separate safe wrapper over the workspace libavif/AOM reference decoder. It removes the duplicate `dav1d_*` link path with the encoder adapter, but brings the pinned nightly and native-target boundary to `avif-read`. Eight-fixture pinned C byte parity and the measured photo trade-off are recorded in [M2 AVIF input evidence](../benchmarks/M2-avif-input.md); full Argon/dav1d and final ADR-0025 selection gates remain open. This supersedes the 2026-11-06 collision statement for current builds without rewriting its historical rationale.

- 2026-11-11 — [ADR-0037](0037-selectable-workspace-avif-encoder.md) exposes
  the workspace libavif/AOM writer as an explicit `avif-own-write` facade and
  CLI choice through an independent safe bridge. The codec-free and
  stable-compatible feature sets do not acquire the nightly native writer.
  Rav1e has left the runtime (ADR-0037).
- 2026-11-12 — [ADR-0039](0039-jpeg-xl-output-through-the-workspace-encoder.md)
  settles the separate JPEG XL output gate: opt-in `jpeg-xl-write` uses the
  workspace libjxl-rs encoder's verified lossless effort-2 profile through a
  safe entry point. The AGPL-3.0/commercial `jxl-encoder` stays unapproved;
  the NOTICE review (#66) remains open, so the feature stays out of `cli`.
- 2026-11-12 — Exact-distribution license bundles were regenerated for every adapter feature and `cli` on macOS ARM64 and GNU Linux x86-64 (93 packages for `cli` on both), and the native/unsafe boundaries were screened in the [unsafe review](../unsafe-review.md). New evidence: `libavif-rs` also carries BSD-3-Clause libyuv code; the reviewed JPEG source hash no longer matches `main`; `simd_helpers` still lacks a notice; published AVIF packages need consumer profile settings. The "Before Accepted" license and unsafe items stay open: third-party code was screened, not audited, and the independent legal review has not happened.
- 2026-11-12 — Malformed AVIF/ICC evidence for the "Before Accepted" gate: every upstream libavif test file now runs through public `transcode` under all three color policies with controlled results, and a deterministic 398-profile hostile ICC corpus reaches moxcms without a panic ([fuzzing](../fuzzing.md#deterministic-hostile-input-corpus)). The first hosted ASan campaign found a `jxl-color` 0.11 panic for unknown JPEG XL colour encodings; the JXL-Oxide adapter now rejects them ([ADR-0012](0012-codec-source-contract.md)). Bounded local ASan runs found no further failure. The sustained coverage-reviewed campaign, unsafe/native review and full AV1 conformance remain open, so the gate is not yet met.
- 2026-11-12 — Under the owner's v1.0 direction (own codec ports by default, external backends selectable, pending owner confirmation), two defaults change without changing any feature's dependency: `jpeg-xl-own-read` makes the workspace libjxl-rs reader the default JPEG XL input whenever it is compiled in, and `cli` now enables it ([ADR-0032](0032-jpeg-xl-workspace-decoder-input.md)); `avif-own-write` makes the workspace libavif/AOM writer the default AVIF encoder whenever it is compiled in ([ADR-0037](0037-selectable-workspace-avif-encoder.md)). In the table above, `jpeg-xl-read` (jxl-oxide) and `avif-write` (rav1e) are therefore the default only in builds without the corresponding workspace feature; otherwise they are explicit backends. Rule 2's interim status for both external crates is unchanged: neither is removed (ADR-0025 point 4). The toolchain boundary is unchanged: `jpeg-xl-own-read` builds on stable Rust 1.98, while `avif-own-write` and `cli` need the pinned nightly and native macOS ARM64 or GNU Linux x86-64; a stable-toolchain AVIF-output build still uses rav1e. Because Cargo unifies features, a dependency enabling a workspace feature changes the default of the whole build; callers that need a fixed backend select it explicitly.
- 2026-11-12 — [ADR-0039](0039-jpeg-xl-output-through-the-workspace-encoder.md) adds lossy JPEG XL output: `jpeg-xl-write` now also depends on the new safe `ferrisma-jxl-encoder` bridge to the port's public encoder (lossy VarDCT, effort 7, distance 0.05 to below 3.0), defaults to lossy d1.0 (pending owner confirmation), stays stable-compatible (Rust 1.98) and joins `cli`. The license/NOTICE review (#66) for distributed binaries remains open.
- 2026-11-15 — Owner decision (ADR-0032): `jxl-oxide` and `jxl-grid` are no longer runtime dependencies. `jpeg-xl-read` now compiles the workspace `ferrisma-jxl-decoder` → `libjxl-rs` reader, which was `jpeg-xl-own-read` (working decision on the name, delegated); `jxl-oxide` 0.12.6 stays as a `[dev-dependencies]` entry for independent cross-checks in tests, and as the existing dev-dependency of `ferrisma-jxl-decoder` for the benchmark's context column. The jxl-oxide crates (21 packages) left the fuzz crate's lockfile; the root lockfile keeps them for the dev-dependency.
- 2026-11-15 — Owner decision (ADR-0037): `rav1e` and `avif-serialize` are no longer dependencies; `avif-write` now compiles the workspace `ferrisma-avif-write` → `libavif-rs` writer, which was `avif-own-write` (working decision on the name, delegated). NASM is no longer a prerequisite of any engine feature. `ravif` stays a test-only dev-dependency (it pulls rav1e without assembly into test builds). 62 package entries left the fuzz crate's lockfile with rav1e (83 with the jxl-oxide entry above); the root lockfile lost `nasm-rs`.
- 2026-11-15 — Decision 5 (MSRV) is superseded by the owner's MSRV decision of this date, recorded in [ADR-0040](0040-stable-public-contract-and-compatibility-policy.md): `ferrisma` declares `rust-version = "1.99"` for every feature (AVIF's C-variadic functions), and the codec ports published on their own declare their measured floors.
- 2026-11-26 — Finalized as a living record, owner decision: status Accepted; stale passages corrected in place, dropped decisions marked, open questions limited to open issues.
- 2026-12-03 — Moved the durable rationale of the research notes into [this record](#2026-12-03-rationale-moved-from-the-research-notes) (issue #52): the WebP alternatives and license boundary, the JPEG encoder candidates, the `zenavif` exclusion and the adapter review checklist. The three capability levels and the anti-patterns of `format-capabilities.md` went to [ADR-0005](0005-codec-capabilities-and-pixel-contracts.md). Corrected the port plan's claim that lossy WebP is full-range BT.601: it is limited range. The notes (`docs/research/2026-10-31-encoder-and-cms-candidates.md`, `codec-adapter-audit.md`, `2026-11-05-jpeg-and-webp-codec-evaluation.md`, `2026-11-05-libwebp-port-plan.md`, `2026-11-05-libwebp-port-workplan.md`, `format-capabilities.md`) are removed; the Related line links their last versions. No decision changes.
- 2026-12-21 — [ADR-0053](0053-jpeg-output-and-ferrisma-jpeg-enc.md) adds opt-in still JPEG output (`jpeg-write`, never the default format) through the Ferrisma-owned pure-Rust `crates/ferrisma-jpeg-enc` crate (`MIT OR Apache-2.0`, sole runtime dependency `ferrisma-simd`, zero external runtime crates and zero assembly). `zenjpeg` (`AGPL-3.0`) and external third-party runtime JPEG encoder crates remain excluded.
- 2026-12-23 — **Batteries-included default features (owner decision):** moved from `default = []` (originally chosen on 2026-11-05 while third-party codecs were interim and AVIF required nightly Rust and NASM) to `default = ["full"]`, where `full = ["portable", "avif-read", "avif-write"]` and `portable = ["jpeg-read", "jpeg-write", "webp-read", "webp-write", "png-read", "png-write", "jpeg-xl-read", "jpeg-xl-write", "icc"]`. `cli = ["full"]` keeps the binary behind its feature with no extra dependencies. Rationale: every codec is now first-party, stable Rust 1.99+, zero-assembly, and pure Rust without NASM; `cargo add ferrisma` should work out of the box for all modern formats + ICC rather than surprising callers with `FeatureDisabled` at runtime. Opt-out remains clean and CI-enforced: `default-features = false` preserves the codec-free core (`ferrisma-kernels` only, `#![forbid(unsafe_code)]`), and `default-features = false, features = ["portable"]` gives every format that works with `panic = "abort"` and on targets outside AVIF's 6 supported native 64-bit platforms (also used by `[package.metadata.docs.rs]`). Historical `default = []` rationale is preserved above in Context and earlier log entries.
