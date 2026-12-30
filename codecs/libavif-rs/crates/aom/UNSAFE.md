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
| Safe share of function-body lines | 1.84 % |
| Function-body lines | 346,701 |
| Safe function-body lines | 6,408 |
| `unsafe` function-body lines | 340,293 |
| `unsafe` regions | 8,473 |
| Regions without a `SAFETY:` comment | 8,411 |
| Modules | 329 |
| Modules without an `unsafe` region | 30 |
| Modules under `#![forbid(unsafe_code)]` | 28 |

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
| SIMD kernel | 2,796 | 2,794 | Any other region below `simd/`: the intrinsics kernels, which keep the raw-pointer signatures of the original. Not reviewed. |
| translated C | 5,654 | 5,600 | Any other region below `libaom/`: the owned translation of the C sources, raw pointers and C calling conventions throughout. Not reviewed. |
| unclassified | 0 | 0 | A region in a handwritten module that names nothing foreign. It needs a reviewed reason. |

## Regions with a `SAFETY:` comment

These regions state their invariant in the source. The others are counted per
module below and have no reason listed: nobody has reviewed them yet.

| Module | Region | Category | `SAFETY:` |
| --- | --- | --- | --- |
| `libaom/aom/src/aom_codec.rs` | `unsafe impl Send for CodecContext` | translated C | an initialized libaom context has no thread-local affinity; between calls its worker threads are idle waiting on work. |
| `libaom/aom/src/aom_codec.rs` | `unsafe` block in `control_int` | translated C | `self.ctx` is initialized and the caller selected a control ID whose libaom variadic parameter is `c_int`. |
| `libaom/aom/src/aom_codec.rs` | `unsafe` block in `control_uint` | translated C | `self.ctx` is initialized and the caller selected a control ID whose libaom variadic parameter is `c_uint`. |
| `libaom/aom/src/aom_codec.rs` | `unsafe` block in `set_option` | translated C | `self.ctx` is initialized and `name`/`value` are valid NUL-terminated strings for the duration of the call. |
| `libaom/aom/src/aom_codec.rs` | `unsafe` block in `new_frame_image` | translated C | `self.ctx` is initialized, `aom_image_t` is valid zeroed, and `AV1_GET_NEW_FRAME_IMAGE` writes an image view into `img`. |
| `libaom/aom/src/aom_codec.rs` | `unsafe` block in `drop` | translated C | `self.ctx` was initialized by libaom and is owned exclusively by `self`. |
| `libaom/aom/src/aom_codec.rs` | `unsafe` block in `error_from_ctx` | translated C | `ctx.err_detail` and `(*ctx.priv_0).err_detail`, when non-null, point to NUL-terminated error strings owned by the context or static storage. |
| `libaom/aom/src/aom_decoder.rs` | `unsafe` block in `dec_open` | translated C | zeroed `aom_codec_ctx_t` is valid for initialization, `iface` is the static AV1 decoder interface, and `cfg` is borrowed only during `init`. On failure, `error_from_ctx` copies any detail string before `aom_codec_destroy` releases partial state. |
| `libaom/aom/src/aom_decoder.rs` | `unsafe` block in `dec_peek_stream_info` | translated C | `aom_codec_av1_dx()` is the static AV1 decoder interface, `data` is a non-empty valid byte slice, and `si` is valid for writes. |
| `libaom/aom/src/aom_decoder.rs` | `unsafe` block in `dec_stream_info` | translated C | `ctx.ctx` is an initialized decoder context and `si` is valid for writes. |
| `libaom/aom/src/aom_decoder.rs` | `unsafe` block in `dec_decode` | translated C | `ctx.ctx` is an initialized decoder context. `av1_dx_iface` decodes the input buffer synchronously before returning, so `data` does not need to outlive this call. |
| `libaom/aom/src/aom_decoder.rs` | `unsafe` block in `dec_next_picture` | translated C | `ctx.ctx` is an initialized decoder context and `ctx.iter` is reset on every `dec_decode` call. The returned `Picture<'_>` borrows `&mut ctx`, preventing any decoding or teardown while the picture view is alive. When `get_frame` returns null, `pbi->error` (reset at the start of `decoder_get_frame`) distinguishes frame-retrieval errors (such as film-grain synthesis failure) from normal exhaustion. |
| `libaom/aom/src/aom_decoder.rs` | `unsafe` block in `dec_qmatrix_levels` | translated C | `ctx` is an open AV1 decoder context and no worker threads run between decode calls, so reading `pbi->common.quant_params` is valid. |
| `libaom/aom/src/aom_encoder.rs` | `unsafe impl Send for RawEncCfg` | translated C | `RawEncCfg` is only constructed by `enc_config_default`, which leaves all pointer fields null, and `EncodeConfig` never sets any pointer fields. |
| `libaom/aom/src/aom_encoder.rs` | `unsafe impl Sync for RawEncCfg` | translated C | as above; `RawEncCfg` contains no interior mutability or live raw pointers. |
| `libaom/aom/src/aom_encoder.rs` | `unsafe` block in `enc_config_default` | translated C | `aom_codec_av1_cx()` returns the static AV1 encoder interface table whose `enc.cfgs` slice has `enc.cfg_count` valid entries. |
| `libaom/aom/src/aom_encoder.rs` | `unsafe` block in `enc_open` | translated C | zeroed `aom_codec_ctx_t` is valid for initialization, `iface` is the static AV1 encoder interface, and `cfg` is borrowed only during `init`. On failure, `error_from_ctx` copies any detail string before `aom_codec_destroy` releases partial state. |
| `libaom/aom/src/aom_encoder.rs` | `unsafe` block in `enc_set_config` | translated C | `ctx.ctx` is an initialized encoder context and `cfg` is borrowed only for the duration of `cfg_set`. |
| `libaom/aom/src/aom_encoder.rs` | `unsafe` block in `enc_encode` | translated C | `ctx.ctx` is an initialized encoder context; when `img` is `Some`, `Frame` has validated its plane pointers, strides, and extents for the call, and libaom copies input samples synchronously. |
| `libaom/aom/src/aom_encoder.rs` | `unsafe` block in `enc_next_packet` | translated C | `ctx.ctx` is an initialized encoder context and `ctx.iter` is owned by `ctx` and reset on every `enc_encode` call. Returned packet slices borrow `&mut ctx`, preventing any further encoder mutation while alive. |
| `libaom/aom/src/aom_image.rs` | `unsafe` block in `build_frame_image` | translated C | all-zero `aom_image_t` is valid; `Frame::from_planes` has already validated dimensions, alignment, strides, and extents. |
| `libaom/aom/src/aom_image.rs` | `unsafe` block in `row` | translated C | `y < self.height` and `self` borrows a valid decoded `aom_image_t` plane for `'a`, with `row_bytes <= self.stride`. |
| `libaom/aom/src/aom_image.rs` | `unsafe` block in `picture_metadata_count` | translated C | `img` is a valid decoded `aom_image_t` whose non-null `metadata` pointer refers to a live `aom_metadata_array_t`. |
| `libaom/aom/src/aom_image.rs` | `unsafe` block in `picture_metadata` | translated C | `img` is a valid decoded `aom_image_t`; `index` is bounds-checked against `array.sz`, and the payload slice borrows `img` for `'_`. |
| `libaom/aom/src/aom_image.rs` | `unsafe` block in `image_samples` | translated C | `img` comes from `AV1_GET_NEW_FRAME_IMAGE` on a live codec context, so its plane pointers and strides cover `plane_width` x `plane_height` samples for each active plane. |
| `libaom/aom_dsp/bitreader.rs` | `fn aom_reader_init` | translated C | caller guarantees `r` is valid for writes (it may point to uninitialized `aom_reader` storage) and, when `size != 0`, `buffer` points to at least `size` readable bytes that remain valid for the reader's lifetime. |
| `libaom/aom_dsp/bitreader.rs` | `fn reader_parts` | translated C | caller guarantees `r` points to an initialized `aom_reader` whose underlying buffer (`ec.buf[..ec.len]`) remains valid and readable for `'a`. |
| `libaom/aom_dsp/bitreader.rs` | `fn aom_read_bit_` | translated C | caller guarantees `r` points to an initialized `aom_reader` with a live backing buffer. |
| `libaom/aom_dsp/bitreader.rs` | `fn aom_read_cdf_` | translated C | caller guarantees `r` points to an initialized `aom_reader` with a live backing buffer and `cdf` points to at least `nsymbs` readable entries. |
| `libaom/aom_dsp/bitreader.rs` | `fn aom_read_literal_` | translated C | caller guarantees `r` points to an initialized `aom_reader` with a live backing buffer. |
| `libaom/aom_dsp/bitreader.rs` | `fn aom_read_symbol_` | translated C | caller guarantees `r` points to an initialized `aom_reader` with a live backing buffer, and `cdf` points to `nsymbs` readable entries (plus a writable count entry at index `nsymbs` when `(*r).allow_update_cdf != 0`). |
| `libaom/aom_dsp/bitreader_buffer.rs` | `fn raw_read_buf` | translated C | caller guarantees `rb` is valid, `bit_buffer..bit_buffer_end` (when `bit_buffer < bit_buffer_end`) is readable for the call, and `error_handler` (when `Some`) may be called with `error_handler_data` without aliasing `rb`. |
| `libaom/aom_dsp/bitreader_buffer.rs` | `fn aom_rb_read_bit` | translated C | caller guarantees `rb` points to a valid `aom_read_bit_buffer` with readable `bit_buffer..bit_buffer_end` and a sound optional `error_handler`. |
| `libaom/aom_dsp/bitreader_buffer.rs` | `fn aom_rb_read_literal` | translated C | caller guarantees `rb` points to a valid `aom_read_bit_buffer` with readable `bit_buffer..bit_buffer_end` and a sound optional `error_handler`. |
| `libaom/aom_dsp/bitreader_buffer.rs` | `fn aom_rb_read_unsigned_literal` | translated C | caller guarantees `rb` points to a valid `aom_read_bit_buffer` with readable `bit_buffer..bit_buffer_end` and a sound optional `error_handler`. |
| `libaom/aom_dsp/bitreader_buffer.rs` | `fn aom_rb_read_inv_signed_literal` | translated C | caller guarantees `rb` points to a valid `aom_read_bit_buffer` with readable `bit_buffer..bit_buffer_end` and a sound optional `error_handler`. |
| `libaom/aom_dsp/bitreader_buffer.rs` | `fn aom_rb_read_uvlc` | translated C | caller guarantees `rb` points to a valid `aom_read_bit_buffer` with readable `bit_buffer..bit_buffer_end` and a sound optional `error_handler`. |
| `libaom/aom_dsp/bitreader_buffer.rs` | `fn aom_rb_read_signed_primitive_refsubexpfin` | translated C | caller guarantees `rb` points to a valid `aom_read_bit_buffer` with readable `bit_buffer..bit_buffer_end` and a sound optional `error_handler`. |
| `libaom/aom_dsp/bitwriter.rs` | `fn aom_stop_encode` | translated C | caller guarantees `w` is valid and, when `(*w).size > 0`, `(*w).buffer` points to at least `(*w).size` writable (possibly uninitialized) bytes that do not overlap `(*w).ec`'s internal buffer. |
| `libaom/aom_dsp/bitwriter.rs` | `fn aom_write_bit` | translated C | caller guarantees `w` points to a valid `aom_writer`. |
| `libaom/aom_dsp/bitwriter.rs` | `fn aom_write_cdf` | translated C | caller guarantees `w` points to a valid `aom_writer` and `cdf` points to at least `nsymbs` readable `aom_cdf_prob` entries. |
| `libaom/aom_dsp/bitwriter.rs` | `fn aom_write_literal` | translated C | caller guarantees `w` points to a valid `aom_writer`. |
| `libaom/aom_dsp/bitwriter.rs` | `fn aom_write_symbol` | translated C | caller guarantees `w` points to a valid `aom_writer` and `cdf` points to `nsymbs` readable entries (plus a writable count entry at index `nsymbs` when `(*w).allow_update_cdf != 0`). |
| `libaom/aom_dsp/bitwriter_buffer.rs` | `fn write_bit_raw` | translated C | caller guarantees `wb` is valid and `(*wb).bit_buffer` has writable space at byte offset `(*wb).bit_offset / 8`. When `overwrite` is true or `(*wb).bit_offset % 8 != 0`, that byte must already be initialized; when `!overwrite && (*wb).bit_offset % 8 == 0`, the byte may be uninitialized. |
| `libaom/aom_dsp/bitwriter_buffer.rs` | `fn aom_wb_write_bit` | translated C | caller guarantees `wb` is valid and its backing buffer has room for the bit being written. |
| `libaom/aom_dsp/bitwriter_buffer.rs` | `fn aom_wb_write_literal` | translated C | caller guarantees `wb` is valid and its backing buffer has room for `bits` written bits. |
| `libaom/aom_dsp/bitwriter_buffer.rs` | `fn aom_wb_write_unsigned_literal` | translated C | caller guarantees `wb` is valid and its backing buffer has room for `bits` written bits. |
| `libaom/aom_dsp/bitwriter_buffer.rs` | `fn aom_wb_overwrite_literal` | translated C | caller guarantees `wb` is valid and its backing buffer covers the `bits` bit positions being overwritten. |
| `libaom/aom_dsp/bitwriter_buffer.rs` | `fn aom_wb_write_inv_signed_literal` | translated C | caller guarantees `wb` is valid and its backing buffer has room for `bits + 1` written bits. |
| `libaom/aom_dsp/bitwriter_buffer.rs` | `fn aom_wb_write_uvlc` | translated C | caller guarantees `wb` is valid and its backing buffer has room for the UVLC codeword. |
| `libaom/aom_dsp/bitwriter_buffer.rs` | `fn aom_wb_write_signed_primitive_refsubexpfin` | translated C | caller guarantees `wb` is valid and its backing buffer has room for the encoded primitive. |
| `libaom/aom_dsp/prob.rs` | `fn update_cdf` | translated C | caller guarantees `cdf` points to at least `nsymbs + 1` writable `aom_cdf_prob` entries (the AV1 `CDF_SIZE(nsymbs)` layout) with `1 <= nsymbs < 17`. |
| `libaom/aom_ports/x86.rs` | `fn xgetbv` | translated C | XGETBV needs CR4.OSXSAVE, which CPUID.1:ECX bit 27 (OSXSAVE) reports and the OS can set only on a CPU with XSAVE, the feature `read_xcr` enables. The original calls xgetbv() only inside its branch that requires CPUID.1:ECX bits 27 and 28; the callers keep that branch. |
| `libaom/av1/encoder/tx_search.rs` | `fn dist_block_tx_domain` | translated C | the transform and the quantizer have written the `n` coefficients of this block to the plane's buffers, `qmatrix` and `scan` are the static tables of a transform with `n` coefficients, and nothing writes to any of them before the call returns. |
| `platform.rs` | `unsafe` block in `assert_failed` | foreign call | the C library only reads the strings, which end with a NUL. |
| `platform.rs` | `fn ferrisma_stderr` | foreign call | the C library initializes its standard streams before main. |
| `platform.rs` | `fn ferrisma_errno` | foreign call | each C runtime returns a valid thread-local pointer to `errno`. |
| `platform.rs` | `fn ferrisma_feenableexcept` | foreign call | changes only the calling thread's floating-point trap mask. |
| `platform.rs` | `fn ferrisma_fedisableexcept` | foreign call | changes only the calling thread's floating-point trap mask. |
| `platform.rs` | `fn sync_op` | foreign call | callers uphold POSIX mutex/condvar initialization, lock ownership, and lifetime contracts for the pointed-to synchronization objects. |
| `simd/aom_dsp/arm/hadamard_neon.rs` | `fn aom_fdct4x4_neon` | SIMD kernel | `input` points to 4 rows of 4 `i16` values separated by `stride` elements and `final_output` points to 16 writable `tran_low_t` elements, matching the C ABI of `aom_fdct4x4` in `aom_dsp_rtcd_defs.pl`. |
| `simd/aom_dsp/x86/highbd_adaptive_quantize_sse2.rs` | `fn aom_fdct4x4_sse2` | SIMD kernel | `input` points to 4 rows of 4 `i16` values separated by `stride` elements and `output` points to 16 writable `tran_low_t` elements, matching the C ABI of `aom_fdct4x4` in `aom_dsp_rtcd_defs.pl`. |

## Modules with `unsafe` regions

| Module | Regions | Without `SAFETY:` | Safe lines | `unsafe` lines | Category |
| --- | ---: | ---: | ---: | ---: | --- |
| `libaom/aom/src/aom_codec.rs` | 15 | 8 | 43 | 144 | translated C |
| `libaom/aom/src/aom_decoder.rs` | 6 | 0 | 29 | 104 | translated C |
| `libaom/aom/src/aom_encoder.rs` | 9 | 2 | 11 | 159 | translated C |
| `libaom/aom/src/aom_image.rs` | 17 | 12 | 78 | 434 | translated C |
| `libaom/aom/src/aom_integer.rs` | 3 | 3 | 9 | 72 | translated C |
| `libaom/aom_dsp/aom_convolve.rs` | 16 | 16 | 1 | 201 | translated C |
| `libaom/aom_dsp/aom_dsp_rtcd.rs` | 4 | 4 | 0 | 3,865 | CPU feature dispatch |
| `libaom/aom_dsp/avg.rs` | 26 | 26 | 0 | 551 | translated C |
| `libaom/aom_dsp/bitreader.rs` | 6 | 0 | 18 | 51 | translated C |
| `libaom/aom_dsp/bitreader_buffer.rs` | 7 | 0 | 85 | 24 | translated C |
| `libaom/aom_dsp/bitwriter.rs` | 5 | 0 | 14 | 29 | translated C |
| `libaom/aom_dsp/bitwriter_buffer.rs` | 8 | 0 | 84 | 19 | translated C |
| `libaom/aom_dsp/blend_a64_hmask.rs` | 2 | 2 | 0 | 156 | translated C |
| `libaom/aom_dsp/blend_a64_mask.rs` | 4 | 4 | 0 | 729 | translated C |
| `libaom/aom_dsp/blend_a64_vmask.rs` | 2 | 2 | 0 | 136 | translated C |
| `libaom/aom_dsp/blk_sse_sum.rs` | 1 | 1 | 0 | 14 | translated C |
| `libaom/aom_dsp/fft.rs` | 25 | 25 | 3 | 1,941 | translated C |
| `libaom/aom_dsp/flow_estimation/corner_detect.rs` | 6 | 6 | 1 | 162 | translated C |
| `libaom/aom_dsp/flow_estimation/corner_match.rs` | 4 | 4 | 7 | 277 | translated C |
| `libaom/aom_dsp/flow_estimation/disflow.rs` | 17 | 17 | 0 | 652 | translated C |
| `libaom/aom_dsp/flow_estimation/flow_estimation.rs` | 1 | 1 | 0 | 36 | translated C |
| `libaom/aom_dsp/flow_estimation/ransac.rs` | 12 | 12 | 0 | 398 | translated C |
| `libaom/aom_dsp/fwd_txfm.rs` | 2 | 2 | 2 | 144 | translated C |
| `libaom/aom_dsp/grain_table.rs` | 7 | 7 | 0 | 553 | translated C |
| `libaom/aom_dsp/intrapred.rs` | 402 | 402 | 14 | 1,252 | translated C |
| `libaom/aom_dsp/loopfilter.rs` | 64 | 64 | 12 | 1,349 | translated C |
| `libaom/aom_dsp/noise_model.rs` | 54 | 54 | 7 | 2,510 | translated C |
| `libaom/aom_dsp/noise_util.rs` | 8 | 8 | 1 | 253 | translated C |
| `libaom/aom_dsp/prob.rs` | 1 | 0 | 20 | 3 | translated C |
| `libaom/aom_dsp/psnr.rs` | 27 | 27 | 0 | 700 | translated C |
| `libaom/aom_dsp/pyramid.rs` | 8 | 8 | 0 | 311 | translated C |
| `libaom/aom_dsp/quantize.rs` | 16 | 16 | 0 | 775 | translated C |
| `libaom/aom_dsp/sad.rs` | 229 | 229 | 0 | 1,226 | translated C |
| `libaom/aom_dsp/sad_av1.rs` | 92 | 92 | 0 | 1,320 | translated C |
| `libaom/aom_dsp/sse.rs` | 2 | 2 | 0 | 34 | translated C |
| `libaom/aom_dsp/ssim.rs` | 6 | 6 | 32 | 132 | translated C |
| `libaom/aom_dsp/subtract.rs` | 2 | 2 | 0 | 32 | translated C |
| `libaom/aom_dsp/sum_squares.rs` | 5 | 5 | 0 | 79 | translated C |
| `libaom/aom_dsp/variance.rs` | 572 | 572 | 0 | 12,541 | translated C |
| `libaom/aom_mem/aom_mem.rs` | 8 | 8 | 45 | 45 | translated C |
| `libaom/aom_ports/mem_ops.rs` | 1 | 1 | 0 | 7 | translated C |
| `libaom/aom_ports/x86.rs` | 3 | 2 | 0 | 120 | translated C |
| `libaom/aom_scale/aom_scale_rtcd.rs` | 4 | 4 | 0 | 8 | CPU feature dispatch |
| `libaom/aom_scale/generic/yv12config.rs` | 7 | 7 | 1 | 279 | translated C |
| `libaom/aom_scale/generic/yv12extend.rs` | 17 | 17 | 0 | 707 | translated C |
| `libaom/aom_util/aom_thread.rs` | 9 | 9 | 1 | 263 | translated C |
| `libaom/av1/av1_cx_iface.rs` | 200 | 200 | 17 | 5,890 | translated C |
| `libaom/av1/av1_dx_iface.rs` | 68 | 68 | 3 | 1,854 | translated C |
| `libaom/av1/av1_iface_common.rs` | 2 | 2 | 0 | 124 | translated C |
| `libaom/av1/common/alloccommon.rs` | 19 | 19 | 7 | 828 | translated C |
| `libaom/av1/common/av1_common_int.rs` | 42 | 42 | 31 | 780 | translated C |
| `libaom/av1/common/av1_inv_txfm1d.rs` | 12 | 12 | 7 | 5,437 | translated C |
| `libaom/av1/common/av1_inv_txfm2d.rs` | 26 | 26 | 49 | 644 | translated C |
| `libaom/av1/common/av1_loopfilter.rs` | 20 | 20 | 0 | 2,663 | translated C |
| `libaom/av1/common/av1_rtcd.rs` | 4 | 4 | 0 | 731 | CPU feature dispatch |
| `libaom/av1/common/av1_txfm.rs` | 3 | 3 | 55 | 54 | translated C |
| `libaom/av1/common/blockd.rs` | 30 | 30 | 254 | 432 | translated C |
| `libaom/av1/common/cdef.rs` | 15 | 15 | 0 | 622 | translated C |
| `libaom/av1/common/cdef_block.rs` | 17 | 17 | 15 | 518 | translated C |
| `libaom/av1/common/cfl.rs` | 156 | 156 | 83 | 703 | translated C |
| `libaom/av1/common/convolve.rs` | 37 | 37 | 47 | 2,066 | translated C |
| `libaom/av1/common/debugmodes.rs` | 2 | 2 | 0 | 41 | translated C |
| `libaom/av1/common/entropy.rs` | 5 | 5 | 13 | 780 | translated C |
| `libaom/av1/common/entropymode.rs` | 7 | 7 | 0 | 491 | translated C |
| `libaom/av1/common/entropymv.rs` | 1 | 1 | 4 | 2 | translated C |
| `libaom/av1/common/filter.rs` | 4 | 4 | 9 | 17 | translated C |
| `libaom/av1/common/frame_buffers.rs` | 5 | 5 | 0 | 93 | translated C |
| `libaom/av1/common/idct.rs` | 24 | 24 | 3 | 345 | translated C |
| `libaom/av1/common/mv.rs` | 7 | 7 | 17 | 98 | translated C |
| `libaom/av1/common/mvref_common.rs` | 41 | 41 | 11 | 2,188 | translated C |
| `libaom/av1/common/obmc.rs` | 2 | 2 | 0 | 99 | translated C |
| `libaom/av1/common/obu_util.rs` | 4 | 4 | 0 | 124 | translated C |
| `libaom/av1/common/pred_common.rs` | 51 | 51 | 9 | 770 | translated C |
| `libaom/av1/common/quant_common.rs` | 7 | 7 | 1 | 124 | translated C |
| `libaom/av1/common/reconinter.rs` | 51 | 51 | 1 | 1,721 | translated C |
| `libaom/av1/common/reconintra.rs` | 37 | 37 | 80 | 3,387 | translated C |
| `libaom/av1/common/resize.rs` | 32 | 32 | 52 | 1,679 | translated C |
| `libaom/av1/common/restoration.rs` | 41 | 41 | 24 | 1,731 | translated C |
| `libaom/av1/common/scale.rs` | 6 | 6 | 7 | 51 | translated C |
| `libaom/av1/common/scan.rs` | 2 | 2 | 0 | 6 | translated C |
| `libaom/av1/common/seg_common.rs` | 8 | 8 | 2 | 81 | translated C |
| `libaom/av1/common/thread_common.rs` | 44 | 44 | 10 | 1,914 | translated C |
| `libaom/av1/common/tile_common.rs` | 10 | 10 | 6 | 216 | translated C |
| `libaom/av1/common/timing.rs` | 3 | 3 | 9 | 15 | translated C |
| `libaom/av1/common/txb_common.rs` | 12 | 12 | 29 | 496 | translated C |
| `libaom/av1/common/warped_motion.rs` | 13 | 13 | 20 | 773 | translated C |
| `libaom/av1/decoder/decodeframe.rs` | 135 | 135 | 12 | 7,388 | translated C |
| `libaom/av1/decoder/decodemv.rs` | 45 | 45 | 25 | 2,006 | translated C |
| `libaom/av1/decoder/decoder.rs` | 19 | 19 | 0 | 520 | translated C |
| `libaom/av1/decoder/decodetxb.rs` | 7 | 7 | 5 | 483 | translated C |
| `libaom/av1/decoder/detokenize.rs` | 3 | 3 | 0 | 120 | translated C |
| `libaom/av1/decoder/grain_synthesis.rs` | 17 | 17 | 0 | 1,724 | translated C |
| `libaom/av1/decoder/obu.rs` | 25 | 25 | 1 | 1,218 | translated C |
| `libaom/av1/encoder/allintra_vis.rs` | 21 | 21 | 0 | 1,455 | translated C |
| `libaom/av1/encoder/aq_complexity.rs` | 5 | 5 | 0 | 137 | translated C |
| `libaom/av1/encoder/aq_cyclicrefresh.rs` | 18 | 18 | 8 | 732 | translated C |
| `libaom/av1/encoder/aq_variance.rs` | 9 | 9 | 0 | 257 | translated C |
| `libaom/av1/encoder/av1_ext_ratectrl.rs` | 10 | 10 | 0 | 250 | translated C |
| `libaom/av1/encoder/av1_fwd_txfm1d.rs` | 12 | 12 | 0 | 3,756 | translated C |
| `libaom/av1/encoder/av1_fwd_txfm2d.rs` | 23 | 23 | 48 | 720 | translated C |
| `libaom/av1/encoder/av1_noise_estimate.rs` | 4 | 4 | 0 | 254 | translated C |
| `libaom/av1/encoder/av1_quantize.rs` | 27 | 27 | 97 | 1,400 | translated C |
| `libaom/av1/encoder/bitstream.rs` | 117 | 117 | 13 | 5,690 | translated C |
| `libaom/av1/encoder/block.rs` | 2 | 2 | 15 | 48 | translated C |
| `libaom/av1/encoder/cnn.rs` | 31 | 31 | 16 | 1,937 | translated C |
| `libaom/av1/encoder/compound_type.rs` | 35 | 35 | 5 | 2,463 | translated C |
| `libaom/av1/encoder/context_tree.rs` | 10 | 10 | 7 | 590 | translated C |
| `libaom/av1/encoder/cost.rs` | 1 | 1 | 31 | 22 | translated C |
| `libaom/av1/encoder/dwt.rs` | 7 | 7 | 0 | 205 | translated C |
| `libaom/av1/encoder/encode_strategy.rs` | 23 | 23 | 16 | 1,611 | translated C |
| `libaom/av1/encoder/encodeframe.rs` | 62 | 62 | 52 | 3,058 | translated C |
| `libaom/av1/encoder/encodeframe_utils.rs` | 47 | 47 | 0 | 3,591 | translated C |
| `libaom/av1/encoder/encodemb.rs` | 28 | 28 | 8 | 1,327 | translated C |
| `libaom/av1/encoder/encodemv.rs` | 12 | 12 | 6 | 473 | translated C |
| `libaom/av1/encoder/encoder.rs` | 616 | 616 | 25 | 13,505 | translated C |
| `libaom/av1/encoder/encoder_alloc.rs` | 9 | 9 | 0 | 508 | translated C |
| `libaom/av1/encoder/encoder_utils.rs` | 30 | 30 | 9 | 1,579 | translated C |
| `libaom/av1/encoder/encodetxb.rs` | 17 | 17 | 11 | 1,241 | translated C |
| `libaom/av1/encoder/ethread.rs` | 108 | 108 | 2 | 4,483 | translated C |
| `libaom/av1/encoder/extend.rs` | 3 | 3 | 0 | 272 | translated C |
| `libaom/av1/encoder/external_partition.rs` | 5 | 5 | 0 | 107 | translated C |
| `libaom/av1/encoder/firstpass.rs` | 45 | 45 | 41 | 1,802 | translated C |
| `libaom/av1/encoder/global_motion.rs` | 14 | 14 | 16 | 629 | translated C |
| `libaom/av1/encoder/global_motion_facade.rs` | 13 | 13 | 0 | 610 | translated C |
| `libaom/av1/encoder/gop_structure.rs` | 17 | 17 | 0 | 1,089 | translated C |
| `libaom/av1/encoder/hash.rs` | 2 | 2 | 0 | 88 | translated C |
| `libaom/av1/encoder/hash_motion.rs` | 15 | 15 | 23 | 444 | translated C |
| `libaom/av1/encoder/hybrid_fwd_txfm.rs` | 26 | 26 | 0 | 431 | translated C |
| `libaom/av1/encoder/interp_search.rs` | 15 | 15 | 1 | 992 | translated C |
| `libaom/av1/encoder/intra_mode_search.rs` | 39 | 39 | 1 | 2,652 | translated C |
| `libaom/av1/encoder/intra_mode_search_utils.rs` | 4 | 4 | 41 | 160 | translated C |
| `libaom/av1/encoder/level.rs` | 28 | 28 | 5 | 1,121 | translated C |
| `libaom/av1/encoder/lookahead.rs` | 9 | 9 | 0 | 337 | translated C |
| `libaom/av1/encoder/mcomp.rs` | 97 | 97 | 29 | 5,424 | translated C |
| `libaom/av1/encoder/ml.rs` | 4 | 4 | 0 | 123 | translated C |
| `libaom/av1/encoder/model_rd.rs` | 6 | 6 | 0 | 352 | translated C |
| `libaom/av1/encoder/motion_search_facade.rs` | 15 | 15 | 21 | 1,977 | translated C |
| `libaom/av1/encoder/mv_prec.rs` | 12 | 12 | 0 | 530 | translated C |
| `libaom/av1/encoder/nonrd_opt.rs` | 16 | 16 | 0 | 1,205 | translated C |
| `libaom/av1/encoder/nonrd_pickmode.rs` | 53 | 53 | 61 | 5,130 | translated C |
| `libaom/av1/encoder/palette.rs` | 29 | 29 | 12 | 1,905 | translated C |
| `libaom/av1/encoder/partition_search.rs` | 61 | 61 | 24 | 6,105 | translated C |
| `libaom/av1/encoder/partition_strategy.rs` | 41 | 41 | 45 | 4,315 | translated C |
| `libaom/av1/encoder/pass2_strategy.rs` | 82 | 82 | 58 | 4,727 | translated C |
| `libaom/av1/encoder/pickcdef.rs` | 21 | 21 | 0 | 1,454 | translated C |
| `libaom/av1/encoder/picklpf.rs` | 5 | 5 | 0 | 513 | translated C |
| `libaom/av1/encoder/pickrst.rs` | 49 | 49 | 13 | 2,808 | translated C |
| `libaom/av1/encoder/random.rs` | 2 | 2 | 0 | 7 | translated C |
| `libaom/av1/encoder/ratectrl.rs` | 83 | 83 | 43 | 4,405 | translated C |
| `libaom/av1/encoder/rc_utils.rs` | 3 | 3 | 0 | 54 | translated C |
| `libaom/av1/encoder/rd.rs` | 45 | 45 | 38 | 1,791 | translated C |
| `libaom/av1/encoder/rdopt.rs` | 108 | 108 | 121 | 9,656 | translated C |
| `libaom/av1/encoder/rdopt_utils.rs` | 17 | 17 | 12 | 503 | translated C |
| `libaom/av1/encoder/reconinter_enc.rs` | 28 | 28 | 0 | 1,496 | translated C |
| `libaom/av1/encoder/segmentation.rs` | 5 | 5 | 0 | 15 | translated C |
| `libaom/av1/encoder/speed_features.rs` | 30 | 30 | 0 | 2,926 | translated C |
| `libaom/av1/encoder/superres_scale.rs` | 13 | 13 | 1 | 548 | translated C |
| `libaom/av1/encoder/svc_layercontext.rs` | 20 | 20 | 0 | 792 | translated C |
| `libaom/av1/encoder/temporal_filter.rs` | 33 | 33 | 8 | 2,177 | translated C |
| `libaom/av1/encoder/tokenize.rs` | 11 | 11 | 0 | 529 | translated C |
| `libaom/av1/encoder/tpl_model.rs` | 50 | 50 | 41 | 3,733 | translated C |
| `libaom/av1/encoder/tx_search.rs` | 58 | 57 | 23 | 6,513 | translated C |
| `libaom/av1/encoder/txb_rdopt.rs` | 23 | 23 | 46 | 1,304 | translated C |
| `libaom/av1/encoder/txb_rdopt_utils.rs` | 1 | 1 | 0 | 6 | translated C |
| `libaom/av1/encoder/var_based_part.rs` | 33 | 33 | 27 | 2,497 | translated C |
| `libaom/av1/encoder/wedge_utils.rs` | 3 | 3 | 0 | 35 | translated C |
| `libaom/common/args_helper.rs` | 7 | 7 | 13 | 325 | translated C |
| `libaom/third_party/fastfeat/fast.rs` | 1 | 1 | 0 | 19 | translated C |
| `libaom/third_party/fastfeat/fast_9.rs` | 4 | 4 | 0 | 8,531 | translated C |
| `libaom/third_party/fastfeat/nonmax.rs` | 1 | 1 | 0 | 181 | translated C |
| `libaom/third_party/vector/vector.rs` | 14 | 14 | 0 | 150 | translated C |
| `platform.rs` | 6 | 0 | 19 | 132 | foreign call |
| `simd/aom_dsp/arm/blk_sse_sum_neon.rs` | 4 | 4 | 0 | 75 | SIMD kernel |
| `simd/aom_dsp/arm/hadamard_neon.rs` | 8 | 7 | 32 | 184 | SIMD kernel |
| `simd/aom_dsp/arm/highbd_hadamard_neon.rs` | 5 | 5 | 0 | 141 | SIMD kernel |
| `simd/aom_dsp/arm/highbd_intrapred_neon.rs` | 93 | 93 | 3 | 1,338 | SIMD kernel |
| `simd/aom_dsp/arm/highbd_loopfilter_neon.rs` | 34 | 34 | 0 | 729 | SIMD kernel |
| `simd/aom_dsp/arm/highbd_quantize_neon.rs` | 14 | 14 | 0 | 210 | SIMD kernel |
| `simd/aom_dsp/arm/highbd_sse_neon.rs` | 10 | 10 | 0 | 184 | SIMD kernel |
| `simd/aom_dsp/arm/highbd_variance_neon.rs` | 20 | 20 | 0 | 202 | SIMD kernel |
| `simd/aom_dsp/arm/intrapred_neon.rs` | 166 | 166 | 23 | 1,464 | SIMD kernel |
| `simd/aom_dsp/arm/loopfilter_neon.rs` | 39 | 39 | 0 | 615 | SIMD kernel |
| `simd/aom_dsp/arm/mem_neon.rs` | 107 | 107 | 0 | 896 | SIMD kernel |
| `simd/aom_dsp/arm/sse_neon.rs` | 11 | 11 | 0 | 140 | SIMD kernel |
| `simd/aom_dsp/arm/subtract_neon.rs` | 2 | 2 | 0 | 168 | SIMD kernel |
| `simd/aom_dsp/arm/sum_neon.rs` | 25 | 25 | 0 | 71 | SIMD kernel |
| `simd/aom_dsp/arm/sum_squares_neon.rs` | 18 | 18 | 0 | 380 | SIMD kernel |
| `simd/aom_dsp/arm/transpose_neon.rs` | 44 | 44 | 0 | 484 | SIMD kernel |
| `simd/aom_dsp/arm/variance_neon.rs` | 17 | 17 | 0 | 263 | SIMD kernel |
| `simd/aom_dsp/simd/v128_intrinsics_x86.rs` | 3 | 3 | 44 | 3 | SIMD kernel |
| `simd/aom_dsp/simd/v64_intrinsics_x86.rs` | 4 | 4 | 3 | 4 | SIMD kernel |
| `simd/aom_dsp/x86/avg_intrin_avx2.rs` | 11 | 11 | 0 | 501 | SIMD kernel |
| `simd/aom_dsp/x86/avg_intrin_sse2.rs` | 13 | 13 | 0 | 394 | SIMD kernel |
| `simd/aom_dsp/x86/bitdepth_conversion_avx2.rs` | 2 | 2 | 0 | 10 | SIMD kernel |
| `simd/aom_dsp/x86/bitdepth_conversion_sse2.rs` | 4 | 4 | 0 | 17 | SIMD kernel |
| `simd/aom_dsp/x86/blk_sse_sum_avx2.rs` | 5 | 5 | 0 | 153 | SIMD kernel |
| `simd/aom_dsp/x86/blk_sse_sum_sse2.rs` | 3 | 3 | 0 | 104 | SIMD kernel |
| `simd/aom_dsp/x86/convolve_avx2.rs` | 3 | 3 | 0 | 24 | SIMD kernel |
| `simd/aom_dsp/x86/highbd_adaptive_quantize_avx2.rs` | 9 | 9 | 1 | 373 | SIMD kernel |
| `simd/aom_dsp/x86/highbd_adaptive_quantize_sse2.rs` | 4 | 3 | 27 | 213 | SIMD kernel |
| `simd/aom_dsp/x86/highbd_intrapred_sse2.rs` | 69 | 69 | 0 | 619 | SIMD kernel |
| `simd/aom_dsp/x86/highbd_loopfilter_avx2.rs` | 6 | 6 | 0 | 18 | SIMD kernel |
| `simd/aom_dsp/x86/highbd_loopfilter_sse2.rs` | 37 | 37 | 0 | 2,230 | SIMD kernel |
| `simd/aom_dsp/x86/highbd_quantize_intrin_avx2.rs` | 10 | 10 | 13 | 151 | SIMD kernel |
| `simd/aom_dsp/x86/highbd_subtract_sse2.rs` | 7 | 7 | 36 | 190 | SIMD kernel |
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
| `simd/aom_dsp/x86/synonyms.rs` | 10 | 10 | 17 | 14 | SIMD kernel |
| `simd/aom_dsp/x86/synonyms_avx2.rs` | 7 | 7 | 4 | 16 | SIMD kernel |
| `simd/aom_dsp/x86/transpose_sse2.rs` | 10 | 10 | 0 | 135 | SIMD kernel |
| `simd/aom_dsp/x86/txfm_common_avx2.rs` | 21 | 21 | 9 | 211 | SIMD kernel |
| `simd/aom_dsp/x86/variance_avx2.rs` | 42 | 42 | 0 | 678 | SIMD kernel |
| `simd/aom_dsp/x86/variance_sse2.rs` | 49 | 49 | 0 | 654 | SIMD kernel |
| `simd/aom_ports/aarch64_cpudetect.rs` | 5 | 5 | 11 | 44 | CPU feature dispatch |
| `simd/av1/common/arm/av1_inv_txfm_neon.rs` | 48 | 48 | 22 | 3,332 | SIMD kernel |
| `simd/av1/common/arm/av1_txfm_neon.rs` | 1 | 1 | 0 | 13 | SIMD kernel |
| `simd/av1/common/arm/cdef_block_neon.rs` | 19 | 19 | 2 | 854 | SIMD kernel |
| `simd/av1/common/arm/cfl_neon.rs` | 32 | 32 | 0 | 442 | SIMD kernel |
| `simd/av1/common/arm/highbd_inv_txfm_neon.rs` | 97 | 97 | 0 | 9,589 | SIMD kernel |
| `simd/av1/common/arm/highbd_reconintra_neon.rs` | 2 | 2 | 0 | 166 | SIMD kernel |
| `simd/av1/common/arm/highbd_wiener_convolve_neon.rs` | 9 | 9 | 1 | 305 | SIMD kernel |
| `simd/av1/common/arm/reconintra_neon.rs` | 4 | 4 | 0 | 273 | SIMD kernel |
| `simd/av1/common/arm/selfguided_neon.rs` | 23 | 23 | 0 | 1,736 | SIMD kernel |
| `simd/av1/common/arm/wiener_convolve_neon.rs` | 10 | 10 | 0 | 296 | SIMD kernel |
| `simd/av1/common/x86/av1_inv_txfm_avx2.rs` | 57 | 57 | 0 | 3,153 | SIMD kernel |
| `simd/av1/common/x86/av1_inv_txfm_ssse3.rs` | 79 | 79 | 0 | 4,443 | SIMD kernel |
| `simd/av1/common/x86/av1_txfm_sse2.rs` | 23 | 23 | 0 | 97 | SIMD kernel |
| `simd/av1/common/x86/av1_txfm_sse4.rs` | 3 | 3 | 5 | 39 | SIMD kernel |
| `simd/av1/common/x86/cdef_block_avx2.rs` | 24 | 24 | 26 | 841 | SIMD kernel |
| `simd/av1/common/x86/cdef_block_sse4.rs` | 20 | 20 | 26 | 609 | SIMD kernel |
| `simd/av1/common/x86/cfl_avx2.rs` | 58 | 58 | 0 | 475 | SIMD kernel |
| `simd/av1/common/x86/cfl_sse2.rs` | 17 | 17 | 0 | 130 | SIMD kernel |
| `simd/av1/common/x86/cfl_ssse3.rs` | 133 | 133 | 0 | 649 | SIMD kernel |
| `simd/av1/common/x86/filterintra_sse4.rs` | 5 | 5 | 0 | 176 | SIMD kernel |
| `simd/av1/common/x86/highbd_inv_txfm_avx2.rs` | 43 | 43 | 26 | 6,712 | SIMD kernel |
| `simd/av1/common/x86/highbd_inv_txfm_sse4.rs` | 68 | 68 | 45 | 8,416 | SIMD kernel |
| `simd/av1/common/x86/highbd_txfm_utility_sse4.rs` | 5 | 5 | 0 | 71 | SIMD kernel |
| `simd/av1/common/x86/highbd_wiener_convolve_avx2.rs` | 1 | 1 | 0 | 176 | SIMD kernel |
| `simd/av1/common/x86/highbd_wiener_convolve_ssse3.rs` | 1 | 1 | 0 | 176 | SIMD kernel |
| `simd/av1/common/x86/intra_edge_sse4.rs` | 4 | 4 | 0 | 228 | SIMD kernel |
| `simd/av1/common/x86/selfguided_avx2.rs` | 18 | 18 | 0 | 583 | SIMD kernel |
| `simd/av1/common/x86/selfguided_sse4.rs` | 17 | 17 | 0 | 568 | SIMD kernel |
| `simd/av1/common/x86/wiener_convolve_avx2.rs` | 1 | 1 | 0 | 201 | SIMD kernel |
| `simd/av1/common/x86/wiener_convolve_sse2.rs` | 1 | 1 | 0 | 179 | SIMD kernel |
| `simd/av1/encoder/arm/av1_error_neon.rs` | 2 | 2 | 0 | 54 | SIMD kernel |
| `simd/av1/encoder/arm/av1_fwd_txfm2d_neon.rs` | 79 | 79 | 0 | 1,867 | SIMD kernel |
| `simd/av1/encoder/arm/av1_highbd_quantize_neon.rs` | 2 | 2 | 0 | 53 | SIMD kernel |
| `simd/av1/encoder/arm/cnn_neon.rs` | 5 | 5 | 0 | 308 | SIMD kernel |
| `simd/av1/encoder/arm/encodetxb_neon.rs` | 18 | 18 | 0 | 393 | SIMD kernel |
| `simd/av1/encoder/arm/highbd_fwd_txfm_neon.rs` | 57 | 57 | 0 | 1,757 | SIMD kernel |
| `simd/av1/encoder/arm/highbd_rdopt_neon.rs` | 1 | 1 | 0 | 23 | SIMD kernel |
| `simd/av1/encoder/arm/hybrid_fwd_txfm_neon.rs` | 2 | 2 | 0 | 45 | SIMD kernel |
| `simd/av1/encoder/arm/ml_neon.rs` | 10 | 10 | 0 | 233 | SIMD kernel |
| `simd/av1/encoder/arm/quantize_neon.rs` | 21 | 21 | 0 | 806 | SIMD kernel |
| `simd/av1/encoder/arm/rdopt_neon.rs` | 2 | 2 | 0 | 333 | SIMD kernel |
| `simd/av1/encoder/arm/shift_neon.rs` | 1 | 1 | 0 | 9 | SIMD kernel |
| `simd/av1/encoder/arm/txfm_neon.rs` | 1 | 1 | 0 | 4 | SIMD kernel |
| `simd/av1/encoder/x86/av1_fwd_txfm1d_sse4.rs` | 3 | 3 | 0 | 1,303 | SIMD kernel |
| `simd/av1/encoder/x86/av1_fwd_txfm2d_avx2.rs` | 41 | 41 | 0 | 5,539 | SIMD kernel |
| `simd/av1/encoder/x86/av1_fwd_txfm2d_sse4.rs` | 13 | 13 | 7 | 413 | SIMD kernel |
| `simd/av1/encoder/x86/av1_fwd_txfm_sse2.rs` | 33 | 33 | 0 | 4,187 | SIMD kernel |
| `simd/av1/encoder/x86/av1_highbd_quantize_avx2.rs` | 4 | 4 | 3 | 78 | SIMD kernel |
| `simd/av1/encoder/x86/av1_highbd_quantize_sse4.rs` | 5 | 5 | 0 | 194 | SIMD kernel |
| `simd/av1/encoder/x86/av1_quantize_avx2.rs` | 14 | 14 | 0 | 297 | SIMD kernel |
| `simd/av1/encoder/x86/av1_quantize_sse2.rs` | 7 | 7 | 0 | 246 | SIMD kernel |
| `simd/av1/encoder/x86/av1_txfm1d_sse4.rs` | 2 | 2 | 0 | 27 | SIMD kernel |
| `simd/av1/encoder/x86/cnn_avx2.rs` | 10 | 10 | 0 | 421 | SIMD kernel |
| `simd/av1/encoder/x86/encodetxb_avx2.rs` | 1 | 1 | 0 | 132 | SIMD kernel |
| `simd/av1/encoder/x86/encodetxb_sse2.rs` | 14 | 14 | 0 | 548 | SIMD kernel |
| `simd/av1/encoder/x86/encodetxb_sse4.rs` | 1 | 1 | 0 | 74 | SIMD kernel |
| `simd/av1/encoder/x86/error_intrin_avx2.rs` | 6 | 6 | 0 | 124 | SIMD kernel |
| `simd/av1/encoder/x86/highbd_block_error_intrin_avx2.rs` | 1 | 1 | 0 | 42 | SIMD kernel |
| `simd/av1/encoder/x86/highbd_fwd_txfm_avx2.rs` | 33 | 33 | 0 | 2,918 | SIMD kernel |
| `simd/av1/encoder/x86/highbd_fwd_txfm_sse4.rs` | 49 | 49 | 0 | 2,812 | SIMD kernel |
| `simd/av1/encoder/x86/ml_avx2.rs` | 5 | 5 | 0 | 247 | SIMD kernel |
| `simd/av1/encoder/x86/ml_sse3.rs` | 12 | 12 | 0 | 229 | SIMD kernel |
| `simd/av1/encoder/x86/model_rd_sse2.rs` | 1 | 1 | 0 | 28 | SIMD kernel |
| `simd/av1/encoder/x86/rdopt_avx2.rs` | 2 | 2 | 0 | 173 | SIMD kernel |
| `simd/av1/encoder/x86/rdopt_sse4.rs` | 2 | 2 | 0 | 187 | SIMD kernel |

## Modules without an `unsafe` region

| Module | Safe lines | `#![forbid(unsafe_code)]` |
| --- | ---: | --- |
| `api.rs` | 358 | yes |
| `fast_paths.rs` | 2,342 | yes |
| `jump.rs` | 14 | yes |
| `lib.rs` | 0 | no |
| `libaom/aom_dsp/aom_dsp_common.rs` | 58 | yes |
| `libaom/aom_dsp/binary_codes_reader.rs` | 26 | yes |
| `libaom/aom_dsp/binary_codes_writer.rs` | 67 | yes |
| `libaom/aom_dsp/entcode.rs` | 19 | yes |
| `libaom/aom_dsp/entdec.rs` | 151 | yes |
| `libaom/aom_dsp/entenc.rs` | 236 | yes |
| `libaom/aom_dsp/mathutils.rs` | 38 | yes |
| `libaom/aom_dsp/odintrin.rs` | 0 | yes |
| `libaom/aom_dsp/recenter.rs` | 28 | yes |
| `libaom/aom_ports/bitops.rs` | 12 | yes |
| `libaom/aom_ports/mem.rs` | 1 | yes |
| `libaom/av1/arg_defs.rs` | 0 | yes |
| `libaom/av1/common/common.rs` | 5 | yes |
| `libaom/av1/common/common_data.rs` | 0 | yes |
| `libaom/av1/decoder/types.rs` | 0 | yes |
| `libaom/av1/encoder/types.rs` | 9 | yes |
| `libaom/generated/config/aom_config.rs` | 0 | yes |
| `libaom/generated/gen_src/aom_av1_no_op.rs` | 0 | yes |
| `libaom/generated/gen_src/aom_dsp_no_op.rs` | 0 | yes |
| `libaom/types.rs` | 18 | yes |
| `simd/aom_dsp/simd/v256_intrinsics_v128.rs` | 22 | yes |
| `simd/aom_dsp/simd/v256_intrinsics_x86.rs` | 21 | yes |
| `simd/aom_dsp/x86/txfm_common_sse2.rs` | 6 | yes |
| `simd/av1/common/av1_txfm.rs` | 3 | yes |
| `simd/av1/common/inv_txfm_tables.rs` | 0 | yes |
| `simd/mod.rs` | 0 | no |
