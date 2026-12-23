# ADR-0040: Stable 1.0 public contract, compatibility, versioning, and upgrade policy

- **Status:** Accepted (the tiers bind from 1.0.0; owner decisions for #271 recorded on 2026-12-08)
- **Date:** 2026-11-12
- **Last reviewed:** 2026-12-23
- **Supersedes:** None. It replaces decision 6 ("no stability promise") of [ADR-0017](0017-minimal-public-facade-and-cli.md) for the items it marks stable.
- **Superseded in part by:** [0041](0041-v1-quality-gate-equivalence-with-the-ported-original.md) (when version 1.0 may be used and release tooling); [0045](0045-recipe-api.md) (the planned recipe call shape and configuration)
- **Related:** [0010](0010-dual-licensing.md), [0017](0017-minimal-public-facade-and-cli.md), [0018](0018-optional-codec-and-cms-dependencies.md), [0020](0020-kernel-crate-and-isa-dispatch.md), [0024](0024-pluggable-encoders-and-libavif-rs-backend.md), [0026](0026-codecs-in-one-repository-and-workspace.md), [0034](0034-thumbnail-geometry.md), [0037](0037-selectable-workspace-avif-encoder.md), [publishing](../publishing.md), [release automation](../release-automation.md), [compatibility guide](../compatibility.md), tracker #196

## Context

The v1.0 tracker (#196) asks for a reviewed public API and CLI contract,
feature stability boundaries, error semantics, a compatibility and
versioning policy, and upgrade guidance before stability is promised.
[ADR-0017](0017-minimal-public-facade-and-cli.md) records the first facade.
Ferrisma 0.1.0 is a functional [Rust preview](../getting-started.md#install-the-cli)
with a published engine and CLI. The owner accepted this policy on 2026-11-26.
[#271](https://github.com/sebastian-software/ferrisma/issues/271) tracks the
remaining review of what 1.0 will freeze. [ADR-0045](0045-recipe-api.md) defines
the planned recipe interface, which the current facade and CLI do not expose.

Verified facts on 2026-11-12 (branch on top of `90b638dd`):

- The library exposes two modules, `pipeline` and `cli`. Graph, planner,
  executor, codec adapters, color contract, and memory types are private.
  The engine crate forbids `unsafe`; codec types never appear in public
  signatures.
- `ferrisma::pipeline::{KernelLevel, KernelLevelReason}` are re-exports of
  `ferrisma_kernels::{IsaLevel, LevelReason}`, so `ferrisma-kernels` is a
  public dependency. _Changed 2026-11-16:_ both are `ferrisma`'s own enums
  (amendment of that date, item 4).
- `examples/consumer.rs` exercises the facade outside the test suite,
  including every documented failure category and resource limit; its
  `--self-check` passes (10 scenarios) and runs in CI.
- The `avif-read`, `avif-own-write`, and `cli` features require the pinned
  nightly and native macOS ARM64 or GNU Linux x86-64; everything else
  builds on stable Rust 1.98 (CI MSRV job). Since 2026-11-15 the AVIF features (`avif-read`,
  `avif-write`, `cli`) build on stable Rust 1.99 instead (libavif-rs ADR 0060),
  and since the owner's MSRV decision of the same day the engine declares
  1.99 for every feature (amendment log, 2026-11-15). _Correction
  2026-11-16:_ `avif-own-write` no longer exists (its writer is `avif-write`
  since 2026-11-15), and no feature needs the nightly; only the native
  targets remain.
- On this branch, every public facade item is documented
  (`#![warn(missing_docs)]`), and the growable enums and output-only structs
  are `#[non_exhaustive]` (see the inventory below).

## Public surface inventory

### Rust API (`ferrisma::pipeline`)

This inventory describes the current `pipeline` facade. The amendment log
records the 2026-11-16 reshaping. Options use constructors or `Default`,
`with_*` methods, and getters. Report structs are `#[non_exhaustive]` with
public fields. The owner review below covers the transition to ADR-0045.

| Item | Kind | Tier (binds from 1.0.0) | Notes |
| --- | --- | --- | --- |
| `transcode`, `inspect` | fn | `inspect` Stable; `transcode` Stable in 0.x, migrating to `Engine::run` (ADR-0045) for 1.0 | `transcode` stays as a single-target wrapper during 0.x (candidate for deprecation before 1.0 once `Recipe` reaches parity); `inspect` stays stable. Both borrow their options (`&TransformOptions`, `&InspectionLimits`) since 2026-11-16. |
| `recipe::*`, `Engine::run` | module, method | Target Stable for 1.0 (Experimental during 0.x rollout; ADR-0045) | Primary 1.0 processing contract: one source, one or more variants/crops, one or more targets, single-decode planner, canonical hash, and upfront validation. |
| `InspectionLimits`, `ImageMetadata` | struct, struct | Stable | JPEG and WebP only; `InspectionLimits` in the construction style, `ImageMetadata` non-exhaustive |
| `Cicp` (`ImageMetadata::rendered_cicp`) | struct | Stable with `ImageMetadata` | Non-exhaustive output struct with named fields since 2026-11-16 (problem 8) |
| `TransformOptions` | struct, private fields, `Clone`, `new(geometry)`, `with_*`/getters | Stable | Problems 1–3 and 10 closed 2026-11-16; field docs state each setting's scale and limit; `max_output_bytes` describes when the limit is checked as this release's behavior (problem 16) |
| `CancellationToken`, `TransformOptions` cancellation token and deadline settings | struct, methods | Experimental | Cooperative image cancellation (#201). Cloned tokens share a signal, and deadlines use a monotonic clock. |
| `OutputGeometry` (`Exact { width, height }`, `Resize(ResizeOptions)`) | enum | Stable | Non-exhaustive; replaces `output_width`/`output_height` and `transcode_resized` (problem 3) |
| `OutputSettings` (`Avif`, `WebP`, `JpegXl`), `OutputSettings::format`, `default_for` | enum, methods | Stable; the `Avif` and `JpegXl` payloads keep their own tiers | Non-exhaustive; replaces `output_format` and the per-format fields in `TransformOptions` and `EncodeRequest` (problem 2) |
| `Crop` | struct, `Copy`, `new`, getters | Stable | Non-exhaustive since 2026-11-16 (was a deliberately exhaustive plain rectangle) |
| `ResizeOptions`, `ResizeFit` | struct, enum | Stable | Construction style; `ResizeFit` non-exhaustive |
| `CoverAnchor`, `ResizeOptions::cover_anchor`, `with_cover_anchor` | enum, methods | Experimental | Non-exhaustive named positions for cover. Default `Center` preserves prior rounding; subsumed by `Focus` in ADR-0045 for 1.0. |
| `ResizeFilter` (`Area`, `Lanczos3`) | enum | Stable | Non-exhaustive |
| `InputProfilePolicy` | enum | Stable | Non-exhaustive; `Strict` default |
| `ImageFormat`, `OutputFormat` | enum | Stable | Non-exhaustive |
| `Threads` (`Automatic`, `Count(NonZeroUsize)`, `ONE`, `MAX`) | enum, consts | Stable | Non-exhaustive (problem 9, 2026-11-16) |
| `WebpOptions` (`Lossy(WebpLossy)`, `Lossless(WebpLossless)`), `WebpLossy`, `WebpLossless` | enum, structs | Experimental (native encoder override under ADR-0045) | Non-exhaustive; per-profile settings structs since 2026-11-16; libwebp's own scales. Stable in the 0.x facade, moves into recipe configuration (`[encoder.webp]`, Experimental) for 1.0. |
| `WebpOptions::DEFAULT_METHOD`, `WebpOptions::MAX_METHOD` | consts | Experimental | libwebp's default and largest method (4, 6) |
| `JpegXlOptions` (`Lossy(JpegXlLossy)`, `Lossless(JpegXlLossless)`), `JpegXlLossy`, `JpegXlLossless` | enum, structs | Experimental (ADR-0039); default lossy d1.0, patches off (owner decision 2026-11-15) | Non-exhaustive; per-profile settings structs since 2026-11-16; native override under ADR-0045 |
| `JpegXlOptions::MIN_LOSSY_DISTANCE`, `MAX_LOSSY_DISTANCE`, `depth()`, `with_depth()` | consts, methods | Experimental | The admitted distance range (0.05, exclusive 3.0) and the depth of either profile |
| `BitDepth` (`FollowInput`, `Exact(u8)`) | enum | Experimental | Non-exhaustive; replaces `Option<u8>` (room for float and "at most N"); tied to native encoder overrides |
| `ChromaSubsampling` | enum | Experimental (with `AvifOptions`) | Non-exhaustive |
| `AvifOptions` | struct, construction style | Experimental (owner decision 2026-11-15, ADR-0037) | libavif's scales; `avifenc` defaults 60, 60, 6, depth follows the input, 4:4:4; native override under ADR-0045 |
| `AvifDecoder`, `TransformOptions::avif_decoder`, `with_avif_decoder` | enum, methods | Experimental | `Dav1d` is the default and `Libaom` is the reference selector. A nondefault selector for non-AVIF input is refused. |
| `LibavifBackend`, `LibavifBackend::new` | unit struct | Experimental (`avif-write`) | Non-exhaustive since 2026-11-16, built with `new()` or `Default`; ADR-0037 |
| `WorkingPrecision` | enum | `F32` stable; `F64Reference` experimental (verification only) | Non-exhaustive |
| `Output` | struct | Stable | Non-exhaustive; `format`, `bytes`, `width`, `height`, `report` |
| `ProcessingReport`, `SourceAccess` | struct, enum | Stable field names for the covered items; values are observations | Non-exhaustive, `Clone` not `Copy` since 2026-11-16; new fields are additive. `decoder_backend` and `encoder_backend` name the ported originals since 2026-11-16 (experimental values) |
| `StageTimings` | struct | Experimental | Wall-clock observations, never a contract; not `Copy` since 2026-11-16; "`total` is at least the sum of the stages" is this release's behavior (problem 16) |
| `ProcessingReport::decoder_work`, `DecoderWork` | field, struct | Experimental | Non-exhaustive, not `Copy` since 2026-11-16; ADR-0012; "`requested` equals `crop`" is this release's behavior (problem 16) |
| `WorkCount` (`Exact`, `AtLeast`), `WorkCount::at_least` | enum, method | Experimental | Non-exhaustive; only `Exact` bounds the work from above |
| `ProcessingReport::input_depth`, `output_depth` | fields | Experimental | Bits per sample read and written |
| `ColorSignal`, `ProcessingReport::color_signal` | enum, field | Stable (owner decision 2026-12-08) | Non-exhaustive; reports the signal used, never a precedence |
| `KernelLevel`, `KernelLevelReason`, `TransformOptions::kernel_level_ceiling` | enums, setting | Experimental (diagnostics) | Ferrisma's own enums since 2026-11-16 (problem 7); no `Sve2` |
| `ProcessingError`, `ProcessingErrorKind` | struct, enum | Stable | Kind is non-exhaustive (`OutputLimitExceeded` since 2026-11-16, problem 5); message text is not stable |
| `RefusalReason`, `ProcessingError::refusal_reason` | enum, method | Stable (owner decision 2026-12-08) | Non-exhaustive closed vocabulary by refusal class (thirteen variants); `None` outside it |
| `ProcessingReport::discarded`, `Discarded`, `DiscardedSet` | field, enum, set | Stable (owner decision 2026-12-08, ADR-0042 D2) | Non-exhaustive classes of information left out of a correct picture; CLI `discarded=` |
| `Engine` (`new`, `threads`, `transcode_batch`, `run`), `BatchItem` | structs, methods | Stable (`Engine`, `Engine::run` target Stable for 1.0); `transcode_batch`/`BatchItem` 0.x | ADR-0022 and ADR-0045; `Engine` implements `Clone`; `BatchItem` uses `new` and getters |
| `Engine::with_icc_cache_bytes`, `Engine::icc_cache_bytes`, `ProcessingReport::batch_icc_cache_peak_bytes` | methods, field | Experimental | Batch-scoped cache control and observation (ADR-0022); the cache has a separate allowance. |
| `transcode_with`, `Engine::transcode_batch_with` | fn | Experimental | ADR-0024 backend extension point (`transcode_resized_with` removed 2026-11-16) |
| `EncoderBackend`, `RowEncoder: Send`, `EncodeRequest` (`output`, `width`, `height`, `has_alpha`, `depth`, `threads`, `max_output_bytes`; `new`, `format()`), `EncodedImage`, `EncodeError`, `EncodeErrorKind` | traits, structs, enum | Experimental | `RowEncoder: Send` and `EncodeRequest::new` since 2026-11-16; output-limit request and error since 2026-11-30 (#201). Every new row axis is an opt-in with a conservative default (ADR-0024). |

No type of another crate is part of this API since 2026-11-16 (the kernel
enums were the last; `cargo public-api` of the reshaping change shows no
foreign path).

### Rust API (`ferrisma::cli`)

`cli::run(args, backend)` and `cli::main(args, backend) -> ExitCode` remain
public so the binary and the internal `ferrisma-avif-adapter` package share
the same command, and are marked `#[doc(hidden)]` (owner decision 2026-12-08,
problem 12). Tier for both: **Experimental (internal)**; the binary's command
line, not these functions, is the stable CLI contract.

### Cargo features

| Feature | Tier (binds from 1.0.0) | Toolchain |
| --- | --- | --- |
| `default` (`["full"]`), `full` (`["portable", "avif-read", "avif-write"]`) | Stable as the batteries-included bundle on supported native targets (since 2026-12-23, ADR-0018); opt out with `default-features = false` | Stable 1.99, supported AVIF targets, `panic = "unwind"` |
| `portable` (`jpeg-read`, `jpeg-write`, `webp-read`, `webp-write`, `png-read`, `png-write`, `jpeg-xl-read`, `jpeg-xl-write`, `icc`) | Stable as the non-AVIF bundle (since 2026-12-23, ADR-0018; use with `default-features = false`); its `jpeg-xl-write`, `png-*`, and `jpeg-write` members keep their own tiers | Stable 1.99, targets with 64-bit atomics (no AVIF 6-target or `panic = "unwind"` constraint) |
| `jpeg-read`, `webp-read`, `webp-write`, `icc` | Stable | Stable 1.99 (1.98 before 2026-11-15) |
| `png-read`, `png-write` (ADR-0050), `jpeg-write` (ADR-0053) | Experimental | Stable 1.99 |
| `jpeg-xl-read` | Stable as "JPEG XL input"; since 2026-11-15 the workspace libjxl-rs reader, the only one (ADR-0032) | Stable 1.99 (1.98 before 2026-11-15) |
| `jpeg-xl-write` (in `cli` since 2026-11-12, ADR-0039) | Experimental | Stable 1.99 (1.98 before 2026-11-15) |
| `avif-read`, `avif-write` | Stable on supported native targets (owner decision 2026-12-08) | Stable 1.99 (pinned nightly before 2026-11-15), supported AVIF targets (macOS ARM64, GNU Linux x86-64/ARM64, Linux musl x86-64/ARM64, Windows x86-64 MSVC) |
| `cli` (`["full"]`) | Stable as the command-line capability on supported native targets (owner decision 2026-12-08); its compiled JPEG XL writer stays Experimental | Stable 1.99, supported AVIF targets |

### Command line (`ferrisma` binary, `cli` feature)

| Element | Tier (binds from 1.0.0) |
| --- | --- |
| Positional `INPUT OUTPUT WIDTH HEIGHT`; input format from the extension (`jpg`, `jpeg`, `webp`, `jxl`, `avif`); output from `.avif` or `.webp` | Stable in 0.x; migrating to recipe CLI (ADR-0045) for 1.0 |
| `--assume-srgb`, `--use-rendered-icc` | Stable |
| `--webp-quality=`, `--webp-method=`, `--webp-lossless`, `--webp-level=` | Stable in 0.x; moving into `--config` (`[encoder.webp]`, Experimental) under ADR-0045 |
| `--crop=x,y,w,h` | Stable |
| `--max-input-mb=`, `--max-input-mpx=`, `--budget-mb=`, `--max-output-mb=` | Stable (`--budget-mb` default 2048 since 2026-11-16, 1024 before) |
| `--transform-threads=`, `--encoder-threads=` | Stable |
| `--filter=area\|lanczos3`, `--fit=inside\|cover\|fill` (`--area` removed without compatibility alias) | Stable (owner decision 2026-12-08, problem 15) |
| `--avif-quality=`, `--avif-alpha-quality=`, `--avif-speed=`, `--avif-depth=8\|10\|12` (12 and "omitted follows the input" since 2026-11-15), `--avif-chroma=444\|420` | Experimental, as `AvifOptions` |
| `--reference`, `--kernel-level=scalar\|neon\|avx2\|avx512` | Experimental (verification and diagnostics) |
| `.jxl` output, `--jxl-distance=`, `--jxl-lossless` (ADR-0039) | Experimental |
| `--avif-decoder=dav1d\|libaom` | Experimental (with `AvifDecoder`) |
| `--jxl-depth=8..16` (since 2026-11-15; omitted follows the input) | Experimental |
| Exit status 0 success, 2 usage error (missing positionals, unknown, repeated or contradictory flag, unsupported extension, a value that does not parse, `InvalidOptions`), 1 processing error (since 2026-11-16; before: 2 only for fewer than four positionals, 1 for everything else) | Stable |
| Standard error: one line `error: <message>` (message text not stable); for an error the engine returned, a second line `failure: kind=<kind> reason=<reason or none>` with lower-case hyphenated names owned by the CLI (since 2026-11-16) | Stable (`failure:` format and enum names; owner decision 2026-12-08) |
| `--help`, `-h`: usage on stdout, exit 0 (since 2026-11-16) | Stable (owner decision 2026-12-08) |
| `--version`, `-V`: four lines on stdout (version, target, features, build), exit 0, precedence over every other argument | Stable (owner decision 2026-12-08) |
| Each flag at most once; mutually exclusive pairs refused with both names (owner decision 2026-11-15) | Stable |
| Publish the encoded destination by atomic rename after staging and synchronizing it (since 2026-11-30, #255) | Stable (owner decision 2026-12-08) |
| `report:` key=value line on stdout | Stable keys and CLI-owned enum value names (`precision`, `color_signal`, `discarded`; owner decision 2026-12-08); new keys are additive before `discarded=`; `encoder=`/`decoder=` and `kernel_level=` remain Experimental values |
| `decoder_work:` line on stdout (rectangles `WxH+X+Y`, counts with `>=` for a lower bound) | Experimental |
| Human-readable `Encoded …`, `Timings: …` lines and the stderr memory note | Not stable |

## Decision

Ferrisma 0.2.0 is a preview of the current Rust facade and CLI. It ships
the single-image `transcode` and `inspect` entry points, the batch facade,
and the current command line.

The [recipe API in ADR-0045](0045-recipe-api.md) is the target for 1.0.
Decide the migration from the current facade and CLI in #271, then verify
the agreed contract with an external Rust consumer and CLI tests before
freezing it.

Accepted as the working policy (owner, 2026-11-26). 0.x pre-releases come first (owner, 2026-11-24); the stable tiers bind from 1.0.0 on, and every item marked "Tier not decided" is treated as experimental until the owner decides it (the open questions list them):

1. **Tiers.** Items marked stable above are covered by SemVer from 1.0.0 on.
   Experimental items are documented as such in rustdoc and in the
   [compatibility guide](../compatibility.md), may change or disappear in any
   minor release, and must not be required to use a stable feature. Private
   items have no compatibility promise.
2. **Semantic versioning** follows Cargo's SemVer rules for every published
   package. Breaking changes for `ferrisma` include: removing or renaming a
   stable item, feature, or CLI flag; changing a signature; adding a public
   field to a struct that is not `#[non_exhaustive]`; adding a required method
   to a stable trait; changing a default that changes output semantics
   (dimensions, orientation, color meaning, alpha, the strict color policy);
   or making a stable feature require a different toolchain. Not breaking:
   new variants of non-exhaustive enums (including new
   `ProcessingErrorKind` categories), new report fields, new optional
   features, error message text, timings, memory observations, and changed
   encoded bytes at the same documented semantics (encoder improvements).
3. **Output compatibility.** Ferrisma promises the documented meaning of the
   output (format, dimensions, color, alpha, orientation), not byte-identical
   files across versions. Byte-level changes are listed in the changelog.
4. **Rust version policy.** The stable feature set declares
   `rust-version` and keeps a CI job at that version. Raising it is allowed
   in a minor release, never in a patch release, and is announced in the
   changelog. Nightly-only experimental features name the exact pinned
   nightly in the release notes; changing that pin is a minor-release change.
   Amended 2026-11-15 (owner decision, amendment log): the product has one
   minimum, Rust 1.99, for every feature; the codec ports published on their
   own declare their measured floors; a raise is deliberate, in its own
   change, to a release then at least three months old; and a CI job builds
   and tests each package group at exactly its declared version.
5. **Dependencies.** Codec and CMS crates stay out of public signatures
   (ADR-0017), so their major versions are internal. `ferrisma-kernels` was
   a public dependency while `KernelLevel` was re-exported (problem 7);
   since 2026-11-16 `ferrisma` defines its own kernel-level enums, so the
   kernels are internal like the bridges, and `ferrisma` requires the
   kernels and its four bridges with `=` (amendments of that date).
6. **Deprecation and upgrade guidance.** Stable items are deprecated with
   `#[deprecated(since, note)]` for at least one minor release before removal
   in the next major release. Each release has a changelog entry with
   *Breaking*, *Added*, *Changed*, *Output changes*, and *Toolchain* sections;
   each major release adds an upgrade guide to the compatibility document.
7. **Applied now (uncontroversial):** documentation for every public item and
   `#[non_exhaustive]` on the growable enums (`ImageFormat`, `OutputFormat`,
   `WebpOptions`, `AvifEncoder` and `JpegXlDecoder` (both removed on
   2026-11-15, see the amendment log), `InputProfilePolicy`,
   `WorkingPrecision`, `ChromaSubsampling`, `SourceAccess`, `ResizeFit`,
   `ResizeFilter`, `KernelLevel`, `KernelLevelReason`) and the output-only
   structs (`Output`, `ProcessingReport`, `StageTimings`, `ImageMetadata`).
   `ProcessingErrorKind`, `EncodeErrorKind`, `EncodeRequest`, and
   `EncodedImage` already were. Consumers that matched these enums
   exhaustively need a wildcard arm; nothing in the workspace did.

## Problems to resolve before 1.0 (recommendations; each is marked Done or Not implemented)

The numbered recommendations record the pre-1.0 review and the changes it
produced. See the [owner review](#open-questions) for the decisions that remain,
including the streaming compatibility check in item 16.

1. **Input option structs cannot grow.** `TransformOptions`,
   `ResizeOptions`, `InspectionLimits`, `BatchItem`, and `LibavifBackend` have
   public fields and no `#[non_exhaustive]`, and the documented usage is a
   struct literal with `..TransformOptions::default()`. Adding any option is
   then a breaking change. Making them non-exhaustive forbids that literal
   (including the functional-update form) outside the crate; callers would
   use `let mut o = TransformOptions::default(); o.quality = 80.0;` or a
   builder. Recommendation: mark them `#[non_exhaustive]` before 1.0 and
   update the examples and documentation in the same change. _Done on
   2026-11-16 (owner decision; amendment of that date, item 1):_ every
   option type is `#[non_exhaustive]` with private fields, a constructor or
   `Default`, and `with_*` methods with getters.
2. **`TransformOptions` mixes formats.** `quality`, `speed`,
   `chroma_subsampling`, and `avif_encoder` apply only to AVIF, while WebP uses
   `webp`; `quality`/`speed` change scale with the selected AVIF encoder.
   Recommendation: an `AvifOptions` value parallel to `WebpOptions`, or an
   output enum carrying per-format settings. _Done on 2026-11-15 (owner
   decision, ADR-0037, ADR-0043 D4):_ `AvifOptions`, and the mixed fields
   are removed. _Completed on 2026-11-16 (amendment of that date, item 1):_
   one `OutputSettings` enum replaces the output format and the per-format
   fields, in `TransformOptions` and `EncodeRequest`.
3. **Two geometry entry points.** `output_width`/`output_height` are ignored
   by `transcode_resized`. Recommendation: one geometry enum (exact or
   `ResizeOptions`) inside the options, or keep both functions and document
   the ignored fields (done in rustdoc). _Since 2026-11-15 (owner decision,
   ADR-0042):_ not ignored but refused when they differ from the default;
   the geometry enum stays a recommendation. _Done on 2026-11-16 (amendment
   of that date, item 1):_ `OutputGeometry::{Exact, Resize}` is the
   constructor's argument; `transcode_resized` and its `_with` twin are
   gone.
4. **Backend variants double the API.** Each entry point has a `_with`
   twin. Recommendation: keep the twins experimental for 1.0, or fold the
   backend into an options value later.
5. **Output-limit errors are misreported.** Exceeding `max_output_bytes`
   returns `ResourceExhausted`, and the WebP writer's message says "managed
   buffer needs 12 bytes with 64 bytes available", which describes the
   pixel budget. Recommendation: an additive `OutputLimitExceeded` kind and
   an accurate message. _Done on 2026-11-16 (amendment of that date, item
   3)._
6. **No structured error details.** `ProcessingError` exposes `kind()`,
   the message, and `refusal_reason()` (#212): since 2026-11-14 for four
   refusals, since 2026-11-15 for every documented refusal class of the
   [supported matrix](../supported-matrix.md) (twelve reasons). Additive accessors (which limit, requested and allowed
   values) and `source()` can follow after 1.0.
7. **`KernelLevel` couples SemVer to `ferrisma-kernels`.** Recommendation:
   define the two diagnostic enums in `ferrisma` and map them, or keep them
   experimental and version both crates together. _Since 2026-11-15 (owner
   decision O3, ADR-0041):_ all packages share one version, which
   [release automation](../release-automation.md) noted makes this problem
   moot; the recommendation to define the enums in `ferrisma` was followed (below).
   _Not moot (API review of 2026-11-16):_ one shared version does not stop
   a caret requirement from resolving a published `ferrisma` to a later
   kernels or bridge release whose API changed, and the bridges follow no
   SemVer of their own. Since 2026-11-16 `ferrisma` requires the kernels and
   the four bridges with `=` (amendment of that date, item 4); the
   kernel-level enums are still foreign types in `ferrisma`'s API, so the
   recommendation to define them in `ferrisma` was followed. _Done on
   2026-11-16 (amendment of that date, item 4):_ `ferrisma` defines both
   enums; no foreign type remains in its API.
8. **Raw CICP.** `ImageMetadata::rendered_cicp` is `Option<[u8; 4]>`.
   Recommendation: a named `Cicp` struct with primaries, transfer, matrix,
   and full-range fields. _Done on 2026-11-16 (amendment of that date, item
   6)._
9. **Thread counts use `0` as "automatic".** `transform_threads`,
   `encoder_threads`, and `Engine::new` overload `usize`. Recommendation:
   `Option<NonZeroUsize>` or a small `Threads` enum. _Done on 2026-11-16
   (amendment of that date, item 5):_ `Threads`, and `Engine::new` refuses
   instead of clamping.
10. **`Copy` on `TransformOptions`.** Any future non-`Copy` option (for
    example a caller-supplied ICC profile) would break it. Recommendation:
    drop `Copy` before 1.0 if such options are plausible. _Done on
    2026-11-16 (amendment of that date, item 2):_ for the options, the
    reports, `EncodeRequest`, `BatchItem` and `Engine`.
11. **`AvifEncoder::Libavif { depth }` and `LibavifBackend { depth }`
    duplicate the same configuration.** Recommendation: one type. _Done on
    2026-11-15:_ the depth is `AvifOptions::depth` only; `LibavifBackend`
    reads it from the request.
12. **The shared command is available to library callers.** `cli::run` and
    `cli::main` are public and experimental. _Done on 2026-12-08 (owner
    decision, #271):_ `ferrisma::cli`, `cli::run`, and `cli::main` are marked
    `#[doc(hidden)]`; they stay callable by the binary and internal adapter
    crates without being part of the documented library API.
13. **CLI help.** _Since 2026-11-16 (amendment of that date):_ `--help`
    and `-h` print the usage on standard output and exit 0, and an unknown
    flag exits 2. Before, there was no `--help`; usage was printed only for
    too few arguments, and an unknown flag exited 1. `--version` (and `-V`) exists
    since 2026-11-13 (#237, [compatibility guide](../compatibility.md)).
    _Done on 2026-12-08 (owner decision, #271):_ `--help`/`-h` and
    `--version`/`-V` are assigned to the Stable tier.
14. **CLI units differ.** `--max-input-mb`, `--budget-mb`, and
    `--max-output-mb` use MiB, while `--max-input-mpx` uses 10^6 pixels.
    Recommendation: document the units (now in the compatibility guide) or
    rename with explicit units.
15. **CLI filter and fit flags.** `--area` was a lone switch, the CLI could
    not express `ResizeFit`, and `--kernel-level` lacked `avx512` (added
    2026-11-13 as the AVX-512 opt-in, ADR-0020 decision D6).
    _Done on 2026-12-08 (owner decision, #271):_ `--filter=area|lanczos3` and
    `--fit=inside|cover|fill` replace `--area` outright without a legacy alias.
16. **Compatibility with later streaming** (owner constraint of
    2026-11-15). Row-wise or streaming reading and writing at both ends
    (#197, #198) and ROI decode (#60) stay after 1.0; the scope is not
    widened for them now. But the 1.0 contract must not fix anything that
    those improvements would have to break. The API review before 1.0
    checks every stable item for such an assumption, for example a
    signature that requires the whole input or output in memory, a report
    field or error kind that only a whole-frame decoder can fill, or a
    guarantee about when work happens. _Partly done on 2026-11-16_ (API
    review of that date, amendment item 5): the review found the reading
    and the writing side compatible after pre-1.0 changes. Four rustdoc
    guarantees that streaming would have to break were reworded into
    descriptions of today's behavior, without a behavior change: the
    `transcode` rustdoc ("only one decoder region is requested"),
    `DecoderWork::requested` ("equals `crop`"), `StageTimings::total` ("at
    least the sum of the other stages"), and `TransformOptions::max_output_bytes`
    ("checked after their encoder returns"). What remains, all owner
    decisions: the output-limit kind (`ResourceExhausted` today, problem 5),
    `Copy` on the report types and `TransformOptions` (problem 10),
    exhaustive `TransformOptions` and `InspectionLimits` (problem 1), `Send`
    on `RowEncoder`, the CLI's output-file atomicity (the file is written
    only after success today, not promised), and the reader and writer entry
    points themselves, which can be added later. _Updated 2026-11-16
    (amendment of that date):_ the output-limit kind (item 3), `Copy` (item
    2), the exhaustive option structs (item 1) and `Send` on `RowEncoder`
    (item 7) are done. What remains for streaming are additive entry points
    only: a reader form (`transcode_reader`, `inspect_reader` over
    `Read + Seek`, beside the `&[u8]` functions; batch items gain a second
    constructor or type for a reader), a writer form (`transcode_into` over
    `&mut dyn Write` returning the report, and a defaulted
    `EncoderBackend::begin_into`), and tiled or region rows through a new
    defaulted `RowEncoder` method with an `EncoderBackend` capability (the
    opt-in rule of item 7). CLI output-file atomicity was resolved on
    2026-11-30 (see the amendment of that date).

## Consequences

+ Callers can rely on a documented subset, and maintainers know which
  changes need a major release.
+ Non-exhaustive enums and output structs let Ferrisma add formats, policies,
  error kinds, and report fields in minor releases.
- Exhaustive matches on the affected enums now need a wildcard arm, and
  output structs can no longer be constructed outside the crate (no
  workspace code did either).
- Until problems 1, 2, 7, and 10 were decided (2026-11-16), a 1.0.0
  release would have frozen shapes that the review identified as hard to
  evolve.
- The current CLI builds with the same stable Rust floor as the library.
  The tiers for AVIF and JPEG XL output capabilities are tracked separately.

## Alternatives considered

- **Declare the whole current surface stable.** Freezes experimental
  backends, diagnostic types, and option shapes with known problems.
- **Stay on 0.x indefinitely.** Honest about churn, but gives users no
  upgrade rules; Cargo already treats 0.x minor versions as breaking, which
  this policy keeps until the maintainer accepts 1.0.
- **Separate `ferrisma-cli` crate now.** Cleaner library surface, but ADR-0008
  asks for a demonstrated need; deferring keeps the published chain shorter.
- **Builder-only API.** Avoids public fields entirely, at the cost of more
  surface; problem 1 lists it as one option.

## Validation

- `cargo doc` without missing-documentation warnings for the engine crate
  (`#![warn(missing_docs)]`, denied in CI through `-D warnings`).
- `examples/consumer.rs --self-check` in CI asserts the stable failure
  categories and limits through the public API.
- A consumer of the published 0.1.0 crates exercised the preview facade from
  a separate workspace. See the [publication evidence](../publishing.md).
- Before 1.0, exercise the agreed Rust and CLI surfaces from an external
  consumer. For releases after 1.0.0, check against the previous public
  contract with a tool such as `cargo-semver-checks` and the CLI contract tests.

## Review when

Review when the owner approves the 1.0 surface or updates the recipe migration,
a new output format, color policy, or backend is added, or a consumer reports
that a stable item cannot express its use case.

## Open questions

All six 1.0 surface review rows tracked in
[#271](https://github.com/sebastian-software/ferrisma/issues/271) were decided
by the owner on 2026-12-08:

| Decision for 1.0 | Owner decision (2026-12-08) |
| --- | --- |
| Rust entry points and migration | `Recipe` + `Engine::run(Source, &Recipe)` ([ADR-0045](0045-recipe-api.md)) is the primary 1.0 processing API. `inspect` stays **Stable**. `transcode`, `Engine::transcode_batch`, and `BatchItem` stay public during 0.x and are thin wrappers or deprecation candidates before 1.0 once `Recipe` reaches parity. |
| Backend and diagnostic API | `transcode_with`, `Engine::transcode_batch_with`, `EncoderBackend`, `RowEncoder`, `LibavifBackend`, `AvifDecoder`, `KernelLevel`/`KernelLevelReason`/`kernel_level_ceiling`, and batch ICC cache controls stay **Experimental**. `ferrisma::cli`, `cli::run`, and `cli::main` are marked `#[doc(hidden)]`. |
| Cargo features and codec controls | `avif-read`, `avif-write`, and `cli` are promoted to **Stable** on supported native targets (Rust 1.99). `jpeg-xl-write` stays **Experimental**. Native encoder structs (`AvifOptions`, `WebpOptions`, `JpegXlOptions`), `BitDepth`, and codec constants stay **Experimental** overrides in recipe configuration (`[encoder.*]`). |
| Error categories, resource limits, and reports | `ProcessingErrorKind`, `RefusalReason`, `Discarded`/`DiscardedSet`, and `ColorSignal` are promoted to **Stable** (`#[non_exhaustive]`). `DecoderWork`, `WorkCount`, `StageTimings`, `CancellationToken`/deadlines, `input_depth`/`output_depth`, backend strings, and exact output-cap check timing stay **Experimental** so streaming (#197, #198) and ROI decode (#60) remain additive. |
| CLI invocation and machine-readable output | Exit codes (`0`/`1`/`2`), `--help`/`-h`, `--version`/`-V`, `failure: kind=… reason=…`, and `report:` keys plus CLI-owned enum value names (`precision`, `color_signal`, `discarded`) are promoted to **Stable**. `--filter=area\|lanczos3` and `--fit=inside\|cover\|fill` replace `--area` without a legacy alias. `decoder_work:` stays **Experimental**. |
| CLI destination and geometry behavior | Atomic staged destination replacement (#255) is promoted to **Stable**. `CoverAnchor` (#256) stays **Experimental** and is subsumed by `Focus` in [ADR-0045](0045-recipe-api.md). |

Remaining pre-1.0 verification: exercise the full `Recipe` + `Engine::run`
contract and the recipe CLI (`--config`) from an external Rust consumer before
cutting 1.0.0.

## Amendment log

- 2026-11-12 — Proposed with the surface inventory, tiers, SemVer, Rust
  version, deprecation and upgrade policy, the applied `#[non_exhaustive]` and
  documentation changes, and fifteen recommendations.
- 2026-11-12 — Default switch interaction (ADR-0032, ADR-0037, pending owner
  confirmation): `JpegXlDecoder::default()` is now `LibjxlRs` whenever
  `jpeg-xl-own-read` is compiled in (including `cli`), and
  `AvifEncoder::default()` is `Libavif { depth: 10 }` whenever
  `avif-own-write` is compiled in (including `cli`). The inventory above still
  lists those variants and features as experimental and `JxlOxide`/`Rav1e` as
  stable, so the stable `cli` feature now runs experimental backends by
  default, and an unchanged AVIF `quality` value means a different encoder
  scale. Before 1.0 the maintainer needs to either promote the two workspace
  backends (with their nightly/native-target boundary) or state that the
  stable promise for `cli` covers the capability, not the backend, as it
  already does for `jpeg-xl-read` and `avif-write`. Under decision 2, a
  default change that changes output semantics is breaking after 1.0; this
  change happens before any functional release.
- 2026-11-13 — Owner decision D10, recorded in [ADR-0041](0041-v1-quality-gate-equivalence-with-the-ported-original.md) section 8: pre-releases are published from `main` as 0.x; the version **1.0 is reserved** for the state that meets ADR-0041's quality gate completely (all four ports, AArch64 and x86-64, scalar and the v1.0 SIMD levels). Releases use Release Please as in the organization's other packages (`sebastian-software/ferromark` ADR-0020, `sebastian-software/ferrugo`). Whether all crates share one version is open (ADR-0041 O3). This adds a release condition; it does not accept this ADR's proposed tiers or decide its fifteen recommendations, which remain pending maintainer review. Under decision 2, 0.x minor releases may break, as Cargo treats them. The alternative "stay on 0.x indefinitely" is replaced by "stay on 0.x until the gate is met".
- 2026-11-13 — Release automation (owner decision D10: 0.x pre-releases from
  `main`, 1.0 reserved for the state that meets the quality gate, Release
  Please as in the organization's other packages). The inert draft and its
  evidence are in [release automation](../release-automation.md): the
  organization conventions with sources, two configurations (one shared
  version, or engine group plus per-port versions; open question O3), a local
  rehearsal with release-please 17.6.0, and the blockers before a first 0.1.0.
  Relevant here: `bump-minor-pre-major` keeps breaking changes in 0.x minors,
  so 1.0.0 only comes from an explicit `Release-As: 1.0.0`; Release Please's
  default changelog sections do not match decision 6's *Output changes* and
  *Toolchain* sections without extra commit types or curated notes; and with a
  shared version problem 7 disappears. Nothing was activated or published.
- 2026-11-13 — ADR-0020 decision D6: `kernel_level_ceiling: None` now stops
  at AVX2 on x86-64 and NEON on AArch64; `KernelLevelReason` gains
  `DefaultCeiling` (the enum is `#[non_exhaustive]`), and
  `--kernel-level=avx512` is the opt-in. Both stay experimental.
- 2026-11-13 — Corrections, no decision change: the version statement in the
  context now names the three members at 0.0.0 (`ferrisma-avif-read`,
  `ferrisma-avif-write`, `ferrisma-libavif`; their manifests), and a
  duplicated "Related" line is removed. The default switch of 2026-11-12 is
  confirmed by owner decision D1 ([ADR-0041](0041-v1-quality-gate-equivalence-with-the-ported-original.md)
  section 7); the tier question it raised for `cli` stays open with this
  record's other recommendations.
- 2026-11-14 — Decoder backend in the report (issue #217; design in
  [ADR-0017](0017-minimal-public-facade-and-cli.md), amendment of the same
  date): `ProcessingReport::decoder_backend: &'static str` is an additive
  field of the non-exhaustive report (decision 2), and the `report:` line
  appends `decoder=`. Working decision 2026-11-14 (delegated, revisable by
  the owner): its string values share the experimental tier of the
  `encoder_backend` strings; the field name follows the report's stable
  field-name rule. Correction, no decision change: problem 13 said there is
  no `--version`; the flag exists since 2026-11-13 (`src/cli.rs`, #237), so
  the problem now covers `--help` and the tier of both flags.
- 2026-11-14 — Color signal and refusal reasons (issue #212; design in
  [ADR-0017](0017-minimal-public-facade-and-cli.md), amendment of the same
  date): `ColorSignal` with `ProcessingReport::color_signal`, and
  `RefusalReason` with `ProcessingError::refusal_reason()`, both additive and
  `#[non_exhaustive]` (decision 2: new variants are not breaking). The CLI
  `report:` line appends `color_signal=`. Working decision 2026-11-14
  (delegated, revisable by the owner): both enter the inventory as
  experimental, and a reason, once documented, keeps its meaning; making
  them stable is the owner's choice. Problem 6 is narrowed accordingly; which
  limit was exceeded and `source()` remain open.
- 2026-11-15 — Refusal reasons for every documented refusal class (issue
  #212; design in [ADR-0017](0017-minimal-public-facade-and-cli.md),
  amendment of the same date): seven additive `RefusalReason` variants
  (`HdrTransfer`, `UnsupportedColorEncoding`, `RenderedIccMissing`,
  `ContradictoryColorSignals`, `UnsupportedLayout`, `AlphaAssociation`,
  `GeometricTransform`), allowed by decision 2. No `ProcessingErrorKind` and
  no message text changed. Inventory row and problem 6 updated. Working
  decision 2026-11-15 (delegated, revisable by the owner): the enum stays
  experimental; the names and class boundaries are the owner's to confirm.
  Not decided here, and described as today's behavior: whether grayscale or
  premultiplied JPEG XL should be accepted, the strict color policy (#222),
  and the kind of an unknown essential AVIF property (`MalformedInput`,
  #67), which keeps no reason.
- 2026-11-15 — Correction of the entry above (issue #67, approved by the
  owner through the v1.0 coordinator's brief): an unknown essential AVIF
  property is `UnsupportedInput` with the additive
  `RefusalReason::UnsupportedEssentialProperty` (twelve variants), no
  longer `MalformedInput`; a malformed property box stays `MalformedInput`.
  A changed kind for one input class, allowed in 0.x and recorded in
  [ADR-0017](0017-minimal-public-facade-and-cli.md). Working decision
  2026-11-15 (delegated, revisable by the owner): the variant name.
- 2026-11-15 — `ProcessingReport::discarded` (`Discarded`, `DiscardedSet`)
  and the CLI key `discarded=` enter the inventory as experimental
  (additive, decision 2); the rule is [ADR-0042](0042-no-silent-loss-refuse-or-report.md)
  D2, the design the [ADR-0017](0017-minimal-public-facade-and-cli.md)
  amendment of the same date.
- 2026-11-15 — Removed items (owner decision, ADR-0032; pre-1.0 breaking
  change of the inventory): `JpegXlDecoder` with `JxlOxide` and
  `LibjxlRs`, `TransformOptions::jxl_decoder`, the CLI flag
  `--jxl-decoder=`, the `decoder_backend` value `"jxl-oxide"`, and the
  feature `jpeg-xl-own-read`. `jpeg-xl-read` keeps its tier ("JPEG XL
  input") and now compiles the workspace reader, which was
  `jpeg-xl-own-read` (working decision 2026-11-15, delegated, revisable by
  the owner). A build that enabled `jpeg-xl-read` keeps JPEG XL input; one
  that enabled `jpeg-xl-own-read` must rename it; code that set
  `jxl_decoder` must drop the field.
- 2026-11-15 — Removed items (owner decision, ADR-0037; pre-1.0 breaking
  change of the inventory): `AvifEncoder` with `Rav1e` (stable) and
  `Libavif { depth }`, `TransformOptions::avif_encoder`, the CLI flag
  `--avif-encoder=`, the `encoder_backend` value `"rav1e"`, the feature
  `avif-own-write`, and the stable feature `avif-write` as the rav1e
  capability. Added, experimental: `TransformOptions::avif_depth`. The name
  `avif-write` now compiles the workspace AOM writer, which needs the pinned
  nightly, so it moves to the experimental tier until it builds on stable
  (working decisions 2026-11-15, delegated, revisable by the owner). A
  stable-toolchain consumer of the old `avif-write` loses AVIF output.
- 2026-11-15 — Owner decision on repeated and contradictory command-line
  flags (ADR-0042): every flag may be given once, and a pair of mutually
  exclusive flags (`--assume-srgb`/`--use-rendered-icc`,
  `--jxl-lossless`/`--jxl-distance=`, `--webp-lossless` or `--webp-level=`
  with lossy-only settings) is refused with both names, exit status 1,
  before any input is read. A script that relied on "the last one wins"
  breaks; the old result was a silent choice between two instructions.
  Added to the command-line inventory as stable.
- 2026-11-15 — Owner decision on options without effect (ADR-0042):
  behavior of stable items changes, no signature. `transcode_resized` and
  `transcode_resized_with` refuse an `output_width`/`output_height` other
  than the default (problem 3), and `Engine::transcode_batch` refuses the
  thread counts that `transcode` refuses before it replaces valid ones
  with 1, as `InvalidOptions`. A caller that relied on the ignored values
  gets an error instead of a silent choice.
- 2026-11-15 — Native encoder options (owner decision, ADR-0043 D4,
  ADR-0037): `AvifOptions` and `TransformOptions::avif` replace
  `avif_depth`, `quality`, `speed` and `chroma_subsampling` (problem 2
  done); `WebpOptions::Lossy { speed }` becomes `{ method }` on libwebp's
  scale; `EncodeRequest` carries `avif` instead of `quality`, `speed` and
  `chroma`; `LibavifBackend` loses its depth (problem 11 done). CLI:
  `--quality=`, `--speed=` and `--chroma=` removed; `--avif-quality=`,
  `--avif-alpha-quality=`, `--avif-speed=`, `--avif-chroma=`,
  `--webp-quality=` and `--webp-method=` added. The AVIF defaults follow
  `avifenc` (8 bits, quality 60), and the WebP lossy default is libwebp's
  method 4, so default output bytes change. Breaking changes before 1.0,
  intended. _Working decision 2026-11-15 (delegated, revisable by the
  owner):_ `AvifOptions` is a plain struct with public fields and no
  `#[non_exhaustive]`, as `TransformOptions` is until problem 1 is decided;
  the CLI names; the WebP lossy default method 4.
- 2026-11-15 — **Minimum supported Rust versions** (owner decision
  2026-11-15; amends decision 4 and the toolchain column above).
  1. **The product's minimum Rust version is 1.99**, and it is the headline
     everywhere a reader looks first (README, getting started, the supported
     matrix). It applies to every feature: `ferrisma`, `ferrisma-kernels`,
     the bridges `ferrisma-jxl-decoder`, `ferrisma-jxl-encoder`,
     `ferrisma-avif-read`, `ferrisma-avif-write`, and `ferrisma-xtask`
     declare `rust-version = "1.99"` (1.98 for the engine, the kernels and
     the tool, 1.95 for the JPEG XL bridges before); `libavif-rs`,
     `libavif-aom` and `libavif-dav1d` keep 1.99. Reason: AVIF is the
     preferred output format, and the AVIF port defines C-variadic
     functions, stable since Rust 1.99 (libavif-rs ADR 0060), so a number
     that excludes AVIF would mislead. The JPEG XL bridges and the kernels
     carry the product's number because they are used only through the
     engine (both bridge READMEs say so); on their own they would need 1.88
     (bridges) and 1.93 (kernels on x86-64: AVX-512 target features and
     `stdarch_x86_avx512`, `E0658` on 1.88, stabilized in 1.89). The engine
     without AVIF would need 1.89 on its own: `moxcms` 0.9.1 declares
     `rust-version = "1.89"`; the earlier 1.88 measurement passed
     `--ignore-rust-version`, which hides that.
  2. **The codec ports published as standalone crates declare their true
     floor**, because someone may use one without the engine:
     `libjxl-rs` 1.88, `libsharpyuv-core` 1.88, `libjpeg-turbo-rs` 1.93,
     `libwebp-rs` 1.95 (all four 1.95 before). `libavif-sharpyuv` keeps
     1.95 with the AVIF port. What forces each: edition 2024 sets 1.85 as
     the lower bound for all; JPEG's x86 SIMD calls `_mm_sfence` outside an
     `unsafe` block, rejected with `E0133` by 1.88 and accepted by 1.93;
     WebP's x86 CPU query also calls `__cpuid_count` outside an `unsafe`
     block, rejected with `E0133` by 1.93 and accepted by 1.95; nothing in
     `libjxl-rs` or `libsharpyuv-core` needs more than the lowest installed
     toolchain, 1.88. Measured on 2026-11-15 on macOS ARM64 with the
     installed toolchains 1.88, 1.93 and 1.95 (1.85 to 1.87, 1.89 to 1.92
     and 1.94 were not installed or tested, so each declared floor is a
     version that passed fully): `cargo +<v> check --locked -p <package>
     --all-targets --all-features` passes at the declared version for
     `aarch64-apple-darwin`, `x86_64-apple-darwin`,
     `x86_64-unknown-linux-gnu` and `aarch64-unknown-linux-gnu`;
     `cargo +<v> test --locked -p <package> --profile checked` without
     the C/C++ oracle passes natively and for x86-64 macOS under Rosetta 2
     for JPEG (with and without default features), WebP (both) and
     `libjxl-rs` x86-64; `libjxl-rs` on AArch64 passes 444 tests and fails
     one (`patches::selected_original_alpha_max_retains_comparison_result`,
     a signaling-NaN alpha) identically on 1.88, 1.93, 1.95 and stable
     1.98.1, while the pinned nightly passes it: a stable-versus-nightly
     code generation difference, not a floor (finding; details in the
     supported matrix). The x86-64 Linux and ARM64 Linux results are checks
     only, not runs.
  3. **Rule for the future:** a minimum is raised only deliberately, in its
     own change with a changelog entry (decision 6's *Toolchain* section;
     until Release Please is active, the body of that change's commit),
     never in a patch release, and the new minimum is then at least three
     months old. 1.99 is younger than that today; the owner set it with this
     decision, and the rule governs later raises. A CI job builds and tests
     each package group at exactly its declared version, so the declaration
     cannot go stale: `minimum-rust` (`ci.yml`, GNU Linux x86-64) checks and
     tests `ferrisma` and `ferrisma-kernels` with `cli` and checks the
     non-AVIF set, the four bridges and `ferrisma-xtask` at `1.99.0`; each
     port's static stage (`check.py --msrv`, run by the codec PR job and the
     port workflows) checks at the version its `Cargo.toml` names, and the
     codec PR job installs that version; the `workspace` job checks and lints
     `libsharpyuv-core` at its declared version. The 1.98 steps are gone.
  - **Rejected:** lowering AVIF below 1.99 by rewriting the C-variadic
    definitions (libavif-rs ADR 0060, "Rejected: typed error and control
    entry points"): several days of work with risk at the C ABI, for a gain
    that shrinks every month.
  - Not decided here: whether the static stage's stable Clippy is pinned or
    floats (#235). The pinned nightly in `rust-toolchain.toml` stays the
    development default for formatting, sanitizers and fuzzing; no user
    needs it.
- 2026-11-15 — Owner decisions of 2026-11-15 that touch this record:
  (1) **Clippy (#235): pin.** The static stages' Clippy runs at one
  explicitly named stable version, raised deliberately in its own change;
  recorded in [ADR-0027](0027-tiered-validation-and-rust-test-orchestration.md),
  amendment of 2026-11-15 (on branch `v1/clippy-pin` when this entry was
  written). This answers the "Not decided here" sentence of the MSRV entry
  above; the minimum versions are unchanged. (2) **One shared version for
  all packages** (O3, ADR-0041); problem 7 is annotated. (3) **The JPEG XL
  default** lossy d1.0 with patches off is decided (ADR-0039); the
  inventory row no longer says "pending owner confirmation". (4) **Streaming
  compatibility:** new problem 16, a check the API review must make before
  1.0. This record stays Proposed; its tiers and the other recommendations
  are not decided by these entries.
- 2026-11-15 — Output depth follows the input (owner decision, ADR-0021
  amendment): `AvifOptions::depth` becomes `Option<u8>` and both
  `JpegXlOptions` variants gain `depth: Option<u8>` (breaking before 1.0,
  intended); `ProcessingReport::input_depth` and `output_depth` and the CLI
  keys `input_depth=` and `depth=` are additive (inserted before
  `discarded=`, which stays the last key, ADR-0042); the experimental
  backend API gains `EncodeRequest::depth`, `EncoderBackend::row_depths`
  and `RowEncoder::write_row_u16` with defaults, so existing backends need
  no change.
- 2026-11-16 — **API hardening from the API review of 2026-11-16**
  (working decisions, delegated, revisable by the owner; the record stays
  Proposed). Changes that need no API-shape decision:
  1. **Panic policy.** The public entry points (`transcode`,
     `transcode_resized`, `inspect`, the `_with` variants, and each item of
     `Engine::transcode_batch` and `transcode_batch_with`) catch a panic
     with `std::panic::catch_unwind` and return
     `ProcessingErrorKind::Internal` with a message that says a panic was
     caught (and the panic's text, when it is a `&str` or `String`). Before,
     a panic in a codec port or a backend unwound into the caller, and one
     panicking batch item re-panicked `std::thread::scope` after the join,
     so every result of the batch was lost; now only that item fails.
     Promised: no unwinding out of those functions, kind `Internal`, and a
     later call is unaffected (the memory budget is per call and released
     while unwinding; the argument is at `contain_panic` in
     `src/pipeline.rs`). Not promised: a panic stays a defect, not an input
     class; with `panic = "abort"` the process aborts (the AVIF features do
     not compile with it); a panic that has to cross a C-ABI frame inside a
     codec port aborts; the state of a caller's `EncoderBackend` after its
     own panic is the backend's. Evidence: `tests/panic_containment.rs`
     provokes a panic through the public backend API in
     `required_frame_bytes`, `begin`, `write_row` and `finish`, with one and
     four transform threads and in a batch.
  2. **CLI error output and exit status** (review sections 2.8 and 2.10).
     The binary prints an error with `Display`, not the derived `Debug`
     (`main` returned `Box<dyn Error>`, so Rust printed
     `Error: ProcessingError { kind: …, reason: …, message: "…" }` or
     `Error: "…"`): one line `error: <message>` on standard error, and for an
     error the engine returned a second line
     `failure: kind=<kind> reason=<reason or none>` shaped like the
     `report:` line, with lower-case hyphenated names written by the CLI
     (`kind_name`, `reason_name` in `src/cli.rs`). Exit status 0 success;
     `--help`/`-h` print the usage on standard output and exit 0 (before:
     unknown option, exit 1; too few arguments printed the usage to
     standard error and exit 2, which stays, now after an `error:` line);
     `--version` unchanged; 2 for every usage error (missing positionals,
     unknown, repeated or contradictory flag, unsupported extension, a value
     that does not parse, and a value the engine refuses as
     `InvalidOptions`, so a range check moved into the engine stays a usage
     error); 1 for every processing error (unreadable input, unwritable
     output, refused, malformed, input limit, resource exhausted, feature
     disabled, encoder failure, internal). The usage text now lists
     `--help` and `--kernel-level=`. Added, experimental like `cli::run`:
     `cli::main(args, backend) -> ExitCode`, which the binary and
     `ferrisma-libavif` call, so an adapter's command behaves the same.
     Command-line inventory rows updated; problem 13 is answered for
     `--help`, the tiers of `--help`, `--version` and the error lines are
     not decided. Evidence: `tests/cli_exit_status.rs` through the built
     binary, `cli::tests::exit_status_separates_usage_from_processing_errors`
     (including `Internal` from a caught panic).
  3. **Report value names** (review section 2.8). Every value of the
     `report:` and `decoder_work:` lines that comes from an enum is written
     by a name function of `src/cli.rs`, lower-case and hyphenated, instead
     of `Debug` (`precision`, `color_signal`, `discarded`) or the kernels
     crate's `Display` (`kernel_level`), so renaming a Rust variant or a
     kernels release cannot change the command's output. Changed values:
     `precision=F32` → `f32`, `F64Reference` → `f64-reference`;
     `color_signal=Cicp` → `cicp`, `AssumedSrgb` → `assumed-srgb`,
     `RenderedIcc` → `rendered-icc`, `RenderedIccWithAgreeingCicp` →
     `rendered-icc-with-agreeing-cicp`; `discarded=` classes `GainMap` →
     `gain-map`, `Exif` → `exif`, `Xmp` → `xmp`, `OtherMetadata` →
     `other-metadata`, `IccProfile` → `icc-profile`,
     `UnknownContainerData` → `unknown-container-data`,
     `JpegReconstructionData` → `jpeg-reconstruction-data`, `Preview` →
     `preview`, `HiddenColor` → `hidden-color`, `Unpremultiplied` →
     `unpremultiplied`, `PrecisionReduced` → `precision-reduced` (`none`
     unchanged). Unchanged: the keys and their order, `kernel_level=`
     (`scalar`, `neon`, `sve2`, `avx2`, `avx512`, now owned by the CLI), the
     `decoder_work:` counts (`7`, `>=7`), and the `encoder=`/`decoder=`
     backend strings, which stay the report's strings
     (`libavif-rs/aom`, `libwebp-rs`, `libjxl-rs`, `libjpeg-turbo-rs`, or an
     external backend's `name()`): whether they name the original codec or
     the package is the owner's decision before the rename (review 2.7).
     Evidence: `cli::tests::report_value_names_are_owned_by_the_cli`,
     `cli::tests::report_line_names_the_decoder_and_encoder_backends`,
     `discarded_report::the_cli_report_line_names_the_discarded_classes`.
  4. **Exact pins on the internal crates** (review section 2.2, problem 7).
     `ferrisma` requires `ferrisma-kernels`, `ferrisma-avif-read`,
     `ferrisma-avif-write`, `ferrisma-jxl-decoder` and
     `ferrisma-jxl-encoder` with `=` instead of a caret requirement, and the
     four bridges' READMEs and crate docs say that they are internal to
     `ferrisma`, follow no SemVer of their own and are not for direct use.
     Reason: with caret requirements a published `ferrisma` would resolve to
     a later bridge release whose API changed, although every package shares
     one version. The ports keep caret requirements (they are published as
     standalone crates with their own SemVer). Release Please drops `=`, so
     the inert publish draft runs `publishing/release-please/preserve-exact-pins.mjs`
     on the release branch (ferromark's precedent), and the rehearsal
     applies the same step and fails on a pin without `=`; rehearsed with
     release-please 17.6.0: A and B clean, the negative control 20 findings
     each ([release automation](../release-automation.md)). Not decided:
     whether `ferrisma-kernels` should say the same of itself while its
     enums are re-exported.
  5. **Stale statements** (review section 5). Corrected without a behavior
     change: the crate documentation (`src/lib.rs` said there is
     "intentionally no stable public processing API"; it now names the
     `pipeline` facade and points to the proposed tiers), the `transcode`
     rustdoc ("to SDR AVIF"; it writes AVIF, WebP or JPEG XL), the
     `pipeline` module documentation ("lossless JPEG XL"), the
     `JpegXlOptions::default` rustdoc ("pending owner confirmation"; decided
     2026-11-15), `Discarded::PrecisionReduced` ("8-bit rows"; since
     2026-11-15 it means an output depth below the input's), the
     compatibility guide's paragraph that AVIF output needs the nightly, and
     the two AVIF bridge READMEs ("needs the nightly"). In this record: the
     context's `avif-own-write` and nightly statement (annotated), decision
     7's removed `AvifEncoder` and `JpegXlDecoder` (annotated), the
     `AvifOptions` depth default (`None`, follows the input), the
     `JpegXlOptions` depth, the AVIF feature rows ("experimental until they
     build on stable", a condition met on 2026-11-15; tier not decided),
     `--avif-depth=12`, and new rows, each "tier not decided": `DecoderWork`
     with `ProcessingReport::decoder_work`, `WorkCount`, `input_depth` and
     `output_depth`, the constants and methods of `WebpOptions` and
     `JpegXlOptions`, `--jxl-depth=`, `--version`, `--help`, the error lines
     and the `decoder_work:` line. The four streaming-blocking guarantees
     are reworded (problem 16).
- 2026-11-16 — **`libjxl-rs` raises its minimum Rust version from 1.88 to
  1.94** (owner decision of 2026-11-16: all remaining assembly is replaced,
  and `libjxl-rs` may raise its minimum for it; [ADR-0044](0044-no-assembly-acceleration-through-rust-intrinsics.md)).
  The port's three AArch64 half-precision conversions use the NEON
  intrinsics the original uses, `vcvt_f16_f32` and `vcvt_f32_f16` with the
  `float16x4_t` type, instead of inline `fcvtn`/`fcvtl`; they are stable
  since Rust 1.94.0 and rejected with `E0658` (`stdarch_neon_f16`) by 1.93.
  This is a deliberate raise in its own change, as rule 3 of the MSRV entry
  above requires: Rust 1.94.0 was released on 2026-03-05, more than three
  months before this change, and its changelog note is the body of the
  commit `build(jxl): raise libjxl-rs rust-version to 1.94` (Release Please
  is not active yet). No package that depends on `libjxl-rs` declares less:
  the engine and the two JPEG XL bridges declare 1.99; `libsharpyuv-core`
  does not depend on it and keeps 1.88. The codec PR job installs and checks
  the version from `Cargo.toml`, so CI needs no edit.
- 2026-11-16 — **API shape before the freeze** (owner decision of
  2026-11-16: the redesign of the API review's priorities 2 and 7 to 13 is
  accepted; the record stays Proposed for its tiers). Each item names the
  problem it closes.
  1. **One construction style for every option type** (problems 1, 2, 3).
     `TransformOptions`, `ResizeOptions`, `Crop`, `InspectionLimits`,
     `BatchItem`, `AvifOptions` and the per-profile settings of WebP and
     JPEG XL have private fields and are `#[non_exhaustive]`; a value comes
     from a constructor (`TransformOptions::new(geometry)`, `Crop::new`,
     `BatchItem::new`, `WebpLossless::new(level)`) or `Default`, and each
     setting has a `with_*` method that returns the changed value and a
     getter of the same name. _Why this style and not public fields that
     stay assignable after construction_ (the other form the review
     compared, `image`'s `Limits`; `zune-image`'s `DecoderOptions` is the
     precedent for methods on private fields): with methods, a setting's
     storage can change without a breaking change (a field's type and name
     are API, a method's signature only), a group of settings can later move
     into its own type behind forwarding methods, and a value is built in
     one expression wherever one is needed (batch items, nested settings,
     tests), where public fields need a `let mut` and a statement per field.
     The cost is two methods per setting, generated by one macro in
     `src/pipeline.rs`. A struct literal, including the functional-update
     form, does not compile outside the crate, and no documentation shows
     one. Report types keep public fields (read access that survives added
     fields, item 2).
     - `output_format` and the three per-format fields are one
       `OutputSettings` (`Avif(AvifOptions)`, `WebP(WebpOptions)`,
       `JpegXl(JpegXlOptions)`, `#[non_exhaustive]`) in `TransformOptions`
       and in `EncodeRequest`; the selected settings decide the output
       format. "The other formats' settings must equal their defaults", and
       with it the refusal "encoder options do not match the selected output
       format", are gone with the state that could express them: nothing
       accepted is ignored (ADR-0042).
     - `WebpOptions::{Lossy, Lossless}` and `JpegXlOptions::{Lossy,
       Lossless}` carry `WebpLossy`, `WebpLossless`, `JpegXlLossy` and
       `JpegXlLossless`, so a profile can gain a setting; callers still
       match lossy against lossless.
     - The geometry is `OutputGeometry::{Exact { width, height },
       Resize(ResizeOptions)}`, `#[non_exhaustive]`, the constructor's
       argument; the `1` sentinel of `output_width`/`output_height`, the
       refusal of an exact size beside `ResizeOptions`, and the entry points
       `transcode_resized` and `transcode_resized_with` are gone (problem 3;
       `transcode` and `transcode_with` take either geometry, which also
       halves the `_with` twins of problem 4).
     - The depth settings are `BitDepth::{FollowInput, Exact(u8)}`,
       `#[non_exhaustive]`, so float output or "follow the input, at most N"
       can be added as variants.
     - `LibavifBackend` is a `#[non_exhaustive]` unit struct built with
       `LibavifBackend::new()` or `Default`.
     - Option types are `Clone`, not `Copy` (item 2).
  2. **No `Copy` on types that may gain fields** (problem 10, review 2.1,
     priority 7). `ProcessingReport`, `DecoderWork`, `StageTimings`,
     `EncodeRequest`, `TransformOptions`, `BatchItem` and `Engine` are
     `Clone` but not `Copy` (the option types since item 1), so that a later
     field that is not `Copy` (a list of regions or tiles, an owned name, a
     caller-supplied profile, a worker pool) is additive. Every report
     struct (`Output`, `ProcessingReport`, `StageTimings`, `DecoderWork`,
     `ImageMetadata`, `EncodedImage`) is `#[non_exhaustive]` with public
     fields: read access that survives added fields, no construction or
     exhaustive destructuring outside the crate. Small value types keep
     `Copy` (`Crop`, `BitDepth`, the enums without data, `DiscardedSet`,
     `WorkCount`).
  3. **`OutputLimitExceeded`** (problem 5, review 2.8; a behavior change of
     the error kind). An encoded output above `max_output_bytes` is the new
     `ProcessingErrorKind::OutputLimitExceeded`, no longer
     `ResourceExhausted`, with one message for every path ("encoded output
     exceeds max_output_bytes: it needs at least N bytes, and the limit is
     M"; the WebP and lossy JPEG XL writers said "managed buffer needs …",
     the memory budget's message). The CLI names it
     `failure: kind=output-limit-exceeded` and exits 1, as for every
     processing error. When the limit is checked (while writing or after
     the encoder returns) stays a description of today's behavior, so a
     streaming writer can stop earlier with the same kind (problem 16).
  4. **Own kernel-level enums** (problem 7, review 2.2). `KernelLevel`
     (`Scalar`, `Neon`, `Avx2`, `Avx512`, ordered, `#[non_exhaustive]`) and
     `KernelLevelReason` (`Detected`, `Fallback`, `Ceiling`,
     `DefaultCeiling`) are defined in `ferrisma` with a private mapping to
     `ferrisma_kernels::{IsaLevel, LevelReason}`; the re-exports, and with
     them `IsaLevel::name`, `is_implemented` and `Display` as part of
     `ferrisma`'s API, are gone. No type of another crate remains in the
     public API (checked with `cargo public-api`; see the report of this
     change). `Sve2`, which the kernels detect but have no kernels for, is
     not a value: as a ceiling it selected NEON, the same as a NEON ceiling,
     and no run reported it (ADR-0042: an accepted value without effect is
     not offered); an SVE2 machine reports `Neon` with `Fallback`, as before.
     A level or reason the kernels might return that the mapping does not
     name is `Internal`, never a guess. The CLI's `kernel_level=` and
     `--kernel-level=` names are unchanged except that `sve2`, never
     printed, is gone. `ferrisma-kernels` is now an internal dependency like
     the bridges (pinned with `=`), and decision 5's sentence about it as a
     public dependency no longer applies.
  5. **Threads** (problem 9, review 2.6; a behavior change of
     `Engine::new`). `Threads::{Automatic, Count(NonZeroUsize)}`,
     `#[non_exhaustive]`, with `Threads::ONE` and `Threads::MAX` (256),
     replaces the `usize` with 0 for "automatic" in
     `TransformOptions::transform_threads`, `encoder_threads` and
     `Engine::new`. One private validation, `Threads::resolve`, serves every
     path: a count above 256 is `InvalidOptions` ("a thread count must be at
     most 256"; "transform and encoder threads must be between 0 and 256"
     before), in `transcode`, in each batch item and in `Engine::new`, which
     returns a `Result` and no longer clamps such a count to 256 silently
     (ADR-0042). `Automatic` resolves to the available cores, at most 256,
     as 0 did. The CLI keeps 0 as its spelling of automatic.
  6. **CICP** (problem 8). `ImageMetadata::rendered_cicp` is
     `Option<Cicp>`, a `#[non_exhaustive]` struct with `color_primaries`,
     `transfer_characteristics`, `matrix_coefficients` and
     `full_range: bool`, instead of `[u8; 4]`; the engine keeps its
     internal order and converts at the boundary.
  7. **Encoder backend trait** (review 2.4, priority 13). `RowEncoder` is
     `Send`, the rule "every new row axis (depth, channels, color, tiles) is
     an opt-in with a conservative default" is written into the trait's
     rustdoc and ADR-0024, and `EncodeRequest::new(output, width, height)`
     lets a backend author unit-test `begin()`; ADR-0024, amendment of
     2026-11-16, gives the reasons and what `Send` costs.
  8. **Codec names in the report** (owner decision of 2026-11-16; review
     2.7). `decoder_backend`, `encoder_backend` and the CLI's `decoder=` and
     `encoder=` values name the ported original: `libjpeg-turbo`,
     `libwebp`, `libjxl`, `libavif/aom` (were `libjpeg-turbo-rs`,
     `libwebp-rs`, `libjxl-rs`, `libavif-rs/aom`); an external backend
     keeps its own `name()`. They no longer change when a package is
     renamed. Recorded in ADR-0017, amendment of the same date.
  9. **Default budget 2 GiB** (owner decision of 2026-11-16; ADR-0004
     amendment of that date). `max_managed_bytes` and `--budget-mb` default
     to 2 GiB (1 GiB since 2026-11-15). Under decision 2 a default change of
     a limit does not change output semantics, so it is not breaking; it is
     listed in the changelog's *Changed* section.
  10. **Documentation and inventory.** The inventory above lists the
      reshaped surface; problems 1, 2, 3, 5, 7, 8, 9 and 10 carry their
      resolution, problem 16 states what remains for streaming (additive
      entry points only), and decision 5 no longer calls the kernels a
      public dependency. The construction style is shown in the rustdoc of
      every changed item, the crate documentation, the
      [compatibility guide](../compatibility.md#constructing-options),
      `examples/` and the consumer self-check. Also changed with these items:
      `transcode`, `transcode_with` and `inspect` borrow their options
      (`&TransformOptions`, `&InspectionLimits`), since the options are no
      longer `Copy` and a caller should not clone them for every call.
      Not decided here, and left as they were: the tiers of the AVIF
      features, `cli` and `--version`; `inspect` for JPEG XL and AVIF; new
      CLI flags (problem 15); memory models for AVIF and WebP output; the
      bridges' own APIs.
- 2026-11-22 — Owner decision: the dav1d port is the default AVIF decoder
  for 1.0 (ADR-0031, amendment of 2026-11-22). Additive API:
  `pipeline::AvifDecoder` (`#[non_exhaustive]`, default `Dav1d`) and
  `TransformOptions::avif_decoder`/`with_avif_decoder`; CLI flag
  `--avif-decoder=dav1d|libaom` (problem 15, new CLI flags, still not
  decided as a tier). Changed observation: `ProcessingReport::decoder_backend`
  and the CLI's `decoder=` for AVIF input are `libavif/dav1d` by default
  (were `libavif/aom` for every AVIF read); `libavif/aom` names the libaom
  reference when selected. Tiers unchanged.
- 2026-11-26 — Finalized as a living record, owner decision: status Accepted; stale passages corrected in place, dropped decisions marked, open questions limited to open issues.
- 2026-11-30 — CLI output-file atomicity (#255, problem 16). A direct write
  could truncate an existing image before a short write failed. The CLI
  now stages the encoded bytes in a private directory on the destination
  filesystem, synchronizes the staged file, and publishes it with one
  rename. A failed write, sync, or rename preserves the destination and
  triggers cleanup of the staged file. Abrupt termination can leave a
  staging directory, and persistence after power loss depends on the
  filesystem's directory-entry recovery. The last successful rename wins
  when conversions target the same path. A symbolic link selects its
  resolved regular file, so staging happens beside that file and the link
  remains intact. Dangling links and nonregular targets are refused.
  Replacement requires effective write access to the existing file and
  write access to its directory. It creates a new file identity, and on
  Unix carries forward the previous mode's ordinary permission bits.
  The new file receives its ownership, access control lists, and other
  metadata at creation. The partial-write and rename-failure tests in
  `cli::destination` and the overwrite, in-place conversion, link, and
  refusal tests in `cli_exit_status` cover these behaviors.
- 2026-11-30 — Reconciled the current public surface with the accepted compatibility
  policy and the planned recipe API. Recorded the implemented cancellation,
  destination replacement, and cover-anchor changes and the remaining owner
  decisions in #271.
- 2026-12-03 — `encoder_threads` with WebP output (#232; decision and
  evidence in [ADR-0030](0030-still-webp-output-and-format-neutral-encoder-result.md),
  amendment of that date). No item of the inventory changes; the accepted
  values of a stable option do. WebP output accepted only `Threads::ONE`
  and now accepts every valid count: a count above one turns on libwebp's
  thread level, the encoded bytes are the same, and
  `ProcessingReport::encoder_threads` states at most 2 for the built-in
  WebP encoder. A call that was `InvalidOptions` ("the WebP encoder is
  serial; set encoder_threads to 1") now succeeds; no call that succeeded
  changes. JPEG XL output still requires `Threads::ONE`. The `--help` text
  describes `--encoder-threads=` per output.
- 2026-12-04 — Owner decision: release 0.2.0 as a preview of the current
  Rust and CLI API. ADR-0045 remains the 1.0 API target. The migration and
  final stability tiers remain in #271.
- 2026-12-08 — **Owner decisions closing the six #271 review rows:**
  1. `ferrisma::recipe` + `Engine::run(Source, &Recipe)` (ADR-0045) becomes the
     primary 1.0 processing API; `inspect` stays Stable; `transcode`,
     `Engine::transcode_batch`, and `BatchItem` stay public during 0.x while
     migrating callers to `Recipe`.
  2. Backend extension points (`transcode_with`, `transcode_batch_with`,
     `EncoderBackend`, `RowEncoder`, `LibavifBackend`), `AvifDecoder`, kernel
     diagnostics, and batch ICC cache controls stay Experimental.
     `ferrisma::cli`, `cli::run`, and `cli::main` are marked `#[doc(hidden)]`.
  3. `avif-read`, `avif-write`, and `cli` are promoted to Stable on supported
     native targets (Rust 1.99); `jpeg-xl-write` stays Experimental; native
     encoder option structs (`AvifOptions`, `WebpOptions`, `JpegXlOptions`),
     `BitDepth`, and codec constants move to Experimental native overrides
     under ADR-0045.
  4. `ProcessingErrorKind`, `RefusalReason`, `Discarded`/`DiscardedSet`, and
     `ColorSignal` are promoted to Stable (`#[non_exhaustive]`); `DecoderWork`,
     `WorkCount`, `StageTimings`, `CancellationToken`/deadlines, `input_depth`/
     `output_depth`, backend strings, and exact output-cap check timing stay
     Experimental.
  5. CLI exit codes (`0`/`1`/`2`), `--help`/`-h`, `--version`/`-V`,
     `failure: kind=… reason=…`, `report:` keys and CLI-owned enum value names,
     `--filter=area|lanczos3`, `--fit=inside|cover|fill` (`--area` removed
     without alias), and atomic destination replacement (#255) are promoted to
     Stable; `decoder_work:` stays Experimental.
  6. `CoverAnchor` (#256) stays Experimental and is subsumed by `Focus` in
     ADR-0045.
  7. **No pre-1.0 backwards-compatibility shims:** Ferrisma is pre-1.0 with no
     external production dependents yet. Do not keep deprecated flags, aliases,
     or parallel legacy interfaces alive before 1.0; design and evolve directly
     to the clean target shape (`Recipe` + `Engine::run`).
- 2026-12-23 — **Batteries-included default Cargo features** (owner decision,
  [ADR-0018](0018-optional-codec-and-cms-dependencies.md)): `default` changes
  from `[]` to `["full"]` (`full = ["portable", "avif-read", "avif-write"]`,
  `portable` enables all non-AVIF formats + `icc`, `cli = ["full"]`). Pre-1.0
  default change; consumers that need the codec-free core, `panic = "abort"`,
  or targets outside AVIF's 6 supported native 64-bit platforms opt out via
  `default-features = false` (with `features = ["portable"]` or individual
  features).
