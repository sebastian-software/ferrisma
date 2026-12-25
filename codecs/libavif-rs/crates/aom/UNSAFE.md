# `unsafe` in `ferrisma-libaom`

Generated from `src` by `cargo xtask aom-unsafe --write`. Do not edit it:
`cargo xtask aom-unsafe` fails when this file or `unsafe-baseline.txt` differs
from what the source gives.

libavif-rs [ADR 0059](../../docs/adr/0059-freeze-the-libaom-translation-and-gate-owned-code-on-golden-outputs.md)
sets the goal of at least 95 % safe Rust for this crate and the ratchet towards
it; its amendment of 2026-12-03 defines what is counted. In short:

- The safe share is taken over function-body lines of the non-test sources:
  the lines with code between the braces of a function. Tables, types and
  declarations do not count.
- An `unsafe` region is the body of an `unsafe fn`, an `unsafe` block that is
  not inside another region, or an `unsafe impl`.
- A module is a source file.
- Macros are counted as written, not as expanded: a function in a macro
  definition counts once, there. Where a macro writes a function around a
  block of its caller, the block counts as that function's body at each call.
- A region has a `SAFETY:` comment when one stands inside it or directly above
  it.

## Totals

| Measure | Value |
| --- | ---: |
| Safe share of function-body lines | 1.43 % |
| Function-body lines | 379,562 |
| Safe function-body lines | 5,448 |
| `unsafe` function-body lines | 374,114 |
| `unsafe` regions | 9,766 |
| Regions without a `SAFETY:` comment | 9,753 |
| Modules | 310 |
| Modules without an `unsafe` region | 20 |
| Modules under `#![forbid(unsafe_code)]` | 2 |

## Categories

A category says where a region comes from, as far as the tree tells. It is not a
reviewed reason. ADR 0059 keeps `unsafe` for foreign calls, CPU feature dispatch,
the memory accesses of SIMD intrinsics and measured exceptions; whether a region
is one of these is decided when it is reviewed and gets its `SAFETY:` comment.
No region is a measured exception so far.

| Category | Regions | Without `SAFETY:` | Rule |
| --- | ---: | ---: | --- |
| foreign call | 6 | 0 | A region in a handwritten module that names a function or static of an `extern` block, or a `libc::` item. |
| CPU feature dispatch | 26 | 23 | A region in a translated RTCD unit (`libaom/**/*_rtcd.rs`) or in the CPU detection (`simd/aom_ports/`). |
| SIMD kernel | 2,963 | 2,961 | Any other region below `simd/`: the intrinsics kernels, which keep the raw-pointer signatures of the original. Not reviewed. |
| translated C | 6,771 | 6,769 | Any other region below `libaom/`: the owned translation of the C sources, raw pointers and C calling conventions throughout. Not reviewed. |
| unclassified | 0 | 0 | A region in a handwritten module that names nothing foreign. It needs a reviewed reason. |

## Regions with a `SAFETY:` comment

These regions state their invariant in the source. The others are counted per
module below and have no reason listed: nobody has reviewed them yet.

| Module | Region | Category | `SAFETY:` |
| --- | --- | --- | --- |
| `libaom/aom_dsp/aom_dsp_rtcd.rs` | `fn xgetbv` | CPU feature dispatch | XGETBV needs CR4.OSXSAVE, which CPUID.1:ECX bit 27 (OSXSAVE) reports and the OS can set only on a CPU with XSAVE, the feature `read_xcr` enables. The original calls xgetbv() only inside its branch that requires CPUID.1:ECX bits 27 and 28; the callers keep that branch. |
| `libaom/aom_scale/aom_scale_rtcd.rs` | `fn xgetbv` | CPU feature dispatch | XGETBV needs CR4.OSXSAVE, which CPUID.1:ECX bit 27 (OSXSAVE) reports and the OS can set only on a CPU with XSAVE, the feature `read_xcr` enables. The original calls xgetbv() only inside its branch that requires CPUID.1:ECX bits 27 and 28; the callers keep that branch. |
| `libaom/av1/common/av1_rtcd.rs` | `fn xgetbv` | CPU feature dispatch | XGETBV needs CR4.OSXSAVE, which CPUID.1:ECX bit 27 (OSXSAVE) reports and the OS can set only on a CPU with XSAVE, the feature `read_xcr` enables. The original calls xgetbv() only inside its branch that requires CPUID.1:ECX bits 27 and 28; the callers keep that branch. |
| `libaom/av1/encoder/tx_search.rs` | `fn dist_block_tx_domain` | translated C | the transform and the quantizer have written the `n` coefficients of this block to the plane's buffers, `qmatrix` and `scan` are the static tables of a transform with `n` coefficients, and nothing writes to any of them before the call returns. |
| `libaom/av1/encoder/txb_rdopt.rs` | `unsafe` block in `get_eob_cost` | translated C | the function writes one value through its pointer, to the local `eob_extra`, and reads its static tables with bounds checks. |
| `platform.rs` | `fn ferrisma_assert_fail` | foreign call | the translation passes the original static NUL-terminated strings. |
| `platform.rs` | `fn ferrisma_stderr` | foreign call | the C library initializes its standard streams before main. |
| `platform.rs` | `fn ferrisma_errno` | foreign call | each C runtime returns a valid thread-local pointer to `errno`. |
| `platform.rs` | `fn ferrisma_feenableexcept` | foreign call | changes only the calling thread's floating-point trap mask. |
| `platform.rs` | `fn ferrisma_fedisableexcept` | foreign call | changes only the calling thread's floating-point trap mask. |
| `platform.rs` | `fn sync_op` | foreign call | callers uphold POSIX mutex/condvar initialization, lock ownership, and lifetime contracts for the pointed-to synchronization objects. |
| `simd/av1/common/arm/av1_inv_txfm_neon.rs` | `unsafe` block in `get_flip_cfg` | SIMD kernel | the callers pass pointers to their own locals. |
| `simd/av1/common/arm/highbd_inv_txfm_neon.rs` | `unsafe` block in `get_flip_cfg` | SIMD kernel | the callers pass pointers to their own locals. |

## Modules with `unsafe` regions

| Module | Regions | Without `SAFETY:` | Safe lines | `unsafe` lines | Category |
| --- | ---: | ---: | ---: | ---: | --- |
| `libaom/aom/src/aom_codec.rs` | 15 | 15 | 43 | 149 | translated C |
| `libaom/aom/src/aom_decoder.rs` | 7 | 7 | 0 | 113 | translated C |
| `libaom/aom/src/aom_encoder.rs` | 11 | 11 | 0 | 241 | translated C |
| `libaom/aom/src/aom_image.rs` | 18 | 18 | 12 | 526 | translated C |
| `libaom/aom/src/aom_integer.rs` | 3 | 3 | 9 | 77 | translated C |
| `libaom/aom_dsp/aom_convolve.rs` | 16 | 16 | 26 | 214 | translated C |
| `libaom/aom_dsp/aom_dsp_rtcd.rs` | 7 | 6 | 0 | 3,977 | CPU feature dispatch |
| `libaom/aom_dsp/avg.rs` | 26 | 26 | 0 | 554 | translated C |
| `libaom/aom_dsp/binary_codes_reader.rs` | 7 | 7 | 13 | 50 | translated C |
| `libaom/aom_dsp/binary_codes_writer.rs` | 11 | 11 | 15 | 84 | translated C |
| `libaom/aom_dsp/bitreader.rs` | 6 | 6 | 0 | 14 | translated C |
| `libaom/aom_dsp/bitreader_buffer.rs` | 11 | 11 | 13 | 110 | translated C |
| `libaom/aom_dsp/bitwriter.rs` | 3 | 3 | 0 | 23 | translated C |
| `libaom/aom_dsp/bitwriter_buffer.rs` | 14 | 14 | 15 | 127 | translated C |
| `libaom/aom_dsp/blend_a64_hmask.rs` | 2 | 2 | 0 | 233 | translated C |
| `libaom/aom_dsp/blend_a64_mask.rs` | 4 | 4 | 12 | 878 | translated C |
| `libaom/aom_dsp/blend_a64_vmask.rs` | 2 | 2 | 0 | 213 | translated C |
| `libaom/aom_dsp/blk_sse_sum.rs` | 1 | 1 | 0 | 14 | translated C |
| `libaom/aom_dsp/entdec.rs` | 8 | 8 | 0 | 252 | translated C |
| `libaom/aom_dsp/entenc.rs` | 13 | 13 | 1 | 359 | translated C |
| `libaom/aom_dsp/fft.rs` | 25 | 25 | 3 | 1,941 | translated C |
| `libaom/aom_dsp/flow_estimation/corner_detect.rs` | 6 | 6 | 1 | 202 | translated C |
| `libaom/aom_dsp/flow_estimation/corner_match.rs` | 4 | 4 | 7 | 294 | translated C |
| `libaom/aom_dsp/flow_estimation/disflow.rs` | 17 | 17 | 14 | 721 | translated C |
| `libaom/aom_dsp/flow_estimation/flow_estimation.rs` | 1 | 1 | 0 | 43 | translated C |
| `libaom/aom_dsp/flow_estimation/ransac.rs` | 14 | 14 | 0 | 467 | translated C |
| `libaom/aom_dsp/fwd_txfm.rs` | 2 | 2 | 2 | 156 | translated C |
| `libaom/aom_dsp/grain_table.rs` | 7 | 7 | 0 | 553 | translated C |
| `libaom/aom_dsp/intrapred.rs` | 403 | 403 | 14 | 1,476 | translated C |
| `libaom/aom_dsp/loopfilter.rs` | 64 | 64 | 19 | 1,349 | translated C |
| `libaom/aom_dsp/noise_model.rs` | 55 | 55 | 21 | 2,560 | translated C |
| `libaom/aom_dsp/noise_util.rs` | 8 | 8 | 1 | 253 | translated C |
| `libaom/aom_dsp/psnr.rs` | 27 | 27 | 0 | 860 | translated C |
| `libaom/aom_dsp/pyramid.rs` | 9 | 9 | 0 | 373 | translated C |
| `libaom/aom_dsp/quantize.rs` | 16 | 16 | 7 | 775 | translated C |
| `libaom/aom_dsp/sad.rs` | 229 | 229 | 0 | 1,226 | translated C |
| `libaom/aom_dsp/sad_av1.rs` | 92 | 92 | 0 | 1,320 | translated C |
| `libaom/aom_dsp/sse.rs` | 2 | 2 | 0 | 34 | translated C |
| `libaom/aom_dsp/ssim.rs` | 7 | 7 | 0 | 167 | translated C |
| `libaom/aom_dsp/subtract.rs` | 2 | 2 | 0 | 32 | translated C |
| `libaom/aom_dsp/sum_squares.rs` | 5 | 5 | 0 | 79 | translated C |
| `libaom/aom_dsp/variance.rs` | 572 | 572 | 0 | 12,541 | translated C |
| `libaom/aom_mem/aom_mem.rs` | 9 | 9 | 0 | 99 | translated C |
| `libaom/aom_scale/aom_scale_rtcd.rs` | 7 | 6 | 0 | 128 | CPU feature dispatch |
| `libaom/aom_scale/generic/yv12config.rs` | 7 | 7 | 1 | 285 | translated C |
| `libaom/aom_scale/generic/yv12extend.rs` | 18 | 18 | 0 | 809 | translated C |
| `libaom/aom_util/aom_thread.rs` | 9 | 9 | 1 | 295 | translated C |
| `libaom/av1/av1_cx_iface.rs` | 216 | 216 | 51 | 6,242 | translated C |
| `libaom/av1/av1_dx_iface.rs` | 75 | 75 | 3 | 1,991 | translated C |
| `libaom/av1/common/alloccommon.rs` | 20 | 20 | 8 | 893 | translated C |
| `libaom/av1/common/av1_inv_txfm1d.rs` | 12 | 12 | 19 | 5,467 | translated C |
| `libaom/av1/common/av1_inv_txfm2d.rs` | 30 | 30 | 35 | 810 | translated C |
| `libaom/av1/common/av1_loopfilter.rs` | 24 | 24 | 13 | 2,960 | translated C |
| `libaom/av1/common/av1_rtcd.rs` | 7 | 6 | 0 | 851 | CPU feature dispatch |
| `libaom/av1/common/av1_txfm.rs` | 2 | 2 | 7 | 31 | translated C |
| `libaom/av1/common/blockd.rs` | 14 | 14 | 5 | 240 | translated C |
| `libaom/av1/common/cdef.rs` | 17 | 17 | 5 | 636 | translated C |
| `libaom/av1/common/cdef_block.rs` | 17 | 17 | 8 | 532 | translated C |
| `libaom/av1/common/cfl.rs` | 159 | 159 | 63 | 879 | translated C |
| `libaom/av1/common/convolve.rs` | 42 | 42 | 26 | 2,599 | translated C |
| `libaom/av1/common/debugmodes.rs` | 2 | 2 | 0 | 41 | translated C |
| `libaom/av1/common/entropy.rs` | 4 | 4 | 10 | 684 | translated C |
| `libaom/av1/common/entropymode.rs` | 9 | 9 | 0 | 544 | translated C |
| `libaom/av1/common/entropymv.rs` | 1 | 1 | 0 | 2 | translated C |
| `libaom/av1/common/frame_buffers.rs` | 5 | 5 | 0 | 108 | translated C |
| `libaom/av1/common/idct.rs` | 25 | 25 | 34 | 410 | translated C |
| `libaom/av1/common/mvref_common.rs` | 41 | 41 | 41 | 2,248 | translated C |
| `libaom/av1/common/obu_util.rs` | 4 | 4 | 0 | 129 | translated C |
| `libaom/av1/common/pred_common.rs` | 29 | 29 | 0 | 583 | translated C |
| `libaom/av1/common/quant_common.rs` | 9 | 9 | 14 | 155 | translated C |
| `libaom/av1/common/reconinter.rs` | 52 | 52 | 14 | 1,827 | translated C |
| `libaom/av1/common/reconintra.rs` | 39 | 39 | 40 | 3,814 | translated C |
| `libaom/av1/common/resize.rs` | 36 | 36 | 77 | 1,825 | translated C |
| `libaom/av1/common/restoration.rs` | 42 | 42 | 23 | 1,876 | translated C |
| `libaom/av1/common/scale.rs` | 4 | 4 | 6 | 33 | translated C |
| `libaom/av1/common/seg_common.rs` | 4 | 4 | 2 | 72 | translated C |
| `libaom/av1/common/thread_common.rs` | 47 | 47 | 10 | 2,051 | translated C |
| `libaom/av1/common/tile_common.rs` | 10 | 10 | 6 | 238 | translated C |
| `libaom/av1/common/timing.rs` | 3 | 3 | 9 | 15 | translated C |
| `libaom/av1/common/warped_motion.rs` | 14 | 14 | 52 | 980 | translated C |
| `libaom/av1/decoder/decodeframe.rs` | 217 | 217 | 109 | 9,498 | translated C |
| `libaom/av1/decoder/decodemv.rs` | 122 | 122 | 110 | 3,158 | translated C |
| `libaom/av1/decoder/decoder.rs` | 28 | 28 | 1 | 679 | translated C |
| `libaom/av1/decoder/decodetxb.rs` | 31 | 31 | 76 | 1,303 | translated C |
| `libaom/av1/decoder/detokenize.rs` | 12 | 12 | 0 | 348 | translated C |
| `libaom/av1/decoder/grain_synthesis.rs` | 17 | 17 | 7 | 1,728 | translated C |
| `libaom/av1/decoder/obu.rs` | 26 | 26 | 17 | 1,293 | translated C |
| `libaom/av1/encoder/allintra_vis.rs` | 32 | 32 | 11 | 1,764 | translated C |
| `libaom/av1/encoder/aq_complexity.rs` | 8 | 8 | 0 | 155 | translated C |
| `libaom/av1/encoder/aq_cyclicrefresh.rs` | 24 | 24 | 15 | 891 | translated C |
| `libaom/av1/encoder/aq_variance.rs` | 11 | 11 | 7 | 276 | translated C |
| `libaom/av1/encoder/av1_ext_ratectrl.rs` | 10 | 10 | 0 | 328 | translated C |
| `libaom/av1/encoder/av1_fwd_txfm1d.rs` | 12 | 12 | 6 | 3,768 | translated C |
| `libaom/av1/encoder/av1_fwd_txfm2d.rs` | 27 | 27 | 2 | 882 | translated C |
| `libaom/av1/encoder/av1_noise_estimate.rs` | 4 | 4 | 0 | 254 | translated C |
| `libaom/av1/encoder/av1_quantize.rs` | 29 | 29 | 110 | 1,457 | translated C |
| `libaom/av1/encoder/bitstream.rs` | 219 | 219 | 140 | 8,275 | translated C |
| `libaom/av1/encoder/cnn.rs` | 31 | 31 | 16 | 2,226 | translated C |
| `libaom/av1/encoder/compound_type.rs` | 60 | 60 | 32 | 3,314 | translated C |
| `libaom/av1/encoder/context_tree.rs` | 12 | 12 | 7 | 699 | translated C |
| `libaom/av1/encoder/cost.rs` | 4 | 4 | 7 | 71 | translated C |
| `libaom/av1/encoder/dwt.rs` | 7 | 7 | 0 | 205 | translated C |
| `libaom/av1/encoder/encode_strategy.rs` | 35 | 35 | 16 | 1,839 | translated C |
| `libaom/av1/encoder/encodeframe.rs` | 97 | 97 | 61 | 3,962 | translated C |
| `libaom/av1/encoder/encodeframe_utils.rs` | 63 | 63 | 30 | 3,993 | translated C |
| `libaom/av1/encoder/encodemb.rs` | 52 | 52 | 60 | 2,229 | translated C |
| `libaom/av1/encoder/encodemv.rs` | 22 | 22 | 9 | 642 | translated C |
| `libaom/av1/encoder/encoder.rs` | 646 | 646 | 58 | 14,980 | translated C |
| `libaom/av1/encoder/encoder_utils.rs` | 41 | 41 | 17 | 1,731 | translated C |
| `libaom/av1/encoder/encodetxb.rs` | 46 | 46 | 66 | 2,174 | translated C |
| `libaom/av1/encoder/ethread.rs` | 122 | 122 | 10 | 5,460 | translated C |
| `libaom/av1/encoder/extend.rs` | 4 | 4 | 0 | 280 | translated C |
| `libaom/av1/encoder/external_partition.rs` | 5 | 5 | 0 | 149 | translated C |
| `libaom/av1/encoder/firstpass.rs` | 64 | 64 | 26 | 2,122 | translated C |
| `libaom/av1/encoder/global_motion.rs` | 16 | 16 | 23 | 706 | translated C |
| `libaom/av1/encoder/global_motion_facade.rs` | 18 | 18 | 0 | 672 | translated C |
| `libaom/av1/encoder/gop_structure.rs` | 17 | 17 | 0 | 1,162 | translated C |
| `libaom/av1/encoder/hash.rs` | 2 | 2 | 0 | 88 | translated C |
| `libaom/av1/encoder/hash_motion.rs` | 15 | 15 | 23 | 505 | translated C |
| `libaom/av1/encoder/hybrid_fwd_txfm.rs` | 26 | 26 | 0 | 494 | translated C |
| `libaom/av1/encoder/interp_search.rs` | 43 | 43 | 28 | 1,804 | translated C |
| `libaom/av1/encoder/intra_mode_search.rs` | 84 | 84 | 18 | 3,886 | translated C |
| `libaom/av1/encoder/level.rs` | 28 | 28 | 21 | 1,214 | translated C |
| `libaom/av1/encoder/lookahead.rs` | 9 | 9 | 7 | 375 | translated C |
| `libaom/av1/encoder/mcomp.rs` | 104 | 104 | 36 | 5,697 | translated C |
| `libaom/av1/encoder/ml.rs` | 5 | 5 | 0 | 135 | translated C |
| `libaom/av1/encoder/motion_search_facade.rs` | 45 | 45 | 10 | 2,524 | translated C |
| `libaom/av1/encoder/mv_prec.rs` | 20 | 20 | 23 | 773 | translated C |
| `libaom/av1/encoder/nonrd_opt.rs` | 20 | 20 | 4 | 1,220 | translated C |
| `libaom/av1/encoder/nonrd_pickmode.rs` | 100 | 100 | 71 | 6,019 | translated C |
| `libaom/av1/encoder/palette.rs` | 53 | 53 | 28 | 2,640 | translated C |
| `libaom/av1/encoder/partition_search.rs` | 166 | 166 | 96 | 8,182 | translated C |
| `libaom/av1/encoder/partition_strategy.rs` | 58 | 58 | 33 | 4,716 | translated C |
| `libaom/av1/encoder/pass2_strategy.rs` | 86 | 86 | 94 | 4,873 | translated C |
| `libaom/av1/encoder/pickcdef.rs` | 25 | 25 | 7 | 1,585 | translated C |
| `libaom/av1/encoder/picklpf.rs` | 9 | 9 | 7 | 565 | translated C |
| `libaom/av1/encoder/pickrst.rs` | 52 | 52 | 20 | 2,982 | translated C |
| `libaom/av1/encoder/ratectrl.rs` | 90 | 90 | 64 | 4,741 | translated C |
| `libaom/av1/encoder/rd.rs` | 50 | 50 | 11 | 1,873 | translated C |
| `libaom/av1/encoder/rdopt.rs` | 203 | 203 | 117 | 12,393 | translated C |
| `libaom/av1/encoder/reconinter_enc.rs` | 54 | 54 | 17 | 1,908 | translated C |
| `libaom/av1/encoder/segmentation.rs` | 5 | 5 | 0 | 15 | translated C |
| `libaom/av1/encoder/speed_features.rs` | 33 | 33 | 0 | 3,022 | translated C |
| `libaom/av1/encoder/superres_scale.rs` | 19 | 19 | 1 | 781 | translated C |
| `libaom/av1/encoder/svc_layercontext.rs` | 25 | 25 | 4 | 899 | translated C |
| `libaom/av1/encoder/temporal_filter.rs` | 49 | 49 | 5 | 2,467 | translated C |
| `libaom/av1/encoder/tokenize.rs` | 17 | 17 | 6 | 848 | translated C |
| `libaom/av1/encoder/tpl_model.rs` | 84 | 84 | 51 | 4,438 | translated C |
| `libaom/av1/encoder/tx_search.rs` | 97 | 96 | 109 | 8,104 | translated C |
| `libaom/av1/encoder/txb_rdopt.rs` | 33 | 32 | 91 | 1,492 | translated C |
| `libaom/av1/encoder/var_based_part.rs` | 44 | 44 | 58 | 2,604 | translated C |
| `libaom/av1/encoder/wedge_utils.rs` | 3 | 3 | 7 | 35 | translated C |
| `libaom/common/args_helper.rs` | 7 | 7 | 13 | 331 | translated C |
| `libaom/generated/config/aom_config.rs` | 1 | 1 | 0 | 1 | translated C |
| `libaom/third_party/fastfeat/fast.rs` | 1 | 1 | 0 | 19 | translated C |
| `libaom/third_party/fastfeat/fast_9.rs` | 4 | 4 | 0 | 8,531 | translated C |
| `libaom/third_party/fastfeat/nonmax.rs` | 1 | 1 | 0 | 187 | translated C |
| `libaom/third_party/vector/vector.rs` | 14 | 14 | 0 | 189 | translated C |
| `platform.rs` | 6 | 0 | 1 | 133 | foreign call |
| `simd/aom_dsp/arm/blk_sse_sum_neon.rs` | 4 | 4 | 0 | 75 | SIMD kernel |
| `simd/aom_dsp/arm/hadamard_neon.rs` | 9 | 9 | 0 | 209 | SIMD kernel |
| `simd/aom_dsp/arm/highbd_hadamard_neon.rs` | 5 | 5 | 0 | 141 | SIMD kernel |
| `simd/aom_dsp/arm/highbd_intrapred_neon.rs` | 93 | 93 | 5 | 1,338 | SIMD kernel |
| `simd/aom_dsp/arm/highbd_loopfilter_neon.rs` | 34 | 34 | 0 | 729 | SIMD kernel |
| `simd/aom_dsp/arm/highbd_quantize_neon.rs` | 14 | 14 | 0 | 210 | SIMD kernel |
| `simd/aom_dsp/arm/highbd_sse_neon.rs` | 10 | 10 | 1 | 184 | SIMD kernel |
| `simd/aom_dsp/arm/highbd_variance_neon.rs` | 20 | 20 | 1 | 202 | SIMD kernel |
| `simd/aom_dsp/arm/intrapred_neon.rs` | 168 | 168 | 23 | 1,466 | SIMD kernel |
| `simd/aom_dsp/arm/loopfilter_neon.rs` | 39 | 39 | 0 | 615 | SIMD kernel |
| `simd/aom_dsp/arm/mem_neon.rs` | 107 | 107 | 0 | 896 | SIMD kernel |
| `simd/aom_dsp/arm/sse_neon.rs` | 11 | 11 | 0 | 140 | SIMD kernel |
| `simd/aom_dsp/arm/subtract_neon.rs` | 2 | 2 | 1 | 168 | SIMD kernel |
| `simd/aom_dsp/arm/sum_neon.rs` | 25 | 25 | 0 | 71 | SIMD kernel |
| `simd/aom_dsp/arm/sum_squares_neon.rs` | 18 | 18 | 1 | 380 | SIMD kernel |
| `simd/aom_dsp/arm/transpose_neon.rs` | 44 | 44 | 0 | 484 | SIMD kernel |
| `simd/aom_dsp/arm/variance_neon.rs` | 17 | 17 | 0 | 263 | SIMD kernel |
| `simd/aom_dsp/simd/v128_intrinsics_x86.rs` | 45 | 45 | 0 | 47 | SIMD kernel |
| `simd/aom_dsp/simd/v256_intrinsics_v128.rs` | 20 | 20 | 0 | 22 | SIMD kernel |
| `simd/aom_dsp/simd/v256_intrinsics_x86.rs` | 20 | 20 | 1 | 20 | SIMD kernel |
| `simd/aom_dsp/simd/v64_intrinsics_x86.rs` | 7 | 7 | 0 | 7 | SIMD kernel |
| `simd/aom_dsp/x86/avg_intrin_avx2.rs` | 11 | 11 | 0 | 501 | SIMD kernel |
| `simd/aom_dsp/x86/avg_intrin_sse2.rs` | 13 | 13 | 0 | 394 | SIMD kernel |
| `simd/aom_dsp/x86/bitdepth_conversion_avx2.rs` | 2 | 2 | 0 | 10 | SIMD kernel |
| `simd/aom_dsp/x86/bitdepth_conversion_sse2.rs` | 4 | 4 | 0 | 17 | SIMD kernel |
| `simd/aom_dsp/x86/blk_sse_sum_avx2.rs` | 5 | 5 | 0 | 153 | SIMD kernel |
| `simd/aom_dsp/x86/blk_sse_sum_sse2.rs` | 3 | 3 | 0 | 104 | SIMD kernel |
| `simd/aom_dsp/x86/convolve_avx2.rs` | 3 | 3 | 0 | 24 | SIMD kernel |
| `simd/aom_dsp/x86/highbd_adaptive_quantize_avx2.rs` | 10 | 10 | 0 | 374 | SIMD kernel |
| `simd/aom_dsp/x86/highbd_adaptive_quantize_sse2.rs` | 7 | 7 | 0 | 236 | SIMD kernel |
| `simd/aom_dsp/x86/highbd_intrapred_sse2.rs` | 69 | 69 | 0 | 619 | SIMD kernel |
| `simd/aom_dsp/x86/highbd_loopfilter_avx2.rs` | 6 | 6 | 0 | 18 | SIMD kernel |
| `simd/aom_dsp/x86/highbd_loopfilter_sse2.rs` | 37 | 37 | 0 | 2,230 | SIMD kernel |
| `simd/aom_dsp/x86/highbd_quantize_intrin_avx2.rs` | 12 | 12 | 0 | 164 | SIMD kernel |
| `simd/aom_dsp/x86/highbd_subtract_sse2.rs` | 8 | 8 | 1 | 226 | SIMD kernel |
| `simd/aom_dsp/x86/highbd_variance_avx2.rs` | 24 | 24 | 0 | 533 | SIMD kernel |
| `simd/aom_dsp/x86/highbd_variance_sse2.rs` | 3 | 3 | 0 | 94 | SIMD kernel |
| `simd/aom_dsp/x86/highbd_variance_sse4.rs` | 4 | 4 | 0 | 72 | SIMD kernel |
| `simd/aom_dsp/x86/intrapred_avx2.rs` | 136 | 136 | 0 | 4,858 | SIMD kernel |
| `simd/aom_dsp/x86/intrapred_sse2.rs` | 113 | 113 | 0 | 885 | SIMD kernel |
| `simd/aom_dsp/x86/intrapred_sse4.rs` | 32 | 32 | 0 | 1,388 | SIMD kernel |
| `simd/aom_dsp/x86/intrapred_ssse3.rs` | 101 | 101 | 0 | 3,747 | SIMD kernel |
| `simd/aom_dsp/x86/intrapred_utils.rs` | 4 | 4 | 0 | 139 | SIMD kernel |
| `simd/aom_dsp/x86/intrapred_x86.rs` | 2 | 2 | 0 | 13 | SIMD kernel |
| `simd/aom_dsp/x86/loopfilter_avx2.rs` | 5 | 5 | 0 | 1,006 | SIMD kernel |
| `simd/aom_dsp/x86/loopfilter_sse2.rs` | 41 | 41 | 0 | 3,540 | SIMD kernel |
| `simd/aom_dsp/x86/lpf_common_sse2.rs` | 17 | 17 | 0 | 450 | SIMD kernel |
| `simd/aom_dsp/x86/mem_sse2.rs` | 5 | 5 | 0 | 33 | SIMD kernel |
| `simd/aom_dsp/x86/quantize_avx2.rs` | 11 | 11 | 0 | 256 | SIMD kernel |
| `simd/aom_dsp/x86/quantize_sse2.rs` | 1 | 1 | 0 | 98 | SIMD kernel |
| `simd/aom_dsp/x86/quantize_ssse3.rs` | 3 | 3 | 0 | 194 | SIMD kernel |
| `simd/aom_dsp/x86/quantize_x86.rs` | 14 | 14 | 0 | 122 | SIMD kernel |
| `simd/aom_dsp/x86/sse_avx2.rs` | 11 | 11 | 0 | 507 | SIMD kernel |
| `simd/aom_dsp/x86/sse_sse4.rs` | 9 | 9 | 0 | 562 | SIMD kernel |
| `simd/aom_dsp/x86/subtract_avx2.rs` | 6 | 6 | 0 | 56 | SIMD kernel |
| `simd/aom_dsp/x86/sum_squares_avx2.rs` | 8 | 8 | 0 | 266 | SIMD kernel |
| `simd/aom_dsp/x86/sum_squares_sse2.rs` | 17 | 17 | 0 | 379 | SIMD kernel |
| `simd/aom_dsp/x86/synonyms.rs` | 17 | 17 | 0 | 31 | SIMD kernel |
| `simd/aom_dsp/x86/synonyms_avx2.rs` | 10 | 10 | 0 | 20 | SIMD kernel |
| `simd/aom_dsp/x86/transpose_sse2.rs` | 10 | 10 | 0 | 135 | SIMD kernel |
| `simd/aom_dsp/x86/txfm_common_avx2.rs` | 24 | 24 | 0 | 220 | SIMD kernel |
| `simd/aom_dsp/x86/txfm_common_sse2.rs` | 3 | 3 | 0 | 6 | SIMD kernel |
| `simd/aom_dsp/x86/variance_avx2.rs` | 42 | 42 | 0 | 678 | SIMD kernel |
| `simd/aom_dsp/x86/variance_sse2.rs` | 49 | 49 | 0 | 654 | SIMD kernel |
| `simd/aom_ports/aarch64_cpudetect.rs` | 5 | 5 | 11 | 44 | CPU feature dispatch |
| `simd/av1/common/arm/av1_inv_txfm_neon.rs` | 50 | 49 | 66 | 3,337 | SIMD kernel |
| `simd/av1/common/arm/av1_txfm_neon.rs` | 1 | 1 | 0 | 13 | SIMD kernel |
| `simd/av1/common/arm/cdef_block_neon.rs` | 22 | 22 | 5 | 857 | SIMD kernel |
| `simd/av1/common/arm/cfl_neon.rs` | 32 | 32 | 0 | 442 | SIMD kernel |
| `simd/av1/common/arm/highbd_inv_txfm_neon.rs` | 100 | 99 | 52 | 9,595 | SIMD kernel |
| `simd/av1/common/arm/highbd_reconintra_neon.rs` | 2 | 2 | 0 | 166 | SIMD kernel |
| `simd/av1/common/arm/highbd_wiener_convolve_neon.rs` | 10 | 10 | 2 | 310 | SIMD kernel |
| `simd/av1/common/arm/reconintra_neon.rs` | 4 | 4 | 0 | 273 | SIMD kernel |
| `simd/av1/common/arm/selfguided_neon.rs` | 23 | 23 | 1 | 1,736 | SIMD kernel |
| `simd/av1/common/arm/wiener_convolve_neon.rs` | 10 | 10 | 0 | 296 | SIMD kernel |
| `simd/av1/common/av1_txfm.rs` | 3 | 3 | 0 | 3 | SIMD kernel |
| `simd/av1/common/x86/av1_inv_txfm_avx2.rs` | 57 | 57 | 0 | 3,153 | SIMD kernel |
| `simd/av1/common/x86/av1_inv_txfm_ssse3.rs` | 82 | 82 | 28 | 4,472 | SIMD kernel |
| `simd/av1/common/x86/av1_txfm_sse2.rs` | 23 | 23 | 0 | 97 | SIMD kernel |
| `simd/av1/common/x86/av1_txfm_sse4.rs` | 4 | 4 | 0 | 44 | SIMD kernel |
| `simd/av1/common/x86/cdef_block_avx2.rs` | 30 | 30 | 3 | 870 | SIMD kernel |
| `simd/av1/common/x86/cdef_block_sse4.rs` | 26 | 26 | 3 | 638 | SIMD kernel |
| `simd/av1/common/x86/cfl_avx2.rs` | 58 | 58 | 0 | 475 | SIMD kernel |
| `simd/av1/common/x86/cfl_sse2.rs` | 17 | 17 | 0 | 130 | SIMD kernel |
| `simd/av1/common/x86/cfl_ssse3.rs` | 133 | 133 | 0 | 649 | SIMD kernel |
| `simd/av1/common/x86/filterintra_sse4.rs` | 5 | 5 | 0 | 176 | SIMD kernel |
| `simd/av1/common/x86/highbd_inv_txfm_avx2.rs` | 48 | 48 | 40 | 6,766 | SIMD kernel |
| `simd/av1/common/x86/highbd_inv_txfm_sse4.rs` | 75 | 75 | 41 | 8,490 | SIMD kernel |
| `simd/av1/common/x86/highbd_txfm_utility_sse4.rs` | 5 | 5 | 0 | 71 | SIMD kernel |
| `simd/av1/common/x86/highbd_wiener_convolve_avx2.rs` | 1 | 1 | 0 | 176 | SIMD kernel |
| `simd/av1/common/x86/highbd_wiener_convolve_ssse3.rs` | 1 | 1 | 0 | 176 | SIMD kernel |
| `simd/av1/common/x86/intra_edge_sse4.rs` | 4 | 4 | 0 | 228 | SIMD kernel |
| `simd/av1/common/x86/selfguided_avx2.rs` | 18 | 18 | 0 | 583 | SIMD kernel |
| `simd/av1/common/x86/selfguided_sse4.rs` | 17 | 17 | 0 | 568 | SIMD kernel |
| `simd/av1/common/x86/wiener_convolve_avx2.rs` | 1 | 1 | 0 | 201 | SIMD kernel |
| `simd/av1/common/x86/wiener_convolve_sse2.rs` | 1 | 1 | 0 | 179 | SIMD kernel |
| `simd/av1/encoder/arm/av1_error_neon.rs` | 2 | 2 | 0 | 54 | SIMD kernel |
| `simd/av1/encoder/arm/av1_fwd_txfm2d_neon.rs` | 80 | 80 | 0 | 1,894 | SIMD kernel |
| `simd/av1/encoder/arm/av1_highbd_quantize_neon.rs` | 4 | 4 | 0 | 58 | SIMD kernel |
| `simd/av1/encoder/arm/cnn_neon.rs` | 5 | 5 | 0 | 308 | SIMD kernel |
| `simd/av1/encoder/arm/encodetxb_neon.rs` | 18 | 18 | 9 | 393 | SIMD kernel |
| `simd/av1/encoder/arm/highbd_fwd_txfm_neon.rs` | 59 | 59 | 0 | 1,785 | SIMD kernel |
| `simd/av1/encoder/arm/highbd_rdopt_neon.rs` | 1 | 1 | 0 | 23 | SIMD kernel |
| `simd/av1/encoder/arm/hybrid_fwd_txfm_neon.rs` | 2 | 2 | 0 | 45 | SIMD kernel |
| `simd/av1/encoder/arm/ml_neon.rs` | 10 | 10 | 0 | 233 | SIMD kernel |
| `simd/av1/encoder/arm/quantize_neon.rs` | 21 | 21 | 0 | 806 | SIMD kernel |
| `simd/av1/encoder/arm/rdopt_neon.rs` | 2 | 2 | 0 | 333 | SIMD kernel |
| `simd/av1/encoder/arm/shift_neon.rs` | 1 | 1 | 0 | 9 | SIMD kernel |
| `simd/av1/encoder/arm/txfm_neon.rs` | 1 | 1 | 0 | 4 | SIMD kernel |
| `simd/av1/encoder/x86/av1_fwd_txfm1d_sse4.rs` | 4 | 4 | 0 | 1,304 | SIMD kernel |
| `simd/av1/encoder/x86/av1_fwd_txfm2d_avx2.rs` | 41 | 41 | 0 | 5,539 | SIMD kernel |
| `simd/av1/encoder/x86/av1_fwd_txfm2d_sse4.rs` | 13 | 13 | 7 | 413 | SIMD kernel |
| `simd/av1/encoder/x86/av1_fwd_txfm_sse2.rs` | 33 | 33 | 0 | 4,187 | SIMD kernel |
| `simd/av1/encoder/x86/av1_highbd_quantize_avx2.rs` | 5 | 5 | 0 | 81 | SIMD kernel |
| `simd/av1/encoder/x86/av1_highbd_quantize_sse4.rs` | 5 | 5 | 0 | 194 | SIMD kernel |
| `simd/av1/encoder/x86/av1_quantize_avx2.rs` | 18 | 18 | 0 | 320 | SIMD kernel |
| `simd/av1/encoder/x86/av1_quantize_sse2.rs` | 7 | 7 | 0 | 246 | SIMD kernel |
| `simd/av1/encoder/x86/av1_txfm1d_sse4.rs` | 2 | 2 | 0 | 27 | SIMD kernel |
| `simd/av1/encoder/x86/cnn_avx2.rs` | 10 | 10 | 0 | 421 | SIMD kernel |
| `simd/av1/encoder/x86/encodetxb_avx2.rs` | 1 | 1 | 0 | 132 | SIMD kernel |
| `simd/av1/encoder/x86/encodetxb_sse2.rs` | 14 | 14 | 9 | 548 | SIMD kernel |
| `simd/av1/encoder/x86/encodetxb_sse4.rs` | 1 | 1 | 0 | 74 | SIMD kernel |
| `simd/av1/encoder/x86/error_intrin_avx2.rs` | 6 | 6 | 0 | 124 | SIMD kernel |
| `simd/av1/encoder/x86/highbd_block_error_intrin_avx2.rs` | 1 | 1 | 0 | 42 | SIMD kernel |
| `simd/av1/encoder/x86/highbd_fwd_txfm_avx2.rs` | 35 | 35 | 2 | 2,946 | SIMD kernel |
| `simd/av1/encoder/x86/highbd_fwd_txfm_sse4.rs` | 52 | 52 | 2 | 2,841 | SIMD kernel |
| `simd/av1/encoder/x86/ml_avx2.rs` | 5 | 5 | 0 | 247 | SIMD kernel |
| `simd/av1/encoder/x86/ml_sse3.rs` | 12 | 12 | 0 | 229 | SIMD kernel |
| `simd/av1/encoder/x86/model_rd_sse2.rs` | 1 | 1 | 0 | 28 | SIMD kernel |
| `simd/av1/encoder/x86/rdopt_avx2.rs` | 2 | 2 | 0 | 173 | SIMD kernel |
| `simd/av1/encoder/x86/rdopt_sse4.rs` | 2 | 2 | 0 | 187 | SIMD kernel |

## Modules without an `unsafe` region

| Module | Safe lines | `#![forbid(unsafe_code)]` |
| --- | ---: | --- |
| `api.rs` | 0 | no |
| `fast_paths.rs` | 2,112 | yes |
| `jump.rs` | 14 | yes |
| `lib.rs` | 0 | no |
| `libaom/aom_dsp/entcode.rs` | 19 | no |
| `libaom/aom_dsp/mathutils.rs` | 0 | no |
| `libaom/aom_dsp/odintrin.rs` | 0 | no |
| `libaom/av1/arg_defs.rs` | 0 | no |
| `libaom/av1/common/common_data.rs` | 0 | no |
| `libaom/av1/common/filter.rs` | 0 | no |
| `libaom/av1/common/mv.rs` | 0 | no |
| `libaom/av1/common/scan.rs` | 0 | no |
| `libaom/av1/common/txb_common.rs` | 0 | no |
| `libaom/av1/decoder/types.rs` | 0 | no |
| `libaom/av1/encoder/rdopt_utils.rs` | 0 | no |
| `libaom/av1/encoder/types.rs` | 9 | no |
| `libaom/generated/gen_src/aom_av1_no_op.rs` | 0 | no |
| `libaom/generated/gen_src/aom_dsp_no_op.rs` | 0 | no |
| `libaom/types.rs` | 18 | no |
| `simd/mod.rs` | 0 | no |
