# Unsafe, native, and FFI boundary review

This review covers the dependency closure of the supported v1.0 feature
sets (`--all-features` / `cli`, which enables `jpeg-read`, `webp-read`,
`webp-write`, `jpeg-xl-read`, `jpeg-xl-write`, `avif-read`, `avif-write`,
and `icc`, plus each individual adapter feature) at commit `4b6b3b72` on
2026-12-11. The earlier 2026-11-12 review (commit `90b638dd`) predated the
removal of `rav1e` and `jxl-oxide` from the shipped graph, the removal of
the interim `jpeg-xl-own-read` feature (now `jpeg-xl-read`, ADR-0032), the
rename of `avif-own-write` to `avif-write` (ADR-0037), the SDR/HDR kernel
expansion (#281, #283, #511), the JPEG XL encoder and decoder hardening
(#232, #462, #488, #498), and the C ABI symbol-isolation splits (#85, #496,
#497).

It records which packages contain `unsafe`, assembly, foreign-function
interfaces, or exported C symbols, what isolates them from Ferrisma
callers, and what was and was not examined. It is evidence for #66, not a
soundness proof or a security audit.

## Method

1. The exact Cargo graphs come from `scripts/production-license-bundle.py`
   for `aarch64-apple-darwin` and `x86_64-unknown-linux-gnu` with
   `--features cli`; both targets resolve the same **27** packages (15
   workspace packages and 12 crates.io registry packages, down from 93/95
   on 2026-11-12 after `rav1e` and `jxl-oxide` left the shipped graph).
2. A lexical screen over each package's `src/` and `build.rs` counted
   `unsafe` blocks (`unsafe {`), `unsafe fn`s (including `unsafe extern`
   functions), `unsafe impl`s, `unsafe trait`s, `extern "C"` /
   `extern "C-unwind"` items and blocks, `no_mangle` / `export_name` /
   `link_name` attributes, inline/global/naked assembly macros,
   `std::arch` / `core::arch` uses, and non-Rust sources. Unless noted
   otherwise, lexical totals include `#[cfg(test)]` modules inside `src/`,
   and macro-generated code is not expanded.
3. Mechanical guards prevent drift in CI:
   - `cargo xtask assembly` enforces zero assembly (`asm!`, `global_asm!`,
     `naked_asm!`, `#[naked]`, assembly sources, and `cc::`/NASM build
     scripts) outside `codecs/*/upstream/` (ADR-0044; 0 sites).
   - `cargo xtask unsafe-kernels` scans `crates/ferrisma-kernels/src/**/*.rs`
     (ignoring comments and string/char literals, counting all non-comment
     Rust code including any unit tests; `ferrisma-kernels` keeps 0
     `unsafe` in tests), rejects any non-block `unsafe` or any `unsafe`
     outside `src/lanes.rs` and `src/dispatch.rs`, verifies that both
     `crates/ferrisma-kernels/README.md` and this document match the live
     total and per-file split, and verifies that the root `ferrisma` crate
     retains `#![forbid(unsafe_code)]` (`src/lib.rs`) and
     `unsafe_code = "forbid"` (`Cargo.toml`) with zero `unsafe` in `src/`.
   - `cargo xtask aom-unsafe` measures AST-level non-test `unsafe` regions
     in `ferrisma-libaom` against `codecs/libavif-rs/crates/aom/UNSAFE.md`
     and `unsafe-baseline.txt`, and refuses new identical copies of its
     functions and tables (libavif-rs ADR 0059).
4. The project-owned boundary crates and the unpublished C ABI crates were
   read for their isolation design: crate lint levels, where `unsafe` is
   permitted, whether every block has a documented safety argument, and
   which safe types callers receive.
5. Third-party registry packages were screened only. No third-party code
   was audited line by line.

Package presence in the Cargo graph does not prove that code is linked into
a binary, and an `unsafe` count says nothing about soundness.

## Engine and project-owned boundaries

| Package | Lint boundary | What is `unsafe` | Isolation |
| --- | --- | --- | --- |
| `ferrisma` | `#![forbid(unsafe_code)]` (`src/lib.rs`) and `unsafe_code = "forbid"` (`Cargo.toml`) | Nothing (0 blocks, 0 fns, 0 impls; enforced by `cargo xtask unsafe-kernels`) | Public API exposes only owned or borrowed safe types; codec types never appear in signatures (ADR-0017) |
| `ferrisma-kernels` | `unsafe_code = "deny"`, `unsafe_op_in_unsafe_fn = "deny"` (`Cargo.toml`); only `src/lanes.rs` and `src/dispatch.rs` allow `unsafe_code`; Clippy denies `undocumented_unsafe_blocks` and `multiple_unsafe_ops_per_block` | 407 blocks (344 in `src/lanes.rs`, 63 in `src/dispatch.rs`), 0 unsafe fns/impls/traits, 0 assembly, 9 `std::arch` uses (down from 19 after #552 moved CPU feature queries and unaligned loads/stores to `ferrisma-simd`, leaving zero raw pointer dereferences in `src/lanes.rs`): NEON/AVX2/AVX-512 intrinsics for resampling, SDR `LanesF64` sRGB transfers (#281), 4-pixel NEON `fma_lane` + fused vertical dispatch (#283), HDR PQ/HLG `LanesF64` `log2`/`exp2`/power kernels (#511), exact IEEE-754 `LanesF32` RGB-to-YUV conversion kernels (#626), their YUV-to-RGB counterparts (2026-12-23), and symmetric Gaussian blur + soft-thresholded unsharp-mask kernels (#665, ADR-0051) behind runtime feature detection (enforced by `cargo xtask unsafe-kernels`) | Safe `Kernels` API; scalar/SIMD differential tests (`tests/differential.rs`, `tests/rgb_to_yuv.rs`, `tests/yuv_to_rgb.rs`); ADR-0020 |
| `ferrisma-avif-read` | `unsafe_op_in_unsafe_fn = "deny"` (`Cargo.toml`) and `#![deny(clippy::undocumented_unsafe_blocks)]` (`src/lib.rs`) | 61 blocks (39 production + 22 test), 4 private production `unsafe fn`s (`classify_reformat_error`, `inspect_hdr_and_unknown_properties`, `build_yuv_plane`, `ColorPlanes::new`) and 2 in tests: calls libavif C-style API and owned read seam (single retained `avifDecoderParse`, container/HDR/`clli`/alpha-orientation inspection, pixel-limit enforcement on alpha items and AV1 frame-size overrides #485, RGB conversion through `ferrisma-kernels` or the port, and opt-in native planar YUV decoding per ADR-0046) | Owning `Decoder<'a>` ties the input slice lifetime; caller-owned output buffers are size-checked; codec scratch stays opaque (ADR-0031) |
| `ferrisma-avif-write` | `#![deny(unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]` | 49 blocks (40 production + 9 test), 3 private `unsafe fn`s (`configure_rgb_image`, `plane_slice_u8_mut`, `plane_slice_u16_mut`), 2 `unsafe impl Send` (`Image`, `View`): image/encoder lifetime, streaming strip RGB→YUV into pre-allocated planes via disjoint even-aligned row-band views (#60) using bit-identical `ferrisma-kernels` SIMD RGB-to-YUV kernels (#626) with `avifImageRGBToYUV` fallback for special matrices, direct native planar YUV(A) encoding (ADR-0046), H.273 CICP/`clli` signaling, encode, output slice copy | Owning wrappers destroy each libavif object once; `Image` carries only plain `avifAlloc`-owned planes; band-view plane pointers are cleared before drop so only the parent frees the planes; output copied into a `Vec` before `avifRWDataFree` (ADR-0037) |
| `ferrisma-jxl-decoder` | `#![deny(clippy::undocumented_unsafe_blocks)]` | 39 blocks (25 production + 14 test), 4 `unsafe fn`s (`free_block` plus 3 `unsafe extern "C" fn`s: `capped_alloc`, `capped_free`, `region_callback`), 6 `extern "C"` items (3 production + 3 test): decoder API, lazy `ParallelRunner` create/register/destroy, lock-free `CappedMemoryManager` (#488), and atomic `RegionSink` callback (#100) | `Decoder<'a>` destroys `JxlDecoder` before dropping `ParallelRunner`, and drops both strictly before heap-pinned `MemoryManagerGuard` (#488, enforcing live/total allocation caps alongside per-frame/cumulative pixel and frame-count limits); bounded full-frame and region output with `catch_unwind` and disjoint concurrent writes verified under ThreadSanitizer (ADR-0032) |
| `ferrisma-jxl-encoder` | `#![deny(clippy::undocumented_unsafe_blocks)]` | 19 blocks (19 production, 0 test), 1 private `unsafe fn` (`FrameOptions::apply`): encoder and frame-settings lifecycle, lazy `ParallelRunner` (#232), 8–16-bit RGB/gray + straight alpha + SDR/HDR enum color encoding, frame addition, `Vec` spare-capacity output draining and `set_len` | `Raw` encoder field drops before `ParallelRunner` (#232), so the callback and context stay live for every synchronous call; no Rust reference to the encoder aliases frame-settings calls; `AddImageFrame` copies caller pixels before returning; output advances only by encoder-reported bytes within caller `limit` (ADR-0039) |
| `ferrisma-sharpyuv` (`crates/libsharpyuv-core`) | `#![forbid(unsafe_code)]` | Nothing (0 blocks, 0 fns, 0 impls) | Safe conversion core shared by WebP and AVIF (ADR-0033) |
| `ferrisma-simd` (`crates/ferrisma-simd`, added 2026-12-17, #552) | `unsafe_code = "deny"`, `unsafe_op_in_unsafe_fn = "deny"`, `clippy::undocumented_unsafe_blocks = "deny"`, `clippy::multiple_unsafe_ops_per_block = "deny"`; `src/pod.rs` and `src/cpu.rs` declare `#![forbid(unsafe_code)]`; only `src/x86.rs` and `src/neon.rs` allow `unsafe_code` | 45 lexical blocks (30 in `src/x86.rs` including 4 test blocks, 15 in `src/neon.rs` including 3 test blocks and 4 macro templates expanding per intrinsic), 0 `unsafe fn`s/impls/traits, 0 assembly: checked unaligned SSE/AVX/AVX-512 and NEON load/store wrappers behind compile-time array bounds or release `assert!` checks | Pure leaf crate (zero external deps, `rust-version = "1.93"`); no arithmetic, no shared dispatch predicates; ADR-0020 amendment (2026-12-17) |
| `ferrisma-libjpeg-turbo` (`codecs/libjpeg-turbo-rs`) | `#![deny(unsafe_code)]`; allowed with stated reasons only in `jsimd.rs` (plus `unsafe fn` signatures in `jpegint.rs`); `neon.rs` and `x86.rs` inherit crate-level `deny(unsafe_code)` and translated IDCT/upsampling SIMD files forbid it (updated 2026-12-17, #552) | 13 blocks (all in `jsimd.rs`; down from 34 on 2026-12-11 after #552 moved load/store helpers to `ferrisma-simd`), 9 `unsafe fn`s, 0 impls/traits, 0 `extern "C"` / `no_mangle`, 0 assembly: SIMD kernel dispatch | Safe `decode` API used by the engine; codec ADRs 0003, 0007, and 0008 |
| `ferrisma-libwebp` (`codecs/libwebp-rs`) | `#![deny(unsafe_code)]`; allowed only on SIMD items in `dsp/` and `sharpyuv/` | 258 blocks (down from 274 on 2026-12-11 after #552 moved `common_sse2`, `lossless_avx2`, and `neon` load/store helpers to `ferrisma-simd`), 0 `unsafe fn`, 0 `unsafe impl`, 0 `extern "C"`, 0 `no_mangle`/`export_name`, 0 assembly | Engine uses the safe `api::decode`/`api::encode` modules; the C ABI lives in separate unpublished `ferrisma-libwebp-abi` (#85); codec ADRs 0004, 0005, and 0008 |
| `ferrisma-libjxl` (`codecs/libjxl-rs`) | No crate-level unsafe lint; builds as `rlib` only (#496) | 1,463 blocks, 474 `unsafe fn`s, 37 `unsafe impl`s (18 `Zeroable` for Brotli encoder arenas + 19 `Send`/`Sync` across static descriptors, parallel runners, CMS, fast-lossless `SyncInputSource`, `MemoryManagerPtr`/`AlignedMemory`/`AlignedArray`, `WriteToOutputStage`, `ImmutableProfile`), 1 `unsafe trait` (`Zeroable`), 70 `extern "C"` items (0 `extern "C"` blocks), 0 `no_mangle`/`export_name` exports, 0 assembly, 47 `arch` uses | Reached through `ferrisma-jxl-decoder` (`jpeg-xl-read`) and through the safe lossless entry point and `ferrisma-jxl-encoder` (`jpeg-xl-write`); all 114 C ABI symbols live in unpublished `ferrisma-libjxl-abi` (#496); #498 (PR #538) replaced `debug_assert!`-only guards with release-enforced bounds checks in `enc_fast_lossless_simd.rs` (NEON/AVX2), `InputSource` (`enc_fast_lossless.rs`), `set_from_buffer` (`encode_internal.rs`), and `enc_frame_vardct.rs` |
| `ferrisma-libavif`, `ferrisma-libaom`, `ferrisma-dav1d`, `ferrisma-libavif-sharpyuv` (`codecs/libavif-rs` + subcrates) | Mechanically translated C (c2rust) plus hand-rebuilt SIMD intrinsics (`aom`, `dav1d`); no crate-level unsafe lint, except `ferrisma-libavif::safe` (`src/safe.rs`) denies `unsafe_op_in_unsafe_fn` and `clippy::undocumented_unsafe_blocks` | Lexical counts across `src/` + `build.rs`: `ferrisma-libavif` 345 `unsafe fn`s (with function pointer types), 362 blocks (174 in `safe.rs`), 5 `unsafe impl`s (all in `safe.rs`), 4 `extern "C"` blocks, no exported C symbol (recounted 2026-12-26 after its C interface and gain maps were removed); `ferrisma-libaom` 8,652 `unsafe fn` definitions, 40 blocks, 21 `extern "C"` blocks, 179 `arch` uses (recounted 2026-12-24 after the identical copies of the header functions were merged; AST ratchet via `cargo xtask aom-unsafe`: 8,743 non-test `unsafe` regions across 327 modules, 1.05% safe function-body lines); `ferrisma-dav1d` 2,126 `unsafe fn`s, 178 blocks, 1 `unsafe impl`, 29 `extern "C"` blocks, 27 `arch` uses (recounted 2026-12-24); `ferrisma-libavif-sharpyuv` 94 `unsafe fn`s, 20 blocks, 8 `extern "C"` blocks, 2 `arch` uses. Zero assembly (ADR-0044), builds on stable Rust 1.99+ (port ADR 0060), builds as `rlib` only, and prefixes the C symbols of libaom, dav1d, and sharpyuv (all 5,194 with libavif before 2026-12-26) with `ferrisma_*` via `export_name`/`link_name` by default (0 unguarded `no_mangle` exports; unprefixed `no_mangle` is opt-in behind non-default `c-abi`, #497) | Reached only through `ferrisma-avif-read` and `ferrisma-avif-write`; `ferrisma-libavif::safe` adds RAII allocation ownership and panic-safe `catch_unwind` `IoSource` callbacks, hardened in #486 (PR #534) to guard `Decoder::reset` and clear stale parsed state on IO changes; `ferrisma-dav1d` hardened in #573 (PR #574) to read `lf.level` byte-by-byte at stride 4 in all four SIMD loopfilter modules, avoiding 4:2:0 multi-threaded TSan data races; byte-verified against pinned C references (codec ADRs 0012, 0024); AOM maps C `longjmp` to typed Rust unwinding through `extern "C-unwind"` (codec ADR 0036) |
| `ferrisma-dav1d-kernels` (`codecs/libavif-rs/crates/dav1d-kernels`) | No crate-level unsafe lint; algorithm-level kernels on `fearless_simd` (libavif-rs ADR 0062) | 10 blocks, 24 `unsafe fn`s (14 `extern "C"` DSP table entry points), 0 `unsafe impl`s/traits, 0 `no_mangle`/`export_name`, 0 assembly | Reached only through `ferrisma-dav1d` (`avif-read`) for NEON/AVX2 CDEF and inverse transforms; tested against translated C reference kernels |

The engine crate itself contains no `unsafe`. Every unsafe operation the
engine reaches sits in a separate package whose safe API the engine calls.

## Unpublished workspace packages outside the `cli` closure

Three workspace packages are never published (`publish = false`) and never
appear in the `ferrisma` engine's Cargo dependency graph:

| Package | Lint boundary | What is `unsafe` | Role and isolation |
| --- | --- | --- | --- |
| `ferrisma-libjxl-abi` (`codecs/libjxl-rs/abi`) | `#![deny(unsafe_op_in_unsafe_fn)]`, `#![deny(clippy::undocumented_unsafe_blocks)]`; builds `rlib`, `staticlib`, `cdylib` | 116 blocks (112 non-test + 4 in `lib.rs` tests), 112 `unsafe fn`s (53 `decode.rs`, 53 `encode.rs`, 6 `threads.rs`), 0 `unsafe impl`s, 117 `extern "C"` items, **114** `#[unsafe(no_mangle)]` C ABI exports (52 `decode.h`, 49 `encode.h`, 4 `stats.h`, 9 parallel runner: 4 `thread_parallel_runner.h` + 5 `resizable_parallel_runner.h`) | C ABI oracle harnesses (`jxl_abi_rust`) only (#496); enables crate-private `ferrisma-libjxl/abi-internals` (`frame_settings_encoder`); never linked by engine consumers |
| `ferrisma-libwebp-abi` (`codecs/libwebp-rs/abi`) | `#![deny(unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks, clippy::multiple_unsafe_ops_per_block)]` | 374 blocks, 156 `unsafe fn`s, 1 `extern "C"` block (`malloc`/`free`), 124 `export_name` C ABI symbols | Upstream WebP C ABI test harnesses only (#85, WebP ADR 0004); never linked by engine consumers |
| `ferrisma-avif-adapter` (`crates/ferrisma-libavif`) | Inherits engine safe boundary | Nothing (0 blocks, 0 fns, 0 impls) | Compatibility CLI/adapter delegating to `ferrisma` with `avif-write` |

### Assessment of the `ferrisma-libjxl-abi` C ABI boundary (`JxlEncoder*`, `JxlEncoderStats*`, `JxlThreadParallelRunner*`, `JxlDecoder*`)

Since #462 (encoder, stats, and runner exports) and #496 (extraction into
unpublished `codecs/libjxl-rs/abi`), all 114 C ABI entry points were
reviewed for boundary invariants:

- **Null-pointer guards.** `ActiveEncoder::enter`, `with_settings`, and
  `ActiveDecoder::enter` assert non-null on `enc`, `frame_settings`, and
  `dec` everywhere upstream C++ dereferences unconditionally. Every
  struct/output/buffer pointer (`next_out`, `avail_out`, `info`,
  `frame_header`, `blend_info`, `bit_depth`, `pixel_format`, `box_type`,
  `color`, `color_encoding`, and non-zero-length `buffer`/`contents`/
  `icc_profile`/`name`) is checked before dereference or
  `slice::from_raw_parts`. Null is explicitly accepted and returns early
  where upstream C++ permits it (`JxlEncoderDestroy`,
  `JxlEncoderStatsDestroy`, `JxlEncoderCollectStats(_, null)`,
  `JxlEncoderStatsGet(null, _)`, `JxlEncoderStatsMerge`, null memory
  managers, optional frame names, null image buffers, and null runner
  destroys).
- **Reentrancy and aliasing guards.** Thread-local `ACTIVE_ENCODERS` and
  `ACTIVE_DECODERS` (`RefCell<Vec<usize>>`) guard every call (including
  `JxlEncoderDestroy` / `JxlDecoderDestroy`, where custom `free` callbacks
  run) so a callback reentering its own encoder or decoder on the calling
  thread aborts instead of creating aliased `&mut` references.
- **Panic safety.** Every exported symbol uses `extern "C"` (not
  `extern "C-unwind"`). Any Rust panic — including null-pointer or
  reentrancy assertions — deterministically aborts at the C boundary rather
  than unwinding into C. (Callbacks invoked from Rust are documented as
  non-unwinding per the C headers; no `catch_unwind` translates panics to
  status codes because upstream C++ has no exception handler there.)
- **Lifetime, ownership, and layout contracts.** Opaque handles
  (`*mut JxlDecoder`, `*mut JxlEncoder`, `*mut JxlEncoderStats`, runner
  `*mut c_void`) follow explicit single-owner `Create`/`Destroy` pairs;
  `JxlEncoderFrameSettings` borrows its owning `JxlEncoder` (validated
  through `with_settings` and `abi-internals`'s `frame_settings_encoder`)
  and is freed when the encoder is destroyed. Compile-time
  `assert_c_layout!` checks verify sizes, alignments, and field offsets for
  all `#[repr(C)]` boundary structs on both 64-bit (LP64/LLP64) and 32-bit
  (ILP32/wasm32) targets.
- **Symbol-collision elimination.** Isolating all 114 unmangled `Jxl*`
  exports inside `publish = false` `ferrisma-libjxl-abi` while keeping
  published `ferrisma-libjxl` as `rlib`-only with 0 `no_mangle` /
  `export_name` symbols guarantees that Ferrisma engine consumers and
  downstream crates.io binaries never suffer duplicate-symbol errors or
  silent interposition against system `libjxl` or `libjxl_threads`.

## Third-party registry code (screen only)

All 12 crates.io registry packages in the `cli` (`--all-features`) closure
at commit `4b6b3b72` (identical on `aarch64-apple-darwin` and
`x86_64-unknown-linux-gnu`):

| Package | Unsafe/native content in the lexical screen | Reached through |
| --- | --- | --- |
| `moxcms` 0.9.2 | 240 blocks, 28 `unsafe fn`s, 2 `unsafe impl`s, 2 `unsafe trait`s, 88 `arch` uses (NEON/SSE/AVX SIMD intrinsics); 0 assembly | `icc` |
| `pxfm` 0.1.30 | 123 blocks, 101 `unsafe fn`s, 100 `arch` uses (SIMD math); 0 assembly | `moxcms` (`icc`) |
| `fearless_simd` 1.3.0 | 52 blocks, 1 `unsafe fn`, 52 `unsafe impl`s, 1 `unsafe trait`, 72 `arch` uses (portable SIMD wrappers); 0 assembly | `ferrisma-dav1d-kernels` (`avif-read`) |
| `libc` 0.2.191 | 161 blocks, 624 `unsafe fn`s, 10 `unsafe impl`s, 198 `extern "C"` blocks, 835 `link_name`; 0 assembly | `ferrisma-libavif`, `ferrisma-libaom`, `ferrisma-dav1d`, `ferrisma-libavif-sharpyuv` (`avif-read`, `avif-write`) |
| `syn` 1.0.109, `proc-macro2` 1.0.107, `unicode-ident` 1.0.27 | Compile-time proc-macro crates: `syn` 21 blocks / 3 fns / 3 impls / 3 `extern "C"` blocks; `proc-macro2` 3 blocks / 3 fns; `unicode-ident` 2 blocks | `c2rust-bitfields-derive` (`avif-read`, `avif-write`) |
| `num-traits` 0.2.19 | 1 block, 0 fns/impls | `moxcms` (`icc`) |
| `autocfg` 1.5.1 (build-only), `c2rust-bitfields` 0.3.0, `c2rust-bitfields-derive` 0.2.1, `quote` 1.0.47 | 0 `unsafe` blocks, fns, impls, or native sources | `num-traits` (`icc`) and `ferrisma-libaom`/`ferrisma-dav1d` (`avif-read`, `avif-write`) |

Since 2026-12-24 `c2rust-bitfields`, `c2rust-bitfields-derive`, `syn`,
`quote`, `proc-macro2`, and `unicode-ident` are no longer in this closure:
the AVIF ports dropped `c2rust-bitfields` (libavif-rs ADR 0059). The
other six packages of the table remain.

No third-party crate in the shipped closure contains assembly or C/C++
sources. Historical third-party dependencies from the 2026-11-12 review
(`rav1e` 0.8.1 with 94 assembly sources, `av-scenechange` 0.14.1, and
`cc`/`nasm-rs` build scripts) are no longer in the workspace; `jxl-oxide`
0.12.6 remains solely a test-only `dev-dependency` outside the shipped
closure (ADR-0032).

## Findings

1. **Consumer profile requirements for published AVIF features.** The
   generated AVIF packages (`ferrisma-libavif`, `ferrisma-libaom`,
   `ferrisma-dav1d`, `ferrisma-libavif-sharpyuv`) rely on wrapping
   arithmetic and on unwinding: the workspace sets `overflow-checks = false`
   for those four packages and `panic = "unwind"` (root `Cargo.toml`,
   ADR-0026; `ferrisma-dav1d-kernels` and `fearless_simd` also set
   `opt-level = 1` in `dev` for stack-frame size and compile speed). Cargo
   profiles of a dependency's workspace do not apply to its dependents. A
   crates.io consumer that enables `avif-read`, `avif-write`, or `cli`
   builds those packages with overflow checks in its `dev` and `test`
   profiles unless it copies the documented profile block, and AOM's error
   recovery rejects `panic = "abort"` at compile time. Reproduced on
   2026-11-14 with external consumers ([publishing](publishing.md), blocker
   3): no overflow failure in a dependent's default `dev` profile across 23
   encode/decode scenarios and 59 libavif test files, and `panic = "abort"`
   fails to compile in `ferrisma-libaom`. Published documentation states the
   required consumer profile (see [README](../README.md) and
   [publishing](publishing.md)).
2. **Global C symbol namespace (resolved).** On 2026-11-12 the AVIF
   packages exported unmangled C symbols (`aom_*`, `dav1d_*`, `avif*`,
   `SharpYuv*`), `ferrisma-libwebp` exported its C ABI, and
   `ferrisma-libjxl` exported 61 decoder symbols (later 114 with the
   encoder). All three are now isolated:
   - `ferrisma-libwebp-abi` (#85) and `ferrisma-libjxl-abi` (#496) hold the
     WebP and JPEG XL C ABI exports in unpublished crates outside the
     engine closure; `ferrisma-libwebp` and `ferrisma-libjxl` emit `rlib`
     only with 0 C ABI exports.
   - All four published AVIF crates (`ferrisma-libavif`, `ferrisma-libaom`,
     `ferrisma-dav1d`, `ferrisma-libavif-sharpyuv`) emit `rlib` only and
     prefix their C symbols with `ferrisma_*` by default (#497; libavif has
     none since 2026-12-26; 0 unprefixed C exports; unprefixed names stay opt-in behind the
     non-default `c-abi` feature for C harnesses).
   Downstream binaries that also link C `libavif`, `libaom`, `libdav1d`,
   `libsharpyuv`, `libwebp`, or `libjxl` no longer suffer duplicate-symbol
   errors or silent interposition.
3. **Stable Rust toolchain (resolved).** The 2026-11-12 finding that AVIF
   required nightly Rust is resolved: since `libavif-rs` ADR 0060 and
   ADR-0040 (2026-11-15), every engine feature — including `avif-read`,
   `avif-write`, and `cli` — builds on stable Rust 1.99+. The pinned
   nightly in `rust-toolchain.toml` is development-only (rustfmt,
   sanitizers, fuzzing). Native target support for AVIF remains macOS ARM64
   and GNU Linux x86-64.
4. **Libjxl-rs has no crate-level unsafe lint**, unlike `ferrisma-libjpeg-turbo`
   and `ferrisma-libwebp`. Its `unsafe` surface grew to 1,463 blocks, 474
   `unsafe fn`s, 37 `unsafe impl`s, and 1 `unsafe trait` (`Zeroable`) with
   the Brotli encoder and full VarDCT/Modular encoder implementation.
   Recent work extracted all 114 C ABI symbols into `ferrisma-libjxl-abi`
   (which denies `unsafe_op_in_unsafe_fn` and
   `clippy::undocumented_unsafe_blocks`, #496), hardened `ferrisma-jxl-decoder`
   with `CappedMemoryManager` and per-frame/cumulative limits (#488), and
   replaced `debug_assert!`-only bounds guards with release bounds checks in
   `enc_fast_lossless_simd.rs`, `InputSource`, `set_from_buffer`, and
   `enc_frame_vardct.rs` (#498). A line-by-line audit of the encoder's
   internal unsafe modules (`encode`, `encode_internal`, `enc_*`, and
   Brotli encoder `Zeroable` arenas) remains open.
5. **Every project-owned boundary block is documented and drift-checked.**
   All four engine bridge crates (`ferrisma-avif-read`,
   `ferrisma-avif-write`, `ferrisma-jxl-decoder`, `ferrisma-jxl-encoder`),
   `ferrisma-kernels`, `ferrisma-libavif::safe`, `ferrisma-libjxl-abi`, and
   `ferrisma-libwebp-abi` deny `clippy::undocumented_unsafe_blocks`.
   `cargo xtask unsafe-kernels` enforces in CI that `ferrisma-kernels`
   counts cannot drift from `crates/ferrisma-kernels/README.md` or this
   document and that `ferrisma` keeps `#![forbid(unsafe_code)]`. That
   establishes that each block states its invariant and that the budget
   stays accurate, not that every invariant holds.

## Not done

- No line-by-line soundness audit of any crate, including the bridges and
  the internal unsafe code of `ferrisma-libjxl` and `ferrisma-libavif` /
  `ferrisma-libaom` / `ferrisma-dav1d`.
- No fresh Miri, sanitizer, or fuzz run as part of this review; existing
  sanitizer, fuzz, and Miri evidence is recorded in [fuzzing](fuzzing.md)
  (including JPEG XL Miri results in
  [fuzzing](fuzzing.md#miri-2026-12-03-updated-2026-12-08)) and the
  [validation tiers](validation.md).
- No review of final linked-binary symbol tables beyond the crate-level
  symbol-isolation test suite (`codecs/libavif-rs/tests/symbol_isolation.rs`
  and `codecs/libjxl-rs/abi/src/lib.rs`).
- No independent line-by-line review of third-party unsafe code, including
  `moxcms`, `pxfm`, `fearless_simd`, and `libc`.
- The x86-64 Linux graph was resolved and confirmed identical to macOS
  ARM64 (the same 27 packages), but not built on Linux as part of this
  review.

## Re-run

```sh
cargo xtask assembly
cargo xtask unsafe-kernels
python3 scripts/production-license-bundle.py --target aarch64-apple-darwin \
  --features cli --output target/license-bundle-review-arm64
python3 scripts/production-license-bundle.py --target x86_64-unknown-linux-gnu \
  --features cli --output target/license-bundle-review-x86
```

Then repeat the lexical screen over the packages in
`target/license-bundle-review-arm64/inventory.json` (plus the unpublished
workspace crates `ferrisma-libjxl-abi`, `ferrisma-libwebp-abi`, and
`ferrisma-avif-adapter`). Re-run when a dependency, the lockfile, a codec
port's unsafe policy, or the published feature set changes, and before
every release.
