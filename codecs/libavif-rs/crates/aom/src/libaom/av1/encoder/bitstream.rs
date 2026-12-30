/*
 * Copyright (c) 2016, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/encoder/bitstream.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use core::mem::MaybeUninit;

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::bitwriter::{
    aom_start_encode, aom_stop_encode, aom_tell_size, aom_write_symbol, write_bit, write_cdf,
};
use crate::aom_dsp::bitwriter_buffer::aom_wb_overwrite_literal;
use crate::aom_ports::bitops::get_msb;
use crate::av1::common::av1_common_int::{
    av1_init_above_context, av1_num_planes, av1_zero_above_context, av1_zero_left_context,
    frame_is_intra_only, frame_is_sframe, frame_might_allow_ref_frame_mvs,
    frame_might_allow_warped_motion, get_mi_grid_idx, get_partition, get_primary_ref_frame_buf,
    get_ref_frame_buf, get_ref_frame_map_idx, get_y_mode_cdf, max_block_high, max_block_wide,
    partition_cdf_length, partition_gather_horz_alike, partition_gather_vert_alike,
    partition_plane_context, set_mi_row_col, set_txfm_ctxs, txfm_partition_context,
    txfm_partition_update, update_ext_partition_context,
};
use crate::av1::common::blockd::{
    av1_allow_palette, av1_get_block_dimensions, av1_get_max_uv_txsize, av1_get_txb_size_index,
    av1_reset_loop_filter_delta, av1_reset_loop_restoration, block_signals_txsize,
    bsize_to_max_depth, bsize_to_tx_size_cat, fimode_to_intradir, get_partition_subsize,
    get_plane_block_size, get_uv_mode, get_vartx_max_txsize, has_second_ref, has_uni_comp_refs,
    have_nearmv_in_inter_mode, is_comp_ref_allowed, is_inter_block, is_inter_compound_mode,
    is_inter_singleref_mode, is_interintra_allowed, is_intrabc_block, is_rect_tx,
    motion_mode_allowed,
};
use crate::av1::common::cfl::is_cfl_allowed;
use crate::av1::common::common_data::{
    mi_size_high, mi_size_wide, sub_tx_size_map, tx_size_high_unit, tx_size_wide_unit,
};
use crate::av1::common::entropymode::{av1_set_default_mode_deltas, av1_set_default_ref_deltas};
use crate::av1::common::filter::{
    av1_broadcast_interp_filter, av1_extract_interp_filter, av1_unswitchable_filter,
};
use crate::av1::common::mv::default_warp_params;
use crate::av1::common::mvref_common::{
    av1_collect_neighbors_ref_counts, av1_ref_frame_type, av1_set_frame_refs,
};
use crate::av1::common::pred_common::{
    av1_get_comp_reference_type_cdf, av1_get_intra_inter_context, av1_get_palette_bsize_ctx,
    av1_get_palette_cache, av1_get_palette_mode_ctx, av1_get_pred_cdf_comp_bwdref_p,
    av1_get_pred_cdf_comp_bwdref_p1, av1_get_pred_cdf_comp_ref_p, av1_get_pred_cdf_comp_ref_p1,
    av1_get_pred_cdf_comp_ref_p2, av1_get_pred_cdf_single_ref_p1, av1_get_pred_cdf_single_ref_p2,
    av1_get_pred_cdf_single_ref_p3, av1_get_pred_cdf_single_ref_p4, av1_get_pred_cdf_single_ref_p5,
    av1_get_pred_cdf_single_ref_p6, av1_get_pred_cdf_uni_comp_ref_p,
    av1_get_pred_cdf_uni_comp_ref_p1, av1_get_pred_cdf_uni_comp_ref_p2,
    av1_get_pred_context_seg_id, av1_get_pred_context_switchable_interp,
    av1_get_reference_mode_cdf, av1_get_skip_mode_context, av1_get_skip_txfm_context,
    av1_get_spatial_seg_pred, get_comp_group_idx_context, get_comp_index_context,
    get_tx_size_context,
};
use crate::av1::common::reconinter::{
    av1_is_interp_needed, av1_is_wedge_used, is_any_masked_compound_used,
    is_interinter_compound_used,
};
use crate::av1::common::reconintra::{
    av1_allow_intrabc, av1_filter_intra_allowed, av1_is_directional_mode, av1_use_angle_delta,
};
use crate::av1::common::resize::av1_superres_scaled;
use crate::av1::common::restoration::av1_loop_restoration_corners_in_sb;
use crate::av1::common::seg_common::{get_segdata, segfeature_active, set_segment_id};
use crate::av1::common::tile_common::{av1_tile_set_col, av1_tile_set_row};
use crate::av1::encoder::block::{is_rect_tx_allowed, tx_size_to_depth};
use crate::av1::encoder::encodemv::{av1_encode_dv, av1_encode_mv};
use crate::av1::encoder::encoder::{
    av1_resize_scaled, encode_show_existing_frame, get_mi_ext_idx, get_ref_frame_yv12_buf,
    set_ref_ptrs,
};
use crate::av1::encoder::encodetxb::{
    av1_get_cb_coeff_buffer, av1_write_coeffs_txb, av1_write_intra_coeffs_mb,
    core_impl::write_symbol,
};
use crate::av1::encoder::ethread::av1_write_tile_obu_mt;
use crate::av1::encoder::palette::{av1_get_palette_delta_bits_v, av1_index_color_cache};
use crate::av1::encoder::tokenize::is_token_info_allocated;
use crate::av1::encoder::types::*;
use crate::platform::c_assert;
use crate::types::*;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct LargeTileFrameOBU {
    pub tg_hdr_size: u32,
    pub frame_header_size: u32,
}

pub const SETUP_TIME_OH_CONST: i32 = 5;
pub const JOB_DISP_TIME_OH_CONST: i32 = 1;

const HDR_SCRATCH_BYTES: usize = 2048;

#[forbid(unsafe_code)]
pub(crate) mod core_impl {
    use core::ffi::CStr;
    use core::mem::MaybeUninit;

    use crate::aom::aom_integer::{aom_uleb_decode, aom_uleb_encode, aom_uleb_size_in_bytes};
    use crate::aom_dsp::aom_dsp_common::clamp;
    use crate::aom_dsp::binary_codes_writer::aom_write_primitive_refsubexpfin;
    use crate::aom_dsp::bitwriter::{write_bit, write_literal};
    use crate::aom_dsp::recenter::recenter_finite_nonneg;
    use crate::aom_ports::bitops::{aom_ceil_log2, get_msb};
    use crate::av1::common::av1_common_int::is_valid_seq_level_idx;
    use crate::av1::common::blockd::{
        av1_ext_tx_used, av1_get_ext_tx_set_type, av1_get_txb_size_index, av1_num_ext_tx_set,
        get_ext_tx_set, get_ext_tx_types, get_plane_block_size, have_nearmv_in_inter_mode,
        is_inter_compound_mode,
    };
    use crate::av1::common::common::get_unsigned_bits;
    use crate::av1::common::common_data::{
        mi_size_high, mi_size_wide, size_group_lookup, sub_tx_size_map, tx_size_high_unit,
        tx_size_wide_unit, txsize_sqr_map,
    };
    use crate::av1::common::entropymode::av1_ext_tx_ind;
    use crate::av1::common::mvref_common::compound_mode_ctx_map;
    use crate::av1::common::restoration::av1_sgr_params;
    use crate::av1::common::seg_common::{av1_is_segfeature_signed, av1_seg_feature_data_max};
    use crate::av1::encoder::encodetxb::core_impl::write_symbol;
    use crate::av1::encoder::types::*;
    use crate::platform::c_assert;
    use crate::types::*;

    use super::{JOB_DISP_TIME_OH_CONST, SETUP_TIME_OH_CONST};

    /// Safe sequential bit-buffer writer over possibly-uninitialized byte storage.
    pub(crate) struct BitWriter<'a> {
        buf: &'a mut [MaybeUninit<u8>],
        bit_offset: u32,
        cur_byte: u8,
    }

    impl<'a> BitWriter<'a> {
        #[inline]
        pub(crate) fn new(buf: &'a mut [MaybeUninit<u8>]) -> Self {
            Self {
                buf,
                bit_offset: 0,
                cur_byte: 0,
            }
        }

        #[inline]
        pub(crate) fn bit_offset(&self) -> u32 {
            self.bit_offset
        }

        #[inline]
        pub(crate) fn is_byte_aligned(&self) -> bool {
            self.bit_offset.wrapping_rem(8) == 0
        }

        #[inline]
        pub(crate) fn bytes_written(&self) -> u32 {
            self.bit_offset
                .wrapping_div(8)
                .wrapping_add(u32::from(self.bit_offset.wrapping_rem(8) > 0))
        }

        #[inline]
        pub(crate) fn write_bit(&mut self, bit: i32) {
            let off = self.bit_offset;
            let p = (off / 8) as usize;
            let q = 7 - (off % 8);
            if q == 7 {
                self.cur_byte = ((bit & 1) << 7) as u8;
            } else {
                self.cur_byte = (self.cur_byte & !(1u8 << q)) | (((bit & 1) as u8) << q);
            }
            self.buf[p].write(self.cur_byte);
            self.bit_offset = off + 1;
        }

        #[inline]
        pub(crate) fn write_literal(&mut self, data: i32, bits: i32) {
            c_assert!(
                bits <= 31,
                c"bits <= 31",
                c"upstream/aom/aom_dsp/bitwriter_buffer.c",
                55,
                c"aom_wb_write_literal"
            );
            let mut bit = bits - 1;
            while bit >= 0 {
                self.write_bit((data >> bit) & 1);
                bit -= 1;
            }
        }

        #[inline]
        pub(crate) fn write_unsigned_literal(&mut self, data: u32, bits: i32) {
            c_assert!(
                bits <= 32,
                c"bits <= 32",
                c"upstream/aom/aom_dsp/bitwriter_buffer.c",
                62,
                c"aom_wb_write_unsigned_literal"
            );
            let mut bit = bits - 1;
            while bit >= 0 {
                self.write_bit(((data >> bit) & 1) as i32);
                bit -= 1;
            }
        }

        #[inline]
        pub(crate) fn write_inv_signed_literal(&mut self, data: i32, bits: i32) {
            self.write_literal(data, bits + 1);
        }

        #[inline]
        pub(crate) fn write_uvlc(&mut self, mut v: u32) {
            c_assert!(
                v != u32::MAX,
                c"v != UINT32_MAX",
                c"upstream/aom/aom_dsp/bitwriter_buffer.c",
                79,
                c"aom_wb_write_uvlc"
            );
            v = v.wrapping_add(1);
            let leading_zeroes = get_msb(v);
            self.write_literal(0, leading_zeroes);
            self.write_unsigned_literal(v, leading_zeroes + 1);
        }

        #[inline]
        pub(crate) fn write_uniform(&mut self, n: i32, v: i32) {
            let l = get_unsigned_bits(n as u32);
            let m = (1 << l) - n;
            if l == 0 {
                return;
            }
            if v < m {
                self.write_literal(v, l - 1);
            } else {
                self.write_literal(m + ((v - m) >> 1), l - 1);
                self.write_literal((v - m) & 1, 1);
            }
        }

        #[inline]
        fn write_primitive_quniform(&mut self, n: u16, v: u16) {
            if n <= 1 {
                return;
            }
            let l = get_msb(u32::from(n)) + 1;
            let m = (1 << l) - i32::from(n);
            if i32::from(v) < m {
                self.write_literal(i32::from(v), l - 1);
            } else {
                self.write_literal(m + ((i32::from(v) - m) >> 1), l - 1);
                self.write_bit((i32::from(v) - m) & 1);
            }
        }

        #[inline]
        fn write_primitive_subexpfin(&mut self, n: u16, k: u16, v: u16) {
            let mut i = 0;
            let mut mk = 0;
            loop {
                let b = if i != 0 {
                    i32::from(k) + i - 1
                } else {
                    i32::from(k)
                };
                let a = 1 << b;
                if i32::from(n) <= mk + 3 * a {
                    self.write_primitive_quniform(
                        (i32::from(n) - mk) as u16,
                        (i32::from(v) - mk) as u16,
                    );
                    break;
                }
                let t = i32::from(i32::from(v) >= mk + a);
                self.write_bit(t);
                if t != 0 {
                    i += 1;
                    mk += a;
                } else {
                    self.write_literal(i32::from(v) - mk, b);
                    break;
                }
            }
        }

        #[inline]
        pub(crate) fn write_signed_primitive_refsubexpfin(
            &mut self,
            n: u16,
            k: u16,
            ref_0: i16,
            v: i16,
        ) {
            let shifted_ref = (i32::from(ref_0) + (i32::from(n) - 1)) as i16;
            let shifted_v = (i32::from(v) + (i32::from(n) - 1)) as i16;
            let scaled_n = ((i32::from(n) << 1) - 1) as u16;
            let recentered = recenter_finite_nonneg(scaled_n, shifted_ref as u16, shifted_v as u16);
            self.write_primitive_subexpfin(scaled_n, k, recentered);
        }

        #[inline]
        pub(crate) fn add_trailing_bits(&mut self) {
            if self.is_byte_aligned() {
                self.write_literal(0x80, 8);
            } else {
                self.write_bit(1);
            }
        }
    }

    #[inline]
    pub(crate) fn put_le16(dst: &mut [u8], val: i32) {
        dst[0] = (val & 0xff) as u8;
        dst[1] = ((val >> 8) & 0xff) as u8;
    }

    #[inline]
    pub(crate) fn put_le24(dst: &mut [u8], val: i32) {
        dst[0] = (val & 0xff) as u8;
        dst[1] = ((val >> 8) & 0xff) as u8;
        dst[2] = ((val >> 16) & 0xff) as u8;
    }

    #[inline]
    pub(crate) fn put_le32(dst: &mut [u8], val: i32) {
        dst[0] = (val & 0xff) as u8;
        dst[1] = ((val >> 8) & 0xff) as u8;
        dst[2] = ((val >> 16) & 0xff) as u8;
        dst[3] = ((val >> 24) & 0xff) as u8;
    }

    #[inline]
    pub(crate) fn put_le32_uninit(dst: &mut [MaybeUninit<u8>], val: i32) {
        let bytes = (val as u32).to_le_bytes();
        dst[0].write(bytes[0]);
        dst[1].write(bytes[1]);
        dst[2].write(bytes[2]);
        dst[3].write(bytes[3]);
    }

    #[inline]
    pub(crate) fn get_le32(src: &[u8]) -> u32 {
        u32::from_le_bytes([src[0], src[1], src[2], src[3]])
    }

    #[inline]
    pub(crate) fn put_varsize(dst: &mut [u8], sz: usize, val: i32) {
        match sz {
            1 => dst[0] = (val & 0xff) as u8,
            2 => put_le16(dst, val),
            3 => put_le24(dst, val),
            4 => put_le32(dst, val),
            _ => {
                c_assert!(
                    false,
                    c"0 && \"Invalid size\"",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    3279,
                    c"mem_put_varsize"
                );
            }
        }
    }

    /// Read the `idx`-th 32-bit word starting at `aom_film_grain_t.scaling_points_y`.
    /// Upstream `grain_params.h:107-119` passes `num_*_points * 2 * sizeof(*scaling_points_*)`
    /// (`4 * num_*_points` `i32` words) to `memcmp`, which spans into subsequent `#[repr(C)]`
    /// `i32` fields whenever `num_y_points > 7`, `num_cb_points > 5`, or `num_cr_points > 5`.
    /// Reading the exact same word span safely keeps 100% parity with upstream C without UB.
    #[inline]
    fn film_grain_word(p: &aom_film_grain_t, word_idx: usize) -> i32 {
        match word_idx {
            0..28 => p.scaling_points_y[word_idx / 2][word_idx % 2],
            28 => p.num_y_points,
            29..49 => {
                let k = word_idx - 29;
                p.scaling_points_cb[k / 2][k % 2]
            }
            49 => p.num_cb_points,
            50..70 => {
                let k = word_idx - 50;
                p.scaling_points_cr[k / 2][k % 2]
            }
            70 => p.num_cr_points,
            71 => p.scaling_shift,
            72 => p.ar_coeff_lag,
            73..97 => p.ar_coeffs_y[word_idx - 73],
            _ => 0,
        }
    }

    #[inline]
    fn film_grain_words_eq(
        pa: &aom_film_grain_t,
        pb: &aom_film_grain_t,
        start_word: usize,
        word_count: usize,
    ) -> bool {
        for idx in start_word..start_word + word_count {
            if film_grain_word(pa, idx) != film_grain_word(pb, idx) {
                return false;
            }
        }
        true
    }

    #[inline]
    pub(crate) fn check_grain_params_equiv(pa: &aom_film_grain_t, pb: &aom_film_grain_t) -> bool {
        if pa.apply_grain != pb.apply_grain {
            return false;
        }
        if pa.num_y_points != pb.num_y_points
            || !film_grain_words_eq(pa, pb, 0, (pa.num_y_points as usize) * 4)
        {
            return false;
        }
        if pa.num_cb_points != pb.num_cb_points
            || !film_grain_words_eq(pa, pb, 29, (pa.num_cb_points as usize) * 4)
        {
            return false;
        }
        if pa.num_cr_points != pb.num_cr_points
            || !film_grain_words_eq(pa, pb, 50, (pa.num_cr_points as usize) * 4)
        {
            return false;
        }
        if pa.scaling_shift != pb.scaling_shift || pa.ar_coeff_lag != pb.ar_coeff_lag {
            return false;
        }
        let num_pos = (2 * pa.ar_coeff_lag * (pa.ar_coeff_lag + 1)) as usize;
        if pa.ar_coeffs_y[..num_pos] != pb.ar_coeffs_y[..num_pos]
            || pa.ar_coeffs_cb[..num_pos] != pb.ar_coeffs_cb[..num_pos]
            || pa.ar_coeffs_cr[..num_pos] != pb.ar_coeffs_cr[..num_pos]
        {
            return false;
        }
        pa.ar_coeff_shift == pb.ar_coeff_shift
            && pa.cb_mult == pb.cb_mult
            && pa.cb_luma_mult == pb.cb_luma_mult
            && pa.cb_offset == pb.cb_offset
            && pa.cr_mult == pb.cr_mult
            && pa.cr_luma_mult == pb.cr_luma_mult
            && pa.cr_offset == pb.cr_offset
            && pa.overlap_flag == pb.overlap_flag
            && pa.clip_to_restricted_range == pb.clip_to_restricted_range
            && pa.bit_depth == pb.bit_depth
            && pa.chroma_scaling_from_luma == pb.chroma_scaling_from_luma
            && pa.grain_scale_shift == pb.grain_scale_shift
    }

    #[inline]
    pub(crate) fn neg_interleave(x: i32, ref_0: i32, max: i32) -> i32 {
        c_assert!(
            x < max,
            c"x < max",
            c"upstream/aom/av1/encoder/bitstream.c",
            434,
            c"av1_neg_interleave"
        );
        let diff = x - ref_0;
        if ref_0 == 0 {
            return x;
        }
        if ref_0 >= max - 1 {
            return -x + max - 1;
        }
        if 2 * ref_0 < max {
            if diff.wrapping_abs() <= ref_0 {
                if diff > 0 {
                    (diff << 1) - 1
                } else {
                    (-diff) << 1
                }
            } else {
                x
            }
        } else if diff.wrapping_abs() < max - ref_0 {
            if diff > 0 {
                (diff << 1) - 1
            } else {
                (-diff) << 1
            }
        } else {
            max - x - 1
        }
    }

    #[inline]
    pub(crate) fn choose_size_bytes(mut size: u32, spare_msbs: i32) -> i32 {
        if spare_msbs > 0 && (size >> (32 - spare_msbs)) != 0 {
            return -1;
        }
        size <<= spare_msbs;
        if (size >> 24) != 0 {
            4
        } else if (size >> 16) != 0 {
            3
        } else if (size >> 8) != 0 {
            2
        } else {
            1
        }
    }

    pub(crate) fn remux_tiles(
        large_scale: bool,
        tile_cols: usize,
        tile_rows: usize,
        dst: &mut [u8],
        max_tile_size: u32,
        max_tile_col_size: u32,
    ) -> (usize, i32, i32) {
        let (tsb, tcsb) = if large_scale {
            (
                choose_size_bytes(max_tile_size, 1),
                choose_size_bytes(max_tile_col_size, 0),
            )
        } else {
            (choose_size_bytes(max_tile_size, 0), 4)
        };
        c_assert!(
            tsb > 0,
            c"tsb > 0",
            c"upstream/aom/av1/encoder/bitstream.c",
            3303,
            c"remux_tiles"
        );
        c_assert!(
            tcsb > 0,
            c"tcsb > 0",
            c"upstream/aom/av1/encoder/bitstream.c",
            3304,
            c"remux_tiles"
        );
        let data_size = dst.len();
        if tsb == 4 && tcsb == 4 {
            return (data_size, tsb, tcsb);
        }
        let tsb_u = tsb as usize;
        let tcsb_u = tcsb as usize;
        let mut wpos = 0usize;
        let mut rpos = 0usize;

        if large_scale {
            for tile_col in 0..tile_cols {
                if tile_col + 1 < tile_cols {
                    let mut tile_col_size = get_le32(&dst[rpos..rpos + 4]);
                    rpos += 4;
                    tile_col_size =
                        tile_col_size.wrapping_sub(((4 - tsb) * tile_rows as i32) as u32);
                    put_varsize(&mut dst[wpos..], tcsb_u, tile_col_size as i32);
                    wpos += tcsb_u;
                }
                for _ in 0..tile_rows {
                    let mut tile_header = get_le32(&dst[rpos..rpos + 4]);
                    rpos += 4;
                    if (tile_header >> 31) != 0 {
                        if tsb < 4 {
                            tile_header >>= 32 - 8 * tsb;
                        }
                        put_varsize(&mut dst[wpos..], tsb_u, tile_header as i32);
                        wpos += tsb_u;
                    } else {
                        put_varsize(&mut dst[wpos..], tsb_u, tile_header as i32);
                        wpos += tsb_u;
                        let payload =
                            tile_header.wrapping_add(AV1_MIN_TILE_SIZE_BYTES as u32) as usize;
                        dst.copy_within(rpos..rpos + payload, wpos);
                        rpos += payload;
                        wpos += payload;
                    }
                }
            }
            c_assert!(
                rpos > wpos,
                c"rpos > wpos",
                c"upstream/aom/av1/encoder/bitstream.c",
                3354,
                c"remux_tiles"
            );
            c_assert!(
                rpos == data_size,
                c"rpos == data_size",
                c"upstream/aom/av1/encoder/bitstream.c",
                3355,
                c"remux_tiles"
            );
            return (wpos, tsb, tcsb);
        }

        let n_tiles = tile_cols * tile_rows;
        for n in 0..n_tiles {
            let tile_size = if n + 1 == n_tiles {
                data_size - rpos
            } else {
                let sz = get_le32(&dst[rpos..rpos + 4]) as i32;
                rpos += 4;
                put_varsize(&mut dst[wpos..], tsb_u, sz);
                wpos += tsb_u;
                (sz + AV1_MIN_TILE_SIZE_BYTES) as usize
            };
            dst.copy_within(rpos..rpos + tile_size, wpos);
            rpos += tile_size;
            wpos += tile_size;
        }
        c_assert!(
            rpos > wpos,
            c"rpos > wpos",
            c"upstream/aom/av1/encoder/bitstream.c",
            3381,
            c"remux_tiles"
        );
        c_assert!(
            rpos == data_size,
            c"rpos == data_size",
            c"upstream/aom/av1/encoder/bitstream.c",
            3382,
            c"remux_tiles"
        );
        (wpos, tsb, tcsb)
    }

    #[inline]
    pub(crate) fn write_obu_header(
        keep_level_stats: u32,
        frame_header_count: &mut i32,
        obu_type: OBU_TYPE,
        has_nonzero_operating_point_idc: bool,
        is_layer_specific_obu: bool,
        obu_extension: i32,
        dst: &mut [MaybeUninit<u8>],
    ) -> u32 {
        c_assert!(
            has_nonzero_operating_point_idc || obu_extension == 0,
            c"IMPLIES(!has_nonzero_operating_point_idc, obu_extension == 0)",
            c"upstream/aom/av1/encoder/bitstream.c",
            3392,
            c"av1_write_obu_header"
        );
        if keep_level_stats != 0 && (obu_type == OBU_FRAME || obu_type == OBU_FRAME_HEADER) {
            *frame_header_count += 1;
        }
        let obu_extension_flag =
            i32::from(has_nonzero_operating_point_idc && is_layer_specific_obu);
        let obu_has_size_field = 1;
        dst[0].write(
            (((obu_type as i32) << 3) | (obu_extension_flag << 2) | (obu_has_size_field << 1))
                as u8,
        );
        if obu_extension_flag != 0 {
            dst[1].write((obu_extension & 0xff) as u8);
            2
        } else {
            1
        }
    }

    #[inline]
    pub(crate) fn write_uleb_obu_size_exact(
        obu_payload_size: usize,
        dest: &mut [MaybeUninit<u8>],
    ) -> bool {
        let mut tmp = [0u8; 8];
        let max_len = dest.len().min(8);
        let Some(coded) = aom_uleb_encode(obu_payload_size as u64, &mut tmp[..max_len]) else {
            return false;
        };
        if coded != dest.len() {
            return false;
        }
        for (d, &b) in dest.iter_mut().zip(&tmp[..coded]) {
            d.write(b);
        }
        true
    }

    #[inline]
    pub(crate) fn write_uleb_obu_size_short(
        obu_payload_size: usize,
        dest: &mut [MaybeUninit<u8>],
    ) -> Option<usize> {
        let mut tmp = [0u8; 4];
        let coded = aom_uleb_encode(obu_payload_size as u64, &mut tmp)?;
        for (d, &b) in dest[..coded].iter_mut().zip(&tmp[..coded]) {
            d.write(b);
        }
        Some(coded)
    }

    #[inline]
    pub(crate) fn obu_memmove_checked(
        obu_header_size: usize,
        obu_payload_size: usize,
        data: &mut [MaybeUninit<u8>],
    ) -> usize {
        let length_field_size = aom_uleb_size_in_bytes(obu_payload_size as u64);
        let move_dst_offset = obu_header_size.wrapping_add(length_field_size);
        let data_size = data.len();
        if obu_payload_size > data_size
            || obu_header_size > data_size.wrapping_sub(obu_payload_size)
        {
            c_assert!(
                false,
                c"0 && \"obu_memmove: output buffer overflow\"",
                c"upstream/aom/av1/encoder/bitstream.c",
                3466,
                c"obu_memmove"
            );
            return 0;
        }
        if move_dst_offset > data_size.wrapping_sub(obu_payload_size) {
            return 0;
        }
        data.copy_within(
            obu_header_size..obu_header_size + obu_payload_size,
            move_dst_offset,
        );
        length_field_size
    }

    #[inline]
    pub(crate) fn write_metadata_obu(
        metadata_type: u64,
        payload: &[u8],
        dst: &mut [MaybeUninit<u8>],
    ) -> usize {
        let dst_size = dst.len();
        let mut tmp = [0u8; 8];
        let Some(coded_size) = aom_uleb_encode(metadata_type, &mut tmp[..dst_size.min(8)]) else {
            return 0;
        };
        for (d, &b) in dst[..coded_size].iter_mut().zip(&tmp[..coded_size]) {
            d.write(b);
        }
        let total = coded_size.wrapping_add(payload.len()).wrapping_add(1);
        if total > dst_size {
            return 0;
        }
        for (d, &b) in dst[coded_size..coded_size + payload.len()]
            .iter_mut()
            .zip(payload)
        {
            d.write(b);
        }
        dst[coded_size + payload.len()].write(0x80);
        total
    }

    pub(crate) fn update_tile_obu_uleb_size(
        obu_header_size: usize,
        buf: &mut [u8],
        total_size: &mut u32,
    ) {
        let total = *total_size as usize;
        let decoded = aom_uleb_decode(&buf[obu_header_size..total]);
        c_assert!(
            decoded.is_some(),
            c"res == 0",
            c"upstream/aom/av1/encoder/bitstream.c",
            4108,
            c"write_tile_obu_size"
        );
        let (payload_size, length_field_size) = decoded.unwrap_or((0, 0));
        let new_payload_size = (total - obu_header_size - length_field_size) as u64;
        if new_payload_size != payload_size {
            let mut tmp = [0u8; 8];
            let encoded = aom_uleb_encode(new_payload_size, &mut tmp[..length_field_size.min(8)]);
            c_assert!(
                encoded.is_some(),
                c"res == 0",
                c"upstream/aom/av1/encoder/bitstream.c",
                4117,
                c"write_tile_obu_size"
            );
            let new_length_field_size = encoded.unwrap_or(0);
            buf[obu_header_size..obu_header_size + new_length_field_size]
                .copy_from_slice(&tmp[..new_length_field_size]);
            if new_length_field_size < length_field_size {
                let src_offset = obu_header_size + length_field_size;
                let dst_offset = obu_header_size + new_length_field_size;
                let live_len = new_payload_size as usize;
                buf.copy_within(src_offset..src_offset + live_len, dst_offset);
                *total_size =
                    (*total_size).wrapping_sub((length_field_size - new_length_field_size) as u32);
            }
        }
    }

    pub(crate) fn calc_pack_bs_mt_workers(
        tile_abs_sums: impl Iterator<Item = u64>,
        num_tiles: i32,
        avail_workers: i32,
        pack_bs_mt_enabled: bool,
    ) -> i32 {
        if !pack_bs_mt_enabled {
            return 1;
        }
        let mut frame_abs_sum_level = 0u64;
        for v in tile_abs_sums {
            frame_abs_sum_level = frame_abs_sum_level.wrapping_add(v);
        }
        let mut ideal_num_workers = 1;
        let job_disp_time_const = num_tiles as f32 * JOB_DISP_TIME_OH_CONST as f32;
        let mut max_sum = 0.0f32;
        let mut num_workers = avail_workers;
        while num_workers > 1 {
            let fas_per_worker_const =
                (num_workers - 1) as f32 / num_workers as f32 * frame_abs_sum_level as f32;
            let setup_time_const = num_workers as f32 * SETUP_TIME_OH_CONST as f32;
            let this_sum =
                fas_per_worker_const - setup_time_const - job_disp_time_const / num_workers as f32;
            if this_sum > max_sum {
                max_sum = this_sum;
                ideal_num_workers = num_workers;
            }
            num_workers -= 1;
        }
        ideal_num_workers
    }

    // ---- Bit-buffer header writers (all safe over BitWriter) ----

    #[inline]
    pub(crate) fn write_profile(profile: BITSTREAM_PROFILE, wb: &mut BitWriter<'_>) {
        c_assert!(
            i32::from(profile) >= PROFILE_0 as i32 && i32::from(profile) < MAX_PROFILES as i32,
            c"profile >= PROFILE_0 && profile < MAX_PROFILES",
            c"upstream/aom/av1/encoder/bitstream.c",
            2419,
            c"write_profile"
        );
        wb.write_literal(i32::from(profile), PROFILE_BITS);
    }

    #[inline]
    pub(crate) fn write_bitdepth(seq_params: &SequenceHeader, wb: &mut BitWriter<'_>) {
        wb.write_bit(i32::from(seq_params.bit_depth != AOM_BITS_8));
        if i32::from(seq_params.profile) == PROFILE_2 as i32 && seq_params.bit_depth != AOM_BITS_8 {
            wb.write_bit(i32::from(seq_params.bit_depth != AOM_BITS_10));
        }
    }

    #[inline]
    pub(crate) fn write_color_config(seq_params: &SequenceHeader, wb: &mut BitWriter<'_>) {
        write_bitdepth(seq_params, wb);
        let is_monochrome = i32::from(seq_params.monochrome);
        if i32::from(seq_params.profile) != PROFILE_1 as i32 {
            wb.write_bit(is_monochrome);
        } else {
            c_assert!(
                is_monochrome == 0,
                c"!is_monochrome",
                c"upstream/aom/av1/encoder/bitstream.c",
                2441,
                c"write_color_config"
            );
        }
        if seq_params.color_primaries == AOM_CICP_CP_UNSPECIFIED
            && seq_params.transfer_characteristics == AOM_CICP_TC_UNSPECIFIED
            && seq_params.matrix_coefficients == AOM_CICP_MC_UNSPECIFIED
        {
            wb.write_bit(0);
        } else {
            wb.write_bit(1);
            wb.write_literal(seq_params.color_primaries as i32, 8);
            wb.write_literal(seq_params.transfer_characteristics as i32, 8);
            wb.write_literal(seq_params.matrix_coefficients as i32, 8);
        }
        if is_monochrome != 0 {
            wb.write_bit(seq_params.color_range);
            return;
        }
        if seq_params.color_primaries == AOM_CICP_CP_BT_709
            && seq_params.transfer_characteristics == AOM_CICP_TC_SRGB
            && seq_params.matrix_coefficients == AOM_CICP_MC_IDENTITY
        {
            c_assert!(
                seq_params.subsampling_x == 0 && seq_params.subsampling_y == 0,
                c"seq_params->subsampling_x == 0 && seq_params->subsampling_y == 0",
                c"upstream/aom/av1/encoder/bitstream.c",
                2460,
                c"write_color_config"
            );
            c_assert!(
                i32::from(seq_params.profile) == PROFILE_1 as i32
                    || (i32::from(seq_params.profile) == PROFILE_2 as i32
                        && seq_params.bit_depth == AOM_BITS_12),
                c"seq_params->profile == PROFILE_1 || (seq_params->profile == PROFILE_2 && seq_params->bit_depth == AOM_BITS_12)",
                c"upstream/aom/av1/encoder/bitstream.c",
                2463,
                c"write_color_config"
            );
        } else {
            wb.write_bit(seq_params.color_range);
            if i32::from(seq_params.profile) == PROFILE_0 as i32 {
                c_assert!(
                    seq_params.subsampling_x == 1 && seq_params.subsampling_y == 1,
                    c"seq_params->subsampling_x == 1 && seq_params->subsampling_y == 1",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    2469,
                    c"write_color_config"
                );
            } else if i32::from(seq_params.profile) == PROFILE_1 as i32 {
                c_assert!(
                    seq_params.subsampling_x == 0 && seq_params.subsampling_y == 0,
                    c"seq_params->subsampling_x == 0 && seq_params->subsampling_y == 0",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    2472,
                    c"write_color_config"
                );
            } else if i32::from(seq_params.profile) == PROFILE_2 as i32 {
                if seq_params.bit_depth == AOM_BITS_12 {
                    wb.write_bit(seq_params.subsampling_x);
                    if seq_params.subsampling_x == 0 {
                        c_assert!(
                            seq_params.subsampling_y == 0,
                            c"seq_params->subsampling_y == 0 && \"4:4:0 subsampling not allowed in AV1\"",
                            c"upstream/aom/av1/encoder/bitstream.c",
                            2479,
                            c"write_color_config"
                        );
                    } else {
                        wb.write_bit(seq_params.subsampling_y);
                    }
                } else {
                    c_assert!(
                        seq_params.subsampling_x == 1 && seq_params.subsampling_y == 0,
                        c"seq_params->subsampling_x == 1 && seq_params->subsampling_y == 0",
                        c"upstream/aom/av1/encoder/bitstream.c",
                        2486,
                        c"write_color_config"
                    );
                }
            }
            if seq_params.matrix_coefficients == AOM_CICP_MC_IDENTITY {
                c_assert!(
                    seq_params.subsampling_x == 0 && seq_params.subsampling_y == 0,
                    c"seq_params->subsampling_x == 0 && seq_params->subsampling_y == 0",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    2490,
                    c"write_color_config"
                );
            }
            if seq_params.subsampling_x == 1 && seq_params.subsampling_y == 1 {
                wb.write_literal(seq_params.chroma_sample_position as i32, 2);
            }
        }
        wb.write_bit(i32::from(seq_params.separate_uv_delta_q));
    }

    #[inline]
    pub(crate) fn write_timing_info_header(
        timing_info: &aom_timing_info_t,
        wb: &mut BitWriter<'_>,
    ) {
        wb.write_unsigned_literal(timing_info.num_units_in_display_tick, 32);
        wb.write_unsigned_literal(timing_info.time_scale, 32);
        wb.write_bit(timing_info.equal_picture_interval);
        if timing_info.equal_picture_interval != 0 {
            wb.write_uvlc(timing_info.num_ticks_per_picture.wrapping_sub(1));
        }
    }

    #[inline]
    pub(crate) fn write_decoder_model_info(info: &aom_dec_model_info_t, wb: &mut BitWriter<'_>) {
        wb.write_literal(info.encoder_decoder_buffer_delay_length - 1, 5);
        wb.write_unsigned_literal(info.num_units_in_decoding_tick, 32);
        wb.write_literal(info.buffer_removal_time_length - 1, 5);
        wb.write_literal(info.frame_presentation_time_length - 1, 5);
    }

    #[inline]
    pub(crate) fn write_dec_model_op_parameters(
        op_params: &aom_dec_model_op_parameters_t,
        buffer_delay_length: i32,
        wb: &mut BitWriter<'_>,
    ) {
        wb.write_unsigned_literal(op_params.decoder_buffer_delay, buffer_delay_length);
        wb.write_unsigned_literal(op_params.encoder_buffer_delay, buffer_delay_length);
        wb.write_bit(op_params.low_delay_mode_flag);
    }

    #[inline]
    pub(crate) fn write_bitstream_level(seq_level_idx: AV1_LEVEL, wb: &mut BitWriter<'_>) {
        c_assert!(
            is_valid_seq_level_idx(seq_level_idx) != 0,
            c"is_valid_seq_level_idx(seq_level_idx)",
            c"upstream/aom/av1/encoder/bitstream.c",
            3499,
            c"write_bitstream_level"
        );
        wb.write_literal(i32::from(seq_level_idx), LEVEL_BITS);
    }

    #[inline]
    pub(crate) fn write_sb_size(seq_params: &SequenceHeader, wb: &mut BitWriter<'_>) {
        c_assert!(
            seq_params.mib_size == i32::from(mi_size_wide[seq_params.sb_size as usize]),
            c"seq_params->mib_size == mi_size_wide[seq_params->sb_size]",
            c"upstream/aom/av1/encoder/bitstream.c",
            2648,
            c"write_sb_size"
        );
        c_assert!(
            seq_params.mib_size == (1 << seq_params.mib_size_log2),
            c"seq_params->mib_size == 1 << seq_params->mib_size_log2",
            c"upstream/aom/av1/encoder/bitstream.c",
            2649,
            c"write_sb_size"
        );
        c_assert!(
            seq_params.sb_size == BLOCK_128X128 || seq_params.sb_size == BLOCK_64X64,
            c"seq_params->sb_size == BLOCK_128X128 || seq_params->sb_size == BLOCK_64X64",
            c"upstream/aom/av1/encoder/bitstream.c",
            2651,
            c"write_sb_size"
        );
        wb.write_bit(i32::from(seq_params.sb_size == BLOCK_128X128));
    }

    #[inline]
    pub(crate) fn write_sequence_header(seq_params: &SequenceHeader, wb: &mut BitWriter<'_>) {
        wb.write_literal(seq_params.num_bits_width - 1, 4);
        wb.write_literal(seq_params.num_bits_height - 1, 4);
        wb.write_literal(seq_params.max_frame_width - 1, seq_params.num_bits_width);
        wb.write_literal(seq_params.max_frame_height - 1, seq_params.num_bits_height);
        if seq_params.reduced_still_picture_hdr == 0 {
            wb.write_bit(i32::from(seq_params.frame_id_numbers_present_flag));
            if seq_params.frame_id_numbers_present_flag != 0 {
                wb.write_literal(seq_params.delta_frame_id_length - 2, 4);
                wb.write_literal(
                    seq_params.frame_id_length - seq_params.delta_frame_id_length - 1,
                    3,
                );
            }
        }
        write_sb_size(seq_params, wb);
        wb.write_bit(i32::from(seq_params.enable_filter_intra));
        wb.write_bit(i32::from(seq_params.enable_intra_edge_filter));
        if seq_params.reduced_still_picture_hdr == 0 {
            wb.write_bit(i32::from(seq_params.enable_interintra_compound));
            wb.write_bit(i32::from(seq_params.enable_masked_compound));
            wb.write_bit(i32::from(seq_params.enable_warped_motion));
            wb.write_bit(i32::from(seq_params.enable_dual_filter));
            wb.write_bit(seq_params.order_hint_info.enable_order_hint);
            if seq_params.order_hint_info.enable_order_hint != 0 {
                wb.write_bit(seq_params.order_hint_info.enable_dist_wtd_comp);
                wb.write_bit(seq_params.order_hint_info.enable_ref_frame_mvs);
            }
            if seq_params.force_screen_content_tools == 2 {
                wb.write_bit(1);
            } else {
                wb.write_bit(0);
                wb.write_bit(i32::from(seq_params.force_screen_content_tools));
            }
            if seq_params.force_screen_content_tools > 0 {
                if seq_params.force_integer_mv == 2 {
                    wb.write_bit(1);
                } else {
                    wb.write_bit(0);
                    wb.write_bit(i32::from(seq_params.force_integer_mv));
                }
            } else {
                c_assert!(
                    seq_params.force_integer_mv == 2,
                    c"seq_params->force_integer_mv == 2",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    2709,
                    c"write_sequence_header"
                );
            }
            if seq_params.order_hint_info.enable_order_hint != 0 {
                wb.write_literal(seq_params.order_hint_info.order_hint_bits_minus_1, 3);
            }
        }
        wb.write_bit(i32::from(seq_params.enable_superres));
        wb.write_bit(i32::from(seq_params.enable_cdef));
        wb.write_bit(i32::from(seq_params.enable_restoration));
    }

    pub(crate) fn write_sequence_header_obu(
        seq_params: &SequenceHeader,
        wb: &mut BitWriter<'_>,
    ) -> u32 {
        write_profile(seq_params.profile, wb);
        wb.write_bit(i32::from(seq_params.still_picture));
        c_assert!(
            seq_params.still_picture != 0 || seq_params.reduced_still_picture_hdr == 0,
            c"IMPLIES(!seq_params->still_picture, !seq_params->reduced_still_picture_hdr)",
            c"upstream/aom/av1/encoder/bitstream.c",
            3515,
            c"av1_write_sequence_header_obu"
        );
        wb.write_bit(i32::from(seq_params.reduced_still_picture_hdr));
        if seq_params.reduced_still_picture_hdr != 0 {
            c_assert!(
                seq_params.timing_info_present == 0,
                c"seq_params->timing_info_present == 0",
                c"upstream/aom/av1/encoder/bitstream.c",
                3520,
                c"av1_write_sequence_header_obu"
            );
            c_assert!(
                seq_params.decoder_model_info_present_flag == 0,
                c"seq_params->decoder_model_info_present_flag == 0",
                c"upstream/aom/av1/encoder/bitstream.c",
                3521,
                c"av1_write_sequence_header_obu"
            );
            c_assert!(
                seq_params.display_model_info_present_flag == 0,
                c"seq_params->display_model_info_present_flag == 0",
                c"upstream/aom/av1/encoder/bitstream.c",
                3522,
                c"av1_write_sequence_header_obu"
            );
            write_bitstream_level(seq_params.seq_level_idx[0], wb);
        } else {
            wb.write_bit(seq_params.timing_info_present);
            if seq_params.timing_info_present != 0 {
                write_timing_info_header(&seq_params.timing_info, wb);
                wb.write_bit(i32::from(seq_params.decoder_model_info_present_flag));
                if seq_params.decoder_model_info_present_flag != 0 {
                    write_decoder_model_info(&seq_params.decoder_model_info, wb);
                }
            }
            wb.write_bit(i32::from(seq_params.display_model_info_present_flag));
            wb.write_literal(
                seq_params.operating_points_cnt_minus_1,
                OP_POINTS_CNT_MINUS_1_BITS,
            );
            let op_cnt = (seq_params.operating_points_cnt_minus_1 + 1) as usize;
            for i in 0..op_cnt {
                wb.write_literal(seq_params.operating_point_idc[i], OP_POINTS_IDC_BITS);
                write_bitstream_level(seq_params.seq_level_idx[i], wb);
                if u32::from(seq_params.seq_level_idx[i]) >= SEQ_LEVEL_4_0 {
                    wb.write_bit(i32::from(seq_params.tier[i]));
                }
                if seq_params.decoder_model_info_present_flag != 0 {
                    wb.write_bit(seq_params.op_params[i].decoder_model_param_present_flag);
                    if seq_params.op_params[i].decoder_model_param_present_flag != 0 {
                        write_dec_model_op_parameters(
                            &seq_params.op_params[i],
                            seq_params
                                .decoder_model_info
                                .encoder_decoder_buffer_delay_length,
                            wb,
                        );
                    }
                }
                if seq_params.display_model_info_present_flag != 0 {
                    wb.write_bit(seq_params.op_params[i].display_model_param_present_flag);
                    if seq_params.op_params[i].display_model_param_present_flag != 0 {
                        c_assert!(
                            seq_params.op_params[i].initial_display_delay >= 1,
                            c"seq_params->op_params[i].initial_display_delay >= 1",
                            c"upstream/aom/av1/encoder/bitstream.c",
                            3561,
                            c"av1_write_sequence_header_obu"
                        );
                        c_assert!(
                            seq_params.op_params[i].initial_display_delay <= 10,
                            c"seq_params->op_params[i].initial_display_delay <= 10",
                            c"upstream/aom/av1/encoder/bitstream.c",
                            3562,
                            c"av1_write_sequence_header_obu"
                        );
                        wb.write_literal(seq_params.op_params[i].initial_display_delay - 1, 4);
                    }
                }
            }
        }
        write_sequence_header(seq_params, wb);
        write_color_config(seq_params, wb);
        wb.write_bit(i32::from(seq_params.film_grain_params_present));
        wb.add_trailing_bits();
        wb.bytes_written()
    }

    pub(crate) fn write_tile_group_header(
        start_tile: i32,
        end_tile: i32,
        tiles_log2: i32,
        tile_start_and_end_present_flag: i32,
        wb: &mut BitWriter<'_>,
    ) -> u32 {
        if tiles_log2 == 0 {
            return 0;
        }
        wb.write_bit(tile_start_and_end_present_flag);
        if tile_start_and_end_present_flag != 0 {
            wb.write_literal(start_tile, tiles_log2);
            wb.write_literal(end_tile, tiles_log2);
        }
        wb.bytes_written()
    }

    #[inline]
    pub(crate) fn write_delta_q(wb: &mut BitWriter<'_>, delta_q: i32) {
        if delta_q != 0 {
            wb.write_bit(1);
            wb.write_inv_signed_literal(delta_q, 6);
        } else {
            wb.write_bit(0);
        }
    }

    pub(crate) fn encode_quantization(
        quant_params: &CommonQuantParams,
        num_planes: i32,
        separate_uv_delta_q: bool,
        wb: &mut BitWriter<'_>,
    ) {
        wb.write_literal(quant_params.base_qindex, QINDEX_BITS);
        write_delta_q(wb, quant_params.y_dc_delta_q);
        if num_planes > 1 {
            let diff_uv_delta = i32::from(
                quant_params.u_dc_delta_q != quant_params.v_dc_delta_q
                    || quant_params.u_ac_delta_q != quant_params.v_ac_delta_q,
            );
            if separate_uv_delta_q {
                wb.write_bit(diff_uv_delta);
            }
            write_delta_q(wb, quant_params.u_dc_delta_q);
            write_delta_q(wb, quant_params.u_ac_delta_q);
            if diff_uv_delta != 0 {
                write_delta_q(wb, quant_params.v_dc_delta_q);
                write_delta_q(wb, quant_params.v_ac_delta_q);
            }
        }
        wb.write_bit(i32::from(quant_params.using_qmatrix));
        if quant_params.using_qmatrix {
            wb.write_literal(quant_params.qmatrix_level_y, QM_LEVEL_BITS);
            wb.write_literal(quant_params.qmatrix_level_u, QM_LEVEL_BITS);
            if !separate_uv_delta_q {
                c_assert!(
                    quant_params.qmatrix_level_u == quant_params.qmatrix_level_v,
                    c"quant_params->qmatrix_level_u == quant_params->qmatrix_level_v",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    2135,
                    c"encode_quantization"
                );
            } else {
                wb.write_literal(quant_params.qmatrix_level_v, QM_LEVEL_BITS);
            }
        }
    }

    pub(crate) fn encode_segmentation(
        seg: &segmentation,
        primary_ref_frame: i32,
        wb: &mut BitWriter<'_>,
    ) {
        wb.write_bit(i32::from(seg.enabled));
        if seg.enabled == 0 {
            return;
        }
        if primary_ref_frame != PRIMARY_REF_NONE {
            wb.write_bit(i32::from(seg.update_map));
            if seg.update_map != 0 {
                wb.write_bit(i32::from(seg.temporal_update));
            }
            wb.write_bit(i32::from(seg.update_data));
        }
        if seg.update_data != 0 {
            for i in 0..(MAX_SEGMENTS as usize) {
                for j in 0..(SEG_LVL_MAX as usize) {
                    let active =
                        i32::from(seg.enabled != 0 && (seg.feature_mask[i] & (1u32 << j)) != 0);
                    wb.write_bit(active);
                    if active != 0 {
                        let feat = j as SEG_LVL_FEATURES;
                        let data_max = av1_seg_feature_data_max(feat);
                        let data_min = -data_max;
                        let ubits = get_unsigned_bits(data_max as u32);
                        let data = clamp(i32::from(seg.feature_data[i][j]), data_min, data_max);
                        if av1_is_segfeature_signed(feat) != 0 {
                            wb.write_inv_signed_literal(data, ubits);
                        } else {
                            wb.write_literal(data, ubits);
                        }
                    }
                }
            }
        }
    }

    pub(crate) fn encode_loopfilter(
        lf: &loopfilter,
        coded_lossless: bool,
        allow_intrabc: bool,
        num_planes: i32,
        last_ref_deltas: &[i8; 8],
        last_mode_deltas: &[i8; 2],
        wb: &mut BitWriter<'_>,
    ) {
        c_assert!(
            !coded_lossless,
            c"!cm->features.coded_lossless",
            c"upstream/aom/av1/encoder/bitstream.c",
            2032,
            c"encode_loopfilter"
        );
        if allow_intrabc {
            return;
        }
        wb.write_literal(lf.filter_level[0], 6);
        wb.write_literal(lf.filter_level[1], 6);
        if num_planes > 1 && (lf.filter_level[0] != 0 || lf.filter_level[1] != 0) {
            wb.write_literal(lf.filter_level_u, 6);
            wb.write_literal(lf.filter_level_v, 6);
        }
        wb.write_literal(lf.sharpness_level, 3);
        wb.write_bit(i32::from(lf.mode_ref_delta_enabled));
        if lf.mode_ref_delta_enabled != 0 {
            let meaningful = lf.mode_ref_delta_update != 0
                && (lf.ref_deltas != *last_ref_deltas || lf.mode_deltas != *last_mode_deltas);
            wb.write_bit(i32::from(meaningful));
            if !meaningful {
                return;
            }
            for i in 0..(REF_FRAMES as usize) {
                let delta = i32::from(lf.ref_deltas[i]);
                let changed = i32::from(lf.ref_deltas[i] != last_ref_deltas[i]);
                wb.write_bit(changed);
                if changed != 0 {
                    wb.write_inv_signed_literal(delta, 6);
                }
            }
            for i in 0..(MAX_MODE_LF_DELTAS as usize) {
                let delta = i32::from(lf.mode_deltas[i]);
                let changed = i32::from(lf.mode_deltas[i] != last_mode_deltas[i]);
                wb.write_bit(changed);
                if changed != 0 {
                    wb.write_inv_signed_literal(delta, 6);
                }
            }
        }
    }

    pub(crate) fn encode_cdef(
        cdef_info: &CdefInfo,
        coded_lossless: bool,
        enable_cdef: u8,
        allow_intrabc: bool,
        num_planes: i32,
        wb: &mut BitWriter<'_>,
    ) {
        c_assert!(
            !coded_lossless,
            c"!cm->features.coded_lossless",
            c"upstream/aom/av1/encoder/bitstream.c",
            2088,
            c"encode_cdef"
        );
        if enable_cdef == 0 || allow_intrabc {
            return;
        }
        wb.write_literal(cdef_info.cdef_damping - 3, 2);
        wb.write_literal(cdef_info.cdef_bits, 2);
        for i in 0..(cdef_info.nb_cdef_strengths as usize) {
            wb.write_literal(cdef_info.cdef_strengths[i], CDEF_STRENGTH_BITS);
            if num_planes > 1 {
                wb.write_literal(cdef_info.cdef_uv_strengths[i], CDEF_STRENGTH_BITS);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn encode_restoration_mode(
        all_lossless: bool,
        enable_restoration: u8,
        allow_intrabc: bool,
        sb_size: BLOCK_SIZE,
        subsampling_x: i32,
        subsampling_y: i32,
        num_planes: usize,
        rst_types: &[RestorationType; 3],
        rst_unit_sizes: &[i32; 3],
        wb: &mut BitWriter<'_>,
    ) {
        c_assert!(
            !all_lossless,
            c"!cm->features.all_lossless",
            c"upstream/aom/av1/encoder/bitstream.c",
            1776,
            c"encode_restoration_mode"
        );
        if enable_restoration == 0 || allow_intrabc {
            return;
        }
        let mut all_none = true;
        let mut chroma_none = true;
        for (p, &rtype) in rst_types[..num_planes].iter().enumerate() {
            if rtype != RESTORE_NONE {
                all_none = false;
                if p != 0 {
                    chroma_none = false;
                }
            }
            match rtype {
                RESTORE_NONE => {
                    wb.write_bit(0);
                    wb.write_bit(0);
                }
                RESTORE_WIENER => {
                    wb.write_bit(1);
                    wb.write_bit(0);
                }
                RESTORE_SGRPROJ => {
                    wb.write_bit(1);
                    wb.write_bit(1);
                }
                RESTORE_SWITCHABLE => {
                    wb.write_bit(0);
                    wb.write_bit(1);
                }
                _ => {
                    c_assert!(
                        false,
                        c"0",
                        c"upstream/aom/av1/encoder/bitstream.c",
                        1804,
                        c"encode_restoration_mode"
                    );
                }
            }
        }
        if !all_none {
            c_assert!(
                sb_size == BLOCK_64X64 || sb_size == BLOCK_128X128,
                c"cm->seq_params->sb_size == BLOCK_64X64 || cm->seq_params->sb_size == BLOCK_128X128",
                c"upstream/aom/av1/encoder/bitstream.c",
                1809,
                c"encode_restoration_mode"
            );
            let sb_px = if sb_size == BLOCK_128X128 { 128 } else { 64 };
            c_assert!(
                rst_unit_sizes[0] >= sb_px,
                c"rsi->restoration_unit_size >= sb_size",
                c"upstream/aom/av1/encoder/bitstream.c",
                1814,
                c"encode_restoration_mode"
            );
            if sb_px == 64 {
                wb.write_bit(i32::from(rst_unit_sizes[0] > 64));
            }
            if rst_unit_sizes[0] > 64 {
                wb.write_bit(i32::from(rst_unit_sizes[0] > 128));
            }
        }
        if num_planes > 1 {
            let s = subsampling_x.min(subsampling_y);
            if s != 0 && !chroma_none {
                wb.write_bit(i32::from(rst_unit_sizes[1] != rst_unit_sizes[0]));
                c_assert!(
                    rst_unit_sizes[1] == rst_unit_sizes[0]
                        || rst_unit_sizes[1] == (rst_unit_sizes[0] >> s),
                    c"cm->rst_info[1].restoration_unit_size == cm->rst_info[0].restoration_unit_size || cm->rst_info[1].restoration_unit_size == (cm->rst_info[0].restoration_unit_size >> s)",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    1834,
                    c"encode_restoration_mode"
                );
                c_assert!(
                    rst_unit_sizes[2] == rst_unit_sizes[1],
                    c"cm->rst_info[2].restoration_unit_size == cm->rst_info[1].restoration_unit_size",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    1836,
                    c"encode_restoration_mode"
                );
            } else if s == 0 {
                c_assert!(
                    rst_unit_sizes[1] == rst_unit_sizes[0],
                    c"cm->rst_info[1].restoration_unit_size == cm->rst_info[0].restoration_unit_size",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    1839,
                    c"encode_restoration_mode"
                );
                c_assert!(
                    rst_unit_sizes[2] == rst_unit_sizes[1],
                    c"cm->rst_info[2].restoration_unit_size == cm->rst_info[1].restoration_unit_size",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    1841,
                    c"encode_restoration_mode"
                );
            }
        }
    }

    #[inline]
    pub(crate) fn write_frame_interp_filter(filter: InterpFilter, wb: &mut BitWriter<'_>) {
        wb.write_bit(i32::from(filter == SWITCHABLE));
        if filter != SWITCHABLE {
            wb.write_literal(i32::from(filter), LOG_SWITCHABLE_FILTERS);
        }
    }

    pub(crate) fn write_tile_info_max_tile(
        mi_cols: i32,
        mi_rows: i32,
        mib_size_log2: i32,
        tiles: &CommonTileParams,
        wb: &mut BitWriter<'_>,
    ) {
        let mut width_sb = (mi_cols + (1 << mib_size_log2) - 1) >> mib_size_log2;
        let mut height_sb = (mi_rows + (1 << mib_size_log2) - 1) >> mib_size_log2;
        wb.write_bit(tiles.uniform_spacing);
        if tiles.uniform_spacing != 0 {
            for _ in 0..(tiles.log2_cols - tiles.min_log2_cols) {
                wb.write_bit(1);
            }
            if tiles.log2_cols < tiles.max_log2_cols {
                wb.write_bit(0);
            }
            for _ in 0..(tiles.log2_rows - tiles.min_log2_rows) {
                wb.write_bit(1);
            }
            if tiles.log2_rows < tiles.max_log2_rows {
                wb.write_bit(0);
            }
        } else {
            for i in 0..(tiles.cols as usize) {
                let size_sb = tiles.col_start_sb[i + 1] - tiles.col_start_sb[i];
                wb.write_uniform(width_sb.min(tiles.max_width_sb), size_sb - 1);
                width_sb -= size_sb;
            }
            c_assert!(
                width_sb == 0,
                c"width_sb == 0",
                c"upstream/aom/av1/encoder/bitstream.c",
                2236,
                c"write_tile_info_max_tile"
            );
            for i in 0..(tiles.rows as usize) {
                let size_sb = tiles.row_start_sb[i + 1] - tiles.row_start_sb[i];
                wb.write_uniform(height_sb.min(tiles.max_height_sb), size_sb - 1);
                height_sb -= size_sb;
            }
            c_assert!(
                height_sb == 0,
                c"height_sb == 0",
                c"upstream/aom/av1/encoder/bitstream.c",
                2245,
                c"write_tile_info_max_tile"
            );
        }
    }

    pub(crate) fn write_tile_info(
        mi_cols: i32,
        mi_rows: i32,
        mib_size_log2: i32,
        tiles: &CommonTileParams,
        wb: &mut BitWriter<'_>,
    ) -> u32 {
        write_tile_info_max_tile(mi_cols, mi_rows, mib_size_log2, tiles, wb);
        let saved_bit_offset = wb.bit_offset();
        if tiles.rows * tiles.cols > 1 {
            wb.write_literal(0, tiles.log2_cols + tiles.log2_rows);
            wb.write_literal(3, 2);
        }
        saved_bit_offset
    }

    pub(crate) fn write_ext_tile_info(tiles: &CommonTileParams, wb: &mut BitWriter<'_>) -> u32 {
        let mod_0 = wb.bit_offset().wrapping_rem(8) as i32;
        if mod_0 > 0 {
            wb.write_literal(0, 8 - mod_0);
        }
        c_assert!(
            wb.is_byte_aligned(),
            c"aom_wb_is_byte_aligned(wb)",
            c"upstream/aom/av1/encoder/bitstream.c",
            2269,
            c"write_ext_tile_info"
        );
        let saved_bit_offset = wb.bit_offset();
        if tiles.rows * tiles.cols > 1 {
            wb.write_literal(0, 2);
            wb.write_literal(0, 2);
        }
        saved_bit_offset
    }

    #[inline]
    pub(crate) fn write_render_size(
        scaling_active: bool,
        render_width: i32,
        render_height: i32,
        wb: &mut BitWriter<'_>,
    ) {
        wb.write_bit(i32::from(scaling_active));
        if scaling_active {
            wb.write_literal(render_width - 1, 16);
            wb.write_literal(render_height - 1, 16);
        }
    }

    #[inline]
    pub(crate) fn write_superres_scale(
        enable_superres: u8,
        superres_scale_denominator: u8,
        wb: &mut BitWriter<'_>,
    ) {
        if enable_superres == 0 {
            c_assert!(
                i32::from(superres_scale_denominator) == SCALE_NUMERATOR,
                c"cm->superres_scale_denominator == SCALE_NUMERATOR",
                c"upstream/aom/av1/encoder/bitstream.c",
                2347,
                c"write_superres_scale"
            );
            return;
        }
        let denom = i32::from(superres_scale_denominator);
        if denom == SCALE_NUMERATOR {
            wb.write_bit(0);
        } else {
            wb.write_bit(1);
            c_assert!(
                denom >= SUPERRES_SCALE_DENOMINATOR_MIN,
                c"cm->superres_scale_denominator >= SUPERRES_SCALE_DENOMINATOR_MIN",
                c"upstream/aom/av1/encoder/bitstream.c",
                2356,
                c"write_superres_scale"
            );
            c_assert!(
                denom < SUPERRES_SCALE_DENOMINATOR_MIN + (1 << SUPERRES_SCALE_BITS),
                c"cm->superres_scale_denominator < SUPERRES_SCALE_DENOMINATOR_MIN + (1 << SUPERRES_SCALE_BITS)",
                c"upstream/aom/av1/encoder/bitstream.c",
                2358,
                c"write_superres_scale"
            );
            wb.write_literal(denom - SUPERRES_SCALE_DENOMINATOR_MIN, SUPERRES_SCALE_BITS);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn write_frame_size(
        seq_params: &SequenceHeader,
        superres_upscaled_width: i32,
        superres_upscaled_height: i32,
        superres_scale_denominator: u8,
        resize_scaled: bool,
        render_width: i32,
        render_height: i32,
        frame_size_override: bool,
        wb: &mut BitWriter<'_>,
    ) -> Result<(), &'static CStr> {
        if frame_size_override {
            wb.write_literal(superres_upscaled_width - 1, seq_params.num_bits_width);
            wb.write_literal(superres_upscaled_height - 1, seq_params.num_bits_height);
        } else if superres_upscaled_width != seq_params.max_frame_width
            || superres_upscaled_height != seq_params.max_frame_height
        {
            return Err(
                c"Frame dimensions are different from the maximum values when frame_size_override_flag is 0",
            );
        }
        write_superres_scale(seq_params.enable_superres, superres_scale_denominator, wb);
        write_render_size(resize_scaled, render_width, render_height, wb);
        Ok(())
    }

    pub(crate) fn write_global_motion_params(
        params: &WarpedMotionParams,
        ref_params: &WarpedMotionParams,
        wb: &mut BitWriter<'_>,
        allow_hp: bool,
    ) {
        let wmtype = params.wmtype;
        c_assert!(
            u32::from(wmtype) != TRANSLATION,
            c"type != TRANSLATION",
            c"upstream/aom/av1/encoder/bitstream.c",
            2730,
            c"write_global_motion_params"
        );
        wb.write_bit(i32::from(u32::from(wmtype) != IDENTITY));
        if u32::from(wmtype) != IDENTITY {
            wb.write_bit(i32::from(u32::from(wmtype) == ROTZOOM));
            if u32::from(wmtype) != ROTZOOM {
                wb.write_bit(i32::from(u32::from(wmtype) == TRANSLATION));
            }
        }
        if u32::from(wmtype) >= ROTZOOM {
            wb.write_signed_primitive_refsubexpfin(
                (GM_ALPHA_MAX + 1) as u16,
                SUBEXPFIN_K as u16,
                ((ref_params.wmmat[2] >> GM_ALPHA_PREC_DIFF) - (1 << GM_ALPHA_PREC_BITS)) as i16,
                ((params.wmmat[2] >> GM_ALPHA_PREC_DIFF) - (1 << GM_ALPHA_PREC_BITS)) as i16,
            );
            wb.write_signed_primitive_refsubexpfin(
                (GM_ALPHA_MAX + 1) as u16,
                SUBEXPFIN_K as u16,
                (ref_params.wmmat[3] >> GM_ALPHA_PREC_DIFF) as i16,
                (params.wmmat[3] >> GM_ALPHA_PREC_DIFF) as i16,
            );
        }
        if u32::from(wmtype) >= AFFINE {
            wb.write_signed_primitive_refsubexpfin(
                (GM_ALPHA_MAX + 1) as u16,
                SUBEXPFIN_K as u16,
                (ref_params.wmmat[4] >> GM_ALPHA_PREC_DIFF) as i16,
                (params.wmmat[4] >> GM_ALPHA_PREC_DIFF) as i16,
            );
            wb.write_signed_primitive_refsubexpfin(
                (GM_ALPHA_MAX + 1) as u16,
                SUBEXPFIN_K as u16,
                ((ref_params.wmmat[5] >> GM_ALPHA_PREC_DIFF) - (1 << GM_ALPHA_PREC_BITS)) as i16,
                ((params.wmmat[5] >> GM_ALPHA_PREC_DIFF) - (1 << GM_ALPHA_PREC_BITS)) as i16,
            );
        }
        if u32::from(wmtype) >= TRANSLATION {
            let trans_bits = if u32::from(wmtype) == TRANSLATION {
                GM_ABS_TRANS_ONLY_BITS - i32::from(!allow_hp)
            } else {
                GM_ABS_TRANS_BITS
            };
            let trans_prec_diff = if u32::from(wmtype) == TRANSLATION {
                GM_TRANS_ONLY_PREC_DIFF + i32::from(!allow_hp)
            } else {
                GM_TRANS_PREC_DIFF
            };
            wb.write_signed_primitive_refsubexpfin(
                ((1 << trans_bits) + 1) as u16,
                SUBEXPFIN_K as u16,
                (ref_params.wmmat[0] >> trans_prec_diff) as i16,
                (params.wmmat[0] >> trans_prec_diff) as i16,
            );
            wb.write_signed_primitive_refsubexpfin(
                ((1 << trans_bits) + 1) as u16,
                SUBEXPFIN_K as u16,
                (ref_params.wmmat[1] >> trans_prec_diff) as i16,
                (params.wmmat[1] >> trans_prec_diff) as i16,
            );
        }
    }

    /// Find the reference map index whose film-grain parameters match `pars`,
    /// returning `(matched, ref_idx)` where `ref_idx` is either the matching slot
    /// or the last checked slot (matching upstream C `write_film_grain_params`).
    #[inline]
    pub(crate) fn find_film_grain_ref_idx<'a>(
        pars: &aom_film_grain_t,
        candidates: impl IntoIterator<Item = (i32, bool, &'a aom_film_grain_t)>,
    ) -> (bool, i32) {
        let mut last_ref_idx = 0i32;
        for (ref_idx, present, ref_pars) in candidates {
            last_ref_idx = ref_idx;
            if present && check_grain_params_equiv(pars, ref_pars) {
                return (true, ref_idx);
            }
        }
        (false, last_ref_idx)
    }

    pub(crate) fn write_film_grain_params_body(
        pars: &aom_film_grain_t,
        frame_type: FRAME_TYPE,
        seq_params: &SequenceHeader,
        matched_ref: bool,
        ref_idx: i32,
        wb: &mut BitWriter<'_>,
    ) {
        wb.write_bit(pars.apply_grain);
        if pars.apply_grain == 0 {
            return;
        }
        wb.write_literal(i32::from(pars.random_seed), 16);
        if u32::from(frame_type) == INTER_FRAME {
            wb.write_bit(pars.update_parameters);
        }
        if pars.update_parameters == 0 {
            c_assert!(
                matched_ref,
                c"ref_frame < REF_FRAMES",
                c"upstream/aom/av1/encoder/bitstream.c",
                2563,
                c"write_film_grain_params"
            );
            wb.write_literal(ref_idx, 3);
            return;
        }
        wb.write_literal(pars.num_y_points, 4);
        for pt in &pars.scaling_points_y[..pars.num_y_points as usize] {
            wb.write_literal(pt[0], 8);
            wb.write_literal(pt[1], 8);
        }
        if seq_params.monochrome == 0 {
            wb.write_bit(pars.chroma_scaling_from_luma);
        } else {
            c_assert!(
                pars.chroma_scaling_from_luma == 0,
                c"!pars->chroma_scaling_from_luma",
                c"upstream/aom/av1/encoder/bitstream.c",
                2578,
                c"write_film_grain_params"
            );
        }
        if seq_params.monochrome != 0
            || pars.chroma_scaling_from_luma != 0
            || (seq_params.subsampling_x == 1
                && seq_params.subsampling_y == 1
                && pars.num_y_points == 0)
        {
            c_assert!(
                pars.num_cb_points == 0 && pars.num_cr_points == 0,
                c"pars->num_cb_points == 0 && pars->num_cr_points == 0",
                c"upstream/aom/av1/encoder/bitstream.c",
                2584,
                c"write_film_grain_params"
            );
        } else {
            wb.write_literal(pars.num_cb_points, 4);
            for pt in &pars.scaling_points_cb[..pars.num_cb_points as usize] {
                wb.write_literal(pt[0], 8);
                wb.write_literal(pt[1], 8);
            }
            wb.write_literal(pars.num_cr_points, 4);
            for pt in &pars.scaling_points_cr[..pars.num_cr_points as usize] {
                wb.write_literal(pt[0], 8);
                wb.write_literal(pt[1], 8);
            }
        }
        wb.write_literal(pars.scaling_shift - 8, 2);
        wb.write_literal(pars.ar_coeff_lag, 2);
        let num_pos_luma = (2 * pars.ar_coeff_lag * (pars.ar_coeff_lag + 1)) as usize;
        let num_pos_chroma = num_pos_luma + usize::from(pars.num_y_points > 0);
        if pars.num_y_points != 0 {
            for &c in &pars.ar_coeffs_y[..num_pos_luma] {
                wb.write_literal(c + 128, 8);
            }
        }
        if pars.num_cb_points != 0 || pars.chroma_scaling_from_luma != 0 {
            for &c in &pars.ar_coeffs_cb[..num_pos_chroma] {
                wb.write_literal(c + 128, 8);
            }
        }
        if pars.num_cr_points != 0 || pars.chroma_scaling_from_luma != 0 {
            for &c in &pars.ar_coeffs_cr[..num_pos_chroma] {
                wb.write_literal(c + 128, 8);
            }
        }
        wb.write_literal(pars.ar_coeff_shift - 6, 2);
        wb.write_literal(pars.grain_scale_shift, 2);
        if pars.num_cb_points != 0 {
            wb.write_literal(pars.cb_mult, 8);
            wb.write_literal(pars.cb_luma_mult, 8);
            wb.write_literal(pars.cb_offset, 9);
        }
        if pars.num_cr_points != 0 {
            wb.write_literal(pars.cr_mult, 8);
            wb.write_literal(pars.cr_luma_mult, 8);
            wb.write_literal(pars.cr_offset, 9);
        }
        wb.write_bit(pars.overlap_flag);
        wb.write_bit(pars.clip_to_restricted_range);
    }

    // ---- Entropy-coded (`&mut aom_writer`) helpers (all safe!) ----

    #[inline]
    pub(crate) fn write_uniform(w: &mut aom_writer, n: i32, v: i32) {
        let l = get_unsigned_bits(n as u32) as i32;
        let m = (1 << l) - n;
        if l == 0 {
            return;
        }
        if v < m {
            write_literal(w, v, l - 1);
        } else {
            write_literal(w, m + ((v - m) >> 1), l - 1);
            write_literal(w, (v - m) & 1, 1);
        }
    }

    #[inline]
    pub(crate) fn write_inter_mode(
        w: &mut aom_writer,
        mode: PREDICTION_MODE,
        ec_ctx: &mut FRAME_CONTEXT,
        mode_ctx: i16,
    ) {
        let newmv_ctx = (i32::from(mode_ctx) & NEWMV_CTX_MASK) as usize;
        write_symbol(
            w,
            i32::from(u32::from(mode) != NEWMV),
            &mut ec_ctx.newmv_cdf[newmv_ctx],
            2,
        );
        if u32::from(mode) != NEWMV {
            let zeromv_ctx =
                ((i32::from(mode_ctx) >> GLOBALMV_OFFSET) & GLOBALMV_CTX_MASK) as usize;
            write_symbol(
                w,
                i32::from(u32::from(mode) != GLOBALMV),
                &mut ec_ctx.zeromv_cdf[zeromv_ctx],
                2,
            );
            if u32::from(mode) != GLOBALMV {
                let refmv_ctx = ((i32::from(mode_ctx) >> REFMV_OFFSET) & REFMV_CTX_MASK) as usize;
                write_symbol(
                    w,
                    i32::from(u32::from(mode) != NEARESTMV),
                    &mut ec_ctx.refmv_cdf[refmv_ctx],
                    2,
                );
            }
        }
    }

    #[inline]
    fn drl_ctx(weights: &[u16; 4], ref_idx: usize) -> usize {
        let w0 = i32::from(weights[ref_idx]);
        let w1 = i32::from(weights[ref_idx + 1]);
        if w0 >= REF_CAT_LEVEL && w1 >= REF_CAT_LEVEL {
            0
        } else if w0 >= REF_CAT_LEVEL && w1 < REF_CAT_LEVEL {
            1
        } else if w0 < REF_CAT_LEVEL && w1 < REF_CAT_LEVEL {
            2
        } else {
            0
        }
    }

    #[inline]
    pub(crate) fn write_drl_idx(
        ec_ctx: &mut FRAME_CONTEXT,
        mode: PREDICTION_MODE,
        ref_mv_idx: i32,
        ref_mv_count: i32,
        weights: &[u16; 4],
        w: &mut aom_writer,
    ) {
        c_assert!(
            ref_mv_idx < 3,
            c"mbmi->ref_mv_idx < 3",
            c"upstream/aom/av1/encoder/bitstream.c",
            110,
            c"write_drl_idx"
        );
        if u32::from(mode) == NEWMV || u32::from(mode) == NEW_NEWMV {
            for idx in 0..2 {
                if ref_mv_count > idx + 1 {
                    let ctx = drl_ctx(weights, idx as usize);
                    write_symbol(w, i32::from(ref_mv_idx != idx), &mut ec_ctx.drl_cdf[ctx], 2);
                    if ref_mv_idx == idx {
                        return;
                    }
                }
            }
            return;
        }
        if have_nearmv_in_inter_mode(mode) != 0 {
            for idx in 1..3 {
                if ref_mv_count > idx + 1 {
                    let ctx = drl_ctx(weights, idx as usize);
                    write_symbol(
                        w,
                        i32::from(ref_mv_idx != idx - 1),
                        &mut ec_ctx.drl_cdf[ctx],
                        2,
                    );
                    if ref_mv_idx == idx - 1 {
                        return;
                    }
                }
            }
        }
    }

    #[inline]
    pub(crate) fn write_inter_compound_mode(
        ec_ctx: &mut FRAME_CONTEXT,
        w: &mut aom_writer,
        mode: PREDICTION_MODE,
        mode_ctx: i16,
    ) {
        c_assert!(
            is_inter_compound_mode(mode) != 0,
            c"is_inter_compound_mode(mode)",
            c"upstream/aom/av1/encoder/bitstream.c",
            145,
            c"write_inter_compound_mode"
        );
        write_symbol(
            w,
            i32::from((u32::from(mode) - NEAREST_NEARESTMV) as u8),
            &mut ec_ctx.inter_compound_mode_cdf[mode_ctx as usize],
            (1 + NEW_NEWMV - NEAREST_NEARESTMV) as usize,
        );
    }

    #[inline]
    pub(crate) fn write_motion_mode(
        last_motion_mode_allowed: MOTION_MODE,
        motion_mode: MOTION_MODE,
        bsize: BLOCK_SIZE,
        ec_ctx: &mut FRAME_CONTEXT,
        w: &mut aom_writer,
    ) {
        c_assert!(
            motion_mode <= last_motion_mode_allowed,
            c"mbmi->motion_mode <= last_motion_mode_allowed",
            c"upstream/aom/av1/encoder/bitstream.c",
            285,
            c"write_motion_mode"
        );
        match u32::from(last_motion_mode_allowed) {
            SIMPLE_TRANSLATION => {}
            OBMC_CAUSAL => {
                write_symbol(
                    w,
                    i32::from(u32::from(motion_mode) == OBMC_CAUSAL),
                    &mut ec_ctx.obmc_cdf[bsize as usize],
                    2,
                );
            }
            _ => {
                write_symbol(
                    w,
                    i32::from(motion_mode),
                    &mut ec_ctx.motion_mode_cdf[bsize as usize],
                    MOTION_MODES as usize,
                );
            }
        }
    }

    #[inline]
    pub(crate) fn write_delta_qindex(
        ec_ctx: &mut FRAME_CONTEXT,
        delta_qindex: i32,
        w: &mut aom_writer,
    ) {
        let sign = i32::from(delta_qindex < 0);
        let abs_val = if sign != 0 {
            -delta_qindex
        } else {
            delta_qindex
        };
        write_symbol(
            w,
            abs_val.min(3),
            &mut ec_ctx.delta_q_cdf,
            (DELTA_Q_PROBS + 1) as usize,
        );
        if abs_val >= DELTA_Q_SMALL {
            let rem_bits = get_msb((abs_val - 1) as u32);
            let thr = (1 << rem_bits) + 1;
            write_literal(w, rem_bits - 1, 3);
            write_literal(w, abs_val - thr, rem_bits);
        }
        if abs_val > 0 {
            write_bit(w, sign);
        }
    }

    #[inline]
    pub(crate) fn write_delta_lflevel(
        ec_ctx: &mut FRAME_CONTEXT,
        num_planes: i32,
        lf_id: i32,
        delta_lflevel: i32,
        delta_lf_multi: i32,
        w: &mut aom_writer,
    ) {
        let sign = i32::from(delta_lflevel < 0);
        let abs_val = if sign != 0 {
            -delta_lflevel
        } else {
            delta_lflevel
        };
        if delta_lf_multi != 0 {
            c_assert!(
                lf_id >= 0 && lf_id < (if num_planes > 1 { FRAME_LF_COUNT } else { FRAME_LF_COUNT - 2 }),
                c"lf_id >= 0 && lf_id < (av1_num_planes(cm) > 1 ? FRAME_LF_COUNT : FRAME_LF_COUNT - 2)",
                c"upstream/aom/av1/encoder/bitstream.c",
                334,
                c"write_delta_lflevel"
            );
            write_symbol(
                w,
                abs_val.min(3),
                &mut ec_ctx.delta_lf_multi_cdf[lf_id as usize],
                (DELTA_LF_PROBS + 1) as usize,
            );
        } else {
            write_symbol(
                w,
                abs_val.min(3),
                &mut ec_ctx.delta_lf_cdf,
                (DELTA_LF_PROBS + 1) as usize,
            );
        }
        if abs_val >= DELTA_LF_SMALL {
            let rem_bits = get_msb((abs_val - 1) as u32);
            let thr = (1 << rem_bits) + 1;
            write_literal(w, rem_bits - 1, 3);
            write_literal(w, abs_val - thr, rem_bits);
        }
        if abs_val > 0 {
            write_bit(w, sign);
        }
    }

    #[inline]
    pub(crate) fn pack_map_tokens(
        w: &mut aom_writer,
        tokens: &[TokenExtra],
        n: i32,
        map_pb_cdf: &mut [[[aom_cdf_prob; 9]; 5]],
    ) {
        let palette_size_idx = (n - PALETTE_MIN_SIZE) as usize;
        write_uniform(w, n, i32::from(tokens[0].token()));
        for tok in &tokens[1..] {
            let color_ctx = i32::from(tok.color_ctx());
            c_assert!(
                (0..5).contains(&color_ctx),
                c"(p->color_ctx >= 0) && (p->color_ctx < PALETTE_COLOR_INDEX_CONTEXTS)",
                c"upstream/aom/av1/encoder/bitstream.c",
                362,
                c"pack_map_tokens"
            );
            write_symbol(
                w,
                i32::from(tok.token()),
                &mut map_pb_cdf[palette_size_idx][color_ctx as usize],
                n as usize,
            );
        }
    }

    #[inline]
    pub(crate) fn write_angle_delta(
        w: &mut aom_writer,
        angle_delta: i32,
        cdf: &mut [aom_cdf_prob],
    ) {
        write_symbol(
            w,
            angle_delta + MAX_ANGLE_DELTA,
            cdf,
            (2 * MAX_ANGLE_DELTA + 1) as usize,
        );
    }

    pub(crate) fn delta_encode_palette_colors(
        colors: &[i32],
        bit_depth: i32,
        min_val: i32,
        w: &mut aom_writer,
    ) {
        if colors.is_empty() {
            return;
        }
        c_assert!(
            colors[0] < (1 << bit_depth),
            c"colors[0] < (1 << bit_depth)",
            c"upstream/aom/av1/encoder/bitstream.c",
            659,
            c"delta_encode_palette_colors"
        );
        write_literal(w, colors[0], bit_depth);
        if colors.len() == 1 {
            return;
        }
        let mut max_delta = 0;
        let mut deltas = [0i32; 8];
        for i in 1..colors.len() {
            c_assert!(
                colors[i] < (1 << bit_depth),
                c"colors[i] < (1 << bit_depth)",
                c"upstream/aom/av1/encoder/bitstream.c",
                666,
                c"delta_encode_palette_colors"
            );
            let delta = colors[i] - colors[i - 1];
            deltas[i - 1] = delta;
            c_assert!(
                delta >= min_val,
                c"delta >= min_val",
                c"upstream/aom/av1/encoder/bitstream.c",
                669,
                c"delta_encode_palette_colors"
            );
            max_delta = max_delta.max(delta);
        }
        let min_bits = bit_depth - 3;
        let mut bits = aom_ceil_log2(max_delta + 1 - min_val).max(min_bits);
        c_assert!(
            bits <= bit_depth,
            c"bits <= bit_depth",
            c"upstream/aom/av1/encoder/bitstream.c",
            674,
            c"delta_encode_palette_colors"
        );
        let mut range = (1 << bit_depth) - colors[0] - min_val;
        write_literal(w, bits - min_bits, 2);
        for &delta in &deltas[..colors.len() - 1] {
            write_literal(w, delta - min_val, bits);
            range -= delta;
            bits = bits.min(aom_ceil_log2(range));
        }
    }

    pub(crate) fn write_palette_colors_v(
        colors_v: &[u16],
        bit_depth: i32,
        bits_v: i32,
        zero_count: i32,
        min_bits_v: i32,
        w: &mut aom_writer,
    ) {
        let n = colors_v.len() as i32;
        let max_val = 1 << bit_depth;
        let rate_using_delta = 2 + bit_depth + (bits_v + 1) * (n - 1) - zero_count;
        let rate_using_raw = bit_depth * n;
        if rate_using_delta < rate_using_raw {
            c_assert!(
                i32::from(colors_v[0]) < max_val,
                c"colors_v[0] < (1 << bit_depth)",
                c"upstream/aom/av1/encoder/bitstream.c",
                741,
                c"write_palette_colors_uv"
            );
            write_bit(w, 1);
            write_literal(w, bits_v - min_bits_v, 2);
            write_literal(w, i32::from(colors_v[0]), bit_depth);
            for i in 1..colors_v.len() {
                let cur = i32::from(colors_v[i]);
                let prev = i32::from(colors_v[i - 1]);
                c_assert!(
                    cur < max_val,
                    c"colors_v[i] < (1 << bit_depth)",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    746,
                    c"write_palette_colors_uv"
                );
                if cur == prev {
                    write_literal(w, 0, bits_v);
                } else {
                    let delta = (cur - prev).wrapping_abs();
                    let sign_bit = i32::from(cur < prev);
                    if delta <= max_val - delta {
                        write_literal(w, delta, bits_v);
                        write_bit(w, sign_bit);
                    } else {
                        write_literal(w, max_val - delta, bits_v);
                        write_bit(w, i32::from(sign_bit == 0));
                    }
                }
            }
        } else {
            write_bit(w, 0);
            for &v in colors_v {
                c_assert!(
                    i32::from(v) < max_val,
                    c"colors_v[i] < (1 << bit_depth)",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    764,
                    c"write_palette_colors_uv"
                );
                write_literal(w, i32::from(v), bit_depth);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn write_tx_type(
        tx_type: TX_TYPE,
        tx_size: TX_SIZE,
        is_inter: i32,
        reduced_tx_set_used: i32,
        seg_enabled: u8,
        base_qindex: i32,
        seg_qindex: i32,
        skip_txfm: u8,
        seg_lvl_skip: bool,
        intra_dir: PREDICTION_MODE,
        ec_ctx: &mut FRAME_CONTEXT,
        w: &mut aom_writer,
    ) {
        if get_ext_tx_types(tx_size, is_inter, reduced_tx_set_used) > 1
            && ((seg_enabled == 0 && base_qindex > 0) || (seg_enabled != 0 && seg_qindex > 0))
            && skip_txfm == 0
            && !seg_lvl_skip
        {
            let square_tx_size = txsize_sqr_map[tx_size as usize] as usize;
            let tx_set_type =
                av1_get_ext_tx_set_type(tx_size, is_inter, reduced_tx_set_used) as usize;
            let eset = get_ext_tx_set(tx_size, is_inter, reduced_tx_set_used) as usize;
            c_assert!(
                eset > 0,
                c"eset > 0",
                c"upstream/aom/av1/encoder/bitstream.c",
                828,
                c"av1_write_tx_type"
            );
            c_assert!(
                av1_ext_tx_used[tx_set_type][tx_type as usize] != 0,
                c"av1_ext_tx_used[tx_set_type][tx_type]",
                c"upstream/aom/av1/encoder/bitstream.c",
                829,
                c"av1_write_tx_type"
            );
            let sym = av1_ext_tx_ind[tx_set_type][tx_type as usize];
            let nsymbs = av1_num_ext_tx_set[tx_set_type] as usize;
            if is_inter != 0 {
                write_symbol(
                    w,
                    sym,
                    &mut ec_ctx.inter_ext_tx_cdf[eset][square_tx_size],
                    nsymbs,
                );
            } else {
                write_symbol(
                    w,
                    sym,
                    &mut ec_ctx.intra_ext_tx_cdf[eset][square_tx_size][intra_dir as usize],
                    nsymbs,
                );
            }
        }
    }

    #[inline]
    pub(crate) fn write_intra_y_mode_nonkf(
        frame_ctx: &mut FRAME_CONTEXT,
        bsize: BLOCK_SIZE,
        mode: PREDICTION_MODE,
        w: &mut aom_writer,
    ) {
        write_symbol(
            w,
            i32::from(mode),
            &mut frame_ctx.y_mode_cdf[size_group_lookup[bsize as usize] as usize],
            INTRA_MODES as usize,
        );
    }

    #[inline]
    pub(crate) fn write_intra_uv_mode(
        frame_ctx: &mut FRAME_CONTEXT,
        uv_mode: UV_PREDICTION_MODE,
        y_mode: PREDICTION_MODE,
        cfl_allowed: CFL_ALLOWED_TYPE,
        w: &mut aom_writer,
    ) {
        write_symbol(
            w,
            i32::from(uv_mode),
            &mut frame_ctx.uv_mode_cdf[cfl_allowed as usize][y_mode as usize],
            (UV_INTRA_MODES as i32 - i32::from(cfl_allowed == 0)) as usize,
        );
    }

    #[inline]
    pub(crate) fn write_cfl_alphas(
        ec_ctx: &mut FRAME_CONTEXT,
        idx: u8,
        joint_sign: i8,
        w: &mut aom_writer,
    ) {
        let js = i32::from(joint_sign);
        write_symbol(
            w,
            js,
            &mut ec_ctx.cfl_sign_cdf,
            (CFL_SIGNS * CFL_SIGNS - 1) as usize,
        );
        let sign_u = ((js + 1) * 11) >> 5;
        if sign_u != CFL_SIGN_ZERO as i32 {
            let cdf_idx = (js + 1 - CFL_SIGNS as i32) as usize;
            write_symbol(
                w,
                i32::from(idx) >> CFL_ALPHABET_SIZE_LOG2,
                &mut ec_ctx.cfl_alpha_cdf[cdf_idx],
                CFL_ALPHABET_SIZE as usize,
            );
        }
        let sign_v = js + 1 - (CFL_SIGNS as i32) * sign_u;
        if sign_v != CFL_SIGN_ZERO as i32 {
            let cdf_idx = (sign_v * (CFL_SIGNS as i32) + sign_u - CFL_SIGNS as i32) as usize;
            write_symbol(
                w,
                i32::from(idx) & (CFL_ALPHABET_SIZE - 1),
                &mut ec_ctx.cfl_alpha_cdf[cdf_idx],
                CFL_ALPHABET_SIZE as usize,
            );
        }
    }

    #[inline]
    pub(crate) fn mode_context_analyzer(mode_context: i16, ref_frame_1: MV_REFERENCE_FRAME) -> i16 {
        if i32::from(ref_frame_1) <= INTRA_FRAME as i32 {
            return mode_context;
        }
        let newmv_ctx = (i32::from(mode_context) & NEWMV_CTX_MASK).min(4) as usize;
        let refmv_ctx = ((i32::from(mode_context) >> REFMV_OFFSET) & REFMV_CTX_MASK) as usize;
        compound_mode_ctx_map[refmv_ctx >> 1][newmv_ctx] as i16
    }

    #[inline]
    pub(crate) fn get_ref_mv_from_stack(
        ref_idx: i32,
        ref_frame_1: MV_REFERENCE_FRAME,
        ref_frame_type: usize,
        ref_mv_idx: i32,
        mbmi_ext_frame: &MB_MODE_INFO_EXT_FRAME,
    ) -> int_mv {
        if i32::from(ref_frame_1) > INTRA_FRAME as i32 {
            c_assert!(
                ref_idx == 0 || ref_idx == 1,
                c"ref_idx == 0 || ref_idx == 1",
                c"upstream/aom/av1/encoder/bitstream.c",
                1069,
                c"get_ref_mv_from_stack"
            );
            return if ref_idx != 0 {
                mbmi_ext_frame.ref_mv_stack[ref_mv_idx as usize].comp_mv
            } else {
                mbmi_ext_frame.ref_mv_stack[ref_mv_idx as usize].this_mv
            };
        }
        c_assert!(
            ref_idx == 0,
            c"ref_idx == 0",
            c"upstream/aom/av1/encoder/bitstream.c",
            1074,
            c"get_ref_mv_from_stack"
        );
        if ref_mv_idx < i32::from(mbmi_ext_frame.ref_mv_count) {
            mbmi_ext_frame.ref_mv_stack[ref_mv_idx as usize].this_mv
        } else {
            mbmi_ext_frame.global_mvs[ref_frame_type]
        }
    }

    pub(crate) fn write_wiener_filter(
        wiener_win: i32,
        wiener_info: &WienerInfo,
        ref_wiener_info: &mut WienerInfo,
        wb: &mut aom_writer,
    ) {
        if wiener_win == WIENER_WIN {
            aom_write_primitive_refsubexpfin(
                wb,
                (WIENER_FILT_TAP0_MAXV - WIENER_FILT_TAP0_MINV + 1) as u16,
                WIENER_FILT_TAP0_SUBEXP_K as u16,
                (i32::from(ref_wiener_info.vfilter[0]) - WIENER_FILT_TAP0_MINV) as u16,
                (i32::from(wiener_info.vfilter[0]) - WIENER_FILT_TAP0_MINV) as u16,
            );
        } else {
            c_assert!(
                wiener_info.vfilter[0] == 0 && wiener_info.vfilter[(WIENER_WIN - 1) as usize] == 0,
                c"wiener_info->vfilter[0] == 0 && wiener_info->vfilter[WIENER_WIN - 1] == 0",
                c"upstream/aom/av1/encoder/bitstream.c",
                1859,
                c"write_wiener_filter"
            );
        }
        aom_write_primitive_refsubexpfin(
            wb,
            (WIENER_FILT_TAP1_MAXV - WIENER_FILT_TAP1_MINV + 1) as u16,
            WIENER_FILT_TAP1_SUBEXP_K as u16,
            (i32::from(ref_wiener_info.vfilter[1]) - WIENER_FILT_TAP1_MINV) as u16,
            (i32::from(wiener_info.vfilter[1]) - WIENER_FILT_TAP1_MINV) as u16,
        );
        aom_write_primitive_refsubexpfin(
            wb,
            (WIENER_FILT_TAP2_MAXV - WIENER_FILT_TAP2_MINV + 1) as u16,
            WIENER_FILT_TAP2_SUBEXP_K as u16,
            (i32::from(ref_wiener_info.vfilter[2]) - WIENER_FILT_TAP2_MINV) as u16,
            (i32::from(wiener_info.vfilter[2]) - WIENER_FILT_TAP2_MINV) as u16,
        );
        if wiener_win == WIENER_WIN {
            aom_write_primitive_refsubexpfin(
                wb,
                (WIENER_FILT_TAP0_MAXV - WIENER_FILT_TAP0_MINV + 1) as u16,
                WIENER_FILT_TAP0_SUBEXP_K as u16,
                (i32::from(ref_wiener_info.hfilter[0]) - WIENER_FILT_TAP0_MINV) as u16,
                (i32::from(wiener_info.hfilter[0]) - WIENER_FILT_TAP0_MINV) as u16,
            );
        } else {
            c_assert!(
                wiener_info.hfilter[0] == 0 && wiener_info.hfilter[(WIENER_WIN - 1) as usize] == 0,
                c"wiener_info->hfilter[0] == 0 && wiener_info->hfilter[WIENER_WIN - 1] == 0",
                c"upstream/aom/av1/encoder/bitstream.c",
                1878,
                c"write_wiener_filter"
            );
        }
        aom_write_primitive_refsubexpfin(
            wb,
            (WIENER_FILT_TAP1_MAXV - WIENER_FILT_TAP1_MINV + 1) as u16,
            WIENER_FILT_TAP1_SUBEXP_K as u16,
            (i32::from(ref_wiener_info.hfilter[1]) - WIENER_FILT_TAP1_MINV) as u16,
            (i32::from(wiener_info.hfilter[1]) - WIENER_FILT_TAP1_MINV) as u16,
        );
        aom_write_primitive_refsubexpfin(
            wb,
            (WIENER_FILT_TAP2_MAXV - WIENER_FILT_TAP2_MINV + 1) as u16,
            WIENER_FILT_TAP2_SUBEXP_K as u16,
            (i32::from(ref_wiener_info.hfilter[2]) - WIENER_FILT_TAP2_MINV) as u16,
            (i32::from(wiener_info.hfilter[2]) - WIENER_FILT_TAP2_MINV) as u16,
        );
        *ref_wiener_info = *wiener_info;
    }

    pub(crate) fn write_sgrproj_filter(
        sgrproj_info: &SgrprojInfo,
        ref_sgrproj_info: &mut SgrprojInfo,
        wb: &mut aom_writer,
    ) {
        write_literal(wb, sgrproj_info.ep, SGRPROJ_PARAMS_BITS);
        let params = &av1_sgr_params[sgrproj_info.ep as usize];
        if params.r[0] == 0 {
            c_assert!(
                sgrproj_info.xqd[0] == 0,
                c"sgrproj_info->xqd[0] == 0",
                c"upstream/aom/av1/encoder/bitstream.c",
                1899,
                c"write_sgrproj_filter"
            );
            aom_write_primitive_refsubexpfin(
                wb,
                (SGRPROJ_PRJ_MAX1 - SGRPROJ_PRJ_MIN1 + 1) as u16,
                SGRPROJ_PRJ_SUBEXP_K as u16,
                (ref_sgrproj_info.xqd[1] - SGRPROJ_PRJ_MIN1) as u16,
                (sgrproj_info.xqd[1] - SGRPROJ_PRJ_MIN1) as u16,
            );
        } else if params.r[1] == 0 {
            aom_write_primitive_refsubexpfin(
                wb,
                (SGRPROJ_PRJ_MAX0 - SGRPROJ_PRJ_MIN0 + 1) as u16,
                SGRPROJ_PRJ_SUBEXP_K as u16,
                (ref_sgrproj_info.xqd[0] - SGRPROJ_PRJ_MIN0) as u16,
                (sgrproj_info.xqd[0] - SGRPROJ_PRJ_MIN0) as u16,
            );
        } else {
            aom_write_primitive_refsubexpfin(
                wb,
                (SGRPROJ_PRJ_MAX0 - SGRPROJ_PRJ_MIN0 + 1) as u16,
                SGRPROJ_PRJ_SUBEXP_K as u16,
                (ref_sgrproj_info.xqd[0] - SGRPROJ_PRJ_MIN0) as u16,
                (sgrproj_info.xqd[0] - SGRPROJ_PRJ_MIN0) as u16,
            );
            aom_write_primitive_refsubexpfin(
                wb,
                (SGRPROJ_PRJ_MAX1 - SGRPROJ_PRJ_MIN1 + 1) as u16,
                SGRPROJ_PRJ_SUBEXP_K as u16,
                (ref_sgrproj_info.xqd[1] - SGRPROJ_PRJ_MIN1) as u16,
                (sgrproj_info.xqd[1] - SGRPROJ_PRJ_MIN1) as u16,
            );
        }
        *ref_sgrproj_info = *sgrproj_info;
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn loop_restoration_write_sb_coeffs(
        frame_rtype: RestorationType,
        all_lossless: bool,
        plane: i32,
        rui: &RestorationUnitInfo,
        ref_wiener_info: &mut WienerInfo,
        ref_sgrproj_info: &mut SgrprojInfo,
        ec_ctx: &mut FRAME_CONTEXT,
        w: &mut aom_writer,
    ) {
        c_assert!(
            frame_rtype != RESTORE_NONE,
            c"frame_rtype != RESTORE_NONE",
            c"upstream/aom/av1/encoder/bitstream.c",
            1929,
            c"loop_restoration_write_sb_coeffs"
        );
        c_assert!(
            !all_lossless,
            c"!cm->features.all_lossless",
            c"upstream/aom/av1/encoder/bitstream.c",
            1932,
            c"loop_restoration_write_sb_coeffs"
        );
        let wiener_win = if plane > 0 {
            WIENER_WIN_CHROMA
        } else {
            WIENER_WIN
        };
        let unit_rtype = rui.restoration_type;
        if frame_rtype == RESTORE_SWITCHABLE {
            write_symbol(
                w,
                unit_rtype as i32,
                &mut ec_ctx.switchable_restore_cdf,
                RESTORE_SWITCHABLE_TYPES as usize,
            );
            match unit_rtype {
                RESTORE_WIENER => {
                    write_wiener_filter(wiener_win, &rui.wiener_info, ref_wiener_info, w);
                }
                RESTORE_SGRPROJ => {
                    write_sgrproj_filter(&rui.sgrproj_info, ref_sgrproj_info, w);
                }
                _ => {
                    c_assert!(
                        unit_rtype == RESTORE_NONE,
                        c"unit_rtype == RESTORE_NONE",
                        c"upstream/aom/av1/encoder/bitstream.c",
                        1964,
                        c"loop_restoration_write_sb_coeffs"
                    );
                }
            }
        } else if frame_rtype == RESTORE_WIENER {
            write_symbol(
                w,
                i32::from(unit_rtype != RESTORE_NONE),
                &mut ec_ctx.wiener_restore_cdf,
                2,
            );
            if unit_rtype != RESTORE_NONE {
                write_wiener_filter(wiener_win, &rui.wiener_info, ref_wiener_info, w);
            }
        } else if frame_rtype == RESTORE_SGRPROJ {
            write_symbol(
                w,
                i32::from(unit_rtype != RESTORE_NONE),
                &mut ec_ctx.sgrproj_restore_cdf,
                2,
            );
            if unit_rtype != RESTORE_NONE {
                write_sgrproj_filter(&rui.sgrproj_info, ref_sgrproj_info, w);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn write_interintra_mode_info(
        bsize: BLOCK_SIZE,
        interintra: bool,
        interintra_mode: INTERINTRA_MODE,
        wedge_used: bool,
        use_wedge_interintra: bool,
        interintra_wedge_index: i8,
        ec_ctx: &mut FRAME_CONTEXT,
        w: &mut aom_writer,
    ) {
        let bsize_group = size_group_lookup[bsize as usize] as usize;
        write_symbol(
            w,
            i32::from(interintra),
            &mut ec_ctx.interintra_cdf[bsize_group],
            2,
        );
        if interintra {
            write_symbol(
                w,
                i32::from(interintra_mode),
                &mut ec_ctx.interintra_mode_cdf[bsize_group],
                INTERINTRA_MODES as usize,
            );
            if wedge_used {
                write_symbol(
                    w,
                    i32::from(use_wedge_interintra),
                    &mut ec_ctx.wedge_interintra_cdf[bsize as usize],
                    2,
                );
                if use_wedge_interintra {
                    write_symbol(
                        w,
                        i32::from(interintra_wedge_index),
                        &mut ec_ctx.wedge_idx_cdf[bsize as usize],
                        MAX_WEDGE_TYPES as usize,
                    );
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn write_compound_type_info(
        bsize: BLOCK_SIZE,
        reference_mode: REFERENCE_MODE,
        mode: PREDICTION_MODE,
        motion_mode: MOTION_MODE,
        masked_compound_used: bool,
        wedge_compound_used: bool,
        comp_group_idx: u8,
        ctx_comp_group_idx: usize,
        compound_idx: u8,
        enable_dist_wtd_comp: i32,
        comp_index_ctx: usize,
        interinter_comp: &INTERINTER_COMPOUND_DATA,
        ec_ctx: &mut FRAME_CONTEXT,
        w: &mut aom_writer,
    ) {
        if masked_compound_used {
            write_symbol(
                w,
                i32::from(comp_group_idx),
                &mut ec_ctx.comp_group_idx_cdf[ctx_comp_group_idx],
                2,
            );
        } else {
            c_assert!(
                comp_group_idx == 0,
                c"mbmi->comp_group_idx == 0",
                c"upstream/aom/av1/encoder/bitstream.c",
                1207,
                c"pack_inter_mode_mvs"
            );
        }
        if comp_group_idx == 0 {
            if compound_idx != 0 {
                c_assert!(
                    u32::from(interinter_comp.type_0) == COMPOUND_AVERAGE,
                    c"mbmi->interinter_comp.type == COMPOUND_AVERAGE",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    1212,
                    c"pack_inter_mode_mvs"
                );
            }
            if enable_dist_wtd_comp != 0 {
                write_symbol(
                    w,
                    i32::from(compound_idx),
                    &mut ec_ctx.compound_index_cdf[comp_index_ctx],
                    2,
                );
            } else {
                c_assert!(
                    compound_idx == 1,
                    c"mbmi->compound_idx == 1",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    1219,
                    c"pack_inter_mode_mvs"
                );
            }
        } else {
            c_assert!(
                u32::from(reference_mode) != SINGLE_REFERENCE
                    && is_inter_compound_mode(mode) != 0
                    && u32::from(motion_mode) == SIMPLE_TRANSLATION,
                c"cpi->common.current_frame.reference_mode != SINGLE_REFERENCE && is_inter_compound_mode(mbmi->mode) && mbmi->motion_mode == SIMPLE_TRANSLATION",
                c"upstream/aom/av1/encoder/bitstream.c",
                1224,
                c"pack_inter_mode_mvs"
            );
            c_assert!(
                masked_compound_used,
                c"masked_compound_used",
                c"upstream/aom/av1/encoder/bitstream.c",
                1225,
                c"pack_inter_mode_mvs"
            );
            c_assert!(
                u32::from(interinter_comp.type_0) == COMPOUND_WEDGE
                    || u32::from(interinter_comp.type_0) == COMPOUND_DIFFWTD,
                c"mbmi->interinter_comp.type == COMPOUND_WEDGE || mbmi->interinter_comp.type == COMPOUND_DIFFWTD",
                c"upstream/aom/av1/encoder/bitstream.c",
                1228,
                c"pack_inter_mode_mvs"
            );
            if wedge_compound_used {
                write_symbol(
                    w,
                    (u32::from(interinter_comp.type_0) - COMPOUND_WEDGE) as i32,
                    &mut ec_ctx.compound_type_cdf[bsize as usize],
                    MASKED_COMPOUND_TYPES as usize,
                );
            }
            if u32::from(interinter_comp.type_0) == COMPOUND_WEDGE {
                c_assert!(
                    wedge_compound_used,
                    c"is_interinter_compound_used(COMPOUND_WEDGE, bsize)",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    1236,
                    c"pack_inter_mode_mvs"
                );
                write_symbol(
                    w,
                    i32::from(interinter_comp.wedge_index),
                    &mut ec_ctx.wedge_idx_cdf[bsize as usize],
                    MAX_WEDGE_TYPES as usize,
                );
                write_bit(w, i32::from(interinter_comp.wedge_sign));
            } else {
                c_assert!(
                    u32::from(interinter_comp.type_0) == COMPOUND_DIFFWTD,
                    c"mbmi->interinter_comp.type == COMPOUND_DIFFWTD",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    1241,
                    c"pack_inter_mode_mvs"
                );
                write_literal(
                    w,
                    i32::from(interinter_comp.mask_type),
                    MAX_DIFFWTD_MASK_BITS,
                );
            }
        }
    }

    pub(crate) struct PackTxbWalkSpec<'a> {
        pub plane: i32,
        pub plane_bsize: BLOCK_SIZE,
        pub max_blocks_high: i32,
        pub max_blocks_wide: i32,
        pub chroma_tx_size: TX_SIZE,
        pub inter_tx_size: &'a [u8],
    }

    pub(crate) fn walk_pack_txb_tokens<F>(
        spec: &PackTxbWalkSpec<'_>,
        mut block: i32,
        blk_row: i32,
        blk_col: i32,
        tx_size: TX_SIZE,
        visit: &mut F,
    ) where
        F: FnMut(i32, i32, i32, TX_SIZE),
    {
        if blk_row >= spec.max_blocks_high || blk_col >= spec.max_blocks_wide {
            return;
        }
        let plane_tx_size = if spec.plane != 0 {
            spec.chroma_tx_size
        } else {
            spec.inter_tx_size[av1_get_txb_size_index(spec.plane_bsize, blk_row, blk_col) as usize]
                as TX_SIZE
        };
        if tx_size == plane_tx_size || spec.plane != 0 {
            visit(block, blk_row, blk_col, tx_size);
        } else {
            let sub_txs = sub_tx_size_map[tx_size as usize];
            let bsw = tx_size_wide_unit[sub_txs as usize];
            let bsh = tx_size_high_unit[sub_txs as usize];
            let step = bsh * bsw;
            let row_end = tx_size_high_unit[tx_size as usize].min(spec.max_blocks_high - blk_row);
            let col_end = tx_size_wide_unit[tx_size as usize].min(spec.max_blocks_wide - blk_col);
            c_assert!(
                bsw > 0 && bsh > 0,
                c"bsw > 0 && bsh > 0",
                c"upstream/aom/av1/encoder/bitstream.c",
                404,
                c"pack_txb_tokens"
            );
            let mut r = 0;
            while r < row_end {
                let offsetr = blk_row + r;
                let mut c = 0;
                while c < col_end {
                    let offsetc = blk_col + c;
                    walk_pack_txb_tokens(spec, block, offsetr, offsetc, sub_txs, visit);
                    block += step;
                    c += bsw;
                }
                r += bsh;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn walk_inter_txb_coeff<F>(
        spec: &PackTxbWalkSpec<'_>,
        ss_x: i32,
        ss_y: i32,
        max_tx_size: TX_SIZE,
        row: i32,
        col: i32,
        block: &mut i32,
        mut visit: F,
    ) where
        F: FnMut(i32, i32, i32, TX_SIZE),
    {
        let step =
            tx_size_wide_unit[max_tx_size as usize] * tx_size_high_unit[max_tx_size as usize];
        let bkw = tx_size_wide_unit[max_tx_size as usize];
        let bkh = tx_size_high_unit[max_tx_size as usize];
        let max_unit_bsize = get_plane_block_size(BLOCK_64X64, ss_x, ss_y);
        let num_4x4_w = i32::from(mi_size_wide[spec.plane_bsize as usize]);
        let num_4x4_h = i32::from(mi_size_high[spec.plane_bsize as usize]);
        let mu_blocks_wide = i32::from(mi_size_wide[max_unit_bsize as usize]);
        let mu_blocks_high = i32::from(mi_size_high[max_unit_bsize as usize]);
        let unit_height = (mu_blocks_high + (row >> ss_y)).min(num_4x4_h);
        let unit_width = (mu_blocks_wide + (col >> ss_x)).min(num_4x4_w);
        let mut blk_row = row >> ss_y;
        while blk_row < unit_height {
            let mut blk_col = col >> ss_x;
            while blk_col < unit_width {
                walk_pack_txb_tokens(spec, *block, blk_row, blk_col, max_tx_size, &mut visit);
                *block += step;
                blk_col += bkw;
            }
            blk_row += bkh;
        }
    }

    pub(crate) fn find_identical_tile_row_offset<'a>(
        tile_row: usize,
        cur_tile_payload: &[u8],
        prev_tile_hdr_le32: u32,
        resolve_candidate: impl FnOnce(usize) -> Option<&'a [u8]>,
    ) -> i32 {
        if tile_row == 0 {
            return 0;
        }
        let mut row_offset = 1i32;
        if (prev_tile_hdr_le32 >> 31) == 1 {
            row_offset = (row_offset as u32).wrapping_add((prev_tile_hdr_le32 >> 24) & 0x7f) as i32;
        }
        if row_offset >= 128 || (tile_row as i32) < row_offset {
            return 0;
        }
        let cand_row = (tile_row as i32 - row_offset) as usize;
        let Some(cand_payload) = resolve_candidate(cand_row) else {
            return 0;
        };
        if cand_payload != cur_tile_payload {
            return 0;
        }
        c_assert!(
            row_offset > 0,
            c"row_offset > 0",
            c"upstream/aom/av1/encoder/bitstream.c",
            2325,
            c"find_identical_tile"
        );
        row_offset
    }
}

pub extern "C-unwind" fn av1_neg_interleave(x: i32, ref_0: i32, max: i32) -> i32 {
    core_impl::neg_interleave(x, ref_0, max)
}

// SAFETY: caller guarantees `cm`, `xd`, `(*xd).mi[0]`, `(*xd).tile_ctx`, and `w`
// are valid, with `(*xd).tile_ctx` and `w` exclusively owned by this tile thread.
pub unsafe extern "C-unwind" fn av1_write_tx_type(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    tx_type: TX_TYPE,
    tx_size: TX_SIZE,
    w: *mut aom_writer,
) {
    let mbmi = *(*xd).mi;
    let is_inter = is_inter_block(mbmi);
    let seg_id = (*mbmi).segment_id();
    let seg_lvl_skip = segfeature_active(&raw const (*cm).seg, seg_id, SEG_LVL_SKIP as u8) != 0;
    let intra_dir = if (*mbmi).filter_intra_mode_info.use_filter_intra != 0 {
        fimode_to_intradir[(*mbmi).filter_intra_mode_info.filter_intra_mode as usize]
    } else {
        (*mbmi).mode
    };
    core_impl::write_tx_type(
        tx_type,
        tx_size,
        is_inter,
        i32::from((*cm).features.reduced_tx_set_used),
        (*cm).seg.enabled,
        (*cm).quant_params.base_qindex,
        (*xd).qindex[seg_id as usize],
        (*mbmi).skip_txfm,
        seg_lvl_skip,
        intra_dir,
        &mut *(*xd).tile_ctx,
        &mut *w,
    );
}

// SAFETY: caller guarantees `xd`, `mbmi`, and `w` are valid for the current inter
// block, with `(*xd).tile_ctx`, `(*xd).above_txfm_context`, `(*xd).left_txfm_context`,
// and `w` exclusively accessible for this tile thread.
#[inline]
unsafe fn write_tx_size_vartx(
    xd: *mut MACROBLOCKD,
    mbmi: *const MB_MODE_INFO,
    tx_size: TX_SIZE,
    depth: i32,
    blk_row: i32,
    blk_col: i32,
    w: *mut aom_writer,
) {
    let ec_ctx = (*xd).tile_ctx;
    let max_blocks_high = max_block_high(xd, (*mbmi).bsize, 0);
    let max_blocks_wide = max_block_wide(xd, (*mbmi).bsize, 0);
    if blk_row >= max_blocks_high || blk_col >= max_blocks_wide {
        return;
    }
    if depth == MAX_VARTX_DEPTH {
        txfm_partition_update(
            (*xd).above_txfm_context.offset(blk_col as isize),
            (*xd).left_txfm_context.offset(blk_row as isize),
            tx_size,
            tx_size,
        );
        return;
    }
    let ctx = txfm_partition_context(
        (*xd).above_txfm_context.offset(blk_col as isize),
        (*xd).left_txfm_context.offset(blk_row as isize),
        (*mbmi).bsize,
        tx_size,
    ) as usize;
    let txb_size_index = av1_get_txb_size_index((*mbmi).bsize, blk_row, blk_col) as usize;
    if tx_size == (*mbmi).inter_tx_size[txb_size_index] as TX_SIZE {
        write_symbol(&mut *w, 0, &mut (*ec_ctx).txfm_partition_cdf[ctx], 2);
        txfm_partition_update(
            (*xd).above_txfm_context.offset(blk_col as isize),
            (*xd).left_txfm_context.offset(blk_row as isize),
            tx_size,
            tx_size,
        );
    } else {
        let sub_txs = sub_tx_size_map[tx_size as usize];
        let bsw = tx_size_wide_unit[sub_txs as usize];
        let bsh = tx_size_high_unit[sub_txs as usize];
        write_symbol(&mut *w, 1, &mut (*ec_ctx).txfm_partition_cdf[ctx], 2);
        if u32::from(sub_txs) == TX_4X4 {
            txfm_partition_update(
                (*xd).above_txfm_context.offset(blk_col as isize),
                (*xd).left_txfm_context.offset(blk_row as isize),
                sub_txs,
                tx_size,
            );
            return;
        }
        c_assert!(
            bsw > 0 && bsh > 0,
            c"bsw > 0 && bsh > 0",
            c"upstream/aom/av1/encoder/bitstream.c",
            193,
            c"write_tx_size_vartx"
        );
        let mut row = 0;
        while row < tx_size_high_unit[tx_size as usize] {
            let mut col = 0;
            while col < tx_size_wide_unit[tx_size as usize] {
                write_tx_size_vartx(
                    xd,
                    mbmi,
                    sub_txs,
                    depth + 1,
                    blk_row + row,
                    blk_col + col,
                    w,
                );
                col += bsw;
            }
            row += bsh;
        }
    }
}

// SAFETY: caller guarantees `mi_params` and `segment_ids` cover the block at
// `(mi_row, mi_col)` of size `bsize`, and this tile owns those MI coordinates.
#[inline]
unsafe fn set_spatial_segment_id(
    mi_params: *const CommonModeInfoParams,
    segment_ids: *mut u8,
    bsize: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
    segment_id: u8,
) {
    let mi_stride = (*mi_params).mi_cols;
    let mi_offset = mi_row * mi_stride + mi_col;
    let xmis = (mi_stride - mi_col).min(i32::from(mi_size_wide[bsize as usize]));
    let ymis = ((*mi_params).mi_rows - mi_row).min(i32::from(mi_size_high[bsize as usize]));
    set_segment_id(segment_ids, mi_offset, xmis, ymis, mi_stride, segment_id);
}

// SAFETY: caller guarantees `cpi`, `xd`, `mbmi`, `w`, `seg`, and `segp` are valid
// for the current tile thread.
#[inline]
unsafe fn write_segment_id(
    cpi: *mut AV1_COMP,
    xd: *mut MACROBLOCKD,
    mbmi: *const MB_MODE_INFO,
    w: *mut aom_writer,
    seg: *const segmentation,
    segp: *mut segmentation_probs,
    skip_txfm: i32,
) {
    if (*seg).enabled == 0 || (*seg).update_map == 0 {
        return;
    }
    let cm = &raw mut (*cpi).common;
    let mut cdf_num = 0i32;
    let pred = av1_get_spatial_seg_pred(
        cm,
        xd,
        &raw mut cdf_num,
        (*(*cpi).cyclic_refresh).skip_over4x4,
    ) as u8;
    let mi_row = (*xd).mi_row;
    let mi_col = (*xd).mi_col;
    if skip_txfm != 0 {
        c_assert!(
            is_inter_block(mbmi) != 0 || !(*cpi).enc_seg.has_lossless_segment,
            c"is_inter_block(mbmi) || !cpi->enc_seg.has_lossless_segment",
            c"upstream/aom/av1/encoder/bitstream.c",
            476,
            c"write_segment_id"
        );
        set_spatial_segment_id(
            &raw const (*cm).mi_params,
            (*(*cm).cur_frame).seg_map,
            (*mbmi).bsize,
            mi_row,
            mi_col,
            pred,
        );
        set_spatial_segment_id(
            &raw const (*cm).mi_params,
            (*cpi).enc_seg.map,
            (*mbmi).bsize,
            mi_row,
            mi_col,
            pred,
        );
        (*(mbmi as *mut MB_MODE_INFO)).set_segment_id(pred);
        return;
    }
    let coded_id = core_impl::neg_interleave(
        i32::from((*mbmi).segment_id()),
        i32::from(pred),
        (*seg).last_active_segid + 1,
    );
    write_symbol(
        &mut *w,
        coded_id,
        &mut (*segp).spatial_pred_seg_cdf[cdf_num as usize],
        MAX_SEGMENTS as usize,
    );
    set_spatial_segment_id(
        &raw const (*cm).mi_params,
        (*(*cm).cur_frame).seg_map,
        (*mbmi).bsize,
        mi_row,
        mi_col,
        (*mbmi).segment_id(),
    );
}

// SAFETY: caller guarantees `cm`, `xd`, and `w` are valid for the current block,
// with `(*xd).tile_ctx` and `w` exclusively owned by this tile thread.
#[inline]
unsafe fn write_ref_frames(cm: *const AV1_COMMON, xd: *const MACROBLOCKD, w: *mut aom_writer) {
    let mbmi = *(*xd).mi;
    let is_compound = has_second_ref(mbmi);
    let segment_id = (*mbmi).segment_id();
    let seg = &raw const (*cm).seg;
    if segfeature_active(seg, segment_id, SEG_LVL_REF_FRAME as u8) != 0 {
        c_assert!(
            is_compound == 0,
            c"!is_compound",
            c"upstream/aom/av1/encoder/bitstream.c",
            508,
            c"write_ref_frames"
        );
        c_assert!(
            i32::from((*mbmi).ref_frame[0])
                == get_segdata(seg, i32::from(segment_id), SEG_LVL_REF_FRAME as u8),
            c"mbmi->ref_frame[0] == get_segdata(&cm->seg, segment_id, SEG_LVL_REF_FRAME)",
            c"upstream/aom/av1/encoder/bitstream.c",
            510,
            c"write_ref_frames"
        );
        return;
    }
    if segfeature_active(seg, segment_id, SEG_LVL_SKIP as u8) != 0
        || segfeature_active(seg, segment_id, SEG_LVL_GLOBALMV as u8) != 0
    {
        c_assert!(
            is_compound == 0,
            c"!is_compound",
            c"upstream/aom/av1/encoder/bitstream.c",
            513,
            c"write_ref_frames"
        );
        c_assert!(
            i32::from((*mbmi).ref_frame[0]) == LAST_FRAME as i32,
            c"mbmi->ref_frame[0] == LAST_FRAME",
            c"upstream/aom/av1/encoder/bitstream.c",
            514,
            c"write_ref_frames"
        );
        return;
    }
    if u32::from((*cm).current_frame.reference_mode) == REFERENCE_MODE_SELECT {
        if is_comp_ref_allowed((*mbmi).bsize) != 0 {
            aom_write_symbol(w, is_compound, av1_get_reference_mode_cdf(xd), 2);
        }
    } else {
        c_assert!(
            (is_compound == 0)
                == (u32::from((*cm).current_frame.reference_mode) == SINGLE_REFERENCE),
            c"(!is_compound) == (cm->current_frame.reference_mode == SINGLE_REFERENCE)",
            c"upstream/aom/av1/encoder/bitstream.c",
            523,
            c"write_ref_frames"
        );
    }
    let rf0 = i32::from((*mbmi).ref_frame[0]);
    let rf1 = i32::from((*mbmi).ref_frame[1]);
    if is_compound != 0 {
        let comp_ref_type = if has_uni_comp_refs(mbmi) != 0 {
            UNIDIR_COMP_REFERENCE
        } else {
            BIDIR_COMP_REFERENCE
        };
        aom_write_symbol(
            w,
            comp_ref_type as i32,
            av1_get_comp_reference_type_cdf(xd),
            2,
        );
        if comp_ref_type == UNIDIR_COMP_REFERENCE {
            let bit = i32::from(rf0 == BWDREF_FRAME as i32);
            aom_write_symbol(w, bit, av1_get_pred_cdf_uni_comp_ref_p(xd), 2);
            if bit == 0 {
                c_assert!(
                    rf0 == LAST_FRAME as i32,
                    c"mbmi->ref_frame[0] == LAST_FRAME",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    538,
                    c"write_ref_frames"
                );
                let bit1 = i32::from(rf1 == LAST3_FRAME as i32 || rf1 == GOLDEN_FRAME as i32);
                aom_write_symbol(w, bit1, av1_get_pred_cdf_uni_comp_ref_p1(xd), 2);
                if bit1 != 0 {
                    let bit2 = i32::from(rf1 == GOLDEN_FRAME as i32);
                    aom_write_symbol(w, bit2, av1_get_pred_cdf_uni_comp_ref_p2(xd), 2);
                }
            } else {
                c_assert!(
                    rf1 == ALTREF_FRAME as i32,
                    c"mbmi->ref_frame[1] == ALTREF_FRAME",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    547,
                    c"write_ref_frames"
                );
            }
            return;
        }
        c_assert!(
            comp_ref_type == BIDIR_COMP_REFERENCE,
            c"comp_ref_type == BIDIR_COMP_REFERENCE",
            c"upstream/aom/av1/encoder/bitstream.c",
            553,
            c"write_ref_frames"
        );
        let bit = i32::from(rf0 == GOLDEN_FRAME as i32 || rf0 == LAST3_FRAME as i32);
        aom_write_symbol(w, bit, av1_get_pred_cdf_comp_ref_p(xd), 2);
        if bit == 0 {
            aom_write_symbol(
                w,
                i32::from(rf0 == LAST2_FRAME as i32),
                av1_get_pred_cdf_comp_ref_p1(xd),
                2,
            );
        } else {
            aom_write_symbol(
                w,
                i32::from(rf0 == GOLDEN_FRAME as i32),
                av1_get_pred_cdf_comp_ref_p2(xd),
                2,
            );
        }
        let bit_bwd = i32::from(rf1 == ALTREF_FRAME as i32);
        aom_write_symbol(w, bit_bwd, av1_get_pred_cdf_comp_bwdref_p(xd), 2);
        if bit_bwd == 0 {
            aom_write_symbol(
                w,
                i32::from(rf1 == ALTREF2_FRAME as i32),
                av1_get_pred_cdf_comp_bwdref_p1(xd),
                2,
            );
        }
    } else {
        let bit0 = i32::from(rf0 <= ALTREF_FRAME as i32 && rf0 >= BWDREF_FRAME as i32);
        aom_write_symbol(w, bit0, av1_get_pred_cdf_single_ref_p1(xd), 2);
        if bit0 != 0 {
            let bit1 = i32::from(rf0 == ALTREF_FRAME as i32);
            aom_write_symbol(w, bit1, av1_get_pred_cdf_single_ref_p2(xd), 2);
            if bit1 == 0 {
                aom_write_symbol(
                    w,
                    i32::from(rf0 == ALTREF2_FRAME as i32),
                    av1_get_pred_cdf_single_ref_p6(xd),
                    2,
                );
            }
        } else {
            let bit2 = i32::from(rf0 == LAST3_FRAME as i32 || rf0 == GOLDEN_FRAME as i32);
            aom_write_symbol(w, bit2, av1_get_pred_cdf_single_ref_p3(xd), 2);
            if bit2 == 0 {
                aom_write_symbol(
                    w,
                    i32::from(rf0 != LAST_FRAME as i32),
                    av1_get_pred_cdf_single_ref_p4(xd),
                    2,
                );
            } else {
                aom_write_symbol(
                    w,
                    i32::from(rf0 != LAST3_FRAME as i32),
                    av1_get_pred_cdf_single_ref_p5(xd),
                    2,
                );
            }
        }
    }
}

// SAFETY: caller guarantees `cm`, `xd`, `mbmi`, and `w` are valid for the current block,
// with `(*xd).tile_ctx` and `w` exclusively owned by this tile thread.
#[inline]
unsafe fn write_palette_mode_info(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    mbmi: *const MB_MODE_INFO,
    w: *mut aom_writer,
) {
    let num_planes = av1_num_planes(cm);
    let bsize = (*mbmi).bsize;
    c_assert!(
        av1_allow_palette(i32::from((*cm).features.allow_screen_content_tools), bsize) != 0,
        c"av1_allow_palette(cm->features.allow_screen_content_tools, bsize)",
        c"upstream/aom/av1/encoder/bitstream.c",
        776,
        c"write_palette_mode_info"
    );
    let pmi = &raw const (*mbmi).palette_mode_info;
    let bsize_ctx = av1_get_palette_bsize_ctx(bsize) as usize;
    let ec_ctx = (*xd).tile_ctx;
    let bit_depth = (*(*cm).seq_params).bit_depth as i32;
    let w_ref = &mut *w;

    if u32::from((*mbmi).mode) == DC_PRED {
        let n = i32::from((*pmi).palette_size[0]);
        let palette_y_mode_ctx = av1_get_palette_mode_ctx(xd) as usize;
        write_symbol(
            w_ref,
            i32::from(n > 0),
            &mut (*ec_ctx).palette_y_mode_cdf[bsize_ctx][palette_y_mode_ctx],
            2,
        );
        if n > 0 {
            write_symbol(
                w_ref,
                n - PALETTE_MIN_SIZE,
                &mut (*ec_ctx).palette_y_size_cdf[bsize_ctx],
                PALETTE_SIZES as usize,
            );
            let mut color_cache = [0u16; 16];
            let n_cache = av1_get_palette_cache(xd, 0, color_cache.as_mut_ptr());
            let mut out_cache_colors = [0i32; 8];
            let mut cache_color_found = [0u8; 16];
            let n_out_cache = av1_index_color_cache(
                color_cache.as_ptr(),
                n_cache,
                (*pmi).palette_colors.as_ptr(),
                n,
                cache_color_found.as_mut_ptr(),
                out_cache_colors.as_mut_ptr(),
            );
            let mut n_in_cache = 0;
            for &found in &cache_color_found[..n_cache as usize] {
                if n_in_cache >= n {
                    break;
                }
                write_bit(w_ref, i32::from(found));
                n_in_cache += i32::from(found);
            }
            c_assert!(
                n_in_cache + n_out_cache == n,
                c"n_in_cache + n_out_cache == n",
                c"upstream/aom/av1/encoder/bitstream.c",
                704,
                c"write_palette_colors_y"
            );
            core_impl::delta_encode_palette_colors(
                &out_cache_colors[..n_out_cache as usize],
                bit_depth,
                1,
                w_ref,
            );
        }
    }

    if num_planes > 1 && u32::from((*mbmi).uv_mode) == UV_DC_PRED && (*xd).is_chroma_ref {
        let n = i32::from((*pmi).palette_size[1]);
        let palette_uv_mode_ctx = usize::from((*pmi).palette_size[0] > 0);
        write_symbol(
            w_ref,
            i32::from(n > 0),
            &mut (*ec_ctx).palette_uv_mode_cdf[palette_uv_mode_ctx],
            2,
        );
        if n > 0 {
            write_symbol(
                w_ref,
                n - PALETTE_MIN_SIZE,
                &mut (*ec_ctx).palette_uv_size_cdf[bsize_ctx],
                PALETTE_SIZES as usize,
            );
            let colors_u = (*pmi)
                .palette_colors
                .as_ptr()
                .add(PALETTE_MAX_SIZE as usize);
            let mut color_cache = [0u16; 16];
            let n_cache = av1_get_palette_cache(xd, 1, color_cache.as_mut_ptr());
            let mut out_cache_colors = [0i32; 8];
            let mut cache_color_found = [0u8; 16];
            let n_out_cache = av1_index_color_cache(
                color_cache.as_ptr(),
                n_cache,
                colors_u,
                n,
                cache_color_found.as_mut_ptr(),
                out_cache_colors.as_mut_ptr(),
            );
            let mut n_in_cache = 0;
            for &found in &cache_color_found[..n_cache as usize] {
                if n_in_cache >= n {
                    break;
                }
                write_bit(w_ref, i32::from(found));
                n_in_cache += i32::from(found);
            }
            core_impl::delta_encode_palette_colors(
                &out_cache_colors[..n_out_cache as usize],
                bit_depth,
                0,
                w_ref,
            );
            let mut zero_count = 0i32;
            let mut min_bits_v = 0i32;
            let bits_v = av1_get_palette_delta_bits_v(
                pmi,
                bit_depth,
                &raw mut zero_count,
                &raw mut min_bits_v,
            );
            let v_start = (2 * PALETTE_MAX_SIZE) as usize;
            let colors_v = core::slice::from_raw_parts(
                (*pmi).palette_colors.as_ptr().add(v_start),
                n as usize,
            );
            core_impl::write_palette_colors_v(
                colors_v, bit_depth, bits_v, zero_count, min_bits_v, w_ref,
            );
        }
    }
}

// SAFETY: caller guarantees `cm`, `xd`, `(*xd).mi[0]`, and `w` are valid for the
// current block, with `(*xd).tile_ctx` and `w` exclusively owned by this tile thread.
#[inline]
unsafe fn write_intra_prediction_modes(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    is_keyframe: bool,
    w: *mut aom_writer,
) {
    let ec_ctx = (*xd).tile_ctx;
    let mbmi = *(*xd).mi;
    let mode = (*mbmi).mode;
    let bsize = (*mbmi).bsize;
    if is_keyframe {
        c_assert!(
            is_intrabc_block(mbmi) == 0,
            c"!is_intrabc_block(mi)",
            c"upstream/aom/av1/encoder/bitstream.c",
            81,
            c"write_intra_y_mode_kf"
        );
        aom_write_symbol(
            w,
            i32::from(mode),
            get_y_mode_cdf(ec_ctx, (*xd).above_mbmi, (*xd).left_mbmi),
            INTRA_MODES as i32,
        );
    } else {
        core_impl::write_intra_y_mode_nonkf(&mut *ec_ctx, bsize, mode, &mut *w);
    }
    let use_angle_delta = av1_use_angle_delta(bsize) != 0;
    if use_angle_delta && av1_is_directional_mode(mode) != 0 {
        core_impl::write_angle_delta(
            &mut *w,
            i32::from((*mbmi).angle_delta[PLANE_TYPE_Y as usize]),
            &mut (*ec_ctx).angle_delta_cdf[(u32::from(mode) - V_PRED) as usize],
        );
    }
    if (*(*cm).seq_params).monochrome == 0 && (*xd).is_chroma_ref {
        let uv_mode = (*mbmi).uv_mode;
        let cfl_allowed = is_cfl_allowed(xd);
        core_impl::write_intra_uv_mode(&mut *ec_ctx, uv_mode, mode, cfl_allowed, &mut *w);
        if u32::from(uv_mode) == UV_CFL_PRED {
            core_impl::write_cfl_alphas(
                &mut *ec_ctx,
                (*mbmi).cfl_alpha_idx,
                (*mbmi).cfl_alpha_signs,
                &mut *w,
            );
        }
        let intra_mode = get_uv_mode(uv_mode);
        if use_angle_delta && av1_is_directional_mode(intra_mode) != 0 {
            core_impl::write_angle_delta(
                &mut *w,
                i32::from((*mbmi).angle_delta[PLANE_TYPE_UV as usize]),
                &mut (*ec_ctx).angle_delta_cdf[(u32::from(intra_mode) - V_PRED) as usize],
            );
        }
    }
    if av1_allow_palette(i32::from((*cm).features.allow_screen_content_tools), bsize) != 0 {
        write_palette_mode_info(cm, xd, mbmi, w);
    }
    if av1_filter_intra_allowed(cm, mbmi) != 0 {
        let use_fi = (*mbmi).filter_intra_mode_info.use_filter_intra;
        write_symbol(
            &mut *w,
            i32::from(use_fi),
            &mut (*ec_ctx).filter_intra_cdfs[bsize as usize],
            2,
        );
        if use_fi != 0 {
            write_symbol(
                &mut *w,
                i32::from((*mbmi).filter_intra_mode_info.filter_intra_mode),
                &mut (*ec_ctx).filter_intra_mode_cdf,
                FILTER_INTRA_MODES as usize,
            );
        }
    }
}

// SAFETY: caller guarantees `cm`, `xd`, and `w` are valid for the current block,
// with `xd` and `w` exclusively owned by this tile thread.
#[inline]
unsafe fn write_cdef_and_delta_q(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    skip: i32,
    w: *mut aom_writer,
) {
    if !(*cm).features.coded_lossless && !(*cm).features.allow_intrabc {
        let sb_mask = (*(*cm).seq_params).mib_size - 1;
        if ((*xd).mi_row & sb_mask) == 0 && ((*xd).mi_col & sb_mask) == 0 {
            (*xd).cdef_transmitted = [false; 4];
        }
        let cdef_size = 1 << (6 - MI_SIZE_LOG2);
        let cdef_unit_row_in_sb = i32::from(((*xd).mi_row & cdef_size) != 0);
        let cdef_unit_col_in_sb = i32::from(((*xd).mi_col & cdef_size) != 0);
        let index = if (*(*cm).seq_params).sb_size == BLOCK_128X128 {
            (cdef_unit_col_in_sb + 2 * cdef_unit_row_in_sb) as usize
        } else {
            0
        };
        if !(*xd).cdef_transmitted[index] && skip == 0 {
            let first_block_mask = !(cdef_size - 1);
            let mi_params = &raw const (*cm).mi_params;
            let grid_idx = get_mi_grid_idx(
                mi_params,
                (*xd).mi_row & first_block_mask,
                (*xd).mi_col & first_block_mask,
            );
            let mbmi = *(*mi_params).mi_grid_base.offset(grid_idx as isize);
            crate::aom_dsp::bitwriter::write_literal(
                &mut *w,
                i32::from((*mbmi).cdef_strength()),
                (*cm).cdef_info.cdef_bits,
            );
            (*xd).cdef_transmitted[index] = true;
        }
    }

    let delta_q_info = &raw const (*cm).delta_q_info;
    if (*delta_q_info).delta_q_present_flag != 0 {
        let mbmi = *(*xd).mi;
        let sb_mask = (*(*cm).seq_params).mib_size - 1;
        let super_block_upper_left = ((*xd).mi_row & sb_mask) == 0 && ((*xd).mi_col & sb_mask) == 0;
        if ((*mbmi).bsize != (*(*cm).seq_params).sb_size || skip == 0) && super_block_upper_left {
            c_assert!(
                (*mbmi).current_qindex > 0,
                c"mbmi->current_qindex > 0",
                c"upstream/aom/av1/encoder/bitstream.c",
                974,
                c"write_delta_q_params"
            );
            let reduced_delta_qindex =
                ((*mbmi).current_qindex - (*xd).current_base_qindex) / (*delta_q_info).delta_q_res;
            core_impl::write_delta_qindex(&mut *(*xd).tile_ctx, reduced_delta_qindex, &mut *w);
            (*xd).current_base_qindex = (*mbmi).current_qindex;
            if (*delta_q_info).delta_lf_present_flag != 0 {
                let num_planes = av1_num_planes(cm);
                if (*delta_q_info).delta_lf_multi != 0 {
                    let frame_lf_count = if num_planes > 1 {
                        FRAME_LF_COUNT
                    } else {
                        FRAME_LF_COUNT - 2
                    };
                    for lf_id in 0..frame_lf_count {
                        let reduced = (i32::from((*mbmi).delta_lf[lf_id as usize])
                            - i32::from((*xd).delta_lf[lf_id as usize]))
                            / (*delta_q_info).delta_lf_res;
                        core_impl::write_delta_lflevel(
                            &mut *(*xd).tile_ctx,
                            num_planes,
                            lf_id,
                            reduced,
                            1,
                            &mut *w,
                        );
                        (*xd).delta_lf[lf_id as usize] = (*mbmi).delta_lf[lf_id as usize];
                    }
                } else {
                    let reduced = (i32::from((*mbmi).delta_lf_from_base)
                        - i32::from((*xd).delta_lf_from_base))
                        / (*delta_q_info).delta_lf_res;
                    core_impl::write_delta_lflevel(
                        &mut *(*xd).tile_ctx,
                        num_planes,
                        -1,
                        reduced,
                        0,
                        &mut *w,
                    );
                    (*xd).delta_lf_from_base = (*mbmi).delta_lf_from_base;
                }
            }
        }
    }
}

// SAFETY: caller guarantees `cpi`, `td`, and `w` are valid for the current block,
// with `td` and `w` exclusively owned by this tile thread.
#[inline]
unsafe fn write_mbmi_b(cpi: *mut AV1_COMP, td: *mut ThreadData, w: *mut aom_writer) {
    let cm = &raw mut (*cpi).common;
    let x = &raw mut (*td).mb;
    let xd = &raw mut (*x).e_mbd;
    let ec_ctx = (*xd).tile_ctx;
    let seg = &raw const (*cm).seg;
    let segp = &raw mut (*ec_ctx).seg;
    let mbmi = *(*xd).mi;
    let mbmi_ext_frame = (*x).mbmi_ext_frame;

    if frame_is_intra_only(cm) != 0 {
        if (*seg).segid_preskip != 0 && (*seg).update_map != 0 {
            write_segment_id(cpi, xd, mbmi, w, seg, segp, 0);
        }
        let skip = if segfeature_active(seg, (*mbmi).segment_id(), SEG_LVL_SKIP as u8) != 0 {
            1
        } else {
            let skip_txfm = i32::from((*mbmi).skip_txfm);
            let ctx = av1_get_skip_txfm_context(xd) as usize;
            write_symbol(&mut *w, skip_txfm, &mut (*ec_ctx).skip_txfm_cdfs[ctx], 2);
            skip_txfm
        };
        if (*seg).segid_preskip == 0 && (*seg).update_map != 0 {
            write_segment_id(cpi, xd, mbmi, w, seg, segp, skip);
        }
        write_cdef_and_delta_q(cm, xd, skip, w);
        if av1_allow_intrabc(cm) != 0 {
            let use_intrabc = is_intrabc_block(mbmi);
            write_symbol(&mut *w, use_intrabc, &mut (*ec_ctx).intrabc_cdf, 2);
            if use_intrabc != 0 {
                c_assert!(
                    u32::from((*mbmi).mode) == DC_PRED,
                    c"mbmi->mode == DC_PRED",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    1259,
                    c"write_intrabc_info"
                );
                c_assert!(
                    u32::from((*mbmi).uv_mode) == UV_DC_PRED,
                    c"mbmi->uv_mode == UV_DC_PRED",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    1260,
                    c"write_intrabc_info"
                );
                c_assert!(
                    u32::from((*mbmi).motion_mode) == SIMPLE_TRANSLATION,
                    c"mbmi->motion_mode == SIMPLE_TRANSLATION",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    1261,
                    c"write_intrabc_info"
                );
                let mut dv_ref = (*mbmi_ext_frame).ref_mv_stack[0].this_mv;
                av1_encode_dv(
                    w,
                    &raw const (*mbmi).mv[0].as_mv,
                    &raw mut dv_ref.as_mv,
                    &raw mut (*ec_ctx).ndvc,
                );
                return;
            }
        }
        write_intra_prediction_modes(cm, xd, true, w);
        return;
    }

    set_ref_ptrs(cm, xd, (*mbmi).ref_frame[0], (*mbmi).ref_frame[1]);
    let mode = (*mbmi).mode;
    let segment_id = (*mbmi).segment_id();
    let bsize = (*mbmi).bsize;
    let allow_hp = i32::from((*cm).features.allow_high_precision_mv);
    let is_inter = is_inter_block(mbmi);
    let is_compound = has_second_ref(mbmi);

    // preskip inter segment id
    if (*seg).update_map != 0 && (*seg).segid_preskip != 0 {
        if (*seg).temporal_update != 0 {
            let pred_flag = i32::from((*mbmi).seg_id_predicted());
            let ctx = av1_get_pred_context_seg_id(xd) as usize;
            write_symbol(&mut *w, pred_flag, &mut (*segp).pred_cdf[ctx], 2);
            if pred_flag == 0 {
                write_segment_id(cpi, xd, mbmi, w, seg, segp, 0);
            } else {
                set_spatial_segment_id(
                    &raw const (*cm).mi_params,
                    (*(*cm).cur_frame).seg_map,
                    bsize,
                    (*xd).mi_row,
                    (*xd).mi_col,
                    segment_id,
                );
            }
        } else {
            write_segment_id(cpi, xd, mbmi, w, seg, segp, 0);
        }
    }

    // write_skip_mode
    if (*cm).current_frame.skip_mode_info.skip_mode_flag != 0
        && segfeature_active(seg, segment_id, SEG_LVL_SKIP as u8) == 0
    {
        let skip_mode = i32::from((*mbmi).skip_mode());
        if is_comp_ref_allowed(bsize) == 0 {
            c_assert!(
                skip_mode == 0,
                c"!skip_mode",
                c"upstream/aom/av1/encoder/bitstream.c",
                248,
                c"write_skip_mode"
            );
        } else if segfeature_active(seg, segment_id, SEG_LVL_REF_FRAME as u8) != 0
            || segfeature_active(seg, segment_id, SEG_LVL_GLOBALMV as u8) != 0
        {
            c_assert!(
                skip_mode == 0,
                c"!skip_mode",
                c"upstream/aom/av1/encoder/bitstream.c",
                256,
                c"write_skip_mode"
            );
        } else {
            let ctx = av1_get_skip_mode_context(xd) as usize;
            write_symbol(&mut *w, skip_mode, &mut (*ec_ctx).skip_mode_cdfs[ctx], 2);
        }
    }

    c_assert!(
        (*mbmi).skip_mode() == 0 || (*mbmi).skip_txfm != 0,
        c"IMPLIES(mbmi->skip_mode, mbmi->skip_txfm)",
        c"upstream/aom/av1/encoder/bitstream.c",
        1114,
        c"pack_inter_mode_mvs"
    );
    let skip = if (*mbmi).skip_mode() != 0
        || segfeature_active(seg, segment_id, SEG_LVL_SKIP as u8) != 0
    {
        1
    } else {
        let skip_txfm = i32::from((*mbmi).skip_txfm);
        let ctx = av1_get_skip_txfm_context(xd) as usize;
        write_symbol(&mut *w, skip_txfm, &mut (*ec_ctx).skip_txfm_cdfs[ctx], 2);
        skip_txfm
    };

    // post-skip inter segment id
    if (*seg).update_map != 0 && (*seg).segid_preskip == 0 {
        if skip != 0 {
            write_segment_id(cpi, xd, mbmi, w, seg, segp, 1);
            if (*seg).temporal_update != 0 {
                (*mbmi).set_seg_id_predicted(0);
            }
        } else if (*seg).temporal_update != 0 {
            let pred_flag = i32::from((*mbmi).seg_id_predicted());
            let ctx = av1_get_pred_context_seg_id(xd) as usize;
            write_symbol(&mut *w, pred_flag, &mut (*segp).pred_cdf[ctx], 2);
            if pred_flag == 0 {
                write_segment_id(cpi, xd, mbmi, w, seg, segp, 0);
            } else {
                set_spatial_segment_id(
                    &raw const (*cm).mi_params,
                    (*(*cm).cur_frame).seg_map,
                    bsize,
                    (*xd).mi_row,
                    (*xd).mi_col,
                    (*mbmi).segment_id(),
                );
            }
        } else {
            write_segment_id(cpi, xd, mbmi, w, seg, segp, 0);
        }
    }

    write_cdef_and_delta_q(cm, xd, skip, w);

    if (*mbmi).skip_mode() == 0 {
        let seg_id_now = (*mbmi).segment_id();
        if segfeature_active(seg, seg_id_now, SEG_LVL_REF_FRAME as u8) == 0 {
            if segfeature_active(seg, seg_id_now, SEG_LVL_GLOBALMV as u8) != 0 {
                c_assert!(
                    is_inter != 0,
                    c"is_inter",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    269,
                    c"write_is_inter"
                );
            } else {
                let ctx = av1_get_intra_inter_context(xd) as usize;
                write_symbol(&mut *w, is_inter, &mut (*ec_ctx).intra_inter_cdf[ctx], 2);
            }
        }
    } else {
        return;
    }

    if is_inter == 0 {
        write_intra_prediction_modes(cm, xd, false, w);
        return;
    }

    av1_collect_neighbors_ref_counts(xd);
    write_ref_frames(cm, xd, w);
    let mode_ctx =
        core_impl::mode_context_analyzer((*mbmi_ext_frame).mode_context, (*mbmi).ref_frame[1]);
    if segfeature_active(seg, segment_id, SEG_LVL_SKIP as u8) == 0 {
        if is_inter_compound_mode(mode) != 0 {
            core_impl::write_inter_compound_mode(&mut *ec_ctx, &mut *w, mode, mode_ctx);
        } else if is_inter_singleref_mode(mode) != 0 {
            core_impl::write_inter_mode(&mut *w, mode, &mut *ec_ctx, mode_ctx);
        }
        if u32::from(mode) == NEWMV
            || u32::from(mode) == NEW_NEWMV
            || have_nearmv_in_inter_mode(mode) != 0
        {
            core_impl::write_drl_idx(
                &mut *ec_ctx,
                mode,
                i32::from((*mbmi).ref_mv_idx()),
                i32::from((*mbmi_ext_frame).ref_mv_count),
                &(*mbmi_ext_frame).weight,
                &mut *w,
            );
        } else {
            c_assert!(
                (*mbmi).ref_mv_idx() == 0,
                c"mbmi->ref_mv_idx == 0",
                c"upstream/aom/av1/encoder/bitstream.c",
                1150,
                c"pack_inter_mode_mvs"
            );
        }
    }

    let get_ref_mv = |ref_idx: i32| -> int_mv {
        let mut ref_mv_idx = i32::from((*mbmi).ref_mv_idx());
        if u32::from(mode) == NEAR_NEWMV || u32::from(mode) == NEW_NEARMV {
            c_assert!(
                has_second_ref(mbmi) != 0,
                c"has_second_ref(mbmi)",
                c"upstream/aom/av1/encoder/bitstream.c",
                1085,
                c"get_ref_mv"
            );
            ref_mv_idx += 1;
        }
        let ref_frame_type = av1_ref_frame_type((*mbmi).ref_frame.as_ptr()) as usize;
        core_impl::get_ref_mv_from_stack(
            ref_idx,
            (*mbmi).ref_frame[1],
            ref_frame_type,
            ref_mv_idx,
            &*mbmi_ext_frame,
        )
    };

    if u32::from(mode) == NEWMV || u32::from(mode) == NEW_NEWMV {
        for ref_i in 0..(1 + is_compound) {
            let ref_mv = get_ref_mv(ref_i);
            av1_encode_mv(
                cpi,
                w,
                td,
                &raw const (*mbmi).mv[ref_i as usize].as_mv,
                &raw const ref_mv.as_mv,
                &raw mut (*ec_ctx).nmvc,
                allow_hp,
            );
        }
    } else if u32::from(mode) == NEAREST_NEWMV || u32::from(mode) == NEAR_NEWMV {
        let ref_mv = get_ref_mv(1);
        av1_encode_mv(
            cpi,
            w,
            td,
            &raw const (*mbmi).mv[1].as_mv,
            &raw const ref_mv.as_mv,
            &raw mut (*ec_ctx).nmvc,
            allow_hp,
        );
    } else if u32::from(mode) == NEW_NEARESTMV || u32::from(mode) == NEW_NEARMV {
        let ref_mv = get_ref_mv(0);
        av1_encode_mv(
            cpi,
            w,
            td,
            &raw const (*mbmi).mv[0].as_mv,
            &raw const ref_mv.as_mv,
            &raw mut (*ec_ctx).nmvc,
            allow_hp,
        );
    }

    if u32::from((*cm).current_frame.reference_mode) != COMPOUND_REFERENCE
        && (*(*cm).seq_params).enable_interintra_compound != 0
        && is_interintra_allowed(mbmi) != 0
    {
        core_impl::write_interintra_mode_info(
            bsize,
            i32::from((*mbmi).ref_frame[1]) == INTRA_FRAME as i32,
            (*mbmi).interintra_mode,
            av1_is_wedge_used(bsize) != 0,
            (*mbmi).use_wedge_interintra() != 0,
            (*mbmi).interintra_wedge_index,
            &mut *ec_ctx,
            &mut *w,
        );
    }

    if i32::from((*mbmi).ref_frame[1]) != INTRA_FRAME as i32 {
        let last_allowed = if (*cm).features.switchable_motion_mode {
            motion_mode_allowed(
                (*cm).global_motion.as_ptr(),
                xd,
                mbmi,
                i32::from((*cm).features.allow_warped_motion),
            )
        } else {
            SIMPLE_TRANSLATION as MOTION_MODE
        };
        core_impl::write_motion_mode(
            last_allowed,
            (*mbmi).motion_mode,
            bsize,
            &mut *ec_ctx,
            &mut *w,
        );
    }

    if is_compound != 0 {
        let masked_compound_used = is_any_masked_compound_used(bsize) != 0
            && (*(*cm).seq_params).enable_masked_compound != 0;
        let ctx_comp_group_idx = if masked_compound_used {
            get_comp_group_idx_context(xd) as usize
        } else {
            0
        };
        let comp_index_ctx = if (*mbmi).comp_group_idx() == 0
            && (*(*cm).seq_params).order_hint_info.enable_dist_wtd_comp != 0
        {
            get_comp_index_context(cm, xd) as usize
        } else {
            0
        };
        core_impl::write_compound_type_info(
            bsize,
            (*cm).current_frame.reference_mode,
            mode,
            (*mbmi).motion_mode,
            masked_compound_used,
            is_interinter_compound_used(COMPOUND_WEDGE as COMPOUND_TYPE, bsize) != 0,
            (*mbmi).comp_group_idx(),
            ctx_comp_group_idx,
            (*mbmi).compound_idx(),
            (*(*cm).seq_params).order_hint_info.enable_dist_wtd_comp,
            comp_index_ctx,
            &(*mbmi).interinter_comp,
            &mut *ec_ctx,
            &mut *w,
        );
    }

    if av1_is_interp_needed(xd) == 0 {
        let filters =
            av1_broadcast_interp_filter(av1_unswitchable_filter((*cm).features.interp_filter));
        c_assert!(
            (*mbmi).interp_filters.as_int == filters.as_int,
            c"mbmi->interp_filters.as_int == filters.as_int",
            c"upstream/aom/av1/encoder/bitstream.c",
            634,
            c"write_mb_interp_filter"
        );
    } else if (*cm).features.interp_filter == SWITCHABLE {
        for dir in 0..2 {
            let ctx = av1_get_pred_context_switchable_interp(xd, dir) as usize;
            let filter = av1_extract_interp_filter((*mbmi).interp_filters, dir);
            write_symbol(
                &mut *w,
                i32::from(filter),
                &mut (*ec_ctx).switchable_interp_cdf[ctx],
                SWITCHABLE_FILTERS as usize,
            );
            (*td).interp_filter_selected[filter as usize] += 1;
            if (*(*cm).seq_params).enable_dual_filter == 0 {
                break;
            }
        }
    }
}

// SAFETY: caller guarantees `cpi`, `td`, `tile`, `w`, and token slice pointers
// are valid for `(mi_row, mi_col)` within `tile`.
#[allow(clippy::too_many_arguments)]
#[inline]
unsafe fn write_modes_b(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile: *const TileInfo,
    w: *mut aom_writer,
    tok: *mut *const TokenExtra,
    tok_end: *const TokenExtra,
    mi_row: i32,
    mi_col: i32,
) {
    let cm = &raw const (*cpi).common;
    let mi_params = &raw const (*cm).mi_params;
    let xd = &raw mut (*td).mb.e_mbd;
    let tile_ctx = (*xd).tile_ctx;
    let grid_idx = mi_row * (*mi_params).mi_stride + mi_col;
    (*xd).mi = (*mi_params).mi_grid_base.offset(grid_idx as isize);
    (*td).mb.mbmi_ext_frame = (*cpi).mbmi_ext_info.frame_base.offset(get_mi_ext_idx(
        mi_row,
        mi_col,
        (*cm).mi_params.mi_alloc_bsize,
        (*cpi).mbmi_ext_info.stride,
    ) as isize);
    (*xd).tx_type_map = (*mi_params).tx_type_map.offset(grid_idx as isize);
    (*xd).tx_type_map_stride = (*mi_params).mi_stride;
    let mbmi = *(*xd).mi;
    let bsize = (*mbmi).bsize;
    c_assert!(
        bsize <= (*(*cm).seq_params).sb_size || (bsize >= BLOCK_SIZES && bsize < BLOCK_SIZES_ALL),
        c"bsize <= cm->seq_params->sb_size || (bsize >= BLOCK_SIZES && bsize < BLOCK_SIZES_ALL)",
        c"upstream/aom/av1/encoder/bitstream.c",
        1505,
        c"write_modes_b"
    );
    let bh = i32::from(mi_size_high[bsize as usize]);
    let bw = i32::from(mi_size_wide[bsize as usize]);
    set_mi_row_col(
        xd,
        tile,
        mi_row,
        bh,
        mi_col,
        bw,
        (*mi_params).mi_rows,
        (*mi_params).mi_cols,
    );
    (*xd).above_txfm_context =
        (*(*cm).above_contexts.txfm.offset((*tile).tile_row as isize)).offset(mi_col as isize);
    (*xd).left_txfm_context = (*xd)
        .left_txfm_context_buffer
        .as_mut_ptr()
        .offset((mi_row & MAX_MIB_MASK) as isize);

    write_mbmi_b(cpi, td, w);

    let max_pal_planes = av1_num_planes(cm).min(2);
    for plane in 0..max_pal_planes {
        let palette_size_plane = (*mbmi).palette_mode_info.palette_size[plane as usize];
        c_assert!(
            (*mbmi).skip_mode() == 0 || palette_size_plane == 0,
            c"!mbmi->skip_mode || !palette_size_plane",
            c"upstream/aom/av1/encoder/bitstream.c",
            1521,
            c"write_modes_b"
        );
        if palette_size_plane > 0 {
            c_assert!(
                (*mbmi).use_intrabc() == 0,
                c"mbmi->use_intrabc == 0",
                c"upstream/aom/av1/encoder/bitstream.c",
                1523,
                c"write_modes_b"
            );
            c_assert!(
                av1_allow_palette(i32::from((*cm).features.allow_screen_content_tools), bsize) != 0,
                c"av1_allow_palette(cm->features.allow_screen_content_tools, mbmi->bsize)",
                c"upstream/aom/av1/encoder/bitstream.c",
                1525,
                c"write_modes_b"
            );
            c_assert!(
                plane == 0 || (*xd).is_chroma_ref,
                c"!plane || xd->is_chroma_ref",
                c"upstream/aom/av1/encoder/bitstream.c",
                1526,
                c"write_modes_b"
            );
            let mut rows = 0i32;
            let mut cols = 0i32;
            av1_get_block_dimensions(
                bsize,
                plane,
                xd,
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                &raw mut rows,
                &raw mut cols,
            );
            c_assert!(
                *tok < tok_end,
                c"*tok < tok_end",
                c"upstream/aom/av1/encoder/bitstream.c",
                1530,
                c"write_modes_b"
            );
            let count = (rows * cols) as usize;
            let token_slice = core::slice::from_raw_parts(*tok, count);
            let map_pb_cdf: &mut [[[aom_cdf_prob; 9]; 5]] = if plane != 0 {
                &mut (&mut (*tile_ctx).palette_uv_color_index_cdf)[..]
            } else {
                &mut (&mut (*tile_ctx).palette_y_color_index_cdf)[..]
            };
            core_impl::pack_map_tokens(
                &mut *w,
                token_slice,
                i32::from(palette_size_plane),
                map_pb_cdf,
            );
            *tok = (*tok).add(count);
        }
    }

    let is_inter_tx = is_inter_block(mbmi);
    let skip_txfm = i32::from((*mbmi).skip_txfm);
    let segment_id = (*mbmi).segment_id();
    if u32::from((*cm).features.tx_mode) == TX_MODE_SELECT
        && block_signals_txsize(bsize) != 0
        && !(is_inter_tx != 0 && skip_txfm != 0)
        && (*xd).lossless[segment_id as usize] == 0
    {
        if is_inter_tx != 0 {
            let max_tx_size = get_vartx_max_txsize(xd, bsize, 0) as TX_SIZE;
            let txbh = tx_size_high_unit[max_tx_size as usize];
            let txbw = tx_size_wide_unit[max_tx_size as usize];
            let width = i32::from(mi_size_wide[bsize as usize]);
            let height = i32::from(mi_size_high[bsize as usize]);
            let mut idy = 0;
            while idy < height {
                let mut idx = 0;
                while idx < width {
                    write_tx_size_vartx(xd, mbmi, max_tx_size, 0, idy, idx, w);
                    idx += txbw;
                }
                idy += txbh;
            }
        } else {
            let tx_size = (*mbmi).tx_size;
            let tx_size_ctx = get_tx_size_context(xd) as usize;
            let depth = tx_size_to_depth(tx_size, bsize);
            let max_depths = bsize_to_max_depth(bsize);
            let tx_size_cat = bsize_to_tx_size_cat(bsize) as usize;
            c_assert!(
                depth >= 0 && depth <= max_depths,
                c"depth >= 0 && depth <= max_depths",
                c"upstream/aom/av1/encoder/bitstream.c",
                216,
                c"write_selected_tx_size"
            );
            c_assert!(
                is_inter_block(mbmi) == 0,
                c"!is_inter_block(mbmi)",
                c"upstream/aom/av1/encoder/bitstream.c",
                217,
                c"write_selected_tx_size"
            );
            c_assert!(
                is_rect_tx(tx_size) == 0 || is_rect_tx_allowed(xd, mbmi) != 0,
                c"IMPLIES(is_rect_tx(tx_size), is_rect_tx_allowed(xd, mbmi))",
                c"upstream/aom/av1/encoder/bitstream.c",
                218,
                c"write_selected_tx_size"
            );
            write_symbol(
                &mut *w,
                depth,
                &mut (*tile_ctx).tx_size_cdf[tx_size_cat][tx_size_ctx],
                (max_depths + 1) as usize,
            );
            set_txfm_ctxs(
                tx_size,
                i32::from((*xd).width),
                i32::from((*xd).height),
                0,
                xd,
            );
        }
    } else {
        set_txfm_ctxs(
            (*mbmi).tx_size,
            i32::from((*xd).width),
            i32::from((*xd).height),
            i32::from(skip_txfm != 0 && is_inter_tx != 0),
            xd,
        );
    }

    if (*mbmi).skip_txfm == 0 {
        let start = aom_tell_size(&*w);
        if is_inter_tx == 0 {
            av1_write_intra_coeffs_mb(cm, &raw mut (*td).mb, w, bsize);
        } else {
            let mut block = [0i32; 3];
            let num_4x4_w = i32::from(mi_size_wide[bsize as usize]);
            let num_4x4_h = i32::from(mi_size_high[bsize as usize]);
            let mu_blocks_wide = num_4x4_w.min(i32::from(mi_size_wide[BLOCK_64X64 as usize]));
            let mu_blocks_high = num_4x4_h.min(i32::from(mi_size_high[BLOCK_64X64 as usize]));
            let num_planes = av1_num_planes(cm);
            let inter_tx_size = (*mbmi).inter_tx_size;
            let mut row = 0;
            while row < num_4x4_h {
                let mut col = 0;
                while col < num_4x4_w {
                    for plane in 0..num_planes {
                        if plane != 0 && !(*xd).is_chroma_ref {
                            break;
                        }
                        let pd = &raw const (*xd).plane[plane as usize];
                        let ss_x = (*pd).subsampling_x;
                        let ss_y = (*pd).subsampling_y;
                        let plane_bsize = get_plane_block_size(bsize, ss_x, ss_y);
                        let max_tx_size = get_vartx_max_txsize(xd, plane_bsize, plane) as TX_SIZE;
                        let chroma_tx_size = if plane != 0 {
                            av1_get_max_uv_txsize(bsize, ss_x, ss_y)
                        } else {
                            TX_4X4 as TX_SIZE
                        };
                        let spec = core_impl::PackTxbWalkSpec {
                            plane,
                            plane_bsize,
                            max_blocks_high: max_block_high(xd, plane_bsize, plane),
                            max_blocks_wide: max_block_wide(xd, plane_bsize, plane),
                            chroma_tx_size,
                            inter_tx_size: &inter_tx_size,
                        };
                        let x_ptr = &raw mut (*td).mb;
                        core_impl::walk_inter_txb_coeff(
                            &spec,
                            ss_x,
                            ss_y,
                            max_tx_size,
                            row,
                            col,
                            &mut block[plane as usize],
                            |blk, blk_row, blk_col, txs| {
                                av1_write_coeffs_txb(
                                    cm, x_ptr, w, blk_row, blk_col, plane, blk, txs,
                                );
                            },
                        );
                    }
                    col += mu_blocks_wide;
                }
                row += mu_blocks_high;
            }
        }
        let end = aom_tell_size(&*w);
        (*td).coefficient_size += end - start;
    }
}

// SAFETY: caller guarantees `cpi`, `td`, `tile`, `w`, and token cursors are valid
// for the superblock subtree rooted at `(mi_row, mi_col)` of size `bsize`.
#[allow(clippy::too_many_arguments)]
#[inline]
unsafe fn write_modes_sb(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile: *const TileInfo,
    w: *mut aom_writer,
    tok: *mut *const TokenExtra,
    tok_end: *const TokenExtra,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
) {
    let cm = &raw const (*cpi).common;
    let mi_params = &raw const (*cm).mi_params;
    let xd = &raw mut (*td).mb.e_mbd;
    c_assert!(
        bsize < BLOCK_SIZES_ALL,
        c"bsize < BLOCK_SIZES_ALL",
        c"upstream/aom/av1/encoder/bitstream.c",
        1617,
        c"write_modes_sb"
    );
    let hbs = i32::from(mi_size_wide[bsize as usize]) / 2;
    let quarter_step = i32::from(mi_size_wide[bsize as usize]) / 4;
    let partition = get_partition(cm, mi_row, mi_col, bsize);
    let subsize = get_partition_subsize(bsize, partition);
    if mi_row >= (*mi_params).mi_rows || mi_col >= (*mi_params).mi_cols {
        return;
    }

    let num_planes = av1_num_planes(cm);
    for plane in 0..num_planes {
        let frame_rtype = (*cm).rst_info[plane as usize].frame_restoration_type;
        if frame_rtype != RESTORE_NONE {
            let mut rcol0 = 0i32;
            let mut rcol1 = 0i32;
            let mut rrow0 = 0i32;
            let mut rrow1 = 0i32;
            if av1_loop_restoration_corners_in_sb(
                cm,
                plane,
                mi_row,
                mi_col,
                bsize,
                &raw mut rcol0,
                &raw mut rcol1,
                &raw mut rrow0,
                &raw mut rrow1,
            ) != 0
            {
                let rstride = (*cm).rst_info[plane as usize].horz_units;
                let unit_info_base = (*cm).rst_info[plane as usize].unit_info;
                for rrow in rrow0..rrow1 {
                    for rcol in rcol0..rcol1 {
                        let runit_idx = (rcol + rrow * rstride) as isize;
                        let rui = &*unit_info_base.offset(runit_idx);
                        core_impl::loop_restoration_write_sb_coeffs(
                            frame_rtype,
                            (*cm).features.all_lossless,
                            plane,
                            rui,
                            &mut (*xd).wiener_info[plane as usize],
                            &mut (*xd).sgrproj_info[plane as usize],
                            &mut *(*xd).tile_ctx,
                            &mut *w,
                        );
                    }
                }
            }
        }
    }

    // write_partition
    if bsize >= BLOCK_8X8 {
        let has_rows = mi_row + hbs < (*mi_params).mi_rows;
        let has_cols = mi_col + hbs < (*mi_params).mi_cols;
        let ctx = partition_plane_context(xd, mi_row, mi_col, bsize) as usize;
        let ec_ctx = (*xd).tile_ctx;
        if !has_rows && !has_cols {
            c_assert!(
                u32::from(partition) == PARTITION_SPLIT,
                c"p == PARTITION_SPLIT",
                c"upstream/aom/av1/encoder/bitstream.c",
                1586,
                c"write_partition"
            );
        } else if has_rows && has_cols {
            write_symbol(
                &mut *w,
                i32::from(partition),
                &mut (*ec_ctx).partition_cdf[ctx],
                partition_cdf_length(bsize) as usize,
            );
        } else if !has_rows && has_cols {
            c_assert!(
                u32::from(partition) == PARTITION_SPLIT || u32::from(partition) == PARTITION_HORZ,
                c"p == PARTITION_SPLIT || p == PARTITION_HORZ",
                c"upstream/aom/av1/encoder/bitstream.c",
                1594,
                c"write_partition"
            );
            c_assert!(
                bsize > BLOCK_8X8,
                c"bsize > BLOCK_8X8",
                c"upstream/aom/av1/encoder/bitstream.c",
                1595,
                c"write_partition"
            );
            let mut cdf = [0 as aom_cdf_prob; 2];
            partition_gather_vert_alike(
                cdf.as_mut_ptr(),
                (*ec_ctx).partition_cdf[ctx].as_ptr(),
                bsize,
            );
            write_cdf(
                &mut *w,
                i32::from(u32::from(partition) == PARTITION_SPLIT),
                &cdf,
            );
        } else {
            c_assert!(
                has_rows && !has_cols,
                c"has_rows && !has_cols",
                c"upstream/aom/av1/encoder/bitstream.c",
                1600,
                c"write_partition"
            );
            c_assert!(
                u32::from(partition) == PARTITION_SPLIT || u32::from(partition) == PARTITION_VERT,
                c"p == PARTITION_SPLIT || p == PARTITION_VERT",
                c"upstream/aom/av1/encoder/bitstream.c",
                1601,
                c"write_partition"
            );
            c_assert!(
                bsize > BLOCK_8X8,
                c"bsize > BLOCK_8X8",
                c"upstream/aom/av1/encoder/bitstream.c",
                1602,
                c"write_partition"
            );
            let mut cdf = [0 as aom_cdf_prob; 2];
            partition_gather_horz_alike(
                cdf.as_mut_ptr(),
                (*ec_ctx).partition_cdf[ctx].as_ptr(),
                bsize,
            );
            write_cdf(
                &mut *w,
                i32::from(u32::from(partition) == PARTITION_SPLIT),
                &cdf,
            );
        }
    }

    match u32::from(partition) {
        PARTITION_NONE => {
            write_modes_b(cpi, td, tile, w, tok, tok_end, mi_row, mi_col);
        }
        PARTITION_HORZ => {
            write_modes_b(cpi, td, tile, w, tok, tok_end, mi_row, mi_col);
            if mi_row + hbs < (*mi_params).mi_rows {
                write_modes_b(cpi, td, tile, w, tok, tok_end, mi_row + hbs, mi_col);
            }
        }
        PARTITION_VERT => {
            write_modes_b(cpi, td, tile, w, tok, tok_end, mi_row, mi_col);
            if mi_col + hbs < (*mi_params).mi_cols {
                write_modes_b(cpi, td, tile, w, tok, tok_end, mi_row, mi_col + hbs);
            }
        }
        PARTITION_SPLIT => {
            write_modes_sb(cpi, td, tile, w, tok, tok_end, mi_row, mi_col, subsize);
            write_modes_sb(
                cpi,
                td,
                tile,
                w,
                tok,
                tok_end,
                mi_row,
                mi_col + hbs,
                subsize,
            );
            write_modes_sb(
                cpi,
                td,
                tile,
                w,
                tok,
                tok_end,
                mi_row + hbs,
                mi_col,
                subsize,
            );
            write_modes_sb(
                cpi,
                td,
                tile,
                w,
                tok,
                tok_end,
                mi_row + hbs,
                mi_col + hbs,
                subsize,
            );
        }
        PARTITION_HORZ_A => {
            write_modes_b(cpi, td, tile, w, tok, tok_end, mi_row, mi_col);
            write_modes_b(cpi, td, tile, w, tok, tok_end, mi_row, mi_col + hbs);
            write_modes_b(cpi, td, tile, w, tok, tok_end, mi_row + hbs, mi_col);
        }
        PARTITION_HORZ_B => {
            write_modes_b(cpi, td, tile, w, tok, tok_end, mi_row, mi_col);
            write_modes_b(cpi, td, tile, w, tok, tok_end, mi_row + hbs, mi_col);
            write_modes_b(cpi, td, tile, w, tok, tok_end, mi_row + hbs, mi_col + hbs);
        }
        PARTITION_VERT_A => {
            write_modes_b(cpi, td, tile, w, tok, tok_end, mi_row, mi_col);
            write_modes_b(cpi, td, tile, w, tok, tok_end, mi_row + hbs, mi_col);
            write_modes_b(cpi, td, tile, w, tok, tok_end, mi_row, mi_col + hbs);
        }
        PARTITION_VERT_B => {
            write_modes_b(cpi, td, tile, w, tok, tok_end, mi_row, mi_col);
            write_modes_b(cpi, td, tile, w, tok, tok_end, mi_row, mi_col + hbs);
            write_modes_b(cpi, td, tile, w, tok, tok_end, mi_row + hbs, mi_col + hbs);
        }
        PARTITION_HORZ_4 => {
            for i in 0..4 {
                let this_mi_row = mi_row + i * quarter_step;
                if i > 0 && this_mi_row >= (*mi_params).mi_rows {
                    break;
                }
                write_modes_b(cpi, td, tile, w, tok, tok_end, this_mi_row, mi_col);
            }
        }
        PARTITION_VERT_4 => {
            for i in 0..4 {
                let this_mi_col = mi_col + i * quarter_step;
                if i > 0 && this_mi_col >= (*mi_params).mi_cols {
                    break;
                }
                write_modes_b(cpi, td, tile, w, tok, tok_end, mi_row, this_mi_col);
            }
        }
        _ => {
            c_assert!(
                false,
                c"0",
                c"upstream/aom/av1/encoder/bitstream.c",
                1708,
                c"write_modes_sb"
            );
        }
    }
    update_ext_partition_context(xd, mi_row, mi_col, subsize, bsize, partition);
}

// SAFETY: caller guarantees `cpi`, thread-local `td`, `tile`, and `w` are valid
// for encoding `(tile_row, tile_col)` without overlapping any other worker's tile.
#[inline]
unsafe fn write_modes(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile: *const TileInfo,
    w: *mut aom_writer,
    tile_row: i32,
    tile_col: i32,
) {
    let cm = &raw mut (*cpi).common;
    let xd = &raw mut (*td).mb.e_mbd;
    let mi_row_start = (*tile).mi_row_start;
    let mi_row_end = (*tile).mi_row_end;
    let mi_col_start = (*tile).mi_col_start;
    let mi_col_end = (*tile).mi_col_end;
    let num_planes = av1_num_planes(cm);
    av1_zero_above_context(cm, xd, mi_col_start, mi_col_end, (*tile).tile_row);
    av1_init_above_context(
        &raw mut (*cm).above_contexts,
        num_planes,
        (*tile).tile_row,
        xd,
    );
    if (*cm).delta_q_info.delta_q_present_flag != 0 {
        (*xd).current_base_qindex = (*cm).quant_params.base_qindex;
        if (*cm).delta_q_info.delta_lf_present_flag != 0 {
            av1_reset_loop_filter_delta(xd, num_planes);
        }
    }
    let mib_size = (*(*cm).seq_params).mib_size;
    let mib_size_log2 = (*(*cm).seq_params).mib_size_log2;
    let sb_size = (*(*cm).seq_params).sb_size;
    let token_info = &raw const (*cpi).token_info;
    let mut mi_row = mi_row_start;
    while mi_row < mi_row_end {
        let sb_row_in_tile = (mi_row - mi_row_start) >> mib_size_log2;
        let (mut tok, tok_end) = if is_token_info_allocated(token_info) {
            let entry = (*token_info).tplist[tile_row as usize][tile_col as usize]
                .offset(sb_row_in_tile as isize);
            let start = (*entry).start as *const TokenExtra;
            (start, start.add((*entry).count as usize))
        } else {
            (core::ptr::null(), core::ptr::null())
        };
        av1_zero_left_context(xd);
        let mut mi_col = mi_col_start;
        while mi_col < mi_col_end {
            (*td).mb.cb_coef_buff = av1_get_cb_coeff_buffer(cpi, mi_row, mi_col);
            write_modes_sb(
                cpi,
                td,
                tile,
                w,
                &raw mut tok,
                tok_end,
                mi_row,
                mi_col,
                sb_size,
            );
            mi_col += mib_size;
        }
        c_assert!(
            tok == tok_end,
            c"tok == tok_end",
            c"upstream/aom/av1/encoder/bitstream.c",
            1770,
            c"write_modes"
        );
        mi_row += mib_size;
    }
}

// SAFETY: caller guarantees `cm` points to a valid `AV1_COMMON` with initialized
// `ref_frame_map` and `seq_params`.
unsafe fn check_frame_refs_short_signaling(
    cm: *mut AV1_COMMON,
    enable_ref_short_signaling: bool,
) -> i32 {
    if enable_ref_short_signaling {
        let gld_map_idx = get_ref_frame_map_idx(cm, GOLDEN_FRAME as MV_REFERENCE_FRAME);
        let base = 1u32 << ((*(*cm).seq_params).order_hint_info.order_hint_bits_minus_1 + 1);
        let gld_buf = (*cm).ref_frame_map[gld_map_idx as usize];
        let order_hint_group_cur = (*cm).current_frame.display_order_hint.wrapping_div(base);
        let order_hint_group_gld = (*gld_buf).display_order_hint.wrapping_div(base);
        let relative_dist = (*cm)
            .current_frame
            .order_hint
            .wrapping_sub((*gld_buf).order_hint) as i32;
        return i32::from(
            order_hint_group_cur == order_hint_group_gld && (0..=64).contains(&relative_dist),
        );
    }
    let mut seen_bufs = [core::ptr::null::<RefCntBuffer>(); 7];
    let mut num_refs = 0usize;
    for rf in (LAST_FRAME as i32)..=(ALTREF_FRAME as i32) {
        let buf = get_ref_frame_buf(cm, rf as MV_REFERENCE_FRAME).cast_const();
        if !buf.is_null() && !seen_bufs[..num_refs].contains(&buf) {
            seen_bufs[num_refs] = buf;
            num_refs += 1;
        }
    }
    if num_refs < INTER_REFS_PER_FRAME as usize {
        return 0;
    }
    let mut remapped = [0i32; 8];
    let lst_map_idx = get_ref_frame_map_idx(cm, LAST_FRAME as MV_REFERENCE_FRAME);
    let gld_map_idx = get_ref_frame_map_idx(cm, GOLDEN_FRAME as MV_REFERENCE_FRAME);
    av1_set_frame_refs(cm, remapped.as_mut_ptr(), lst_map_idx, gld_map_idx);
    for ref_idx in 0..(INTER_REFS_PER_FRAME as usize) {
        let ref_frame_buf_new = if remapped[ref_idx] != INVALID_IDX {
            (*cm).ref_frame_map[remapped[ref_idx] as usize]
        } else {
            core::ptr::null_mut()
        };
        if get_ref_frame_buf(
            cm,
            (LAST_FRAME as i32 + ref_idx as i32) as MV_REFERENCE_FRAME,
        ) != ref_frame_buf_new
        {
            return 0;
        }
    }
    1
}

// SAFETY: caller guarantees `cpi`, `xd`, `saved_wb`, and `dst` are valid and `dst`
// has enough writable capacity for the encoded uncompressed frame header.
unsafe fn write_frame_header_obu(
    cpi: *mut AV1_COMP,
    xd: *mut MACROBLOCKD,
    saved_wb: *mut aom_write_bit_buffer,
    dst: *mut u8,
    append_trailing_bits: bool,
) -> u32 {
    let mut scratch = [MaybeUninit::<u8>::uninit(); HDR_SCRATCH_BYTES];
    let mut wb = core_impl::BitWriter::new(&mut scratch);

    let cm = &raw mut (*cpi).common;
    let seq_params = &*(*cm).seq_params;
    let quant_params = &(*cm).quant_params;
    let current_frame = &raw mut (*cm).current_frame;
    let features = &(*cm).features;

    (*current_frame).frame_refs_short_signaling = if !(*cpi).sf.rt_sf.enable_ref_short_signaling
        || seq_params.order_hint_info.enable_order_hint == 0
        || seq_params.order_hint_info.enable_ref_frame_mvs != 0
    {
        0
    } else {
        1
    };

    if seq_params.still_picture != 0 {
        c_assert!(
            (*cm).show_existing_frame == 0,
            c"cm->show_existing_frame == 0",
            c"upstream/aom/av1/encoder/bitstream.c",
            2926,
            c"write_uncompressed_header_obu"
        );
        c_assert!(
            (*cm).show_frame == 1,
            c"cm->show_frame == 1",
            c"upstream/aom/av1/encoder/bitstream.c",
            2927,
            c"write_uncompressed_header_obu"
        );
        c_assert!(
            u32::from((*current_frame).frame_type) == KEY_FRAME,
            c"current_frame->frame_type == KEY_FRAME",
            c"upstream/aom/av1/encoder/bitstream.c",
            2928,
            c"write_uncompressed_header_obu"
        );
    }

    let mut saved_bit_offset: Option<u32> = None;
    let mut early_return = false;

    if seq_params.reduced_still_picture_hdr == 0 {
        if encode_show_existing_frame(cm) != 0 {
            wb.write_bit(1);
            wb.write_literal((*cpi).existing_fb_idx_to_show, 3);
            if seq_params.decoder_model_info_present_flag != 0
                && seq_params.timing_info.equal_picture_interval == 0
            {
                wb.write_unsigned_literal(
                    (*cm).frame_presentation_time,
                    seq_params.decoder_model_info.frame_presentation_time_length,
                );
            }
            if seq_params.frame_id_numbers_present_flag != 0 {
                let display_frame_id = (*cm).ref_frame_id[(*cpi).existing_fb_idx_to_show as usize];
                wb.write_literal(display_frame_id, seq_params.frame_id_length);
            }
            early_return = true;
        } else {
            wb.write_bit(0);
            wb.write_literal(i32::from((*current_frame).frame_type), 2);
            wb.write_bit((*cm).show_frame);
            if (*cm).show_frame != 0 {
                if seq_params.decoder_model_info_present_flag != 0
                    && seq_params.timing_info.equal_picture_interval == 0
                {
                    wb.write_unsigned_literal(
                        (*cm).frame_presentation_time,
                        seq_params.decoder_model_info.frame_presentation_time_length,
                    );
                }
            } else {
                wb.write_bit((*cm).showable_frame);
            }
            if frame_is_sframe(cm) != 0 {
                c_assert!(
                    features.error_resilient_mode,
                    c"features->error_resilient_mode",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    2960,
                    c"write_uncompressed_header_obu"
                );
            } else if !(u32::from((*current_frame).frame_type) == KEY_FRAME
                && (*cm).show_frame != 0)
            {
                wb.write_bit(i32::from(features.error_resilient_mode));
            }
        }
    }

    if !early_return {
        wb.write_bit(i32::from(features.disable_cdf_update));
        if seq_params.force_screen_content_tools == 2 {
            wb.write_bit(i32::from(features.allow_screen_content_tools));
        } else {
            c_assert!(
                i32::from(features.allow_screen_content_tools)
                    == i32::from(seq_params.force_screen_content_tools),
                c"features->allow_screen_content_tools == seq_params->force_screen_content_tools",
                c"upstream/aom/av1/encoder/bitstream.c",
                2971,
                c"write_uncompressed_header_obu"
            );
        }
        if features.allow_screen_content_tools {
            if seq_params.force_integer_mv == 2 {
                wb.write_bit(i32::from(features.cur_frame_force_integer_mv));
            } else {
                c_assert!(
                    i32::from(features.cur_frame_force_integer_mv)
                        == i32::from(seq_params.force_integer_mv),
                    c"features->cur_frame_force_integer_mv == seq_params->force_integer_mv",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    2979,
                    c"write_uncompressed_header_obu"
                );
            }
        } else {
            c_assert!(
                !features.cur_frame_force_integer_mv,
                c"features->cur_frame_force_integer_mv == 0",
                c"upstream/aom/av1/encoder/bitstream.c",
                2982,
                c"write_uncompressed_header_obu"
            );
        }

        let mut frame_size_override_flag = false;
        if seq_params.reduced_still_picture_hdr == 0 {
            if seq_params.frame_id_numbers_present_flag != 0 {
                wb.write_literal((*cm).current_frame_id, seq_params.frame_id_length);
            }
            if (*cm).superres_upscaled_width > seq_params.max_frame_width
                || (*cm).superres_upscaled_height > seq_params.max_frame_height
            {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_UNSUP_BITSTREAM,
                    c"Frame dimensions are larger than the maximum values".as_ptr(),
                );
            }
            frame_size_override_flag = frame_is_sframe(cm) != 0
                || (*cm).superres_upscaled_width != seq_params.max_frame_width
                || (*cm).superres_upscaled_height != seq_params.max_frame_height;
            if frame_is_sframe(cm) == 0 {
                wb.write_bit(i32::from(frame_size_override_flag));
            }
            if seq_params.order_hint_info.enable_order_hint != 0 {
                wb.write_literal(
                    (*current_frame).order_hint as i32,
                    seq_params.order_hint_info.order_hint_bits_minus_1 + 1,
                );
            }
            if !features.error_resilient_mode && frame_is_intra_only(cm) == 0 {
                wb.write_literal(features.primary_ref_frame, PRIMARY_REF_BITS);
            }
        }

        if seq_params.decoder_model_info_present_flag != 0 {
            let brt_present = (*(*cpi).ppi).buffer_removal_time_present;
            wb.write_bit(i32::from(brt_present));
            if brt_present {
                let op_cnt = (seq_params.operating_points_cnt_minus_1 + 1) as usize;
                for op_num in 0..op_cnt {
                    if seq_params.op_params[op_num].decoder_model_param_present_flag != 0 {
                        let idc = seq_params.operating_point_idc[op_num];
                        if idc == 0
                            || (((idc >> (*cm).temporal_layer_id) & 1) != 0
                                && ((idc >> ((*cm).spatial_layer_id + 8)) & 1) != 0)
                        {
                            wb.write_unsigned_literal(
                                (*cm).buffer_removal_times[op_num],
                                seq_params.decoder_model_info.buffer_removal_time_length,
                            );
                            (*cm).buffer_removal_times[op_num] =
                                (*cm).buffer_removal_times[op_num].wrapping_add(1);
                            if (*cm).buffer_removal_times[op_num] == 0 {
                                aom_internal_error(
                                    (*cm).error,
                                    AOM_CODEC_UNSUP_BITSTREAM,
                                    c"buffer_removal_time overflowed".as_ptr(),
                                );
                            }
                        }
                    }
                }
            }
        }

        let ft = u32::from((*current_frame).frame_type);
        if (ft == KEY_FRAME && (*cm).show_frame == 0) || ft == INTER_FRAME || ft == INTRA_ONLY_FRAME
        {
            wb.write_literal((*current_frame).refresh_frame_flags, REF_FRAMES as i32);
        }
        if (frame_is_intra_only(cm) == 0 || (*current_frame).refresh_frame_flags != 0xff)
            && features.error_resilient_mode
            && seq_params.order_hint_info.enable_order_hint != 0
        {
            for ref_idx in 0..(REF_FRAMES as usize) {
                wb.write_literal(
                    (*(*cm).ref_frame_map[ref_idx]).order_hint as i32,
                    seq_params.order_hint_info.order_hint_bits_minus_1 + 1,
                );
            }
        }

        let resize_scaled = av1_resize_scaled(cm) != 0;
        let superres_scaled = av1_superres_scaled(cm) != 0;

        if ft == KEY_FRAME || ft == INTRA_ONLY_FRAME {
            if let Err(msg) = core_impl::write_frame_size(
                seq_params,
                (*cm).superres_upscaled_width,
                (*cm).superres_upscaled_height,
                (*cm).superres_scale_denominator,
                resize_scaled,
                (*cm).render_width,
                (*cm).render_height,
                frame_size_override_flag,
                &mut wb,
            ) {
                aom_internal_error((*cm).error, AOM_CODEC_UNSUP_BITSTREAM, msg.as_ptr());
            }
            c_assert!(
                !superres_scaled || !features.allow_intrabc,
                c"!av1_superres_scaled(cm) || !features->allow_intrabc",
                c"upstream/aom/av1/encoder/bitstream.c",
                3064,
                c"write_uncompressed_header_obu"
            );
            if features.allow_screen_content_tools && !superres_scaled {
                wb.write_bit(i32::from(features.allow_intrabc));
            }
        } else if ft == INTER_FRAME || frame_is_sframe(cm) != 0 {
            if (*current_frame).frame_refs_short_signaling != 0 {
                (*current_frame).frame_refs_short_signaling = check_frame_refs_short_signaling(
                    cm,
                    (*cpi).sf.rt_sf.enable_ref_short_signaling,
                );
            }
            if seq_params.order_hint_info.enable_order_hint != 0 {
                wb.write_bit((*current_frame).frame_refs_short_signaling);
            }
            if (*current_frame).frame_refs_short_signaling != 0 {
                wb.write_literal(
                    get_ref_frame_map_idx(cm, LAST_FRAME as MV_REFERENCE_FRAME),
                    REF_FRAMES_LOG2,
                );
                wb.write_literal(
                    get_ref_frame_map_idx(cm, GOLDEN_FRAME as MV_REFERENCE_FRAME),
                    REF_FRAMES_LOG2,
                );
            }
            let rtc_ref = &(*(*cpi).ppi).rtc_ref;
            let mut first_ref_map_idx = INVALID_IDX;
            if rtc_ref.set_ref_frame_config != 0 {
                for rf in (LAST_FRAME as i32)..=(ALTREF_FRAME as i32) {
                    if rtc_ref.reference[(rf - 1) as usize] == 1 {
                        first_ref_map_idx = rtc_ref.ref_idx[(rf - 1) as usize];
                        break;
                    }
                }
            }
            for rf in (LAST_FRAME as i32)..=(ALTREF_FRAME as i32) {
                let ref_frame = rf as MV_REFERENCE_FRAME;
                let ref_map_idx = get_ref_frame_map_idx(cm, ref_frame);
                c_assert!(
                    ref_map_idx != INVALID_IDX,
                    c"get_ref_frame_map_idx(cm, ref_frame) != INVALID_IDX",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    3122,
                    c"write_uncompressed_header_obu"
                );
                if (*current_frame).frame_refs_short_signaling == 0 {
                    let map_idx = if rtc_ref.set_ref_frame_config != 0
                        && first_ref_map_idx != INVALID_IDX
                        && (*cpi).svc.number_spatial_layers == 1
                        && seq_params.order_hint_info.enable_order_hint == 0
                    {
                        if rtc_ref.reference[(rf - 1) as usize] != 0 {
                            ref_map_idx
                        } else {
                            first_ref_map_idx
                        }
                    } else {
                        ref_map_idx
                    };
                    wb.write_literal(map_idx, REF_FRAMES_LOG2);
                }
                if seq_params.frame_id_numbers_present_flag != 0 {
                    let frame_id_len = seq_params.frame_id_length;
                    let diff_len = seq_params.delta_frame_id_length;
                    let delta_frame_id_minus_1 = ((*cm).current_frame_id
                        - (*cm).ref_frame_id[ref_map_idx as usize]
                        + (1 << frame_id_len))
                        % (1 << frame_id_len)
                        - 1;
                    if delta_frame_id_minus_1 < 0 || delta_frame_id_minus_1 >= (1 << diff_len) {
                        aom_internal_error(
                            (*cm).error,
                            AOM_CODEC_ERROR,
                            c"Invalid delta_frame_id_minus_1".as_ptr(),
                        );
                    }
                    wb.write_literal(delta_frame_id_minus_1, diff_len);
                }
            }

            if !features.error_resilient_mode && frame_size_override_flag {
                let mut found = false;
                for rf in (LAST_FRAME as i32)..=(ALTREF_FRAME as i32) {
                    let cfg = get_ref_frame_yv12_buf(cm, rf as MV_REFERENCE_FRAME);
                    if !cfg.is_null() {
                        found = (*cm).superres_upscaled_width
                            == (*cfg).c2rust_unnamed_1.c2rust_unnamed.y_crop_width
                            && (*cm).superres_upscaled_height
                                == (*cfg).c2rust_unnamed_2.c2rust_unnamed.y_crop_height
                            && (*cm).render_width == (*cfg).render_width
                            && (*cm).render_height == (*cfg).render_height;
                    }
                    wb.write_bit(i32::from(found));
                    if found {
                        core_impl::write_superres_scale(
                            seq_params.enable_superres,
                            (*cm).superres_scale_denominator,
                            &mut wb,
                        );
                        break;
                    }
                }
                if !found {
                    if let Err(msg) = core_impl::write_frame_size(
                        seq_params,
                        (*cm).superres_upscaled_width,
                        (*cm).superres_upscaled_height,
                        (*cm).superres_scale_denominator,
                        resize_scaled,
                        (*cm).render_width,
                        (*cm).render_height,
                        true,
                        &mut wb,
                    ) {
                        aom_internal_error((*cm).error, AOM_CODEC_UNSUP_BITSTREAM, msg.as_ptr());
                    }
                }
            } else if let Err(msg) = core_impl::write_frame_size(
                seq_params,
                (*cm).superres_upscaled_width,
                (*cm).superres_upscaled_height,
                (*cm).superres_scale_denominator,
                resize_scaled,
                (*cm).render_width,
                (*cm).render_height,
                frame_size_override_flag,
                &mut wb,
            ) {
                aom_internal_error((*cm).error, AOM_CODEC_UNSUP_BITSTREAM, msg.as_ptr());
            }

            if !features.cur_frame_force_integer_mv {
                wb.write_bit(i32::from(features.allow_high_precision_mv));
            }
            core_impl::write_frame_interp_filter(features.interp_filter, &mut wb);
            wb.write_bit(i32::from(features.switchable_motion_mode));
            if frame_might_allow_ref_frame_mvs(cm) != 0 {
                wb.write_bit(i32::from(features.allow_ref_frame_mvs));
            } else {
                c_assert!(
                    !features.allow_ref_frame_mvs,
                    c"features->allow_ref_frame_mvs == 0",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    3171,
                    c"write_uncompressed_header_obu"
                );
            }
        }

        let might_bwd_adapt =
            seq_params.reduced_still_picture_hdr == 0 && !features.disable_cdf_update;
        if (*cm).tiles.large_scale != 0 {
            c_assert!(
                u32::from(features.refresh_frame_context) == REFRESH_FRAME_CONTEXT_DISABLED,
                c"features->refresh_frame_context == REFRESH_FRAME_CONTEXT_DISABLED",
                c"upstream/aom/av1/encoder/bitstream.c",
                3179,
                c"write_uncompressed_header_obu"
            );
        }
        if might_bwd_adapt {
            wb.write_bit(i32::from(
                u32::from(features.refresh_frame_context) == REFRESH_FRAME_CONTEXT_DISABLED,
            ));
        }

        saved_bit_offset = Some(core_impl::write_tile_info(
            (*cm).mi_params.mi_cols,
            (*cm).mi_params.mi_rows,
            seq_params.mib_size_log2,
            &(*cm).tiles,
            &mut wb,
        ));
        let num_planes = av1_num_planes(cm);
        core_impl::encode_quantization(
            quant_params,
            num_planes,
            seq_params.separate_uv_delta_q != 0,
            &mut wb,
        );
        core_impl::encode_segmentation(&(*cm).seg, features.primary_ref_frame, &mut wb);

        let delta_q_info = &(*cm).delta_q_info;
        if delta_q_info.delta_q_present_flag != 0 {
            c_assert!(
                quant_params.base_qindex > 0,
                c"quant_params->base_qindex > 0",
                c"upstream/aom/av1/encoder/bitstream.c",
                3192,
                c"write_uncompressed_header_obu"
            );
        }
        if quant_params.base_qindex > 0 {
            wb.write_bit(delta_q_info.delta_q_present_flag);
            if delta_q_info.delta_q_present_flag != 0 {
                wb.write_literal(get_msb(delta_q_info.delta_q_res as u32), 2);
                (*xd).current_base_qindex = quant_params.base_qindex;
                if features.allow_intrabc {
                    c_assert!(
                        delta_q_info.delta_lf_present_flag == 0,
                        c"delta_q_info->delta_lf_present_flag == 0",
                        c"upstream/aom/av1/encoder/bitstream.c",
                        3199,
                        c"write_uncompressed_header_obu"
                    );
                } else {
                    wb.write_bit(delta_q_info.delta_lf_present_flag);
                }
                if delta_q_info.delta_lf_present_flag != 0 {
                    wb.write_literal(get_msb(delta_q_info.delta_lf_res as u32), 2);
                    wb.write_bit(delta_q_info.delta_lf_multi);
                    av1_reset_loop_filter_delta(xd, num_planes);
                }
            }
        }

        if features.all_lossless {
            c_assert!(
                !superres_scaled,
                c"!av1_superres_scaled(cm)",
                c"upstream/aom/av1/encoder/bitstream.c",
                3211,
                c"write_uncompressed_header_obu"
            );
        } else {
            if !features.coded_lossless {
                let mut last_ref_deltas = [0i8; 8];
                let mut last_mode_deltas = [0i8; 2];
                let buf = get_primary_ref_frame_buf(cm);
                if buf.is_null() {
                    av1_set_default_ref_deltas(last_ref_deltas.as_mut_ptr());
                    av1_set_default_mode_deltas(last_mode_deltas.as_mut_ptr());
                } else {
                    last_ref_deltas = (*buf).ref_deltas;
                    last_mode_deltas = (*buf).mode_deltas;
                }
                core_impl::encode_loopfilter(
                    &(*cm).lf,
                    features.coded_lossless,
                    features.allow_intrabc,
                    num_planes,
                    &last_ref_deltas,
                    &last_mode_deltas,
                    &mut wb,
                );
                core_impl::encode_cdef(
                    &(*cm).cdef_info,
                    features.coded_lossless,
                    seq_params.enable_cdef,
                    features.allow_intrabc,
                    num_planes,
                    &mut wb,
                );
            }
            let rst_types = [
                (*cm).rst_info[0].frame_restoration_type,
                (*cm).rst_info[1].frame_restoration_type,
                (*cm).rst_info[2].frame_restoration_type,
            ];
            let rst_unit_sizes = [
                (*cm).rst_info[0].restoration_unit_size,
                (*cm).rst_info[1].restoration_unit_size,
                (*cm).rst_info[2].restoration_unit_size,
            ];
            core_impl::encode_restoration_mode(
                features.all_lossless,
                seq_params.enable_restoration,
                features.allow_intrabc,
                seq_params.sb_size,
                seq_params.subsampling_x,
                seq_params.subsampling_y,
                num_planes as usize,
                &rst_types,
                &rst_unit_sizes,
                &mut wb,
            );
        }

        if features.coded_lossless {
            c_assert!(
                u32::from(features.tx_mode) == ONLY_4X4,
                c"features->tx_mode == ONLY_4X4",
                c"upstream/aom/av1/encoder/bitstream.c",
                3222,
                c"write_uncompressed_header_obu"
            );
        } else {
            wb.write_bit(i32::from(u32::from(features.tx_mode) == TX_MODE_SELECT));
        }
        if frame_is_intra_only(cm) == 0 {
            wb.write_bit(i32::from(
                u32::from((*current_frame).reference_mode) == REFERENCE_MODE_SELECT,
            ));
        }
        if (*current_frame).skip_mode_info.skip_mode_allowed != 0 {
            wb.write_bit((*current_frame).skip_mode_info.skip_mode_flag);
        }
        if frame_might_allow_warped_motion(cm) != 0 {
            wb.write_bit(i32::from(features.allow_warped_motion));
        } else {
            c_assert!(
                !features.allow_warped_motion,
                c"!features->allow_warped_motion",
                c"upstream/aom/av1/encoder/bitstream.c",
                3239,
                c"write_uncompressed_header_obu"
            );
        }
        wb.write_bit(i32::from(features.reduced_tx_set_used));
        if frame_is_intra_only(cm) == 0 {
            let prev = (*cm).prev_frame;
            for frame in (LAST_FRAME as usize)..=(ALTREF_FRAME as usize) {
                let ref_params = if !prev.is_null() {
                    &(*prev).global_motion[frame]
                } else {
                    &default_warp_params
                };
                core_impl::write_global_motion_params(
                    &(*cm).global_motion[frame],
                    ref_params,
                    &mut wb,
                    features.allow_high_precision_mv,
                );
            }
        }
        if seq_params.film_grain_params_present != 0
            && ((*cm).show_frame != 0 || (*cm).showable_frame != 0)
        {
            let pars = &(*(*cm).cur_frame).film_grain_params;
            let (matched_ref, ref_idx) = if pars.apply_grain != 0 && pars.update_parameters == 0 {
                core_impl::find_film_grain_ref_idx(
                    pars,
                    ((LAST_FRAME as i32)..(REF_FRAMES as i32)).map(|ref_frame| {
                        let idx = get_ref_frame_map_idx(cm, ref_frame as MV_REFERENCE_FRAME);
                        c_assert!(
                            idx != INVALID_IDX,
                            c"ref_idx != INVALID_IDX",
                            c"upstream/aom/av1/encoder/bitstream.c",
                            2556,
                            c"write_film_grain_params"
                        );
                        let buf = (*cm).ref_frame_map[idx as usize];
                        (
                            idx,
                            (*buf).film_grain_params_present != 0,
                            &(*buf).film_grain_params,
                        )
                    }),
                )
            } else {
                (false, 0)
            };
            core_impl::write_film_grain_params_body(
                pars,
                (*current_frame).frame_type,
                seq_params,
                matched_ref,
                ref_idx,
                &mut wb,
            );
        }
        if (*cm).tiles.large_scale != 0 {
            saved_bit_offset = Some(core_impl::write_ext_tile_info(&(*cm).tiles, &mut wb));
        }
    }

    if append_trailing_bits {
        wb.add_trailing_bits();
    }
    let bytes = wb.bytes_written();
    if bytes > 0 {
        core::ptr::copy_nonoverlapping(scratch.as_ptr().cast::<u8>(), dst, bytes as usize);
    }
    if let Some(off) = saved_bit_offset {
        saved_wb.write(aom_write_bit_buffer {
            bit_buffer: dst,
            bit_offset: off,
        });
    }
    bytes
}

// SAFETY: caller guarantees `level_params` and `frame_header_count` are valid and
// `dst` has at least 2 writable (possibly uninitialized) bytes.
pub unsafe extern "C-unwind" fn av1_write_obu_header(
    level_params: *mut AV1LevelParams,
    frame_header_count: *mut i32,
    obu_type: OBU_TYPE,
    has_nonzero_operating_point_idc: bool,
    is_layer_specific_obu: bool,
    obu_extension: i32,
    dst: *mut u8,
) -> u32 {
    let dst_slice = core::slice::from_raw_parts_mut(dst.cast::<MaybeUninit<u8>>(), 2);
    core_impl::write_obu_header(
        (*level_params).keep_level_stats,
        &mut *frame_header_count,
        obu_type,
        has_nonzero_operating_point_idc,
        is_layer_specific_obu,
        obu_extension,
        dst_slice,
    )
}

// SAFETY: caller guarantees when `dest` is non-null, it points to at least
// `dest_size` writable (possibly uninitialized) bytes.
pub unsafe extern "C-unwind" fn av1_write_uleb_obu_size(
    obu_payload_size: usize,
    dest: *mut u8,
    dest_size: usize,
) -> i32 {
    if dest.is_null() {
        return AOM_CODEC_ERROR as i32;
    }
    let dest_slice = core::slice::from_raw_parts_mut(dest.cast::<MaybeUninit<u8>>(), dest_size);
    if core_impl::write_uleb_obu_size_exact(obu_payload_size, dest_slice) {
        AOM_CODEC_OK as i32
    } else {
        AOM_CODEC_ERROR as i32
    }
}

// SAFETY: caller guarantees `seq_params` points to a valid `SequenceHeader` and
// `dst` has enough writable bytes (`>= bytes_written`) for the sequence header OBU.
pub unsafe extern "C-unwind" fn av1_write_sequence_header_obu(
    seq_params: *const SequenceHeader,
    dst: *mut u8,
    _dst_size: usize,
) -> u32 {
    let mut scratch = [MaybeUninit::<u8>::uninit(); HDR_SCRATCH_BYTES];
    let mut wb = core_impl::BitWriter::new(&mut scratch);
    let size = core_impl::write_sequence_header_obu(&*seq_params, &mut wb);
    if size > 0 {
        core::ptr::copy_nonoverlapping(scratch.as_ptr().cast::<u8>(), dst, size as usize);
    }
    size
}

// SAFETY: caller guarantees `cpi`, `xd`, and `pack_bs_params` point to valid encoder
// and tile-group header buffers with sufficient writable capacity at `tile_data_curr`.
pub unsafe extern "C-unwind" fn av1_write_obu_tg_tile_headers(
    cpi: *mut AV1_COMP,
    xd: *mut MACROBLOCKD,
    pack_bs_params: *mut PackBSParams,
    tile_idx: i32,
) {
    let cm = &raw const (*cpi).common;
    let tiles = &(*cm).tiles;
    let tg_size = (tiles.rows * tiles.cols + (*cpi).num_tg - 1) / (*cpi).num_tg;
    let obu_type = if (*cpi).num_tg == 1 {
        OBU_FRAME
    } else {
        OBU_TILE_GROUP
    };
    let mut hdr_size = av1_write_obu_header(
        &raw mut (*(*cpi).ppi).level_params,
        &raw mut (*cpi).frame_header_count,
        obu_type,
        (*(*cm).seq_params).has_nonzero_operating_point_idc,
        true,
        i32::from((*pack_bs_params).obu_extn_header),
        (*pack_bs_params).tile_data_curr,
    ) as i32;
    (*pack_bs_params).obu_header_size = hdr_size as u32;
    if (*cpi).num_tg == 1 {
        hdr_size += write_frame_header_obu(
            cpi,
            xd,
            (*pack_bs_params).saved_wb,
            (*pack_bs_params).tile_data_curr.offset(hdr_size as isize),
            false,
        ) as i32;
    }
    let mut tg_scratch = [MaybeUninit::<u8>::uninit(); 16];
    let mut tg_wb = core_impl::BitWriter::new(&mut tg_scratch);
    let end_tile = (tile_idx + tg_size - 1).min(tiles.cols * tiles.rows - 1);
    let tg_hdr_bytes = core_impl::write_tile_group_header(
        tile_idx,
        end_tile,
        tiles.log2_rows + tiles.log2_cols,
        i32::from((*cpi).num_tg > 1),
        &mut tg_wb,
    );
    if tg_hdr_bytes > 0 {
        core::ptr::copy_nonoverlapping(
            tg_scratch.as_ptr().cast::<u8>(),
            (*pack_bs_params).tile_data_curr.offset(hdr_size as isize),
            tg_hdr_bytes as usize,
        );
    }
    hdr_size += tg_hdr_bytes as i32;
    (*pack_bs_params).curr_tg_hdr_size = hdr_size;
    *(*pack_bs_params).total_size = (*(*pack_bs_params).total_size).wrapping_add(hdr_size as u32);
}

// SAFETY: caller guarantees `cpi` is valid for concurrent read access across tile
// workers, `td` and `pack_bs_params` (including its output slice `dst[..tile_buf_size]`)
// are exclusively owned by this worker thread.
pub unsafe extern "C-unwind" fn av1_pack_tile_info(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    pack_bs_params: *mut PackBSParams,
) {
    let mut mode_bc = aom_writer {
        pos: 0,
        buffer: core::ptr::null_mut(),
        size: 0,
        ec: od_ec_enc::default(),
        allow_update_cdf: 0,
    };
    let cm = &raw const (*cpi).common;
    let tile_row = (*pack_bs_params).tile_row;
    let tile_col = (*pack_bs_params).tile_col;
    let total_size = (*pack_bs_params).total_size;
    let mut tile_info = TileInfo {
        mi_row_start: 0,
        mi_row_end: 0,
        mi_col_start: 0,
        mi_col_end: 0,
        tile_row: 0,
        tile_col: 0,
    };
    av1_tile_set_col(&raw mut tile_info, cm, tile_col);
    av1_tile_set_row(&raw mut tile_info, cm, tile_row);
    mode_bc.allow_update_cdf = u8::from(!(*cm).features.disable_cdf_update);
    let num_planes = av1_num_planes(cm);
    av1_reset_loop_restoration(&raw mut (*td).mb.e_mbd, num_planes);

    (*pack_bs_params).buf.data = (*pack_bs_params).dst.offset(*total_size as isize);
    if (*pack_bs_params).is_last_tile_in_tg == 0 {
        *total_size = (*total_size).wrapping_add(4);
    }
    if (*pack_bs_params).tile_buf_size <= *total_size as usize {
        aom_internal_error(
            (*td).mb.e_mbd.error_info,
            AOM_CODEC_ERROR,
            c"Error writing modes".as_ptr(),
        );
    }
    aom_start_encode(
        &mut mode_bc,
        (*pack_bs_params).dst.offset(*total_size as isize),
        (*pack_bs_params)
            .tile_buf_size
            .wrapping_sub(*total_size as usize),
    );
    write_modes(
        cpi,
        td,
        &raw const tile_info,
        &raw mut mode_bc,
        tile_row,
        tile_col,
    );
    if aom_stop_encode(&raw mut mode_bc) < 0 {
        aom_internal_error(
            (*td).mb.e_mbd.error_info,
            AOM_CODEC_ERROR,
            c"Error writing modes".as_ptr(),
        );
    }
    let tile_size = mode_bc.pos;
    c_assert!(
        tile_size >= 1,
        c"tile_size >= AV1_MIN_TILE_SIZE_BYTES",
        c"upstream/aom/av1/encoder/bitstream.c",
        3896,
        c"av1_pack_tile_info"
    );
    (*pack_bs_params).buf.size = tile_size as usize;
    if (*pack_bs_params).is_last_tile_in_tg == 0 {
        let hdr = core::slice::from_raw_parts_mut(
            (*pack_bs_params).buf.data.cast::<MaybeUninit<u8>>(),
            4,
        );
        core_impl::put_le32_uninit(
            hdr,
            tile_size.wrapping_sub(AV1_MIN_TILE_SIZE_BYTES as u32) as i32,
        );
    }
}

// SAFETY: caller guarantees `cpi`, `fh_info`, `saved_wb`, and output pointers are
// valid, and `curr_tg_start` has enough capacity for the shifted tile-group OBU
// (plus redundant frame header when `*is_first_tg == 0 && error_resilient_mode`).
pub unsafe extern "C-unwind" fn av1_write_last_tile_info(
    cpi: *mut AV1_COMP,
    fh_info: *const FrameHeaderInfo,
    saved_wb: *mut aom_write_bit_buffer,
    curr_tg_data_size: *mut usize,
    curr_tg_start: *mut u8,
    total_size: *mut u32,
    tile_data_start: *mut *mut u8,
    largest_tile_id: *mut i32,
    is_first_tg: *mut i32,
    obu_header_size: u32,
    obu_extn_header: u8,
) {
    let hdr_sz = obu_header_size as usize;
    let obu_payload_size = (*curr_tg_data_size).wrapping_sub(hdr_sz);
    let length_field_size =
        crate::aom::aom_integer::aom_uleb_size_in_bytes(obu_payload_size as u64);
    let move_len = hdr_sz + length_field_size + obu_payload_size;
    let tg_slice =
        core::slice::from_raw_parts_mut(curr_tg_start.cast::<MaybeUninit<u8>>(), move_len);
    tg_slice.copy_within(
        hdr_sz..hdr_sz + obu_payload_size,
        hdr_sz + length_field_size,
    );
    if core_impl::write_uleb_obu_size_short(
        obu_payload_size,
        &mut tg_slice[hdr_sz..hdr_sz + length_field_size],
    )
    .is_none()
    {
        aom_internal_error(
            (*cpi).common.error,
            AOM_CODEC_ERROR,
            c"av1_write_last_tile_info: output buffer full".as_ptr(),
        );
    }
    *curr_tg_data_size = (*curr_tg_data_size).wrapping_add(length_field_size);
    *total_size = (*total_size).wrapping_add(length_field_size as u32);
    *tile_data_start = (*tile_data_start).add(length_field_size);
    if (*cpi).num_tg == 1 {
        (*saved_wb).bit_buffer = (*saved_wb).bit_buffer.add(length_field_size);
    }
    if *is_first_tg == 0 && (*cpi).common.features.error_resilient_mode {
        let fh_len = (*fh_info).total_length;
        let data_sz = *curr_tg_data_size;
        core::ptr::copy(curr_tg_start, curr_tg_start.add(fh_len), data_sz);
        core::ptr::copy_nonoverlapping((*fh_info).frame_header, curr_tg_start, fh_len);
        *largest_tile_id = 0;
        av1_write_obu_header(
            &raw mut (*(*cpi).ppi).level_params,
            &raw mut (*cpi).frame_header_count,
            OBU_REDUNDANT_FRAME_HEADER,
            (*(*cpi).common.seq_params).has_nonzero_operating_point_idc,
            true,
            i32::from(obu_extn_header),
            curr_tg_start.add((*fh_info).obu_header_byte_offset),
        );
        *curr_tg_data_size = data_sz.wrapping_add(fh_len);
        *total_size = (*total_size).wrapping_add(fh_len as u32);
    }
    *is_first_tg = 0;
}

// SAFETY: caller guarantees `td` points to an exclusively owned `ThreadData`.
pub unsafe extern "C-unwind" fn av1_reset_pack_bs_thread_data(td: *mut ThreadData) {
    (*td).coefficient_size = 0;
    (*td).max_mv_magnitude = 0;
    (*td).interp_filter_selected = [0; 4];
}

// SAFETY: caller guarantees `cpi` is valid for main-thread accumulation after tile
// workers finish and `td` points to a valid `ThreadData`.
pub unsafe extern "C-unwind" fn av1_accumulate_pack_bs_thread_data(
    cpi: *mut AV1_COMP,
    td: *const ThreadData,
) {
    (*cpi).rc.coefficient_size += (*td).coefficient_size;
    if (*cpi).sf.mv_sf.auto_mv_step_size != 0 && (*cpi).do_frame_data_update {
        (*cpi).mv_search_params.max_mv_magnitude = (*cpi)
            .mv_search_params
            .max_mv_magnitude
            .max((*td).max_mv_magnitude);
    }
    let cur_frame = (*cpi).common.cur_frame;
    for filter in (EIGHTTAP_REGULAR as usize)..(SWITCHABLE as usize) {
        (*cur_frame).interp_filter_selected[filter] += (*td).interp_filter_selected[filter];
    }
}

// SAFETY: caller guarantees `cpi`, `dst[..dst_size]`, `saved_wb`, and `largest_tile_id`
// are valid for packing large-scale tile OBUs.
unsafe fn pack_large_scale_tiles_in_tg_obus(
    cpi: *mut AV1_COMP,
    dst: *mut u8,
    dst_size: usize,
    saved_wb: *mut aom_write_bit_buffer,
    obu_extension_header: u8,
    largest_tile_id: *mut i32,
) -> u32 {
    let cm = &raw mut (*cpi).common;
    let tiles = &(*cm).tiles;
    let have_tiles = tiles.cols * tiles.rows > 1;
    let tg_hdr_size = av1_write_obu_header(
        &raw mut (*(*cpi).ppi).level_params,
        &raw mut (*cpi).frame_header_count,
        OBU_FRAME,
        (*(*cm).seq_params).has_nonzero_operating_point_idc,
        true,
        i32::from(obu_extension_header),
        dst,
    );
    let frame_header_size = write_frame_header_obu(
        cpi,
        &raw mut (*cpi).td.mb.e_mbd,
        saved_wb,
        dst.add(tg_hdr_size as usize),
        false,
    );
    let data = dst.add((tg_hdr_size + frame_header_size) as usize);
    let mut total_size = frame_header_size;
    let mut max_tile_size = 0u32;
    let mut max_tile_col_size = 0u32;

    let mut tile_buffers = [[TileBufferEnc {
        data: core::ptr::null_mut(),
        size: 0,
    }; 64]; 64];
    let tile_cols = tiles.cols;
    let tile_rows = tiles.rows;
    av1_reset_pack_bs_thread_data(&raw mut (*cpi).td);

    for tile_col in 0..tile_cols {
        let mut tile_info = TileInfo {
            mi_row_start: 0,
            mi_row_end: 0,
            mi_col_start: 0,
            mi_col_end: 0,
            tile_row: 0,
            tile_col: 0,
        };
        let is_last_col = tile_col == tile_cols - 1;
        let col_offset = total_size;
        av1_tile_set_col(&raw mut tile_info, cm, tile_col);
        if !is_last_col {
            total_size = total_size.wrapping_add(4);
        }
        for tile_row in 0..tile_rows {
            let data_offset: u32 = if have_tiles { 4 } else { 0 };
            let tile_idx = tile_row * tile_cols + tile_col;
            let this_tile = (*cpi).tile_data.offset(tile_idx as isize);
            av1_tile_set_row(&raw mut tile_info, cm, tile_row);
            let mut mode_bc = aom_writer {
                pos: 0,
                buffer: core::ptr::null_mut(),
                size: 0,
                ec: od_ec_enc::default(),
                allow_update_cdf: 0,
            };
            if (total_size as usize) > dst_size
                || (tg_hdr_size as usize) > dst_size.wrapping_sub(total_size as usize)
                || (data_offset as usize)
                    >= dst_size
                        .wrapping_sub(total_size as usize)
                        .wrapping_sub(tg_hdr_size as usize)
            {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_ERROR,
                    c"Error writing modes".as_ptr(),
                );
            }
            let buf_data = dst.add(total_size as usize).add(tg_hdr_size as usize);
            tile_buffers[tile_row as usize][tile_col as usize].data = buf_data;
            if total_size > u32::MAX.wrapping_sub(data_offset) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_ERROR,
                    c"Error writing modes".as_ptr(),
                );
            }
            total_size = total_size.wrapping_add(data_offset);
            (*cpi).td.mb.e_mbd.tile_ctx = &raw mut (*this_tile).tctx;
            mode_bc.allow_update_cdf =
                u8::from(tiles.large_scale == 0 && !(*cm).features.disable_cdf_update);
            aom_start_encode(
                &mut mode_bc,
                buf_data.add(data_offset as usize),
                dst_size
                    .wrapping_sub(total_size as usize)
                    .wrapping_sub(tg_hdr_size as usize)
                    .wrapping_sub(data_offset as usize),
            );
            write_modes(
                cpi,
                &raw mut (*cpi).td,
                &raw const tile_info,
                &raw mut mode_bc,
                tile_row,
                tile_col,
            );
            if aom_stop_encode(&raw mut mode_bc) < 0 {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_ERROR,
                    c"Error writing modes".as_ptr(),
                );
            }
            let mut tile_size = mode_bc.pos;
            tile_buffers[tile_row as usize][tile_col as usize].size = tile_size as usize;
            if tile_size > max_tile_size {
                max_tile_size = tile_size;
                *largest_tile_id = tile_cols * tile_row + tile_col;
            }
            if have_tiles {
                let mut tile_header = tile_size.wrapping_sub(AV1_MIN_TILE_SIZE_BYTES as u32);
                let tile_copy_mode = (tiles.width.max(tiles.height) << MI_SIZE_LOG2) <= 256;
                if u32::from((*cm).current_frame.frame_type) != KEY_FRAME && tile_copy_mode {
                    let cur_payload =
                        core::slice::from_raw_parts(buf_data.add(4), tile_size as usize);
                    let prev_hdr = if tile_row > 0 {
                        let prev_data =
                            tile_buffers[(tile_row - 1) as usize][tile_col as usize].data;
                        core_impl::get_le32(core::slice::from_raw_parts(prev_data, 4))
                    } else {
                        0
                    };
                    let identical_tile_offset = core_impl::find_identical_tile_row_offset(
                        tile_row as usize,
                        cur_payload,
                        prev_hdr,
                        |cand_row| {
                            let cand = tile_buffers[cand_row][tile_col as usize];
                            if cand.size != cur_payload.len() {
                                return None;
                            }
                            Some(core::slice::from_raw_parts(cand.data.add(4), cand.size))
                        },
                    );
                    if identical_tile_offset > 0 {
                        tile_size = 0;
                        tile_header = ((identical_tile_offset | 0x80) as u32) << 24;
                    }
                }
                core_impl::put_le32_uninit(
                    core::slice::from_raw_parts_mut(buf_data.cast::<MaybeUninit<u8>>(), 4),
                    tile_header as i32,
                );
            }
            total_size = total_size.wrapping_add(tile_size);
        }
        if !is_last_col {
            let col_size = total_size.wrapping_sub(col_offset).wrapping_sub(4);
            let col_hdr = core::slice::from_raw_parts_mut(
                dst.add(col_offset as usize)
                    .add(tg_hdr_size as usize)
                    .cast::<MaybeUninit<u8>>(),
                4,
            );
            core_impl::put_le32_uninit(col_hdr, col_size as i32);
            max_tile_col_size = max_tile_col_size.max(col_size);
        }
    }
    av1_accumulate_pack_bs_thread_data(cpi, &raw const (*cpi).td);

    let mut tile_size_bytes = 0i32;
    let mut tile_col_size_bytes = 0i32;
    if have_tiles {
        let tile_data_len = total_size.wrapping_sub(frame_header_size) as usize;
        let data_slice = core::slice::from_raw_parts_mut(data, tile_data_len);
        let (remuxed_len, tsb, tcsb) = core_impl::remux_tiles(
            true,
            tiles.cols as usize,
            tiles.rows as usize,
            data_slice,
            max_tile_size,
            max_tile_col_size,
        );
        tile_size_bytes = tsb;
        tile_col_size_bytes = tcsb;
        total_size = (remuxed_len as u32).wrapping_add(frame_header_size);
    }
    total_size = total_size.wrapping_add(tg_hdr_size);
    let obu_payload_size = total_size.wrapping_sub(tg_hdr_size) as usize;
    let length_field_size =
        crate::aom::aom_integer::aom_uleb_size_in_bytes(obu_payload_size as u64);
    let hdr_sz = tg_hdr_size as usize;
    let move_slice = core::slice::from_raw_parts_mut(
        dst.cast::<MaybeUninit<u8>>(),
        hdr_sz + length_field_size + obu_payload_size,
    );
    move_slice.copy_within(
        hdr_sz..hdr_sz + obu_payload_size,
        hdr_sz + length_field_size,
    );
    if core_impl::write_uleb_obu_size_short(
        obu_payload_size,
        &mut move_slice[hdr_sz..hdr_sz + length_field_size],
    )
    .is_none()
    {
        c_assert!(
            false,
            c"0",
            c"upstream/aom/av1/encoder/bitstream.c",
            3674,
            c"write_large_scale_tile_obu_size"
        );
    }
    total_size = total_size.wrapping_add(length_field_size as u32);
    (*saved_wb).bit_buffer = (*saved_wb).bit_buffer.add(length_field_size);
    if have_tiles {
        c_assert!(
            (1..=4).contains(&tile_col_size_bytes),
            c"tile_col_size_bytes >= 1 && tile_col_size_bytes <= 4",
            c"upstream/aom/av1/encoder/bitstream.c",
            3681,
            c"write_large_scale_tile_obu_size"
        );
        aom_wb_overwrite_literal(saved_wb, tile_col_size_bytes - 1, 2);
        c_assert!(
            (1..=4).contains(&tile_size_bytes),
            c"tile_size_bytes >= 1 && tile_size_bytes <= 4",
            c"upstream/aom/av1/encoder/bitstream.c",
            3684,
            c"write_large_scale_tile_obu_size"
        );
        aom_wb_overwrite_literal(saved_wb, tile_size_bytes - 1, 2);
    }
    total_size
}

// SAFETY: caller guarantees `cpi`, `dst[..dst_size]`, `saved_wb`, `fh_info`, and
// `largest_tile_id` are valid for packing tile-group OBUs.
unsafe fn pack_tiles_in_tg_obus(
    cpi: *mut AV1_COMP,
    dst: *mut u8,
    dst_size: usize,
    saved_wb: *mut aom_write_bit_buffer,
    obu_extension_header: u8,
    fh_info: *const FrameHeaderInfo,
    largest_tile_id: *mut i32,
) -> u32 {
    let tiles = &(*cpi).common.tiles;
    let tile_cols = tiles.cols;
    let tile_rows = tiles.rows;
    let num_tiles = tile_rows * tile_cols;
    // Read only `abs_sum_level` via raw field projection: `TileDataEnc.inter_mode_rd_models`
    // may remain uninitialized when `use_nonrd_pick_mode != 0`.
    let tile_count = num_tiles.max(0) as usize;
    let tile_abs_sums = (0..tile_count).map(|i| {
        let td = (*cpi).tile_data.add(i);
        *(&raw const (*td).abs_sum_level)
    });
    let num_workers = core_impl::calc_pack_bs_mt_workers(
        tile_abs_sums,
        num_tiles,
        (*cpi).mt_info.num_mod_workers[MOD_PACK_BS as usize],
        (*cpi).mt_info.pack_bs_mt_enabled,
    );

    let mut total_size = 0u32;
    let mut max_tile_size = 0u32;
    let mut obu_header_size = 0u32;
    let mut tile_data_start = dst;

    if num_workers > 1 {
        av1_write_tile_obu_mt(
            cpi,
            dst,
            dst_size,
            &raw mut total_size,
            saved_wb,
            obu_extension_header,
            fh_info,
            largest_tile_id,
            &raw mut max_tile_size,
            &raw mut obu_header_size,
            &raw mut tile_data_start,
            num_workers,
        );
    } else {
        let xd = &raw mut (*cpi).td.mb.e_mbd;
        let num_tg_hdrs = (*cpi).num_tg;
        let tg_size = (tile_rows * tile_cols + num_tg_hdrs - 1) / num_tg_hdrs;
        let mut tile_count = 0i32;
        let mut curr_tg_data_size = 0usize;
        let mut tile_data_curr = dst;
        let mut new_tg = 1i32;
        let mut is_first_tg = 1i32;
        av1_reset_pack_bs_thread_data(&raw mut (*cpi).td);

        for tile_row in 0..tile_rows {
            for tile_col in 0..tile_cols {
                let tile_idx = tile_row * tile_cols + tile_col;
                let this_tile = (*cpi).tile_data.offset(tile_idx as isize);
                if new_tg != 0 {
                    tile_data_curr = dst.add(total_size as usize);
                    tile_count = 0;
                }
                tile_count += 1;
                let is_last_tile_in_tg =
                    i32::from(tile_count == tg_size || tile_idx == tile_cols * tile_rows - 1);
                (*xd).tile_ctx = &raw mut (*this_tile).tctx;
                let mut pack_bs_params = PackBSParams {
                    saved_wb,
                    buf: TileBufferEnc {
                        data: core::ptr::null_mut(),
                        size: 0,
                    },
                    total_size: &raw mut total_size,
                    dst,
                    tile_data_curr,
                    tile_buf_size: dst_size,
                    obu_extn_header: obu_extension_header,
                    obu_header_size: 0,
                    curr_tg_hdr_size: 0,
                    tile_size_mi: 0,
                    tile_row,
                    tile_col,
                    is_last_tile_in_tg,
                    new_tg,
                };
                if new_tg != 0 {
                    av1_write_obu_tg_tile_headers(cpi, xd, &raw mut pack_bs_params, tile_idx);
                }
                av1_pack_tile_info(cpi, &raw mut (*cpi).td, &raw mut pack_bs_params);
                if new_tg != 0 {
                    curr_tg_data_size = pack_bs_params.curr_tg_hdr_size as usize;
                    tile_data_start =
                        tile_data_start.offset(pack_bs_params.curr_tg_hdr_size as isize);
                    obu_header_size = pack_bs_params.obu_header_size;
                    new_tg = 0;
                }
                if is_last_tile_in_tg != 0 {
                    new_tg = 1;
                }
                curr_tg_data_size = curr_tg_data_size.wrapping_add(
                    pack_bs_params
                        .buf
                        .size
                        .wrapping_add(if is_last_tile_in_tg != 0 { 0 } else { 4 }),
                );
                if pack_bs_params.buf.size > max_tile_size as usize {
                    *largest_tile_id = tile_idx;
                    max_tile_size = pack_bs_params.buf.size as u32;
                }
                if is_last_tile_in_tg != 0 {
                    av1_write_last_tile_info(
                        cpi,
                        fh_info,
                        saved_wb,
                        &raw mut curr_tg_data_size,
                        tile_data_curr,
                        &raw mut total_size,
                        &raw mut tile_data_start,
                        largest_tile_id,
                        &raw mut is_first_tg,
                        obu_header_size,
                        obu_extension_header,
                    );
                }
                total_size = total_size.wrapping_add(pack_bs_params.buf.size as u32);
            }
        }
        av1_accumulate_pack_bs_thread_data(cpi, &raw const (*cpi).td);
    }

    if num_tiles > 1 {
        let tiles = &(*cpi).common.tiles;
        aom_wb_overwrite_literal(
            saved_wb,
            *largest_tile_id,
            tiles.log2_cols + tiles.log2_rows,
        );
        if (*cpi).num_tg == 1 {
            let tile_data_offset = tile_data_start.offset_from(dst) as usize;
            let tile_data_size = (total_size as usize).wrapping_sub(tile_data_offset);
            let tile_slice = core::slice::from_raw_parts_mut(tile_data_start, tile_data_size);
            let (remuxed, tile_size_bytes, _unused) = core_impl::remux_tiles(
                tiles.large_scale != 0,
                tiles.cols as usize,
                tiles.rows as usize,
                tile_slice,
                max_tile_size,
                0,
            );
            total_size = (remuxed + tile_data_offset) as u32;
            c_assert!(
                (1..=4).contains(&tile_size_bytes),
                c"tile_size_bytes >= 1 && tile_size_bytes <= 4",
                c"upstream/aom/av1/encoder/bitstream.c",
                4098,
                c"write_tile_obu_size"
            );
            aom_wb_overwrite_literal(saved_wb, tile_size_bytes - 1, 2);
            if !dst.is_null() {
                let buf_slice = core::slice::from_raw_parts_mut(dst, total_size as usize);
                core_impl::update_tile_obu_uleb_size(
                    obu_header_size as usize,
                    buf_slice,
                    &mut total_size,
                );
            }
        }
    }
    total_size
}

// SAFETY: caller guarantees `cpi` is valid and `dst[..dst_size]` is writable
// (possibly uninitialized) output buffer memory.
unsafe fn av1_write_metadata_array(
    cpi: *mut AV1_COMP,
    mut dst: *mut u8,
    mut dst_size: usize,
) -> usize {
    if (*cpi).source.is_null() {
        return 0;
    }
    let cm = &raw const (*cpi).common;
    let arr = (*(*cpi).source).metadata;
    if arr.is_null() {
        return 0;
    }
    let mut total_bytes_written = 0usize;
    let ft = u32::from((*cm).current_frame.frame_type);
    for i in 0..(*arr).sz {
        let current_metadata = *(*arr).metadata_array.add(i);
        if current_metadata.is_null() || (*current_metadata).payload.is_null() {
            continue;
        }
        let loc = (*current_metadata).insert_flag & (AOM_MIF_INSERT_LOCATION_MASK as u32);
        let should_insert = (ft == KEY_FRAME && loc == AOM_MIF_KEY_FRAME)
            || (ft != KEY_FRAME && loc == AOM_MIF_NON_KEY_FRAME)
            || loc == AOM_MIF_ANY_FRAME;
        if !should_insert {
            continue;
        }
        if dst_size < 2 {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_ERROR,
                c"av1_write_metadata_array: output buffer full".as_ptr(),
            );
        }
        let is_layer_specific =
            ((*current_metadata).insert_flag & (AOM_MIF_LAYER_SPECIFIC as u32)) != 0;
        let obu_header_size = av1_write_obu_header(
            &raw mut (*(*cpi).ppi).level_params,
            &raw mut (*cpi).frame_header_count,
            OBU_METADATA,
            (*(*cm).seq_params).has_nonzero_operating_point_idc,
            is_layer_specific,
            0,
            dst,
        ) as usize;
        c_assert!(
            obu_header_size <= 2,
            c"obu_header_size <= 2",
            c"upstream/aom/av1/encoder/bitstream.c",
            4275,
            c"av1_write_metadata_array"
        );
        let payload =
            core::slice::from_raw_parts((*current_metadata).payload, (*current_metadata).sz);
        let dst_slice = core::slice::from_raw_parts_mut(dst.cast::<MaybeUninit<u8>>(), dst_size);
        let obu_payload_size = core_impl::write_metadata_obu(
            u64::from((*current_metadata).type_0),
            payload,
            &mut dst_slice[obu_header_size..],
        );
        if obu_payload_size == 0 {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_ERROR,
                c"av1_write_metadata_array: output buffer full".as_ptr(),
            );
        }
        let length_field_size =
            core_impl::obu_memmove_checked(obu_header_size, obu_payload_size, dst_slice);
        if length_field_size == 0
            || !core_impl::write_uleb_obu_size_exact(
                obu_payload_size,
                &mut dst_slice[obu_header_size..obu_header_size + length_field_size],
            )
        {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_ERROR,
                c"av1_write_metadata_array: output buffer full".as_ptr(),
            );
        }
        let obu_size = obu_header_size + length_field_size + obu_payload_size;
        dst = dst.add(obu_size);
        dst_size -= obu_size;
        total_bytes_written = total_bytes_written.wrapping_add(obu_size);
    }
    total_bytes_written
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP`, `dst` points to
// `dst_size` writable (possibly uninitialized) bytes, and `size` and `largest_tile_id`
// point to writable (possibly uninitialized) output slots.
pub unsafe extern "C-unwind" fn av1_pack_bitstream(
    cpi: *mut AV1_COMP,
    dst: *mut u8,
    dst_size: usize,
    size: *mut usize,
    largest_tile_id: *mut i32,
) -> i32 {
    let mut data = dst;
    let mut data_size = dst_size;
    let cm = &raw mut (*cpi).common;
    let level_params = &raw mut (*(*cpi).ppi).level_params;
    let mut fh_info = FrameHeaderInfo {
        frame_header: core::ptr::null_mut(),
        obu_header_byte_offset: 0,
        total_length: 0,
    };
    let obu_extension_header =
        (((*cm).temporal_layer_id << 5) | ((*cm).spatial_layer_id << 3)) as u8;
    if (*cm).delta_q_info.delta_q_present_flag != 0 && (*cpi).deltaq_used == 0 {
        (*cm).delta_q_info.delta_q_present_flag = 0;
    }
    (*cpi).frame_header_count = 0;

    let ft = u32::from((*cm).current_frame.frame_type);
    if ft == INTRA_ONLY_FRAME || ft == KEY_FRAME {
        if data_size < 2 {
            return AOM_CODEC_ERROR as i32;
        }
        let obu_header_size = av1_write_obu_header(
            level_params,
            &raw mut (*cpi).frame_header_count,
            OBU_SEQUENCE_HEADER,
            (*(*cm).seq_params).has_nonzero_operating_point_idc,
            false,
            0,
            data,
        ) as usize;
        c_assert!(
            obu_header_size <= 2,
            c"obu_header_size <= 2",
            c"upstream/aom/av1/encoder/bitstream.c",
            4343,
            c"av1_pack_bitstream"
        );
        let obu_payload_size = av1_write_sequence_header_obu(
            (*cm).seq_params,
            data.add(obu_header_size),
            data_size - obu_header_size,
        ) as usize;
        let data_slice = core::slice::from_raw_parts_mut(data.cast::<MaybeUninit<u8>>(), data_size);
        let length_field_size =
            core_impl::obu_memmove_checked(obu_header_size, obu_payload_size, data_slice);
        if length_field_size == 0
            || !core_impl::write_uleb_obu_size_exact(
                obu_payload_size,
                &mut data_slice[obu_header_size..obu_header_size + length_field_size],
            )
        {
            return AOM_CODEC_ERROR as i32;
        }
        let bytes_written = obu_header_size + length_field_size + obu_payload_size;
        data = data.add(bytes_written);
        data_size -= bytes_written;
    }

    if (*cm).show_frame != 0 {
        let meta_bytes = av1_write_metadata_array(cpi, data, data_size);
        data = data.add(meta_bytes);
        data_size -= meta_bytes;
    }

    let show_existing = encode_show_existing_frame(cm) != 0;
    let write_frame_header = (*cpi).num_tg > 1 || show_existing;
    let mut saved_wb = aom_write_bit_buffer {
        bit_buffer: core::ptr::null_mut(),
        bit_offset: 0,
    };
    let mut length_field = 0usize;
    if write_frame_header {
        fh_info.frame_header = data;
        if data_size < 2 {
            return AOM_CODEC_ERROR as i32;
        }
        let obu_header_size = av1_write_obu_header(
            level_params,
            &raw mut (*cpi).frame_header_count,
            OBU_FRAME_HEADER,
            (*(*cm).seq_params).has_nonzero_operating_point_idc,
            true,
            i32::from(obu_extension_header),
            data,
        ) as usize;
        let obu_payload_size = write_frame_header_obu(
            cpi,
            &raw mut (*cpi).td.mb.e_mbd,
            &raw mut saved_wb,
            data.add(obu_header_size),
            true,
        ) as usize;
        let data_slice = core::slice::from_raw_parts_mut(data.cast::<MaybeUninit<u8>>(), data_size);
        length_field =
            core_impl::obu_memmove_checked(obu_header_size, obu_payload_size, data_slice);
        if length_field == 0
            || !core_impl::write_uleb_obu_size_exact(
                obu_payload_size,
                &mut data_slice[obu_header_size..obu_header_size + length_field],
            )
        {
            return AOM_CODEC_ERROR as i32;
        }
        fh_info.obu_header_byte_offset = 0;
        fh_info.total_length = obu_header_size + length_field + obu_payload_size;
        if fh_info.total_length > u32::MAX as usize {
            return AOM_CODEC_ERROR as i32;
        }
        data = data.add(fh_info.total_length);
        data_size -= fh_info.total_length;
    }

    if !show_existing {
        if !saved_wb.bit_buffer.is_null() {
            saved_wb.bit_buffer = saved_wb.bit_buffer.add(length_field);
        }
        largest_tile_id.write(0);
        if (*cm).seg.enabled != 0 && (*cm).seg.update_map != 0 {
            if (*cm).features.primary_ref_frame == PRIMARY_REF_NONE {
                (*cm).seg.temporal_update = 0;
            } else {
                (*cm).seg.temporal_update = u8::from(
                    (*cpi).td.rd_counts.seg_tmp_pred_cost[0]
                        >= (*cpi).td.rd_counts.seg_tmp_pred_cost[1],
                );
            }
        }
        let tile_bytes = if (*cm).tiles.large_scale != 0 {
            pack_large_scale_tiles_in_tg_obus(
                cpi,
                data,
                data_size,
                &raw mut saved_wb,
                obu_extension_header,
                largest_tile_id,
            ) as usize
        } else {
            pack_tiles_in_tg_obus(
                cpi,
                data,
                data_size,
                &raw mut saved_wb,
                obu_extension_header,
                &raw const fh_info,
                largest_tile_id,
            ) as usize
        };
        data = data.add(tile_bytes);
    }

    size.write(data.offset_from(dst) as usize);
    AOM_CODEC_OK as i32
}

#[cfg(test)]
mod tests {
    use core::mem::MaybeUninit;

    use super::*;

    #[test]
    fn bitwriter_literals_uvlc_uniform_and_trailing_bits() {
        let mut storage = [MaybeUninit::<u8>::uninit(); 32];
        let mut wb = core_impl::BitWriter::new(&mut storage);
        wb.write_literal(0b1011, 4);
        wb.write_unsigned_literal(0b0101, 4);
        assert!(wb.is_byte_aligned());
        assert_eq!(wb.bytes_written(), 1);
        wb.write_uvlc(0); // 1 bit: 1
        wb.write_uvlc(1); // 3 bits: 010
        wb.write_uniform(5, 3); // l=3, m=3, v=3 >= 3 -> writes (3+3)=6 in 3 bits = 110
        wb.add_trailing_bits();
        assert!(wb.is_byte_aligned());
        let len = wb.bytes_written() as usize;
        assert_eq!(len, 2);
        // SAFETY: `BitWriter` wrote `len` complete bytes.
        unsafe {
            assert_eq!(storage[0].assume_init(), 0b1011_0101);
            // Byte 1: uvlc(0)=1, uvlc(1)=010, uniform(5,3)=110, trailing=1 => 1010_1101
            assert_eq!(storage[1].assume_init(), 0b1010_1101);
        }
    }

    #[test]
    fn neg_interleave_and_choose_size_bytes() {
        assert_eq!(av1_neg_interleave(5, 5, 16), 0);
        assert_eq!(av1_neg_interleave(6, 5, 16), 1);
        assert_eq!(av1_neg_interleave(4, 5, 16), 2);
        assert_eq!(av1_neg_interleave(0, 0, 16), 0);
        assert_eq!(av1_neg_interleave(15, 16, 16), 0);

        assert_eq!(core_impl::choose_size_bytes(1, 0), 1);
        assert_eq!(core_impl::choose_size_bytes(256, 0), 2);
        assert_eq!(core_impl::choose_size_bytes(65536, 0), 3);
        assert_eq!(core_impl::choose_size_bytes(1 << 24, 0), 4);
    }

    #[test]
    fn obu_header_uleb_memmove_and_remux_tiles() {
        let mut buf = [MaybeUninit::<u8>::uninit(); 64];
        let mut fh_count = 0i32;
        let hdr_len =
            core_impl::write_obu_header(0, &mut fh_count, OBU_METADATA, false, false, 0, &mut buf)
                as usize;
        assert_eq!(hdr_len, 1);
        // Write 4 payload bytes immediately after header.
        for (i, &b) in [0xAAu8, 0xBB, 0xCC, 0xDD].iter().enumerate() {
            buf[hdr_len + i].write(b);
        }
        let len_field = core_impl::obu_memmove_checked(hdr_len, 4, &mut buf);
        assert_eq!(len_field, 1);
        assert!(core_impl::write_uleb_obu_size_exact(
            4,
            &mut buf[hdr_len..hdr_len + len_field]
        ));
        // SAFETY: header + 1-byte ULEB + 4 payload bytes are initialized.
        unsafe {
            assert_eq!(buf[hdr_len].assume_init(), 4);
            assert_eq!(buf[hdr_len + 1].assume_init(), 0xAA);
            assert_eq!(buf[hdr_len + 4].assume_init(), 0xDD);
        }

        // Test remux_tiles packing two tiles with 4-byte placeholders down to 1-byte headers.
        // Tile 0: size=3 (stored as 2 in LE32 at offset 0..4), payload [1,2,3] at offset 4..7.
        // Last tile (Tile 1): no header in input, payload [4,5] at offset 7..9.
        let mut tile_buf = [0u8; 9];
        core_impl::put_le32(&mut tile_buf[0..4], 2);
        tile_buf[4..7].copy_from_slice(&[1, 2, 3]);
        tile_buf[7..9].copy_from_slice(&[4, 5]);

        let (new_total, tsb, tcsb) = core_impl::remux_tiles(false, 2, 1, &mut tile_buf, 3, 0);
        // Tile 0 gets 1-byte size (2) + 3 bytes; last tile (Tile 1) omits size header + 2 bytes => 6 bytes!
        assert_eq!((new_total, tsb, tcsb), (6, 1, 4));
        assert_eq!(&tile_buf[..6], &[2, 1, 2, 3, 4, 5]);
    }

    #[test]
    fn sequence_header_grain_equiv_and_mt_workers() {
        let mut seq: SequenceHeader = unsafe { core::mem::zeroed() };
        seq.profile = PROFILE_0 as BITSTREAM_PROFILE;
        seq.max_frame_width = 320;
        seq.max_frame_height = 240;
        seq.num_bits_width = 9;
        seq.num_bits_height = 8;
        seq.still_picture = 1;
        seq.reduced_still_picture_hdr = 1;
        seq.seq_level_idx[0] = SEQ_LEVEL_2_0 as AV1_LEVEL;
        seq.bit_depth = AOM_BITS_8;
        seq.subsampling_x = 1;
        seq.subsampling_y = 1;
        seq.color_primaries = AOM_CICP_CP_UNSPECIFIED;
        seq.transfer_characteristics = AOM_CICP_TC_UNSPECIFIED;
        seq.matrix_coefficients = AOM_CICP_MC_UNSPECIFIED;
        seq.sb_size = BLOCK_64X64;
        seq.mib_size = 16;
        seq.mib_size_log2 = 4;

        let mut out = [MaybeUninit::<u8>::uninit(); 128];
        let mut wb = core_impl::BitWriter::new(&mut out);
        let written = core_impl::write_sequence_header_obu(&seq, &mut wb);
        assert!(written > 0 && written < 64);

        let mut g1: aom_film_grain_t = unsafe { core::mem::zeroed() };
        g1.apply_grain = 1;
        g1.num_y_points = 2;
        g1.scaling_points_y[0] = [10, 20];
        g1.scaling_points_y[1] = [100, 30];
        let mut g2 = g1;
        assert!(core_impl::check_grain_params_equiv(&g1, &g2));
        g2.scaling_points_y[1][1] = 31;
        assert!(!core_impl::check_grain_params_equiv(&g1, &g2));

        // Upstream C `grain_params.h:107-119` compares `num_points * 2 * sizeof([i32; 2])` bytes
        // (`2 * num_points` point pairs), including slots past `num_points` and spilling into
        // subsequent fields when `num_y_points > 7`.
        let mut g3 = g1;
        g3.scaling_points_y[3] = [1, 2]; // index 3 is within `0..(2 * 2)`
        assert!(!core_impl::check_grain_params_equiv(&g1, &g3));
        g3.scaling_points_y[3] = [0, 0];
        g3.scaling_points_y[4] = [1, 2]; // index 4 is beyond `2 * 2`
        assert!(core_impl::check_grain_params_equiv(&g1, &g3));

        // When `num_y_points == 8`, the `2 * 8 = 16` pairs span `scaling_points_y[0..14]`,
        // `num_y_points`, and the first 3 `i32`s of `scaling_points_cb`.
        let mut g_wide_a = g1;
        g_wide_a.num_y_points = 8;
        let mut g_wide_b = g_wide_a;
        assert!(core_impl::check_grain_params_equiv(&g_wide_a, &g_wide_b));
        g_wide_b.scaling_points_cb[1][0] = 77;
        assert!(!core_impl::check_grain_params_equiv(&g_wide_a, &g_wide_b));

        // When no reference matches `update_parameters == 0`, `find_film_grain_ref_idx`
        // returns `(false, last_ref_idx)` (upstream C writes the last checked `ref_idx`, not 0).
        let (matched, last_idx) = core_impl::find_film_grain_ref_idx(
            &g1,
            [(2, true, &g2), (5, false, &g1), (7, true, &g2)],
        );
        assert_eq!((matched, last_idx), (false, 7));
        let (matched_ok, hit_idx) =
            core_impl::find_film_grain_ref_idx(&g1, [(2, true, &g2), (5, true, &g1)]);
        assert_eq!((matched_ok, hit_idx), (true, 5));

        // Verify `put_le32_uninit` initializes fresh `MaybeUninit` header bytes cleanly under Miri.
        let mut raw_hdr = [MaybeUninit::<u8>::uninit(); 4];
        core_impl::put_le32_uninit(&mut raw_hdr, 0x0102_0304);
        // SAFETY: `put_le32_uninit` writes all 4 bytes.
        let hdr_bytes = unsafe {
            [
                raw_hdr[0].assume_init(),
                raw_hdr[1].assume_init(),
                raw_hdr[2].assume_init(),
                raw_hdr[3].assume_init(),
            ]
        };
        assert_eq!(hdr_bytes, [0x04, 0x03, 0x02, 0x01]);

        // Verify `calc_pack_bs_mt_workers` with `MaybeUninit<TileDataEnc>` (leaving
        // `inter_mode_rd_models` uninitialized) under `-Zmiri-recursive-validation`.
        let mut tiles = [const { MaybeUninit::<TileDataEnc>::uninit() }; 2];
        for slot in &mut tiles {
            let td = slot.as_mut_ptr();
            // SAFETY: initializing only `abs_sum_level` on a valid `MaybeUninit<TileDataEnc>`.
            unsafe {
                (&raw mut (*td).abs_sum_level).write(100_000u64);
            }
        }
        let tile_ptr = tiles.as_ptr().cast::<TileDataEnc>();
        let abs_sums = (0..2).map(|i| {
            // SAFETY: `abs_sum_level` was initialized for indices 0..2.
            unsafe { *(&raw const (*tile_ptr.add(i)).abs_sum_level) }
        });
        assert_eq!(core_impl::calc_pack_bs_mt_workers(abs_sums, 2, 4, true), 4);
        assert_eq!(
            core_impl::calc_pack_bs_mt_workers([100_000u64, 100_000].into_iter(), 2, 4, false),
            1
        );

        // Non-`'static` local slice verifies the lifetime parameter on `find_identical_tile_row_offset`.
        let payload = [1u8, 2, 3];
        assert_eq!(
            core_impl::find_identical_tile_row_offset(1, &payload, 2, |row| {
                (row == 0).then_some(&payload[..])
            }),
            1
        );
        assert_eq!(
            core_impl::find_identical_tile_row_offset(1, &[9, 9, 9], 2, |row| {
                (row == 0).then_some(&payload[..])
            }),
            0
        );
    }
}
