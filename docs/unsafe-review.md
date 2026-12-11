# Unsafe, native, and FFI boundary review

This review covers the dependency closure of the supported v1.0 feature
sets (`cli`, each adapter feature, and `cli,jpeg-xl-own-read`) at commit
`90b638dd` plus this branch's metadata changes, on 2026-11-12. It records which
packages contain `unsafe`, assembly, foreign-function interfaces, or
exported C symbols, what isolates them from Ferrisma callers, and what was
and was not examined. It is evidence for #66, not a soundness proof or a
security audit.

## Method

1. The exact Cargo graphs come from `scripts/production-license-bundle.py`
   for `aarch64-apple-darwin` and `x86_64-unknown-linux-gnu`; both targets
   resolve the same 93 `cli` packages (95 with `jpeg-xl-own-read`).
2. A lexical screen counted `unsafe` blocks, functions and impls, `extern "C"`
   blocks, `no_mangle` exports, `asm!`, `std::arch`/`core::arch` uses, and
   non-Rust sources under each package's `src/` and `build.rs`. Comments and
   strings are not excluded, and macro-generated code is not expanded. The
   script and its full table are reproducible from the bundle inventory; the
   counts below are from that run.
3. The project-owned boundary crates were read for their isolation design:
   crate lint levels, where `unsafe` is permitted, whether every block has a
   documented safety argument, and which safe types callers receive.
4. Third-party registry packages were screened only. No third-party code was
   audited line by line.

Package presence in the Cargo graph does not prove that code is linked into a
binary, and an `unsafe` count says nothing about soundness.

## Engine and project-owned boundaries

| Package | Lint boundary | What is `unsafe` | Isolation |
| --- | --- | --- | --- |
| `ferrisma` | `#![forbid(unsafe_code)]` and `unsafe_code = "forbid"` | Nothing | Public API exposes only owned or borrowed safe types; codec types never appear in signatures (ADR-0017) |
| `ferrisma-kernels` | `unsafe_code = "deny"`; only `dispatch.rs` and `lanes.rs` allow it; Clippy denies undocumented blocks and multiple unsafe operations per block | 40 blocks: `std::arch` NEON/AVX2/AVX-512 intrinsics behind runtime feature detection | Safe `Kernels` API; scalar/SIMD differential tests (`tests/differential.rs`); ADR-0020 |
| `ferrisma-avif-read` | `unsafe_op_in_unsafe_fn` and Clippy `undocumented_unsafe_blocks` denied | 14 blocks calling the generated libavif C ABI and owned read seam (decoder create/destroy, parse, retained container metadata, alpha orientation and sequence-header inspection, decode, RGB conversion) | Owning `Decoder<'a>` ties the input slice lifetime; caller-owned output buffers are size-checked; codec scratch stays opaque (ADR-0031) |
| `ferrisma-avif-write` | Same as the reader | Image/encoder lifetime, `unsafe impl Send` for `Image` and `View`, streaming strip RGB→YUV into pre-allocated planes via row-band views (2026-11-27, issue #60), encode, output slice | Owning wrappers destroy each libavif object once; `Image` carries only plain `avifAlloc`-owned planes; band views cover disjoint even-aligned rows, and their plane pointers are cleared before destruction so only the parent frees the planes; output copied into a `Vec` before release (ADR-0037) |
| `ferrisma-jxl-decoder` | Clippy `undocumented_unsafe_blocks` denied | Decoder C ABI, `ParallelRunner` create/register/destroy, and atomic `RegionSink` callback (2026-11-27, issue #100) | Owning decoder destroys `JxlDecoder` before dropping `ParallelRunner`; bounded full-frame and region output with `catch_unwind` and disjoint concurrent writes verified under ThreadSanitizer; ADR-0032 |
| `ferrisma-jxl-encoder` (2026-11-12) | Clippy `undocumented_unsafe_blocks` denied | 10 blocks over libjxl-rs's public encoder API (create, frame-settings create, the owned encoder accessor, the option and distance setters, applying the options, add frame, process output, the output vector's `set_len`, destroy) and 1 private `unsafe fn` applying frame options | One owner destroys the encoder (and with it the frame settings and the queued frame copy) exactly once; no Rust reference to the encoder is live across a frame-settings call; the caller's pixels are copied by AddImageFrame before it returns; output is written only into the vector's spare capacity and its length advanced by the bytes the encoder reports; ADR-0039 |
| `libsharpyuv-core` | `#![forbid(unsafe_code)]` | Nothing | Safe conversion core shared by WebP and AVIF (ADR-0033) |
| `libjpeg-turbo-rs` | `#![deny(unsafe_code)]`; allowed with stated reasons only in `neon.rs`, `x86.rs`, and `jsimd.rs`; translated IDCT/upsampling SIMD files `forbid` it | 34 blocks, 9 unsafe fns: SIMD loads/stores and kernel calls | Safe `decode` API used by the engine; codec ADRs 0007 and 0008 |
| `libwebp-rs` | `#![deny(unsafe_code)]`; allowed only on SIMD items in `dsp/mod.rs` and `sharpyuv/mod.rs` | 592 blocks, 157 unsafe fns (SSE2/SSE4.1/AVX2/NEON intrinsics), one `extern "C"` type block in `src/abi`: the 2026-11-12 count, which included the C ABI module. Since 2026-12-03 (#85) the C ABI is the separate crate `ferrisma-libwebp-abi`, unpublished and outside this closure; a lexical count on that date finds 275 `unsafe` blocks and no `unsafe fn` or `extern "C"` block in the library (SIMD loads, stores and target-feature calls), and 374 blocks, 154 unsafe fns and the `malloc`/`free` block in the C ABI crate | Engine uses the safe `api::decode`/`api::encode` modules; the C ABI is a crate the engine does not depend on; codec ADRs 0004 and 0008 |
| `libjxl-rs` | No crate-level unsafe lint | 1,087 blocks, 413 unsafe fns, 13 unsafe impls, 61 `no_mangle` decoder C-ABI exports, no inline assembly since 2026-11-16 (ADR-0044): the 2026-11-12 count, which included the C ABI modules. Since 2026-12-11 (#496) all 114 `#[unsafe(no_mangle)]` C ABI symbols (52 `decode.h`, 49 `encode.h`, 4 `stats.h`, and 9 parallel runner exports) live in the separate unpublished crate `ferrisma-libjxl-abi` (`codecs/libjxl-rs/abi`), outside the engine's dependency closure; `ferrisma-libjxl` exports 0 C ABI symbols and builds only as an `rlib` | Reached through `ferrisma-jxl-decoder` (`jpeg-xl-read`) and, for JPEG XL output (`jpeg-xl-write`, in `cli` since 2026-11-12), through the safe lossless entry point and `ferrisma-jxl-encoder`; the C ABI is a crate the engine does not depend on; the encoder sources reached by the lossy path (`encode`, `encode_internal`, the VarDCT `enc_*` units) have not been reviewed here |
| `libavif-rs`, `libavif-aom`, `libavif-dav1d`, `libavif-sharpyuv` | Mechanically translated C (c2rust); no unsafe lint | Tens of thousands of unsafe fns (`aom` 54,817; `libavif-rs` 15,700; `dav1d` 11,062 on 2026-11-20, 977 of them in its SIMD kernels and their dispatch), hundreds of `extern "C"` blocks, no inline assembly since 2026-11-16 (XGETBV through `_xgetbv`, dav1d's empty barrier deleted; ADR-0044), builds on stable Rust 1.99+ (port ADR 0060). Since 2026-12-11 (#497) all four published crates declare `crate-type = ["rlib"]` only and prefix all 5,194 defined C symbols with `ferrisma_*` via `export_name`/`link_name` by default (0 unprefixed C exports); unprefixed `no_mangle` exports are gated behind the non-default `c-abi` feature for C harnesses | Reached only through `ferrisma-avif-read` and `ferrisma-avif-write`; byte-verified against pinned C references (codec ADRs 0012, 0024); AOM maps C `longjmp` to typed Rust unwinding through `extern "C-unwind"` (codec ADR 0036) |

The engine crate itself contains no `unsafe`. Every unsafe operation the
engine reaches sits in a separate package whose safe API the engine calls.

The JPEG XL encoder bridge now owns the port's lazy runner (#232,
2026-12-04). The raw encoder is destroyed before the runner, so the
registered callback and context stay live for every synchronous call. The
bridge calls the port's own callback and transfers no caller buffers to the
worker pool. Runner and encoder allocations have separate owners, including
if registering the runner fails.

## Third-party registry code (screen only)

| Package | Unsafe/native content in the screen | Reached through |
| --- | --- | --- |
| `rav1e` 0.8.1 | 144 unsafe blocks, 86 unsafe fns, 94 assembly sources built by `cc` (aarch64) or NASM (x86-64) | `avif-write` until 2026-11-15; since then outside the shipped closure (only the test-only `ravif` dev-dependency, without assembly; ADR-0037) |
| `av-scenechange` 0.14.1 | 27 native sources, `extern "C"` blocks | `rav1e` |
| `moxcms` 0.9.1, `pxfm` 0.1.30 | SIMD intrinsics (240 and 123 unsafe blocks) | `icc` |
| `jxl-oxide` family (`jxl-render`, `jxl-grid`, `jxl-color`, `jxl-modular`, …) | SIMD intrinsics, 21–46 unsafe blocks per package | `jpeg-xl-read` until 2026-11-15; since then a test-only dev-dependency, outside the shipped closure (ADR-0032) |
| `libc`, `crossbeam-*`, `rayon-core`, `bytemuck`, `memchr`, `once_cell`, `aligned-vec`, `arrayvec` | Common runtime unsafe | Several features |
| `cc`, `nasm-rs`, `jobserver`, `find-msvc-tools`, `shlex` | Host-executed build code | Build-only edges of `rav1e` |

## Findings

1. **Consumer profile requirements (release blocker for published AVIF
   features).** The generated AVIF packages rely on wrapping arithmetic and
   on unwinding: the workspace sets `overflow-checks = false` for
   `libavif-rs`, `libavif-aom`, `libavif-dav1d`, and `libavif-sharpyuv`, and
   `panic = "unwind"` (root `Cargo.toml`, ADR-0026). Cargo profiles of a
   dependency's workspace do not apply to its dependents. A crates.io
   consumer that enables `avif-read`, `avif-own-write`, or `cli` would build
   those packages with overflow checks in its `dev` and `test` profiles, and
   AOM's error recovery would abort under `panic = "abort"`. The AVIF ABI
   probes (`codecs/libavif-rs/tools/check_aom_abi.py`, `check_abi.py`) set
   exactly these profile keys for their own consumers. This was derived from
   the configuration and tooling. Reproduced on 2026-11-14 with consumers
   outside the workspace ([publishing](publishing.md), blocker 3): no
   overflow failure in a dependent's default `dev` profile across 23
   encode/decode scenarios and the 59 libavif test files, and
   `panic = "abort"` is rejected at compile time by `libavif-aom`. Until the generated code no longer needs
   the exception, the published documentation must state the required
   consumer profile (see [publishing](publishing.md)).
2. **Global C symbol namespace (resolved).** On 2026-11-12 the AVIF packages
   exported unmangled C symbols (`aom_*`, `dav1d_*`, `avif*`, `SharpYuv*`) and
   `libjxl-rs` exported 61 decoder symbols (later 114 with the encoder). Since
   2026-12-11 (#496) all `ferrisma-libjxl` C ABI symbols live in the
   unpublished `ferrisma-libjxl-abi` crate, so `ferrisma-libjxl` exports 0
   unmangled C symbols. Also since 2026-12-11 (#497) all four published AVIF
   crates (`ferrisma-libavif`, `ferrisma-libaom`, `ferrisma-dav1d`,
   `ferrisma-libavif-sharpyuv`) build as `rlib` only and prefix all 5,194
   defined C symbols with `ferrisma_*` by default, leaving 0 unprefixed C
   exports in consumer builds (unprefixed names remain opt-in behind the
   non-default `c-abi` feature for C oracle and fuzzer harnesses). Downstream
   binaries that also link C `libavif`, `libaom`, `libdav1d`, or `libsharpyuv`
   no longer suffer duplicate-symbol errors or silent interposition.
3. **Nightly-only code.** The AVIF packages use unstable features. Stable
   consumers must not enable `avif-read`, `avif-own-write`, or `cli`.
4. **Libjxl-rs has no crate-level unsafe lint**, unlike the JPEG and WebP
   ports. Since 2026-11-12 the engine also reaches its encoder: lossless
   through a safe entry point and lossy through the separate safe wrapper
   `ferrisma-jxl-encoder`. Only that wrapper's own blocks are reviewed
   above; the encoder's internal unsafe code (output wrapper, memory-manager
   owners) still needs this review for the `jpeg-xl-write` graph.
5. **Every project-owned boundary block is documented.** The three bridge
   crates (four with `ferrisma-jxl-encoder`) deny undocumented unsafe blocks, and `ferrisma-kernels` denies them
   too. That establishes that each block states its invariant, not that the
   invariant holds.

## Not done

- No line-by-line soundness audit of any crate, including the bridges.
- No Miri, sanitizer, or fuzz run as part of this review; the existing
  sanitizer and fuzz evidence is recorded in [fuzzing](fuzzing.md) and the
  codec validation tiers, the JPEG XL port's Miri results since 2026-12-03 in
  [fuzzing](fuzzing.md#miri-2026-12-03).
- No review of linked-binary contents (which `no_mangle` symbols survive
  linking, which assembly is selected at run time).
- No independent review of third-party unsafe code, including `rav1e`
  assembly and `moxcms` SIMD.
- The x86-64 Linux graph was resolved but not built for this review.

## Re-run

```sh
python3 scripts/production-license-bundle.py --target aarch64-apple-darwin \
  --features cli,jpeg-xl-own-read --output target/license-bundle-review
```

Then repeat the lexical screen over the packages in
`target/license-bundle-review/inventory.json`. Re-run when a dependency, the
lockfile, a codec port's unsafe policy, or the published feature set changes,
and before every release.
