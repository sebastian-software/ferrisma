# Evaluate SIMD and existing Rust crates per library

- **Status:** Accepted
- **Date:** 2026-12-09
- **Last reviewed:** 2026-12-09
- **Source:** per-library SIMD and crate evaluation closing [#140](https://github.com/sebastian-software/ferrisma/issues/140)
- **Related:** [0010](0010-port-native-libraries-from-their-original-sources.md),
  [0012](0012-require-bit-exact-results-against-declared-references.md),
  [0013](0013-separate-optimization-from-the-mechanical-port.md),
  [0019](0019-port-the-default-pipeline-starting-with-sharpyuv.md),
  [0049](0049-use-rust-aom-as-the-mandatory-root-codec.md),
  [0056](0056-dispatch-hand-translated-aom-simd-through-translated-rtcd.md),
  [0058](0058-dispatch-hand-translated-x86-simd-on-gnu-linux.md),
  [0059](0059-freeze-the-libaom-translation-and-gate-owned-code-on-golden-outputs.md),
  [0060](0060-build-the-translations-on-stable-rust.md),
  [0062](0062-rebuild-dav1d-assembly-kernels-with-intrinsics.md),
  [0063](0063-translate-libaom-once-into-one-owned-source.md);
  engine [ADR-0031](../../../../docs/adr/0031-workspace-libavif-input-experiment.md),
  [ADR-0033](../../../../docs/adr/0033-shared-sharpyuv-conversion-core.md),
  [ADR-0037](../../../../docs/adr/0037-selectable-workspace-avif-encoder.md),
  [ADR-0041](../../../../docs/adr/0041-v1-quality-gate-equivalence-with-the-ported-original.md),
  [ADR-0044](../../../../docs/adr/0044-no-assembly-acceleration-through-rust-intrinsics.md),
  [ADR-0046](../../../../docs/adr/0046-chroma-aware-native-avif-yuv-pipeline.md);
  [evaluation benchmark record](../../../../docs/benchmarks/avif-simd-and-crate-evaluation-2026-12-09.md)

## Context

[ADR 0010](0010-port-native-libraries-from-their-original-sources.md) and
[ADR 0013](0013-separate-optimization-from-the-mechanical-port.md) intentionally
separated the portable mechanical C-to-Rust ports of the AVIF stack (`libavif`,
`SharpYUV`, `dav1d`, and `libaom`) from architecture-specific SIMD acceleration
and from any evaluation of existing Rust crates, while keeping the scalar port
as the comparison baseline. Issue
[#140](https://github.com/sebastian-software/ferrisma/issues/140) tracked that
follow-up evaluation across all four libraries (`dav1d` / `rav1d`, `SharpYUV`,
`libaom`, and the `libavif` container/reformat glue).

Since #140 was opened on 2026-11-10, three project-wide rules and major
engineering milestones reshaped the trade space:

1. **v1.0 equivalence gate (engine ADR-0041, 2026-11-13):** every port's scalar
   path must match the pinned original's scalar build bit-for-bit, and its SIMD
   path must match the original's SIMD build at the same v1.0 ISA level (NEON on
   AArch64; AVX2 and lower x86 levels on x86-64, with AVX-512, DotProd, I8MM,
   SVE, and SVE2 off by default). Performance is reported against the original
   in three columns, not gated against third-party libraries.
2. **Strict zero-assembly policy (engine ADR-0044, 2026-11-15):** no `asm!`,
   `global_asm!`, `naked_asm!`, `.S`/`.asm` sources, or linked upstream assembly
   objects anywhere in the workspace (`cargo xtask assembly` enforces `0` sites
   outside `codecs/*/upstream/`). Acceleration comes exclusively through
   `core::arch` intrinsics (or portable vector types lowered to them) with
   narrowly bounded `unsafe`.
3. **Completed workspace SIMD & consolidation work:**
   - `ferrisma-sharpyuv` (`crates/libsharpyuv-core`) unified the safe SharpYUV
     0.4.2 conversion core across WebP and AVIF (engine ADR-0033).
   - `ferrisma-dav1d` + `ferrisma-dav1d-kernels` rebuilt dav1d's still-image
     assembly kernels with `core::arch` and `fearless_simd`, passed Argon AV1
     conformance (2,763/2,763), and became the default AVIF decoder
     (ADR 0062; engine ADR-0031, 2026-11-22).
   - `ferrisma-libaom` froze into a single owned tree (ADR 0059, ADR 0063) with
     631 NEON and 420 x86-64 RTCD functions, 162 per-function DSP SHA-256
     goldens, 68 C-confirmed end-to-end goldens, and became the sole AVIF
     encoder after `rav1e` left the engine (engine ADR-0037, 2026-11-15).
   - `ferrisma-libavif` gained a safe Rust RAII API (`avif::safe`), single-pass
     header parsing (`read_sample_access.rs`), streaming strip RGB→YUV
     conversion, and an opt-in native planar YUV path (engine ADR-0046).

This ADR records the formal per-library decision for SIMD strategy and existing
Rust crates across all four libraries and closes #140.

## Decision

The scalar translation of each library stays intact and selectable as the
comparison reference (ADR 0013, engine ADR-0041). Across all four AVIF
libraries, Ferrisma **retains its owned workspace ports accelerated solely via
`core::arch` intrinsics (and `fearless_simd` for `dav1d` CDEF/ITX)** and
**declines to adopt external Rust codec or conversion crates** (`rav1d`,
`rav1d-safe`, `rav1e`, `aom-sys`, `yuvutils-rs`/`yuv`, `CrabbyAvif`,
`avif-parse`, `avif-serialize`, `libavif-sys`, `libwebp-sys`) in production.

### 1. `dav1d` vs `rav1d`: keep `ferrisma-dav1d` + `ferrisma-dav1d-kernels` as default AVIF decoder

- **SIMD strategy:** Keep the hybrid Rust-intrinsic architecture of
  [ADR 0062](0062-rebuild-dav1d-assembly-kernels-with-intrinsics.md) — 20
  dispatched entries in `crates/dav1d/dispatch.txt` covering `msac`,
  `loopfilter`, and `ipred` (8/16 bpc, NEON and AVX2) plus `looprestoration`
  (8/16 bpc, NEON) via `core::arch`, and `cdef` + `itx` (8/16 bpc, NEON and
  AVX2) written from the C algorithm on `fearless_simd = "=1.2.0"` in
  `ferrisma-dav1d-kernels` (3,135 lines, 31 `unsafe` regions replacing 34,784
  lines / 1,135 `unsafe` of 1:1 assembly ports). Scalar reference remains
  selectable via `--cfg dav1d_portable` and `dav1d_set_cpu_flags_mask(0)`.
- **Why `rav1d` is not adopted:**
  1. **Assembly policy (ADR-0044 D1/D4):** Upstream `rav1d` (BSD-2-Clause)
     relies on compiling and linking `dav1d`'s hand-written NASM/GAS assembly
     (`asm` feature) for competitive performance. ADR-0044 D4 explicitly
     excludes linking an original's assembly, even behind an optional feature.
     With `asm` disabled, `rav1d` runs scalar Rust, whereas `ferrisma-dav1d`
     runs full NEON/AVX2 intrinsics with zero assembly (`cargo xtask assembly`:
     0 sites).
  2. **Copyleft risk in safe-SIMD forks:** Pure-Rust safe-SIMD forks such as
     `rav1d-safe` dual-license their new safe-SIMD implementations under
     `AGPL-3.0-or-later` / commercial terms, which conflicts with Ferrisma's
     permissive licensing policy (`MIT OR Apache-2.0` engine, BSD ports;
     `scripts/audit-licenses.py` blocks strong copyleft in CI).
  3. **C ABI and `libavif` linkage ownership:** Linking `rav1d` alongside
     `ferrisma-libavif` previously caused `dav1d_*` C symbol collisions (engine
     ADR-0031 Context). `ferrisma-dav1d` is pinned to `dav1d 1.5.4`
     (`54706fc6bc0cdecab7e9593974a4039cc038fca7`) and verified against its exact
     headers across 12,157 (ARM64) and 12,284 (x86-64) ABI layout checks plus
     `check_dav1d_linkage.py`.
  4. **Equivalence gate and ISA scope (ADR-0041):** `ferrisma-dav1d` preserves
     dav1d's original C11 atomic orderings (ADR 0060), caps dispatch at NEON /
     AVX2 (no AVX-512 / DotProd / I8MM / SVE), and is gated directly against
     stock `dav1d 1.5.4` (checkasm, 994 whole decodes, 2,763 Argon streams) and
     against `ferrisma-libaom` on every committed AVIF fixture.
  5. **Memory safety boundary:** While upstream `rav1d` has refactored more of
     its scalar control flow into safe Rust than our C2Rust-translated
     `ferrisma-dav1d`, its fast path still crosses into unverified assembly;
     Ferrisma retains full ownership of its `unsafe` boundary inside Rust
     intrinsics and `ferrisma-dav1d-kernels`, backed by continuous ASan fuzzing
     (`07800c5c`).

### 2. `SharpYUV`: keep the shared `ferrisma-sharpyuv` core and `ferrisma-libavif-sharpyuv` C ABI adapter

- **SIMD & sharing strategy:** Keep the architecture established in engine
  [ADR-0033](../../../../docs/adr/0033-shared-sharpyuv-conversion-core.md): one
  `#![forbid(unsafe_code)]` numeric conversion core (`ferrisma-sharpyuv`,
  `crates/libsharpyuv-core`, BSD-3-Clause + WebP PATENTS, pinned to SharpYUV
  0.4.2 from `libwebp 1.6.0` commit `4fa21912338357f89e4fd51cf2368325b59e9bd9`)
  shared by `ferrisma-libwebp` (which injects `core::arch` NEON and SSE2 DSP
  kernels) and `ferrisma-libavif-sharpyuv` (which preserves the C ABI, 7-call C
  `malloc` contract, `SharpYuvInit` mutex/callback, static matrices, and
  immutable generated `src/sharpyuv.rs` provenance).
- **Keep `ferrisma-libavif-sharpyuv` on `Dsp::SCALAR` for now:** Local
  measurements on Apple M1 Ultra at `79c1095f` show that `ferrisma-libavif-sharpyuv`
  (`Dsp::SCALAR` + `RawAccess`, auto-vectorized by LLVM 23) is **7.5% faster**
  on 512² RGB8→YUV420P8 (`13.036` vs `14.095 ms/call`) and **6.9% faster** on
  256² signed RGB16→YUV420P10 (`5.375` vs `5.773 ms/call`) than
  `ferrisma-libwebp`'s NEON DSP + `SliceAccess` path, with bit-identical
  checksums (`51556684`, `166660870`). Furthermore, Ferrisma's default AVIF
  encoder path does not invoke SharpYUV (`AVIF_CHROMA_DOWNSAMPLING_AUTOMATIC`
  uses box-averaging for 4:2:0 and skips downsampling for 4:4:4). If AVIF later
  exposes opt-in SharpYUV chroma downsampling in the engine and profiling shows
  DSP kernels bottlenecking end-to-end conversion, the workspace `core::arch`
  NEON/SSE2 DSP kernels will be lifted into an optional `simd` feature of
  `ferrisma-sharpyuv` (after addressing `SharpYuvUpdateRGB` and 12-bit
  `SharpYuvFilterRow` NEON overhead) rather than coupling AVIF to
  `ferrisma-libwebp` or adopting an external crate.
- **Why external SharpYUV crates are not adopted:**
  - `yuvutils-rs` / `yuv` (`BSD-3-Clause OR Apache-2.0`) implements its own
    sharp-YUV routine rather than `libwebp 1.6.0` SharpYUV 0.4.2's bit-exact
    iterative solver, and does not provide the `SharpYuv*` C ABI symbols,
    conversion matrices, or 7-allocation contract verified by `ferrisma-libavif`'s
    1,271 C-oracle groups (ADR-0041).
  - `libwebp-sys` / `libsharpyuv-sys` link the native C library, violating
    ADR 0010.

### 3. `libaom`: keep `ferrisma-libaom` as primary AVIF encoder and selectable reference decoder

- **SIMD strategy:** Keep the frozen, single-tree owned translation of
  `libaom 3.15.2` (`af3dc9aadc793c1b00edc003e3fc19a44fdeb574`,
  `BSD-2-Clause AND BSD-3-Clause AND MIT`, ADR 0059 & ADR 0063) with
  hand-translated `core::arch` intrinsics behind translated RTCD tables:
  **631 RTCD functions** on AArch64 NEON (ADR 0056) and **420 RTCD functions**
  (542 kernel assignments across SSE2/SSE3/SSSE3/SSE4.1/AVX2) on x86-64
  (ADR 0058). Zero assembly (`cargo xtask assembly`: 0 sites); AVX-512, DotProd,
  I8MM, SVE, and SVE2 stay disabled and guarded by `tests/dispatch_scope.rs`.
  Upstream x86 NASM-only kernels (24 8-bit and high-bit-depth intra predictors,
  two SSSE3 quantizers, high-bit-depth SSE2 variances) remain on `_c` until
  measured on native x86-64 and rebuilt with intrinsics under ADR-0044 D2.
- **Role split with `ferrisma-dav1d`:** `ferrisma-libaom` stays the sole
  built-in AVIF encoder (8/10/12-bit, 4:2:0/4:2:2/4:4:4, lossless, all-intra,
  alpha, with separate `encode`/`decode` Cargo features validated in `#390`)
  and the selectable reference decoder (`--avif-decoder=libaom`), while
  `ferrisma-dav1d` stays the default decoder because `dav1d` is 1.4–2.0× faster
  single-threaded, 1.5–3.7× faster multi-threaded, and uses less than half the
  peak RSS while decoding identically.
- **Why external AV1 crates are not adopted:**
  - **`rav1e` (`BSD-2-Clause` + AOM Patent License 1.0):** Removed on 2026-11-15
    (engine ADR-0037). Excluded by: (a) NASM/GAS assembly dependency including
    AVX-512 (violates ADR-0044 D1/D4 and ADR-0041 D6); (b) no bit-identity
    oracle against a ported original and thread/host-dependent bitstreams
    (ADR-0041 D4); (c) worse still-image rate-distortion (larger estimated bytes
    at matched SSIMULACRA2 in 23 of 24 speed-6 cells on four photographs in
    `M2-avif-encoder-default-evidence-2026-11-12.md`); (d) narrower still-image
    feature set (no 12-bit encoding, no libaom-equivalent lossless or all-intra
    still tuning, fixed alpha quality 80 in `ravif`, no AV1 decoder); and (e)
    incompatible quality scale (`rav1e` 70/80/90 ≈ AOM 50/55/78).
  - **`rav1d`:** Decoder-only (cannot replace `ferrisma-libaom` for encoding)
    and links upstream assembly (ADR-0044 D4).
  - **`aom-sys` / `libaom-sys` (`MIT` bindings over C/C++ `libaom`):** Links
    native C/C++ `libaom` and its CMake/NASM build, violating ADR 0010 and
    ADR-0044 and imposing native C/C++/assembler build requirements on Rust
    consumers.

### 4. `libavif` glue: keep `ferrisma-libavif` + isolated safe bridges

- **SIMD & optimization strategy:** Keep `ferrisma-libavif` (`libavif 1.4.2`,
  `9b07a9d7a874b159bb4e14b80a6f08bb469d06f7`, `BSD-2-Clause AND BSD-3-Clause`),
  its safe RAII wrapper `avif::safe` (`src/safe.rs`, `#383`), single-pass
  container header parsing (`src/read_sample_access.rs`, `#375`), and the
  isolated engine bridges `ferrisma-avif-read` / `ferrisma-avif-write`
  (`MIT OR Apache-2.0`). Container parsing/muxing is metadata-bound rather than
  SIMD-bound. For RGB↔YUV conversion (`reformat.rs`), keep the scalar reference
  with row-job threading on read (`avifRGBImage.maxThreads` up to 8, ADR-0031),
  streaming strip conversion with 3-channel opaque packing on write (ADR-0037,
  −50.0% to −72.7% `required_frame_bytes`), and the opt-in chroma-aware native
  planar YUV path for AVIF-to-AVIF workflows (ADR-0046). Do not add `core::arch`
  SIMD to `reformat.rs` until native profiling on ARM64 and x86-64 shows
  RGB↔YUV conversion is a primary end-to-end bottleneck.
- **Why external AVIF container/conversion crates are not adopted:**
  - **`CrabbyAvif` (`Apache-2.0`):** Rust rewrite of `libavif` used in Chromium,
    but links native C/assembly AV1 codecs (`dav1d`, `libgav1`, `libaom`) and
    `libyuv` via FFI, does not provide bit-identical parity against pinned
    `libavif 1.4.2` with our workspace Rust codecs, and would duplicate the
    container/safe-API surface already verified in `ferrisma-libavif` (`avif::safe`,
    64/64 CTest, 9,473 GTest, FuzzTest `#421`, ASan parity).
  - **`avif-parse` (`MPL-2.0`) and `avif-serialize` (`BSD-3-Clause`):** Used in
    Ferrisma's pre-port interim reader/writer and removed in engine ADR-0031 and
    ADR-0037. `avif-parse` is demux-only with MPL-2.0 weak-copyleft review
    obligations; `avif-serialize` is minimal mux-only and omitted container
    `colr nclx` boxes for defaults, lacking grid, gainmap, and metadata parity.
  - **`yuvutils-rs` / `yuv` (`BSD-3-Clause OR Apache-2.0`):** Pure-Rust SIMD
    YUV↔RGB crate, but its rounding and matrix paths are not proven
    bit-identical to `libavif 1.4.2`'s `reformat.rs` reference under ADR-0041.
  - **`libavif-sys`:** FFI to C `libavif`, violating ADR 0010.

## Alternatives considered

1. **Adopt `rav1d` (with `asm`) as the AVIF decoder.** Rejected: violates
   ADR-0044 D4 (no linked assembly), reintroduces `dav1d_*` C symbol collisions
   with `ferrisma-libavif`, and forfeits direct ownership of the `dav1d 1.5.4`
   C ABI and v1.0 ISA scope.
2. **Adopt `rav1d-safe` for zero-assembly safe Rust decoding.** Rejected:
   `AGPL-3.0-or-later` / commercial licensing on its safe-SIMD rewrite is
   incompatible with Ferrisma's permissive licensing and blocked by CI's license
   audit (`scripts/audit-licenses.py`).
3. **Adopt `rav1e` + `avif-serialize` as the AVIF encoder (or optional second
   encoder).** Rejected (engine ADR-0037, 2026-11-15): depends on NASM/GAS
   assembly including AVX-512, lacks an ADR-0041 reference oracle, loses
   rate-distortion in 23/24 measured cells against `ferrisma-libaom`, omits
   12-bit/lossless/all-intra parity, and introduces a second incompatible
   quality scale.
4. **Wrap native C libraries via `aom-sys`, `libavif-sys`, or `libsharpyuv-sys`.**
   Rejected: violates ADR 0010 (no C codec/conversion implementations in
   production builds) and ADR-0044 (links upstream assembly), and forces CMake /
   C++ / NASM toolchains onto Rust consumers.
5. **Replace `ferrisma-libavif-sharpyuv` or `libavif`'s `reformat.rs` with
   `yuvutils-rs` / `yuv`.** Rejected: breaks ADR-0041 bit-identity against
   pinned `libwebp 1.6.0` SharpYUV 0.4.2 and `libavif 1.4.2`, lacks the
   `SharpYuv*` C ABI/allocator contract, and brings no measured gain on
   Ferrisma's default AVIF paths.
6. **Wire `ferrisma-libwebp`'s SharpYUV NEON/SSE2 kernels directly into
   `ferrisma-libavif-sharpyuv` right now.** Deferred: would couple
   `ferrisma-libavif-sharpyuv` to `ferrisma-libwebp` (rejected in ADR-0033),
   and local M1 Ultra measurements at `79c1095f` show `Dsp::SCALAR` +
   `RawAccess` already beats the current NEON + `SliceAccess` path by 6.9–7.5%
   end-to-end.

## Evidence

All measured results, host metadata, load averages, and exact reproduction
commands are recorded in
[docs/benchmarks/avif-simd-and-crate-evaluation-2026-12-09.md](../../../../docs/benchmarks/avif-simd-and-crate-evaluation-2026-12-09.md).
Key verified anchors:

- **`dav1d` (`ferrisma-dav1d` + `ferrisma-dav1d-kernels`):**
  - `4b6d7bde` (M1 Ultra, `v1.0-three-column-2026-12-08.md`): **1.20×** (12 MP:
    `164` vs `137 ms`) and **1.28×** (24 MP: `324` vs `253 ms`) of NEON-capped
    stock `dav1d 1.5.4`; **22%–25% faster** than `ferrisma-libaom`.
  - `842de93a` (`v1.0-decoders-2026-11-22.md`, M1 Pro, GH Xeon 6975P-C, BS AMD
    EPYC): **0.50–0.69×** of `ferrisma-libaom` at 1T (**0.27–0.66×**
    multi-threaded), **1.13–1.28×** of AVX2-capped stock `dav1d` on x86-64, and
    **<50% peak RSS** (`104–105` vs `251 MB` at 12 MP 8-bit 4:2:0).
  - `d886949e` (`v1.0-argon-dav1d-2026-11-23.md`): **2,763 / 2,763** Argon AV1
    streams matching reference MD5s across scalar/NEON (ARM64) and scalar/AVX2
    (Rosetta and `qemu-x86_64`).
  - `79c1095f` (M1 Ultra, local): `ferrisma-dav1d --lib simd` **24/24** pass;
    `decode_codec` confirms `dav1d` is **0.70–0.71×** (1T) and **0.58–0.67×**
    (4T) of `libaom` with bit-identical PPM SHA-256 on both committed fixtures.
- **`SharpYUV` (`ferrisma-sharpyuv` + `ferrisma-libavif-sharpyuv`):**
  - `79c1095f` (M1 Ultra, local): `cross_port` **3/3** pass (2,880 combinations
    + 16 signed layouts + 10 rejections); `dsp_bench sharpyuv_neon` measures
    NEON at **0.89×** (`SharpYuvUpdateY`), **0.67×** (`SharpYuvFilterRow`
    10-bit), **2.67×** (`SharpYuvUpdateRGB`), and **1.19×** (`SharpYuvFilterRow`
    12-bit) relative to safe auto-vectorized C; end-to-end `conversion_baseline`
    (512² RGB8) and `conversion_depth_layout` (256² RGB16) measure
    `ferrisma-libavif-sharpyuv` (`Dsp::SCALAR`) at **13.036 ms** and
    **5.375 ms** vs `ferrisma-libwebp` (NEON) at **14.095 ms** and
    **5.773 ms**, with identical pinned C checksums (`51556684`, `166660870`).
- **`libaom` (`ferrisma-libaom`):**
  - `4b6d7bde` (M1 Ultra, `v1.0-three-column-2026-12-08.md`): 12 MP 10-bit 4:4:4
    q75 s6 encode **1.05×** of NEON-capped stock C (`3,690` vs `3,513 ms`,
    **0.35×** of scalar C); 12 MP / 24 MP decode **1.01× / 1.10×** of NEON
    stock C.
  - `15c75edf` (`aom-translation-overheads-2026-12-08.md`): **−8.6% to −12.3%**
    encode time reduction with 100% bit-identity (`68/68` golden, `152/152`
    identity), lifting `ferrisma-libaom` safe function-body lines to `0.38%`
    (`1,978 / 513,638`, `unsafe-baseline.txt`).
  - `79c1095f` (M1 Ultra, local): `cargo test -p ferrisma-libaom --release
    --locked --test dsp_golden` passes all **162** per-function DSP SHA-256
    goldens in `0.08 s`.
- **`libavif` glue (`ferrisma-libavif`):**
  - `0fa466f3` (`#421`), `4695d2fe` (`#423`), `4a5c7492` (`#401`), `4b6d7bde`
    (`#399`), `48bcdba6` (`#383`), `63e80d6f` (`#375`): 64/64 CTest (9,473
    GTest; 70/9,555 all features), upstream FuzzTest suite, macOS and Linux
    ASan parity, safe Rust API `avif::safe`, single-pass container header parse,
    and −50% to −73% `required_frame_bytes` via streaming strip conversion.

## Trade-offs and consequences

- **What becomes easier:** One consistent zero-assembly, stable-Rust-1.99+,
  permissively licensed AVIF stack with a single bit-identity contract
  (ADR-0041), owned C ABI boundaries, deterministic golden and oracle suites,
  and no external assembler or C/C++ build dependencies for downstream users.
- **What stays harder:**
  - `ferrisma-libaom` and `ferrisma-dav1d` carry large C2Rust-translated
    `unsafe` footprints (e.g., `ferrisma-libaom` currently stands at `0.38%` safe
    function-body lines against ADR 0059's 95% long-term target, governed by the
    CI safety ratchet `cargo xtask aom-unsafe`).
  - Remaining SIMD gaps stay explicitly owned by the project: x86-64
    `looprestoration` and sub-AVX2 DSP slots in `ferrisma-dav1d` (ADR 0062),
    and the NASM-only x86 kernels in `ferrisma-libaom` (ADR-0044 D2).
  - Target support for `ferrisma-libavif`, `ferrisma-dav1d`, and
    `ferrisma-libaom` remains scoped to `aarch64-apple-darwin` and
    `x86_64-unknown-linux-gnu` until additional targets are validated.
  - Upstream feature adoption (e.g., future `libaom` still-image tuning)
    requires porting diffs through the patched C reference workflow (ADR 0059,
    `#394`) rather than bumping an external Cargo dependency.

## Validation

Verified at `79c1095f` on macOS ARM64 (Apple M1 Ultra):

- `cargo test -p ferrisma-libaom --release --locked --test dsp_golden` (162
  per-function DSP SHA-256 goldens: pass)
- `cargo test -p ferrisma-dav1d --release --locked --lib simd` (24 SIMD &
  `fearless_simd` kernel tests: pass)
- `cargo test -p ferrisma-libavif-sharpyuv --release --locked --test cross_port`
  (2,880 conversions + 16 signed layouts + 10 rejections: pass)
- `cargo xtask assembly` (`0` assembly sites: pass)
- `cargo xtask codecs --codec avif --stage static` (pass)
- `cargo fmt --all --check` (pass)

## Review when

Re-evaluate the affected library if any of the following occurs:

- **`dav1d` / `rav1d`:** A permissively licensed (MIT / Apache-2.0 / BSD)
  zero-assembly Rust AV1 decoder achieves bit-exact parity with `dav1d` on NEON
  and AVX2 without C-symbol collisions; or `ferrisma-dav1d` adds `x86-64`
  `looprestoration` / sub-AVX2 kernels or ports additional families to
  `fearless_simd`; or upstream `dav1d` ships a major release beyond `1.5.4`.
- **`SharpYUV`:** Ferrisma exposes opt-in SharpYUV chroma downsampling in the
  public AVIF encoder facade and quiet-host ARM64 / native x86-64 profiling
  shows the three DSP hooks bottleneck end-to-end conversion (triggering
  lifting fixed `core::arch` SIMD DSP kernels into an optional `simd` feature
  of `ferrisma-sharpyuv`); or upstream `libwebp` changes SharpYUV past `0.4.2`.
- **`libaom`:** Quiet native Linux x86-64 three-column or `measure_aom_simd_speed.py`
  measurements show the NASM-only x86 kernels (ADR-0044 D2) represent a material
  gap warranting intrinsic rebuilds; or post-v1.0 ISA levels (DotProd/I8MM,
  SVE2, AVX-512) are opened under ADR-0041; or a permissively licensed,
  zero-assembly pure-Rust AV1 still-image encoder matches `libaom`'s 8/10/12-bit
  4:4:4/lossless feature set and rate-distortion.
- **`libavif` glue:** Profiling on quiet ARM64 or native x86-64 hosts shows
  `reformat.rs` RGB↔YUV conversion dominates end-to-end AVIF latency outside
  the native YUV path (ADR-0046); or Ferrisma expands AVIF support beyond
  `aarch64-apple-darwin` and `x86_64-unknown-linux-gnu`.

## Amendment log

- 2026-12-09 — Accepted: recorded the evidence-backed per-library SIMD and
  existing-Rust-crate evaluation for `dav1d`/`rav1d`, `SharpYUV`, `libaom`, and
  `libavif` glue, backed by fresh `79c1095f` local measurements and committed
  multi-platform workspace records, closing #140.
