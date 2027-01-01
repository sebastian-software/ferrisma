# Freeze the libaom translation and gate owned code on golden outputs

Status: Accepted (superseded in part by engine [ADR-0041](../../../../docs/adr/0041-v1-quality-gate-equivalence-with-the-ported-original.md), 2026-11-13; finalized 2026-11-26 as a living record, owner decision; last reviewed 2027-01-01)

> **2027-01-01: growing frames with all-intra Delta-Q (`#879`).** The encoder records the capacities of the Weber, rate, and user-rating tables at allocation and grows them before analysis when a frame needs more entries. The Weber grid keeps the original layout while it can address the active blocks. For all-intra perceptual and user-rating Delta-Q, an input exceeding the locked sequence dimensions is refused as `UnsupportedBitstream` before it enters the queue. The original checks the sequence limit during bitstream writing, after using the tables. Tests cover growth within the sequence limit and continued use after a refusal.

> **2027-01-01: input changes with encoder lookahead (`#878`, `#880`).** At a lag of one, the original lets `set_config` change the dimensions even though first-pass analysis still uses the previous source. The Rust encoder now requires zero lag for dimension changes. It also checks the chroma subsampling of each incoming frame against the oldest queued frame and refuses profile or monochrome changes while frames are queued. These calls return `InvalidParam` before changing the queue or its format. The `feature_configs` tests check the refusals and verify that the encoder can still emit the accepted frames.

> **2027-01-01: encodes that change the frame size, and tile groups without tiles (`#743`).** The safe rewrite of the encoder had turned some of the original's bounds into checks that were too strict, so it stopped encodes that the original completes. After a change to a smaller size, `av1_lookahead_push` keeps the source in its larger buffer, and the size of the source is no longer a multiple of 8. The blocks at its edges then reach into the border, which the original may read. The checks now allow for that (`plane_extent!` in `yv12config.rs`, `RawCdefBlockOps::new` in `pickcdef.rs`). The port deliberately differs from the original in eight places where the original has undefined behavior:
>
> - **Tile groups without tiles.** With four tiles, `num-tile-groups=3` makes two groups of two tiles and one empty group. The original writes a header for the empty group past the end of its output buffer and never reads it. The port writes no header. The stream is the same as that of the original with two groups.
> - **Global motion after a size change.** The source keeps the pyramid layers of its old size, but the references have the new size. The original uses the size and the stride of the source for both. Depending on the sizes and on the motion in the picture, it then writes outside its flow field or reads patches outside the memory of the reference. The port checks the number of pyramid layers and the flow field once (`flow_fits` in `disflow.rs`) and every patch where it reads it (`read_ref_patch`). A reference with fewer layers than the source, or for which the flow field or a patch does not fit, gets no global motion.
> - **Corners outside the segment map.** The source can also keep the corners of its old size. The original counts those below the new size behind the end of its segment map and never reads these counts. They can be in the padding of the allocation or behind it. The port ignores them, which has the same result.
> - **Pyramid memory.** After a size change the original can read bytes between the rows of a pyramid that it never wrote. The port allocates this memory zeroed, so that its output does not depend on what was there before.
> - **Stripe boundaries of the restoration filter.** The encoder allocates these buffers for a new size only if the last frame was not lossless. After a change to a smaller size and back to a wider one it can therefore keep the stride of the smaller size. The rows then overlap, and the last one can end behind the buffer. As long as the rows fit, including the padding of `aom_memalign`, the port keeps this stride too and returns the same stream. Otherwise it allocates the buffers for the new size (`boundaries_fit` in `restoration.rs`). New buffers start at zero. That is only a safeguard, because the filter should read nothing that the frame has not saved.
> - **SSIM factors.** The encoder allocates them for its first size. With `tune=ssim`, `iq` or `ssimulacra2` the original writes past them after the frame has grown. The port allocates them again for the larger frame.
> - **ROI map.** The original copies as many cells from it as the frame has, in order, and ignores the shape of the map. If the frame has more cells than the map, it reads past the end. The port refuses such a frame with `AOM_CODEC_INVALID_PARAM` until a new map is set (`roi_map_refused` in `encoder_utils.rs`). It uses a larger map or one with another shape like the original.
> - **Segment map of a smaller reference.** After a growth, a frame can follow a reference with the smaller size. If the frame sends no segment map of its own, the original copies that of the reference and reads past its end. The port sends the map instead. If the frame sends its own map, the original only predicts it from single cells of the old one, and these can all lie inside it. The port uses the same cells and predicts nothing for a block that ends outside (`SegL` in `encodeframe_utils.rs`).
>
> Everywhere else the stream must be that of the original, also after a size change. To tell whether a difference is allowed, run the original under AddressSanitizer with two values of `malloc_fill_byte`: its result is only defined if there is no report and both runs return the same stream as a plain build.
>
> `oracle/tests/aom.rs` compares longer sequences with the original: good quality and realtime, 4:2:0 and 4:0:0, one and four threads, tile groups, and size changes with and without global motion. Sequences in which the original has undefined behavior are only encoded with the port. Every decoded frame must also look like its input, so that a wrong picture is noticed there too.

> **2027-01-01: a codec that lacked memory or threads is not used again (`#863`, `#864`).** After a failed allocation or thread creation, an encoder or decoder of the original can miss buffers or workers that its next call uses without a check. Continuing with it then reads through a null pointer. In C that is up to the caller, but the safe Rust interface must not allow it. `CodecContext` in `aom_codec.rs` therefore keeps the first such error, and every later call returns it without reaching the codec. Before, a decoder could go on after some of these errors (`#842`). All other errors, such as those of damaged streams, leave the codec usable like in the original. The port also frees the buffer pool of the lookahead encoder if creating that encoder fails, which the original does not.

> **2026-12-30: `ferrisma-libaom` gets a safe Rust interface and drops its C ABI (`#743`).** Mirroring `ferrisma-dav1d` (`#742`), `crates/aom/src/api.rs` (`#![forbid(unsafe_code)]`) now exposes safe, idiomatic Rust types (`Encoder`, `Decoder`, `EncodeConfig`, `DecodeConfig`, `Frame`, `PlaneRef`, `Picture`, `DecodedPlane`, `Packet`, `FramePacket`, `Packets`, `EncoderControl`, `DecoderControl`, `EncodeFlags`, `FrameFlags`, `StreamInfo`, `Error`, `ErrorCode`, `PixelFormat`, `ColorInfo`, `ColorRange`, `Usage`, `RateControlMode`, `TuneMetric`, `SuperblockSize`, `VERSION`, `VERSION_CODE`, `BUILD_CONFIG`) re-exported at the crate root, replacing `aom::raw`. The `c-abi`, `port-test-bridges`, and `port-macro-tests` features and all `#[no_mangle]` / `#[export_name = "ferrisma_..."]` / `#[link_name = "ferrisma_..."]` C symbol attributes are removed from `ferrisma-libaom`, so all three published AVIF crates (`ferrisma-libavif`, `ferrisma-libaom`, `ferrisma-dav1d`) now export zero C symbols in default builds (`tests/symbol_isolation.rs`, `tools/check_symbol_isolation.py`, `tests/ports/c_abi_symbols_test.py`). `ferrisma-libavif` (`src/codec_aom*`), `ferrisma-libavif-oracle` (`oracle/src/aom.rs`, `oracle/tests/aom.rs`), examples, and crate integration tests now call the safe Rust API and direct Rust imports. C-linking harnesses, tools, and workflows that depended on `ferrisma-libaom --features c-abi` are retired, while C-vs-Rust equivalence, allocation-failure, and DSP verification stays intact via `ferrisma-libavif-oracle` (direct C-vs-Rust `libaom` comparison in debug and release plus deterministic allocation-failure sweeps in `oracle/tests/aom_faults.rs`), `.github/workflows/avif-deep.yml` (wired into `nightly-family.yml`'s `deep` tier), `tools/check_aom_golden.py` (68/68 C-confirmed goldens), `tools/check_aom_simd_identity.py`, `tools/check_aom_simd_original.py`, `tools/check_aom_dispatch.py`, `tools/run_sanitizers.py` (Rust tests), and `cargo xtask aom-unsafe` (7 more modules under `#![forbid(unsafe_code)]`, 23 total; safe share 1.64 %, 8,517 `unsafe` regions).

> **2026-12-24: identical copies may be merged, and new ones are refused.** By owner decision, the safety ratchet lets a function move to another module when identical copies of it disappear and the crate has fewer `unsafe` regions afterwards, even if the safe share falls with the safe copies. The tool finds the merged copies itself by comparing with the sources of the base revision. In return no change may add an identical copy of a function or table. See [Merging identical copies](#merging-identical-copies).

> **2026-12-24: the C2Rust tools are removed.** The replay lock was already retired on 2026-12-18; the tools it replayed were still in the repository, and most no longer reproduced the owned code: the check modes of `enable_aom_dispatch`, `stable_rust`, `optimize_aom_overheads`, `prefix_c_abi_symbols`, and `aom_codec_features` failed on the current tree. This step deletes the translators, importers, and rewriting tools for libaom, dav1d, libavif, and SharpYUV with their tests, `translations/codec-registry.json`, and `crates/dav1d/dispatch.txt`. No tool writes the owned Rust sources any more, except the x86-64 kernel printer `tools/x86_c2r` ([ADR 0058](0058-dispatch-hand-translated-x86-simd-on-gnu-linux.md)), which is our own and still checked in CI. The generated macro test subjects become one handwritten export (`crates/aom/src/test_macros.rs`, see [ADR 0043](0043-generate-macro-test-subjects-from-original-c-headers.md)). The root harness validates only the `ferrisma-libavif` package; its separately generated profiles are gone. Checks of the owned code that lived in these tools are kept without them: `tools/check_aom_dispatch.py` and `tests/ports/aom_dispatch_test.py` (dispatch headers regenerated with the original `cmake/rtcd.pl`, kernel selection, CPU guards, calls that bypass the dispatch, no libc nonlocal jumps), `tests/ports/dav1d_dispatch_test.py` (kernel initialization and entropy-decoder symbol sizes), and `tests/ports/c_abi_symbols_test.py` (prefixed symbols named after their item). The original C sources, the `TRANSLATION.json` and `translations/` records of origin, and every comparison with the C original stay. Dated text below that names a removed tool describes the state of its day.

> **2026-12-24: no C2Rust runtime dependency; first dav1d unit rewritten in idiomatic Rust.** By owner decision, what is left of the C2Rust translation is being removed and the affected code rewritten as ordinary Rust, in reviewable steps under "Owned code" and the unchanged verification contract of 2026-12-18. This first step drops `c2rust-bitfields` and with it `c2rust-bitfields-derive`, `syn` 1, `quote`, `proc-macro2`, and `unicode-ident` from the published dependency graph. `ferrisma-libaom` had not used it since `#121`. In `ferrisma-dav1d` only the intra-edge preparation (`ipred_prepare_tmpl.c`) did, for a table of bit-field flags that a load-time constructor filled into a `static mut`. The 8-bit and 16-bit copies of that unit now share one generic implementation, `crates/dav1d/src/intra_neighbors.rs`; `b8/` and `b16/ipred_prepare_tmpl.rs` keep only the C entry points. The new code returned the same predictor, angle, and edge samples as the translated code for 2,000,000 random blocks each at 8, 10, and 12 bits.

> **2026-12-24: less work per block in the still-image encoder.** Three changes to the owned code, with the same bitstreams: the gradient bins count all thresholds instead of a binary search, which mispredicts on photos (`fast_paths.rs`); the distortion with quantization matrices is a safe loop that vectorizes; and the transform type search ends the coefficient search of a block at the rate from which on it has no more use for it (`optimize_b_below`; `av1_optimize_b` and `av1_optimize_txb` keep the signature and the full search of C). Measurements: [record](../../../../docs/benchmarks/jxl-avif-hot-paths-2026-12-24.md).

> **2026-12-19: safe `#![forbid(unsafe_code)]` qmatrix quantization and Sobel HOG fast paths (`#625`).** Added `crates/aom/src/fast_paths.rs` (`#![forbid(unsafe_code)]`, using safe value-based NEON and AVX2 intrinsics under `#[target_feature]` gated on `libaom`'s effective `AOM_SIMD_CAPS` / `AOM_SIMD_CAPS_MASK` RTCD caps, with a portable scalar fallback and `&mut [MaybeUninit<T>]` output slices) to accelerate the four `AOM_TUNE_IQ` qmatrix quantization helpers (`quantize_fp_helper_c`, `highbd_quantize_fp_helper_c`, `aom_quantize_b_helper_c`, `aom_highbd_quantize_b_helper_c`, eliminating the 16 KiB `idx_arr` stack zero-init and indirect `scan[i]` scalar loops) and superblock Sobel + HOG gradient computation (zero-division binary search). Safe share more than doubled (`0.38% → 0.80%`, `0` new `unsafe` regions); paired hosted run `50493174930` measured `-6.20%` (`0.9380×`, x86-64 AVX2) and `-5.23%` (`0.9477×`, ARM64 NEON) on the 68-case golden corpus and `-4.4%` to `-10.7%` (x86-64) / `+0.0%` to `-10.7%` (ARM64; `s6`: `-6.8%` to `-10.7%`) across 12–48 MP matrices (`-10.8%` to `-19.5%` on Apple M1 Ultra), preserving 68/68 C-confirmed goldens and 60/60 Rust `base`-vs-`head` matrix hashes ([record](../../../../docs/benchmarks/avif-libaom-throughput-2026-12-19.md)).

> **2026-12-19: Windows x86-64 MSVC admitted across all four AVIF crates (`#159`).** `ferrisma-libavif-sharpyuv`, `ferrisma-dav1d`, `ferrisma-libaom`, and `ferrisma-libavif` now compile and pass native CI validation on `x86_64-pc-windows-msvc` (`windows-2025`) from the same single owned Rust tree per crate, using Win32 `SRWLOCK`/`CONDITION_VARIABLE`/`std::thread`/`VirtualAlloc` shims, `.CRT$XCU` constructors, LLP64-safe integer/bit-swap conversions, `legacy_stdio_definitions`, and portable `fabsf` (optional external C++ engines remain unsupported on Windows). The `windows-msvc` CI job verifies `symbol_isolation`, multithreaded dav1d/aom round-trips, full `ferrisma --all-features` / `cli`, and the 68-case C-confirmed AV1 golden check (`tools/check_aom_golden.py --implementation rust`).

> **2026-12-18: C2Rust replay lock retired; single-tree consolidation completed (`#627`) and GNU Linux ARM64 + Linux musl admitted (`#158`).** By owner decision, the tool-only C2Rust replay lock (`tools/check_owned_sources_replay.py`, `tools/check_translation.py`, and the per-tool rewrite `--check` gates from 2026-11-15 / `#501`) is retired and `ferrisma-libaom`, `ferrisma-dav1d`, `ferrisma-libavif`, and `ferrisma-libavif-sharpyuv` each compile one portable owned Rust tree backed by Rust `std`/`libc` platform shims. This unlocks `aarch64-unknown-linux-gnu`, `x86_64-unknown-linux-musl`, and `aarch64-unknown-linux-musl` (`#158`) alongside `aarch64-apple-darwin` and `x86_64-unknown-linux-gnu` (with Windows x86-64 MSVC tracked next in `#159`). The binding verification contract stays pinned upstream provenance (`cargo xtask provenance` / `upstream/`), license checks (`tools/generate_licenses.py --check`), C-confirmed golden outputs (`tools/check_aom_golden.py`), Argon/dav1d/libavif C oracles, sanitizers, `c-abi` symbol isolation (`tests/symbol_isolation.rs`), x86 SIMD kernel printer verification (`tools/x86_c2r/assemble.py --check`), and the `cargo xtask aom-unsafe` safety ratchet.

> **2026-12-16: audited C2Rust warning hygiene and strict handwritten modules (#533).** On `aarch64-apple-darwin`, all 221 `clashing_extern_declarations` across `ferrisma-libaom` (213), `ferrisma-dav1d` (6), and `ferrisma-libavif` (2) were audited under `--force-warn clashing-extern-declarations` and confirmed to have zero signature differences once C2Rust's per-translation-unit module paths are stripped; all 1,754 default `cargo check` warnings across `ferrisma-libaom` (1,526), `ferrisma-dav1d` (225), and `ferrisma-libavif-sharpyuv` (3) originated solely in mechanically translated C2Rust units (`0` in `simd/`, `platform.rs`, `jump.rs`, `adapter.rs`, `safe/`). The crate roots (`src/lib.rs`, `crates/aom/src/lib.rs`, `crates/dav1d/src/lib.rs`, `crates/sharpyuv/src/lib.rs`) now allow those audited C2Rust lints (including `unused_labels`/`unreachable_code` for Linux `ferrisma-libavif` profiles and `unused_unsafe` on translated `sharpyuv_cpu_x86_64.rs`) while explicitly restoring `#[warn(...)]` on hand-maintained modules (`platform`, `jump`, `simd`, `safe`), keeping translated units and manifests untouched. This yields zero warnings on `aarch64-apple-darwin` (debug and release) and zero warnings from translated C2Rust units on `x86_64-unknown-linux-gnu`; on `x86_64-unknown-linux-gnu`, the restored `#[warn(...)]` intentionally exposes 518 pre-existing warnings in `aom/src/simd` (including 10 `static_mut_refs` and 2 `unpredictable_function_pointer_comparisons`) and 7 in `dav1d/src/simd` for separate follow-up.

> **2026-12-11: C ABI symbol isolation and `rlib`-only published crates (#497).** All four published AVIF crates (`ferrisma-libavif`, `ferrisma-libaom`, `ferrisma-dav1d`, `ferrisma-libavif-sharpyuv`) now declare `crate-type = ["rlib"]` only and isolate all 5,194 defined C symbols behind a non-default `c-abi` feature (`ferrisma_*` via `export_name`/`link_name` by default; unprefixed `no_mangle` only under `--features c-abi`). The committed, idempotent `tools/prefix_c_abi_symbols.py` applies the rewrite and refreshes manifests, runs as step 6 of `tools/check_owned_sources_replay.py`, and is checked by both `ci.yml` and `cargo xtask codecs --codec avif --stage static`/`pr`.

> **2026-12-11: fail-closed owned-sources replay gate (#501).** `tools/check_owned_sources_replay.py` now replays the declared writing tools (`stable_rust`, `optimize_aom_overheads`, `aom_codec_features`, `enable_aom_dispatch`, `enable_dav1d_dispatch`, `prefix_c_abi_symbols`) from the base commit into an isolated temporary tree and requires every translation manifest, manifest-listed translated Rust unit, AOM dispatch header, and canonical RTCD overlay to match byte for byte (taking a fast path when no guarded file changed). Both `.github/workflows/ci.yml`'s `workspace` job and `cargo xtask codecs --codec avif --stage static` / `pr` (accepting `--base <rev>` or `FERRISMA_AVIF_REPLAY_BASE`, defaulting to `HEAD`) run the gate, closing the hand-edit-plus-rehash bypass. See [Amendment: owned-sources replay gate](#amendment-owned-sources-replay-gate-2026-12-11).

> **2026-12-11: fail-closed C-equivalence golden gate and workflow alignment (#502).** `tools/check_aom_golden.py` now fails closed in both Rust and C modes on any unconfirmed or Rust-vs-C diverging case unless explicitly listed in `crates/aom/golden/c-divergence-allowlist.txt` (empty today), and fails on stale allowlist entries. `.github/workflows/avif-aom-golden-c.yml` now runs on pull requests that touch golden records, the divergence allowlist, C patches, or golden tooling; `.github/workflows/avif-aom-simd-linux.yml` runs from `nightly-avif.yml` rather than on every push (since `8e253d58`, 2026-11-10). See [Amendment: fail-closed C-equivalence golden gate and workflow alignment](#amendment-fail-closed-c-equivalence-golden-gate-and-workflow-alignment-2026-12-11).

> **2026-12-03: the safety ratchet exists.** `cargo xtask aom-unsafe` measures the safe share and the `unsafe` regions of `crates/aom/src` and compares them with the committed `crates/aom/unsafe-baseline.txt` and `crates/aom/UNSAFE.md`; CI runs it for changes under `codecs/libavif-rs`. The starting point is 0.06 % safe function-body lines. See [Amendment: the safety ratchet](#amendment-the-safety-ratchet-2026-12-03) for the definitions, the numbers and what is still open.

> **2026-11-15: owner decision on O8 of engine [ADR-0041](../../../../docs/adr/0041-v1-quality-gate-equivalence-with-the-ported-original.md).** The translated code is owned code, changed only through committed, re-runnable tools that have a check mode run in CI, never by hand; the frozen manifests stay as provenance. See [Amendment: how owned code changes](#amendment-how-owned-code-changes-2026-11-15).

> **2026-11-15: amended by [ADR 0060](0060-build-the-translations-on-stable-rust.md).** The frozen translations of libaom, dav1d and libavif were rewritten for stable Rust by the committed, re-runnable `tools/stable_rust.py`, through this ADR's owned-code route (digests re-recorded with `tools/enable_aom_dispatch.py --rehash`). Tiers and golden outputs are unchanged.

> **2026-11-13: superseded in part by engine [ADR-0041](../../../../docs/adr/0041-v1-quality-gate-equivalence-with-the-ported-original.md).** The golden outputs from the `_c`-only C reference become the scalar half of the v1.0 gate and a regression guard. The gate also requires the owned code's SIMD paths to equal libaom's own SIMD build at the v1.0 level (NEON on AArch64; AVX2 and lower levels on x86-64) on each target, so a second set of references from that build is needed. The freeze, the tiers and the rule against re-recording goldens to turn a failure green are unchanged. Mechanics change in separate work.

This ends the mechanical phase that [ADR 0001](0001-mechanical-port.md),
[ADR 0003](0003-automated-translation.md) and
[ADR 0013](0013-separate-optimization-from-the-mechanical-port.md) set up for
libaom, and adds a pull-request tier to
[ADR 0055](0055-gate-pull-requests-on-linux-ci-and-local-macos-checks.md).
It changes no evidence that is already recorded.

## Context

ADR 0001 kept the port C-shaped "before any idiomatic Rust API, ownership
redesign, or optimization is considered". That phase has done its job: both
native profiles pass the complete original Release suites (ADR 0048), and the
Neon and x86 kernels show that optimization can stay bit-exact (ADR 0056,
ADR 0058).

Two things now stand in the way of the next phase.

**Regenerating the translation overwrites owned work.** The gains Ferrisma
needs mostly come from treating the encoder as part of one still-image
pipeline. Examples are writing pipeline output straight into the encoder's
buffer layout, allocating for one frame instead of a video lookahead,
reusing encoder contexts, and sharing a thread pool. Each of these edits
translated code, and the next C2Rust run would discard it. A patch queue on
top of regenerated code does not hold up over time.

**Verification takes too long for a pull-request loop.** Regenerating the Linux
profiles takes about three hours. Run 42505250671 exceeded its 180-minute
limit. Of the last complete run (42370060809), the independent C oracles
(ADR 0041) took two hours: each suite and profile compiles a test copy, relinks
the complete `test_libaom`, and runs C and Rust. Kernel work also has to wait
for this run, because enabling a kernel in an RTCD overlay changes generated
units.

Upstream libaom keeps improving the still-image encoder in bursts. The
CHANGELOG has 10 to 12 still-image entries in each of 3.12, 3.13 and 3.14
(AOM_TUNE_IQ, AOM_TUNE_SSIMULACRA2, Variance Boost) and none in 3.15. The AV1
format itself has been fixed since 2018. Following every release is therefore
not needed. Selected features can be ported on purpose.

The encoder is deterministic for a fixed source revision, configuration, thread
setting and declared floating-point reference (ADR 0021, ADR 0024). The SIMD
identity corpus already relies on this: separate runs produce byte-identical
AVIF files.

## Decision

### Freeze

The libaom 3.15.2 freeze landed in
[`2816e928`](https://github.com/sebastian-software/ferrisma/commit/2816e92846ec59083a0ff815231ee93bc776b99c)
under [ADR 0063](0063-translate-libaom-once-into-one-owned-source.md). The
frozen configuration includes the x86 dispatch of ADR 0058 and keeps the
combined encoder and decoder, high-bit-depth support, and threading.
`CONFIG_REALTIME_ONLY` and `CONFIG_TUNE_VMAF` are off. The commit retains
the C configuration used by the original acceptance suites. An encode-only
or decode-only configuration needs its own validation ([#152](https://github.com/sebastian-software/ferrisma/issues/152)).

Every translated unit in `crates/aom/src/libaom` is owned Rust. The
[`TRANSLATION.json` inventory](../../crates/aom/TRANSLATION.json) records
all 166 units, their committed digests, and the original C configuration
for both targets and build profiles. CI checks the inventory and the
recorded digests with `tools/check_translation.py`. Changes use the
tool-backed checks in the 2026-11-15 amendment below.

ADR 0063 records how to reproduce the one-tree freeze. The legacy
`tools/transpile_aom.py` command reproduces the former, separate trees
from a checkout predating the freeze. Current Linux workflows validate
the committed tree against the C reference and offer the existing macro
and DSP checks.

### Reference and golden outputs

The bit-exact contract of
[ADR 0012](0012-require-bit-exact-results-against-declared-references.md)
stays. Its reference becomes a declared C reference: the pinned upstream
snapshot plus the upstream commits that the port has taken over, applied in C.
At first this is unmodified 3.15.2.

Golden outputs are recorded from that C reference and committed with their
provenance: source and patch hashes, configuration, compiler flags, platform
and floating-point profile. They come at two levels:

- **End to end:** a still-image corpus crossed with the settings Ferrisma uses
  (bit depth, subsampling, speed, quality, tuning). For each combination, the
  SHA-256 of the AVIF output is recorded, and of the decoded pixels where it
  applies.
- **Per function:** each DSP role covered by the oracles is fed the original
  tests' seeded inputs, transcribed as in `crates/aom/tests/simd`. One output
  hash is recorded per case. These hashes locate a failure and cover edge
  cases that the corpus does not reach.

Golden outputs are recorded again only when the C reference changes. That
change is a reviewed diff in the same pull request as the Rust port of the
upstream change.

### Tiers

| Tier | Runs on | Content | Target |
| --- | --- | --- | --- |
| Pull request | pull requests touching AVIF (`ci.yml`, `avif-aom-bench-pr.yml`, `avif-aom-golden-c.yml`) | build, `cargo test`, static/provenance checks, safety ratchet, C-confirmed Rust golden outputs (`cargo xtask codecs --codec avif --stage pr`, no C build except the original libavif in the package `oracle` since 2026-12-26); informational paired benchmark (`avif-aom-bench-pr.yml`) on hot-path PRs; Linux C reference golden check (`avif-aom-golden-c.yml`) on PRs changing golden records, the divergence allowlist, C patches, or golden tooling | about 10 minutes |
| Nightly | `main` (`nightly-avif.yml`) | C reference golden check on Linux and macOS plus macOS Rust golden and Release/`checked` Neon kernel tests (`avif-aom-golden-c.yml`); x86 SIMD kernel tests (Release, `checked`, and unoptimized Debug), SIMD/scalar identity corpus, SIMD-vs-original check, and Linux Rust golden (`avif-aom-simd-linux.yml`, moved from per-push to nightly in `8e253d58`, 2026-11-10); random comparisons with the original libavif, also under AddressSanitizer (job `oracle`, since 2026-12-26 instead of `avif-root.yml`, since 2026-12-27 also with the original SharpYUV instead of `avif-sharpyuv.yml`); `avif-dav1d.yml` | under 60 minutes per job |
| Deep | weekly + pre-RC (`nightly-family.yml`) | live independent C oracles, allocation and worker-creation fault sweeps, and ABI layouts (`avif-aom-translate-linux.yml`, `mode: compile`; see 2026-12-03 amendment) | hours allowed |
| Reference change | upstream feature port | rebuild the C reference, record golden outputs, review their diff | once per change |

A pull request that fails the golden outputs is not mergeable. A nightly run
that finds golden outputs which no longer match the C reference is a defect in
the golden outputs or in the reference build, and is treated as one.

### Owned code

Translated code is changed by layer:

- **API boundary** (configuration, input, output): safe, idiomatic Rust under
  `#![forbid(unsafe_code)]`.
- **Pipeline integration** (buffers, allocation, context reuse, threading): the
  main area for Ferrisma-specific optimization, safe wherever practical.
- **DSP and SIMD hot paths:** owned kernels behind RTCD. `unsafe` is limited to
  memory access and feature dispatch.
- **Encoder decision logic** (RD search, speed features, tuning): kept close to
  upstream so that ported features stay easy to apply. It is changed only for a
  ported feature or for a measured bottleneck.

### Safety target

The goal is a crate that is at least 95 % safe Rust. The share is measured over
function-body lines in the non-test sources of `crates/aom/src`: the lines
outside `unsafe` blocks and `unsafe fn` bodies. Tables, type definitions and
declarations are left out, because they would inflate the share without saying
anything about memory safety. Complete absence of `unsafe` is not required.

The frozen starting point is far from this. In the macOS Release profile, 7,683
of 11,598 translated functions are `unsafe fn`, and so are 1,072 of 1,091
functions in `crates/aom/src/simd`. Most of the translated functions that are
safe are small arithmetic helpers.

`unsafe` stays only where one of these holds:

- **No safe form exists:** foreign calls, CPU feature dispatch, and the memory
  accesses of SIMD intrinsics.
- **Measured benefit:** the safe replacement slows the end-to-end benchmark
  (the golden corpus encode, median of repeated runs on the CI runner and on
  ARM64) by more than 2 %.

Each remaining `unsafe` region carries a `SAFETY:` comment with its invariant.
Its reason, and for a measured exception the benchmark result, are listed in
`crates/aom/UNSAFE.md`, which CI checks against the source.

A ratchet makes progress permanent. CI reports the safe share and counts the
`unsafe` regions per module, and a pull request may lower neither. A module
that reaches zero gets `#![forbid(unsafe_code)]`. A pull request that adds an
`unsafe` region must add its entry to `UNSAFE.md` with the measurement.

Changes that keep the output identical are accepted on golden outputs alone.
Changes that alter the output on purpose need a C reference change (for a
ported upstream feature) or, for Ferrisma's own encoder changes, a measured
quality and size comparison on the corpus. Such changes leave the libaom
reference, so their golden outputs only guard against unintended change.

### Upstream features

Upstream releases are not followed as a whole. A feature is ported when it
pays off for Ferrisma. Its upstream commits are applied to the C reference,
reproduced in the Rust, and accepted on the new golden outputs.

## Consequences

- Kernel and optimization pull requests get a loop of about ten minutes. The
  RTCD units become owned code: enabling a kernel edits them directly and no
  longer needs a regeneration run.
- The two-hour oracle suites move to nightly. A defect in scalar code that the
  corpus and per-function golden outputs miss can therefore reach `main` and
  is found the next night. This is accepted for the shorter loop.
- Recording golden outputs requires the C reference on each platform whose
  floating-point profile differs. Where the profiles agree, one recording is
  enough.
- Correspondence with upstream source (ADR 0001) no longer holds for changed
  modules. Source correspondence checks are limited to modules still in their
  translated form, and the inventory records which modules are owned.
- Ferrisma's
  [ADR-0025](https://github.com/sebastian-software/ferrisma/blob/main/docs/adr/0025-codec-selection-reference-conformance-and-image-scope.md)
  says scope is reduced "never by editing generated code". After the freeze
  that rule applies only up to the final regeneration and needs a matching
  update in Ferrisma.
- The same approach can later apply to the other ports, each in its own
  decision.

## Amendment: first pull-request slice (2026-11-09)

The x86 SIMD workflow (`aom-simd-linux.yml`) now runs four parallel jobs that
build no C library. Before, one job ran Release and Debug kernel tests and the
identity corpus in sequence and took 41 minutes (run 42584921441). Run
42605114224 on four-core ubuntu-24.04 runners:

| Job | Content | Wall clock |
| --- | --- | --- |
| `kernels (release)` | 79 SIMD kernel tests, Release translation profile | 3 min 23 s |
| `kernels (checked)` | the same tests, Debug translation profile at Release optimization | 3 min 35 s |
| `identity` | 76-case SIMD/SSE4.1/C identity corpus | 3 min 18 s |
| `golden` | 62 golden AVIF outputs | 1 min 29 s |
| workflow | | 3 min 38 s |

Each job spends about a minute compiling. Test times vary with the runner CPU
(AMD EPYC 7763, 9V74 or 9V45): 66 to 114 s for Release, 137 to 169 s for
`checked`.

**Debug kernel tests.** The unoptimized Debug run took 2,085 s of tests in
run 42584921441, dominated by the CDEF, high-bitdepth inverse transform and
quantize tests at `opt-level = 0`. What it adds over Release is the Debug
translation profile, which `debug_assertions` selects, and the assertions it
enables, including the standard library's precondition checks on raw pointers
and slices. The `checked` Cargo profile keeps both: it inherits `release` and
sets `debug-assertions = true` (overflow checks are off in both profiles).
Only the optimization level differs, and for Rust code without undefined
behavior that changes no result, because Rust never contracts or relaxes
floating-point operations. Pull requests therefore run `checked`. The
unoptimized run moves to the nightly schedule and to manual dispatch
(`debug: true`). As its own job it took 20 min 48 s in run 42604319762
(1,197 s of tests on an EPYC 9V45; the 2,085 s above ran on an EPYC 7763). A
defect whose symptom depends on the optimization level is found there a night
later.

**Golden outputs.** `tools/check_aom_golden.py` derives its corpus from
upstream libavif test PNGs with the Python standard library alone (decode,
16-to-8-bit rounding, crop, transpose, mirror), so runner image updates of
ImageMagick or `sips` cannot change the inputs. Its PNG decoding matches
ImageMagick byte for byte on all sources. The 62 cases cross six images (up to
1368x2048, odd sizes, grayscale, text with alpha) with Ferrisma's settings: 8,
10 and 12 bits, 4:2:0 and 4:4:4, quality 20 to 100 including lossless, speeds
4 to 10, one thread and four threads with automatic tiling, and RGBA input with
an alpha plane. Thread counts are fixed because libavif derives the tile
layout from them. Decoded-pixel hashes are not recorded: the decoder is
deterministic, so they follow from the AVIF bytes.

macOS ARM64 with Neon and GNU Linux x86-64 with AVX2 produce byte-identical
output in all 62 cases, so both share `crates/aom/golden/release.json`, which
lists each profile with its translation record digest and compiler. A profile
whose results differ would get its own `crates/aom/golden/<profile>.json`.

The golden outputs were first recorded from the Rust port at the frozen
translation.

**C confirmation (2026-11-09).** The record now holds the C reference output
of each case next to the Rust one. `tools/encode_still.c` makes the same
libavif calls and links the original libavif baseline, the portable libaom
reference (`_c` functions only, `-ffp-contract=off`) and the SharpYUV and
dav1d references that root parity validation builds. All 62 C outputs equal
the Rust golden outputs on GNU Linux x86-64 (clang 16.0.6, run 42611941653)
and on macOS ARM64 (Apple clang 21.0.0, Ferrisma run 43194200648; first
recorded locally with libavif built without the dav1d decoder). Because the
pull-request tier builds no C library, the C side runs in
`aom-golden-c.yml` nightly, on dispatch and on pull requests that change the
record; on Linux it takes 3 min 22 s.

**Hosted macOS C confirmation (2026-11-12).** The scheduled Ferrisma nightly
run [43194200648](https://github.com/sebastian-software/ferrisma/actions/runs/43194200648)
at `90b638dd` ran `.github/workflows/avif-aom-golden-c.yml` with
`macos: true`. Its job `AVIF: C reference (macos-26)` (job 131189094951,
image `macos-26-arm64` 20261102.0473, macOS 26.7.2, Apple clang 21.0.0
`clang-2100.1.1.101`, libaom `config_sha256` `c1acff87…` as recorded) reported
"62 of 62 C reference outputs match … for macos-aarch64-release; 62 of 62
equal the Rust golden outputs (C-confirmed)". Unlike the local recording,
this build's libavif enables the dav1d decoder; encoding does not use it.
The hosted report is the artifact `aom-golden-c-macos` (ID 13946296761) of
that run. The provenance block under `c_reference.macos-aarch64-release` in
`crates/aom/golden/release.json` still describes the local recording (its
archive hashes and compiler build), so it keeps those values and lists the
hosted run under `hosted_confirmation`; no expected output changed. The
earlier nightly dispatch 42810092564 (job 129899769568) also passed on
`macos-26`.

**Ferrisma settings (2026-12-04, #126).** The corpus covers the facade's
default speed 6, quality 60 for color and alpha, 4:4:4, and one encoder
thread at each output depth. It also checks a separate alpha quality and
the previously untested speed and quality floor. One 4096×2736 frame is a
deterministic mirror of the pinned `weld` photograph. It exercises the
default settings at 12-bit depth on an 11.2 MP frame. The first 62 cases
retain their original input and output hashes. The C reference records the
same six additions. AOM-specific tuning modes are outside Ferrisma's AVIF
settings. Revisit the corpus when the facade exposes another encoder
setting or changes a default.

## Amendment: how owned code changes (2026-11-15)

Owner decision of 2026-11-15 on O8 of engine ADR-0041 (#250). The question
was whether editing the frozen RTCD units through
`tools/enable_aom_dispatch.py` and refreshing their manifest digests, under
this ADR's owned-code path, was acceptable instead of a C2Rust
regeneration, given the root `AGENTS.md` rule to keep generated AVIF source
hashes intact. Decided:

- **The translated libaom, dav1d and libavif sources are owned code**, as
  "Freeze" says. They change only through committed, re-runnable tools that
  have a check mode, and CI runs that check mode. They are never edited by
  hand.
- **The frozen manifests (`TRANSLATION-*.json`) stay as provenance.** A tool
  that changes a unit records its new digest there;
  `tools/check_translation.py` (CI, `ci.yml`) fails when a committed unit
  differs from its recorded digest.
- The root `AGENTS.md` rule "Keep generated AVIF source hashes intact" is
  rewritten to this decision.

State on `main` at `679f382c`: `tools/stable_rust.py` has a `--check` mode,
and the root CI job runs `python3 -I tools/stable_rust.py --check`.
`tools/enable_aom_dispatch.py` has no check mode yet (it takes kernel names,
`--linux` or `--rehash`), so the dispatch edits it made cannot be
re-derived and compared in CI; that is open work under this decision, not
done with this amendment.

**Closed on 2026-11-16.** `tools/enable_aom_dispatch.py --check` (macOS) and
`--linux --check` re-derive, without writing, what the tool writes for the
committed overlays (`crates/aom/rtcd/arm64.pl`, `x86_64.pl`) and fail on any
difference from the tree: the overlay's canonical form; the dispatch headers
of both profiles, regenerated with `cmake/rtcd.pl`, and the manifests'
`rtcd_dispatch` blocks; in each RTCD unit the pointer global, type and
declarations of every dispatched function and the whole
`setup_rtcd_internal`, statement by statement from the regenerated header
(whitespace and trailing commas aside, so the setup C2Rust emitted at the
freeze compares like the tool's own); that no other unit still calls or takes
the address of a dispatched `_c` function where the tool would rewrite it;
every recorded digest; and on Linux the integer and copied type aliases. It
does not replay the history of dispatch runs: the place of a declaration
inside its `extern` block is not compared. Both modes run where
`stable_rust.py --check` runs (CI's `workspace` job and
`cargo xtask codecs --codec avif --stage static`/`pr`);
`tests/ports/enable_aom_dispatch_test.py` checks that they find a missing or
extra variant, an extra or mistyped pointer global, a missing declaration and
a remaining direct call. On the committed tree they report 513 dispatched
functions on macOS and 358 on Linux, in both profiles. Two statements of #250 are outdated:
`av1_get_nz_map_contexts` and `av1_round_shift_array` are dispatched to
Neon since 2026-11-13 ([ADR 0056](0056-dispatch-hand-translated-aom-simd-through-translated-rtcd.md),
amendment of that date), and dispatching `aom_sse`/`aom_highbd_sse` at
every call site, video call sites included, matches the original, which
calls them through RTCD everywhere.

## Amendment: the safety ratchet (2026-12-03)

Issue #133. "Safety target" above asks for a measurement, a ratchet in CI and
`crates/aom/UNSAFE.md`. This amendment records the tool, the definitions it
uses, the numbers it starts from, and what it does not do yet. The target
itself is unchanged.

### The tool

`tools/unsafe-ratchet` (package `ferrisma-unsafe-ratchet`, internal) parses
every source file with `syn` and reads comments with a scanner of its own,
which it checks against the tokenizer on every file. It is a package of its
own because the workspace runner `tools/xtask` stays on the standard library
(engine ADR-0027); the runner only starts it:

- `cargo xtask aom-unsafe` measures `crates/aom/src` and fails when the
  result differs from the committed record.
- `cargo xtask aom-unsafe --write` records the measurement in
  `crates/aom/unsafe-baseline.txt` and `crates/aom/UNSAFE.md`. It writes
  nothing when the source is worse than the baseline.
- `--base <revision>` also compares the committed baseline with the one of
  that revision.

`cargo xtask codecs --codec avif --stage static` and `--stage pr` run the
check, and so does the `workspace` job of `ci.yml`, which passes the pull
request's base commit as `--base`. A pull request therefore cannot pass by
editing the baseline it is checked against. The revision that introduces
the baseline has nothing to compare with.

The check builds no C library. An optimized build of the tool measures the
303 files (about 60 MiB) in 4 to 9 s on a 20-core ARM64 host that ran other work at
the time; an unoptimized build took 30 s there. Both are indicative only. The
runner starts the optimized build.

### What is measured

The sources are the files that `src/lib.rs` reaches through `mod` and
`include!`, resolved as the compiler resolves them. A `.rs` file below `src`
that is not reached is an error, so no file escapes. Test code is left out
per item: `#[test]`, `#[bench]`, and a `#[cfg(..)]` that cannot hold without
`test` or one of the crate's test-only features (`port-test-bridges`,
`port-macro-tests`; a feature the tool does not know is an error). Five files
are test-only today (`test_macros.rs` and the four `macros-*.rs`).

One source is measured as written: an item under `#[cfg(target_arch)]` or
`#[cfg(debug_assertions)]` counts whether or not a given build compiles it.
This settles the question of the four copies of the translation that the
issue raised: since ADR 0063 there is one tree.

- **Function body.** The block of a `fn` that has one: a free function, a
  method, a default method of a trait, a function nested in another body.
  The braces are not part of it.
- **Function-body line.** A source line with at least one token of a function
  body. Blank lines and lines that hold only comments, doc comments included,
  have none. An item nested in a body (a `static` table, a type, an `extern`
  block, a `use`, a macro definition) is a declaration and does not count; a
  nested function counts as its own function.
- **`unsafe` line.** A function-body line with a token in the body of an
  `unsafe fn` or in an `unsafe` block, from the keyword to the closing brace.
  A line with safe and `unsafe` code is `unsafe`. A closure inherits its
  surroundings; a nested function does not.
- **Safe share.** Safe function-body lines divided by all function-body
  lines, over the whole crate. It is compared exactly, not as the rounded
  percentage.
- **`unsafe` region.** An outermost piece of code the compiler does not
  check: the body of an `unsafe fn`, an `unsafe` block that is not inside
  another region (also outside a function, as in the initializer of a
  `static`), or an `unsafe impl`. An `unsafe` block inside an `unsafe fn` is
  not a second region. Declarations without code are not regions: `unsafe
  trait`, an `unsafe fn` without a body, `extern` blocks, function pointer
  types, `#[no_mangle]`.
- **Module.** A source file. Inline modules belong to their file.
- **`SAFETY:` comment.** A region has one when a comment with that marker
  lies inside the region, in the comment lines directly above its first
  line, or, for a block, directly above the first line of the statement or
  item that contains it. The tool cannot tell whether the comment is true or
  covers the whole region; that is review.
- **Macros** are measured as written, not as expanded, because macro input is
  not Rust syntax before expansion. Inside macro input the tool recognizes
  `unsafe { .. }`, `unsafe impl` and a function item with its qualifiers. A
  function that a `macro_rules!` generates therefore counts once, where it
  is defined, however often the macro is called (`src/simd` has 93 macro
  definitions). One macro, `intra_pred_fn!`, writes an `unsafe fn` around a
  block of its caller; for such a macro each block given to it outside a
  function counts as that function's body and as one region. A block given
  outside a function to a macro the file does not define is an error.

The unit tests of `tools/unsafe-ratchet` hold each of these definitions.

### What the ratchet holds

No change may

- lower the safe share of the crate,
- raise the number of `unsafe` regions of a module,
- raise the number of a module's regions without a `SAFETY:` comment,
- take `#![forbid(unsafe_code)]` from a module that has it, or
- add an identical copy of a function or table (since 2026-12-24).

The exception, by owner decision of 2026-12-24, is a change that
[merges identical copies](#merging-identical-copies).

A module the baseline does not know starts at zero. A change that improves a
number must record it with `--write`, in the same pull request, so that the
progress holds from then on; the check fails until it does. `UNSAFE.md` is
generated from the same measurement and compared byte for byte.

Three consequences of "may lower neither" are worth knowing before they
surprise someone. They follow from the decision above and are not softened
by the tool:

- A new kernel file written as `unsafe fn` lowers the safe share and adds a
  module with regions, so it is refused. The hand-translated and printed
  kernels of ADR 0056 and 0058 were all added in that form.
- Moving a region to another module raises that module's count, unless the
  move merges identical copies.
- Deleting safe code lowers the share, unless what is deleted are identical
  copies.

If one of them blocks wanted work, that needs an owner decision and a change
to this section, not a re-recorded baseline.

#### Merging identical copies

Owner decision of 2026-12-24. The translation left a copy of each C header's
inline functions and tables in every module that included the header. The rule
as first written kept most of these copies in place: the header's module gains
regions when it takes the one function that remains, and the safe share falls
when safe copies go.

A function may therefore move to another module, and the safe share may fall
with it, when identical copies disappear and the crate has fewer `unsafe`
regions afterwards. The tool checks this and takes nobody's word for it. When
the plain comparison with a revision (`--base`) finds something worse, it reads
the sources of that revision, merges there the copies that the change has
merged, and requires the change to be no worse than the result:

- A function counts as merged when it has fewer identical copies than before,
  at least one is left, and at most one is in a module that had none.
- The lines and regions of each copy that is gone are taken from its module.
  Those of the copy that moved are given to its new module, and nothing else
  is. The result is held like any baseline: the safe share of the crate and the
  counts of each module, not each function.
- If a region had a `SAFETY:` comment in one of the copies, the same region
  needs one in the copy that moved. This is checked whenever copies are merged,
  also when the numbers got no worse.
- A copy gets no credit when its numbers are not its own: when a module has two
  of them, or when it shares a source line with other code.

Two copies are identical when the kind, the name and the tokens after the
visibility are the same. Comments, line breaks and attributes do not matter,
except `#[target_feature]`: the SSE4.1 and the AVX2 version of a kernel are two
functions. Two more differences are ignored, both syntactic: the last comma of
a parameter list or of a table, and the number in the name of a C2Rust
temporary (`let fresh12 = ..`) where the name stands for that variable. The
tokens do not say whether a name means the same item in two modules; that is
review.

The other half of the decision is that the copies do not come back. The
baseline counts every function and `static` that stands identically in more
than one place, by name, and no change may raise a count. Against a revision
from before this record, the counts come from its sources. What stays on purpose
is listed there: `aom_once`, whose copies each have their own `Once`, the
initializer lists `INIT_ARRAY`, and copies below `src/simd`, where each file
mirrors one original file and `tools/x86_c2r` prints part of them. Methods,
nested functions, constants and macro input are not compared.

A merge is recorded with `cargo xtask aom-unsafe --write --base origin/main`.
Without `--base` the tool cannot see what was merged and refuses.

### Starting point

Measured at the commit of this amendment, on the tree of `8e88105c`:

| Measure | Value |
| --- | ---: |
| Function-body lines | 511,960 |
| Safe | 316 |
| `unsafe` | 511,644 |
| Safe share | 0.06 % |
| `unsafe` regions | 10,842 |
| Regions without a `SAFETY:` comment | 10,831 |
| Modules (source files) | 303 |
| Modules without an `unsafe` region | 7 |
| Modules under `#![forbid(unsafe_code)]` | 1 |

By origin (the categories of `UNSAFE.md`):

| Category | Regions | Without `SAFETY:` |
| --- | ---: | ---: |
| Translated C (`src/libaom`, except the RTCD units) | 7,846 | 7,846 |
| SIMD kernel (`src/simd`, except CPU detection) | 2,963 | 2,961 |
| CPU feature dispatch (RTCD units, `simd/aom_ports`) | 26 | 23 |
| Foreign call (handwritten modules) | 7 | 1 |

The figures in "Safety target" (7,683 of 11,598 translated functions `unsafe`
in the macOS Release profile) describe the four trees before ADR 0060 and
0063. In the one tree no function-body line of `src/libaom` is safe: its
7,726 functions with a body outside the test bridges are all `unsafe fn`, and
141 `unsafe` blocks initialize statics and constants. The 316 safe lines are 12 in
`jump.rs` and 304 in `src/simd`. For every module the region count equals an
independent count with `grep` of `unsafe fn` definitions and `unsafe {`
(less the 12 test bridges), except `simd/aom_dsp/arm/intrapred_neon.rs`, where
the 38 blocks given to `intra_pred_fn!` count, and `jump.rs`, whose only
`unsafe` is in its tests.

### Categories instead of reasons

"Safety target" asks `UNSAFE.md` for each region's reason. A reason is a
reviewed statement, and 10,831 regions have never been reviewed, so the tool
does not invent one. `UNSAFE.md` lists individually the 11 regions that state
their invariant in a `SAFETY:` comment, with that comment, and counts the
others per module under a category that says where they come from: translated
C, SIMD kernel, CPU feature dispatch, or a foreign call in a handwritten
module. A category is not a claim that the region must stay `unsafe`.

### `#![forbid(unsafe_code)]`

`src/jump.rs` is handwritten and has no region outside its tests; it now
carries `#![cfg_attr(not(test), forbid(unsafe_code))]`, the form the tool
accepts next to the plain attribute. The other six modules without a region
do not get it here: `lib.rs`, `simd/mod.rs`, `modules.rs` and `api.rs` are the
crate root, a parent of the kernels and two included files, where the
attribute would cover other modules; `libaom/aom_dsp/odintrin.rs` and
`libaom/av1/common/common_data.rs` are translated units, which change only
through a committed tool that records their digests (amendment of
2026-11-15), and each exports a `#[no_mangle]` static, which the
`unsafe_code` lint also rejects.

### Open

- The `SAFETY:` comments of 10,831 regions, each with a true invariant. In
  the translated units they can only be added through a committed tool.
- The reviewed reason of each region that stays, and the place of the
  benchmark result of a measured exception. No region is one today, so
  `UNSAFE.md` has no column for it.
- The end-to-end benchmark with the 2 % threshold (first open question
  below).
- Whether the two translated modules without a region can forbid `unsafe`
  once their statics are exported another way.

## Amendment: the nightly tier on the schedule (2026-12-03)

Issue #130. Before this amendment, part of the nightly tier above ran only
by hand: the independent C oracles, libaom's allocation and worker-creation
fault sweeps and the named ABI layouts were steps of
`avif-aom-translate-linux.yml`, which had only `workflow_dispatch`, and no
hosted job checked the Rust side of the golden outputs on macOS.

**C oracles, fault sweeps, ABI layouts.** `avif-aom-translate-linux.yml`
now also has `workflow_call`, and the deep tier of engine
[ADR-0027](../../../../docs/adr/0027-tiered-validation-and-rust-test-orchestration.md)
calls it with `mode: compile` (job `avif-deep` of `nightly-family.yml`,
Sunday and before every release candidate). `compile` is the complete run,
not `oracles`: its `translate` job builds both original profiles and the
consumers, runs the consumer-side oracle suites, both fault sweeps
(`check_aom_faults.py`, with and without `--thread-failures`), the focused
API registrations and `check_aom_abi.py` in both profiles, and then hands
over to two oracle jobs that run in parallel (convolution, rounding and
optical flow; directional prediction, scaling, masks and warp). `oracles`
runs only six of these suites and skips the fault sweeps and ABI layouts.
The last complete run, 45056762022 at `d886949e` (dispatched on
2026-11-22), took 95 minutes for `translate`, then 89 and 46 minutes for the
two oracle jobs. Both the `translate` job and the convolution oracle job
exceed the nightly tier's 60 minutes per job, so the run belongs to the deep
tier, whose budget is the hosted job limit; every job keeps its
240-minute timeout. A defect that only these suites find is therefore found
within a week, or before the next release candidate, instead of the next
night as "Consequences" expected. Moving it to the nightly needs the
`translate` job and the convolution oracle job split below 60 minutes each.
A red job opens or updates its `Deep: <job> failed` issue
(`scripts/ci/report_failed_jobs.py`), like every scheduled job of that tier.

**Rust golden outputs on macOS.** `avif-aom-golden-c.yml` gains the job
`AVIF: Rust golden (macos-26)`, which runs `tools/check_aom_golden.py` on
hosted macOS ARM64 wherever the macOS C reference job runs (the scheduled
nightly, through `nightly-avif.yml`, and dispatch with `macos: true`). The
Linux x86-64 Rust side already runs on every pull request. Locally on
macOS ARM64 at `8e88105c` the check reports 62 of 62 cases matching
`crates/aom/golden/release.json` for `macos-aarch64-release`, all
C-confirmed, with RTCD `simd(neon)`; the hosted job has not run yet.

Not changed: the macOS acceptance inventories (linkage and ownership) of
ADR 0056 still need recording again after the Neon RTCD globals; that is a
local recording under ADR 0055, not a scheduled job. The Neon kernel tests
and the SIMD identity corpus on macOS also stay local.

## Amendment: closing the scheduled macOS Neon and inventory gaps (2026-12-08)

Issue #130. This closes the remaining items left open by the 2026-12-03
amendment (PR #326).

**Hosted schedule confirmation.** Both scheduled paths added on 2026-12-03 have
now passed on live hosted runs:

- Scheduled deep run
  [47672832382](https://github.com/sebastian-software/ferrisma/actions/runs/47672832382)
  (2026-12-06, at `3ba5b6c1`): `avif-deep` passed all three jobs
  (`AVIF AOM translation: translate` 78 min,
  `AVIF AOM translation: directional, scaling, mask, and warp oracles` 65 min,
  `AVIF AOM translation: convolution, rounding, and optical-flow oracles` 90 min).
  Every job exceeds the daily nightly tier's 60-minute cap, confirming the
  deep-tier placement under engine ADR-0027.
- Scheduled nightly run
  [47970403870](https://github.com/sebastian-software/ferrisma/actions/runs/47970403870)
  (2026-12-08, at `70f53430`): `AVIF: C reference (ubuntu-24.04)` (3 min 33 s),
  `AVIF: C reference (macos-26)` (4 min 23 s), and
  `AVIF: Rust golden (macos-26)` (3 min 40 s) all passed.

**Hosted macOS Neon kernel tests.** `avif-aom-golden-c.yml`'s `rust-macos` job
(renamed `AVIF: Rust golden and Neon kernels (macos-26)`) now runs
`cargo test -p ferrisma-libaom --locked --profile release --test simd` and
`cargo test -p ferrisma-libaom --locked --profile checked --test simd` after
`tools/check_aom_golden.py` on the same `macos-26` runner. Running them in the
same job reuses the already-built `release` `ferrisma-libaom` artifacts and
allocates no second macOS runner (engine ADR-0027, amendment 2026-12-08).
Measured locally on macOS ARM64 (Apple M1 Ultra, macOS 27.2.1) at `84afae60`:
`check_aom_golden.py` passed 68 of 68 cases (all C-confirmed, RTCD `simd(neon)`);
`--profile release --test simd` passed 164 of 164 tests (1 min 34 s from clean,
43.35 s test time); `--profile checked --test simd` passed 164 of 164 tests
(2 min 10 s from clean, 81.55 s test time).

**Why `check_aom_simd_identity.py` is not gated on macOS.** Locally at
`84afae60`, `tools/check_aom_simd_identity.py` reports 74 of 76 cases
byte-identical between `simd(neon)` and `AOM_SIMD_CAPS_MASK=0`; the two
differences (`dog-1001x777`, speed 6, 8-bit, 1 thread and all threads) come
from the CNN/NN/Hadamard Neon kernels that intentionally match libaom's own
NEON build rather than `_c` under engine ADR-0041 D4 (see ADR 0056's header
note). On macOS, Neon-versus-original-Neon equivalence is verified by
`tools/check_aom_simd_original.py` locally under ADR-0041 D7.

**macOS acceptance inventories (linkage and ownership).** Re-recorded in
[ADR 0056](0056-dispatch-hand-translated-aom-simd-through-translated-rtcd.md#amendment-macos-arm64-linkage-and-ownership-inventories-after-neon-dispatch-2026-12-08)
for both Debug and Release at `84afae60` across all 24 standalone consumers
(2,728 Debug / 2,726 Release original globals plus 631 RTCD pointer globals,
777 `_neon` functions and `aom_arm_cpu_caps`, all inside `aom.*.rcgu.o`, zero
original codec objects loaded, zero non-system dynamic dependencies).

## Amendment: paired main-vs-PR end-to-end benchmark (2026-12-08)

Issue #132. "Tiers" and "Safety target" above ask for an end-to-end golden-corpus
benchmark comparing pull requests that touch AOM hot paths against `main`, with a
2 % median threshold for justifying `unsafe`, on the CI runner and on ARM64.

### Paired benchmark tool and CI workflow

`tools/bench_aom_pr.py` (unit tests in `tests/ports/bench_aom_pr_test.py`) runs
`examples/encode_still` over all 68 cases of the golden corpus defined in
`tools/check_aom_golden.py` using interleaved paired trials on a single host.
By default it runs 1 untimed warm-up followed by 5 `ABBA` rounds: inside each
round, every case runs `base` and `head` back-to-back, and the side run first
alternates per round (`base->head`, `head->base`, …). Running both binaries
interleaved on the same runner cancels hosted runner CPU heterogeneity
(AMD EPYC 7763, 9V74, 9V45) and linear thermal or load drift.

For every case and for the whole-corpus total (`sum` of `encode_us` per round),
the tool reports base and head medians, paired median delta (%), paired ratio,
per-case geometric mean, paired IQR, paired MAD, robust 1σ dispersion
(`max(IQR/2, 1.4826 * MAD)`), unpaired contrast IQR, host CPU and load average
before and after, and AVIF byte-length and RTCD parity. Deltas are classified
against ADR 0059's ±2.0 % threshold (`regression`, `improvement`,
`within_threshold`). A `--self-noise` mode pairs one binary against itself
(A-vs-A) to measure the host's or runner's paired noise floor directly.

`.github/workflows/avif-aom-bench-pr.yml` runs the paired benchmark on
`ubuntu-24.04`:

- **Pull requests:** triggers automatically when AOM hot paths or benchmark
  tooling change (`crates/aom/src/**`, `crates/aom/rtcd/**`, `src/**`,
  `examples/encode_still.rs`, `tools/optimize_aom_overheads.py`,
  `tools/enable_aom_dispatch.py`, `tools/x86_c2r/**`, `tools/bench_aom_pr.py`,
  `tools/check_aom_golden.py`, and the workflow file). It builds the PR head's
  `encode_still`, builds the PR base commit (`github.event.pull_request.base.sha`)
  in a detached `git worktree` sharing `target/`, runs `tools/bench_aom_pr.py`
  with both binaries, publishes the Markdown summary to `$GITHUB_STEP_SUMMARY`,
  and uploads `report.json` and `report.md` as artifact
  `aom-bench-pr-ubuntu-24.04`.
- **Non-blocking reporting:** `--fail-on-regression` stays off in CI, keeping the
  check informational per engine
  [ADR-0041](../../../../docs/adr/0041-v1-quality-gate-equivalence-with-the-ported-original.md)
  section 6 ("performance is reported, not gated") while flagging deltas above
  ±2.0 % in the summary.
- **Hosted Linux x86-64 noise-floor calibration:** `workflow_dispatch` accepts
  `self_noise=true` (plus `rounds`, default `5`) to measure the hosted
  `ubuntu-24.04` paired noise floor on demand:

```sh
gh workflow run avif-aom-bench-pr.yml --ref main -f self_noise=true -f rounds=5
```

### ARM64 local procedure and initial noise-floor observation

macOS ARM64 benchmarking stays a reproducible local procedure (matching
ADR 0055 and engine ADR-0027):

```sh
# 1. Measure the local ARM64 paired noise floor (A-vs-A, 68/68 golden cases):
cd codecs/libavif-rs
python3 tools/bench_aom_pr.py --self-noise --rounds 5 --warmups 1 \
  --output build/bench-aom-pr/self-noise-arm64.json \
  --markdown build/bench-aom-pr/self-noise-arm64.md

# 2. Compare the working tree against main (interleaved ABBA on the same host):
python3 tools/bench_aom_pr.py --base-ref main --rounds 5 --warmups 1 \
  --output build/bench-aom-pr/compare-arm64.json \
  --markdown build/bench-aom-pr/compare-arm64.md
```

**Observed ARM64 `--self-noise` run (2026-12-08, indicative; loaded host).**
Run at `cd3aa5bef2c1` on Apple M1 Ultra (20 cores, macOS 27.2.1,
`rustc 1.100.0-nightly (5a2be9f5f 2026-09-06)`, RTCD `simd(neon)`), 68/68 cases,
5 ABBA rounds, 1 warm-up (`python3 codecs/libavif-rs/tools/bench_aom_pr.py
--self-noise --binary target/release/examples/encode_still --rounds 5
--warmups 1 --schedule abba`), total wall clock 4 min 20 s (~24.3 s per full
68-case pass):

| Measure | Observed value |
| --- | ---: |
| Host load average (1m/5m/15m) | `37.02 22.71 14.26` → `27.12 29.24 20.17` (loaded) |
| Whole-corpus median total (`self-A` / `self-B`) | 24,332.9 ms / 25,060.1 ms |
| Paired median delta / ratio | `+0.09%` / `1.0009x` |
| Per-case geometric mean delta / ratio | `+0.20%` / `1.0020x` |
| Per-round paired deltas (`R1..R5`) | `+2.29%`, `-7.06%`, `-6.69%`, `+0.09%`, `+6.54%` |
| Paired IQR / MAD / 1σ noise floor | `8.98%` / `6.45%` / `±9.56%` |
| Median per-case 1σ noise | `±3.09%` |
| Output byte parity / RTCD parity | `68/68` identical / `68/68` `simd(neon)` |
| Self-noise verdict | `noise_exceeds_threshold` (loaded host) |

Even under heavy concurrent build load (load average 27–37 on 20 cores), the
5-round ABBA paired median converged to `+0.09%`, while per-round spread
(`±9.56%`, dominated by `weld-4096x2736` at ~8.5 s / ~35 % of total corpus time)
exceeded the ±2.0 % threshold and was flagged by the tool's dispersion check.
An `unsafe` justification under ADR 0059's 2 % rule on ARM64 therefore requires
running on a quiet host (load average well below core count) and recording
`noise_floor_pct < 2.0%` alongside the paired median delta. Both the quiet-host
ARM64 calibration and the first hosted Linux x86-64 `self_noise=true`
calibration remain to be recorded once run on unloaded hosts.

## Amendment: patched C reference workflow (2026-12-08)

Issue #127. "Reference and golden outputs" and "Upstream features" above define
the bit-exact reference as the pinned `libaom 3.15.2` snapshot plus any
upstream commits ported to Ferrisma, applied in C, with patch hashes recorded
in golden provenance and golden diffs reviewed alongside the Rust port.

### Patch directory, tooling, and provenance

- **Patch directory (`crates/aom/patches/`):** documented in
  [`crates/aom/patches/README.md`](../../crates/aom/patches/README.md).
  Ordered patches use `NNNN-short-description.patch` (four zero-padded digits,
  unique sequence numbers, lowercase ASCII description). The directory is
  currently empty (0 patches for unmodified `libaom 3.15.2`), which yields
  `"applied_patches": []` in golden provenance.
- **Patch-application and golden-diff tool (`tools/aom_c_patches.py`, unit
  tests in `tests/ports/aom_c_patches_test.py`):** discovers and hashes ordered
  `*.patch` files, stages a clean verified copy of `upstream/aom` from
  `provenance/aom-source.json` into an isolated temporary directory (never
  mutating `upstream/aom` in place), applies patches strictly with zero fuzz
  (`git apply --check -p1` then `git apply -p1`, with `patch -p1 -F 0`
  fallback), builds an isolated portable non-contracting Release C reference
  (`AOM_TARGET_CPU=generic`, `-ffp-contract=off`, `CONFIG_TUNE_VMAF=0`), and
  computes/renders reviewable golden diffs.
- **Golden check integration (`tools/check_aom_golden.py`):** accepts
  `--patches-dir`, `--rebuild-c-ref`, `--jobs`, and `--diff-golden`. Passing
  `--patches-dir` (or `--rebuild-c-ref`) implies `--implementation c` if
  `--implementation` is omitted and builds the C reference in a temporary
  directory. Golden provenance records
  `applied_patches: [{"file": "...", "sha256": "..."}, ...]` under
  `c_reference.<profile>`, while treating missing `applied_patches` in existing
  `crates/aom/golden/release.json` records as `[]` for backward compatibility
  without refreshing existing golden hashes.

### Local end-to-end dry-run (2026-12-08)

Executed on macOS ARM64 (`macOS-27.2.1-arm64-arm-64bit`, Apple clang 21.0.0
`clang-2100.4.1.1`) at base commit `752c0e47` using a temporary, uncommitted
marker-comment patch (`0001-dry-run-marker-comment.patch` adding a comment line
above `aom_codec_version_extra_str` in `aom/src/aom_codec.c`, SHA-256
`6f8ee21854420ba02d4d051ae9c89b131f1e63542e9e9307e85e599b40321fd1`):

```sh
cd codecs/libavif-rs
python3 tools/aom_c_patches.py list --patches-dir /tmp/aom-dry-run-127 --json
python3 tools/check_aom_golden.py --patches-dir /tmp/aom-dry-run-127 \
  --diff-golden --output /tmp/aom-dry-run-127/report.json
python3 tools/verify_upstream.py
```

Observed results:

- Staged 1,520 verified files of `upstream/aom` (`af3dc9aa`) into a fresh
  isolated temporary directory, cleanly applied `0001-dry-run-marker-comment.patch`
  with zero fuzz, compiled portable non-contracting Release `libaom.a`
  (`config_sha256` `c1acff879c872dcbced66f96d4fb2cbcf9be0ffb2c10415d5185765b70409259`,
  matching `crates/aom/golden/release.json`), compiled `libavif_internal.a`,
  and linked `tools/encode_still.c`.
- Ran all 68 golden cases in 75 s: `68 of 68 C reference outputs match
  crates/aom/golden/release.json for macos-aarch64-release; 68 of 68 equal the
  Rust golden outputs (C-confirmed)`.
- `--diff-golden` reported `68 observed / 68 recorded — 68 unchanged, 0 changed,
  0 added, 0 removed` and surfaced the exact provenance delta
  (`Recorded patches (0)` → `Observed patches (1): + 0001-dry-run-marker-comment.patch
  sha256=6f8ee21854420ba02d4d051ae9c89b131f1e63542e9e9307e85e599b40321fd1`), and
  the JSON report recorded `reference.applied_patches` with the matching entry.
- `tools/verify_upstream.py` confirmed all pinned upstream snapshots remained
  unmodified (`429` libavif, `1,520` libaom, `359` dav1d, `343` libwebp files).

## Amendment: hosted ubuntu-24.04 paired noise-floor calibration (2026-12-09)

Issue #132. Three live hosted `AVIF: AOM paired benchmark (ubuntu-24.04)` runs
(`.github/workflows/avif-aom-bench-pr.yml`) have now completed on pull requests
that changed no AOM, libavif, or `encode_still.rs` code, giving 15 interleaved
`ABBA` paired rounds (3 runs × 5 rounds, 1 warm-up, 68/68 golden cases,
`rustc 1.100.0-nightly (5a2be9f5f 2026-09-06)`, RTCD `simd(avx2)`, artifact
`aom-bench-pr-ubuntu-24.04`) across two distinct hosted runner CPU models:

| Run (Job) | PR / Date | Runner CPU (4 cores) | Base / Head median | Paired median Δ | IQR / MAD / 1σ noise | Round Δ range | Geomean Δ (med case 1σ) | Bench / Job wall clock |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| [48126964755](https://github.com/sebastian-software/ferrisma/actions/runs/48126964755) (`147692481923`) | #388 (2026-12-08) | AMD EPYC 9V74 | 30,740.6 / 30,746.9 ms | `-0.14%` | 0.21% / 0.05% / `±0.10%` | `-0.20%`..`+0.03%` | `-0.28%` (`±0.71%`) | 331.5 s / 8 min 35 s |
| [48142578018](https://github.com/sebastian-software/ferrisma/actions/runs/48142578018) (`147747954932`) | #394 (2026-12-08) | Intel Xeon 6975P-C | 27,134.9 / 27,172.4 ms | `+0.09%` | 0.19% / 0.10% / `±0.15%` | `-0.12%`..`+0.21%` | `-0.50%` (`±0.52%`) | 291.1 s / 7 min 35 s |
| [48308397997](https://github.com/sebastian-software/ferrisma/actions/runs/48308397997) (`148318749005`) | #439 (2026-12-09) | Intel Xeon 6975P-C | 27,249.1 / 27,240.1 ms | `+0.06%` | 0.04% / 0.02% / `±0.03%` | `-0.07%`..`+0.18%` | `+0.16%` (`±0.54%`) | 292.3 s / 7 min 31 s |

Every run achieved `68/68` output byte-length parity and `68/68` `simd(avx2)`
RTCD parity, and finished inside ADR 0059's ~10-minute pull-request loop target
(including clean release builds of both `head` and `base`).

### Threshold justification and answer to the hosted-runner question

- **Unpaired runs cannot support a 2 % rule.** On identical AOM code, the
  whole-corpus runtime shifted by **+13.3 %** between hosted runner CPUs
  (`30,740.6 ms` on AMD EPYC 9V74 vs `27,134.9 ms` on Intel Xeon 6975P-C) —
  nearly 7× larger than ADR 0059's ±2.0 % threshold.
- **Same-runner paired `ABBA` runs are well below 2 %.** Across all 15 pooled
  hosted rounds, the per-run paired median delta stayed within `[-0.14%, +0.09%]`,
  the robust 1σ noise floor stayed within `±0.03%` to `±0.15%` (`0.032%`,
  `0.105%`, `0.152%`), and the worst single-round `|Δ|` was `0.21%` — more than
  an order of magnitude below ±2.0 % (>13× margin on 1σ noise, >9× margin on the
  worst individual round).
- **Decision:** ADR 0059's ±2.0 % whole-corpus median threshold remains
  unchanged and is well supported by same-runner paired `ABBA` benchmarking on
  hosted `ubuntu-24.04` runners (`CALIBRATED_HOSTED_NOISE_FLOOR_PCT = 0.15` in
  `tools/bench_aom_pr.py`).

### Per-case noise characteristics and tool refinements

Auditing the per-case tables of the three null runs showed two distinct regimes:

- **Substantial cases (`>= 50 ms`, 44–46 of 68 cases, ~98.2 % of corpus encode
  time):** zero cases exceeded ±2.0 % in any of the three runs (worst `|Δ|` was
  `1.64%`).
- **Short cases (`< 50 ms`, 2.8–42.9 ms at speeds 9–10 or small 4-thread frames,
  ~1.8 % of corpus time):** microsecond OS/cache jitter and odd-round (3
  `base->head` vs 2 `head->base`) first-call effects produced 3–13 % per-case
  dispersion and accounted for all 20 per-case flags across the three runs
  (`2`, `8`, and `10` cases), 14 of which were smaller than their own per-case
  1σ noise.

`tools/bench_aom_pr.py` (and `tests/ports/bench_aom_pr_test.py`) now reflects
this calibration:

- Reports `exceeds_threshold` and `signal_above_noise` per case, plus
  `cases_slower_above_noise`, `cases_faster_above_noise`, and
  `noise_within_threshold` (`noise_floor_pct < threshold_pct`) in `aggregate`.
- Adds a `Noise (1σ)` column to per-case Markdown tables and prints the
  noise-filtered counts alongside raw counts (`N slower (M above 1σ noise)`).
- Emits an explicit warning in `compare` mode whenever `noise_floor_pct >=
  threshold_pct` (for example on a heavily loaded local ARM64 host), so a noisy
  run cannot be cited under ADR 0059's 2 % rule without re-running on a quiet
  host.
- Fails fast if a binary's reported `rtcd` selection changes between rounds.

ADR 0059's ±2.0 % rule continues to be evaluated on the **whole-corpus paired
median total** with `noise_within_threshold = true`; investigating a regression
on a single sub-50 ms case should inspect its `Noise (1σ)` column and re-run
with `--filter` and higher `--rounds` if needed.

### Workflow audit

Auditing `.github/workflows/avif-aom-bench-pr.yml` against the three live runs
confirmed SHA-pinned actions, least-privilege `contents: read`, clean
`actionlint`, full hot-path and benchmark/golden trigger coverage, readable
`$GITHUB_STEP_SUMMARY` output, and `aom-bench-pr-ubuntu-24.04` artifact
uploads (`report.json` and `report.md`). No workflow edits were required.

## Amendment: fail-closed C-equivalence golden gate and workflow alignment (2026-12-11)

Issue #502. Before this amendment, `tools/check_aom_golden.py` did not
mechanically enforce C equivalence (engine
[ADR-0041](../../../../docs/adr/0041-v1-quality-gate-equivalence-with-the-ported-original.md))
or the rule against refreshing a diverging golden to turn a failure green:

- In Rust mode (`--implementation rust`), cases whose observed output differed
  from `c_reference_sha256` (or lacked `c_reference_sha256`) were collected in
  `unconfirmed` and printed only when `0 < len(unconfirmed) < len(cases)` —
  printing nothing when all cases were unconfirmed — without affecting the exit
  code. Re-recording a diverging Rust golden with `--record --replace` therefore
  left the PR tier green.
- In C mode (`--implementation c`), `differs_from_rust` was printed to stderr
  without affecting the exit code, so the nightly C job also stayed green when
  `avif_sha256` diverged from `c_reference_sha256`.
- `.github/workflows/avif-aom-golden-c.yml` lost its `pull_request` trigger in
  `8e253d58` (2026-11-10) when codec validation moved to tiered orchestration,
  leaving only `workflow_dispatch` and `workflow_call`, even though this ADR's
  2026-11-09 amendment and `check_aom_golden.py`'s docstring still stated it
  ran on pull requests changing the golden record. The same commit moved
  `.github/workflows/avif-aom-simd-linux.yml` to `nightly-avif.yml`, while the
  tier table above still listed the SIMD/scalar identity corpus and `checked`
  kernel tests under every push.

### Mechanical enforcement

- **Committed divergence allowlist (`crates/aom/golden/c-divergence-allowlist.txt`):**
  an explicit, reviewed list for any future intentional Ferrisma encoder
  divergence ("Ferrisma's own encoder changes" above). Format is
  `<case label> | <reason and ADR/PR reference>` with `#` comments and blank
  lines ignored; missing files, malformed lines, empty labels or reasons, and
  duplicate entries fail closed. The file is empty today because all 68 cases
  in `crates/aom/golden/release.json` are C-confirmed.
- **Fail-closed Rust mode (`--implementation rust`):** any case whose output
  differs from `c_reference_sha256`, or whose record lacks
  `c_reference_sha256`, exits non-zero and prints every failing case to stderr
  (including when all cases are unconfirmed) unless the case has a recorded
  `c_reference_sha256` and is explicitly listed in the allowlist. Missing
  `c_reference_sha256` always fails, even if listed.
- **Fail-closed C mode (`--implementation c`):** any case where the C
  reference output differs from the Rust golden (`differs_from_rust`) exits
  non-zero and prints every diverging case to stderr unless the case has a
  recorded `c_reference_sha256` and is explicitly listed in the same allowlist.
- **Stale allowlist rejection:** in both Rust and C modes, any allowlist entry
  whose case no longer diverges from the reference or does not exist in the
  golden matrix fails with exit code 1, matching `tools/xtask/assembly-allowlist.txt`.
- **Unit tests (`tests/ports/check_aom_golden_test.py`):** cover all 68
  committed C-confirmed cases with the empty allowlist, single and all-case
  unconfirmed Rust failures, missing `c_reference_sha256`, unallowlisted C-mode
  `differs_from_rust` failures, explicit allowlist acceptance, stale allowlist
  rejection (both matching and nonexistent cases), and allowlist parser errors.
  They run automatically under `cargo xtask codecs --codec avif --stage static`
  and `ci.yml`'s `workspace` job (`unittest discover -s tests/ports -p '*_test.py'`).

### Workflow and tier alignment

- `.github/workflows/avif-aom-golden-c.yml` restores a `pull_request` trigger
  scoped to `codecs/libavif-rs/crates/aom/golden/**` (covering `release.json`
  and `c-divergence-allowlist.txt`), `codecs/libavif-rs/crates/aom/patches/**`,
  `codecs/libavif-rs/tools/check_aom_golden.py`,
  `codecs/libavif-rs/tools/aom_c_patches.py`,
  `codecs/libavif-rs/tools/encode_still.c`, and the workflow file itself. On
  pull requests it runs the Linux x86-64 C reference job (`ubuntu-24.04`) with
  least-privilege `contents: read` permissions and per-PR concurrency
  cancellation; `macos-26` C and Rust jobs continue to run from
  `nightly-avif.yml` and `workflow_dispatch` (`macos: true`).
- The tier table above and `tools/check_aom_golden.py`'s docstring are updated
  to reflect both the restored PR trigger on `avif-aom-golden-c.yml` and the
  nightly placement of `avif-aom-simd-linux.yml` under `nightly-avif.yml`.

## Amendment: owned-sources replay gate (2026-12-11)

Issue #501. The 2026-11-15 amendment requires translated AVIF sources (libaom,
dav1d, libavif including all profile copies, and SharpYUV) to change only
through committed, re-runnable tools, never by hand. Before this amendment,
every CI check evaluated the PR head against itself:

- `tools/check_translation.py` compared each unit only against the digest
  recorded in the same tree.
- `tools/stable_rust.py --check`, `tools/optimize_aom_overheads.py --check`,
  and `tools/aom_codec_features.py --check` re-applied their rewrites to the
  current tree and checked that nothing further changed.
- `tools/enable_aom_dispatch.py --check` verified RTCD setup and caller
  rewrites, while `--rehash` and `tools/stable_rust.py` could refresh digests
  for arbitrary hand edits across every manifest.

Editing any line of `crates/aom/src/libaom/...` or any of the 16 libavif
profile copies under `src/profiles/**`, refreshing digests with
`tools/stable_rust.py` or `tools/enable_aom_dispatch.py --rehash`, and
committing therefore passed every static CI check.

### Replay gate mechanics

`tools/check_owned_sources_replay.py` (unit tests in
`tests/ports/check_owned_sources_replay_test.py`) closes the bypass by
replaying from `--base`:

- **Fast path:** unless `--force-replay` is set, if no translation manifest
  (`TRANSLATION.json`, `translations/*.json`, `crates/*/TRANSLATION*.json`),
  manifest-listed translated Rust unit (882 files across libaom, dav1d,
  libavif, and SharpYUV), AOM dispatch header
  (`crates/aom/reference/one-source/{macos,linux}/dispatch/config/*.h`), or
  declarative tool config (`crates/dav1d/dispatch.txt`,
  `crates/aom/rtcd/{arm64,x86_64}.pl`, `tools/stable_rust_edits.json`) changed
  between `--base` and `--head` (the working tree by default), the check exits
  0 immediately.
- **Isolated replay:** when any guarded file changes (or `--force-replay` is
  set), the tool materializes `--base`'s `codecs/libavif-rs` tree into a fresh
  temporary directory via `git archive` without touching the caller's checkout,
  overlays `--head`'s `tools/**` and declarative dispatch inputs (never
  overlaying translated sources, manifests, or generated dispatch headers), and
  runs the declared writing tools in order:
  1. `tools/stable_rust.py`
  2. `tools/optimize_aom_overheads.py`
  3. `tools/aom_codec_features.py`
  4. `tools/enable_aom_dispatch.py` (macOS Neon, then `--linux` x86;
     deterministic sorted function order; fails closed on unsupported overlay
     removals)
  5. `tools/enable_dav1d_dispatch.py --apply`
  6. `tools/prefix_c_abi_symbols.py` (prefixes all defined C symbols with
     `ferrisma_*` unless `--features c-abi` is enabled, and binds internal
     `extern "C"` / `extern "C-unwind"` declarations via `link_name`)
- **Printed x86 SIMD kernels:** `tools/x86_c2r/assemble.py --check` already
  regenerates every printed file in `crates/aom/src/simd/**` from scratch from
  `upstream/aom` and `tools/x86_c2r/**` (run directly in `.github/workflows/ci.yml`'s
  `workspace` job and optionally invokable via `--with-x86-c2r`).
- **Byte-for-byte verification:** every manifest, every manifest-listed
  translated Rust file, every AOM dispatch header, and the canonical RTCD
  overlays in `--head` must equal the replayed output byte for byte; any added
  or removed manifest/unit, digest tampering, or hand edit fails closed with
  per-file diagnostics and bounded unified diffs.

### CI and local orchestration

- `.github/workflows/ci.yml`'s `workspace` job now runs
  `tools/aom_codec_features.py --check` alongside the other per-tool checks and
  runs `tools/check_owned_sources_replay.py --base "$PR_BASE"` on pull requests
  (fetching `github.event.pull_request.base.sha` at depth 1), `--base "$PUSH_BASE"`
  on `main` pushes (`github.event.before`), and `--base HEAD --force-replay` on
  `workflow_dispatch`.
- `cargo xtask codecs --codec avif --stage static` and `--stage pr` now run
  `tools/enable_dav1d_dispatch.py --check` and
  `tools/check_owned_sources_replay.py --base <rev>` (accepting `--base <rev>`
  or `FERRISMA_AVIF_REPLAY_BASE`, defaulting to `HEAD` to catch uncommitted
  hand edits while taking the fast path on a clean tree), plus the
  `tests/ports/*_test.py` suite including `check_owned_sources_replay_test.py`.
- Replaying the real repository against itself at `532bbefa`
  (`python3 -I codecs/libavif-rs/tools/check_owned_sources_replay.py --base HEAD --force-replay`)
  verified all 882 translated units, 36 manifests, and 6 AOM dispatch headers
  with zero byte differences.

## Open questions

No issue tracks these; they are open.

- What the quiet-host local ARM64 paired noise floor is (the 2026-12-08 ARM64
  run above ran on a heavily loaded host; the reproducible local procedure and
  `noise_within_threshold` guard are in place, and an unloaded ARM64 recording
  can be appended here when measured).
- Whether the end-to-end corpus needs more images or settings once Ferrisma's
  settings settle. The first corpus is described in the amendment above.

Resolved:

- The macOS and Linux C references and the Rust port produce the same 62
  outputs (68 after the 2026-12-04 Ferrisma-settings additions) under the
  non-contracting floating-point profile.
- Hosted `ubuntu-24.04` runners stay more than an order of magnitude below the
  ±2.0 % threshold under same-runner paired `ABBA` runs (`±0.03%` to `±0.15%`
  1σ across runs `48126964755`, `48142578018`, and `48308397997`, cancelling
  the +13.3 % unpaired cross-runner CPU gap between AMD EPYC 9V74 and Intel
  Xeon 6975P-C).

## Amendment log

- 2026-12-29 — The package `oracle` compares `ferrisma-libaom` directly with the original
  libaom 3.15.2, which `oracle/build.rs` builds from the 163 portable upstream C units in
  `upstream/aom` without SIMD (generating portable RTCD headers via `upstream/aom/cmake/rtcd.pl`
  with `-ffp-contract=off` and no assembly). This prepares the removal of libaom's C interface
  (#743) just as the 2026-12-27 dav1d comparison (#741) prepared dav1d's removal.
  Original `libavif` in `oracle` now links against the original C `libaom` directly instead of
  redirecting to `ferrisma-libaom`'s `ferrisma_*` symbols, and the declarations test verifies
  distinct entry-point addresses on both sides to guard against accidental `c-abi` interposition.
  Because upstream libaom's own SIMD differs from its generic C on some paths, the default
  portable build sets `AOM_SIMD_CAPS_MASK=0` before `main()` when neither `AOM_SIMD_CAPS` nor
  `AOM_SIMD_CAPS_MASK` is set to a non-empty value (scalar vs scalar, engine ADR-0041).
  `ORACLE_AOM` links a prebuilt native SIMD archive from `tools/build_aom.py --library-only
  --simd ...` to compare SIMD vs SIMD.
  `oracle/tests/aom.rs` compares declarations, default configs field by field, still and
  multi-frame/layered encoding (packets, metadata, and error strings), invalid configs and
  options, random and damaged stream decoding, `aom_codec_peek_stream_info`, and the fetched
  `dav1d-test-data` streams (`--include-ignored`). Four constraints come from upstream libaom
  itself: `AOM_CONTENT_FILM` seeds grain from libc `rand()` (grain is tested deterministically
  via `AV1E_SET_FILM_GRAIN_TEST_VECTOR`), multi-threaded decoding of damaged streams can race
  across tile workers (`DecodeConfig::for_damaged_streams` keeps them single-threaded),
  `qm-max` is capped at 14 for non-all-intra QM to avoid C's OOB table read (2026-12-25 entry),
  and debug builds assert 64×64 superblocks for variance boost (`allintra_vis.c:1081`),
  in-bounds quantizers after mid-stream VBR/CBR bound changes (`ratectrl.c:1769`), and
  subpel MV range on tiny temporal-filtered frames (`temporal_filter.c:126`).
- 2026-12-27 — `ferrisma-dav1d` has no C interface any more, as decided on 2026-12-26. Its
  interface is `src/decoder.rs`: `Decoder` takes the data of a stream and returns `Picture`s,
  and a caller needs no `unsafe`. The adapter in libavif (`src/codec_dav1d.rs`) and the fuzz
  targets use it. The crate exports no symbols; only the test feature `port-test-bridges`
  exports the kernels for the original's checkasm. The feature `c-abi` stays in
  `ferrisma-libaom` alone.
  At the end of a stream, a caller asks for the last pictures with `Decoder::drain`. In C, the
  second call without new data does this, which also happens in the middle of a stream.
  What only C callers could use is gone: own memory allocators, user data, the separate
  function for film grain, and the duration, offset and size of a packet.
  Without the C interface, the tools that linked C programs with the port are gone too. What
  they checked is checked like this now: the streams of the original's tests and random ones
  by `oracle/tests/dav1d.rs`, also with the original's assembly and without SIMD; failing
  memory and threads by `oracle/tests/dav1d_faults.rs`, under AddressSanitizer
  ([ADR 0034](0034-exercise-the-original-static-fault-fuzzer.md)); the interface itself by
  `crates/dav1d/tests/decoder.rs`; and the absence of symbols by `tests/symbol_isolation.rs`.
  The layout of the structures is not compared with C any more, because no C code sees them.
  The new test found an error of the original: if there is no memory for the tasks of the
  threads, `dav1d_decode_frame` loses this error and returns a picture that it has not
  decoded, and with film grain it reads outside of its memory. The port returns the error.
  Another difference: new memory for pictures is zero. In a damaged stream with several frames at
  a time, a picture can depend on one that was never written, and safe code would see that memory.
- 2026-12-27 — The package `oracle` compares `ferrisma-dav1d` with the original dav1d, which it
  builds from `upstream/dav1d` without SIMD. This prepares the removal of dav1d's C interface:
  the programs of the original (`dav1d`, `seek_stress`, the fuzzer) and `tests/ports/dav1d_api.c`
  call the port through it.
  Both decode the same packets step by step. After each step, the results, errors, messages,
  headers, metadata, events and samples must be the same. The streams come from the encoder of
  this repository with random settings, and are also damaged at random. The nightly run adds the
  932 streams of dav1d's own tests, with their settings and with random ones.
  `ORACLE_DAV1D` compares with a library that has the original's assembly, and
  `ORACLE_CPU_MASK=0` with `--cfg dav1d_portable` turns the port's SIMD off.
  Two differences come from the original itself. With several frames at once, the error of a
  broken frame can be `EINVAL` or `ENOMEM`, depending on the thread that finds it. And in this
  mode the original can wait forever after a damaged frame, and so can the port. So damaged
  streams only have one frame at a time here, like in libavif.
  libavif's own comparison now also uses the original dav1d instead of the port.
- 2026-12-27 — The package `ferrisma-libavif-sharpyuv` is removed, with the C interface of
  SharpYUV, the translated reference in it, its C programs and tools, and the workflow
  `avif-sharpyuv.yml`. `src/sharp_yuv.rs` replaces `reformat_libsharpyuv.rs`: it calls the
  safe core that WebP and AVIF share ([ADR-0033](../../../../docs/adr/0033-shared-sharpyuv-conversion-core.md))
  directly with the samples of the image, and forbids `unsafe`.
  The package `oracle` now builds the original C SharpYUV instead of using the Rust package,
  so its random images compare the whole way from RGB to the planes with C. The tests of the
  WebP port still compare matrices, gamma tables and conversions one by one. The core has
  tests of its own now, with the results of C as hashes.
  Two things differ from the original on purpose, where C reads behind its tables or makes a
  black picture: samples of RGB that are too large for the depth count as the largest one,
  and a transfer function that SharpYUV does not know is not supported.
  If the memory for the conversion is missing, the error is now "out of memory", as elsewhere,
  and not a failed conversion. The time is the same within about 1 % (Apple M1 Ultra).
- 2026-12-27 — The scaler of libyuv is safe Rust. `src/libyuv.rs` replaces the five
  translated files in `src/libyuv/`. libavif only asks for the box filter, and libyuv then
  chooses a simpler filter for most sizes; the new code has just the filters that can come
  out of this choice, once for 8 and 16 bits. `scale.rs` and `libyuv.rs` forbid `unsafe`.
  The samples are the same as in C. The random images of `oracle/tests/samples.rs` now
  also have the sizes for which libyuv has special cases, and heights for which the sum of
  a column of 8-bit samples wraps around.
  For 1200x900 pixels on an Apple M1 Ultra, scaling takes about the same time as before
  (at most 4% more), 26% to 33% less when the size is less than half, and 80% to 89% less
  for exactly twice the size.
- 2026-12-26 — The encoder and the codecs behind it are Rust types. `avifEncoder`,
  `avifRWData`, `avifCodec` with its function pointers, and the C functions around them
  (`write.rs`, `rawdata.rs`, most of `avif.rs`, the allocator and the arrays) are gone.
  dav1d and libaom are now two traits in `src/codec.rs`: `SampleDecoder` and `ImageEncoder`.
  `safe` and `src/encoder.rs` forbid `unsafe`. It remains in the modules that call the codecs
  (`src/codec_dav1d.rs`, `src/codec_aom.rs`), and for the planes that a codec returns.
  `safe::RwData` is removed, because the encoder returns a `Vec<u8>`. The engine's write
  package no longer copies the file.
  Settings that only the C interface had are removed as well: the ranges of quantizers, the
  scaling mode, a size other than that of the image, and the times in a file, which are
  always the current one. So are the cases for other versions of libaom.
  One thing differs from the original on purpose. If a sample for alpha has no image, C
  returns the last one of libaom again. libaom may have reused or freed its memory by then,
  so the picture could be wrong. This is now an error, as it already is with dav1d. Only
  files with errors have such samples, and the comparison with the original allows the
  difference only for these files and libaom.
  The encoded files are the same as before. On an Apple M1 Ultra, encoding took the same time
  for 1024x768 and 64x64 pixels with alpha, and about 7% less for 16x16 pixels.
- 2026-12-26 — The decoder is a Rust type. `avifDecoder`, `avifIO`, `avifDiagnostics` and the
  C functions around them (`read.rs`, `io.rs`, `raw_diag.rs`) are gone, and
  `src/decoder.rs`, `src/input.rs`, `src/items.rs`, `src/tracks.rs`, `src/tiles.rs` and
  `src/diag.rs` forbid `unsafe`. `safe::Decoder` has no `unsafe` either. Its functions, results
  and messages are the same.
  In C, samples point into buffers of the reader or of an item, and comments say how long
  these stay valid. Now a file in memory is borrowed for the lifetime `'io`, and data from an
  `IoSource` is copied once into memory that items, samples and codecs share. A codec keeps
  its share of all data that it has decoded, because dav1d and libaom can still point to it.
  C allocates the whole size of an item before it reads the first byte. The port only
  allocates what the source has returned, because a file can claim any size.
  A panic in an `IoSource` unwinds through the decoder. Before, the C functions made it
  necessary to catch it and to raise it again.
  `unsafe` remains where a codec decodes a sample (`Codec::decode`): the planes that it
  returns are only valid until the next one.
  The time to parse a file is the same or up to 12 % less for four files of libavif's tests
  on an Apple M1 Ultra, and the time to decode them did not change beyond the noise.
- 2026-12-26 — The conversion between RGB and YUV is safe Rust. `reformat.c` and `alpha.c`
  are now `src/reformat.rs` (the matrices and scales that both directions share),
  `src/yuv_to_rgb.rs`, `src/rgb_to_yuv.rs`, `src/alpha.rs`, and `src/rgb.rs` with the
  layouts of pixels. They work on rows as slices instead of on addresses, are generic over
  8 and 16 bits, and forbid `unsafe`; only the call of SharpYUV still needs it.
  `avifRGBImage` is gone: `safe::RgbImage` owns its pixels as a vector or borrows a slice.
  Several threads now use `std::thread::scope`, so the POSIX functions in `platform.rs` are
  gone too.
  `reformat_libyuv.rs` is removed. Without the external libyuv, which the port never had,
  its functions only said that they do not support a conversion. For the same reason
  `RgbImage::set_avoid_libyuv` and `avoid_libyuv` are removed; they had no effect.
  Pixels and errors are the same as in C for the random images of
  `oracle/tests/samples.rs`: all RGB formats, depths, matrices and filters. For 1600x1200
  pixels on an Apple M1 Ultra, the conversion to YUV takes 7 to 83 % less time than the
  translated code, and with SharpYUV the same. The conversion to RGB takes the same time or
  up to 48 % less, except for full-range YCgCo (matrix 8), which takes 5 to 16 % more.
- 2026-12-26 — The image is the first C structure of libavif that became a Rust type
  (`src/image.rs`). `Image` owns its planes as vectors of `u8` or `u16`, and its metadata
  as vectors of bytes. Only this module can change the size, the depth and the format, so
  the planes always match them. The transforms are `Option`s instead of flags, `Plane` and
  `Channel` moved from `safe` to `src/plane.rs`, and `source.rs` with its read-only view
  is gone, because a reference does the same.
  Two places still need the C form. A decoder returns planes that stay memory of the codec;
  the image can hold such a plane, and only `Image::set_codec_planes`, which is `unsafe`,
  makes one. And the code that is still translated (the conversion between RGB and YUV and
  the adapters of the codecs) gets an `avifImage`, which is now only a view with the
  addresses of the planes: it owns nothing and has no metadata.
  Rewritten with it: the scaling of an image (`scale.rs`, still with the scaler of libyuv),
  the join of grid tiles, the check of the cell size, and the split of an image into rows
  for several threads, which is now a split of slices.
  After an error, more is left as it was than in the original: a failed scaling or copy
  does not change the image, and a failed decoding leaves no planes. The encoded files and
  the decoded samples are the same, and the time to read and to write is too.
- 2026-12-26 — The engine's AVIF read package (`ferrisma-avif-read`) uses `avif::safe` as
  well and forbids `unsafe`. The hidden module `avif::raw` and `read_sample_access.rs` are
  gone, so nothing outside libavif names its translated structures any more, and they can
  become Rust types.
  `safe` got what the reader needs besides decoding: `Plane`, a view of a plane that only
  gives its samples and never the uninitialized padding between the rows; what the items
  of a file say (`Decoder::container_metadata`, also after a failed parse); the sequence
  headers of the tiles (`Decoder::tile_headers`); and `Error::missing_resource`, which
  tells a thread that did not start from memory that ran out.
  The old and the new reader gave the same results for 107 files of the corpus and for
  damaged copies of them, 21,400 comparisons with both decoders.
  One thing differs from the original on purpose. If the next image of a sequence cannot be
  decoded, the image of the C decoder can still point to planes that the codec has freed.
  Safe code could read them through `Decoder::image`. Now the image has no planes after
  such an error, and the comparison with the original allows that.
- 2026-12-26 — The engine's AVIF write package (`ferrisma-avif-write`) uses `avif::safe`
  instead of `avif::raw` and forbids `unsafe`. For that, `safe` has `Image::rows_mut`:
  a mutable range of rows that several threads can fill, because it splits into parts
  that share no sample. It also has `yuv_color_space`, the coefficients and ranges that
  the SIMD kernels of the engine need. `avifImageAllocatePlanes` returns zeroed samples,
  where the original leaves them uninitialized, so that they can be borrowed as slices. The encoded files are the same,
  byte for byte, in 24 combinations of depth, chroma format, alpha and matrix.
- 2026-12-26 — libavif has no gain maps, sample transforms, encoding of grids and custom
  properties any more. Only the C interface offered them, and nothing in this
  repository used them. `gainmap.rs`, `sampletransform.rs` and `cells.rs` are gone, and
  the encoder writes one image per frame instead of cells.
  Reading does not change for the callers of `avif::safe`. Grids are decoded as before.
  A file with a gain map or a sample transform gives its base image, which is what the
  original does with its default settings. The parser still checks the metadata of a gain
  map and refuses a file with the errors of the original, and the engine still reports
  the gain map as discarded. An unknown property of an item is no longer kept
  with the image. The engine reports it from the parsed items, as before.
  The error codes for failed gain maps and sample transforms are removed from
  `safe::ErrorCode`, because nothing returns them.
- 2026-12-26 — libavif has no C interface any more, as decided below. Its modules are
  private; `avif::safe` is the interface, and the hidden module `avif::raw` keeps the few
  functions that the engine's AVIF packages still call. The compiler now reports dead code
  in libavif, which showed about 3,700 lines that only the C interface had used. The
  `c-abi` feature stays in libaom, dav1d and sharpyuv.
  What tested the port through that interface is removed: the test suite of the original in
  Release and Debug (`avif-root.yml`), its FuzzTest, MP4Box and ComplianceWarden runs, the
  comparison of the C layouts, `tools/differential.py`, and `TRANSLATION.json` of libavif,
  which described the C units that the translation came from. The nightly job `oracle`
  replaces them: it runs the comparison with the original on Linux x86-64 and ARM64 and on
  macOS ARM64 with twelve times the cases and a new seed each night, and once more under
  AddressSanitizer. Three things have no replacement: a second parser (MP4Box,
  ComplianceWarden) reads the files no longer, FuzzTest no longer mutates files with
  coverage as a guide, and the parts that only the C interface offers (gain maps, sample
  transforms, encoding of grids, custom properties) are not compared with the original
  until they are removed too, which is the next step (see the entry above).
  `tools/check_aom_golden.py --implementation c` now always builds its own C reference
  with the original libavif, so it does not need the removed tools.
- 2026-12-26 — Owner decision: the AVIF packages are libraries for Rust only, so their C
  interface and everything that exists only for it will go, first in libavif. Until now, the
  test suite of the original and its other C programs were the proof that libavif gives the
  same results, and they need that interface. The new package `oracle` takes over: its tests
  give the same random input to `avif::safe` and to the original, which `oracle/build.rs`
  builds from the pinned sources. The original calls the codecs of this repository, so a
  difference can only come from libavif. The tests compare files, messages, statistics and
  samples: for still images, sequences and layers, for the test files of libavif, for files
  with errors and missing parts, and for conversions to and from RGB, alpha and scaling.
  They take a few seconds and are a part of `cargo xtask codecs --codec avif --stage test`,
  so each pull request runs them on Linux x86-64 and ARM64. Their first run on x86-64 found
  an error: since the platform copies became one (#638), bilinear scaling of 8-bit samples
  rounded as on ARM, but libyuv rounds differently on the two architectures. `avif::safe` has no gain maps,
  sample transforms, custom properties or encoding of grids, so these still depend on the
  test suite of the original.
- 2026-12-26 — `write.rs` is rewritten, so the encoder of libavif has no translated code
  any more either. `write.rs` only has the C entry points. `encoder.rs` goes from an image
  to the items, `cells.rs` checks the cells of a grid and makes the images for the codec
  from them, `payloads.rs` has the items without a codec, `item_properties.rs` the
  properties, `finish.rs` the file, and `source.rs` the images that the encoder only reads.
  An item is either an image with its codec and samples or a payload. The writer in
  `stream.rs` takes the content of a box as a closure, so no box stays open.
  `payloads.rs`, `item_properties.rs` and `finish.rs` forbid `unsafe`. As for the decoder,
  there is no reference to the whole `avifEncoder` while a codec runs.
  A new program gives random images to both encoders: still images, grids, sequences,
  layers, gain maps and sample transforms, with changing settings, metadata and errors. It
  compares the files, results, messages, statistics and settings. Behind both is the
  libaom of this repository, so only the code of libavif is different. More than 110,000
  files were the same as with the C build on macOS ARM64, apart from the differences
  below. New unit tests encode with a small codec of
  their own, so Miri can check this part too, and the decoder reads their files.
  Six things differ on purpose. For a sequence with `clli`, `clap`, `irot` or `imir`, C
  writes these boxes of the track to a null pointer. The port writes them to the sample
  entry, where the decoder expects them. For a grid whose cells at the edges are smaller,
  together with a sample transform, C reads the enlarged cell after it was freed. If a
  later layer of a grid has fewer cells than the first one, C reads after the end of the
  array, and the port returns `AVIF_RESULT_INVALID_IMAGE_GRID`. Where C pads an image
  without samples, or divides by zero for the tiles of an image without a size, the port
  returns an error or one tile. After an error in the metadata of a gain map, C keeps an
  item with 1 MiB of memory that was never written, and the port has no such item. After an
  error in a sample transform, C leaves the quantizers of the caller at zero, and the port
  restores them. Besides, `avifEncoderFinish` also works a second time for layers, where C
  returns `AVIF_RESULT_INTERNAL_ERROR`.
  The program also found two older problems in libaom, which are still open. Lossless
  images with 10 or 12 bits can differ from the original at high speeds. And the pinned
  libaom corrupts the heap for some layered images whose layers have different sizes: the
  original C build crashes too. Only the C API can set such sizes, the safe one cannot.
- 2026-12-26 — The rest of `read.rs` is rewritten, so the decoder of libavif has no
  translated code any more. `read.rs` only has the C entry points. `decoder.rs` goes from
  a file to the tiles, `decode.rs` from the tiles to the image, `tiles.rs` has the tiles
  with their positions, grids and codecs, `input.rs` the reader and the samples,
  `codec.rs` the function table of an AV1 decoder, and `image.rs` the images with their
  planes. `tiles.rs` forbids `unsafe`. The others need it for the structures of the C
  API, the readers and codecs behind function pointers, and the functions of modules that
  are still translated. In `decode.rs`, four calls are `unsafe`, because a codec keeps
  pointers to the samples and lends out its planes, and new planes have no values yet. The settings of the caller are read
  once at the start of a call. The C functions `avifCodecDecodeInputCreate` and
  `avifCodecDecodeInputDestroy` are gone with their types: only the internal header
  declares them, and only `read.c` calls them.
  The comparison program now decodes every file with calls in a random order: the next or
  any image, resets, keyframes, extents, timing and the number of decoded rows, also with
  a reader that gets its data piece by piece. It compares the samples of all planes, also
  those of gain maps, partly decoded grids and alpha with the limited range. 38 million
  files, most of them generated, gave the same results as with the C build on macOS
  ARM64, apart from the differences below. New unit tests decode with a small codec of their own, so Miri can check this
  part too. It found one pointer in the new code that a later read of the same item made
  invalid, which is fixed. The review found a second reference to the diagnostics, for
  tracks without color, so there is no reference to the whole `avifDecoder` any more.
  Four things differ on purpose. If a tile was decoded but did not fit into the image,
  C counts it as done. The next call then goes on without it, and either returns
  `AVIF_RESULT_OK` with memory that was never written, or writes to a null pointer. The
  port only counts a tile that is in the image, so the next call returns the same error
  again. After a codec could not be created for one of several tiles, C calls it through
  a null pointer in the next call, and the port returns `AVIF_RESULT_INTERNAL_ERROR`.
  After a reset that failed, C still has the old positions of the tiles and can read
  beyond the end of their list, where the port returns an error. A
  decoder without a reader, or without a file, gives an error or zero in the calls where
  C reads a null pointer.
- 2026-12-25 — The items of `read.rs` are safe Rust, in the new `items.rs`: the
  `meta` box with everything below it, the questions that the decoder has about the
  items, and the layers of a progressive image. An item owns its extents, properties
  and references. The decoder keeps an index and not a pointer, and the references to
  the inputs of an image are a list of IDs in their order. Bytes of an item are either
  borrowed from the `idat` box or the reader, or owned. `read.rs` still has the part
  that calls the reader and builds the tiles, and now uses `Result` there. A new
  program makes files with random items: grids, layers, alpha images, gain maps and
  sample transforms, with valid and invalid boxes. The mutation program from the
  entries below also got a reader without persistent memory, which destroys its last
  buffer and fails at times, compares the extents of the samples and decodes a part of
  the files. 121 million files gave the same results as with the C build on macOS ARM64.
  Miri parses six of the test files and prepares their samples in two steps, with both
  kinds of readers, without an error.
  Two things differ on purpose, because C has undefined behavior there. If a caller
  changes `imageContentToDecode` after the parser and resets the decoder, there can be
  no tile, and C reads the first one through a null pointer. The port leaves the
  progressive state as unavailable. If a caller changes to a reader with persistent memory after
  bytes were read, C frees a pointer that it does not own. The port keeps its own buffer
  for the item, because the AV1 decoder may still use it.
- 2026-12-25 — The tracks of `read.rs` are safe Rust, in the new `tracks.rs`: the
  `moov` box with everything below it, the sample tables and the queries on them. The
  arrays of the C code are vectors, and the union for the item properties is the enum
  `Property` in `boxes.rs`. Items use the same properties and references. The metadata
  of a track is still a C structure, which `TrackMeta` owns. The parsers for it and
  for the items follow next. The mutation program from the entry below now also resets
  the decoder after the parser, even after an error, and compares again. It has files
  with 64-bit chunk offsets too: 134 million files gave the same results on macOS ARM64.
  `ferrisma-avif-read` read the C structures of the parser directly. It now uses
  `read_sample_access.rs`, so these structures can change.
  Miri parses five of the test files without an error: two with tracks and one each with
  a gain map, grids and a sample transform. It first found a pointer to the diagnostics
  that a later mutable reference made invalid, which came from the translation. Three
  things differ on purpose. After an error in the content of a property, C keeps the
  property with the fields that it has read, and the port drops it. Only a caller that
  resets the decoder after the failed parser can see this. The number of compatible brands has no limit any more,
  because the decoder only keeps whether `tmap` is one of them. If the first cell of a
  grid in a sample transform has an unknown type, C looks for a property with the type
  `****` and reads it as a codec configuration, although it is not one. The port
  reports the missing configuration. Both refuse such a file.
- 2026-12-25 — The first parsers of `read.rs` are safe Rust, in the new `boxes.rs`:
  the item properties, the `grid`, `tmap` and `sato` items, the handler, the
  headers and the edit list of a track, and the file type. These are the boxes
  whose content stands on its own. The functions take a slice and return a value
  or an `avifResult`. `Diagnostics` in `diag.rs` keeps the first message, with the
  text of the C code. `read.rs` stores the values in the C structures and still
  has the parsers that fill several arrays. A program changed bytes, sizes and
  types in the AVIF files of the libavif tests and parsed each result with the C
  build and with the port on macOS ARM64: 59 million files with the same
  result, message, image properties, gain map metadata and timing. They
  include every message of the new module. One thing differs on purpose: with 2 GiB or
  more of compatible brands, C converts the size to an `int`, which can be negative
  and gives no brands, or too small and gives only the first ones. The port uses all
  brands, and `avifDecoderParse` returns `AVIF_RESULT_OUT_OF_MEMORY` if their number
  has more than 32 bits. If memory is short and a property is not valid, the port
  can also report the property where C reports the memory.
- 2026-12-25 — Three more libavif modules are safe Rust: `sampletransform.rs`,
  `stream.rs` and `diag.rs`. An expression is parsed into an enum once and then
  evaluated per sample. `plane.rs` gives safe code the planes of an image
  through pointers with checked positions, because an operation may write to one of
  its inputs, an input may be read-only, and new outputs and padding have no value. The reader works on a slice
  and returns typed errors with the C messages. The writer grows its buffer
  through a small type in `rawdata.rs`, which fills the new bytes with zeros. The
  parsers in `read.rs` and `write.rs` still use the C entry points of the
  streams. A program compared the entry points with the C source built by Clang on
  macOS ARM64 on random input: 2.4 million checks of the transforms and 36
  million of the streams, all equal. Miri runs the unit tests of these modules
  and of `c_api.rs` without an error. Three things differ on purpose, and the
  program leaves them out: a token type that the C enum does not name makes an
  expression invalid, where C accepts some of them; a failed read leaves its
  output unchanged, where C may store a part of a bit field or of a box header, or
  the flags of a box with another version;
  and skipping almost `SIZE_MAX` bits fails, where the sum in C wraps around.
- 2026-12-25 — Deviation from the C original where it has undefined behavior:
  the quantization matrix level stops at 15. With `enable-chroma-deltaq=1`,
  `av1_set_quantizer` adds 2 to the chroma qindex without limiting it to 255, so
  frame qindex 254 and 255 give `aom_get_qmlevel` 256 or 257 and a level of
  `qm-max` + 1. For `qm-max=15` that is level 16. C then reads past
  `gqmatrix` and `giqmatrix` and writes the level to the 4-bit header field as
  0, so a decoder uses other matrices than the encoder and reconstructs another
  picture. The port panicked instead, which ended the process. It now uses and
  signals level 15 (no matrix), the level of luma at the same qindex. This
  concerns the good-quality and realtime modes in every chroma format and bit
  depth, not all-intra encodes or `tune=iq` and `tune=ssimulacra2`, whose level
  functions limit their result. For a lower `qm-max` the level is still
  `qm-max` + 1 as in C, because limiting it to `qm-max`, or the qindex to 255,
  would change valid C output. libaom's main branch has the same code as of
  this date. `crates/aom/tests/qmatrix_level.rs` compares the encoder's
  reconstruction with the decoder's.
- 2026-12-25 — The first libavif modules are safe Rust: `obu.rs`, `colr.rs`,
  `colrconvert.rs`, `exif.rs`, `properties.rs` and `fraction.rs`, which takes the
  fractions out of `utils.rs`. They take slices and references, return `Option`
  or `Result`, forbid `unsafe` and have the default lints. Their C entry points
  are in `c_api.rs`, which only turns pointers into references and stores the
  results; most Rust callers use the safe functions directly. The math functions
  that differ between C libraries still come from the C library, through safe
  functions in `platform.rs`. A program checked the 34 entry points against the C source built
  by Clang on macOS ARM64: 184 million checks on random and generated
  input, all equal. It left out signaling NaNs: on ARM64, Clang compiles
  `a < b ? a : b` to an instruction that returns NaN for them, so the C build
  gives NaN where Rust gives 1.0 or 0.0, in both directions of the transfer
  functions Log100, Log100Sqrt10 and SMPTE428. The translated code already
  differed there. The public `avifBits` and `avifKnownProperty` are gone, and the
  luminance constants of `colr.rs` are private.
- 2026-12-25 — The libavif sources lose what C2Rust had only written out: about
  7,400 integer and 2,000 pointer casts, `mut` on bindings that never change,
  and `return` at the end of a function. The crate has 3,300 lines less. For the
  casts of variables and calls, the compiler checked that the value already had
  the type; constant expressions such as `512 * 512` are now computed in the
  type of the result, with the same value. The release machine code of all 542
  functions was the same after the casts, except for the instruction order in
  two of them on ARM64 and in one on x86-64; the later steps also change the
  order of blocks and the width of comparisons. Rust callers of the raw modules
  may notice: some string constants are `&CStr`, and some records and type
  aliases are private or gone. The C ABI is the same. The 44 `static mut` are
  constants or immutable statics. Three modules had filled table lengths in functions that ran before `main`;
  those functions are gone. A record that never leaves its module is a private
  `struct` without a C layout, which `tools/check_abi.py` therefore does not
  probe. No function lost its `unsafe` except the lookup in the codec table. The
  modules become safe Rust in the next steps.
- 2026-12-25 — The identical copies of helpers and tables in the SIMD kernels
  are merged as well. What was the same in several of them comes from the module
  named after the C header, which the translated C uses too, for example
  `cospi_arr` from `av1_txfm.rs`, `AOMMIN` from `aom_dsp_common.rs`,
  `get_txb_wide` from `txb_common.rs` and `CONVERT_TO_SHORTPTR` from the new
  `aom_ports/mem.rs`. Helpers that a kernel file writes in its own way stay. The tables that the Neon and the x86 inverse
  transforms have in common are in `simd/av1/common/inv_txfm_tables.rs`. There,
  the eob tables are slices, no longer a `static mut` of raw pointers, so
  reading one checks its bounds once per transform block. The printed x86 files
  changed through the printer, its parts and its configurations, and the printer
  compares what two of them share. Of the
  identical copies, 131 are gone and 9 are left, all in `src/libaom`.
  126 helpers in the kernel files that are written by hand lose an `unsafe`
  they did not need, most of them wrappers of value intrinsics under
  `#[target_feature]`. The crate has 8,526 `unsafe` regions (8,689 before) and
  a safe share of 1.41 % (1.38 % before). Six modules have no region left and
  forbid `unsafe` now.
- 2026-12-25 — The 2,208 asserts that C2Rust had written out are the macro
  `c_assert!` now, and the function that reports a failure is safe Rust. The
  condition, the message and the C source line of each assert are the same. 54
  functions of `src/libaom` were `unsafe` only because of such an assert, or
  for no reason; they are safe functions now. The compiler decided which: they
  are the ones without any operation that `unsafe_op_in_unsafe_fn` reports, on
  every target and with debug assertions on and off. Exported functions keep
  their signature. The crate has 13,757 function-body lines less, the safe
  share is 1.38 % (1.05 % before), and 8,689 `unsafe` regions are left (8,743
  before). `bitops.rs` and `common.rs` have none left and forbid `unsafe` now.
- 2026-12-24 — Owner decision: the ratchet lets a change merge identical copies
  of a function although the module that takes it gains regions and the safe
  share falls, and it lets no new identical copy in (section "Merging identical
  copies"). With that, the other shared functions of the libaom headers stand
  once as well: the crate has 1,345 identical copies of functions and tables
  less, and 140 are left, of which 9 are in `src/libaom`. The modules
  that were missing for a header are new, for example `av1_common_int.rs`,
  `aom_dsp_common.rs` and `encoder_alloc.rs`. As before, only copies with the
  same text were merged, and only when every name in them means the same item.
  Four tables that C2Rust had made `static mut`, and that nothing writes, are
  merged too. `ref_frame_map` is an ordinary `static` now, because two reads in
  the encoder went through a mutable reference, which a table that the decoder
  shares must not have. Two functions were changed for it: `av1_zero_above_context` lost a
  cast to the type the value already had, in two of its four copies, and
  `approx_exp` is safe Rust now, with `f32::from_bits` in the place of a union;
  the public `FloatBits`, `A`, `B` and `C` that `ml` and `temporal_filter` had
  for it are gone.
  The crate has 8,743 `unsafe` regions (9,768 before). The safe share is 1.05 %
  (1.43 % before), because 1,620 safe lines went with the copies.
- 2026-12-24 — The libaom modules share the tables of the C headers and the
  first part of their `static inline` functions. Each stands once, in the module
  named after its header; `filter.rs`, `mv.rs`, `mathutils.rs`, and
  `rdopt_utils.rs` are new because their headers have no C file. Only copies
  with the same text were merged, and only when each name in them means the same
  item in every copy or helpers that are identical themselves: 70 tables and
  constants and 91 functions, about 14,000 lines less. The ratchet
  decided which functions: it counts a region that moves to another module as a
  new one there, so only functions whose header module already had a copy were
  merged. No module gained a region, the crate has 9,768 (10,139 before), and
  the safe share is 1.43 %. The other shared functions keep their copies until
  the owner decides whether a region may move. `aom_once` keeps one copy per
  module on purpose, because each copy has its own `Once`.
  `PartitionContextLookup`, a type without a name in C, is in `common_data` now
  and no longer in the three modules that had a copy. `tools/check_aom_abi.py`
  now fails for a record that no C unit is compared with; it used to skip
  records in modules without a C unit and records that are not `pub`.
  `tools/check_aom_dispatch.py` checks the `HAS_*` CPU flags in every module of
  the crate, not only in those with a C unit, and compares the `AOM_HAS_*`
  constants of `fast_paths.rs` with the C headers. Seven oracle suites that no workflow ran
  are part of `avif-aom-translate-linux.yml`.
- 2026-12-24 — libaom shares its C-ABI types as well. `types.rs` holds the
  definitions of the original headers once, ordered by header; what only the
  encoder or the decoder uses is in `av1/encoder/types.rs` and
  `av1/decoder/types.rs`. The `static inline` functions and tables of the
  headers still have a copy in each unit that uses them. The modules are nested
  like the C directories and call each other directly instead of through
  `extern` declarations. `modules.rs` is gone, tables that nothing writes are
  `static` instead of `static mut` (except the exported `OD_DIVU_SMALL_CONSTS`,
  which C declares writable), and rustfmt covers the crate except its SIMD
  kernels and its `tests` directory. The crate shrank from about 1,600,000 to
  849,000 lines. The exported C symbols did not change; the Rust paths did
  (`aom::types`, `aom::av1::..`), and `avif::codec_aom` no longer re-declares
  libaom's types and constants. `tools/check_aom_abi.py` probes the shared
  records in every C unit that defines them. The three ABI checks now also fail
  when two fields of a record have changed places or when a field is not `pub`;
  both were invisible to them. Each unit had carried its own copy of the same
  safe bit-field accessors. Without the copies the safe share would have fallen
  from 0.80 % to 0.65 %, although no `unsafe` code was added. The ratchet's
  rule stayed as it is: functions that contain no unsafe operation are no
  longer `unsafe fn`, and the share is 1.41 % (10,139 `unsafe` regions, 10,697
  before that step). The initializers that go through `aom_once` stay `unsafe
  fn`: they write globals that other threads may read.
- 2026-12-24 — dav1d shares its C-ABI types the same way. `types.rs` holds the
  definitions of the original headers once. C compiles the `*_tmpl.c` units
  twice, so types that depend on the pixel size (`pixel`, `coef`, the DSP
  contexts) are in `b8/types.rs` and `b16/types.rs`. Two places need a type that
  C does not have: `BitDepthPtr` for the `pixel *` and `coef *` fields of
  records that both sizes use, and the union `Dav1dDSPTables` for
  `Dav1dDSPContext`. The SIMD modules and the dav1d adapter of libavif use the
  same types, and the tests that compared the layouts of their copies are gone.
  Tables that nothing writes are `static` instead of `static mut`.
  `modules.rs` is gone, and rustfmt covers the crate except its SIMD kernels.
  The crate shrank from about 320,000 to 146,000 lines.
  `tools/check_dav1d_abi.py` probes the shared records in every C unit that
  defines them (3,173 record instances, 1,980 before). The exported C symbols
  did not change; the Rust paths of the raw types did (`dav1d::types`).
- 2026-12-24 — libavif shares its C-ABI types. C2Rust gave every unit its own
  copy of the structs, constants, and prototypes it used, so modules called each
  other through `extern "C"` declarations as if they were separate C files.
  `src/types.rs` now holds the definitions of `avif.h` and `internal.h` once,
  modules import each other's functions, and C typedefs such as `uint8_t` are
  Rust primitive types. Records that are unnamed in C have names. `lib.rs`
  declares every module; `modules.rs` and its `include!` are gone, and
  rustfmt covers the package (not yet the libaom, dav1d, and SharpYUV crates).
  A mismatch between two modules is now a compile error. Before, only a layout
  test could find it. `tools/check_abi.py` probes the shared records in every C
  unit that defines them and fails when no unit does. The exported C symbols did
  not change; the Rust paths of the raw types did (`avif::types`). On macOS ARM64 one still
  encode and one dav1d decode execute the same number of instructions as before
  (within 0.05 %) and return the same bytes.
- 2026-12-30 — Issue #743: replaced `ferrisma-libaom`'s raw C API (`aom::raw`) with a safe `#![forbid(unsafe_code)]` Rust interface (`Encoder`, `Decoder`, `EncodeConfig`, `DecodeConfig`, `Frame`, `Picture`, `Packet`, `Error`, `StreamInfo`) re-exported at the crate root; removed the `c-abi`, `port-test-bridges`, and `port-macro-tests` features and all `ferrisma_*` / `no_mangle` C symbol attributes from `ferrisma-libaom` (and `tools/x86_c2r`); migrated `ferrisma-libavif`, `ferrisma-libavif-oracle`, examples, and tests to the Rust API and direct Rust imports; retired C-linking `libaom --features c-abi` harnesses, tools, and workflows in favor of `oracle/tests/aom_faults.rs` and `.github/workflows/avif-deep.yml`; added `#![forbid(unsafe_code)]` to 7 more modules (`aom_config`, `entcode`, `odintrin`, `arg_defs`, `common_data`, `aom_av1_no_op`, `aom_dsp_no_op`, 23 total); and updated `unsafe-baseline.txt`, `UNSAFE.md`, `tools/unsafe-ratchet`, `tools/check_symbol_isolation.py`, `tests/ports/c_abi_symbols_test.py`, and `tools/run_sanitizers.py`.
- 2026-12-18 — Retired the C2Rust tool-only replay lock (`#627` step 1): removed `tools/check_owned_sources_replay.py`, `tests/ports/check_owned_sources_replay_test.py`, `--force-replay`, and the translation-digest/per-tool rewrite `--check` gates from `xtask`, CI workflows, `aom_sanitizer.py`, and `x86_c2r/assemble.py`, retaining upstream provenance, license verification, C-confirmed goldens, Argon/C oracles, sanitizers, `c-abi` symbol isolation, x86 kernel printer verification, and the `aom-unsafe` safety ratchet as the binding gate. Consolidation of `dav1d` and `libavif` onto single portable `std`-shim trees follows in `#627`.
- 2026-12-11 — Issue #497: dropped `staticlib` and `cdylib` from all four
  published AVIF crate manifests (`ferrisma-libavif`, `ferrisma-libaom`,
  `ferrisma-dav1d`, `ferrisma-libavif-sharpyuv` now emit `rlib` only by
  default), added the non-default `c-abi` feature across all four crates
  (registered in `ferrisma-unsafe-ratchet`), added the committed idempotent
  `tools/prefix_c_abi_symbols.py` (step 6 of `tools/check_owned_sources_replay.py`
  and checked by `ci.yml` and `xtask`), updated `tools/x86_c2r/` and C-harness
  build tooling/workflows to invoke `cargo rustc --features c-abi --crate-type ...`,
  and verified zero leaked C symbols and C-object coexistence via
  `tests/symbol_isolation.rs` and `tools/check_symbol_isolation.py`.
- 2026-12-11 — Issue #501: added `tools/check_owned_sources_replay.py` and
  `tests/ports/check_owned_sources_replay_test.py` to replay the declared
  writing tools (`stable_rust`, `optimize_aom_overheads`, `aom_codec_features`,
  `enable_aom_dispatch`, `enable_dav1d_dispatch`) from `--base` and fail closed
  on any byte mismatch across all 882 manifest-listed translated units, 36
  manifests, 6 AOM dispatch headers, and RTCD overlays (with a fast path when
  no guarded file changed); sorted multi-function dispatch order in
  `tools/enable_aom_dispatch.py`; wired the replay gate into
  `.github/workflows/ci.yml`'s `workspace` job and
  `cargo xtask codecs --codec avif --stage static`/`pr` (`--base` /
  `FERRISMA_AVIF_REPLAY_BASE`); and aligned `aom_codec_features.py --check` and
  `enable_dav1d_dispatch.py --check` across CI and `xtask`.
- 2026-12-11 — Issue #502: made `tools/check_aom_golden.py` fail closed in both
  Rust and C modes on unconfirmed or Rust-vs-C diverging cases unless listed in
  the committed `crates/aom/golden/c-divergence-allowlist.txt` (empty today,
  all 68 cases C-confirmed), rejected stale allowlist entries and missing
  `c_reference_sha256`, added unit tests in
  `tests/ports/check_aom_golden_test.py`, restored the path-filtered
  `pull_request` trigger on `.github/workflows/avif-aom-golden-c.yml`, and
  aligned the tier table and docstrings with the nightly placement of
  `avif-aom-simd-linux.yml` (since `8e253d58`, 2026-11-10).
- 2026-12-19 — Issue #625: added `#![forbid(unsafe_code)]` bit-identical NEON/AVX2 qmatrix quantization and zero-division Sobel + HOG fast paths (`crates/aom/src/fast_paths.rs`, `tests/fast_paths_parity.rs`), raising the crate safe share from `0.38%` to `0.80%` with zero new `unsafe` regions and improving golden-corpus paired encode speed by `-6.20%` (x86-64 AVX2) and `-5.23%` (ARM64 NEON) in run `50493174930` ([record](../../../../docs/benchmarks/avif-libaom-throughput-2026-12-19.md)).
- 2026-12-09 — Issue #132: audited the three live hosted `ubuntu-24.04`
  null-change PR runs (`48126964755` on AMD EPYC 9V74, `48142578018` and
  `48308397997` on Intel Xeon 6975P-C; 15 paired ABBA rounds total), recorded
  the calibrated hosted paired noise floor (`±0.03%`–`±0.15%` 1σ, max single
  round `0.21%`, cancelling +13.3 % cross-runner CPU variance), resolved the
  hosted-runner open question for ADR 0059's ±2.0 % threshold, and refined
  `tools/bench_aom_pr.py` and `tests/ports/bench_aom_pr_test.py` with per-case
  noise visibility, `noise_within_threshold` warnings in compare mode, and
  cross-round RTCD determinism checks.
- 2026-12-08 — Issue #127: added the patched C reference contract
  (`crates/aom/patches/README.md`), zero-fuzz patch-application and golden-diff
  tooling (`tools/aom_c_patches.py`, `tests/ports/aom_c_patches_test.py`),
  `--patches-dir` / `--diff-golden` / `applied_patches` provenance integration
  in `tools/check_aom_golden.py`, and recorded the local macOS ARM64 end-to-end
  dry-run at `752c0e47` (68/68 C-confirmed in 75 s).
- 2026-12-08 — Issue #132: added paired interleaved ABBA golden-corpus
  benchmarking (`tools/bench_aom_pr.py`, `tests/ports/bench_aom_pr_test.py`)
  and `.github/workflows/avif-aom-bench-pr.yml` (automatic on hot-path PRs plus
  `workflow_dispatch` `self_noise` mode), documented the local ARM64 and hosted
  Linux x86-64 noise-floor procedures, and recorded the initial (loaded-host)
  ARM64 `--self-noise` measurement at `cd3aa5bef2c1`.
- 2026-12-08 — Issue #130: recorded the live green hosted deep (`47672832382`)
  and nightly (`47970403870`) runs, added `release` and `checked` Neon kernel
  tests to `rust-macos` in `avif-aom-golden-c.yml`, documented why
  `check_aom_simd_identity.py` is not gated on macOS after ADR-0041 D4, and
  cross-linked the re-recorded macOS ARM64 linkage and ownership inventories in
  ADR 0056.
- 2026-12-04 — Recorded the freeze commit, retained C configuration,
  owned-unit inventory, and reproduction boundary from ADR 0063 (#129).
- 2026-12-03 — The safety ratchet of "Safety target" exists
  (`cargo xtask aom-unsafe`, `tools/unsafe-ratchet`, #133): definitions,
  the baseline of 0.06 % safe function-body lines and 10,842 `unsafe`
  regions in 303 modules, `crates/aom/UNSAFE.md`, and
  `#![forbid(unsafe_code)]` on `src/jump.rs` (section "Amendment: the safety
  ratchet"). The `SAFETY:` comments and the reviewed reasons are open.
- 2026-12-03 — The complete Linux compile run (C oracles, fault sweeps,
  ABI layouts) runs in the deep tier, and the Rust golden check runs on
  hosted macOS with the nightly (section "Amendment: the nightly tier on the
  schedule").
- 2026-11-22 — The check mode prints each difference with a unified diff
  from the committed text to the tool's output (`setup_rtcd_internal`
  statement by statement, a caller unit as its target's projection, a
  dispatch header or `TRANSLATION.json` as text). On the one tree (ADR 0063)
  it passes at `6896c2ef` with 631 functions on macOS and 420 on Linux;
  edits to a setup block, a caller and the overlay in a copy of the tree
  each fail with their diff.
- 2026-11-16 — `tools/enable_aom_dispatch.py` has a check mode, run in CI;
  the open work of the 2026-11-15 amendment is closed there.
- 2026-11-15 — Owner decision on O8: owned code changes only through
  committed tools with a check mode run in CI; manifests stay as
  provenance (section "Amendment: how owned code changes"). Earlier
  amendments are the dated sections and header notes above.
