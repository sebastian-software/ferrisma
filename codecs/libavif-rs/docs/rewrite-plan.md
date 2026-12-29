# Phased Rust Rewrite Plan for `ferrisma-dav1d` and `ferrisma-libaom`

Status: Active planning document for issue #743 ("Finish the move of the codecs to Rust-only code")
Baseline commit: `375162056a62ccc40844db16cce33a4245dc6c78` (2026-12-30)
Governing records: [ADR 0059](adr/0059-freeze-the-libaom-translation-and-gate-owned-code-on-golden-outputs.md), [ADR 0062](adr/0062-rebuild-dav1d-assembly-kernels-with-intrinsics.md), [ADR-0041](../../../docs/adr/0041-v1-quality-gate-equivalence-with-the-ported-original.md), [ADR-0044](../../../docs/adr/0044-no-assembly-acceleration-through-rust-intrinsics.md)

`ferrisma-libavif` and `ferrisma-sharpyuv` have already moved to safe Rust with no C interface, and `ferrisma-dav1d` retired its C interface on 2026-12-27. Two large C2Rust-translated bodies remain in issue #743:

1. **Rewriting the remaining `unsafe` code in `ferrisma-dav1d`** (including resolving whether to drop multi-frame pipelined decoding, `max_frame_delay > 1`).
2. **Rewriting the remaining `unsafe` code in `ferrisma-libaom`** after its Rust-only interface PR lands, under ADR 0059's safety ratchet (`cargo xtask aom-unsafe`) and bit-exact golden/oracle gates.

This document records the verified current baseline, analyzes the `dav1d` multi-frame decision, and lays out ordered, independently reviewable PR slices for both crates.

---

## 1. Current verified baseline

All figures below were measured directly from `codecs/libavif-rs/` at commit `375162056a62ccc40844db16cce33a4245dc6c78` on 2026-12-30.

### 1.1 `ferrisma-dav1d` (`codecs/libavif-rs/crates/dav1d/src/`)

Across all **93** `.rs` files (**90** non-test source files and **3** SIMD test files), `crates/dav1d/src/` contains **141,858** total source lines (**139,170** non-test lines) and **2,371** functions (**2,293** non-test: **201** safe `fn`, **2,092** `unsafe fn`; plus **1** test-only `unsafe fn` worker in `platform.rs` for **2,093** total `unsafe fn`), **212** `unsafe` blocks (**144** non-test), and **4** `unsafe impl` items (**3** non-test `Send`/`Sync` impls in `decoder.rs`, **1** test impl in `simd/loopfilter_tests.rs`).

| Group | Files | Total lines | Non-test lines | Total `fn` (non-test) | Safe `fn` (non-test) | `unsafe fn` (non-test) | `unsafe` blocks (non-test) | Notes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| Root handwritten (`lib.rs`, `decoder.rs`, `types.rs`, `intra_neighbors.rs`, `platform.rs`) | 5 | 4,328 | 4,018 | 90 | 41 | 49 | 42 | 45 of 49 `unsafe fn`s are POSIX/OS shims in `platform.rs`; 4 are in `intra_neighbors.rs`; `decoder.rs` has 0 `unsafe fn`s (19 documented `unsafe` blocks, 3 `unsafe impl`) |
| `common/` | 27 | 55,627 | 55,447 | 341 | 18 | 323 | 17 | **29,631 lines (53.3 %)** are pure/mostly static tables (`cdf.rs` 21,212, `qm.rs` 6,178, `tables.rs` 1,435, `dequant_tables.rs` 806); logic is concentrated in `decode.rs` (11,212 L, 73 `unsafe fn`), `obu.rs` (3,145 L, 16), `thread_task.rs` (1,867 L, 23), `refmvs.rs` (1,644 L, 24) |
| `b8/` (8-bit templates + `types.rs`) | 14 | 16,120 | 16,120 | 394 | 0 | 394 | 1 | 13 `*_tmpl.rs` files (15,836 L) + `types.rs` (284 L); `ipred_prepare_tmpl.rs` is already a thin wrapper over `intra_neighbors.rs` |
| `b16/` (10/12-bit templates + `types.rs`) | 14 | 18,307 | 18,307 | 406 | 0 | 406 | 1 | 13 `*_tmpl.rs` files (17,989 L) + `types.rs` (318 L); near-duplicate of `b8/` |
| `simd/` implementation (ARM64 NEON, x86-64 AVX2, glue) | 30 | 46,654 | 45,278 | 1,062 | 142 | 920 | 83 | Hand-written `core::arch` intrinsics (ADR 0062) + `ferrisma-dav1d-kernels` bridges (`cdef`, `itx`) |
| `simd/` test files (`cdef/tests.rs`, `itx/tests.rs`, `loopfilter_tests.rs`) | 3 | 822 | — | — | — | — | — | 25 safe test `fn`s, 21 `unsafe` blocks, 1 `unsafe impl` |
| **Total (`crates/dav1d/src`)** | **93** | **141,858** | **139,170** | **2,293** | **201** | **2,092** | **144** | Including tests: 2,371 `fn`s (278 safe, 2,093 `unsafe fn`), 212 `unsafe` blocks, 4 `unsafe impl` |

Key structural observations for `ferrisma-dav1d`:

- **44.0 % of non-test `unsafe fn`s (920 / 2,092)** are SIMD intrinsics in `src/simd/`. Excluding `src/simd/`, the remaining core decoder + platform layer has **1,172 `unsafe fn`s** across 60 files (**323** in `common/`, **800** in `b8/`+`b16/`, **45** in `platform.rs`, **4** in `intra_neighbors.rs`).
- **68.3 % of non-SIMD `unsafe fn`s (800 / 1,172)** are duplicated across `b8/` (394) and `b16/` (406), totaling **33,825 lines** of `*_tmpl.rs` pairs. Deduplicating them via a generic `Pixel` trait—following the pattern already proven in [intra_neighbors.rs](../crates/dav1d/src/intra_neighbors.rs)—cuts both code size and rewrite effort roughly in half.
- The sibling crate `ferrisma-dav1d-kernels` (`crates/dav1d-kernels/src/`, 6 files, 3,280 lines) already provides portable `fearless_simd` CDEF and inverse-transform kernels (129 functions: 112 safe, 17 `unsafe fn`).

### 1.2 `ferrisma-libaom` (`codecs/libavif-rs/crates/aom/src/`)

Verified with `cargo xtask aom-unsafe` against [UNSAFE.md](../crates/aom/UNSAFE.md) and [unsafe-baseline.txt](../crates/aom/unsafe-baseline.txt) (zero drift at `37516205`):

| Measure | Value |
| --- | ---: |
| Measured non-test modules (+ 1 test-only `test_macros.rs`) | 329 (+ 1 = 330 `.rs` files, 795,301 total source lines) |
| Function-body lines (non-test, measured by `aom-unsafe`) | 346,329 |
| Safe function-body lines | 5,227 (**1.50 %** safe share) |
| `unsafe` function-body lines | 341,102 |
| `unsafe` regions (and approximate non-test `unsafe fn` count) | **8,521** regions (~8,428 `unsafe fn` of ~8,991 non-test `fn`s) |
| Regions without a `SAFETY:` comment | 8,511 (10 documented) |
| Modules without an `unsafe` region / under `#![forbid(unsafe_code)]` | 24 / 16 |
| Surplus identical copies beyond the first | 9 (`fn aom_once` × 5, `static INIT_ARRAY` × 4) |

#### Breakdown by `UNSAFE.md` origin category

| Category | `unsafe` regions | Without `SAFETY:` | Share of regions |
| --- | ---: | ---: | ---: |
| Translated C (`libaom/` except RTCD) | 5,702 | 5,700 | 66.9 % |
| SIMD kernel (`simd/` except CPU detect) | 2,796 | 2,794 | 32.8 % |
| CPU feature dispatch (RTCD units + `simd/aom_ports`) | 17 | 17 | 0.2 % |
| Foreign call (`platform.rs`) | 6 | 0 | 0.1 % |
| **Total** | **8,521** | **8,511** | **100.0 %** |

#### Breakdown by subsystem (`UNSAFE.md` measured lines and regions)

| Subsystem | Files | `unsafe` regions | Safe lines | `unsafe` lines | Safe share | `#![forbid]` |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `libaom/av1/encoder/` | 74 | 2,576 | 1,129 | 137,552 | 0.81 % | 1 |
| `simd/` (x86-64: SSE2/SSSE3/SSE4.1/AVX2) | 89 | 1,733 | 341 | 74,051 | 0.46 % | 3 |
| `libaom/av1/common/` | 39 | 800 | 860 | 32,720 | 2.56 % | 1 |
| `libaom/aom_dsp/` (excl. `flow_estimation/`) | 38 | 1,647 | 207 | 31,672 | 0.65 % | 2 |
| `simd/` (ARM64 NEON) | 40 | 1,063 | 83 | 30,435 | 0.27 % | 0 |
| `libaom/av1/decoder/` | 8 | 251 | 43 | 13,447 | 0.32 % | 1 |
| `libaom/third_party/` (`fastfeat` + `vector`) | 4 | 20 | 0 | 8,881 | 0.00 % | 0 |
| `libaom/av1/` (`av1_cx_iface`, `av1_dx_iface`, `av1_iface_common`, `arg_defs`) | 4 | 270 | 20 | 7,838 | 0.25 % | 0 |
| `libaom/aom_dsp/flow_estimation/` | 5 | 40 | 8 | 1,515 | 0.53 % | 0 |
| `libaom/aom/` (public API shims) | 5 | 53 | 64 | 1,063 | 5.68 % | 0 |
| `libaom/aom_scale/` | 3 | 28 | 1 | 994 | 0.10 % | 0 |
| `libaom/` misc (`types`, `args_helper`, `generated/`) | 5 | 8 | 31 | 326 | 8.68 % | 1 |
| `libaom/aom_util/` (`aom_thread.rs`) | 1 | 9 | 1 | 263 | 0.38 % | 0 |
| Handwritten core/shims (`lib.rs`, `api.rs`, `jump.rs`, `platform.rs`) | 4 | 6 | 25 | 132 | 15.92 % | 2 |
| `libaom/aom_ports/` | 4 | 4 | 13 | 127 | 9.29 % | 2 |
| `simd/aom_ports/` (`aarch64_cpudetect.rs`) | 1 | 5 | 11 | 44 | 20.00 % | 0 |
| `libaom/aom_mem/` (`aom_mem.rs`) | 1 | 8 | 45 | 42 | 51.72 % | 0 |
| Handwritten safe `fast_paths.rs` | 1 | 0 | 2,342 | 0 | 100.00 % | 1 |
| `simd/` shared safe tables/mod (`simd/mod.rs`, `av1_txfm.rs`, `inv_txfm_tables.rs`) | 3 | 0 | 3 | 0 | 100.00 % | 2 |
| **Total** | **329** | **8,521** | **5,227** | **341,102** | **1.50 %** | **16** |

#### Breakdown by functional domain (still-image hot paths vs decoder vs video-only)

| Functional domain | Modules | `unsafe` regions | `unsafe` lines | Share of `unsafe` lines | Reachable from `ferrisma-libavif`? |
| --- | ---: | ---: | ---: | ---: | --- |
| SIMD intrinsics (`simd/` ARM64 + x86-64) | 132 | 2,796 (32.8 %) | 104,486 | 30.6 % | Yes (RTCD-dispatched hot kernels) |
| Core still-image & shared AV1 encoder (`av1/encoder/`) | 47 | 1,844 (21.6 %) | 93,427 | 27.4 % | Yes (`AOM_USAGE_ALL_INTRA` + shared) |
| Video: multipass, TPL, temporal filter, RC, `nonrd`, SVC, external plugins | 17 | 488 (5.7 %) | 29,496 | 8.6 % | Partial (`ratectrl`/`nonrd`/`lookahead` used for AVIF sequences; external RC/partition & 2-pass unused) |
| Core AV1 common (`txfm`, `reconintra`, `loopfilter`, `cdef`, `restoration`, `entropy`, `tile`) | 31 | 679 (8.0 %) | 27,067 | 7.9 % | Yes (still + sequence) |
| Core scalar DSP & frame buffers (`aom_dsp` + `aom_scale`) | 28 | 1,508 (17.7 %) | 21,183 | 6.2 % | Yes (still + sequence + scalar fallback) |
| Video/Sequence: inter-frame motion search, OBMC, wedge, blend (`mcomp`, `reconinter*`, `mvref_common`, `compound_type`, etc.) | 17 | 343 (4.0 %) | 18,720 | 5.5 % | Only for multi-frame AVIF sequences / layers (not `ALL_INTRA` stills) |
| Decoder-only (`av1/decoder/*`, `av1_dx_iface`, `aom_decoder`) | 10 | 325 (3.8 %) | 15,395 | 4.5 % | Optional `decode` feature (`ferrisma-avif-read` keeps `Codec::Libaom` as non-default reference) |
| Video: global motion, optical flow, `fastfeat` (`fast_9.rs` alone is 8,531 L) | 12 | 94 (1.1 %) | 12,569 | 3.7 % | Only for multi-frame sequences with global motion |
| API / options / memory / threading / platform shims | 23 | 298 (3.5 %) | 7,993 | 2.3 % | Yes (shrinks significantly after Rust interface PR) |
| Auxiliary: film-grain modeling, FFT, PSNR, SSIM, `debugmodes` | 7 | 129 (1.5 %) | 6,118 | 1.8 % | Almost none (`debugmodes`/PSNR/grain-modeling unused in default paths; `ssim` used by `AOM_TUNE_SSIM`) |
| RTCD & CPU feature dispatch | 4 | 17 (0.2 %) | 4,648 | 1.4 % | Yes |
| Handwritten safe `fast_paths.rs` | 1 | 0 (0.0 %) | 0 (2,342 safe) | 0.0 % | Yes (`AOM_TUNE_IQ` qmatrix + Sobel HOG) |

**Critical mathematical constraint for ADR 0059's 95 % safe target:** `simd/` currently holds **104,486 `unsafe` function-body lines** (**30.2 %** of all 346,329 function-body lines). Even if 100 % of `libaom/` were rewritten to safe Rust, leaving `simd/` as whole-body `unsafe fn`s would cap the crate at **~69.8 % safe**. Reaching 95 % therefore requires **both** rewriting `libaom/` into safe Rust **and** narrowing `unsafe` inside `simd/` (converting `unsafe fn` bodies to safe `#[target_feature]` value-based intrinsics with narrow `unsafe` pointer/slice load-store blocks, as already demonstrated in `fast_paths.rs`).

---

## 2. `dav1d` multi-frame decoding decision analysis

Issue #743 leaves an explicit open architectural question before rewriting `ferrisma-dav1d`: **"Drop decoding several frames at once in dav1d?"**

### 2.1 Clarifying the two threading mechanisms in `dav1d`

Dropping multi-frame decoding does **not** make `ferrisma-dav1d` single-threaded:

- **Intra-frame tile & superblock-row multithreading (`n_tc > 1`, `n_fc == 1`, kept):** A single frame context (`Dav1dFrameContext`) runs tile reconstruction (`DAV1D_TASK_TYPE_TILE_RECONSTRUCTION`), loop-filter/CDEF/super-resolution/loop-restoration sbrow tasks, and delayed film-grain rows (`dav1d_task_delayed_fg`) concurrently across `settings.threads` workers. Every frame is decoded in a single pass and returned immediately.
- **Inter-frame pipelined / multi-frame decoding (`n_fc > 1`, `max_frame_delay > 1`, subject of this decision):** Decodes up to `n_fc` frames concurrently in a ring buffer (`c.fc[0..n_fc]`, `c.frame_thread.out_delayed[0..n_fc]`). Because frame `N+1` depends on frame `N`'s updated CDFs and reconstructed reference rows, `n_fc > 1` forces **2-pass decoding** (`uses_2pass = c.n_fc > 1`): Pass 1 (`TILE_ENTROPY` / `ENTROPY_PROGRESS`) parses symbols into seven per-frame heap staging buffers, and Pass 2 (`TILE_RECONSTRUCTION`) replays blocks from those buffers once reference rows reach `lowest_pixel`.

### 2.2 Exact source footprint of multi-frame decoding (`n_fc > 1`)

Verified directly across `crates/dav1d/src/`:

| File | Multi-frame-only items removed outright | Multi-frame branches/state simplified | Estimated LOC removed | `unsafe fn`s removed outright |
| --- | --- | --- | ---: | ---: |
| `common/decode.rs` | — (`dav1d_decode_frame_init_cdf` stays for single-pass init, loses 2-pass/CDF-wait logic) | `decode_b` 501-line `pass == 2` replay block; `dav1d_decode_frame_init` 292 lines of 7 staging-buffer allocations (`frame_thread.b`, `cbi`, `cf`, `pal`, `pal_idx`, `tile_start_off`, `lowest_pixel_mem`); `dav1d_submit_frame` `out_delayed` ring drain & async `dav1d_task_frame_init` dispatch; `decode_sb`/`setup_tile`/`dav1d_decode_tile_sbrow` 2-pass branches | **~1,001** (exact lines inside `n_fc > 1` / `pass == 1\|2` / `pass != 0` blocks) | 0 (11 functions drastically simplified) |
| `b8/recon_tmpl.rs` | `dav1d_read_coef_blocks_8bpc` (294 L) | `pass != 0` / `pass == 1` / `pass == 2` staging-buffer branches across `read_coef_tree`, `dav1d_recon_b_intra_8bpc`, `dav1d_recon_b_inter_8bpc`, palette helpers (163 L) | **457** | **1** |
| `b16/recon_tmpl.rs` | `dav1d_read_coef_blocks_16bpc` (294 L) | Identical 2-pass staging-buffer branches in 16-bit copy (163 L) | **457** | **1** |
| `common/thread_task.rs` | `reset_task_cur` (81 L, collapses to 1-line `task_cur_prev = null`), `reset_task_cur_async` (32 L), `dav1d_task_frame_init` (13 L) | `DAV1D_TASK_TYPE_INIT` + `INIT_CDF` arms (88 L, both assert `n_fc > 1`), `ENTROPY_PROGRESS` arm (88 L), `check_tile` `frame_mt` & `lowest_pixel` ref-row wait (67 L), `TILE_ENTROPY` scheduling, 2-pass task allocation, ring-buffer `first`/`cur` wrap loop (~140 L) | **~510** | **3** |
| `common/obu.rs` | — | `show_existing_frame` `else` (`n_fc > 1`) `out_delayed` ring drain and ref copy (L2805–2938) | **134** | 0 |
| `common/context.rs` | `drain_picture` (59 L) | `thread_counts` delay logic, `out_delayed` alloc/flush/free, `free_frame` 7 staging-buffer frees, `get_picture` `n_fc > 1` branch | **~112** | **1** |
| `types.rs` | `Dav1dContext_frame_thread`, `DAV1D_TASK_TYPE_{INIT,INIT_CDF,TILE_ENTROPY,ENTROPY_PROGRESS}`, `lowest_pixel_mem*`, 7 `Dav1dFrameContext_frame_thread` buffer fields | `Dav1dContext.fc` becomes single owned frame context instead of `*mut` array; `Dav1dTaskContext.frame_thread.pass` and `TaskThreadData.{first,cur,reset_task_cur}` gone | **~85** | 0 |
| `common/cdf.rs` | `have_frame_mt` condvar/progress alloc in `dav1d_cdf_thread_alloc` | Cross-frame atomic CDF progress signaling removed (`CdfThreadContext` needs no atomic `progress`) | **~20** | 0 |
| `common/picture.rs` | `n_fc > 1` `progress` atomic array allocation in `dav1d_thread_picture_alloc` | `Dav1dThreadPicture` loses cross-frame row-progress atomics (`FRAME_ERROR` sentinel) | **~15** | 0 |
| `common/refmvs.rs` | `pass == 2` branch in `dav1d_refmvs_tile_sbrow_init` | Single-pass refmv initialization only | **~8** | 0 |
| `decoder.rs` | `Settings::max_frame_delay` (or clamp/ignore) | Removes deadlock caveat doc comment; simplifies `Decoder::picture` / `Decoder::drain` semantics | **~15** | 0 |
| **Total direct reduction** | **6 entire `unsafe fn`s + 4 task states + 8 heap allocations** | **11 files simplified; 2-pass architecture eliminated** | **~2,814 lines** | **6 `unsafe fn`s** |

### 2.3 Drop vs Keep comparison

| Criterion | Drop multi-frame decoding (`n_fc == 1` always) | Keep multi-frame decoding (`n_fc >= 1`) |
| --- | --- | --- |
| **Direct code & memory reduction** | Deletes ~2,814 lines, 6 entire `unsafe fn`s, 4 task-scheduler states, and 8 per-frame/context heap buffers (`b`, `cbi`, `cf`, `pal`, `pal_idx`, `tile_start_off`, `lowest_pixel_mem`, `out_delayed`). | Retains all 2-pass staging buffers, dual `pass == 1`/`pass == 2` code paths in `decode.rs` and `recon_tmpl.rs`, and the multi-frame ring scheduler. |
| **Impact on the safe-Rust rewrite** | **Massive.** Eliminates the hardest shared-mutable-state invariants in the crate: lock-free `reset_task_cur` ring cursor, cross-frame atomic row-progress waits (`lowest_pixel` / `sr_cur.progress`), cross-frame CDF progress waits, and passing raw pointers to 7 interleaved per-frame staging arrays between Pass 1 and Pass 2. `Dav1dContext` owns a single `FrameContext` instead of an indexed pool. | Every PR rewriting `decode.rs`, `recon_tmpl.rs`, `thread_task.rs`, `cdf.rs`, `picture.rs`, and `obu.rs` must design safe Rust synchronization for two-pass staging buffers and inter-frame progress barriers, roughly doubling review complexity and risk of regressions. |
| **Deadlock & soundness profile** | **Eliminates a known hang and race class.** Today `decoder.rs` documents that with `max_frame_delay > 1` *"a damaged stream can block the decoder forever. The original has the same problem"* (ADR 0059, 2026-12-27), and `oracle/src/av1.rs` must suppress error-code identity (`any_error`) for `n_fc > 1` due to `EINVAL`/`ENOMEM` thread races. Also removes the damaged-stream hazard where frame `N+1` reads an unwritten frame `N` buffer. | Keeps the upstream deadlock hazard on malformed streams unless we redesign dav1d's scheduler beyond upstream, and keeps non-deterministic error codes on damaged multi-frame streams. |
| **Workspace consumer impact** | **Zero production impact.** `ferrisma-libavif` (`src/codec_dav1d.rs:69`) hardcodes `max_frame_delay: 1` for both stills and sequences; `ferrisma-avif-read` explicitly documents single-frame tile/filter threading (`max_frame_delay = 1`). Only internal tests (`crates/dav1d/tests/decoder.rs`, `oracle/tests/dav1d.rs`, `oracle/tests/dav1d_faults.rs`) and `fuzz/fuzz_targets/dav1d_mt.rs` set `max_frame_delay > 1`; they update to test multi-threaded `threads > 1` with `max_frame_delay = 1` (single-frame tile/filter MT). | No test updates needed. |
| **External crates.io consumer impact** | `ferrisma-dav1d` is pre-1.0 (`0.5.0`). A hypothetical external video-player consumer decoding single-tile multi-frame AV1 streams would lose inter-frame pipelining throughput (multi-tile streams still scale across `threads` via tile + sbrow filter workers). Removing `Settings::max_frame_delay` (breaking pre-1.0 API cleanup) is clean; `Decoder::drain` can either stay as a no-op/compat method for stream loops or be removed since with `n_fc == 1`, `get_picture` already flushes single-layer `cache` (`output_picture_ready(c, true)`). | Preserves multi-frame video pipelining for single-tile video streams. |

### 2.4 Recommendation

**Drop multi-frame decoding (`n_fc > 1`) as the first step (PR D0) of the `dav1d` rewrite, while keeping full intra-frame worker threading (`threads > 1`, `n_fc == 1`).**

The trade-off is strongly one-sided: Ferrisma's AVIF pipeline never uses `max_frame_delay > 1`, keeping it preserves a documented upstream deadlock on damaged input, and dropping it removes ~2,814 lines of the most synchronization-heavy raw-pointer code right before rewriting `thread_task.rs`, `decode.rs`, and `recon_tmpl.rs`.

*(If the owner instead decides to keep multi-frame decoding, PR D0 is skipped and Phase D4 below splits `thread_task.rs` + `decode.rs` + `recon` into two extra PRs to model the 2-pass staging buffers and atomic row/CDF progress barriers safely.)*

---

## 3. Phased `dav1d` rewrite roadmap

### 3.1 Architecture & guiding principles

1. **Deduplicate `b8/` and `b16/` via a generic `Pixel` trait**, matching [intra_neighbors.rs](../crates/dav1d/src/intra_neighbors.rs) (`u8` for 8-bit, `u16` for 10/12-bit, plus a `BitDepth` trait carrying `bitdepth_max`, `bpc`, and DSP function-table access). This collapses 26 files / 800 `unsafe fn`s / 33,825 lines into ~13 safe generic modules, leaving thin `extern "C"` shims only where `port-test-bridges` (checkasm) or SIMD dispatch tables still require C function pointers.
2. **Keep `src/simd/` isolated and bit-exact.** The 920 `unsafe fn`s in `src/simd/` are hand-translated `core::arch` intrinsics (ADR 0062). Do not mix scalar logic rewrites with SIMD kernel rewrites: convert the callers and DSP table boundaries to safe slice/typed interfaces first, keep SIMD dispatch behind narrowly documented `unsafe` adapters, and leave optional `fearless_simd` migrations to `ferrisma-dav1d-kernels` as independent follow-up PRs.
3. **Eliminate `platform.rs` POSIX shims once callers are safe Rust.** Replacing `pthread_mutex_t`/`pthread_cond_t`/`pthread_create` with `std::sync::{Mutex, Condvar}` and `std::thread`, and `malloc`/`alloc_aligned`/`dav1d_mem_pool` with `Vec`/aligned Rust buffers, removes 45 `unsafe fn`s from `platform.rs` and the `libc` dependency from `ferrisma-dav1d` (except any fault-injection hook kept under `#[cfg(libavif_rs_asan)]`).
4. **Drive every non-SIMD module to `#![forbid(unsafe_code)]`** as soon as its rewrite lands, matching `ferrisma-libavif`.

### 3.2 Verification gates for every `dav1d` PR

```sh
# Fast per-PR correctness & bit-exact oracle loop (run on every PR):
cargo test --release -p ferrisma-dav1d -p ferrisma-dav1d-kernels
cargo test --release -p ferrisma-libavif-oracle --test dav1d
ORACLE_CPU_MASK=0 cargo test --release -p ferrisma-libavif-oracle --test dav1d
cargo check --release -p ferrisma-dav1d --all-targets --features port-test-bridges
cargo xtask codecs --codec avif --stage pr

# Additional gates for threading / allocation / SIMD-boundary PRs:
# - ASan fault sweeps: oracle/tests/dav1d_faults.rs (via codecs/libavif-rs/tools/run_sanitizers.py)
# - Checkasm DSP parity (when touching DSP dispatch or b8/b16 signatures):
#   python3 codecs/libavif-rs/tools/check_dav1d_dsp.py --simd neon   # on ARM64
#   python3 codecs/libavif-rs/tools/check_dav1d_dsp.py --simd avx2   # on x86-64
# - Full upstream corpus (nightly or local with fetched dav1d-test-data):
#   cargo test --release -p ferrisma-libavif-oracle --test dav1d -- --include-ignored
```

### 3.3 Ordered PR slices (`D0`–`D12`)

| PR | Scope & exact files | `unsafe fn`s targeted | Depends on | Parallel group | Notes & outcome |
| --- | --- | ---: | --- | --- | --- |
| **D0** | **Decision PR: Drop multi-frame decoding (`n_fc > 1`)** — `decoder.rs`, `types.rs`, `common/{context,thread_task,decode,obu,cdf,picture,refmvs}.rs`, `b{8,16}/recon_tmpl.rs`, plus `tests/decoder.rs`, `oracle/src/av1.rs`, `oracle/tests/dav1d{,_faults}.rs`, `fuzz/` | −6 `unsafe fn`s, ~2,814 L removed | Owner decision (Section 2) | Serial gate | Removes 2-pass buffers, `out_delayed`, `drain_picture`, `reset_task_cur*`, `dav1d_read_coef_blocks_*`, and the damaged-stream deadlock. Keeps full intra-frame MT (`threads > 1`). |
| **D1** | **Pure tables & leaf utilities** — `common/{tables,dequant_tables,qm,scan,wedge,intra_edge,warpmv,ctx,pal,log,cpu}.rs` | 59 | None | **P1** | Replace `static mut` load-time init (`qm`, `wedge`, `intra_edge`) with `OnceLock` / `const` tables; pure safe Rust for `warpmv`, `scan`, `ctx`, `pal`, `log`, `cpu`. Add `#![forbid(unsafe_code)]` to each completed module. |
| **D2** | **Bitstream, entropy & coefficient readers** — `common/{getbits,msac,symbol_reader,coefs,cdf}.rs` | 40 | D1 (for `scan`/`tables`) | **P1** | Make `GetBits`, `MsacContext`, `SymbolReader`, `CdfContext` safe slice-backed structs; keep only a narrow `unsafe` bridge for ARM64/x86-64 SIMD `msac` symbol calls. |
| **D3** | **Memory, ref-counting, data & pictures** — `common/{mem,ref,data,picture}.rs` | 31 | D0 | **P1** | Replace `Dav1dRef` / `dav1d_mem_pool` / `malloc` with `Arc` + aligned `AlignedVec` buffers (preserving 64-byte alignment and ASan fault-injection hooks); `Picture` owns safe Rust planes. |
| **D4** | **OBU & header parser** — `common/obu.rs`, `types.rs` (header structs) | 16 | D2, D3 | Serial | Rewrite `dav1d_parse_obus` and `dav1d_parse_sequence_header` on safe `&[u8]` + `GetBits`; `parse_sequence_header` in `decoder.rs` becomes completely safe. |
| **D5** | **Generic scalar DSP: intra prediction & inverse transforms** — `b{8,16}/{ipred_tmpl,itx_tmpl,ipred_prepare_tmpl}.rs`, `common/itx_1d.rs` → generic `src/{ipred,itx}.rs` | 427 (`common/itx_1d` 24 + `b8` 201 + `b16` 202) | D1 | **P2** | Largest single `unsafe fn` drop! Replace 322 `itx_tmpl` + 79 `ipred_tmpl` C functions with generic safe `Pixel` implementations; keep thin `#[cfg(feature = "port-test-bridges")]` / SIMD table wrappers. |
| **D6** | **Generic scalar DSP: motion compensation** — `b{8,16}/mc_tmpl.rs` → generic `src/mc.rs` | 130 (64 + 66) | D1 | **P2** | Generic `Pixel` 8-tap, bilinear, warp, avg/w_avg/mask/blend/emu_edge/resize kernels; `#![forbid(unsafe_code)]` core with narrow C-signature adapters for checkasm. |
| **D7** | **Generic scalar DSP: loop filter, CDEF, loop restoration & film grain** — `b{8,16}/{loopfilter,lf_apply,cdef,cdef_apply,looprestoration,lr_apply,filmgrain,fg_apply}_tmpl.rs`, `common/lf_mask.rs` → generic safe modules | 206 (`lf_mask` 16 + `b8` 92 + `b16` 98) | D1, D3 | **P2** | Can be split into 2–3 sub-PRs (`loopfilter`+`lf_mask`, `cdef`+`looprestoration`, `filmgrain`) for ~500–800 LOC per review; SIMD dispatch plugs straight into safe row/plane slices. |
| **D8** | **Motion vector reference tracking** — `common/refmvs.rs` | 24 | D0, D3 | **P2** | Replace raw pointer candidate grids with safe slices/vectors (`RefMvsFrame`, `RefMvsTile`); `#![forbid(unsafe_code)]`. |
| **D9** | **Generic block reconstruction** — `b{8,16}/recon_tmpl.rs` → generic `src/recon.rs` | 61 (after D0 removes 2 `read_coef_blocks`) | D0, D2, D5, D6, D8 | Serial | Single-pass generic `Pixel` intra/inter block reconstruction and palette decoding; removes `b8/types.rs` and `b16/types.rs`. |
| **D10** | **Frame & tile decoding orchestration** — `common/decode.rs` | 73 | D0, D4, D7, D8, D9 | Serial | Split the 11,212-line monolith into focused safe modules (`frame.rs`, `tile.rs`, `block.rs`, `mode.rs`), taking typed `&mut FrameContext` / `&mut TileContext`. |
| **D11** | **Worker pool, context lifecycle & `platform.rs` retirement** — `common/{context,thread_task}.rs`, `decoder.rs`, `platform.rs`, `types.rs` | 93 (`context` 25 + `thread_task` 23 + `platform` 45) | D0, D3, D4, D10 | Serial | Replace `pthread_*` with `std::sync::{Mutex, Condvar}` + `std::thread`; single `FrameContext` task queue for tile/sbrow/fg jobs; `decoder.rs` drops all `NonNull<Dav1dContext>` raw pointers; `platform.rs` shrinks to minimal thread-naming + ASan fault hook (or `libc` removed entirely from default builds). |
| **D12** | **SIMD boundary hardening & `SAFETY:` audit** — `src/simd/{mod,cpu,arm/*,x86/*}.rs`, `intra_neighbors.rs` | Audit remaining `simd/` adapters | D5–D11 | Serial | Ensure every `simd/` call crosses a single documented `unsafe` dispatch boundary (and optionally add a `cargo xtask dav1d-unsafe` check mirroring `aom-unsafe`). |

**Parallel execution summary for `dav1d`:**
- After **D0** lands, **D1, D2, D3** form parallel wave **P1** (with D2 landing after D1's table types are stable).
- Once **D1 + D3** land, **D5, D6, D7 (3 sub-PRs), D8** form parallel wave **P2**—eliminating **~787 `unsafe fn`s** across completely disjoint DSP/refmv files.
- **D9 → D10 → D11 → D12** then execute sequentially on top of the safe building blocks, leaving **0 `unsafe fn`s** in the entire non-SIMD decoder core.

---

## 4. Phased `libaom` rewrite roadmap

`ferrisma-libaom` is ~5.6× larger than `ferrisma-dav1d` in total lines (795,301 vs 141,858) and ~4× larger in `unsafe` regions (8,521 vs 2,092 `unsafe fn`s). Unlike `dav1d`, it is already governed by a hard CI ratchet (`cargo xtask aom-unsafe`) and C-confirmed bit-exact golden outputs (ADR 0059).

### 4.1 Prerequisite & ADR 0059 ratchet mechanics

#### Prerequisite (Phase L0): Rust-only interface PR (in flight separately)
All phases below begin **after** the `libaom` Rust interface PR lands—establishing a safe Rust entry point for `ferrisma-libavif` (`src/codec_aom/`) and `oracle/tests/aom.rs`, and freeing internal structs (`AV1_COMP`, `AV1_COMMON`, `MACROBLOCK`, `MACROBLOCKD`, `YV12_BUFFER_CONFIG`) from C ABI layout constraints.

#### Working with `cargo xtask aom-unsafe`
Every PR touching `crates/aom/src` must obey `tools/unsafe-ratchet/src/record.rs`:

1. **No PR may lower the crate's exact safe share (`safe_lines / total_lines`), raise any module's `unsafe` region count, raise its undocumented-region count, remove `#![forbid(unsafe_code)]`, or add an identical copy.** Run `cargo xtask aom-unsafe --write` in every PR that improves counts.
2. **Never move `unsafe` code into a newly created file** (an unknown module starts at `0` recorded regions, so any `unsafe` region in a new file fails the ratchet unless it qualifies under `--base origin/main` identical-copy merging). Instead:
   - Extract safe rewritten logic into new `#![forbid(unsafe_code)]` modules (the proven `fast_paths.rs` pattern) while keeping thin `unsafe` shims in the existing translated file until that file reaches 0 regions and gets `#![forbid(unsafe_code)]`.
   - Or rewrite an existing file in place so its region count strictly drops.
3. **Deleting low-safe-share dead modules *helps* the ratchet.** `record.rs` allows modules to disappear from the tree; deleting any module whose safe share is below the current crate average (1.50 % today) strictly **raises** the crate's safe share and reduces total `unsafe` regions.
4. **Performance gate (ADR 0059's 2 % rule):** Any PR touching still-image encoder hot paths (`tx_search`, `rdopt`, `partition_search`, `intra_mode_search`, `av1_quantize`, `av1_fwd_txfm*`, `av1_inv_txfm*`, `encodetxb`, `bitstream`, `simd/`) must run paired `ABBA` benchmarking (`avif-aom-bench-pr.yml` / `tools/bench_aom_pr.py`) and hold whole-corpus median delta within ADR 0059's ±2.0 % threshold (with `noise_within_threshold = true`).

### 4.2 Scope decisions before full encoder rewrite (Tier 1 vs Tier 2 pruning)

Before spending dozens of PRs rewriting C code that Ferrisma may never invoke, separate **zero-behavior-change dead cleanup (Tier 1)** from **explicit owner scope decisions (Tier 2)**:

#### Tier 1: Dead C-only & unreachable cleanup (no `ferrisma-libavif` behavior change)
Safe to execute immediately after Phase L0 (verified bit-exact against `oracle/tests/aom.rs` and 68/68 C-confirmed goldens):

- Remove `c-abi` / C-vtable boilerplate no longer called after L0 (`aom/aom_codec.rs`, `aom/aom_encoder.rs`, `aom/aom_image.rs`, `av1/av1_iface_common.rs`, `generated/gen_src/aom_*_no_op.rs`, `av1/common/debugmodes.rs`).
- Remove C-only external callback plugins (`av1/encoder/external_partition.rs`, `av1/encoder/av1_ext_ratectrl.rs`) — only callable via raw C function-pointer structs (`aom_ext_part_funcs_t`, `aom_rc_funcs_t`), never wired by `ferrisma-libavif`.
- Remove unused C-only `aom_dsp/psnr.rs` / `aom_dsp/grain_table.rs` file-I/O paths if not exposed by the Rust API.
- **Immediate yield:** ~150+ `unsafe` regions and ~3,000+ `unsafe` lines eliminated with zero impact on AVIF stills, sequences, or layers.

#### Tier 2: Scope decisions requiring owner sign-off (up to **82,000+ `unsafe` lines**, ~24 % of the crate)
Each cut below is independent and requires an explicit owner decision before execution (similar to libavif's 2026-12-26 gain-map/grid-encode decision and `dav1d`'s Section 2 decision):

| Decision | Modules affected | `unsafe` regions removed | `unsafe` lines removed | Trade-off / workspace impact |
| --- | --- | ---: | ---: | --- |
| **A. Retire `ferrisma-libaom`'s AV1 decoder (`decode` feature)** | `av1/decoder/*` (8 files), `av1/av1_dx_iface.rs`, `aom/aom_decoder.rs` | **325** | **15,395** (4.5 %) | `ferrisma-dav1d` is already Ferrisma's default, SIMD-accelerated AV1 decoder. `crates/ferrisma-avif-read` currently retains `Codec::Libaom` only as a non-default reference decoder (`codec_identity_tests.rs`, ADR-0025); retiring it shifts reference cross-checking entirely to `ferrisma-libavif-oracle` (which compiles stock C `libaom`). |
| **B. Drop global motion & `fastfeat` corner detector** | `third_party/fastfeat/*` (3 files, `fast_9.rs` = 8,531 L), `aom_dsp/flow_estimation/*` (5), `aom_dsp/pyramid.rs`, `av1/encoder/global_motion*.rs` (2), `av1/common/warped_motion.rs` | **94** | **12,569** (3.7 %) | Never executed in `AOM_USAGE_ALL_INTRA` still images; only affects multi-frame AVIF sequences with global motion enabled (forces `enable_global_motion = 0` on sequences). |
| **C. Drop 2-pass video, TPL, temporal filtering, SVC, and film-grain modeling** | `firstpass.rs`, `pass2_strategy.rs`, `tpl_model.rs`, `temporal_filter.rs`, `dwt.rs`, `svc_layercontext.rs`, `av1_noise_estimate.rs`, `aom_dsp/{noise_model,noise_util,grain_table,fft}.rs` | **331** | **21,953** (6.4 %) | `ferrisma-libavif` (`src/codec_aom/encoder.rs`) is strictly 1-pass and never calls `aom_codec_enc_init` in 2-pass mode or film-grain denoising. Temporal filter / TPL only run in multi-frame `AOM_USAGE_GOOD_QUALITY` with `lag_in_frames > 0`. |
| **D. Still-image / layered-only encoder (`ALL_INTRA` + 1-pass non-lagged sequences?)** | Additionally drops `nonrd_pickmode.rs`, `nonrd_opt.rs`, `var_based_part.rs`, `aq_cyclicrefresh.rs`, `gop_structure.rs`, `lookahead.rs`, `mcomp.rs`, `motion_search_facade.rs`, `interp_search.rs`, `compound_type.rs`, `mv_prec.rs`, `encodemv.rs`, `reconinter*.rs`, `mvref_common.rs`, `obmc.rs`, `blend_a64_*`, `aom_convolve.rs` | **629** | **32,381** (9.5 %) | **Major scope cut:** only viable if `ferrisma-libavif` drops multi-frame inter-coded AVIF sequences (keeping still images; layered AVIFs still need minimal inter reference prediction). **Do not pursue unless explicitly requested.** |

**Recommended Tier 2 scope:** Adopt **Decision A** (retire `libaom`'s decoder, rely on `ferrisma-dav1d` + C `oracle`) and **Decision C's strictly unreachable 2-pass/plugin/film-grain-modeling subset** first. Evaluate **Decision B** (`fastfeat` + `flow_estimation`) only if sequence parity with global motion is not required. Keep **Decision D** out of scope so `ferrisma-libavif` continues to support full AVIF sequences and layered progressive images.

### 4.3 Verification gates for every `libaom` PR

```sh
# Mandatory on every PR touching crates/aom/src:
cargo xtask aom-unsafe --base origin/main
cargo test --release -p ferrisma-libaom
cargo test --release -p ferrisma-libavif-oracle --test aom
python3 codecs/libavif-rs/tools/check_aom_golden.py --implementation rust
cargo xtask codecs --codec avif --stage pr

# Mandatory when touching RTCD, SIMD, or encoder hot paths:
python3 codecs/libavif-rs/tools/check_aom_dispatch.py
python3 codecs/libavif-rs/tools/check_aom_simd_identity.py
cargo test --release -p ferrisma-libaom --test simd
# Paired performance check (ADR 0059 ±2.0 % rule):
# Trigger/inspect `.github/workflows/avif-aom-bench-pr.yml` or run `tools/bench_aom_pr.py`.
```

### 4.4 Ordered PR waves (`L1`–`L10`)

Each wave decomposes into 2–6 reviewable PRs (targeting ~500–2,000 lines changed per PR). Safe-share estimates below assume **Tier 1** + **Decision A** (decoder retirement); if Decision A is declined, add a parallel `L5d` wave for `av1/decoder/*` (8 files, 251 regions, 13,447 lines).

| Wave | PR slices & exact modules | Regions / `unsafe` lines addressed | Depends on | Parallelism | Safe-ratchet strategy & verification |
| --- | --- | --- | --- | --- | --- |
| **L1: Boundary, options & dead C cleanup** | **L1a:** `aom/{aom_codec,aom_encoder,aom_image,aom_integer}.rs`, `av1/av1_iface_common.rs`, `generated/gen_src/*`, `av1/common/debugmodes.rs`. **L1b:** `av1/av1_cx_iface.rs`, `av1/arg_defs.rs`, `common/args_helper.rs`. **L1c:** Tier 1 dead plugins (`external_partition.rs`, `av1_ext_ratectrl.rs`) + optional **Decision A** (`av1/decoder/*`, `av1_dx_iface.rs`, `aom_decoder.rs`). | ~615 regions, ~23,000 lines (with Decision A) | L0 (Rust interface PR) | L1a → L1b; L1c parallel | Deleting dead modules & replacing C option parsing with typed Rust enums immediately raises safe share from **1.5 % → ~4–5 %**. Retire `c-abi` if no C harness remains, or keep behind explicit gate. |
| **L2: Memory, threading, error jumps & platform** | **L2a:** `aom_mem/aom_mem.rs`, `third_party/vector/vector.rs`, `aom_ports/mem_ops.rs` (and finish forbidding `entcode.rs`, `odintrin.rs`, `arg_defs.rs`, `common_data.rs`). **L2b:** `aom_util/aom_thread.rs`, `platform.rs` (replace `pthread_*` with `std::sync`/`std::thread`). **L2c:** `jump.rs` + `aom_internal_error` migration toward `Result` at top-level encode boundaries (`aom_scale/generic/yv12{config,extend}.rs`, `av1/common/frame_buffers.rs`). | ~65 regions, ~1,650 lines | L1 | L2a, L2b parallel; L2c follows | Replaces raw `aom_calloc`/`aom_memalign`/`setjmp`-emulation and raw `pthread` sync with owned aligned Rust buffers and `std::thread`; unlocks safe ownership in `av1/common` and `av1/encoder`. |
| **L3: Entropy, bitstreams & small leaf math (`aom_dsp` core)** | **L3a:** `aom_dsp/{bitreader,bitreader_buffer,bitwriter,bitwriter_buffer,binary_codes_reader,binary_codes_writer,entdec,entenc,prob,mathutils}.rs`. **L3b:** `aom_dsp/{subtract,sse,blk_sse_sum,sum_squares,avg,quantize,fwd_txfm}.rs` (scalar `_c` implementations). **L3c:** `aom_dsp/{intrapred,loopfilter,sad,sad_av1,variance}.rs` (1,359 `unsafe` regions, 17,688 lines — mostly macro-generated size permutations!). | **1,490 regions** (17.5 % of entire crate!), ~20,400 lines | L2a | **L3a, L3b, L3c parallel** | **Huge region-count win:** `intrapred.rs` (402), `variance.rs` (572), `sad.rs` (229), `sad_av1.rs` (92), `loopfilter.rs` (64) are repetitive C size-macro expansions; collapsing each into a const-generic safe Rust function (`fn sad<const W: usize, const H: usize>(...)`) with thin RTCD wrappers cuts ~1,300+ regions and raises safe share to **~12 %**. |
| **L4: `av1/common` core (still-image & shared)** | Split into 5–6 parallel PRs: **L4a:** `common/{alloccommon,av1_common_int,blockd,quant_common,seg_common,tile_common,timing,scale,scan,filter,obu_util}.rs`. **L4b:** `common/{entropy,entropymode,entropymv,txb_common}.rs`. **L4c:** `common/{av1_txfm,av1_inv_txfm1d,av1_inv_txfm2d,idct}.rs` (6,480 L). **L4d:** `common/{reconintra,cfl,pred_common}.rs` (4,860 L, 244 regions). **L4e:** `common/{av1_loopfilter,cdef,cdef_block,restoration,resize,convolve}.rs` (9,279 L). **L4f:** `common/thread_common.rs` (1,914 L). | ~680 regions, ~27,100 lines | L2, L3a | **L4a–L4e parallel** after L2; L4f after L2b | Keep RTCD dispatch calls behind narrow typed wrappers; every pure scalar module gets `#![forbid(unsafe_code)]`. Safe share climbs to **~21 %**. |
| **L5: `av1/encoder` still-image hot paths — transforms, quant, coding & filters** | Split into 5–6 PRs: **L5a:** `encoder/{av1_fwd_txfm1d,av1_fwd_txfm2d,hybrid_fwd_txfm,av1_quantize}.rs` (6,307 L). **L5b:** `encoder/{bitstream,tokenize,encodetxb,encodemb,txb_rdopt,txb_rdopt_utils,cost,level}.rs` (10,130 L). **L5c:** `encoder/{pickcdef,picklpf,pickrst,superres_scale,extend}.rs` (5,583 L). **L5d:** `encoder/{allintra_vis,aq_variance,aq_complexity,cnn,ml,palette,hash,hash_motion,random,segmentation,context_tree,block,encoder_alloc}.rs` (7,590 L). **L5e:** `encoder/ethread.rs` (4,451 L). | ~550 regions, ~34,000 lines | L3, L4 | **L5a–L5d parallel**; L5e after L2b + L4f | Follow `fast_paths.rs` for hot loops; run paired `avif-aom-bench-pr.yml` on every PR here (especially L5a, L5b, L5d) to confirm ≤ +2.0 % regression (and zero golden drift). Safe share climbs to **~33 %**. |
| **L6: `av1/encoder` still-image core — RD search, partitioning & top-level driver** | Split into 5 focused PRs (keep decision logic close to upstream per ADR 0059): **L6a:** `encoder/{rd,rdopt_utils,model_rd,speed_features,intra_mode_search,intra_mode_search_utils}.rs` (7,979 L). **L6b:** `encoder/tx_search.rs` (6,513 L). **L6c:** `encoder/{partition_strategy,partition_search}.rs` (10,420 L). **L6d:** `encoder/rdopt.rs` (9,656 L). **L6e:** `encoder/{encodeframe,encodeframe_utils,encode_strategy,encoder_utils,encoder}.rs` (23,344 L — split `encoder.rs`'s 616 regions / 13,505 L across 3 sub-PRs by subsystem: config/init, frame pipeline, teardown/misc). | ~1,200 regions, ~58,000 lines | L5 | L6a first; **L6b, L6c** parallel; L6d → L6e | Largest encoder block. Keep exact upstream arithmetic/FP order so 68/68 C-confirmed goldens stay bit-identical; run paired benchmark on every PR. Safe share climbs to **~52 %**. |
| **L7: Sequence/inter-frame, rate-control & auxiliary encoder modules** | Whatever remains in scope after Tier 2 decisions: **L7a:** Inter/motion (`mcomp`, `motion_search_facade`, `interp_search`, `compound_type`, `mv_prec`, `encodemv`, `reconinter_enc`, `wedge_utils`, `av1/common/{mvref_common,reconinter,obmc,mv}`, `aom_dsp/{blend_a64_*,aom_convolve}`). **L7b:** Rate control & realtime (`ratectrl`, `rc_utils`, `lookahead`, `gop_structure`, `nonrd_pickmode`, `nonrd_opt`, `var_based_part`, `aq_cyclicrefresh`). **L7c:** Remaining multipass/global-motion/aux (`firstpass`, `pass2_strategy`, `tpl_model`, `temporal_filter`, `global_motion*`, `flow_estimation/*`, `fastfeat/*`, `ssim`, `noise_*`, `fft`, `dwt`) — skipped for any module pruned in Tier 2. | Up to ~990 regions, ~63,000 lines (much less with Tier 2 B/C) | L4, L6 | **L7a, L7b, L7c parallel** | Rewrites remaining non-SIMD translated C to safe Rust; after L7, **100 % of `libaom/` (non-RTCD)** is safe Rust and `#![forbid(unsafe_code)]`, pushing crate safe share to **~69–72 %**. |
| **L8: RTCD & CPU feature dispatch cleanup** | `aom_dsp/aom_dsp_rtcd.rs`, `aom_scale/aom_scale_rtcd.rs`, `av1/common/av1_rtcd.rs`, `aom_ports/x86.rs`, `simd/aom_ports/aarch64_cpudetect.rs` | 20 regions, ~4,812 lines | L3–L7 | Serial | Replace 3,865-line generated `aom_dsp_rtcd.rs` / `av1_rtcd.rs` mutable `static mut` function-pointer tables with `OnceLock`-initialized safe dispatch tables (or Rust `std::arch::is_*_feature_detected!` + `AOM_SIMD_CAPS` mask), shrinking RTCD to a few hundred safe lines + documented `SAFETY:` CPU-detect calls. Update `tools/check_aom_dispatch.py` and `tests/dispatch_scope.rs` in the same PR. |
| **L9: SIMD safety narrowing & `SAFETY:` documentation (`simd/arm` + `simd/x86`)** | Split by DSP family across ARM64 NEON (40 files, 30,435 `unsafe` L) and x86-64 (89 files, 74,051 `unsafe` L): **L9a:** `aom_dsp` intra/loopfilter/variance/sse/quantize/avg. **L9b:** `av1/common` inv_txfm/cdef/cfl/wiener/selfguided. **L9c:** `av1/encoder` fwd_txfm/quantize/encodetxb/cnn/ml/rdopt. | **2,796 regions, 104,486 `unsafe` lines** | L3–L8 (can start earlier per-family!) | **Highly parallel** (per kernel family and per arch) | **Required to reach ADR 0059's ≥ 95 % safe target.** Convert `unsafe fn` kernel bodies to safe `#[target_feature]` value-based intrinsics (Rust 1.85+ safe value intrinsics, proven in `fast_paths.rs`) operating on typed slices or isolating raw-pointer loads/stores into tiny `unsafe { ... }` blocks with explicit `SAFETY:` invariants. Note: x86 kernels printed by `tools/x86_c2r` either update the printer or transition to owned Rust kernels (retiring `x86_c2r` per-family). Gate every PR on `cargo test --release -p ferrisma-libaom --test simd`, `tools/check_aom_simd_identity.py`, and paired `bench_aom_pr.py`. |
| **L10: Final `UNSAFE.md` audit & ratchet lock** | `crates/aom/UNSAFE.md`, `crates/aom/unsafe-baseline.txt`, remaining 9 surplus copies (`aom_once`, `INIT_ARRAY`) | 0 undocumented regions | L1–L9 | Serial | Verify ≥ 95 % safe share, **0** undocumented `unsafe` regions (every remaining region has a reviewed `SAFETY:` comment and category/benchmark justification), `#![forbid(unsafe_code)]` on every zero-region module, and full deep-tier C oracle + sanitizer + Argon/dav1d corpus pass. |

### 4.5 Recommended execution order & cross-crate parallelism

`ferrisma-dav1d` and `ferrisma-libaom` have no source overlap and can proceed **in parallel** across independent contributors or tracks:

1. **Immediate next decisions & gates:**
   - Decide **`dav1d` multi-frame decoding** (Section 2 recommendation: **Drop `n_fc > 1`** → land **D0**).
   - Land **`libaom` Phase L0** (Rust interface PR) and decide **`libaom` Tier 2 scope** (Section 4.2 recommendation: **Decision A** to retire `libaom`'s decoder + **Decision C's** strictly unreachable 2-pass/plugin/grain-modeling subset).
2. **Fastest high-leverage milestones:**
   - **dav1d Track:** `D0` → parallel `D1`+`D2`+`D3` → parallel `D5`+`D6`+`D7`+`D8` (eliminates ~800 duplicated `b8`/`b16` `unsafe fn`s in one wave) → `D9` → `D10` → `D11` → `D12`.
   - **libaom Track:** `L0` → `L1` (immediate safe-share jump) → `L2`+`L3` (eliminates ~1,550 regions in leaf DSP/infra) → `L4` (`av1/common`) → `L5`+`L6` (still-image encoder core) → `L7`+`L8` → parallel `L9` SIMD narrowing (which can also start early on standalone kernel families like `quantize`, `cdef`, `cfl`, and `inv_txfm` whenever contributors want independent PRs) → `L10`.
