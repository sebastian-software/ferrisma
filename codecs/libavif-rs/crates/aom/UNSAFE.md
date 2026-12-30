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
| Safe share of function-body lines | 5.22 % |
| Function-body lines | 318,259 |
| Safe function-body lines | 16,625 |
| `unsafe` function-body lines | 301,634 |
| `unsafe` regions | 7,388 |
| Regions without a `SAFETY:` comment | 6,425 |
| Modules | 324 |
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
| foreign call | 5 | 0 | A region in a handwritten module that names a function or static of an `extern` block, or a `libc::` item. |
| CPU feature dispatch | 17 | 17 | A region in a translated RTCD unit (`libaom/**/*_rtcd.rs`) or in the CPU detection (`simd/aom_ports/`). |
| SIMD kernel | 2,796 | 2,794 | Any other region below `simd/`: the intrinsics kernels, which keep the raw-pointer signatures of the original. Not reviewed. |
| translated C | 4,570 | 3,614 | Any other region below `libaom/`: the owned translation of the C sources, raw pointers and C calling conventions throughout. Not reviewed. |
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
| `libaom/aom_dsp/avg.rs` | `fn aom_minmax_8x8_c` | translated C | caller guarantees `s` and `d` point to 8 readable rows of 8 `u8` samples at strides `p` and `dp`, and `min`/`max` are valid for writes. |
| `libaom/aom_dsp/avg.rs` | `fn aom_avg_4x4_c` | translated C | caller guarantees `s` points to 4 readable rows of 4 `u8` samples at stride `p`. |
| `libaom/aom_dsp/avg.rs` | `fn aom_avg_8x8_c` | translated C | caller guarantees `s` points to 8 readable rows of 8 `u8` samples at stride `p`. |
| `libaom/aom_dsp/avg.rs` | `fn aom_avg_8x8_quad_c` | translated C | caller guarantees `s` covers the 16x16 region at `(x16_idx, y16_idx)` with stride `p`, and `avg` points to 4 writable (possibly uninitialized) `i32` slots. |
| `libaom/aom_dsp/avg.rs` | `fn aom_highbd_avg_8x8_c` | translated C | caller guarantees `s8` is a `CONVERT_TO_BYTEPTR`-encoded pointer to 8 readable rows of 8 `u16` samples at stride `p`. |
| `libaom/aom_dsp/avg.rs` | `fn aom_highbd_avg_4x4_c` | translated C | caller guarantees `s8` is a `CONVERT_TO_BYTEPTR`-encoded pointer to 4 readable rows of 4 `u16` samples at stride `p`. |
| `libaom/aom_dsp/avg.rs` | `fn aom_highbd_minmax_8x8_c` | translated C | caller guarantees `s8` and `d8` are `CONVERT_TO_BYTEPTR`-encoded pointers to 8 readable rows of 8 `u16` samples at strides `p` and `dp`, and `min`/`max` are valid for writes. |
| `libaom/aom_dsp/avg.rs` | `fn aom_hadamard_4x4_c` | translated C | caller guarantees `src_diff` points to 4 readable rows of 4 `i16` values at `src_stride`, and `coeff` points to 16 writable (possibly uninitialized) `tran_low_t` values not aliasing `src_diff`. |
| `libaom/aom_dsp/avg.rs` | `fn aom_hadamard_8x8_c` | translated C | caller guarantees `src_diff` points to 8 readable rows of 8 `i16` values at `src_stride`, and `coeff` points to 64 writable (possibly uninitialized) `tran_low_t` values not aliasing `src_diff`. |
| `libaom/aom_dsp/avg.rs` | `fn aom_hadamard_lp_8x8_c` | translated C | caller guarantees `src_diff` points to 8 readable rows of 8 `i16` values at `src_stride`, and `coeff` points to 64 writable (possibly uninitialized) `i16` values not aliasing `src_diff`. |
| `libaom/aom_dsp/avg.rs` | `fn aom_hadamard_lp_8x8_dual_c` | translated C | caller guarantees `src_diff` points to 8 readable rows of 16 `i16` values at `src_stride`, and `coeff` points to 128 writable (possibly uninitialized) `i16` values not aliasing `src_diff`. |
| `libaom/aom_dsp/avg.rs` | `fn aom_hadamard_16x16_c` | translated C | caller guarantees `src_diff` points to 16 readable rows of 16 `i16` values at `src_stride`, and `coeff` points to 256 writable (possibly uninitialized) `tran_low_t` values not aliasing `src_diff`. |
| `libaom/aom_dsp/avg.rs` | `fn aom_hadamard_lp_16x16_c` | translated C | caller guarantees `src_diff` points to 16 readable rows of 16 `i16` values at `src_stride`, and `coeff` points to 256 writable (possibly uninitialized) `i16` values not aliasing `src_diff`. |
| `libaom/aom_dsp/avg.rs` | `fn aom_hadamard_32x32_c` | translated C | caller guarantees `src_diff` points to 32 readable rows of 32 `i16` values at `src_stride`, and `coeff` points to 1024 writable (possibly uninitialized) `tran_low_t` values not aliasing `src_diff`. |
| `libaom/aom_dsp/avg.rs` | `fn aom_highbd_hadamard_8x8_c` | translated C | caller guarantees `src_diff` points to 8 readable rows of 8 `i16` values at `src_stride`, and `coeff` points to 64 writable (possibly uninitialized) `tran_low_t` values not aliasing `src_diff`. |
| `libaom/aom_dsp/avg.rs` | `fn aom_highbd_hadamard_16x16_c` | translated C | caller guarantees `src_diff` points to 16 readable rows of 16 `i16` values at `src_stride`, and `coeff` points to 256 writable (possibly uninitialized) `tran_low_t` values not aliasing `src_diff`. |
| `libaom/aom_dsp/avg.rs` | `fn aom_highbd_hadamard_32x32_c` | translated C | caller guarantees `src_diff` points to 32 readable rows of 32 `i16` values at `src_stride`, and `coeff` points to 1024 writable (possibly uninitialized) `tran_low_t` values not aliasing `src_diff`. |
| `libaom/aom_dsp/avg.rs` | `fn aom_satd_c` | translated C | caller guarantees that when `length > 0`, `coeff` points to `length` readable `tran_low_t` values. |
| `libaom/aom_dsp/avg.rs` | `fn aom_satd_lp_c` | translated C | caller guarantees that when `length > 0`, `coeff` points to `length` readable `i16` values. |
| `libaom/aom_dsp/avg.rs` | `fn aom_int_pro_row_c` | translated C | caller guarantees `height >= 2`, and when `width > 0`, `hbuf` points to `width` writable (possibly uninitialized) `i16` entries and `ref_0` points to `height` readable rows of `width` `u8` samples at `ref_stride`, not aliasing `hbuf`. |
| `libaom/aom_dsp/avg.rs` | `fn aom_int_pro_col_c` | translated C | caller guarantees that when `height > 0`, `vbuf` points to `height` writable (possibly uninitialized) `i16` entries and, when `width > 0`, `ref_0` points to `height` readable rows of `width` `u8` samples at `ref_stride`, not aliasing `vbuf`. |
| `libaom/aom_dsp/avg.rs` | `fn aom_vector_var_c` | translated C | caller guarantees `bwl >= 0` and `ref_0` and `src` each point to `4 << bwl` readable `i16` values. |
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
| `libaom/aom_dsp/blk_sse_sum.rs` | `fn aom_get_blk_sse_sum_c` | translated C | caller guarantees `x_sum` and `x2_sum` are valid for writes (they may be uninitialized) and, when `bw > 0 && bh > 0`, `data` points to `bh` readable rows of `bw` `i16` values at `stride`. |
| `libaom/aom_dsp/fwd_txfm.rs` | `fn aom_fdct4x4_c` | translated C | caller guarantees `input` points to 4 readable rows of 4 `i16` values at `stride`, and `output` points to 16 writable (possibly uninitialized) `tran_low_t` entries not aliasing `input`. |
| `libaom/aom_dsp/fwd_txfm.rs` | `fn aom_fdct4x4_lp_c` | translated C | caller guarantees `input` points to 4 readable rows of 4 `i16` values at `stride`, and `output` points to 16 writable (possibly uninitialized) `i16` entries not aliasing `input`. |
| `libaom/aom_dsp/intrapred.rs` | `fn fill_raw` | translated C | caller guarantees `dst` is properly aligned for `T` and points to `H` writable (possibly uninitialized) rows of `W` elements separated by `stride` elements. |
| `libaom/aom_dsp/intrapred.rs` | `fn v_raw` | translated C | caller guarantees `dst` and `above` are properly aligned for `T`, `dst` points to `H` writable (possibly uninitialized) rows of `W` elements at `stride`, `above` points to `W` initialized readable elements, and `dst` does not alias `above`. |
| `libaom/aom_dsp/intrapred.rs` | `fn h_raw` | translated C | caller guarantees `dst` and `left` are properly aligned for `T`, `dst` points to `H` writable (possibly uninitialized) rows of `W` elements at `stride`, `left` points to `H` initialized readable elements, and `dst` does not alias `left`. |
| `libaom/aom_dsp/intrapred.rs` | `fn paeth_raw` | translated C | caller guarantees `dst`, `above`, and `left` are properly aligned for `T`, `dst` points to `H` writable (possibly uninitialized) rows of `W` elements at `stride`, `above` points to `W` initialized readable elements with `above.offset(-1)` also initialized and readable, `left` points to `H` initialized readable elements, and `dst` does not alias `above` or `left`. |
| `libaom/aom_dsp/intrapred.rs` | `fn smooth_raw` | translated C | caller guarantees `dst`, `above`, and `left` are properly aligned for `T`, `dst` points to `H` writable (possibly uninitialized) rows of `W` elements at `stride`, `above` points to `W` initialized readable elements, `left` points to `H` initialized readable elements, and `dst` does not alias `above` or `left`. |
| `libaom/aom_dsp/intrapred.rs` | `fn smooth_v_raw` | translated C | caller guarantees `dst`, `above`, and `left` are properly aligned for `T`, `dst` points to `H` writable (possibly uninitialized) rows of `W` elements at `stride`, `above` points to `W` initialized readable elements, `left.add(H - 1)` is initialized and readable, and `dst` does not alias `above` or `left`. |
| `libaom/aom_dsp/intrapred.rs` | `fn smooth_h_raw` | translated C | caller guarantees `dst`, `above`, and `left` are properly aligned for `T`, `dst` points to `H` writable (possibly uninitialized) rows of `W` elements at `stride`, `above.add(W - 1)` is initialized and readable, `left` points to `H` initialized readable elements, and `dst` does not alias `above` or `left`. |
| `libaom/aom_dsp/intrapred.rs` | `fn dc_left_raw` | translated C | caller guarantees `dst` and `left` are properly aligned for `T`, `dst` points to `H` writable (possibly uninitialized) rows of `W` elements at `stride`, `left` points to `H` initialized readable elements, and `dst` does not alias `left`. |
| `libaom/aom_dsp/intrapred.rs` | `fn dc_top_raw` | translated C | caller guarantees `dst` and `above` are properly aligned for `T`, `dst` points to `H` writable (possibly uninitialized) rows of `W` elements at `stride`, `above` points to `W` initialized readable elements, and `dst` does not alias `above`. |
| `libaom/aom_dsp/intrapred.rs` | `fn dc_raw` | translated C | caller guarantees `dst`, `above`, and `left` are properly aligned for `T`, `dst` points to `H` writable (possibly uninitialized) rows of `W` elements at `stride`, `above` points to `W` initialized readable elements, `left` points to `H` initialized readable elements, and `dst` does not alias `above` or `left`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_v_predictor_4x4_c` | translated C | caller guarantees `dst` has 4 writable rows of 4 `u8` at `stride` and `above` has 4 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_v_predictor_4x8_c` | translated C | caller guarantees `dst` has 8 writable rows of 4 `u8` at `stride` and `above` has 4 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_v_predictor_4x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 4 `u8` at `stride` and `above` has 4 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_v_predictor_8x4_c` | translated C | caller guarantees `dst` has 4 writable rows of 8 `u8` at `stride` and `above` has 8 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_v_predictor_8x8_c` | translated C | caller guarantees `dst` has 8 writable rows of 8 `u8` at `stride` and `above` has 8 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_v_predictor_8x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 8 `u8` at `stride` and `above` has 8 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_v_predictor_8x32_c` | translated C | caller guarantees `dst` has 32 writable rows of 8 `u8` at `stride` and `above` has 8 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_v_predictor_16x4_c` | translated C | caller guarantees `dst` has 4 writable rows of 16 `u8` at `stride` and `above` has 16 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_v_predictor_16x8_c` | translated C | caller guarantees `dst` has 8 writable rows of 16 `u8` at `stride` and `above` has 16 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_v_predictor_16x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 16 `u8` at `stride` and `above` has 16 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_v_predictor_16x32_c` | translated C | caller guarantees `dst` has 32 writable rows of 16 `u8` at `stride` and `above` has 16 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_v_predictor_16x64_c` | translated C | caller guarantees `dst` has 64 writable rows of 16 `u8` at `stride` and `above` has 16 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_v_predictor_32x8_c` | translated C | caller guarantees `dst` has 8 writable rows of 32 `u8` at `stride` and `above` has 32 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_v_predictor_32x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 32 `u8` at `stride` and `above` has 32 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_v_predictor_32x32_c` | translated C | caller guarantees `dst` has 32 writable rows of 32 `u8` at `stride` and `above` has 32 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_v_predictor_32x64_c` | translated C | caller guarantees `dst` has 64 writable rows of 32 `u8` at `stride` and `above` has 32 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_v_predictor_64x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 64 `u8` at `stride` and `above` has 64 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_v_predictor_64x32_c` | translated C | caller guarantees `dst` has 32 writable rows of 64 `u8` at `stride` and `above` has 64 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_v_predictor_64x64_c` | translated C | caller guarantees `dst` has 64 writable rows of 64 `u8` at `stride` and `above` has 64 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_v_predictor_4x4_c` | translated C | caller guarantees aligned pointers where `dst` has 4 writable rows of 4 `u16` at `stride` and `above` has 4 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_v_predictor_4x8_c` | translated C | caller guarantees aligned pointers where `dst` has 8 writable rows of 4 `u16` at `stride` and `above` has 4 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_v_predictor_4x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 4 `u16` at `stride` and `above` has 4 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_v_predictor_8x4_c` | translated C | caller guarantees aligned pointers where `dst` has 4 writable rows of 8 `u16` at `stride` and `above` has 8 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_v_predictor_8x8_c` | translated C | caller guarantees aligned pointers where `dst` has 8 writable rows of 8 `u16` at `stride` and `above` has 8 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_v_predictor_8x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 8 `u16` at `stride` and `above` has 8 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_v_predictor_8x32_c` | translated C | caller guarantees aligned pointers where `dst` has 32 writable rows of 8 `u16` at `stride` and `above` has 8 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_v_predictor_16x4_c` | translated C | caller guarantees aligned pointers where `dst` has 4 writable rows of 16 `u16` at `stride` and `above` has 16 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_v_predictor_16x8_c` | translated C | caller guarantees aligned pointers where `dst` has 8 writable rows of 16 `u16` at `stride` and `above` has 16 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_v_predictor_16x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 16 `u16` at `stride` and `above` has 16 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_v_predictor_16x32_c` | translated C | caller guarantees aligned pointers where `dst` has 32 writable rows of 16 `u16` at `stride` and `above` has 16 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_v_predictor_16x64_c` | translated C | caller guarantees aligned pointers where `dst` has 64 writable rows of 16 `u16` at `stride` and `above` has 16 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_v_predictor_32x8_c` | translated C | caller guarantees aligned pointers where `dst` has 8 writable rows of 32 `u16` at `stride` and `above` has 32 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_v_predictor_32x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 32 `u16` at `stride` and `above` has 32 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_v_predictor_32x32_c` | translated C | caller guarantees aligned pointers where `dst` has 32 writable rows of 32 `u16` at `stride` and `above` has 32 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_v_predictor_32x64_c` | translated C | caller guarantees aligned pointers where `dst` has 64 writable rows of 32 `u16` at `stride` and `above` has 32 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_v_predictor_64x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 64 `u16` at `stride` and `above` has 64 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_v_predictor_64x32_c` | translated C | caller guarantees aligned pointers where `dst` has 32 writable rows of 64 `u16` at `stride` and `above` has 64 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_v_predictor_64x64_c` | translated C | caller guarantees aligned pointers where `dst` has 64 writable rows of 64 `u16` at `stride` and `above` has 64 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_h_predictor_4x4_c` | translated C | caller guarantees `dst` has 4 writable rows of 4 `u8` at `stride` and `left` has 4 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_h_predictor_4x8_c` | translated C | caller guarantees `dst` has 8 writable rows of 4 `u8` at `stride` and `left` has 8 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_h_predictor_4x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 4 `u8` at `stride` and `left` has 16 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_h_predictor_8x4_c` | translated C | caller guarantees `dst` has 4 writable rows of 8 `u8` at `stride` and `left` has 4 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_h_predictor_8x8_c` | translated C | caller guarantees `dst` has 8 writable rows of 8 `u8` at `stride` and `left` has 8 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_h_predictor_8x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 8 `u8` at `stride` and `left` has 16 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_h_predictor_8x32_c` | translated C | caller guarantees `dst` has 32 writable rows of 8 `u8` at `stride` and `left` has 32 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_h_predictor_16x4_c` | translated C | caller guarantees `dst` has 4 writable rows of 16 `u8` at `stride` and `left` has 4 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_h_predictor_16x8_c` | translated C | caller guarantees `dst` has 8 writable rows of 16 `u8` at `stride` and `left` has 8 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_h_predictor_16x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 16 `u8` at `stride` and `left` has 16 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_h_predictor_16x32_c` | translated C | caller guarantees `dst` has 32 writable rows of 16 `u8` at `stride` and `left` has 32 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_h_predictor_16x64_c` | translated C | caller guarantees `dst` has 64 writable rows of 16 `u8` at `stride` and `left` has 64 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_h_predictor_32x8_c` | translated C | caller guarantees `dst` has 8 writable rows of 32 `u8` at `stride` and `left` has 8 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_h_predictor_32x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 32 `u8` at `stride` and `left` has 16 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_h_predictor_32x32_c` | translated C | caller guarantees `dst` has 32 writable rows of 32 `u8` at `stride` and `left` has 32 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_h_predictor_32x64_c` | translated C | caller guarantees `dst` has 64 writable rows of 32 `u8` at `stride` and `left` has 64 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_h_predictor_64x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 64 `u8` at `stride` and `left` has 16 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_h_predictor_64x32_c` | translated C | caller guarantees `dst` has 32 writable rows of 64 `u8` at `stride` and `left` has 32 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_h_predictor_64x64_c` | translated C | caller guarantees `dst` has 64 writable rows of 64 `u8` at `stride` and `left` has 64 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_h_predictor_4x4_c` | translated C | caller guarantees aligned pointers where `dst` has 4 writable rows of 4 `u16` at `stride` and `left` has 4 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_h_predictor_4x8_c` | translated C | caller guarantees aligned pointers where `dst` has 8 writable rows of 4 `u16` at `stride` and `left` has 8 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_h_predictor_4x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 4 `u16` at `stride` and `left` has 16 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_h_predictor_8x4_c` | translated C | caller guarantees aligned pointers where `dst` has 4 writable rows of 8 `u16` at `stride` and `left` has 4 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_h_predictor_8x8_c` | translated C | caller guarantees aligned pointers where `dst` has 8 writable rows of 8 `u16` at `stride` and `left` has 8 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_h_predictor_8x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 8 `u16` at `stride` and `left` has 16 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_h_predictor_8x32_c` | translated C | caller guarantees aligned pointers where `dst` has 32 writable rows of 8 `u16` at `stride` and `left` has 32 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_h_predictor_16x4_c` | translated C | caller guarantees aligned pointers where `dst` has 4 writable rows of 16 `u16` at `stride` and `left` has 4 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_h_predictor_16x8_c` | translated C | caller guarantees aligned pointers where `dst` has 8 writable rows of 16 `u16` at `stride` and `left` has 8 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_h_predictor_16x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 16 `u16` at `stride` and `left` has 16 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_h_predictor_16x32_c` | translated C | caller guarantees aligned pointers where `dst` has 32 writable rows of 16 `u16` at `stride` and `left` has 32 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_h_predictor_16x64_c` | translated C | caller guarantees aligned pointers where `dst` has 64 writable rows of 16 `u16` at `stride` and `left` has 64 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_h_predictor_32x8_c` | translated C | caller guarantees aligned pointers where `dst` has 8 writable rows of 32 `u16` at `stride` and `left` has 8 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_h_predictor_32x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 32 `u16` at `stride` and `left` has 16 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_h_predictor_32x32_c` | translated C | caller guarantees aligned pointers where `dst` has 32 writable rows of 32 `u16` at `stride` and `left` has 32 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_h_predictor_32x64_c` | translated C | caller guarantees aligned pointers where `dst` has 64 writable rows of 32 `u16` at `stride` and `left` has 64 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_h_predictor_64x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 64 `u16` at `stride` and `left` has 16 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_h_predictor_64x32_c` | translated C | caller guarantees aligned pointers where `dst` has 32 writable rows of 64 `u16` at `stride` and `left` has 32 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_h_predictor_64x64_c` | translated C | caller guarantees aligned pointers where `dst` has 64 writable rows of 64 `u16` at `stride` and `left` has 64 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_predictor_4x4_c` | translated C | caller guarantees `dst` has 4 writable rows of 4 `u8` at `stride`, `above` has 4 and `left` has 4 initialized readable `u8`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_predictor_4x8_c` | translated C | caller guarantees `dst` has 8 writable rows of 4 `u8` at `stride`, `above` has 4 and `left` has 8 initialized readable `u8`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_predictor_4x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 4 `u8` at `stride`, `above` has 4 and `left` has 16 initialized readable `u8`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_predictor_8x4_c` | translated C | caller guarantees `dst` has 4 writable rows of 8 `u8` at `stride`, `above` has 8 and `left` has 4 initialized readable `u8`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_predictor_8x8_c` | translated C | caller guarantees `dst` has 8 writable rows of 8 `u8` at `stride`, `above` has 8 and `left` has 8 initialized readable `u8`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_predictor_8x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 8 `u8` at `stride`, `above` has 8 and `left` has 16 initialized readable `u8`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_predictor_8x32_c` | translated C | caller guarantees `dst` has 32 writable rows of 8 `u8` at `stride`, `above` has 8 and `left` has 32 initialized readable `u8`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_predictor_16x4_c` | translated C | caller guarantees `dst` has 4 writable rows of 16 `u8` at `stride`, `above` has 16 and `left` has 4 initialized readable `u8`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_predictor_16x8_c` | translated C | caller guarantees `dst` has 8 writable rows of 16 `u8` at `stride`, `above` has 16 and `left` has 8 initialized readable `u8`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_predictor_16x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 16 `u8` at `stride`, `above` has 16 and `left` has 16 initialized readable `u8`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_predictor_16x32_c` | translated C | caller guarantees `dst` has 32 writable rows of 16 `u8` at `stride`, `above` has 16 and `left` has 32 initialized readable `u8`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_predictor_16x64_c` | translated C | caller guarantees `dst` has 64 writable rows of 16 `u8` at `stride`, `above` has 16 and `left` has 64 initialized readable `u8`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_predictor_32x8_c` | translated C | caller guarantees `dst` has 8 writable rows of 32 `u8` at `stride`, `above` has 32 and `left` has 8 initialized readable `u8`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_predictor_32x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 32 `u8` at `stride`, `above` has 32 and `left` has 16 initialized readable `u8`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_predictor_32x32_c` | translated C | caller guarantees `dst` has 32 writable rows of 32 `u8` at `stride`, `above` has 32 and `left` has 32 initialized readable `u8`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_predictor_32x64_c` | translated C | caller guarantees `dst` has 64 writable rows of 32 `u8` at `stride`, `above` has 32 and `left` has 64 initialized readable `u8`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_predictor_64x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 64 `u8` at `stride`, `above` has 64 and `left` has 16 initialized readable `u8`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_predictor_64x32_c` | translated C | caller guarantees `dst` has 32 writable rows of 64 `u8` at `stride`, `above` has 64 and `left` has 32 initialized readable `u8`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_predictor_64x64_c` | translated C | caller guarantees `dst` has 64 writable rows of 64 `u8` at `stride`, `above` has 64 and `left` has 64 initialized readable `u8`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_predictor_4x4_c` | translated C | caller guarantees aligned pointers where `dst` has 4 writable rows of 4 `u16` at `stride`, `above` has 4 and `left` has 4 initialized readable `u16`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_predictor_4x8_c` | translated C | caller guarantees aligned pointers where `dst` has 8 writable rows of 4 `u16` at `stride`, `above` has 4 and `left` has 8 initialized readable `u16`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_predictor_4x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 4 `u16` at `stride`, `above` has 4 and `left` has 16 initialized readable `u16`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_predictor_8x4_c` | translated C | caller guarantees aligned pointers where `dst` has 4 writable rows of 8 `u16` at `stride`, `above` has 8 and `left` has 4 initialized readable `u16`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_predictor_8x8_c` | translated C | caller guarantees aligned pointers where `dst` has 8 writable rows of 8 `u16` at `stride`, `above` has 8 and `left` has 8 initialized readable `u16`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_predictor_8x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 8 `u16` at `stride`, `above` has 8 and `left` has 16 initialized readable `u16`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_predictor_8x32_c` | translated C | caller guarantees aligned pointers where `dst` has 32 writable rows of 8 `u16` at `stride`, `above` has 8 and `left` has 32 initialized readable `u16`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_predictor_16x4_c` | translated C | caller guarantees aligned pointers where `dst` has 4 writable rows of 16 `u16` at `stride`, `above` has 16 and `left` has 4 initialized readable `u16`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_predictor_16x8_c` | translated C | caller guarantees aligned pointers where `dst` has 8 writable rows of 16 `u16` at `stride`, `above` has 16 and `left` has 8 initialized readable `u16`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_predictor_16x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 16 `u16` at `stride`, `above` has 16 and `left` has 16 initialized readable `u16`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_predictor_16x32_c` | translated C | caller guarantees aligned pointers where `dst` has 32 writable rows of 16 `u16` at `stride`, `above` has 16 and `left` has 32 initialized readable `u16`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_predictor_16x64_c` | translated C | caller guarantees aligned pointers where `dst` has 64 writable rows of 16 `u16` at `stride`, `above` has 16 and `left` has 64 initialized readable `u16`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_predictor_32x8_c` | translated C | caller guarantees aligned pointers where `dst` has 8 writable rows of 32 `u16` at `stride`, `above` has 32 and `left` has 8 initialized readable `u16`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_predictor_32x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 32 `u16` at `stride`, `above` has 32 and `left` has 16 initialized readable `u16`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_predictor_32x32_c` | translated C | caller guarantees aligned pointers where `dst` has 32 writable rows of 32 `u16` at `stride`, `above` has 32 and `left` has 32 initialized readable `u16`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_predictor_32x64_c` | translated C | caller guarantees aligned pointers where `dst` has 64 writable rows of 32 `u16` at `stride`, `above` has 32 and `left` has 64 initialized readable `u16`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_predictor_64x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 64 `u16` at `stride`, `above` has 64 and `left` has 16 initialized readable `u16`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_predictor_64x32_c` | translated C | caller guarantees aligned pointers where `dst` has 32 writable rows of 64 `u16` at `stride`, `above` has 64 and `left` has 32 initialized readable `u16`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_predictor_64x64_c` | translated C | caller guarantees aligned pointers where `dst` has 64 writable rows of 64 `u16` at `stride`, `above` has 64 and `left` has 64 initialized readable `u16`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_v_predictor_4x4_c` | translated C | caller guarantees `dst` has 4 writable rows of 4 `u8` at `stride`, `above` has 4 initialized readable `u8`, `left.add(3)` is initialized and readable, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_v_predictor_4x8_c` | translated C | caller guarantees `dst` has 8 writable rows of 4 `u8` at `stride`, `above` has 4 initialized readable `u8`, `left.add(7)` is initialized and readable, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_v_predictor_4x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 4 `u8` at `stride`, `above` has 4 initialized readable `u8`, `left.add(15)` is initialized and readable, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_v_predictor_8x4_c` | translated C | caller guarantees `dst` has 4 writable rows of 8 `u8` at `stride`, `above` has 8 initialized readable `u8`, `left.add(3)` is initialized and readable, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_v_predictor_8x8_c` | translated C | caller guarantees `dst` has 8 writable rows of 8 `u8` at `stride`, `above` has 8 initialized readable `u8`, `left.add(7)` is initialized and readable, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_v_predictor_8x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 8 `u8` at `stride`, `above` has 8 initialized readable `u8`, `left.add(15)` is initialized and readable, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_v_predictor_8x32_c` | translated C | caller guarantees `dst` has 32 writable rows of 8 `u8` at `stride`, `above` has 8 initialized readable `u8`, `left.add(31)` is initialized and readable, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_v_predictor_16x4_c` | translated C | caller guarantees `dst` has 4 writable rows of 16 `u8` at `stride`, `above` has 16 initialized readable `u8`, `left.add(3)` is initialized and readable, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_v_predictor_16x8_c` | translated C | caller guarantees `dst` has 8 writable rows of 16 `u8` at `stride`, `above` has 16 initialized readable `u8`, `left.add(7)` is initialized and readable, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_v_predictor_16x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 16 `u8` at `stride`, `above` has 16 initialized readable `u8`, `left.add(15)` is initialized and readable, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_v_predictor_16x32_c` | translated C | caller guarantees `dst` has 32 writable rows of 16 `u8` at `stride`, `above` has 16 initialized readable `u8`, `left.add(31)` is initialized and readable, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_v_predictor_16x64_c` | translated C | caller guarantees `dst` has 64 writable rows of 16 `u8` at `stride`, `above` has 16 initialized readable `u8`, `left.add(63)` is initialized and readable, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_v_predictor_32x8_c` | translated C | caller guarantees `dst` has 8 writable rows of 32 `u8` at `stride`, `above` has 32 initialized readable `u8`, `left.add(7)` is initialized and readable, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_v_predictor_32x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 32 `u8` at `stride`, `above` has 32 initialized readable `u8`, `left.add(15)` is initialized and readable, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_v_predictor_32x32_c` | translated C | caller guarantees `dst` has 32 writable rows of 32 `u8` at `stride`, `above` has 32 initialized readable `u8`, `left.add(31)` is initialized and readable, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_v_predictor_32x64_c` | translated C | caller guarantees `dst` has 64 writable rows of 32 `u8` at `stride`, `above` has 32 initialized readable `u8`, `left.add(63)` is initialized and readable, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_v_predictor_64x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 64 `u8` at `stride`, `above` has 64 initialized readable `u8`, `left.add(15)` is initialized and readable, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_v_predictor_64x32_c` | translated C | caller guarantees `dst` has 32 writable rows of 64 `u8` at `stride`, `above` has 64 initialized readable `u8`, `left.add(31)` is initialized and readable, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_v_predictor_64x64_c` | translated C | caller guarantees `dst` has 64 writable rows of 64 `u8` at `stride`, `above` has 64 initialized readable `u8`, `left.add(63)` is initialized and readable, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_v_predictor_4x4_c` | translated C | caller guarantees aligned pointers where `dst` has 4 writable rows of 4 `u16` at `stride`, `above` has 4 initialized readable `u16`, `left.add(3)` is initialized and readable, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_v_predictor_4x8_c` | translated C | caller guarantees aligned pointers where `dst` has 8 writable rows of 4 `u16` at `stride`, `above` has 4 initialized readable `u16`, `left.add(7)` is initialized and readable, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_v_predictor_4x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 4 `u16` at `stride`, `above` has 4 initialized readable `u16`, `left.add(15)` is initialized and readable, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_v_predictor_8x4_c` | translated C | caller guarantees aligned pointers where `dst` has 4 writable rows of 8 `u16` at `stride`, `above` has 8 initialized readable `u16`, `left.add(3)` is initialized and readable, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_v_predictor_8x8_c` | translated C | caller guarantees aligned pointers where `dst` has 8 writable rows of 8 `u16` at `stride`, `above` has 8 initialized readable `u16`, `left.add(7)` is initialized and readable, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_v_predictor_8x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 8 `u16` at `stride`, `above` has 8 initialized readable `u16`, `left.add(15)` is initialized and readable, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_v_predictor_8x32_c` | translated C | caller guarantees aligned pointers where `dst` has 32 writable rows of 8 `u16` at `stride`, `above` has 8 initialized readable `u16`, `left.add(31)` is initialized and readable, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_v_predictor_16x4_c` | translated C | caller guarantees aligned pointers where `dst` has 4 writable rows of 16 `u16` at `stride`, `above` has 16 initialized readable `u16`, `left.add(3)` is initialized and readable, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_v_predictor_16x8_c` | translated C | caller guarantees aligned pointers where `dst` has 8 writable rows of 16 `u16` at `stride`, `above` has 16 initialized readable `u16`, `left.add(7)` is initialized and readable, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_v_predictor_16x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 16 `u16` at `stride`, `above` has 16 initialized readable `u16`, `left.add(15)` is initialized and readable, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_v_predictor_16x32_c` | translated C | caller guarantees aligned pointers where `dst` has 32 writable rows of 16 `u16` at `stride`, `above` has 16 initialized readable `u16`, `left.add(31)` is initialized and readable, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_v_predictor_16x64_c` | translated C | caller guarantees aligned pointers where `dst` has 64 writable rows of 16 `u16` at `stride`, `above` has 16 initialized readable `u16`, `left.add(63)` is initialized and readable, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_v_predictor_32x8_c` | translated C | caller guarantees aligned pointers where `dst` has 8 writable rows of 32 `u16` at `stride`, `above` has 32 initialized readable `u16`, `left.add(7)` is initialized and readable, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_v_predictor_32x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 32 `u16` at `stride`, `above` has 32 initialized readable `u16`, `left.add(15)` is initialized and readable, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_v_predictor_32x32_c` | translated C | caller guarantees aligned pointers where `dst` has 32 writable rows of 32 `u16` at `stride`, `above` has 32 initialized readable `u16`, `left.add(31)` is initialized and readable, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_v_predictor_32x64_c` | translated C | caller guarantees aligned pointers where `dst` has 64 writable rows of 32 `u16` at `stride`, `above` has 32 initialized readable `u16`, `left.add(63)` is initialized and readable, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_v_predictor_64x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 64 `u16` at `stride`, `above` has 64 initialized readable `u16`, `left.add(15)` is initialized and readable, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_v_predictor_64x32_c` | translated C | caller guarantees aligned pointers where `dst` has 32 writable rows of 64 `u16` at `stride`, `above` has 64 initialized readable `u16`, `left.add(31)` is initialized and readable, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_v_predictor_64x64_c` | translated C | caller guarantees aligned pointers where `dst` has 64 writable rows of 64 `u16` at `stride`, `above` has 64 initialized readable `u16`, `left.add(63)` is initialized and readable, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_h_predictor_4x4_c` | translated C | caller guarantees `dst` has 4 writable rows of 4 `u8` at `stride`, `above.add(3)` is initialized and readable, `left` has 4 initialized readable `u8`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_h_predictor_4x8_c` | translated C | caller guarantees `dst` has 8 writable rows of 4 `u8` at `stride`, `above.add(3)` is initialized and readable, `left` has 8 initialized readable `u8`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_h_predictor_4x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 4 `u8` at `stride`, `above.add(3)` is initialized and readable, `left` has 16 initialized readable `u8`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_h_predictor_8x4_c` | translated C | caller guarantees `dst` has 4 writable rows of 8 `u8` at `stride`, `above.add(7)` is initialized and readable, `left` has 4 initialized readable `u8`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_h_predictor_8x8_c` | translated C | caller guarantees `dst` has 8 writable rows of 8 `u8` at `stride`, `above.add(7)` is initialized and readable, `left` has 8 initialized readable `u8`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_h_predictor_8x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 8 `u8` at `stride`, `above.add(7)` is initialized and readable, `left` has 16 initialized readable `u8`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_h_predictor_8x32_c` | translated C | caller guarantees `dst` has 32 writable rows of 8 `u8` at `stride`, `above.add(7)` is initialized and readable, `left` has 32 initialized readable `u8`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_h_predictor_16x4_c` | translated C | caller guarantees `dst` has 4 writable rows of 16 `u8` at `stride`, `above.add(15)` is initialized and readable, `left` has 4 initialized readable `u8`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_h_predictor_16x8_c` | translated C | caller guarantees `dst` has 8 writable rows of 16 `u8` at `stride`, `above.add(15)` is initialized and readable, `left` has 8 initialized readable `u8`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_h_predictor_16x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 16 `u8` at `stride`, `above.add(15)` is initialized and readable, `left` has 16 initialized readable `u8`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_h_predictor_16x32_c` | translated C | caller guarantees `dst` has 32 writable rows of 16 `u8` at `stride`, `above.add(15)` is initialized and readable, `left` has 32 initialized readable `u8`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_h_predictor_16x64_c` | translated C | caller guarantees `dst` has 64 writable rows of 16 `u8` at `stride`, `above.add(15)` is initialized and readable, `left` has 64 initialized readable `u8`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_h_predictor_32x8_c` | translated C | caller guarantees `dst` has 8 writable rows of 32 `u8` at `stride`, `above.add(31)` is initialized and readable, `left` has 8 initialized readable `u8`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_h_predictor_32x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 32 `u8` at `stride`, `above.add(31)` is initialized and readable, `left` has 16 initialized readable `u8`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_h_predictor_32x32_c` | translated C | caller guarantees `dst` has 32 writable rows of 32 `u8` at `stride`, `above.add(31)` is initialized and readable, `left` has 32 initialized readable `u8`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_h_predictor_32x64_c` | translated C | caller guarantees `dst` has 64 writable rows of 32 `u8` at `stride`, `above.add(31)` is initialized and readable, `left` has 64 initialized readable `u8`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_h_predictor_64x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 64 `u8` at `stride`, `above.add(63)` is initialized and readable, `left` has 16 initialized readable `u8`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_h_predictor_64x32_c` | translated C | caller guarantees `dst` has 32 writable rows of 64 `u8` at `stride`, `above.add(63)` is initialized and readable, `left` has 32 initialized readable `u8`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_smooth_h_predictor_64x64_c` | translated C | caller guarantees `dst` has 64 writable rows of 64 `u8` at `stride`, `above.add(63)` is initialized and readable, `left` has 64 initialized readable `u8`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_h_predictor_4x4_c` | translated C | caller guarantees aligned pointers where `dst` has 4 writable rows of 4 `u16` at `stride`, `above.add(3)` is initialized and readable, `left` has 4 initialized readable `u16`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_h_predictor_4x8_c` | translated C | caller guarantees aligned pointers where `dst` has 8 writable rows of 4 `u16` at `stride`, `above.add(3)` is initialized and readable, `left` has 8 initialized readable `u16`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_h_predictor_4x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 4 `u16` at `stride`, `above.add(3)` is initialized and readable, `left` has 16 initialized readable `u16`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_h_predictor_8x4_c` | translated C | caller guarantees aligned pointers where `dst` has 4 writable rows of 8 `u16` at `stride`, `above.add(7)` is initialized and readable, `left` has 4 initialized readable `u16`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_h_predictor_8x8_c` | translated C | caller guarantees aligned pointers where `dst` has 8 writable rows of 8 `u16` at `stride`, `above.add(7)` is initialized and readable, `left` has 8 initialized readable `u16`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_h_predictor_8x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 8 `u16` at `stride`, `above.add(7)` is initialized and readable, `left` has 16 initialized readable `u16`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_h_predictor_8x32_c` | translated C | caller guarantees aligned pointers where `dst` has 32 writable rows of 8 `u16` at `stride`, `above.add(7)` is initialized and readable, `left` has 32 initialized readable `u16`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_h_predictor_16x4_c` | translated C | caller guarantees aligned pointers where `dst` has 4 writable rows of 16 `u16` at `stride`, `above.add(15)` is initialized and readable, `left` has 4 initialized readable `u16`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_h_predictor_16x8_c` | translated C | caller guarantees aligned pointers where `dst` has 8 writable rows of 16 `u16` at `stride`, `above.add(15)` is initialized and readable, `left` has 8 initialized readable `u16`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_h_predictor_16x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 16 `u16` at `stride`, `above.add(15)` is initialized and readable, `left` has 16 initialized readable `u16`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_h_predictor_16x32_c` | translated C | caller guarantees aligned pointers where `dst` has 32 writable rows of 16 `u16` at `stride`, `above.add(15)` is initialized and readable, `left` has 32 initialized readable `u16`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_h_predictor_16x64_c` | translated C | caller guarantees aligned pointers where `dst` has 64 writable rows of 16 `u16` at `stride`, `above.add(15)` is initialized and readable, `left` has 64 initialized readable `u16`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_h_predictor_32x8_c` | translated C | caller guarantees aligned pointers where `dst` has 8 writable rows of 32 `u16` at `stride`, `above.add(31)` is initialized and readable, `left` has 8 initialized readable `u16`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_h_predictor_32x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 32 `u16` at `stride`, `above.add(31)` is initialized and readable, `left` has 16 initialized readable `u16`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_h_predictor_32x32_c` | translated C | caller guarantees aligned pointers where `dst` has 32 writable rows of 32 `u16` at `stride`, `above.add(31)` is initialized and readable, `left` has 32 initialized readable `u16`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_h_predictor_32x64_c` | translated C | caller guarantees aligned pointers where `dst` has 64 writable rows of 32 `u16` at `stride`, `above.add(31)` is initialized and readable, `left` has 64 initialized readable `u16`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_h_predictor_64x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 64 `u16` at `stride`, `above.add(63)` is initialized and readable, `left` has 16 initialized readable `u16`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_h_predictor_64x32_c` | translated C | caller guarantees aligned pointers where `dst` has 32 writable rows of 64 `u16` at `stride`, `above.add(63)` is initialized and readable, `left` has 32 initialized readable `u16`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_smooth_h_predictor_64x64_c` | translated C | caller guarantees aligned pointers where `dst` has 64 writable rows of 64 `u16` at `stride`, `above.add(63)` is initialized and readable, `left` has 64 initialized readable `u16`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_paeth_predictor_4x4_c` | translated C | caller guarantees `dst` has 4 writable rows of 4 `u8` at `stride`, `above.offset(-1)..above.add(4)` and `left[..4]` are initialized readable `u8`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_paeth_predictor_4x8_c` | translated C | caller guarantees `dst` has 8 writable rows of 4 `u8` at `stride`, `above.offset(-1)..above.add(4)` and `left[..8]` are initialized readable `u8`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_paeth_predictor_4x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 4 `u8` at `stride`, `above.offset(-1)..above.add(4)` and `left[..16]` are initialized readable `u8`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_paeth_predictor_8x4_c` | translated C | caller guarantees `dst` has 4 writable rows of 8 `u8` at `stride`, `above.offset(-1)..above.add(8)` and `left[..4]` are initialized readable `u8`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_paeth_predictor_8x8_c` | translated C | caller guarantees `dst` has 8 writable rows of 8 `u8` at `stride`, `above.offset(-1)..above.add(8)` and `left[..8]` are initialized readable `u8`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_paeth_predictor_8x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 8 `u8` at `stride`, `above.offset(-1)..above.add(8)` and `left[..16]` are initialized readable `u8`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_paeth_predictor_8x32_c` | translated C | caller guarantees `dst` has 32 writable rows of 8 `u8` at `stride`, `above.offset(-1)..above.add(8)` and `left[..32]` are initialized readable `u8`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_paeth_predictor_16x4_c` | translated C | caller guarantees `dst` has 4 writable rows of 16 `u8` at `stride`, `above.offset(-1)..above.add(16)` and `left[..4]` are initialized readable `u8`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_paeth_predictor_16x8_c` | translated C | caller guarantees `dst` has 8 writable rows of 16 `u8` at `stride`, `above.offset(-1)..above.add(16)` and `left[..8]` are initialized readable `u8`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_paeth_predictor_16x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 16 `u8` at `stride`, `above.offset(-1)..above.add(16)` and `left[..16]` are initialized readable `u8`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_paeth_predictor_16x32_c` | translated C | caller guarantees `dst` has 32 writable rows of 16 `u8` at `stride`, `above.offset(-1)..above.add(16)` and `left[..32]` are initialized readable `u8`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_paeth_predictor_16x64_c` | translated C | caller guarantees `dst` has 64 writable rows of 16 `u8` at `stride`, `above.offset(-1)..above.add(16)` and `left[..64]` are initialized readable `u8`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_paeth_predictor_32x8_c` | translated C | caller guarantees `dst` has 8 writable rows of 32 `u8` at `stride`, `above.offset(-1)..above.add(32)` and `left[..8]` are initialized readable `u8`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_paeth_predictor_32x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 32 `u8` at `stride`, `above.offset(-1)..above.add(32)` and `left[..16]` are initialized readable `u8`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_paeth_predictor_32x32_c` | translated C | caller guarantees `dst` has 32 writable rows of 32 `u8` at `stride`, `above.offset(-1)..above.add(32)` and `left[..32]` are initialized readable `u8`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_paeth_predictor_32x64_c` | translated C | caller guarantees `dst` has 64 writable rows of 32 `u8` at `stride`, `above.offset(-1)..above.add(32)` and `left[..64]` are initialized readable `u8`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_paeth_predictor_64x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 64 `u8` at `stride`, `above.offset(-1)..above.add(64)` and `left[..16]` are initialized readable `u8`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_paeth_predictor_64x32_c` | translated C | caller guarantees `dst` has 32 writable rows of 64 `u8` at `stride`, `above.offset(-1)..above.add(64)` and `left[..32]` are initialized readable `u8`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_paeth_predictor_64x64_c` | translated C | caller guarantees `dst` has 64 writable rows of 64 `u8` at `stride`, `above.offset(-1)..above.add(64)` and `left[..64]` are initialized readable `u8`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_paeth_predictor_4x4_c` | translated C | caller guarantees aligned pointers where `dst` has 4 writable rows of 4 `u16` at `stride`, `above.offset(-1)..above.add(4)` and `left[..4]` are initialized readable `u16`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_paeth_predictor_4x8_c` | translated C | caller guarantees aligned pointers where `dst` has 8 writable rows of 4 `u16` at `stride`, `above.offset(-1)..above.add(4)` and `left[..8]` are initialized readable `u16`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_paeth_predictor_4x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 4 `u16` at `stride`, `above.offset(-1)..above.add(4)` and `left[..16]` are initialized readable `u16`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_paeth_predictor_8x4_c` | translated C | caller guarantees aligned pointers where `dst` has 4 writable rows of 8 `u16` at `stride`, `above.offset(-1)..above.add(8)` and `left[..4]` are initialized readable `u16`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_paeth_predictor_8x8_c` | translated C | caller guarantees aligned pointers where `dst` has 8 writable rows of 8 `u16` at `stride`, `above.offset(-1)..above.add(8)` and `left[..8]` are initialized readable `u16`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_paeth_predictor_8x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 8 `u16` at `stride`, `above.offset(-1)..above.add(8)` and `left[..16]` are initialized readable `u16`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_paeth_predictor_8x32_c` | translated C | caller guarantees aligned pointers where `dst` has 32 writable rows of 8 `u16` at `stride`, `above.offset(-1)..above.add(8)` and `left[..32]` are initialized readable `u16`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_paeth_predictor_16x4_c` | translated C | caller guarantees aligned pointers where `dst` has 4 writable rows of 16 `u16` at `stride`, `above.offset(-1)..above.add(16)` and `left[..4]` are initialized readable `u16`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_paeth_predictor_16x8_c` | translated C | caller guarantees aligned pointers where `dst` has 8 writable rows of 16 `u16` at `stride`, `above.offset(-1)..above.add(16)` and `left[..8]` are initialized readable `u16`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_paeth_predictor_16x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 16 `u16` at `stride`, `above.offset(-1)..above.add(16)` and `left[..16]` are initialized readable `u16`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_paeth_predictor_16x32_c` | translated C | caller guarantees aligned pointers where `dst` has 32 writable rows of 16 `u16` at `stride`, `above.offset(-1)..above.add(16)` and `left[..32]` are initialized readable `u16`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_paeth_predictor_16x64_c` | translated C | caller guarantees aligned pointers where `dst` has 64 writable rows of 16 `u16` at `stride`, `above.offset(-1)..above.add(16)` and `left[..64]` are initialized readable `u16`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_paeth_predictor_32x8_c` | translated C | caller guarantees aligned pointers where `dst` has 8 writable rows of 32 `u16` at `stride`, `above.offset(-1)..above.add(32)` and `left[..8]` are initialized readable `u16`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_paeth_predictor_32x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 32 `u16` at `stride`, `above.offset(-1)..above.add(32)` and `left[..16]` are initialized readable `u16`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_paeth_predictor_32x32_c` | translated C | caller guarantees aligned pointers where `dst` has 32 writable rows of 32 `u16` at `stride`, `above.offset(-1)..above.add(32)` and `left[..32]` are initialized readable `u16`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_paeth_predictor_32x64_c` | translated C | caller guarantees aligned pointers where `dst` has 64 writable rows of 32 `u16` at `stride`, `above.offset(-1)..above.add(32)` and `left[..64]` are initialized readable `u16`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_paeth_predictor_64x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 64 `u16` at `stride`, `above.offset(-1)..above.add(64)` and `left[..16]` are initialized readable `u16`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_paeth_predictor_64x32_c` | translated C | caller guarantees aligned pointers where `dst` has 32 writable rows of 64 `u16` at `stride`, `above.offset(-1)..above.add(64)` and `left[..32]` are initialized readable `u16`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_paeth_predictor_64x64_c` | translated C | caller guarantees aligned pointers where `dst` has 64 writable rows of 64 `u16` at `stride`, `above.offset(-1)..above.add(64)` and `left[..64]` are initialized readable `u16`, and `dst` does not overlap them. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_128_predictor_4x4_c` | translated C | caller guarantees `dst` has 4 writable rows of 4 `u8` at `stride`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_128_predictor_4x8_c` | translated C | caller guarantees `dst` has 8 writable rows of 4 `u8` at `stride`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_128_predictor_4x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 4 `u8` at `stride`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_128_predictor_8x4_c` | translated C | caller guarantees `dst` has 4 writable rows of 8 `u8` at `stride`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_128_predictor_8x8_c` | translated C | caller guarantees `dst` has 8 writable rows of 8 `u8` at `stride`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_128_predictor_8x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 8 `u8` at `stride`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_128_predictor_8x32_c` | translated C | caller guarantees `dst` has 32 writable rows of 8 `u8` at `stride`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_128_predictor_16x4_c` | translated C | caller guarantees `dst` has 4 writable rows of 16 `u8` at `stride`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_128_predictor_16x8_c` | translated C | caller guarantees `dst` has 8 writable rows of 16 `u8` at `stride`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_128_predictor_16x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 16 `u8` at `stride`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_128_predictor_16x32_c` | translated C | caller guarantees `dst` has 32 writable rows of 16 `u8` at `stride`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_128_predictor_16x64_c` | translated C | caller guarantees `dst` has 64 writable rows of 16 `u8` at `stride`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_128_predictor_32x8_c` | translated C | caller guarantees `dst` has 8 writable rows of 32 `u8` at `stride`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_128_predictor_32x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 32 `u8` at `stride`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_128_predictor_32x32_c` | translated C | caller guarantees `dst` has 32 writable rows of 32 `u8` at `stride`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_128_predictor_32x64_c` | translated C | caller guarantees `dst` has 64 writable rows of 32 `u8` at `stride`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_128_predictor_64x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 64 `u8` at `stride`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_128_predictor_64x32_c` | translated C | caller guarantees `dst` has 32 writable rows of 64 `u8` at `stride`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_128_predictor_64x64_c` | translated C | caller guarantees `dst` has 64 writable rows of 64 `u8` at `stride`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_128_predictor_4x4_c` | translated C | caller guarantees aligned pointers where `dst` has 4 writable rows of 4 `u16` at `stride`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_128_predictor_4x8_c` | translated C | caller guarantees aligned pointers where `dst` has 8 writable rows of 4 `u16` at `stride`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_128_predictor_4x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 4 `u16` at `stride`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_128_predictor_8x4_c` | translated C | caller guarantees aligned pointers where `dst` has 4 writable rows of 8 `u16` at `stride`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_128_predictor_8x8_c` | translated C | caller guarantees aligned pointers where `dst` has 8 writable rows of 8 `u16` at `stride`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_128_predictor_8x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 8 `u16` at `stride`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_128_predictor_8x32_c` | translated C | caller guarantees aligned pointers where `dst` has 32 writable rows of 8 `u16` at `stride`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_128_predictor_16x4_c` | translated C | caller guarantees aligned pointers where `dst` has 4 writable rows of 16 `u16` at `stride`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_128_predictor_16x8_c` | translated C | caller guarantees aligned pointers where `dst` has 8 writable rows of 16 `u16` at `stride`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_128_predictor_16x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 16 `u16` at `stride`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_128_predictor_16x32_c` | translated C | caller guarantees aligned pointers where `dst` has 32 writable rows of 16 `u16` at `stride`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_128_predictor_16x64_c` | translated C | caller guarantees aligned pointers where `dst` has 64 writable rows of 16 `u16` at `stride`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_128_predictor_32x8_c` | translated C | caller guarantees aligned pointers where `dst` has 8 writable rows of 32 `u16` at `stride`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_128_predictor_32x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 32 `u16` at `stride`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_128_predictor_32x32_c` | translated C | caller guarantees aligned pointers where `dst` has 32 writable rows of 32 `u16` at `stride`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_128_predictor_32x64_c` | translated C | caller guarantees aligned pointers where `dst` has 64 writable rows of 32 `u16` at `stride`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_128_predictor_64x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 64 `u16` at `stride`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_128_predictor_64x32_c` | translated C | caller guarantees aligned pointers where `dst` has 32 writable rows of 64 `u16` at `stride`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_128_predictor_64x64_c` | translated C | caller guarantees aligned pointers where `dst` has 64 writable rows of 64 `u16` at `stride`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_left_predictor_4x4_c` | translated C | caller guarantees `dst` has 4 writable rows of 4 `u8` at `stride` and `left` has 4 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_left_predictor_4x8_c` | translated C | caller guarantees `dst` has 8 writable rows of 4 `u8` at `stride` and `left` has 8 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_left_predictor_4x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 4 `u8` at `stride` and `left` has 16 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_left_predictor_8x4_c` | translated C | caller guarantees `dst` has 4 writable rows of 8 `u8` at `stride` and `left` has 4 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_left_predictor_8x8_c` | translated C | caller guarantees `dst` has 8 writable rows of 8 `u8` at `stride` and `left` has 8 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_left_predictor_8x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 8 `u8` at `stride` and `left` has 16 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_left_predictor_8x32_c` | translated C | caller guarantees `dst` has 32 writable rows of 8 `u8` at `stride` and `left` has 32 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_left_predictor_16x4_c` | translated C | caller guarantees `dst` has 4 writable rows of 16 `u8` at `stride` and `left` has 4 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_left_predictor_16x8_c` | translated C | caller guarantees `dst` has 8 writable rows of 16 `u8` at `stride` and `left` has 8 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_left_predictor_16x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 16 `u8` at `stride` and `left` has 16 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_left_predictor_16x32_c` | translated C | caller guarantees `dst` has 32 writable rows of 16 `u8` at `stride` and `left` has 32 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_left_predictor_16x64_c` | translated C | caller guarantees `dst` has 64 writable rows of 16 `u8` at `stride` and `left` has 64 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_left_predictor_32x8_c` | translated C | caller guarantees `dst` has 8 writable rows of 32 `u8` at `stride` and `left` has 8 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_left_predictor_32x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 32 `u8` at `stride` and `left` has 16 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_left_predictor_32x32_c` | translated C | caller guarantees `dst` has 32 writable rows of 32 `u8` at `stride` and `left` has 32 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_left_predictor_32x64_c` | translated C | caller guarantees `dst` has 64 writable rows of 32 `u8` at `stride` and `left` has 64 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_left_predictor_64x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 64 `u8` at `stride` and `left` has 16 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_left_predictor_64x32_c` | translated C | caller guarantees `dst` has 32 writable rows of 64 `u8` at `stride` and `left` has 32 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_left_predictor_64x64_c` | translated C | caller guarantees `dst` has 64 writable rows of 64 `u8` at `stride` and `left` has 64 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_left_predictor_4x4_c` | translated C | caller guarantees aligned pointers where `dst` has 4 writable rows of 4 `u16` at `stride` and `left` has 4 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_left_predictor_4x8_c` | translated C | caller guarantees aligned pointers where `dst` has 8 writable rows of 4 `u16` at `stride` and `left` has 8 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_left_predictor_4x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 4 `u16` at `stride` and `left` has 16 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_left_predictor_8x4_c` | translated C | caller guarantees aligned pointers where `dst` has 4 writable rows of 8 `u16` at `stride` and `left` has 4 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_left_predictor_8x8_c` | translated C | caller guarantees aligned pointers where `dst` has 8 writable rows of 8 `u16` at `stride` and `left` has 8 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_left_predictor_8x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 8 `u16` at `stride` and `left` has 16 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_left_predictor_8x32_c` | translated C | caller guarantees aligned pointers where `dst` has 32 writable rows of 8 `u16` at `stride` and `left` has 32 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_left_predictor_16x4_c` | translated C | caller guarantees aligned pointers where `dst` has 4 writable rows of 16 `u16` at `stride` and `left` has 4 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_left_predictor_16x8_c` | translated C | caller guarantees aligned pointers where `dst` has 8 writable rows of 16 `u16` at `stride` and `left` has 8 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_left_predictor_16x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 16 `u16` at `stride` and `left` has 16 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_left_predictor_16x32_c` | translated C | caller guarantees aligned pointers where `dst` has 32 writable rows of 16 `u16` at `stride` and `left` has 32 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_left_predictor_16x64_c` | translated C | caller guarantees aligned pointers where `dst` has 64 writable rows of 16 `u16` at `stride` and `left` has 64 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_left_predictor_32x8_c` | translated C | caller guarantees aligned pointers where `dst` has 8 writable rows of 32 `u16` at `stride` and `left` has 8 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_left_predictor_32x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 32 `u16` at `stride` and `left` has 16 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_left_predictor_32x32_c` | translated C | caller guarantees aligned pointers where `dst` has 32 writable rows of 32 `u16` at `stride` and `left` has 32 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_left_predictor_32x64_c` | translated C | caller guarantees aligned pointers where `dst` has 64 writable rows of 32 `u16` at `stride` and `left` has 64 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_left_predictor_64x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 64 `u16` at `stride` and `left` has 16 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_left_predictor_64x32_c` | translated C | caller guarantees aligned pointers where `dst` has 32 writable rows of 64 `u16` at `stride` and `left` has 32 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_left_predictor_64x64_c` | translated C | caller guarantees aligned pointers where `dst` has 64 writable rows of 64 `u16` at `stride` and `left` has 64 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_top_predictor_4x4_c` | translated C | caller guarantees `dst` has 4 writable rows of 4 `u8` at `stride` and `above` has 4 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_top_predictor_4x8_c` | translated C | caller guarantees `dst` has 8 writable rows of 4 `u8` at `stride` and `above` has 4 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_top_predictor_4x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 4 `u8` at `stride` and `above` has 4 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_top_predictor_8x4_c` | translated C | caller guarantees `dst` has 4 writable rows of 8 `u8` at `stride` and `above` has 8 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_top_predictor_8x8_c` | translated C | caller guarantees `dst` has 8 writable rows of 8 `u8` at `stride` and `above` has 8 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_top_predictor_8x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 8 `u8` at `stride` and `above` has 8 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_top_predictor_8x32_c` | translated C | caller guarantees `dst` has 32 writable rows of 8 `u8` at `stride` and `above` has 8 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_top_predictor_16x4_c` | translated C | caller guarantees `dst` has 4 writable rows of 16 `u8` at `stride` and `above` has 16 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_top_predictor_16x8_c` | translated C | caller guarantees `dst` has 8 writable rows of 16 `u8` at `stride` and `above` has 16 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_top_predictor_16x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 16 `u8` at `stride` and `above` has 16 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_top_predictor_16x32_c` | translated C | caller guarantees `dst` has 32 writable rows of 16 `u8` at `stride` and `above` has 16 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_top_predictor_16x64_c` | translated C | caller guarantees `dst` has 64 writable rows of 16 `u8` at `stride` and `above` has 16 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_top_predictor_32x8_c` | translated C | caller guarantees `dst` has 8 writable rows of 32 `u8` at `stride` and `above` has 32 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_top_predictor_32x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 32 `u8` at `stride` and `above` has 32 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_top_predictor_32x32_c` | translated C | caller guarantees `dst` has 32 writable rows of 32 `u8` at `stride` and `above` has 32 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_top_predictor_32x64_c` | translated C | caller guarantees `dst` has 64 writable rows of 32 `u8` at `stride` and `above` has 32 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_top_predictor_64x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 64 `u8` at `stride` and `above` has 64 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_top_predictor_64x32_c` | translated C | caller guarantees `dst` has 32 writable rows of 64 `u8` at `stride` and `above` has 64 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_top_predictor_64x64_c` | translated C | caller guarantees `dst` has 64 writable rows of 64 `u8` at `stride` and `above` has 64 initialized readable `u8` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_top_predictor_4x4_c` | translated C | caller guarantees aligned pointers where `dst` has 4 writable rows of 4 `u16` at `stride` and `above` has 4 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_top_predictor_4x8_c` | translated C | caller guarantees aligned pointers where `dst` has 8 writable rows of 4 `u16` at `stride` and `above` has 4 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_top_predictor_4x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 4 `u16` at `stride` and `above` has 4 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_top_predictor_8x4_c` | translated C | caller guarantees aligned pointers where `dst` has 4 writable rows of 8 `u16` at `stride` and `above` has 8 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_top_predictor_8x8_c` | translated C | caller guarantees aligned pointers where `dst` has 8 writable rows of 8 `u16` at `stride` and `above` has 8 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_top_predictor_8x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 8 `u16` at `stride` and `above` has 8 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_top_predictor_8x32_c` | translated C | caller guarantees aligned pointers where `dst` has 32 writable rows of 8 `u16` at `stride` and `above` has 8 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_top_predictor_16x4_c` | translated C | caller guarantees aligned pointers where `dst` has 4 writable rows of 16 `u16` at `stride` and `above` has 16 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_top_predictor_16x8_c` | translated C | caller guarantees aligned pointers where `dst` has 8 writable rows of 16 `u16` at `stride` and `above` has 16 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_top_predictor_16x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 16 `u16` at `stride` and `above` has 16 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_top_predictor_16x32_c` | translated C | caller guarantees aligned pointers where `dst` has 32 writable rows of 16 `u16` at `stride` and `above` has 16 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_top_predictor_16x64_c` | translated C | caller guarantees aligned pointers where `dst` has 64 writable rows of 16 `u16` at `stride` and `above` has 16 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_top_predictor_32x8_c` | translated C | caller guarantees aligned pointers where `dst` has 8 writable rows of 32 `u16` at `stride` and `above` has 32 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_top_predictor_32x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 32 `u16` at `stride` and `above` has 32 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_top_predictor_32x32_c` | translated C | caller guarantees aligned pointers where `dst` has 32 writable rows of 32 `u16` at `stride` and `above` has 32 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_top_predictor_32x64_c` | translated C | caller guarantees aligned pointers where `dst` has 64 writable rows of 32 `u16` at `stride` and `above` has 32 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_top_predictor_64x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 64 `u16` at `stride` and `above` has 64 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_top_predictor_64x32_c` | translated C | caller guarantees aligned pointers where `dst` has 32 writable rows of 64 `u16` at `stride` and `above` has 64 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_top_predictor_64x64_c` | translated C | caller guarantees aligned pointers where `dst` has 64 writable rows of 64 `u16` at `stride` and `above` has 64 initialized readable `u16` not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_predictor_4x4_c` | translated C | caller guarantees `dst` has 4 writable rows of 4 `u8` at `stride`, `above` has 4 and `left` has 4 initialized readable `u8`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_predictor_4x8_c` | translated C | caller guarantees `dst` has 8 writable rows of 4 `u8` at `stride`, `above` has 4 and `left` has 8 initialized readable `u8`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_predictor_4x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 4 `u8` at `stride`, `above` has 4 and `left` has 16 initialized readable `u8`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_predictor_8x4_c` | translated C | caller guarantees `dst` has 4 writable rows of 8 `u8` at `stride`, `above` has 8 and `left` has 4 initialized readable `u8`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_predictor_8x8_c` | translated C | caller guarantees `dst` has 8 writable rows of 8 `u8` at `stride`, `above` has 8 and `left` has 8 initialized readable `u8`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_predictor_8x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 8 `u8` at `stride`, `above` has 8 and `left` has 16 initialized readable `u8`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_predictor_8x32_c` | translated C | caller guarantees `dst` has 32 writable rows of 8 `u8` at `stride`, `above` has 8 and `left` has 32 initialized readable `u8`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_predictor_16x4_c` | translated C | caller guarantees `dst` has 4 writable rows of 16 `u8` at `stride`, `above` has 16 and `left` has 4 initialized readable `u8`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_predictor_16x8_c` | translated C | caller guarantees `dst` has 8 writable rows of 16 `u8` at `stride`, `above` has 16 and `left` has 8 initialized readable `u8`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_predictor_16x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 16 `u8` at `stride`, `above` has 16 and `left` has 16 initialized readable `u8`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_predictor_16x32_c` | translated C | caller guarantees `dst` has 32 writable rows of 16 `u8` at `stride`, `above` has 16 and `left` has 32 initialized readable `u8`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_predictor_16x64_c` | translated C | caller guarantees `dst` has 64 writable rows of 16 `u8` at `stride`, `above` has 16 and `left` has 64 initialized readable `u8`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_predictor_32x8_c` | translated C | caller guarantees `dst` has 8 writable rows of 32 `u8` at `stride`, `above` has 32 and `left` has 8 initialized readable `u8`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_predictor_32x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 32 `u8` at `stride`, `above` has 32 and `left` has 16 initialized readable `u8`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_predictor_32x32_c` | translated C | caller guarantees `dst` has 32 writable rows of 32 `u8` at `stride`, `above` has 32 and `left` has 32 initialized readable `u8`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_predictor_32x64_c` | translated C | caller guarantees `dst` has 64 writable rows of 32 `u8` at `stride`, `above` has 32 and `left` has 64 initialized readable `u8`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_predictor_64x16_c` | translated C | caller guarantees `dst` has 16 writable rows of 64 `u8` at `stride`, `above` has 64 and `left` has 16 initialized readable `u8`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_predictor_64x32_c` | translated C | caller guarantees `dst` has 32 writable rows of 64 `u8` at `stride`, `above` has 64 and `left` has 32 initialized readable `u8`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_dc_predictor_64x64_c` | translated C | caller guarantees `dst` has 64 writable rows of 64 `u8` at `stride`, `above` has 64 and `left` has 64 initialized readable `u8`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_predictor_4x4_c` | translated C | caller guarantees aligned pointers where `dst` has 4 writable rows of 4 `u16` at `stride`, `above` has 4 and `left` has 4 initialized readable `u16`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_predictor_4x8_c` | translated C | caller guarantees aligned pointers where `dst` has 8 writable rows of 4 `u16` at `stride`, `above` has 4 and `left` has 8 initialized readable `u16`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_predictor_4x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 4 `u16` at `stride`, `above` has 4 and `left` has 16 initialized readable `u16`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_predictor_8x4_c` | translated C | caller guarantees aligned pointers where `dst` has 4 writable rows of 8 `u16` at `stride`, `above` has 8 and `left` has 4 initialized readable `u16`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_predictor_8x8_c` | translated C | caller guarantees aligned pointers where `dst` has 8 writable rows of 8 `u16` at `stride`, `above` has 8 and `left` has 8 initialized readable `u16`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_predictor_8x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 8 `u16` at `stride`, `above` has 8 and `left` has 16 initialized readable `u16`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_predictor_8x32_c` | translated C | caller guarantees aligned pointers where `dst` has 32 writable rows of 8 `u16` at `stride`, `above` has 8 and `left` has 32 initialized readable `u16`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_predictor_16x4_c` | translated C | caller guarantees aligned pointers where `dst` has 4 writable rows of 16 `u16` at `stride`, `above` has 16 and `left` has 4 initialized readable `u16`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_predictor_16x8_c` | translated C | caller guarantees aligned pointers where `dst` has 8 writable rows of 16 `u16` at `stride`, `above` has 16 and `left` has 8 initialized readable `u16`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_predictor_16x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 16 `u16` at `stride`, `above` has 16 and `left` has 16 initialized readable `u16`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_predictor_16x32_c` | translated C | caller guarantees aligned pointers where `dst` has 32 writable rows of 16 `u16` at `stride`, `above` has 16 and `left` has 32 initialized readable `u16`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_predictor_16x64_c` | translated C | caller guarantees aligned pointers where `dst` has 64 writable rows of 16 `u16` at `stride`, `above` has 16 and `left` has 64 initialized readable `u16`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_predictor_32x8_c` | translated C | caller guarantees aligned pointers where `dst` has 8 writable rows of 32 `u16` at `stride`, `above` has 32 and `left` has 8 initialized readable `u16`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_predictor_32x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 32 `u16` at `stride`, `above` has 32 and `left` has 16 initialized readable `u16`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_predictor_32x32_c` | translated C | caller guarantees aligned pointers where `dst` has 32 writable rows of 32 `u16` at `stride`, `above` has 32 and `left` has 32 initialized readable `u16`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_predictor_32x64_c` | translated C | caller guarantees aligned pointers where `dst` has 64 writable rows of 32 `u16` at `stride`, `above` has 32 and `left` has 64 initialized readable `u16`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_predictor_64x16_c` | translated C | caller guarantees aligned pointers where `dst` has 16 writable rows of 64 `u16` at `stride`, `above` has 64 and `left` has 16 initialized readable `u16`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_predictor_64x32_c` | translated C | caller guarantees aligned pointers where `dst` has 32 writable rows of 64 `u16` at `stride`, `above` has 64 and `left` has 32 initialized readable `u16`, not overlapping `dst`. |
| `libaom/aom_dsp/intrapred.rs` | `fn aom_highbd_dc_predictor_64x64_c` | translated C | caller guarantees aligned pointers where `dst` has 64 writable rows of 64 `u16` at `stride`, `above` has 64 and `left` has 64 initialized readable `u16`, not overlapping `dst`. |
| `libaom/aom_dsp/loopfilter.rs` | `fn lpf_h` | translated C | caller guarantees `s` is properly aligned for `T` and points to initialized elements across `N` rows centered at `-HALF..HALF` by stride `p` for `COLS` columns (writable on the filtered inner rows), and `blimit`, `limit`, `thresh` each point to an initialized readable `u8`. |
| `libaom/aom_dsp/loopfilter.rs` | `fn lpf_v` | translated C | caller guarantees `s` is properly aligned for `T` and points to initialized, writable elements on the `N` contiguous pixels at `row * pitch - HALF..row * pitch + HALF` for `row in 0..ROWS`, and `blimit`, `limit`, `thresh` each point to an initialized readable `u8`. |
| `libaom/aom_dsp/loopfilter.rs` | `fn aom_lpf_horizontal_4_c` | translated C | caller guarantees `s` has a valid initialized 4-tap horizontal edge window (rows `-2..2` at stride `p`, cols `0..4`) and readable threshold pointers. |
| `libaom/aom_dsp/loopfilter.rs` | `fn aom_lpf_horizontal_4_dual_c` | translated C | caller guarantees `s` has a valid initialized dual 4-tap horizontal edge window (rows `-2..2` at stride `p`, cols `0..8`) and readable threshold pointers. |
| `libaom/aom_dsp/loopfilter.rs` | `fn aom_lpf_horizontal_4_quad_c` | translated C | caller guarantees `s` has a valid initialized quad 4-tap horizontal edge window (rows `-2..2` at stride `p`, cols `0..16`) and readable threshold pointers. |
| `libaom/aom_dsp/loopfilter.rs` | `fn aom_lpf_vertical_4_c` | translated C | caller guarantees `s` has a valid initialized 4-tap vertical edge window (cols `-2..2`, rows `0..4` at `pitch`) and readable threshold pointers. |
| `libaom/aom_dsp/loopfilter.rs` | `fn aom_lpf_vertical_4_dual_c` | translated C | caller guarantees `s` has a valid initialized dual 4-tap vertical edge window (cols `-2..2`, rows `0..8` at `pitch`) and readable threshold pointers. |
| `libaom/aom_dsp/loopfilter.rs` | `fn aom_lpf_vertical_4_quad_c` | translated C | caller guarantees `s` has a valid initialized quad 4-tap vertical edge window (cols `-2..2`, rows `0..16` at `pitch`) and readable threshold pointers. |
| `libaom/aom_dsp/loopfilter.rs` | `fn aom_lpf_horizontal_6_c` | translated C | caller guarantees `s` has a valid initialized 6-tap horizontal edge window (rows `-3..3` at stride `p`, cols `0..4`) and readable threshold pointers. |
| `libaom/aom_dsp/loopfilter.rs` | `fn aom_lpf_horizontal_6_dual_c` | translated C | caller guarantees `s` has a valid initialized dual 6-tap horizontal edge window (rows `-3..3` at stride `p`, cols `0..8`) and readable threshold pointers. |
| `libaom/aom_dsp/loopfilter.rs` | `fn aom_lpf_horizontal_6_quad_c` | translated C | caller guarantees `s` has a valid initialized quad 6-tap horizontal edge window (rows `-3..3` at stride `p`, cols `0..16`) and readable threshold pointers. |
| `libaom/aom_dsp/loopfilter.rs` | `fn aom_lpf_horizontal_8_c` | translated C | caller guarantees `s` has a valid initialized 8-tap horizontal edge window (rows `-4..4` at stride `p`, cols `0..4`) and readable threshold pointers. |
| `libaom/aom_dsp/loopfilter.rs` | `fn aom_lpf_horizontal_8_dual_c` | translated C | caller guarantees `s` has a valid initialized dual 8-tap horizontal edge window (rows `-4..4` at stride `p`, cols `0..8`) and readable threshold pointers. |
| `libaom/aom_dsp/loopfilter.rs` | `fn aom_lpf_horizontal_8_quad_c` | translated C | caller guarantees `s` has a valid initialized quad 8-tap horizontal edge window (rows `-4..4` at stride `p`, cols `0..16`) and readable threshold pointers. |
| `libaom/aom_dsp/loopfilter.rs` | `fn aom_lpf_vertical_6_c` | translated C | caller guarantees `s` has a valid initialized 6-tap vertical edge window (cols `-3..3`, rows `0..4` at `pitch`) and readable threshold pointers. |
| `libaom/aom_dsp/loopfilter.rs` | `fn aom_lpf_vertical_6_dual_c` | translated C | caller guarantees `s` has a valid initialized dual 6-tap vertical edge window (cols `-3..3`, rows `0..8` at `pitch`) and readable threshold pointers. |
| `libaom/aom_dsp/loopfilter.rs` | `fn aom_lpf_vertical_6_quad_c` | translated C | caller guarantees `s` has a valid initialized quad 6-tap vertical edge window (cols `-3..3`, rows `0..16` at `pitch`) and readable threshold pointers. |
| `libaom/aom_dsp/loopfilter.rs` | `fn aom_lpf_vertical_8_c` | translated C | caller guarantees `s` has a valid initialized 8-tap vertical edge window (cols `-4..4`, rows `0..4` at `pitch`) and readable threshold pointers. |
| `libaom/aom_dsp/loopfilter.rs` | `fn aom_lpf_vertical_8_dual_c` | translated C | caller guarantees `s` has a valid initialized dual 8-tap vertical edge window (cols `-4..4`, rows `0..8` at `pitch`) and readable threshold pointers. |
| `libaom/aom_dsp/loopfilter.rs` | `fn aom_lpf_vertical_8_quad_c` | translated C | caller guarantees `s` has a valid initialized quad 8-tap vertical edge window (cols `-4..4`, rows `0..16` at `pitch`) and readable threshold pointers. |
| `libaom/aom_dsp/loopfilter.rs` | `fn aom_lpf_horizontal_14_c` | translated C | caller guarantees `s` has a valid initialized 14-tap horizontal edge window (rows `-7..7` at stride `p`, cols `0..4`) and readable threshold pointers. |
| `libaom/aom_dsp/loopfilter.rs` | `fn aom_lpf_horizontal_14_dual_c` | translated C | caller guarantees `s` has a valid initialized dual 14-tap horizontal edge window (rows `-7..7` at stride `p`, cols `0..8`) and readable threshold pointers. |
| `libaom/aom_dsp/loopfilter.rs` | `fn aom_lpf_horizontal_14_quad_c` | translated C | caller guarantees `s` has a valid initialized quad 14-tap horizontal edge window (rows `-7..7` at stride `p`, cols `0..16`) and readable threshold pointers. |
| `libaom/aom_dsp/loopfilter.rs` | `fn aom_lpf_vertical_14_c` | translated C | caller guarantees `s` has a valid initialized 14-tap vertical edge window (cols `-7..7`, rows `0..4` at `p`) and readable threshold pointers. |
| `libaom/aom_dsp/loopfilter.rs` | `fn aom_lpf_vertical_14_dual_c` | translated C | caller guarantees `s` has a valid initialized dual 14-tap vertical edge window (cols `-7..7`, rows `0..8` at `pitch`) and readable threshold pointers. |
| `libaom/aom_dsp/loopfilter.rs` | `fn aom_lpf_vertical_14_quad_c` | translated C | caller guarantees `s` has a valid initialized quad 14-tap vertical edge window (cols `-7..7`, rows `0..16` at `pitch`) and readable threshold pointers. |
| `libaom/aom_dsp/loopfilter.rs` | `fn aom_highbd_lpf_horizontal_4_c` | translated C | caller guarantees `s` has a properly aligned, initialized 4-tap highbd horizontal edge window (rows `-2..2` at stride `p`, cols `0..4`) and readable threshold pointers. |
| `libaom/aom_dsp/loopfilter.rs` | `fn aom_highbd_lpf_horizontal_4_dual_c` | translated C | caller guarantees `s` has a properly aligned, initialized dual 4-tap highbd horizontal edge window (rows `-2..2` at stride `p`, cols `0..8`) and readable thresholds. |
| `libaom/aom_dsp/loopfilter.rs` | `fn aom_highbd_lpf_vertical_4_c` | translated C | caller guarantees `s` has a properly aligned, initialized 4-tap highbd vertical edge window (cols `-2..2`, rows `0..4` at `pitch`) and readable threshold pointers. |
| `libaom/aom_dsp/loopfilter.rs` | `fn aom_highbd_lpf_vertical_4_dual_c` | translated C | caller guarantees `s` has a properly aligned, initialized dual 4-tap highbd vertical edge window (cols `-2..2`, rows `0..8` at `pitch`) and readable thresholds. |
| `libaom/aom_dsp/loopfilter.rs` | `fn aom_highbd_lpf_horizontal_8_c` | translated C | caller guarantees `s` has a properly aligned, initialized 8-tap highbd horizontal edge window (rows `-4..4` at stride `p`, cols `0..4`) and readable threshold pointers. |
| `libaom/aom_dsp/loopfilter.rs` | `fn aom_highbd_lpf_horizontal_6_c` | translated C | caller guarantees `s` has a properly aligned, initialized 6-tap highbd horizontal edge window (rows `-3..3` at stride `p`, cols `0..4`) and readable threshold pointers. |
| `libaom/aom_dsp/loopfilter.rs` | `fn aom_highbd_lpf_horizontal_6_dual_c` | translated C | caller guarantees `s` has a properly aligned, initialized dual 6-tap highbd horizontal edge window (rows `-3..3` at stride `p`, cols `0..8`) and readable thresholds. |
| `libaom/aom_dsp/loopfilter.rs` | `fn aom_highbd_lpf_horizontal_8_dual_c` | translated C | caller guarantees `s` has a properly aligned, initialized dual 8-tap highbd horizontal edge window (rows `-4..4` at stride `p`, cols `0..8`) and readable thresholds. |
| `libaom/aom_dsp/loopfilter.rs` | `fn aom_highbd_lpf_vertical_6_c` | translated C | caller guarantees `s` has a properly aligned, initialized 6-tap highbd vertical edge window (cols `-3..3`, rows `0..4` at `pitch`) and readable threshold pointers. |
| `libaom/aom_dsp/loopfilter.rs` | `fn aom_highbd_lpf_vertical_6_dual_c` | translated C | caller guarantees `s` has a properly aligned, initialized dual 6-tap highbd vertical edge window (cols `-3..3`, rows `0..8` at `pitch`) and readable thresholds. |
| `libaom/aom_dsp/loopfilter.rs` | `fn aom_highbd_lpf_vertical_8_c` | translated C | caller guarantees `s` has a properly aligned, initialized 8-tap highbd vertical edge window (cols `-4..4`, rows `0..4` at `pitch`) and readable threshold pointers. |
| `libaom/aom_dsp/loopfilter.rs` | `fn aom_highbd_lpf_vertical_8_dual_c` | translated C | caller guarantees `s` has a properly aligned, initialized dual 8-tap highbd vertical edge window (cols `-4..4`, rows `0..8` at `pitch`) and readable thresholds. |
| `libaom/aom_dsp/loopfilter.rs` | `fn aom_highbd_lpf_horizontal_14_c` | translated C | caller guarantees `s` has a properly aligned, initialized 14-tap highbd horizontal edge window (rows `-7..7` at stride `pitch`, cols `0..4`) and readable thresholds. |
| `libaom/aom_dsp/loopfilter.rs` | `fn aom_highbd_lpf_horizontal_14_dual_c` | translated C | caller guarantees `s` has a properly aligned, initialized dual 14-tap highbd horizontal edge window (rows `-7..7` at stride `p`, cols `0..8`) and readable thresholds. |
| `libaom/aom_dsp/loopfilter.rs` | `fn aom_highbd_lpf_vertical_14_c` | translated C | caller guarantees `s` has a properly aligned, initialized 14-tap highbd vertical edge window (cols `-7..7`, rows `0..4` at `p`) and readable threshold pointers. |
| `libaom/aom_dsp/loopfilter.rs` | `fn aom_highbd_lpf_vertical_14_dual_c` | translated C | caller guarantees `s` has a properly aligned, initialized dual 14-tap highbd vertical edge window (cols `-7..7`, rows `0..8` at `pitch`) and readable thresholds. |
| `libaom/aom_dsp/prob.rs` | `fn update_cdf` | translated C | caller guarantees `cdf` points to at least `nsymbs + 1` writable `aom_cdf_prob` entries (the AV1 `CDF_SIZE(nsymbs)` layout) with `1 <= nsymbs < 17`. |
| `libaom/aom_dsp/psnr.rs` | `fn get_sse` | translated C | caller guarantees `a` and `b` point to `height` readable rows of `width` `u8` samples at `a_stride` and `b_stride`, and `aom_sse` RTCD is initialized. |
| `libaom/aom_dsp/psnr.rs` | `fn highbd_get_sse` | translated C | caller guarantees `a8` and `b8` are `CONVERT_TO_BYTEPTR`-encoded pointers to `height` readable rows of `width` `u16` samples at `a_stride` and `b_stride`, and `aom_highbd_sse` RTCD is initialized. |
| `libaom/aom_dsp/psnr.rs` | `fn plane_var` | translated C | caller guarantees `a` points to a valid `YV12_BUFFER_CONFIG` whose `plane` (`0..3`) buffer covers `[hstart..hstart+width] x [vstart..vstart+height]` (encoded via `CONVERT_TO_BYTEPTR` when `highbd`), and RTCD `aom_var_2d_u{8,16}` is initialized. |
| `libaom/aom_dsp/psnr.rs` | `fn plane_sse_part` | translated C | caller guarantees `a` and `b` point to valid `YV12_BUFFER_CONFIG` structs whose `plane` (`0..3`) buffers cover `[hstart..hstart+width] x [vstart..vstart+height]` (encoded via `CONVERT_TO_BYTEPTR` when `highbd`). |
| `libaom/aom_dsp/psnr.rs` | `fn plane_sse_full` | translated C | caller guarantees `a` and `b` point to valid `YV12_BUFFER_CONFIG` structs with matching crop dimensions on `plane` (`0..3`) and readable plane buffers (with `YV12_FLAG_HIGHBITDEPTH` set when `highbd`). |
| `libaom/aom_dsp/psnr.rs` | `fn aom_get_y_var` | translated C | caller guarantees `a` points to a valid 8-bit `YV12_BUFFER_CONFIG` whose Y plane covers `[hstart..hstart+width] x [vstart..vstart+height]`. |
| `libaom/aom_dsp/psnr.rs` | `fn aom_get_u_var` | translated C | caller guarantees `a` points to a valid 8-bit `YV12_BUFFER_CONFIG` whose U plane covers `[hstart..hstart+width] x [vstart..vstart+height]`. |
| `libaom/aom_dsp/psnr.rs` | `fn aom_get_v_var` | translated C | caller guarantees `a` points to a valid 8-bit `YV12_BUFFER_CONFIG` whose V plane covers `[hstart..hstart+width] x [vstart..vstart+height]`. |
| `libaom/aom_dsp/psnr.rs` | `fn aom_get_y_sse_part` | translated C | caller guarantees `a` and `b` point to valid 8-bit `YV12_BUFFER_CONFIG` buffers whose Y planes cover `[hstart..hstart+width] x [vstart..vstart+height]`. |
| `libaom/aom_dsp/psnr.rs` | `fn aom_get_y_sse` | translated C | caller guarantees `a` and `b` point to valid 8-bit `YV12_BUFFER_CONFIG` buffers with matching Y crop dimensions. |
| `libaom/aom_dsp/psnr.rs` | `fn aom_get_u_sse_part` | translated C | caller guarantees `a` and `b` point to valid 8-bit `YV12_BUFFER_CONFIG` buffers whose U planes cover `[hstart..hstart+width] x [vstart..vstart+height]`. |
| `libaom/aom_dsp/psnr.rs` | `fn aom_get_u_sse` | translated C | caller guarantees `a` and `b` point to valid 8-bit `YV12_BUFFER_CONFIG` buffers with matching UV crop dimensions. |
| `libaom/aom_dsp/psnr.rs` | `fn aom_get_v_sse_part` | translated C | caller guarantees `a` and `b` point to valid 8-bit `YV12_BUFFER_CONFIG` buffers whose V planes cover `[hstart..hstart+width] x [vstart..vstart+height]`. |
| `libaom/aom_dsp/psnr.rs` | `fn aom_get_v_sse` | translated C | caller guarantees `a` and `b` point to valid 8-bit `YV12_BUFFER_CONFIG` buffers with matching UV crop dimensions. |
| `libaom/aom_dsp/psnr.rs` | `fn aom_highbd_get_y_var` | translated C | caller guarantees `a` points to a valid high-bitdepth `YV12_BUFFER_CONFIG` whose Y plane covers `[hstart..hstart+width] x [vstart..vstart+height]`. |
| `libaom/aom_dsp/psnr.rs` | `fn aom_highbd_get_u_var` | translated C | caller guarantees `a` points to a valid high-bitdepth `YV12_BUFFER_CONFIG` whose U plane covers `[hstart..hstart+width] x [vstart..vstart+height]`. |
| `libaom/aom_dsp/psnr.rs` | `fn aom_highbd_get_v_var` | translated C | caller guarantees `a` points to a valid high-bitdepth `YV12_BUFFER_CONFIG` whose V plane covers `[hstart..hstart+width] x [vstart..vstart+height]`. |
| `libaom/aom_dsp/psnr.rs` | `fn aom_highbd_get_y_sse_part` | translated C | caller guarantees `a` and `b` point to valid high-bitdepth `YV12_BUFFER_CONFIG` buffers whose Y planes cover `[hstart..hstart+width] x [vstart..vstart+height]`. |
| `libaom/aom_dsp/psnr.rs` | `fn aom_highbd_get_y_sse` | translated C | caller guarantees `a` and `b` point to valid high-bitdepth `YV12_BUFFER_CONFIG` buffers with matching Y crop dimensions. |
| `libaom/aom_dsp/psnr.rs` | `fn aom_highbd_get_u_sse_part` | translated C | caller guarantees `a` and `b` point to valid high-bitdepth `YV12_BUFFER_CONFIG` buffers whose U planes cover `[hstart..hstart+width] x [vstart..vstart+height]`. |
| `libaom/aom_dsp/psnr.rs` | `fn aom_highbd_get_u_sse` | translated C | caller guarantees `a` and `b` point to valid high-bitdepth `YV12_BUFFER_CONFIG` buffers with matching UV crop dimensions. |
| `libaom/aom_dsp/psnr.rs` | `fn aom_highbd_get_v_sse_part` | translated C | caller guarantees `a` and `b` point to valid high-bitdepth `YV12_BUFFER_CONFIG` buffers whose V planes cover `[hstart..hstart+width] x [vstart..vstart+height]`. |
| `libaom/aom_dsp/psnr.rs` | `fn aom_highbd_get_v_sse` | translated C | caller guarantees `a` and `b` point to valid high-bitdepth `YV12_BUFFER_CONFIG` buffers with matching UV crop dimensions. |
| `libaom/aom_dsp/psnr.rs` | `fn aom_get_sse_plane` | translated C | caller guarantees `a` and `b` point to valid `YV12_BUFFER_CONFIG` buffers with matching crop dimensions for `plane` (`0..=2`), and highbd flags set when `highbd != 0`. |
| `libaom/aom_dsp/psnr.rs` | `fn aom_calc_highbd_psnr` | translated C | caller guarantees `a` and `b` point to valid `YV12_BUFFER_CONFIG` buffers with matching Y and UV crop dimensions and readable planes, and `psnr` is valid for writes (it may point to uninitialized `PSNR_STATS`). |
| `libaom/aom_dsp/psnr.rs` | `fn aom_calc_psnr` | translated C | caller guarantees `a` and `b` point to valid 8-bit `YV12_BUFFER_CONFIG` buffers with matching Y and UV crop dimensions and readable planes, and `psnr` is valid for writes (it may point to uninitialized `PSNR_STATS`). |
| `libaom/aom_dsp/quantize.rs` | `fn aom_quantize_b_adaptive_helper_c` | translated C | caller guarantees `zbin_ptr`, `round_ptr`, `quant_ptr`, `quant_shift_ptr`, and `dequant_ptr` each point to at least 2 readable `i16` entries; `eob_ptr` is valid for writes; and when `n_coeffs > 0`, `coeff_ptr` and `scan` (and non-null `qm_ptr`/`iqm_ptr`) point to `n_coeffs` readable entries, `qcoeff_ptr` and `dqcoeff_ptr` point to `n_coeffs` non-aliasing writable (possibly uninitialized) `tran_low_t` entries, and `scan` values are in `0..n_coeffs`. |
| `libaom/aom_dsp/quantize.rs` | `fn aom_quantize_b_helper_c` | translated C | caller guarantees the same buffer validity, length, non-aliasing, and scan-range preconditions as `aom_quantize_b_adaptive_helper_c`, plus non-null `iscan` points to `n_coeffs` readable entries. |
| `libaom/aom_dsp/quantize.rs` | `fn aom_highbd_quantize_b_adaptive_helper_c` | translated C | caller guarantees the same buffer validity, length, non-aliasing, and scan-range preconditions as `aom_quantize_b_adaptive_helper_c`. |
| `libaom/aom_dsp/quantize.rs` | `fn aom_highbd_quantize_b_helper_c` | translated C | caller guarantees the same buffer validity, length, non-aliasing, and scan-range preconditions as `aom_quantize_b_helper_c`. |
| `libaom/aom_dsp/quantize.rs` | `fn aom_quantize_b_adaptive_c` | translated C | caller upholds `aom_quantize_b_adaptive_helper_c`'s buffer contract. |
| `libaom/aom_dsp/quantize.rs` | `fn aom_quantize_b_32x32_adaptive_c` | translated C | caller upholds `aom_quantize_b_adaptive_helper_c`'s buffer contract. |
| `libaom/aom_dsp/quantize.rs` | `fn aom_quantize_b_64x64_adaptive_c` | translated C | caller upholds `aom_quantize_b_adaptive_helper_c`'s buffer contract. |
| `libaom/aom_dsp/quantize.rs` | `fn aom_highbd_quantize_b_adaptive_c` | translated C | caller upholds `aom_highbd_quantize_b_adaptive_helper_c`'s buffer contract. |
| `libaom/aom_dsp/quantize.rs` | `fn aom_highbd_quantize_b_32x32_adaptive_c` | translated C | caller upholds `aom_highbd_quantize_b_adaptive_helper_c`'s buffer contract. |
| `libaom/aom_dsp/quantize.rs` | `fn aom_highbd_quantize_b_64x64_adaptive_c` | translated C | caller upholds `aom_highbd_quantize_b_adaptive_helper_c`'s buffer contract. |
| `libaom/aom_dsp/quantize.rs` | `fn aom_quantize_b_c` | translated C | caller upholds `aom_quantize_b_helper_c`'s buffer contract. |
| `libaom/aom_dsp/quantize.rs` | `fn aom_quantize_b_32x32_c` | translated C | caller upholds `aom_quantize_b_helper_c`'s buffer contract. |
| `libaom/aom_dsp/quantize.rs` | `fn aom_quantize_b_64x64_c` | translated C | caller upholds `aom_quantize_b_helper_c`'s buffer contract. |
| `libaom/aom_dsp/quantize.rs` | `fn aom_highbd_quantize_b_c` | translated C | caller upholds `aom_highbd_quantize_b_helper_c`'s buffer contract. |
| `libaom/aom_dsp/quantize.rs` | `fn aom_highbd_quantize_b_32x32_c` | translated C | caller upholds `aom_highbd_quantize_b_helper_c`'s buffer contract. |
| `libaom/aom_dsp/quantize.rs` | `fn aom_highbd_quantize_b_64x64_c` | translated C | caller upholds `aom_highbd_quantize_b_helper_c`'s buffer contract. |
| `libaom/aom_dsp/sad.rs` | `fn $sad_fn` | translated C | caller guarantees `src` and `ref_0` point to valid `$w x $h` strided byte buffers. |
| `libaom/aom_dsp/sad.rs` | `fn $sad_4d_fn` | translated C | caller guarantees `src` points to a `$w x $h` strided byte buffer, `ref_array` points to 4 pointers each covering a `$w x $h` strided byte buffer, and `sad_array` points to 4 writable `u32` elements. |
| `libaom/aom_dsp/sad.rs` | `fn $sad_3d_fn` | translated C | delegates directly to `$sad_4d_fn` (matching the prior translated C implementation); caller guarantees the same 4-entry `ref_array` and `sad_array` preconditions. |
| `libaom/aom_dsp/sad.rs` | `fn $sad_avg_fn` | translated C | caller guarantees `src` and `ref_0` point to valid `$w x $h` strided byte buffers and `second_pred` points to `$w * $h` readable bytes. |
| `libaom/aom_dsp/sad.rs` | `fn $sad_skip_fn` | translated C | caller guarantees `src` and `ref_0` point to valid strided byte buffers covering `$half_h` even rows at double stride (`2 * stride`). |
| `libaom/aom_dsp/sad.rs` | `fn $sad_skip_4d_fn` | translated C | caller guarantees `src` and the 4 entries of `ref_array` point to valid strided byte buffers covering `$half_h` even rows at double stride, and `sad_array` points to 4 writable `u32` elements. |
| `libaom/aom_dsp/sad.rs` | `fn $highbd_sad_fn` | translated C | caller guarantees `src` and `ref_0` are valid `CONVERT_TO_BYTEPTR` high-bitdepth handles covering `$w x $h` `u16` samples at their strides. |
| `libaom/aom_dsp/sad.rs` | `fn $highbd_sad_4d_fn` | translated C | caller guarantees `src` and the 4 entries of `ref_array` are valid `CONVERT_TO_BYTEPTR` handles covering `$w x $h` `u16`s, and `sad_array` points to 4 writable `u32` elements. |
| `libaom/aom_dsp/sad.rs` | `fn $highbd_sad_3d_fn` | translated C | delegates directly to `$highbd_sad_4d_fn` (matching the prior translated C implementation); caller guarantees the same 4-entry `ref_array` and `sad_array` preconditions. |
| `libaom/aom_dsp/sad.rs` | `fn $highbd_sad_avg_fn` | translated C | caller guarantees `src`, `ref_0`, and `second_pred` are valid `CONVERT_TO_BYTEPTR` high-bitdepth handles covering `$w x $h` `u16` samples. |
| `libaom/aom_dsp/sad.rs` | `fn $highbd_sad_skip_fn` | translated C | caller guarantees `src` and `ref_0` are valid `CONVERT_TO_BYTEPTR` handles covering `$half_h` even rows of `u16` samples at double stride. |
| `libaom/aom_dsp/sad.rs` | `fn $highbd_sad_skip_4d_fn` | translated C | caller guarantees `src` and the 4 entries of `ref_array` are valid `CONVERT_TO_BYTEPTR` handles covering `$half_h` even rows at double stride, and `sad_array` points to 4 writable `u32` elements. |
| `libaom/aom_dsp/sad_av1.rs` | `fn $masked_fn` | translated C | caller guarantees `src`, `ref_0`, and `msk` point to valid `$w x $h` strided byte buffers and `second_pred` points to `$w * $h` readable bytes. |
| `libaom/aom_dsp/sad_av1.rs` | `fn $highbd_masked_fn` | translated C | caller guarantees `src8`, `ref8`, and `second_pred8` are valid `CONVERT_TO_BYTEPTR` high-bitdepth handles covering `$w x $h` `u16` samples, and `msk` covers `$w x $h` bytes at `msk_stride`. |
| `libaom/aom_dsp/sad_av1.rs` | `fn $obmc_fn` | translated C | caller guarantees `ref_0` covers `$w x $h` bytes at `ref_stride`, and `wsrc` and `mask` each point to `$w * $h` readable `i32` elements. |
| `libaom/aom_dsp/sad_av1.rs` | `fn $highbd_obmc_fn` | translated C | caller guarantees `ref_0` is a valid `CONVERT_TO_BYTEPTR` handle covering `$w x $h` `u16` samples at `ref_stride`, and `wsrc` and `mask` each point to `$w * $h` readable `i32` elements. |
| `libaom/aom_dsp/sse.rs` | `fn aom_sse_c` | translated C | caller guarantees that when `width > 0 && height > 0`, `a` and `b` point to `height` readable rows of `width` `u8` samples at `a_stride` and `b_stride`. |
| `libaom/aom_dsp/sse.rs` | `fn aom_highbd_sse_c` | translated C | caller guarantees that when `width > 0 && height > 0`, `a8` and `b8` are `CONVERT_TO_BYTEPTR`-encoded pointers to `height` readable rows of `width` `u16` samples at `a_stride` and `b_stride`. |
| `libaom/aom_dsp/subtract.rs` | `fn aom_subtract_block_c` | translated C | caller guarantees that when `rows > 0 && cols > 0`, `diff` points to `rows` writable (possibly uninitialized) rows of `cols` `i16` values at `diff_stride`, `src` and `pred` point to `rows` readable rows of `cols` `u8` values at `src_stride` and `pred_stride`, and `diff` does not alias `src` or `pred`. |
| `libaom/aom_dsp/subtract.rs` | `fn aom_highbd_subtract_block_c` | translated C | caller guarantees that when `rows > 0 && cols > 0`, `diff` points to `rows` writable (possibly uninitialized) rows of `cols` `i16` values at `diff_stride`, `src8` and `pred8` are `CONVERT_TO_BYTEPTR`-encoded pointers to `rows` readable rows of `cols` `u16` values at `src_stride` and `pred_stride`, and `diff` does not alias those source rows. |
| `libaom/aom_dsp/sum_squares.rs` | `fn aom_sum_squares_2d_i16_c` | translated C | caller guarantees that when `width > 0 && height > 0`, `src` points to `height` readable rows of `width` `i16` values at `src_stride`. |
| `libaom/aom_dsp/sum_squares.rs` | `fn aom_sum_squares_i16_c` | translated C | caller guarantees that when `n > 0`, `src` points to `n` readable `i16` values. |
| `libaom/aom_dsp/sum_squares.rs` | `fn aom_var_2d_u8_c` | translated C | caller guarantees `width > 0 && height > 0` and `src` points to `height` readable rows of `width` `u8` samples at `src_stride`. |
| `libaom/aom_dsp/sum_squares.rs` | `fn aom_var_2d_u16_c` | translated C | caller guarantees `width > 0 && height > 0` and `src` is a `CONVERT_TO_BYTEPTR`-encoded pointer to `height` readable rows of `width` `u16` samples at `src_stride`. |
| `libaom/aom_dsp/sum_squares.rs` | `fn aom_sum_sse_2d_i16_c` | translated C | caller guarantees `sum` points to an initialized writable `i32` accumulator (not aliasing `src`), and when `width > 0 && height > 0`, `src` points to `height` readable rows of `width` `i16` values at `src_stride`. |
| `libaom/aom_dsp/variance.rs` | `fn from_raw` | translated C | caller guarantees that for every `y in 0..height`, `base.offset((y as isize) * stride)` is properly aligned and points to `width` initialized, readable `T` elements valid for `'a`, and that `(y as isize) * stride` does not overflow `isize`. |
| `libaom/aom_dsp/variance.rs` | `unsafe` block in `row` | translated C | `y < self.height` is checked above; `Plane2D::from_raw` guarantees that `base.offset((y as isize) * stride)` points to `self.width` initialized, aligned, readable elements for `'a`. |
| `libaom/aom_dsp/variance.rs` | `fn aom_get_mb_ss_c` | translated C | caller guarantees `a` points to 256 initialized, readable, aligned `i16` values. |
| `libaom/aom_dsp/variance.rs` | `fn aom_sse_odd_size` | translated C | caller guarantees `a` and `b` point to valid strided 2D buffers of `w x h` bytes. |
| `libaom/aom_dsp/variance.rs` | `fn aom_get_var_sse_sum_8x8_quad_c` | translated C | caller guarantees `a` and `b` point to valid 32x8 strided byte buffers, `sse8x8`, `sum8x8`, and `var8x8` each point to 4 writable elements, and `tot_sse` and `tot_sum` point to initialized, writable accumulators. |
| `libaom/aom_dsp/variance.rs` | `fn aom_get_var_sse_sum_16x16_dual_c` | translated C | caller guarantees `src_ptr` and `ref_ptr` point to valid 32x16 strided byte buffers, `sse16x16` and `var16x16` each point to 2 writable elements, and `tot_sse` and `tot_sum` point to initialized, writable accumulators. |
| `libaom/aom_dsp/variance.rs` | `fn aom_comp_avg_pred_c` | translated C | caller guarantees `pred` points to `width * height` readable bytes, `ref_0` points to a `width x height` strided byte buffer, and `comp_pred` points to `width * height` writable bytes (either disjoint from `pred`/`ref_0`, or equal to `ref_0` with `ref_stride == width` for in-place averaging). |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_sse_odd_size` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` high-bitdepth handles covering `w x h` `u16` samples at strides `a_stride` and `b_stride`. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_var_filter_block2d_bil_first_pass` | translated C | caller guarantees `src_ptr8` is a valid `CONVERT_TO_BYTEPTR` high-bitdepth handle readable at both `src` and `src.offset(pixel_step)` over `output_width x output_height` with row stride `src_pixels_per_line`, `output_ptr` points to `output_width * output_height` writable `u16`s disjoint from `src`, and `filter` points to 2 readable bytes. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_var_filter_block2d_bil_second_pass` | translated C | caller guarantees `src_ptr` is readable at both `src_ptr` and `src_ptr.offset(pixel_step)` over `output_width x output_height` with row stride `src_pixels_per_line`, `output_ptr` points to `output_width * output_height` writable `u16`s disjoint from `src_ptr`, and `filter` points to 2 readable bytes. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_comp_avg_pred_c` | translated C | caller guarantees `comp_pred8`, `pred8`, and `ref8` are valid `CONVERT_TO_BYTEPTR` high-bitdepth handles for `width x height` `u16` blocks, with `comp_pred8` either disjoint from `pred8`/`ref8` or equal to `ref8` with `ref_stride == width`. |
| `libaom/aom_dsp/variance.rs` | `fn aom_comp_mask_pred_c` | translated C | caller guarantees `pred`, `ref_0`, and `mask` cover `width x height` readable bytes at their respective strides, and `comp_pred` points to `width * height` writable bytes (either disjoint from the inputs, or equal to `ref_0` with `ref_stride == width` for in-place blending as used by `reconinter_enc`). |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_comp_mask_pred_c` | translated C | caller guarantees `comp_pred8`, `pred8`, and `ref8` are valid `CONVERT_TO_BYTEPTR` high-bitdepth handles and `mask` covers `width x height` bytes at `mask_stride`, with `comp_pred8` either disjoint from the inputs or equal to `ref8` with `ref_stride == width` for in-place blending. |
| `libaom/aom_dsp/variance.rs` | `fn aom_mse_wxh_16bit_c` | translated C | caller guarantees `dst` and `src` point to valid `w x h` strided buffers. |
| `libaom/aom_dsp/variance.rs` | `fn aom_mse_16xh_16bit_c` | translated C | caller guarantees `dst` covers `(16 / w) * w` columns by `h` rows at `dstride`, and `src` points to `(16 / w) * w * h` readable `u16` elements. |
| `libaom/aom_dsp/variance.rs` | `fn aom_mse_wxh_16bit_highbd_c` | translated C | caller guarantees `dst` and `src` point to valid `w x h` strided `u16` buffers. |
| `libaom/aom_dsp/variance.rs` | `fn aom_calc_variance_stat_c` | translated C | caller guarantees `src` points to a valid `bw x bh` strided byte buffer with `bw <= 128` and `bh <= 128`. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_calc_variance_stat_c` | translated C | caller guarantees `src` points to a valid `bw x bh` strided `u16` buffer with `bw <= 128` and `bh <= 128`. |
| `libaom/aom_dsp/variance.rs` | `fn variance_lbd_shim` | translated C | caller guarantees `a` and `b` point to valid `W x H` strided byte buffers and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn variance_hbd_shim` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` high-bitdepth handles covering `W x H` `u16`s at their strides and `sse` is valid for a `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn mse_lbd_shim` | translated C | caller guarantees `a` and `b` point to valid `W x H` strided byte buffers and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn mse_hbd_shim` | translated C | caller guarantees `src` and `ref_0` are valid `CONVERT_TO_BYTEPTR` high-bitdepth handles covering `W x H` `u16`s and `sse` is valid for a `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_variance128x128_c` | translated C | caller guarantees `a` and `b` point to valid 128x128 strided byte buffers and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_variance128x64_c` | translated C | caller guarantees `a` and `b` point to valid 128x64 strided byte buffers and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_variance64x128_c` | translated C | caller guarantees `a` and `b` point to valid 64x128 strided byte buffers and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_variance64x64_c` | translated C | caller guarantees `a` and `b` point to valid 64x64 strided byte buffers and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_variance64x32_c` | translated C | caller guarantees `a` and `b` point to valid 64x32 strided byte buffers and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_variance32x64_c` | translated C | caller guarantees `a` and `b` point to valid 32x64 strided byte buffers and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_variance32x32_c` | translated C | caller guarantees `a` and `b` point to valid 32x32 strided byte buffers and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_variance32x16_c` | translated C | caller guarantees `a` and `b` point to valid 32x16 strided byte buffers and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_variance16x32_c` | translated C | caller guarantees `a` and `b` point to valid 16x32 strided byte buffers and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_variance16x16_c` | translated C | caller guarantees `a` and `b` point to valid 16x16 strided byte buffers and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_variance16x8_c` | translated C | caller guarantees `a` and `b` point to valid 16x8 strided byte buffers and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_variance8x16_c` | translated C | caller guarantees `a` and `b` point to valid 8x16 strided byte buffers and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_variance8x8_c` | translated C | caller guarantees `a` and `b` point to valid 8x8 strided byte buffers and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_variance8x4_c` | translated C | caller guarantees `a` and `b` point to valid 8x4 strided byte buffers and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_variance4x8_c` | translated C | caller guarantees `a` and `b` point to valid 4x8 strided byte buffers and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_variance4x4_c` | translated C | caller guarantees `a` and `b` point to valid 4x4 strided byte buffers and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_variance4x16_c` | translated C | caller guarantees `a` and `b` point to valid 4x16 strided byte buffers and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_variance16x4_c` | translated C | caller guarantees `a` and `b` point to valid 16x4 strided byte buffers and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_variance8x32_c` | translated C | caller guarantees `a` and `b` point to valid 8x32 strided byte buffers and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_variance32x8_c` | translated C | caller guarantees `a` and `b` point to valid 32x8 strided byte buffers and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_variance16x64_c` | translated C | caller guarantees `a` and `b` point to valid 16x64 strided byte buffers and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_variance64x16_c` | translated C | caller guarantees `a` and `b` point to valid 64x16 strided byte buffers and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_8_variance128x128_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles covering 128x128 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_8_variance128x64_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles covering 128x64 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_8_variance64x128_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles covering 64x128 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_8_variance64x64_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles covering 64x64 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_8_variance64x32_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles covering 64x32 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_8_variance32x64_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles covering 32x64 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_8_variance32x32_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles covering 32x32 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_8_variance32x16_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles covering 32x16 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_8_variance16x32_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles covering 16x32 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_8_variance16x16_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles covering 16x16 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_8_variance16x8_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles covering 16x8 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_8_variance8x16_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles covering 8x16 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_8_variance8x8_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles covering 8x8 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_8_variance8x4_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles covering 8x4 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_8_variance4x8_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles covering 4x8 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_8_variance4x4_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles covering 4x4 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_8_variance4x16_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles covering 4x16 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_8_variance16x4_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles covering 16x4 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_8_variance8x32_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles covering 8x32 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_8_variance32x8_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles covering 32x8 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_8_variance16x64_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles covering 16x64 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_8_variance64x16_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles covering 64x16 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_10_variance128x128_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles covering 128x128 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_10_variance128x64_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles covering 128x64 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_10_variance64x128_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles covering 64x128 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_10_variance64x64_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles covering 64x64 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_10_variance64x32_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles covering 64x32 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_10_variance32x64_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles covering 32x64 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_10_variance32x32_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles covering 32x32 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_10_variance32x16_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles covering 32x16 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_10_variance16x32_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles covering 16x32 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_10_variance16x16_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles covering 16x16 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_10_variance16x8_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles covering 16x8 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_10_variance8x16_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles covering 8x16 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_10_variance8x8_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles covering 8x8 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_10_variance8x4_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles covering 8x4 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_10_variance4x8_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles covering 4x8 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_10_variance4x4_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles covering 4x4 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_10_variance4x16_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles covering 4x16 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_10_variance16x4_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles covering 16x4 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_10_variance8x32_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles covering 8x32 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_10_variance32x8_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles covering 32x8 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_10_variance16x64_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles covering 16x64 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_10_variance64x16_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles covering 64x16 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_12_variance128x128_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles covering 128x128 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_12_variance128x64_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles covering 128x64 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_12_variance64x128_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles covering 64x128 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_12_variance64x64_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles covering 64x64 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_12_variance64x32_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles covering 64x32 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_12_variance32x64_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles covering 32x64 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_12_variance32x32_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles covering 32x32 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_12_variance32x16_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles covering 32x16 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_12_variance16x32_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles covering 16x32 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_12_variance16x16_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles covering 16x16 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_12_variance16x8_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles covering 16x8 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_12_variance8x16_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles covering 8x16 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_12_variance8x8_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles covering 8x8 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_12_variance8x4_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles covering 8x4 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_12_variance4x8_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles covering 4x8 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_12_variance4x4_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles covering 4x4 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_12_variance4x16_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles covering 4x16 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_12_variance16x4_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles covering 16x4 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_12_variance8x32_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles covering 8x32 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_12_variance32x8_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles covering 32x8 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_12_variance16x64_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles covering 16x64 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_12_variance64x16_c` | translated C | caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles covering 64x16 `u16`s at their strides and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_mse16x16_c` | translated C | caller guarantees `a` and `b` point to valid 16x16 strided byte buffers and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_mse16x8_c` | translated C | caller guarantees `a` and `b` point to valid 16x8 strided byte buffers and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_mse8x16_c` | translated C | caller guarantees `a` and `b` point to valid 8x16 strided byte buffers and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_mse8x8_c` | translated C | caller guarantees `a` and `b` point to valid 8x8 strided byte buffers and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_8_mse16x16_c` | translated C | caller guarantees `src` and `ref_0` are valid `CONVERT_TO_BYTEPTR` 8-bit handles covering 16x16 `u16`s at their strides and `sse` is valid for a `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_8_mse16x8_c` | translated C | caller guarantees `src` and `ref_0` are valid `CONVERT_TO_BYTEPTR` 8-bit handles covering 16x8 `u16`s at their strides and `sse` is valid for a `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_8_mse8x16_c` | translated C | caller guarantees `src` and `ref_0` are valid `CONVERT_TO_BYTEPTR` 8-bit handles covering 8x16 `u16`s at their strides and `sse` is valid for a `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_8_mse8x8_c` | translated C | caller guarantees `src` and `ref_0` are valid `CONVERT_TO_BYTEPTR` 8-bit handles covering 8x8 `u16`s at their strides and `sse` is valid for a `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_10_mse16x16_c` | translated C | caller guarantees `src` and `ref_0` are valid `CONVERT_TO_BYTEPTR` 10-bit handles covering 16x16 `u16`s at their strides and `sse` is valid for a `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_10_mse16x8_c` | translated C | caller guarantees `src` and `ref_0` are valid `CONVERT_TO_BYTEPTR` 10-bit handles covering 16x8 `u16`s at their strides and `sse` is valid for a `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_10_mse8x16_c` | translated C | caller guarantees `src` and `ref_0` are valid `CONVERT_TO_BYTEPTR` 10-bit handles covering 8x16 `u16`s at their strides and `sse` is valid for a `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_10_mse8x8_c` | translated C | caller guarantees `src` and `ref_0` are valid `CONVERT_TO_BYTEPTR` 10-bit handles covering 8x8 `u16`s at their strides and `sse` is valid for a `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_12_mse16x16_c` | translated C | caller guarantees `src` and `ref_0` are valid `CONVERT_TO_BYTEPTR` 12-bit handles covering 16x16 `u16`s at their strides and `sse` is valid for a `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_12_mse16x8_c` | translated C | caller guarantees `src` and `ref_0` are valid `CONVERT_TO_BYTEPTR` 12-bit handles covering 16x8 `u16`s at their strides and `sse` is valid for a `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_12_mse8x16_c` | translated C | caller guarantees `src` and `ref_0` are valid `CONVERT_TO_BYTEPTR` 12-bit handles covering 8x16 `u16`s at their strides and `sse` is valid for a `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn aom_highbd_12_mse8x8_c` | translated C | caller guarantees `src` and `ref_0` are valid `CONVERT_TO_BYTEPTR` 12-bit handles covering 8x8 `u16`s at their strides and `sse` is valid for a `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn $sub_fn` | translated C | caller guarantees `a` covers `($w + 1) x ($h + 1)` bytes at `a_stride`, `b` covers `$w x $h` bytes at `b_stride`, `xoffset`/`yoffset` are in `0..8`, and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn $sub_avg_fn` | translated C | caller guarantees `a` covers `($w + 1) x ($h + 1)` bytes at `a_stride`, `b` covers `$w x $h` bytes at `b_stride`, `second_pred` covers `$w * $h` bytes, `xoffset`/`yoffset` are in `0..8`, and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn $masked_fn` | translated C | caller guarantees `src` covers `($w + 1) x ($h + 1)` bytes at `src_stride`, `ref_0` and `msk` cover `$w x $h` bytes at their strides, `second_pred` covers `$w * $h` bytes, `xoffset`/`yoffset` are in `0..8`, and `sse` is writable. |
| `libaom/aom_dsp/variance.rs` | `fn $obmc_fn` | translated C | caller guarantees `pre` covers `$w x $h` bytes at `pre_stride`, `wsrc` and `mask` each point to `$w * $h` readable `i32`s, and `sse` is writable. |
| `libaom/aom_dsp/variance.rs` | `fn $obmc_sub_fn` | translated C | caller guarantees `pre` covers `($w + 1) x ($h + 1)` bytes at `pre_stride`, `wsrc` and `mask` each point to `$w * $h` readable `i32`s, `xoffset`/`yoffset` are in `0..8`, and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn $highbd_sub_fn` | translated C | caller guarantees `src` and `dst` are valid `CONVERT_TO_BYTEPTR` handles covering `($w + 1) x ($h + 1)` and `$w x $h` `u16`s respectively, `xoffset`/`yoffset` are in `0..8`, and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn $highbd_sub_avg_fn` | translated C | caller guarantees `src`, `dst`, and `second_pred` are valid `CONVERT_TO_BYTEPTR` handles covering their required `u16` extents, `xoffset`/`yoffset` are in `0..8`, and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn $highbd_masked_fn` | translated C | caller guarantees `src`, `ref_0`, and `second_pred` are valid `CONVERT_TO_BYTEPTR` handles, `msk` covers `$w x $h` bytes at `msk_stride`, `xoffset`/`yoffset` are in `0..8`, and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn $highbd_obmc_fn` | translated C | caller guarantees `pre` is a valid `CONVERT_TO_BYTEPTR` handle covering `$w x $h` `u16`s at `pre_stride`, `wsrc` and `mask` each point to `$w * $h` readable `i32`s, and `sse` is valid for a single `u32` write. |
| `libaom/aom_dsp/variance.rs` | `fn $highbd_obmc_sub_fn` | translated C | caller guarantees `pre` is a valid `CONVERT_TO_BYTEPTR` handle covering `($w + 1) x ($h + 1)` `u16`s at `pre_stride`, `wsrc` and `mask` each point to `$w * $h` readable `i32`s, `xoffset`/`yoffset` are in `0..8`, and `sse` is writable. |
| `libaom/aom_ports/x86.rs` | `fn xgetbv` | translated C | XGETBV needs CR4.OSXSAVE, which CPUID.1:ECX bit 27 (OSXSAVE) reports and the OS can set only on a CPU with XSAVE, the feature `read_xcr` enables. The original calls xgetbv() only inside its branch that requires CPUID.1:ECX bits 27 and 28; the callers keep that branch. |
| `libaom/aom_util/aom_thread.rs` | `fn thread_entry` | translated C | `arg` is a live `*mut AVxWorkerImpl` initialized by `reset` whose `mutex`, `cond`, `state`, and immutable `thread_name` stay valid until this entry returns and `end` joins the thread. Any `AVxWorkerHook` submitted via `launch` satisfies its caller-guaranteed data-pointer validity until `sync` or `end`. |
| `libaom/aom_util/aom_thread.rs` | `fn init` | translated C | caller guarantees `worker` is a valid, exclusively owned pointer to writable (possibly uninitialized) `AVxWorker` storage. |
| `libaom/aom_util/aom_thread.rs` | `fn sync` | translated C | caller guarantees `worker` points to a valid initialized `AVxWorker` whose `impl_` (if non-null) was created by `reset` and has not been passed to `end`. No `&mut AVxWorker` reference is held across the condvar wait, so nested worker hooks inspecting `worker` through raw pointers never alias an active unique reference. |
| `libaom/aom_util/aom_thread.rs` | `fn reset` | translated C | caller guarantees `worker` points to a valid initialized `AVxWorker` whose `impl_` (if non-null) was created by `reset` and has not been passed to `end`, and whose `thread_name` (if non-null) points to a valid NUL-terminated C string. No `&mut AVxWorker` reference is held across the condvar wait or thread creation. |
| `libaom/aom_util/aom_thread.rs` | `fn execute` | translated C | caller guarantees `worker` points to a valid initialized `AVxWorker` whose `hook`, `data1`, and `data2` (when `hook` is `Some`) satisfy the `AVxWorkerHook` contract for synchronous execution. Fields are accessed via raw pointers so hooks that re-enter `worker` do not alias a live `&mut`. |
| `libaom/aom_util/aom_thread.rs` | `fn launch` | translated C | caller guarantees `worker` points to a valid initialized `AVxWorker` whose `impl_` (if non-null) was created by `reset` and has not been passed to `end`, and whose `hook`, `data1`, and `data2` remain valid until `sync` or `end` completes. No `&mut AVxWorker` reference is held across the condvar wait. |
| `libaom/aom_util/aom_thread.rs` | `fn end` | translated C | caller guarantees `worker` points to a valid initialized `AVxWorker` whose `impl_` (if non-null) was created by `reset` and has not yet been passed to `end`. No `&mut AVxWorker` reference is held across the condvar wait or thread join. |
| `libaom/aom_util/aom_thread.rs` | `fn aom_set_worker_interface` | translated C | caller guarantees `winterface`, when non-null, is valid for reads of `AVxWorkerInterface`, and synchronizes calls with any concurrent readers of `aom_get_worker_interface()`. |
| `libaom/av1/common/av1_inv_txfm1d.rs` | `fn av1_idct4` | translated C | caller guarantees `input` points to 4 readable `i32` values, `output` points to 4 writable (possibly uninitialized) `i32` values distinct from `input`, and `stage_range` points to at least 4 readable `i8` values. |
| `libaom/av1/common/av1_inv_txfm1d.rs` | `fn av1_idct8` | translated C | caller guarantees `input` points to 8 readable `i32` values, `output` points to 8 writable (possibly uninitialized) `i32` values distinct from `input`, and `stage_range` points to at least 6 readable `i8` values. |
| `libaom/av1/common/av1_inv_txfm1d.rs` | `fn av1_idct16` | translated C | caller guarantees `input` points to 16 readable `i32` values, `output` points to 16 writable (possibly uninitialized) `i32` values distinct from `input`, and `stage_range` points to at least 8 readable `i8` values. |
| `libaom/av1/common/av1_inv_txfm1d.rs` | `fn av1_idct32` | translated C | caller guarantees `input` points to 32 readable `i32` values, `output` points to 32 writable (possibly uninitialized) `i32` values distinct from `input`, and `stage_range` points to at least 10 readable `i8` values. |
| `libaom/av1/common/av1_inv_txfm1d.rs` | `fn av1_idct64` | translated C | caller guarantees `input` points to 64 readable `i32` values, `output` points to 64 writable (possibly uninitialized) `i32` values distinct from `input`, and `stage_range` points to at least 12 readable `i8` values. |
| `libaom/av1/common/av1_inv_txfm1d.rs` | `fn av1_iadst4` | translated C | caller guarantees `input` points to 4 readable `i32` values, `output` points to 4 writable (possibly uninitialized) `i32` values, `stage_range` is unused. |
| `libaom/av1/common/av1_inv_txfm1d.rs` | `fn av1_iadst8` | translated C | caller guarantees `input` points to 8 readable `i32` values, `output` points to 8 writable (possibly uninitialized) `i32` values distinct from `input`, and `stage_range` points to at least 6 readable `i8` values. |
| `libaom/av1/common/av1_inv_txfm1d.rs` | `fn av1_iadst16` | translated C | caller guarantees `input` points to 16 readable `i32` values, `output` points to 16 writable (possibly uninitialized) `i32` values distinct from `input`, and `stage_range` points to at least 8 readable `i8` values. |
| `libaom/av1/common/av1_inv_txfm1d.rs` | `fn av1_iidentity4_c` | translated C | caller guarantees `input` points to 4 readable `i32` values, `output` points to 4 writable (possibly uninitialized) `i32` values, and `stage_range` points to at least 1 readable `i8` value. |
| `libaom/av1/common/av1_inv_txfm1d.rs` | `fn av1_iidentity8_c` | translated C | caller guarantees `input` points to 8 readable `i32` values, `output` points to 8 writable (possibly uninitialized) `i32` values, `stage_range` is unused. |
| `libaom/av1/common/av1_inv_txfm1d.rs` | `fn av1_iidentity16_c` | translated C | caller guarantees `input` points to 16 readable `i32` values, `output` points to 16 writable (possibly uninitialized) `i32` values, and `stage_range` points to at least 1 readable `i8` value. |
| `libaom/av1/common/av1_inv_txfm2d.rs` | `fn inv_txfm2d_add_raw` | translated C | caller guarantees `input` points to `W.min(32) * H.min(32)` readable `i32` coefficients, `output` points to `H` readable and writable rows of `W` `u16` pixels at `stride`, and `tx_size` has dimensions `W x H`. |
| `libaom/av1/common/av1_inv_txfm2d.rs` | `fn av1_inv_txfm2d_add_4x8_c` | translated C | caller guarantees `input` points to 32 readable `i32` coefficients and `output` points to 8 readable and writable rows of 4 `u16` pixels at `stride`. |
| `libaom/av1/common/av1_inv_txfm2d.rs` | `fn av1_inv_txfm2d_add_8x4_c` | translated C | caller guarantees `input` points to 32 readable `i32` coefficients and `output` points to 4 readable and writable rows of 8 `u16` pixels at `stride`. |
| `libaom/av1/common/av1_inv_txfm2d.rs` | `fn av1_inv_txfm2d_add_8x16_c` | translated C | caller guarantees `input` points to 128 readable `i32` coefficients and `output` points to 16 readable and writable rows of 8 `u16` pixels at `stride`. |
| `libaom/av1/common/av1_inv_txfm2d.rs` | `fn av1_inv_txfm2d_add_16x8_c` | translated C | caller guarantees `input` points to 128 readable `i32` coefficients and `output` points to 8 readable and writable rows of 16 `u16` pixels at `stride`. |
| `libaom/av1/common/av1_inv_txfm2d.rs` | `fn av1_inv_txfm2d_add_16x32_c` | translated C | caller guarantees `input` points to 512 readable `i32` coefficients and `output` points to 32 readable and writable rows of 16 `u16` pixels at `stride`. |
| `libaom/av1/common/av1_inv_txfm2d.rs` | `fn av1_inv_txfm2d_add_32x16_c` | translated C | caller guarantees `input` points to 512 readable `i32` coefficients and `output` points to 16 readable and writable rows of 32 `u16` pixels at `stride`. |
| `libaom/av1/common/av1_inv_txfm2d.rs` | `fn av1_inv_txfm2d_add_4x4_c` | translated C | caller guarantees `input` points to 16 readable `i32` coefficients and `output` points to 4 readable and writable rows of 4 `u16` pixels at `stride`. |
| `libaom/av1/common/av1_inv_txfm2d.rs` | `fn av1_inv_txfm2d_add_8x8_c` | translated C | caller guarantees `input` points to 64 readable `i32` coefficients and `output` points to 8 readable and writable rows of 8 `u16` pixels at `stride`. |
| `libaom/av1/common/av1_inv_txfm2d.rs` | `fn av1_inv_txfm2d_add_16x16_c` | translated C | caller guarantees `input` points to 256 readable `i32` coefficients and `output` points to 16 readable and writable rows of 16 `u16` pixels at `stride`. |
| `libaom/av1/common/av1_inv_txfm2d.rs` | `fn av1_inv_txfm2d_add_32x32_c` | translated C | caller guarantees `input` points to 1024 readable `i32` coefficients and `output` points to 32 readable and writable rows of 32 `u16` pixels at `stride`. |
| `libaom/av1/common/av1_inv_txfm2d.rs` | `fn av1_inv_txfm2d_add_64x64_c` | translated C | caller guarantees `input` points to 1024 readable `i32` coefficients (upper-left 32x32 quadrant) and `output` points to 64 readable and writable rows of 64 `u16` pixels at `stride`. |
| `libaom/av1/common/av1_inv_txfm2d.rs` | `fn av1_inv_txfm2d_add_64x32_c` | translated C | caller guarantees `input` points to 1024 readable `i32` coefficients (left 32x32 half) and `output` points to 32 readable and writable rows of 64 `u16` pixels at `stride`. |
| `libaom/av1/common/av1_inv_txfm2d.rs` | `fn av1_inv_txfm2d_add_32x64_c` | translated C | caller guarantees `input` points to 1024 readable `i32` coefficients (top 32x32 half) and `output` points to 64 readable and writable rows of 32 `u16` pixels at `stride`. |
| `libaom/av1/common/av1_inv_txfm2d.rs` | `fn av1_inv_txfm2d_add_16x64_c` | translated C | caller guarantees `input` points to 512 readable `i32` coefficients (top 16x32 half) and `output` points to 64 readable and writable rows of 16 `u16` pixels at `stride`. |
| `libaom/av1/common/av1_inv_txfm2d.rs` | `fn av1_inv_txfm2d_add_64x16_c` | translated C | caller guarantees `input` points to 512 readable `i32` coefficients (left 32x16 half) and `output` points to 16 readable and writable rows of 64 `u16` pixels at `stride`. |
| `libaom/av1/common/av1_inv_txfm2d.rs` | `fn av1_inv_txfm2d_add_4x16_c` | translated C | caller guarantees `input` points to 64 readable `i32` coefficients and `output` points to 16 readable and writable rows of 4 `u16` pixels at `stride`. |
| `libaom/av1/common/av1_inv_txfm2d.rs` | `fn av1_inv_txfm2d_add_16x4_c` | translated C | caller guarantees `input` points to 64 readable `i32` coefficients and `output` points to 4 readable and writable rows of 16 `u16` pixels at `stride`. |
| `libaom/av1/common/av1_inv_txfm2d.rs` | `fn av1_inv_txfm2d_add_8x32_c` | translated C | caller guarantees `input` points to 256 readable `i32` coefficients and `output` points to 32 readable and writable rows of 8 `u16` pixels at `stride`. |
| `libaom/av1/common/av1_inv_txfm2d.rs` | `fn av1_inv_txfm2d_add_32x8_c` | translated C | caller guarantees `input` points to 256 readable `i32` coefficients and `output` points to 8 readable and writable rows of 32 `u16` pixels at `stride`. |
| `libaom/av1/common/av1_txfm.rs` | `fn av1_round_shift_array_c` | translated C | caller guarantees that when `size > 0 && bit != 0`, `arr` points to `size` initialized, writable `i32` elements. |
| `libaom/av1/common/av1_txfm.rs` | `fn get_flip_cfg` | translated C | caller guarantees `ud_flip` and `lr_flip` are valid, writable pointers to `i32`. |
| `libaom/av1/common/av1_txfm.rs` | `fn set_flip_cfg` | translated C | caller guarantees `cfg` is a valid, writable pointer to `TXFM_2D_FLIP_CFG`. |
| `libaom/av1/common/cfl.rs` | `fn cfl_subtract_average_c` | translated C | caller guarantees `src` is aligned for `u16` and initialized for `(H - 1) * 32 + W` elements, `dst` is aligned for `i16` and writable (possibly uninitialized) for `(H - 1) * 32 + W` elements, and `src` and `dst` do not overlap. |
| `libaom/av1/common/cfl.rs` | `fn cfl_predict_lbd_c` | translated C | caller guarantees `pred_buf_q3` is aligned for `i16` and initialized for `(H - 1) * 32 + W` elements, `dst` has `H` initialized writable rows of `W` `u8` elements separated by `dst_stride` elements, and `pred_buf_q3` does not overlap `dst`. |
| `libaom/av1/common/cfl.rs` | `fn cfl_predict_hbd_c` | translated C | caller guarantees `pred_buf_q3` is aligned for `i16` and initialized for `(H - 1) * 32 + W` elements, `dst` is aligned for `u16` and has `H` initialized writable rows of `W` `u16` elements separated by `dst_stride` elements, and `pred_buf_q3` does not overlap `dst`. |
| `libaom/av1/common/cfl.rs` | `fn cfl_subsample_420_c` | translated C | caller guarantees `input` is aligned for `T` and has `H` initialized readable rows of `W` elements separated by `input_stride` elements, `output_q3` is aligned for `u16` and has `H / 2` writable (possibly uninitialized) rows of `W / 2` elements at stride 32, and `input` does not overlap `output_q3`. |
| `libaom/av1/common/cfl.rs` | `fn cfl_subsample_422_c` | translated C | caller guarantees `input` is aligned for `T` and has `H` initialized readable rows of `W` elements separated by `input_stride` elements, `output_q3` is aligned for `u16` and has `H` writable (possibly uninitialized) rows of `W / 2` elements at stride 32, and `input` does not overlap `output_q3`. |
| `libaom/av1/common/cfl.rs` | `fn cfl_subsample_444_c` | translated C | caller guarantees `input` is aligned for `T` and has `H` initialized readable rows of `W` elements separated by `input_stride` elements, `output_q3` is aligned for `u16` and has `H` writable (possibly uninitialized) rows of `W` elements at stride 32, and `input` does not overlap `output_q3`. |
| `libaom/av1/common/cfl.rs` | `fn is_cfl_allowed` | translated C | caller guarantees `xd` and `*xd.mi` point to valid initialized structs. |
| `libaom/av1/common/cfl.rs` | `fn clear_cfl_dc_pred_cache_flags` | translated C | caller guarantees `cfl` points to a valid, exclusively accessible `CFL_CTX`. |
| `libaom/av1/common/cfl.rs` | `fn cfl_init` | translated C | caller guarantees `cfl` is valid and exclusively accessible, and `seq_params` is valid. |
| `libaom/av1/common/cfl.rs` | `fn cfl_store_dc_pred` | translated C | caller guarantees `xd` is valid and exclusively accessible, `pred_plane < 2`, `0 <= width <= 32`, and `input` points to `width` initialized `u8` (or packed short-pointer `u16` when HBD) elements. |
| `libaom/av1/common/cfl.rs` | `fn cfl_load_dc_pred` | translated C | caller guarantees `xd` is valid, `pred_plane < 2`, `tx_size` has width and height `<= 32`, and `dst` points to `height` writable (possibly uninitialized) rows of `width` `u8` (or aligned packed short-pointer `u16` when HBD) elements at stride `dst_stride`. |
| `libaom/av1/common/cfl.rs` | `fn av1_cfl_predict_block` | translated C | caller guarantees `xd` and `*xd.mi` are valid, CfL is allowed for the block, `dst` holds initialized DC predictions for `tx_size` at `dst_stride` (packed short-pointer when HBD), and `av1_rtcd()` has initialized the CfL RTCD function pointers. |
| `libaom/av1/common/cfl.rs` | `fn cfl_store` | translated C | caller guarantees `cfl` is valid and exclusively accessible, `input` points to `tx_size` initialized luma pixels at `input_stride` (packed short-pointer when `use_hbd`), and `av1_rtcd()` has initialized the CfL subsampling RTCD function pointers. |
| `libaom/av1/common/cfl.rs` | `fn cfl_store_tx` | translated C | caller guarantees `xd` is valid and exclusively accessible, `xd.plane[0].dst.buf` has initialized reconstructed luma pixels covering `(row, col)` for `tx_size`, and `av1_rtcd()` has initialized the CfL RTCD function pointers. |
| `libaom/av1/common/cfl.rs` | `fn cfl_store_block` | translated C | caller guarantees `xd` is valid and exclusively accessible, `xd.plane[0].dst.buf` has initialized reconstructed luma pixels for the block, and `av1_rtcd()` has initialized the CfL RTCD function pointers. |
| `libaom/av1/common/cfl.rs` | `fn store_cfl_required` | translated C | caller guarantees `cm`, `cm.seq_params`, `xd`, and `*xd.mi` are valid. |
| `libaom/av1/common/idct.rs` | `fn av1_highbd_iwht4x4_add` | translated C | caller guarantees `input` points to 16 readable `tran_low_t` coefficients when `eob > 1` (or 1 when `eob <= 1`), and `dest` is a `CONVERT_TO_BYTEPTR`-encoded pointer to 4 readable and writable rows of 4 `u16` pixels at `stride`. |
| `libaom/av1/common/idct.rs` | `fn av1_highbd_inv_txfm_add_c` | translated C | caller guarantees `txfm_param` points to a valid `TxfmParam`, `input` points to enough readable `tran_low_t` coefficients for `txfm_param.tx_size` (or 1 for lossless `eob <= 1`), and `dest` is a `CONVERT_TO_BYTEPTR`-encoded pointer to `tx_size_high` readable and writable rows of `tx_size_wide` `u16` pixels at `stride`. |
| `libaom/av1/common/idct.rs` | `fn av1_inv_txfm_add_c` | translated C | caller guarantees `txfm_param` points to a valid `TxfmParam` with `bd == 8`, `dqcoeff` points to enough readable `tran_low_t` coefficients for `txfm_param.tx_size`, `dst` points to `tx_size_high` readable and writable rows of `tx_size_wide` `u8` pixels at `stride`, and `av1_highbd_inv_txfm_add` has been initialized by RTCD setup. |
| `libaom/av1/common/idct.rs` | `fn av1_inverse_transform_block` | translated C | caller guarantees `xd` points to a valid `MACROBLOCKD` whose `mi[0]` and `cur_buf` are valid, `dqcoeff` points to enough readable `tran_low_t` coefficients for `tx_size`, `dst` points to `tx_size_high` readable and writable rows of `tx_size_wide` pixels (`u8`, or `CONVERT_TO_BYTEPTR`-encoded `u16` when high-bitdepth) at `stride`, and RTCD pointers are initialized. |
| `libaom/av1/common/pred_common.rs` | `fn av1_get_pred_context_switchable_interp` | translated C | caller guarantees `xd` is valid and `xd.mi` points to a valid `MB_MODE_INFO` pointer; when `xd.left_available` is true, `xd.mi.offset(-1)` holds a valid `MB_MODE_INFO` pointer; when `xd.up_available` is true, `xd.mi.offset(-xd.mi_stride as isize)` holds a valid pointer. |
| `libaom/av1/common/pred_common.rs` | `fn av1_get_palette_cache` | translated C | caller guarantees `xd` is valid, any non-null `xd.above_mbmi` / `xd.left_mbmi` point to valid `MB_MODE_INFO` structs, and when at least one neighbor has a non-empty palette for `plane`, `cache` is properly aligned for `u16` and writable for up to `2 * PALETTE_MAX_SIZE` (or at least `above_n + left_n`) elements. |
| `libaom/av1/common/pred_common.rs` | `fn av1_get_intra_inter_context` | translated C | caller guarantees `xd` is valid, and `xd.above_mbmi` / `xd.left_mbmi` are valid when `xd.up_available` / `xd.left_available` are respectively true. |
| `libaom/av1/common/pred_common.rs` | `fn av1_get_reference_mode_context` | translated C | caller guarantees `xd` is valid, and `xd.above_mbmi` / `xd.left_mbmi` are valid when `xd.up_available` / `xd.left_available` are respectively true. |
| `libaom/av1/common/pred_common.rs` | `fn av1_get_comp_reference_type_context` | translated C | caller guarantees `xd` is valid, and `xd.above_mbmi` / `xd.left_mbmi` are valid when `xd.up_available` / `xd.left_available` are respectively true. |
| `libaom/av1/common/pred_common.rs` | `fn av1_get_pred_context_uni_comp_ref_p` | translated C | caller guarantees `xd` points to a valid `MACROBLOCKD`. |
| `libaom/av1/common/pred_common.rs` | `fn av1_get_pred_context_uni_comp_ref_p1` | translated C | caller guarantees `xd` points to a valid `MACROBLOCKD`. |
| `libaom/av1/common/pred_common.rs` | `fn av1_get_pred_context_uni_comp_ref_p2` | translated C | caller guarantees `xd` points to a valid `MACROBLOCKD`. |
| `libaom/av1/common/pred_common.rs` | `fn av1_get_pred_context_comp_ref_p` | translated C | caller guarantees `xd` points to a valid `MACROBLOCKD`. |
| `libaom/av1/common/pred_common.rs` | `fn av1_get_pred_context_comp_ref_p1` | translated C | caller guarantees `xd` points to a valid `MACROBLOCKD`. |
| `libaom/av1/common/pred_common.rs` | `fn av1_get_pred_context_comp_ref_p2` | translated C | caller guarantees `xd` points to a valid `MACROBLOCKD`. |
| `libaom/av1/common/pred_common.rs` | `fn av1_get_pred_context_comp_bwdref_p` | translated C | caller guarantees `xd` points to a valid `MACROBLOCKD`. |
| `libaom/av1/common/pred_common.rs` | `fn av1_get_pred_context_comp_bwdref_p1` | translated C | caller guarantees `xd` points to a valid `MACROBLOCKD`. |
| `libaom/av1/common/pred_common.rs` | `fn av1_get_pred_context_single_ref_p1` | translated C | caller guarantees `xd` points to a valid `MACROBLOCKD`. |
| `libaom/av1/common/pred_common.rs` | `fn av1_get_pred_context_single_ref_p2` | translated C | caller guarantees `xd` points to a valid `MACROBLOCKD`. |
| `libaom/av1/common/pred_common.rs` | `fn av1_get_pred_context_single_ref_p3` | translated C | caller guarantees `xd` points to a valid `MACROBLOCKD`. |
| `libaom/av1/common/pred_common.rs` | `fn av1_get_pred_context_single_ref_p4` | translated C | caller guarantees `xd` points to a valid `MACROBLOCKD`. |
| `libaom/av1/common/pred_common.rs` | `fn av1_get_pred_context_single_ref_p5` | translated C | caller guarantees `xd` points to a valid `MACROBLOCKD`. |
| `libaom/av1/common/pred_common.rs` | `fn av1_get_pred_context_single_ref_p6` | translated C | caller guarantees `xd` points to a valid `MACROBLOCKD`. |
| `libaom/av1/common/pred_common.rs` | `fn av1_get_comp_reference_type_cdf` | translated C | caller guarantees `xd` and `xd.tile_ctx` are valid, and `xd.above_mbmi` / `xd.left_mbmi` are valid when `xd.up_available` / `xd.left_available` are true. |
| `libaom/av1/common/pred_common.rs` | `fn av1_get_palette_mode_ctx` | translated C | caller guarantees `xd` is valid and any non-null `xd.above_mbmi` / `xd.left_mbmi` point to valid `MB_MODE_INFO` structs. |
| `libaom/av1/common/pred_common.rs` | `fn av1_get_pred_cdf_comp_bwdref_p` | translated C | caller guarantees `xd` and `xd.tile_ctx` are valid. |
| `libaom/av1/common/pred_common.rs` | `fn av1_get_pred_cdf_comp_bwdref_p1` | translated C | caller guarantees `xd` and `xd.tile_ctx` are valid. |
| `libaom/av1/common/pred_common.rs` | `fn av1_get_pred_cdf_comp_ref_p` | translated C | caller guarantees `xd` and `xd.tile_ctx` are valid. |
| `libaom/av1/common/pred_common.rs` | `fn av1_get_pred_cdf_comp_ref_p1` | translated C | caller guarantees `xd` and `xd.tile_ctx` are valid. |
| `libaom/av1/common/pred_common.rs` | `fn av1_get_pred_cdf_comp_ref_p2` | translated C | caller guarantees `xd` and `xd.tile_ctx` are valid. |
| `libaom/av1/common/pred_common.rs` | `fn av1_get_pred_cdf_single_ref_p1` | translated C | caller guarantees `xd` and `xd.tile_ctx` are valid. |
| `libaom/av1/common/pred_common.rs` | `fn av1_get_pred_cdf_single_ref_p2` | translated C | caller guarantees `xd` and `xd.tile_ctx` are valid. |
| `libaom/av1/common/pred_common.rs` | `fn av1_get_pred_cdf_single_ref_p3` | translated C | caller guarantees `xd` and `xd.tile_ctx` are valid. |
| `libaom/av1/common/pred_common.rs` | `fn av1_get_pred_cdf_single_ref_p4` | translated C | caller guarantees `xd` and `xd.tile_ctx` are valid. |
| `libaom/av1/common/pred_common.rs` | `fn av1_get_pred_cdf_single_ref_p5` | translated C | caller guarantees `xd` and `xd.tile_ctx` are valid. |
| `libaom/av1/common/pred_common.rs` | `fn av1_get_pred_cdf_single_ref_p6` | translated C | caller guarantees `xd` and `xd.tile_ctx` are valid. |
| `libaom/av1/common/pred_common.rs` | `fn av1_get_pred_cdf_uni_comp_ref_p` | translated C | caller guarantees `xd` and `xd.tile_ctx` are valid. |
| `libaom/av1/common/pred_common.rs` | `fn av1_get_pred_cdf_uni_comp_ref_p1` | translated C | caller guarantees `xd` and `xd.tile_ctx` are valid. |
| `libaom/av1/common/pred_common.rs` | `fn av1_get_pred_cdf_uni_comp_ref_p2` | translated C | caller guarantees `xd` and `xd.tile_ctx` are valid. |
| `libaom/av1/common/pred_common.rs` | `fn av1_get_pred_context_seg_id` | translated C | caller guarantees `xd` is valid and any non-null `xd.above_mbmi` / `xd.left_mbmi` point to valid `MB_MODE_INFO` structs. |
| `libaom/av1/common/pred_common.rs` | `fn av1_get_reference_mode_cdf` | translated C | caller guarantees `xd` and `xd.tile_ctx` are valid, and `xd.above_mbmi` / `xd.left_mbmi` are valid when `xd.up_available` / `xd.left_available` are true. |
| `libaom/av1/common/pred_common.rs` | `fn av1_get_skip_mode_context` | translated C | caller guarantees `xd` is valid and any non-null `xd.above_mbmi` / `xd.left_mbmi` point to valid `MB_MODE_INFO` structs. |
| `libaom/av1/common/pred_common.rs` | `fn av1_get_skip_txfm_context` | translated C | caller guarantees `xd` is valid and any non-null `xd.above_mbmi` / `xd.left_mbmi` point to valid `MB_MODE_INFO` structs. |
| `libaom/av1/common/pred_common.rs` | `fn av1_get_spatial_seg_pred` | translated C | caller guarantees `cm`, `cm.cur_frame`, and `xd` are valid, `cdf_index` is aligned and writable for `i32`, and for each available neighbor (`xd.up_available`, `xd.left_available`) the addressed `BLOCK_4X4` cell in `cm.cur_frame.seg_map` (stride `cm.mi_params.mi_cols`) is valid, initialized, and has no concurrent writes from other tile threads. |
| `libaom/av1/common/pred_common.rs` | `fn get_comp_group_idx_context` | translated C | caller guarantees `xd` is valid and any non-null `xd.above_mbmi` / `xd.left_mbmi` point to valid `MB_MODE_INFO` structs. |
| `libaom/av1/common/pred_common.rs` | `fn get_comp_index_context` | translated C | caller guarantees `cm`, `cm.cur_frame`, `cm.seq_params`, `xd`, and `*xd.mi` are valid, and any non-null `xd.above_mbmi` / `xd.left_mbmi` point to valid `MB_MODE_INFO` structs. |
| `libaom/av1/common/pred_common.rs` | `fn get_segment_id` | translated C | caller guarantees `mi_params` is valid, the clipped block's rows `(mi_row..mi_row + ymis, mi_col..mi_col + xmis)` in `segment_ids` (stride `mi_params.mi_cols`) point to valid initialized `u8` entries, and no other thread concurrently writes to the addressed block's bytes. Never creates a shared reference to bytes outside the addressed block. |
| `libaom/av1/common/pred_common.rs` | `fn get_tx_size_context` | translated C | caller guarantees `xd` and `*xd.mi` are valid; when `xd.up_available` is true, `xd.above_mbmi` and `xd.above_txfm_context` are valid; when `xd.left_available` is true, `xd.left_mbmi` and `xd.left_txfm_context` are valid. |
| `libaom/av1/common/reconintra.rs` | `fn resolve_predictors` | translated C | caller guarantees `aom_dsp_rtcd()` has already completed (synchronizing all `aom_dsp` RTCD static function pointers via `std::sync::Once`), so dereferencing every `PredEntry::Rtcd` pointer is valid and race-free. |
| `libaom/av1/common/reconintra.rs` | `unsafe` block in `predictors` | translated C | `aom_dsp_rtcd()` initializes all `aom_dsp` RTCD static function pointers once under `std::sync::Once`, establishing a happens-before edge before `resolve_predictors` reads those statics. |
| `libaom/av1/common/reconintra.rs` | `fn dr_prediction_z1_raw` | translated C | caller guarantees `dst` is aligned for `T` and has `bh` writable (possibly uninitialized) rows of `bw` elements separated by `stride`, `above` is aligned for `T` and initialized for `((bw + bh - 1) << upsample_above) + 1` elements, and `dst` does not overlap `above`. |
| `libaom/av1/common/reconintra.rs` | `fn dr_prediction_z2_raw` | translated C | caller guarantees `dst`, `above`, and `left` are aligned for `T`, `dst` has `bh` writable (possibly uninitialized) rows of `bw` elements at `stride`, `above` is initialized from `-(1 << upsample_above)` through `(bw << upsample_above) - (1 << upsample_above)`, `left` is initialized from `-(1 << upsample_left)` through `(bh << upsample_left) - (1 << upsample_left)`, and `dst` does not overlap `above` or `left`. |
| `libaom/av1/common/reconintra.rs` | `fn dr_prediction_z3_raw` | translated C | caller guarantees `dst` is aligned for `T` and has `bh` writable (possibly uninitialized) rows of `bw` elements separated by `stride`, `left` is aligned for `T` and initialized for `((bw + bh - 1) << upsample_left) + 1` elements, and `dst` does not overlap `left`. |
| `libaom/av1/common/reconintra.rs` | `fn filter_intra_predictor_raw` | translated C | caller guarantees `dst` is aligned for `T` and has `bh` writable (possibly uninitialized) rows of `bw` elements at `stride`, `above` is initialized from `-1..bw`, `left` is initialized for `0..bh`, `mode < 5`, and `dst` does not overlap `above` or `left`. |
| `libaom/av1/common/reconintra.rs` | `fn upsample_intra_edge_raw` | translated C | caller guarantees `p` is aligned for `T`, `p.offset(-1)` through `p.add(sz - 1)` are initialized and readable, and `p.offset(-2)` through `p.add(2 * sz - 2)` are writable (possibly uninitialized). |
| `libaom/av1/common/reconintra.rs` | `fn av1_dr_prediction_z1_c` | translated C | caller guarantees `dst` has `bh` writable rows of `bw` `u8` at `stride` and `above` has `((bw + bh - 1) << upsample_above) + 1` initialized `u8` not overlapping `dst`. |
| `libaom/av1/common/reconintra.rs` | `fn av1_dr_prediction_z2_c` | translated C | caller guarantees `dst` has `bh` writable rows of `bw` `u8` at `stride`, `above` has initialized `u8` at `-(1 << upsample_above)..=(bw << upsample_above) - (1 << upsample_above)`, `left` has initialized `u8` at `-(1 << upsample_left)..=(bh << upsample_left) - (1 << upsample_left)`, and `dst` does not overlap `above` or `left`. |
| `libaom/av1/common/reconintra.rs` | `fn av1_dr_prediction_z3_c` | translated C | caller guarantees `dst` has `bh` writable rows of `bw` `u8` at `stride` and `left` has `((bw + bh - 1) << upsample_left) + 1` initialized `u8` not overlapping `dst`. |
| `libaom/av1/common/reconintra.rs` | `fn av1_highbd_dr_prediction_z1_c` | translated C | caller guarantees `dst` and `above` are aligned for `u16`, `dst` has `bh` writable rows of `bw` `u16` at `stride`, `above` has `((bw + bh - 1) << upsample_above) + 1` initialized `u16`, and `dst` does not overlap `above`. |
| `libaom/av1/common/reconintra.rs` | `fn av1_highbd_dr_prediction_z2_c` | translated C | caller guarantees `dst`, `above`, and `left` are aligned for `u16`, `dst` has `bh` writable rows of `bw` `u16` at `stride`, `above` and `left` are initialized over the full Z2 reference ranges, and `dst` does not overlap `above` or `left`. |
| `libaom/av1/common/reconintra.rs` | `fn av1_highbd_dr_prediction_z3_c` | translated C | caller guarantees `dst` and `left` are aligned for `u16`, `dst` has `bh` writable rows of `bw` `u16` at `stride`, `left` has `((bw + bh - 1) << upsample_left) + 1` initialized `u16`, and `dst` does not overlap `left`. |
| `libaom/av1/common/reconintra.rs` | `fn av1_filter_intra_predictor_c` | translated C | caller guarantees `dst` has `tx_size_high[tx_size]` writable rows of `tx_size_wide[tx_size]` `u8` at `stride`, `above` is initialized for `-1..bw`, `left` is initialized for `0..bh`, `mode < 5`, and `dst` does not overlap `above` or `left`. |
| `libaom/av1/common/reconintra.rs` | `fn av1_filter_intra_edge_c` | translated C | caller guarantees `p` points to `sz` (`0 <= sz <= 129`) initialized writable `u8` elements and `strength` is in `0..=3`. |
| `libaom/av1/common/reconintra.rs` | `fn av1_upsample_intra_edge_c` | translated C | caller guarantees `p` is initialized for `-1..sz` (`0 <= sz <= 16`) and writable (possibly uninitialized) for `-2..=(2 * sz - 2)`. |
| `libaom/av1/common/reconintra.rs` | `fn av1_highbd_filter_intra_edge_c` | translated C | caller guarantees `p` is aligned for `u16`, points to `sz` (`0 <= sz <= 129`) initialized writable `u16` elements, and `strength` is in `0..=3`. |
| `libaom/av1/common/reconintra.rs` | `fn av1_highbd_upsample_intra_edge_c` | translated C | caller guarantees `p` is aligned for `u16`, initialized for `-1..sz` (`0 <= sz <= 16`), and writable (possibly uninitialized) for `-2..=(2 * sz - 2)`. |
| `libaom/av1/common/reconintra.rs` | `fn fill_block_raw` | translated C | caller guarantees `dst` is aligned for `T` and has `bh` writable (possibly uninitialized) rows of `bw` elements separated by `dst_stride`. |
| `libaom/av1/common/reconintra.rs` | `fn load_and_prepare_neighbors` | translated C | caller guarantees `ref_0` is aligned for `T`, and any referenced neighbor pixels (`above` when `n_top_px > 0`, `left` when `n_left_px > 0`, `above[-1]` when both `> 0`) are initialized and readable at stride `ref_stride`. |
| `libaom/av1/common/reconintra.rs` | `fn build_directional_and_filter_intra_predictors` | translated C | caller guarantees `ref_0` and `dst` are valid for the block dimensions and neighbor counts at `ref_stride` and `dst_stride`, and `av1_rtcd()` / `av1_init_intra_predictors()` have been initialized. |
| `libaom/av1/common/reconintra.rs` | `fn build_non_directional_intra_predictors` | translated C | caller guarantees `ref_0` and `dst` are valid for the block dimensions and neighbor counts at `ref_stride` and `dst_stride`, and `av1_init_intra_predictors()` has initialized the predictor tables. |
| `libaom/av1/common/reconintra.rs` | `fn highbd_build_directional_and_filter_intra_predictors` | translated C | caller guarantees `ref8` and `dst8` are valid packed short-pointers (`u16` buffers) for the block dimensions and neighbor counts at `ref_stride` and `dst_stride`, and `av1_rtcd()` / `av1_init_intra_predictors()` have been initialized. |
| `libaom/av1/common/reconintra.rs` | `fn highbd_build_non_directional_intra_predictors` | translated C | caller guarantees `ref8` and `dst8` are valid packed short-pointers (`u16` buffers) for the block dimensions and neighbor counts at `ref_stride` and `dst_stride`, and `av1_init_intra_predictors()` has initialized the predictor tables. |
| `libaom/av1/common/reconintra.rs` | `fn av1_predict_intra_block` | translated C | caller guarantees `xd` and `*xd.mi` are valid, `ref_0` and `dst` point to valid pixel buffers (packed short-pointers when HBD) for the requested plane and block geometry, and when `use_palette != 0`, `xd.plane[plane != 0].color_index_map` is valid over the block. |
| `libaom/av1/common/reconintra.rs` | `fn av1_predict_intra_block_facade` | translated C | caller guarantees `cm`, `cm.seq_params`, `xd`, and `*xd.mi` are valid, `xd.plane[plane].dst.buf` has valid storage for `(blk_row, blk_col)` and `tx_size`, and `av1_rtcd()` / `av1_init_intra_predictors()` have been initialized. |
| `libaom/av1/common/reconintra.rs` | `fn av1_allow_intrabc` | translated C | caller guarantees `cm` points to a valid `AV1_COMMON`. |
| `libaom/av1/common/reconintra.rs` | `fn av1_filter_intra_allowed` | translated C | caller guarantees `cm`, `cm.seq_params`, and `mbmi` are valid. |
| `libaom/av1/common/reconintra.rs` | `fn av1_filter_intra_allowed_bsize` | translated C | caller guarantees `cm` and `cm.seq_params` are valid. |
| `libaom/av1/encoder/av1_fwd_txfm1d.rs` | `fn av1_fdct4` | translated C | caller guarantees `input` points to 4 readable `i32` values and `output` points to 4 writable (possibly uninitialized) `i32` values; `stage_range` is unused. |
| `libaom/av1/encoder/av1_fwd_txfm1d.rs` | `fn av1_fdct8` | translated C | caller guarantees `input` points to 8 readable `i32` values and `output` points to 8 writable (possibly uninitialized) `i32` values; `stage_range` is unused. |
| `libaom/av1/encoder/av1_fwd_txfm1d.rs` | `fn av1_fdct16` | translated C | caller guarantees `input` points to 16 readable `i32` values and `output` points to 16 writable (possibly uninitialized) `i32` values; `stage_range` is unused. |
| `libaom/av1/encoder/av1_fwd_txfm1d.rs` | `fn av1_fdct32` | translated C | caller guarantees `input` points to 32 readable `i32` values and `output` points to 32 writable (possibly uninitialized) `i32` values; `stage_range` is unused. |
| `libaom/av1/encoder/av1_fwd_txfm1d.rs` | `fn av1_fdct64` | translated C | caller guarantees `input` points to 64 readable `i32` values and `output` points to 64 writable (possibly uninitialized) `i32` values; `stage_range` is unused. |
| `libaom/av1/encoder/av1_fwd_txfm1d.rs` | `fn av1_fadst4` | translated C | caller guarantees `input` points to 4 readable `i32` values and `output` points to 4 writable (possibly uninitialized) `i32` values; `stage_range` is unused. |
| `libaom/av1/encoder/av1_fwd_txfm1d.rs` | `fn av1_fadst8` | translated C | caller guarantees `input` points to 8 readable `i32` values and `output` points to 8 writable (possibly uninitialized) `i32` values distinct from `input`; `stage_range` is unused. |
| `libaom/av1/encoder/av1_fwd_txfm1d.rs` | `fn av1_fadst16` | translated C | caller guarantees `input` points to 16 readable `i32` values and `output` points to 16 writable (possibly uninitialized) `i32` values distinct from `input`; `stage_range` is unused. |
| `libaom/av1/encoder/av1_fwd_txfm1d.rs` | `fn av1_fidentity4_c` | translated C | caller guarantees `input` points to 4 readable `i32` values, `output` points to 4 writable (possibly uninitialized) `i32` values, and `stage_range` points to at least 1 readable `i8` value. |
| `libaom/av1/encoder/av1_fwd_txfm1d.rs` | `fn av1_fidentity8_c` | translated C | caller guarantees `input` points to 8 readable `i32` values and `output` points to 8 writable (possibly uninitialized) `i32` values; `stage_range` is unused. |
| `libaom/av1/encoder/av1_fwd_txfm1d.rs` | `fn av1_fidentity16_c` | translated C | caller guarantees `input` points to 16 readable `i32` values, `output` points to 16 writable (possibly uninitialized) `i32` values, and `stage_range` points to at least 1 readable `i8` value. |
| `libaom/av1/encoder/av1_fwd_txfm1d.rs` | `fn av1_fidentity32_c` | translated C | caller guarantees `input` points to 32 readable `i32` values and `output` points to 32 writable (possibly uninitialized) `i32` values; `stage_range` is unused. |
| `libaom/av1/encoder/av1_fwd_txfm2d.rs` | `fn av1_gen_fwd_stage_range` | translated C | caller guarantees `cfg` points to a readable `TXFM_2D_FLIP_CFG` whose `shift` points to at least 2 readable `i8` values, `stage_range_col` points to at least `cfg.stage_num_col.min(MAX_TXFM_STAGE_NUM)` writable (possibly uninitialized) `i8` values, and `stage_range_row` points to at least `cfg.stage_num_row.min(MAX_TXFM_STAGE_NUM)` writable `i8` values. |
| `libaom/av1/encoder/av1_fwd_txfm2d.rs` | `fn av1_get_fwd_txfm_cfg` | translated C | caller guarantees `cfg` is a non-null, writable (possibly uninitialized) pointer to `TXFM_2D_FLIP_CFG`. |
| `libaom/av1/encoder/av1_fwd_txfm2d.rs` | `fn fwd_txfm2d_raw` | translated C | caller guarantees `input` points to `H` readable rows of `W` `i16` residuals at `stride`, `output` points to `W.min(32) * H.min(32)` writable (possibly uninitialized) `i32` coefficients, and `tx_size` has dimensions `W x H`. |
| `libaom/av1/encoder/av1_fwd_txfm2d.rs` | `fn av1_fwd_txfm2d_4x8_c` | translated C | caller guarantees `input` points to 8 readable rows of 4 `i16` residuals at `stride` and `output` points to 32 writable (possibly uninitialized) `i32` coefficients. |
| `libaom/av1/encoder/av1_fwd_txfm2d.rs` | `fn av1_fwd_txfm2d_8x4_c` | translated C | caller guarantees `input` points to 4 readable rows of 8 `i16` residuals at `stride` and `output` points to 32 writable (possibly uninitialized) `i32` coefficients. |
| `libaom/av1/encoder/av1_fwd_txfm2d.rs` | `fn av1_fwd_txfm2d_8x16_c` | translated C | caller guarantees `input` points to 16 readable rows of 8 `i16` residuals at `stride` and `output` points to 128 writable (possibly uninitialized) `i32` coefficients. |
| `libaom/av1/encoder/av1_fwd_txfm2d.rs` | `fn av1_fwd_txfm2d_16x8_c` | translated C | caller guarantees `input` points to 8 readable rows of 16 `i16` residuals at `stride` and `output` points to 128 writable (possibly uninitialized) `i32` coefficients. |
| `libaom/av1/encoder/av1_fwd_txfm2d.rs` | `fn av1_fwd_txfm2d_16x32_c` | translated C | caller guarantees `input` points to 32 readable rows of 16 `i16` residuals at `stride` and `output` points to 512 writable (possibly uninitialized) `i32` coefficients. |
| `libaom/av1/encoder/av1_fwd_txfm2d.rs` | `fn av1_fwd_txfm2d_32x16_c` | translated C | caller guarantees `input` points to 16 readable rows of 32 `i16` residuals at `stride` and `output` points to 512 writable (possibly uninitialized) `i32` coefficients. |
| `libaom/av1/encoder/av1_fwd_txfm2d.rs` | `fn av1_fwd_txfm2d_4x16_c` | translated C | caller guarantees `input` points to 16 readable rows of 4 `i16` residuals at `stride` and `output` points to 64 writable (possibly uninitialized) `i32` coefficients. |
| `libaom/av1/encoder/av1_fwd_txfm2d.rs` | `fn av1_fwd_txfm2d_16x4_c` | translated C | caller guarantees `input` points to 4 readable rows of 16 `i16` residuals at `stride` and `output` points to 64 writable (possibly uninitialized) `i32` coefficients. |
| `libaom/av1/encoder/av1_fwd_txfm2d.rs` | `fn av1_fwd_txfm2d_8x32_c` | translated C | caller guarantees `input` points to 32 readable rows of 8 `i16` residuals at `stride` and `output` points to 256 writable (possibly uninitialized) `i32` coefficients. |
| `libaom/av1/encoder/av1_fwd_txfm2d.rs` | `fn av1_fwd_txfm2d_32x8_c` | translated C | caller guarantees `input` points to 8 readable rows of 32 `i16` residuals at `stride` and `output` points to 256 writable (possibly uninitialized) `i32` coefficients. |
| `libaom/av1/encoder/av1_fwd_txfm2d.rs` | `fn av1_fwd_txfm2d_4x4_c` | translated C | caller guarantees `input` points to 4 readable rows of 4 `i16` residuals at `stride` and `output` points to 16 writable (possibly uninitialized) `i32` coefficients. |
| `libaom/av1/encoder/av1_fwd_txfm2d.rs` | `fn av1_fwd_txfm2d_8x8_c` | translated C | caller guarantees `input` points to 8 readable rows of 8 `i16` residuals at `stride` and `output` points to 64 writable (possibly uninitialized) `i32` coefficients. |
| `libaom/av1/encoder/av1_fwd_txfm2d.rs` | `fn av1_fwd_txfm2d_16x16_c` | translated C | caller guarantees `input` points to 16 readable rows of 16 `i16` residuals at `stride` and `output` points to 256 writable (possibly uninitialized) `i32` coefficients. |
| `libaom/av1/encoder/av1_fwd_txfm2d.rs` | `fn av1_fwd_txfm2d_32x32_c` | translated C | caller guarantees `input` points to 32 readable rows of 32 `i16` residuals at `stride` and `output` points to 1024 writable (possibly uninitialized) `i32` coefficients. |
| `libaom/av1/encoder/av1_fwd_txfm2d.rs` | `fn av1_fwd_txfm2d_64x64_c` | translated C | caller guarantees `input` points to 64 readable rows of 64 `i16` residuals at `stride` and `output` points to 1024 writable (possibly uninitialized) `i32` coefficients (upper-left 32x32 quadrant). |
| `libaom/av1/encoder/av1_fwd_txfm2d.rs` | `fn av1_fwd_txfm2d_32x64_c` | translated C | caller guarantees `input` points to 64 readable rows of 32 `i16` residuals at `stride` and `output` points to 1024 writable (possibly uninitialized) `i32` coefficients (top 32x32 half). |
| `libaom/av1/encoder/av1_fwd_txfm2d.rs` | `fn av1_fwd_txfm2d_64x32_c` | translated C | caller guarantees `input` points to 32 readable rows of 64 `i16` residuals at `stride` and `output` points to 1024 writable (possibly uninitialized) `i32` coefficients (left 32x32 half). |
| `libaom/av1/encoder/av1_fwd_txfm2d.rs` | `fn av1_fwd_txfm2d_16x64_c` | translated C | caller guarantees `input` points to 64 readable rows of 16 `i16` residuals at `stride` and `output` points to 512 writable (possibly uninitialized) `i32` coefficients (top 16x32 half). |
| `libaom/av1/encoder/av1_fwd_txfm2d.rs` | `fn av1_fwd_txfm2d_64x16_c` | translated C | caller guarantees `input` points to 16 readable rows of 64 `i16` residuals at `stride` and `output` points to 512 writable (possibly uninitialized) `i32` coefficients (left 32x16 half). |
| `libaom/av1/encoder/av1_quantize.rs` | `unsafe` block in `dc_quant_qtx` | translated C | `av1_dc_quant_QTX` performs a bounds-clamped lookup in static tables and takes no pointers. |
| `libaom/av1/encoder/av1_quantize.rs` | `unsafe` block in `ac_quant_qtx` | translated C | `av1_ac_quant_QTX` performs a bounds-clamped lookup in static tables and takes no pointers. |
| `libaom/av1/encoder/av1_quantize.rs` | `unsafe` block in `call_quantize_fp_qmatrix` | translated C | `avx2_enabled()` verified AVX2 CPU support at runtime. |
| `libaom/av1/encoder/av1_quantize.rs` | `unsafe` block in `call_quantize_fp_qmatrix` | translated C | NEON is mandatory on `aarch64` and permitted by `neon_enabled()`. |
| `libaom/av1/encoder/av1_quantize.rs` | `fn av1_quantize_skip` | translated C | caller guarantees `eob_ptr` is valid for writes and, when `n_coeffs > 0`, `qcoeff_ptr` and `dqcoeff_ptr` point to `n_coeffs` non-aliasing writable (possibly uninitialized) `tran_low_t` entries. |
| `libaom/av1/encoder/av1_quantize.rs` | `fn av1_quantize_fp_no_qmatrix` | translated C | caller guarantees `quant_ptr`, `dequant_ptr`, and `round_ptr` each point to at least 2 readable `i16` entries; when `coeff_count > 0`, `scan` and `coeff_ptr` point to `coeff_count` readable entries, `qcoeff_ptr` and `dqcoeff_ptr` point to `coeff_count` non-aliasing writable (possibly uninitialized) `tran_low_t` entries, and `scan` values are in `0..coeff_count`. |
| `libaom/av1/encoder/av1_quantize.rs` | `fn quantize_fp_helper_raw` | translated C | caller guarantees `round_ptr`, `quant_ptr`, and `dequant_ptr` each point to at least 2 readable `i16` entries; `eob_ptr` is valid for writes; and when `n_coeffs > 0`, `coeff_ptr` and `scan` (and non-null `iscan`, `qm_ptr`, `iqm_ptr`) point to `n_coeffs` readable entries, `qcoeff_ptr` and `dqcoeff_ptr` point to `n_coeffs` non-aliasing writable (possibly uninitialized) `tran_low_t` entries, and `scan` values are in `0..n_coeffs`. |
| `libaom/av1/encoder/av1_quantize.rs` | `fn av1_quantize_fp_c` | translated C | caller upholds `quantize_fp_helper_raw`'s buffer contract. |
| `libaom/av1/encoder/av1_quantize.rs` | `fn av1_quantize_lp_c` | translated C | caller guarantees `round_ptr`, `quant_ptr`, and `dequant_ptr` each point to at least 2 readable `i16` entries; `eob_ptr` is valid for writes; and when `n_coeffs > 0`, `coeff_ptr` and `scan` point to `n_coeffs` readable `i16` entries, `qcoeff_ptr` and `dqcoeff_ptr` point to `n_coeffs` non-aliasing writable (possibly uninitialized) `i16` entries, and `scan` values are in `0..n_coeffs`. |
| `libaom/av1/encoder/av1_quantize.rs` | `fn av1_quantize_fp_32x32_c` | translated C | caller upholds `quantize_fp_helper_raw`'s buffer contract. |
| `libaom/av1/encoder/av1_quantize.rs` | `fn av1_quantize_fp_64x64_c` | translated C | caller upholds `quantize_fp_helper_raw`'s buffer contract. |
| `libaom/av1/encoder/av1_quantize.rs` | `fn av1_quantize_fp_facade` | translated C | caller guarantees `p`, `sc`, and `qparam` point to valid structs whose embedded quant/scan/matrix pointers satisfy the active quantizer's buffer and alignment contracts (`coeff_ptr`/`qcoeff_ptr`/`dqcoeff_ptr` 32-byte aligned for AVX2 / 16-byte for SSE2, and `zbin_ptr`/`round_ptr`/ `quant_ptr`/`quant_shift_ptr`/`dequant_ptr`/`iscan` 16-byte aligned when dispatched through x86 SIMD kernels), `coeff_ptr`/`qcoeff_ptr`/`dqcoeff_ptr`/ `eob_ptr` are valid for `n_coeffs`, and RTCD quantizer pointers are initialized. |
| `libaom/av1/encoder/av1_quantize.rs` | `fn av1_quantize_b_facade` | translated C | caller upholds `av1_quantize_fp_facade`'s struct, buffer, and RTCD contract. |
| `libaom/av1/encoder/av1_quantize.rs` | `fn av1_quantize_dc_facade` | translated C | caller guarantees `p` and `qparam` point to valid structs whose DC quant/matrix pointers are valid, `eob_ptr` is valid for writes, and when `n_coeffs > 0`, `coeff_ptr` points to at least 1 readable `tran_low_t` and `qcoeff_ptr`/`dqcoeff_ptr` point to `n_coeffs` non-aliasing writable (possibly uninitialized) `tran_low_t` entries. |
| `libaom/av1/encoder/av1_quantize.rs` | `fn av1_highbd_quantize_fp_facade` | translated C | caller upholds `av1_quantize_fp_facade`'s struct, buffer, and RTCD contract. |
| `libaom/av1/encoder/av1_quantize.rs` | `fn av1_highbd_quantize_b_facade` | translated C | caller upholds `av1_quantize_fp_facade`'s struct, buffer, and RTCD contract. |
| `libaom/av1/encoder/av1_quantize.rs` | `fn av1_highbd_quantize_dc_facade` | translated C | caller upholds `av1_quantize_dc_facade`'s buffer contract. |
| `libaom/av1/encoder/av1_quantize.rs` | `fn av1_highbd_quantize_fp_c` | translated C | caller upholds `quantize_fp_helper_raw`'s buffer contract. |
| `libaom/av1/encoder/av1_quantize.rs` | `fn av1_build_quantizer` | translated C | caller guarantees `quants` and `deq` are valid, exclusively accessible pointers to `QUANTS` and `Dequants`. |
| `libaom/av1/encoder/av1_quantize.rs` | `fn av1_init_quantizer` | translated C | caller guarantees `enc_quant_dequant_params` and `quant_params` are valid, non-aliasing mutable pointers. |
| `libaom/av1/encoder/av1_quantize.rs` | `fn av1_init_plane_quantizers` | translated C | caller guarantees `cpi` points to a valid `AV1_COMP` (with valid `ppi` and `common.seq_params`), `x` points to a valid mutable `MACROBLOCK` distinct from `cpi`'s read-only quantizer tables, and `segment_id` is in `0..MAX_SEGMENTS`. |
| `libaom/av1/encoder/av1_quantize.rs` | `fn av1_frame_init_quantizer` | translated C | caller guarantees `cpi` points to a valid `AV1_COMP` whose `td.mb.e_mbd.mi[0]` is valid and satisfies `av1_init_plane_quantizers`. |
| `libaom/av1/encoder/av1_quantize.rs` | `fn av1_set_quantizer` | translated C | caller guarantees `cm` points to a valid mutable `AV1_COMMON` whose `seq_params` points to a valid mutable `SequenceHeader`. |
| `libaom/av1/encoder/extend.rs` | `fn copy_and_extend_plane_raw` | translated C | `src` must be valid for `h` rows separated by `src_pitch` elements with `(w - 1) * chroma_step + 1` initialized elements per row; `dst` must be valid for rows `-extend_top..h + extend_bottom` separated by `dst_pitch` elements with `[-extend_left..w + extend_right]` writable per row, non-aliasing with `src`, and `extend_left + w + extend_right <= dst_pitch`. |
| `libaom/av1/encoder/extend.rs` | `fn av1_copy_and_extend_frame` | translated C | `src` and `dst` must point to valid, non-aliasing `YV12_BUFFER_CONFIG` frame descriptors whose plane buffers satisfy the dimensions, strides, border margins, and high-bitdepth encoding (`CONVERT_TO_SHORTPTR`) implied by their metadata fields. |
| `libaom/av1/encoder/hybrid_fwd_txfm.rs` | `fn fwht4x4_raw` | translated C | caller guarantees `input` points to 4 readable rows of 4 `i16` residuals at `stride` and `output` points to 16 writable (possibly uninitialized) `tran_low_t` values. |
| `libaom/av1/encoder/hybrid_fwd_txfm.rs` | `fn av1_fwht4x4_c` | translated C | caller upholds `fwht4x4_raw`'s buffer contract. |
| `libaom/av1/encoder/hybrid_fwd_txfm.rs` | `fn av1_fwd_txfm` | translated C | caller guarantees `txfm_param` points to a valid `TxfmParam`, `src_diff` points to `tx_size_high` readable rows of `tx_size_wide` `i16` residuals at `diff_stride`, `coeff` is 32-byte aligned (as required by dispatched x86 AVX2 / 16-byte SSE2/SSE4.1 SIMD kernels) and points to enough writable (possibly uninitialized) `tran_low_t` entries for `txfm_param.tx_size`, and RTCD function pointers are initialized. |
| `libaom/av1/encoder/hybrid_fwd_txfm.rs` | `fn av1_lowbd_fwd_txfm_c` | translated C | caller upholds `av1_highbd_fwd_txfm`'s buffer and RTCD contract. |
| `libaom/av1/encoder/hybrid_fwd_txfm.rs` | `fn av1_highbd_fwd_txfm` | translated C | caller guarantees `txfm_param` points to a valid `TxfmParam`, `src_diff` points to `tx_size_high` readable rows of `tx_size_wide` `i16` residuals at `diff_stride`, `coeff` is 32-byte aligned (as required by dispatched x86 AVX2 / 16-byte SSE2/SSE4.1 SIMD kernels) and points to enough writable (possibly uninitialized) `tran_low_t` entries for `txfm_param.tx_size`, and RTCD forward-transform pointers are initialized. |
| `libaom/av1/encoder/hybrid_fwd_txfm.rs` | `fn av1_quick_txfm` | translated C | caller guarantees `src_diff` points to `tx_size_high` readable rows of `tx_size_wide` `i16` residuals at `src_stride`, `coeff` is 32-byte aligned (as required by dispatched x86 AVX2 / 16-byte SSE2/SSE4.1 Hadamard and forward-transform SIMD kernels) and points to enough writable (possibly uninitialized) `tran_low_t` entries for `tx_size`, and RTCD Hadamard and forward-transform function pointers are initialized. |
| `libaom/av1/encoder/pickcdef.rs` | `fn sb_all_skip` | translated C | `mi_params` must point to a valid `CommonModeInfoParams` whose `mi_grid_base` covers `[mi_row..mi_row + maxr) x [mi_col..mi_col + maxc)` with non-null `MB_MODE_INFO` pointers. |
| `libaom/av1/encoder/pickcdef.rs` | `fn cdef_sb_skip` | translated C | `mi_params` must point to a valid `CommonModeInfoParams` whose `mi_grid_base` covers superblock `(fbr, fbc)` with valid `MB_MODE_INFO` pointers. |
| `libaom/av1/encoder/pickcdef.rs` | `fn compute_cdef_dist_highbd` | translated C | `dst` must be a valid high-bitdepth (`CONVERT_TO_SHORTPTR`-encoded) plane pointer with stride `dstride` covering every block in `dlist[0..cdef_count]` relative to `(row, col)`; `src` must hold `cdef_count` contiguous blocks of size `1 << (width_log2 + height_log2)`. |
| `libaom/av1/encoder/pickcdef.rs` | `fn compute_cdef_dist` | translated C | `dst` must point to a valid 8-bit plane buffer with stride `dstride` covering every block in `dlist[0..cdef_count]` relative to `(row, col)`; `src` must hold `cdef_count` contiguous blocks of size `1 << (width_log2 + height_log2)`. |
| `libaom/av1/encoder/pickcdef.rs` | `fn get_filt_error` | translated C | `dlist` must contain `cdef_count` initialized entries; `in_0`, `ref_buffer`, and `pd.dst.buf` must be valid for the superblock region at `(row, col)` with their respective strides; `dir`/`var`/`dirinit` are per-thread stack buffers owned by the caller. |
| `libaom/av1/encoder/pickcdef.rs` | `fn av1_cdef_mse_calc_block` | translated C | `cdef_search_ctx` must be initialized by `cdef_params_init` and `cdef_alloc_data`; this function may run concurrently on worker threads with distinct `sb_count` values, so it only reads immutable fields of `cdef_search_ctx` (never forming `&*cdef_search_ctx` or `&mut *cdef_search_ctx` while another thread updates `cdef_search_ctx.sb_count`) and writes exclusively to slot `sb_count` of `mse[0]`, `mse[1]`, and `sb_index`. `inbuf_ptr` is derived once from `inbuf.0` and is never reborrowed through `&mut inbuf.0` while `in_0` is live. |
| `libaom/av1/encoder/pickcdef.rs` | `fn cdef_mse_calc_frame` | translated C | `cdef_search_ctx` must be initialized by `cdef_params_init` and `cdef_alloc_data`; single-threaded path. |
| `libaom/av1/encoder/pickcdef.rs` | `fn cdef_alloc_data` | translated C | `cm` and `cdef_search_ctx` must be valid; `(*cm).error` must have an active `setjmp` target for fallible `aom_malloc` error reporting. Any partial allocations stored in `cdef_search_ctx` are freed by `av1_cdef_dealloc_data`. |
| `libaom/av1/encoder/pickcdef.rs` | `fn av1_cdef_dealloc_data` | translated C | `cdef_search_ctx` may be null or point to a valid `CdefSearchCtx` whose `mse[0]`, `mse[1]`, and `sb_index` pointers were allocated by `aom_malloc` or are null. |
| `libaom/av1/encoder/pickcdef.rs` | `fn cdef_params_init` | translated C | `frame`, `ref_0`, `cm`, `xd`, and `cdef_search_ctx` must all point to valid, initialized structures with `(*cm).seq_params` non-null. |
| `libaom/av1/encoder/pickcdef.rs` | `fn av1_pick_cdef_from_qp` | translated C | `cm` must point to a valid `AV1_COMMON` with valid `seq_params` and, if `mi_params.mi_grid_base` is non-null and `skip_cdef == 0`, valid superblock `MB_MODE_INFO` pointers for `nvfb x nhfb`. |
| `libaom/av1/encoder/pickcdef.rs` | `fn av1_cdef_search` | translated C | `cpi` must point to a valid, initialized `AV1_COMP` instance with valid `common.seq_params`, `common.cur_frame`, `common.error` (with active `setjmp`), `source`, and `ppi`. |
| `libaom/av1/encoder/picklpf.rs` | `fn yv12_copy_plane` | translated C | `src_bc` and `dst_bc` must point to valid, allocated frame buffers with compatible dimensions and bit depth for `plane` in `0..=2`. |
| `libaom/av1/encoder/picklpf.rs` | `fn try_filter_frame` | translated C | `sd` and `cpi` must point to valid, initialized encoder/frame state with `(*cpi).common.cur_frame`, `(*cpi).last_frame_uf`, and worker arrays properly allocated for `plane` in `0..=2`. |
| `libaom/av1/encoder/picklpf.rs` | `fn search_filter_level` | translated C | `sd`, `cpi`, and `best_filter_sse` must be valid for the search; `cpi` and its frame/worker buffers must be fully initialized. |
| `libaom/av1/encoder/picklpf.rs` | `fn av1_pick_filter_level` | translated C | `sd` and `cpi` must point to valid, initialized source buffer and compressor state (`cpi->common.seq_params`, `cpi->common.cur_frame`, `cpi->ppi`, and `cpi->common.error` must be non-null and valid). |
| `libaom/av1/encoder/pickrst.rs` | `fn find_average_u8` | translated C | `src` must point to a valid 2D buffer covering `[v_start..v_end) x [h_start..h_end)` with row stride `stride` and non-empty area. |
| `libaom/av1/encoder/pickrst.rs` | `fn find_average_u16` | translated C | `src` must point to a valid 2D `u16` buffer covering `[v_start..v_end) x [h_start..h_end)` with row stride `stride` and non-empty area. |
| `libaom/av1/encoder/pickrst.rs` | `fn av1_lowbd_pixel_proj_error_c` | translated C | `src8` and `dat8` must be valid 8-bit 2D buffers of size `width x height` with strides `src_stride` / `dat_stride`; `flt0` (when `(*params).r[0] > 0`) and `flt1` (when `(*params).r[1] > 0`) must be valid `i32` 2D buffers of size `width x height`; `xq` must point to 2 `i32`s and `params` must be valid. |
| `libaom/av1/encoder/pickrst.rs` | `fn av1_highbd_pixel_proj_error_c` | translated C | `src8` and `dat8` must be `CONVERT_TO_SHORTPTR`-encoded `u16` 2D buffers of size `width x height` with strides `src_stride` / `dat_stride`; `flt0` (when `(*params).r[0] > 0`) and `flt1` (when `(*params).r[1] > 0`) must be valid `i32` 2D buffers; `xq` must point to 2 `i32`s and `params` must be valid. |
| `libaom/av1/encoder/pickrst.rs` | `fn av1_calc_proj_params_c` | translated C | `src8` and `dat8` must be valid 8-bit 2D buffers of size `width x height`; `flt0` (when `r[0] > 0`) and `flt1` (when `r[1] > 0`) must be valid `i32` 2D buffers; `H` must point to 2 `[i64; 2]` rows, `C` to 2 `i64` elements, and `params` must be valid. |
| `libaom/av1/encoder/pickrst.rs` | `fn av1_calc_proj_params_high_bd_c` | translated C | `src8` and `dat8` must be `CONVERT_TO_SHORTPTR`-encoded `u16` 2D buffers of size `width x height`; `flt0` (when `r[0] > 0`) and `flt1` (when `r[1] > 0`) must be valid `i32` 2D buffers; `H` must point to 2 `[i64; 2]` rows, `C` to 2 `i64` elements, and `params` must be valid. |
| `libaom/av1/encoder/pickrst.rs` | `fn av1_compute_stats_c` | translated C | `dgd` must cover `[v_start - halfwin..v_end + halfwin) x [h_start - halfwin..h_end + halfwin)` with stride `dgd_stride`; `src` must cover `[v_start..v_end) x [h_start..h_end)` with stride `src_stride`; `M` must point to `wiener_win^2` writable `i64`s and `H` to `wiener_win^4` writable `i64`s (`wiener_win` <= 7). |
| `libaom/av1/encoder/pickrst.rs` | `fn av1_compute_stats_highbd_c` | translated C | `dgd8` and `src8` must be `CONVERT_TO_SHORTPTR`-encoded `u16` buffers covering `[v_start - halfwin..v_end + halfwin) x [h_start - halfwin..h_end + halfwin)` and `[v_start..v_end) x [h_start..h_end)` respectively; `M` must point to `wiener_win^2` writable `i64`s and `H` to `wiener_win^4` writable `i64`s. |
| `libaom/av1/encoder/pickrst.rs` | `fn sse_restoration_unit` | translated C | `limits`, `src`, and `dst` must point to valid structures; `plane` must be in `0..=2` and `highbd` in `0..=1`. |
| `libaom/av1/encoder/pickrst.rs` | `fn var_restoration_unit` | translated C | `limits` and `src` must point to valid structures; `plane` must be in `0..=2` and `highbd` in `0..=1`. |
| `libaom/av1/encoder/pickrst.rs` | `fn try_restoration_unit` | translated C | `rsc` must contain valid pointers to `cm`, `src`, `dst`, and frame buffers with valid restoration boundaries and `rst_tmpbuf`. |
| `libaom/av1/encoder/pickrst.rs` | `fn apply_sgr` | translated C | `dat8` must be valid for `width x height` with stride `dat_stride` and restoration border; `flt0` and `flt1` must be writable `i32` buffers with stride `flt_stride`; `av1_selfguided_restoration` RTCD pointer must be valid. |
| `libaom/av1/encoder/pickrst.rs` | `fn search_selfguided_restoration` | translated C | `dat8`, `src8`, and `rstbuf` (at least `2 * RESTORATION_UNITPELS_MAX` `i32`s) must be valid for the unit dimensions and strides; `error_info` must be valid. |
| `libaom/av1/encoder/pickrst.rs` | `fn search_sgrproj` | translated C | `rsc` must be initialized by `init_rsc`; `rest_unit_idx` must be in bounds of `rsc.rusi`; `tmpbuf` and `error_info` must be valid. |
| `libaom/av1/encoder/pickrst.rs` | `fn search_wiener` | translated C | `rsc` must be initialized by `init_rsc`; `rest_unit_idx` must be in bounds of `rsc.rusi`. |
| `libaom/av1/encoder/pickrst.rs` | `fn restoration_search` | translated C | `cm` and `rsc` must be initialized by `init_rsc`; all unit buffers and `cm->rst_tmpbuf` must be allocated. |
| `libaom/av1/encoder/pickrst.rs` | `fn allocate_search_structs` | translated C | `cm` and `rsi` must be valid; `(*cm).error` must have an active `setjmp` target for fallible `aom_memalign` error reporting. Any previous `(*rsi).unit_info` is freed first; if the second allocation fails, the freshly stored `(*rsi).unit_info` is cleaned up during compressor teardown. |
| `libaom/av1/encoder/pickrst.rs` | `fn set_restoration_unit_size` | translated C | `cm` and `rsi` must be valid. |
| `libaom/av1/encoder/pickrst.rs` | `fn av1_pick_filter_restoration` | translated C | `src` and `cpi` must point to valid, initialized source buffer and compressor state (`common.seq_params`, `common.cur_frame`, `common.error` with active `setjmp`, `td.mb.e_mbd.tile_ctx`, and `common.rst_tmpbuf`). |
| `libaom/av1/encoder/superres_scale.rs` | `fn analyze_hor_freq` | translated C | `cpi` must point to a valid compressor whose `source` frame buffer has readable luma samples of dimensions `y_crop_width x y_crop_height` with `y_stride`, and `av1_fwd_txfm2d_16x4` must be initialized by RTCD. `av1_fwd_txfm2d_16x4` requires 16-byte alignment for its output `coeff` buffer (satisfied by `Aligned16`) and input `i16` buffer (`Aligned16` on the 8-bit path; `CONVERT_TO_SHORTPTR(y_buffer)` with 16-pixel horizontal stepping on the high-bitdepth path). |
| `libaom/av1/encoder/superres_scale.rs` | `fn av1_superres_in_recode_allowed` | translated C | `cpi` must point to a valid `AV1_COMP` instance. |
| `libaom/av1/encoder/superres_scale.rs` | `fn get_superres_denom_for_qindex` | translated C | `cpi` must point to a valid `AV1_COMP` with initialized `ppi`, `source`, and `gf_frame_index` in bounds of `gf_group.update_type`. |
| `libaom/av1/encoder/superres_scale.rs` | `fn calculate_next_superres_scale` | translated C | `cpi` must point to a valid `AV1_COMP` with initialized `common.seq_params`, `ppi`, `source`, and rate-control state. |
| `libaom/av1/encoder/superres_scale.rs` | `fn calculate_next_size_params` | translated C | `cpi` must point to a valid `AV1_COMP` with initialized `ppi`, `common.seq_params`, and configuration fields. |
| `libaom/av1/encoder/superres_scale.rs` | `fn av1_setup_frame_size` | translated C | `cpi` must point to a valid `AV1_COMP` instance ready for frame-size setup. |
| `libaom/av1/encoder/superres_scale.rs` | `fn av1_superres_post_encode` | translated C | `cpi` must point to a valid `AV1_COMP` instance after encoding a superres-scaled frame, with `unscaled_source` (and `unscaled_last_source` if `last_source` is non-null) valid. |
| `libaom/av1/encoder/tx_search.rs` | `fn dist_block_tx_domain` | translated C | the transform and the quantizer have written the `n` coefficients of this block to the plane's buffers, `qmatrix` and `scan` are the static tables of a transform with `n` coefficients, and nothing writes to any of them before the call returns. |
| `platform.rs` | `unsafe` block in `assert_failed` | foreign call | the C library only reads the strings, which end with a NUL. |
| `platform.rs` | `fn ferrisma_stderr` | foreign call | the C library initializes its standard streams before main. |
| `platform.rs` | `fn ferrisma_feenableexcept` | foreign call | changes only the calling thread's floating-point trap mask. |
| `platform.rs` | `fn ferrisma_fedisableexcept` | foreign call | changes only the calling thread's floating-point trap mask. |
| `platform.rs` | `fn sync_op` | foreign call | callers uphold POSIX/Win32 mutex, condition-variable, and thread initialization, in-place address stability, balanced lock ownership, single-join, NUL-terminated thread-name, and destroy-after-last-use contracts for the pointed-to OS objects. |
| `simd/aom_dsp/arm/hadamard_neon.rs` | `fn aom_fdct4x4_neon` | SIMD kernel | `input` points to 4 rows of 4 `i16` values separated by `stride` elements and `final_output` points to 16 writable `tran_low_t` elements, matching the C ABI of `aom_fdct4x4` in `aom_dsp_rtcd_defs.pl`. |
| `simd/aom_dsp/x86/highbd_adaptive_quantize_sse2.rs` | `fn aom_fdct4x4_sse2` | SIMD kernel | `input` points to 4 rows of 4 `i16` values separated by `stride` elements and `output` points to 16 writable `tran_low_t` elements, matching the C ABI of `aom_fdct4x4` in `aom_dsp_rtcd_defs.pl`. |

## Modules with `unsafe` regions

| Module | Regions | Without `SAFETY:` | Safe lines | `unsafe` lines | Category |
| --- | ---: | ---: | ---: | ---: | --- |
| `libaom/aom/src/aom_codec.rs` | 15 | 8 | 43 | 144 | translated C |
| `libaom/aom/src/aom_decoder.rs` | 6 | 0 | 29 | 104 | translated C |
| `libaom/aom/src/aom_encoder.rs` | 9 | 2 | 11 | 159 | translated C |
| `libaom/aom/src/aom_image.rs` | 17 | 12 | 78 | 434 | translated C |
| `libaom/aom_dsp/aom_convolve.rs` | 16 | 16 | 1 | 201 | translated C |
| `libaom/aom_dsp/aom_dsp_rtcd.rs` | 4 | 4 | 0 | 3,865 | CPU feature dispatch |
| `libaom/aom_dsp/avg.rs` | 22 | 0 | 246 | 181 | translated C |
| `libaom/aom_dsp/bitreader.rs` | 6 | 0 | 18 | 51 | translated C |
| `libaom/aom_dsp/bitreader_buffer.rs` | 7 | 0 | 85 | 24 | translated C |
| `libaom/aom_dsp/bitwriter.rs` | 5 | 0 | 14 | 29 | translated C |
| `libaom/aom_dsp/bitwriter_buffer.rs` | 8 | 0 | 84 | 19 | translated C |
| `libaom/aom_dsp/blend_a64_hmask.rs` | 2 | 2 | 0 | 156 | translated C |
| `libaom/aom_dsp/blend_a64_mask.rs` | 4 | 4 | 0 | 729 | translated C |
| `libaom/aom_dsp/blend_a64_vmask.rs` | 2 | 2 | 0 | 136 | translated C |
| `libaom/aom_dsp/blk_sse_sum.rs` | 1 | 0 | 8 | 13 | translated C |
| `libaom/aom_dsp/fft.rs` | 25 | 25 | 3 | 1,941 | translated C |
| `libaom/aom_dsp/flow_estimation/corner_detect.rs` | 6 | 6 | 1 | 162 | translated C |
| `libaom/aom_dsp/flow_estimation/corner_match.rs` | 4 | 4 | 7 | 277 | translated C |
| `libaom/aom_dsp/flow_estimation/disflow.rs` | 17 | 17 | 0 | 652 | translated C |
| `libaom/aom_dsp/flow_estimation/flow_estimation.rs` | 1 | 1 | 0 | 36 | translated C |
| `libaom/aom_dsp/flow_estimation/ransac.rs` | 12 | 12 | 0 | 398 | translated C |
| `libaom/aom_dsp/fwd_txfm.rs` | 2 | 0 | 95 | 18 | translated C |
| `libaom/aom_dsp/grain_table.rs` | 7 | 7 | 0 | 553 | translated C |
| `libaom/aom_dsp/intrapred.rs` | 390 | 0 | 120 | 434 | translated C |
| `libaom/aom_dsp/loopfilter.rs` | 42 | 0 | 215 | 86 | translated C |
| `libaom/aom_dsp/noise_model.rs` | 54 | 54 | 7 | 2,510 | translated C |
| `libaom/aom_dsp/noise_util.rs` | 8 | 8 | 1 | 253 | translated C |
| `libaom/aom_dsp/prob.rs` | 1 | 0 | 20 | 3 | translated C |
| `libaom/aom_dsp/psnr.rs` | 26 | 0 | 142 | 207 | translated C |
| `libaom/aom_dsp/pyramid.rs` | 8 | 8 | 0 | 311 | translated C |
| `libaom/aom_dsp/quantize.rs` | 16 | 0 | 202 | 370 | translated C |
| `libaom/aom_dsp/sad.rs` | 12 | 0 | 64 | 88 | translated C |
| `libaom/aom_dsp/sad_av1.rs` | 4 | 0 | 53 | 21 | translated C |
| `libaom/aom_dsp/sse.rs` | 2 | 0 | 8 | 24 | translated C |
| `libaom/aom_dsp/ssim.rs` | 6 | 6 | 32 | 132 | translated C |
| `libaom/aom_dsp/subtract.rs` | 2 | 0 | 5 | 22 | translated C |
| `libaom/aom_dsp/sum_squares.rs` | 5 | 0 | 27 | 53 | translated C |
| `libaom/aom_dsp/variance.rs` | 136 | 0 | 607 | 411 | translated C |
| `libaom/aom_mem/aom_mem.rs` | 8 | 8 | 45 | 45 | translated C |
| `libaom/aom_ports/mem_ops.rs` | 1 | 1 | 0 | 7 | translated C |
| `libaom/aom_ports/x86.rs` | 3 | 2 | 0 | 120 | translated C |
| `libaom/aom_scale/aom_scale_rtcd.rs` | 4 | 4 | 0 | 8 | CPU feature dispatch |
| `libaom/aom_scale/generic/yv12config.rs` | 7 | 7 | 1 | 279 | translated C |
| `libaom/aom_scale/generic/yv12extend.rs` | 17 | 17 | 0 | 707 | translated C |
| `libaom/aom_util/aom_thread.rs` | 8 | 0 | 162 | 164 | translated C |
| `libaom/av1/av1_cx_iface.rs` | 197 | 197 | 17 | 5,685 | translated C |
| `libaom/av1/av1_dx_iface.rs` | 68 | 68 | 3 | 1,841 | translated C |
| `libaom/av1/av1_iface_common.rs` | 2 | 2 | 0 | 124 | translated C |
| `libaom/av1/common/alloccommon.rs` | 19 | 19 | 7 | 828 | translated C |
| `libaom/av1/common/av1_common_int.rs` | 42 | 42 | 31 | 780 | translated C |
| `libaom/av1/common/av1_inv_txfm1d.rs` | 11 | 0 | 1,472 | 138 | translated C |
| `libaom/av1/common/av1_inv_txfm2d.rs` | 20 | 0 | 239 | 29 | translated C |
| `libaom/av1/common/av1_loopfilter.rs` | 20 | 20 | 0 | 2,663 | translated C |
| `libaom/av1/common/av1_rtcd.rs` | 4 | 4 | 0 | 731 | CPU feature dispatch |
| `libaom/av1/common/av1_txfm.rs` | 3 | 0 | 90 | 11 | translated C |
| `libaom/av1/common/blockd.rs` | 30 | 30 | 254 | 432 | translated C |
| `libaom/av1/common/cdef.rs` | 15 | 15 | 0 | 622 | translated C |
| `libaom/av1/common/cdef_block.rs` | 17 | 17 | 15 | 518 | translated C |
| `libaom/av1/common/cfl.rs` | 16 | 0 | 279 | 272 | translated C |
| `libaom/av1/common/convolve.rs` | 37 | 37 | 47 | 2,066 | translated C |
| `libaom/av1/common/entropy.rs` | 5 | 5 | 13 | 780 | translated C |
| `libaom/av1/common/entropymode.rs` | 7 | 7 | 0 | 491 | translated C |
| `libaom/av1/common/entropymv.rs` | 1 | 1 | 4 | 2 | translated C |
| `libaom/av1/common/filter.rs` | 4 | 4 | 9 | 17 | translated C |
| `libaom/av1/common/frame_buffers.rs` | 5 | 5 | 0 | 93 | translated C |
| `libaom/av1/common/idct.rs` | 4 | 0 | 46 | 116 | translated C |
| `libaom/av1/common/mv.rs` | 7 | 7 | 17 | 98 | translated C |
| `libaom/av1/common/mvref_common.rs` | 41 | 41 | 11 | 2,188 | translated C |
| `libaom/av1/common/obmc.rs` | 2 | 2 | 0 | 99 | translated C |
| `libaom/av1/common/obu_util.rs` | 4 | 4 | 0 | 123 | translated C |
| `libaom/av1/common/pred_common.rs` | 44 | 0 | 377 | 176 | translated C |
| `libaom/av1/common/quant_common.rs` | 7 | 7 | 1 | 124 | translated C |
| `libaom/av1/common/reconinter.rs` | 51 | 51 | 1 | 1,721 | translated C |
| `libaom/av1/common/reconintra.rs` | 29 | 0 | 1,626 | 969 | translated C |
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
| `libaom/av1/decoder/obu.rs` | 25 | 25 | 1 | 1,219 | translated C |
| `libaom/av1/encoder/allintra_vis.rs` | 21 | 21 | 0 | 1,455 | translated C |
| `libaom/av1/encoder/aq_complexity.rs` | 5 | 5 | 0 | 137 | translated C |
| `libaom/av1/encoder/aq_cyclicrefresh.rs` | 18 | 18 | 8 | 732 | translated C |
| `libaom/av1/encoder/aq_variance.rs` | 9 | 9 | 0 | 257 | translated C |
| `libaom/av1/encoder/av1_fwd_txfm1d.rs` | 12 | 0 | 1,457 | 72 | translated C |
| `libaom/av1/encoder/av1_fwd_txfm2d.rs` | 22 | 0 | 156 | 70 | translated C |
| `libaom/av1/encoder/av1_noise_estimate.rs` | 4 | 4 | 0 | 254 | translated C |
| `libaom/av1/encoder/av1_quantize.rs` | 23 | 0 | 668 | 745 | translated C |
| `libaom/av1/encoder/bitstream.rs` | 117 | 117 | 13 | 5,678 | translated C |
| `libaom/av1/encoder/block.rs` | 2 | 2 | 15 | 48 | translated C |
| `libaom/av1/encoder/cnn.rs` | 31 | 31 | 16 | 1,937 | translated C |
| `libaom/av1/encoder/compound_type.rs` | 35 | 35 | 5 | 2,463 | translated C |
| `libaom/av1/encoder/context_tree.rs` | 10 | 10 | 7 | 590 | translated C |
| `libaom/av1/encoder/cost.rs` | 1 | 1 | 31 | 22 | translated C |
| `libaom/av1/encoder/dwt.rs` | 7 | 7 | 0 | 205 | translated C |
| `libaom/av1/encoder/encode_strategy.rs` | 23 | 23 | 16 | 1,600 | translated C |
| `libaom/av1/encoder/encodeframe.rs` | 62 | 62 | 52 | 3,044 | translated C |
| `libaom/av1/encoder/encodeframe_utils.rs` | 47 | 47 | 0 | 3,591 | translated C |
| `libaom/av1/encoder/encodemb.rs` | 28 | 28 | 8 | 1,327 | translated C |
| `libaom/av1/encoder/encodemv.rs` | 12 | 12 | 6 | 473 | translated C |
| `libaom/av1/encoder/encoder.rs` | 615 | 615 | 25 | 13,389 | translated C |
| `libaom/av1/encoder/encoder_alloc.rs` | 9 | 9 | 0 | 508 | translated C |
| `libaom/av1/encoder/encoder_utils.rs` | 30 | 30 | 9 | 1,579 | translated C |
| `libaom/av1/encoder/encodetxb.rs` | 17 | 17 | 11 | 1,241 | translated C |
| `libaom/av1/encoder/ethread.rs` | 108 | 108 | 2 | 4,483 | translated C |
| `libaom/av1/encoder/extend.rs` | 2 | 0 | 30 | 193 | translated C |
| `libaom/av1/encoder/firstpass.rs` | 45 | 45 | 41 | 1,802 | translated C |
| `libaom/av1/encoder/global_motion.rs` | 14 | 14 | 16 | 629 | translated C |
| `libaom/av1/encoder/global_motion_facade.rs` | 13 | 13 | 0 | 610 | translated C |
| `libaom/av1/encoder/gop_structure.rs` | 16 | 16 | 0 | 1,010 | translated C |
| `libaom/av1/encoder/hash.rs` | 2 | 2 | 0 | 88 | translated C |
| `libaom/av1/encoder/hash_motion.rs` | 15 | 15 | 23 | 444 | translated C |
| `libaom/av1/encoder/hybrid_fwd_txfm.rs` | 6 | 0 | 110 | 270 | translated C |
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
| `libaom/av1/encoder/partition_strategy.rs` | 29 | 29 | 45 | 3,016 | translated C |
| `libaom/av1/encoder/pass2_strategy.rs` | 82 | 82 | 58 | 4,675 | translated C |
| `libaom/av1/encoder/pickcdef.rs` | 12 | 0 | 509 | 803 | translated C |
| `libaom/av1/encoder/picklpf.rs` | 4 | 0 | 206 | 282 | translated C |
| `libaom/av1/encoder/pickrst.rs` | 19 | 0 | 950 | 1,073 | translated C |
| `libaom/av1/encoder/random.rs` | 2 | 2 | 0 | 7 | translated C |
| `libaom/av1/encoder/ratectrl.rs` | 83 | 83 | 43 | 4,405 | translated C |
| `libaom/av1/encoder/rc_utils.rs` | 3 | 3 | 0 | 54 | translated C |
| `libaom/av1/encoder/rd.rs` | 45 | 45 | 38 | 1,791 | translated C |
| `libaom/av1/encoder/rdopt.rs` | 108 | 108 | 121 | 9,656 | translated C |
| `libaom/av1/encoder/rdopt_utils.rs` | 17 | 17 | 12 | 503 | translated C |
| `libaom/av1/encoder/reconinter_enc.rs` | 28 | 28 | 0 | 1,496 | translated C |
| `libaom/av1/encoder/segmentation.rs` | 5 | 5 | 0 | 15 | translated C |
| `libaom/av1/encoder/speed_features.rs` | 30 | 30 | 0 | 2,926 | translated C |
| `libaom/av1/encoder/superres_scale.rs` | 7 | 0 | 139 | 371 | translated C |
| `libaom/av1/encoder/svc_layercontext.rs` | 20 | 20 | 0 | 792 | translated C |
| `libaom/av1/encoder/temporal_filter.rs` | 33 | 33 | 8 | 2,177 | translated C |
| `libaom/av1/encoder/tokenize.rs` | 11 | 11 | 0 | 529 | translated C |
| `libaom/av1/encoder/tpl_model.rs` | 45 | 45 | 41 | 3,452 | translated C |
| `libaom/av1/encoder/tx_search.rs` | 58 | 57 | 23 | 6,513 | translated C |
| `libaom/av1/encoder/txb_rdopt.rs` | 23 | 23 | 46 | 1,304 | translated C |
| `libaom/av1/encoder/txb_rdopt_utils.rs` | 1 | 1 | 0 | 6 | translated C |
| `libaom/av1/encoder/var_based_part.rs` | 33 | 33 | 27 | 2,497 | translated C |
| `libaom/av1/encoder/wedge_utils.rs` | 3 | 3 | 0 | 35 | translated C |
| `libaom/third_party/fastfeat/fast.rs` | 1 | 1 | 0 | 19 | translated C |
| `libaom/third_party/fastfeat/fast_9.rs` | 4 | 4 | 0 | 8,531 | translated C |
| `libaom/third_party/fastfeat/nonmax.rs` | 1 | 1 | 0 | 181 | translated C |
| `libaom/third_party/vector/vector.rs` | 14 | 14 | 0 | 150 | translated C |
| `platform.rs` | 5 | 0 | 19 | 190 | foreign call |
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
| `libaom/aom/src/aom_integer.rs` | 52 | yes |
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
| `libaom/common/args_helper.rs` | 353 | yes |
| `libaom/generated/config/aom_config.rs` | 0 | yes |
| `libaom/types.rs` | 18 | yes |
| `simd/aom_dsp/simd/v256_intrinsics_v128.rs` | 22 | yes |
| `simd/aom_dsp/simd/v256_intrinsics_x86.rs` | 21 | yes |
| `simd/aom_dsp/x86/txfm_common_sse2.rs` | 6 | yes |
| `simd/av1/common/av1_txfm.rs` | 3 | yes |
| `simd/av1/common/inv_txfm_tables.rs` | 0 | yes |
| `simd/mod.rs` | 0 | no |
