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
use crate::aom_dsp::bitwriter::{aom_start_encode, aom_stop_encode, aom_write_symbol};
use crate::av1::common::av1_common_int::{
    av1_init_above_context, av1_zero_above_context, get_primary_ref_frame_buf, get_y_mode_cdf,
    max_block_high_for_plane, max_block_wide_for_plane, num_planes_from_seq,
    partition_gather_horz_alike, partition_gather_vert_alike, partition_plane_context,
    set_mi_row_col, set_txfm_ctxs, txfm_partition_context, txfm_partition_update,
    update_ext_partition_context,
};
use crate::av1::common::blockd::{
    av1_reset_loop_restoration, motion_mode_allowed, reset_loop_filter_delta_fields,
};
use crate::av1::encoder::tx_search::max_rect_tx_size;

#[inline]
pub(crate) fn mi_grid_idx_safe(mp: &CommonModeInfoParams, r: i32, c: i32) -> i32 {
    r * mp.mi_stride + c
}
use crate::av1::common::cfl::is_cfl_allowed;
use crate::av1::common::common_data::{
    block_size_high, block_size_wide, mi_size_high, mi_size_wide,
};
use crate::av1::common::mvref_common::av1_collect_neighbors_ref_counts;
use crate::av1::common::pred_common::{
    av1_get_comp_reference_type_cdf, av1_get_intra_inter_context, av1_get_palette_cache,
    av1_get_palette_mode_ctx, av1_get_pred_cdf_comp_bwdref_p, av1_get_pred_cdf_comp_bwdref_p1,
    av1_get_pred_cdf_comp_ref_p, av1_get_pred_cdf_comp_ref_p1, av1_get_pred_cdf_comp_ref_p2,
    av1_get_pred_cdf_single_ref_p1, av1_get_pred_cdf_single_ref_p2, av1_get_pred_cdf_single_ref_p3,
    av1_get_pred_cdf_single_ref_p4, av1_get_pred_cdf_single_ref_p5, av1_get_pred_cdf_single_ref_p6,
    av1_get_pred_cdf_uni_comp_ref_p, av1_get_pred_cdf_uni_comp_ref_p1,
    av1_get_pred_cdf_uni_comp_ref_p2, av1_get_pred_context_seg_id,
    av1_get_pred_context_switchable_interp, av1_get_reference_mode_cdf, av1_get_skip_mode_context,
    av1_get_skip_txfm_context, av1_get_spatial_seg_pred, get_comp_group_idx_context,
    get_comp_index_context, get_tx_size_context,
};
use crate::av1::common::reconinter::av1_is_interp_needed;
use crate::av1::common::reconintra::{av1_allow_intrabc, av1_filter_intra_allowed};
use crate::av1::common::restoration::av1_loop_restoration_corners_in_sb;
use crate::av1::common::seg_common::set_segment_id;
use crate::av1::common::tile_common::{tile_set_col, tile_set_row};
use crate::av1::encoder::block::is_rect_tx_allowed;
use crate::av1::encoder::encodemv::{av1_encode_dv, av1_encode_mv};
use crate::av1::encoder::encoder::{get_mi_ext_idx, set_ref_ptrs};
use crate::av1::encoder::encodetxb::{
    av1_get_cb_coeff_buffer, av1_write_coeffs_txb, av1_write_intra_coeffs_mb,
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

/// Upper bound for a tile group header: OBU header, frame header and tile group fields.
const TG_HEADER_MAX: usize = 2 + HDR_SCRATCH_BYTES + 16;

#[forbid(unsafe_code)]
pub(crate) mod core_impl {
    use core::ffi::CStr;
    use core::mem::MaybeUninit;

    use crate::aom::aom_integer::{aom_uleb_decode, aom_uleb_encode, aom_uleb_size_in_bytes};
    use crate::aom_dsp::aom_dsp_common::clamp;
    use crate::aom_dsp::binary_codes_writer::aom_write_primitive_refsubexpfin;
    use crate::aom_dsp::bitwriter::{aom_tell_size, write_bit, write_cdf, write_literal};
    use crate::aom_dsp::recenter::recenter_finite_nonneg;
    use crate::aom_ports::bitops::{aom_ceil_log2, get_msb};
    use crate::av1::common::av1_common_int::{is_valid_seq_level_idx, partition_cdf_length};
    use crate::av1::common::blockd::{
        av1_allow_palette, av1_ext_tx_used, av1_get_ext_tx_set_type, av1_get_max_uv_txsize,
        av1_get_txb_size_index, av1_num_ext_tx_set, block_signals_txsize, bsize_to_max_depth,
        bsize_to_tx_size_cat, get_ext_tx_set, get_ext_tx_types, get_partition_subsize,
        get_plane_block_size, get_uv_mode, have_nearmv_in_inter_mode, is_comp_ref_allowed,
        is_inter_compound_mode, is_inter_singleref_mode, is_rect_tx, mbmi_has_second_ref,
        mbmi_has_uni_comp_refs, mbmi_is_inter, mbmi_is_intrabc,
    };
    use crate::av1::common::common::get_unsigned_bits;
    use crate::av1::common::common_data::{
        mi_size_high, mi_size_wide, size_group_lookup, sub_tx_size_map, tx_size_high_unit,
        tx_size_wide_unit, txsize_sqr_map,
    };
    use crate::av1::common::entropymode::{
        av1_ext_tx_ind, av1_set_default_mode_deltas, av1_set_default_ref_deltas,
    };
    use crate::av1::common::filter::{
        av1_broadcast_interp_filter, av1_extract_interp_filter, av1_unswitchable_filter,
    };
    use crate::av1::common::mv::default_warp_params;
    use crate::av1::common::mvref_common::compound_mode_ctx_map;
    use crate::av1::common::pred_common::av1_get_palette_bsize_ctx;
    use crate::av1::common::reconinter::{
        av1_is_wedge_used, is_any_masked_compound_used, is_interinter_compound_used,
    };
    use crate::av1::common::reconintra::{av1_is_directional_mode, av1_use_angle_delta};
    use crate::av1::common::restoration::av1_sgr_params;
    use crate::av1::common::seg_common::{
        av1_is_segfeature_signed, av1_seg_feature_data_max, is_segfeature_active, segdata,
    };
    use crate::av1::encoder::block::tx_size_to_depth;
    use crate::av1::encoder::encodetxb::core_impl::write_symbol;
    use crate::av1::encoder::types::*;
    use crate::platform::c_assert;
    use crate::types::*;

    use super::{HDR_SCRATCH_BYTES, JOB_DISP_TIME_OH_CONST, SETUP_TIME_OH_CONST};

    /// Output byte that may be written whether or not it was initialized before.
    pub(crate) trait ByteSlot: Copy {
        fn put(&mut self, b: u8);
    }

    impl ByteSlot for u8 {
        #[inline(always)]
        fn put(&mut self, b: u8) {
            *self = b;
        }
    }

    impl ByteSlot for MaybeUninit<u8> {
        #[inline(always)]
        fn put(&mut self, b: u8) {
            self.write(b);
        }
    }

    /// Safe sequential bit-buffer writer over byte storage.
    pub(crate) struct BitWriter<'a> {
        buf: &'a mut [u8],
        bit_offset: u32,
        cur_byte: u8,
    }

    impl<'a> BitWriter<'a> {
        #[inline]

        pub(crate) fn new_init(buf: &'a mut [u8]) -> Self {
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
            self.buf[p] = self.cur_byte;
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
        dst[..2].copy_from_slice(&crate::aom_ports::mem_ops::put_le16(val));
    }

    #[inline]
    pub(crate) fn put_le24(dst: &mut [u8], val: i32) {
        dst[..3].copy_from_slice(&crate::aom_ports::mem_ops::put_le24(val));
    }

    #[inline]
    pub(crate) fn put_le32(dst: &mut [u8], val: i32) {
        dst[..4].copy_from_slice(&crate::aom_ports::mem_ops::put_le32(val));
    }

    #[inline]
    pub(crate) fn get_le32(src: &[u8]) -> u32 {
        crate::aom_ports::mem_ops::get_le32([src[0], src[1], src[2], src[3]])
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
    pub(crate) fn write_obu_header_bytes(
        keep_level_stats: u32,
        frame_header_count: &mut i32,
        obu_type: OBU_TYPE,
        has_nonzero_operating_point_idc: bool,
        is_layer_specific_obu: bool,
        obu_extension: i32,
        dst: &mut [u8],
    ) -> usize {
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
        dst[0] = (((obu_type as i32) << 3) | (obu_extension_flag << 2) | (obu_has_size_field << 1))
            as u8;
        if obu_extension_flag != 0 {
            dst[1] = (obu_extension & 0xff) as u8;
            2
        } else {
            1
        }
    }

    pub(crate) fn write_obu_header<B: ByteSlot>(
        keep_level_stats: u32,
        frame_header_count: &mut i32,
        obu_type: OBU_TYPE,
        has_nonzero_operating_point_idc: bool,
        is_layer_specific_obu: bool,
        obu_extension: i32,
        dst: &mut [B],
    ) -> u32 {
        let mut tmp = [0u8; 2];
        let n = write_obu_header_bytes(
            keep_level_stats,
            frame_header_count,
            obu_type,
            has_nonzero_operating_point_idc,
            is_layer_specific_obu,
            obu_extension,
            &mut tmp,
        );
        for (d, &b) in dst[..n].iter_mut().zip(&tmp[..n]) {
            d.put(b);
        }
        n as u32
    }

    #[inline]
    pub(crate) fn write_uleb_obu_size_exact<B: ByteSlot>(
        obu_payload_size: usize,
        dest: &mut [B],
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
            d.put(b);
        }
        true
    }

    #[inline]
    pub(crate) fn write_uleb_obu_size_short(
        obu_payload_size: usize,
        dest: &mut [u8],
    ) -> Option<usize> {
        let mut tmp = [0u8; 4];
        let coded = aom_uleb_encode(obu_payload_size as u64, &mut tmp)?;
        dest[..coded].copy_from_slice(&tmp[..coded]);
        Some(coded)
    }

    #[inline]
    pub(crate) fn obu_memmove_checked<B: Copy>(
        obu_header_size: usize,
        obu_payload_size: usize,
        data: &mut [B],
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
    pub(crate) fn write_metadata_obu<B: ByteSlot>(
        metadata_type: u64,
        payload: &[u8],
        dst: &mut [B],
    ) -> usize {
        let dst_size = dst.len();
        let mut tmp = [0u8; 8];
        let Some(coded_size) = aom_uleb_encode(metadata_type, &mut tmp[..dst_size.min(8)]) else {
            return 0;
        };
        for (d, &b) in dst[..coded_size].iter_mut().zip(&tmp[..coded_size]) {
            d.put(b);
        }
        let total = coded_size.wrapping_add(payload.len()).wrapping_add(1);
        if total > dst_size {
            return 0;
        }
        for (d, &b) in dst[coded_size..coded_size + payload.len()]
            .iter_mut()
            .zip(payload)
        {
            d.put(b);
        }
        dst[coded_size + payload.len()].put(0x80);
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

    pub(super) fn find_identical_tile_row_offset_by(
        tile_row: usize,
        prev_tile_hdr_le32: u32,
        mut matches_row: impl FnMut(usize) -> bool,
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
        if !matches_row(cand_row) {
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

    #[cfg(test)]
    pub(crate) fn find_identical_tile_row_offset<'a>(
        tile_row: usize,
        cur_tile_payload: &[u8],
        prev_tile_hdr_le32: u32,
        resolve_candidate: impl FnOnce(usize) -> Option<&'a [u8]>,
    ) -> i32 {
        let mut resolve = Some(resolve_candidate);
        find_identical_tile_row_offset_by(tile_row, prev_tile_hdr_le32, |cand_row| {
            resolve
                .take()
                .and_then(|f| f(cand_row))
                .is_some_and(|cand| cand == cur_tile_payload)
        })
    }

    pub(super) struct TileFrameInfo {
        pub num_planes: i32,
        pub frame_is_intra_only: bool,
        pub allow_intrabc: bool,
        pub allow_screen_content_tools: bool,
        pub monochrome: u8,
        pub bit_depth: i32,
        pub coded_lossless: bool,
        pub all_lossless: bool,
        pub allow_high_precision_mv: bool,
        pub switchable_motion_mode: bool,
        pub allow_warped_motion: bool,
        pub interp_filter: InterpFilter,
        pub enable_dual_filter: u8,
        pub enable_interintra_compound: u8,
        pub enable_masked_compound: u8,
        pub enable_dist_wtd_comp: i32,
        pub reference_mode: REFERENCE_MODE,
        pub tx_mode: TX_MODE,
        pub sb_size: BLOCK_SIZE,
        pub mib_size: i32,
        pub mib_size_log2: i32,
        pub mi_rows: i32,
        pub mi_cols: i32,
        pub base_qindex: i32,
        pub cdef_bits: i32,
        pub seg: segmentation,
        pub delta_q_info: DeltaQInfo,
        pub has_lossless_segment: bool,
        pub skip_over4x4: i32,
        pub skip_mode_flag: i32,
        pub rst_types: [RestorationType; 3],
    }

    #[derive(Copy, Clone)]
    pub(super) enum RefCdfKind {
        RefMode,
        CompRefType,
        UniCompP,
        UniCompP1,
        UniCompP2,
        CompP,
        CompP1,
        CompP2,
        CompBwdP,
        CompBwdP1,
        SingleP1,
        SingleP2,
        SingleP3,
        SingleP4,
        SingleP5,
        SingleP6,
        YModeKf,
    }

    #[derive(Copy, Clone)]
    pub(super) enum TileQuery {
        MaxBlockHigh(BLOCK_SIZE, i32),
        MaxBlockWide(BLOCK_SIZE, i32),
        VartxMaxTxSize(BLOCK_SIZE, i32),
        TxSizeCtx,
        IsRectTxAllowed,
        SkipTxfmCtx,
        PredSegIdCtx,
        SkipModeCtx,
        IntraInterCtx,
        PaletteModeCtx,
        IsCflAllowed,
        FilterIntraAllowed,
        RefFrameType([MV_REFERENCE_FRAME; 2]),
        MotionModeAllowed(bool),
        CompGroupIdxCtx,
        CompIndexCtx,
        IsInterpNeeded,
        SwitchableInterpCtx(i32),
        InterpFiltersAsInt(int_interpfilters),
        GetPartition(i32, i32, BLOCK_SIZE),
        PartitionPlaneCtx(i32, i32, BLOCK_SIZE),
        TxfmPartCtx(i32, i32, BLOCK_SIZE, TX_SIZE),
        CdefStrengthAt(i32, i32),
    }

    pub(super) enum TileFfi<'a> {
        InitTile(TileInfo, bool, i32),
        SbRowSetup(i32, i32, i32),
        SetCbCoefBuff(i32, i32),
        PartitionGather(bool, usize, BLOCK_SIZE),
        UpdateExtPartCtx(i32, i32, BLOCK_SIZE, BLOCK_SIZE, PARTITION_TYPE),
        SetupBlock(TileInfo, i32, i32),
        TxfmPartUpdate(i32, i32, TX_SIZE, TX_SIZE),
        SetTxfmCtxs(TX_SIZE, i32, i32, i32),
        WriteIntraCoeffsMb(BLOCK_SIZE),
        WriteCoeffsTxb(i32, i32, i32, i32, TX_SIZE),
        SetSpatialSegId(bool, BLOCK_SIZE, i32, i32, u8),
        GetSpatialSegPred(i32),
        SetRefPtrs(MV_REFERENCE_FRAME, MV_REFERENCE_FRAME),
        EncodeDv,
        EncodeMv(usize, int_mv, i32),
        CollectNbRefCounts,
        WriteRefCdf(RefCdfKind, i32),
        PaletteIndexCache(i32, i32, &'a mut [u8; 16], &'a mut [i32; 8]),
        PaletteVInfo(i32),
        PackPaletteTokens(BLOCK_SIZE, i32, i32),
        TokensExhausted,
        ReadMbmiExtFrame,
        StartTileEncode(&'a mut TileInfo, i32, i32, &'a mut aom_writer, usize),
        StopTileEncode(&'a mut aom_writer),
        TileError(&'static CStr),
        Query(TileQuery),
    }

    pub(super) enum TileFfiRes {
        Unit,
        I32(i32),
        I32Pair(i32, i32),
        Bool(bool),
        Cdf2([aom_cdf_prob; 2]),
        PaletteV(i32, i32, i32),
        MbmiExt(MB_MODE_INFO_EXT_FRAME),
    }

    pub(super) trait TileOps {
        fn with_td<R>(&mut self, f: impl FnOnce(&mut ThreadData) -> R) -> R;
        fn with_tile_ctx<R>(&mut self, f: impl FnOnce(&mut FRAME_CONTEXT) -> R) -> R;
        fn with_mi<R>(&mut self, f: impl FnOnce(&mut MB_MODE_INFO) -> R) -> R;
        fn read_tile_frame_info(&self) -> TileFrameInfo;
        #[allow(clippy::too_many_arguments)]
        fn write_lr_sb(
            &mut self,
            w: &mut aom_writer,
            plane: i32,
            mi_row: i32,
            mi_col: i32,
            bsize: BLOCK_SIZE,
            frame_rtype: RestorationType,
            all_lossless: bool,
        );
        fn tile_ffi(&mut self, w: &mut aom_writer, op: TileFfi<'_>) -> TileFfiRes;
    }

    #[inline(always)]
    fn tile_q(ops: &mut impl TileOps, w: &mut aom_writer, q: TileQuery) -> i32 {
        match ops.tile_ffi(w, TileFfi::Query(q)) {
            TileFfiRes::I32(v) => v,
            _ => unreachable!(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    fn write_tx_size_vartx(
        ops: &mut impl TileOps,
        mbmi: &MB_MODE_INFO,
        tx_size: TX_SIZE,
        depth: i32,
        blk_row: i32,
        blk_col: i32,
        w: &mut aom_writer,
    ) {
        let max_blocks_high = tile_q(ops, w, TileQuery::MaxBlockHigh(mbmi.bsize, 0));
        let max_blocks_wide = tile_q(ops, w, TileQuery::MaxBlockWide(mbmi.bsize, 0));
        if blk_row >= max_blocks_high || blk_col >= max_blocks_wide {
            return;
        }
        if depth == MAX_VARTX_DEPTH {
            ops.tile_ffi(
                w,
                TileFfi::TxfmPartUpdate(blk_col, blk_row, tx_size, tx_size),
            );
            return;
        }
        let ctx = tile_q(
            ops,
            w,
            TileQuery::TxfmPartCtx(blk_col, blk_row, mbmi.bsize, tx_size),
        ) as usize;
        let txb_size_index = av1_get_txb_size_index(mbmi.bsize, blk_row, blk_col) as usize;
        if tx_size == mbmi.inter_tx_size[txb_size_index] as TX_SIZE {
            ops.with_tile_ctx(|ec_ctx| {
                write_symbol(w, 0, &mut ec_ctx.txfm_partition_cdf[ctx], 2);
            });
            ops.tile_ffi(
                w,
                TileFfi::TxfmPartUpdate(blk_col, blk_row, tx_size, tx_size),
            );
        } else {
            let sub_txs = sub_tx_size_map[tx_size as usize];
            let bsw = tx_size_wide_unit[sub_txs as usize];
            let bsh = tx_size_high_unit[sub_txs as usize];
            ops.with_tile_ctx(|ec_ctx| {
                write_symbol(w, 1, &mut ec_ctx.txfm_partition_cdf[ctx], 2);
            });
            if u32::from(sub_txs) == TX_4X4 {
                ops.tile_ffi(
                    w,
                    TileFfi::TxfmPartUpdate(blk_col, blk_row, sub_txs, tx_size),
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
                        ops,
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

    #[inline]
    fn write_segment_id(
        ops: &mut impl TileOps,
        fi: &TileFrameInfo,
        w: &mut aom_writer,
        skip_txfm: i32,
    ) {
        if fi.seg.enabled == 0 || fi.seg.update_map == 0 {
            return;
        }
        let TileFfiRes::I32Pair(pred_i, cdf_num) =
            ops.tile_ffi(w, TileFfi::GetSpatialSegPred(fi.skip_over4x4))
        else {
            unreachable!()
        };
        let pred = pred_i as u8;
        let (mi_row, mi_col) = ops.with_td(|td| (td.mb.e_mbd.mi_row, td.mb.e_mbd.mi_col));
        let mbmi = ops.with_mi(|mi| *mi);
        if skip_txfm != 0 {
            c_assert!(
                mbmi_is_inter(&mbmi) || !fi.has_lossless_segment,
                c"is_inter_block(mbmi) || !cpi->enc_seg.has_lossless_segment",
                c"upstream/aom/av1/encoder/bitstream.c",
                476,
                c"write_segment_id"
            );
            ops.tile_ffi(
                w,
                TileFfi::SetSpatialSegId(false, mbmi.bsize, mi_row, mi_col, pred),
            );
            ops.tile_ffi(
                w,
                TileFfi::SetSpatialSegId(true, mbmi.bsize, mi_row, mi_col, pred),
            );
            ops.with_mi(|mi| mi.set_segment_id(pred));
            return;
        }
        let coded_id = neg_interleave(
            i32::from(mbmi.segment_id()),
            i32::from(pred),
            fi.seg.last_active_segid + 1,
        );
        ops.with_tile_ctx(|ec_ctx| {
            write_symbol(
                w,
                coded_id,
                &mut ec_ctx.seg.spatial_pred_seg_cdf[cdf_num as usize],
                MAX_SEGMENTS as usize,
            );
        });
        ops.tile_ffi(
            w,
            TileFfi::SetSpatialSegId(false, mbmi.bsize, mi_row, mi_col, mbmi.segment_id()),
        );
    }

    #[inline]
    fn write_ref_frames(
        ops: &mut impl TileOps,
        fi: &TileFrameInfo,
        mbmi: &MB_MODE_INFO,
        w: &mut aom_writer,
    ) {
        let is_compound = i32::from(mbmi_has_second_ref(mbmi));
        let segment_id = mbmi.segment_id();
        if is_segfeature_active(&fi.seg, segment_id, SEG_LVL_REF_FRAME as u8) {
            c_assert!(
                is_compound == 0,
                c"!is_compound",
                c"upstream/aom/av1/encoder/bitstream.c",
                508,
                c"write_ref_frames"
            );
            c_assert!(
                i32::from(mbmi.ref_frame[0])
                    == segdata(&fi.seg, i32::from(segment_id), SEG_LVL_REF_FRAME as u8),
                c"mbmi->ref_frame[0] == get_segdata(&cm->seg, segment_id, SEG_LVL_REF_FRAME)",
                c"upstream/aom/av1/encoder/bitstream.c",
                510,
                c"write_ref_frames"
            );
            return;
        }
        if is_segfeature_active(&fi.seg, segment_id, SEG_LVL_SKIP as u8)
            || is_segfeature_active(&fi.seg, segment_id, SEG_LVL_GLOBALMV as u8)
        {
            c_assert!(
                is_compound == 0,
                c"!is_compound",
                c"upstream/aom/av1/encoder/bitstream.c",
                513,
                c"write_ref_frames"
            );
            c_assert!(
                i32::from(mbmi.ref_frame[0]) == LAST_FRAME as i32,
                c"mbmi->ref_frame[0] == LAST_FRAME",
                c"upstream/aom/av1/encoder/bitstream.c",
                514,
                c"write_ref_frames"
            );
            return;
        }
        if u32::from(fi.reference_mode) == REFERENCE_MODE_SELECT {
            if is_comp_ref_allowed(mbmi.bsize) != 0 {
                ops.tile_ffi(w, TileFfi::WriteRefCdf(RefCdfKind::RefMode, is_compound));
            }
        } else {
            c_assert!(
                (is_compound == 0) == (u32::from(fi.reference_mode) == SINGLE_REFERENCE),
                c"(!is_compound) == (cm->current_frame.reference_mode == SINGLE_REFERENCE)",
                c"upstream/aom/av1/encoder/bitstream.c",
                523,
                c"write_ref_frames"
            );
        }
        let rf0 = i32::from(mbmi.ref_frame[0]);
        let rf1 = i32::from(mbmi.ref_frame[1]);
        if is_compound != 0 {
            let comp_ref_type = if mbmi_has_uni_comp_refs(mbmi) {
                UNIDIR_COMP_REFERENCE
            } else {
                BIDIR_COMP_REFERENCE
            };
            ops.tile_ffi(
                w,
                TileFfi::WriteRefCdf(RefCdfKind::CompRefType, comp_ref_type as i32),
            );
            if comp_ref_type == UNIDIR_COMP_REFERENCE {
                let bit = i32::from(rf0 == BWDREF_FRAME as i32);
                ops.tile_ffi(w, TileFfi::WriteRefCdf(RefCdfKind::UniCompP, bit));
                if bit == 0 {
                    c_assert!(
                        rf0 == LAST_FRAME as i32,
                        c"mbmi->ref_frame[0] == LAST_FRAME",
                        c"upstream/aom/av1/encoder/bitstream.c",
                        538,
                        c"write_ref_frames"
                    );
                    let bit1 = i32::from(rf1 == LAST3_FRAME as i32 || rf1 == GOLDEN_FRAME as i32);
                    ops.tile_ffi(w, TileFfi::WriteRefCdf(RefCdfKind::UniCompP1, bit1));
                    if bit1 != 0 {
                        let bit2 = i32::from(rf1 == GOLDEN_FRAME as i32);
                        ops.tile_ffi(w, TileFfi::WriteRefCdf(RefCdfKind::UniCompP2, bit2));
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
            ops.tile_ffi(w, TileFfi::WriteRefCdf(RefCdfKind::CompP, bit));
            if bit == 0 {
                ops.tile_ffi(
                    w,
                    TileFfi::WriteRefCdf(RefCdfKind::CompP1, i32::from(rf0 == LAST2_FRAME as i32)),
                );
            } else {
                ops.tile_ffi(
                    w,
                    TileFfi::WriteRefCdf(RefCdfKind::CompP2, i32::from(rf0 == GOLDEN_FRAME as i32)),
                );
            }
            let bit_bwd = i32::from(rf1 == ALTREF_FRAME as i32);
            ops.tile_ffi(w, TileFfi::WriteRefCdf(RefCdfKind::CompBwdP, bit_bwd));
            if bit_bwd == 0 {
                ops.tile_ffi(
                    w,
                    TileFfi::WriteRefCdf(
                        RefCdfKind::CompBwdP1,
                        i32::from(rf1 == ALTREF2_FRAME as i32),
                    ),
                );
            }
        } else {
            let bit0 = i32::from(rf0 <= ALTREF_FRAME as i32 && rf0 >= BWDREF_FRAME as i32);
            ops.tile_ffi(w, TileFfi::WriteRefCdf(RefCdfKind::SingleP1, bit0));
            if bit0 != 0 {
                let bit1 = i32::from(rf0 == ALTREF_FRAME as i32);
                ops.tile_ffi(w, TileFfi::WriteRefCdf(RefCdfKind::SingleP2, bit1));
                if bit1 == 0 {
                    ops.tile_ffi(
                        w,
                        TileFfi::WriteRefCdf(
                            RefCdfKind::SingleP6,
                            i32::from(rf0 == ALTREF2_FRAME as i32),
                        ),
                    );
                }
            } else {
                let bit2 = i32::from(rf0 == LAST3_FRAME as i32 || rf0 == GOLDEN_FRAME as i32);
                ops.tile_ffi(w, TileFfi::WriteRefCdf(RefCdfKind::SingleP3, bit2));
                if bit2 == 0 {
                    ops.tile_ffi(
                        w,
                        TileFfi::WriteRefCdf(
                            RefCdfKind::SingleP4,
                            i32::from(rf0 != LAST_FRAME as i32),
                        ),
                    );
                } else {
                    ops.tile_ffi(
                        w,
                        TileFfi::WriteRefCdf(
                            RefCdfKind::SingleP5,
                            i32::from(rf0 != LAST3_FRAME as i32),
                        ),
                    );
                }
            }
        }
    }

    #[inline]
    fn write_palette_mode_info(
        ops: &mut impl TileOps,
        fi: &TileFrameInfo,
        mbmi: &MB_MODE_INFO,
        is_chroma_ref: bool,
        w: &mut aom_writer,
    ) {
        let bsize = mbmi.bsize;
        c_assert!(
            av1_allow_palette(i32::from(fi.allow_screen_content_tools), bsize) != 0,
            c"av1_allow_palette(cm->features.allow_screen_content_tools, bsize)",
            c"upstream/aom/av1/encoder/bitstream.c",
            776,
            c"write_palette_mode_info"
        );
        let pmi = &mbmi.palette_mode_info;
        let bsize_ctx = av1_get_palette_bsize_ctx(bsize) as usize;
        if u32::from(mbmi.mode) == DC_PRED {
            let n = i32::from(pmi.palette_size[0]);
            let palette_y_mode_ctx = tile_q(ops, w, TileQuery::PaletteModeCtx) as usize;
            ops.with_tile_ctx(|ec_ctx| {
                write_symbol(
                    w,
                    i32::from(n > 0),
                    &mut ec_ctx.palette_y_mode_cdf[bsize_ctx][palette_y_mode_ctx],
                    2,
                );
            });
            if n > 0 {
                ops.with_tile_ctx(|ec_ctx| {
                    write_symbol(
                        w,
                        n - PALETTE_MIN_SIZE,
                        &mut ec_ctx.palette_y_size_cdf[bsize_ctx],
                        PALETTE_SIZES as usize,
                    );
                });
                let mut cache_color_found = [0u8; 16];
                let mut out_cache_colors = [0i32; 8];
                let TileFfiRes::I32Pair(n_cache, n_out_cache) = ops.tile_ffi(
                    w,
                    TileFfi::PaletteIndexCache(0, n, &mut cache_color_found, &mut out_cache_colors),
                ) else {
                    unreachable!()
                };
                let mut n_in_cache = 0;
                for &found in &cache_color_found[..n_cache as usize] {
                    if n_in_cache >= n {
                        break;
                    }
                    write_bit(w, i32::from(found));
                    n_in_cache += i32::from(found);
                }
                c_assert!(
                    n_in_cache + n_out_cache == n,
                    c"n_in_cache + n_out_cache == n",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    704,
                    c"write_palette_colors_y"
                );
                delta_encode_palette_colors(
                    &out_cache_colors[..n_out_cache as usize],
                    fi.bit_depth,
                    1,
                    w,
                );
            }
        }
        if fi.num_planes > 1 && u32::from(mbmi.uv_mode) == UV_DC_PRED && is_chroma_ref {
            let n = i32::from(pmi.palette_size[1]);
            let palette_uv_mode_ctx = usize::from(pmi.palette_size[0] > 0);
            ops.with_tile_ctx(|ec_ctx| {
                write_symbol(
                    w,
                    i32::from(n > 0),
                    &mut ec_ctx.palette_uv_mode_cdf[palette_uv_mode_ctx],
                    2,
                );
            });
            if n > 0 {
                ops.with_tile_ctx(|ec_ctx| {
                    write_symbol(
                        w,
                        n - PALETTE_MIN_SIZE,
                        &mut ec_ctx.palette_uv_size_cdf[bsize_ctx],
                        PALETTE_SIZES as usize,
                    );
                });
                let mut cache_color_found = [0u8; 16];
                let mut out_cache_colors = [0i32; 8];
                let TileFfiRes::I32Pair(n_cache, n_out_cache) = ops.tile_ffi(
                    w,
                    TileFfi::PaletteIndexCache(1, n, &mut cache_color_found, &mut out_cache_colors),
                ) else {
                    unreachable!()
                };
                let mut n_in_cache = 0;
                for &found in &cache_color_found[..n_cache as usize] {
                    if n_in_cache >= n {
                        break;
                    }
                    write_bit(w, i32::from(found));
                    n_in_cache += i32::from(found);
                }
                delta_encode_palette_colors(
                    &out_cache_colors[..n_out_cache as usize],
                    fi.bit_depth,
                    0,
                    w,
                );
                let TileFfiRes::PaletteV(bits_v, zero_count, min_bits_v) =
                    ops.tile_ffi(w, TileFfi::PaletteVInfo(fi.bit_depth))
                else {
                    unreachable!()
                };
                write_palette_colors_v(
                    &pmi.palette_colors[16..16 + n as usize],
                    fi.bit_depth,
                    bits_v,
                    zero_count,
                    min_bits_v,
                    w,
                );
            }
        }
    }

    #[inline]
    fn write_intra_prediction_modes(
        ops: &mut impl TileOps,
        fi: &TileFrameInfo,
        is_keyframe: bool,
        w: &mut aom_writer,
    ) {
        let mbmi = ops.with_mi(|mi| *mi);
        let is_chroma_ref = ops.with_td(|td| td.mb.e_mbd.is_chroma_ref);
        let mode = mbmi.mode;
        let bsize = mbmi.bsize;
        if is_keyframe {
            c_assert!(
                !mbmi_is_intrabc(&mbmi),
                c"!is_intrabc_block(mi)",
                c"upstream/aom/av1/encoder/bitstream.c",
                81,
                c"write_intra_y_mode_kf"
            );
            ops.tile_ffi(
                w,
                TileFfi::WriteRefCdf(RefCdfKind::YModeKf, i32::from(mode)),
            );
        } else {
            ops.with_tile_ctx(|ec_ctx| write_intra_y_mode_nonkf(ec_ctx, bsize, mode, w));
        }
        let use_angle_delta = av1_use_angle_delta(bsize) != 0;
        if use_angle_delta && av1_is_directional_mode(mode) != 0 {
            ops.with_tile_ctx(|ec_ctx| {
                write_angle_delta(
                    w,
                    i32::from(mbmi.angle_delta[PLANE_TYPE_Y as usize]),
                    &mut ec_ctx.angle_delta_cdf[(u32::from(mode) - V_PRED) as usize],
                );
            });
        }
        if fi.monochrome == 0 && is_chroma_ref {
            let uv_mode = mbmi.uv_mode;
            let cfl_allowed = tile_q(ops, w, TileQuery::IsCflAllowed) as u8;
            ops.with_tile_ctx(|ec_ctx| {
                write_intra_uv_mode(ec_ctx, uv_mode, mode, cfl_allowed, w);
                if u32::from(uv_mode) == UV_CFL_PRED {
                    write_cfl_alphas(ec_ctx, mbmi.cfl_alpha_idx, mbmi.cfl_alpha_signs, w);
                }
            });
            let intra_mode = get_uv_mode(uv_mode);
            if use_angle_delta && av1_is_directional_mode(intra_mode) != 0 {
                ops.with_tile_ctx(|ec_ctx| {
                    write_angle_delta(
                        w,
                        i32::from(mbmi.angle_delta[PLANE_TYPE_UV as usize]),
                        &mut ec_ctx.angle_delta_cdf[(u32::from(intra_mode) - V_PRED) as usize],
                    );
                });
            }
        }
        if av1_allow_palette(i32::from(fi.allow_screen_content_tools), bsize) != 0 {
            write_palette_mode_info(ops, fi, &mbmi, is_chroma_ref, w);
        }
        if tile_q(ops, w, TileQuery::FilterIntraAllowed) != 0 {
            let use_fi = mbmi.filter_intra_mode_info.use_filter_intra;
            ops.with_tile_ctx(|ec_ctx| {
                write_symbol(
                    w,
                    i32::from(use_fi),
                    &mut ec_ctx.filter_intra_cdfs[bsize as usize],
                    2,
                );
                if use_fi != 0 {
                    write_symbol(
                        w,
                        i32::from(mbmi.filter_intra_mode_info.filter_intra_mode),
                        &mut ec_ctx.filter_intra_mode_cdf,
                        FILTER_INTRA_MODES as usize,
                    );
                }
            });
        }
    }

    #[inline]
    fn write_cdef_and_delta_q(
        ops: &mut impl TileOps,
        fi: &TileFrameInfo,
        skip: i32,
        w: &mut aom_writer,
    ) {
        let (mi_row, mi_col) = ops.with_td(|td| (td.mb.e_mbd.mi_row, td.mb.e_mbd.mi_col));
        let sb_mask = fi.mib_size - 1;
        if !fi.coded_lossless && !fi.allow_intrabc {
            if (mi_row & sb_mask) == 0 && (mi_col & sb_mask) == 0 {
                ops.with_td(|td| td.mb.e_mbd.cdef_transmitted = [false; 4]);
            }
            let cdef_size = 1 << (6 - MI_SIZE_LOG2);
            let cdef_unit_row_in_sb = i32::from((mi_row & cdef_size) != 0);
            let cdef_unit_col_in_sb = i32::from((mi_col & cdef_size) != 0);
            let index = if fi.sb_size == BLOCK_128X128 {
                (cdef_unit_col_in_sb + 2 * cdef_unit_row_in_sb) as usize
            } else {
                0
            };
            let already = ops.with_td(|td| td.mb.e_mbd.cdef_transmitted[index]);
            if !already && skip == 0 {
                let first_block_mask = !(cdef_size - 1);
                let cdef_str = tile_q(
                    ops,
                    w,
                    TileQuery::CdefStrengthAt(mi_row & first_block_mask, mi_col & first_block_mask),
                );
                write_literal(w, cdef_str, fi.cdef_bits);
                ops.with_td(|td| td.mb.e_mbd.cdef_transmitted[index] = true);
            }
        }
        let dqi = &fi.delta_q_info;
        if dqi.delta_q_present_flag != 0 {
            let mbmi = ops.with_mi(|mi| *mi);
            let super_block_upper_left = (mi_row & sb_mask) == 0 && (mi_col & sb_mask) == 0;
            if (mbmi.bsize != fi.sb_size || skip == 0) && super_block_upper_left {
                c_assert!(
                    mbmi.current_qindex > 0,
                    c"mbmi->current_qindex > 0",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    974,
                    c"write_delta_q_params"
                );
                let cur_base_q = ops.with_td(|td| td.mb.e_mbd.current_base_qindex);
                let reduced_delta_qindex = (mbmi.current_qindex - cur_base_q) / dqi.delta_q_res;
                ops.with_tile_ctx(|ec_ctx| write_delta_qindex(ec_ctx, reduced_delta_qindex, w));
                ops.with_td(|td| td.mb.e_mbd.current_base_qindex = mbmi.current_qindex);
                if dqi.delta_lf_present_flag != 0 {
                    if dqi.delta_lf_multi != 0 {
                        let frame_lf_count = if fi.num_planes > 1 {
                            FRAME_LF_COUNT
                        } else {
                            FRAME_LF_COUNT - 2
                        };
                        for lf_id in 0..frame_lf_count {
                            let xd_lf = ops.with_td(|td| td.mb.e_mbd.delta_lf[lf_id as usize]);
                            let reduced = (i32::from(mbmi.delta_lf[lf_id as usize])
                                - i32::from(xd_lf))
                                / dqi.delta_lf_res;
                            ops.with_tile_ctx(|ec_ctx| {
                                write_delta_lflevel(ec_ctx, fi.num_planes, lf_id, reduced, 1, w);
                            });
                            ops.with_td(|td| {
                                td.mb.e_mbd.delta_lf[lf_id as usize] = mbmi.delta_lf[lf_id as usize]
                            });
                        }
                    } else {
                        let xd_lf = ops.with_td(|td| td.mb.e_mbd.delta_lf_from_base);
                        let reduced = (i32::from(mbmi.delta_lf_from_base) - i32::from(xd_lf))
                            / dqi.delta_lf_res;
                        ops.with_tile_ctx(|ec_ctx| {
                            write_delta_lflevel(ec_ctx, fi.num_planes, -1, reduced, 0, w);
                        });
                        ops.with_td(|td| td.mb.e_mbd.delta_lf_from_base = mbmi.delta_lf_from_base);
                    }
                }
            }
        }
    }

    #[inline]
    fn write_mbmi_b<O: TileOps>(ops: &mut O, fi: &TileFrameInfo, w: &mut aom_writer) {
        let seg = &fi.seg;
        if fi.frame_is_intra_only {
            if seg.segid_preskip != 0 && seg.update_map != 0 {
                write_segment_id(ops, fi, w, 0);
            }
            let mbmi = ops.with_mi(|mi| *mi);
            let skip = if is_segfeature_active(seg, mbmi.segment_id(), SEG_LVL_SKIP as u8) {
                1
            } else {
                let skip_txfm = i32::from(mbmi.skip_txfm);
                let ctx = tile_q(ops, w, TileQuery::SkipTxfmCtx) as usize;
                ops.with_tile_ctx(|ec_ctx| {
                    write_symbol(w, skip_txfm, &mut ec_ctx.skip_txfm_cdfs[ctx], 2);
                });
                skip_txfm
            };
            if seg.segid_preskip == 0 && seg.update_map != 0 {
                write_segment_id(ops, fi, w, skip);
            }
            write_cdef_and_delta_q(ops, fi, skip, w);
            if fi.allow_intrabc {
                let use_intrabc = i32::from(mbmi_is_intrabc(&mbmi));
                ops.with_tile_ctx(|ec_ctx| {
                    write_symbol(w, use_intrabc, &mut ec_ctx.intrabc_cdf, 2);
                });
                if use_intrabc != 0 {
                    c_assert!(
                        u32::from(mbmi.mode) == DC_PRED,
                        c"mbmi->mode == DC_PRED",
                        c"upstream/aom/av1/encoder/bitstream.c",
                        1259,
                        c"write_intrabc_info"
                    );
                    c_assert!(
                        u32::from(mbmi.uv_mode) == UV_DC_PRED,
                        c"mbmi->uv_mode == UV_DC_PRED",
                        c"upstream/aom/av1/encoder/bitstream.c",
                        1260,
                        c"write_intrabc_info"
                    );
                    c_assert!(
                        u32::from(mbmi.motion_mode) == SIMPLE_TRANSLATION,
                        c"mbmi->motion_mode == SIMPLE_TRANSLATION",
                        c"upstream/aom/av1/encoder/bitstream.c",
                        1261,
                        c"write_intrabc_info"
                    );
                    ops.tile_ffi(w, TileFfi::EncodeDv);
                    return;
                }
            }
            write_intra_prediction_modes(ops, fi, true, w);
            return;
        }

        let mbmi_init = ops.with_mi(|mi| *mi);
        ops.tile_ffi(
            w,
            TileFfi::SetRefPtrs(mbmi_init.ref_frame[0], mbmi_init.ref_frame[1]),
        );
        let mode = mbmi_init.mode;
        let segment_id = mbmi_init.segment_id();
        let bsize = mbmi_init.bsize;
        let allow_hp = i32::from(fi.allow_high_precision_mv);
        let is_inter = i32::from(mbmi_is_inter(&mbmi_init));
        let is_compound = i32::from(mbmi_has_second_ref(&mbmi_init));
        let (mi_row, mi_col) = ops.with_td(|td| (td.mb.e_mbd.mi_row, td.mb.e_mbd.mi_col));

        if seg.update_map != 0 && seg.segid_preskip != 0 {
            if seg.temporal_update != 0 {
                let pred_flag = i32::from(mbmi_init.seg_id_predicted());
                let ctx = tile_q(ops, w, TileQuery::PredSegIdCtx) as usize;
                ops.with_tile_ctx(|ec_ctx| {
                    write_symbol(w, pred_flag, &mut ec_ctx.seg.pred_cdf[ctx], 2);
                });
                if pred_flag == 0 {
                    write_segment_id(ops, fi, w, 0);
                } else {
                    ops.tile_ffi(
                        w,
                        TileFfi::SetSpatialSegId(false, bsize, mi_row, mi_col, segment_id),
                    );
                }
            } else {
                write_segment_id(ops, fi, w, 0);
            }
        }

        // write_skip_mode
        if fi.skip_mode_flag != 0 && !is_segfeature_active(seg, segment_id, SEG_LVL_SKIP as u8) {
            let skip_mode = i32::from(mbmi_init.skip_mode());
            if is_comp_ref_allowed(bsize) == 0 {
                c_assert!(
                    skip_mode == 0,
                    c"!skip_mode",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    248,
                    c"write_skip_mode"
                );
            } else if is_segfeature_active(seg, segment_id, SEG_LVL_REF_FRAME as u8)
                || is_segfeature_active(seg, segment_id, SEG_LVL_GLOBALMV as u8)
            {
                c_assert!(
                    skip_mode == 0,
                    c"!skip_mode",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    256,
                    c"write_skip_mode"
                );
            } else {
                let ctx = tile_q(ops, w, TileQuery::SkipModeCtx) as usize;
                ops.with_tile_ctx(|ec_ctx| {
                    write_symbol(w, skip_mode, &mut ec_ctx.skip_mode_cdfs[ctx], 2);
                });
            }
        }

        c_assert!(
            mbmi_init.skip_mode() == 0 || mbmi_init.skip_txfm != 0,
            c"IMPLIES(mbmi->skip_mode, mbmi->skip_txfm)",
            c"upstream/aom/av1/encoder/bitstream.c",
            1114,
            c"pack_inter_mode_mvs"
        );
        let skip = if mbmi_init.skip_mode() != 0
            || is_segfeature_active(seg, segment_id, SEG_LVL_SKIP as u8)
        {
            1
        } else {
            let skip_txfm = i32::from(mbmi_init.skip_txfm);
            let ctx = tile_q(ops, w, TileQuery::SkipTxfmCtx) as usize;
            ops.with_tile_ctx(|ec_ctx| {
                write_symbol(w, skip_txfm, &mut ec_ctx.skip_txfm_cdfs[ctx], 2);
            });
            skip_txfm
        };

        // post-skip inter segment id
        if seg.update_map != 0 && seg.segid_preskip == 0 {
            if skip != 0 {
                write_segment_id(ops, fi, w, 1);
                if seg.temporal_update != 0 {
                    ops.with_mi(|mi| mi.set_seg_id_predicted(0));
                }
            } else if seg.temporal_update != 0 {
                let pred_flag = i32::from(mbmi_init.seg_id_predicted());
                let ctx = tile_q(ops, w, TileQuery::PredSegIdCtx) as usize;
                ops.with_tile_ctx(|ec_ctx| {
                    write_symbol(w, pred_flag, &mut ec_ctx.seg.pred_cdf[ctx], 2);
                });
                if pred_flag == 0 {
                    write_segment_id(ops, fi, w, 0);
                } else {
                    let cur_seg = ops.with_mi(|mi| mi.segment_id());
                    ops.tile_ffi(
                        w,
                        TileFfi::SetSpatialSegId(false, bsize, mi_row, mi_col, cur_seg),
                    );
                }
            } else {
                write_segment_id(ops, fi, w, 0);
            }
        }

        write_cdef_and_delta_q(ops, fi, skip, w);

        if mbmi_init.skip_mode() == 0 {
            let seg_id_now = ops.with_mi(|mi| mi.segment_id());
            if !is_segfeature_active(seg, seg_id_now, SEG_LVL_REF_FRAME as u8) {
                if is_segfeature_active(seg, seg_id_now, SEG_LVL_GLOBALMV as u8) {
                    c_assert!(
                        is_inter != 0,
                        c"is_inter",
                        c"upstream/aom/av1/encoder/bitstream.c",
                        269,
                        c"write_is_inter"
                    );
                } else {
                    let ctx = tile_q(ops, w, TileQuery::IntraInterCtx) as usize;
                    ops.with_tile_ctx(|ec_ctx| {
                        write_symbol(w, is_inter, &mut ec_ctx.intra_inter_cdf[ctx], 2);
                    });
                }
            }
        } else {
            return;
        }

        if is_inter == 0 {
            write_intra_prediction_modes(ops, fi, false, w);
            return;
        }

        let mbmi = ops.with_mi(|mi| *mi);
        ops.tile_ffi(w, TileFfi::CollectNbRefCounts);
        write_ref_frames(ops, fi, &mbmi, w);
        let TileFfiRes::MbmiExt(mbmi_ext) = ops.tile_ffi(w, TileFfi::ReadMbmiExtFrame) else {
            unreachable!()
        };
        let mode_ctx = mode_context_analyzer(mbmi_ext.mode_context, mbmi.ref_frame[1]);
        if !is_segfeature_active(seg, segment_id, SEG_LVL_SKIP as u8) {
            if is_inter_compound_mode(mode) != 0 {
                ops.with_tile_ctx(|ec_ctx| write_inter_compound_mode(ec_ctx, w, mode, mode_ctx));
            } else if is_inter_singleref_mode(mode) != 0 {
                ops.with_tile_ctx(|ec_ctx| write_inter_mode(w, mode, ec_ctx, mode_ctx));
            }
            if u32::from(mode) == NEWMV
                || u32::from(mode) == NEW_NEWMV
                || have_nearmv_in_inter_mode(mode) != 0
            {
                ops.with_tile_ctx(|ec_ctx| {
                    write_drl_idx(
                        ec_ctx,
                        mode,
                        i32::from(mbmi.ref_mv_idx()),
                        i32::from(mbmi_ext.ref_mv_count),
                        &mbmi_ext.weight,
                        w,
                    );
                });
            } else {
                c_assert!(
                    mbmi.ref_mv_idx() == 0,
                    c"mbmi->ref_mv_idx == 0",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    1150,
                    c"pack_inter_mode_mvs"
                );
            }
        }

        let get_ref_mv_i = |ops: &mut O, w: &mut aom_writer, ref_idx: i32| -> int_mv {
            let mut ref_mv_idx = i32::from(mbmi.ref_mv_idx());
            if u32::from(mode) == NEAR_NEWMV || u32::from(mode) == NEW_NEARMV {
                c_assert!(
                    mbmi_has_second_ref(&mbmi),
                    c"has_second_ref(mbmi)",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    1085,
                    c"get_ref_mv"
                );
                ref_mv_idx += 1;
            }
            let rft = tile_q(ops, w, TileQuery::RefFrameType(mbmi.ref_frame)) as usize;
            get_ref_mv_from_stack(ref_idx, mbmi.ref_frame[1], rft, ref_mv_idx, &mbmi_ext)
        };

        if u32::from(mode) == NEWMV || u32::from(mode) == NEW_NEWMV {
            for ref_i in 0..(1 + is_compound) {
                let ref_mv = get_ref_mv_i(ops, w, ref_i);
                ops.tile_ffi(w, TileFfi::EncodeMv(ref_i as usize, ref_mv, allow_hp));
            }
        } else if u32::from(mode) == NEAREST_NEWMV || u32::from(mode) == NEAR_NEWMV {
            let ref_mv = get_ref_mv_i(ops, w, 1);
            ops.tile_ffi(w, TileFfi::EncodeMv(1, ref_mv, allow_hp));
        } else if u32::from(mode) == NEW_NEARESTMV || u32::from(mode) == NEW_NEARMV {
            let ref_mv = get_ref_mv_i(ops, w, 0);
            ops.tile_ffi(w, TileFfi::EncodeMv(0, ref_mv, allow_hp));
        }

        if u32::from(fi.reference_mode) != COMPOUND_REFERENCE
            && fi.enable_interintra_compound != 0
            && crate::av1::common::blockd::is_interintra_allowed_bsize(mbmi.bsize) != 0
            && crate::av1::common::blockd::is_interintra_allowed_mode(mbmi.mode) != 0
            && crate::av1::common::blockd::interintra_allowed_ref(&mbmi.ref_frame)
        {
            ops.with_tile_ctx(|ec_ctx| {
                write_interintra_mode_info(
                    bsize,
                    i32::from(mbmi.ref_frame[1]) == INTRA_FRAME as i32,
                    mbmi.interintra_mode,
                    av1_is_wedge_used(bsize) != 0,
                    mbmi.use_wedge_interintra() != 0,
                    mbmi.interintra_wedge_index,
                    ec_ctx,
                    w,
                );
            });
        }

        if i32::from(mbmi.ref_frame[1]) != INTRA_FRAME as i32 {
            let last_allowed = if fi.switchable_motion_mode {
                tile_q(ops, w, TileQuery::MotionModeAllowed(fi.allow_warped_motion)) as MOTION_MODE
            } else {
                SIMPLE_TRANSLATION as MOTION_MODE
            };
            ops.with_tile_ctx(|ec_ctx| {
                write_motion_mode(last_allowed, mbmi.motion_mode, bsize, ec_ctx, w);
            });
        }

        if is_compound != 0 {
            let masked_compound_used =
                is_any_masked_compound_used(bsize) != 0 && fi.enable_masked_compound != 0;
            let ctx_comp_group_idx = if masked_compound_used {
                tile_q(ops, w, TileQuery::CompGroupIdxCtx) as usize
            } else {
                0
            };
            let comp_index_ctx = if mbmi.comp_group_idx() == 0 && fi.enable_dist_wtd_comp != 0 {
                tile_q(ops, w, TileQuery::CompIndexCtx) as usize
            } else {
                0
            };
            ops.with_tile_ctx(|ec_ctx| {
                write_compound_type_info(
                    bsize,
                    fi.reference_mode,
                    mode,
                    mbmi.motion_mode,
                    masked_compound_used,
                    is_interinter_compound_used(COMPOUND_WEDGE as COMPOUND_TYPE, bsize) != 0,
                    mbmi.comp_group_idx(),
                    ctx_comp_group_idx,
                    mbmi.compound_idx(),
                    fi.enable_dist_wtd_comp,
                    comp_index_ctx,
                    &mbmi.interinter_comp,
                    ec_ctx,
                    w,
                );
            });
        }

        if tile_q(ops, w, TileQuery::IsInterpNeeded) == 0 {
            let filters = av1_broadcast_interp_filter(av1_unswitchable_filter(fi.interp_filter));
            let a = tile_q(ops, w, TileQuery::InterpFiltersAsInt(mbmi.interp_filters));
            let b = tile_q(ops, w, TileQuery::InterpFiltersAsInt(filters));
            c_assert!(
                a == b,
                c"mbmi->interp_filters.as_int == filters.as_int",
                c"upstream/aom/av1/encoder/bitstream.c",
                634,
                c"write_mb_interp_filter"
            );
        } else if fi.interp_filter == SWITCHABLE {
            for dir in 0..2 {
                let ctx = tile_q(ops, w, TileQuery::SwitchableInterpCtx(dir)) as usize;
                let filter = av1_extract_interp_filter(mbmi.interp_filters, dir);
                ops.with_tile_ctx(|ec_ctx| {
                    write_symbol(
                        w,
                        i32::from(filter),
                        &mut ec_ctx.switchable_interp_cdf[ctx],
                        SWITCHABLE_FILTERS as usize,
                    );
                });
                ops.with_td(|td| td.interp_filter_selected[filter as usize] += 1);
                if fi.enable_dual_filter == 0 {
                    break;
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    fn write_modes_b(
        ops: &mut impl TileOps,
        fi: &TileFrameInfo,
        tile: TileInfo,
        w: &mut aom_writer,
        mi_row: i32,
        mi_col: i32,
    ) {
        ops.tile_ffi(w, TileFfi::SetupBlock(tile, mi_row, mi_col));
        let mbmi_init = ops.with_mi(|mi| *mi);
        let bsize = mbmi_init.bsize;
        c_assert!(
            bsize <= fi.sb_size || (bsize >= BLOCK_SIZES && bsize < BLOCK_SIZES_ALL),
            c"bsize <= cm->seq_params->sb_size || (bsize >= BLOCK_SIZES && bsize < BLOCK_SIZES_ALL)",
            c"upstream/aom/av1/encoder/bitstream.c",
            1505,
            c"write_modes_b"
        );

        write_mbmi_b(ops, fi, w);

        let mbmi = ops.with_mi(|mi| *mi);
        let (is_chroma_ref, xd_width, xd_height, lossless, plane_ss) = ops.with_td(|td| {
            let xd = &td.mb.e_mbd;
            (
                xd.is_chroma_ref,
                i32::from(xd.width),
                i32::from(xd.height),
                xd.lossless,
                [
                    (xd.plane[0].subsampling_x, xd.plane[0].subsampling_y),
                    (xd.plane[1].subsampling_x, xd.plane[1].subsampling_y),
                    (xd.plane[2].subsampling_x, xd.plane[2].subsampling_y),
                ],
            )
        });
        let max_pal_planes = fi.num_planes.min(2);
        for plane in 0..max_pal_planes {
            let palette_size_plane = mbmi.palette_mode_info.palette_size[plane as usize];
            c_assert!(
                mbmi.skip_mode() == 0 || palette_size_plane == 0,
                c"!mbmi->skip_mode || !palette_size_plane",
                c"upstream/aom/av1/encoder/bitstream.c",
                1521,
                c"write_modes_b"
            );
            if palette_size_plane > 0 {
                c_assert!(
                    mbmi.use_intrabc() == 0,
                    c"mbmi->use_intrabc == 0",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    1523,
                    c"write_modes_b"
                );
                c_assert!(
                    av1_allow_palette(i32::from(fi.allow_screen_content_tools), bsize) != 0,
                    c"av1_allow_palette(cm->features.allow_screen_content_tools, mbmi->bsize)",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    1525,
                    c"write_modes_b"
                );
                c_assert!(
                    plane == 0 || is_chroma_ref,
                    c"!plane || xd->is_chroma_ref",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    1526,
                    c"write_modes_b"
                );
                ops.tile_ffi(
                    w,
                    TileFfi::PackPaletteTokens(bsize, plane, i32::from(palette_size_plane)),
                );
            }
        }

        let is_inter_tx = mbmi_is_inter(&mbmi);
        let skip_txfm = i32::from(mbmi.skip_txfm);
        let segment_id = mbmi.segment_id();
        if u32::from(fi.tx_mode) == TX_MODE_SELECT
            && block_signals_txsize(bsize) != 0
            && !(is_inter_tx && skip_txfm != 0)
            && lossless[segment_id as usize] == 0
        {
            if is_inter_tx {
                let max_tx_size = tile_q(ops, w, TileQuery::VartxMaxTxSize(bsize, 0)) as TX_SIZE;
                let txbh = tx_size_high_unit[max_tx_size as usize];
                let txbw = tx_size_wide_unit[max_tx_size as usize];
                let width = i32::from(mi_size_wide[bsize as usize]);
                let height = i32::from(mi_size_high[bsize as usize]);
                let mut idy = 0;
                while idy < height {
                    let mut idx = 0;
                    while idx < width {
                        write_tx_size_vartx(ops, &mbmi, max_tx_size, 0, idy, idx, w);
                        idx += txbw;
                    }
                    idy += txbh;
                }
            } else {
                let tx_size = mbmi.tx_size;
                let tx_size_ctx = tile_q(ops, w, TileQuery::TxSizeCtx) as usize;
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
                    !mbmi_is_inter(&mbmi),
                    c"!is_inter_block(mbmi)",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    217,
                    c"write_selected_tx_size"
                );
                let rect_ok =
                    is_rect_tx(tx_size) == 0 || tile_q(ops, w, TileQuery::IsRectTxAllowed) != 0;
                c_assert!(
                    rect_ok,
                    c"IMPLIES(is_rect_tx(tx_size), is_rect_tx_allowed(xd, mbmi))",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    218,
                    c"write_selected_tx_size"
                );
                ops.with_tile_ctx(|tile_ctx| {
                    write_symbol(
                        w,
                        depth,
                        &mut tile_ctx.tx_size_cdf[tx_size_cat][tx_size_ctx],
                        (max_depths + 1) as usize,
                    );
                });
                ops.tile_ffi(w, TileFfi::SetTxfmCtxs(tx_size, xd_width, xd_height, 0));
            }
        } else {
            ops.tile_ffi(
                w,
                TileFfi::SetTxfmCtxs(
                    mbmi.tx_size,
                    xd_width,
                    xd_height,
                    i32::from(skip_txfm != 0 && is_inter_tx),
                ),
            );
        }

        if mbmi.skip_txfm == 0 {
            let start = aom_tell_size(w);
            if !is_inter_tx {
                ops.tile_ffi(w, TileFfi::WriteIntraCoeffsMb(bsize));
            } else {
                let mut block = [0i32; 3];
                let num_4x4_w = i32::from(mi_size_wide[bsize as usize]);
                let num_4x4_h = i32::from(mi_size_high[bsize as usize]);
                let mu_blocks_wide = num_4x4_w.min(i32::from(mi_size_wide[BLOCK_64X64 as usize]));
                let mu_blocks_high = num_4x4_h.min(i32::from(mi_size_high[BLOCK_64X64 as usize]));
                let inter_tx_size = mbmi.inter_tx_size;
                let mut row = 0;
                while row < num_4x4_h {
                    let mut col = 0;
                    while col < num_4x4_w {
                        for plane in 0..fi.num_planes {
                            if plane != 0 && !is_chroma_ref {
                                break;
                            }
                            let (ss_x, ss_y) = plane_ss[plane as usize];
                            let plane_bsize = get_plane_block_size(bsize, ss_x, ss_y);
                            let max_tx_size =
                                tile_q(ops, w, TileQuery::VartxMaxTxSize(plane_bsize, plane))
                                    as TX_SIZE;
                            let chroma_tx_size = if plane != 0 {
                                av1_get_max_uv_txsize(bsize, ss_x, ss_y)
                            } else {
                                TX_4X4 as TX_SIZE
                            };
                            let spec = PackTxbWalkSpec {
                                plane,
                                plane_bsize,
                                max_blocks_high: tile_q(
                                    ops,
                                    w,
                                    TileQuery::MaxBlockHigh(plane_bsize, plane),
                                ),
                                max_blocks_wide: tile_q(
                                    ops,
                                    w,
                                    TileQuery::MaxBlockWide(plane_bsize, plane),
                                ),
                                chroma_tx_size,
                                inter_tx_size: &inter_tx_size,
                            };
                            walk_inter_txb_coeff(
                                &spec,
                                ss_x,
                                ss_y,
                                max_tx_size,
                                row,
                                col,
                                &mut block[plane as usize],
                                |blk, blk_row, blk_col, txs| {
                                    ops.tile_ffi(
                                        w,
                                        TileFfi::WriteCoeffsTxb(blk_row, blk_col, plane, blk, txs),
                                    );
                                },
                            );
                        }
                        col += mu_blocks_wide;
                    }
                    row += mu_blocks_high;
                }
            }
            let end = aom_tell_size(w);
            ops.with_td(|td| td.coefficient_size += end - start);
        }
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    fn write_modes_sb(
        ops: &mut impl TileOps,
        fi: &TileFrameInfo,
        tile: TileInfo,
        w: &mut aom_writer,
        mi_row: i32,
        mi_col: i32,
        bsize: BLOCK_SIZE,
    ) {
        c_assert!(
            bsize < BLOCK_SIZES_ALL,
            c"bsize < BLOCK_SIZES_ALL",
            c"upstream/aom/av1/encoder/bitstream.c",
            1617,
            c"write_modes_sb"
        );
        let hbs = i32::from(mi_size_wide[bsize as usize]) / 2;
        let quarter_step = i32::from(mi_size_wide[bsize as usize]) / 4;
        let partition =
            tile_q(ops, w, TileQuery::GetPartition(mi_row, mi_col, bsize)) as PARTITION_TYPE;
        let subsize = get_partition_subsize(bsize, partition);
        if mi_row >= fi.mi_rows || mi_col >= fi.mi_cols {
            return;
        }
        for plane in 0..fi.num_planes {
            let frame_rtype = fi.rst_types[plane as usize];
            if frame_rtype != RESTORE_NONE {
                ops.write_lr_sb(
                    w,
                    plane,
                    mi_row,
                    mi_col,
                    bsize,
                    frame_rtype,
                    fi.all_lossless,
                );
            }
        }
        if bsize >= BLOCK_8X8 {
            let has_rows = mi_row + hbs < fi.mi_rows;
            let has_cols = mi_col + hbs < fi.mi_cols;
            let ctx = tile_q(ops, w, TileQuery::PartitionPlaneCtx(mi_row, mi_col, bsize)) as usize;
            if !has_rows && !has_cols {
                c_assert!(
                    u32::from(partition) == PARTITION_SPLIT,
                    c"p == PARTITION_SPLIT",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    1586,
                    c"write_partition"
                );
            } else if has_rows && has_cols {
                ops.with_tile_ctx(|ec_ctx| {
                    write_symbol(
                        w,
                        i32::from(partition),
                        &mut ec_ctx.partition_cdf[ctx],
                        partition_cdf_length(bsize) as usize,
                    );
                });
            } else if !has_rows && has_cols {
                c_assert!(
                    u32::from(partition) == PARTITION_SPLIT
                        || u32::from(partition) == PARTITION_HORZ,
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
                let TileFfiRes::Cdf2(cdf) =
                    ops.tile_ffi(w, TileFfi::PartitionGather(true, ctx, bsize))
                else {
                    unreachable!()
                };
                write_cdf(w, i32::from(u32::from(partition) == PARTITION_SPLIT), &cdf);
            } else {
                c_assert!(
                    has_rows && !has_cols,
                    c"has_rows && !has_cols",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    1600,
                    c"write_partition"
                );
                c_assert!(
                    u32::from(partition) == PARTITION_SPLIT
                        || u32::from(partition) == PARTITION_VERT,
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
                let TileFfiRes::Cdf2(cdf) =
                    ops.tile_ffi(w, TileFfi::PartitionGather(false, ctx, bsize))
                else {
                    unreachable!()
                };
                write_cdf(w, i32::from(u32::from(partition) == PARTITION_SPLIT), &cdf);
            }
        }
        match u32::from(partition) {
            PARTITION_NONE => write_modes_b(ops, fi, tile, w, mi_row, mi_col),
            PARTITION_HORZ => {
                write_modes_b(ops, fi, tile, w, mi_row, mi_col);
                if mi_row + hbs < fi.mi_rows {
                    write_modes_b(ops, fi, tile, w, mi_row + hbs, mi_col);
                }
            }
            PARTITION_VERT => {
                write_modes_b(ops, fi, tile, w, mi_row, mi_col);
                if mi_col + hbs < fi.mi_cols {
                    write_modes_b(ops, fi, tile, w, mi_row, mi_col + hbs);
                }
            }
            PARTITION_SPLIT => {
                write_modes_sb(ops, fi, tile, w, mi_row, mi_col, subsize);
                write_modes_sb(ops, fi, tile, w, mi_row, mi_col + hbs, subsize);
                write_modes_sb(ops, fi, tile, w, mi_row + hbs, mi_col, subsize);
                write_modes_sb(ops, fi, tile, w, mi_row + hbs, mi_col + hbs, subsize);
            }
            PARTITION_HORZ_A => {
                write_modes_b(ops, fi, tile, w, mi_row, mi_col);
                write_modes_b(ops, fi, tile, w, mi_row, mi_col + hbs);
                write_modes_b(ops, fi, tile, w, mi_row + hbs, mi_col);
            }
            PARTITION_HORZ_B => {
                write_modes_b(ops, fi, tile, w, mi_row, mi_col);
                write_modes_b(ops, fi, tile, w, mi_row + hbs, mi_col);
                write_modes_b(ops, fi, tile, w, mi_row + hbs, mi_col + hbs);
            }
            PARTITION_VERT_A => {
                write_modes_b(ops, fi, tile, w, mi_row, mi_col);
                write_modes_b(ops, fi, tile, w, mi_row + hbs, mi_col);
                write_modes_b(ops, fi, tile, w, mi_row, mi_col + hbs);
            }
            PARTITION_VERT_B => {
                write_modes_b(ops, fi, tile, w, mi_row, mi_col);
                write_modes_b(ops, fi, tile, w, mi_row, mi_col + hbs);
                write_modes_b(ops, fi, tile, w, mi_row + hbs, mi_col + hbs);
            }
            PARTITION_HORZ_4 => {
                for i in 0..4 {
                    let this_mi_row = mi_row + i * quarter_step;
                    if i > 0 && this_mi_row >= fi.mi_rows {
                        break;
                    }
                    write_modes_b(ops, fi, tile, w, this_mi_row, mi_col);
                }
            }
            PARTITION_VERT_4 => {
                for i in 0..4 {
                    let this_mi_col = mi_col + i * quarter_step;
                    if i > 0 && this_mi_col >= fi.mi_cols {
                        break;
                    }
                    write_modes_b(ops, fi, tile, w, mi_row, this_mi_col);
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
        ops.tile_ffi(
            w,
            TileFfi::UpdateExtPartCtx(mi_row, mi_col, subsize, bsize, partition),
        );
    }

    pub(super) fn write_modes_core(
        ops: &mut impl TileOps,
        tile: TileInfo,
        w: &mut aom_writer,
        tile_row: i32,
        tile_col: i32,
    ) {
        let fi = ops.read_tile_frame_info();
        let reset_lf =
            fi.delta_q_info.delta_q_present_flag != 0 && fi.delta_q_info.delta_lf_present_flag != 0;
        ops.tile_ffi(w, TileFfi::InitTile(tile, reset_lf, fi.num_planes));
        if fi.delta_q_info.delta_q_present_flag != 0 {
            ops.with_td(|td| td.mb.e_mbd.current_base_qindex = fi.base_qindex);
        }
        let mut mi_row = tile.mi_row_start;
        while mi_row < tile.mi_row_end {
            let sb_row_in_tile = (mi_row - tile.mi_row_start) >> fi.mib_size_log2;
            ops.tile_ffi(w, TileFfi::SbRowSetup(tile_row, tile_col, sb_row_in_tile));
            let mut mi_col = tile.mi_col_start;
            while mi_col < tile.mi_col_end {
                ops.tile_ffi(w, TileFfi::SetCbCoefBuff(mi_row, mi_col));
                write_modes_sb(ops, &fi, tile, w, mi_row, mi_col, fi.sb_size);
                mi_col += fi.mib_size;
            }
            let TileFfiRes::Bool(exhausted) = ops.tile_ffi(w, TileFfi::TokensExhausted) else {
                unreachable!()
            };
            c_assert!(
                exhausted,
                c"tok == tok_end",
                c"upstream/aom/av1/encoder/bitstream.c",
                1770,
                c"write_modes"
            );
            mi_row += fi.mib_size;
        }
    }

    pub(super) struct FrameHeaderData {
        pub seq_params: SequenceHeader,
        pub quant_params: CommonQuantParams,
        pub features: FeatureFlags,
        pub tiles: CommonTileParams,
        pub seg: segmentation,
        pub delta_q_info: DeltaQInfo,
        pub lf: loopfilter,
        pub cdef_info: CdefInfo,
        pub frame_type: FRAME_TYPE,
        pub show_frame: i32,
        pub showable_frame: i32,
        pub show_existing_frame: i32,
        pub encode_show_existing: bool,
        pub is_sframe: bool,
        pub is_intra_only: bool,
        pub existing_fb_idx_to_show: i32,
        pub frame_presentation_time: u32,
        pub ref_frame_id: [i32; 8],
        pub current_frame_id: i32,
        pub superres_upscaled_width: i32,
        pub superres_upscaled_height: i32,
        pub superres_scale_denominator: u8,
        pub render_width: i32,
        pub render_height: i32,
        pub resize_scaled: bool,
        pub superres_scaled: bool,
        pub order_hint: u32,
        pub refresh_frame_flags: i32,
        pub reference_mode: REFERENCE_MODE,
        pub skip_mode_allowed: i32,
        pub skip_mode_flag: i32,
        pub temporal_layer_id: i32,
        pub spatial_layer_id: i32,
        pub buffer_removal_time_present: bool,
        pub buffer_removal_times: [u32; 33],
        pub enable_ref_short_signaling: bool,
        pub short_sig_check_result: i32,
        pub ref_order_hints: [u32; 8],
        pub ref_map_idx: [i32; 7],
        pub rtc_set_ref_frame_config: i32,
        pub rtc_reference: [i32; 7],
        pub rtc_ref_idx: [i32; 7],
        pub svc_number_spatial_layers: i32,
        pub ref_yv12_dims: [Option<(i32, i32, i32, i32)>; 7],
        pub might_allow_ref_frame_mvs: bool,
        pub might_allow_warped_motion: bool,
        pub mi_cols: i32,
        pub mi_rows: i32,
        pub num_planes: i32,
        pub primary_ref_deltas: Option<([i8; 8], [i8; 2])>,
        pub rst_types: [RestorationType; 3],
        pub rst_unit_sizes: [i32; 3],
        pub global_motion: [WarpedMotionParams; 8],
        pub prev_global_motion: Option<[WarpedMotionParams; 8]>,
        pub film_grain_cur: Option<aom_film_grain_t>,
        pub film_grain_refs: Option<[(i32, bool, aom_film_grain_t); 7]>,
    }

    pub(super) struct FrameHeaderEffects {
        pub frame_refs_short_signaling: i32,
        pub updated_brt: Option<[u32; 33]>,
        pub set_base_qindex: Option<i32>,
        pub reset_lf_delta: bool,
        pub saved_bit_offset: Option<u32>,
        pub bytes: u32,
    }

    pub(super) fn write_frame_header_obu_core(
        d: &FrameHeaderData,
        scratch: &mut [u8; HDR_SCRATCH_BYTES],
        append_trailing_bits: bool,
    ) -> Result<FrameHeaderEffects, (aom_codec_err_t, &'static CStr)> {
        let mut wb = BitWriter::new_init(scratch);
        let seq = &d.seq_params;
        let feat = &d.features;
        let qp = &d.quant_params;
        let mut frame_refs_short_signaling = if !d.enable_ref_short_signaling
            || seq.order_hint_info.enable_order_hint == 0
            || seq.order_hint_info.enable_ref_frame_mvs != 0
        {
            0
        } else {
            1
        };

        if seq.still_picture != 0 {
            c_assert!(
                d.show_existing_frame == 0,
                c"cm->show_existing_frame == 0",
                c"upstream/aom/av1/encoder/bitstream.c",
                2926,
                c"write_uncompressed_header_obu"
            );
            c_assert!(
                d.show_frame == 1,
                c"cm->show_frame == 1",
                c"upstream/aom/av1/encoder/bitstream.c",
                2927,
                c"write_uncompressed_header_obu"
            );
            c_assert!(
                u32::from(d.frame_type) == KEY_FRAME,
                c"current_frame->frame_type == KEY_FRAME",
                c"upstream/aom/av1/encoder/bitstream.c",
                2928,
                c"write_uncompressed_header_obu"
            );
        }

        let mut saved_bit_offset: Option<u32> = None;
        let mut updated_brt: Option<[u32; 33]> = None;
        let mut set_base_qindex: Option<i32> = None;
        let mut reset_lf_delta = false;
        let mut early_return = false;

        if seq.reduced_still_picture_hdr == 0 {
            if d.encode_show_existing {
                wb.write_bit(1);
                wb.write_literal(d.existing_fb_idx_to_show, 3);
                if seq.decoder_model_info_present_flag != 0
                    && seq.timing_info.equal_picture_interval == 0
                {
                    wb.write_unsigned_literal(
                        d.frame_presentation_time,
                        seq.decoder_model_info.frame_presentation_time_length,
                    );
                }
                if seq.frame_id_numbers_present_flag != 0 {
                    let display_frame_id = d.ref_frame_id[d.existing_fb_idx_to_show as usize];
                    wb.write_literal(display_frame_id, seq.frame_id_length);
                }
                early_return = true;
            } else {
                wb.write_bit(0);
                wb.write_literal(i32::from(d.frame_type), 2);
                wb.write_bit(d.show_frame);
                if d.show_frame != 0 {
                    if seq.decoder_model_info_present_flag != 0
                        && seq.timing_info.equal_picture_interval == 0
                    {
                        wb.write_unsigned_literal(
                            d.frame_presentation_time,
                            seq.decoder_model_info.frame_presentation_time_length,
                        );
                    }
                } else {
                    wb.write_bit(d.showable_frame);
                }
                if d.is_sframe {
                    c_assert!(
                        feat.error_resilient_mode,
                        c"features->error_resilient_mode",
                        c"upstream/aom/av1/encoder/bitstream.c",
                        2960,
                        c"write_uncompressed_header_obu"
                    );
                } else if !(u32::from(d.frame_type) == KEY_FRAME && d.show_frame != 0) {
                    wb.write_bit(i32::from(feat.error_resilient_mode));
                }
            }
        }

        if !early_return {
            wb.write_bit(i32::from(feat.disable_cdf_update));
            if seq.force_screen_content_tools == 2 {
                wb.write_bit(i32::from(feat.allow_screen_content_tools));
            } else {
                c_assert!(
                    i32::from(feat.allow_screen_content_tools)
                        == i32::from(seq.force_screen_content_tools),
                    c"features->allow_screen_content_tools == seq_params->force_screen_content_tools",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    2971,
                    c"write_uncompressed_header_obu"
                );
            }
            if feat.allow_screen_content_tools {
                if seq.force_integer_mv == 2 {
                    wb.write_bit(i32::from(feat.cur_frame_force_integer_mv));
                } else {
                    c_assert!(
                        i32::from(feat.cur_frame_force_integer_mv)
                            == i32::from(seq.force_integer_mv),
                        c"features->cur_frame_force_integer_mv == seq_params->force_integer_mv",
                        c"upstream/aom/av1/encoder/bitstream.c",
                        2979,
                        c"write_uncompressed_header_obu"
                    );
                }
            } else {
                c_assert!(
                    !feat.cur_frame_force_integer_mv,
                    c"features->cur_frame_force_integer_mv == 0",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    2982,
                    c"write_uncompressed_header_obu"
                );
            }

            let mut frame_size_override_flag = false;
            if seq.reduced_still_picture_hdr == 0 {
                if seq.frame_id_numbers_present_flag != 0 {
                    wb.write_literal(d.current_frame_id, seq.frame_id_length);
                }
                if d.superres_upscaled_width > seq.max_frame_width
                    || d.superres_upscaled_height > seq.max_frame_height
                {
                    return Err((
                        AOM_CODEC_UNSUP_BITSTREAM,
                        c"Frame dimensions are larger than the maximum values",
                    ));
                }
                frame_size_override_flag = d.is_sframe
                    || d.superres_upscaled_width != seq.max_frame_width
                    || d.superres_upscaled_height != seq.max_frame_height;
                if !d.is_sframe {
                    wb.write_bit(i32::from(frame_size_override_flag));
                }
                if seq.order_hint_info.enable_order_hint != 0 {
                    wb.write_literal(
                        d.order_hint as i32,
                        seq.order_hint_info.order_hint_bits_minus_1 + 1,
                    );
                }
                if !feat.error_resilient_mode && !d.is_intra_only {
                    wb.write_literal(feat.primary_ref_frame, PRIMARY_REF_BITS);
                }
            }

            if seq.decoder_model_info_present_flag != 0 {
                wb.write_bit(i32::from(d.buffer_removal_time_present));
                if d.buffer_removal_time_present {
                    let mut brt = d.buffer_removal_times;
                    let op_cnt = (seq.operating_points_cnt_minus_1 + 1) as usize;
                    for op_num in 0..op_cnt {
                        if seq.op_params[op_num].decoder_model_param_present_flag != 0 {
                            let idc = seq.operating_point_idc[op_num];
                            if idc == 0
                                || (((idc >> d.temporal_layer_id) & 1) != 0
                                    && ((idc >> (d.spatial_layer_id + 8)) & 1) != 0)
                            {
                                wb.write_unsigned_literal(
                                    brt[op_num],
                                    seq.decoder_model_info.buffer_removal_time_length,
                                );
                                brt[op_num] = brt[op_num].wrapping_add(1);
                                if brt[op_num] == 0 {
                                    return Err((
                                        AOM_CODEC_UNSUP_BITSTREAM,
                                        c"buffer_removal_time overflowed",
                                    ));
                                }
                            }
                        }
                    }
                    updated_brt = Some(brt);
                }
            }

            let ft = u32::from(d.frame_type);
            if (ft == KEY_FRAME && d.show_frame == 0) || ft == INTER_FRAME || ft == INTRA_ONLY_FRAME
            {
                wb.write_literal(d.refresh_frame_flags, REF_FRAMES as i32);
            }
            if (!d.is_intra_only || d.refresh_frame_flags != 0xff)
                && feat.error_resilient_mode
                && seq.order_hint_info.enable_order_hint != 0
            {
                for &oh in &d.ref_order_hints[..(REF_FRAMES as usize)] {
                    wb.write_literal(oh as i32, seq.order_hint_info.order_hint_bits_minus_1 + 1);
                }
            }

            if ft == KEY_FRAME || ft == INTRA_ONLY_FRAME {
                write_frame_size(
                    seq,
                    d.superres_upscaled_width,
                    d.superres_upscaled_height,
                    d.superres_scale_denominator,
                    d.resize_scaled,
                    d.render_width,
                    d.render_height,
                    frame_size_override_flag,
                    &mut wb,
                )
                .map_err(|msg| (AOM_CODEC_UNSUP_BITSTREAM, msg))?;
                c_assert!(
                    !d.superres_scaled || !feat.allow_intrabc,
                    c"!av1_superres_scaled(cm) || !features->allow_intrabc",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    3064,
                    c"write_uncompressed_header_obu"
                );
                if feat.allow_screen_content_tools && !d.superres_scaled {
                    wb.write_bit(i32::from(feat.allow_intrabc));
                }
            } else if ft == INTER_FRAME || d.is_sframe {
                if frame_refs_short_signaling != 0 {
                    frame_refs_short_signaling = d.short_sig_check_result;
                }
                if seq.order_hint_info.enable_order_hint != 0 {
                    wb.write_bit(frame_refs_short_signaling);
                }
                if frame_refs_short_signaling != 0 {
                    wb.write_literal(d.ref_map_idx[0], REF_FRAMES_LOG2);
                    wb.write_literal(
                        d.ref_map_idx[(GOLDEN_FRAME - LAST_FRAME) as usize],
                        REF_FRAMES_LOG2,
                    );
                }
                let mut first_ref_map_idx = INVALID_IDX;
                if d.rtc_set_ref_frame_config != 0 {
                    for i in 0..7 {
                        if d.rtc_reference[i] == 1 {
                            first_ref_map_idx = d.rtc_ref_idx[i];
                            break;
                        }
                    }
                }
                for i in 0..7 {
                    let ref_map_idx = d.ref_map_idx[i];
                    c_assert!(
                        ref_map_idx != INVALID_IDX,
                        c"get_ref_frame_map_idx(cm, ref_frame) != INVALID_IDX",
                        c"upstream/aom/av1/encoder/bitstream.c",
                        3122,
                        c"write_uncompressed_header_obu"
                    );
                    if frame_refs_short_signaling == 0 {
                        let map_idx = if d.rtc_set_ref_frame_config != 0
                            && first_ref_map_idx != INVALID_IDX
                            && d.svc_number_spatial_layers == 1
                            && seq.order_hint_info.enable_order_hint == 0
                        {
                            if d.rtc_reference[i] != 0 {
                                ref_map_idx
                            } else {
                                first_ref_map_idx
                            }
                        } else {
                            ref_map_idx
                        };
                        wb.write_literal(map_idx, REF_FRAMES_LOG2);
                    }
                    if seq.frame_id_numbers_present_flag != 0 {
                        let frame_id_len = seq.frame_id_length;
                        let diff_len = seq.delta_frame_id_length;
                        let delta_frame_id_minus_1 = (d.current_frame_id
                            - d.ref_frame_id[ref_map_idx as usize]
                            + (1 << frame_id_len))
                            % (1 << frame_id_len)
                            - 1;
                        if delta_frame_id_minus_1 < 0 || delta_frame_id_minus_1 >= (1 << diff_len) {
                            return Err((AOM_CODEC_ERROR, c"Invalid delta_frame_id_minus_1"));
                        }
                        wb.write_literal(delta_frame_id_minus_1, diff_len);
                    }
                }

                if !feat.error_resilient_mode && frame_size_override_flag {
                    let mut found = false;
                    for dims in d.ref_yv12_dims {
                        if let Some((cw, ch, rw, rh)) = dims {
                            found = d.superres_upscaled_width == cw
                                && d.superres_upscaled_height == ch
                                && d.render_width == rw
                                && d.render_height == rh;
                        }
                        wb.write_bit(i32::from(found));
                        if found {
                            write_superres_scale(
                                seq.enable_superres,
                                d.superres_scale_denominator,
                                &mut wb,
                            );
                            break;
                        }
                    }
                    if !found {
                        write_frame_size(
                            seq,
                            d.superres_upscaled_width,
                            d.superres_upscaled_height,
                            d.superres_scale_denominator,
                            d.resize_scaled,
                            d.render_width,
                            d.render_height,
                            true,
                            &mut wb,
                        )
                        .map_err(|msg| (AOM_CODEC_UNSUP_BITSTREAM, msg))?;
                    }
                } else {
                    write_frame_size(
                        seq,
                        d.superres_upscaled_width,
                        d.superres_upscaled_height,
                        d.superres_scale_denominator,
                        d.resize_scaled,
                        d.render_width,
                        d.render_height,
                        frame_size_override_flag,
                        &mut wb,
                    )
                    .map_err(|msg| (AOM_CODEC_UNSUP_BITSTREAM, msg))?;
                }

                if !feat.cur_frame_force_integer_mv {
                    wb.write_bit(i32::from(feat.allow_high_precision_mv));
                }
                write_frame_interp_filter(feat.interp_filter, &mut wb);
                wb.write_bit(i32::from(feat.switchable_motion_mode));
                if d.might_allow_ref_frame_mvs {
                    wb.write_bit(i32::from(feat.allow_ref_frame_mvs));
                } else {
                    c_assert!(
                        !feat.allow_ref_frame_mvs,
                        c"features->allow_ref_frame_mvs == 0",
                        c"upstream/aom/av1/encoder/bitstream.c",
                        3171,
                        c"write_uncompressed_header_obu"
                    );
                }
            }

            let might_bwd_adapt = seq.reduced_still_picture_hdr == 0 && !feat.disable_cdf_update;
            if d.tiles.large_scale != 0 {
                c_assert!(
                    u32::from(feat.refresh_frame_context) == REFRESH_FRAME_CONTEXT_DISABLED,
                    c"features->refresh_frame_context == REFRESH_FRAME_CONTEXT_DISABLED",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    3179,
                    c"write_uncompressed_header_obu"
                );
            }
            if might_bwd_adapt {
                wb.write_bit(i32::from(
                    u32::from(feat.refresh_frame_context) == REFRESH_FRAME_CONTEXT_DISABLED,
                ));
            }

            saved_bit_offset = Some(write_tile_info(
                d.mi_cols,
                d.mi_rows,
                seq.mib_size_log2,
                &d.tiles,
                &mut wb,
            ));
            encode_quantization(qp, d.num_planes, seq.separate_uv_delta_q != 0, &mut wb);
            encode_segmentation(&d.seg, feat.primary_ref_frame, &mut wb);

            let dqi = &d.delta_q_info;
            if dqi.delta_q_present_flag != 0 {
                c_assert!(
                    qp.base_qindex > 0,
                    c"quant_params->base_qindex > 0",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    3192,
                    c"write_uncompressed_header_obu"
                );
            }
            if qp.base_qindex > 0 {
                wb.write_bit(dqi.delta_q_present_flag);
                if dqi.delta_q_present_flag != 0 {
                    wb.write_literal(get_msb(dqi.delta_q_res as u32), 2);
                    set_base_qindex = Some(qp.base_qindex);
                    if feat.allow_intrabc {
                        c_assert!(
                            dqi.delta_lf_present_flag == 0,
                            c"delta_q_info->delta_lf_present_flag == 0",
                            c"upstream/aom/av1/encoder/bitstream.c",
                            3199,
                            c"write_uncompressed_header_obu"
                        );
                    } else {
                        wb.write_bit(dqi.delta_lf_present_flag);
                    }
                    if dqi.delta_lf_present_flag != 0 {
                        wb.write_literal(get_msb(dqi.delta_lf_res as u32), 2);
                        wb.write_bit(dqi.delta_lf_multi);
                        reset_lf_delta = true;
                    }
                }
            }

            if feat.all_lossless {
                c_assert!(
                    !d.superres_scaled,
                    c"!av1_superres_scaled(cm)",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    3211,
                    c"write_uncompressed_header_obu"
                );
            } else {
                if !feat.coded_lossless {
                    let (last_ref_deltas, last_mode_deltas) =
                        if let Some(deltas) = d.primary_ref_deltas {
                            deltas
                        } else {
                            let (mut r, mut m) = ([0i8; 8], [0i8; 2]);
                            av1_set_default_ref_deltas(&mut r);
                            av1_set_default_mode_deltas(&mut m);
                            (r, m)
                        };
                    encode_loopfilter(
                        &d.lf,
                        feat.coded_lossless,
                        feat.allow_intrabc,
                        d.num_planes,
                        &last_ref_deltas,
                        &last_mode_deltas,
                        &mut wb,
                    );
                    encode_cdef(
                        &d.cdef_info,
                        feat.coded_lossless,
                        seq.enable_cdef,
                        feat.allow_intrabc,
                        d.num_planes,
                        &mut wb,
                    );
                }
                encode_restoration_mode(
                    feat.all_lossless,
                    seq.enable_restoration,
                    feat.allow_intrabc,
                    seq.sb_size,
                    seq.subsampling_x,
                    seq.subsampling_y,
                    d.num_planes as usize,
                    &d.rst_types,
                    &d.rst_unit_sizes,
                    &mut wb,
                );
            }

            if feat.coded_lossless {
                c_assert!(
                    u32::from(feat.tx_mode) == ONLY_4X4,
                    c"features->tx_mode == ONLY_4X4",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    3222,
                    c"write_uncompressed_header_obu"
                );
            } else {
                wb.write_bit(i32::from(u32::from(feat.tx_mode) == TX_MODE_SELECT));
            }
            if !d.is_intra_only {
                wb.write_bit(i32::from(
                    u32::from(d.reference_mode) == REFERENCE_MODE_SELECT,
                ));
            }
            if d.skip_mode_allowed != 0 {
                wb.write_bit(d.skip_mode_flag);
            }
            if d.might_allow_warped_motion {
                wb.write_bit(i32::from(feat.allow_warped_motion));
            } else {
                c_assert!(
                    !feat.allow_warped_motion,
                    c"!features->allow_warped_motion",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    3239,
                    c"write_uncompressed_header_obu"
                );
            }
            wb.write_bit(i32::from(feat.reduced_tx_set_used));
            if !d.is_intra_only {
                for frame in (LAST_FRAME as usize)..=(ALTREF_FRAME as usize) {
                    let ref_params = match &d.prev_global_motion {
                        Some(p) => &p[frame],
                        None => &default_warp_params,
                    };
                    write_global_motion_params(
                        &d.global_motion[frame],
                        ref_params,
                        &mut wb,
                        feat.allow_high_precision_mv,
                    );
                }
            }
            if let Some(pars) = &d.film_grain_cur {
                let (matched_ref, ref_idx) = if let Some(refs) = &d.film_grain_refs {
                    find_film_grain_ref_idx(
                        pars,
                        refs.iter().map(|(idx, pres, fg)| {
                            c_assert!(
                                *idx != INVALID_IDX,
                                c"ref_idx != INVALID_IDX",
                                c"upstream/aom/av1/encoder/bitstream.c",
                                2556,
                                c"write_film_grain_params"
                            );
                            (*idx, *pres, fg)
                        }),
                    )
                } else {
                    (false, 0)
                };
                write_film_grain_params_body(
                    pars,
                    d.frame_type,
                    seq,
                    matched_ref,
                    ref_idx,
                    &mut wb,
                );
            }
            if d.tiles.large_scale != 0 {
                saved_bit_offset = Some(write_ext_tile_info(&d.tiles, &mut wb));
            }
        }

        if append_trailing_bits {
            wb.add_trailing_bits();
        }
        Ok(FrameHeaderEffects {
            frame_refs_short_signaling,
            updated_brt,
            set_base_qindex,
            reset_lf_delta,
            saved_bit_offset,
            bytes: wb.bytes_written(),
        })
    }

    pub(super) struct PackBitstreamInfo {
        pub frame_type: FRAME_TYPE,
        pub temporal_layer_id: i32,
        pub spatial_layer_id: i32,
        pub has_nonzero_op_idc: bool,
        pub show_frame: i32,
        pub show_existing: bool,
        pub num_tg: i32,
        pub large_scale: u32,
        pub tile_rows: i32,
        pub tile_cols: i32,
        pub tile_log2_rows: i32,
        pub tile_log2_cols: i32,
        pub tile_width: i32,
        pub tile_height: i32,
        pub disable_cdf_update: bool,
        pub metadata_count: usize,
        pub seg_enabled: u8,
        pub seg_update_map: u8,
        pub primary_ref_frame: i32,
        pub seg_tmp_pred_cost: [u64; 2],
        pub num_pack_workers: i32,
    }

    pub(super) enum PackOp<'a> {
        WriteObuHeader(OBU_TYPE, bool, bool, i32, usize),
        WriteSeqHeader(usize, usize),
        WriteFrameHeader(usize, bool),
        ShiftSavedWb(usize),
        SetSegTemporalUpdate(u8),
        OverwriteSavedWb(i32, i32),
        ResetMainTd,
        AccumMainTd,
        WriteTileObuMt(
            usize,
            usize,
            u8,
            FrameHeaderInfo,
            i32,
            &'a mut i32,
            &'a mut u32,
            &'a mut u32,
            &'a mut usize,
        ),
        RunLastTileInfo(
            FrameHeaderInfo,
            &'a mut usize,
            usize,
            &'a mut u32,
            &'a mut usize,
            &'a mut i32,
            &'a mut i32,
            u32,
            u8,
        ),
        RunStTile(
            usize,
            usize,
            i32,
            i32,
            i32,
            i32,
            i32,
            u8,
            &'a mut u32,
            usize,
            &'a mut i32,
            &'a mut u32,
            &'a mut usize,
        ),
        TilesEqual(usize, usize, usize),
        Error(aom_codec_err_t, &'static CStr),
    }

    pub(super) enum PackRes {
        Unit,
        Usize(usize),
        U32(u32),
        Bool(bool),
    }

    pub(super) trait PackOps {
        fn read_pack_info(&mut self) -> PackBitstreamInfo;
        /// Lends `len` output bytes at `off`. Bytes that were never written before read as zero.
        fn with_dst<R>(&mut self, off: usize, len: usize, f: impl FnOnce(&mut [u8]) -> R) -> R;
        /// Like [`PackOps::with_dst`], but only for output that was already written.
        fn with_written<R>(&mut self, off: usize, len: usize, f: impl FnOnce(&mut [u8]) -> R) -> R;
        fn dst_is_null(&self) -> bool;
        fn write_metadata_obu(
            &mut self,
            idx: usize,
            off: usize,
            avail: usize,
            ft: u32,
            nz: bool,
        ) -> usize;
        #[allow(clippy::too_many_arguments)]
        fn encode_large_scale_tile(
            &mut self,
            bo: usize,
            avail: usize,
            tgh: u32,
            ts: u32,
            doff: u32,
            tr: i32,
            tc: i32,
            tidx: i32,
            auc: u8,
        ) -> u32;
        fn pack_op(&mut self, op: PackOp<'_>) -> PackRes;
    }

    #[inline]
    pub(super) fn accumulate_pack_bs_thread_data(
        rc_coeff_size: &mut i32,
        auto_mv_step: i32,
        do_update: bool,
        max_mv_mag: &mut i32,
        cf_interp: &mut [i32; 4],
        td: &ThreadData,
    ) {
        *rc_coeff_size += td.coefficient_size;
        if auto_mv_step != 0 && do_update {
            *max_mv_mag = (*max_mv_mag).max(td.max_mv_magnitude);
        }
        for f in (EIGHTTAP_REGULAR as usize)..(SWITCHABLE as usize) {
            cf_interp[f] += td.interp_filter_selected[f];
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn write_obu_tg_tile_headers_core(
        ops: &mut impl PackOps,
        tile_idx: i32,
        num_tg: i32,
        has_nz_op_idc: bool,
        tiles: &CommonTileParams,
        obu_extn_header: u8,
        obu_header_size: &mut u32,
        curr_tg_hdr_size: &mut i32,
        total_size: &mut u32,
    ) {
        let obu_type = if num_tg == 1 {
            OBU_FRAME
        } else {
            OBU_TILE_GROUP
        };
        let PackRes::Usize(hdr_u) = ops.pack_op(PackOp::WriteObuHeader(
            obu_type,
            has_nz_op_idc,
            true,
            i32::from(obu_extn_header),
            0,
        )) else {
            unreachable!()
        };
        let mut hdr = hdr_u as i32;
        *obu_header_size = hdr as u32;
        if num_tg == 1 {
            let PackRes::Usize(fh_u) = ops.pack_op(PackOp::WriteFrameHeader(hdr as usize, false))
            else {
                unreachable!()
            };
            hdr += fh_u as i32;
        }
        let mut tg_s = [0u8; 16];
        let tg_b = write_tg_header_bytes(
            tile_idx,
            tiles.rows,
            tiles.cols,
            tiles.log2_rows,
            tiles.log2_cols,
            num_tg,
            &mut tg_s,
        );
        if tg_b > 0 {
            ops.with_dst(hdr as usize, tg_b, |d| d.copy_from_slice(&tg_s[..tg_b]));
        }
        hdr += tg_b as i32;
        *curr_tg_hdr_size = hdr;
        *total_size = total_size.wrapping_add(hdr as u32);
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn pack_tile_info_core(
        ops: &mut impl TileOps,
        disable_cdf_update: bool,
        p: &mut PackBSParams,
        total_size: &mut u32,
    ) -> u32 {
        let mut ti = TileInfo {
            mi_row_start: 0,
            mi_row_end: 0,
            mi_col_start: 0,
            mi_col_end: 0,
            tile_row: 0,
            tile_col: 0,
        };
        let mut bc = aom_writer {
            pos: 0,
            buffer: core::ptr::null_mut(),
            size: 0,
            ec: od_ec_enc::default(),
            allow_update_cdf: u8::from(!disable_cdf_update),
        };
        p.buf.data = p.dst.wrapping_offset(*total_size as isize);
        if p.is_last_tile_in_tg == 0 {
            *total_size = total_size.wrapping_add(4);
        }
        if p.tile_buf_size <= *total_size as usize {
            ops.tile_ffi(&mut bc, TileFfi::TileError(c"Error writing modes"));
        }
        let mut dummy_w = aom_writer {
            pos: 0,
            buffer: core::ptr::null_mut(),
            size: 0,
            ec: od_ec_enc::default(),
            allow_update_cdf: 0,
        };
        ops.tile_ffi(
            &mut dummy_w,
            TileFfi::StartTileEncode(
                &mut ti,
                p.tile_row,
                p.tile_col,
                &mut bc,
                *total_size as usize,
            ),
        );
        write_modes_core(ops, ti, &mut bc, p.tile_row, p.tile_col);
        ops.tile_ffi(&mut dummy_w, TileFfi::StopTileEncode(&mut bc));
        let tile_size = bc.pos;
        c_assert!(
            tile_size >= 1,
            c"tile_size >= AV1_MIN_TILE_SIZE_BYTES",
            c"upstream/aom/av1/encoder/bitstream.c",
            3896,
            c"av1_pack_tile_info"
        );
        p.buf.size = tile_size as usize;
        tile_size
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn write_last_tile_info_core(
        ops: &mut impl PackOps,
        num_tg: i32,
        error_resilient: bool,
        has_nz_op_idc: bool,
        fh_bytes: Option<(&[u8], usize)>,
        curr_tg_data_size: &mut usize,
        total_size: &mut u32,
        largest_tile_id: &mut i32,
        is_first_tg: &mut i32,
        obu_header_size: u32,
        obu_extn_header: u8,
    ) -> usize {
        let hdr_sz = obu_header_size as usize;
        let pay_sz = curr_tg_data_size.wrapping_sub(hdr_sz);
        let len_sz = aom_uleb_size_in_bytes(pay_sz as u64);
        let wrote = ops.with_dst(0, hdr_sz + len_sz + pay_sz, |tg_sl| {
            tg_sl.copy_within(hdr_sz..hdr_sz + pay_sz, hdr_sz + len_sz);
            write_uleb_obu_size_short(pay_sz, &mut tg_sl[hdr_sz..hdr_sz + len_sz]).is_some()
        });
        if !wrote {
            ops.pack_op(PackOp::Error(
                AOM_CODEC_ERROR,
                c"av1_write_last_tile_info: output buffer full",
            ));
        }
        *curr_tg_data_size = curr_tg_data_size.wrapping_add(len_sz);
        *total_size = total_size.wrapping_add(len_sz as u32);
        if num_tg == 1 {
            ops.pack_op(PackOp::ShiftSavedWb(len_sz));
        }
        if *is_first_tg == 0 && error_resilient {
            let (fh, hdr_off) = fh_bytes.expect("valid frame header");
            let (fh_len, data_sz) = (fh.len(), *curr_tg_data_size);
            ops.with_dst(0, fh_len + data_sz, |sl| {
                sl.copy_within(0..data_sz, fh_len);
                sl[..fh_len].copy_from_slice(fh);
            });
            *largest_tile_id = 0;
            ops.pack_op(PackOp::WriteObuHeader(
                OBU_REDUNDANT_FRAME_HEADER,
                has_nz_op_idc,
                true,
                i32::from(obu_extn_header),
                hdr_off,
            ));
            *curr_tg_data_size = data_sz.wrapping_add(fh_len);
            *total_size = total_size.wrapping_add(fh_len as u32);
        }
        *is_first_tg = 0;
        len_sz
    }

    #[inline]
    fn obu_memmove_and_uleb(
        ops: &mut impl PackOps,
        off: usize,
        avail: usize,
        hdr_sz: usize,
        payload_sz: usize,
    ) -> Option<usize> {
        // Eight bytes hold every length field `write_uleb_obu_size_exact` accepts.
        let span = avail.min(hdr_sz.saturating_add(payload_sz).saturating_add(8));
        ops.with_dst(off, span, |sl| {
            let lf = obu_memmove_checked(hdr_sz, payload_sz, sl);
            (lf != 0 && write_uleb_obu_size_exact(payload_sz, &mut sl[hdr_sz..hdr_sz + lf]))
                .then_some(lf)
        })
    }

    pub(super) fn pack_bitstream_core(
        ops: &mut impl PackOps,
        dst_size: usize,
        out_size: &mut usize,
        largest_tile_id: &mut Option<i32>,
    ) -> i32 {
        let info = ops.read_pack_info();
        let mut off = 0usize;
        let mut data_size = dst_size;
        let mut fh_info = FrameHeaderInfo {
            frame_header: core::ptr::null_mut(),
            obu_header_byte_offset: 0,
            total_length: 0,
        };
        let obu_extn = ((info.temporal_layer_id << 5) | (info.spatial_layer_id << 3)) as u8;
        let ft = u32::from(info.frame_type);

        if ft == INTRA_ONLY_FRAME || ft == KEY_FRAME {
            if data_size < 2 {
                return AOM_CODEC_ERROR as i32;
            }
            let PackRes::Usize(hdr_sz) = ops.pack_op(PackOp::WriteObuHeader(
                OBU_SEQUENCE_HEADER,
                info.has_nonzero_op_idc,
                false,
                0,
                off,
            )) else {
                unreachable!()
            };
            c_assert!(
                hdr_sz <= 2,
                c"obu_header_size <= 2",
                c"upstream/aom/av1/encoder/bitstream.c",
                4343,
                c"av1_pack_bitstream"
            );
            let PackRes::Usize(payload_sz) =
                ops.pack_op(PackOp::WriteSeqHeader(off + hdr_sz, data_size - hdr_sz))
            else {
                unreachable!()
            };
            let Some(len_field) = obu_memmove_and_uleb(ops, off, data_size, hdr_sz, payload_sz)
            else {
                return AOM_CODEC_ERROR as i32;
            };
            let bytes = hdr_sz + len_field + payload_sz;
            off += bytes;
            data_size -= bytes;
        }

        if info.show_frame != 0 {
            for idx in 0..info.metadata_count {
                let obu_sz =
                    ops.write_metadata_obu(idx, off, data_size, ft, info.has_nonzero_op_idc);
                off += obu_sz;
                data_size -= obu_sz;
            }
        }

        let write_frame_header = info.num_tg > 1 || info.show_existing;
        let mut length_field = 0usize;
        let mut fh_start_off = 0usize;
        if write_frame_header {
            fh_start_off = off;
            if data_size < 2 {
                return AOM_CODEC_ERROR as i32;
            }
            let PackRes::Usize(hdr_sz) = ops.pack_op(PackOp::WriteObuHeader(
                OBU_FRAME_HEADER,
                info.has_nonzero_op_idc,
                true,
                i32::from(obu_extn),
                off,
            )) else {
                unreachable!()
            };
            let PackRes::Usize(payload_sz) =
                ops.pack_op(PackOp::WriteFrameHeader(off + hdr_sz, true))
            else {
                unreachable!()
            };
            let Some(lf) = obu_memmove_and_uleb(ops, off, data_size, hdr_sz, payload_sz) else {
                return AOM_CODEC_ERROR as i32;
            };
            length_field = lf;
            fh_info.obu_header_byte_offset = 0;
            fh_info.total_length = hdr_sz + length_field + payload_sz;
            if fh_info.total_length > u32::MAX as usize {
                return AOM_CODEC_ERROR as i32;
            }
            off += fh_info.total_length;
            data_size -= fh_info.total_length;
        }

        if !info.show_existing {
            ops.pack_op(PackOp::ShiftSavedWb(length_field));
            let mut ltid = 0i32;
            if info.seg_enabled != 0 && info.seg_update_map != 0 {
                let tu = if info.primary_ref_frame == PRIMARY_REF_NONE {
                    0
                } else {
                    u8::from(info.seg_tmp_pred_cost[0] >= info.seg_tmp_pred_cost[1])
                };
                ops.pack_op(PackOp::SetSegTemporalUpdate(tu));
            }
            let tile_bytes = if info.large_scale != 0 {
                pack_large_scale_tiles_core(ops, &info, off, data_size, obu_extn, &mut ltid)
                    as usize
            } else {
                fh_info.obu_header_byte_offset = fh_start_off;
                pack_tiles_core(ops, &info, off, data_size, obu_extn, fh_info, &mut ltid) as usize
            };
            *largest_tile_id = Some(ltid);
            off += tile_bytes;
        }

        *out_size = off;
        AOM_CODEC_OK as i32
    }

    fn pack_large_scale_tiles_core(
        ops: &mut impl PackOps,
        info: &PackBitstreamInfo,
        base_off: usize,
        dst_size: usize,
        obu_extn: u8,
        largest_tile_id: &mut i32,
    ) -> u32 {
        let have_tiles = info.tile_cols * info.tile_rows > 1;
        let PackRes::Usize(tg_hdr_sz_u) = ops.pack_op(PackOp::WriteObuHeader(
            OBU_FRAME,
            info.has_nonzero_op_idc,
            true,
            i32::from(obu_extn),
            base_off,
        )) else {
            unreachable!()
        };
        let tg_hdr_size = tg_hdr_sz_u as u32;
        let PackRes::Usize(fh_sz_u) =
            ops.pack_op(PackOp::WriteFrameHeader(base_off + tg_hdr_sz_u, false))
        else {
            unreachable!()
        };
        let frame_header_size = fh_sz_u as u32;
        let mut total_size = frame_header_size;
        let mut max_tile_size = 0u32;
        let mut max_tile_col_size = 0u32;
        let mut tile_offs = [[(0usize, 0usize); 64]; 64];
        ops.pack_op(PackOp::ResetMainTd);

        for tile_col in 0..info.tile_cols {
            let is_last_col = tile_col == info.tile_cols - 1;
            let col_offset = total_size;
            if !is_last_col {
                total_size = total_size.wrapping_add(4);
            }
            for tile_row in 0..info.tile_rows {
                let data_offset: u32 = if have_tiles { 4 } else { 0 };
                let tile_idx = tile_row * info.tile_cols + tile_col;
                if (total_size as usize) > dst_size
                    || (tg_hdr_size as usize) > dst_size.wrapping_sub(total_size as usize)
                    || (data_offset as usize)
                        >= dst_size
                            .wrapping_sub(total_size as usize)
                            .wrapping_sub(tg_hdr_size as usize)
                {
                    ops.pack_op(PackOp::Error(AOM_CODEC_ERROR, c"Error writing modes"));
                }
                let buf_rel_off = total_size as usize + tg_hdr_size as usize;
                tile_offs[tile_row as usize][tile_col as usize].0 = buf_rel_off;
                if total_size > u32::MAX.wrapping_sub(data_offset) {
                    ops.pack_op(PackOp::Error(AOM_CODEC_ERROR, c"Error writing modes"));
                }
                total_size = total_size.wrapping_add(data_offset);
                let mut tile_size = ops.encode_large_scale_tile(
                    base_off,
                    dst_size,
                    tg_hdr_size,
                    total_size,
                    data_offset,
                    tile_row,
                    tile_col,
                    tile_idx,
                    u8::from(info.large_scale == 0 && !info.disable_cdf_update),
                );
                tile_offs[tile_row as usize][tile_col as usize].1 = tile_size as usize;
                if tile_size > max_tile_size {
                    max_tile_size = tile_size;
                    *largest_tile_id = tile_idx;
                }
                if have_tiles {
                    let tile_copy_mode =
                        (info.tile_width.max(info.tile_height) << MI_SIZE_LOG2) <= 256;
                    let check_copy = u32::from(info.frame_type) != KEY_FRAME && tile_copy_mode;
                    let mut hdr = tile_size.wrapping_sub(AV1_MIN_TILE_SIZE_BYTES as u32);
                    if check_copy {
                        let tr = tile_row as usize;
                        let tc = tile_col as usize;
                        let cur_len = tile_size as usize;
                        let prev_hdr = if tr > 0 {
                            let po = tile_offs[tr - 1][tc].0;
                            ops.with_written(base_off + po, 4, |s| get_le32(s))
                        } else {
                            0
                        };
                        let off = find_identical_tile_row_offset_by(tr, prev_hdr, |cr| {
                            let (co, cs) = tile_offs[cr][tc];
                            cs == cur_len
                                && matches!(
                                    ops.pack_op(PackOp::TilesEqual(
                                        base_off + co + 4,
                                        base_off + buf_rel_off + 4,
                                        cur_len,
                                    )),
                                    PackRes::Bool(true)
                                )
                        });
                        if off > 0 {
                            tile_size = 0;
                            hdr = ((off | 0x80) as u32) << 24;
                        }
                    }
                    ops.with_dst(base_off + buf_rel_off, 4, |s| put_le32(s, hdr as i32));
                }
                total_size = total_size.wrapping_add(tile_size);
            }
            if !is_last_col {
                let col_size = total_size.wrapping_sub(col_offset).wrapping_sub(4);
                ops.with_dst(
                    base_off + col_offset as usize + tg_hdr_size as usize,
                    4,
                    |s| put_le32(s, col_size as i32),
                );
                max_tile_col_size = max_tile_col_size.max(col_size);
            }
        }
        ops.pack_op(PackOp::AccumMainTd);

        let (mut tsb, mut tcsb) = (0i32, 0i32);
        if have_tiles {
            let td_off = (tg_hdr_size + frame_header_size) as usize;
            let td_len = total_size.wrapping_sub(frame_header_size) as usize;
            let (remuxed, a, b) = ops.with_written(base_off + td_off, td_len, |sl| {
                remux_tiles(
                    true,
                    info.tile_cols as usize,
                    info.tile_rows as usize,
                    sl,
                    max_tile_size,
                    max_tile_col_size,
                )
            });
            tsb = a;
            tcsb = b;
            total_size = (remuxed as u32).wrapping_add(frame_header_size);
        }
        total_size = total_size.wrapping_add(tg_hdr_size);
        let (hdr_sz, pay_sz) = (
            tg_hdr_size as usize,
            total_size.wrapping_sub(tg_hdr_size) as usize,
        );
        let lf = aom_uleb_size_in_bytes(pay_sz as u64);
        let wrote_ok = ops.with_dst(base_off, hdr_sz + lf + pay_sz, |msl| {
            msl.copy_within(hdr_sz..hdr_sz + pay_sz, hdr_sz + lf);
            write_uleb_obu_size_short(pay_sz, &mut msl[hdr_sz..hdr_sz + lf]).is_some()
        });
        c_assert!(
            wrote_ok,
            c"0",
            c"upstream/aom/av1/encoder/bitstream.c",
            3674,
            c"write_large_scale_tile_obu_size"
        );
        total_size = total_size.wrapping_add(lf as u32);
        ops.pack_op(PackOp::ShiftSavedWb(lf));
        if have_tiles {
            c_assert!(
                (1..=4).contains(&tcsb),
                c"tile_col_size_bytes >= 1 && tile_col_size_bytes <= 4",
                c"upstream/aom/av1/encoder/bitstream.c",
                3681,
                c"write_large_scale_tile_obu_size"
            );
            ops.pack_op(PackOp::OverwriteSavedWb(tcsb - 1, 2));
            c_assert!(
                (1..=4).contains(&tsb),
                c"tile_size_bytes >= 1 && tile_size_bytes <= 4",
                c"upstream/aom/av1/encoder/bitstream.c",
                3684,
                c"write_large_scale_tile_obu_size"
            );
            ops.pack_op(PackOp::OverwriteSavedWb(tsb - 1, 2));
        }
        total_size
    }

    #[allow(clippy::too_many_arguments)]
    fn pack_tiles_core(
        ops: &mut impl PackOps,
        info: &PackBitstreamInfo,
        base_off: usize,
        dst_size: usize,
        obu_extn: u8,
        fh_info: FrameHeaderInfo,
        largest_tile_id: &mut i32,
    ) -> u32 {
        let num_tiles = info.tile_rows * info.tile_cols;
        let mut total_size = 0u32;
        let mut max_tile_size = 0u32;
        let mut obu_header_size = 0u32;
        let mut tile_data_start_off = base_off;

        if info.num_pack_workers > 1 {
            let PackRes::U32(ts) = ops.pack_op(PackOp::WriteTileObuMt(
                base_off,
                dst_size,
                obu_extn,
                fh_info,
                info.num_pack_workers,
                largest_tile_id,
                &mut max_tile_size,
                &mut obu_header_size,
                &mut tile_data_start_off,
            )) else {
                unreachable!()
            };
            total_size = ts;
        } else {
            let tg_size = (num_tiles + info.num_tg - 1) / info.num_tg;
            let mut tile_count = 0i32;
            let mut curr_tg_data_size = 0usize;
            let mut tile_data_curr_off = base_off;
            let mut new_tg = 1i32;
            let mut is_first_tg = 1i32;
            ops.pack_op(PackOp::ResetMainTd);

            for tile_row in 0..info.tile_rows {
                for tile_col in 0..info.tile_cols {
                    let tile_idx = tile_row * info.tile_cols + tile_col;
                    if new_tg != 0 {
                        tile_data_curr_off = base_off + total_size as usize;
                        tile_count = 0;
                    }
                    tile_count += 1;
                    let is_last_in_tg =
                        i32::from(tile_count == tg_size || tile_idx == num_tiles - 1);
                    let mut curr_tg_hdr_size = 0i32;
                    let mut hdr_sz = 0u32;
                    let mut buf_size = 0usize;
                    ops.pack_op(PackOp::RunStTile(
                        base_off,
                        dst_size,
                        tile_row,
                        tile_col,
                        tile_idx,
                        new_tg,
                        is_last_in_tg,
                        obu_extn,
                        &mut total_size,
                        tile_data_curr_off,
                        &mut curr_tg_hdr_size,
                        &mut hdr_sz,
                        &mut buf_size,
                    ));
                    if new_tg != 0 {
                        curr_tg_data_size = curr_tg_hdr_size as usize;
                        tile_data_start_off =
                            (tile_data_start_off as isize + curr_tg_hdr_size as isize) as usize;
                        obu_header_size = hdr_sz;
                        new_tg = 0;
                    }
                    if is_last_in_tg != 0 {
                        new_tg = 1;
                    }
                    curr_tg_data_size = curr_tg_data_size.wrapping_add(
                        buf_size.wrapping_add(if is_last_in_tg != 0 { 0 } else { 4 }),
                    );
                    if buf_size > max_tile_size as usize {
                        *largest_tile_id = tile_idx;
                        max_tile_size = buf_size as u32;
                    }
                    if is_last_in_tg != 0 {
                        ops.pack_op(PackOp::RunLastTileInfo(
                            fh_info,
                            &mut curr_tg_data_size,
                            tile_data_curr_off,
                            &mut total_size,
                            &mut tile_data_start_off,
                            largest_tile_id,
                            &mut is_first_tg,
                            obu_header_size,
                            obu_extn,
                        ));
                    }
                    total_size = total_size.wrapping_add(buf_size as u32);
                }
            }
            ops.pack_op(PackOp::AccumMainTd);
        }

        if num_tiles > 1 {
            ops.pack_op(PackOp::OverwriteSavedWb(
                *largest_tile_id,
                info.tile_log2_cols + info.tile_log2_rows,
            ));
            if info.num_tg == 1 {
                let td_off = tile_data_start_off - base_off;
                let td_len = (total_size as usize).wrapping_sub(td_off);
                let (remuxed, tsb, _) = ops.with_written(base_off + td_off, td_len, |sl| {
                    remux_tiles(
                        info.large_scale != 0,
                        info.tile_cols as usize,
                        info.tile_rows as usize,
                        sl,
                        max_tile_size,
                        0,
                    )
                });
                total_size = (remuxed + td_off) as u32;
                c_assert!(
                    (1..=4).contains(&tsb),
                    c"tile_size_bytes >= 1 && tile_size_bytes <= 4",
                    c"upstream/aom/av1/encoder/bitstream.c",
                    4098,
                    c"write_tile_obu_size"
                );
                ops.pack_op(PackOp::OverwriteSavedWb(tsb - 1, 2));
                if !ops.dst_is_null() {
                    let cur_len = total_size as usize;
                    ops.with_written(base_off, cur_len, |sl| {
                        update_tile_obu_uleb_size(obu_header_size as usize, sl, &mut total_size);
                    });
                }
            }
        }
        total_size
    }

    pub(super) fn write_tx_type_from_mbmi(
        mbmi: &MB_MODE_INFO,
        seg: &segmentation,
        reduced_tx_set_used: bool,
        base_qindex: i32,
        qindex_seg: i32,
        tx_type: TX_TYPE,
        tx_size: TX_SIZE,
        tile_ctx: &mut FRAME_CONTEXT,
        w: &mut aom_writer,
    ) {
        let seg_id = mbmi.segment_id();
        let intra_dir = if mbmi.filter_intra_mode_info.use_filter_intra != 0 {
            crate::av1::common::blockd::fimode_to_intradir
                [mbmi.filter_intra_mode_info.filter_intra_mode as usize]
        } else {
            mbmi.mode
        };
        write_tx_type(
            tx_type,
            tx_size,
            i32::from(mbmi_is_inter(mbmi)),
            i32::from(reduced_tx_set_used),
            seg.enabled,
            base_qindex,
            qindex_seg,
            mbmi.skip_txfm,
            is_segfeature_active(seg, seg_id, SEG_LVL_SKIP as u8),
            intra_dir,
            tile_ctx,
            w,
        );
    }

    pub(super) fn write_metadata_obu_into<B: ByteSlot>(
        type_0: u32,
        payload: &[u8],
        hdr: usize,
        dst: &mut [B],
    ) -> Option<usize> {
        let pay = write_metadata_obu(u64::from(type_0), payload, &mut dst[hdr..]);
        if pay == 0 {
            return None;
        }
        let lf = obu_memmove_checked(hdr, pay, dst);
        if lf == 0 || !write_uleb_obu_size_exact(pay, &mut dst[hdr..hdr + lf]) {
            return None;
        }
        Some(hdr + lf + pay)
    }

    pub(super) fn write_tg_header_bytes(
        tile_idx: i32,
        rows: i32,
        cols: i32,
        log2_rows: i32,
        log2_cols: i32,
        num_tg: i32,
        scratch: &mut [u8; 16],
    ) -> usize {
        let tg_size = (rows * cols + num_tg - 1) / num_tg;
        let end_tile = (tile_idx + tg_size - 1).min(cols * rows - 1);
        let mut wb = BitWriter::new_init(scratch);
        write_tile_group_header(
            tile_idx,
            end_tile,
            log2_rows + log2_cols,
            i32::from(num_tg > 1),
            &mut wb,
        ) as usize
    }
}

pub extern "C-unwind" fn av1_neg_interleave(x: i32, ref_0: i32, max: i32) -> i32 {
    core_impl::neg_interleave(x, ref_0, max)
}

#[inline(always)]
fn write_tx_type_entry(
    m: &MB_MODE_INFO,
    s: &segmentation,
    f: &FeatureFlags,
    qp: &CommonQuantParams,
    q: &[i32; 8],
    tt: TX_TYPE,
    ts: TX_SIZE,
    c: &mut FRAME_CONTEXT,
    w: &mut aom_writer,
) {
    core_impl::write_tx_type_from_mbmi(
        m,
        s,
        f.reduced_tx_set_used,
        qp.base_qindex,
        q[m.segment_id() as usize],
        tt,
        ts,
        c,
        w,
    );
}

// SAFETY: caller guarantees `cm`, `xd`, `(*xd).mi[0]`, `(*xd).tile_ctx`, and `w`
// are valid, with `(*xd).tile_ctx` and `w` exclusively owned by this tile thread.
pub unsafe extern "C-unwind" fn av1_write_tx_type(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    tt: TX_TYPE,
    ts: TX_SIZE,
    w: *mut aom_writer,
) {
    let (m, tc, q) = (&**(*xd).mi, &mut *(*xd).tile_ctx, &(*xd).qindex);
    let (s, f, qp) = (&(*cm).seg, &(*cm).features, &(*cm).quant_params);
    write_tx_type_entry(m, s, f, qp, q, tt, ts, tc, &mut *w);
}

use crate::av1::encoder::encoder::field::{fld, Element as _, Field, Project as _};

const REF_CDF_FNS: [unsafe extern "C-unwind" fn(*const MACROBLOCKD) -> *mut aom_cdf_prob; 16] = [
    av1_get_reference_mode_cdf,
    av1_get_comp_reference_type_cdf,
    av1_get_pred_cdf_uni_comp_ref_p,
    av1_get_pred_cdf_uni_comp_ref_p1,
    av1_get_pred_cdf_uni_comp_ref_p2,
    av1_get_pred_cdf_comp_ref_p,
    av1_get_pred_cdf_comp_ref_p1,
    av1_get_pred_cdf_comp_ref_p2,
    av1_get_pred_cdf_comp_bwdref_p,
    av1_get_pred_cdf_comp_bwdref_p1,
    av1_get_pred_cdf_single_ref_p1,
    av1_get_pred_cdf_single_ref_p2,
    av1_get_pred_cdf_single_ref_p3,
    av1_get_pred_cdf_single_ref_p4,
    av1_get_pred_cdf_single_ref_p5,
    av1_get_pred_cdf_single_ref_p6,
];

mod raw_tile {
    use super::*;
    use crate::av1::common::blockd::av1_get_max_eob;
    use crate::av1::common::common_data::{tx_size_high_unit, tx_size_wide_unit};

    /// Rounds `n` up to a multiple of `1 << log2`, as the context buffers are allocated.
    fn mib_align(n: i32, log2: i32) -> i32 {
        n.saturating_add((1 << log2) - 1) >> log2 << log2
    }

    pub(super) struct RawTileOps {
        cpi: *mut AV1_COMP,
        td: *mut ThreadData,
        tile_dst: *mut u8,
        tile_buf_size: usize,
        tok_cur: *const TokenExtra,
        tok_end: *const TokenExtra,
        /// Row and column of the only tile this value may pack.
        own: (i32, i32),
        /// Mode info rows and columns of that tile; the columns cover whole superblocks.
        own_rows: (i32, i32),
        own_cols: (i32, i32),
        /// Number of its rows and columns inside the frame.
        own_size: (u32, u32),
        /// `InitTile` has set the above context pointers of `td`.
        tile_set: bool,
        /// `SetCbCoefBuff` has set the coefficient buffer of `td`.
        /// Superblock whose coefficient buffer is set.
        cb_sb: Option<(i32, i32)>,
        /// Row, column and size of the block `SetupBlock` has selected.
        block: Option<(i32, i32, BLOCK_SIZE)>,
        mp: CommonModeInfoParams,
        ext_stride: i32,
        ext_base: *mut MB_MODE_INFO_EXT_FRAME,
        atx_rows: *mut *mut TXFM_CONTEXT,
        ctx_rows: i32,
        ctx_cols: i32,
        ctx_planes: i32,
        enc_seg_map: *mut u8,
        cur_seg_map: *mut u8,
        seq: SequenceHeader,
        allow_ibc: bool,
        skip_over4x4: i32,
        num_planes: i32,
    }

    impl RawTileOps {
        // SAFETY: caller guarantees that `cpi`, with the frame, sequence and tile data it points to,
        // is valid for concurrent reads across tile workers for as long as the returned value is
        // used, and that its mode info and context arrays match the dimensions stored next to them.
        // `td` is exclusively owned by this worker and disjoint from `(*cpi).common`; its
        // `tile_ctx` and `error_info` are valid or null. `tile_dst` is null or has `tile_buf_size`
        // bytes that only this worker writes. No other worker uses the blocks and contexts of the tile
        // at row and column `own`. The segment maps cover the frame. Mode info, mode info extensions
        // and coefficients of the tile are the ones the encoder has recorded for it, and the closures
        // given to `with_td` and `with_mi` keep them, and the pointers in `td`, that way.
        #[inline(always)]
        pub(super) unsafe fn new(
            cpi: *mut AV1_COMP,
            td: *mut ThreadData,
            tile_dst: *mut u8,
            tile_buf_size: usize,
            own: (i32, i32),
        ) -> Self {
            let cm = &raw const (*cpi).common;
            let seq = *(*cm).seq_params;
            let tiles = (*cm).tiles;
            assert!(
                (0..tiles.rows).contains(&own.0) && (0..tiles.cols).contains(&own.1),
                "tile outside the frame"
            );
            let (tr, tc, log2) = (own.0 as usize, own.1 as usize, seq.mib_size_log2);
            let (rows, cols) = (&tiles.row_start_sb, &tiles.col_start_sb);
            let above = (*cm).above_contexts;
            let mp = (*cm).mi_params;
            let own_rows = (rows[tr] << log2, rows[tr + 1] << log2);
            let own_cols = (cols[tc] << log2, cols[tc + 1] << log2);
            let inside = |(from, to): (i32, i32), end: i32| (to.min(end) - from).max(0) as u32;
            Self {
                cpi,
                td,
                tile_dst,
                tile_buf_size: if tile_dst.is_null() { 0 } else { tile_buf_size },
                tok_cur: core::ptr::null(),
                tok_end: core::ptr::null(),
                own,
                own_rows,
                own_cols,
                own_size: (inside(own_rows, mp.mi_rows), inside(own_cols, mp.mi_cols)),
                tile_set: false,
                cb_sb: None,
                block: None,
                mp,
                ext_stride: (*cpi).mbmi_ext_info.stride,
                ext_base: (*cpi).mbmi_ext_info.frame_base,
                atx_rows: above.txfm,
                ctx_rows: above.num_tile_rows,
                ctx_cols: mib_align(above.num_mi_cols, MAX_MIB_SIZE_LOG2),
                ctx_planes: above.num_planes,
                enc_seg_map: (*cpi).enc_seg.map,
                cur_seg_map: (*cm)
                    .cur_frame
                    .as_ref()
                    .map_or(core::ptr::null_mut(), |f| f.seg_map),
                seq,
                allow_ibc: av1_allow_intrabc(cm) != 0,
                skip_over4x4: (*cpi).cyclic_refresh.as_ref().map_or(0, |r| r.skip_over4x4),
                num_planes: num_planes_from_seq(&seq),
            }
        }

        #[inline(always)]
        fn rd_cpi<T: Copy>(&self, f: Field<AV1_COMP, T>) -> T {
            // SAFETY: `self.cpi` is valid for read-only per-frame field access per `new`.
            unsafe { self.cpi.at(f).read() }
        }

        /// Whether (`r`, `c`) lies inside the frame.
        #[inline(always)]
        fn holds_mi(&self, r: i32, c: i32) -> bool {
            (0..self.mp.mi_rows).contains(&r) && (0..self.mp.mi_cols).contains(&c)
        }

        /// Mode info in the cell (`r`, `c`) of the grid.
        #[inline(always)]
        fn grid_mi(&self, r: i32, c: i32) -> Option<&MB_MODE_INFO> {
            assert!(
                self.holds_mi(r, c) && !self.mp.mi_grid_base.is_null(),
                "mode info outside the frame"
            );
            let cell = r as isize * self.mp.mi_stride as isize + c as isize;
            // SAFETY: the cell lies inside the grid. It is null or points at mode info that no
            // worker writes while tiles are packed (see `new`).
            unsafe { self.mp.mi_grid_base.offset(cell).read().as_ref() }
        }

        /// Block size in the cell (`r`, `c`) of the mode info grid.
        #[inline(always)]
        fn grid_bsize(&self, r: i32, c: i32) -> BLOCK_SIZE {
            self.grid_mi(r, c).expect("mode info").bsize
        }

        /// Whether the mode info at (`r`, `c`) is intra, without block copy. Only then do its
        /// transforms have one size.
        #[inline(always)]
        fn is_intra(&self, r: i32, c: i32) -> bool {
            self.grid_mi(r, c)
                .is_some_and(|m| !crate::av1::common::blockd::mbmi_is_inter(m))
        }

        /// Superblock of (`r`, `c`).
        #[inline(always)]
        fn superblock(&self, r: i32, c: i32) -> (i32, i32) {
            (r >> self.seq.mib_size_log2, c >> self.seq.mib_size_log2)
        }

        /// Whether the coefficient buffer is that of the superblock the current block is in.
        #[inline(always)]
        fn holds_coeffs(&self) -> bool {
            self.cb_sb.is_some_and(|sb| {
                self.block
                    .is_some_and(|(r, c, _)| self.superblock(r, c) == sb)
            })
        }

        /// `get_partition` of libaom.
        #[inline]
        fn partition_at(&self, r: i32, c: i32, bs: BLOCK_SIZE) -> PARTITION_TYPE {
            if !self.holds_mi(r, c) {
                return PARTITION_INVALID as PARTITION_TYPE;
            }
            let (w, h) = (
                i32::from(mi_size_wide[bs as usize]),
                i32::from(mi_size_high[bs as usize]),
            );
            let ext = bs > BLOCK_8X8 && r + w / 2 < self.mp.mi_rows && c + h / 2 < self.mp.mi_cols;
            crate::av1::common::av1_common_int::classify_partition(
                bs,
                self.grid_bsize(r, c),
                ext,
                || self.grid_bsize(r, c + w / 2),
                || self.grid_bsize(r + h / 2, c),
            )
        }

        /// Whether (`r`, `c`) lies inside this worker's tile.
        #[inline(always)]
        fn holds_own(&self, r: i32, c: i32) -> bool {
            (r.wrapping_sub(self.own_rows.0) as u32) < self.own_size.0
                && (c.wrapping_sub(self.own_cols.0) as u32) < self.own_size.1
        }

        /// Whether the above and left contexts at (`r`, `c`) hold `w` by `h` mode info units.
        #[inline(always)]
        fn holds_ctx(&self, r: i32, c: i32, w: i32, h: i32) -> bool {
            self.tile_set
                && self.holds_own(r, c)
                && w >= 0
                && h >= 0
                && w <= self.ctx_cols.min(self.own_cols.1) - c
                && h <= MAX_MIB_SIZE - (r & MAX_MIB_MASK)
        }

        /// Like [`Self::holds_ctx`], for `row` and `col` units into the current block.
        #[inline(always)]
        fn holds_block_ctx(&self, row: i32, col: i32, w: i32, h: i32) -> bool {
            self.block.is_some_and(|(r, c, _)| {
                (0..MAX_MIB_SIZE).contains(&row)
                    && (0..MAX_MIB_SIZE).contains(&col)
                    && self.holds_ctx(r, c, col.saturating_add(w), row.saturating_add(h))
            })
        }

        /// Checks every caller-supplied value `raw_tile_exec` turns into an address or length, and
        /// that the tile, block and coefficient pointers the operation reads were set before.
        #[inline(always)]
        fn check_op(&self, op: &core_impl::TileFfi<'_>) -> bool {
            use core_impl::{TileFfi as T, TileQuery as Q};
            let in_block = self.block.is_some();
            let bsize = |b: BLOCK_SIZE| b < BLOCK_SIZES_ALL as BLOCK_SIZE;
            let tx = |t: TX_SIZE| t < TX_SIZES_ALL as TX_SIZE;
            let units = |t: TX_SIZE| (tx_size_wide_unit[t as usize], tx_size_high_unit[t as usize]);
            match op {
                T::InitTile(t, _, np) => {
                    (0..self.ctx_rows).contains(&t.tile_row)
                        && t.tile_row == self.own.0
                        && (0..=self.ctx_planes).contains(np)
                        && t.mi_col_start == self.own_cols.0
                        && t.mi_col_end == self.own_cols.1.min(self.mp.mi_cols)
                        && self.own_cols.1 <= self.ctx_cols
                }
                T::SbRowSetup(tr, tc, sr) => {
                    let (rows, cols) = (
                        self.rd_cpi(fld!(AV1_COMP, common.tiles.rows)),
                        self.rd_cpi(fld!(AV1_COMP, common.tiles.cols)),
                    );
                    (*tr, *tc) == self.own
                        && (0..rows.min(MAX_TILE_ROWS as i32)).contains(tr)
                        && (0..cols.min(MAX_TILE_COLS as i32)).contains(tc)
                        && {
                            let start = self.rd_cpi(fld!(AV1_COMP, common.tiles.row_start_sb));
                            let i = *tr as usize;
                            (0..start[i + 1].saturating_sub(start[i])).contains(sr)
                        }
                }
                T::SetCbCoefBuff(r, c) => self.holds_own(*r, *c),
                T::PartitionGather(_, x, b) => *x < 20 && bsize(*b),
                T::UpdateExtPartCtx(r, c, s, b, p) => {
                    bsize(*s)
                        && bsize(*b)
                        && *p < EXT_PARTITION_TYPES as PARTITION_TYPE
                        && *s == crate::av1::common::blockd::get_partition_subsize(*b, *p)
                        && self.holds_ctx(
                            *r,
                            *c,
                            i32::from(mi_size_wide[*b as usize]),
                            i32::from(mi_size_high[*b as usize]),
                        )
                }
                T::SetupBlock(t, r, c) => {
                    self.tile_set
                        && self.holds_own(*r, *c)
                        && t.mi_row_start == self.own_rows.0
                        && t.mi_col_start == self.own_cols.0
                        && t.tile_row == self.own.0
                        && {
                            // libaom derives the neighbors from the position, so a block has to
                            // start there.
                            let bs = self.grid_bsize(*r, *c) as usize;
                            let (w, h) = (mi_size_wide[bs], mi_size_high[bs]);
                            r & (i32::from(h) - 1) | c & (i32::from(w) - 1) == 0
                        }
                }
                T::TxfmPartUpdate(c, r, t, pt) => {
                    let (w, h) = if tx(*pt) { units(*pt) } else { (-1, -1) };
                    tx(*t) && w > 0 && self.holds_block_ctx(*r, *c, w, h)
                }
                T::SetTxfmCtxs(t, w, h, _) => tx(*t) && self.holds_block_ctx(0, 0, *w, *h),
                T::WriteIntraCoeffsMb(b) => {
                    self.holds_coeffs()
                        && self
                            .block
                            .is_some_and(|(r, c, bs)| bs == *b && self.is_intra(r, c))
                }
                T::WriteCoeffsTxb(r, c, p, b, t) => {
                    self.holds_coeffs()
                        && tx(*t)
                        && (0..self.num_planes).contains(p)
                        && self.block.is_some_and(|(_, _, bs)| {
                            let (w, h) = units(*t);
                            (0..i32::from(mi_size_high[bs as usize])).contains(r)
                                && (0..i32::from(mi_size_wide[bs as usize])).contains(c)
                                && *b >= 0
                                && b.saturating_add(w * h) <= MAX_MIB_SIZE * MAX_MIB_SIZE
                        })
                }
                T::SetSpatialSegId(enc, bs, r, c, _) => {
                    let map = if *enc {
                        self.enc_seg_map
                    } else {
                        self.cur_seg_map
                    };
                    self.block == Some((*r, *c, *bs)) && !map.is_null()
                }
                T::GetSpatialSegPred(_) => in_block && !self.cur_seg_map.is_null(),
                T::SetRefPtrs(a, b) => (-1..=7).contains(a) && (-1..=7).contains(b),
                T::EncodeMv(i, _, hp) => in_block && *i <= 1 && (-1..=1).contains(hp),
                T::WriteRefCdf(core_impl::RefCdfKind::YModeKf, v) => {
                    in_block && (0..INTRA_MODES as i32).contains(v)
                }
                T::WriteRefCdf(_, v) => in_block && (0..=1).contains(v),
                T::PaletteIndexCache(pl, n, ..) => {
                    in_block && (0..=1).contains(pl) && (0..=PALETTE_MAX_SIZE as i32).contains(n)
                }
                T::PaletteVInfo(bd) => in_block && (8..=12).contains(bd),
                T::PackPaletteTokens(bs, ..) => bsize(*bs),
                T::EncodeDv | T::CollectNbRefCounts | T::ReadMbmiExtFrame => in_block,
                T::StopTileEncode(bc) => {
                    let off = (bc.buffer as usize).checked_sub(self.tile_dst as usize);
                    off.and_then(|o| o.checked_add(bc.size))
                        .is_some_and(|e| e <= self.tile_buf_size)
                }
                T::TileError(m) => !m.to_bytes().contains(&b'%'),
                T::StartTileEncode(_, tr, tc, ..) => (*tr, *tc) == self.own,
                T::TokensExhausted => true,
                T::Query(q) => match q {
                    Q::MaxBlockHigh(b, p) | Q::MaxBlockWide(b, p) => {
                        bsize(*b) && (0..MAX_MB_PLANE as i32).contains(p)
                    }
                    Q::RefFrameType(_) | Q::InterpFiltersAsInt(_) => true,
                    Q::SwitchableInterpCtx(d) => in_block && (0..=1).contains(d),
                    Q::GetPartition(r, c, b) => bsize(*b) && *r >= 0 && *c >= 0,
                    Q::PartitionPlaneCtx(r, c, b) => bsize(*b) && self.holds_ctx(*r, *c, 1, 1),
                    Q::TxfmPartCtx(c, r, b, t) => {
                        bsize(*b) && tx(*t) && self.holds_block_ctx(*r, *c, 1, 1)
                    }
                    Q::CdefStrengthAt(r, c) => self.holds_mi(*r, *c),
                    _ => in_block,
                },
            }
        }

        #[inline(always)]
        fn mb_ptr(&self) -> *mut MACROBLOCK {
            self.td.at(fld!(ThreadData, mb))
        }

        #[inline(always)]
        fn xd_ptr(&self) -> *mut MACROBLOCKD {
            self.td.at(fld!(ThreadData, mb.e_mbd))
        }

        #[inline(always)]
        fn cm_ptr(&self) -> *mut AV1_COMMON {
            self.cpi.at(fld!(AV1_COMP, common))
        }

        #[inline(always)]
        fn cpi_p<T>(&self, f: Field<AV1_COMP, T>) -> *const T {
            self.cpi.cast_const().at(f)
        }
    }

    impl core_impl::TileOps for RawTileOps {
        #[inline(always)]
        fn with_td<R>(&mut self, f: impl FnOnce(&mut ThreadData) -> R) -> R {
            // SAFETY: `self.td` is owned exclusively by this tile thread and no alias into
            // `self.td` (or `(*self.cpi).td`) is accessed while `f` runs.
            f(unsafe { &mut *self.td })
        }

        #[inline(always)]
        fn with_tile_ctx<R>(&mut self, f: impl FnOnce(&mut FRAME_CONTEXT) -> R) -> R {
            // SAFETY: `(*self.td).mb.e_mbd.tile_ctx` is exclusively owned by this tile thread and
            // disjoint from `self.td`; `(*xd).mi` is intentionally NOT touched here.
            f(unsafe { (*self.td).mb.e_mbd.tile_ctx.as_mut() }.expect("tile context"))
        }

        #[inline(always)]
        fn with_mi<R>(&mut self, f: impl FnOnce(&mut MB_MODE_INFO) -> R) -> R {
            assert!(self.block.is_some());
            // SAFETY: `self.block` is only set after `SetupBlock` has already pointed `(*xd).mi` at the
            // current block owned exclusively by this tile thread, disjoint from `self.td`.
            f(unsafe { &mut **(*self.td).mb.e_mbd.mi })
        }

        #[inline(always)]
        fn read_tile_frame_info(&self) -> core_impl::TileFrameInfo {
            let f = self.rd_cpi(fld!(AV1_COMP, common.features));
            let ft = self.rd_cpi(fld!(AV1_COMP, common.current_frame.frame_type));
            let rm = self.rd_cpi(fld!(AV1_COMP, common.current_frame.reference_mode));
            let sk = self.rd_cpi(fld!(
                AV1_COMP,
                common.current_frame.skip_mode_info.skip_mode_flag
            ));
            let mi_r = self.rd_cpi(fld!(AV1_COMP, common.mi_params.mi_rows));
            let mi_c = self.rd_cpi(fld!(AV1_COMP, common.mi_params.mi_cols));
            let bq = self.rd_cpi(fld!(AV1_COMP, common.quant_params.base_qindex));
            let cb = self.rd_cpi(fld!(AV1_COMP, common.cdef_info.cdef_bits));
            let seg = self.rd_cpi(fld!(AV1_COMP, common.seg));
            let dq = self.rd_cpi(fld!(AV1_COMP, common.delta_q_info));
            let rst = self
                .rd_cpi(fld!(AV1_COMP, common.rst_info))
                .map(|r| r.frame_restoration_type);
            let ll_s = self.rd_cpi(fld!(AV1_COMP, enc_seg.has_lossless_segment));
            let (seq, ibc, sk4) = (self.seq, self.allow_ibc, self.skip_over4x4);
            core_impl::TileFrameInfo {
                num_planes: num_planes_from_seq(&seq),
                frame_is_intra_only: matches!(u32::from(ft), KEY_FRAME | INTRA_ONLY_FRAME),
                allow_intrabc: ibc,
                allow_screen_content_tools: f.allow_screen_content_tools,
                monochrome: seq.monochrome,
                bit_depth: seq.bit_depth as i32,
                coded_lossless: f.coded_lossless,
                all_lossless: f.all_lossless,
                allow_high_precision_mv: f.allow_high_precision_mv,
                switchable_motion_mode: f.switchable_motion_mode,
                allow_warped_motion: f.allow_warped_motion,
                interp_filter: f.interp_filter,
                enable_dual_filter: seq.enable_dual_filter,
                enable_interintra_compound: seq.enable_interintra_compound,
                enable_masked_compound: seq.enable_masked_compound,
                enable_dist_wtd_comp: seq.order_hint_info.enable_dist_wtd_comp,
                reference_mode: rm,
                tx_mode: f.tx_mode,
                sb_size: seq.sb_size,
                mib_size: seq.mib_size,
                mib_size_log2: seq.mib_size_log2,
                mi_rows: mi_r,
                mi_cols: mi_c,
                base_qindex: bq,
                cdef_bits: cb,
                seg,
                delta_q_info: dq,
                has_lossless_segment: ll_s,
                skip_over4x4: sk4,
                skip_mode_flag: sk,
                rst_types: rst,
            }
        }

        #[inline(always)]
        fn write_lr_sb(
            &mut self,
            w: &mut aom_writer,
            p: i32,
            r: i32,
            c: i32,
            bs: BLOCK_SIZE,
            ft: RestorationType,
            ll: bool,
        ) {
            assert!(
                (0..self.num_planes).contains(&p)
                    && self.holds_mi(r, c)
                    && bs < BLOCK_SIZES_ALL as BLOCK_SIZE
                    && self.with_td(|t| !t.mb.e_mbd.tile_ctx.is_null())
            );
            self.raw_tile_exec(w, None, Some((p, r, c, bs, ft, ll)));
        }

        #[inline(always)]
        fn tile_ffi(
            &mut self,
            w: &mut aom_writer,
            op: core_impl::TileFfi<'_>,
        ) -> core_impl::TileFfiRes {
            assert!(
                self.check_op(&op),
                "tile operation outside the current tile or block"
            );
            self.raw_tile_exec(w, Some(op), None)
        }
    }

    impl RawTileOps {
        #[cfg_attr(not(debug_assertions), inline(always))]
        fn raw_tile_exec(
            &mut self,
            w: &mut aom_writer,
            mut op_opt: Option<core_impl::TileFfi<'_>>,
            lr_opt: Option<(i32, i32, i32, BLOCK_SIZE, RestorationType, bool)>,
        ) -> core_impl::TileFfiRes {
            use core_impl::{
                RefCdfKind as K, TileFfi as T, TileFfiRes as R, TileOps as _, TileQuery as Q,
            };
            if let Some(op) = op_opt {
                match op {
                    T::TokensExhausted => return R::Bool(self.tok_cur == self.tok_end),
                    T::Query(Q::MaxBlockHigh(b, p)) => {
                        assert!((0..MAX_MB_PLANE as i32).contains(&p));
                        return R::I32(self.with_td(|t| {
                            max_block_high_for_plane(
                                t.mb.e_mbd.mb_to_bottom_edge,
                                t.mb.e_mbd.plane[p as usize].subsampling_y,
                                b,
                            )
                        }));
                    }
                    T::Query(Q::MaxBlockWide(b, p)) => {
                        assert!((0..MAX_MB_PLANE as i32).contains(&p));
                        return R::I32(self.with_td(|t| {
                            max_block_wide_for_plane(
                                t.mb.e_mbd.mb_to_right_edge,
                                t.mb.e_mbd.plane[p as usize].subsampling_x,
                                b,
                            )
                        }));
                    }
                    T::Query(Q::VartxMaxTxSize(b, p)) => {
                        let segment = self.with_mi(|m| m.segment_id());
                        let lossless =
                            self.with_td(|t| t.mb.e_mbd.lossless[usize::from(segment)] != 0);
                        return R::I32(max_rect_tx_size(lossless, b, p));
                    }
                    T::Query(Q::RefFrameType(rf)) => {
                        return R::I32(crate::av1::encoder::rdopt::ref_frame_type_safe(rf));
                    }
                    T::Query(Q::InterpFiltersAsInt(f)) => {
                        let (bits, _) = crate::av1::encoder::nonrd_pickmode::read_filter_x(f);
                        return R::I32(bits as i32);
                    }
                    other => op_opt = Some(other),
                }
            }
            const XD_Q: [unsafe extern "C-unwind" fn(*const MACROBLOCKD) -> i32; 7] = [
                get_tx_size_context,
                av1_get_skip_txfm_context,
                av1_get_skip_mode_context,
                av1_get_intra_inter_context,
                av1_get_palette_mode_ctx,
                get_comp_group_idx_context,
                av1_is_interp_needed,
            ];
            const XD_U8: [unsafe extern "C-unwind" fn(*const MACROBLOCKD) -> u8; 2] =
                [av1_get_pred_context_seg_id, is_cfl_allowed];
            const GATHER: [unsafe extern "C-unwind" fn(
                *mut aom_cdf_prob,
                *const aom_cdf_prob,
                BLOCK_SIZE,
            ); 2] = [partition_gather_horz_alike, partition_gather_vert_alike];
            let (cpi, cm, td, wp) = (self.cpi, self.cm_ptr(), self.td, w as *mut aom_writer);
            let (mut cdf2, mut cn, mut cache, mut zc, mut mb) =
                ([0 as aom_cdf_prob; 2], 0, [0u16; 16], 0, 0);
            let (cdf2p, cnp, cachep, zcp, mbp) = (
                cdf2.as_mut_ptr(),
                &raw mut cn,
                cache.as_mut_ptr(),
                &raw mut zc,
                &raw mut mb,
            );
            let (tctx, err_p, atx, ltx) = self.with_td(|t| {
                let d = &t.mb.e_mbd;
                (
                    d.tile_ctx,
                    d.error_info,
                    d.above_txfm_context,
                    d.left_txfm_context,
                )
            });
            assert!(!tctx.is_null(), "tile context");
            let (mb_p, xd) = (self.mb_ptr(), self.xd_ptr());
            let ltx_b: *mut TXFM_CONTEXT = self
                .td
                .at(fld!(ThreadData, mb.e_mbd.left_txfm_context_buffer))
                .elem(0);
            let mut post_start: Option<(&mut aom_writer, *mut u8, usize)> = None;
            let mut post_pal: Option<(&[TokenExtra], &mut FRAME_CONTEXT)> = None;
            let (mut pal_n, mut pal_off, mut seg_w, mut seg_h, mut mm_a) =
                (0usize, 0usize, 0, 0, 0);
            let (mut q_idx, mut u8_idx, mut atx_p, mut ltx_p) = (0usize, 0usize, atx, ltx);
            let (mut res_i32, mut res_i32_b, mut res_ext) = (0i32, 0i32, None);
            let (mut new_toks, mut post_rlf, mut post_zlc) = (None, None, false);
            let (mut post_blk, mut rm_v) = (None, int_mv { as_int: 0 });
            let (mut blk_bs, mut cb_cap, mut cb_n) = (0 as BLOCK_SIZE, 0, 0);
            let mut msg_p = core::ptr::null();
            let (mut pal_ofp, mut pal_ocp) = (core::ptr::null_mut(), core::ptr::null_mut());
            let set_mi = match op_opt {
                Some(T::SetupBlock(_, r, c)) => Some((r, c)),
                _ => None,
            };
            let (set_tile, set_cb) = (
                matches!(op_opt, Some(T::InitTile(..))),
                match op_opt {
                    Some(T::SetCbCoefBuff(r, c)) => Some(self.superblock(r, c)),
                    _ => None,
                },
            );
            let (mi_cur, ext_cur, ndvc_p, nmvc_p, ab_mb, lt_mb) = (
                self.with_td(|t| t.mb.e_mbd.mi),
                self.with_td(|t| t.mb.mbmi_ext_frame),
                tctx.at(fld!(FRAME_CONTEXT, ndvc)),
                tctx.at(fld!(FRAME_CONTEXT, nmvc)),
                self.with_td(|t| t.mb.e_mbd.above_mbmi),
                self.with_td(|t| t.mb.e_mbd.left_mbmi),
            );
            let (mut a0, mut a1, mut a2, mut a3, mut b0) = (0i32, 0i32, 0i32, 0i32, 0u8);
            let (mut p_mi, mut p_seg, mut p_atx_row) = (
                core::ptr::null_mut::<*mut MB_MODE_INFO>(),
                core::ptr::null_mut::<u8>(),
                core::ptr::null_mut::<*mut TXFM_CONTEXT>(),
            );
            let (mut tile_val, mut pal_pl, mut pal_pz) = (
                TileInfo {
                    mi_row_start: 0,
                    mi_row_end: 0,
                    mi_col_start: 0,
                    mi_col_end: 0,
                    tile_row: 0,
                    tile_col: 0,
                },
                0i32,
                0i32,
            );
            let (mut bc_p, mut pcdf_p, mut blk_txm, mut blk_ef) = (
                core::ptr::null_mut::<aom_writer>(),
                core::ptr::null::<aom_cdf_prob>(),
                core::ptr::null_mut::<u8>(),
                core::ptr::null_mut::<MB_MODE_INFO_EXT_FRAME>(),
            );
            let mut ref_cdf_f: unsafe extern "C-unwind" fn(
                *const MACROBLOCKD,
            ) -> *mut aom_cdf_prob = REF_CDF_FNS[0];
            let (mut c0, mut c1, mut r0, mut r1) = (0, 0, 0, 0);
            let (c0p, c1p, r0p, r1p) = (&raw mut c0, &raw mut c1, &raw mut r0, &raw mut r1);
            let lr_pu = lr_opt.map_or(0usize, |(p, ..)| p as usize);
            let ri = self.cpi_p(fld!(AV1_COMP, common.rst_info)).elem(lr_pu);
            let (hu_p, ui_p) = (
                ri.at::<i32>(fld!(RestorationInfo, horz_units)),
                ri.at::<*mut RestorationUnitInfo>(fld!(RestorationInfo, unit_info)),
            );
            let (wi_p, sg_p, tc_p) = (
                xd.at(fld!(MACROBLOCKD, wiener_info)).elem(lr_pu),
                xd.at(fld!(MACROBLOCKD, sgrproj_info)).elem(lr_pu),
                xd.at::<*mut FRAME_CONTEXT>(fld!(MACROBLOCKD, tile_ctx)),
            );
            let (k, tag): (u8, u8) = if let Some((p, r, c, bs, _, _)) = lr_opt {
                (a0, a1, a2, b0) = (p, r, c, bs);
                (38, 0)
            } else {
                match op_opt.as_mut().unwrap() {
                    T::InitTile(t, rlf, np) => {
                        if *rlf {
                            post_rlf = Some(*np);
                        }
                        (a0, a1, a2, a3) = (t.mi_col_start, t.mi_col_end, t.tile_row, *np);
                        (0, 0)
                    }
                    T::SbRowSetup(tr, tc, sr) => {
                        post_zlc = true;
                        (a0, a1, a2) = (*tr, *tc, *sr);
                        (1, 0)
                    }
                    T::SetCbCoefBuff(r, c) => {
                        (a0, a1) = (*r, *c);
                        (2, 0)
                    }
                    T::PartitionGather(v, x, b) => {
                        assert!(*x < 20, "partition_cdf index out of bounds");
                        (a0, b0) = (i32::from(*v), *b);
                        pcdf_p = tctx.at(fld!(FRAME_CONTEXT, partition_cdf)).elem(*x).elem(0);
                        (3, 1)
                    }
                    T::UpdateExtPartCtx(r, c, s, b, p) => {
                        (a0, a1, a2, b0, a3) = (*r, *c, i32::from(*s), *b, i32::from(*p));
                        (4, 0)
                    }
                    T::SetupBlock(t, r, c) => {
                        let idx = *r as isize * self.mp.mi_stride as isize + *c as isize;
                        let ei = get_mi_ext_idx(*r, *c, self.mp.mi_alloc_bsize, self.ext_stride)
                            as isize;
                        p_mi = self.mp.mi_grid_base.wrapping_offset(idx);
                        blk_txm = self.mp.tx_type_map.wrapping_offset(idx);
                        blk_ef = self.ext_base.wrapping_offset(ei);
                        let (ms, ltx_p_cur) = (
                            self.mp.mi_stride,
                            ltx_b.wrapping_offset((*r & MAX_MIB_MASK) as isize),
                        );
                        self.with_td(|td| {
                            (
                                td.mb.e_mbd.mi,
                                td.mb.e_mbd.tx_type_map,
                                td.mb.e_mbd.tx_type_map_stride,
                                td.mb.e_mbd.left_txfm_context,
                            ) = (p_mi, blk_txm, ms, ltx_p_cur);
                            td.mb.mbmi_ext_frame = blk_ef;
                        });
                        p_atx_row = self.atx_rows.wrapping_offset(t.tile_row as isize);
                        tile_val = *t;
                        (a0, a1, a2, a3) = (*r, *c, self.mp.mi_rows, self.mp.mi_cols);
                        (5, 0)
                    }
                    T::TxfmPartUpdate(c, r, tx, pt) => {
                        (atx_p, ltx_p) = (
                            atx.wrapping_offset(*c as isize),
                            ltx.wrapping_offset(*r as isize),
                        );
                        (b0, a0) = (*tx, i32::from(*pt));
                        (6, 0)
                    }
                    T::SetTxfmCtxs(t, w, h, s) => {
                        (b0, a0, a1, a2) = (*t, *w, *h, *s);
                        (7, 0)
                    }
                    T::WriteIntraCoeffsMb(b) => {
                        b0 = *b;
                        (8, 0)
                    }
                    T::WriteCoeffsTxb(r, c, p, b, t) => {
                        let (s, sx, sy) = (
                            self.seq.sb_size as usize,
                            self.seq.subsampling_x,
                            self.seq.subsampling_y,
                        );
                        let sb = i32::from(mi_size_wide[s]) * i32::from(mi_size_high[s]);
                        cb_cap = if *p == 0 { sb } else { sb >> (sx + sy) };
                        cb_n = tx_size_wide_unit[*t as usize] * tx_size_high_unit[*t as usize];
                        (a0, a1, a2, a3, b0) = (*r, *c, *p, *b, *t);
                        (9, 0)
                    }
                    T::SetSpatialSegId(e, bs, r, c, id) => {
                        let (mc, mr) = (self.mp.mi_cols, self.mp.mi_rows);
                        (seg_w, seg_h) = (
                            i32::from(mi_size_wide[*bs as usize]),
                            i32::from(mi_size_high[*bs as usize]),
                        );
                        p_seg = if *e {
                            self.enc_seg_map
                        } else {
                            self.cur_seg_map
                        };
                        (a0, a1, a2, a3, b0) = (
                            r.checked_mul(mc)
                                .and_then(|o| o.checked_add(*c))
                                .expect("map offset"),
                            (mc - *c).min(seg_w),
                            (mr - *r).min(seg_h),
                            mc,
                            *id,
                        );
                        (10, 0)
                    }
                    T::GetSpatialSegPred(s4) => {
                        a0 = *s4;
                        (11, 3)
                    }
                    T::SetRefPtrs(a, b) => {
                        (a0, a1) = (i32::from(*a), i32::from(*b));
                        (12, 0)
                    }
                    T::EncodeDv => (13, 0),
                    T::EncodeMv(i, rm, hp) => {
                        rm_v = *rm;
                        (a0, a1) = (*i as i32, *hp);
                        (14, 0)
                    }
                    T::CollectNbRefCounts => (15, 0),
                    T::WriteRefCdf(K::YModeKf, v) => {
                        a0 = *v;
                        (16, 0)
                    }
                    T::WriteRefCdf(rk, v) => {
                        a0 = *v;
                        ref_cdf_f = REF_CDF_FNS[*rk as usize];
                        (17, 0)
                    }
                    T::PaletteIndexCache(pl, n, of, oc) => {
                        pal_off = (*pl as usize) * PALETTE_MAX_SIZE as usize;
                        (pal_ofp, pal_ocp) = (of.as_mut_ptr(), oc.as_mut_ptr());
                        (a0, a1) = (*pl, *n);
                        (18, 3)
                    }
                    T::PaletteVInfo(bd) => {
                        a0 = *bd;
                        (19, 4)
                    }
                    T::PackPaletteTokens(bs, pl, pz) => {
                        c_assert!(
                            self.tok_cur < self.tok_end,
                            c"*tok < tok_end",
                            c"upstream/aom/av1/encoder/bitstream.c",
                            1530,
                            c"write_modes_b"
                        );
                        assert!(
                            self.tok_cur < self.tok_end && (0..MAX_MB_PLANE as i32).contains(pl)
                        );
                        let (rb, cb) = self.with_td(|t| {
                            let xd = &t.mb.e_mbd;
                            let bh = i32::from(block_size_high[*bs as usize]);
                            let bw = i32::from(block_size_wide[*bs as usize]);
                            let br = if xd.mb_to_bottom_edge >= 0 {
                                bh
                            } else {
                                (xd.mb_to_bottom_edge >> 3) + bh
                            };
                            let bc = if xd.mb_to_right_edge >= 0 {
                                bw
                            } else {
                                (xd.mb_to_right_edge >> 3) + bw
                            };
                            let pd = &xd.plane[*pl as usize];
                            let (sx, sy) = (pd.subsampling_x, pd.subsampling_y);
                            let s8x = i32::from(*pl > 0 && (bw >> sx) < 4);
                            let s8y = i32::from(*pl > 0 && (bh >> sy) < 4);
                            ((br >> sy) + 2 * s8y, (bc >> sx) + 2 * s8x)
                        });
                        pal_n = usize::try_from(i64::from(rb) * i64::from(cb))
                            .expect("palette token count");
                        let rem = (self.tok_end as usize - self.tok_cur as usize)
                            / core::mem::size_of::<TokenExtra>();
                        assert!(pal_n <= rem);
                        (pal_pl, pal_pz) = (*pl, *pz);
                        (20, 0)
                    }
                    T::ReadMbmiExtFrame => (21, 5),
                    T::StartTileEncode(_, tr, tc, _, off) => {
                        assert!(*off < self.tile_buf_size && !self.tile_dst.is_null());

                        (a0, a1) = (*tr, *tc);
                        (22, 0)
                    }
                    T::StopTileEncode(bc) => {
                        bc_p = *bc as *mut aom_writer;
                        (23, 0)
                    }
                    T::TileError(m) => {
                        msg_p = m.as_ptr();
                        (24, 0)
                    }
                    T::Query(q) => {
                        let qk = match q {
                            Q::TxSizeCtx => {
                                q_idx = 0;
                                25
                            }
                            Q::SkipTxfmCtx => {
                                q_idx = 1;
                                25
                            }
                            Q::SkipModeCtx => {
                                q_idx = 2;
                                25
                            }
                            Q::IntraInterCtx => {
                                q_idx = 3;
                                25
                            }
                            Q::PaletteModeCtx => {
                                q_idx = 4;
                                25
                            }
                            Q::CompGroupIdxCtx => {
                                q_idx = 5;
                                25
                            }
                            Q::IsInterpNeeded => {
                                q_idx = 6;
                                25
                            }
                            Q::PredSegIdCtx => {
                                u8_idx = 0;
                                26
                            }
                            Q::IsCflAllowed => {
                                u8_idx = 1;
                                26
                            }
                            Q::IsRectTxAllowed => 27,
                            Q::FilterIntraAllowed => 28,

                            Q::MotionModeAllowed(a) => {
                                mm_a = i32::from(*a);
                                30
                            }
                            Q::CompIndexCtx => 31,
                            Q::SwitchableInterpCtx(d) => {
                                a0 = *d;
                                32
                            }

                            Q::GetPartition(r, c, b) => {
                                return R::I32(i32::from(self.partition_at(*r, *c, *b)));
                            }
                            Q::PartitionPlaneCtx(r, c, b) => {
                                (a0, a1, b0) = (*r, *c, *b);
                                35
                            }
                            Q::TxfmPartCtx(c, r, b, t) => {
                                (atx_p, ltx_p) = (
                                    atx.wrapping_offset(*c as isize),
                                    ltx.wrapping_offset(*r as isize),
                                );
                                (b0, a0) = (*b, i32::from(*t));
                                36
                            }
                            Q::CdefStrengthAt(r, c) => {
                                let i = *r as isize * self.mp.mi_stride as isize + *c as isize;
                                p_mi = self.mp.mi_grid_base.wrapping_offset(i);
                                37
                            }
                            _ => unreachable!(),
                        };
                        (qk, 2)
                    }
                    _ => unreachable!(),
                }
            };
            let (tok_cur, rm_p, t_dst, t_sz) = (
                self.tok_cur,
                &raw const rm_v.as_mv,
                self.tile_dst,
                self.tile_buf_size,
            );
            let ac_p: *mut CommonContexts = cpi.at(fld!(AV1_COMP, common.above_contexts));
            let ti_p: *const TokenInfo = self.cpi_p(fld!(AV1_COMP, token_info));
            let gm_p: *const WarpedMotionParams =
                self.cpi_p(fld!(AV1_COMP, common.global_motion)).elem(0);

            let (f_za, f_ia, f_cb) = (
                av1_zero_above_context,
                av1_init_above_context,
                av1_get_cb_coeff_buffer,
            );
            let (f_up, f_wi, f_wt) = (
                update_ext_partition_context,
                av1_write_intra_coeffs_mb,
                av1_write_coeffs_txb,
            );
            let (f_sp, f_cn, f_pc) = (
                av1_get_spatial_seg_pred,
                av1_collect_neighbors_ref_counts,
                av1_get_palette_cache,
            );
            let (f_ic, f_pv, f_fi) = (
                av1_index_color_cache,
                av1_get_palette_delta_bits_v,
                av1_filter_intra_allowed,
            );
            let (f_mm, f_ci, f_si) = (
                motion_mode_allowed,
                get_comp_index_context,
                av1_get_pred_context_switchable_interp,
            );
            let (f_pp, f_tp) = (partition_plane_context, txfm_partition_context);
            let (f_rlr, f_err, f_smrc, f_ss) = (
                av1_reset_loop_restoration,
                aom_internal_error,
                set_mi_row_col,
                set_segment_id,
            );
            let (f_edv, f_emv, f_ws, f_ym) = (
                av1_encode_dv,
                av1_encode_mv,
                aom_write_symbol,
                get_y_mode_cdf,
            );
            let (f_tu, f_st, f_sr, f_se, f_ra, f_lr) = (
                txfm_partition_update,
                set_txfm_ctxs,
                set_ref_ptrs,
                aom_stop_encode,
                is_rect_tx_allowed,
                av1_loop_restoration_corners_in_sb,
            );
            let lr_n = |st: i32, rows: i32| {
                (rows.max(0) as usize)
                    .checked_mul(st.max(0) as usize)
                    .expect("lr")
            };
            let mut lr_out = None;

            let (im, tvp) = (INTRA_MODES as i32, &raw const tile_val);
            let (mh, mw) = (&mi_size_high, &mi_size_wide);
            let g_fn = GATHER[a0.clamp(0, 1) as usize];
            let (q_fn, u_fn, f_tia) = (XD_Q[q_idx], XD_U8[u8_idx], is_token_info_allocated);

            let tok_pair = |t: Option<&TokenList>| {
                t.map_or((core::ptr::null(), 0), |v| {
                    (v.start.cast_const(), v.count as usize)
                })
            };
            let (p_of, p_oc) = (pal_ofp, pal_ocp);
            let (c, w_, t_, mc, rm, nm, cp) = (cpi, wp, td, mi_cur, rm_p, nmvc_p, cachep);
            let mv_at = |mi: *mut MB_MODE_INFO, r: i32| {
                assert!((0..=1).contains(&r), "motion vector index");
                mi.at(fld!(MB_MODE_INFO, mv)).elem(r as usize)
            };
            let pal_at = |mi: *mut MB_MODE_INFO| {
                mi.at(fld!(MB_MODE_INFO, palette_mode_info.palette_colors))
                    .elem(pal_off)
            };
            let (u0, u1, i2, ti, tf, ta) =
                (a0 as usize, a1 as usize, a2 as isize, ti_p, tok_pair, f_tia);
            let mut nt = (k == 1).then(|| tf(None));
            let np_s = self.num_planes;

            use core::slice::from_raw_parts as sl;
            // SAFETY: `cpi`, `cm`, `td`, `w`, and per-tile context/mi pointers are valid for the
            // current tile thread, with no conflicting Rust borrows live during each FFI call.
            unsafe {
                match k {
                    0 => _ = (f_za(cm, xd, a0, a1, a2), f_ia(ac_p, a3, a2, xd)),
                    1 if ta(ti) => nt = Some(tf((*ti).tplist[u0][u1].offset(i2).as_ref())),
                    2 => (*mb_p).cb_coef_buff = f_cb(c, a0, a1),
                    3 => g_fn(cdf2p, pcdf_p, b0),
                    4 => f_up(xd, a0, a1, a2 as u8, b0, a3 as u8),
                    5 => {
                        let bs = (*p_mi).as_ref().expect("mode info").bsize as usize;
                        blk_bs = bs as BLOCK_SIZE;
                        f_smrc(xd, tvp, a0, mh[bs] as i32, a1, mw[bs] as i32, a2, a3);
                        post_blk = Some((*p_atx_row).offset(a1 as isize));
                    }
                    6 => f_tu(atx_p, ltx_p, b0, a0 as u8),
                    7 => f_st(b0, a0, a1, a2, xd),
                    8 => f_wi(cm, mb_p, w_, b0),
                    9 => {
                        // The block's coefficients start at its offset in the superblock's buffers.
                        let (cb, e) = ((*mb_p).cb_coef_buff, ext_cur.as_ref());
                        let e = e.expect("mode info extension");
                        let at = i32::from(e.cb_offset[usize::from(a2 > 0)]) / 16 + a3;
                        let eob = (*cb).eobs[a2 as usize].offset(at as isize);
                        assert!(
                            at + cb_n <= cb_cap && i32::from(*eob) <= av1_get_max_eob(b0),
                            "coefficients outside the superblock's buffers"
                        );
                        f_wt(cm, mb_p, w_, a0, a1, a2, a3, b0);
                    }
                    10 => f_ss(p_seg, a0, a1, a2, a3, b0),
                    11 => (res_i32, res_i32_b) = (i32::from(f_sp(cm, xd, cnp, a0)), cn),
                    12 => f_sr(cm, xd, a0 as i8, a1 as i8),
                    13 => {
                        let e = ext_cur.as_ref().expect("mode info extension");
                        let mut d = e.ref_mv_stack[0].this_mv.as_mv;
                        f_edv(w_, &raw const (**mc).mv[0].as_mv, &raw mut d, ndvc_p);
                    }
                    14 => f_emv(c, w_, t_, mv_at(*mc, a0).cast(), rm, nm, a1),
                    15 => f_cn(xd),
                    16 => f_ws(w_, a0, f_ym(tctx, ab_mb, lt_mb), im),
                    17 => f_ws(w_, a0, ref_cdf_f(xd), 2),
                    18 => {
                        res_i32 = f_pc(xd, a0, cp);
                        res_i32_b = f_ic(cp, res_i32, pal_at(*mc), a1, p_of, p_oc);
                    }
                    19 => res_i32 = f_pv(&raw const (**mc).palette_mode_info, a0, zcp, mbp),
                    20 => post_pal = Some((sl(tok_cur, pal_n), &mut *tctx)),
                    21 => res_ext = Some(*ext_cur.as_ref().expect("mode info extension")),
                    22 => f_rlr(xd, np_s),
                    23 if f_se(bc_p) < 0 && !err_p.is_null() => {
                        f_err(err_p, AOM_CODEC_ERROR, c"Error writing modes".as_ptr());
                    }
                    24 if !err_p.is_null() => f_err(err_p, AOM_CODEC_ERROR, msg_p),
                    25 => res_i32 = q_fn(xd),
                    26 => res_i32 = i32::from(u_fn(xd)),
                    27 => res_i32 = f_ra(xd, *mc),
                    28 => res_i32 = f_fi(cm, *mc),
                    30 => res_i32 = f_mm(gm_p, xd, *mc, mm_a) as i32,
                    31 => res_i32 = f_ci(cm, xd),
                    32 => res_i32 = f_si(xd, a0),

                    35 => res_i32 = f_pp(xd, a0, a1, b0),
                    36 => res_i32 = f_tp(atx_p, ltx_p, b0, a0 as u8),
                    37 => {
                        let m = (*p_mi).as_ref().expect("mode info");
                        res_i32 = i32::from(m.cdef_strength());
                    }
                    38 if f_lr(cm, a0, a1, a2, b0, c0p, c1p, r0p, r1p) != 0 => {
                        let u = sl(*ui_p, lr_n(*hu_p, r1));
                        lr_out = Some((*hu_p, u, &mut *wi_p, &mut *sg_p, &mut **tc_p));
                    }
                    _ => {}
                }
            }
            if let (Some((p, _, _, _, ft, ll)), Some((st, units, wiener, sgr, tctx))) =
                (lr_opt, lr_out)
            {
                for rr in r0..r1 {
                    for cc in c0..c1 {
                        core_impl::loop_restoration_write_sb_coeffs(
                            ft,
                            ll,
                            p,
                            &units[(cc + rr * st) as usize],
                            wiener,
                            sgr,
                            tctx,
                            w,
                        );
                    }
                }
                return R::Unit;
            }
            new_toks = nt;
            if let Some(T::StartTileEncode(ti, tr, tc, bc, off)) = op_opt {
                let tiles = self.rd_cpi(fld!(AV1_COMP, common.tiles));
                tile_set_col(ti, &tiles, self.seq.mib_size_log2, self.mp.mi_cols, tc);
                tile_set_row(ti, &tiles, self.seq.mib_size_log2, self.mp.mi_rows, tr);
                post_start = Some((bc, t_dst.wrapping_add(off), t_sz - off));
            }
            if let Some(ac) = post_blk {
                self.with_td(|t| t.mb.e_mbd.above_txfm_context = ac);
            }
            if let Some(np) = post_rlf {
                self.with_td(|t| {
                    let d = &mut t.mb.e_mbd;
                    reset_loop_filter_delta_fields(&mut d.delta_lf_from_base, &mut d.delta_lf, np);
                });
            }
            if post_zlc {
                let tx_h = crate::av1::common::common_data::tx_size_high[TX_SIZES_LARGEST as usize]
                    as TXFM_CONTEXT;
                self.with_td(|t| {
                    let d = &mut t.mb.e_mbd;
                    d.left_entropy_context = [[0; 32]; 3];
                    d.left_partition_context = [0; 32];
                    d.left_txfm_context_buffer = [tx_h; 32];
                });
            }
            if let Some((r, c)) = set_mi {
                self.block = Some((r, c, blk_bs));
            }
            self.tile_set |= set_tile;
            self.cb_sb = set_cb.or(self.cb_sb);
            if let Some((s, cnt)) = new_toks {
                (self.tok_cur, self.tok_end) = (s, s.wrapping_add(cnt));
            }
            if let Some((sl, ec)) = post_pal {
                let cdf: &mut [[[aom_cdf_prob; 9]; 5]] = if pal_pl != 0 {
                    &mut ec.palette_uv_color_index_cdf[..]
                } else {
                    &mut ec.palette_y_color_index_cdf[..]
                };
                core_impl::pack_map_tokens(w, sl, pal_pz, cdf);
                self.tok_cur = self.tok_cur.wrapping_add(pal_n);
            }
            if let Some((bc, buf, avail)) = post_start {
                aom_start_encode(bc, buf, avail);
            }
            match tag {
                1 => R::Cdf2(cdf2),
                2 => R::I32(res_i32),
                3 => R::I32Pair(res_i32, res_i32_b),
                4 => R::PaletteV(res_i32, zc, mb),
                5 => R::MbmiExt(res_ext.unwrap()),
                _ => R::Unit,
            }
        }
    }
}

use raw_tile::RawTileOps;

mod raw_pack {
    use super::core_impl::PackOps as _;
    use super::*;

    pub(super) struct RawPackOps {
        cpi: *mut AV1_COMP,
        xd: *mut MACROBLOCKD,
        dst: *mut u8,
        dst_cap: usize,
        /// `dst[..init_len]` is initialized and nothing behind it was written yet.
        init_len: usize,
        saved_wb: *mut aom_write_bit_buffer,
    }

    impl RawPackOps {
        // SAFETY: caller guarantees that `cpi` and `xd` are valid for bitstream packing for as long
        // as the returned value is used, including the frame, tile and sequence data they point to,
        // and that `saved_wb` is null or valid. `dst` is null or has `cap` exclusively writable
        // bytes, of which the first `init_len` are initialized and the rest hold nothing that is
        // still needed.
        #[inline(always)]
        pub(super) unsafe fn new(
            cpi: *mut AV1_COMP,
            xd: *mut MACROBLOCKD,
            dst: *mut u8,
            cap: usize,
            init_len: usize,
            saved_wb: *mut aom_write_bit_buffer,
        ) -> Self {
            assert!(!cpi.is_null() && !xd.is_null() && init_len <= cap);
            Self {
                cpi,
                xd,
                dst,
                dst_cap: if dst.is_null() { 0 } else { cap },
                init_len: if dst.is_null() { 0 } else { init_len },
                saved_wb,
            }
        }

        /// End of `off..off + len` if that range lies inside the output buffer.
        #[inline(always)]
        fn span_end(&self, off: usize, len: usize) -> usize {
            let end = off.checked_add(len).expect("output range overflows");
            assert!(end <= self.dst_cap, "output range exceeds the buffer");
            end
        }

        /// Clears `dst[init_len..end]`, so that `dst[..end]` is initialized.
        #[inline(always)]
        fn grow_init(&mut self, end: usize) {
            self.with_dst(end, 0, |_| ());
        }

        fn write_obu_hdr(
            &mut self,
            ty: OBU_TYPE,
            nz: bool,
            ls: bool,
            ext: i32,
        ) -> ([u8; 2], usize) {
            let keep = self.read_hdr_sub().11.expect("primary encoder");
            let mut cnt = self.rd_cpi(fld!(AV1_COMP, frame_header_count));
            let mut hdr = [0u8; 2];
            let n = write_obu_hdr_bytes(keep, &mut cnt, ty, nz, ls, ext, &mut hdr);
            self.wr_cpi(fld!(AV1_COMP, frame_header_count), cnt);
            (hdr, n)
        }

        #[inline(always)]
        pub(super) fn run_pack_out(
            &mut self,
            n: usize,
            sz: Option<&mut MaybeUninit<usize>>,
            ltid: Option<&mut MaybeUninit<i32>>,
        ) -> i32 {
            let (r, s, id) = self.run_pack_bitstream(n);
            if r == AOM_CODEC_OK as i32 {
                if let Some(o) = sz {
                    o.write(s);
                }
                if let (Some(o), Some(v)) = (ltid, id) {
                    o.write(v);
                }
            }
            r
        }

        #[inline(always)]
        fn rd_cpi<T: Copy>(&self, f: Field<AV1_COMP, T>) -> T {
            // SAFETY: `self.cpi` is valid for main-thread leaf-field reads per `new`; `f` names a field of type `T`.
            unsafe { self.cpi.at(f).read() }
        }

        #[inline(always)]
        fn wr_cpi<T: Copy>(&mut self, f: Field<AV1_COMP, T>, v: T) {
            // SAFETY: `self.cpi` is exclusively writable on the main thread per `new`; `f` names a field of type `T`.
            unsafe { self.cpi.at(f).write(v) }
        }

        #[inline(always)]
        fn cm_ptr(&self) -> *mut AV1_COMMON {
            self.cpi.at(fld!(AV1_COMP, common))
        }

        #[allow(clippy::type_complexity)]
        fn read_hdr_sub(
            &self,
        ) -> (
            SequenceHeader,
            (i32, [i32; 7], [i32; 7]),
            bool,
            [Option<(u32, u32, (i32, i32, i32, i32), bool, aom_film_grain_t)>; 8],
            Option<aom_film_grain_t>,
            Option<[WarpedMotionParams; 8]>,
            Option<([i8; 8], [i8; 2])>,
            (bool, bool, bool, bool, bool, bool, bool),
            [i32; 7],
            i32,
            usize,
            Option<u32>,
        ) {
            let cm_p = self.cm_ptr();
            let all_ll = self.rd_cpi(fld!(AV1_COMP, common.features.all_lossless));
            let cod_ll = self.rd_cpi(fld!(AV1_COMP, common.features.coded_lossless));
            let er_m = self.rd_cpi(fld!(AV1_COMP, common.features.error_resilient_mode));
            let ft = self.rd_cpi(fld!(AV1_COMP, common.current_frame.frame_type));
            let ridx = self.rd_cpi(fld!(AV1_COMP, common.remapped_ref_idx));
            let tiles = self.rd_cpi(fld!(AV1_COMP, common.tiles));
            let nt = tiles.rows * tiles.cols;
            let nw_m =
                self.rd_cpi(fld!(AV1_COMP, mt_info.num_mod_workers).nth(MOD_PACK_BS as usize));
            let mt_en = self.rd_cpi(fld!(AV1_COMP, mt_info.pack_bs_mt_enabled));
            let (seq_p, ppi_p, rfm_p, cf_p, pf_p, td_p, src_p) = (
                self.rd_cpi(fld!(AV1_COMP, common.seq_params)),
                self.rd_cpi(fld!(AV1_COMP, ppi)),
                self.rd_cpi(fld!(AV1_COMP, common.ref_frame_map)),
                self.rd_cpi(fld!(AV1_COMP, common.cur_frame)),
                self.rd_cpi(fld!(AV1_COMP, common.prev_frame)),
                self.rd_cpi(fld!(AV1_COMP, tile_data)),
                self.rd_cpi(fld!(AV1_COMP, source)),
            );
            let mut sums = [0u64; 4096];
            let cnt = (nt.max(0) as usize).min(sums.len());
            assert!(
                cnt == 0
                    || td_p.is_null()
                    || cnt as i64 <= i64::from(self.rd_cpi(fld!(AV1_COMP, allocated_tiles))),
                "tile count exceeds `tile_data`"
            );
            let cnt = if td_p.is_null() { 0 } else { cnt };
            assert!(!seq_p.is_null());
            let f_pri = get_primary_ref_frame_buf;
            let want_pri = !all_ll && !cod_ll;
            let mk_ref = |r: &RefCntBuffer, cw: i32, ch: i32| {
                (
                    r.order_hint,
                    r.display_order_hint,
                    (cw, ch, r.buf.render_width, r.buf.render_height),
                    r.film_grain_params_present != 0,
                    r.film_grain_params,
                )
            };
            let show_ex = crate::av1::encoder::encoder::encode_show_existing_frame_safe(
                self.rd_cpi(fld!(AV1_COMP, common.show_existing_frame)),
                er_m,
                ft,
            );
            let rsz = crate::av1::encoder::encoder::resize_scaled_safe(
                self.rd_cpi(fld!(AV1_COMP, common.superres_upscaled_width)),
                self.rd_cpi(fld!(AV1_COMP, common.superres_upscaled_height)),
                self.rd_cpi(fld!(AV1_COMP, common.render_width)),
                self.rd_cpi(fld!(AV1_COMP, common.render_height)),
            );
            let srs = self.rd_cpi(fld!(AV1_COMP, common.width))
                != self.rd_cpi(fld!(AV1_COMP, common.superres_upscaled_width));
            let mk_r = |r: &RefCntBuffer| {
                let (w, h) = crate::av1::encoder::encoder::yv12_crop_wh(&r.buf);
                mk_ref(r, w, h)
            };
            let fill_sums = |dst: &mut [u64], src: &[TileDataEnc]| {
                for (d, t) in dst.iter_mut().zip(src) {
                    *d = t.abs_sum_level;
                }
            };
            let mk_pp = |p: &AV1_PRIMARY| {
                let keep = p.level_params.keep_level_stats;
                (p.rtc_ref, p.buffer_removal_time_present, keep)
            };
            let mk_mr = |s: &YV12_BUFFER_CONFIG| s.metadata;
            use core::slice::from_raw_parts as sl;
            // SAFETY: `self.cpi` is exclusively accessible on the main thread; reads only
            // frame-header leaf sub-pointers (`seq_params`, `ppi`, `ref_frame_map`, `cur_frame`,
            // `prev_frame`, `tile_data`, `source.metadata`) without creating a whole-struct `&*cm`.
            let (seq, ppi_r, rmap, cf_r, pf_r, pri_r, meta_r) = unsafe {
                let rm = rfm_p.map(|p| p.as_ref().map(mk_r));
                if cnt > 0 {
                    fill_sums(&mut sums[..cnt], sl(td_p, cnt));
                }
                let pr = want_pri.then(|| f_pri(cm_p).as_ref()).flatten();
                let mr = src_p.as_ref().and_then(|s| mk_mr(s).as_ref());
                let (pp, cf, pf) = (ppi_p.as_ref().map(mk_pp), cf_p.as_ref(), pf_p.as_ref());
                (*seq_p, pp, rm, cf, pf, pr, mr)
            };
            let keep = ppi_r.map(|p| p.2);
            let (rtc, brt_p) = ppi_r.map_or(((0, [0; 7], [0; 7]), false), |(r, b, _)| {
                ((r.set_ref_frame_config, r.reference, r.ref_idx), b)
            });
            let (cur_fg, prev_gm, pri, mc) = (
                cf_r.map(|b| b.film_grain_params),
                pf_r.map(|b| b.global_motion),
                pri_r.map(|p| (p.ref_deltas, p.mode_deltas)),
                meta_r.map_or(0, |m| m.sz),
            );
            let nw =
                core_impl::calc_pack_bs_mt_workers(sums[..cnt].iter().copied(), nt, nw_m, mt_en);
            let intra_only = matches!(u32::from(ft), KEY_FRAME | INTRA_ONLY_FRAME);
            let flags = (
                show_ex,
                rsz,
                srs,
                u32::from(ft) == S_FRAME,
                intra_only,
                !er_m
                    && seq.order_hint_info.enable_ref_frame_mvs != 0
                    && seq.order_hint_info.enable_order_hint != 0
                    && !intra_only,
                !er_m && !intra_only && seq.enable_warped_motion != 0,
            );
            let ridx7: [i32; 7] = core::array::from_fn(|i| ridx[i]);
            (
                seq, rtc, brt_p, rmap, cur_fg, prev_gm, pri, flags, ridx7, nw, mc, keep,
            )
        }

        fn write_frame_header(&mut self, off: usize, append_trailing_bits: bool) -> u32 {
            let (seq, rtc, brt_p, ref_bufs, cur_fg, prev_gm, pri_d, flags, ref_idx, ..) =
                self.read_hdr_sub();
            let cf = self.rd_cpi(fld!(AV1_COMP, common.current_frame));
            let short_en = self.rd_cpi(fld!(AV1_COMP, sf.rt_sf.enable_ref_short_signaling));
            let show_f = self.rd_cpi(fld!(AV1_COMP, common.show_frame));
            let showable = self.rd_cpi(fld!(AV1_COMP, common.showable_frame));
            let ref_oh = core::array::from_fn(|i| ref_bufs[i].map_or(0, |b| b.0));
            let ref_dims = core::array::from_fn(|i| {
                let idx = ref_idx[i];
                (idx != INVALID_IDX)
                    .then(|| ref_bufs[idx as usize])
                    .flatten()
                    .map(|b| b.2)
            });
            let g_idx = ref_idx[(GOLDEN_FRAME - LAST_FRAME) as usize];
            let gb_oh = (g_idx != INVALID_IDX)
                .then(|| ref_bufs[g_idx as usize])
                .flatten()
                .map(|b| (b.0, b.1));
            let ss_res = if (u32::from(cf.frame_type) == INTER_FRAME || flags.3)
                && short_en
                && seq.order_hint_info.enable_order_hint != 0
                && seq.order_hint_info.enable_ref_frame_mvs == 0
            {
                gb_oh.map_or(0, |(g_oh, g_doh)| {
                    let base = 1u32 << (seq.order_hint_info.order_hint_bits_minus_1 + 1);
                    let rel = cf.order_hint.wrapping_sub(g_oh) as i32;
                    i32::from(
                        cf.display_order_hint.wrapping_div(base) == g_doh.wrapping_div(base)
                            && (0..=64).contains(&rel),
                    )
                })
            } else {
                0
            };
            let (film_grain_cur, film_grain_refs) =
                if seq.film_grain_params_present != 0 && (show_f != 0 || showable != 0) {
                    let pars = cur_fg.expect("cur_frame non-null");
                    let refs = (pars.apply_grain != 0 && pars.update_parameters == 0).then(|| {
                        core::array::from_fn(|i| {
                            let idx = ref_idx[i];
                            (idx != INVALID_IDX)
                                .then(|| ref_bufs[idx as usize])
                                .flatten()
                                .map_or((idx, false, pars), |b| (idx, b.3, b.4))
                        })
                    });
                    (Some(pars), refs)
                } else {
                    (None, None)
                };
            let rst = self.rd_cpi(fld!(AV1_COMP, common.rst_info));
            let data = core_impl::FrameHeaderData {
                seq_params: seq,
                quant_params: self.rd_cpi(fld!(AV1_COMP, common.quant_params)),
                features: self.rd_cpi(fld!(AV1_COMP, common.features)),
                tiles: self.rd_cpi(fld!(AV1_COMP, common.tiles)),
                seg: self.rd_cpi(fld!(AV1_COMP, common.seg)),
                delta_q_info: self.rd_cpi(fld!(AV1_COMP, common.delta_q_info)),
                lf: self.rd_cpi(fld!(AV1_COMP, common.lf)),
                cdef_info: self.rd_cpi(fld!(AV1_COMP, common.cdef_info)),
                frame_type: cf.frame_type,
                show_frame: show_f,
                showable_frame: showable,
                show_existing_frame: self.rd_cpi(fld!(AV1_COMP, common.show_existing_frame)),
                encode_show_existing: flags.0,
                is_sframe: flags.3,
                is_intra_only: flags.4,
                existing_fb_idx_to_show: self.rd_cpi(fld!(AV1_COMP, existing_fb_idx_to_show)),
                frame_presentation_time: self
                    .rd_cpi(fld!(AV1_COMP, common.frame_presentation_time)),
                ref_frame_id: self.rd_cpi(fld!(AV1_COMP, common.ref_frame_id)),
                current_frame_id: self.rd_cpi(fld!(AV1_COMP, common.current_frame_id)),
                superres_upscaled_width: self
                    .rd_cpi(fld!(AV1_COMP, common.superres_upscaled_width)),
                superres_upscaled_height: self
                    .rd_cpi(fld!(AV1_COMP, common.superres_upscaled_height)),
                superres_scale_denominator: self
                    .rd_cpi(fld!(AV1_COMP, common.superres_scale_denominator)),
                render_width: self.rd_cpi(fld!(AV1_COMP, common.render_width)),
                render_height: self.rd_cpi(fld!(AV1_COMP, common.render_height)),
                resize_scaled: flags.1,
                superres_scaled: flags.2,
                order_hint: cf.order_hint,
                refresh_frame_flags: cf.refresh_frame_flags,
                reference_mode: cf.reference_mode,
                skip_mode_allowed: cf.skip_mode_info.skip_mode_allowed,
                skip_mode_flag: cf.skip_mode_info.skip_mode_flag,
                temporal_layer_id: self.rd_cpi(fld!(AV1_COMP, common.temporal_layer_id)),
                spatial_layer_id: self.rd_cpi(fld!(AV1_COMP, common.spatial_layer_id)),
                buffer_removal_time_present: brt_p,
                buffer_removal_times: self.rd_cpi(fld!(AV1_COMP, common.buffer_removal_times)),
                enable_ref_short_signaling: short_en,
                short_sig_check_result: ss_res,
                ref_order_hints: ref_oh,
                ref_map_idx: ref_idx,
                rtc_set_ref_frame_config: rtc.0,
                rtc_reference: rtc.1,
                rtc_ref_idx: rtc.2,
                svc_number_spatial_layers: self.rd_cpi(fld!(AV1_COMP, svc.number_spatial_layers)),
                ref_yv12_dims: ref_dims,
                might_allow_ref_frame_mvs: flags.5,
                might_allow_warped_motion: flags.6,
                mi_cols: self.rd_cpi(fld!(AV1_COMP, common.mi_params.mi_cols)),
                mi_rows: self.rd_cpi(fld!(AV1_COMP, common.mi_params.mi_rows)),
                num_planes: num_planes_from_seq(&seq),
                primary_ref_deltas: pri_d,
                rst_types: core::array::from_fn(|i| rst[i].frame_restoration_type),
                rst_unit_sizes: core::array::from_fn(|i| rst[i].restoration_unit_size),
                global_motion: self.rd_cpi(fld!(AV1_COMP, common.global_motion)),
                prev_global_motion: prev_gm,
                film_grain_cur,
                film_grain_refs,
            };
            let mut scratch = [0u8; HDR_SCRATCH_BYTES];
            let res =
                core_impl::write_frame_header_obu_core(&data, &mut scratch, append_trailing_bits);
            match res {
                Err((code, msg)) => {
                    self.pack_op(core_impl::PackOp::Error(code, msg));
                    0
                }
                Ok(eff) => {
                    self.wr_cpi(
                        fld!(AV1_COMP, common.current_frame.frame_refs_short_signaling),
                        eff.frame_refs_short_signaling,
                    );
                    if let Some(brt) = eff.updated_brt {
                        self.wr_cpi(fld!(AV1_COMP, common.buffer_removal_times), brt);
                    }
                    let n = eff.bytes as usize;
                    if n > 0 {
                        self.with_dst(off, n, |d| d.copy_from_slice(&scratch[..n]));
                    }
                    self.commit_hdr_xd(
                        off,
                        eff.set_base_qindex,
                        eff.reset_lf_delta,
                        data.num_planes,
                        eff.saved_bit_offset,
                    );
                    eff.bytes
                }
            }
        }

        fn commit_hdr_xd(
            &mut self,
            off: usize,
            bq: Option<i32>,
            rlf: bool,
            np: i32,
            sbo: Option<u32>,
        ) {
            let dst = self.dst;
            let (x, wb) = self.xd_and_wb();
            if let Some(q) = bq {
                x.current_base_qindex = q;
            }
            if rlf {
                reset_loop_filter_delta_fields(&mut x.delta_lf_from_base, &mut x.delta_lf, np);
            }
            if let (Some(w), Some(bit_offset)) = (wb, sbo) {
                *w = aom_write_bit_buffer {
                    bit_buffer: dst.wrapping_add(off),
                    bit_offset,
                };
            }
        }

        pub(super) fn run_tg_headers(
            &mut self,
            tile_idx: i32,
            p: &mut PackBSParams,
            total: &mut u32,
        ) {
            let (seq, ..) = self.read_hdr_sub();
            let tiles = self.rd_cpi(fld!(AV1_COMP, common.tiles));
            let num_tg = self.rd_cpi(fld!(AV1_COMP, num_tg));
            core_impl::write_obu_tg_tile_headers_core(
                self,
                tile_idx,
                num_tg,
                seq.has_nonzero_operating_point_idc,
                &tiles,
                p.obu_extn_header,
                &mut p.obu_header_size,
                &mut p.curr_tg_hdr_size,
                total,
            );
        }

        pub(super) fn run_last_tile_info(
            &mut self,
            fh_bytes: Option<(&[u8], usize)>,
            curr_tg_data_size: &mut usize,
            total_size: &mut u32,
            largest_tile_id: &mut i32,
            is_first_tg: &mut i32,
            obu_header_size: u32,
            obu_extn_header: u8,
        ) -> usize {
            let (seq, ..) = self.read_hdr_sub();
            let num_tg = self.rd_cpi(fld!(AV1_COMP, num_tg));
            let erm = self.rd_cpi(fld!(AV1_COMP, common.features.error_resilient_mode));
            core_impl::write_last_tile_info_core(
                self,
                num_tg,
                erm,
                seq.has_nonzero_operating_point_idc,
                fh_bytes,
                curr_tg_data_size,
                total_size,
                largest_tile_id,
                is_first_tg,
                obu_header_size,
                obu_extn_header,
            )
        }

        pub(super) fn run_pack_bitstream(&mut self, dst_size: usize) -> (i32, usize, Option<i32>) {
            let (mut out_sz, mut ltid) = (0usize, None);
            let ret = core_impl::pack_bitstream_core(self, dst_size, &mut out_sz, &mut ltid);
            (ret, out_sz, ltid)
        }
    }

    impl core_impl::PackOps for RawPackOps {
        fn read_pack_info(&mut self) -> core_impl::PackBitstreamInfo {
            if self.rd_cpi(fld!(AV1_COMP, common.delta_q_info.delta_q_present_flag)) != 0
                && self.rd_cpi(fld!(AV1_COMP, deltaq_used)) == 0
            {
                self.wr_cpi(fld!(AV1_COMP, common.delta_q_info.delta_q_present_flag), 0);
            }
            self.wr_cpi(fld!(AV1_COMP, frame_header_count), 0);
            let (seq, _, _, _, _, _, _, flags, _, nw, mc, _) = self.read_hdr_sub();
            let t = self.rd_cpi(fld!(AV1_COMP, common.tiles));
            let f = self.rd_cpi(fld!(AV1_COMP, common.features));
            let seg = self.rd_cpi(fld!(AV1_COMP, common.seg));
            core_impl::PackBitstreamInfo {
                frame_type: self.rd_cpi(fld!(AV1_COMP, common.current_frame.frame_type)),
                temporal_layer_id: self.rd_cpi(fld!(AV1_COMP, common.temporal_layer_id)),
                spatial_layer_id: self.rd_cpi(fld!(AV1_COMP, common.spatial_layer_id)),
                has_nonzero_op_idc: seq.has_nonzero_operating_point_idc,
                show_frame: self.rd_cpi(fld!(AV1_COMP, common.show_frame)),
                show_existing: flags.0,
                num_tg: self.rd_cpi(fld!(AV1_COMP, num_tg)),
                large_scale: t.large_scale,
                tile_rows: t.rows,
                tile_cols: t.cols,
                tile_log2_rows: t.log2_rows,
                tile_log2_cols: t.log2_cols,
                tile_width: t.width,
                tile_height: t.height,
                disable_cdf_update: f.disable_cdf_update,
                metadata_count: mc,
                seg_enabled: seg.enabled,
                seg_update_map: seg.update_map,
                primary_ref_frame: f.primary_ref_frame,
                seg_tmp_pred_cost: self.rd_cpi(fld!(AV1_COMP, td.rd_counts.seg_tmp_pred_cost)),
                num_pack_workers: nw,
            }
        }

        #[inline(always)]
        fn with_dst<R>(&mut self, off: usize, len: usize, f: impl FnOnce(&mut [u8]) -> R) -> R {
            let end = self.span_end(off, len);
            if self.dst_cap == 0 {
                return f(&mut []);
            }
            let old = self.init_len;
            self.init_len = old.max(end);
            // SAFETY: `new` guarantees that `dst[..dst_cap]` is exclusively writable and that
            // `dst[..old]` is initialized; `off + len = end <= dst_cap` was checked above. Clearing
            // `dst[old..init_len]` initializes the rest.
            f(unsafe {
                self.dst.add(old).write_bytes(0, self.init_len - old);
                core::slice::from_raw_parts_mut(self.dst.add(off), len)
            })
        }

        #[inline(always)]
        fn with_written<R>(&mut self, off: usize, len: usize, f: impl FnOnce(&mut [u8]) -> R) -> R {
            assert!(
                self.span_end(off, len) <= self.init_len,
                "output not written yet"
            );
            self.with_dst(off, len, f)
        }

        #[inline(always)]
        fn dst_is_null(&self) -> bool {
            self.dst.is_null()
        }

        fn write_metadata_obu(
            &mut self,
            idx: usize,
            off: usize,
            avail: usize,
            ft: u32,
            nz: bool,
        ) -> usize {
            self.span_end(off, avail);
            let src_p = self.rd_cpi(fld!(AV1_COMP, source));
            if src_p.is_null() || self.rd_cpi(fld!(AV1_COMP, ppi)).is_null() {
                return 0;
            }
            use core::slice::from_raw_parts as sl;
            // SAFETY: `source` and its metadata array are valid on the main thread per `new`; `idx`
            // is checked against the array length and `payload` holds `sz` bytes.
            let meta = unsafe {
                let arr = (*src_p).metadata.as_ref();
                arr.filter(|a| idx < a.sz && !a.metadata_array.is_null())
                    .and_then(|a| (*a.metadata_array.add(idx)).as_ref())
                    .filter(|x| !x.payload.is_null())
                    .map(|x| (x.insert_flag, x.type_0, sl(x.payload, x.sz)))
            };
            let Some((iflag, ty, payload)) = meta else {
                return 0;
            };
            let loc = iflag & (AOM_MIF_INSERT_LOCATION_MASK as u32);
            if !((ft == KEY_FRAME && loc == AOM_MIF_KEY_FRAME)
                || (ft != KEY_FRAME && loc == AOM_MIF_NON_KEY_FRAME)
                || loc == AOM_MIF_ANY_FRAME)
            {
                return 0;
            }
            let full = core_impl::PackOp::Error(
                AOM_CODEC_ERROR,
                c"av1_write_metadata_array: output buffer full",
            );
            if avail < 2 {
                self.pack_op(full);
                return 0;
            }
            let ls = (iflag & (AOM_MIF_LAYER_SPECIFIC as u32)) != 0;
            let (hdr, hdr_n) = self.write_obu_hdr(OBU_METADATA, nz, ls, 0);
            c_assert!(
                hdr_n <= 2,
                c"obu_header_size <= 2",
                c"upstream/aom/av1/encoder/bitstream.c",
                4275,
                c"av1_write_metadata_array"
            );
            // Header, type and length fields and the trailing byte take at most 2 + 8 + 8 + 1 bytes.
            let span = avail.min(payload.len().saturating_add(19));
            let written = self.with_dst(off, span, |d| {
                d[..hdr_n].copy_from_slice(&hdr[..hdr_n]);
                core_impl::write_metadata_obu_into(ty, payload, hdr_n, d)
            });
            let Some(sz) = written else {
                self.pack_op(full);
                return 0;
            };
            sz
        }

        fn encode_large_scale_tile(
            &mut self,
            bo: usize,
            avail: usize,
            tgh: u32,
            ts: u32,
            doff: u32,
            tr: i32,
            tc: i32,
            tidx: i32,
            auc: u8,
        ) -> u32 {
            let mut ti = TileInfo {
                mi_row_start: 0,
                mi_row_end: 0,
                mi_col_start: 0,
                mi_col_end: 0,
                tile_row: 0,
                tile_col: 0,
            };
            let (seq, ..) = self.read_hdr_sub();
            let tiles = self.rd_cpi(fld!(AV1_COMP, common.tiles));
            let (mr, mc) = (
                self.rd_cpi(fld!(AV1_COMP, common.mi_params.mi_rows)),
                self.rd_cpi(fld!(AV1_COMP, common.mi_params.mi_cols)),
            );
            tile_set_col(&mut ti, &tiles, seq.mib_size_log2, mc, tc);
            tile_set_row(&mut ti, &tiles, seq.mib_size_log2, mr, tr);
            let mut bc = aom_writer {
                pos: 0,
                buffer: core::ptr::null_mut(),
                size: 0,
                ec: od_ec_enc::default(),
                allow_update_cdf: auc,
            };
            let used = (ts as usize)
                .checked_add(tgh as usize)
                .expect("tile offset overflows");
            let out_off = bo.checked_add(used).expect("tile offset overflows");
            let out_len = avail
                .checked_sub(used)
                .and_then(|n| n.checked_sub(doff as usize))
                .expect("tile output buffer full");
            self.span_end(out_off, out_len);
            self.grow_init(out_off);
            let out_ptr = self.dst.wrapping_add(out_off);
            let td_p: *mut ThreadData = self.cpi.at(fld!(AV1_COMP, td));
            self.select_tile_ctx(tr, tc, tidx);
            // SAFETY: `self.cpi` and its `td` are valid on the main thread per `new`, and
            // `out_ptr[..out_len]` lies inside the output buffer (checked above).
            let mut tile_ops =
                unsafe { RawTileOps::new(self.cpi, td_p, out_ptr, out_len, (tr, tc)) };
            aom_start_encode(&mut bc, out_ptr, out_len);
            core_impl::write_modes_core(&mut tile_ops, ti, &mut bc, tr, tc);
            let mut dummy_w = aom_writer {
                pos: 0,
                buffer: core::ptr::null_mut(),
                size: 0,
                ec: od_ec_enc::default(),
                allow_update_cdf: 0,
            };
            core_impl::TileOps::tile_ffi(
                &mut tile_ops,
                &mut dummy_w,
                core_impl::TileFfi::StopTileEncode(&mut bc),
            );
            self.mark_written(out_off, bc.pos as usize);
            bc.pos
        }

        fn pack_op(&mut self, op: core_impl::PackOp<'_>) -> core_impl::PackRes {
            self.run_pack_op(op)
        }
    }

    impl RawPackOps {
        /// Records output that a callee wrote directly after `dst[..init_len]`.
        #[inline(always)]
        fn mark_written(&mut self, off: usize, len: usize) {
            assert!(off <= self.init_len, "gap in the written output");
            self.init_len = self.init_len.max(self.span_end(off, len));
        }

        /// Makes the context of tile `tidx` at (`tr`, `tc`) the current one.
        fn select_tile_ctx(&mut self, tr: i32, tc: i32, tidx: i32) {
            let (rows, cols) = (
                self.rd_cpi(fld!(AV1_COMP, common.tiles.rows)),
                self.rd_cpi(fld!(AV1_COMP, common.tiles.cols)),
            );
            let tile_data = self.rd_cpi(fld!(AV1_COMP, tile_data));
            assert!(
                (0..rows).contains(&tr)
                    && (0..cols).contains(&tc)
                    && i64::from(tidx) == i64::from(tr) * i64::from(cols) + i64::from(tc)
                    && tidx < self.rd_cpi(fld!(AV1_COMP, allocated_tiles))
                    && !tile_data.is_null()
            );
            let tctx = tile_data
                .wrapping_add(tidx as usize)
                .at(fld!(TileDataEnc, tctx));
            self.wr_cpi(fld!(AV1_COMP, td.mb.e_mbd.tile_ctx), tctx);
        }

        /// The block state and the saved bit position.
        #[inline(always)]
        fn xd_and_wb(&mut self) -> (&mut MACROBLOCKD, Option<&mut aom_write_bit_buffer>) {
            // SAFETY: `xd` and a non-null `saved_wb` are valid, unshared and disjoint per `new`.
            unsafe { (&mut *self.xd, self.saved_wb.as_mut()) }
        }

        /// Points `fh` at the frame header copy in the output, which must already be written.
        fn resolve_frame_header(&self, fh: &FrameHeaderInfo, end: usize) -> FrameHeaderInfo {
            let mut f = *fh;
            if f.total_length > 0 {
                let e = self.span_end(f.obu_header_byte_offset, f.total_length);
                assert!(
                    e <= self.init_len && e <= end,
                    "frame header not written yet"
                );
                (f.frame_header, f.obu_header_byte_offset) =
                    (self.dst.wrapping_add(f.obu_header_byte_offset), 0);
            }
            f
        }

        fn run_pack_op(&mut self, op: core_impl::PackOp<'_>) -> core_impl::PackRes {
            use core_impl::{PackOp as P, PackRes as R};
            let (cpi, dst, swb) = (self.cpi, self.dst, self.saved_wb);
            let td = cpi.at(fld!(AV1_COMP, td));
            /// The libaom functions below, with arguments that the operation has checked.
            enum Call<'a> {
                Accumulate,
                TileObus(
                    usize,
                    usize,
                    u8,
                    i32,
                    &'a mut i32,
                    &'a mut u32,
                    &'a mut u32,
                    &'a mut usize,
                ),
                LastTile(
                    &'a mut usize,
                    usize,
                    &'a mut u32,
                    &'a mut usize,
                    &'a mut i32,
                    &'a mut i32,
                    u32,
                    u8,
                ),
                Tile(usize, i32, i32, &'a mut i32, &'a mut u32, &'a mut usize),
                Error(aom_codec_err_t, &'static core::ffi::CStr),
            }
            let (mut total, mut start) = (0u32, dst);
            let mut header = None;
            let mut p = None;
            let mut call = match op {
                P::WriteFrameHeader(off, tr) => {
                    return R::Usize(self.write_frame_header(off, tr) as usize);
                }
                P::SetSegTemporalUpdate(v) => {
                    self.wr_cpi(fld!(AV1_COMP, common.seg.temporal_update), v);
                    return R::Unit;
                }
                P::ResetMainTd => {
                    self.wr_cpi(fld!(AV1_COMP, td.coefficient_size), 0);
                    self.wr_cpi(fld!(AV1_COMP, td.max_mv_magnitude), 0);
                    self.wr_cpi(fld!(AV1_COMP, td.interp_filter_selected), [0; 4]);
                    return R::Unit;
                }
                P::WriteSeqHeader(off, avail) => {
                    let (seq, ..) = self.read_hdr_sub();
                    let (sz, sc) = write_seq_hdr_into(&seq, avail);
                    let n = sz as usize;
                    self.with_dst(off, n, |d| d.copy_from_slice(&sc[..n]));
                    return R::Usize(n);
                }
                P::WriteObuHeader(ty, nz, ls, ext, off) => {
                    let (hdr, n) = self.write_obu_hdr(ty, nz, ls, ext);
                    self.with_dst(off, n, |d| d.copy_from_slice(&hdr[..n]));
                    return R::Usize(n);
                }
                P::ShiftSavedWb(n) => {
                    let wb = self.xd_and_wb().1;
                    if let Some(w) = wb.filter(|w| !w.bit_buffer.is_null()) {
                        w.bit_buffer = w.bit_buffer.wrapping_add(n);
                    }
                    return R::Unit;
                }
                P::OverwriteSavedWb(v, bits) => {
                    let wb = self.xd_and_wb().1.expect("saved bit position");
                    let first = u64::from(wb.bit_offset);
                    let start = wb.bit_buffer as usize;
                    wb.bit_offset = wb.bit_offset.wrapping_add_signed(bits);
                    assert!((0..32).contains(&bits), "bit count");
                    let off = start.checked_sub(dst as usize).filter(|_| !dst.is_null());
                    let off = off.expect("saved bit position outside the output");
                    let len = (first + bits as u64).div_ceil(8) as usize;
                    self.with_written(off, len, |out| {
                        for (at, bit) in (first..).zip((0..bits).rev()) {
                            let (byte, mask) = (&mut out[(at / 8) as usize], 0x80 >> (at % 8));
                            *byte = *byte & !mask | if v >> bit & 1 != 0 { mask } else { 0 };
                        }
                    });
                    return R::Unit;
                }
                P::AccumMainTd => {
                    assert!(!self.rd_cpi(fld!(AV1_COMP, common.cur_frame)).is_null());
                    Call::Accumulate
                }
                P::WriteTileObuMt(off, avail, ext, fh, nw, id, ms, oh, tdso) => {
                    self.span_end(off, avail);
                    self.grow_init(off);
                    let tiles = self.rd_cpi(fld!(AV1_COMP, common.tiles));
                    let count = i64::from(tiles.rows) * i64::from(tiles.cols);
                    let data = self.rd_cpi(fld!(AV1_COMP, tile_data));
                    assert!(
                        (1..=i64::from(self.rd_cpi(fld!(AV1_COMP, allocated_tiles))))
                            .contains(&count)
                            && !data.is_null(),
                        "tiles not allocated"
                    );
                    assert!(
                        nw >= 1 && nw <= self.rd_cpi(fld!(AV1_COMP, mt_info.num_workers)).max(1)
                    );
                    header = Some(self.resolve_frame_header(&fh, off));
                    start = dst.wrapping_add(off);
                    Call::TileObus(off, avail, ext, nw, id, ms, oh, tdso)
                }
                P::RunLastTileInfo(fh, ctds, ctso, ts, tdso, id, ift, ohs, ext) => {
                    let pay = ctds
                        .checked_sub(ohs as usize)
                        .expect("tile group too short");
                    assert!(
                        self.span_end(ctso, *ctds) <= self.init_len,
                        "output not written yet"
                    );
                    let extra = if *ift == 0 { fh.total_length } else { 0 };
                    let field = crate::aom::aom_integer::aom_uleb_size_in_bytes(pay as u64);
                    let grown = field
                        .checked_add(extra)
                        .and_then(|n| n.checked_add(*ctds))
                        .expect("tile group size overflows");
                    self.span_end(ctso, grown);
                    // The tile data moves behind the length field.
                    self.span_end(*tdso, field);
                    let limit = if *ift == 0 { ctso } else { usize::MAX };
                    header = Some(self.resolve_frame_header(&fh, limit));
                    start = dst.wrapping_add(*tdso);
                    Call::LastTile(ctds, ctso, ts, tdso, id, ift, ohs, ext)
                }
                P::RunStTile(bo, avail, tr, tc, tidx, ntg, il, ext, ts, tdco, cths, ohs, bs) => {
                    let end = self.span_end(bo, avail);
                    let next = bo.checked_add(*ts as usize).expect("tile offset overflows");
                    assert!(tdco >= bo && tdco <= next && next <= end);
                    assert!(
                        ntg == 0 || tdco == next,
                        "tile group starts behind the last tile"
                    );
                    self.grow_init(next);
                    self.select_tile_ctx(tr, tc, tidx);
                    p = Some(PackBSParams {
                        saved_wb: swb,
                        buf: TileBufferEnc {
                            data: core::ptr::null_mut(),
                            size: 0,
                        },
                        total_size: ts,
                        dst: dst.wrapping_add(bo),
                        tile_data_curr: dst.wrapping_add(tdco),
                        tile_buf_size: avail,
                        obu_extn_header: ext,
                        obu_header_size: 0,
                        curr_tg_hdr_size: 0,
                        tile_size_mi: 0,
                        tile_row: tr,
                        tile_col: tc,
                        is_last_tile_in_tg: il,
                        new_tg: ntg,
                    });
                    Call::Tile(next, tidx, il, cths, ohs, bs)
                }
                P::TilesEqual(a, b, len) => {
                    let written = self.span_end(a, len).max(self.span_end(b, len));
                    let same = |out: &mut [u8]| out[a..a + len] == out[b..b + len];
                    return R::Bool(self.with_written(0, written, same));
                }
                P::Error(code, msg) => {
                    assert!(!msg.to_bytes().contains(&b'%'));
                    Call::Error(code, msg)
                }
            };
            let err = self.rd_cpi(fld!(AV1_COMP, common.error));
            assert!(
                !matches!(call, Call::Error(..)) || !err.is_null(),
                "no error state"
            );
            let (fh, pp) = (
                header
                    .as_ref()
                    .map_or(core::ptr::null(), core::ptr::from_ref),
                p.as_mut()
                    .map_or(core::ptr::null_mut(), core::ptr::from_mut),
            );
            // SAFETY: `cpi`, its `td`, workers, error state and the checked `cur_frame` are valid
            // per `new`. Each arm of the match above has checked that its output range and the
            // header behind `fh` lie in `dst[..dst_cap]`, that the bytes it reads were written and
            // that the tile exists. `pp` describes that range for a tile, the message takes no
            // arguments, and all other outputs are live locals or unshared references.
            unsafe {
                match &mut call {
                    Call::Accumulate => av1_accumulate_pack_bs_thread_data(cpi, td),
                    Call::TileObus(_, avail, ext, nw, id, ms, oh, _) => {
                        let (total, start) = (&raw mut total, &raw mut start);
                        av1_write_tile_obu_mt(
                            cpi, *start, *avail, total, swb, *ext, fh, *id, *ms, *oh, start, *nw,
                        );
                    }
                    Call::LastTile(ctds, ctso, ts, _, id, ift, ohs, ext) => {
                        let (group, start) = (dst.add(*ctso), &raw mut start);
                        av1_write_last_tile_info(
                            cpi, fh, swb, *ctds, group, *ts, start, *id, *ift, *ohs, *ext,
                        );
                    }
                    Call::Tile(_, tidx, ..) => {
                        if (*pp).new_tg != 0 {
                            av1_write_obu_tg_tile_headers(cpi, self.xd, pp, *tidx);
                        }
                        av1_pack_tile_info(cpi, td, pp);
                    }
                    Call::Error(code, msg) => aom_internal_error(err, *code, msg.as_ptr()),
                }
            }
            let first = (start as usize).wrapping_sub(dst as usize);
            match call {
                Call::TileObus(off, .., tdso) => {
                    self.mark_written(off, total as usize);
                    *tdso = first;
                    return R::U32(total);
                }
                Call::LastTile(ctds, ctso, _, tdso, ..) => {
                    self.mark_written(ctso, *ctds);
                    *tdso = first;
                }
                Call::Tile(next, _, il, cths, ohs, bs) => {
                    let p = p.expect("set with the call");
                    // `*ts` ends behind the tile's size field; the tile itself follows.
                    let off = (p.buf.data as usize).wrapping_sub(dst as usize);
                    let size_field = if il == 0 { 4 } else { 0 };
                    self.mark_written(next, off.wrapping_sub(next));
                    self.mark_written(off, size_field + p.buf.size);
                    (*cths, *ohs, *bs) = (p.curr_tg_hdr_size, p.obu_header_size, p.buf.size);
                }
                Call::Accumulate | Call::Error(..) => {}
            }
            R::Unit
        }
    }
}

use raw_pack::RawPackOps;

#[inline]
pub(crate) fn write_seq_hdr_slice(seq: &SequenceHeader, dst: &mut [u8]) -> u32 {
    let mut bw = core_impl::BitWriter::new_init(dst);
    core_impl::write_sequence_header_obu(seq, &mut bw)
}

#[inline]
pub(crate) fn write_obu_hdr_bytes(
    keep: u32,
    fhc: &mut i32,
    ty: OBU_TYPE,
    nz: bool,
    ls: bool,
    ext: i32,
    dst: &mut [u8],
) -> usize {
    core_impl::write_obu_header_bytes(keep, fhc, ty, nz, ls, ext, dst)
}

#[inline]
fn write_seq_hdr_into(seq: &SequenceHeader, dst_size: usize) -> (u32, [u8; HDR_SCRATCH_BYTES]) {
    let mut scratch = [0u8; HDR_SCRATCH_BYTES];
    let sz = core_impl::write_sequence_header_obu(
        seq,
        &mut core_impl::BitWriter::new_init(&mut scratch),
    );
    assert!(sz as usize <= dst_size);
    (sz, scratch)
}

#[inline]
fn pack_tile_info_run(
    ops: &mut RawTileOps,
    disable_cdf: bool,
    p: &mut PackBSParams,
    ts: &mut u32,
) -> Option<(i32, *mut u8)> {
    let sz = core_impl::pack_tile_info_core(ops, disable_cdf, p, ts);
    (p.is_last_tile_in_tg == 0).then(|| {
        (
            sz.wrapping_sub(AV1_MIN_TILE_SIZE_BYTES as u32) as i32,
            p.buf.data,
        )
    })
}

#[inline]
fn tg_header_cap(p: &PackBSParams) -> usize {
    if p.tile_buf_size == 0 {
        // `ethread` writes the headers before it plans the tile buffers.
        TG_HEADER_MAX
    } else {
        p.tile_buf_size
            .saturating_sub((p.tile_data_curr as usize).wrapping_sub(p.dst as usize))
    }
}

#[inline]
fn last_tile_cap(sz: usize, ohs: u32, fh_len: usize) -> usize {
    let uleb =
        crate::aom::aom_integer::aom_uleb_size_in_bytes(sz.wrapping_sub(ohs as usize) as u64);
    sz.saturating_add(uleb).saturating_add(fh_len)
}

#[inline]
fn empty_wb() -> aom_write_bit_buffer {
    aom_write_bit_buffer {
        bit_buffer: core::ptr::null_mut(),
        bit_offset: 0,
    }
}

#[inline]
fn uleb_status(ok: bool) -> i32 {
    if ok {
        AOM_CODEC_OK as i32
    } else {
        AOM_CODEC_ERROR as i32
    }
}

#[inline]
fn reset_td_safe(td: &mut ThreadData) {
    (
        td.coefficient_size,
        td.max_mv_magnitude,
        td.interp_filter_selected,
    ) = (0, 0, [0; 4]);
}

#[inline]
fn write_obu_hdr_safe(
    keep: u32,
    fhc: &mut i32,
    ty: OBU_TYPE,
    nz: bool,
    ls: bool,
    ext: i32,
    s: &mut [MaybeUninit<u8>],
) -> u32 {
    core_impl::write_obu_header(keep, fhc, ty, nz, ls, ext, s)
}

#[inline]
fn write_uleb_safe(sz: usize, non_null: bool, s: &mut [MaybeUninit<u8>]) -> i32 {
    uleb_status(non_null && core_impl::write_uleb_obu_size_exact(sz, s))
}

// SAFETY: caller guarantees `lp` and `fhc` are valid and `dst` has at least 2 writable bytes.
pub unsafe extern "C-unwind" fn av1_write_obu_header(
    lp: *mut AV1LevelParams,
    fhc: *mut i32,
    ty: OBU_TYPE,
    nz: bool,
    ls: bool,
    ext: i32,
    dst: *mut u8,
) -> u32 {
    let s = core::slice::from_raw_parts_mut(dst.cast(), 2);
    write_obu_hdr_safe((*lp).keep_level_stats, &mut *fhc, ty, nz, ls, ext, s)
}

#[inline]
fn nz_mut_mu(d: *mut u8, n: usize) -> (*mut MaybeUninit<u8>, usize) {
    if d.is_null() {
        (core::ptr::NonNull::dangling().as_ptr(), 0)
    } else {
        (d.cast(), n)
    }
}

// SAFETY: caller guarantees when `dest` is non-null, it points to `dest_size` writable bytes.
pub unsafe extern "C-unwind" fn av1_write_uleb_obu_size(sz: usize, d: *mut u8, n: usize) -> i32 {
    let (p, k) = nz_mut_mu(d, n);
    write_uleb_safe(sz, !d.is_null(), core::slice::from_raw_parts_mut(p, k))
}

// SAFETY: caller guarantees `seq` is valid and `dst` has `n` writable bytes (`>= bytes_written`).
pub unsafe extern "C-unwind" fn av1_write_sequence_header_obu(
    seq: *const SequenceHeader,
    dst: *mut u8,
    n: usize,
) -> u32 {
    let (sz, sc) = write_seq_hdr_into(&*seq, n);
    core::ptr::copy_nonoverlapping(sc.as_ptr().cast(), dst, sz as usize);
    sz
}

// SAFETY: caller guarantees `cpi`, `xd`, and `p` point to valid encoder and tile-group buffers.
// `p.tile_data_curr` has room up to the end of `p.dst[..p.tile_buf_size]`, or, while
// `p.tile_buf_size` is still 0, for the whole tile group header (at most `TG_HEADER_MAX` bytes).
pub unsafe extern "C-unwind" fn av1_write_obu_tg_tile_headers(
    cpi: *mut AV1_COMP,
    xd: *mut MACROBLOCKD,
    p: *mut PackBSParams,
    tidx: i32,
) {
    let (ts, p) = (&mut *(*p).total_size, &mut *p);
    RawPackOps::new(cpi, xd, p.tile_data_curr, tg_header_cap(p), 0, p.saved_wb)
        .run_tg_headers(tidx, p, ts);
}

// SAFETY: caller guarantees `cpi` is valid for concurrent read access across tile workers and
// `td`/`p` (including `p.dst[..p.tile_buf_size]`) and the tile at `p.tile_row` and `p.tile_col` are
// exclusively owned by this worker thread.
pub unsafe extern "C-unwind" fn av1_pack_tile_info(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    p: *mut PackBSParams,
) {
    let (ts, p) = (&mut *(*p).total_size, &mut *p);
    let mut ops = RawTileOps::new(cpi, td, p.dst, p.tile_buf_size, (p.tile_row, p.tile_col));
    let dcu = (*cpi).common.features.disable_cdf_update;
    _ = pack_tile_info_run(&mut ops, dcu, p, ts)
        .map(|(v, d)| d.cast::<[u8; 4]>().write(v.to_le_bytes()));
}

// SAFETY: caller guarantees `cpi`, `fh`, `swb`, and output pointers are valid and `ctgs` has
// capacity for the shifted tile-group OBU (plus redundant frame header when applicable).
pub unsafe extern "C-unwind" fn av1_write_last_tile_info(
    cpi: *mut AV1_COMP,
    fh: *const FrameHeaderInfo,
    swb: *mut aom_write_bit_buffer,
    ctds: *mut usize,
    ctgs: *mut u8,
    ts: *mut u32,
    tds: *mut *mut u8,
    ltid: *mut i32,
    ift: *mut i32,
    ohs: u32,
    ext: u8,
) {
    let er =
        *ift == 0 && (*cpi).common.features.error_resilient_mode && !(*fh).frame_header.is_null();
    let s = er.then(|| core::slice::from_raw_parts((*fh).frame_header, (*fh).total_length));
    let cap = last_tile_cap(*ctds, ohs, s.map_or(0, <[u8]>::len));
    let mut o = RawPackOps::new(cpi, &raw mut (*cpi).td.mb.e_mbd, ctgs, cap, *ctds, swb);
    let fb = s.map(|b| (b, (*fh).obu_header_byte_offset));
    *tds =
        (*tds).add(o.run_last_tile_info(fb, &mut *ctds, &mut *ts, &mut *ltid, &mut *ift, ohs, ext));
}

// SAFETY: caller guarantees `td` points to an exclusively owned `ThreadData`.
pub unsafe extern "C-unwind" fn av1_reset_pack_bs_thread_data(td: *mut ThreadData) {
    reset_td_safe(&mut *td);
}

// SAFETY: caller guarantees `cpi` is valid for main-thread accumulation and `td` is valid.
pub unsafe extern "C-unwind" fn av1_accumulate_pack_bs_thread_data(
    c: *mut AV1_COMP,
    td: *const ThreadData,
) {
    // `td` may be `c.td`, so only the updated fields are borrowed from `c`.
    core_impl::accumulate_pack_bs_thread_data(
        &mut (*c).rc.coefficient_size,
        (*c).sf.mv_sf.auto_mv_step_size,
        (*c).do_frame_data_update,
        &mut (*c).mv_search_params.max_mv_magnitude,
        &mut (*(*c).common.cur_frame).interp_filter_selected,
        &*td,
    );
}

type MuUsz = MaybeUninit<usize>;
type MuI32 = MaybeUninit<i32>;

// SAFETY: caller guarantees `cpi` is valid, `dst[..n]` is writable, and `sz`/`ltid` are writable.
pub unsafe extern "C-unwind" fn av1_pack_bitstream(
    cpi: *mut AV1_COMP,
    dst: *mut u8,
    n: usize,
    sz: *mut usize,
    ltid: *mut i32,
) -> i32 {
    let (mut swb, xd) = (empty_wb(), &raw mut (*cpi).td.mb.e_mbd);
    let (s, l) = (sz.cast::<MuUsz>().as_mut(), ltid.cast::<MuI32>().as_mut());
    RawPackOps::new(cpi, xd, dst, n, 0, &raw mut swb).run_pack_out(n, s, l)
}

#[cfg(test)]
mod tests {
    use core::mem::MaybeUninit;

    use super::*;

    #[test]
    fn bitwriter_literals_uvlc_uniform_and_trailing_bits() {
        let mut storage = [0u8; 32];
        let mut wb = core_impl::BitWriter::new_init(&mut storage);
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
        // Byte 1: uvlc(0)=1, uvlc(1)=010, uniform(5,3)=110, trailing=1 => 1010_1101
        assert_eq!(storage[..2], [0b1011_0101, 0b1010_1101]);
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

        let mut out = [0u8; 128];
        let mut wb = core_impl::BitWriter::new_init(&mut out);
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

    unsafe fn box_zeroed<T>() -> Box<T> {
        let ptr = std::alloc::alloc_zeroed(std::alloc::Layout::new::<T>()).cast::<T>();
        assert!(!ptr.is_null());
        Box::from_raw(ptr)
    }

    #[test]
    fn pack_tile_info_param_borrow_is_miri_clean() {
        // SAFETY: `AV1_COMP`, `SequenceHeader`, `ThreadData`, `CYCLIC_REFRESH`, `FRAME_CONTEXT`,
        // `MB_MODE_INFO`, and `MB_MODE_INFO_EXT_FRAME` are POD.
        let mut cpi: Box<AV1_COMP> = unsafe { box_zeroed() };
        let mut seq: SequenceHeader = unsafe { core::mem::zeroed() };
        let mut cr: CYCLIC_REFRESH = unsafe { core::mem::zeroed() };
        let mut td: Box<ThreadData> = unsafe { box_zeroed() };
        let mut fc: Box<FRAME_CONTEXT> = unsafe { box_zeroed() };
        crate::av1::common::entropymode::av1_init_mode_probs(&mut fc);
        let mut mi: MB_MODE_INFO = unsafe { core::mem::zeroed() };
        mi.bsize = BLOCK_64X64;
        mi.mode = DC_PRED as PREDICTION_MODE;
        mi.skip_txfm = 1;
        mi.ref_frame = [INTRA_FRAME as i8, NONE_FRAME as i8];
        mi.tx_size = TX_64X64 as TX_SIZE;
        let mut mi_grid = [&raw mut mi; 256];
        let mut tx_type_map = [DCT_DCT as u8; 256];
        let mut mbmi_ext: [MB_MODE_INFO_EXT_FRAME; 1] = unsafe { core::mem::zeroed() };
        let mut above_ent = [0 as ENTROPY_CONTEXT; 64];
        let mut above_ent_row = [above_ent.as_mut_ptr()];
        let mut above_part = [0 as PARTITION_CONTEXT; 64];
        let mut above_part_row = [above_part.as_mut_ptr()];
        let mut above_txfm = [0 as TXFM_CONTEXT; 64];
        let mut above_txfm_row = [above_txfm.as_mut_ptr()];
        let mut err_info: aom_internal_error_info = unsafe { core::mem::zeroed() };

        seq.monochrome = 1;
        seq.sb_size = BLOCK_64X64;
        seq.mib_size = 16;
        seq.mib_size_log2 = 4;
        cpi.common.seq_params = &raw mut seq;
        cpi.common.error = &raw mut err_info;
        cpi.common.current_frame.frame_type = KEY_FRAME as FRAME_TYPE;
        cpi.common.mi_params.mi_rows = 16;
        cpi.common.mi_params.mi_cols = 16;
        cpi.common.mi_params.mi_stride = 16;
        cpi.common.mi_params.mi_alloc_bsize = BLOCK_64X64;
        cpi.common.mi_params.mi_grid_base = mi_grid.as_mut_ptr();
        cpi.common.mi_params.tx_type_map = tx_type_map.as_mut_ptr();
        cpi.common.tiles.rows = 1;
        cpi.common.tiles.cols = 1;
        cpi.common.tiles.row_start_sb[0] = 0;
        cpi.common.tiles.row_start_sb[1] = 1;
        cpi.common.tiles.col_start_sb[0] = 0;
        cpi.common.tiles.col_start_sb[1] = 1;
        cpi.common.above_contexts.entropy[0] = above_ent_row.as_mut_ptr();
        cpi.common.above_contexts.partition = above_part_row.as_mut_ptr();
        cpi.common.above_contexts.txfm = above_txfm_row.as_mut_ptr();
        cpi.common.above_contexts.num_planes = 1;
        cpi.common.above_contexts.num_tile_rows = 1;
        cpi.common.above_contexts.num_mi_cols = 64;
        cpi.mbmi_ext_info.frame_base = mbmi_ext.as_mut_ptr();
        cpi.mbmi_ext_info.stride = 1;
        cpi.cyclic_refresh = &raw mut cr;
        td.mb.e_mbd.tile_ctx = fc.as_mut();
        td.mb.e_mbd.error_info = &raw mut err_info;

        let mut out = [MaybeUninit::<u8>::uninit(); 128];
        let out_p = out.as_mut_ptr().cast::<u8>();
        let mut total_size = 0u32;
        let mut params = PackBSParams {
            saved_wb: core::ptr::null_mut(),
            buf: TileBufferEnc {
                data: core::ptr::null_mut(),
                size: 0,
            },
            total_size: &raw mut total_size,
            dst: out_p,
            tile_data_curr: out_p,
            tile_buf_size: out.len(),
            obu_extn_header: 0,
            obu_header_size: 0,
            curr_tg_hdr_size: 0,
            tile_size_mi: 0,
            tile_row: 0,
            tile_col: 0,
            is_last_tile_in_tg: 1,
            new_tg: 0,
        };
        // SAFETY: `cpi`, `td`, and `params` are valid disjoint allocations for a 1-block tile.
        unsafe {
            av1_pack_tile_info(cpi.as_mut(), td.as_mut(), &raw mut params);
        }
        assert!(params.buf.size >= 1);
    }

    #[test]
    fn pack_op_run_last_tile_info_is_miri_clean() {
        // SAFETY: `AV1_COMP` and `SequenceHeader` are POD.
        let mut cpi: Box<AV1_COMP> = unsafe { box_zeroed() };
        let mut seq: SequenceHeader = unsafe { core::mem::zeroed() };
        cpi.common.seq_params = &raw mut seq;
        cpi.num_tg = 1;
        let mut saved_wb = aom_write_bit_buffer {
            bit_buffer: core::ptr::null_mut(),
            bit_offset: 0,
        };
        let mut dst = [MaybeUninit::<u8>::uninit(); 64];
        for (i, b) in [0x22u8, 1, 2, 3, 4].iter().enumerate() {
            dst[i].write(*b);
        }
        let mut curr_tg_data_size = 5usize;
        let mut total_size = 5u32;
        let mut tdso = 5usize;
        let mut largest_tile_id = 0i32;
        let mut is_first_tg = 1i32;
        let fh = FrameHeaderInfo {
            frame_header: core::ptr::null_mut(),
            total_length: 0,
            obu_header_byte_offset: 0,
        };
        // SAFETY: `cpi`, `dst[..64]`, and `saved_wb` are valid for `RunLastTileInfo`, and the first
        // five bytes of `dst` were written above.
        let mut ops = unsafe {
            let cpi_p = cpi.as_mut() as *mut AV1_COMP;
            let xd = &raw mut (*cpi_p).td.mb.e_mbd;
            RawPackOps::new(
                cpi_p,
                xd,
                dst.as_mut_ptr().cast(),
                dst.len(),
                5,
                &raw mut saved_wb,
            )
        };
        core_impl::PackOps::pack_op(
            &mut ops,
            core_impl::PackOp::RunLastTileInfo(
                fh,
                &mut curr_tg_data_size,
                0,
                &mut total_size,
                &mut tdso,
                &mut largest_tile_id,
                &mut is_first_tg,
                1,
                0,
            ),
        );
        assert_eq!(curr_tg_data_size, 6);
        assert_eq!(total_size, 6);
        assert_eq!(tdso, 6);
        assert_eq!(is_first_tg, 0);
    }

    #[test]
    fn duplicate_tile_check_stays_in_written_bytes_miri_clean() {
        // SAFETY: `AV1_COMP` is POD.
        let mut cpi: Box<AV1_COMP> = unsafe { box_zeroed() };
        let mut saved_wb = aom_write_bit_buffer {
            bit_buffer: core::ptr::null_mut(),
            bit_offset: 0,
        };
        // Only the first 24 bytes were written; the row-1 header `[12..16]` is still empty.
        let mut dst = [MaybeUninit::<u8>::uninit(); 32];
        dst[12..16].fill(MaybeUninit::new(0));
        for (i, b) in [7u8, 0, 0, 0, 10, 20, 30, 40, 50, 60, 70, 80]
            .iter()
            .enumerate()
        {
            dst[i].write(*b);
        }
        for (i, b) in [10u8, 20, 30, 40, 50, 60, 70, 80].iter().enumerate() {
            dst[16 + i].write(*b);
        }
        // SAFETY: `cpi`, `dst[..32]`, and `saved_wb` are valid, and the first 24 bytes of `dst` were written above.
        let mut ops = unsafe {
            let cpi_p = cpi.as_mut() as *mut AV1_COMP;
            let xd = &raw mut (*cpi_p).td.mb.e_mbd;
            RawPackOps::new(
                cpi_p,
                xd,
                dst.as_mut_ptr().cast(),
                dst.len(),
                24,
                &raw mut saved_wb,
            )
        };
        let prev_hdr = core_impl::PackOps::with_written(&mut ops, 0, 4, |s| core_impl::get_le32(s));
        let off = core_impl::find_identical_tile_row_offset_by(1, prev_hdr, |cr| {
            assert_eq!(cr, 0);
            matches!(
                core_impl::PackOps::pack_op(&mut ops, core_impl::PackOp::TilesEqual(4, 16, 8)),
                core_impl::PackRes::Bool(true)
            )
        });
        assert_eq!(off, 1);
    }

    #[test]
    fn pack_tile_info_two_workers_stale_mi_is_miri_clean() {
        #[derive(Copy, Clone)]
        struct SendPtr<T>(*mut T);
        impl<T> SendPtr<T> {
            fn ptr(self) -> *mut T {
                self.0
            }
        }
        // SAFETY: test threads access disjoint tiles (`tile_col = 0` vs `1`) and shared read-only `cpi`.
        unsafe impl<T> Send for SendPtr<T> {}
        unsafe impl<T> Sync for SendPtr<T> {}

        for seg_enabled in [false, true] {
            // SAFETY: all libaom encoder structs below are POD.
            let mut cpi: Box<AV1_COMP> = unsafe { box_zeroed() };
            let mut seq: SequenceHeader = unsafe { core::mem::zeroed() };
            let mut cr: CYCLIC_REFRESH = unsafe { core::mem::zeroed() };
            let mut cur_frame: Box<RefCntBuffer> = unsafe { box_zeroed() };
            let mut td0: Box<ThreadData> = unsafe { box_zeroed() };
            let mut td1: Box<ThreadData> = unsafe { box_zeroed() };
            let mut fc0: Box<FRAME_CONTEXT> = unsafe { box_zeroed() };
            let mut fc1: Box<FRAME_CONTEXT> = unsafe { box_zeroed() };
            crate::av1::common::entropymode::av1_init_mode_probs(&mut fc0);
            crate::av1::common::entropymode::av1_init_mode_probs(&mut fc1);

            let mut mi0: MB_MODE_INFO = unsafe { core::mem::zeroed() };
            let mut mi1: MB_MODE_INFO = unsafe { core::mem::zeroed() };
            for mi in [&mut mi0, &mut mi1] {
                mi.bsize = BLOCK_64X64;
                mi.mode = DC_PRED as PREDICTION_MODE;
                mi.skip_txfm = 1;
                mi.ref_frame = [INTRA_FRAME as i8, NONE_FRAME as i8];
                mi.tx_size = TX_64X64 as TX_SIZE;
            }
            // 16x32 MI grid (two 64x64 tiles side-by-side): cols 0..16 -> mi0, cols 16..32 -> mi1.
            let mut mi_grid = [core::ptr::null_mut::<MB_MODE_INFO>(); 16 * 32];
            for r in 0..16usize {
                for c in 0..16usize {
                    mi_grid[r * 32 + c] = &raw mut mi0;
                    mi_grid[r * 32 + 16 + c] = &raw mut mi1;
                }
            }
            let mut tx_type_map = [DCT_DCT as u8; 16 * 32];
            let mut mbmi_ext: [MB_MODE_INFO_EXT_FRAME; 2] = unsafe { core::mem::zeroed() };
            let mut cb_bufs: [CB_COEFF_BUFFER; 2] = unsafe { core::mem::zeroed() };
            let mut above_ent = [0 as ENTROPY_CONTEXT; 64];
            let mut above_ent_row = [above_ent.as_mut_ptr()];
            let mut above_part = [0 as PARTITION_CONTEXT; 64];
            let mut above_part_row = [above_part.as_mut_ptr()];
            let mut above_txfm = [0 as TXFM_CONTEXT; 64];
            let mut above_txfm_row = [above_txfm.as_mut_ptr()];
            let mut cur_seg_map = [0u8; 16 * 32];
            let mut enc_seg_map = [0u8; 16 * 32];
            let mut err0: aom_internal_error_info = unsafe { core::mem::zeroed() };
            let mut err1: aom_internal_error_info = unsafe { core::mem::zeroed() };
            let mut cm_err: aom_internal_error_info = unsafe { core::mem::zeroed() };

            seq.monochrome = 1;
            seq.sb_size = BLOCK_64X64;
            seq.mib_size = 16;
            seq.mib_size_log2 = 4;
            cur_frame.seg_map = cur_seg_map.as_mut_ptr();
            cpi.common.seq_params = &raw mut seq;
            cpi.common.error = &raw mut cm_err;
            cpi.common.cur_frame = cur_frame.as_mut();
            cpi.common.current_frame.frame_type = KEY_FRAME as FRAME_TYPE;
            cpi.common.mi_params.mi_rows = 16;
            cpi.common.mi_params.mi_cols = 32;
            cpi.common.mi_params.mi_stride = 32;
            cpi.common.mi_params.mi_alloc_bsize = BLOCK_64X64;
            cpi.common.mi_params.mi_grid_base = mi_grid.as_mut_ptr();
            cpi.common.mi_params.tx_type_map = tx_type_map.as_mut_ptr();
            cpi.common.tiles.rows = 1;
            cpi.common.tiles.cols = 2;
            cpi.common.tiles.row_start_sb[0] = 0;
            cpi.common.tiles.row_start_sb[1] = 1;
            cpi.common.tiles.col_start_sb[0] = 0;
            cpi.common.tiles.col_start_sb[1] = 1;
            cpi.common.tiles.col_start_sb[2] = 2;
            cpi.common.above_contexts.entropy[0] = above_ent_row.as_mut_ptr();
            cpi.common.above_contexts.partition = above_part_row.as_mut_ptr();
            cpi.common.above_contexts.txfm = above_txfm_row.as_mut_ptr();
            cpi.common.above_contexts.num_planes = 1;
            cpi.common.above_contexts.num_tile_rows = 1;
            cpi.common.above_contexts.num_mi_cols = 64;
            if seg_enabled {
                cpi.common.seg.enabled = 1;
                cpi.common.seg.update_map = 1;
                cpi.common.seg.last_active_segid = 1;
                cpi.enc_seg.map = enc_seg_map.as_mut_ptr();
            }
            cpi.mbmi_ext_info.frame_base = mbmi_ext.as_mut_ptr();
            cpi.mbmi_ext_info.stride = 2;
            cpi.coeff_buffer_base = cb_bufs.as_mut_ptr();
            cpi.cyclic_refresh = &raw mut cr;

            // Both workers start with the EXACT SAME stale non-null `xd.mi` pointing to tile 0's
            // `mi0`, reproducing `ethread.rs` copying `(*cpi).td.mb` into every pack worker.
            let stale_mi = cpi.common.mi_params.mi_grid_base;
            td0.mb.e_mbd.mi = stale_mi;
            td0.mb.e_mbd.tile_ctx = fc0.as_mut();
            td0.mb.e_mbd.error_info = &raw mut err0;
            td1.mb.e_mbd.mi = stale_mi;
            td1.mb.e_mbd.tile_ctx = fc1.as_mut();
            td1.mb.e_mbd.error_info = &raw mut err1;

            let mut out0 = [MaybeUninit::<u8>::uninit(); 128];
            let mut out1 = [MaybeUninit::<u8>::uninit(); 128];
            let out0_p = out0.as_mut_ptr().cast::<u8>();
            let out1_p = out1.as_mut_ptr().cast::<u8>();
            let mut total0 = 0u32;
            let mut total1 = 0u32;
            let mut params0 = PackBSParams {
                saved_wb: core::ptr::null_mut(),
                buf: TileBufferEnc {
                    data: core::ptr::null_mut(),
                    size: 0,
                },
                total_size: &raw mut total0,
                dst: out0_p,
                tile_data_curr: out0_p,
                tile_buf_size: out0.len(),
                obu_extn_header: 0,
                obu_header_size: 0,
                curr_tg_hdr_size: 0,
                tile_size_mi: 0,
                tile_row: 0,
                tile_col: 0,
                is_last_tile_in_tg: 1,
                new_tg: 0,
            };
            let mut params1 = PackBSParams {
                saved_wb: core::ptr::null_mut(),
                buf: TileBufferEnc {
                    data: core::ptr::null_mut(),
                    size: 0,
                },
                total_size: &raw mut total1,
                dst: out1_p,
                tile_data_curr: out1_p,
                tile_buf_size: out1.len(),
                obu_extn_header: 0,
                obu_header_size: 0,
                curr_tg_hdr_size: 0,
                tile_size_mi: 0,
                tile_row: 0,
                tile_col: 1,
                is_last_tile_in_tg: 1,
                new_tg: 0,
            };
            let cpi_p = SendPtr(cpi.as_mut() as *mut AV1_COMP);
            let td0_p = SendPtr(td0.as_mut() as *mut ThreadData);
            let td1_p = SendPtr(td1.as_mut() as *mut ThreadData);
            let p0_p = SendPtr(&raw mut params0);
            let p1_p = SendPtr(&raw mut params1);
            std::thread::scope(|s| {
                let h0 = s.spawn(move || {
                    // SAFETY: worker 0 exclusively owns `td0`, `params0`, and tile `(0, 0)`.
                    unsafe { av1_pack_tile_info(cpi_p.ptr(), td0_p.ptr(), p0_p.ptr()) }
                });
                let h1 = s.spawn(move || {
                    // SAFETY: worker 1 exclusively owns `td1`, `params1`, and tile `(0, 1)`.
                    unsafe { av1_pack_tile_info(cpi_p.ptr(), td1_p.ptr(), p1_p.ptr()) }
                });
                h0.join().unwrap();
                h1.join().unwrap();
            });
            assert!(params0.buf.size >= 1 && params1.buf.size >= 1);
        }
    }

    #[test]
    #[should_panic(expected = "output not written yet")]
    fn with_written_rejects_uninitialized_output() {
        // SAFETY: `AV1_COMP` is POD.
        let mut cpi: Box<AV1_COMP> = unsafe { box_zeroed() };
        let mut dst = [MaybeUninit::<u8>::uninit(); 8];
        dst[..4].fill(MaybeUninit::new(7));
        let cpi_p: *mut AV1_COMP = cpi.as_mut();
        // SAFETY: `cpi` and `dst` outlive `ops`, and four bytes of `dst` were written above.
        let mut ops = unsafe {
            let (xd, wb) = (&raw mut (*cpi_p).td.mb.e_mbd, core::ptr::null_mut());
            RawPackOps::new(cpi_p, xd, dst.as_mut_ptr().cast(), 8, 4, wb)
        };
        core_impl::PackOps::with_written(&mut ops, 0, 4, |s| assert_eq!(s, [7; 4]));
        core_impl::PackOps::with_written(&mut ops, 0, 5, |_| ());
    }

    #[test]
    #[should_panic(expected = "tile outside the frame")]
    fn tile_writer_rejects_a_foreign_tile() {
        // SAFETY: all are POD.
        let (mut cpi, mut td, mut seq): (Box<AV1_COMP>, Box<ThreadData>, Box<SequenceHeader>) =
            unsafe { (box_zeroed(), box_zeroed(), box_zeroed()) };
        cpi.common.seq_params = seq.as_mut();
        (cpi.common.tiles.rows, cpi.common.tiles.cols) = (1, 1);
        // SAFETY: all structs outlive the call, and there is no output buffer.
        let _ =
            unsafe { RawTileOps::new(cpi.as_mut(), td.as_mut(), core::ptr::null_mut(), 0, (0, 1)) };
    }
}
