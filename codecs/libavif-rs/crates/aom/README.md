# ferrisma-libaom

Rust port of the portable libaom 3.15.2 codec, commit
`af3dc9aadc793c1b00edc003e3fc19a44fdeb574`, built without VMAF tuning
([ADR 0057](../../docs/adr/0057-translate-libaom-without-vmaf-tuning.md)). It
covers the 166 C translation units of the generic configuration; the reference
boundary is in the docstring of `tools/build_aom.py`. The crate exposes a safe
Rust interface (`Encoder`, `Decoder`, `EncodeConfig`, `DecodeConfig`, `Frame`,
`Picture`) with no C ABI exports. The
crate is the mandatory root codec ([ADR 0049](../../docs/adr/0049-use-rust-aom-as-the-mandatory-root-codec.md)),
acceptance follows [ADR 0048](../../docs/adr/0048-require-complete-release-and-focused-debug-aom-acceptance.md),
and encoder output is gated on golden outputs
([ADR 0059](../../docs/adr/0059-freeze-the-libaom-translation-and-gate-owned-code-on-golden-outputs.md),
`tools/check_aom_golden.py`). The original
licenses, patent grant, and author notices are preserved in `LICENSES/` and
indexed by `NOTICE.md`.

## Cargo features

`default` enables both `encode` and `decode`. At least one must be enabled (disabling both fails at compile time):

| Cargo feature | Included interface |
| --- | --- |
| `encode` | `Encoder`, `EncodeConfig`, `Frame`, `PlaneRef`, `Packet`, `EncoderControl`, and encoder units |
| `decode` | `Decoder`, `DecodeConfig`, `Picture`, `DecodedPlane`, `StreamInfo`, `peek_stream_info`, and decoder units |

Validate the feature combinations with `tests/feature_configs.rs`:

```sh
cargo test -p ferrisma-libaom --no-default-features --features encode --test feature_configs
cargo test -p ferrisma-libaom --no-default-features --features decode --test feature_configs
cargo test -p ferrisma-libaom --test feature_configs
```

## One source

`src/libaom` is the one owned source for every build profile and target
([ADR 0063](../../docs/adr/0063-translate-libaom-once-into-one-owned-source.md)).
It was translated once from the unchanged C and is maintained by hand since;
the tools that made it are no longer in the repository. Target differences are
`#[cfg(target_arch)]` items, Debug-only C code is `#[cfg(debug_assertions)]`.
The modules are nested like the C directories. They share the C-ABI types,
constants and macros in `src/libaom/types.rs`, ordered by C header; what only the
encoder or the decoder uses is in `av1/encoder/types.rs` or
`av1/decoder/types.rs`. The inline functions and tables of a header stand once
in the module with the header's name (`av1/common/av1_common_int.rs` for
`av1_common_int.h`). Do not redeclare any of them in a unit.
`TRANSLATION.json` records the origin of every unit and both targets'
dispatch; `tools/aom_manifest.py` reads it.

## `unsafe`

[UNSAFE.md](UNSAFE.md) reports the safe share of the function-body lines of
`src` and the `unsafe` regions of each module; `unsafe-baseline.txt` holds the
numbers no change may make worse (ADR 0059, amendment of 2026-12-03), and the
functions and tables that still stand identically in more than one place. Both
are generated:

```sh
cargo xtask aom-unsafe          # measure and compare with both files
cargo xtask aom-unsafe --write  # record progress; refuses a regression

# After merging identical copies of a function into one module:
cargo xtask aom-unsafe --write --base origin/main
```

No change may add an identical copy of a function or table. Put what more than
one module needs into the module named after its C header and import it.

## SIMD dispatch

Hand-translated kernels live in `src/simd` at their original paths and are
reached through the RTCD tables
([ADR 0056](../../docs/adr/0056-dispatch-hand-translated-aom-simd-through-translated-rtcd.md),
[ADR 0058](../../docs/adr/0058-dispatch-hand-translated-x86-simd-on-gnu-linux.md)).
Each target has a list of the functions the port implements: `rtcd/arm64.pl`
for AArch64 and `rtcd/x86_64.pl` for x86-64. They were written as overlays for
the original `cmake/rtcd.pl`, which withdraw every specialization that has no
kernel here. `tools/check_aom_dispatch.py` checks that the RTCD units
dispatch exactly these functions, so a new kernel needs its entry in the list
and its assignment in the RTCD unit (ADR 0056, ADR 0058).

- Arm: 631 RTCD functions dispatch to Neon kernels: the high-bitdepth set (190
  intra predictors, transforms, CDEF, quantization) and, since 2026-11-13, the
  still-image 8-bit inverse transform `av1_inv_txfm_add`, the 40 loop filters,
  the 190 8-bit intra predictors with `av1_dr_prediction_z1/z2/z3`, the 9 CfL
  getters, the 4 loop-restoration kernels, 20 quantization, 8-bit forward
  transform, SSE/distortion and txb kernels, and `aom_sum_sse_2d_i16`,
  `av1_get_horver_correlation_full`, `av1_get_nz_map_contexts` and
  `av1_round_shift_array`. The last two are dispatched although they are not
  exact with `_c` for every argument (extra context positions; wrapping where
  `_c` saturates), because the original's Neon build runs them too and the
  SIMD-against-original gate is identical. The per-size `av1_inv_txfm2d_add_*`
  entry points are not dispatched (see `rtcd/arm64.pl`). Since 2026-11-20
  the CNN partition kernel, `av1_nn_predict` and the Hadamard kernels follow
  the original's Neon build, which differs from `_c` (summation and
  coefficient order), and so do the 106 variance, MSE and SSE/sum kernels.
  ADR 0056 lists what remains on `_c`.
- x86-64: 420 RTCD functions dispatch through 542 kernel assignments, because
  some functions have both an SSE2, SSSE3 or SSE4.1 and an AVX2 variant.
  Since 2026-11-14 that includes the 8-bit inverse transform
  `av1_inv_txfm_add` (SSSE3 and AVX2) and the 40 loop filters (SSE2, and AVX2
  for the quad and high-bitdepth dual kernels upstream has; the SSE2 quad
  vertical filters call the horizontal ones through RTCD, as upstream does),
  and the 8-bit intra predictors (SSE2, SSSE3 smooth and Paeth, AVX2) with
  `av1_dr_prediction_z1/z2/z3` (SSE4.1, AVX2). The 24 8-bit DC, DC_TOP,
  DC_LEFT, DC_128, V and H predictors for 4x4, 8x8, 16x16 and 32x32 exist
  upstream only in `intrapred_asm_sse2.asm` and stay on `_c` until rebuilt with
  intrinsics ([ADR-0044](../../../../docs/adr/0044-no-assembly-acceleration-through-rust-intrinsics.md), D2); the 8-bit
  quantizers `av1_quantize_fp` (+ `_32x32`, `_64x64`), `av1_quantize_lp` and
  `aom_quantize_b` (+ `_32x32`, `_64x64`) with SSE2, SSSE3 and AVX2 kernels; the
  SSSE3 `aom_quantize_b` and `aom_quantize_b_32x32` exist only in
  `quantize_ssse3_x86_64.asm` and stay withdrawn ([ADR-0044](../../../../docs/adr/0044-no-assembly-acceleration-through-rust-intrinsics.md), D2); SSE and distortion:
  `aom_sse`, `aom_highbd_sse`, `aom_sum_squares_2d_i16`, `aom_sum_squares_i16`,
  `aom_var_2d_u8`, `aom_var_2d_u16`, `aom_sum_sse_2d_i16`, `aom_get_blk_sse_sum`
  and the 16-bit MSE kernels; `av1_txb_init_levels` (SSE4.1, AVX2); the 8-bit
  forward transform `av1_lowbd_fwd_txfm` (SSE4.1, AVX2) and `av1_fwht4x4`
  (SSE4.1); the 9 CfL getters (SSE2, SSSE3, AVX2); the 4 loop-restoration
  kernels `av1_wiener_convolve_add_src` (SSE2, AVX2),
  `av1_highbd_wiener_convolve_add_src` (SSSE3, AVX2),
  `av1_selfguided_restoration` and `av1_apply_selfguided_restoration` (SSE4.1,
  AVX2); `av1_get_horver_correlation_full` (SSE4.1, AVX2);
  `av1_get_nz_map_contexts` (SSE2); `av1_round_shift_array` (SSE4.1); `av1_interp_cubic_rate_dist` (SSE2); since 2026-11-20 the CDEF kernels and
  `av1_highbd_quantize_fp` also at SSE4.1, and the variance family (SSE2,
  SSE4.1, AVX2; the high-bitdepth SSE2 variances call NASM and stay on `_c`). The high-bitdepth DC
  and V predictors for 4x4 to 32x32 exist upstream only as NASM and stay on `_c`,
  as do the high-bitdepth smooth and Paeth predictors, which have no x86
  specialization. AVX-512 is not dispatched.
- Scope (Ferrisma decision D6, 2026-11-13): nothing above AVX2 on x86-64 or
  above baseline Neon on Arm runs in v1.0, and none is translated, so there is
  no opt-in. `x86_simd_caps()` still reports `HAS_AVX512` and
  `aom_arm_cpu_caps()` still reports DotProd and I8MM, as the originals do, but
  no table entry tests those flags; `tests/dispatch_scope.rs` scans the three
  RTCD units, each with both targets' tables, to keep it so. An original comparable with this port is built
  with `-DENABLE_AVX512=0` (x86-64) or `-DENABLE_NEON_DOTPROD=0
  -DENABLE_NEON_I8MM=0 -DENABLE_SVE=0 -DENABLE_SVE2=0` (arm64), the CMake
  switches behind the generator's `--disable-*` options, or run with
  `AOM_SIMD_CAPS_MASK=0x1ff` (x86-64) or `0x3` (arm64).
- `x86_simd_caps()` is translated with the RTCD units. Only its CPUID lowering is
  replaced by `core::arch::x86_64::__cpuid_count` (three sites). XGETBV runs
  through `core::arch::x86_64::_xgetbv(0)` since 2026-11-16 (engine ADR-0044,
  port ADR 0023).

Every dispatched `<name>_<extension>` must be bit-exact with `<name>_c` for the
same arguments. `cargo test --release -p ferrisma-libaom --test simd` runs
supplementary transcriptions of the original exact-match SIMD tests (147 on Arm
on 2026-11-13, 79 on x86-64 at the last recorded run), and `tools/check_aom_simd_identity.py`
requires byte-identical AVIF output for every selection (`AOM_SIMD_CAPS`,
`AOM_SIMD_CAPS_MASK=0`). The original libaom SIMD tests do not run against these
kernels yet, because the original test build uses the generic configuration and
compiles no SIMD instantiations.
