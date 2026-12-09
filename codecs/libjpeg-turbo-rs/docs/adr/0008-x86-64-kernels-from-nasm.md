# Rewrite the x86-64 kernels from NASM as SSE2 and AVX2 intrinsics

- Status: accepted
- Created: 2026-11-08
- Updated: 2026-12-09

## Context

[ADR 0004](0004-simd-after-the-portable-port.md) rewrites the x86-64 kernels
from upstream's NASM sources as `core::arch::x86_64` intrinsics and replaces
the CPUID code with runtime feature detection.
[ADR 0007](0007-neon-kernels-and-unsafe.md) settles the `simd` feature, the
module layout and the unsafe code for AArch64 and names work package 10 as a
reason to review it.

The decoder uses 16 files of `simd/x86_64`:

- `jdcolor` and `jdcolext` (YCbCr to RGB), `jdmerge` and `jdmrgext` (merged
  upsampling) and `jdsample` (plain and fancy upsampling), each for SSE2 and
  for AVX2;
- `jidctint` for SSE2 and AVX2, and `jidctfst`, `jidctflt` and `jidctred`
  (2x2 and 4x4) for SSE2;
- `jsimdcpu.asm`, which reports SSE2 on every CPU and AVX2 when CPUID leaf 7
  reports it and the operating system saves the YMM registers (`XGETBV`).

As in C, `jdcolor-*.asm` and `jdmerge-*.asm` include their `ext` file once
per pixel format. The include files in `simd/nasm` hold macros: the stack
slots `wk(i)`, the register names for each pixel layout (`jcolsamp.inc`), the
DCT constants (`jdct.inc`) and the calling convention. Each kernel file has a
constant table `jconst_*`, aligned to 32 bytes.

The asm is register-level code. It loads and stores rows with aligned moves
(`movdqa`, `vmovdqa`), which rely on `alloc_sarray` aligning rows to
`ALIGN_SIZE`, 32 bytes with `WITH_SIMD`. Like the Neon kernels, it reads past
the last column into that padding, and the color converters and merged
upsamplers end each row with partial stores, so that they write no byte past
`output_width`. The plain and fancy upsamplers write whole vectors into the
upsampler's own rows, which `alloc_sarray` pads.

On x86-64, `jsimd.c` prefers AVX2 to SSE2 for each kernel that has both. It
checks that the kernel's constant table is aligned (`IS_ALIGNED_SSE`,
`IS_ALIGNED_AVX`), and `JSIMD_FORCESSE2=1` limits the selection to SSE2.

Every x86-64 target of Rust enables SSE2, so SSE2 intrinsics are safe to call
anywhere in the crate. AVX2 needs a check at run time: a call into a
`#[target_feature(enable = "avx2")]` function from code without the feature
is unsafe. `std::is_x86_feature_detected!` checks the CPUID bits and the
operating system's register state. Rosetta 2 runs x86-64 code with AVX2 on an
ARM64 Mac, but reports AVX2 through CPUID only when the environment sets
`ROSETTA_ADVERTISE_AVX=1`.

## Decision

1. **The `simd` feature takes effect on x86-64 too.** `build.rs` sets
   `cfg(with_simd)` for `x86_64` as for `aarch64`. Decisions 1, 3, 4 and 5 of
   ADR 0007 apply unchanged:
   - `unsafe` code stays in a module of loads and stores, `src/x86.rs`, and
     in `src/jsimd.rs`;
   - the kernel modules declare `#![forbid(unsafe_code)]`;
   - a read past the last column converts a slice that ends at the end of the
     allocation;
   - `init_simd` reads the environment as upstream does, with
     `JSIMD_FORCESSE2` for x86-64.
2. **One module per asm file.** The kernel files become `src/jdcolor_sse2.rs`,
   `src/jdcolext_sse2.rs` and so on, named as `tools/units.json` maps them.
   - An `ext` file is a generic function with const parameters, which its
     main file instantiates per pixel format, as `jdcolext.rs` is.
   - `jsimdcpu.asm` is translated in `src/jsimdcpu.rs` next to the AArch64
     file, each under its `target_arch`.
   - The include files of `simd/nasm` are not modules: the kernels expand
     their macros where they use them.
   - The encoder's files are not translated (ADR 0001), and neither are the
     i386 files: the port's SIMD targets are AArch64 and x86-64 (ADR 0004).
3. **The rewrite keeps the asm's order and names.**
   - Each `GLOBAL_FUNCTION` becomes one Rust function of the same name with
     the signature of its `*_simd` slot, marked
     `#[target_feature(enable = "sse2")]` or `#[target_feature(enable = "avx2")]`.
   - Each vector instruction becomes the intrinsic that compiles to it, in
     the asm's order.
   - A register is a local variable with the register's name (`xmm0`,
     `ymmA`), so that each Rust line reads against its asm line. A
     register-to-register move is an assignment, and the stack slots `wk(i)`
     are a local array `wk`.
   - An instruction whose result does not depend on its register's earlier
     value (`pcmpeqw x, x`, `pxor x, x`) becomes the constant intrinsic
     (`_mm_set1_epi16(-1)`, `_mm_setzero_si128()`).
   - A NASM macro of the file becomes a function of the same name. A `%if`
     on a configuration constant keeps the branch that the oracle's
     configuration takes.
   - The asm comments are kept.
   - The calling convention (`COLLECT_ARGS`, pushes and pops, `ENDBR64`), the
     pointer arithmetic and the loop counters become Rust control flow over
     indices. A label becomes a loop or block, with the label's name in a
     comment. The `%ifdef WIN64` branches are dropped, as Windows is not a
     target (ADR 0005).
   - A constant table becomes a `static` with the asm's layout, its labels as
     fields and `#[repr(C, align(32))]`, as `ALIGNZ 32` aligns it. The
     `IS_ALIGNED_*` checks of `jsimd.c` test its address as upstream does.
4. **Unaligned memory access.** `src/x86.rs` holds the loads and stores, named
   after their intrinsics and taking references to arrays of exactly the
   bytes they touch, as `src/neon.rs` does. Aligned and unaligned moves of
   the asm both become the unaligned intrinsics (`_mm_loadu_si128`,
   `_mm256_storeu_si256`), because a row slice carries no alignment. They
   move the same values. On a misaligned address, the asm's aligned move
   would fault, but the port's doesn't, and there is no fault to reproduce.
   The non-temporal stores (`movntdq`, `vmovntdq`) become the same
   unaligned stores, so the asm's test of the output address that chooses
   between them falls away; the `sfence` after them stays. `vzeroupper` is
   left to the compiler, which emits it where AVX code returns to SSE code.
   The `prefetchnta` hints are left out, as they change no values.
   A partial store, such as `movq`, `movd` or the byte stores at a row's
   tail, writes the bytes in safe code.

   Where the asm writes into its input rows, the port's kernel reads a local
   copy of the affected vector with the asm's change applied, because the
   kernel slots take input rows read-only (ADR 0005). The fancy upsamplers
   store a "dummy sample" (`inptr[w] = inptr[w-1]`) in the padding after the
   last column. The kernel's loads see the same samples, so the outputs are
   the same. Only that padding byte of the input row differs afterwards,
   and the decoder reads it only through these kernels, which set it again
   first.
5. **Detection.** On x86-64, `jpeg_simd_cpu_support` reports `JSIMD_SSE2`
   and `JSIMD_SSE`, and adds `JSIMD_AVX2` when
   `is_x86_feature_detected!("avx")` and `is_x86_feature_detected!("avx2")`
   both hold. Together they test the bits that `jsimdcpu.asm` tests: the
   AVX2 bit of leaf 7, the OSXSAVE and AVX bits of leaf 1, and the XMM and
   YMM state of `XGETBV`. `jsimd.c`'s entry points select a kernel only for
   a bit that this function reported, and the environment can only clear
   bits. An `unsafe` call of an AVX2 kernel in `src/jsimd.rs` is therefore
   sound.
6. **Verification on x86-64.** The `simd` oracle is built with NASM. On
   x86-64, `tools/check.py` runs the test suite against it three times: with
   AVX2, with `JSIMD_FORCESSE2=1` and with `JSIMD_FORCENONE=1`, in the port
   and the oracle alike. It sets `LIBJPEG_EXPECT_SIMD` to the instruction
   set that the dispatch test must find selected, so that a pass can't come
   from the C routines alone.
   - CI runs these checks on `ubuntu-latest`, an x86-64 host with AVX2.
   - On an ARM64 Mac, `tools/build_oracle.py --arch x86_64` builds the oracle
     for Rosetta 2. `tools/check.py --arch x86_64` runs the tests for
     `x86_64-apple-darwin` with `ROSETTA_ADVERTISE_AVX=1`.
   - Speed is measured only on native x86-64.

## Consequences

- On x86-64 the default build decodes with AVX2 where the CPU has it and with
  SSE2 elsewhere. As on AArch64, `default-features = false` gives the
  reference configuration without unsafe code.
- The float IDCT is upstream's SSE code. Its results equal the `simd`
  oracle's, which upstream checks with its `FLOATTEST8=sse` hashes, and
  differ from the reference oracle's C float IDCT.
- The kernel modules read against the asm line by line, but not against C.
  The bit-exactness argument rests on the instruction order and on the
  differential tests, not on a C original.
- The loads can't fold into an SSE2 instruction's memory operand when the
  compiler can't prove the alignment, which costs a move per load. The
  speed measurement shows whether that matters.

## Alternatives considered

- **Assemble and link upstream's NASM objects.** That is a C and assembler
  build dependency, not a Rust port, and it would bypass the unsafe policy of
  ADR 0003.
- **Inline assembly (`asm!`).** It would copy the instructions, but every
  kernel would be one `unsafe` block, with register allocation and memory
  operands that review cannot check against slices.
- **Translate the AArch64 C kernels' structure instead of the asm.** The x86
  arithmetic, such as `pmulhw` scaling and its rounding, differs from the
  Neon code. Only the asm's own instruction order gives its results.
- **Aligned loads behind a runtime alignment check.** It would reproduce the
  `movdqa` forms but add a branch per access. Upstream relies on
  `alloc_sarray` rather than checking, and the values are the same.

## Validation

The record is falsified if a decode or a kernel's output differs from the
`simd` oracle in any of the three modes, if a dispatch test passes with a
kernel set other than `LIBJPEG_EXPECT_SIMD`, if a kernel panics on a
conversion where the asm stays within its allocation, or if a load or store
wrapper touches memory outside its array.

## Review when

- Upstream adds or replaces x86-64 kernels, for example with AVX-512, or
  changes the decoder's `WITH_SIMD` branches.
- The speed measurement shows a kernel clearly slower than its asm.
- Rust makes the pointer loads and stores of `core::arch` safe.

## Amendment (2026-12-08): AVX2 codegen and inner-loop parity (issue #74)

### Findings from release disassembly

The 2026-11-13 static analysis recorded in
[ADR 0004](0004-simd-after-the-portable-port.md) noted that the initial AVX2
color converter (~438 instructions vs ~250 in upstream NASM) and IDCT (~589
instructions before `write_rows`, 380 instructions at the pre-change HEAD vs
251 in upstream NASM) gained less over SSE2 than upstream's NASM kernels on
native x86-64.

Disassembling `target/x86_64-apple-darwin/release/examples/bench` alongside
the `simd` oracle's NASM objects (`objdump -d --no-show-raw-insn`) showed
that **VEX-encoded AVX2 instructions already fold unaligned memory operands**
(unlike legacy SSE2, VEX instructions do not fault on unaligned memory
operands, so LLVM folds `_mm256_loadu_si256` into `vpmullw`, `vpmulhw`,
`vpermq`, and `vpmovzxbw` directly). The real codegen gap came from seven
avoidable sources:

1. **Per-iteration slice bounds checks in vector loops and tails** across
   `jdcolext_avx2`, `jdmrgext_avx2`, and `jdsample_avx2` (for example, 6
   bounds checks per 32-pixel iteration in `jsimd_ycc_rgb_convert_avx2` and 15
   bounds-check instructions inside the 26-instruction `h2v1_upsample` loop).
2. **LLVM shuffle-combining pessimization in `jidctint_avx2::DOTRANSPOSE`**:
   two consecutive 2-input `unpacklo/hi_epi16` passes in the literal NASM
   order caused LLVM to fold phases 2 and 3 into `2 vmovdqa + 8 vpshufb +
   4 vpblendd` with four 32-byte `.rodata` mask loads across the two passes.
3. **Eager 8-row GPR extraction in `jidctint_avx2`**: extracting all 8 rows
   into GPRs before branching on `RowListMut::Shared`/`Separate` forced 5
   callee-saved register pushes/pops, 4 `vpshufd $0x4e` shuffles, and 8
   per-row overflow checks (`cmpq $-0x9`).
4. **Out-of-line `RowListMut::two_rows_mut` calls** inside the h2v2
   upsamplers' row loops emitted `vzeroupper + callq` every row pair,
   clobbering all 16 YMM registers and expanding `jsimd_h2v2_fancy_upsample_avx2`
   to a 424-byte stack frame with 86 stack accesses.
5. **Per-iteration `DummyRow` checks and 4-instruction byte widening in
   `jdsample_avx2`**: `DummyRow::vector` tested `col == dummy_col` on every
   column load even though the dummy sample only ever affects the final
   32-byte block, and `h2v2_fancy` round-tripped 4 intermediate vectors per
   block through the output rows and a 128-byte `wk` stack frame.
6. **120-byte `[JSAMPROWS_AT; 3]` array reconstruction** in
   `jsimd_h2v2_merged_upsample_avx2` on every call pair.
7. **Redundant `sfence` instructions** at `.endcolumn` in `jdcolext_avx2`
   and `jdmrgext_avx2` even though Decision 4 replaced all non-temporal
   `vmovntdq` stores with regular `vmovdqu` stores.

### Changes to Decisions 3 and 4 for the AVX2 kernels

While keeping `#![forbid(unsafe_code)]`, zero assembly (ADR-0044), and 100%
bit-identical output against the NASM `simd` oracle (ADR-0041):

- **Pre-sliced row windows and `split_off_mut` tails**: `jdcolext_avx2`,
  `jdmrgext_avx2`, and `jdsample_avx2` slice each input and output row to its
  exact vector byte count once per row and iterate over fixed-size chunks
  (`slice::as_chunks` / `as_chunks_mut` and `split_off_mut`), removing all
  bounds checks from every inner vector loop and tail.
- **Omit `sfence` when no non-temporal store is emitted**: supersedes the
  clause in Decision 4 that kept `sfence` in `jdcolext_avx2` and
  `jdmrgext_avx2`; all stores are regular `vmovdqu`, so no weakly-ordered
  store fence is needed.
- **Butterfly-ordered `DOTRANSPOSE` and direct XMM stores in `jidctint_avx2`**:
  reordering phases 2–4 into a 4-vector fan-in produces the exact 16
  `vpermq`/`vpunpcklwd`/`vpunpckhwd` instructions without `vpshufb` mask
  reloads, and storing the 4 packed XMM row pairs directly with
  `_mm_storel_epi64` (`vmovq`) and `_mm_extract_epi64::<1>` (`vpextrq`)
  eliminates all callee-saved pushes/pops and per-row overflow checks.
- **Shared `h2v1_merged_row` helper**: `jsimd_h2v1_merged_upsample_avx2` and
  `jsimd_h2v2_merged_upsample_avx2` share a slice-based row helper, avoiding
  the 120-byte `JSAMPROWS_AT` array rebuild and letting LLVM keep `wk[0..3]`
  in registers (0-byte frame, 0 YMM spills).
- **Peeled final block, `vpmovzxbw`, and on-the-fly vertical sums in
  `jdsample_avx2`**: `h2v1_fancy` and `h2v2_fancy` peel only the final
  32-byte block for the dummy sample, widen bytes with
  `_mm256_cvtepu8_epi16` (`vpmovzxbw` with folded 16-byte loads in `h2v2`),
  and compute `h2v2` vertical sums on the fly with scalar right-edge sums so
  no scratch round-trips or `wk` spills occur. `RowListMut::two_rows_mut` is
  `#[inline(always)]` so h2v2 row loops emit zero `vzeroupper + callq`.

### Measured x86-64 disassembly (before vs after vs upstream NASM)

Measured with `objdump -d --no-show-raw-insn` on
`target/x86_64-apple-darwin/release/examples/bench` (Rust) and
`build/oracle/simd-x86_64` (upstream libjpeg-turbo 3.2.1 NASM):

| Kernel | Upstream NASM (total / inner loop / frame) | Rust before (total / hot / inner loop / frame / stack ops) | Rust after (total / hot / inner loop / frame / stack ops) |
| --- | --- | --- | --- |
| `jsimd_idct_islow_avx2` | 251 / 251 (straight-line) / 0 B | 380 / 308 (Shared) / 308 / 0 B / 5 pushes, 17 RIP loads | 345 / **251** (Shared) / **251** / **0 B** / **0** pushes, 13 RIP loads |
| `jsimd_ycc_rgb_convert_avx2` (RGB, 3 B/px) | 231 / 119 (32 px) / 64 B | 436 / 360 / 126 (6 bounds checks) / 136 B / 35 stack ops, 1 call | 374 / 303 / **108** (0 checks, 0 stack ops) / **56 B** / 16 stack ops, **0** calls |
| `jsimd_ycc_extrgbx_convert_avx2` (RGBX, 4 B/px) | 210 / 113 (32 px) / 64 B | 386 / 320 / — / 120 B / 33 stack ops, 2 calls | 343 / 272 / **97** (0 checks, 0 stack ops) / **56 B** / 16 stack ops, **0** calls |
| `jsimd_h2v1_merged_upsample_avx2` (RGB, 3 B/px) | 216 / 188 dyn (64 px) / 96 B | 478 / 404 / 212 (5 stack ops) / 40 B / 15 stack ops | `h2v1_merged_row`: 315 / 275 / **177** (0 checks, 0 stack ops) / **0 B** / 3 stack ops (wrapper: 103 / 63) |
| `jsimd_h2v1_extrgbx_merged_upsample_avx2` (4 B/px) | 195 / 174 dyn (64 px) / 96 B | 417 / 357 / — / 40 B / 15 stack ops | `h2v1_merged_row`: 276 / 252 / **155** (0 checks, 0 stack ops) / **0 B** / 3 stack ops (wrapper: 103 / 63) |
| `jsimd_h2v2_merged_upsample_avx2` | 66 / 2 calls / 32 B | 105 / 88 / 2 calls / 168 B / 26 stack ops | 139 / 104 / 2 calls to `h2v1_merged_row` / **88 B** / 18 stack ops |
| `jsimd_h2v1_upsample_avx2` | 57 / 11 (64 px) / 0 B | 323 / 226 / 26 (15 bounds-check insns) / 72 B / 29 stack ops | 419 (unswitched + 2x unrolled) / **14 per 128 px (7 / 64 px)**, 0 checks, 0 stack ops / 72 B / **0** calls |
| `jsimd_h2v2_upsample_avx2` | 65 / 14 (64x2 px) / 0 B | 206 / 148 / 26 + `vzeroupper + call` / 104 B / 20 stack ops | 357 (unswitched) / **10 (64x2 px)**, 0 checks, 0 stack ops / **88 B** / **0** calls |
| `jsimd_h2v1_fancy_upsample_avx2` | 104 / 57 (64 px) / 0 B | 317 / 251 / 95 (`DummyRow` + checks) / 216 B / 45 stack ops | 251 / 215 / **43 (64 px)**, 0 checks, 0 stack ops / **120 B** / 22 stack ops, **0** hot calls |
| `jsimd_h2v2_fancy_upsample_avx2` | 227 / 131 (64x2 px) / 128 B | 583 / 460 / 184 (11 stack ops) + `vzeroupper + call` / 424 B / 86 stack ops | 476 / 398 / **103 (64x2 px)**, 0 checks, 0 stack ops / **232 B** / 39 stack ops, **0** hot calls |

Every AVX2 inner loop across the decoder pipeline now has **zero** YMM
spills, **zero** stack accesses, **zero** out-of-line calls, and **zero**
bounds checks, with inner-loop instruction counts at or below upstream NASM.

### Remaining gaps and native x86-64 validation

- `jsimd_idct_islow_avx2` retains safe `RowListMut::Shared`/`Separate`
  dispatch and 8 per-row `cmpq`/`ja` bounds checks (required by
  `#![forbid(unsafe_code)]`), while matching upstream NASM's 251 instructions
  on the full-AC `Shared` fast path.
- `jsimd_h2v1_upsample_avx2` and `jsimd_h2v2_upsample_avx2` have larger
  total function sizes than upstream NASM because LLVM loop-unswitches the
  outer row loop across `Shared`/`Separate` and odd-tail cases and 2x-unrolls
  the 5-vector-instruction `h2v1` body; per-block dynamic instruction counts
  are lower than NASM.
- Unaligned store overhead on misaligned caller buffers (if any) and actual
  wall-clock AVX2-vs-SSE2 speedup cannot be measured under Rosetta 2 and
  remain to be confirmed with `tools/bench.py` on a native Linux x86-64 host
  before closing issue #74.

## Amendment (2026-12-09): Native Linux x86-64 validation and follow-up AVX2 refinements (issues #74, #76)

### Follow-up AVX2 kernel refinements

Two additional safe-intrinsic refinements were applied on top of the 2026-12-08
overhaul without adding any `unsafe` blocks or assembly:

- **`jidctint_avx2` 256-bit zero-column test**: replaced the 7-step 128-bit
  `vpor` + `vpacksswb`×2 + `vmovd` all-zero AC column check with three 256-bit
  `_mm256_or_si256` reductions over rows 2–7, one 128-bit `_mm_or_si128` fold
  with row 1, and `_mm_testz_si128` (`vptest`). LLVM reuses the three loaded
  YMM registers directly in `vpmullw` on the full-AC path while keeping zero
  callee-saved pushes (`1 pushq %rbp`, 0-byte frame).
- **`jdcolext_avx2` constant hoisting (`black_box`)**: passing
  `&jconst_ycc_rgb_convert_avx2` and `neg_128` through `core::hint::black_box`
  outside `.rowloop` prevents LLVM from folding constant-table loads into
  in-loop `vpbroadcastw` instructions and reassociating `G - (Cr - 128) + Y`
  into two extra `vpaddw` additions per 32-pixel iteration. Every inner vector
  loop emits **0** `vpbroadcastw`, **0** YMM spills, **0** stack accesses, and
  **0** bounds checks (107 instructions including loop control for 3 B/px RGB
  vs 119 in upstream NASM; 97 instructions for 4 B/px RGBX vs 113 in upstream
  NASM).

### Native Linux x86-64 benchmark results (`ubuntu-latest`)

Measured with `tools/bench.py` (`--repeats 10 --runs 5`) on native Linux x86-64
(`ubuntu-latest`, `Linux-7.0.0-1020-azure-x86_64`) against upstream
`libjpeg-turbo 3.2.1` (NASM AVX2/SSE2). The full before-vs-after x86-64 and
ARM64 tables are recorded in
[benchmark-2026-12-09-issues-74-76.md](../benchmark-2026-12-09-issues-74-76.md)
(baseline `main` run `48349500092`, branch run `48357065080`).

1. **Overall x86-64 speed**: The Rust port beats upstream C `libjpeg-turbo 3.2.1`
   on **16/16** workloads in **AVX2** mode (`0.859x`–`0.966x` C) and **16/16**
   workloads in **SSE2** mode (`0.848x`–`0.955x` C). On `baseline 4:4:4, RGB`
   (the canonical issue #74 workload), Rust AVX2 decodes in `27.91 ms` vs C AVX2
   `31.68 ms` (`0.881x`, 11.9% faster than C); on `baseline 4:2:0, RGB`,
   `19.64 ms` vs `21.98 ms` (`0.894x`, 10.6% faster than C); on
   `arithmetic 4:2:0, RGB`, `196.75 ms` vs `220.73 ms` (`0.891x`, 10.9% faster
   than C).
2. **AVX2 gain over SSE2 (closing issue #74)**: In the initial PR #12
   measurement that opened issue #74, Rust gained only `2.0 ms` (+3.7%) going
   from SSE2 to AVX2 on `4:4:4 RGB` compared to C's `5.9 ms` (+11.2%). On
   current native Linux x86-64 (`48357065080`), `tools/bench.py` isolates the
   SSE2 → AVX2 savings directly:

| Scope (native Linux x86-64, 3632x2384 photo) | C SSE2 | C AVX2 | C AVX2 gain | Rust SSE2 | Rust AVX2 | Rust AVX2 gain | Rust / C (AVX2) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `baseline 4:2:0, RGB` | 25.33 ms | 21.98 ms | +3.35 ms (+13.2%) | 22.66 ms | 19.64 ms | +3.02 ms (+13.3%) | **0.894x** |
| `baseline 4:4:4, RGB` (total) | 36.61 ms | 31.68 ms | +4.93 ms (+13.5%) | 32.06 ms | 27.91 ms | +4.16 ms (+13.0%) | **0.881x** |
| `baseline 4:4:4, RGBX` (total) | 36.72 ms | 31.36 ms | +5.36 ms (+14.6%) | 31.15 ms | 27.15 ms | +4.01 ms (+12.9%) | **0.866x** |
| `idct_islow` (`4:4:4 YCbCr`, IDCT only) | 36.57 ms | 33.19 ms | +3.38 ms (+9.2%) | 31.83 ms | 29.07 ms | +2.76 ms (+8.7%) | **0.876x** |
| `ycc_rgb_convert` (isolated Δ: RGB − YCbCr) | — | — | +1.55 ms | — | — | +1.40 ms (90% of C) | — |
| `ycc_extrgbx_convert` (isolated Δ: RGBX − YCbCr) | — | — | +1.98 ms | — | — | +1.25 ms (63% of C) | — |

Note: `4:4:4 YCbCr` uses scalar `null_convert`, which is invariant across SSE2
and AVX2, so `(RGB − YCbCr)_SSE2 − (RGB − YCbCr)_AVX2` cancels `null_convert`
and isolates the exact SSE2-to-AVX2 savings of the color converter alone.

### Remaining structural Rust/intrinsics cost

The remaining small difference in raw AVX2-over-SSE2 milliseconds (0.62 ms on
`idct_islow`, 0.15 ms on `ycc_rgb_convert`, 0.73 ms on `ycc_extrgbx_convert`)
reflects three intentional, documented trade-offs rather than avoidable codegen
bugs:

1. **Safe row-slice bounds checks in `jsimd_idct_islow_avx2`**: keeping
   `#![forbid(unsafe_code)]` requires `RowListMut::Shared`/`Separate` dispatch
   and 8 per-row `cmpq`/`ja` bounds checks before writing the 8×8 output rows
   (attempts to collapse them into a single `max_off` check caused LLVM to spill
   4 callee-saved registers and emit worse per-row checks).
2. **Regular `vmovdqu` vs non-temporal `vmovntdq` in `jdcolext_avx2`**: per
   Decision 4, Rust emits regular `vmovdqu` stores instead of branching on
   32-byte alignment to emit `vmovntdq + sfence`. On full-frame 34.6 MB RGBX
   buffers (where every row is 32-byte aligned at width 3632), `vmovntdq` avoids
   read-for-ownership (RFO) cache traffic in C's AVX2 RGBX path while regular
   stores keep streaming row sinks hot in L1. Even without `vmovntdq`, Rust AVX2
   RGBX finishes 13.4% faster than C AVX2 (`27.15 ms` vs `31.36 ms`).
3. **Saturating `f32 as i32` in portable x86-64 `jidctflt`**: on x86-64 without
   SIMD (`--no-default-features`), Rust's safe `f32 as i32` emits saturating
   NaN/overflow guards (`ucomiss` + branch + `cmovp`) 64 times per block whereas
   C's `(int)x` compiles to a single `cvttss2si` (and AArch64's `fcvtzs`
   saturates in one instruction). This explains the `1.096x` portable x86-64
   float IDCT ratio; the SIMD x86-64 float IDCT uses SSE intrinsics and beats C
   at `0.902x`.
