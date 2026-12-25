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
| Safe share of function-body lines | 1.06 % |
| Function-body lines | 360,313 |
| Safe function-body lines | 3,839 |
| `unsafe` function-body lines | 356,474 |
| `unsafe` regions | 8,741 |
| Regions without a `SAFETY:` comment | 8,731 |
| Modules | 327 |
| Modules without an `unsafe` region | 16 |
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
| CPU feature dispatch | 17 | 17 | A region in a translated RTCD unit (`libaom/**/*_rtcd.rs`) or in the CPU detection (`simd/aom_ports/`). |
| SIMD kernel | 2,963 | 2,961 | Any other region below `simd/`: the intrinsics kernels, which keep the raw-pointer signatures of the original. Not reviewed. |
| translated C | 5,755 | 5,753 | Any other region below `libaom/`: the owned translation of the C sources, raw pointers and C calling conventions throughout. Not reviewed. |
| unclassified | 0 | 0 | A region in a handwritten module that names nothing foreign. It needs a reviewed reason. |

## Regions with a `SAFETY:` comment

These regions state their invariant in the source. The others are counted per
module below and have no reason listed: nobody has reviewed them yet.

| Module | Region | Category | `SAFETY:` |
| --- | --- | --- | --- |
| `libaom/aom_ports/x86.rs` | `fn xgetbv` | translated C | XGETBV needs CR4.OSXSAVE, which CPUID.1:ECX bit 27 (OSXSAVE) reports and the OS can set only on a CPU with XSAVE, the feature `read_xcr` enables. The original calls xgetbv() only inside its branch that requires CPUID.1:ECX bits 27 and 28; the callers keep that branch. |
| `libaom/av1/encoder/tx_search.rs` | `fn dist_block_tx_domain` | translated C | the transform and the quantizer have written the `n` coefficients of this block to the plane's buffers, `qmatrix` and `scan` are the static tables of a transform with `n` coefficients, and nothing writes to any of them before the call returns. |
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
| `libaom/aom/src/aom_codec.rs` | 16 | 16 | 43 | 150 | translated C |
| `libaom/aom/src/aom_decoder.rs` | 6 | 6 | 0 | 112 | translated C |
| `libaom/aom/src/aom_encoder.rs` | 10 | 10 | 0 | 240 | translated C |
| `libaom/aom/src/aom_image.rs` | 18 | 18 | 12 | 526 | translated C |
| `libaom/aom/src/aom_integer.rs` | 3 | 3 | 9 | 77 | translated C |
| `libaom/aom_dsp/aom_convolve.rs` | 16 | 16 | 1 | 214 | translated C |
| `libaom/aom_dsp/aom_dsp_rtcd.rs` | 4 | 4 | 0 | 3,857 | CPU feature dispatch |
| `libaom/aom_dsp/avg.rs` | 26 | 26 | 0 | 554 | translated C |
| `libaom/aom_dsp/binary_codes_reader.rs` | 3 | 3 | 0 | 26 | translated C |
| `libaom/aom_dsp/binary_codes_writer.rs` | 7 | 7 | 0 | 65 | translated C |
| `libaom/aom_dsp/bitreader.rs` | 11 | 11 | 0 | 47 | translated C |
| `libaom/aom_dsp/bitreader_buffer.rs` | 10 | 10 | 0 | 100 | translated C |
| `libaom/aom_dsp/bitwriter.rs` | 8 | 8 | 0 | 37 | translated C |
| `libaom/aom_dsp/bitwriter_buffer.rs` | 13 | 13 | 0 | 117 | translated C |
| `libaom/aom_dsp/blend_a64_hmask.rs` | 2 | 2 | 0 | 233 | translated C |
| `libaom/aom_dsp/blend_a64_mask.rs` | 4 | 4 | 0 | 878 | translated C |
| `libaom/aom_dsp/blend_a64_vmask.rs` | 2 | 2 | 0 | 213 | translated C |
| `libaom/aom_dsp/blk_sse_sum.rs` | 1 | 1 | 0 | 14 | translated C |
| `libaom/aom_dsp/entdec.rs` | 7 | 7 | 0 | 242 | translated C |
| `libaom/aom_dsp/entenc.rs` | 12 | 12 | 1 | 349 | translated C |
| `libaom/aom_dsp/fft.rs` | 25 | 25 | 3 | 1,941 | translated C |
| `libaom/aom_dsp/flow_estimation/corner_detect.rs` | 6 | 6 | 1 | 202 | translated C |
| `libaom/aom_dsp/flow_estimation/corner_match.rs` | 4 | 4 | 7 | 294 | translated C |
| `libaom/aom_dsp/flow_estimation/disflow.rs` | 17 | 17 | 0 | 721 | translated C |
| `libaom/aom_dsp/flow_estimation/flow_estimation.rs` | 1 | 1 | 0 | 43 | translated C |
| `libaom/aom_dsp/flow_estimation/ransac.rs` | 12 | 12 | 0 | 406 | translated C |
| `libaom/aom_dsp/fwd_txfm.rs` | 2 | 2 | 2 | 156 | translated C |
| `libaom/aom_dsp/grain_table.rs` | 7 | 7 | 0 | 553 | translated C |
| `libaom/aom_dsp/intrapred.rs` | 402 | 402 | 14 | 1,466 | translated C |
| `libaom/aom_dsp/loopfilter.rs` | 64 | 64 | 12 | 1,349 | translated C |
| `libaom/aom_dsp/mathutils.rs` | 1 | 1 | 1 | 57 | translated C |
| `libaom/aom_dsp/noise_model.rs` | 54 | 54 | 7 | 2,503 | translated C |
| `libaom/aom_dsp/noise_util.rs` | 8 | 8 | 1 | 253 | translated C |
| `libaom/aom_dsp/prob.rs` | 1 | 1 | 0 | 29 | translated C |
| `libaom/aom_dsp/psnr.rs` | 27 | 27 | 0 | 860 | translated C |
| `libaom/aom_dsp/pyramid.rs` | 8 | 8 | 0 | 363 | translated C |
| `libaom/aom_dsp/quantize.rs` | 16 | 16 | 0 | 775 | translated C |
| `libaom/aom_dsp/sad.rs` | 229 | 229 | 0 | 1,226 | translated C |
| `libaom/aom_dsp/sad_av1.rs` | 92 | 92 | 0 | 1,320 | translated C |
| `libaom/aom_dsp/sse.rs` | 2 | 2 | 0 | 34 | translated C |
| `libaom/aom_dsp/ssim.rs` | 7 | 7 | 0 | 167 | translated C |
| `libaom/aom_dsp/subtract.rs` | 2 | 2 | 0 | 32 | translated C |
| `libaom/aom_dsp/sum_squares.rs` | 5 | 5 | 0 | 79 | translated C |
| `libaom/aom_dsp/variance.rs` | 572 | 572 | 0 | 12,541 | translated C |
| `libaom/aom_mem/aom_mem.rs` | 10 | 10 | 0 | 109 | translated C |
| `libaom/aom_ports/bitops.rs` | 2 | 2 | 0 | 14 | translated C |
| `libaom/aom_ports/mem_ops.rs` | 1 | 1 | 0 | 7 | translated C |
| `libaom/aom_ports/x86.rs` | 3 | 2 | 0 | 120 | translated C |
| `libaom/aom_scale/aom_scale_rtcd.rs` | 4 | 4 | 0 | 8 | CPU feature dispatch |
| `libaom/aom_scale/generic/yv12config.rs` | 7 | 7 | 1 | 285 | translated C |
| `libaom/aom_scale/generic/yv12extend.rs` | 17 | 17 | 0 | 799 | translated C |
| `libaom/aom_util/aom_thread.rs` | 9 | 9 | 1 | 295 | translated C |
| `libaom/av1/av1_cx_iface.rs` | 200 | 200 | 17 | 5,918 | translated C |
| `libaom/av1/av1_dx_iface.rs` | 68 | 68 | 3 | 1,844 | translated C |
| `libaom/av1/av1_iface_common.rs` | 2 | 2 | 0 | 127 | translated C |
| `libaom/av1/common/alloccommon.rs` | 19 | 19 | 7 | 888 | translated C |
| `libaom/av1/common/av1_common_int.rs` | 42 | 42 | 31 | 860 | translated C |
| `libaom/av1/common/av1_inv_txfm1d.rs` | 12 | 12 | 7 | 5,467 | translated C |
| `libaom/av1/common/av1_inv_txfm2d.rs` | 27 | 27 | 1 | 727 | translated C |
| `libaom/av1/common/av1_loopfilter.rs` | 20 | 20 | 0 | 2,924 | translated C |
| `libaom/av1/common/av1_rtcd.rs` | 4 | 4 | 0 | 731 | CPU feature dispatch |
| `libaom/av1/common/av1_txfm.rs` | 5 | 5 | 8 | 114 | translated C |
| `libaom/av1/common/blockd.rs` | 41 | 41 | 109 | 755 | translated C |
| `libaom/av1/common/cdef.rs` | 15 | 15 | 0 | 622 | translated C |
| `libaom/av1/common/cdef_block.rs` | 17 | 17 | 1 | 531 | translated C |
| `libaom/av1/common/cfl.rs` | 158 | 158 | 31 | 870 | translated C |
| `libaom/av1/common/common.rs` | 1 | 1 | 0 | 5 | translated C |
| `libaom/av1/common/convolve.rs` | 39 | 39 | 0 | 2,633 | translated C |
| `libaom/av1/common/debugmodes.rs` | 2 | 2 | 0 | 41 | translated C |
| `libaom/av1/common/entropy.rs` | 5 | 5 | 13 | 785 | translated C |
| `libaom/av1/common/entropymode.rs` | 7 | 7 | 0 | 533 | translated C |
| `libaom/av1/common/entropymv.rs` | 1 | 1 | 4 | 2 | translated C |
| `libaom/av1/common/filter.rs` | 4 | 4 | 9 | 17 | translated C |
| `libaom/av1/common/frame_buffers.rs` | 5 | 5 | 0 | 108 | translated C |
| `libaom/av1/common/idct.rs` | 24 | 24 | 3 | 405 | translated C |
| `libaom/av1/common/mv.rs` | 7 | 7 | 17 | 116 | translated C |
| `libaom/av1/common/mvref_common.rs` | 41 | 41 | 11 | 2,301 | translated C |
| `libaom/av1/common/obmc.rs` | 2 | 2 | 0 | 99 | translated C |
| `libaom/av1/common/obu_util.rs` | 4 | 4 | 0 | 129 | translated C |
| `libaom/av1/common/pred_common.rs` | 52 | 52 | 0 | 880 | translated C |
| `libaom/av1/common/quant_common.rs` | 7 | 7 | 1 | 151 | translated C |
| `libaom/av1/common/reconinter.rs` | 51 | 51 | 1 | 1,871 | translated C |
| `libaom/av1/common/reconintra.rs` | 38 | 38 | 16 | 3,788 | translated C |
| `libaom/av1/common/resize.rs` | 32 | 32 | 52 | 1,804 | translated C |
| `libaom/av1/common/restoration.rs` | 42 | 42 | 5 | 1,879 | translated C |
| `libaom/av1/common/scale.rs` | 6 | 6 | 7 | 57 | translated C |
| `libaom/av1/common/scan.rs` | 2 | 2 | 0 | 6 | translated C |
| `libaom/av1/common/seg_common.rs` | 8 | 8 | 2 | 102 | translated C |
| `libaom/av1/common/thread_common.rs` | 44 | 44 | 10 | 2,041 | translated C |
| `libaom/av1/common/tile_common.rs` | 10 | 10 | 6 | 238 | translated C |
| `libaom/av1/common/timing.rs` | 3 | 3 | 9 | 15 | translated C |
| `libaom/av1/common/txb_common.rs` | 12 | 12 | 29 | 546 | translated C |
| `libaom/av1/common/warped_motion.rs` | 13 | 13 | 20 | 970 | translated C |
| `libaom/av1/decoder/decodeframe.rs` | 135 | 135 | 12 | 7,876 | translated C |
| `libaom/av1/decoder/decodemv.rs` | 45 | 45 | 25 | 2,184 | translated C |
| `libaom/av1/decoder/decoder.rs` | 19 | 19 | 0 | 576 | translated C |
| `libaom/av1/decoder/decodetxb.rs` | 7 | 7 | 5 | 501 | translated C |
| `libaom/av1/decoder/detokenize.rs` | 3 | 3 | 0 | 139 | translated C |
| `libaom/av1/decoder/grain_synthesis.rs` | 17 | 17 | 0 | 1,728 | translated C |
| `libaom/av1/decoder/obu.rs` | 25 | 25 | 1 | 1,288 | translated C |
| `libaom/av1/encoder/allintra_vis.rs` | 21 | 21 | 0 | 1,536 | translated C |
| `libaom/av1/encoder/aq_complexity.rs` | 5 | 5 | 0 | 137 | translated C |
| `libaom/av1/encoder/aq_cyclicrefresh.rs` | 18 | 18 | 8 | 756 | translated C |
| `libaom/av1/encoder/aq_variance.rs` | 9 | 9 | 0 | 269 | translated C |
| `libaom/av1/encoder/av1_ext_ratectrl.rs` | 10 | 10 | 0 | 328 | translated C |
| `libaom/av1/encoder/av1_fwd_txfm1d.rs` | 12 | 12 | 0 | 3,768 | translated C |
| `libaom/av1/encoder/av1_fwd_txfm2d.rs` | 24 | 24 | 0 | 799 | translated C |
| `libaom/av1/encoder/av1_noise_estimate.rs` | 4 | 4 | 0 | 254 | translated C |
| `libaom/av1/encoder/av1_quantize.rs` | 27 | 27 | 96 | 1,444 | translated C |
| `libaom/av1/encoder/bitstream.rs` | 117 | 117 | 13 | 6,774 | translated C |
| `libaom/av1/encoder/block.rs` | 3 | 3 | 1 | 67 | translated C |
| `libaom/av1/encoder/cnn.rs` | 31 | 31 | 16 | 2,226 | translated C |
| `libaom/av1/encoder/compound_type.rs` | 35 | 35 | 5 | 2,614 | translated C |
| `libaom/av1/encoder/context_tree.rs` | 10 | 10 | 7 | 688 | translated C |
| `libaom/av1/encoder/cost.rs` | 3 | 3 | 0 | 61 | translated C |
| `libaom/av1/encoder/dwt.rs` | 7 | 7 | 0 | 205 | translated C |
| `libaom/av1/encoder/encode_strategy.rs` | 23 | 23 | 16 | 1,719 | translated C |
| `libaom/av1/encoder/encodeframe.rs` | 63 | 63 | 34 | 3,254 | translated C |
| `libaom/av1/encoder/encodeframe_utils.rs` | 47 | 47 | 0 | 3,889 | translated C |
| `libaom/av1/encoder/encodemb.rs` | 28 | 28 | 8 | 1,414 | translated C |
| `libaom/av1/encoder/encodemv.rs` | 13 | 13 | 5 | 518 | translated C |
| `libaom/av1/encoder/encoder.rs` | 616 | 616 | 25 | 14,043 | translated C |
| `libaom/av1/encoder/encoder_alloc.rs` | 9 | 9 | 0 | 567 | translated C |
| `libaom/av1/encoder/encoder_utils.rs` | 30 | 30 | 9 | 1,634 | translated C |
| `libaom/av1/encoder/encodetxb.rs` | 17 | 17 | 11 | 1,323 | translated C |
| `libaom/av1/encoder/ethread.rs` | 108 | 108 | 2 | 4,840 | translated C |
| `libaom/av1/encoder/extend.rs` | 3 | 3 | 0 | 270 | translated C |
| `libaom/av1/encoder/external_partition.rs` | 5 | 5 | 0 | 149 | translated C |
| `libaom/av1/encoder/firstpass.rs` | 46 | 46 | 24 | 1,926 | translated C |
| `libaom/av1/encoder/global_motion.rs` | 14 | 14 | 16 | 649 | translated C |
| `libaom/av1/encoder/global_motion_facade.rs` | 13 | 13 | 0 | 649 | translated C |
| `libaom/av1/encoder/gop_structure.rs` | 17 | 17 | 0 | 1,162 | translated C |
| `libaom/av1/encoder/hash.rs` | 2 | 2 | 0 | 88 | translated C |
| `libaom/av1/encoder/hash_motion.rs` | 15 | 15 | 23 | 505 | translated C |
| `libaom/av1/encoder/hybrid_fwd_txfm.rs` | 26 | 26 | 0 | 494 | translated C |
| `libaom/av1/encoder/interp_search.rs` | 15 | 15 | 1 | 1,168 | translated C |
| `libaom/av1/encoder/intra_mode_search.rs` | 39 | 39 | 1 | 2,816 | translated C |
| `libaom/av1/encoder/intra_mode_search_utils.rs` | 6 | 6 | 0 | 225 | translated C |
| `libaom/av1/encoder/level.rs` | 28 | 28 | 5 | 1,214 | translated C |
| `libaom/av1/encoder/lookahead.rs` | 9 | 9 | 0 | 375 | translated C |
| `libaom/av1/encoder/mcomp.rs` | 97 | 97 | 29 | 5,602 | translated C |
| `libaom/av1/encoder/ml.rs` | 4 | 4 | 0 | 132 | translated C |
| `libaom/av1/encoder/model_rd.rs` | 6 | 6 | 0 | 370 | translated C |
| `libaom/av1/encoder/motion_search_facade.rs` | 16 | 16 | 0 | 2,194 | translated C |
| `libaom/av1/encoder/mv_prec.rs` | 12 | 12 | 0 | 560 | translated C |
| `libaom/av1/encoder/nonrd_opt.rs` | 16 | 16 | 0 | 1,268 | translated C |
| `libaom/av1/encoder/nonrd_pickmode.rs` | 54 | 54 | 35 | 5,322 | translated C |
| `libaom/av1/encoder/palette.rs` | 30 | 30 | 0 | 2,073 | translated C |
| `libaom/av1/encoder/partition_search.rs` | 62 | 62 | 10 | 6,603 | translated C |
| `libaom/av1/encoder/partition_strategy.rs` | 43 | 43 | 3 | 4,625 | translated C |
| `libaom/av1/encoder/pass2_strategy.rs` | 82 | 82 | 58 | 4,843 | translated C |
| `libaom/av1/encoder/pickcdef.rs` | 21 | 21 | 0 | 1,559 | translated C |
| `libaom/av1/encoder/picklpf.rs` | 5 | 5 | 0 | 547 | translated C |
| `libaom/av1/encoder/pickrst.rs` | 49 | 49 | 13 | 2,959 | translated C |
| `libaom/av1/encoder/random.rs` | 2 | 2 | 0 | 7 | translated C |
| `libaom/av1/encoder/ratectrl.rs` | 83 | 83 | 43 | 4,708 | translated C |
| `libaom/av1/encoder/rc_utils.rs` | 3 | 3 | 0 | 54 | translated C |
| `libaom/av1/encoder/rd.rs` | 47 | 47 | 5 | 1,907 | translated C |
| `libaom/av1/encoder/rdopt.rs` | 112 | 112 | 36 | 10,338 | translated C |
| `libaom/av1/encoder/rdopt_utils.rs` | 17 | 17 | 12 | 541 | translated C |
| `libaom/av1/encoder/reconinter_enc.rs` | 28 | 28 | 0 | 1,552 | translated C |
| `libaom/av1/encoder/segmentation.rs` | 5 | 5 | 0 | 15 | translated C |
| `libaom/av1/encoder/speed_features.rs` | 30 | 30 | 0 | 3,016 | translated C |
| `libaom/av1/encoder/superres_scale.rs` | 13 | 13 | 1 | 674 | translated C |
| `libaom/av1/encoder/svc_layercontext.rs` | 20 | 20 | 0 | 825 | translated C |
| `libaom/av1/encoder/temporal_filter.rs` | 34 | 34 | 0 | 2,289 | translated C |
| `libaom/av1/encoder/tokenize.rs` | 11 | 11 | 0 | 624 | translated C |
| `libaom/av1/encoder/tpl_model.rs` | 51 | 51 | 24 | 3,919 | translated C |
| `libaom/av1/encoder/tx_search.rs` | 58 | 57 | 23 | 6,769 | translated C |
| `libaom/av1/encoder/txb_rdopt.rs` | 24 | 24 | 28 | 1,389 | translated C |
| `libaom/av1/encoder/txb_rdopt_utils.rs` | 1 | 1 | 0 | 6 | translated C |
| `libaom/av1/encoder/var_based_part.rs` | 33 | 33 | 27 | 2,550 | translated C |
| `libaom/av1/encoder/wedge_utils.rs` | 3 | 3 | 0 | 35 | translated C |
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
| `libaom/aom_dsp/aom_dsp_common.rs` | 48 | no |
| `libaom/aom_dsp/entcode.rs` | 19 | no |
| `libaom/aom_dsp/odintrin.rs` | 0 | no |
| `libaom/aom_dsp/recenter.rs` | 28 | no |
| `libaom/av1/arg_defs.rs` | 0 | no |
| `libaom/av1/common/common_data.rs` | 0 | no |
| `libaom/av1/decoder/types.rs` | 0 | no |
| `libaom/av1/encoder/types.rs` | 9 | no |
| `libaom/generated/gen_src/aom_av1_no_op.rs` | 0 | no |
| `libaom/generated/gen_src/aom_dsp_no_op.rs` | 0 | no |
| `libaom/types.rs` | 18 | no |
| `simd/mod.rs` | 0 | no |
