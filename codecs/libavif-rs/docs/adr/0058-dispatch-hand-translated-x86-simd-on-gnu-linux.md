# Dispatch hand-translated x86 SIMD on GNU Linux

Status: Accepted (superseded in part by engine [ADR-0041](../../../../docs/adr/0041-v1-quality-gate-equivalence-with-the-ported-original.md), 2026-11-13; finalized 2026-11-26 as a living record, owner decision)

> **2026-12-24: `tools/enable_aom_dispatch.py` is removed.** The RTCD units are edited by hand; `tools/audit_aom_header_roles.py` checks that they dispatch exactly the functions listed in `rtcd/*.pl`, and `tools/check_aom_dispatch.py` regenerates the dispatch headers with the original `cmake/rtcd.pl`, compares every assignment and its CPU guard with them, and rejects calls that bypass the dispatch, see [ADR 0059](0059-freeze-the-libaom-translation-and-gate-owned-code-on-golden-outputs.md).

> **2026-11-13: superseded in part by engine [ADR-0041](../../../../docs/adr/0041-v1-quality-gate-equivalence-with-the-ported-original.md).** The reference for the x86 kernels becomes libaom's own SIMD build capped at AVX2 (`ENABLE_AVX512=0`; SSE2, SSSE3 and SSE4.1 kernels included where libaom selects them on an AVX2 machine), not the translated `_c` function. Kernels removed under `CONFIG_EXCLUDE_SIMD_MISMATCH` or kept on `_c` because libaom's SIMD differs from its C are in scope when they are on the still-image path (ADR-0041 O2) and are proven against libaom's SIMD build (#123); NASM-only kernels are ADR-0041 question O4 (decided 2026-11-15). AVX-512 stays excluded and must not be executed by default. x86-64 evidence may now also come from macOS under Rosetta 2 with `ROSETTA_ADVERTISE_AVX=1` (ADR-0041 section 5), once the port builds for `x86_64-apple-darwin`; one hosted Linux x86-64 run per release candidate remains. Mechanics change in separate work.

This extends [ADR 0056](0056-dispatch-hand-translated-aom-simd-through-translated-rtcd.md)
to x86-64 GNU Linux. Everything ADR 0056 says about dispatch, kernels and
exactness applies; this ADR records only what differs on x86.

## Context

ADR 0056 added Neon kernels on macOS ARM64 and left GNU Linux on the generic
headers "until AVX2 kernels exist". The translated Linux encoder is therefore
entirely scalar. Ferrisma's consumer measurements show the Neon build of the
same encoder 21 to 40 % faster than `rav1e`; on x86-64 that gap does not exist
yet, and x86 servers are where Sharp-style pipelines usually run.

C2Rust 0.21.0 cannot translate the x86 kernels mechanically. Translating
`aom_dsp/x86/sad_avx2.c` succeeds but silently drops every vector statement
(the SAD loop body is gone), and `highbd_inv_txfm_avx2.c` aborts on calls with
vector arguments. The x86 files are therefore translated by hand under the
same rule as the Neon files.

## Kernel set

The scalar code is the same on both architectures, so ADR 0056's profile still
selects the work: forward and inverse transforms, CDEF, quantization, block
error, subtraction and intra prediction. The x86 set is the x86 counterpart of
the Neon set, function by function:

- For each function, the highest upstream variant up to AVX2 is translated,
  plus every lower variant that it calls internally (the AVX2 transforms
  delegate several sizes to SSE4.1). Many functions have no AVX2 variant; their
  best one is SSE4.1 (`intra_edge_sse4.c`, `filterintra_sse4.c`, 13 forward
  transform sizes) or SSE2 (`highbd_intrapred_sse2.c`,
  `highbd_subtract_sse2.c`, `aom_highbd_quantize_b_64x64_adaptive`).
- Specializations implemented only in NASM files are not translated: hand
  translation keeps an intrinsic sequence, and assembly has none. This leaves
  the high-bitdepth DC and V predictors for 4x4, 8x8, 16x16 and 32x32
  (`highbd_intrapred_asm_sse2.asm`) on `_c`.
- AVX-512 is not included. libaom enables it only on CPUs with AVX512-DL, the
  standard runners do not guarantee such CPUs, and its only overlap with this
  set is the high-bitdepth forward transform. It needs its own measurement.
- High-bitdepth smooth and Paeth predictors have no x86 specialization and stay
  on `_c`.

## Dispatch

`tools/transpile_aom.py` generates the Linux dispatch headers with the original
`cmake/rtcd.pl --arch=x86_64 --require-c`, every family other than SSE2, SSE4.1
and AVX2 disabled, and the port overlay `crates/aom/rtcd/x86_64.pl`, which
withdraws every specialization not in the set above. With `--require-c` the
generator dispatches SSE2 through a pointer as well instead of assuming the
x86-64 baseline, which keeps every `_c` path selectable.

The generated `setup_rtcd_internal()` calls `x86_simd_caps()`, a static inline
function in `aom_ports/x86.h`, so it is translated into the RTCD units rather
than written by hand as `aom_arm_cpu_caps()` is. C2Rust's CPUID lowering has the
BX-register defect described in [ADR 0023](0023-preserve-the-x86-cpu-query-branch-with-simd-disabled.md);
the same narrow correction replaces only that lowering with
`core::arch::x86_64::__cpuid_count` for the same leaf and subleaf. The XGETBV
instruction (read through `core::arch::x86_64::_xgetbv(0)` since 2026-11-16,
engine ADR-0044; ADR 0023, amendment of that date), the AVX and AVX-512 guards, and the `AOM_SIMD_CAPS` and
`AOM_SIMD_CAPS_MASK` overrides keep their translated form.

## Kernels

Each original x86 file is translated into
`crates/aom/src/simd/<same path>.rs` (for example
`av1/encoder/x86/error_intrin_avx2.rs`), with the ADR 0056 rules for names,
helpers, comments, constants and intrinsic order, compiled only for
`target_arch = "x86_64"`.

The high-bitdepth inverse and forward transform files (about 17,000 lines of
C) were transliterated statement by statement with C-subset printers and
rewriting scripts written for the purpose, not with C2Rust, and then compared with the C
function by function: the same sequence of intrinsic and helper calls, and
the same identifiers, constants and operators in order, with the remaining
differences reviewed by hand. The printer is not part of the build or of the
reproduction contract; the committed Rust is reviewed and tested like any
other hand translation, and its file headers say how it was produced.
Signatures, tables and macros in those files were written by hand.

Upstream compiles each x86 file with the flag its suffix names (`-msse2`,
`-msse4.1`, `-mavx2`). The Rust crate is compiled for the x86-64 baseline, so
every translated function carries `#[target_feature(enable = "...")]` for the
flag of the file it comes from. Helpers translated from shared headers carry
the smallest feature that their own intrinsics need; Rust inlines them into
callers with a superset of features, as the C compiler does. Functions are never
called without a feature check: only RTCD after `x86_simd_caps()` and tests
after `is_x86_feature_detected!` reach them.

## Evidence

The development machine is ARM64 and runs no x86 code, and no emulation is
used. x86 evidence therefore comes from native x86-64 CI runners, consistent
with [ADR 0055](0055-gate-pull-requests-on-linux-ci-and-local-macos-checks.md):

1. Locally, `cargo check --target x86_64-unknown-linux-gnu` for the crate and
   its SIMD tests.
2. On Linux CI, the supplementary transcriptions in `crates/aom/tests/simd` for
   each x86 instantiation of the original tests (SSE2, SSE4.1 and AVX2
   parameter lists), compared exactly against `_c` as in ADR 0056.
3. On Linux CI, byte-identical AVIF output for the identity corpus with
   detection enabled, with `AOM_SIMD_CAPS_MASK=0`, and with SSE4.1 as the
   highest family, so that the SSE4.1 and SSE2 paths that an AVX2 machine would
   not select are covered end to end.

## Consequences

The Linux profiles are regenerated by `aom-translate-linux` with dispatch
headers and imported with their `rtcd_dispatch` record; ABI, linkage and
ownership inventories are recorded again. Because a translation run takes about
three hours, the kernel set is completed before the Linux profiles are
regenerated, and later changes to the set regenerate them again. The macOS
profiles and the portable C reference are unchanged.

## Amendment: local x86-64 evidence (2026-11-13)

The statement under Evidence that no emulation is used no longer holds for the
SSE4.1 and scalar paths. Owner decision D7 makes local validation binding.
The port's GNU Linux x86-64 build now runs on the ARM64 development host in an
x86-64 container under Rosetta 2, and it is compared with the original's
x86-64 builds (`check_aom_simd_original.py --x86-64`; see the ADR 0056
amendment of 2026-11-13). Rosetta for Linux does not execute AVX, so the AVX2
kernels still need native x86-64 runners. `x86_64-apple-darwin` stays
excluded because both translation profiles depend on their platform: the macOS
profile carries Arm RTCD, and the Linux profile uses glibc symbols and layouts.

## Amendment: the AVX2 level runs locally under QEMU (2026-11-14)

The amendment above is out of date on this host: Colima's VM is started with
`rosetta: false` and `binfmt: true`, so `docker run --platform linux/amd64`
runs x86-64 binaries under the VM's own `qemu-x86_64` 7.0, which has no AVX.
Reconfiguring Colima is not part of this work. The AVX2 level instead runs
in an AArch64 Debian trixie container (`tools/qemu_x86_64/Dockerfile`)
that runs natively in the VM and contains Debian's qemu-user 10.0 and its
x86-64 cross GCC 14.2. Every x86-64 binary is started explicitly as
`qemu-x86_64 -cpu max -L /usr/x86_64-linux-gnu`. A probe there reports
SSE4.1, AVX, AVX2, FMA and BMI2, XCR0 `0x21f`, and no AVX-512.

The route (`check_aom_simd_original.py --qemu`, run inside the container):

- the originals: `build_aom.py --library-only --simd avx2` and
  `--library-only --x86-64`, run inside the container, build GNU Linux
  x86-64 references with the cross GCC (`build/aom-native-linux-avx2-x86_64-release`,
  `config_sha256` `1b033f4f…`, 330 units of which 20 NASM, and
  `build/aom-native-linux-x86_64-release`, `989d9a59…`, 166 units); C libavif
  and `tools/encode_still.c`/`decode_still.c` are built with the same compiler;
- the port: host rustc for `x86_64-unknown-linux-gnu`, linked by the
  container's cross GCC through `tools/docker_x86_64_linux_cc.sh`
  (`AOM_LINUX_X86_64_PLATFORM=linux/arm64`,
  `AOM_LINUX_X86_64_CC=x86_64-linux-gnu-gcc`);
- both sides run under the same QEMU and use the same glibc 2.41 libm, so all
  three levels (`avx2`, `sse4.1`, `scalar`) compare port and original in one
  environment.

Limits: QEMU is an emulator. Unlike Rosetta 2 it does raise the fault of a
misaligned aligned move (`movdqa`, `vmovdqa`, checked with a probe), but it
is not x86-64 hardware, so one hosted Linux x86-64 run per release candidate
remains (ADR-0041), and no timing taken under it means anything for x86-64.
The full three-level gate took 36 minutes on the loaded host.

**First AVX2 result (2026-11-14, `main` at `776747fd`, the 104 RTCD functions
of this ADR):** `avx2` 82 of 82, `sse4.1` 82 of 82 and `scalar` 82 of 82 cases
identical to the original in AVIF bytes, decoded planes and RGB; the port
reported `simd(avx2)`, `simd(sse4.1)` and `c` for the three levels.

The x86 profiles now also dispatch SSSE3 (`tools/transpile_aom.py` no longer
passes `--disable-ssse3`, and `rtcd/x86_64.pl` withdraws every SSSE3
specialization the port does not implement); with the unchanged overlay the
regenerated headers were byte-identical. Since the freeze (ADR 0059),
`tools/enable_aom_dispatch.py --linux NAME_EXT...` makes the x86 dispatch
change the way the Arm tool does (ADR 0056, amendment of 2026-11-13): overlay,
dispatch headers, the owned RTCD and caller units of both Linux profiles,
and their recorded hashes.

### Still-image families on x86 (2026-11-14)

The x86 counterparts of the 2026-11-13 Neon families follow the route of
that amendment: each original intrinsics file is translated to
`src/simd/<same path>.rs`, dispatched with `tools/enable_aom_dispatch.py
--linux` (the owned-code route the owner decided on 2026-11-15, O8 of engine
ADR-0041; [ADR 0059](0059-freeze-the-libaom-translation-and-gate-owned-code-on-golden-outputs.md#amendment-how-owned-code-changes-2026-11-15)), and committed only when `check_aom_simd_original.py --qemu` stays
identical at `avx2`, `sse4.1` (where the original selects the SSSE3 or SSE2
variant) and `scalar`. The files are transliterated with a typing-aware
C-subset printer as the high-bitdepth transforms were (`tools/x86_c2r/c2r.py`,
pycparser based, not part of the build; `tools/x86_c2r/assemble.py --check`
regenerates every printed file from the original C, `configs/`, `preludes/`
and the hand-written `parts/`, and requires it to equal the committed file): C's integer conversions are explicit, immediate operands
become const generics, run-time shift counts use the count-register
intrinsics, scalar accesses through cast pointers are unaligned, and
DECLARE_ALIGNED arrays keep their alignment. For every function the
sequence of called intrinsics and helpers was compared with the C.
Kernels that exist only as NASM stay on `_c` until they are rebuilt with
intrinsics (owner decision of 2026-11-15 on O4, engine
[ADR-0044](../../../../docs/adr/0044-no-assembly-acceleration-through-rust-intrinsics.md), D2).

| Family | Original files | RTCD functions (variants) | Gate (`avx2`/`sse4.1`/`scalar`) |
| --- | --- | --- | --- |
| 8-bit inverse transform | `av1/common/x86/av1_inv_txfm_ssse3.c` (+ `.h`), `av1_inv_txfm_avx2.c` (+ `.h`), the rest of `av1_txfm_sse2.h` | `av1_inv_txfm_add` (SSSE3, AVX2) | 82/82, 82/82, 82/82 |
| Loop filter | `aom_dsp/x86/loopfilter_sse2.c`, `loopfilter_avx2.c`, `highbd_loopfilter_sse2.c`, `highbd_loopfilter_avx2.c`, the rest of `lpf_common_sse2.h` | 40 (40 SSE2, 4 8-bit quad and 6 high-bitdepth dual AVX2) | 82/82, 82/82, 82/82 |
| 8-bit intra prediction | `aom_dsp/x86/intrapred_sse2.c`, `intrapred_ssse3.c`, `intrapred_sse4.c`, the 8-bit part of `intrapred_avx2.c`, `intrapred_x86.h`, `intrapred_utils.h` | 175 (90 SSE2, 76 SSSE3, 3 SSE4.1, 44 AVX2 specializations) | 82/82, 82/82, 82/82 |
| 8-bit quantization | `aom_dsp/x86/quantize_sse2.c`, `quantize_ssse3.c`, `quantize_avx2.c`, the rest of `quantize_x86.h`, `av1/encoder/x86/av1_quantize_sse2.c`, `av1_quantize_avx2.c` | 7 (11 specializations; the NASM-only SSSE3 `aom_quantize_b` and `_32x32` stay withdrawn) | 82/82, 82/82, 82/82 |
| SSE and distortion | `aom_dsp/x86/sse_sse4.c`, `sse_avx2.c`, `sum_squares_sse2.c`, `sum_squares_avx2.c`, `blk_sse_sum_sse2.c`, `blk_sse_sum_avx2.c`, the 16-bit MSE functions of `variance_sse2.c`, `variance_avx2.c`, `highbd_variance_sse2.c`, `highbd_variance_avx2.c` | 11 (21 specializations) | 82/82, 82/82, 82/82 |
| txb | `av1/encoder/x86/encodetxb_sse4.c`, `encodetxb_avx2.c` | 1 (`av1_txb_init_levels`, SSE4.1 and AVX2) | 82/82, 82/82, 82/82 |
| 8-bit forward transform | `av1/encoder/x86/av1_fwd_txfm_sse2.c` (+ `.h`), the low-bitdepth part of `av1_fwd_txfm2d_sse4.c`, `av1_fwd_txfm2d_avx2.c` (+ `av1_fwd_txfm_avx2.h`), `av1_fwht4x4_sse4_1` of `highbd_fwd_txfm_sse4.c` | 2 (`av1_lowbd_fwd_txfm` SSE4.1 and AVX2, `av1_fwht4x4` SSE4.1) | 82/82, 82/82, 82/82 |
| CfL | `av1/common/x86/cfl_sse2.c`, `cfl_ssse3.c`, `cfl_avx2.c` (with the CFL_* macros of `av1/common/cfl.h` expanded by the C preprocessor) | 9 getters (18 specializations) | 82/82, 82/82, 82/82 |
| Loop restoration | `av1/common/x86/wiener_convolve_sse2.c`, `wiener_convolve_avx2.c`, `highbd_wiener_convolve_ssse3.c`, `highbd_wiener_convolve_avx2.c`, `selfguided_sse4.c`, `selfguided_avx2.c`, the Wiener part of `aom_dsp/x86/convolve_avx2.h` (with the restoration and filter macros of `restoration.h`, `aom_filter.h`, `convolve.h` expanded by the C preprocessor) | 4 (8 specializations) | 82/82, 82/82, 82/82 |
| Horizontal and vertical correlation | `av1/encoder/x86/rdopt_sse4.c`, `rdopt_avx2.c`, `loadu_int64` of `aom_dsp/x86/mem_sse2.h` | 1 (`av1_get_horver_correlation_full`, SSE4.1 and AVX2) | 82/82, 82/82, 82/82 |
| Coefficient contexts | `av1/encoder/x86/encodetxb_sse2.c`, the 8-bit loads of `aom_dsp/x86/mem_sse2.h` | 1 (`av1_get_nz_map_contexts`, SSE2) | 82/82, 82/82, 82/82 |
| Round shift | `av1/common/x86/av1_txfm_sse4.c` (translated by hand earlier with `av1_txfm_sse4.h`, `simd/av1/common/x86/av1_txfm_sse4.rs`) | 1 (`av1_round_shift_array`, SSE4.1) | 82/82, 82/82, 82/82 |
| Cubic rate-distortion interpolation | `av1/encoder/x86/model_rd_sse2.c` | 1 (`av1_interp_cubic_rate_dist`, SSE2) | 82/82, 82/82, 82/82 |

Kernel tests: `tests/simd/lowbd_inv_txfm.rs` now also transcribes the SSSE3
and AVX2 instantiations of AV1LbdInvTxfm2d (`match`, `gt_int16`) and checks
`av1_inv_txfm_add_ssse3`/`_avx2` against `av1_inv_txfm_add_c`;
`tests/simd/loopfilter.rs` transcribes the SSE2 and AVX2 parameter lists of
`lpf_test.cc` (kLoop8Test6, kLoop8Test9, kHbdLoop8Test6, kHbdLoop8Test9,
kLoop8Test6Avx2, kHbdLoop8Test9Avx2). The SSE2 quad vertical filters call
`aom_lpf_horizontal_*_quad` through RTCD, as upstream does, so the AVX2 level
runs the AVX2 horizontal kernel there; the test sets RTCD up with
`aom_dsp_rtcd()` as the original test main does. Under the QEMU container
all 91 tests of `--test simd` pass for x86-64. `lowbd_intrapred.rs` and
`dr_prediction.rs` add the SSE2, SSSE3 and AVX2 instantiations of
LowbdIntraPredTest and the SSE4_1 and AVX2 ones of LowbdDrPredTest; the 24
SSE2 entries whose kernels exist only as NASM (DC, DC_TOP, DC_LEFT, DC_128, V,
H at 4x4, 8x8, 16x16, 32x32) are not transcribed and stay on `_c`
([ADR-0044](../../../../docs/adr/0044-no-assembly-acceleration-through-rust-intrinsics.md), D2).
With them, 98 of 98 tests pass under QEMU. `quantize.rs` adds the 8-bit x86
tuples of `quantize_func_test.cc` (kQParamArraySSE2, kLPQParamArraySSE2, the
SSSE3 `aom_quantize_b_64x64`, kLPQParamArrayAvx2, kQParamArrayAvx2); 119 of
119 tests pass, in the release and the `checked` profile. `sum_squares.rs`,
`sse_sum.rs`, `blk_sse_sum.rs` and `mse_16bit.rs` add the SSE2, SSE4_1 and
AVX2 instantiations of their original tests (163 tests pass). Their first run
found a printer defect, not a kernel one: `~0u` lost its unsigned type, so the
zero-extension masks of the sum-of-squares kernels were wrong; both the kernel
tests and the x86 gate (26 of 82) failed on it. Unsigned literals now keep
their suffix (`!0_u32`). The variance files are translated only as far as
the MSE functions reach (the owner decided O2 on 2026-11-15: libaom's video
code is kept and its kernels stay on the C path; engine
[ADR-0041](../../../../docs/adr/0041-v1-quality-gate-equivalence-with-the-ported-original.md#decided-since-2026-11-13)).
`encodetxb.rs` adds the SSE4_1 and AVX2 instantiations of
EncodeTxbInitLevelTest (165 tests pass). `lowbd_fwd_txfm.rs` and `fwht4x4.rs`
add the SSE4_1 and AVX2 instantiations of AV1FwdTxfm2dTest.match (all 19 sizes)
and the SSE4_1 Trans4x4WHT (205 tests pass). `av1_lowbd_fwd_txfm_sse2` is
translated because the SSE4.1 and AVX2 entries call its 2D functions; it is
the RTCD specialization only on 32-bit x86. `cfl.rs` adds the SSE2, SSSE3 and
AVX2 instantiations of `cfl_test.cc` (215 tests pass). The CfL getters return
C function pointers, so the size wrappers keep the C ABI; the RTCD units gain
the five CfL function-pointer aliases, which `enable_aom_dispatch.py --linux`
copies verbatim from the unit that defines them (`--check` requires them).
`restoration.rs` adds the SSE2, SSSE3, SSE4_1 and AVX2 instantiations of
`hiprec_convolve_test.cc` and `selfguided_filter_test.cc` and the supplementary
`av1_selfguided_restoration` comparison for SSE4.1 and AVX2 (225 tests pass, in
the release and the `checked` profile). The translated C calls
`av1_selfguided_restoration_c` by name inside
`av1_apply_selfguided_restoration_c`, so that call stays direct, as upstream
has it. The RTCD units gain `WienerConvolveParams`, which the dispatch tool
now copies like the aliases (a record with its attribute lines); the printer
learned to expand `AOMMIN`/`AOMMAX` through the C preprocessor and to decay a
table passed to a gather intrinsic (`_mm256_i32gather_epi32`).
`horver_correlation.rs` adds the SSE4_1 and AVX2 instantiations of
`horver_correlation_test.cc`, with the bit-exact check against `_c` the Neon
test already has (229 tests pass). For its final block the printer gained a
floating-point model: `float`/`double` values, C's usual arithmetic
conversions (`int64_t` operands converted with `as f32`), floating literals,
comparisons and ternaries; `sqrtf` is the C library's, as in the original.
`encodetxb.rs` adds the SSE2 instantiation of EncodeTxbTest.GetNzMapContexts
(230 tests pass). Rust has no MMX intrinsics any more, so the printer writes
`_mm_loadh_pi` of `loadh_epi64` as `_mm_loadh_pd` between casts (MOVHPS and
MOVHPD move the same 64 bits) from an unaligned read; that is the one
intrinsic sequence that differs from the C. `get_txb_bhl`, `get_txb_wide` and
`get_txb_high` with `av1_get_adjusted_tx_size` and `tx_size_high_log2` are a
short hand part (`parts/txb_common_sse2.hand.rs`), as in the Neon port. The
RTCD units gain `int8_t` and `TX_CLASS`; the dispatch tool now orders the
glibc aliases by width with the signed one first, as C2Rust does.
`av1_round_shift_array_sse4_1` assumes a 16-byte aligned array; its callers in
the translated transforms pass the DECLARE_ALIGNED(32) buffers C2Rust kept
aligned (`platform::Aligned32`). `round_shift_array.rs` adds the SSE4_1
instantiation of AV1CompRoundShiftTest, and the transcriptions' scalar
reference now selects `av1_round_shift_array_c` on x86-64 too (231 tests
pass). `model_rd.rs` transcribes InterpCubicTest.CheckOutput of
`model_rd_test.cc` for the SSE2 instantiation (232 tests pass); the original
keeps the operation order of `_c` on purpose, and the test requires equal
doubles. The printer types the `double` parameters of intrinsics as floats, so
`_mm_set1_pd(0.5)` keeps its literal.

Since 2026-11-15 every family is verified before its push with all four
translation profiles compiled (`cargo check -p libavif-aom --lib --tests` for
GNU Linux x86-64 and macOS ARM64, dev and release), `--test simd` under QEMU
in the release and the `checked` profile, both gates, the PR stage,
`check_translation.py` and `tools/x86_c2r/assemble.py --check`; since the
stable-Rust transformation (port ADR 0060) also `tools/stable_rust.py --check`
and the four profiles once more with `RUSTFLAGS=-Zallow-features=`. The dispatch
rewrite of `enable_aom_dispatch.py` leaves string, byte-string and char
literals and comments alone (the Linux debug profile keeps the C text of
`assert` as byte strings).

## Amendment: CNN, NN, Hadamard and the SSE3 family (2026-11-20)

The x86 counterparts of the 2026-11-20 Neon families (ADR 0056 amendment of
that date) are printed by `tools/x86_c2r` and dispatched through
`enable_aom_dispatch.py --linux`:
`av1_cnn_convolve_no_maxpool_padding_valid` (AVX2), the Hadamard kernels
(`avg_intrin_sse2.c` SSE2 and `avg_intrin_avx2.c` AVX2, with
`bitdepth_conversion_sse2.h`/`_avx2.h`), and `av1_nn_predict` (SSE3 and
AVX2, `ml_sse3.c` and `ml_avx2.c`) with `av1_nn_fast_softmax_16` (SSE3).

The SSE3 family was disabled in the dispatch headers, although the
original's x86 build selects `av1_nn_predict_sse3` and
`av1_nn_fast_softmax_16_sse3` on every CPU from SSE3 up, so the port's
`sse4.1` level ran `_c` where the original runs SSE3. `tools/transpile_aom.py`
no longer disables SSE3, `rtcd/x86_64.pl` withdraws every unported SSE3
specialization like those of the other families, and
`enable_aom_dispatch.py` accepts `_sse3` (`HAS_SSE3`). The regenerated Linux
headers change only by the two SSE3 functions. The x86 overlay dispatches
371 RTCD functions.

The printer learned float struct fields and zero values, `float` literals
typed `f32` (C rounds them to single precision and keeps the arithmetic in
single precision), a pointer `+=` used as an operand, an opt-in
`keep_lines` that keeps line numbers through multi-line `DECLARE_ALIGNED`,
and the return types of `_mm256_extractf128_ps` and
`_mm256_permute2f128_ps`. `assemble.py --check` reproduces all 58 files.

## Amendment: the SSE4.1 level and the variance family (2026-11-20)

Below AVX2 the original's x86 build runs SSE4.1 kernels the port had left on
`_c`: `av1_highbd_quantize_fp` (`av1_highbd_quantize_sse4.c`, printed) and the
CDEF kernels `cdef_filter_{8,16}_{0..3}`, `cdef_find_dir`,
`cdef_find_dir_dual` and `cdef_copy_rect8_{8,16}bit_to_16bit`.
`cdef_block_sse4.rs` is the `_sse4_1` instantiation of the
`cdef_block_simd.h` template (hand translation, as `cdef_block_avx2.rs`);
without `__AVX2__` its v256 comes from `v256_intrinsics_v128.h`, translated
for the functions the template calls. The shared v64/v128 helpers now carry
`sse4.1` instead of `avx2`: both headers test only `__SSSE3__` and
`__SSE4_1__`, so the translated branches are those of either flag.

The variance family follows the Neon one (ADR 0056, same date):
`variance_sse2.c`, `variance_avx2.c`, `highbd_variance_avx2.c` and
`highbd_variance_sse4.c` are printed (generating macros expanded with `cpp`)
and dispatched, 49 functions in 67 variants. The high-bitdepth SSE2
variances and MSEs call the NASM `aom_highbd_calc{8x8,16x16}var_sse2` and
stay on `_c` (ADR-0044 D2); a kernel harness shows `_c` equal to the
original's NASM-backed SSE2 for them. The x86 overlay dispatches 420 RTCD
functions through 542 kernel assignments; `assemble.py --check` reproduces
all 60 files. Under Rosetta (real AVX2) `--test simd` passes 264 tests,
`check_aom_simd_original.py` reports `avx2`, `sse4.1` and `scalar` 82 of 82
each, and the kernel harness (variance family and CDEF, 60 inputs) finds the
port equal to the original at all three levels.

## Amendment: owner decisions of 2026-11-20 (prec_reduce, #122)

ADR 0056's amendment of the same date applies on x86-64 unchanged: words of
`av1_nn_output_prec_reduce` whose scaled value lies outside `int` (C
undefined behavior; the GCC original yields `INT_MIN`, the translation
saturates) are not compared with the original, only the absence of a crash
or memory error is required, and every other word stays bit-exact. #122 is
closed: decision D4's gate replaces libaom's own SIMD-against-C tests.

## Amendment: shared helpers and tables (2026-12-25)

Helpers and tables of the libaom headers that several kernel files had
identically now stand once, in the module named after the header, see
[ADR 0059](0059-freeze-the-libaom-translation-and-gate-owned-code-on-golden-outputs.md#amendment-log).
A few small helpers that a kernel file writes in its own way stay there, for
example `clamp_value` in `av1_inv_txfm_neon.rs`.

When two printed files need the same table or function of the original, one of
them keeps it (`public`), and the configuration of the other names it under
`shared` together with the configuration that keeps it. The printer still prints
both copies and `assemble.py` fails unless they are the same, so a difference
that a later libaom brings does not pass unnoticed. It also compares the
constants, tables and functions they refer to, where both files define them.
What comes from a header or a hand-written part is not compared.
