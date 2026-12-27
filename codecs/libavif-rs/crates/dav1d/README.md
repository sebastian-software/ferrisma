# ferrisma-dav1d

Rust port of the portable dav1d 1.5.4 decoder, commit
`54706fc6bc0cdecab7e9593974a4039cc038fca7`. The complete immutable source,
including the original tests, is under `upstream/dav1d`. The original checkasm
framework and the decoder corpus are fetched into `build/deps`
(`python3 tools/import_dav1d.py --fetch`) and every tracked file hash is in
`provenance/dav1d-test-inputs.json`.

The interface is a safe Rust one: `Decoder` takes the data of a stream and gives
`Picture`s, see the crate documentation. Since 2026-12-27 there is no interface
for C any more, and the crate exports no C symbols (ADR 0059). What only C
callers could use is gone with it: own memory allocators, user data, the
separate function for film grain, and the time stamps of a packet beyond the one
that identifies it.

The reference configuration has both bit-depth instantiations, logging,
threading, all scalar DSP functions, no assembly, and `-ffp-contract=off`.

The 51 translated C units (`src/common`, `src/b8`, `src/b16`) are maintained
directly as one portable owned Rust tree across Debug and Release profiles
(ADR 0059, issue #627). Debug-only assertions are
gated on `debug_assertions`, architecture-specific SIMD dispatch and filter
intra tap layouts on `target_arch`, and OS runtime hooks (`stdout`, processor
count, thread naming, and glibc stack headroom) live in `src/platform.rs`. The units share the types in
`src/types.rs`; types that depend on the pixel size are in `src/b8/types.rs` and
`src/b16/types.rs`. Do not redeclare them in a unit. ADRs 0025 to 0034 and 0059 to 0062 document
the original translation provenance, mechanical corrections, and test bridges.

## Alignment

The owned units preserve field alignment, C11 atomic operations and orderings,
raw address-taking, and target runtime types (`libc::pthread_*`). ADR 0033 additionally restores explicit local and static
object alignment that C2Rust omitted. The original Linux Release suite passed
before that correction; 1,182 Debug failures in `lf_mask` exposed the missing
stack-buffer alignment.

## Test infrastructure

- The package `oracle` (`codecs/libavif-rs/oracle/tests/dav1d.rs`) decodes the
  same packets with the original and with this crate, and compares every result,
  picture, header, and event. Nightly, it uses all streams of the original's own
  tests. In that test data, names with `asan`, `ubsan`, or `msan` mean archived
  OSS-Fuzz inputs, not instrumented runs.
- `tests/decoder.rs` tests the Rust interface without a C compiler.
- `oracle/tests/dav1d_faults.rs` lets allocations and threads fail at random. It
  only runs under AddressSanitizer, in the same nightly job.
- The original checkasm test bodies compare original C and Rust function
  pointers. The test-only DSP binding bridge and its native helpers are ADR 0029
  and are absent from production builds.
- External Argon AV1 conformance (2,763 of 2,763 streams for both stock C dav1d
  and the port) is recorded in `docs/benchmarks/v1.0-argon-dav1d-2026-11-23.md`.
- Continuous fuzzing runs the standalone `fuzz/` crate (`dav1d` and `dav1d-mt`,
  translating upstream `tests/libfuzzer/dav1d_fuzzer.c`) in the daily nightly
  smoke (`.github/workflows/m1-fuzz-smoke.yml`) and the weekly deep 30-minute
  ASan campaign on Linux x86-64 and macOS ARM64
  (`.github/workflows/m1-fuzz-campaign.yml`). See `docs/fuzzing.md`.

## SIMD kernels

dav1d's speed is in its assembly, which this crate does not contain. Under
engine ADR-0044 D2 the kernels live in `src/simd/` and are dispatched directly
via `#[cfg(target_arch = ...)]` in the owned units: libavif-rs ADR
0062. CDEF and the inverse transforms are written from the C algorithm on
the portable vector types of `fearless_simd`, one implementation for NEON
and AVX2, in the crate `ferrisma-dav1d-kernels` (`../dav1d-kernels`,
optimized in dev builds as well; installed and tested from `src/simd/cdef/`
and `src/simd/itx/`); the entropy decoder
(msac), the loop filter, intra prediction and loop restoration are rebuilt
from the assembly with `core::arch` intrinsics. Covered: AArch64 NEON (all
of them, 8 and 16 bpc) and x86-64 AVX2 (all but loop restoration); below
AVX2, and for CDEF and the inverse transforms on an AVX2 CPU without
x86-64-v3, the C kernels run. Gates: `tools/check_dav1d_dsp.py --simd
neon|avx2` (original checkasm bodies, original assembly against the port at
the same level) and the package `oracle` with `ORACLE_DAV1D` (whole streams
against `tools/build_dav1d.py --asm`). `set_cpu_flags_mask(0)` selects
the C kernels.

Open work for this crate (the remaining SIMD kernels, safe wrappers, broader
sanitizer coverage) is tracked in the GitHub issues.
The BSD-2-Clause license and original authors are preserved in `LICENSES/` and
indexed by `NOTICE.md`.
