# Phased Rust Rewrite Plan for `ferrisma-dav1d` and `ferrisma-libaom`

Status: Active planning document for issue #743 ("Finish the move of the codecs to Rust-only code")
Baseline commit: `375162056a62ccc40844db16cce33a4245dc6c78` (2026-12-30)
Governing records: [ADR 0059](adr/0059-freeze-the-libaom-translation-and-gate-owned-code-on-golden-outputs.md), [ADR 0062](adr/0062-rebuild-dav1d-assembly-kernels-with-intrinsics.md), [ADR-0041](../../../docs/adr/0041-v1-quality-gate-equivalence-with-the-ported-original.md), [ADR-0044](../../../docs/adr/0044-no-assembly-acceleration-through-rust-intrinsics.md)

`ferrisma-libavif` and `ferrisma-sharpyuv` have already moved to safe Rust with no C interface, and `ferrisma-dav1d` retired its C interface on 2026-12-27. Two large C2Rust-translated bodies remain in issue #743:

1. **Rewriting the remaining `unsafe` code in `ferrisma-dav1d`** (including resolving whether to drop multi-frame pipelined decoding, `max_frame_delay > 1`).
2. **Rewriting the remaining `unsafe` code in `ferrisma-libaom`** after its Rust-only interface PR lands, under ADR 0059's safety ratchet (`cargo xtask aom-unsafe`) and ADR-0041's bit-exact scalar and SIMD oracle gates.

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
| Safe function-body lines | 5,227 (**1.50 %** safe share, truncated per `record.rs`) |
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

**Critical mathematical constraint for ADR 0059's 95 % safe target:** `simd/` currently holds **104,486 `unsafe` function-body lines** (**30.2 %** of all 346,329 function-body lines). Even if 100 % of `libaom/` were rewritten to safe Rust at a 1:1 line ratio, leaving `simd/` as whole-body `unsafe fn`s would cap the crate at **~69.7 % safe**. Reaching 95 % therefore requires **both** rewriting `libaom/` into safe Rust **and** narrowing `unsafe` inside `simd/` (converting `unsafe fn` bodies to safe `#[target_feature]` value-based intrinsics with narrow `unsafe` pointer/slice load-store blocks, as already demonstrated in `fast_paths.rs`).

---

## 2. `dav1d` multi-frame decoding decision analysis

Issue #743 leaves an explicit open architectural question before rewriting `ferrisma-dav1d`: **"Drop decoding several frames at once in dav1d?"**

### 2.1 Clarifying the two threading mechanisms in `dav1d`

Dropping multi-frame decoding does **not** make `ferrisma-dav1d` single-threaded:

- **Intra-frame tile & superblock-row multithreading (`n_tc > 1`, `n_fc == 1`, kept):** A single frame context (`Dav1dFrameContext`) runs tile reconstruction (`DAV1D_TASK_TYPE_TILE_RECONSTRUCTION`), loop-filter/CDEF/super-resolution/loop-restoration sbrow tasks, and delayed film-grain rows (`dav1d_task_delayed_fg`) concurrently across `settings.threads` workers. Every frame is decoded in a single pass and returned immediately.
- **Inter-frame pipelined / multi-frame decoding (`n_fc > 1`, `max_frame_delay > 1`, subject of this decision):** Decodes up to `n_fc` frames concurrently in a ring buffer (`c.fc[0..n_fc]`, `c.frame_thread.out_delayed[0..n_fc]`). Because frame `N+1` depends on frame `N`'s updated CDFs and reconstructed reference rows, `n_fc > 1` forces **2-pass decoding** (`uses_2pass = c.n_fc > 1`): Pass 1 (`TILE_ENTROPY` / `ENTROPY_PROGRESS`) parses symbols into seven per-frame heap staging buffers, and Pass 2 (`TILE_RECONSTRUCTION`) replays blocks from those buffers once reference rows reach `lowest_pixel`.

### 2.2 Single-frame wakeup/rescan preservation (`reset_task_cur*`)

Even with `n_fc == 1`, single-frame tile and filter workers still depend on waking and rescanning the pending task list when progress unblocks downstream tasks:

- `reset_task_cur` (`common/thread_task.rs:72–152`, 81 L) is called from `insert_tasks_between` (`L219`) and the worker loop (`L1206, 1744, 1773, 1820, 1850, 1863`).
- `reset_task_cur_async` (`common/thread_task.rs:154–185`, 32 L) runs after **single-frame** tile reconstruction (`L1381`), deblocking (`L1586`), and CDEF (`L1636`) so waiting workers re-check tasks whose dependencies (`tile.progress`, `deblock_progress`, `cdef` row progress) just advanced.

Therefore `D0` must **not** delete `reset_task_cur` / `reset_task_cur_async` without replacement. Instead, with `n_fc == 1`, the multi-frame ring-buffer scan (`ttd.first`, `ttd.cur`, `ttd.reset_task_cur` modulo `n_fc`) collapses into a single-frame rescan flag on the lone `FrameContext`:

1. `reset_task_cur_async` becomes an atomic store `needs_rescan.store(true, SeqCst)` before signaling `ttd.cond` (preserving wakeups after tile recon, deblock, and CDEF).
2. `reset_task_cur` under `ttd.lock` clears `needs_rescan.swap(false, SeqCst)` and resets `f.task_thread.task_cur_prev = ptr::null_mut()` so workers restart scanning from `f.task_thread.task_head`.

That collapses 113 lines of multi-frame ring-cursor arithmetic down to ~10–15 lines while keeping single-frame tile/filter wakeups intact.

### 2.3 Exact source footprint of multi-frame decoding (`n_fc > 1`)

Verified directly across `crates/dav1d/src/`:

| File | Multi-frame-only items removed outright | Multi-frame branches/state simplified | Estimated LOC removed | `unsafe fn`s removed outright |
| --- | --- | --- | ---: | ---: |
| `common/decode.rs` | — (`dav1d_decode_frame_init_cdf` stays for single-pass init, loses 2-pass/CDF-wait logic) | `decode_b` 501-line `pass == 2` replay block; `dav1d_decode_frame_init` 292 lines of 7 staging-buffer allocations (`frame_thread.b`, `cbi`, `cf`, `pal`, `pal_idx`, `tile_start_off`, `lowest_pixel_mem`); `dav1d_submit_frame` `out_delayed` ring drain & async `dav1d_task_frame_init` dispatch; `decode_sb`/`setup_tile`/`dav1d_decode_tile_sbrow` 2-pass branches | **~1,001** (exact lines inside `n_fc > 1` / `pass == 1\|2` / `pass != 0` blocks) | 0 (11 functions drastically simplified) |
| `b8/recon_tmpl.rs` | `dav1d_read_coef_blocks_8bpc` (294 L) | `pass != 0` / `pass == 1` / `pass == 2` staging-buffer branches across `read_coef_tree`, `dav1d_recon_b_intra_8bpc`, `dav1d_recon_b_inter_8bpc`, palette helpers (163 L) | **457** | **1** |
| `b16/recon_tmpl.rs` | `dav1d_read_coef_blocks_16bpc` (294 L) | Identical 2-pass staging-buffer branches in 16-bit copy (163 L) | **457** | **1** |
| `common/thread_task.rs` | `dav1d_task_frame_init` (L582–592, 11 L), `abort_frame` (L759–790, 32 L — called only from `INIT` L1278 and `INIT_CDF` L1331) | `DAV1D_TASK_TYPE_INIT` + `INIT_CDF` arms (88 L, both assert `n_fc > 1`), `ENTROPY_PROGRESS` arm (88 L), `check_tile` `frame_mt` & `lowest_pixel` ref-row wait (67 L), `TILE_ENTROPY` scheduling, 2-pass task allocation, ring-buffer `first`/`cur` wrap loop (~140 L), plus `reset_task_cur` / `reset_task_cur_async` collapsed from 113 L to ~15 L (~98 L net) | **~524** | **2** |
| `common/obu.rs` | — | `show_existing_frame` `else` (`n_fc > 1`) `out_delayed` ring drain and ref copy (L2805–2938) | **134** | 0 |
| `common/context.rs` | `drain_picture` (L321–379, 59 L) | `thread_counts` delay logic, `out_delayed` alloc/flush/free, `free_frame` 7 staging-buffer frees, `get_picture` `n_fc > 1` branch | **~112** | **1** |
| `types.rs` | `Dav1dContext_frame_thread`, `DAV1D_TASK_TYPE_{INIT,INIT_CDF,TILE_ENTROPY,ENTROPY_PROGRESS}`, `lowest_pixel_mem*`, 7 `Dav1dFrameContext_frame_thread` buffer fields | `Dav1dContext.fc` becomes single owned frame context instead of `*mut` array; `Dav1dTaskContext.frame_thread.pass` and `TaskThreadData.{first,cur,reset_task_cur}` replaced by single-frame `needs_rescan` | **~85** | 0 |
| `common/cdf.rs` | `have_frame_mt` condvar/progress alloc in `dav1d_cdf_thread_alloc` | Cross-frame atomic CDF progress signaling removed (`CdfThreadContext` needs no atomic `progress`) | **~20** | 0 |
| `common/picture.rs` | `n_fc > 1` `progress` atomic array allocation in `dav1d_thread_picture_alloc` | `Dav1dThreadPicture` loses cross-frame row-progress atomics (`FRAME_ERROR` sentinel) | **~15** | 0 |
| `common/refmvs.rs` | `pass == 2` branch in `dav1d_refmvs_tile_sbrow_init` | Single-pass refmv initialization only | **~8** | 0 |
| `decoder.rs` | `Settings::max_frame_delay` (or clamp/ignore) | Removes deadlock caveat doc comment; `Decoder::drain()` either preserved as an alias for `Decoder::picture()` (so callers that call `drain()` immediately after `send()` continue to work unchanged) or retired in a coordinated API cleanup | **~15** | 0 |
| **Total direct reduction** | **5 entire `unsafe fn`s + 4 task states + 8 heap allocations** | **11 `src/` files simplified; 2-pass architecture eliminated** | **~2,828 lines** | **5 `unsafe fn`s** |

### 2.4 Drop vs Keep comparison

| Criterion | Drop multi-frame decoding (`n_fc == 1` always) | Keep multi-frame decoding (`n_fc >= 1`) |
| --- | --- | --- |
| **Direct code & memory reduction** | Deletes ~2,828 lines, 5 entire `unsafe fn`s (`drain_picture`, `dav1d_task_frame_init`, `abort_frame`, `dav1d_read_coef_blocks_{8,16}bpc`), 4 task-scheduler states, and 8 per-frame/context heap buffers (`b`, `cbi`, `cf`, `pal`, `pal_idx`, `tile_start_off`, `lowest_pixel_mem`, `out_delayed`). | Retains all 2-pass staging buffers, dual `pass == 1`/`pass == 2` code paths in `decode.rs` and `recon_tmpl.rs`, and the multi-frame ring scheduler. |
| **Impact on the safe-Rust rewrite** | **Massive.** Eliminates the hardest shared-mutable-state invariants in the crate: lock-free multi-frame `reset_task_cur` ring cursor, cross-frame atomic row-progress waits (`lowest_pixel` / `sr_cur.progress`), cross-frame CDF progress waits, and passing raw pointers to 7 interleaved per-frame staging arrays between Pass 1 and Pass 2. `Dav1dContext` owns a single `FrameContext` instead of an indexed pool. | Every PR rewriting `decode.rs`, `recon_tmpl.rs`, `thread_task.rs`, `cdf.rs`, `picture.rs`, and `obu.rs` must design safe Rust synchronization for two-pass staging buffers and inter-frame progress barriers, roughly doubling review complexity and risk of regressions. |
| **Deadlock & soundness profile** | **Eliminates a known hang and race class.** Today `decoder.rs` documents that with `max_frame_delay > 1` *"a damaged stream can block the decoder forever. The original has the same problem"* (ADR 0059, 2026-12-27), and `oracle/src/av1.rs` must suppress error-code identity (`any_error`) for `n_fc > 1` due to `EINVAL`/`ENOMEM` thread races. Also removes the damaged-stream hazard where frame `N+1` reads an unwritten frame `N` buffer. | Keeps the upstream deadlock hazard on malformed streams unless we redesign dav1d's scheduler beyond upstream, and keeps non-deterministic error codes on damaged multi-frame streams. |
| **Workspace consumer impact** | **Zero production impact.** `ferrisma-libavif` (`src/codec_dav1d.rs:69`) hardcodes `max_frame_delay: 1` for both stills and sequences; `ferrisma-avif-read` explicitly documents single-frame tile/filter threading (`max_frame_delay = 1`). Only internal tests/fuzzers (`platform.rs:936–961`, `crates/dav1d/tests/decoder.rs`, `oracle/src/av1.rs`, `oracle/tests/dav1d{,_faults}.rs`, `fuzz/src/lib.rs:63`) set `max_frame_delay > 1`; they update to test multi-threaded `threads > 1` with single-frame tile/filter MT. | No test updates needed. |
| **External crates.io consumer impact** | `ferrisma-dav1d` is pre-1.0 (`0.5.0`). A hypothetical external video-player consumer decoding single-tile multi-frame AV1 streams would lose inter-frame pipelining throughput (multi-tile streams still scale across `threads` via tile + sbrow filter workers). Removing `Settings::max_frame_delay` is a clean pre-1.0 simplification; keeping `Decoder::drain()` as a thin alias for `Decoder::picture()` avoids breaking callers that call `drain()` immediately after `send()` (such as `platform.rs:943` and `fuzz/src/lib.rs`). | Preserves multi-frame video pipelining for single-tile video streams. |

### 2.5 Recommendation

**Drop multi-frame decoding (`n_fc > 1`) as the first step (PR D0) of the `dav1d` rewrite, while keeping full intra-frame worker threading (`threads > 1`, `n_fc == 1`) and preserving `Decoder::drain()` as an alias for `Decoder::picture()` if kept.**

The trade-off is strongly one-sided: Ferrisma's AVIF pipeline never uses `max_frame_delay > 1`, keeping it preserves a documented upstream deadlock on damaged input, and dropping it removes ~2,828 lines of the most synchronization-heavy raw-pointer code right before rewriting `thread_task.rs`, `decode.rs`, and `recon_tmpl.rs`.

*(If the owner instead decides to keep multi-frame decoding, PR D0 is skipped and Phase D9–D11 below splits `thread_task.rs` + `decode.rs` + `recon` into two extra PRs to model the 2-pass staging buffers and atomic row/CDF progress barriers safely.)*

---

## 3. Phased `dav1d` rewrite roadmap

### 3.1 Architecture & guiding principles

1. **Deduplicate `b8/` and `b16/` via a generic `Pixel` trait**, matching [intra_neighbors.rs](../crates/dav1d/src/intra_neighbors.rs) (`u8` for 8-bit, `u16` for 10/12-bit, plus a `BitDepth` trait carrying `bitdepth_max`, `bpc`, and DSP function-table access). This collapses 26 files / 800 `unsafe fn`s / 33,825 lines into ~13 safe generic modules, leaving thin `extern "C"` shims only where `port-test-bridges` (checkasm) or SIMD dispatch tables still require C function pointers.
2. **Keep `src/simd/` isolated and bit-exact.** The 920 `unsafe fn`s in `src/simd/` are hand-translated `core::arch` intrinsics (ADR 0062). Do not mix scalar logic rewrites with SIMD kernel rewrites: convert the callers and DSP table boundaries to safe slice/typed interfaces first, keep SIMD dispatch behind narrowly documented `unsafe` adapters, and leave optional `fearless_simd` migrations to `ferrisma-dav1d-kernels` as independent follow-up PRs.
3. **Eliminate `platform.rs` POSIX shims once callers are safe Rust.** Replacing `pthread_mutex_t`/`pthread_cond_t`/`pthread_create` with `std::sync::{Mutex, Condvar}` and `std::thread`, and `malloc`/`alloc_aligned`/`dav1d_mem_pool` with `Vec`/aligned Rust buffers, removes 45 `unsafe fn`s from `platform.rs` and narrows `libc` in `ferrisma-dav1d` to `SharedMutex`'s zero-allocation Unix `pthread_mutex_t`, aligned/fallible C allocations, Linux `sched_getaffinity`, and errno constants. Note (D11): when `threads > 1`, `open` allocates via `std::thread::Builder::spawn` and (on macOS) lazy `std::sync::{Mutex, Condvar}` initialization, trading Unix `pthread_create` allocator-OOM error returns for process abort on `libstd` OOM (matching `dav1d`'s previous Windows behavior), while OS thread-creation errors (`EAGAIN`/`ENOMEM`), single-threaded `open`, and all `dav1d` decode-path allocations remain fallible.
4. **Drive every non-SIMD module to `#![forbid(unsafe_code)]`** as soon as its rewrite lands, matching `ferrisma-libavif`.

### 3.2 Verification gates for every `dav1d` PR (ADR-0041 scalar & SIMD equivalence)

```sh
# Fast per-PR correctness & scalar bit-exact oracle loop (run on every PR):
cargo test --release -p ferrisma-dav1d -p ferrisma-dav1d-kernels
cargo test --release -p ferrisma-libavif-oracle --test dav1d
# True scalar-vs-scalar gate (ADR-0041): `--cfg dav1d_portable` is required so
# MSAC symbol decoding also runs on its portable scalar path (`ORACLE_CPU_MASK=0`
# alone leaves MSAC SIMD enabled):
RUSTFLAGS='--cfg dav1d_portable' ORACLE_CPU_MASK=0 \
  cargo test --locked --release -p ferrisma-libavif-oracle --test dav1d
cargo check --release -p ferrisma-dav1d --all-targets --features port-test-bridges
cargo xtask codecs --codec avif --stage pr

# SIMD-vs-original-assembly gate (ADR-0041 / `.github/workflows/avif-dav1d.yml`;
# original assembly stays confined to the external C oracle, never linked into
# the Rust crate per ADR-0044). On a fresh checkout, fetch dav1d test inputs
# and checkasm first:
python3 codecs/libavif-rs/tools/import_dav1d.py --fetch
python3 codecs/libavif-rs/tools/build_dav1d.py --asm
ORACLE_DAV1D="$PWD/codecs/libavif-rs/build/dav1d-asm-release/src/libdav1d.a" \
  cargo test --locked --release -p ferrisma-libavif-oracle --test dav1d -- --include-ignored
# Per-kernel checkasm parity (when touching DSP dispatch or b8/b16 signatures):
python3 codecs/libavif-rs/tools/check_dav1d_dsp.py --simd neon   # on ARM64
python3 codecs/libavif-rs/tools/check_dav1d_dsp.py --simd avx2   # on x86-64

# Additional gates for threading / allocation PRs (including D0 and D11):
# - ASan fault sweeps: oracle/tests/dav1d_faults.rs (via codecs/libavif-rs/tools/run_sanitizers.py)
# - Debug assertions oracle run:
#   cargo test --locked --release -p ferrisma-libavif-oracle --test dav1d \
#     --config profile.release.package.ferrisma-dav1d.debug-assertions=true -- --include-ignored
# - D0-specific regression gate: add dedicated multi-tile (`tile_cols > 1`, `tile_rows > 1`)
#   and multi-superblock-row tests at `threads = 2, 4, 8` with deblocking, CDEF, loop
#   restoration, and film grain enabled to verify the single-frame `needs_rescan` wakeup
#   never stalls or diverges from single-threaded decoding.
```

### 3.3 Ordered PR slices (`D0`–`D12`)

Every non-SIMD `unsafe fn` in `crates/dav1d/src/` (1,172 total) is accounted for exactly once below: **5** removed outright in `D0`, plus **1,167** rewritten/audited across `D1`–`D12` (`44 + 47 + 31 + 16 + 427 + 130 + 220 + 24 + 61 + 73 + 90 + 4 = 1,167`).

| PR | Scope & exact files | `unsafe fn`s targeted | Depends on | Parallel group | Notes & outcome |
| --- | --- | ---: | --- | --- | --- |
| **D0** | **Decision PR: Drop multi-frame decoding (`n_fc > 1`)** — `decoder.rs`, `types.rs`, `platform.rs` (`L936–961` test fixture), `common/{context,thread_task,decode,obu,cdf,picture,refmvs}.rs`, `b{8,16}/recon_tmpl.rs`, plus `tests/decoder.rs`, `oracle/src/av1.rs`, `oracle/tests/dav1d{,_faults}.rs`, `fuzz/src/lib.rs` (`L63`) | **−5** `unsafe fn`s removed outright (~2,828 L removed) | Owner decision (Section 2) | Serial gate | Removes 2-pass staging buffers, `out_delayed`, `drain_picture`, `dav1d_task_frame_init`, `abort_frame`, `dav1d_read_coef_blocks_{8,16}bpc`, and the damaged-stream deadlock. Replaces `reset_task_cur*` ring scan with single-frame `needs_rescan` wakeup; preserves `Decoder::drain()` as an alias for `picture()` if retained. Verified with multi-tile and multi-sbrow MT regression tests. |
| **D1** | **Pure tables & leaf utilities** — `common/{tables,dequant_tables,qm,scan,wedge,intra_edge,warpmv,ctx,pal,log,cpu}.rs` | **44** | None | **P1** | Replace `static mut` load-time init (`qm`, `wedge`, `intra_edge`) with `OnceLock` / `const` tables; pure safe Rust for `warpmv` (15), `wedge` (10), `ctx` (6), `scan` (4), `intra_edge` (4), `pal` (2), `qm` (1), `log` (1), `cpu` (1). Add `#![forbid(unsafe_code)]` to each completed module. |
| **D2** | **Bitstream, entropy & coefficient readers** — `common/{getbits,msac,symbol_reader,coefs,cdf}.rs` | **47** | D1 (for `scan`/`tables`) | **P1** | Safe slice-backed `GetBits` (13), `MsacContext` (12), `coefs` (9), `CdfContext` (7), `SymbolReader` (6); keep only a narrow `unsafe` bridge for ARM64/x86-64 SIMD `msac` symbol calls. |
| **D3** | **Memory, ref-counting, data & pictures** — `common/{mem,ref,data,picture}.rs` | **31** | D0 | **P1** | Replace `Dav1dRef` / `dav1d_mem_pool` / `malloc` with `Arc` + aligned `AlignedVec` buffers (`picture` 17, `ref` 7, `mem` 5, `data` 2), preserving 64-byte alignment and ASan fault-injection hooks; `Picture` owns safe Rust planes. |
| **D4** | **OBU & header parser** — `common/obu.rs`, `types.rs` (header structs) | **16** | D2, D3 | Serial (runs in parallel with P2) | Rewrite `dav1d_parse_obus` and `dav1d_parse_sequence_header` on safe `&[u8]` + `GetBits`; `parse_sequence_header` in `decoder.rs` becomes completely safe. Must finish before `D10`. |
| **D5** | **Generic scalar DSP: intra prediction & inverse transforms** — `b{8,16}/{ipred_tmpl,itx_tmpl,ipred_prepare_tmpl}.rs`, `common/itx_1d.rs` → generic `src/{ipred,itx}.rs` | **427** (`common/itx_1d` 24 + `b8` 201 + `b16` 202) | D1 | **P2** | Largest single `unsafe fn` drop! Replace 322 `itx_tmpl` + 79 `ipred_tmpl` + 2 `ipred_prepare_tmpl` C functions with generic safe `Pixel` implementations; keep thin `#[cfg(feature = "port-test-bridges")]` / SIMD table wrappers. |
| **D6** | **Generic scalar DSP: motion compensation** — `b{8,16}/mc_tmpl.rs` → generic `src/mc.rs` | **130** (`b8` 64 + `b16` 66) | D1 | **P2** | Generic `Pixel` 8-tap, bilinear, warp, avg/w_avg/mask/blend/emu_edge/resize kernels; `#![forbid(unsafe_code)]` core with narrow C-signature adapters for checkasm. |
| **D7** | **Generic scalar DSP: loop filter, CDEF, loop restoration & film grain** — `b{8,16}/{loopfilter,lf_apply,cdef,cdef_apply,looprestoration,lr_apply,filmgrain,fg_apply}_tmpl.rs`, `common/lf_mask.rs` → generic safe modules | **220** (`lf_mask` 16 + `b8` 98 + `b16` 106) | D1, D3 | **P2** | Split into 3 reviewable sub-PRs (`loopfilter`+`lf_mask`, `cdef`+`looprestoration`, `filmgrain`) for ~500–800 LOC per PR; SIMD dispatch plugs straight into safe row/plane slices. |
| **D8** | **Motion vector reference tracking** — `common/refmvs.rs` | **24** | D0, D3 | **P2** | Replace raw pointer candidate grids with safe slices/vectors (`RefMvsFrame`, `RefMvsTile`); `#![forbid(unsafe_code)]`. |
| **D9** | **Generic block reconstruction** — `b{8,16}/recon_tmpl.rs` → generic `src/recon.rs` | **61** (63 baseline − 2 `read_coef_blocks` from D0) | D0, D2, D5, D6, D8 | Serial | Single-pass generic `Pixel` intra/inter block reconstruction and palette decoding; removes `b8/types.rs` and `b16/types.rs`. |
| **D10** | **Frame & tile decoding orchestration** — `common/decode.rs` | **73** | D0, D4, D7, D8, D9 | Serial | Split the 11,212-line monolith into focused safe modules (`frame.rs`, `tile.rs`, `block.rs`, `mode.rs`), taking typed `&mut FrameContext` / `&mut TileContext`. |
| **D11** | **Worker pool, context lifecycle & `platform.rs` retirement** — `common/{context,thread_task}.rs`, `decoder.rs`, `platform.rs`, `types.rs` | **90** (`context` 24 + `thread_task` 21 after D0 + `platform` 45) | D0, D3, D4, D10 | Serial | Replace `pthread_*` with `std::sync::{Mutex, Condvar}` + `std::thread` (when `threads > 1`, trading Unix `pthread_create` allocator-OOM error returns for `libstd` abort on `std::thread::Builder::spawn` and macOS lazy `Mutex`/`Condvar` allocations, matching `dav1d`'s previous Windows behavior); single `FrameContext` task queue for tile/sbrow/fg jobs; `decoder.rs` drops all `NonNull<Dav1dContext>` raw pointers (`#![forbid(unsafe_code)]`); `platform.rs` retires all `pthread_*`, `realloc`, `assertion`, and `atomic_*` shims. |
| **D12** | **SIMD boundary hardening & `SAFETY:` audit** — `src/simd/{mod,cpu,arm/*,arm64/*,x86/*,x86_64/*}.rs`, `intra_neighbors.rs`, non-SIMD audit, `dav1d_dispatch_test.py` | **4** (`intra_neighbors.rs`) + audit all non-SIMD & `simd/` boundaries | D5–D11 | Serial | Rewrites `intra_neighbors.rs` (4 `unsafe fn`s → 0) and marks `b{8,16}/types.rs` `#![forbid(unsafe_code)]` (43 non-SIMD modules under `#![forbid(unsafe_code)]`); enforces `#![warn(unsafe_op_in_unsafe_fn)]` + `#![deny(clippy::undocumented_unsafe_blocks)]` + `# Safety` docs across every remaining non-SIMD shim and `simd/{cpu,arm/*,x86/*}` dispatch entry point; enforces `f <= 32768` / `cdf[0] <= 32768` in `dav1d_msac_decode_bool*`; locks the safe module set and safety documentation in `tests/ports/dav1d_dispatch_test.py`. |

**Parallel execution summary for `dav1d`:**
- After **D0** lands, **D1, D2, D3** form parallel wave **P1** (with `D2` landing once `D1`'s table types are stable).
- Once **D2 + D3** land, **D4** (OBU/header parser) runs alongside parallel wave **P2** (**D5, D6, D7 [3 sub-PRs], D8** — eliminating **801 `unsafe fn`s**, including **737** duplicated `b8/`+`b16/` template functions, across disjoint DSP/refmv files).
- **D9 → D10** (after `D4` and `D9`) **→ D11 → D12** then execute sequentially, leaving **0 `unsafe fn`s** in the entire non-SIMD decoder core.

---

## 4. Phased `libaom` rewrite roadmap

`ferrisma-libaom` is ~5.6× larger than `ferrisma-dav1d` in total lines (795,301 vs 141,858) and ~4× larger in `unsafe` regions (8,521 vs 2,092 `unsafe fn`s). Unlike `dav1d`, it is already governed by a hard CI ratchet (`cargo xtask aom-unsafe`), C-confirmed bit-exact golden outputs (ADR 0059), and ADR-0041's scalar + SIMD original-reference gates.

### 4.1 Prerequisite & ADR 0059 ratchet mechanics

#### Prerequisite (Phase L0): Rust-only interface PR (in flight separately)
All phases below begin **after** the `libaom` Rust interface PR lands—establishing a safe Rust entry point for `ferrisma-libavif` (`src/codec_aom/`) and `oracle/tests/aom.rs`, and freeing internal structs (`AV1_COMP`, `AV1_COMMON`, `MACROBLOCK`, `MACROBLOCKD`, `YV12_BUFFER_CONFIG`) from C ABI layout constraints.

#### Working with `cargo xtask aom-unsafe`
Every PR touching `crates/aom/src` must obey `tools/unsafe-ratchet/src/record.rs` and ADR 0059:

1. **Ratchet invariants:** No PR may lower the crate's exact safe share (`safe_lines / total_lines`), raise any module's `unsafe` region count, raise its undocumented-region count, remove `#![forbid(unsafe_code)]`, or add an identical copy of a function or table. Run `cargo xtask aom-unsafe --write` in every PR that improves counts.
2. **Moving code without violating the ratchet:** An unknown module starts at `0` recorded regions, so moving `unsafe` code into a new file fails unless it qualifies under **ADR 0059's identical-copy merge exception** (`cargo xtask aom-unsafe --write --base origin/main`): a function may move to another module (and safe share may dip with removed safe copies) **only** when identical copies disappear, the crate has strictly fewer total `unsafe` regions afterward, and every region that had a `SAFETY:` comment preserves one in the surviving copy. Otherwise:
   - Extract safe rewritten logic into new `#![forbid(unsafe_code)]` modules (the proven `fast_paths.rs` pattern) while keeping thin `unsafe` shims in the existing translated file until that file reaches 0 regions and gets `#![forbid(unsafe_code)]`; or
   - Rewrite an existing file in place so its region count strictly drops.
3. **Deleting low-safe-share dead modules *helps* the ratchet.** `record.rs` allows modules to disappear from the tree; deleting any module whose safe share is below the current crate average (1.50 % today) strictly **raises** the crate's safe share and reduces total `unsafe` regions.
4. **ADR 0059's 2 % performance rule (justification for *retaining* `unsafe`):** Under ADR 0059, `unsafe` may be retained as a measured exception only when the safe replacement **slows** the paired whole-corpus golden benchmark (`avif-aom-bench-pr.yml` / `tools/bench_aom_pr.py`, `noise_within_threshold = true`) by **more than 2.0 %** on hosted x86-64 or quiet-host ARM64. Speedups (negative deltas, including > 2 % faster) are always welcomed; any safe replacement that slows the corpus by ≤ 2.0 % is accepted without a measured `unsafe` exception.

### 4.2 Scope decisions vs ADR-0041 O2 (Tier 1 vs Tier 2 pruning)

Engine [ADR-0041 O2](../../../docs/adr/0041-v1-quality-gate-equivalence-with-the-ported-original.md#owner-decisions-of-2026-11-15) (owner decision of 2026-11-15) explicitly states:

> **O2. libaom's video-only code.** Kept; nothing is removed. The owner's reason: animated AVIF may be wanted later, and it needs exactly this code.

Accordingly, **the default rewrite roadmap retains and rewrites all video/sequence modules** (`L7a`–`L7c`). Any pruning beyond strictly dead C-only hooks requires an explicit owner decision amending ADR-0041 O2 (or ADR-0025 for `decode`). We also separate **whole-module removals** from **shared or option-reachable modules** so no supported behavior is broken silently:

#### Tier 1: Dead C-only & unreachable cleanup (no `ferrisma-libavif` behavior change)
All figures below are exact whole-module sums from [UNSAFE.md](../crates/aom/UNSAFE.md):

- **Strictly dead / C-callback-only modules (5 whole modules: `17` regions, `398` `unsafe` lines, `0` safe lines):**
  `av1/encoder/external_partition.rs` (5 / 107), `av1/encoder/av1_ext_ratectrl.rs` (10 / 250 — only callable via raw C function-pointer structs never wired by `ferrisma-libavif`), `av1/common/debugmodes.rs` (2 / 41), `generated/gen_src/aom_av1_no_op.rs` (0 / 0), `generated/gen_src/aom_dsp_no_op.rs` (0 / 0).
- **C-vtable shims superseded by Phase L0 (4 whole modules: `46` regions, `1,003` `unsafe` lines, `55` safe lines):**
  `aom/src/aom_codec.rs` (16 / 137), `aom/src/aom_encoder.rs` (10 / 240), `aom/src/aom_image.rs` (18 / 502), `av1/av1_iface_common.rs` (2 / 124).
- **Combined Tier 1 whole-module upper bound:** **9 modules, `63` `unsafe` regions, `1,401` `unsafe` lines** (`55` safe lines). *(Any further removal of unreachable C-only functions inside retained files like `av1_cx_iface.rs` or `encoder.rs` is partial-file deletion accounted for in `L1b`/`L6`.)*
- **Explicitly excluded from Tier 1 (reachable today):**
  - `aom_dsp/psnr.rs` (27 / 700) is **not** dead: its SSE helpers are called by `picklpf.rs:135, 449` (`aom_get_sse_plane`) and `pickrst.rs:138–143` (`aom_get_{y,u,v}_sse_part`, `aom_highbd_get_{y,u,v}_sse_part`); it is retained and rewritten in `L3b`.
  - `aom_dsp/grain_table.rs` (7 / 553), `noise_model.rs` (54 / 2,498), `noise_util.rs` (8 / 253), and `fft.rs` (25 / 1,941) are reachable through `safe.rs:1493` (`set_codec_specific_option` passing `denoise-noise-level` / `film-grain-table`), and `encoder.rs:17431–17464` runs `av1_estimate_noise_level` + `apply_denoise_2d` even in `ALLINTRA` mode.

#### Tier 2: Optional scope cuts (each requires an explicit owner decision amending ADR-0041 O2 / ADR-0025)
All counts below are exact whole-module sums from [UNSAFE.md](../crates/aom/UNSAFE.md), with shared modules explicitly separated out:

| Decision | Exact whole modules (and shared-module exclusions) | `unsafe` regions | `unsafe` lines | Safe lines | Trade-off / reachability note |
| --- | --- | ---: | ---: | ---: | --- |
| **A. Retire `ferrisma-libaom`'s AV1 decoder (`decode` feature)** | 10 modules: `av1/decoder/{decodeframe,decodemv,decoder,decodetxb,detokenize,grain_synthesis,obu,types}.rs`, `av1/av1_dx_iface.rs`, `aom/aom_decoder.rs` | **325** | **15,395** (4.5 %) | 46 | `ferrisma-dav1d` is already Ferrisma's default, SIMD-accelerated AV1 decoder. `crates/ferrisma-avif-read` retains `Codec::Libaom` only as a non-default reference decoder (`codec_identity_tests.rs`, ADR-0025); retiring it shifts reference cross-checking entirely to `ferrisma-libavif-oracle` (which builds stock C `libaom`). |
| **B. Drop global motion & `fastfeat` (requires amending ADR-0041 O2)** | 11 modules: `third_party/fastfeat/{fast,fast_9,nonmax}.rs`, `aom_dsp/flow_estimation/{corner_detect,corner_match,disflow,flow_estimation,ransac}.rs`, `aom_dsp/pyramid.rs`, `av1/encoder/{global_motion,global_motion_facade}.rs`. **Excludes** `av1/common/warped_motion.rs` (13 / 773), which also serves local warped motion prediction and AV1 decoding! | **81** | **11,796** (3.5 %) | 24 | Never executed in `AOM_USAGE_ALL_INTRA` stills; only affects multi-frame AVIF sequences with global motion enabled. |
| **C. Drop 2-pass video, TPL, temporal filter, SVC & grain modeling (requires amending ADR-0041 O2 & option surface)** | **11 modules total (`335` / `18,935`):** split cleanly into **(C1) 1 pure video-only whole module** (`svc_layercontext.rs`: **20 / 792**, 0 safe), **(C2) 4 modules shared with 1-pass init/strategy** (`pass2_strategy.rs` [82 / 4,727], `tpl_model.rs` [50 / 3,733], `av1_noise_estimate.rs` [4 / 254], `firstpass.rs` [45 / 1,802]: **181 / 10,516**, 140 safe), and **(C3) 6 option-reachable / ALLINTRA-reachable grain, denoise & wavelet modules** (`noise_model.rs` [54 / 2,498], `noise_util.rs` [8 / 253], `grain_table.rs` [7 / 553], `fft.rs` [25 / 1,941], `temporal_filter.rs` [33 / 2,177], `dwt.rs` [7 / 205]: **134 / 7,627**, 19 safe). | **20** pure (`335` incl. C2+C3) | **792** pure (0.2 %) (`18,935` incl. C2+C3) | 0 (`159`) | **Reachability caveats:** single-pass encoding calls `av1_get_second_pass_params` in `pass2_strategy.rs` (`encode_strategy.rs:1453–1464`), `av1_setup_tpl_buffers` in `tpl_model.rs` (`encode_strategy.rs:1442`), `av1_noise_estimate_init` in `av1_noise_estimate.rs` (`encoder.rs:12798`), and `firstpass.rs` during encoder init/teardown (`av1_cx_iface.rs:3780, 3788, 3975` `av1_twopass_zero_stats`; `encoder.rs:11312` `av1_free_firstpass_data`), so only unreachable video-only functions inside C2 could be pruned without refactoring 1-pass call sites; C3 is reachable via `safe.rs:1493` (`denoise-noise-level`, `film-grain-table`, `deltaq-mode=2`), `encoder.rs:17431–17464` in `ALLINTRA` (including `av1_estimate_noise_level` in `temporal_filter.rs:2251`, called at `encoder.rs:17437`), and lossy `ALLINTRA` `deltaq-mode=2` (`encodeframe.rs:1031–1034` `av1_block_wavelet_energy_level` → `aq_variance.rs:153` `av1_haar_ac_sad_mxn_uint8_input` in `dwt.rs`). |
| **D. Drop inter-frame / realtime sequence modules (requires amending ADR-0041 O2)** | **7 pure inter-frame whole modules (`D1`):** `av1/encoder/{interp_search,compound_type,wedge_utils}.rs`, `av1/common/obmc.rs`, `aom_dsp/{blend_a64_hmask,blend_a64_mask,blend_a64_vmask}.rs` (**63 / 4,610**, 6 safe). **Excludes 14 shared / ALLINTRA-reachable modules (`D2`, 418 / 25,000, 165 safe):** `lookahead.rs` (9 / 337 — 1-pass `av1_lookahead_push` at `encoder.rs:17472`), `gop_structure.rs` (17 / 1,089 — 1-pass GOP structure at `pass2_strategy.rs:2832, 3247`), `aq_cyclicrefresh.rs` (18 / 732 — compressor init/teardown at `encoder.rs:11191, 11253, 13976`), `mv_prec.rs` (12 / 530 — `av1_set_high_precision_mv` at `encoder.rs:13152, 17738`), `nonrd_pickmode.rs` (53 / 5,130 — `ALLINTRA` speed ≥ 8 at `speed_features.rs:847–848` and `partition_search.rs:978, 3087–3088`), `nonrd_opt.rs` (16 / 1,205 — intra estimation helpers at `nonrd_pickmode.rs:3464, 3575`), `var_based_part.rs` (33 / 2,497 — `ALLINTRA` speed ≥ 7 at `speed_features.rs:839–841` and `encodeframe.rs:1362, 1676`), `motion_search_facade.rs` (15 / 1,977 — IntraBC search helpers at `rdopt.rs:6167–6169`), `mcomp.rs` (97 / 5,424 — IntraBC search at `rdopt.rs:6266–6276`), `mvref_common.rs` (41 / 2,188 — IntraBC `av1_find_mv_refs` at `rdopt.rs:6044`), `reconinter_enc.rs` (28 / 1,496 — IntraBC `av1_enc_build_inter_predictor` at `rdopt.rs:6335`), `encodemv.rs` (12 / 473 — IntraBC displacement vectors at `bitstream.rs:2269`), `reconinter.rs` (51 / 1,721 — destination planes at `partition_search.rs:846`), and `aom_convolve.rs` (16 / 201 — reconstruction buffer copies at `tx_search.rs:10679, 10689`). *(All 21 modules = 481 / 29,610.)* | **63** pure (`481` incl. D2) | **4,610** pure (1.4 %) (`29,610` incl. D2) | 6 (`171`) | **Major scope cut:** only viable if `ferrisma-libavif` drops multi-frame inter-coded AVIF sequences, and even then `D2`'s 1-pass init/lookahead/GOP, `ALLINTRA` fast speeds (≥ 7/8), IntraBC, partition-search, and transform-search helpers stay reachable (only their inter-only functions could be pruned unless those paths are refactored). **Not recommended** under ADR-0041 O2. |

**Combined Tier 2 pure whole-module ceilings** (touching zero shared or option-reachable modules):
- **Decision A alone (respecting ADR-0041 O2 completely):** `325` regions / `15,395` `unsafe` lines (4.5 % of `unsafe` lines, `46` safe lines).
- **Decisions A + B + C1 (22 pure whole modules):** `426` regions / `27,983` `unsafe` lines (8.2 %, `70` safe lines).
- **Decisions A + B + C1 + D1 (29 pure whole modules):** `489` regions / `32,593` `unsafe` lines (9.6 %, `76` safe lines); further cuts into C2/C3/D2 would be partial-file pruning or require explicit option/IntraBC/speed scope changes.

**Default recommendation:** Respect ADR-0041 O2 by default (rewrite all retained video/sequence modules in `L7`). Propose **Decision A** (retire `ferrisma-libaom`'s decoder in favor of `ferrisma-dav1d` + C `oracle`) as a standalone owner decision; keep **Decisions B/C/D** untouched unless the owner explicitly amends ADR-0041 O2 and the option contract.

### 4.3 Verification gates for every `libaom` PR (ADR 0059 + ADR-0041)

```sh
# Mandatory on every PR touching crates/aom/src:
cargo xtask aom-unsafe --base origin/main
cargo test --release -p ferrisma-libaom
# Scalar-vs-scalar differential oracle (ADR-0041; sets AOM_SIMD_CAPS_MASK=0 by default):
cargo test --release -p ferrisma-libavif-oracle --test aom
# C-confirmed 68-case golden gate (ADR 0059):
python3 codecs/libavif-rs/tools/check_aom_golden.py --implementation rust
cargo xtask codecs --codec avif --stage pr

# Mandatory when touching RTCD, SIMD, or encoder hot paths:
python3 codecs/libavif-rs/tools/check_aom_dispatch.py
# Internal Rust SIMD-vs-Rust-scalar sanity check:
python3 codecs/libavif-rs/tools/check_aom_simd_identity.py
cargo test --release -p ferrisma-libaom --test simd

# Binding ADR-0041 SIMD-vs-original-SIMD gates (`.github/workflows/avif-aom-simd-linux.yml`
# and `oracle/tests/aom.rs`; run locally on ARM64 / x86-64 and in nightly CI):
python3 codecs/libavif-rs/tools/build_aom.py --library-only
python3 codecs/libavif-rs/tools/build_aom.py --library-only --simd neon   # ARM64 (or --simd avx2 on x86-64)
python3 codecs/libavif-rs/tools/check_aom_simd_original.py
# `build_aom.py` writes `build/aom-native-<simd>-release/libaom.a`:
ORACLE_AOM="$PWD/codecs/libavif-rs/build/aom-native-neon-release/libaom.a" \
  cargo test --locked --release -p ferrisma-libavif-oracle --test aom   # ARM64
ORACLE_AOM="$PWD/codecs/libavif-rs/build/aom-native-avx2-release/libaom.a" \
  cargo test --locked --release -p ferrisma-libavif-oracle --test aom   # x86-64

# Paired performance check (ADR 0059 2 % rule for justifying any retained `unsafe`):
# Trigger/inspect `.github/workflows/avif-aom-bench-pr.yml` or run `tools/bench_aom_pr.py`.
```

### 4.4 Ordered PR waves (`L1`–`L10`, complete 329-module partition)

Every one of the **329** measured modules in [UNSAFE.md](../crates/aom/UNSAFE.md) is assigned to exactly one row below (`16` already-zero-region modules [`2,525` safe lines, `0` regions] + `313` modules across `L1`–`L9` + optional `L_dec` = **329 modules, 8,521 regions, 341,102 `unsafe` lines** — zero gaps, zero double-counting).

Safe-share projections assume rewritten modules keep ~1:1 function-body line counts and `L1c` (`15` regions / `357` lines) is deleted; both **Decision A (decoder retired)** and **All-kept (ADR-0041 O2 + ADR-0025)** projections are shown.

| Wave | PR slices & exact modules (complete partition) | Exact `UNSAFE.md` count (files / regions / `unsafe` L) | Depends on | Parallelism | Safe-ratchet strategy & safe-share projection |
| --- | --- | ---: | --- | --- | --- |
| **L1: Boundary, options & Tier 1 cleanup** | **L1a (9):** `aom/src/{aom_codec,aom_encoder,aom_image,aom_integer}.rs`, `av1/av1_iface_common.rs`, `av1/common/debugmodes.rs`, `generated/config/aom_config.rs`, `generated/gen_src/{aom_av1_no_op,aom_dsp_no_op}.rs` (52 / 1,117). **L1b (3):** `av1/av1_cx_iface.rs`, `av1/arg_defs.rs`, `common/args_helper.rs` (207 / 6,203). **L1c (2):** dead C plugins `av1/encoder/{external_partition,av1_ext_ratectrl}.rs` (15 / 357). | **14** files / **274** reg / **7,677** L *(+ `L_dec` if Decision A: 24 / 599 / 23,072)* | L0 (Rust interface PR) | L1a → L1b; L1c parallel | Deleting `L1c` & rewriting `L1a`+`L1b` lifts safe share from **1.50 % → 3.6 %** (or **3.8 %** with Decision A). Retire `c-abi` if no C harness remains, or keep behind an explicit gate. |
| **L_dec *(optional)*** | **Decoder rewrite (if Decision A is declined):** `aom/src/aom_decoder.rs`, `av1/av1_dx_iface.rs`, `av1/decoder/{decodeframe,decodemv,decoder,decodetxb,detokenize,grain_synthesis,obu,types}.rs` | **10** files / **325** reg / **15,395** L | L2, L4 | Parallel with L5–L7 | Only executed if `ferrisma-libaom/decode` is retained. Split into 2–3 PRs (`obu`+`decoder`+`dx_iface`, `decodemv`+`decodetxb`+`detokenize`+`grain_synthesis`, `decodeframe`). |
| **L2: Memory, threading, error jumps & frame buffers** | **L2a (6):** `aom_mem/aom_mem.rs`, `third_party/vector/vector.rs`, `aom_ports/mem_ops.rs`, plus `#![forbid(unsafe_code)]` cleanup on zero-region `aom_dsp/{entcode,odintrin}.rs`, `av1/common/common_data.rs` (23 / 199). **L2b (2):** `aom_util/aom_thread.rs`, `platform.rs` (15 / 395). **L2c (4):** `jump.rs`, `aom_scale/generic/yv12{config,extend}.rs`, `av1/common/frame_buffers.rs` (29 / 1,079). | **12** files / **67** reg / **1,673** L | L1 | L2a, L2b parallel; L2c follows | Replaces `aom_calloc`/`aom_memalign`/`setjmp`-emulation and raw `pthread` sync with owned aligned Rust buffers and `std::thread`; unlocks safe ownership in `av1/common` and `av1/encoder`. Safe share: **~4.3 %** (with Decision A). |
| **L3: Entropy, bitstreams & scalar `aom_dsp` kernels** | **L3a (10):** `aom_dsp/{bitreader,bitreader_buffer,bitwriter,bitwriter_buffer,binary_codes_reader,binary_codes_writer,entdec,entenc,prob,mathutils}.rs` (71 / 880). **L3b (8):** `aom_dsp/{subtract,sse,blk_sse_sum,sum_squares,psnr,avg,quantize,fwd_txfm}.rs` (81 / 2,329; includes `psnr.rs` SSE helpers used by `picklpf`/`pickrst`). **L3c (5):** `aom_dsp/{intrapred,loopfilter,sad,sad_av1,variance}.rs` (1,359 / 17,688 — macro-generated size permutations). | **23** files / **1,511** reg / **20,897** L | L2a | **L3a, L3b, L3c parallel** | **Huge region-count win (17.7 % of all regions):** collapse repetitive C size-macro expansions (`intrapred` 402, `variance` 572, `sad` 229, `sad_av1` 92, `loopfilter` 64) into const-generic safe Rust (`fn sad<const W: usize, const H: usize>(...)`) with thin RTCD wrappers. Safe share: **~10.6 %** (with Decision A). |
| **L4: `av1/common` core (still-image & shared)** | Split into 6 parallel PRs: **L4a (11):** `common/{alloccommon,av1_common_int,blockd,quant_common,seg_common,tile_common,timing,scale,scan,filter,obu_util}.rs` (135 / 2,674). **L4b (4):** `common/{entropy,entropymode,entropymv,txb_common}.rs` (25 / 1,769). **L4c (4):** `common/{av1_txfm,av1_inv_txfm1d,av1_inv_txfm2d,idct}.rs` (65 / 6,480). **L4d (3):** `common/{reconintra,cfl,pred_common}.rs` (244 / 4,860). **L4e (7):** `common/{av1_loopfilter,cdef,cdef_block,restoration,resize,convolve,warped_motion}.rs` (175 / 10,052). **L4f (1):** `common/thread_common.rs` (44 / 1,914). | **30** files / **688** reg / **27,749** L | L2, L3a | **L4a–L4e parallel** after L2; L4f after L2b | Includes shared `warped_motion.rs` (local warp + decode). Keep RTCD calls behind narrow typed wrappers; every pure scalar module gets `#![forbid(unsafe_code)]`. Safe share: **~19.0 %** (with Decision A). |
| **L5: `av1/encoder` still-image hot paths — transforms, quant, coding & filters** | Split into 5 PRs: **L5a (4):** `encoder/{av1_fwd_txfm1d,av1_fwd_txfm2d,hybrid_fwd_txfm,av1_quantize}.rs` (88 / 6,307). **L5b (8):** `encoder/{bitstream,tokenize,encodetxb,encodemb,txb_rdopt,txb_rdopt_utils,cost,level}.rs` (226 / 11,256). **L5c (5):** `encoder/{pickcdef,picklpf,pickrst,superres_scale,extend}.rs` (91 / 5,583). **L5d (13):** `encoder/{allintra_vis,aq_variance,aq_complexity,cnn,ml,palette,hash,hash_motion,random,segmentation,context_tree,block,encoder_alloc}.rs` (144 / 7,513). **L5e (1):** `encoder/ethread.rs` (108 / 4,451). | **31** files / **657** reg / **35,110** L | L3, L4 | **L5a–L5d parallel**; L5e after L2b + L4f | Follow `fast_paths.rs` for hot loops; run paired `avif-aom-bench-pr.yml` on hot-path PRs (`L5a`, `L5b`, `L5d`) to verify zero golden drift and check ADR 0059's 2 % threshold. Safe share: **~29.6 %** (with Decision A). |
| **L6: `av1/encoder` still-image core — RD search, partitioning & top-level driver** | Split into 5–7 focused PRs (keep decision logic close to upstream per ADR 0059): **L6a (6):** `encoder/{rd,rdopt_utils,model_rd,speed_features,intra_mode_search,intra_mode_search_utils}.rs` (141 / 8,384). **L6b (1):** `encoder/tx_search.rs` (58 / 6,513). **L6c (2):** `encoder/{partition_strategy,partition_search}.rs` (102 / 10,420). **L6d (1):** `encoder/rdopt.rs` (108 / 9,656). **L6e (5, split `encoder.rs` into 3 sub-PRs):** `encoder/{encodeframe,encodeframe_utils,encode_strategy,encoder_utils,encoder}.rs` (778 / 23,344). | **15** files / **1,187** reg / **58,317** L | L5 | L6a first; **L6b, L6c** parallel; L6d → L6e | Largest encoder block. Preserve exact upstream arithmetic/FP order so 68/68 C-confirmed goldens and `check_aom_simd_original.py` stay bit-identical; run paired benchmark on every PR. Safe share: **~47.3 %** (with Decision A). |
| **L7: Sequence/inter-frame, rate-control, global-motion & auxiliary modules (retained under ADR-0041 O2)** | **L7a (16):** `av1/encoder/{mcomp,motion_search_facade,interp_search,compound_type,mv_prec,encodemv,reconinter_enc,wedge_utils}.rs`, `av1/common/{mvref_common,reconinter,obmc,mv}.rs`, `aom_dsp/{blend_a64_hmask,blend_a64_mask,blend_a64_vmask,aom_convolve}.rs` (342 / 18,718). **L7b (9):** `av1/encoder/{ratectrl,rc_utils,lookahead,gop_structure,nonrd_pickmode,nonrd_opt,var_based_part,aq_cyclicrefresh,svc_layercontext}.rs` (252 / 16,241). **L7c (22):** `av1/encoder/{firstpass,pass2_strategy,tpl_model,temporal_filter,dwt,av1_noise_estimate,global_motion,global_motion_facade}.rs`, `aom_dsp/{pyramid,ssim,noise_model,noise_util,grain_table,fft}.rs`, `aom_dsp/flow_estimation/{corner_detect,corner_match,disflow,flow_estimation,ransac}.rs`, `third_party/fastfeat/{fast,fast_9,nonmax}.rs` (402 / 30,071). | **47** files / **996** reg / **65,030** L *(less any Tier 2 B/C/D owner-approved cuts)* | L4, L6 | **L7a, L7b, L7c parallel** | Completes 100 % of non-RTCD `libaom/` (accounting for `svc_layercontext.rs`, `pyramid.rs`, `mcomp.rs`, `pass2_strategy.rs`, and option-reachable grain/denoise modules). Safe share reaches **~67.0 %** (with Decision A) or **~68.4 %** (all kept including `L_dec`). |
| **L8: RTCD & CPU feature dispatch cleanup** | `aom_dsp/aom_dsp_rtcd.rs`, `aom_scale/aom_scale_rtcd.rs`, `av1/common/av1_rtcd.rs`, `aom_ports/x86.rs`, `simd/aom_ports/aarch64_cpudetect.rs` | **5** files / **20** reg / **4,768** L | L3–L7 | Serial | Replace 3,865-line generated `aom_dsp_rtcd.rs` / `av1_rtcd.rs` mutable `static mut` function-pointer tables with `OnceLock`-initialized safe dispatch tables (or `std::arch::is_*_feature_detected!` + `AOM_SIMD_CAPS` mask), shrinking RTCD to a few hundred safe lines + documented `SAFETY:` CPU-detect calls. Update `tools/check_aom_dispatch.py` and `tests/dispatch_scope.rs` in the same PR. Safe share: **~68.4 %** (with Decision A) or **~69.8 %** (all kept). |
| **L9: SIMD safety narrowing & `SAFETY:` documentation (`simd/arm` + `simd/x86`)** | Split by DSP family across ARM64 NEON (40 files, 1,063 reg, 30,435 L) and x86-64 (86 files with `unsafe`, 1,733 reg, 74,051 L): **L9a:** `aom_dsp` intra/loopfilter/variance/sse/quantize/avg. **L9b:** `av1/common` inv_txfm/cdef/cfl/wiener/selfguided. **L9c:** `av1/encoder` fwd_txfm/quantize/encodetxb/cnn/ml/rdopt. | **126** files / **2,796** reg / **104,486** L | L3–L8 (can start earlier per-family!) | **Highly parallel** (per kernel family and per arch) | **Required to reach ADR 0059's ≥ 95 % safe target.** Convert `unsafe fn` kernel bodies to safe `#[target_feature]` value-based intrinsics (Rust 1.85+ safe value intrinsics, proven in `fast_paths.rs`) operating on typed slices or isolating raw-pointer loads/stores into tiny `unsafe { ... }` blocks with explicit `SAFETY:` invariants. Note: x86 kernels printed by `tools/x86_c2r` either update the printer or transition to owned Rust kernels (retiring `x86_c2r` per-family). Gate every PR on `cargo test --release -p ferrisma-libaom --test simd`, `tools/check_aom_simd_original.py`, `ORACLE_AOM`, and paired `bench_aom_pr.py`. |
| **L10: Final `UNSAFE.md` audit & ratchet lock** | `crates/aom/UNSAFE.md`, `crates/aom/unsafe-baseline.txt`, remaining 9 surplus copies (`aom_once`, `INIT_ARRAY`) | **0** undocumented regions | L1–L9 (+ `L_dec` if kept) | Serial | Verify ≥ 95 % safe share, **0** undocumented `unsafe` regions (every remaining region has a reviewed `SAFETY:` comment and category/benchmark justification), `#![forbid(unsafe_code)]` on every zero-region module, and full deep-tier C oracle + SIMD-vs-original + sanitizer pass. |

### 4.5 Recommended execution order & cross-crate parallelism

`ferrisma-dav1d` and `ferrisma-libaom` have no source overlap and can proceed **in parallel** across independent contributors or tracks:

1. **Immediate next decisions & gates:**
   - Decide **`dav1d` multi-frame decoding** (Section 2 recommendation: **Drop `n_fc > 1`** → land **D0** with single-frame `needs_rescan` wakeup + multi-tile/multi-sbrow MT regression tests).
   - Land **`libaom` Phase L0** (Rust interface PR) and decide **`libaom` Decision A** (retire `ferrisma-libaom/decode` in favor of `ferrisma-dav1d` + C `oracle`; keep video-only code per ADR-0041 O2 unless the owner explicitly amends O2).
2. **Fastest high-leverage milestones:**
   - **dav1d Track:** `D0` → parallel `P1` (`D1`+`D2`+`D3`) → `D4` (after `D2`+`D3`, before `D10`) alongside parallel `P2` (`D5`+`D6`+`D7`+`D8`, eliminating **801 `unsafe fn`s**, including **737** duplicated `b8/`+`b16/` template functions) → `D9` → `D10` → `D11` → `D12`.
   - **libaom Track:** `L0` → `L1` (immediate safe-share jump) → `L2`+`L3` (eliminates **1,578 regions** in leaf DSP/infra) → `L4` (`av1/common`) → `L5`+`L6` (still-image encoder core; `L_dec` in parallel if kept) → `L7`+`L8` → parallel `L9` SIMD narrowing (which can also start early on standalone kernel families like `quantize`, `cdef`, `cfl`, and `inv_txfm` whenever contributors want independent PRs) → `L10`.
