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

// Ported from upstream/aom/av1/decoder/decodeframe.c.
// Header parsing, tile/partition/transform/restoration decoding logic, subpel
// geometry, border-extension planning, and row-MT scheduling live in safe Rust
// inside `mod core`. Narrow `SAFETY:`-documented shims handle raw frame/tile
// buffers, C-ABI worker hooks, and multi-threaded synchronization without
// forming whole-struct borrows over shared decoder state.

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::bitreader::{
    aom_reader_find_begin, aom_reader_find_end, aom_reader_has_overflowed, aom_reader_init,
    aom_reader_tell, reader_parts,
};
use crate::aom_dsp::bitreader_buffer::{aom_rb_bytes_read, aom_rb_read_literal};
use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_malloc, aom_memalign};
use crate::aom_scale::generic::yv12config::aom_realloc_frame_buffer;
use crate::aom_util::aom_thread::aom_get_worker_interface;
use crate::av1::common::alloccommon::{
    av1_alloc_above_context_buffers, av1_alloc_cdef_buffers, av1_alloc_context_buffers,
    av1_alloc_restoration_buffers, av1_free_above_context_buffers, av1_init_mi_buffers,
};
use crate::av1::common::av1_common_int::{
    assign_frame_buffer_p, av1_init_above_context, av1_num_planes, av1_zero_above_context,
    av1_zero_left_context, ensure_mv_buffer, get_free_fb, get_partition, get_primary_ref_frame_buf,
    get_ref_frame_buf, get_ref_scale_factors, get_ref_scale_factors_const, is_coded_lossless,
    is_intra_only_frame, is_sframe, lock_buffer_pool, max_block_high, max_block_wide,
    might_allow_ref_frame_mvs, might_allow_warped_motion, num_planes_from_seq,
    partition_plane_context, set_entropy_context, set_mi_offsets, set_mi_row_col, set_plane_n4,
    set_txfm_ctxs, txfm_partition_context, txfm_partition_update, unlock_buffer_pool,
    update_ext_partition_context,
};
use crate::av1::common::blockd::{
    av1_get_block_dimensions, av1_get_tx_size, av1_get_tx_type, av1_reset_entropy_context,
    av1_reset_loop_filter_delta, av1_reset_loop_restoration, get_plane_type, get_vartx_max_txsize,
    is_cur_buf_hbd, is_global_mv_block, is_masked_compound_type, reset_loop_filter_delta_fields,
    setup_block_planes_arr,
};
use crate::av1::common::cdef::{av1_cdef_frame, av1_cdef_init_fb_row};
use crate::av1::common::cfl::{cfl_init, cfl_store_block, cfl_store_tx, store_cfl_required};
use crate::av1::common::convolve::get_conv_params_no_round;
use crate::av1::common::entropy::av1_reset_cdf_symbol_counters;
use crate::av1::common::entropymode::{
    av1_set_default_mode_deltas, av1_set_default_ref_deltas, av1_setup_past_independence,
};
use crate::av1::common::frame_buffers::av1_zero_unused_internal_frame_buffers;
use crate::av1::common::idct::av1_inverse_transform_block;
use crate::av1::common::mv::default_warp_params;
use crate::av1::common::mvref_common::{
    av1_calculate_ref_frame_side, av1_set_frame_refs, av1_setup_frame_buf_refs,
    av1_setup_frame_sign_bias, av1_setup_motion_field, av1_setup_skip_mode_allowed,
};
use crate::av1::common::obmc::{foreach_overlappable_nb_above, foreach_overlappable_nb_left};
use crate::av1::common::pred_common::get_tx_size_context;
use crate::av1::common::quant_common::{av1_get_qindex, get_qindex, use_qmatrix};
use crate::av1::common::reconinter::{
    av1_build_interintra_predictor, av1_build_obmc_inter_prediction,
    av1_dist_wtd_comp_weight_assign, av1_init_comp_mode, av1_init_inter_params,
    av1_init_warp_params, av1_make_inter_predictor, av1_make_masked_inter_predictor,
    av1_setup_build_prediction_by_above_pred, av1_setup_build_prediction_by_left_pred,
    av1_setup_dst_planes, av1_setup_obmc_dst_bufs, av1_setup_pre_planes,
    av1_skip_u4x4_pred_in_obmc, clamp_mv_to_umv_border_sb, is_sub8x8_inter,
};
use crate::av1::common::reconintra::{av1_allow_intrabc, av1_predict_intra_block_facade};
use crate::av1::common::resize::{
    av1_calculate_scaled_superres_size, av1_superres_upscale, superres_scaled,
};
use crate::av1::common::restoration::{
    av1_alloc_restoration_struct, av1_loop_restoration_corners_in_sb,
    av1_loop_restoration_filter_frame, av1_loop_restoration_save_boundary_lines,
};
use crate::av1::common::scale::{
    av1_is_scaled, av1_scale_mv, av1_scaled_x, av1_scaled_y, is_valid_scale,
    setup_scale_factors_for_frame, valid_ref_frame_size,
};
use crate::av1::common::seg_common::{
    calculate_segdata, clearall_segfeatures, copy_segfeatures, enable_segfeature, set_segdata,
};
use crate::av1::common::thread_common::{
    av1_alloc_cdef_sync, av1_cdef_frame_mt, av1_cdef_init_fb_row_mt,
    av1_get_intrabc_extra_top_right_sb_delay, av1_loop_filter_frame_mt,
    av1_loop_restoration_filter_frame_mt,
};
use crate::av1::common::tile_common::{
    av1_get_sb_cols_in_tile, av1_get_sb_rows_in_tile, av1_get_uniform_tile_size, av1_tile_init,
    av1_tile_set_col, av1_tile_set_row, calculate_tile_cols, calculate_tile_rows, get_tile_limits,
    is_min_tile_width_satisfied, sb_rows_in_tile, tile_init,
};
use crate::av1::common::warped_motion::av1_get_shear_params;
use crate::av1::decoder::decodemv::av1_read_mode_info;
use crate::av1::decoder::decoder::{
    av1_dealloc_dec_jobs, av1_dec_free_cb_buf, av1_visit_palette, decrease_ref_count,
};
use crate::av1::decoder::decodetxb::av1_read_coeffs_txb;
use crate::av1::decoder::detokenize::av1_decode_palette_tokens;
use crate::av1::decoder::types::*;
use crate::platform::c_assert;
use crate::types::*;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct PadBlock {
    pub x0: i32,
    pub x1: i32,
    pub y0: i32,
    pub y1: i32,
}

pub const AOM_MIN_THREADS_PER_TILE: i32 = 1;
pub const AOM_MAX_THREADS_PER_TILE: i32 = 2;
pub const MC_TEMP_BUF_PELS: i32 =
    ((1 << MAX_SB_SIZE_LOG2) * 2 + 4 * 2) * ((1 << MAX_SB_SIZE_LOG2) * 2 + 4 * 2);

#[forbid(unsafe_code)]
mod core {
    use super::{PadBlock, AOM_MAX_THREADS_PER_TILE, AOM_MIN_THREADS_PER_TILE};
    use crate::aom_dsp::aom_dsp_common::clamp;
    use crate::aom_dsp::binary_codes_reader::aom_read_primitive_refsubexpfin_;
    use crate::aom_dsp::bitreader::{read_cdf, read_literal};
    use crate::aom_dsp::prob::update_cdf_slice;
    use crate::aom_dsp::recenter::inv_recenter_finite_nonneg;
    use crate::aom_ports::bitops::get_msb;
    use crate::av1::common::av1_common_int::partition_cdf_length;
    use crate::av1::common::blockd::{
        av1_get_max_uv_txsize, av1_get_txb_size_index, block_signals_txsize, bsize_to_max_depth,
        bsize_to_tx_size_cat, get_partition_subsize, get_plane_block_size, interintra_allowed_ref,
        is_interintra_allowed_bsize, is_interintra_allowed_mode, max_neighbor_obmc,
        mbmi_has_second_ref, mbmi_is_inter, mbmi_is_intrabc, tx_size_from_tx_mode,
    };
    use crate::av1::common::common::get_unsigned_bits;
    use crate::av1::common::common_data::{
        av1_ss_size_lookup, block_size_high, block_size_wide, max_txsize_rect_lookup, mi_size_high,
        mi_size_high_log2, mi_size_wide, mi_size_wide_log2, sub_tx_size_map, tx_size_high,
        tx_size_high_log2, tx_size_high_unit, tx_size_wide, tx_size_wide_log2, tx_size_wide_unit,
    };
    use crate::av1::common::mv::default_warp_params;
    use crate::av1::common::quant_common::{av1_ac_quant_QTX, av1_dc_quant_QTX};
    use crate::av1::common::restoration::av1_sgr_params;
    use crate::av1::common::seg_common::{av1_is_segfeature_signed, av1_seg_feature_data_max};
    use crate::av1::decoder::types::*;
    use crate::platform::c_assert;
    use crate::types::*;

    #[derive(Copy, Clone, Debug, PartialEq, Eq)]
    pub(super) struct DecodeError {
        pub(super) code: aom_codec_err_t,
        pub(super) msg: &'static [u8],
    }

    impl DecodeError {
        #[inline]
        pub(super) const fn corrupt(msg: &'static [u8]) -> Self {
            Self {
                code: AOM_CODEC_CORRUPT_FRAME,
                msg,
            }
        }

        #[inline]
        pub(super) const fn unsup(msg: &'static [u8]) -> Self {
            Self {
                code: AOM_CODEC_UNSUP_BITSTREAM,
                msg,
            }
        }
    }

    /// Safe uncompressed header bit-reader cursor over a byte slice.
    pub(super) struct BitCursor<'a, F: FnMut()> {
        buf: &'a [u8],
        bit_offset: &'a mut u32,
        on_error: F,
    }

    impl<'a, F: FnMut()> BitCursor<'a, F> {
        #[inline]
        pub(super) fn new(buf: &'a [u8], bit_offset: &'a mut u32, on_error: F) -> Self {
            Self {
                buf,
                bit_offset,
                on_error,
            }
        }

        #[inline]
        pub(super) fn bit_offset(&self) -> u32 {
            *self.bit_offset
        }

        #[inline]
        pub(super) fn read_bit(&mut self) -> i32 {
            let off = *self.bit_offset;
            let p = (off >> 3) as usize;
            let q = 7 - (off & 0x7) as i32;
            if p < self.buf.len() {
                let bit = (self.buf[p] as i32 >> q) & 1;
                *self.bit_offset = off.wrapping_add(1);
                bit
            } else {
                (self.on_error)();
                0
            }
        }

        #[inline]
        pub(super) fn read_literal(&mut self, bits: i32) -> i32 {
            let mut val = 0i32;
            let mut bit = bits - 1;
            while bit >= 0 {
                val |= self.read_bit() << bit;
                bit -= 1;
            }
            val
        }

        #[inline]
        pub(super) fn read_unsigned_literal(&mut self, bits: i32) -> u32 {
            let mut val = 0u32;
            let mut bit = bits - 1;
            while bit >= 0 {
                val |= (self.read_bit() as u32) << bit;
                bit -= 1;
            }
            val
        }

        #[inline]
        pub(super) fn read_inv_signed_literal(&mut self, bits: i32) -> i32 {
            let nbits = (::core::mem::size_of::<u32>() * 8)
                .wrapping_sub(bits as usize)
                .wrapping_sub(1) as u32;
            let val = (self.read_literal(bits + 1) as u32) << nbits;
            (val as i32) >> nbits
        }

        #[inline]
        pub(super) fn read_uvlc(&mut self) -> u32 {
            let mut leading_zeros = 0i32;
            while leading_zeros < 32 && self.read_bit() == 0 {
                leading_zeros += 1;
            }
            if leading_zeros == 32 {
                return u32::MAX;
            }
            let base = (1u32 << leading_zeros).wrapping_sub(1);
            let value = self.read_literal(leading_zeros) as u32;
            base.wrapping_add(value)
        }

        #[inline]
        pub(super) fn read_uniform(&mut self, n: i32) -> i32 {
            let l = get_unsigned_bits(n as u32) as i32;
            let m = (1 << l) - n;
            let v = self.read_literal(l - 1);
            c_assert!(
                l != 0,
                c"l != 0",
                c"upstream/aom/av1/decoder/decodeframe.c",
                2139,
                c"rb_read_uniform"
            );
            if v < m {
                v
            } else {
                (v << 1) - m + self.read_bit()
            }
        }

        #[inline]
        fn read_primitive_quniform(&mut self, n: u16) -> u16 {
            if n <= 1 {
                return 0;
            }
            let l = get_msb(n as u32) + 1;
            let m = (1 << l) - n as i32;
            let v = self.read_literal(l - 1);
            (if v < m {
                v
            } else {
                (v << 1) - m + self.read_bit()
            }) as u16
        }

        #[inline]
        fn read_primitive_subexpfin(&mut self, n: u16, k: u16) -> u16 {
            let mut i = 0;
            let mut mk = 0;
            loop {
                let b = if i != 0 { k as i32 + i - 1 } else { k as i32 };
                let a = 1 << b;
                if n as i32 <= mk + 3 * a {
                    return (self.read_primitive_quniform((n as i32 - mk) as u16) as i32 + mk)
                        as u16;
                }
                if self.read_bit() == 0 {
                    return (self.read_literal(b) + mk) as u16;
                }
                i += 1;
                mk += a;
            }
        }

        #[inline]
        pub(super) fn read_signed_primitive_refsubexpfin(
            &mut self,
            n: u16,
            k: u16,
            ref_0: i16,
        ) -> i16 {
            let shifted_ref = (ref_0 as i32 + (n as i32 - 1)) as u16;
            let scaled_n = (((n as i32) << 1) - 1) as u16;
            let decoded = inv_recenter_finite_nonneg(
                scaled_n,
                shifted_ref,
                self.read_primitive_subexpfin(scaled_n, k),
            );
            (decoded as i32 - n as i32 + 1) as i16
        }
    }

    /// Safe symbol-reader view over an initialized `aom_reader`.
    pub(super) struct TileSymbolReader<'a> {
        pub(super) ec: &'a mut OdEcDecCore,
        pub(super) buf: &'a [u8],
        pub(super) allow_update_cdf: bool,
    }

    impl<'a> TileSymbolReader<'a> {
        #[inline]
        pub(super) fn new(ec: &'a mut OdEcDecCore, buf: &'a [u8], allow_update_cdf: bool) -> Self {
            Self {
                ec,
                buf,
                allow_update_cdf,
            }
        }

        #[inline]
        pub(super) fn read_cdf(&mut self, cdf: &[aom_cdf_prob]) -> i32 {
            read_cdf(self.ec, self.buf, cdf)
        }

        #[inline]
        pub(super) fn read_symbol(&mut self, cdf: &mut [aom_cdf_prob], nsymbs: usize) -> i32 {
            let ret = read_cdf(self.ec, self.buf, &cdf[..nsymbs]);
            if self.allow_update_cdf {
                update_cdf_slice(&mut cdf[..=nsymbs], ret as i8, nsymbs);
            }
            ret
        }
    }

    #[inline]
    pub(super) fn depth_to_tx_size(depth: i32, bsize: BLOCK_SIZE) -> TX_SIZE {
        let mut tx_size = max_txsize_rect_lookup[bsize as usize];
        for _ in 0..depth {
            tx_size = sub_tx_size_map[tx_size as usize];
        }
        tx_size
    }

    #[inline]
    pub(super) fn valid_ref_frame_img_fmt(
        ref_bit_depth: aom_bit_depth_t,
        ref_xss: i32,
        ref_yss: i32,
        this_bit_depth: aom_bit_depth_t,
        this_xss: i32,
        this_yss: i32,
    ) -> bool {
        ref_bit_depth as u32 == this_bit_depth as u32 && ref_xss == this_xss && ref_yss == this_yss
    }

    #[inline]
    pub(super) fn get_sync_range(_width: i32) -> i32 {
        1
    }

    #[inline]
    pub(super) fn check_trailing_bits<F: FnMut()>(rb: &mut BitCursor<'_, F>) -> bool {
        let bits_before_alignment = (8u32).wrapping_sub(rb.bit_offset().wrapping_rem(8)) as i32;
        let trailing = rb.read_literal(bits_before_alignment);
        trailing == (1 << (bits_before_alignment - 1))
    }

    #[inline]
    pub(super) fn read_tx_mode<F: FnMut()>(
        rb: &mut BitCursor<'_, F>,
        coded_lossless: bool,
    ) -> TX_MODE {
        if coded_lossless {
            ONLY_4X4 as TX_MODE
        } else if rb.read_bit() != 0 {
            TX_MODE_SELECT as TX_MODE
        } else {
            TX_MODE_LARGEST as TX_MODE
        }
    }

    #[inline]
    pub(super) fn read_frame_reference_mode<F: FnMut()>(
        intra_only: bool,
        rb: &mut BitCursor<'_, F>,
    ) -> REFERENCE_MODE {
        if intra_only {
            SINGLE_REFERENCE as REFERENCE_MODE
        } else if rb.read_bit() != 0 {
            REFERENCE_MODE_SELECT as REFERENCE_MODE
        } else {
            SINGLE_REFERENCE as REFERENCE_MODE
        }
    }

    #[inline]
    pub(super) fn read_delta_q<F: FnMut()>(rb: &mut BitCursor<'_, F>) -> i32 {
        if rb.read_bit() != 0 {
            rb.read_inv_signed_literal(6)
        } else {
            0
        }
    }

    pub(super) fn setup_quantization<F: FnMut()>(
        quant_params: &mut CommonQuantParams,
        num_planes: i32,
        separate_uv_delta_q: bool,
        rb: &mut BitCursor<'_, F>,
    ) {
        quant_params.base_qindex = rb.read_literal(QINDEX_BITS);
        quant_params.y_dc_delta_q = read_delta_q(rb);
        if num_planes > 1 {
            let diff_uv_delta = if separate_uv_delta_q {
                rb.read_bit()
            } else {
                0
            };
            quant_params.u_dc_delta_q = read_delta_q(rb);
            quant_params.u_ac_delta_q = read_delta_q(rb);
            if diff_uv_delta != 0 {
                quant_params.v_dc_delta_q = read_delta_q(rb);
                quant_params.v_ac_delta_q = read_delta_q(rb);
            } else {
                quant_params.v_dc_delta_q = quant_params.u_dc_delta_q;
                quant_params.v_ac_delta_q = quant_params.u_ac_delta_q;
            }
        } else {
            quant_params.u_dc_delta_q = 0;
            quant_params.u_ac_delta_q = 0;
            quant_params.v_dc_delta_q = 0;
            quant_params.v_ac_delta_q = 0;
        }
        quant_params.using_qmatrix = rb.read_bit() != 0;
        if quant_params.using_qmatrix {
            quant_params.qmatrix_level_y = rb.read_literal(QM_LEVEL_BITS);
            quant_params.qmatrix_level_u = rb.read_literal(QM_LEVEL_BITS);
            quant_params.qmatrix_level_v = if !separate_uv_delta_q {
                quant_params.qmatrix_level_u
            } else {
                rb.read_literal(QM_LEVEL_BITS)
            };
        } else {
            quant_params.qmatrix_level_y = 0;
            quant_params.qmatrix_level_u = 0;
            quant_params.qmatrix_level_v = 0;
        }
    }

    #[inline]
    pub(super) fn read_frame_interp_filter<F: FnMut()>(rb: &mut BitCursor<'_, F>) -> InterpFilter {
        if rb.read_bit() != 0 {
            SWITCHABLE as InterpFilter
        } else {
            rb.read_literal(LOG_SWITCHABLE_FILTERS) as InterpFilter
        }
    }

    #[inline]
    pub(super) fn read_frame_size<F: FnMut()>(
        rb: &mut BitCursor<'_, F>,
        num_bits_width: i32,
        num_bits_height: i32,
    ) -> (i32, i32) {
        let width = rb.read_literal(num_bits_width) + 1;
        let height = rb.read_literal(num_bits_height) + 1;
        (width, height)
    }

    #[inline]
    pub(super) fn setup_render_size<F: FnMut()>(
        upscaled_w: i32,
        upscaled_h: i32,
        rb: &mut BitCursor<'_, F>,
    ) -> (i32, i32) {
        if rb.read_bit() != 0 {
            read_frame_size(rb, 16, 16)
        } else {
            (upscaled_w, upscaled_h)
        }
    }

    pub(super) fn setup_cdef<F: FnMut()>(
        cdef_info: &mut CdefInfo,
        num_planes: i32,
        allow_intrabc: bool,
        rb: &mut BitCursor<'_, F>,
    ) {
        if allow_intrabc {
            return;
        }
        cdef_info.cdef_damping = rb.read_literal(2) + 3;
        cdef_info.cdef_bits = rb.read_literal(2);
        cdef_info.nb_cdef_strengths = 1 << cdef_info.cdef_bits;
        for i in 0..(cdef_info.nb_cdef_strengths as usize) {
            cdef_info.cdef_strengths[i] = rb.read_literal(CDEF_STRENGTH_BITS);
            cdef_info.cdef_uv_strengths[i] = if num_planes > 1 {
                rb.read_literal(CDEF_STRENGTH_BITS)
            } else {
                0
            };
        }
    }

    pub(super) fn decode_restoration_mode<F: FnMut()>(
        rst_info: &mut [RestorationInfo; 3],
        num_planes: i32,
        all_lossless: bool,
        allow_intrabc: bool,
        seq_sb_size: BLOCK_SIZE,
        subsampling_x: i32,
        subsampling_y: i32,
        rb: &mut BitCursor<'_, F>,
    ) {
        c_assert!(
            !all_lossless,
            c"!cm->features.all_lossless",
            c"upstream/aom/av1/decoder/decodeframe.c",
            1550,
            c"decode_restoration_mode"
        );
        if allow_intrabc {
            return;
        }
        let mut all_none = true;
        let mut chroma_none = true;
        for p in 0..(num_planes as usize) {
            let rtype = if rb.read_bit() != 0 {
                if rb.read_bit() != 0 {
                    RESTORE_SGRPROJ
                } else {
                    RESTORE_WIENER
                }
            } else if rb.read_bit() != 0 {
                RESTORE_SWITCHABLE
            } else {
                RESTORE_NONE
            };
            rst_info[p].frame_restoration_type = rtype;
            if rtype as u32 != RESTORE_NONE as u32 {
                all_none = false;
                if p != 0 {
                    chroma_none = false;
                }
            }
        }
        if !all_none {
            c_assert!(
                seq_sb_size as i32 == BLOCK_64X64 as i32
                    || seq_sb_size as i32 == BLOCK_128X128 as i32,
                c"cm->seq_params->sb_size == BLOCK_64X64 || cm->seq_params->sb_size == BLOCK_128X128",
                c"upstream/aom/av1/decoder/decodeframe.c",
                1570,
                c"decode_restoration_mode"
            );
            let sb_size = if seq_sb_size as i32 == BLOCK_128X128 as i32 {
                128
            } else {
                64
            };
            for r in rst_info.iter_mut().take(num_planes as usize) {
                r.restoration_unit_size = sb_size;
            }
            if sb_size == 64 {
                rst_info[0].restoration_unit_size <<= rb.read_bit();
            }
            if rst_info[0].restoration_unit_size > 64 {
                rst_info[0].restoration_unit_size <<= rb.read_bit();
            }
        } else {
            for r in rst_info.iter_mut().take(num_planes as usize) {
                r.restoration_unit_size = RESTORATION_UNITSIZE_MAX;
            }
        }
        if num_planes > 1 {
            let s = subsampling_x.min(subsampling_y);
            rst_info[1].restoration_unit_size = if s != 0 && !chroma_none {
                rst_info[0].restoration_unit_size >> (rb.read_bit() * s)
            } else {
                rst_info[0].restoration_unit_size
            };
            rst_info[2].restoration_unit_size = rst_info[1].restoration_unit_size;
        }
    }

    pub(super) fn read_loopfilter_header<F: FnMut()>(
        lf: &mut loopfilter,
        num_planes: i32,
        rb: &mut BitCursor<'_, F>,
    ) {
        lf.filter_level[0] = rb.read_literal(6);
        lf.filter_level[1] = rb.read_literal(6);
        if num_planes > 1 && (lf.filter_level[0] != 0 || lf.filter_level[1] != 0) {
            lf.filter_level_u = rb.read_literal(6);
            lf.filter_level_v = rb.read_literal(6);
        }
        lf.sharpness_level = rb.read_literal(3);
        lf.mode_ref_delta_update = 0;
        lf.mode_ref_delta_enabled = rb.read_bit() as u8;
        if lf.mode_ref_delta_enabled != 0 {
            lf.mode_ref_delta_update = rb.read_bit() as u8;
            if lf.mode_ref_delta_update != 0 {
                for delta in &mut lf.ref_deltas {
                    if rb.read_bit() != 0 {
                        *delta = rb.read_inv_signed_literal(6) as i8;
                    }
                }
                for delta in &mut lf.mode_deltas {
                    if rb.read_bit() != 0 {
                        *delta = rb.read_inv_signed_literal(6) as i8;
                    }
                }
            }
        }
    }

    pub(super) fn read_bitdepth<F: FnMut()>(
        rb: &mut BitCursor<'_, F>,
        seq_params: &mut SequenceHeader,
    ) -> Result<(), DecodeError> {
        let high_bitdepth = rb.read_bit();
        if seq_params.profile as i32 == PROFILE_2 as i32 && high_bitdepth != 0 {
            let twelve_bit = rb.read_bit();
            seq_params.bit_depth = if twelve_bit != 0 {
                AOM_BITS_12
            } else {
                AOM_BITS_10
            };
            Ok(())
        } else if seq_params.profile as i32 <= PROFILE_2 as i32 {
            seq_params.bit_depth = if high_bitdepth != 0 {
                AOM_BITS_10
            } else {
                AOM_BITS_8
            };
            Ok(())
        } else {
            Err(DecodeError::unsup(
                b"Unsupported profile/bit-depth combination\0",
            ))
        }
    }

    pub(super) fn read_color_config<F: FnMut()>(
        rb: &mut BitCursor<'_, F>,
        allow_lowbitdepth: i32,
        seq_params: &mut SequenceHeader,
    ) -> Result<(), DecodeError> {
        read_bitdepth(rb, seq_params)?;
        seq_params.use_highbitdepth =
            u8::from(seq_params.bit_depth as u32 > AOM_BITS_8 as u32 || allow_lowbitdepth == 0);
        let is_monochrome = if seq_params.profile as i32 != PROFILE_1 as i32 {
            rb.read_bit()
        } else {
            0
        };
        seq_params.monochrome = is_monochrome as u8;
        if rb.read_bit() != 0 {
            seq_params.color_primaries = rb.read_literal(8) as aom_color_primaries_t;
            seq_params.transfer_characteristics =
                rb.read_literal(8) as aom_transfer_characteristics_t;
            seq_params.matrix_coefficients = rb.read_literal(8) as aom_matrix_coefficients_t;
        } else {
            seq_params.color_primaries = AOM_CICP_CP_UNSPECIFIED;
            seq_params.transfer_characteristics = AOM_CICP_TC_UNSPECIFIED;
            seq_params.matrix_coefficients = AOM_CICP_MC_UNSPECIFIED;
        }
        if is_monochrome != 0 {
            seq_params.color_range = rb.read_bit();
            seq_params.subsampling_x = 1;
            seq_params.subsampling_y = 1;
            seq_params.chroma_sample_position = AOM_CSP_UNKNOWN;
            seq_params.separate_uv_delta_q = 0;
            return Ok(());
        }
        if seq_params.color_primaries as u32 == AOM_CICP_CP_BT_709 as u32
            && seq_params.transfer_characteristics as u32 == AOM_CICP_TC_SRGB as u32
            && seq_params.matrix_coefficients as u32 == AOM_CICP_MC_IDENTITY as u32
        {
            seq_params.subsampling_x = 0;
            seq_params.subsampling_y = 0;
            seq_params.color_range = 1;
            if !(seq_params.profile as i32 == PROFILE_1 as i32
                || (seq_params.profile as i32 == PROFILE_2 as i32
                    && seq_params.bit_depth as u32 == AOM_BITS_12 as u32))
            {
                return Err(DecodeError::unsup(
                    b"sRGB colorspace not compatible with specified profile\0",
                ));
            }
        } else {
            seq_params.color_range = rb.read_bit();
            if seq_params.profile as i32 == PROFILE_0 as i32 {
                seq_params.subsampling_x = 1;
                seq_params.subsampling_y = 1;
            } else if seq_params.profile as i32 == PROFILE_1 as i32 {
                seq_params.subsampling_x = 0;
                seq_params.subsampling_y = 0;
            } else {
                c_assert!(
                    seq_params.profile as i32 == PROFILE_2 as i32,
                    c"seq_params->profile == PROFILE_2",
                    c"upstream/aom/av1/decoder/decodeframe.c",
                    4218,
                    c"av1_read_color_config"
                );
                if seq_params.bit_depth as u32 == AOM_BITS_12 as u32 {
                    seq_params.subsampling_x = rb.read_bit();
                    seq_params.subsampling_y = if seq_params.subsampling_x != 0 {
                        rb.read_bit()
                    } else {
                        0
                    };
                } else {
                    seq_params.subsampling_x = 1;
                    seq_params.subsampling_y = 0;
                }
            }
            if seq_params.matrix_coefficients as u32 == AOM_CICP_MC_IDENTITY as u32
                && (seq_params.subsampling_x != 0 || seq_params.subsampling_y != 0)
            {
                return Err(DecodeError::unsup(
                    b"Identity CICP Matrix incompatible with non 4:4:4 color sampling\0",
                ));
            }
            if seq_params.subsampling_x != 0 && seq_params.subsampling_y != 0 {
                seq_params.chroma_sample_position =
                    rb.read_literal(2) as aom_chroma_sample_position_t;
            }
        }
        seq_params.separate_uv_delta_q = rb.read_bit() as u8;
        Ok(())
    }

    pub(super) fn read_timing_info_header<F: FnMut()>(
        timing_info: &mut aom_timing_info_t,
        rb: &mut BitCursor<'_, F>,
    ) -> Result<(), DecodeError> {
        timing_info.num_units_in_display_tick = rb.read_unsigned_literal(32);
        timing_info.time_scale = rb.read_unsigned_literal(32);
        if timing_info.num_units_in_display_tick == 0 || timing_info.time_scale == 0 {
            return Err(DecodeError::unsup(
                b"num_units_in_display_tick and time_scale must be greater than 0.\0",
            ));
        }
        timing_info.equal_picture_interval = rb.read_bit();
        if timing_info.equal_picture_interval != 0 {
            let num_ticks_per_picture_minus_1 = rb.read_uvlc();
            if num_ticks_per_picture_minus_1 == u32::MAX {
                return Err(DecodeError::unsup(
                    b"num_ticks_per_picture_minus_1 cannot be (1 << 32) - 1.\0",
                ));
            }
            timing_info.num_ticks_per_picture = num_ticks_per_picture_minus_1.wrapping_add(1);
        }
        Ok(())
    }

    pub(super) fn read_decoder_model_info<F: FnMut()>(
        info: &mut aom_dec_model_info_t,
        rb: &mut BitCursor<'_, F>,
    ) {
        info.encoder_decoder_buffer_delay_length = rb.read_literal(5) + 1;
        info.num_units_in_decoding_tick = rb.read_unsigned_literal(32);
        info.buffer_removal_time_length = rb.read_literal(5) + 1;
        info.frame_presentation_time_length = rb.read_literal(5) + 1;
    }

    pub(super) fn read_op_parameters_info<F: FnMut()>(
        op_params: &mut aom_dec_model_op_parameters_t,
        buffer_delay_length: i32,
        rb: &mut BitCursor<'_, F>,
    ) {
        op_params.decoder_buffer_delay = rb.read_unsigned_literal(buffer_delay_length);
        op_params.encoder_buffer_delay = rb.read_unsigned_literal(buffer_delay_length);
        op_params.low_delay_mode_flag = rb.read_bit();
    }

    pub(super) fn read_sequence_header<F: FnMut()>(
        rb: &mut BitCursor<'_, F>,
        seq_params: &mut SequenceHeader,
    ) -> Result<(), DecodeError> {
        let num_bits_width = rb.read_literal(4) + 1;
        let num_bits_height = rb.read_literal(4) + 1;
        let max_frame_width = rb.read_literal(num_bits_width) + 1;
        let max_frame_height = rb.read_literal(num_bits_height) + 1;
        seq_params.num_bits_width = num_bits_width;
        seq_params.num_bits_height = num_bits_height;
        seq_params.max_frame_width = max_frame_width;
        seq_params.max_frame_height = max_frame_height;
        if seq_params.reduced_still_picture_hdr != 0 {
            seq_params.frame_id_numbers_present_flag = 0;
        } else {
            seq_params.frame_id_numbers_present_flag = rb.read_bit() as u8;
        }
        if seq_params.frame_id_numbers_present_flag != 0 {
            seq_params.delta_frame_id_length = rb.read_literal(4) + 2;
            seq_params.frame_id_length = rb.read_literal(3) + seq_params.delta_frame_id_length + 1;
            if seq_params.frame_id_length > 16 {
                return Err(DecodeError::corrupt(b"Invalid frame_id_length\0"));
            }
        }
        let sb_size = if rb.read_bit() != 0 {
            BLOCK_128X128
        } else {
            BLOCK_64X64
        };
        seq_params.sb_size = sb_size;
        seq_params.mib_size = mi_size_wide[sb_size as usize] as i32;
        seq_params.mib_size_log2 = mi_size_wide_log2[sb_size as usize] as i32;
        seq_params.enable_filter_intra = rb.read_bit() as u8;
        seq_params.enable_intra_edge_filter = rb.read_bit() as u8;
        if seq_params.reduced_still_picture_hdr != 0 {
            seq_params.enable_interintra_compound = 0;
            seq_params.enable_masked_compound = 0;
            seq_params.enable_warped_motion = 0;
            seq_params.enable_dual_filter = 0;
            seq_params.order_hint_info.enable_order_hint = 0;
            seq_params.order_hint_info.enable_dist_wtd_comp = 0;
            seq_params.order_hint_info.enable_ref_frame_mvs = 0;
            seq_params.force_screen_content_tools = 2;
            seq_params.force_integer_mv = 2;
            seq_params.order_hint_info.order_hint_bits_minus_1 = -1;
        } else {
            seq_params.enable_interintra_compound = rb.read_bit() as u8;
            seq_params.enable_masked_compound = rb.read_bit() as u8;
            seq_params.enable_warped_motion = rb.read_bit() as u8;
            seq_params.enable_dual_filter = rb.read_bit() as u8;
            seq_params.order_hint_info.enable_order_hint = rb.read_bit();
            seq_params.order_hint_info.enable_dist_wtd_comp =
                if seq_params.order_hint_info.enable_order_hint != 0 {
                    rb.read_bit()
                } else {
                    0
                };
            seq_params.order_hint_info.enable_ref_frame_mvs =
                if seq_params.order_hint_info.enable_order_hint != 0 {
                    rb.read_bit()
                } else {
                    0
                };
            seq_params.force_screen_content_tools = if rb.read_bit() != 0 {
                2
            } else {
                rb.read_bit() as u8
            };
            seq_params.force_integer_mv = if seq_params.force_screen_content_tools > 0 {
                if rb.read_bit() != 0 {
                    2
                } else {
                    rb.read_bit() as u8
                }
            } else {
                2
            };
            seq_params.order_hint_info.order_hint_bits_minus_1 =
                if seq_params.order_hint_info.enable_order_hint != 0 {
                    rb.read_literal(3)
                } else {
                    -1
                };
        }
        seq_params.enable_superres = rb.read_bit() as u8;
        seq_params.enable_cdef = rb.read_bit() as u8;
        seq_params.enable_restoration = rb.read_bit() as u8;
        Ok(())
    }

    pub(super) fn read_global_motion_params_core<F: FnMut()>(
        ref_params: &WarpedMotionParams,
        rb: &mut BitCursor<'_, F>,
        allow_hp: bool,
    ) -> WarpedMotionParams {
        let mut wmtype = rb.read_bit() as TransformationType;
        if wmtype as i32 != IDENTITY as i32 {
            wmtype = if rb.read_bit() != 0 {
                ROTZOOM as TransformationType
            } else if rb.read_bit() != 0 {
                TRANSLATION as TransformationType
            } else {
                AFFINE as TransformationType
            };
        }
        let mut params = default_warp_params;
        params.wmtype = wmtype;
        if wmtype as i32 >= ROTZOOM as i32 {
            params.wmmat[2] = rb.read_signed_primitive_refsubexpfin(
                (GM_ALPHA_MAX + 1) as u16,
                SUBEXPFIN_K as u16,
                ((ref_params.wmmat[2] >> GM_ALPHA_PREC_DIFF) - (1 << GM_ALPHA_PREC_BITS)) as i16,
            ) as i32
                * GM_ALPHA_DECODE_FACTOR
                + (1 << WARPEDMODEL_PREC_BITS);
            params.wmmat[3] = rb.read_signed_primitive_refsubexpfin(
                (GM_ALPHA_MAX + 1) as u16,
                SUBEXPFIN_K as u16,
                (ref_params.wmmat[3] >> GM_ALPHA_PREC_DIFF) as i16,
            ) as i32
                * GM_ALPHA_DECODE_FACTOR;
        }
        if wmtype as i32 >= AFFINE as i32 {
            params.wmmat[4] = rb.read_signed_primitive_refsubexpfin(
                (GM_ALPHA_MAX + 1) as u16,
                SUBEXPFIN_K as u16,
                (ref_params.wmmat[4] >> GM_ALPHA_PREC_DIFF) as i16,
            ) as i32
                * GM_ALPHA_DECODE_FACTOR;
            params.wmmat[5] = rb.read_signed_primitive_refsubexpfin(
                (GM_ALPHA_MAX + 1) as u16,
                SUBEXPFIN_K as u16,
                ((ref_params.wmmat[5] >> GM_ALPHA_PREC_DIFF) - (1 << GM_ALPHA_PREC_BITS)) as i16,
            ) as i32
                * GM_ALPHA_DECODE_FACTOR
                + (1 << WARPEDMODEL_PREC_BITS);
        } else {
            params.wmmat[4] = -params.wmmat[3];
            params.wmmat[5] = params.wmmat[2];
        }
        if wmtype as i32 >= TRANSLATION as i32 {
            let low_prec = i32::from(!allow_hp);
            let (trans_bits, trans_dec_factor, trans_prec_diff) =
                if wmtype as i32 == TRANSLATION as i32 {
                    (
                        GM_ABS_TRANS_ONLY_BITS - low_prec,
                        GM_TRANS_ONLY_DECODE_FACTOR * (1 << low_prec),
                        GM_TRANS_ONLY_PREC_DIFF + low_prec,
                    )
                } else {
                    (
                        GM_ABS_TRANS_BITS,
                        GM_TRANS_DECODE_FACTOR,
                        GM_TRANS_PREC_DIFF,
                    )
                };
            params.wmmat[0] = rb.read_signed_primitive_refsubexpfin(
                ((1 << trans_bits) + 1) as u16,
                SUBEXPFIN_K as u16,
                (ref_params.wmmat[0] >> trans_prec_diff) as i16,
            ) as i32
                * trans_dec_factor;
            params.wmmat[1] = rb.read_signed_primitive_refsubexpfin(
                ((1 << trans_bits) + 1) as u16,
                SUBEXPFIN_K as u16,
                (ref_params.wmmat[1] >> trans_prec_diff) as i16,
            ) as i32
                * trans_dec_factor;
        }
        params
    }

    #[derive(Copy, Clone, Debug, PartialEq, Eq)]
    pub(super) enum FilmGrainReadResult {
        Done,
        CopyFromRef { ref_idx: usize, random_seed: u16 },
    }

    #[derive(Copy, Clone, Debug, PartialEq, Eq)]
    pub(super) enum FilmGrainReadError {
        Static(DecodeError),
        InvalidRefIdx {
            ref_idx: i32,
            remapped_ref_idx: [i32; 7],
        },
    }

    #[cfg(test)]
    impl FilmGrainReadError {
        pub(super) fn format_detail(&self) -> String {
            match self {
                Self::Static(e) => {
                    let bytes = e.msg.strip_suffix(b"\0").unwrap_or(e.msg);
                    String::from_utf8_lossy(bytes).into_owned()
                }
                Self::InvalidRefIdx {
                    ref_idx,
                    remapped_ref_idx,
                } => format!(
                    "Invalid film grain reference idx {ref_idx}. ref_frame_idx = {{{}, {}, {}, {}, {}, {}, {}}}",
                    remapped_ref_idx[0],
                    remapped_ref_idx[1],
                    remapped_ref_idx[2],
                    remapped_ref_idx[3],
                    remapped_ref_idx[4],
                    remapped_ref_idx[5],
                    remapped_ref_idx[6],
                ),
            }
        }
    }

    pub(super) fn read_film_grain_params_core<F: FnMut()>(
        pars: &mut aom_film_grain_t,
        seq_params: &SequenceHeader,
        frame_type: FRAME_TYPE,
        remapped_ref_idx: &[i32; 7],
        rb: &mut BitCursor<'_, F>,
    ) -> Result<FilmGrainReadResult, FilmGrainReadError> {
        pars.apply_grain = rb.read_bit();
        if pars.apply_grain == 0 {
            *pars = zeroed_film_grain();
            return Ok(FilmGrainReadResult::Done);
        }
        pars.random_seed = rb.read_literal(16) as u16;
        pars.update_parameters = if frame_type as i32 == INTER_FRAME as i32 {
            rb.read_bit()
        } else {
            1
        };
        pars.bit_depth = seq_params.bit_depth as u32;
        if pars.update_parameters == 0 {
            let ref_idx = rb.read_literal(3);
            if !remapped_ref_idx.contains(&ref_idx) {
                return Err(FilmGrainReadError::InvalidRefIdx {
                    ref_idx,
                    remapped_ref_idx: *remapped_ref_idx,
                });
            }
            return Ok(FilmGrainReadResult::CopyFromRef {
                ref_idx: ref_idx as usize,
                random_seed: pars.random_seed,
            });
        }

        pars.num_y_points = rb.read_literal(4);
        if pars.num_y_points > 14 {
            return Err(FilmGrainReadError::Static(DecodeError::unsup(
                b"Number of points for film grain luma scaling function exceeds the maximum value.\0",
            )));
        }
        for i in 0..(pars.num_y_points as usize) {
            pars.scaling_points_y[i][0] = rb.read_literal(8);
            if i != 0 && pars.scaling_points_y[i - 1][0] >= pars.scaling_points_y[i][0] {
                return Err(FilmGrainReadError::Static(DecodeError::unsup(
                    b"First coordinate of the scaling function points shall be increasing.\0",
                )));
            }
            pars.scaling_points_y[i][1] = rb.read_literal(8);
        }
        pars.chroma_scaling_from_luma = if seq_params.monochrome == 0 {
            rb.read_bit()
        } else {
            0
        };
        if seq_params.monochrome != 0
            || pars.chroma_scaling_from_luma != 0
            || (seq_params.subsampling_x == 1
                && seq_params.subsampling_y == 1
                && pars.num_y_points == 0)
        {
            pars.num_cb_points = 0;
            pars.num_cr_points = 0;
        } else {
            pars.num_cb_points = rb.read_literal(4);
            if pars.num_cb_points > 10 {
                return Err(FilmGrainReadError::Static(DecodeError::unsup(
                    b"Number of points for film grain cb scaling function exceeds the maximum value.\0",
                )));
            }
            for i in 0..(pars.num_cb_points as usize) {
                pars.scaling_points_cb[i][0] = rb.read_literal(8);
                if i != 0 && pars.scaling_points_cb[i - 1][0] >= pars.scaling_points_cb[i][0] {
                    return Err(FilmGrainReadError::Static(DecodeError::unsup(
                        b"First coordinate of the scaling function points shall be increasing.\0",
                    )));
                }
                pars.scaling_points_cb[i][1] = rb.read_literal(8);
            }
            pars.num_cr_points = rb.read_literal(4);
            if pars.num_cr_points > 10 {
                return Err(FilmGrainReadError::Static(DecodeError::unsup(
                    b"Number of points for film grain cr scaling function exceeds the maximum value.\0",
                )));
            }
            for i in 0..(pars.num_cr_points as usize) {
                pars.scaling_points_cr[i][0] = rb.read_literal(8);
                if i != 0 && pars.scaling_points_cr[i - 1][0] >= pars.scaling_points_cr[i][0] {
                    return Err(FilmGrainReadError::Static(DecodeError::unsup(
                        b"First coordinate of the scaling function points shall be increasing.\0",
                    )));
                }
                pars.scaling_points_cr[i][1] = rb.read_literal(8);
            }
            if seq_params.subsampling_x == 1
                && seq_params.subsampling_y == 1
                && ((pars.num_cb_points == 0) != (pars.num_cr_points == 0))
            {
                return Err(FilmGrainReadError::Static(DecodeError::unsup(
                    b"In YCbCr 4:2:0, film grain shall be applied to both chroma components or neither.\0",
                )));
            }
        }
        pars.scaling_shift = rb.read_literal(2) + 8;
        pars.ar_coeff_lag = rb.read_literal(2);
        let num_pos_luma = (2 * pars.ar_coeff_lag * (pars.ar_coeff_lag + 1)) as usize;
        let num_pos_chroma = num_pos_luma + usize::from(pars.num_y_points > 0);
        if pars.num_y_points != 0 {
            for i in 0..num_pos_luma {
                pars.ar_coeffs_y[i] = rb.read_literal(8) - 128;
            }
        }
        if pars.num_cb_points != 0 || pars.chroma_scaling_from_luma != 0 {
            for i in 0..num_pos_chroma {
                pars.ar_coeffs_cb[i] = rb.read_literal(8) - 128;
            }
        }
        if pars.num_cr_points != 0 || pars.chroma_scaling_from_luma != 0 {
            for i in 0..num_pos_chroma {
                pars.ar_coeffs_cr[i] = rb.read_literal(8) - 128;
            }
        }
        pars.ar_coeff_shift = rb.read_literal(2) + 6;
        pars.grain_scale_shift = rb.read_literal(2);
        if pars.num_cb_points != 0 {
            pars.cb_mult = rb.read_literal(8);
            pars.cb_luma_mult = rb.read_literal(8);
            pars.cb_offset = rb.read_literal(9);
        }
        if pars.num_cr_points != 0 {
            pars.cr_mult = rb.read_literal(8);
            pars.cr_luma_mult = rb.read_literal(8);
            pars.cr_offset = rb.read_literal(9);
        }
        pars.overlap_flag = rb.read_bit();
        pars.clip_to_restricted_range = rb.read_bit();
        Ok(FilmGrainReadResult::Done)
    }

    #[inline]
    pub(super) fn zeroed_film_grain() -> aom_film_grain_t {
        aom_film_grain_t {
            apply_grain: 0,
            update_parameters: 0,
            scaling_points_y: [[0; 2]; 14],
            num_y_points: 0,
            scaling_points_cb: [[0; 2]; 10],
            num_cb_points: 0,
            scaling_points_cr: [[0; 2]; 10],
            num_cr_points: 0,
            scaling_shift: 0,
            ar_coeff_lag: 0,
            ar_coeffs_y: [0; 24],
            ar_coeffs_cb: [0; 25],
            ar_coeffs_cr: [0; 25],
            ar_coeff_shift: 0,
            cb_mult: 0,
            cb_luma_mult: 0,
            cb_offset: 0,
            cr_mult: 0,
            cr_luma_mult: 0,
            cr_offset: 0,
            overlap_flag: 0,
            clip_to_restricted_range: 0,
            bit_depth: 0,
            chroma_scaling_from_luma: 0,
            grain_scale_shift: 0,
            random_seed: 0,
        }
    }

    pub(super) fn read_tile_cols_header<F: FnMut()>(
        tiles: &mut CommonTileParams,
        mut width_sb: i32,
        rb: &mut BitCursor<'_, F>,
    ) {
        tiles.uniform_spacing = rb.read_bit();
        if tiles.uniform_spacing != 0 {
            tiles.log2_cols = tiles.min_log2_cols;
            while tiles.log2_cols < tiles.max_log2_cols {
                if rb.read_bit() == 0 {
                    break;
                }
                tiles.log2_cols += 1;
            }
        } else {
            let mut i = 0i32;
            let mut start_sb = 0i32;
            while width_sb > 0 && i < MAX_TILE_COLS {
                let size_sb = 1 + rb.read_uniform(width_sb.min(tiles.max_width_sb));
                tiles.col_start_sb[i as usize] = start_sb;
                start_sb += size_sb;
                width_sb -= size_sb;
                i += 1;
            }
            tiles.cols = i;
            tiles.col_start_sb[i as usize] = start_sb + width_sb;
        }
    }

    pub(super) fn read_tile_rows_header<F: FnMut()>(
        tiles: &mut CommonTileParams,
        mut height_sb: i32,
        rb: &mut BitCursor<'_, F>,
    ) {
        if tiles.uniform_spacing != 0 {
            tiles.log2_rows = tiles.min_log2_rows;
            while tiles.log2_rows < tiles.max_log2_rows {
                if rb.read_bit() == 0 {
                    break;
                }
                tiles.log2_rows += 1;
            }
        } else {
            let mut i = 0i32;
            let mut start_sb = 0i32;
            while height_sb > 0 && i < MAX_TILE_ROWS {
                let size_sb = 1 + rb.read_uniform(height_sb.min(tiles.max_height_sb));
                tiles.row_start_sb[i as usize] = start_sb;
                start_sb += size_sb;
                height_sb -= size_sb;
                i += 1;
            }
            tiles.rows = i;
            tiles.row_start_sb[i as usize] = start_sb + height_sb;
        }
    }

    pub(super) fn read_tile_context_and_size_bytes<F: FnMut()>(
        tiles: &CommonTileParams,
        rb: &mut BitCursor<'_, F>,
    ) -> Result<(i32, Option<i32>), DecodeError> {
        if tiles.rows * tiles.cols > 1 {
            let ctx_tile_id = rb.read_literal(tiles.log2_rows + tiles.log2_cols);
            if ctx_tile_id >= tiles.rows * tiles.cols {
                return Err(DecodeError::corrupt(b"Invalid context_update_tile_id\0"));
            }
            let tile_size_bytes = rb.read_literal(2) + 1;
            Ok((ctx_tile_id, Some(tile_size_bytes)))
        } else {
            Ok((0, None))
        }
    }

    pub(super) fn read_ext_tile_info_core<F: FnMut()>(
        tiles: &CommonTileParams,
        rb: &mut BitCursor<'_, F>,
    ) -> Option<(i32, i32)> {
        let rem = rb.bit_offset().wrapping_rem(8) as i32;
        if rem > 0 {
            rb.read_literal(8 - rem);
        }
        c_assert!(
            rb.bit_offset().wrapping_rem(8) == 0,
            c"rb->bit_offset % CHAR_BIT == 0",
            c"upstream/aom/av1/decoder/decodeframe.c",
            2258,
            c"read_ext_tile_info"
        );
        if tiles.cols * tiles.rows > 1 {
            let col_sz = rb.read_literal(2) + 1;
            let tile_sz = rb.read_literal(2) + 1;
            Some((col_sz, tile_sz))
        } else {
            None
        }
    }

    pub(super) fn set_single_tile_decoding_mode(cm: &mut AV1_COMMON) {
        cm.tiles.single_tile_decoding = compute_single_tile_decoding_mode(
            cm.tiles.large_scale,
            cm.features.coded_lossless,
            cm.features.all_lossless,
            &cm.lf,
            &cm.cdef_info,
            &cm.rst_info,
        );
    }

    pub(super) fn compute_single_tile_decoding_mode(
        large_scale: u32,
        coded_lossless: bool,
        all_lossless: bool,
        lf: &loopfilter,
        cdef_info: &CdefInfo,
        rst_info: &[RestorationInfo; 3],
    ) -> u32 {
        if large_scale == 0 {
            return 0;
        }
        let no_loopfilter = lf.filter_level[0] == 0 && lf.filter_level[1] == 0;
        let no_cdef = cdef_info.cdef_bits == 0
            && cdef_info.cdef_strengths[0] == 0
            && cdef_info.cdef_uv_strengths[0] == 0;
        let no_restoration = rst_info[0].frame_restoration_type as u32 == RESTORE_NONE as u32
            && rst_info[1].frame_restoration_type as u32 == RESTORE_NONE as u32
            && rst_info[2].frame_restoration_type as u32 == RESTORE_NONE as u32;
        c_assert!(
            !coded_lossless || (no_loopfilter && no_cdef),
            c"IMPLIES(cm->features.coded_lossless, no_loopfilter && no_cdef)",
            c"upstream/aom/av1/decoder/decodeframe.c",
            2224,
            c"av1_set_single_tile_decoding_mode"
        );
        c_assert!(
            !all_lossless || no_restoration,
            c"IMPLIES(cm->features.all_lossless, no_restoration)",
            c"upstream/aom/av1/decoder/decodeframe.c",
            2225,
            c"av1_set_single_tile_decoding_mode"
        );
        u32::from(no_loopfilter && no_cdef && no_restoration)
    }

    pub(super) fn read_seg_features<F: FnMut()>(
        rb: &mut BitCursor<'_, F>,
    ) -> ([[bool; 8]; 8], [[i32; 8]; 8]) {
        let mut enabled = [[false; 8]; 8];
        let mut values = [[0i32; 8]; 8];
        for i in 0..(MAX_SEGMENTS as usize) {
            for j in 0..(SEG_LVL_MAX as usize) {
                let mut data = 0i32;
                if rb.read_bit() != 0 {
                    enabled[i][j] = true;
                    let feat = j as SEG_LVL_FEATURES;
                    let data_max = av1_seg_feature_data_max(feat);
                    let ubits = get_unsigned_bits(data_max as u32) as i32;
                    data = if av1_is_segfeature_signed(feat) != 0 {
                        rb.read_inv_signed_literal(ubits)
                    } else {
                        rb.read_literal(ubits)
                    };
                    data = clamp(data, -data_max, data_max);
                }
                values[i][j] = data;
            }
        }
        (enabled, values)
    }

    pub(super) fn read_wiener_filter(
        wiener_win: i32,
        wiener_info: &mut WienerInfo,
        ref_wiener_info: &mut WienerInfo,
        ec: &mut OdEcDecCore,
        buf: &[u8],
    ) {
        wiener_info.vfilter = [0; 8];
        wiener_info.hfilter = [0; 8];
        let win = WIENER_WIN as usize;
        if wiener_win == WIENER_WIN {
            let v0 = (aom_read_primitive_refsubexpfin_(
                ec,
                buf,
                (3 - 1 + (1 << 4) / 2 - (3 - (1 << 4) / 2) + 1) as u16,
                1,
                (ref_wiener_info.vfilter[0] as i32 - (3 - (1 << 4) / 2)) as u16,
            ) as i32
                + WIENER_FILT_TAP0_MINV) as i16;
            wiener_info.vfilter[win - 1] = v0;
            wiener_info.vfilter[0] = v0;
        }
        let v1 = (aom_read_primitive_refsubexpfin_(
            ec,
            buf,
            (-7 - 1 + (1 << 5) / 2 - (-7 - (1 << 5) / 2) + 1) as u16,
            2,
            (ref_wiener_info.vfilter[1] as i32 - (-7 - (1 << 5) / 2)) as u16,
        ) as i32
            + WIENER_FILT_TAP1_MINV) as i16;
        wiener_info.vfilter[win - 2] = v1;
        wiener_info.vfilter[1] = v1;
        let v2 = (aom_read_primitive_refsubexpfin_(
            ec,
            buf,
            (15 - 1 + (1 << 6) / 2 - (15 - (1 << 6) / 2) + 1) as u16,
            3,
            (ref_wiener_info.vfilter[2] as i32 - (15 - (1 << 6) / 2)) as u16,
        ) as i32
            + WIENER_FILT_TAP2_MINV) as i16;
        wiener_info.vfilter[win - 3] = v2;
        wiener_info.vfilter[2] = v2;
        wiener_info.vfilter[WIENER_HALFWIN as usize] =
            (-2 * (wiener_info.vfilter[0] as i32
                + wiener_info.vfilter[1] as i32
                + wiener_info.vfilter[2] as i32)) as i16;

        if wiener_win == WIENER_WIN {
            let h0 = (aom_read_primitive_refsubexpfin_(
                ec,
                buf,
                (3 - 1 + (1 << 4) / 2 - (3 - (1 << 4) / 2) + 1) as u16,
                1,
                (ref_wiener_info.hfilter[0] as i32 - (3 - (1 << 4) / 2)) as u16,
            ) as i32
                + WIENER_FILT_TAP0_MINV) as i16;
            wiener_info.hfilter[win - 1] = h0;
            wiener_info.hfilter[0] = h0;
        }
        let h1 = (aom_read_primitive_refsubexpfin_(
            ec,
            buf,
            (-7 - 1 + (1 << 5) / 2 - (-7 - (1 << 5) / 2) + 1) as u16,
            2,
            (ref_wiener_info.hfilter[1] as i32 - (-7 - (1 << 5) / 2)) as u16,
        ) as i32
            + WIENER_FILT_TAP1_MINV) as i16;
        wiener_info.hfilter[win - 2] = h1;
        wiener_info.hfilter[1] = h1;
        let h2 = (aom_read_primitive_refsubexpfin_(
            ec,
            buf,
            (15 - 1 + (1 << 6) / 2 - (15 - (1 << 6) / 2) + 1) as u16,
            3,
            (ref_wiener_info.hfilter[2] as i32 - (15 - (1 << 6) / 2)) as u16,
        ) as i32
            + WIENER_FILT_TAP2_MINV) as i16;
        wiener_info.hfilter[win - 3] = h2;
        wiener_info.hfilter[2] = h2;
        wiener_info.hfilter[WIENER_HALFWIN as usize] =
            (-2 * (wiener_info.hfilter[0] as i32
                + wiener_info.hfilter[1] as i32
                + wiener_info.hfilter[2] as i32)) as i16;
        *ref_wiener_info = *wiener_info;
    }

    pub(super) fn read_sgrproj_filter(
        sgrproj_info: &mut SgrprojInfo,
        ref_sgrproj_info: &mut SgrprojInfo,
        ec: &mut OdEcDecCore,
        buf: &[u8],
    ) {
        sgrproj_info.ep = read_literal(ec, buf, 4);
        let params = &av1_sgr_params[sgrproj_info.ep as usize];
        let n0 = (-(1 << 7) * 3 / 4 + (1 << 7) - 1 - -(1 << 7) * 3 / 4 + 1) as u16;
        let n1 = (-(1 << 7) / 4 + (1 << 7) - 1 - -(1 << 7) / 4 + 1) as u16;
        if params.r[0] == 0 {
            sgrproj_info.xqd[0] = 0;
            sgrproj_info.xqd[1] = aom_read_primitive_refsubexpfin_(
                ec,
                buf,
                n1,
                4,
                (ref_sgrproj_info.xqd[1] - -(1 << 7) / 4) as u16,
            ) as i32
                + SGRPROJ_PRJ_MIN1;
        } else if params.r[1] == 0 {
            sgrproj_info.xqd[0] = aom_read_primitive_refsubexpfin_(
                ec,
                buf,
                n0,
                4,
                (ref_sgrproj_info.xqd[0] - -(1 << 7) * 3 / 4) as u16,
            ) as i32
                + SGRPROJ_PRJ_MIN0;
            sgrproj_info.xqd[1] = clamp(
                (1 << SGRPROJ_PRJ_BITS) - sgrproj_info.xqd[0],
                SGRPROJ_PRJ_MIN1,
                SGRPROJ_PRJ_MAX1,
            );
        } else {
            sgrproj_info.xqd[0] = aom_read_primitive_refsubexpfin_(
                ec,
                buf,
                n0,
                4,
                (ref_sgrproj_info.xqd[0] - -(1 << 7) * 3 / 4) as u16,
            ) as i32
                + SGRPROJ_PRJ_MIN0;
            sgrproj_info.xqd[1] = aom_read_primitive_refsubexpfin_(
                ec,
                buf,
                n1,
                4,
                (ref_sgrproj_info.xqd[1] - -(1 << 7) / 4) as u16,
            ) as i32
                + SGRPROJ_PRJ_MIN1;
        }
        *ref_sgrproj_info = *sgrproj_info;
    }

    pub(super) fn loop_restoration_read_unit_coeffs(
        frame_restoration_type: RestorationType,
        all_lossless: bool,
        plane: i32,
        rui: &mut RestorationUnitInfo,
        ref_wiener: &mut WienerInfo,
        ref_sgrproj: &mut SgrprojInfo,
        tile_ctx: &mut FRAME_CONTEXT,
        reader: &mut TileSymbolReader<'_>,
    ) {
        c_assert!(
            frame_restoration_type as u32 != RESTORE_NONE as u32,
            c"rsi->frame_restoration_type != RESTORE_NONE",
            c"upstream/aom/av1/decoder/decodeframe.c",
            1708,
            c"loop_restoration_read_sb_coeffs"
        );
        c_assert!(
            !all_lossless,
            c"!cm->features.all_lossless",
            c"upstream/aom/av1/decoder/decodeframe.c",
            1710,
            c"loop_restoration_read_sb_coeffs"
        );
        let wiener_win = if plane > 0 {
            WIENER_WIN_CHROMA
        } else {
            WIENER_WIN
        };
        if frame_restoration_type as u32 == RESTORE_SWITCHABLE as u32 {
            rui.restoration_type = reader.read_symbol(
                &mut tile_ctx.switchable_restore_cdf,
                RESTORE_SWITCHABLE_TYPES as usize,
            ) as RestorationType;
            match rui.restoration_type as u32 {
                1 => read_wiener_filter(
                    wiener_win,
                    &mut rui.wiener_info,
                    ref_wiener,
                    reader.ec,
                    reader.buf,
                ),
                2 => read_sgrproj_filter(&mut rui.sgrproj_info, ref_sgrproj, reader.ec, reader.buf),
                _ => {
                    c_assert!(
                        rui.restoration_type as u32 == RESTORE_NONE as u32,
                        c"rui->restoration_type == RESTORE_NONE",
                        c"upstream/aom/av1/decoder/decodeframe.c",
                        1727,
                        c"loop_restoration_read_sb_coeffs"
                    );
                }
            }
        } else if frame_restoration_type as u32 == RESTORE_WIENER as u32 {
            if reader.read_symbol(&mut tile_ctx.wiener_restore_cdf, 2) != 0 {
                rui.restoration_type = RESTORE_WIENER;
                read_wiener_filter(
                    wiener_win,
                    &mut rui.wiener_info,
                    ref_wiener,
                    reader.ec,
                    reader.buf,
                );
            } else {
                rui.restoration_type = RESTORE_NONE;
            }
        } else if frame_restoration_type as u32 == RESTORE_SGRPROJ as u32 {
            if reader.read_symbol(&mut tile_ctx.sgrproj_restore_cdf, 2) != 0 {
                rui.restoration_type = RESTORE_SGRPROJ;
                read_sgrproj_filter(&mut rui.sgrproj_info, ref_sgrproj, reader.ec, reader.buf);
            } else {
                rui.restoration_type = RESTORE_NONE;
            }
        }
    }

    #[inline]
    fn cdf_prob(cdf: &[aom_cdf_prob], element: usize) -> i32 {
        let prev = if element > 0 {
            cdf[element - 1] as i32
        } else {
            CDF_PROB_TOP
        };
        prev - cdf[element] as i32
    }

    #[inline]
    pub(super) fn gather_horz_alike(
        in_cdf: &[aom_cdf_prob],
        bsize: BLOCK_SIZE,
    ) -> [aom_cdf_prob; 2] {
        let mut p = CDF_PROB_TOP;
        p -= cdf_prob(in_cdf, PARTITION_HORZ as usize);
        p -= cdf_prob(in_cdf, PARTITION_SPLIT as usize);
        p -= cdf_prob(in_cdf, PARTITION_HORZ_A as usize);
        p -= cdf_prob(in_cdf, PARTITION_HORZ_B as usize);
        p -= cdf_prob(in_cdf, PARTITION_VERT_A as usize);
        if bsize as i32 != BLOCK_128X128 as i32 {
            p -= cdf_prob(in_cdf, PARTITION_HORZ_4 as usize);
        }
        [(CDF_PROB_TOP - p) as aom_cdf_prob, 0]
    }

    #[inline]
    pub(super) fn gather_vert_alike(
        in_cdf: &[aom_cdf_prob],
        bsize: BLOCK_SIZE,
    ) -> [aom_cdf_prob; 2] {
        let mut p = CDF_PROB_TOP;
        p -= cdf_prob(in_cdf, PARTITION_VERT as usize);
        p -= cdf_prob(in_cdf, PARTITION_SPLIT as usize);
        p -= cdf_prob(in_cdf, PARTITION_HORZ_A as usize);
        p -= cdf_prob(in_cdf, PARTITION_VERT_A as usize);
        p -= cdf_prob(in_cdf, PARTITION_VERT_B as usize);
        if bsize as i32 != BLOCK_128X128 as i32 {
            p -= cdf_prob(in_cdf, PARTITION_VERT_4 as usize);
        }
        [(CDF_PROB_TOP - p) as aom_cdf_prob, 0]
    }

    pub(super) fn read_partition_core(
        ec_ctx: &mut FRAME_CONTEXT,
        reader: &mut TileSymbolReader<'_>,
        ctx: i32,
        has_rows: bool,
        has_cols: bool,
        bsize: BLOCK_SIZE,
    ) -> PARTITION_TYPE {
        if !has_rows && !has_cols {
            return PARTITION_SPLIT as PARTITION_TYPE;
        }
        c_assert!(
            ctx >= 0,
            c"ctx >= 0",
            c"upstream/aom/av1/decoder/decodeframe.c",
            1274,
            c"read_partition"
        );
        let partition_cdf = &mut ec_ctx.partition_cdf[ctx as usize];
        if has_rows && has_cols {
            reader.read_symbol(partition_cdf, partition_cdf_length(bsize) as usize)
                as PARTITION_TYPE
        } else if !has_rows && has_cols {
            c_assert!(
                bsize as i32 > BLOCK_8X8 as i32,
                c"bsize > BLOCK_8X8",
                c"upstream/aom/av1/decoder/decodeframe.c",
                1280,
                c"read_partition"
            );
            let cdf = gather_vert_alike(partition_cdf, bsize);
            if reader.read_cdf(&cdf) != 0 {
                PARTITION_SPLIT as PARTITION_TYPE
            } else {
                PARTITION_HORZ as PARTITION_TYPE
            }
        } else {
            c_assert!(
                has_rows && !has_cols,
                c"has_rows && !has_cols",
                c"upstream/aom/av1/decoder/decodeframe.c",
                1286,
                c"read_partition"
            );
            c_assert!(
                bsize as i32 > BLOCK_8X8 as i32,
                c"bsize > BLOCK_8X8",
                c"upstream/aom/av1/decoder/decodeframe.c",
                1287,
                c"read_partition"
            );
            let cdf = gather_horz_alike(partition_cdf, bsize);
            if reader.read_cdf(&cdf) != 0 {
                PARTITION_SPLIT as PARTITION_TYPE
            } else {
                PARTITION_VERT as PARTITION_TYPE
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn set_inter_tx_size(
        inter_tx_size: &mut [TX_SIZE; 16],
        stride_log2: i32,
        tx_w_log2: i32,
        tx_h_log2: i32,
        min_txs: TX_SIZE,
        split_size: TX_SIZE,
        txs: TX_SIZE,
        blk_row: i32,
        blk_col: i32,
    ) {
        let mut idy = 0;
        while idy < tx_size_high_unit[split_size as usize] {
            let mut idx = 0;
            while idx < tx_size_wide_unit[split_size as usize] {
                let index = (((blk_row + idy) >> tx_h_log2) << stride_log2)
                    + ((blk_col + idx) >> tx_w_log2);
                inter_tx_size[index as usize] = txs;
                idx += tx_size_wide_unit[min_txs as usize];
            }
            idy += tx_size_high_unit[min_txs as usize];
        }
    }

    pub(super) fn read_tx_size_core(
        ec_ctx: &mut FRAME_CONTEXT,
        reader: &mut TileSymbolReader<'_>,
        bsize: BLOCK_SIZE,
        tx_mode: TX_MODE,
        lossless: bool,
        is_inter: bool,
        allow_select_inter: bool,
        tx_size_ctx: usize,
    ) -> TX_SIZE {
        if lossless {
            return TX_4X4 as TX_SIZE;
        }
        if block_signals_txsize(bsize) != 0 {
            if (!is_inter || allow_select_inter) && tx_mode as i32 == TX_MODE_SELECT as i32 {
                let tx_size_cat = bsize_to_tx_size_cat(bsize) as usize;
                let max_depths = bsize_to_max_depth(bsize);
                let depth = reader.read_symbol(
                    &mut ec_ctx.tx_size_cdf[tx_size_cat][tx_size_ctx],
                    (max_depths + 1) as usize,
                );
                c_assert!(
                    depth >= 0 && depth <= max_depths,
                    c"depth >= 0 && depth <= max_depths",
                    c"upstream/aom/av1/decoder/decodeframe.c",
                    1138,
                    c"read_selected_tx_size"
                );
                depth_to_tx_size(depth, bsize)
            } else {
                tx_size_from_tx_mode(bsize, tx_mode)
            }
        } else {
            c_assert!(
                !(tx_mode as i32 == ONLY_4X4 as i32) || bsize as i32 == BLOCK_4X4 as i32,
                c"IMPLIES(tx_mode == ONLY_4X4, bsize == BLOCK_4X4)",
                c"upstream/aom/av1/decoder/decodeframe.c",
                1157,
                c"read_tx_size"
            );
            max_txsize_rect_lookup[bsize as usize]
        }
    }

    #[inline]
    pub(super) fn advance_cb_offsets(
        cb_offset: &mut [u16; 3],
        txb_offset: &mut [u16; 3],
        tx_size: TX_SIZE,
        plane: usize,
    ) {
        let next = (cb_offset[plane] as i32
            + tx_size_wide[tx_size as usize] * tx_size_high[tx_size as usize])
            as u16;
        cb_offset[plane] = next;
        txb_offset[plane] = (next as i32 / (TX_SIZE_W_MIN * TX_SIZE_H_MIN)) as u16;
    }

    #[inline]
    pub(super) fn mem_get_varsize_slice(src: &[u8], sz: i32) -> usize {
        match sz {
            1 => src[0] as usize,
            2 => u16::from_le_bytes([src[0], src[1]]) as usize,
            3 => (src[0] as usize) | ((src[1] as usize) << 8) | ((src[2] as usize) << 16),
            4 => u32::from_le_bytes([src[0], src[1], src[2], src[3]]) as usize,
            _ => {
                c_assert!(
                    false,
                    c"0 && \"Invalid size\"",
                    c"upstream/aom/av1/decoder/decodeframe.c",
                    2274,
                    c"mem_get_varsize"
                );
                usize::MAX
            }
        }
    }

    #[inline]
    pub(super) fn check_trailing_bits_after_symbol_coder_slice(
        buf: &[u8],
        nb_bits: u32,
        has_overflowed: bool,
    ) -> bool {
        if has_overflowed {
            return false;
        }
        let nb_bytes = (nb_bits.wrapping_add(7) >> 3) as usize;
        if nb_bytes == 0 || nb_bytes > buf.len() {
            return false;
        }
        let last_byte = buf[nb_bytes - 1];
        let pattern = (128u32 >> (nb_bits.wrapping_sub(1) & 7)) as u8;
        if (last_byte as i32 & (2 * pattern as i32 - 1)) != pattern as i32 {
            return false;
        }
        buf[nb_bytes..].iter().all(|&b| b == 0)
    }

    #[inline]
    pub(super) fn mc_border_row_spans(x: i32, b_w: i32, w: i32) -> (usize, usize, usize) {
        let mut left = if x < 0 { -x } else { 0 };
        if left > b_w {
            left = b_w;
        }
        let mut right = if x + b_w > w { x + b_w - w } else { 0 };
        if right > b_w {
            right = b_w;
        }
        let copy = b_w - left - right;
        (left as usize, copy as usize, right as usize)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn update_extend_mc_border_params(
        is_scaled: bool,
        x_step_q4: i32,
        y_step_q4: i32,
        frame_width: i32,
        frame_height: i32,
        scaled_mv: MV32,
        block: &mut PadBlock,
        subpel_x_mv: i32,
        subpel_y_mv: i32,
        do_warp: bool,
        is_intrabc: bool,
    ) -> (bool, i32, i32) {
        let mut x_pad = 0;
        let mut y_pad = 0;
        if !is_intrabc
            && !do_warp
            && (is_scaled
                || scaled_mv.col != 0
                || scaled_mv.row != 0
                || (frame_width & 0x7) != 0
                || (frame_height & 0x7) != 0)
        {
            if subpel_x_mv != 0 || x_step_q4 != SUBPEL_SHIFTS {
                block.x0 -= AOM_INTERP_EXTEND - 1;
                block.x1 += AOM_INTERP_EXTEND;
                x_pad = 1;
            }
            if subpel_y_mv != 0 || y_step_q4 != SUBPEL_SHIFTS {
                block.y0 -= AOM_INTERP_EXTEND - 1;
                block.y1 += AOM_INTERP_EXTEND;
                y_pad = 1;
            }
            if block.x0 < 0
                || block.x1 > frame_width - 1
                || block.y0 < 0
                || block.y1 > frame_height - 1
            {
                return (true, x_pad, y_pad);
            }
        }
        (false, x_pad, y_pad)
    }

    #[derive(Copy, Clone, Debug, PartialEq, Eq)]
    pub(super) struct TileDecodeWindow {
        pub(super) tile_rows_start: i32,
        pub(super) tile_rows_end: i32,
        pub(super) tile_cols_start: i32,
        pub(super) tile_cols_end: i32,
        pub(super) inv_col_order: bool,
        pub(super) inv_row_order: bool,
        pub(super) allow_update_cdf: u8,
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn compute_tile_decode_window(
        large_scale: bool,
        tile_rows: i32,
        tile_cols: i32,
        dec_tile_row: i32,
        dec_tile_col: i32,
        inv_tile_order: bool,
        disable_cdf_update: bool,
    ) -> TileDecodeWindow {
        let clamped_row = dec_tile_row.min(tile_rows);
        let single_row = dec_tile_row >= 0;
        let clamped_col = dec_tile_col.min(tile_cols);
        let single_col = dec_tile_col >= 0;
        let (
            tile_rows_start,
            tile_rows_end,
            tile_cols_start,
            tile_cols_end,
            inv_col,
            inv_row,
            allow_cdf,
        ) = if large_scale {
            let rs = if single_row { clamped_row } else { 0 };
            let re = if single_row {
                clamped_row + 1
            } else {
                tile_rows
            };
            let cs = if single_col { clamped_col } else { 0 };
            let ce = if single_col { cs + 1 } else { tile_cols };
            (
                rs,
                re,
                cs,
                ce,
                inv_tile_order && !single_col,
                inv_tile_order && !single_row,
                false,
            )
        } else {
            (
                0,
                tile_rows,
                0,
                tile_cols,
                inv_tile_order,
                inv_tile_order,
                true,
            )
        };
        TileDecodeWindow {
            tile_rows_start,
            tile_rows_end,
            tile_cols_start,
            tile_cols_end,
            inv_col_order: inv_col,
            inv_row_order: inv_row,
            allow_update_cdf: u8::from(allow_cdf && !disable_cdf_update),
        }
    }

    #[inline]
    pub(super) fn tile_window_is_empty(
        win: &TileDecodeWindow,
        tile_cols: i32,
        start_tile: i32,
        end_tile: i32,
    ) -> bool {
        win.tile_rows_end <= win.tile_rows_start
            || win.tile_cols_end <= win.tile_cols_start
            || win.tile_rows_start * tile_cols + win.tile_cols_start > end_tile
            || ((win.tile_rows_end - 1) * tile_cols + win.tile_cols_end - 1) < start_tile
    }

    #[inline]
    pub(super) fn max_row_mt_workers_for_sb_rows(sb_rows: i32) -> i32 {
        if sb_rows == 1 {
            AOM_MIN_THREADS_PER_TILE
        } else {
            AOM_MAX_THREADS_PER_TILE
        }
    }

    #[inline]
    pub(super) fn sync_write_value(
        c: i32,
        sb_cols: i32,
        nsync: i32,
        intrabc_delay: i32,
    ) -> Option<i32> {
        if c < sb_cols - 1 {
            if c % nsync == 0 {
                Some(c)
            } else {
                None
            }
        } else {
            Some(sb_cols + nsync + intrabc_delay)
        }
    }

    #[inline]
    pub(super) fn validate_frame_id_delta(
        current_frame_id: i32,
        prev_frame_id: i32,
        frame_id_length: i32,
    ) -> bool {
        let diff_frame_id = if current_frame_id > prev_frame_id {
            current_frame_id - prev_frame_id
        } else {
            (1 << frame_id_length) + current_frame_id - prev_frame_id
        };
        !(prev_frame_id == current_frame_id || diff_frame_id >= (1 << (frame_id_length - 1)))
    }

    #[inline]
    pub(super) fn invalidate_expired_ref_frame_ids(
        current_frame_id: i32,
        frame_id_length: i32,
        diff_len: i32,
        ref_frame_id: &[i32; 8],
        valid_for_referencing: &mut [i32; 8],
    ) {
        let delta = 1 << diff_len;
        if current_frame_id - delta > 0 {
            for i in 0..(REF_FRAMES as usize) {
                if ref_frame_id[i] > current_frame_id || ref_frame_id[i] < current_frame_id - delta
                {
                    valid_for_referencing[i] = 0;
                }
            }
        } else {
            let wrap = (1 << frame_id_length) + current_frame_id - delta;
            for i in 0..(REF_FRAMES as usize) {
                if ref_frame_id[i] > current_frame_id && ref_frame_id[i] < wrap {
                    valid_for_referencing[i] = 0;
                }
            }
        }
    }

    pub(super) fn read_buffer_removal_times<F: FnMut()>(
        seq_params: &SequenceHeader,
        temporal_layer_id: i32,
        spatial_layer_id: i32,
        buffer_removal_times: &mut [u32],
        rb: &mut BitCursor<'_, F>,
    ) {
        let count = (seq_params.operating_points_cnt_minus_1 + 1) as usize;
        let len = seq_params.decoder_model_info.buffer_removal_time_length;
        for op_num in 0..count {
            if seq_params.op_params[op_num].decoder_model_param_present_flag != 0 {
                let idc = seq_params.operating_point_idc[op_num];
                if idc == 0
                    || (((idc >> temporal_layer_id) & 0x1) != 0
                        && ((idc >> (spatial_layer_id + 8)) & 0x1) != 0)
                {
                    buffer_removal_times[op_num] = rb.read_unsigned_literal(len);
                } else {
                    buffer_removal_times[op_num] = 0;
                }
            } else {
                buffer_removal_times[op_num] = 0;
            }
        }
    }

    pub(super) fn read_delta_q_header<F: FnMut()>(
        delta_q_info: &mut DeltaQInfo,
        base_qindex: i32,
        allow_intrabc: bool,
        rb: &mut BitCursor<'_, F>,
    ) -> bool {
        delta_q_info.delta_q_res = 1;
        delta_q_info.delta_lf_res = 1;
        delta_q_info.delta_lf_present_flag = 0;
        delta_q_info.delta_lf_multi = 0;
        delta_q_info.delta_q_present_flag = if base_qindex > 0 { rb.read_bit() } else { 0 };
        let mut need_reset_lf = false;
        if delta_q_info.delta_q_present_flag != 0 {
            delta_q_info.delta_q_res = 1 << rb.read_literal(2);
            if !allow_intrabc {
                delta_q_info.delta_lf_present_flag = rb.read_bit();
            }
            if delta_q_info.delta_lf_present_flag != 0 {
                delta_q_info.delta_lf_res = 1 << rb.read_literal(2);
                delta_q_info.delta_lf_multi = rb.read_bit();
                need_reset_lf = true;
            }
        }
        need_reset_lf
    }

    // ---- Safe frame-header & setup orchestration (Pass 4A) ----

    #[derive(Copy, Clone)]
    pub(super) enum HeaderQuery {
        NumPlanes,
        FrameIsIntraOnly,
        FrameIsSframe,
        SuperresScaled,
        IsMinTileWidthSatisfied,
        IsCodedLossless,
        MightAllowRefFrameMvs,
        MightAllowWarpedMotion,
        RefMapNonNull(usize),
        PrimaryRefNonNull,
        RbBytesRead,
        GetQindex(i32, i32),
        UseQmatrix(i32),
        ValidRefFrameSize(MV_REFERENCE_FRAME, i32, i32),
        ValidRefFrameImgFmt(MV_REFERENCE_FRAME),
    }

    pub(super) enum HeaderCmd<'a> {
        Raise(aom_codec_err_t, &'static [u8]),
        RaiseDimLimit(i32, i32, u32),
        RaiseInvalidFgRef(i32, [i32; 7]),
        ResetFrameBuffers,
        ResetRefFrameMap,
        ShowExistingFrameSwap(usize),
        AllocErrorResilientRef(usize, u32),
        CalcSuperresSize(&'a mut i32, &'a mut i32, i32),
        ResizeContextBuffers(i32, i32),
        SetupBufferPool,
        ReadRefDims(MV_REFERENCE_FRAME, &'a mut Option<(i32, i32, i32, i32)>),
        SetFrameRefs(i32, i32),
        SetupScaleFactors(MV_REFERENCE_FRAME, i32, i32),
        SetupFrameBufRefsAndSignBias,
        TileLimits,
        CalcTileCols,
        CalcTileRows,
        ReallocAboveContexts(i32),
        SetupPastIndependence,
        ClearSegMap,
        ApplySegFeatures(
            &'a [[bool; SEG_LVL_MAX as usize]; MAX_SEGMENTS as usize],
            &'a [[i32; SEG_LVL_MAX as usize]; MAX_SEGMENTS as usize],
        ),
        CopySegFromPrev,
        CopySegToCur,
        ResetLoopFilterDelta(i32),
        CopyPrevLfDeltas,
        CopyCurLfDeltas,
        SetupSkipModeAllowed,
        ReadPrevGlobalMotion(usize, &'a mut WarpedMotionParams),
        GetShearParams(&'a mut WarpedMotionParams, &'a mut bool),
        CopyFilmGrainFromRef(usize, u16),
        CheckTrailingBits,
        FinalizeHeaderSetup(i32),
    }

    pub(super) enum CurFrameSet {
        DefaultLfDeltas,
        GlobalMotion([WarpedMotionParams; 8]),
        ResetGlobalMotion,
        FilmGrain(aom_film_grain_t),
        ShowableFrame(i32),
        FilmGrainPresent(u8),
        FrameType(FRAME_TYPE),
        BufColorMetadata {
            bit_depth: u32,
            color_primaries: aom_color_primaries_t,
            transfer_characteristics: aom_transfer_characteristics_t,
            matrix_coefficients: aom_matrix_coefficients_t,
            monochrome: u8,
            chroma_sample_position: aom_chroma_sample_position_t,
            color_range: aom_color_range_t,
            render_width: i32,
            render_height: i32,
        },
    }

    pub(super) trait HeaderOps {
        fn with_cursor<R>(
            &mut self,
            f: impl FnOnce(&mut BitCursor<'_, &mut dyn FnMut()>) -> R,
        ) -> R;
        fn with_pbi<R>(&mut self, f: impl FnOnce(&mut AV1Decoder) -> R) -> R;
        fn with_seq<R>(&self, f: impl FnOnce(&SequenceHeader) -> R) -> R;
        fn cur_frame_set(&mut self, set: CurFrameSet);
        fn query(&mut self, q: HeaderQuery) -> i32;
        fn exec(&mut self, cmd: HeaderCmd<'_>);
    }

    fn setup_segmentation_core(ops: &mut impl HeaderOps) {
        let enabled = ops.with_cursor(|c| c.read_bit() as u8);
        ops.with_pbi(|pbi| {
            let seg = &mut pbi.common.seg;
            seg.update_map = 0;
            seg.update_data = 0;
            seg.temporal_update = 0;
            seg.enabled = enabled;
        });
        if enabled == 0 {
            ops.exec(HeaderCmd::ClearSegMap);
            return;
        }
        let primary_ref = ops.with_pbi(|pbi| pbi.common.features.primary_ref_frame);
        let (update_map, temporal_update, update_data) = if primary_ref == PRIMARY_REF_NONE {
            (1u8, 0u8, 1u8)
        } else {
            ops.with_cursor(|c| {
                let um = c.read_bit() as u8;
                let tu = if um != 0 { c.read_bit() as u8 } else { 0 };
                let ud = c.read_bit() as u8;
                (um, tu, ud)
            })
        };
        ops.with_pbi(|pbi| {
            pbi.common.seg.update_map = update_map;
            pbi.common.seg.temporal_update = temporal_update;
            pbi.common.seg.update_data = update_data;
        });
        ops.exec(HeaderCmd::CopySegFromPrev); // sets last_frame_seg_map; also copies seg if !update_data
        if update_data != 0 {
            let (en, vals) = ops.with_cursor(|c| read_seg_features(c));
            ops.exec(HeaderCmd::ApplySegFeatures(&en, &vals));
        }
        ops.exec(HeaderCmd::CopySegToCur);
    }

    fn setup_loopfilter_core(ops: &mut impl HeaderOps) {
        let num_planes = ops.query(HeaderQuery::NumPlanes);
        let skip_lf = ops.with_pbi(|pbi| {
            pbi.common.features.allow_intrabc || pbi.common.features.coded_lossless
        });
        if skip_lf {
            ops.cur_frame_set(CurFrameSet::DefaultLfDeltas);
            return;
        }
        ops.exec(HeaderCmd::CopyPrevLfDeltas);
        let mut lf = ops.with_pbi(|pbi| pbi.common.lf);
        ops.with_cursor(|c| read_loopfilter_header(&mut lf, num_planes, c));
        ops.with_pbi(|pbi| pbi.common.lf = lf);
        ops.exec(HeaderCmd::CopyCurLfDeltas);
    }

    fn setup_segmentation_dequant_core(ops: &mut impl HeaderOps) {
        let bit_depth = ops.with_seq(|s| s.bit_depth);
        let max_segments = ops.with_pbi(|pbi| {
            if pbi.common.seg.enabled != 0 {
                MAX_SEGMENTS as usize
            } else {
                1
            }
        });
        for i in 0..max_segments {
            let use_qm = ops.query(HeaderQuery::UseQmatrix(i as i32)) != 0;
            ops.with_pbi(|pbi| {
                let qindex = pbi.dcb.xd.qindex[i];
                let qp = &mut pbi.common.quant_params;
                qp.y_dequant_QTX[i][0] = av1_dc_quant_QTX(qindex, qp.y_dc_delta_q, bit_depth);
                qp.y_dequant_QTX[i][1] = av1_ac_quant_QTX(qindex, 0, bit_depth);
                qp.u_dequant_QTX[i][0] = av1_dc_quant_QTX(qindex, qp.u_dc_delta_q, bit_depth);
                qp.u_dequant_QTX[i][1] = av1_ac_quant_QTX(qindex, qp.u_ac_delta_q, bit_depth);
                qp.v_dequant_QTX[i][0] = av1_dc_quant_QTX(qindex, qp.v_dc_delta_q, bit_depth);
                qp.v_dequant_QTX[i][1] = av1_ac_quant_QTX(qindex, qp.v_ac_delta_q, bit_depth);
                let qm_y = if use_qm { qp.qmatrix_level_y } else { NUM_QM_LEVELS - 1 } as usize;
                let qm_u = if use_qm { qp.qmatrix_level_u } else { NUM_QM_LEVELS - 1 } as usize;
                let qm_v = if use_qm { qp.qmatrix_level_v } else { NUM_QM_LEVELS - 1 } as usize;
                for j in 0..(TX_SIZES_ALL as usize) {
                    c_assert!(
                        !qp.giqmatrix[qm_y][AOM_PLANE_Y as usize][j].is_null()
                            || qm_y == (NUM_QM_LEVELS - 1) as usize,
                        c"quant_params->giqmatrix[qmlevel][plane][tx_size] != NULL || qmlevel == NUM_QM_LEVELS - 1",
                        c"upstream/aom/av1/decoder/decodeframe.c",
                        1860,
                        c"get_iqmatrix"
                    );
                    qp.y_iqmatrix[i][j] = qp.giqmatrix[qm_y][AOM_PLANE_Y as usize][j];
                    qp.u_iqmatrix[i][j] = qp.giqmatrix[qm_u][AOM_PLANE_U as usize][j];
                    qp.v_iqmatrix[i][j] = qp.giqmatrix[qm_v][AOM_PLANE_V as usize][j];
                }
            });
        }
    }

    fn setup_superres_core(ops: &mut impl HeaderOps, width: &mut i32, height: &mut i32) {
        ops.with_pbi(|pbi| {
            pbi.common.superres_upscaled_width = *width;
            pbi.common.superres_upscaled_height = *height;
        });
        if ops.with_seq(|s| s.enable_superres) == 0 {
            return;
        }
        let bit = ops.with_cursor(|c| c.read_bit());
        if bit != 0 {
            let denom = ops.with_cursor(|c| c.read_literal(SUPERRES_SCALE_BITS))
                + SUPERRES_SCALE_DENOMINATOR_MIN;
            ops.with_pbi(|pbi| pbi.common.superres_scale_denominator = denom as u8);
            ops.exec(HeaderCmd::CalcSuperresSize(width, height, denom));
        } else {
            ops.with_pbi(|pbi| pbi.common.superres_scale_denominator = SCALE_NUMERATOR as u8);
        }
    }

    fn resize_context_buffers_core(
        ops: &mut impl HeaderOps,
        width: i32,
        height: i32,
        frame_size_limit: u32,
    ) {
        if frame_size_limit != 0
            && (width as u64).wrapping_mul(height as u64) > frame_size_limit as u64
        {
            ops.exec(HeaderCmd::RaiseDimLimit(width, height, frame_size_limit));
        }
        ops.exec(HeaderCmd::ResizeContextBuffers(width, height));
    }

    fn setup_frame_size_core(
        ops: &mut impl HeaderOps,
        frame_size_override_flag: i32,
        frame_size_limit: u32,
    ) {
        let (max_w, max_h, bits_w, bits_h) = ops.with_seq(|s| {
            (
                s.max_frame_width,
                s.max_frame_height,
                s.num_bits_width,
                s.num_bits_height,
            )
        });
        let (mut width, mut height) = if frame_size_override_flag != 0 {
            let (w, h) = ops.with_cursor(|c| read_frame_size(c, bits_w, bits_h));
            if w > max_w || h > max_h {
                ops.exec(HeaderCmd::Raise(
                    AOM_CODEC_CORRUPT_FRAME,
                    b"Frame dimensions are larger than the maximum values\0",
                ));
            }
            (w, h)
        } else {
            (max_w, max_h)
        };
        setup_superres_core(ops, &mut width, &mut height);
        resize_context_buffers_core(ops, width, height, frame_size_limit);
        let (up_w, up_h) = ops.with_pbi(|pbi| {
            (
                pbi.common.superres_upscaled_width,
                pbi.common.superres_upscaled_height,
            )
        });
        let (rw, rh) = ops.with_cursor(|c| setup_render_size(up_w, up_h, c));
        ops.with_pbi(|pbi| {
            pbi.common.render_width = rw;
            pbi.common.render_height = rh;
        });
        ops.exec(HeaderCmd::SetupBufferPool);
    }

    fn setup_frame_size_with_refs_core(ops: &mut impl HeaderOps, frame_size_limit: u32) {
        let mut width = 0;
        let mut height = 0;
        let mut found = false;
        for i in (LAST_FRAME as i32)..=(ALTREF_FRAME as i32) {
            if ops.with_cursor(|c| c.read_bit()) != 0 {
                let mut dims = None;
                ops.exec(HeaderCmd::ReadRefDims(i as MV_REFERENCE_FRAME, &mut dims));
                let Some((w, h, rw, rh)) = dims else {
                    ops.exec(HeaderCmd::Raise(
                        AOM_CODEC_CORRUPT_FRAME,
                        b"Invalid condition: invalid reference buffer\0",
                    ));
                    unreachable!();
                };
                width = w;
                height = h;
                ops.with_pbi(|pbi| {
                    pbi.common.render_width = rw;
                    pbi.common.render_height = rh;
                });
                setup_superres_core(ops, &mut width, &mut height);
                resize_context_buffers_core(ops, width, height, frame_size_limit);
                found = true;
                break;
            }
        }
        if !found {
            let (bits_w, bits_h) = ops.with_seq(|s| (s.num_bits_width, s.num_bits_height));
            let (w, h) = ops.with_cursor(|c| read_frame_size(c, bits_w, bits_h));
            width = w;
            height = h;
            setup_superres_core(ops, &mut width, &mut height);
            resize_context_buffers_core(ops, width, height, frame_size_limit);
            let (up_w, up_h) = ops.with_pbi(|pbi| {
                (
                    pbi.common.superres_upscaled_width,
                    pbi.common.superres_upscaled_height,
                )
            });
            let (rw, rh) = ops.with_cursor(|c| setup_render_size(up_w, up_h, c));
            ops.with_pbi(|pbi| {
                pbi.common.render_width = rw;
                pbi.common.render_height = rh;
            });
        }
        if width <= 0 || height <= 0 {
            ops.exec(HeaderCmd::Raise(
                AOM_CODEC_CORRUPT_FRAME,
                b"Invalid frame size\0",
            ));
        }
        let mut has_valid_ref = false;
        for i in (LAST_FRAME as i32)..=(ALTREF_FRAME as i32) {
            if ops.query(HeaderQuery::ValidRefFrameSize(
                i as MV_REFERENCE_FRAME,
                width,
                height,
            )) != 0
            {
                has_valid_ref = true;
            }
        }
        if !has_valid_ref {
            ops.exec(HeaderCmd::Raise(
                AOM_CODEC_CORRUPT_FRAME,
                b"Referenced frame has invalid size\0",
            ));
        }
        for i in (LAST_FRAME as i32)..=(ALTREF_FRAME as i32) {
            if ops.query(HeaderQuery::ValidRefFrameImgFmt(i as MV_REFERENCE_FRAME)) == 0 {
                ops.exec(HeaderCmd::Raise(
                    AOM_CODEC_CORRUPT_FRAME,
                    b"Referenced frame has incompatible color format\0",
                ));
            }
        }
        ops.exec(HeaderCmd::SetupBufferPool);
    }

    fn read_tile_info_core(ops: &mut impl HeaderOps) {
        let mib_log2 = ops.with_seq(|s| s.mib_size_log2);
        let (width_sb, height_sb) = ops.with_pbi(|pbi| {
            let mp = &pbi.common.mi_params;
            (
                (mp.mi_cols + (1 << mib_log2) - 1) >> mib_log2,
                (mp.mi_rows + (1 << mib_log2) - 1) >> mib_log2,
            )
        });
        ops.exec(HeaderCmd::TileLimits);
        let mut tiles = ops.with_pbi(|pbi| pbi.common.tiles);
        ops.with_cursor(|c| read_tile_cols_header(&mut tiles, width_sb, c));
        ops.with_pbi(|pbi| pbi.common.tiles = tiles);
        ops.exec(HeaderCmd::CalcTileCols);
        let mut tiles = ops.with_pbi(|pbi| pbi.common.tiles);
        ops.with_cursor(|c| read_tile_rows_header(&mut tiles, height_sb, c));
        ops.with_pbi(|pbi| pbi.common.tiles = tiles);
        ops.exec(HeaderCmd::CalcTileRows);
        let tiles = ops.with_pbi(|pbi| pbi.common.tiles);
        match ops.with_cursor(|c| read_tile_context_and_size_bytes(&tiles, c)) {
            Ok((ctx_id, tile_sz)) => ops.with_pbi(|pbi| {
                pbi.context_update_tile_id = ctx_id;
                if let Some(sz) = tile_sz {
                    pbi.tile_size_bytes = sz;
                }
            }),
            Err(e) => ops.exec(HeaderCmd::Raise(e.code, e.msg)),
        }
    }

    fn read_global_motion_core(ops: &mut impl HeaderOps) {
        let allow_hp = ops.with_pbi(|pbi| pbi.common.features.allow_high_precision_mv);
        for frame in (LAST_FRAME as usize)..=(ALTREF_FRAME as usize) {
            let mut ref_params = default_warp_params;
            ops.exec(HeaderCmd::ReadPrevGlobalMotion(frame, &mut ref_params));
            let mut params =
                ops.with_cursor(|c| read_global_motion_params_core(&ref_params, c, allow_hp));
            let mut valid = false;
            ops.exec(HeaderCmd::GetShearParams(&mut params, &mut valid));
            if !valid {
                params.invalid = 1;
            }
            ops.with_pbi(|pbi| pbi.common.global_motion[frame] = params);
        }
        let gm = ops.with_pbi(|pbi| pbi.common.global_motion);
        ops.cur_frame_set(CurFrameSet::GlobalMotion(gm));
    }

    pub(super) fn read_film_grain_core(ops: &mut impl HeaderOps) {
        let seq = ops.with_seq(|s| *s);
        let (show, showable, frame_type, remapped, mut fg) = ops.with_pbi(|pbi| {
            let cm = &pbi.common;
            (
                cm.show_frame,
                cm.showable_frame,
                cm.current_frame.frame_type,
                cm.remapped_ref_idx,
                cm.film_grain_params,
            )
        });
        if seq.film_grain_params_present != 0 && (show != 0 || showable != 0) {
            let remapped_7 = [
                remapped[0],
                remapped[1],
                remapped[2],
                remapped[3],
                remapped[4],
                remapped[5],
                remapped[6],
            ];
            let res = ops.with_cursor(|c| {
                read_film_grain_params_core(&mut fg, &seq, frame_type, &remapped_7, c)
            });
            match res {
                Ok(FilmGrainReadResult::Done) => {
                    ops.with_pbi(|pbi| pbi.common.film_grain_params = fg);
                }
                Ok(FilmGrainReadResult::CopyFromRef {
                    ref_idx,
                    random_seed,
                }) => {
                    ops.exec(HeaderCmd::CopyFilmGrainFromRef(ref_idx, random_seed));
                }
                Err(FilmGrainReadError::Static(e)) => ops.exec(HeaderCmd::Raise(e.code, e.msg)),
                Err(FilmGrainReadError::InvalidRefIdx {
                    ref_idx,
                    remapped_ref_idx,
                }) => {
                    ops.exec(HeaderCmd::RaiseInvalidFgRef(ref_idx, remapped_ref_idx));
                }
            }
        } else {
            ops.with_pbi(|pbi| pbi.common.film_grain_params = zeroed_film_grain());
        }
        let fg_final = ops.with_pbi(|pbi| {
            pbi.common.film_grain_params.bit_depth = seq.bit_depth as u32;
            pbi.common.film_grain_params
        });
        ops.cur_frame_set(CurFrameSet::FilmGrain(fg_final));
    }

    fn update_ref_frame_id_core(ops: &mut impl HeaderOps) {
        ops.with_pbi(|pbi| {
            let flags = pbi.common.current_frame.refresh_frame_flags;
            let cur_id = pbi.common.current_frame_id;
            for i in 0..(REF_FRAMES as usize) {
                if ((flags >> i) & 1) != 0 {
                    pbi.common.ref_frame_id[i] = cur_id;
                    pbi.valid_for_referencing[i] = 1;
                }
            }
        });
    }

    fn read_uncompressed_header_core(ops: &mut impl HeaderOps) -> i32 {
        let seq = ops.with_seq(|s| *s);
        let ready = ops.with_pbi(|pbi| {
            pbi.sframe_info.is_s_frame = 0;
            pbi.sframe_info.is_s_frame_at_altref = 0;
            pbi.sequence_header_ready
        });
        if ready == 0 {
            ops.exec(HeaderCmd::Raise(
                AOM_CODEC_CORRUPT_FRAME,
                b"No sequence header\0",
            ));
        }

        if seq.reduced_still_picture_hdr != 0 {
            let seq_changed = ops.with_pbi(|pbi| {
                pbi.common.show_existing_frame = 0;
                pbi.common.show_frame = 1;
                pbi.common.current_frame.frame_type = KEY_FRAME as FRAME_TYPE;
                let changed = pbi.sequence_header_changed != 0;
                if changed {
                    pbi.sequence_header_changed = 0;
                    pbi.decoding_first_frame = 1;
                }
                pbi.common.features.error_resilient_mode = true;
                changed
            });
            if seq_changed {
                ops.exec(HeaderCmd::ResetFrameBuffers);
            }
        } else {
            let show_existing = ops.with_cursor(|c| c.read_bit());
            ops.with_pbi(|pbi| {
                pbi.common.show_existing_frame = show_existing;
                pbi.reset_decoder_state = 0;
            });
            if show_existing != 0 {
                if ops.with_pbi(|pbi| pbi.sequence_header_changed != 0) {
                    ops.exec(HeaderCmd::Raise(
                        AOM_CODEC_CORRUPT_FRAME,
                        b"New sequence header starts with a show_existing_frame.\0",
                    ));
                }
                let existing_idx = ops.with_cursor(|c| c.read_literal(3)) as usize;
                if ops.query(HeaderQuery::RefMapNonNull(existing_idx)) == 0 {
                    ops.exec(HeaderCmd::Raise(
                        AOM_CODEC_UNSUP_BITSTREAM,
                        b"Buffer does not contain a decoded frame\0",
                    ));
                }
                if seq.decoder_model_info_present_flag != 0
                    && seq.timing_info.equal_picture_interval == 0
                {
                    let len = seq.decoder_model_info.frame_presentation_time_length;
                    let fpt = ops.with_cursor(|c| c.read_unsigned_literal(len));
                    ops.with_pbi(|pbi| pbi.common.frame_presentation_time = fpt);
                }
                if seq.frame_id_numbers_present_flag != 0 {
                    let display_id = ops.with_cursor(|c| c.read_literal(seq.frame_id_length));
                    let mismatch = ops.with_pbi(|pbi| {
                        display_id != pbi.common.ref_frame_id[existing_idx]
                            || pbi.valid_for_referencing[existing_idx] == 0
                    });
                    if mismatch {
                        ops.exec(HeaderCmd::Raise(
                            AOM_CODEC_CORRUPT_FRAME,
                            b"Reference buffer frame ID mismatch\0",
                        ));
                    }
                }
                ops.exec(HeaderCmd::ShowExistingFrameSwap(existing_idx));
                let reset_state = ops.with_pbi(|pbi| pbi.reset_decoder_state);
                if reset_state != 0 {
                    let need_resync = ops.with_pbi(|pbi| {
                        pbi.common.current_frame.frame_type = KEY_FRAME as FRAME_TYPE;
                        pbi.common.current_frame.refresh_frame_flags = (1 << REF_FRAMES as i32) - 1;
                        pbi.common.remapped_ref_idx.fill(INVALID_IDX);
                        let nr = pbi.need_resync != 0;
                        pbi.need_resync = 0;
                        pbi.common.current_frame_id = pbi.common.ref_frame_id[existing_idx];
                        pbi.common.features.refresh_frame_context =
                            REFRESH_FRAME_CONTEXT_DISABLED as REFRESH_FRAME_CONTEXT_MODE;
                        nr
                    });
                    if need_resync {
                        ops.exec(HeaderCmd::ResetRefFrameMap);
                    }
                    update_ref_frame_id_core(ops);
                } else {
                    ops.with_pbi(|pbi| pbi.common.current_frame.refresh_frame_flags = 0);
                }
                return 0;
            }

            let frame_type = ops.with_cursor(|c| c.read_literal(2)) as FRAME_TYPE;
            let seq_changed = ops.with_pbi(|pbi| {
                pbi.common.current_frame.frame_type = frame_type;
                pbi.sequence_header_changed != 0
            });
            if seq_changed {
                if frame_type as i32 == KEY_FRAME as i32 {
                    ops.with_pbi(|pbi| {
                        pbi.sequence_header_changed = 0;
                        pbi.decoding_first_frame = 1;
                    });
                    ops.exec(HeaderCmd::ResetFrameBuffers);
                } else {
                    ops.exec(HeaderCmd::Raise(
                        AOM_CODEC_CORRUPT_FRAME,
                        b"Sequence header has changed without a keyframe.\0",
                    ));
                }
            }
            let show_frame = ops.with_cursor(|c| c.read_bit());
            ops.with_pbi(|pbi| {
                pbi.common.show_frame = show_frame;
                if show_frame == 0 {
                    pbi.is_arf_frame_present = 1;
                }
                if show_frame == 0 && frame_type as i32 == KEY_FRAME as i32 {
                    pbi.is_fwd_kf_present = 1;
                }
                if frame_type as i32 == S_FRAME as i32 {
                    pbi.sframe_info.is_s_frame = 1;
                    pbi.sframe_info.is_s_frame_at_altref = i32::from(show_frame == 0);
                }
            });
            if seq.still_picture != 0 && (frame_type as i32 != KEY_FRAME as i32 || show_frame == 0)
            {
                ops.exec(HeaderCmd::Raise(
                    AOM_CODEC_CORRUPT_FRAME,
                    b"Still pictures must be coded as shown keyframes\0",
                ));
            }
            let mut showable_frame = i32::from(frame_type as i32 != KEY_FRAME as i32);
            if show_frame != 0 {
                if seq.decoder_model_info_present_flag != 0
                    && seq.timing_info.equal_picture_interval == 0
                {
                    let len = seq.decoder_model_info.frame_presentation_time_length;
                    let fpt = ops.with_cursor(|c| c.read_unsigned_literal(len));
                    ops.with_pbi(|pbi| pbi.common.frame_presentation_time = fpt);
                }
            } else {
                showable_frame = ops.with_cursor(|c| c.read_bit());
            }
            ops.with_pbi(|pbi| pbi.common.showable_frame = showable_frame);
            ops.cur_frame_set(CurFrameSet::ShowableFrame(showable_frame));
            let is_sframe = ops.query(HeaderQuery::FrameIsSframe) != 0;
            let err_res = is_sframe
                || (frame_type as i32 == KEY_FRAME as i32 && show_frame != 0)
                || ops.with_cursor(|c| c.read_bit()) != 0;
            ops.with_pbi(|pbi| pbi.common.features.error_resilient_mode = err_res);
        }

        let (frame_type, show_frame) =
            ops.with_pbi(|pbi| (pbi.common.current_frame.frame_type, pbi.common.show_frame));
        if frame_type as i32 == KEY_FRAME as i32 && show_frame != 0 {
            ops.with_pbi(|pbi| pbi.valid_for_referencing = [0; 8]);
        }
        let (disable_cdf, allow_sct, force_int_mv) = ops.with_cursor(|c| {
            let d = c.read_bit() != 0;
            let sct = if seq.force_screen_content_tools == 2 {
                c.read_bit() != 0
            } else {
                seq.force_screen_content_tools != 0
            };
            let fim = if sct {
                if seq.force_integer_mv == 2 {
                    c.read_bit() != 0
                } else {
                    seq.force_integer_mv != 0
                }
            } else {
                false
            };
            (d, sct, fim)
        });
        ops.with_pbi(|pbi| {
            pbi.common.features.disable_cdf_update = disable_cdf;
            pbi.common.features.allow_screen_content_tools = allow_sct;
            pbi.common.features.cur_frame_force_integer_mv = force_int_mv;
            pbi.common.features.allow_intrabc = false;
            pbi.common.features.primary_ref_frame = PRIMARY_REF_NONE;
        });

        let mut frame_size_override_flag = 0;
        if seq.reduced_still_picture_hdr == 0 {
            if seq.frame_id_numbers_present_flag != 0 {
                let id_len = seq.frame_id_length;
                let diff_len = seq.delta_frame_id_length;
                let (have_prev, prev_id) = ops.with_pbi(|pbi| {
                    let hp = pbi.decoding_first_frame == 0
                        && !(frame_type as i32 == KEY_FRAME as i32 && show_frame != 0);
                    (hp, if hp { pbi.common.current_frame_id } else { 0 })
                });
                let cur_id = ops.with_cursor(|c| c.read_literal(id_len));
                ops.with_pbi(|pbi| pbi.common.current_frame_id = cur_id);
                if have_prev && !validate_frame_id_delta(cur_id, prev_id, id_len) {
                    ops.exec(HeaderCmd::Raise(
                        AOM_CODEC_CORRUPT_FRAME,
                        b"Invalid value of current_frame_id\0",
                    ));
                }
                ops.with_pbi(|pbi| {
                    invalidate_expired_ref_frame_ids(
                        cur_id,
                        id_len,
                        diff_len,
                        &pbi.common.ref_frame_id,
                        &mut pbi.valid_for_referencing,
                    );
                });
            }
            let is_sframe = ops.query(HeaderQuery::FrameIsSframe) != 0;
            frame_size_override_flag = if is_sframe {
                1
            } else {
                ops.with_cursor(|c| c.read_bit())
            };
            let order_hint = ops
                .with_cursor(|c| c.read_literal(seq.order_hint_info.order_hint_bits_minus_1 + 1))
                as u32;
            ops.with_pbi(|pbi| {
                pbi.common.current_frame.order_hint = order_hint;
                if seq.order_hint_info.enable_order_hint != 0 {
                    pbi.common.current_frame.frame_number = order_hint;
                }
            });
            let err_res = ops.with_pbi(|pbi| pbi.common.features.error_resilient_mode);
            if !err_res && ops.query(HeaderQuery::FrameIsIntraOnly) == 0 {
                let prf = ops.with_cursor(|c| c.read_literal(PRIMARY_REF_BITS));
                ops.with_pbi(|pbi| pbi.common.features.primary_ref_frame = prf);
            }
        }

        if seq.decoder_model_info_present_flag != 0 {
            let brt_present = ops.with_cursor(|c| c.read_bit() != 0);
            ops.with_pbi(|pbi| pbi.buffer_removal_time_present = brt_present);
            if brt_present {
                let (tid, sid, mut brt) = ops.with_pbi(|pbi| {
                    (
                        pbi.common.temporal_layer_id,
                        pbi.common.spatial_layer_id,
                        pbi.common.buffer_removal_times,
                    )
                });
                ops.with_cursor(|c| read_buffer_removal_times(&seq, tid, sid, &mut brt, c));
                ops.with_pbi(|pbi| pbi.common.buffer_removal_times = brt);
            }
        }

        let need_resync = ops.with_pbi(|pbi| pbi.need_resync);
        if frame_type as i32 == KEY_FRAME as i32 {
            let rff = if show_frame == 0 {
                ops.with_cursor(|c| c.read_literal(REF_FRAMES as i32))
            } else {
                (1 << REF_FRAMES as i32) - 1
            };
            ops.with_pbi(|pbi| {
                pbi.common.current_frame.refresh_frame_flags = rff;
                pbi.common.remapped_ref_idx.fill(INVALID_IDX);
                pbi.need_resync = 0;
            });
            if need_resync != 0 {
                ops.exec(HeaderCmd::ResetRefFrameMap);
            }
        } else if frame_type as i32 == INTRA_ONLY_FRAME as i32 {
            let rff = ops.with_cursor(|c| c.read_literal(REF_FRAMES as i32));
            ops.with_pbi(|pbi| pbi.common.current_frame.refresh_frame_flags = rff);
            if rff == 0xff {
                ops.exec(HeaderCmd::Raise(
                    AOM_CODEC_UNSUP_BITSTREAM,
                    b"Intra only frames cannot have refresh flags 0xFF\0",
                ));
            }
            if need_resync != 0 {
                ops.with_pbi(|pbi| pbi.need_resync = 0);
                ops.exec(HeaderCmd::ResetRefFrameMap);
            }
        } else if need_resync != 1 {
            let is_sframe = ops.query(HeaderQuery::FrameIsSframe) != 0;
            let rff = if is_sframe {
                0xff
            } else {
                ops.with_cursor(|c| c.read_literal(REF_FRAMES as i32))
            };
            ops.with_pbi(|pbi| pbi.common.current_frame.refresh_frame_flags = rff);
        }

        let (err_res, rff) = ops.with_pbi(|pbi| {
            (
                pbi.common.features.error_resilient_mode,
                pbi.common.current_frame.refresh_frame_flags,
            )
        });
        if (ops.query(HeaderQuery::FrameIsIntraOnly) == 0 || rff != 0xff)
            && err_res
            && seq.order_hint_info.enable_order_hint != 0
        {
            for ref_idx in 0..(REF_FRAMES as usize) {
                let order_hint = ops.with_cursor(|c| {
                    c.read_literal(seq.order_hint_info.order_hint_bits_minus_1 + 1)
                }) as u32;
                ops.exec(HeaderCmd::AllocErrorResilientRef(ref_idx, order_hint));
            }
        }

        let frame_size_limit = ops.with_pbi(|pbi| pbi.frame_size_limit);
        if frame_type as i32 == KEY_FRAME as i32 {
            setup_frame_size_core(ops, frame_size_override_flag, frame_size_limit);
            if allow_sct && ops.query(HeaderQuery::SuperresScaled) == 0 {
                let intrabc = ops.with_cursor(|c| c.read_bit() != 0);
                ops.with_pbi(|pbi| pbi.common.features.allow_intrabc = intrabc);
            }
            ops.with_pbi(|pbi| {
                pbi.common.features.allow_ref_frame_mvs = false;
                pbi.common.prev_frame = ::core::ptr::null_mut();
            });
        } else {
            ops.with_pbi(|pbi| pbi.common.features.allow_ref_frame_mvs = false);
            if frame_type as i32 == INTRA_ONLY_FRAME as i32 {
                ops.cur_frame_set(CurFrameSet::FilmGrainPresent(seq.film_grain_params_present));
                setup_frame_size_core(ops, frame_size_override_flag, frame_size_limit);
                if allow_sct && ops.query(HeaderQuery::SuperresScaled) == 0 {
                    let intrabc = ops.with_cursor(|c| c.read_bit() != 0);
                    ops.with_pbi(|pbi| pbi.common.features.allow_intrabc = intrabc);
                }
            } else if ops.with_pbi(|pbi| pbi.need_resync != 1) {
                let short_sig = if seq.order_hint_info.enable_order_hint != 0 {
                    ops.with_cursor(|c| c.read_bit() != 0)
                } else {
                    false
                };
                if short_sig {
                    let (lst_ref, gld_ref) = ops.with_cursor(|c| {
                        (
                            c.read_literal(REF_FRAMES_LOG2),
                            c.read_literal(REF_FRAMES_LOG2),
                        )
                    });
                    if ops.query(HeaderQuery::RefMapNonNull(lst_ref as usize)) == 0
                        || ops.query(HeaderQuery::RefMapNonNull(gld_ref as usize)) == 0
                    {
                        ops.exec(HeaderCmd::Raise(
                            AOM_CODEC_CORRUPT_FRAME,
                            b"Inter frame requests nonexistent reference\0",
                        ));
                    }
                    ops.exec(HeaderCmd::SetFrameRefs(lst_ref, gld_ref));
                }
                for i in 0..(INTER_REFS_PER_FRAME as usize) {
                    let ref_0 = if !short_sig {
                        let r_idx = ops.with_cursor(|c| c.read_literal(REF_FRAMES_LOG2));
                        if ops.query(HeaderQuery::RefMapNonNull(r_idx as usize)) == 0 {
                            ops.exec(HeaderCmd::Raise(
                                AOM_CODEC_CORRUPT_FRAME,
                                b"Inter frame requests nonexistent reference\0",
                            ));
                        }
                        ops.with_pbi(|pbi| pbi.common.remapped_ref_idx[i] = r_idx);
                        r_idx as usize
                    } else {
                        ops.with_pbi(|pbi| pbi.common.remapped_ref_idx[i] as usize)
                    };
                    if ops.with_pbi(|pbi| pbi.valid_for_referencing[ref_0] == 0) {
                        ops.exec(HeaderCmd::Raise(
                            AOM_CODEC_CORRUPT_FRAME,
                            b"Reference frame not valid for referencing\0",
                        ));
                    }
                    ops.with_pbi(|pbi| pbi.common.ref_frame_sign_bias[LAST_FRAME as usize + i] = 0);
                    if seq.frame_id_numbers_present_flag != 0 {
                        let id_len = seq.frame_id_length;
                        let delta_m1 =
                            ops.with_cursor(|c| c.read_literal(seq.delta_frame_id_length));
                        let mismatch = ops.with_pbi(|pbi| {
                            let ref_id = (pbi.common.current_frame_id - (delta_m1 + 1)
                                + (1 << id_len))
                                % (1 << id_len);
                            ref_id != pbi.common.ref_frame_id[ref_0]
                        });
                        if mismatch {
                            ops.exec(HeaderCmd::Raise(
                                AOM_CODEC_CORRUPT_FRAME,
                                b"Reference buffer frame ID mismatch\0",
                            ));
                        }
                    }
                }
                if !err_res && frame_size_override_flag != 0 {
                    setup_frame_size_with_refs_core(ops, frame_size_limit);
                } else {
                    setup_frame_size_core(ops, frame_size_override_flag, frame_size_limit);
                }
                let (hp, filt, sw_mm) = ops.with_cursor(|c| {
                    let hp = if force_int_mv {
                        false
                    } else {
                        c.read_bit() != 0
                    };
                    let filt = read_frame_interp_filter(c);
                    let sw = c.read_bit() != 0;
                    (hp, filt, sw)
                });
                ops.with_pbi(|pbi| {
                    pbi.common.features.allow_high_precision_mv = hp;
                    pbi.common.features.interp_filter = filt;
                    pbi.common.features.switchable_motion_mode = sw_mm;
                });
            }
            let primary_ok = ops.query(HeaderQuery::PrimaryRefNonNull) != 0;
            if ops.with_pbi(|pbi| pbi.common.features.primary_ref_frame != PRIMARY_REF_NONE)
                && !primary_ok
            {
                ops.exec(HeaderCmd::Raise(
                    AOM_CODEC_CORRUPT_FRAME,
                    b"Reference frame containing this frame's initial frame context is unavailable.\0",
                ));
            }
            if frame_type as i32 != INTRA_ONLY_FRAME as i32
                && ops.with_pbi(|pbi| pbi.need_resync != 1)
            {
                let allow_ref_mvs = ops.query(HeaderQuery::MightAllowRefFrameMvs) != 0
                    && ops.with_cursor(|c| c.read_bit() != 0);
                let (w, h) = ops.with_pbi(|pbi| {
                    pbi.common.features.allow_ref_frame_mvs = allow_ref_mvs;
                    (pbi.common.width, pbi.common.height)
                });
                for i in (LAST_FRAME as i32)..=(ALTREF_FRAME as i32) {
                    ops.exec(HeaderCmd::SetupScaleFactors(i as MV_REFERENCE_FRAME, w, h));
                }
            }
        }

        ops.exec(HeaderCmd::SetupFrameBufRefsAndSignBias);
        ops.cur_frame_set(CurFrameSet::FrameType(frame_type));
        update_ref_frame_id_core(ops);
        let refresh_ctx = if seq.reduced_still_picture_hdr == 0 && !disable_cdf {
            if ops.with_cursor(|c| c.read_bit()) != 0 {
                REFRESH_FRAME_CONTEXT_DISABLED as REFRESH_FRAME_CONTEXT_MODE
            } else {
                REFRESH_FRAME_CONTEXT_BACKWARD as REFRESH_FRAME_CONTEXT_MODE
            }
        } else {
            REFRESH_FRAME_CONTEXT_DISABLED as REFRESH_FRAME_CONTEXT_MODE
        };
        let (rw, rh, need_resync_now, allow_intrabc) = ops.with_pbi(|pbi| {
            pbi.common.features.refresh_frame_context = refresh_ctx;
            (
                pbi.common.render_width,
                pbi.common.render_height,
                pbi.need_resync,
                pbi.common.features.allow_intrabc,
            )
        });
        ops.cur_frame_set(CurFrameSet::BufColorMetadata {
            bit_depth: seq.bit_depth as u32,
            color_primaries: seq.color_primaries,
            transfer_characteristics: seq.transfer_characteristics,
            matrix_coefficients: seq.matrix_coefficients,
            monochrome: seq.monochrome,
            chroma_sample_position: seq.chroma_sample_position,
            color_range: seq.color_range as aom_color_range_t,
            render_width: rw,
            render_height: rh,
        });
        if need_resync_now != 0 {
            ops.exec(HeaderCmd::Raise(
                AOM_CODEC_CORRUPT_FRAME,
                b"Keyframe / intra-only frame required to reset decoder state\0",
            ));
        }
        if allow_intrabc {
            ops.with_pbi(|pbi| {
                pbi.common.lf.filter_level = [0, 0];
                pbi.common.cdef_info.cdef_bits = 0;
                pbi.common.cdef_info.cdef_strengths[0] = 0;
                pbi.common.cdef_info.nb_cdef_strengths = 1;
                pbi.common.cdef_info.cdef_uv_strengths[0] = 0;
                for r in &mut pbi.common.rst_info {
                    r.frame_restoration_type = RESTORE_NONE;
                }
            });
        }
        read_tile_info_core(ops);
        if ops.query(HeaderQuery::IsMinTileWidthSatisfied) == 0 {
            ops.exec(HeaderCmd::Raise(
                AOM_CODEC_CORRUPT_FRAME,
                b"Minimum tile width requirement not satisfied\0",
            ));
        }
        let num_planes = ops.query(HeaderQuery::NumPlanes);
        let mut qp = ops.with_pbi(|pbi| pbi.common.quant_params);
        ops.with_cursor(|c| {
            setup_quantization(&mut qp, num_planes, seq.separate_uv_delta_q != 0, c);
        });
        let (primary_ref, need_above_realloc) = ops.with_pbi(|pbi| {
            pbi.common.quant_params = qp;
            pbi.dcb.xd.bd = seq.bit_depth as i32;
            let ac = &pbi.common.above_contexts;
            let realloc = ac.num_planes < num_planes
                || ac.num_mi_cols < pbi.common.mi_params.mi_cols
                || ac.num_tile_rows < pbi.common.tiles.rows;
            (pbi.common.features.primary_ref_frame, realloc)
        });
        if need_above_realloc {
            ops.exec(HeaderCmd::ReallocAboveContexts(num_planes));
        }
        if primary_ref == PRIMARY_REF_NONE {
            ops.exec(HeaderCmd::SetupPastIndependence);
        }
        setup_segmentation_core(ops);
        let base_qindex = ops.with_pbi(|pbi| pbi.common.quant_params.base_qindex);
        let mut dqi = ops.with_pbi(|pbi| pbi.common.delta_q_info);
        let need_reset_lf =
            ops.with_cursor(|c| read_delta_q_header(&mut dqi, base_qindex, allow_intrabc, c));
        ops.with_pbi(|pbi| {
            pbi.common.delta_q_info = dqi;
            if dqi.delta_q_present_flag != 0 {
                pbi.dcb.xd.current_base_qindex = base_qindex;
            }
            pbi.dcb.xd.cur_frame_force_integer_mv = i32::from(force_int_mv);
        });
        if dqi.delta_q_present_flag != 0 && need_reset_lf {
            ops.exec(HeaderCmd::ResetLoopFilterDelta(num_planes));
        }
        for i in 0..MAX_SEGMENTS {
            let qindex = ops.query(HeaderQuery::GetQindex(i, base_qindex));
            ops.with_pbi(|pbi| {
                let qp = &pbi.common.quant_params;
                pbi.dcb.xd.lossless[i as usize] = i32::from(
                    qindex == 0
                        && qp.y_dc_delta_q == 0
                        && qp.u_dc_delta_q == 0
                        && qp.u_ac_delta_q == 0
                        && qp.v_dc_delta_q == 0
                        && qp.v_ac_delta_q == 0,
                );
                pbi.dcb.xd.qindex[i as usize] = qindex;
            });
        }
        let coded_lossless = ops.query(HeaderQuery::IsCodedLossless) != 0;
        let all_lossless = coded_lossless && ops.query(HeaderQuery::SuperresScaled) == 0;
        ops.with_pbi(|pbi| {
            pbi.common.features.coded_lossless = coded_lossless;
            pbi.common.features.all_lossless = all_lossless;
        });
        setup_segmentation_dequant_core(ops);
        ops.with_pbi(|pbi| {
            if coded_lossless {
                pbi.common.lf.filter_level = [0, 0];
            }
            if coded_lossless || seq.enable_cdef == 0 {
                pbi.common.cdef_info.cdef_bits = 0;
                pbi.common.cdef_info.cdef_strengths[0] = 0;
                pbi.common.cdef_info.cdef_uv_strengths[0] = 0;
            }
            if all_lossless || seq.enable_restoration == 0 {
                for r in &mut pbi.common.rst_info {
                    r.frame_restoration_type = RESTORE_NONE;
                }
            }
        });
        setup_loopfilter_core(ops);
        if !coded_lossless && seq.enable_cdef != 0 {
            let mut cdef_info = ops.with_pbi(|pbi| pbi.common.cdef_info);
            ops.with_cursor(|c| setup_cdef(&mut cdef_info, num_planes, allow_intrabc, c));
            ops.with_pbi(|pbi| pbi.common.cdef_info = cdef_info);
        }
        if !all_lossless && seq.enable_restoration != 0 {
            let mut rst_info = ops.with_pbi(|pbi| pbi.common.rst_info);
            ops.with_cursor(|c| {
                decode_restoration_mode(
                    &mut rst_info,
                    num_planes,
                    all_lossless,
                    allow_intrabc,
                    seq.sb_size,
                    seq.subsampling_x,
                    seq.subsampling_y,
                    c,
                );
            });
            ops.with_pbi(|pbi| pbi.common.rst_info = rst_info);
        }
        let intra_only = ops.query(HeaderQuery::FrameIsIntraOnly) != 0;
        let (tx_mode, ref_mode) = ops.with_cursor(|c| {
            (
                read_tx_mode(c, coded_lossless),
                read_frame_reference_mode(intra_only, c),
            )
        });
        ops.with_pbi(|pbi| {
            pbi.common.features.tx_mode = tx_mode;
            pbi.common.current_frame.reference_mode = ref_mode;
        });
        ops.exec(HeaderCmd::SetupSkipModeAllowed);
        let skip_allowed =
            ops.with_pbi(|pbi| pbi.common.current_frame.skip_mode_info.skip_mode_allowed);
        let skip_flag = if skip_allowed != 0 {
            ops.with_cursor(|c| c.read_bit())
        } else {
            0
        };
        let allow_warped = ops.query(HeaderQuery::MightAllowWarpedMotion) != 0
            && ops.with_cursor(|c| c.read_bit() != 0);
        let reduced_tx = ops.with_cursor(|c| c.read_bit() != 0);
        let allow_ref_mvs = ops.with_pbi(|pbi| {
            pbi.common.current_frame.skip_mode_info.skip_mode_flag = skip_flag;
            pbi.common.features.allow_warped_motion = allow_warped;
            pbi.common.features.reduced_tx_set_used = reduced_tx;
            pbi.common.features.allow_ref_frame_mvs
        });
        if allow_ref_mvs && ops.query(HeaderQuery::MightAllowRefFrameMvs) == 0 {
            ops.exec(HeaderCmd::Raise(
                AOM_CODEC_CORRUPT_FRAME,
                b"Frame wrongly requests reference frame MVs\0",
            ));
        }
        if !intra_only {
            read_global_motion_core(ops);
        }
        ops.cur_frame_set(CurFrameSet::FilmGrainPresent(seq.film_grain_params_present));
        read_film_grain_core(ops);
        let (ext_debug, large_scale, tiles) = ops.with_pbi(|pbi| {
            (
                pbi.ext_tile_debug,
                pbi.common.tiles.large_scale,
                pbi.common.tiles,
            )
        });
        if ext_debug != 0 && large_scale != 0 {
            if let Some((col_sz, tile_sz)) = ops.with_cursor(|c| read_ext_tile_info_core(&tiles, c))
            {
                ops.with_pbi(|pbi| {
                    pbi.tile_col_size_bytes = col_sz;
                    pbi.tile_size_bytes = tile_sz;
                });
            }
            ops.with_pbi(|pbi| {
                pbi.common.tiles.single_tile_decoding = compute_single_tile_decoding_mode(
                    pbi.common.tiles.large_scale,
                    pbi.common.features.coded_lossless,
                    pbi.common.features.all_lossless,
                    &pbi.common.lf,
                    &pbi.common.cdef_info,
                    &pbi.common.rst_info,
                );
            });
        }
        0
    }

    pub(super) fn decode_frame_headers_and_setup_core(
        ops: &mut impl HeaderOps,
        trailing_bits_present: i32,
    ) -> u32 {
        let num_planes = ops.query(HeaderQuery::NumPlanes);
        ops.with_pbi(|pbi| {
            for i in (LAST_FRAME as usize)..=(ALTREF_FRAME as usize) {
                pbi.common.global_motion[i] = default_warp_params;
            }
        });
        ops.cur_frame_set(CurFrameSet::ResetGlobalMotion);
        read_uncompressed_header_core(ops);
        if trailing_bits_present != 0 {
            ops.exec(HeaderCmd::CheckTrailingBits);
        }
        ops.with_pbi(|pbi| {
            if pbi.common.tiles.single_tile_decoding == 0
                && (pbi.dec_tile_row >= 0 || pbi.dec_tile_col >= 0)
            {
                pbi.dec_tile_row = -1;
                pbi.dec_tile_col = -1;
            }
        });
        let uncomp_hdr_size = ops.query(HeaderQuery::RbBytesRead) as u32;
        ops.exec(HeaderCmd::FinalizeHeaderSetup(num_planes));
        uncomp_hdr_size
    }

    // ---- Safe tile-buffer parsing, tile-group orchestration & post-filter dispatch (Pass 4B) ----

    pub(super) enum TileBufError {
        Static(&'static [u8]),
        RowOffset(i32, i32),
    }

    #[derive(Copy, Clone)]
    pub(super) enum FrameQuery {
        NumPlanes,
        SuperresScaled,
        UniformTileSize,
        SbRowsInTile(i32),
    }

    #[derive(Copy, Clone)]
    pub(super) enum AllocOp {
        RestorationBuffers,
        MainMcTmpBuf,
        TileData(i32, bool),
        SegMask,
        MtInit,
        TileMtQueue {
            tile_cols: i32,
            tile_rows: i32,
            win: TileDecodeWindow,
            start_tile: i32,
            end_tile: i32,
        },
        RowMtSync(i32, i32),
        CbBuf,
        RowMtFrameInit {
            win: TileDecodeWindow,
            start_tile: i32,
            end_tile: i32,
            max_sb_rows: i32,
        },
        CdefBuffers,
    }

    #[derive(Copy, Clone)]
    pub(super) enum FrameCmd {
        RaiseCorrupt(&'static [u8]),
        RaiseColOob(i32),
        RaiseRowOffset(i32, i32),
        DecodeSingleTileSt {
            row: i32,
            col: i32,
            tile_idx: i32,
            allow_update_cdf: u8,
        },
        InitTileInfo(i32, i32),
        RunWorkers {
            row_mt: bool,
            num_workers: i32,
        },
        NeutralGreyChroma,
        LoopFilter(i32),
        SaveLrBoundary(i32),
        RunCdef,
        RunSuperres,
        RunLoopRestoration(i32),
        RefreshFrameContextBackward,
        CopyFrameContextToCur,
        MaybeIncFrameNumber,
        SetResultEndFromReader(i32),
        SetResultEndOffset(usize),
        SetResultEndNull,
    }

    pub(super) trait FrameOps {
        fn packet(&self) -> &[u8];
        fn with_pbi<R>(&mut self, f: impl FnOnce(&mut AV1Decoder) -> R) -> R;
        fn set_tile_buffer(&mut self, row: i32, col: i32, off: usize, size: usize);
        fn copy_tile_buffer(&mut self, dst_row: i32, src_row: i32, col: i32);
        fn query(&mut self, q: FrameQuery) -> i32;
        fn alloc(&mut self, op: AllocOp);
        fn exec(&mut self, cmd: FrameCmd);
    }

    fn raise_tile_buf_err(ops: &mut impl FrameOps, err: TileBufError) {
        match err {
            TileBufError::Static(msg) => ops.exec(FrameCmd::RaiseCorrupt(msg)),
            TileBufError::RowOffset(r, off) => ops.exec(FrameCmd::RaiseRowOffset(r, off)),
        }
    }

    fn parse_ls_tile_buffer_core(
        ops: &mut impl FrameOps,
        pos: &mut usize,
        col_end: usize,
        tile_size_bytes: i32,
        col: i32,
        row: i32,
        tile_copy_mode: bool,
    ) -> Result<(), TileBufError> {
        let tsb = tile_size_bytes as usize;
        if tsb == 0 || *pos + tsb > col_end {
            return Err(TileBufError::Static(
                b"Truncated packet or corrupt tile length\0",
            ));
        }
        let mut size = mem_get_varsize_slice(&ops.packet()[*pos..*pos + tsb], tile_size_bytes);
        let mut copy_row = None;
        if tile_copy_mode && (size >> (tile_size_bytes * 8 - 1)) == 1 {
            let offset = ((size >> ((tile_size_bytes - 1) * 8)) & 0x7f) as i32;
            if offset > row {
                return Err(TileBufError::RowOffset(row, offset));
            }
            copy_row = Some(row - offset);
            size = 0;
        } else {
            size = size.wrapping_add(AV1_MIN_TILE_SIZE_BYTES as usize);
        }
        *pos += tsb;
        if size > col_end - *pos {
            return Err(TileBufError::Static(
                b"Truncated packet or corrupt tile size\0",
            ));
        }
        if let Some(src_row) = copy_row {
            ops.copy_tile_buffer(row, src_row, col);
        } else {
            ops.set_tile_buffer(row, col, *pos, size);
        }
        *pos += size;
        Ok(())
    }

    fn parse_ls_tile_buffers_core(ops: &mut impl FrameOps) -> Option<usize> {
        let (tile_cols, tile_rows, dec_row, dec_col, col_sz_bytes, tile_sz_bytes) =
            ops.with_pbi(|pbi| {
                (
                    pbi.common.tiles.cols,
                    pbi.common.tiles.rows,
                    pbi.dec_tile_row,
                    pbi.dec_tile_col,
                    pbi.tile_col_size_bytes,
                    pbi.tile_size_bytes,
                )
            });
        let pkt_len = ops.packet().len();
        if tile_cols * tile_rows <= 1 {
            ops.set_tile_buffer(0, 0, 0, pkt_len);
            return None;
        }
        let win =
            compute_tile_decode_window(true, tile_rows, tile_cols, dec_row, dec_col, false, false);
        let tile_copy_mode_val = ops.query(FrameQuery::UniformTileSize);
        if tile_copy_mode_val < 0 {
            ops.exec(FrameCmd::RaiseCorrupt(
                b"Not all the tiles in the tile list have the same size.\0",
            ));
        }
        let tile_copy_mode = tile_copy_mode_val != 0;
        let mut tile_col_end = [0usize; 64];
        let mut pos = 0usize;
        let csb = col_sz_bytes as usize;
        for c in 0..tile_cols {
            let is_last = c == tile_cols - 1;
            let col_sz = if !is_last {
                if pos + csb > pkt_len {
                    ops.exec(FrameCmd::RaiseCorrupt(
                        b"Not enough data to read tile_col_size\0",
                    ));
                }
                let sz = mem_get_varsize_slice(&ops.packet()[pos..pos + csb], col_sz_bytes);
                pos += csb;
                if sz > pkt_len - pos {
                    ops.exec(FrameCmd::RaiseColOob(c));
                }
                tile_col_end[c as usize] = pos + sz;
                sz
            } else {
                tile_col_end[c as usize] = pkt_len;
                pkt_len - pos
            };
            pos += col_sz;
        }
        pos = 0;
        for c in win.tile_cols_start..win.tile_cols_end {
            let is_last = c == tile_cols - 1;
            if c > 0 {
                pos = tile_col_end[(c - 1) as usize];
            }
            if !is_last {
                pos += csb;
            }
            let r_end = if is_last {
                tile_rows
            } else {
                win.tile_rows_end
            };
            for r in 0..r_end {
                if let Err(e) = parse_ls_tile_buffer_core(
                    ops,
                    &mut pos,
                    tile_col_end[c as usize],
                    tile_sz_bytes,
                    c,
                    r,
                    tile_copy_mode,
                ) {
                    raise_tile_buf_err(ops, e);
                }
            }
        }
        if win.tile_cols_end != tile_cols {
            let c = tile_cols - 1;
            pos = tile_col_end[(c - 1) as usize];
            for r in 0..tile_rows {
                if let Err(e) = parse_ls_tile_buffer_core(
                    ops,
                    &mut pos,
                    tile_col_end[c as usize],
                    tile_sz_bytes,
                    c,
                    r,
                    tile_copy_mode,
                ) {
                    raise_tile_buf_err(ops, e);
                }
            }
        }
        Some(pos)
    }

    fn parse_tile_buffers_core(ops: &mut impl FrameOps, start_tile: i32, end_tile: i32) {
        let (tile_cols, tile_rows, tile_size_bytes) = ops.with_pbi(|pbi| {
            (
                pbi.common.tiles.cols,
                pbi.common.tiles.rows,
                pbi.tile_size_bytes,
            )
        });
        let pkt_len = ops.packet().len();
        let tsb = tile_size_bytes as usize;
        let mut pos = 0usize;
        let mut tc = 0;
        for r in 0..tile_rows {
            for c in 0..tile_cols {
                if tc >= start_tile && tc <= end_tile {
                    if pos >= pkt_len {
                        ops.exec(FrameCmd::RaiseCorrupt(
                            b"Data ended before all tiles were read.\0",
                        ));
                    }
                    let size = if tc != end_tile {
                        if tsb == 0 || pos + tsb > pkt_len {
                            ops.exec(FrameCmd::RaiseCorrupt(
                                b"Not enough data to read tile size\0",
                            ));
                        }
                        let sz =
                            mem_get_varsize_slice(&ops.packet()[pos..pos + tsb], tile_size_bytes)
                                .wrapping_add(AV1_MIN_TILE_SIZE_BYTES as usize);
                        pos += tsb;
                        if sz > pkt_len - pos {
                            ops.exec(FrameCmd::RaiseCorrupt(
                                b"Truncated packet or corrupt tile size\0",
                            ));
                        }
                        sz
                    } else {
                        pkt_len - pos
                    };
                    ops.set_tile_buffer(r, c, pos, size);
                    pos += size;
                }
                tc += 1;
            }
        }
    }

    fn finish_tile_end(
        ops: &mut impl FrameOps,
        large_scale: bool,
        n_tiles: i32,
        end_tile: i32,
        raw_end: Option<usize>,
    ) {
        if large_scale {
            if n_tiles == 1 {
                ops.exec(FrameCmd::SetResultEndFromReader(0));
            } else if let Some(off) = raw_end {
                ops.exec(FrameCmd::SetResultEndOffset(off));
            } else {
                ops.exec(FrameCmd::SetResultEndNull);
            }
        } else {
            ops.exec(FrameCmd::SetResultEndFromReader(end_tile));
        }
    }

    fn decode_tiles_st_core(ops: &mut impl FrameOps, start_tile: i32, end_tile: i32) {
        let (
            tile_cols,
            tile_rows,
            large_scale,
            dec_row,
            dec_col,
            inv_order,
            disable_cdf,
            ext_dbg,
            coded_sz,
        ) = ops.with_pbi(|pbi| {
            (
                pbi.common.tiles.cols,
                pbi.common.tiles.rows,
                pbi.common.tiles.large_scale != 0,
                pbi.dec_tile_row,
                pbi.dec_tile_col,
                pbi.inv_tile_order != 0,
                pbi.common.features.disable_cdf_update,
                pbi.ext_tile_debug,
                pbi.coded_tile_data_size as usize,
            )
        });
        let n_tiles = tile_cols * tile_rows;
        let win = compute_tile_decode_window(
            large_scale,
            tile_rows,
            tile_cols,
            dec_row,
            dec_col,
            inv_order,
            disable_cdf,
        );
        if tile_window_is_empty(&win, tile_cols, start_tile, end_tile) {
            ops.exec(FrameCmd::SetResultEndOffset(0));
            return;
        }
        c_assert!(
            tile_rows <= 64,
            c"tile_rows <= MAX_TILE_ROWS",
            c"upstream/aom/av1/decoder/decodeframe.c",
            2895,
            c"decode_tiles"
        );
        c_assert!(
            tile_cols <= 64,
            c"tile_cols <= MAX_TILE_COLS",
            c"upstream/aom/av1/decoder/decodeframe.c",
            2896,
            c"decode_tiles"
        );
        let raw_end = if large_scale && ext_dbg == 0 {
            c_assert!(
                dec_row >= 0 && dec_col >= 0,
                c"pbi->dec_tile_row >= 0 && pbi->dec_tile_col >= 0",
                c"upstream/aom/av1/decoder/decodeframe.c",
                2438,
                c"get_ls_single_tile_buffer"
            );
            ops.set_tile_buffer(dec_row, dec_col, 0, coded_sz);
            Some(coded_sz)
        } else if large_scale && ext_dbg != 0 {
            parse_ls_tile_buffers_core(ops)
        } else {
            parse_tile_buffers_core(ops, start_tile, end_tile);
            None
        };
        ops.alloc(AllocOp::TileData(n_tiles, false));
        ops.alloc(AllocOp::SegMask);
        ops.with_pbi(|pbi| {
            pbi.td.dcb = pbi.dcb;
            pbi.td.dcb.corrupted = 0;
            pbi.td.dcb.mc_buf = pbi.td.mc_buf;
            pbi.td.dcb.xd.tmp_conv_dst = pbi.td.tmp_conv_dst;
            pbi.td.dcb.xd.tmp_obmc_bufs = pbi.td.tmp_obmc_bufs;
        });
        for tile_row in win.tile_rows_start..win.tile_rows_end {
            let row = if win.inv_row_order {
                tile_rows - 1 - tile_row
            } else {
                tile_row
            };
            for tile_col in win.tile_cols_start..win.tile_cols_end {
                let col = if win.inv_col_order {
                    tile_cols - 1 - tile_col
                } else {
                    tile_col
                };
                let tile_idx = row * tile_cols + col;
                if tile_idx < start_tile || tile_idx > end_tile {
                    continue;
                }
                ops.exec(FrameCmd::DecodeSingleTileSt {
                    row,
                    col,
                    tile_idx,
                    allow_update_cdf: win.allow_update_cdf,
                });
            }
        }
        finish_tile_end(ops, large_scale, n_tiles, end_tile, raw_end);
    }

    fn decode_tiles_mt_core(ops: &mut impl FrameOps, start_tile: i32, end_tile: i32, row_mt: bool) {
        let (
            tile_cols,
            tile_rows,
            large_scale,
            dec_row,
            dec_col,
            disable_cdf,
            max_threads,
            ext_dbg,
        ) = ops.with_pbi(|pbi| {
            (
                pbi.common.tiles.cols,
                pbi.common.tiles.rows,
                pbi.common.tiles.large_scale != 0,
                pbi.dec_tile_row,
                pbi.dec_tile_col,
                pbi.common.features.disable_cdf_update,
                pbi.max_threads,
                pbi.ext_tile_debug,
            )
        });
        let n_tiles = tile_cols * tile_rows;
        let win = compute_tile_decode_window(
            large_scale,
            tile_rows,
            tile_cols,
            dec_row,
            dec_col,
            false,
            disable_cdf,
        );
        let tile_count_tg = end_tile - start_tile + 1;
        let tile_workers = max_threads.min(tile_count_tg);
        if tile_window_is_empty(&win, tile_cols, start_tile, end_tile) {
            ops.exec(FrameCmd::SetResultEndOffset(0));
            return;
        }
        c_assert!(
            tile_rows <= 64
                && tile_cols <= 64
                && tile_count_tg > 0
                && (if row_mt { max_threads } else { tile_workers }) > 0
                && start_tile <= end_tile
                && start_tile >= 0
                && end_tile < n_tiles,
            c"valid tile_mt bounds",
            c"upstream/aom/av1/decoder/decodeframe.c",
            if row_mt { 3881 } else { 3697 },
            if row_mt {
                c"decode_tiles_row_mt"
            } else {
                c"decode_tiles_mt"
            }
        );
        ops.alloc(AllocOp::MtInit);
        let raw_end = if large_scale {
            c_assert!(
                ext_dbg == 1,
                c"pbi->ext_tile_debug == 1",
                c"upstream/aom/av1/decoder/decodeframe.c",
                if row_mt { 3889 } else { 3703 },
                if row_mt {
                    c"decode_tiles_row_mt"
                } else {
                    c"decode_tiles_mt"
                }
            );
            parse_ls_tile_buffers_core(ops)
        } else {
            parse_tile_buffers_core(ops, start_tile, end_tile);
            None
        };
        ops.alloc(AllocOp::TileData(n_tiles, row_mt));
        ops.alloc(AllocOp::SegMask);
        let mut max_sb_rows = 0;
        let mut row_mt_workers = 0;
        for row in 0..tile_rows {
            for col in 0..tile_cols {
                ops.exec(FrameCmd::InitTileInfo(row, col));
                if row_mt {
                    let sb_rows = ops.query(FrameQuery::SbRowsInTile(row * tile_cols + col));
                    max_sb_rows = max_sb_rows.max(sb_rows);
                    row_mt_workers += max_row_mt_workers_for_sb_rows(sb_rows);
                }
            }
        }
        let num_workers = if row_mt {
            ops.alloc(AllocOp::RowMtSync(n_tiles, max_sb_rows));
            row_mt_workers.min(max_threads)
        } else {
            tile_workers
        };
        ops.alloc(AllocOp::TileMtQueue {
            tile_cols,
            tile_rows,
            win,
            start_tile,
            end_tile,
        });
        if row_mt {
            ops.alloc(AllocOp::CbBuf);
            ops.alloc(AllocOp::RowMtFrameInit {
                win,
                start_tile,
                end_tile,
                max_sb_rows,
            });
        }
        ops.exec(FrameCmd::RunWorkers {
            row_mt,
            num_workers,
        });
        if ops.with_pbi(|pbi| pbi.dcb.corrupted != 0) {
            ops.exec(FrameCmd::RaiseCorrupt(b"Failed to decode tile data\0"));
        }
        finish_tile_end(ops, large_scale, n_tiles, end_tile, raw_end);
    }

    pub(super) fn decode_tg_tiles_and_wrapup_core(
        ops: &mut impl FrameOps,
        start_tile: i32,
        end_tile: i32,
        initialize_flag: i32,
    ) {
        let tile_count_tg = end_tile - start_tile + 1;
        ops.with_pbi(|pbi| pbi.dcb.xd.error_info = pbi.common.error);
        if initialize_flag != 0 {
            let need_rst = ops.with_pbi(|pbi| {
                pbi.common.rst_info[0].frame_restoration_type as u32 != RESTORE_NONE as u32
                    || pbi.common.rst_info[1].frame_restoration_type as u32 != RESTORE_NONE as u32
                    || pbi.common.rst_info[2].frame_restoration_type as u32 != RESTORE_NONE as u32
            });
            if need_rst {
                ops.alloc(AllocOp::RestorationBuffers);
            }
            ops.alloc(AllocOp::MainMcTmpBuf);
        }
        let num_planes = ops.query(FrameQuery::NumPlanes);
        let (max_threads, row_mt, ls_single, total_tiles) = ops.with_pbi(|pbi| {
            (
                pbi.max_threads,
                pbi.row_mt,
                pbi.common.tiles.large_scale != 0 && pbi.ext_tile_debug == 0,
                pbi.common.tiles.rows * pbi.common.tiles.cols,
            )
        });
        if max_threads > 1 && !ls_single && row_mt != 0 {
            decode_tiles_mt_core(ops, start_tile, end_tile, true);
        } else if max_threads > 1 && tile_count_tg > 1 && !ls_single {
            decode_tiles_mt_core(ops, start_tile, end_tile, false);
        } else {
            decode_tiles_st_core(ops, start_tile, end_tile);
        }
        if num_planes < 3 {
            ops.exec(FrameCmd::NeutralGreyChroma);
        }
        if end_tile != total_tiles - 1 {
            return;
        }
        ops.alloc(AllocOp::CdefBuffers);
        let (allow_intrabc, single_tile_dec, lf0, lf1, do_cdef, do_lr, all_lossless) = ops
            .with_pbi(|pbi| {
                let cm = &pbi.common;
                let do_cdef = pbi.skip_loop_filter == 0
                    && !cm.features.coded_lossless
                    && (cm.cdef_info.cdef_bits != 0
                        || cm.cdef_info.cdef_strengths[0] != 0
                        || cm.cdef_info.cdef_uv_strengths[0] != 0);
                let do_lr = cm.rst_info[0].frame_restoration_type as u32 != RESTORE_NONE as u32
                    || cm.rst_info[1].frame_restoration_type as u32 != RESTORE_NONE as u32
                    || cm.rst_info[2].frame_restoration_type as u32 != RESTORE_NONE as u32;
                (
                    cm.features.allow_intrabc,
                    cm.tiles.single_tile_decoding,
                    cm.lf.filter_level[0],
                    cm.lf.filter_level[1],
                    do_cdef,
                    do_lr,
                    cm.features.all_lossless,
                )
            });
        if !allow_intrabc && single_tile_dec == 0 {
            if lf0 != 0 || lf1 != 0 {
                ops.exec(FrameCmd::LoopFilter(num_planes));
            }
            let do_superres = ops.query(FrameQuery::SuperresScaled) != 0;
            let optimized_lr = i32::from(!do_cdef && !do_superres);
            if optimized_lr == 0 {
                if do_lr {
                    ops.exec(FrameCmd::SaveLrBoundary(0));
                }
                if do_cdef {
                    ops.exec(FrameCmd::RunCdef);
                }
                if do_superres {
                    c_assert!(
                        !all_lossless,
                        c"!cm->features.all_lossless",
                        c"upstream/aom/av1/decoder/decodeframe.c",
                        5253,
                        c"superres_post_decode"
                    );
                    ops.exec(FrameCmd::RunSuperres);
                }
                if do_lr {
                    ops.exec(FrameCmd::SaveLrBoundary(1));
                    ops.exec(FrameCmd::RunLoopRestoration(optimized_lr));
                }
            } else if do_lr {
                ops.exec(FrameCmd::RunLoopRestoration(optimized_lr));
            }
        }
        let (corrupted, refresh_ctx, ctx_tile_id, alloc_tiles, large_scale) = ops.with_pbi(|pbi| {
            (
                pbi.dcb.corrupted,
                pbi.common.features.refresh_frame_context,
                pbi.context_update_tile_id,
                pbi.allocated_tiles,
                pbi.common.tiles.large_scale,
            )
        });
        if corrupted == 0 {
            if refresh_ctx as i32 == REFRESH_FRAME_CONTEXT_BACKWARD as i32 {
                c_assert!(
                    ctx_tile_id < alloc_tiles,
                    c"pbi->context_update_tile_id < pbi->allocated_tiles",
                    c"upstream/aom/av1/decoder/decodeframe.c",
                    5490,
                    c"av1_decode_tg_tiles_and_wrapup"
                );
                ops.exec(FrameCmd::RefreshFrameContextBackward);
            }
        } else {
            ops.exec(FrameCmd::RaiseCorrupt(
                b"Decode failed. Frame data is corrupted.\0",
            ));
        }
        if large_scale == 0 {
            ops.exec(FrameCmd::CopyFrameContextToCur);
        }
        ops.exec(FrameCmd::MaybeIncFrameNumber);
    }

    // ---- Safe MC border fill, subpel planning, inter prediction, OBMC, partition & tile workers (Pass 4C) ----

    #[inline]
    pub(super) fn fill_mc_border_row<T: Copy>(
        ref_row: &[T],
        dst_row: &mut [::core::mem::MaybeUninit<T>],
        x: i32,
        left: usize,
        copy: usize,
        right: usize,
    ) {
        let first = ref_row[0];
        for slot in &mut dst_row[..left] {
            slot.write(first);
        }
        if copy != 0 {
            let src_start = (x + left as i32) as usize;
            for (dst, &src) in dst_row[left..left + copy]
                .iter_mut()
                .zip(&ref_row[src_start..src_start + copy])
            {
                dst.write(src);
            }
        }
        if right != 0 {
            let last = ref_row[ref_row.len() - 1];
            for slot in &mut dst_row[left + copy..left + copy + right] {
                slot.write(last);
            }
        }
    }

    #[inline]
    pub(super) fn fill_neutral_grey_row_u16(dst: &mut [::core::mem::MaybeUninit<u16>], val: u16) {
        for slot in dst {
            slot.write(val);
        }
    }

    #[inline]
    pub(super) fn fill_neutral_grey_row_u8(dst: &mut [::core::mem::MaybeUninit<u8>]) {
        for slot in dst {
            slot.write(1 << 7);
        }
    }

    #[derive(Copy, Clone)]
    pub(super) struct SubpelExtendPlan {
        pub(super) subpel: SubpelParams,
        pub(super) block: PadBlock,
        pub(super) orig_x0: i32,
        pub(super) orig_y0: i32,
        pub(super) need_extend: bool,
        pub(super) x_pad: i32,
        pub(super) y_pad: i32,
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn plan_subpel_and_extend(
        is_scaled: bool,
        x_step_q4: i32,
        y_step_q4: i32,
        scaled_pos_x: i32,
        scaled_pos_y: i32,
        scaled_mv_in: mv32,
        unscaled_mv_q4: MV,
        pix_col: i32,
        pix_row: i32,
        bw: i32,
        bh: i32,
        ssx: i32,
        ssy: i32,
        ref_w: i32,
        ref_h: i32,
        is_warp: bool,
        is_intrabc: bool,
    ) -> SubpelExtendPlan {
        let mut subpel = SubpelParams {
            xs: 0,
            ys: 0,
            subpel_x: 0,
            subpel_y: 0,
            pos_x: 0,
            pos_y: 0,
        };
        let mut block = PadBlock {
            x0: 0,
            x1: 0,
            y0: 0,
            y1: 0,
        };
        let (scaled_mv, subpel_x_mv, subpel_y_mv) = if is_scaled {
            let top = -(((AOM_BORDER_IN_PIXELS >> ssy) - AOM_INTERP_EXTEND) << SCALE_SUBPEL_BITS);
            let left = -(((AOM_BORDER_IN_PIXELS >> ssx) - AOM_INTERP_EXTEND) << SCALE_SUBPEL_BITS);
            let bottom = (ref_h + AOM_INTERP_EXTEND) << SCALE_SUBPEL_BITS;
            let right = (ref_w + AOM_INTERP_EXTEND) << SCALE_SUBPEL_BITS;
            let pos_y = clamp(scaled_pos_y + SCALE_EXTRA_OFF, top, bottom);
            let pos_x = clamp(scaled_pos_x + SCALE_EXTRA_OFF, left, right);
            subpel.subpel_x = pos_x & SCALE_SUBPEL_MASK;
            subpel.subpel_y = pos_y & SCALE_SUBPEL_MASK;
            subpel.xs = x_step_q4;
            subpel.ys = y_step_q4;
            block.x0 = pos_x >> SCALE_SUBPEL_BITS;
            block.y0 = pos_y >> SCALE_SUBPEL_BITS;
            block.x1 = ((pos_x + (bw - 1) * x_step_q4) >> SCALE_SUBPEL_BITS) + 1;
            block.y1 = ((pos_y + (bh - 1) * y_step_q4) >> SCALE_SUBPEL_BITS) + 1;
            let smv = mv32 {
                row: scaled_mv_in.row + SCALE_EXTRA_OFF,
                col: scaled_mv_in.col + SCALE_EXTRA_OFF,
            };
            (
                smv,
                smv.col & SCALE_SUBPEL_MASK,
                smv.row & SCALE_SUBPEL_MASK,
            )
        } else {
            subpel.xs = SCALE_SUBPEL_SHIFTS;
            subpel.ys = SCALE_SUBPEL_SHIFTS;
            subpel.subpel_x = (unscaled_mv_q4.col as i32 & SUBPEL_MASK) << SCALE_EXTRA_BITS;
            subpel.subpel_y = (unscaled_mv_q4.row as i32 & SUBPEL_MASK) << SCALE_EXTRA_BITS;
            let pos_x = (pix_col << SUBPEL_BITS) + unscaled_mv_q4.col as i32;
            let pos_y = (pix_row << SUBPEL_BITS) + unscaled_mv_q4.row as i32;
            block.x0 = pos_x >> SUBPEL_BITS;
            block.y0 = pos_y >> SUBPEL_BITS;
            block.x1 = block.x0 + bw;
            block.y1 = block.y0 + bh;
            let smv = mv32 {
                row: unscaled_mv_q4.row as i32,
                col: unscaled_mv_q4.col as i32,
            };
            (smv, smv.col & SUBPEL_MASK, smv.row & SUBPEL_MASK)
        };
        let (orig_x0, orig_y0) = (block.x0, block.y0);
        let (need_extend, x_pad, y_pad) = update_extend_mc_border_params(
            is_scaled,
            x_step_q4,
            y_step_q4,
            ref_w,
            ref_h,
            scaled_mv,
            &mut block,
            subpel_x_mv,
            subpel_y_mv,
            is_warp,
            is_intrabc,
        );
        SubpelExtendPlan {
            subpel,
            block,
            orig_x0,
            orig_y0,
            need_extend,
            x_pad,
            y_pad,
        }
    }

    #[derive(Copy, Clone)]
    pub(super) enum PredQuery {
        NumPlanes,
        IsSub8x8Inter {
            plane: i32,
            bsize: BLOCK_SIZE,
            is_intrabc: i32,
            build_for_obmc: i32,
        },
        SkipU4x4Obmc {
            bsize: BLOCK_SIZE,
            plane: i32,
            dir: i32,
        },
    }

    #[derive(Copy, Clone)]
    pub(super) struct ScaledMvInfo {
        pub(super) is_scaled: bool,
        pub(super) x_step_q4: i32,
        pub(super) y_step_q4: i32,
        pub(super) spx: i32,
        pub(super) spy: i32,
        pub(super) smv: mv32,
        pub(super) umv: MV,
        pub(super) pix_col: i32,
        pub(super) pix_row: i32,
        pub(super) bw: i32,
        pub(super) bh: i32,
        pub(super) ssx: i32,
        pub(super) ssy: i32,
        pub(super) pre_w: i32,
        pub(super) pre_h: i32,
        pub(super) is_warp: bool,
        pub(super) is_intrabc: bool,
    }

    impl Default for ScaledMvInfo {
        fn default() -> Self {
            Self {
                is_scaled: false,
                x_step_q4: 0,
                y_step_q4: 0,
                spx: 0,
                spy: 0,
                smv: mv32 { row: 0, col: 0 },
                umv: MV { row: 0, col: 0 },
                pix_col: 0,
                pix_row: 0,
                bw: 0,
                bh: 0,
                ssx: 0,
                ssy: 0,
                pre_w: 0,
                pre_h: 0,
                is_warp: false,
                is_intrabc: false,
            }
        }
    }

    pub(super) enum PredCmd<'a> {
        PrepSub8x8 {
            plane: i32,
            row: i32,
            col: i32,
            b4_w: i32,
            b4_h: i32,
            pre_x: i32,
            pre_y: i32,
            use_intrabc: i32,
            out_mv: &'a mut MV,
        },
        Prep8x8Plus {
            plane: i32,
            mi: &'a MB_MODE_INFO,
            ref_idx: i32,
            is_compound: i32,
            is_intrabc: i32,
            build_for_obmc: i32,
            bw: i32,
            bh: i32,
            pre_x: i32,
            pre_y: i32,
            out_mv: &'a mut MV,
        },
        ScaleAndClampMv(&'a MV, i32, i32, &'a mut ScaledMvInfo),
        ExtendMcBorder {
            ref_0: i32,
            b_w: i32,
            b_h: i32,
            x0: i32,
            y0: i32,
            left: usize,
            copy: usize,
            right: usize,
            row_off: i32,
        },
        RunMakeInterPred {
            plane: i32,
            dst_xy: (i32, i32),
            ref_0: i32,
            extended: bool,
            block_x0: i32,
            block_y0: i32,
            b_w: i32,
            pad_off: isize,
            subpel: &'a mut SubpelParams,
        },
        BuildInterIntra(i32, BLOCK_SIZE),
        SetupPrePlanes(i32, MV_REFERENCE_FRAME, i32, i32, i32),
        ObmcSetupBufs,
        ObmcForeach(bool, i32, &'a mut i32),
        ObmcFinish(BLOCK_SIZE, i32),
    }

    pub(super) trait PredOps {
        fn xd_subsampling(&self, plane: i32) -> (i32, i32);
        fn xd_mi_pos(&self) -> (i32, i32);
        fn xd_is_chroma_ref(&self) -> bool;
        fn xd_plane_dims(&self, plane: i32) -> (i32, i32);
        fn xd_obmc_avail(&self) -> (bool, bool);
        fn xd_obmc_begin_above(&mut self) -> (i32, i32, i32);
        fn xd_obmc_end_above(&mut self, far: i32, h: i32, ph: i32);
        fn xd_obmc_begin_left(&mut self) -> (i32, i32, i32);
        fn xd_obmc_end_left(&mut self, far: i32, w: i32, pw: i32);
        fn with_mbmi<R>(&mut self, f: impl FnOnce(&MB_MODE_INFO) -> R) -> R;
        fn query(&mut self, q: PredQuery) -> i32;
        fn exec(&mut self, cmd: PredCmd<'_>);
    }

    fn build_one_inter_predictor_core(
        ops: &mut impl PredOps,
        plane: i32,
        dst_xy: (i32, i32),
        src_mv: &MV,
        mi_x: i32,
        mi_y: i32,
        ref_0: i32,
    ) {
        let mut s = ScaledMvInfo::default();
        ops.exec(PredCmd::ScaleAndClampMv(src_mv, mi_x, mi_y, &mut s));
        let mut plan = plan_subpel_and_extend(
            s.is_scaled,
            s.x_step_q4,
            s.y_step_q4,
            s.spx,
            s.spy,
            s.smv,
            s.umv,
            s.pix_col,
            s.pix_row,
            s.bw,
            s.bh,
            s.ssx,
            s.ssy,
            s.pre_w,
            s.pre_h,
            s.is_warp,
            s.is_intrabc,
        );
        let b_w = plan.block.x1 - plan.block.x0;
        let pad_off = if plan.need_extend {
            let b_h = plan.block.y1 - plan.block.y0;
            let (x0, y0) = (plan.block.x0, plan.block.y0);
            let (left, copy, right) = mc_border_row_spans(x0, b_w, s.pre_w);
            let row_off = if y0 >= s.pre_h {
                s.pre_h - 1
            } else if y0 > 0 {
                y0
            } else {
                0
            };
            ops.exec(PredCmd::ExtendMcBorder {
                ref_0,
                b_w,
                b_h,
                x0,
                y0,
                left,
                copy,
                right,
                row_off,
            });
            (plan.y_pad * (AOM_INTERP_EXTEND - 1) * b_w + plan.x_pad * (AOM_INTERP_EXTEND - 1))
                as isize
        } else {
            0
        };
        ops.exec(PredCmd::RunMakeInterPred {
            plane,
            dst_xy,
            ref_0,
            extended: plan.need_extend,
            block_x0: plan.orig_x0,
            block_y0: plan.orig_y0,
            b_w,
            pad_off,
            subpel: &mut plan.subpel,
        });
    }

    pub(super) fn build_inter_predictors_sub8x8_core(
        ops: &mut impl PredOps,
        plane: i32,
        mi: &MB_MODE_INFO,
        mi_x: i32,
        mi_y: i32,
    ) {
        let bsize = mi.bsize;
        let (ss_x, ss_y) = ops.xd_subsampling(plane);
        let b4_w = block_size_wide[bsize as usize] as i32 >> ss_x;
        let b4_h = block_size_high[bsize as usize] as i32 >> ss_y;
        let plane_bsize = get_plane_block_size(bsize, ss_x, ss_y);
        let b8_w = block_size_wide[plane_bsize as usize] as i32;
        let b8_h = block_size_high[plane_bsize as usize] as i32;
        c_assert!(
            !mbmi_has_second_ref(mi),
            c"!is_compound",
            c"upstream/aom/av1/common/reconinter_template.inc",
            108,
            c"build_inter_predictors_sub8x8"
        );
        c_assert!(
            !mbmi_is_intrabc(mi),
            c"!is_intrabc_block(mi)",
            c"upstream/aom/av1/common/reconinter_template.inc",
            109,
            c"build_inter_predictors_sub8x8"
        );
        let row_start = if block_size_high[bsize as usize] == 4 && ss_y != 0 {
            -1
        } else {
            0
        };
        let col_start = if block_size_wide[bsize as usize] == 4 && ss_x != 0 {
            -1
        } else {
            0
        };
        let pre_x = (mi_x + MI_SIZE * col_start) >> ss_x;
        let pre_y = (mi_y + MI_SIZE * row_start) >> ss_y;
        let use_intrabc = mi.use_intrabc() as i32;
        let mut row = row_start;
        let mut y = 0;
        while y < b8_h {
            let mut col = col_start;
            let mut x = 0;
            while x < b8_w {
                let mut mv = MV { row: 0, col: 0 };
                ops.exec(PredCmd::PrepSub8x8 {
                    plane,
                    row,
                    col,
                    b4_w,
                    b4_h,
                    pre_x: pre_x + x,
                    pre_y: pre_y + y,
                    use_intrabc,
                    out_mv: &mut mv,
                });
                build_one_inter_predictor_core(ops, plane, (x, y), &mv, mi_x + x, mi_y + y, 0);
                col += 1;
                x += b4_w;
            }
            row += 1;
            y += b4_h;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn build_inter_predictors_8x8_and_bigger_core(
        ops: &mut impl PredOps,
        plane: i32,
        mi: &MB_MODE_INFO,
        build_for_obmc: i32,
        bw: i32,
        bh: i32,
        mi_x: i32,
        mi_y: i32,
    ) {
        let is_compound = i32::from(mbmi_has_second_ref(mi));
        let is_intrabc = i32::from(mbmi_is_intrabc(mi));
        c_assert!(
            is_intrabc == 0 || is_compound == 0,
            c"IMPLIES(is_intrabc, !is_compound)",
            c"upstream/aom/av1/common/reconinter_template.inc",
            175,
            c"build_inter_predictors_8x8_and_bigger"
        );
        let bsize = mi.bsize;
        let (ss_x, ss_y) = ops.xd_subsampling(plane);
        let row_start = if block_size_high[bsize as usize] == 4 && ss_y != 0 && build_for_obmc == 0
        {
            -1
        } else {
            0
        };
        let col_start = if block_size_wide[bsize as usize] == 4 && ss_x != 0 && build_for_obmc == 0
        {
            -1
        } else {
            0
        };
        let pre_x = (mi_x + MI_SIZE * col_start) >> ss_x;
        let pre_y = (mi_y + MI_SIZE * row_start) >> ss_y;
        for ref_idx in 0..(1 + is_compound) {
            let mut mv = MV { row: 0, col: 0 };
            ops.exec(PredCmd::Prep8x8Plus {
                plane,
                mi,
                ref_idx,
                is_compound,
                is_intrabc,
                build_for_obmc,
                bw,
                bh,
                pre_x,
                pre_y,
                out_mv: &mut mv,
            });
            build_one_inter_predictor_core(ops, plane, (0, 0), &mv, mi_x, mi_y, ref_idx);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn dec_build_inter_predictors_core(
        ops: &mut impl PredOps,
        plane: i32,
        mi: &MB_MODE_INFO,
        build_for_obmc: i32,
        bw: i32,
        bh: i32,
        mi_x: i32,
        mi_y: i32,
    ) {
        let is_intrabc = i32::from(mbmi_is_intrabc(mi));
        if ops.query(PredQuery::IsSub8x8Inter {
            plane,
            bsize: mi.bsize,
            is_intrabc,
            build_for_obmc,
        }) != 0
        {
            c_assert!(
                bw < 8 || bh < 8,
                c"bw < 8 || bh < 8",
                c"upstream/aom/av1/common/reconinter_template.inc",
                249,
                c"build_inter_predictors"
            );
            build_inter_predictors_sub8x8_core(ops, plane, mi, mi_x, mi_y);
        } else {
            build_inter_predictors_8x8_and_bigger_core(
                ops,
                plane,
                mi,
                build_for_obmc,
                bw,
                bh,
                mi_x,
                mi_y,
            );
        }
    }

    pub(super) fn obmc_pred_planes_core(
        ops: &mut impl PredOps,
        backup_mbmi: &MB_MODE_INFO,
        num_planes: i32,
        op_mi_size: u8,
        rel_mi_row: i32,
        rel_mi_col: i32,
        is_left: bool,
    ) {
        let bsize = ops.with_mbmi(|m| m.bsize);
        let (mi_row, mi_col) = ops.xd_mi_pos();
        let (mi_x, mi_y) = if is_left {
            (
                mi_col << MI_SIZE_LOG2,
                (mi_row + rel_mi_row) << MI_SIZE_LOG2,
            )
        } else {
            (
                (mi_col + rel_mi_col) << MI_SIZE_LOG2,
                mi_row << MI_SIZE_LOG2,
            )
        };
        let dir = i32::from(is_left);
        for j in 0..num_planes {
            let (ss_x, ss_y) = ops.xd_subsampling(j);
            let (bw, bh) = if is_left {
                (
                    clamp(
                        block_size_wide[bsize as usize] as i32 >> (ss_x + 1),
                        4,
                        block_size_wide[BLOCK_64X64 as usize] as i32 >> (ss_x + 1),
                    ),
                    ((op_mi_size as i32) << MI_SIZE_LOG2) >> ss_y,
                )
            } else {
                (
                    (op_mi_size as i32 * MI_SIZE) >> ss_x,
                    clamp(
                        block_size_high[bsize as usize] as i32 >> (ss_y + 1),
                        4,
                        block_size_high[BLOCK_64X64 as usize] as i32 >> (ss_y + 1),
                    ),
                )
            };
            if ops.query(PredQuery::SkipU4x4Obmc {
                bsize,
                plane: j,
                dir,
            }) == 0
            {
                dec_build_inter_predictors_core(ops, j, backup_mbmi, 1, bw, bh, mi_x, mi_y);
            }
        }
    }

    pub(super) fn predict_inter_block_core(ops: &mut impl PredOps, bsize: BLOCK_SIZE) {
        let num_planes = ops.query(PredQuery::NumPlanes);
        let (mi_row, mi_col) = ops.xd_mi_pos();
        let is_chroma_ref = ops.xd_is_chroma_ref();
        let mbmi = ops.with_mbmi(|m| *m);
        let has_second = i32::from(mbmi_has_second_ref(&mbmi));
        for ref_0 in 0..(1 + has_second) {
            let frame = mbmi.ref_frame[ref_0 as usize];
            if (frame as i32) < LAST_FRAME as i32 {
                c_assert!(
                    mbmi_is_intrabc(&mbmi),
                    c"is_intrabc_block(mbmi)",
                    c"upstream/aom/av1/decoder/decodeframe.c",
                    863,
                    c"predict_inter_block"
                );
                c_assert!(
                    frame as i32 == INTRA_FRAME as i32,
                    c"frame == INTRA_FRAME",
                    c"upstream/aom/av1/decoder/decodeframe.c",
                    864,
                    c"predict_inter_block"
                );
                c_assert!(
                    ref_0 == 0,
                    c"ref == 0",
                    c"upstream/aom/av1/decoder/decodeframe.c",
                    865,
                    c"predict_inter_block"
                );
            } else {
                ops.exec(PredCmd::SetupPrePlanes(
                    ref_0, frame, mi_row, mi_col, num_planes,
                ));
            }
        }
        for plane in 0..num_planes {
            if plane != 0 && !is_chroma_ref {
                break;
            }
            let (pw, ph) = ops.xd_plane_dims(plane);
            dec_build_inter_predictors_core(
                ops,
                plane,
                &mbmi,
                0,
                pw,
                ph,
                mi_col * MI_SIZE,
                mi_row * MI_SIZE,
            );
            if i32::from(mbmi.ref_frame[0]) > INTRA_FRAME
                && i32::from(mbmi.ref_frame[1]) == INTRA_FRAME
                && is_interintra_allowed_bsize(mbmi.bsize) != 0
                && is_interintra_allowed_mode(mbmi.mode) != 0
                && interintra_allowed_ref(&mbmi.ref_frame)
            {
                ops.exec(PredCmd::BuildInterIntra(plane, bsize));
            }
        }
        if mbmi.motion_mode as i32 == OBMC_CAUSAL as i32 {
            ops.exec(PredCmd::ObmcSetupBufs);
            let (up_avail, left_avail) = ops.xd_obmc_avail();
            if up_avail {
                let (h, ph, mut far) = ops.xd_obmc_begin_above();
                let max_nb = max_neighbor_obmc[mi_size_wide_log2[bsize as usize] as usize];
                ops.exec(PredCmd::ObmcForeach(false, max_nb, &mut far));
                ops.xd_obmc_end_above(far, h, ph);
            }
            if left_avail {
                let (w, pw, mut far) = ops.xd_obmc_begin_left();
                let max_nb = max_neighbor_obmc[mi_size_high_log2[bsize as usize] as usize];
                ops.exec(PredCmd::ObmcForeach(true, max_nb, &mut far));
                ops.xd_obmc_end_left(far, w, pw);
            }
            ops.exec(PredCmd::ObmcFinish(bsize, num_planes));
        }
    }

    #[derive(Copy, Clone)]
    pub(super) struct TileFrameInfo {
        pub(super) num_planes: i32,
        pub(super) mi_rows: i32,
        pub(super) mi_cols: i32,
        pub(super) tile_cols: i32,
        pub(super) large_scale: bool,
        pub(super) disable_cdf_update: bool,
        pub(super) tx_mode: TX_MODE,
        pub(super) delta_q_present: bool,
        pub(super) sb_size: BLOCK_SIZE,
        pub(super) mib_size: i32,
        pub(super) mib_size_log2: i32,
        pub(super) bit_depth: aom_bit_depth_t,
        pub(super) subsampling_x: i32,
        pub(super) subsampling_y: i32,
        pub(super) y_dc_delta_q: i32,
        pub(super) u_dc_delta_q: i32,
        pub(super) u_ac_delta_q: i32,
        pub(super) v_dc_delta_q: i32,
        pub(super) v_ac_delta_q: i32,
        pub(super) rst_types: [RestorationType; 3],
    }

    #[derive(Copy, Clone)]
    pub(super) enum TileQuery {
        MaxBlockWide(BLOCK_SIZE, i32),
        MaxBlockHigh(BLOCK_SIZE, i32),
        GetTxSize(i32),
        GetVartxMaxTxSize(BLOCK_SIZE, i32),
        GetTxSizeContext,
        TxfmPartitionContext(i32, i32, BLOCK_SIZE, TX_SIZE),
        PartitionPlaneContext(i32, i32, BLOCK_SIZE),
        GetPartition(i32, i32, BLOCK_SIZE),
        GetQindex(i32, i32),
        ReaderHasOverflowed,
        CheckTrailingBits,
        ReadCurrentEob(i32),
        StoreCflRequired,
        RowMtExit,
        SbColsInTile(i32),
        DequeueTileJob,
    }

    #[derive(Copy, Clone, Default)]
    pub(super) struct RowMtState {
        pub(super) started: i32,
        pub(super) to_dec: i32,
        pub(super) exit: i32,
        pub(super) parsed: i32,
        pub(super) rs: i32,
        pub(super) re: i32,
        pub(super) cs: i32,
        pub(super) ce: i32,
        pub(super) st: i32,
        pub(super) et: i32,
    }

    pub(super) fn init_macroblockd_planes(
        xd: &mut MACROBLOCKD,
        num_planes: usize,
        qp: &CommonQuantParams,
    ) {
        for i in 0..num_planes {
            let src_iq = if xd.plane[i].plane_type as i32 == PLANE_TYPE_Y as i32 {
                xd.plane[i].seg_dequant_QTX = qp.y_dequant_QTX;
                &qp.y_iqmatrix
            } else if i == AOM_PLANE_U as usize {
                xd.plane[i].seg_dequant_QTX = qp.u_dequant_QTX;
                &qp.u_iqmatrix
            } else {
                xd.plane[i].seg_dequant_QTX = qp.v_dequant_QTX;
                &qp.v_iqmatrix
            };
            for seg in 0..src_iq.len() {
                for tx in 0..src_iq[seg].len() {
                    xd.plane[i].seg_iqmatrix[seg][tx] = src_iq[seg][tx].cast_mut();
                }
            }
        }
    }

    pub(super) enum TileCmd<'a> {
        SetupBlock {
            parse: bool,
            bsize: BLOCK_SIZE,
            mi_row: i32,
            mi_col: i32,
            bw: i32,
            bh: i32,
            x_mis: i32,
            y_mis: i32,
        },
        ReadModeInfo(i32, i32),
        VisitPalette(bool),
        TxfmPartitionUpdate(i32, i32, TX_SIZE, TX_SIZE),
        SetTxfmCtxs(TX_SIZE, i32, i32, i32),
        ResetEntropyContext(BLOCK_SIZE, i32),
        UpdateExtPartitionContext(i32, i32, BLOCK_SIZE, BLOCK_SIZE, PARTITION_TYPE),
        LrCorners(i32, i32, i32, BLOCK_SIZE, &'a mut [i32; 4], &'a mut bool),
        ReadOneLrUnit(i32, i32, i32),
        ReadCoeffsTxb(i32, i32, i32, TX_SIZE),
        PredictIntraFacade(i32, i32, i32, TX_SIZE),
        InvTxBlock(i32, i32, i32, TX_SIZE),
        CflStoreTx(i32, i32, TX_SIZE, BLOCK_SIZE),
        PredictInterBlock(BLOCK_SIZE),
        CflStoreBlock(BLOCK_SIZE, TX_SIZE),
        SetCbBuffer(bool, usize, isize),
        InitTileWorker(i32, u8, bool, i32, i32),
        ResetTileContexts(i32, i32, i32, &'a mut (i32, i32, i32, i32)),
        ZeroLeftContext,
        MergeCorrupted(bool),
        RowMtSyncRead(i32, i32, i32),
        RowMtSyncWrite(i32, i32, i32, i32),
        RowMtLock(bool),
        RowMtCondWait,
        RowMtCondSignal(bool),
        RowMtFrameState(&'a mut RowMtState),
        RowMtTileState(i32, &'a mut [i32; 6]),
        RowMtAddParseDone(i32, i32),
        RowMtClaimJob(i32, i32, &'a mut i32),
        RowMtAdjustWorking(i32, i32),
        RowMtSetExit,
        RowMtPrepareDecodeTile(i32, i32, &'a mut (i32, i32, i32, i32)),
        RaiseCorrupt(&'static [u8]),
        RaiseInvalidPartition(i32, i32),
        RaiseInvalidSubsampling(i32, i32),
    }

    pub(super) trait TileOps {
        fn frame_info(&self) -> TileFrameInfo;
        fn plane_subsampling(&self, plane: i32) -> (i32, i32);
        fn is_chroma_ref(&self) -> bool;
        fn is_lossless(&self, seg_id: usize) -> bool;
        fn block_dims(&self) -> (i32, i32);
        fn current_base_qindex(&self) -> i32;
        fn set_seg_dequant(&mut self, seg_id: usize, plane: usize, dc: i16, ac: i16);
        fn advance_cb_offsets(&mut self, tx_size: TX_SIZE, plane: usize);
        fn set_mi_row(&mut self, mi_row: i32);
        fn is_corrupted(&self) -> bool;
        fn with_mbmi<R>(&mut self, f: impl FnOnce(&mut MB_MODE_INFO) -> R) -> R;
        fn with_reader_ctx<R>(
            &mut self,
            f: impl FnOnce(&mut TileSymbolReader<'_>, &mut FRAME_CONTEXT) -> R,
        ) -> R;
        fn query(&mut self, q: TileQuery) -> i32;
        fn exec(&mut self, cmd: TileCmd<'_>);
    }

    #[allow(clippy::too_many_arguments)]
    fn decode_reconstruct_tx_core(
        ops: &mut impl TileOps,
        plane: i32,
        plane_bsize: BLOCK_SIZE,
        blk_row: i32,
        blk_col: i32,
        mut block: i32,
        tx_size: TX_SIZE,
        parse_decode_flag: i32,
        eob_total: &mut i32,
    ) {
        let plane_tx_size = if plane != 0 {
            let bsize = ops.with_mbmi(|m| m.bsize);
            let (ss_x, ss_y) = ops.plane_subsampling(plane);
            av1_get_max_uv_txsize(bsize, ss_x, ss_y)
        } else {
            let idx = av1_get_txb_size_index(plane_bsize, blk_row, blk_col) as usize;
            ops.with_mbmi(|m| m.inter_tx_size[idx])
        };
        let max_blocks_high = ops.query(TileQuery::MaxBlockHigh(plane_bsize, plane));
        let max_blocks_wide = ops.query(TileQuery::MaxBlockWide(plane_bsize, plane));
        if blk_row >= max_blocks_high || blk_col >= max_blocks_wide {
            return;
        }
        if tx_size == plane_tx_size || plane != 0 {
            if parse_decode_flag & 0x1 != 0 {
                ops.exec(TileCmd::ReadCoeffsTxb(plane, blk_row, blk_col, tx_size));
            }
            if parse_decode_flag & 0x2 != 0 {
                ops.exec(TileCmd::InvTxBlock(plane, blk_row, blk_col, tx_size));
            }
            *eob_total += ops.query(TileQuery::ReadCurrentEob(plane));
            ops.advance_cb_offsets(tx_size, plane as usize);
        } else {
            let sub_txs = sub_tx_size_map[tx_size as usize];
            c_assert!(
                !(tx_size as i32 <= TX_4X4 as i32) || sub_txs == tx_size,
                c"IMPLIES(tx_size <= TX_4X4, sub_txs == tx_size)",
                c"upstream/aom/av1/decoder/decodeframe.c",
                312,
                c"decode_reconstruct_tx"
            );
            c_assert!(
                !(tx_size as i32 > TX_4X4 as i32) || (sub_txs as i32) < tx_size as i32,
                c"IMPLIES(tx_size > TX_4X4, sub_txs < tx_size)",
                c"upstream/aom/av1/decoder/decodeframe.c",
                313,
                c"decode_reconstruct_tx"
            );
            let bsw = tx_size_wide_unit[sub_txs as usize];
            let bsh = tx_size_high_unit[sub_txs as usize];
            let sub_step = bsw * bsh;
            let row_end = tx_size_high_unit[tx_size as usize].min(max_blocks_high - blk_row);
            let col_end = tx_size_wide_unit[tx_size as usize].min(max_blocks_wide - blk_col);
            c_assert!(
                bsw > 0 && bsh > 0,
                c"bsw > 0 && bsh > 0",
                c"upstream/aom/av1/decoder/decodeframe.c",
                322,
                c"decode_reconstruct_tx"
            );
            let mut row = 0;
            while row < row_end {
                let mut col = 0;
                while col < col_end {
                    decode_reconstruct_tx_core(
                        ops,
                        plane,
                        plane_bsize,
                        blk_row + row,
                        blk_col + col,
                        block,
                        sub_txs,
                        parse_decode_flag,
                        eob_total,
                    );
                    block += sub_step;
                    col += bsw;
                }
                row += bsh;
            }
        }
    }

    fn decode_token_recon_block_core(
        ops: &mut impl TileOps,
        info: &TileFrameInfo,
        bsize: BLOCK_SIZE,
        parse_decode_flag: i32,
    ) {
        let (is_inter, skip_txfm) = ops.with_mbmi(|m| (mbmi_is_inter(m), m.skip_txfm));
        let (ss0_x, ss0_y) = ops.plane_subsampling(0);
        let is_chroma_ref = ops.is_chroma_ref();
        if !is_inter {
            c_assert!(
                bsize == get_plane_block_size(bsize, ss0_x, ss0_y),
                c"bsize == get_plane_block_size(bsize, xd->plane[0].subsampling_x, xd->plane[0].subsampling_y)",
                c"upstream/aom/av1/decoder/decodeframe.c",
                926,
                c"decode_token_recon_block"
            );
            let max_blocks_wide = ops.query(TileQuery::MaxBlockWide(bsize, 0));
            let max_blocks_high = ops.query(TileQuery::MaxBlockHigh(bsize, 0));
            let mu_blocks_wide = max_blocks_wide.min(mi_size_wide[BLOCK_64X64 as usize] as i32);
            let mu_blocks_high = max_blocks_high.min(mi_size_high[BLOCK_64X64 as usize] as i32);
            let mut row = 0;
            while row < max_blocks_high {
                let mut col = 0;
                while col < max_blocks_wide {
                    for plane in 0..info.num_planes {
                        if plane != 0 && !is_chroma_ref {
                            break;
                        }
                        let (ss_x, ss_y) = ops.plane_subsampling(plane);
                        let tx_size = ops.query(TileQuery::GetTxSize(plane)) as TX_SIZE;
                        let stepr = tx_size_high_unit[tx_size as usize];
                        let stepc = tx_size_wide_unit[tx_size as usize];
                        let unit_height = ((mu_blocks_high + row).min(max_blocks_high)
                            + ((1 << ss_y) >> 1))
                            >> ss_y;
                        let unit_width = ((mu_blocks_wide + col).min(max_blocks_wide)
                            + ((1 << ss_x) >> 1))
                            >> ss_x;
                        let mut blk_row = row >> ss_y;
                        while blk_row < unit_height {
                            let mut blk_col = col >> ss_x;
                            while blk_col < unit_width {
                                if parse_decode_flag & 0x1 != 0 && skip_txfm == 0 {
                                    ops.exec(TileCmd::ReadCoeffsTxb(
                                        plane, blk_row, blk_col, tx_size,
                                    ));
                                }
                                if parse_decode_flag & 0x2 != 0 {
                                    ops.exec(TileCmd::PredictIntraFacade(
                                        plane, blk_row, blk_col, tx_size,
                                    ));
                                    if skip_txfm == 0
                                        && ops.query(TileQuery::ReadCurrentEob(plane)) != 0
                                    {
                                        ops.exec(TileCmd::InvTxBlock(
                                            plane, blk_row, blk_col, tx_size,
                                        ));
                                    }
                                    if plane == AOM_PLANE_Y
                                        && ops.query(TileQuery::StoreCflRequired) != 0
                                    {
                                        let bs = ops.with_mbmi(|m| m.bsize);
                                        ops.exec(TileCmd::CflStoreTx(
                                            blk_row, blk_col, tx_size, bs,
                                        ));
                                    }
                                }
                                ops.advance_cb_offsets(tx_size, plane as usize);
                                blk_col += stepc;
                            }
                            blk_row += stepr;
                        }
                    }
                    col += mu_blocks_wide;
                }
                row += mu_blocks_high;
            }
        } else {
            if parse_decode_flag & 0x2 != 0 {
                ops.exec(TileCmd::PredictInterBlock(bsize));
            }
            if skip_txfm == 0 {
                let mut eobtotal = 0;
                let max_blocks_wide = ops.query(TileQuery::MaxBlockWide(bsize, 0));
                let max_blocks_high = ops.query(TileQuery::MaxBlockHigh(bsize, 0));
                c_assert!(
                    BLOCK_64X64 == get_plane_block_size(BLOCK_64X64, ss0_x, ss0_y),
                    c"max_unit_bsize == get_plane_block_size(BLOCK_64X64, xd->plane[0].subsampling_x, xd->plane[0].subsampling_y)",
                    c"upstream/aom/av1/decoder/decodeframe.c",
                    988,
                    c"decode_token_recon_block"
                );
                let mu_blocks_wide = max_blocks_wide.min(mi_size_wide[BLOCK_64X64 as usize] as i32);
                let mu_blocks_high = max_blocks_high.min(mi_size_high[BLOCK_64X64 as usize] as i32);
                let mut row = 0;
                while row < max_blocks_high {
                    let mut col = 0;
                    while col < max_blocks_wide {
                        for plane in 0..info.num_planes {
                            if plane != 0 && !is_chroma_ref {
                                break;
                            }
                            let (ss_x, ss_y) = ops.plane_subsampling(plane);
                            let plane_bsize = get_plane_block_size(bsize, ss_x, ss_y);
                            let max_tx_size = ops
                                .query(TileQuery::GetVartxMaxTxSize(plane_bsize, plane))
                                as TX_SIZE;
                            let bh_var_tx = tx_size_high_unit[max_tx_size as usize];
                            let bw_var_tx = tx_size_wide_unit[max_tx_size as usize];
                            let step = bw_var_tx * bh_var_tx;
                            let mut block = 0;
                            let unit_height = ((mu_blocks_high + row).min(max_blocks_high)
                                + ((1 << ss_y) >> 1))
                                >> ss_y;
                            let unit_width = ((mu_blocks_wide + col).min(max_blocks_wide)
                                + ((1 << ss_x) >> 1))
                                >> ss_x;
                            let mut blk_row = row >> ss_y;
                            while blk_row < unit_height {
                                let mut blk_col = col >> ss_x;
                                while blk_col < unit_width {
                                    decode_reconstruct_tx_core(
                                        ops,
                                        plane,
                                        plane_bsize,
                                        blk_row,
                                        blk_col,
                                        block,
                                        max_tx_size,
                                        parse_decode_flag,
                                        &mut eobtotal,
                                    );
                                    block += step;
                                    blk_col += bw_var_tx;
                                }
                                blk_row += bh_var_tx;
                            }
                        }
                        col += mu_blocks_wide;
                    }
                    row += mu_blocks_high;
                }
            }
            if parse_decode_flag & 0x2 != 0 && ops.query(TileQuery::StoreCflRequired) != 0 {
                let (bs, txs) = ops.with_mbmi(|m| (m.bsize, m.tx_size));
                ops.exec(TileCmd::CflStoreBlock(bs, txs));
            }
        }
        ops.exec(TileCmd::VisitPalette(false));
    }

    fn read_tx_size_vartx_core<O: TileOps>(
        ops: &mut O,
        bsize: BLOCK_SIZE,
        tx_size: TX_SIZE,
        depth: i32,
        blk_row: i32,
        blk_col: i32,
    ) {
        if blk_row >= ops.query(TileQuery::MaxBlockHigh(bsize, 0))
            || blk_col >= ops.query(TileQuery::MaxBlockWide(bsize, 0))
        {
            return;
        }
        c_assert!(
            tx_size as i32 > TX_4X4 as i32,
            c"tx_size > TX_4X4",
            c"upstream/aom/av1/decoder/decodeframe.c",
            1073,
            c"read_tx_size_vartx"
        );
        let mut txs = max_txsize_rect_lookup[bsize as usize];
        for _ in 0..(MAX_VARTX_DEPTH - 1) {
            txs = sub_tx_size_map[txs as usize];
        }
        let tx_w_log2 = tx_size_wide_log2[txs as usize] - MI_SIZE_LOG2;
        let tx_h_log2 = tx_size_high_log2[txs as usize] - MI_SIZE_LOG2;
        let stride_log2 = mi_size_wide_log2[bsize as usize] as i32 - tx_w_log2;

        let commit = |ops: &mut O, final_tx: TX_SIZE, split_tx: TX_SIZE| {
            ops.with_mbmi(|m| {
                set_inter_tx_size(
                    &mut m.inter_tx_size,
                    stride_log2,
                    tx_w_log2,
                    tx_h_log2,
                    txs,
                    split_tx,
                    final_tx,
                    blk_row,
                    blk_col,
                );
                m.tx_size = final_tx;
            });
            ops.exec(TileCmd::TxfmPartitionUpdate(
                blk_row, blk_col, final_tx, split_tx,
            ));
        };

        if depth == MAX_VARTX_DEPTH {
            commit(ops, tx_size, tx_size);
            return;
        }
        let ctx = ops.query(TileQuery::TxfmPartitionContext(
            blk_row, blk_col, bsize, tx_size,
        )) as usize;
        let is_split =
            ops.with_reader_ctx(|sr, ec| sr.read_symbol(&mut ec.txfm_partition_cdf[ctx], 2));
        if is_split != 0 {
            let sub_txs = sub_tx_size_map[tx_size as usize];
            let bsw = tx_size_wide_unit[sub_txs as usize];
            let bsh = tx_size_high_unit[sub_txs as usize];
            if sub_txs as i32 == TX_4X4 as i32 {
                commit(ops, sub_txs, tx_size);
                return;
            }
            c_assert!(
                bsw > 0 && bsh > 0,
                c"bsw > 0 && bsh > 0",
                c"upstream/aom/av1/decoder/decodeframe.c",
                1110,
                c"read_tx_size_vartx"
            );
            let mut row = 0;
            while row < tx_size_high_unit[tx_size as usize] {
                let mut col = 0;
                while col < tx_size_wide_unit[tx_size as usize] {
                    read_tx_size_vartx_core(
                        ops,
                        bsize,
                        sub_txs,
                        depth + 1,
                        blk_row + row,
                        blk_col + col,
                    );
                    col += bsw;
                }
                row += bsh;
            }
        } else {
            commit(ops, tx_size, tx_size);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn parse_decode_block_core(
        ops: &mut impl TileOps,
        info: &TileFrameInfo,
        mi_row: i32,
        mi_col: i32,
        partition: PARTITION_TYPE,
        bsize: BLOCK_SIZE,
        parse_decode_flag: i32,
    ) {
        let bw = mi_size_wide[bsize as usize] as i32;
        let bh = mi_size_high[bsize as usize] as i32;
        let x_mis = bw.min(info.mi_cols - mi_col);
        let y_mis = bh.min(info.mi_rows - mi_row);
        c_assert!(
            x_mis != 0 && y_mis != 0,
            c"x_mis && y_mis",
            c"upstream/aom/av1/decoder/decodeframe.c",
            351,
            c"set_offsets"
        );
        ops.exec(TileCmd::SetupBlock {
            parse: true,
            bsize,
            mi_row,
            mi_col,
            bw,
            bh,
            x_mis,
            y_mis,
        });
        ops.with_mbmi(|m| m.partition = partition);
        ops.exec(TileCmd::ReadModeInfo(x_mis, y_mis));
        if bsize as i32 >= BLOCK_8X8 as i32 && (info.subsampling_x != 0 || info.subsampling_y != 0)
        {
            let uv_subsize = av1_ss_size_lookup[bsize as usize][info.subsampling_x as usize]
                [info.subsampling_y as usize];
            if uv_subsize as i32 == BLOCK_INVALID as i32 {
                ops.exec(TileCmd::RaiseCorrupt(b"Invalid block size.\0"));
            }
        }
        ops.exec(TileCmd::VisitPalette(true));
        let (is_inter, is_intrabc, skip_txfm, seg_id) = ops.with_mbmi(|m| {
            (
                mbmi_is_inter(m),
                mbmi_is_intrabc(m),
                m.skip_txfm,
                m.segment_id(),
            )
        });
        let inter_block_tx = is_inter || is_intrabc;
        let lossless = ops.is_lossless(seg_id as usize);
        if info.tx_mode as i32 == TX_MODE_SELECT as i32
            && block_signals_txsize(bsize) != 0
            && skip_txfm == 0
            && inter_block_tx
            && !lossless
        {
            let max_tx_size = max_txsize_rect_lookup[bsize as usize];
            let bh_u = tx_size_high_unit[max_tx_size as usize];
            let bw_u = tx_size_wide_unit[max_tx_size as usize];
            let mut idy = 0;
            while idy < bh {
                let mut idx = 0;
                while idx < bw {
                    read_tx_size_vartx_core(ops, bsize, max_tx_size, 0, idy, idx);
                    idx += bw_u;
                }
                idy += bh_u;
            }
        } else {
            let allow_select_inter = skip_txfm == 0;
            let tx_size_ctx = if !lossless
                && block_signals_txsize(bsize) != 0
                && (!inter_block_tx || allow_select_inter)
                && info.tx_mode as i32 == TX_MODE_SELECT as i32
            {
                ops.query(TileQuery::GetTxSizeContext) as usize
            } else {
                0
            };
            let tx_size = ops.with_reader_ctx(|sr, ec| {
                read_tx_size_core(
                    ec,
                    sr,
                    bsize,
                    info.tx_mode,
                    lossless,
                    inter_block_tx,
                    allow_select_inter,
                    tx_size_ctx,
                )
            });
            ops.with_mbmi(|m| {
                m.tx_size = tx_size;
                if inter_block_tx {
                    m.inter_tx_size.fill(tx_size);
                }
            });
            let (xd_w, xd_h) = ops.block_dims();
            ops.exec(TileCmd::SetTxfmCtxs(
                tx_size,
                xd_w,
                xd_h,
                i32::from(skip_txfm != 0 && is_inter),
            ));
        }
        if info.delta_q_present {
            let cur_base_q = ops.current_base_qindex();
            for i in 0..MAX_SEGMENTS {
                let current_qindex = ops.query(TileQuery::GetQindex(i, cur_base_q));
                for j in 0..info.num_planes {
                    let (dc_dq, ac_dq) = match j {
                        0 => (info.y_dc_delta_q, 0),
                        1 => (info.u_dc_delta_q, info.u_ac_delta_q),
                        _ => (info.v_dc_delta_q, info.v_ac_delta_q),
                    };
                    ops.set_seg_dequant(
                        i as usize,
                        j as usize,
                        av1_dc_quant_QTX(current_qindex, dc_dq, info.bit_depth),
                        av1_ac_quant_QTX(current_qindex, ac_dq, info.bit_depth),
                    );
                }
            }
        }
        if skip_txfm != 0 {
            ops.exec(TileCmd::ResetEntropyContext(bsize, info.num_planes));
        }
        decode_token_recon_block_core(ops, info, bsize, parse_decode_flag);
    }

    fn decode_block_core(
        ops: &mut impl TileOps,
        info: &TileFrameInfo,
        mi_row: i32,
        mi_col: i32,
        bsize: BLOCK_SIZE,
        parse_decode_flag: i32,
    ) {
        let bw = mi_size_wide[bsize as usize] as i32;
        let bh = mi_size_high[bsize as usize] as i32;
        ops.exec(TileCmd::SetupBlock {
            parse: false,
            bsize,
            mi_row,
            mi_col,
            bw,
            bh,
            x_mis: 0,
            y_mis: 0,
        });
        decode_token_recon_block_core(ops, info, bsize, parse_decode_flag);
    }

    fn visit_block_core(
        ops: &mut impl TileOps,
        info: &TileFrameInfo,
        mi_row: i32,
        mi_col: i32,
        partition: PARTITION_TYPE,
        bsize: BLOCK_SIZE,
        parse_decode_flag: i32,
    ) {
        if parse_decode_flag & 0x1 != 0 {
            parse_decode_block_core(
                ops,
                info,
                mi_row,
                mi_col,
                partition,
                bsize,
                parse_decode_flag,
            );
        } else {
            decode_block_core(ops, info, mi_row, mi_col, bsize, parse_decode_flag);
        }
    }

    fn decode_partition_core(
        ops: &mut impl TileOps,
        info: &TileFrameInfo,
        mi_row: i32,
        mi_col: i32,
        bsize: BLOCK_SIZE,
        parse_decode_flag: i32,
    ) {
        c_assert!(
            (bsize as i32) < BLOCK_SIZES_ALL as i32,
            c"bsize < BLOCK_SIZES_ALL",
            c"upstream/aom/av1/decoder/decodeframe.c",
            1299,
            c"decode_partition"
        );
        if mi_row >= info.mi_rows || mi_col >= info.mi_cols {
            return;
        }
        let bw = mi_size_wide[bsize as usize] as i32;
        let hbs = bw >> 1;
        let quarter_step = bw / 4;
        let bsize2 = get_partition_subsize(bsize, PARTITION_SPLIT as PARTITION_TYPE);
        let has_rows = mi_row + hbs < info.mi_rows;
        let has_cols = mi_col + hbs < info.mi_cols;

        let partition = if parse_decode_flag & 1 != 0 {
            for plane in 0..info.num_planes {
                if info.rst_types[plane as usize] as u32 != RESTORE_NONE as u32 {
                    let (mut corners, mut has_lr) = ([0; 4], false);
                    ops.exec(TileCmd::LrCorners(
                        plane,
                        mi_row,
                        mi_col,
                        bsize,
                        &mut corners,
                        &mut has_lr,
                    ));
                    if has_lr {
                        for rrow in corners[2]..corners[3] {
                            for rcol in corners[0]..corners[1] {
                                ops.exec(TileCmd::ReadOneLrUnit(plane, rrow, rcol));
                            }
                        }
                    }
                }
            }
            if (bsize as i32) < BLOCK_8X8 as i32 {
                PARTITION_NONE as PARTITION_TYPE
            } else {
                let ctx = ops.query(TileQuery::PartitionPlaneContext(mi_row, mi_col, bsize));
                ops.with_reader_ctx(|sr, ec| {
                    read_partition_core(ec, sr, ctx, has_rows, has_cols, bsize)
                })
            }
        } else {
            ops.query(TileQuery::GetPartition(mi_row, mi_col, bsize)) as PARTITION_TYPE
        };

        let subsize = get_partition_subsize(bsize, partition);
        if subsize as i32 == BLOCK_INVALID as i32 {
            ops.set_mi_row(mi_row);
            ops.exec(TileCmd::RaiseInvalidPartition(
                block_size_wide[bsize as usize] as i32,
                block_size_high[bsize as usize] as i32,
            ));
        }
        let (u_ssx, u_ssy) = ops.plane_subsampling(1);
        if get_plane_block_size(subsize, u_ssx, u_ssy) as i32 == BLOCK_INVALID as i32 {
            ops.set_mi_row(mi_row);
            ops.exec(TileCmd::RaiseInvalidSubsampling(
                block_size_wide[subsize as usize] as i32,
                block_size_high[subsize as usize] as i32,
            ));
        }

        match partition as u32 {
            PARTITION_NONE => visit_block_core(
                ops,
                info,
                mi_row,
                mi_col,
                partition,
                subsize,
                parse_decode_flag,
            ),
            PARTITION_HORZ => {
                visit_block_core(
                    ops,
                    info,
                    mi_row,
                    mi_col,
                    partition,
                    subsize,
                    parse_decode_flag,
                );
                if has_rows {
                    visit_block_core(
                        ops,
                        info,
                        mi_row + hbs,
                        mi_col,
                        partition,
                        subsize,
                        parse_decode_flag,
                    );
                }
            }
            PARTITION_VERT => {
                visit_block_core(
                    ops,
                    info,
                    mi_row,
                    mi_col,
                    partition,
                    subsize,
                    parse_decode_flag,
                );
                if has_cols {
                    visit_block_core(
                        ops,
                        info,
                        mi_row,
                        mi_col + hbs,
                        partition,
                        subsize,
                        parse_decode_flag,
                    );
                }
            }
            PARTITION_SPLIT => {
                decode_partition_core(ops, info, mi_row, mi_col, subsize, parse_decode_flag);
                decode_partition_core(ops, info, mi_row, mi_col + hbs, subsize, parse_decode_flag);
                decode_partition_core(ops, info, mi_row + hbs, mi_col, subsize, parse_decode_flag);
                decode_partition_core(
                    ops,
                    info,
                    mi_row + hbs,
                    mi_col + hbs,
                    subsize,
                    parse_decode_flag,
                );
            }
            PARTITION_HORZ_A => {
                visit_block_core(
                    ops,
                    info,
                    mi_row,
                    mi_col,
                    partition,
                    bsize2,
                    parse_decode_flag,
                );
                visit_block_core(
                    ops,
                    info,
                    mi_row,
                    mi_col + hbs,
                    partition,
                    bsize2,
                    parse_decode_flag,
                );
                visit_block_core(
                    ops,
                    info,
                    mi_row + hbs,
                    mi_col,
                    partition,
                    subsize,
                    parse_decode_flag,
                );
            }
            PARTITION_HORZ_B => {
                visit_block_core(
                    ops,
                    info,
                    mi_row,
                    mi_col,
                    partition,
                    subsize,
                    parse_decode_flag,
                );
                visit_block_core(
                    ops,
                    info,
                    mi_row + hbs,
                    mi_col,
                    partition,
                    bsize2,
                    parse_decode_flag,
                );
                visit_block_core(
                    ops,
                    info,
                    mi_row + hbs,
                    mi_col + hbs,
                    partition,
                    bsize2,
                    parse_decode_flag,
                );
            }
            PARTITION_VERT_A => {
                visit_block_core(
                    ops,
                    info,
                    mi_row,
                    mi_col,
                    partition,
                    bsize2,
                    parse_decode_flag,
                );
                visit_block_core(
                    ops,
                    info,
                    mi_row + hbs,
                    mi_col,
                    partition,
                    bsize2,
                    parse_decode_flag,
                );
                visit_block_core(
                    ops,
                    info,
                    mi_row,
                    mi_col + hbs,
                    partition,
                    subsize,
                    parse_decode_flag,
                );
            }
            PARTITION_VERT_B => {
                visit_block_core(
                    ops,
                    info,
                    mi_row,
                    mi_col,
                    partition,
                    subsize,
                    parse_decode_flag,
                );
                visit_block_core(
                    ops,
                    info,
                    mi_row,
                    mi_col + hbs,
                    partition,
                    bsize2,
                    parse_decode_flag,
                );
                visit_block_core(
                    ops,
                    info,
                    mi_row + hbs,
                    mi_col + hbs,
                    partition,
                    bsize2,
                    parse_decode_flag,
                );
            }
            PARTITION_HORZ_4 => {
                for i in 0..4 {
                    let this_mi_row = mi_row + i * quarter_step;
                    if i > 0 && this_mi_row >= info.mi_rows {
                        break;
                    }
                    visit_block_core(
                        ops,
                        info,
                        this_mi_row,
                        mi_col,
                        partition,
                        subsize,
                        parse_decode_flag,
                    );
                }
            }
            PARTITION_VERT_4 => {
                for i in 0..4 {
                    let this_mi_col = mi_col + i * quarter_step;
                    if i > 0 && this_mi_col >= info.mi_cols {
                        break;
                    }
                    visit_block_core(
                        ops,
                        info,
                        mi_row,
                        this_mi_col,
                        partition,
                        subsize,
                        parse_decode_flag,
                    );
                }
            }
            _ => {
                c_assert!(
                    false,
                    c"0 && \"Invalid partition type\"",
                    c"upstream/aom/av1/decoder/decodeframe.c",
                    1432,
                    c"decode_partition"
                );
            }
        }
        if parse_decode_flag & 1 != 0 {
            ops.exec(TileCmd::UpdateExtPartitionContext(
                mi_row, mi_col, subsize, bsize, partition,
            ));
        }
    }

    #[inline]
    fn cb_buf_offset(info: &TileFrameInfo, mi_row: i32, mi_col: i32) -> isize {
        let stride = (info.mi_cols >> info.mib_size_log2) + 1;
        ((mi_row >> info.mib_size_log2) * stride + (mi_col >> info.mib_size_log2)) as isize
    }

    fn decode_tile_core(
        ops: &mut impl TileOps,
        info: &TileFrameInfo,
        tile_row: i32,
        tile_col: i32,
    ) {
        let mut bounds = (0, 0, 0, 0);
        ops.exec(TileCmd::ResetTileContexts(
            tile_row,
            tile_col,
            info.num_planes,
            &mut bounds,
        ));
        let (row_start, row_end, col_start, col_end) = bounds;
        let mut mi_row = row_start;
        while mi_row < row_end {
            ops.exec(TileCmd::ZeroLeftContext);
            let mut mi_col = col_start;
            while mi_col < col_end {
                ops.exec(TileCmd::SetCbBuffer(false, info.num_planes as usize, 0));
                decode_partition_core(ops, info, mi_row, mi_col, info.sb_size, 0x3);
                if ops.query(TileQuery::ReaderHasOverflowed) != 0 {
                    ops.exec(TileCmd::MergeCorrupted(true));
                    return;
                }
                mi_col += info.mib_size;
            }
            mi_row += info.mib_size;
        }
        let corrupted = ops.query(TileQuery::CheckTrailingBits) != 0;
        ops.exec(TileCmd::MergeCorrupted(corrupted));
    }

    pub(super) fn decode_tile_st_core(
        ops: &mut impl TileOps,
        tile_row: i32,
        tile_col: i32,
        tile_idx: i32,
        allow_update_cdf: u8,
    ) {
        let info = ops.frame_info();
        ops.exec(TileCmd::InitTileWorker(
            tile_idx,
            allow_update_cdf,
            true,
            tile_row,
            tile_col,
        ));
        decode_tile_core(ops, &info, tile_row, tile_col);
    }

    pub(super) fn tile_worker_loop_core(ops: &mut impl TileOps) -> i32 {
        let info = ops.frame_info();
        let allow_update_cdf = u8::from(!info.large_scale && !info.disable_cdf_update);
        c_assert!(
            info.tile_cols > 0,
            c"cm->tiles.cols > 0",
            c"upstream/aom/av1/decoder/decodeframe.c",
            3074,
            c"tile_worker_hook"
        );
        while !ops.is_corrupted() {
            let tile_idx = ops.query(TileQuery::DequeueTileJob);
            if tile_idx < 0 {
                break;
            }
            let (row, col) = (tile_idx / info.tile_cols, tile_idx % info.tile_cols);
            ops.exec(TileCmd::InitTileWorker(
                tile_idx,
                allow_update_cdf,
                false,
                row,
                col,
            ));
            decode_tile_core(ops, &info, row, col);
        }
        i32::from(!ops.is_corrupted())
    }

    pub(super) fn row_mt_signal_exit_core(ops: &mut impl TileOps) {
        ops.exec(TileCmd::RowMtLock(true));
        ops.exec(TileCmd::RowMtSetExit);
        ops.exec(TileCmd::RowMtCondSignal(true));
        ops.exec(TileCmd::RowMtLock(false));
    }

    fn row_mt_wait_next_job_core(
        ops: &mut impl TileOps,
        info: &TileFrameInfo,
    ) -> Option<AV1DecRowMTJobInfo> {
        let sb_mi_size = mi_size_wide[info.sb_size as usize] as i32;
        ops.exec(TileCmd::RowMtLock(true));
        let job = loop {
            let mut st = RowMtState::default();
            ops.exec(TileCmd::RowMtFrameState(&mut st));
            if st.started == st.to_dec || st.exit == 1 {
                break None;
            }
            c_assert!(
                st.parsed >= st.started,
                c"frame_row_mt_info->mi_rows_parse_done >= frame_row_mt_info->mi_rows_decode_started",
                c"upstream/aom/av1/decoder/decodeframe.c",
                3153,
                c"get_next_job_info"
            );
            let picked = if st.parsed == st.started {
                None
            } else {
                let mut picker = RowMtPicker::new();
                for r in st.rs..st.re {
                    for c in st.cs..st.ce {
                        let idx = r * info.tile_cols + c;
                        if idx < st.st || idx > st.et {
                            continue;
                        }
                        let mut ts = [0; 6];
                        ops.exec(TileCmd::RowMtTileState(idx, &mut ts));
                        let max_w = max_row_mt_workers_for_sb_rows(ts[5]);
                        picker.consider(
                            r,
                            c,
                            ts[0],
                            (ts[1] - ts[2]) * ts[4],
                            (ts[3] - ts[2]) * ts[4],
                            max_w,
                        );
                    }
                }
                picker.finish()
            };
            if let Some((br, bc)) = picked {
                let idx = br * info.tile_cols + bc;
                let mut mi_row = 0;
                ops.exec(TileCmd::RowMtClaimJob(idx, sb_mi_size, &mut mi_row));
                let mut st2 = RowMtState::default();
                ops.exec(TileCmd::RowMtFrameState(&mut st2));
                c_assert!(
                    st2.parsed >= st2.started,
                    c"frame_row_mt_info->mi_rows_parse_done >= frame_row_mt_info->mi_rows_decode_started",
                    c"upstream/aom/av1/decoder/decodeframe.c",
                    3212,
                    c"get_next_job_info"
                );
                if st2.started == st2.to_dec {
                    ops.exec(TileCmd::RowMtCondSignal(true));
                }
                break Some(AV1DecRowMTJobInfo {
                    tile_row: br,
                    tile_col: bc,
                    mi_row,
                });
            }
            ops.exec(TileCmd::RowMtCondWait);
        };
        ops.exec(TileCmd::RowMtLock(false));
        job
    }

    fn parse_tile_row_mt_core(
        ops: &mut impl TileOps,
        info: &TileFrameInfo,
        tile_row: i32,
        tile_col: i32,
        tile_idx: i32,
    ) {
        let sb_mi_size = mi_size_wide[info.sb_size as usize] as i32;
        let mut bounds = (0, 0, 0, 0);
        ops.exec(TileCmd::ResetTileContexts(
            tile_row,
            tile_col,
            info.num_planes,
            &mut bounds,
        ));
        let (row_start, row_end, col_start, col_end) = bounds;
        let mut mi_row = row_start;
        while mi_row < row_end {
            ops.exec(TileCmd::ZeroLeftContext);
            let mut mi_col = col_start;
            while mi_col < col_end {
                let off = cb_buf_offset(info, mi_row, mi_col);
                ops.exec(TileCmd::SetCbBuffer(true, info.num_planes as usize, off));
                decode_partition_core(ops, info, mi_row, mi_col, info.sb_size, 0x1);
                if ops.query(TileQuery::ReaderHasOverflowed) != 0 {
                    ops.exec(TileCmd::MergeCorrupted(true));
                    return;
                }
                mi_col += info.mib_size;
            }
            ops.exec(TileCmd::RowMtLock(true));
            let mut st = RowMtState::default();
            ops.exec(TileCmd::RowMtFrameState(&mut st));
            c_assert!(
                st.parsed >= st.started,
                c"frame_row_mt_info->mi_rows_parse_done >= frame_row_mt_info->mi_rows_decode_started",
                c"upstream/aom/av1/decoder/decodeframe.c",
                3231,
                c"signal_parse_sb_row_done"
            );
            ops.exec(TileCmd::RowMtAddParseDone(tile_idx, sb_mi_size));
            ops.exec(TileCmd::RowMtCondSignal(false));
            ops.exec(TileCmd::RowMtLock(false));
            mi_row += info.mib_size;
        }
        let corrupted = ops.query(TileQuery::CheckTrailingBits) != 0;
        ops.exec(TileCmd::MergeCorrupted(corrupted));
    }

    pub(super) fn row_mt_worker_loop_core(ops: &mut impl TileOps) -> i32 {
        let info = ops.frame_info();
        let allow_update_cdf = u8::from(!info.large_scale && !info.disable_cdf_update);
        c_assert!(
            info.tile_cols > 0,
            c"cm->tiles.cols > 0",
            c"upstream/aom/av1/decoder/decodeframe.c",
            3324,
            c"row_mt_worker_hook"
        );
        while !ops.is_corrupted() {
            let tile_idx = ops.query(TileQuery::DequeueTileJob);
            if tile_idx < 0 {
                break;
            }
            let (row, col) = (tile_idx / info.tile_cols, tile_idx % info.tile_cols);
            ops.exec(TileCmd::InitTileWorker(
                tile_idx,
                allow_update_cdf,
                false,
                row,
                col,
            ));
            ops.exec(TileCmd::RowMtAdjustWorking(tile_idx, 1));
            parse_tile_row_mt_core(ops, &info, row, col, tile_idx);
            ops.exec(TileCmd::RowMtAdjustWorking(tile_idx, -1));
        }
        if ops.is_corrupted() {
            row_mt_signal_exit_core(ops);
            return 0;
        }
        while let Some(next_job) = row_mt_wait_next_job_core(ops, &info) {
            let tile_idx = next_job.tile_row * info.tile_cols + next_job.tile_col;
            let mut bounds = (0, 0, 0, 0);
            ops.exec(TileCmd::RowMtPrepareDecodeTile(
                next_job.tile_row,
                next_job.tile_col,
                &mut bounds,
            ));
            let (row_start, _row_end, col_start, col_end) = bounds;
            let sb_cols_in_tile = ops.query(TileQuery::SbColsInTile(tile_idx));
            let sb_row_in_tile = (next_job.mi_row - row_start) >> info.mib_size_log2;
            let mut sb_col_in_tile = 0;
            let mut mi_col = col_start;
            while mi_col < col_end {
                let off = cb_buf_offset(&info, next_job.mi_row, mi_col);
                ops.exec(TileCmd::SetCbBuffer(true, info.num_planes as usize, off));
                ops.exec(TileCmd::RowMtSyncRead(
                    tile_idx,
                    sb_row_in_tile,
                    sb_col_in_tile,
                ));
                if ops.query(TileQuery::RowMtExit) == 0 {
                    decode_partition_core(ops, &info, next_job.mi_row, mi_col, info.sb_size, 0x2);
                }
                ops.exec(TileCmd::RowMtSyncWrite(
                    tile_idx,
                    sb_row_in_tile,
                    sb_col_in_tile,
                    sb_cols_in_tile,
                ));
                mi_col += info.mib_size;
                sb_col_in_tile += 1;
            }
            ops.exec(TileCmd::RowMtAdjustWorking(tile_idx, -1));
        }
        i32::from(!ops.is_corrupted())
    }

    pub(super) struct RowMtPicker {
        min_threads_working: i32,
        max_mis_to_decode: i32,
        best_row: i32,
        best_col: i32,
    }

    impl RowMtPicker {
        #[inline]
        pub(super) fn new() -> Self {
            Self {
                min_threads_working: i32::MAX,
                max_mis_to_decode: 0,
                best_row: -1,
                best_col: -1,
            }
        }

        #[inline]
        pub(super) fn consider(
            &mut self,
            r: i32,
            c: i32,
            working: i32,
            waiting: i32,
            to_decode: i32,
            max_workers: i32,
        ) {
            c_assert!(
                to_decode >= waiting,
                c"num_mis_to_decode >= num_mis_waiting_for_decode",
                c"upstream/aom/av1/decoder/decodeframe.c",
                3178,
                c"get_next_job_info"
            );
            if waiting > 0 {
                if working < self.min_threads_working {
                    self.min_threads_working = working;
                    self.max_mis_to_decode = 0;
                }
                if working == self.min_threads_working
                    && to_decode > self.max_mis_to_decode
                    && working < max_workers
                {
                    self.max_mis_to_decode = to_decode;
                    self.best_row = r;
                    self.best_col = c;
                }
            }
        }

        #[inline]
        pub(super) fn finish(&self) -> Option<(i32, i32)> {
            (self.best_row != -1 && self.best_col != -1).then_some((self.best_row, self.best_col))
        }
    }
}

mod env {
    use super::core::{self, FrameOps, HeaderOps, TileOps};
    use super::*;
    use crate::av1::common::blockd::get_plane_block_size;
    use crate::av1::common::common_data::{
        block_size_high, block_size_wide, mi_size_high, mi_size_wide, tx_size_2d, tx_size_high,
        tx_size_high_log2, tx_size_high_unit, tx_size_wide, tx_size_wide_log2, tx_size_wide_unit,
    };
    use crate::platform::{sync_op, SyncOp};

    #[cold]
    #[inline(never)]
    fn oob_panic(msg: &'static str) -> ! {
        panic!("{msg}")
    }

    #[inline]
    fn check_sub8x8_mi_bounds(
        mi_row: i32,
        mi_col: i32,
        row: i32,
        col: i32,
        mr: i32,
        mc: i32,
        st: i32,
        gsz: i32,
        b4_w: i32,
        b4_h: i32,
    ) -> isize {
        if !(b4_w > 0
            && b4_h > 0
            && b4_w <= MAX_SB_SIZE
            && b4_h <= MAX_SB_SIZE
            && st > 0
            && mr > 0
            && mc > 0)
        {
            oob_panic("PrepSub8x8 invalid block or grid dims");
        }
        let abs_r = i64::from(mi_row)
            .checked_add(i64::from(row))
            .unwrap_or_else(|| oob_panic("PrepSub8x8 row overflow"));
        let abs_c = i64::from(mi_col)
            .checked_add(i64::from(col))
            .unwrap_or_else(|| oob_panic("PrepSub8x8 col overflow"));
        let abs_idx = abs_r
            .checked_mul(i64::from(st))
            .and_then(|v| v.checked_add(abs_c))
            .unwrap_or_else(|| oob_panic("PrepSub8x8 grid index overflow"));
        if !(abs_r >= 0
            && abs_c >= 0
            && abs_r < i64::from(mr)
            && abs_c < i64::from(mc)
            && abs_idx >= 0
            && abs_idx < i64::from(gsz))
        {
            oob_panic("PrepSub8x8 mi offset out of bounds");
        }
        i64::from(row)
            .checked_mul(i64::from(st))
            .and_then(|v| v.checked_add(i64::from(col)))
            .and_then(|v| isize::try_from(v).ok())
            .unwrap_or_else(|| oob_panic("PrepSub8x8 mi offset overflow"))
    }

    #[inline]
    fn check_get_partition_bounds(
        r: i32,
        c: i32,
        bs: BLOCK_SIZE,
        mi_rows: i32,
        mi_cols: i32,
        st: i32,
        gsz: i32,
    ) -> isize {
        if !(r >= 0
            && c >= 0
            && r < mi_rows
            && c < mi_cols
            && (bs as usize) < BLOCK_SIZES_ALL as usize
            && st > 0)
        {
            oob_panic("GetPartition coords out of bounds");
        }
        let (st64, gsz64) = (i64::from(st), i64::from(gsz));
        let off = i64::from(r)
            .checked_mul(st64)
            .and_then(|v| v.checked_add(i64::from(c)))
            .unwrap_or_else(|| oob_panic("GetPartition offset overflow"));
        if !(off >= 0 && off < gsz64) {
            oob_panic("GetPartition index exceeds mi_grid_size");
        }
        if (bs as i32) > BLOCK_8X8 as i32 {
            let bw2 = i64::from(mi_size_wide[bs as usize]) / 2;
            let bh2 = i64::from(mi_size_high[bs as usize]) / 2;
            if i64::from(r) + bw2 < i64::from(mi_rows) && i64::from(c) + bh2 < i64::from(mi_cols) {
                let ok_r = off.checked_add(bw2).is_some_and(|e| e < gsz64);
                let ok_d = bh2
                    .checked_mul(st64)
                    .and_then(|v| off.checked_add(v))
                    .is_some_and(|e| e < gsz64);
                if !(ok_r && ok_d) {
                    oob_panic("GetPartition neighbor exceeds mi_grid_size");
                }
            }
        }
        isize::try_from(off).unwrap_or_else(|_| oob_panic("GetPartition offset isize overflow"))
    }

    pub(super) fn decode_mc_ptr(p: *mut u8, hbd: bool) -> *mut ::core::ffi::c_void {
        if !hbd {
            p.cast()
        } else if p.is_null() {
            ::core::ptr::null_mut()
        } else {
            ::core::ptr::with_exposed_provenance_mut::<u16>((p as usize) << 1).cast()
        }
    }

    // SAFETY: caller guarantees each `bufs[p]` with positive dimensions points to
    // `heights[uv]` rows of `widths[uv]` samples at stride `strides[uv]` (tagged for HBD).
    unsafe fn fill_neutral_grey_planes(
        hbd: bool,
        val: u16,
        only_chroma: i32,
        heights: [i32; 2],
        widths: [i32; 2],
        strides: [i32; 2],
        bufs: [*mut u8; 3],
    ) {
        for p in only_chroma..MAX_MB_PLANE {
            let uv = usize::from(p > 0);
            let (h, w_i, s, raw) = (
                heights[uv],
                widths[uv],
                strides[uv] as isize,
                bufs[p as usize],
            );
            if h <= 0 || w_i <= 0 {
                continue;
            }
            assert!(!raw.is_null());
            let w = w_i as usize;
            for r in 0..h {
                if hbd {
                    let b = ::core::ptr::with_exposed_provenance_mut::<u16>((raw as usize) << 1)
                        .wrapping_offset(r as isize * s);
                    core::fill_neutral_grey_row_u16(
                        ::core::slice::from_raw_parts_mut(b.cast(), w),
                        val,
                    );
                } else {
                    let b = raw.wrapping_offset(r as isize * s);
                    core::fill_neutral_grey_row_u8(::core::slice::from_raw_parts_mut(b.cast(), w));
                }
            }
        }
    }

    #[derive(Copy, Clone)]
    enum ErrTarget {
        Any,
        Cm,
        Pbi,
    }

    #[derive(Copy, Clone)]
    enum HdrFb {
        Cur,
        PoolIdx(i32),
    }

    #[derive(Copy, Clone)]
    enum RefDecTarget {
        RefMap(usize),
        PoolIdx(i32),
    }

    pub(super) struct HeaderEnv {
        pbi: *mut AV1Decoder,
        cm: *mut AV1_COMMON,
        rb: *mut aom_read_bit_buffer,
    }

    impl HeaderEnv {
        // SAFETY: caller guarantees `pbi` and `rb` are valid and exclusively owned on the
        // main thread during single-threaded frame-header parsing (no tile workers active).
        #[inline]
        pub(super) unsafe fn new(pbi: *mut AV1Decoder, rb: *mut aom_read_bit_buffer) -> Self {
            assert!(!pbi.is_null() && !rb.is_null());
            Self {
                pbi,
                cm: &raw mut (*pbi).common,
                rb,
            }
        }

        fn xd_ptr(&self) -> *mut MACROBLOCKD {
            self.pbi
                .wrapping_byte_add(::core::mem::offset_of!(AV1Decoder, dcb.xd))
                .cast()
        }

        fn err_ptr(&mut self, target: ErrTarget) -> *mut aom_internal_error_info {
            let pbi_err = self
                .pbi
                .wrapping_byte_add(::core::mem::offset_of!(AV1Decoder, error))
                .cast();
            match target {
                ErrTarget::Pbi => pbi_err,
                ErrTarget::Cm => self.with_pbi(|p| p.common.error),
                ErrTarget::Any => {
                    let cm_err = self.with_pbi(|p| p.common.error);
                    if !cm_err.is_null() {
                        cm_err
                    } else {
                        pbi_err
                    }
                }
            }
        }

        fn with_cur_frame<R>(&mut self, f: impl FnOnce(&mut RefCntBuffer) -> R) -> R {
            // SAFETY: `(*self.cm).cur_frame` is null-checked and exclusively owned during header setup.
            unsafe {
                let cf = (*self.cm).cur_frame;
                assert!(!cf.is_null());
                f(&mut *cf)
            }
        }

        fn resolve_fb(&mut self, target: HdrFb) -> *mut RefCntBuffer {
            match target {
                HdrFb::Cur => {
                    let cf = self.with_pbi(|p| p.common.cur_frame);
                    assert!(!cf.is_null());
                    cf
                }
                HdrFb::PoolIdx(bi) => {
                    let pool = self.with_pbi(|p| p.common.buffer_pool);
                    assert!(!pool.is_null());
                    // SAFETY: `pool` is non-null; bounds-checks `bi` against `num_frame_bufs`.
                    unsafe {
                        assert!(
                            bi >= 0
                                && bi < i32::from((*pool).num_frame_bufs)
                                && !(*pool).frame_bufs.is_null()
                        );
                        (*pool).frame_bufs.offset(bi as isize)
                    }
                }
            }
        }

        fn set_buf_neutral_grey(&mut self, target: HdrFb, only_chroma: i32) {
            let (hbd, val) = self.with_seq(|s| {
                (
                    s.use_highbitdepth != 0,
                    1u16 << (s.bit_depth as u32).wrapping_sub(1),
                )
            });
            let fb = self.resolve_fb(target);
            // SAFETY: `fb` is validated by `resolve_fb` and exclusively owned here.
            unsafe {
                let b = &(*fb).buf;
                fill_neutral_grey_planes(
                    hbd,
                    val,
                    only_chroma,
                    b.c2rust_unnamed_2.crop_heights,
                    b.c2rust_unnamed_1.crop_widths,
                    b.c2rust_unnamed_3.strides,
                    b.c2rust_unnamed_4.buffers,
                );
            }
        }

        fn realloc_fb(&mut self, target: HdrFb, w: i32, h: i32, b: i32) -> bool {
            let (sx, sy, hbd) =
                self.with_seq(|s| (s.subsampling_x, s.subsampling_y, s.use_highbitdepth as i32));
            let align = self.with_pbi(|p| p.common.features.byte_alignment);
            let mut fail = false;
            self.ffi(HdrFfi::ReallocFb(
                target,
                [w, h, sx, sy, hbd, b, align],
                &mut fail,
            ));
            fail
        }

        fn ffi(&mut self, op: HdrFfi<'_>) {
            use super::{
                aom_internal_error as f_err, aom_realloc_frame_buffer as f_rfb,
                av1_alloc_above_context_buffers as f_aac, av1_alloc_context_buffers as f_acb,
                av1_calculate_scaled_superres_size as f_sr, av1_check_trailing_bits as f_tb,
                av1_free_above_context_buffers as f_fac, av1_get_shear_params as f_sh,
                av1_init_mi_buffers as f_imi, av1_set_frame_refs as f_sfr,
                av1_zero_unused_internal_frame_buffers as f_zuf, decrease_ref_count as f_drc,
                ensure_mv_buffer as f_emv, get_free_fb as f_gfb,
                get_primary_ref_frame_buf as f_prf, get_ref_frame_buf as f_rf,
                get_ref_scale_factors as f_rsf,
            };
            use HdrFfi as F;
            let (pbi, cm, rb) = (self.pbi, self.cm, self.rb);
            let ep = match op {
                F::Raise(t, _, _) | F::RaiseDim(t, _, _, _) | F::RaiseFg(t, _, _) => {
                    self.err_ptr(t)
                }
                _ => ::core::ptr::null_mut(),
            };
            let fb_p = match op {
                F::ReallocFb(t, _, _) => self.resolve_fb(t),
                F::DecRef(RefDecTarget::PoolIdx(bi)) => self.resolve_fb(HdrFb::PoolIdx(bi)),
                _ => ::core::ptr::null_mut(),
            };
            let o = |off| cm.wrapping_byte_add(off);
            let mp: *mut CommonModeInfoParams =
                o(::core::mem::offset_of!(AV1_COMMON, mi_params)).cast();
            let ac: *mut CommonContexts =
                o(::core::mem::offset_of!(AV1_COMMON, above_contexts)).cast();
            let cfp: *mut *mut RefCntBuffer =
                o(::core::mem::offset_of!(AV1_COMMON, cur_frame)).cast();
            let rri: *mut i32 = o(::core::mem::offset_of!(AV1_COMMON, remapped_ref_idx)).cast();
            let (ec, eu) = (AOM_CODEC_CORRUPT_FRAME, AOM_CODEC_UNSUP_BITSTREAM);
            let df = c"Dimensions of %dx%d beyond allowed size of %u.".as_ptr();
            let ff =
                c"Invalid film grain reference idx %d. ref_frame_idx = {%d, %d, %d, %d, %d, %d, %d}"
                    .as_ptr();
            let (pl, cf, pf, fc, dfc, mr, mc, tr, smb, smi, s_ud) = self.with_pbi(|p| {
                let c = &p.common;
                (
                    c.buffer_pool,
                    c.cur_frame,
                    c.prev_frame,
                    c.fc,
                    c.default_frame_context,
                    c.mi_params.mi_rows,
                    c.mi_params.mi_cols,
                    c.tiles.rows,
                    c.mi_params.set_mb_mi,
                    c.mi_params.setup_mi,
                    c.seg.update_data,
                )
            });
            let (clear_n, rf_fb, rf_b, rf_r) = match op {
                F::ClearSegMapBuf => (
                    self.with_cur_frame(|c| {
                        if c.seg_map.is_null() {
                            0
                        } else {
                            assert!(c.mi_rows >= 0 && c.mi_cols >= 0);
                            (c.mi_rows as usize)
                                .checked_mul(c.mi_cols as usize)
                                .expect("overflow")
                        }
                    }),
                    ::core::ptr::null_mut(),
                    ::core::ptr::null_mut(),
                    ::core::ptr::null_mut(),
                ),
                F::DecRef(RefDecTarget::RefMap(i)) | F::AssignCurFromRefMap(i) => {
                    assert!(i < 8);
                    (
                        0,
                        self.with_pbi(|p| p.common.ref_frame_map[i]),
                        ::core::ptr::null_mut(),
                        ::core::ptr::null_mut(),
                    )
                }
                F::DecRef(RefDecTarget::PoolIdx(_)) => {
                    (0, fb_p, ::core::ptr::null_mut(), ::core::ptr::null_mut())
                }
                F::Pool(_) | F::ZeroUnusedIntFb => {
                    assert!(!pl.is_null());
                    (
                        0,
                        ::core::ptr::null_mut(),
                        ::core::ptr::null_mut(),
                        ::core::ptr::null_mut(),
                    )
                }
                F::ReallocFb(..) => {
                    assert!(!pl.is_null());
                    (
                        0,
                        ::core::ptr::null_mut(),
                        fb_p.wrapping_byte_add(::core::mem::offset_of!(RefCntBuffer, buf))
                            .cast::<YV12_BUFFER_CONFIG>(),
                        fb_p.wrapping_byte_add(::core::mem::offset_of!(
                            RefCntBuffer,
                            raw_frame_buffer
                        ))
                        .cast::<aom_codec_frame_buffer_t>(),
                    )
                }
                F::CopyFc(..) => {
                    assert!(!fc.is_null());
                    (
                        0,
                        ::core::ptr::null_mut(),
                        ::core::ptr::null_mut(),
                        ::core::ptr::null_mut(),
                    )
                }
                _ => (
                    0,
                    ::core::ptr::null_mut(),
                    ::core::ptr::null_mut(),
                    ::core::ptr::null_mut(),
                ),
            };
            use ::core::ptr::{null_mut, write_bytes};
            // SAFETY: single-threaded header setup; all targets are validated before deref.
            unsafe {
                match op {
                    F::Raise(_, c, m) => raise_error(ep, c, m),
                    F::RaiseDim(_, w, h, l) => f_err(ep, ec, df, w, h, l),
                    F::RaiseFg(_, i, r) => {
                        f_err(ep, eu, ff, i, r[0], r[1], r[2], r[3], r[4], r[5], r[6])
                    }
                    F::Cm(f) => f(cm),
                    F::Pool(f) => f(pl),
                    F::DecRef(_) => f_drc(rf_fb, pl),
                    F::ZeroUnusedIntFb => f_zuf(&raw mut (*pl).int_frame_buffers),
                    F::AssignCurFromRefMap(_) => assign_frame_buffer_p(cfp, rf_fb),
                    F::GetFreeFb(out) => *out = f_gfb(cm),
                    F::ReallocFb(_, a, f) => {
                        let (cb, pv) = ((*pl).get_fb_cb, (*pl).cb_priv);
                        let res = f_rfb(
                            rf_b, a[0], a[1], a[2], a[3], a[4], a[5], a[6], rf_r, cb, pv, false, 0,
                        );
                        *f = res != 0;
                    }
                    F::AllocCtx(w, h, f) => *f = f_acb(cm, w, h, BLOCK_4X4) != 0,
                    F::SetMbMi(w, h) => smb.expect("non-null")(mp, w, h, BLOCK_4X4),
                    F::InitMi => f_imi(mp),
                    F::EnsureMv => f_emv(cf, cm),
                    F::Superres(d, w, h) => f_sr(w, h, d),
                    F::ReadRefDims(rf, out) => {
                        let p = f_rf(cm, rf);
                        if !p.is_null() {
                            let b = &(*p).buf;
                            let (u1, u2) = (
                                b.c2rust_unnamed_1.c2rust_unnamed,
                                b.c2rust_unnamed_2.c2rust_unnamed,
                            );
                            *out = Some((
                                u1.y_crop_width,
                                u2.y_crop_height,
                                b.render_width,
                                b.render_height,
                            ));
                        }
                    }
                    F::SetFrameRefs(l, g) => f_sfr(cm, rri, l, g),
                    F::SetupSf(rf, w, h, ok) => {
                        let (p, sf) = (f_rf(cm, rf).as_ref().expect("rf"), &mut *f_rsf(cm, rf));
                        let (u1, u2) = (
                            p.buf.c2rust_unnamed_1.c2rust_unnamed,
                            p.buf.c2rust_unnamed_2.c2rust_unnamed,
                        );
                        setup_scale_factors_for_frame(sf, u1.y_crop_width, u2.y_crop_height, w, h);
                        *ok = is_valid_scale(sf);
                    }
                    F::ReallocAbove(np, f) => {
                        f_fac(ac);
                        *f = f_aac(ac, tr, mc, np) != 0;
                    }
                    F::ClearSegMapBuf => {
                        if clear_n != 0 {
                            write_bytes((*cf).seg_map, 0, clear_n);
                        }
                    }
                    F::CopySegFromPrev => {
                        let same = !pf.is_null() && mr == (*pf).mi_rows && mc == (*pf).mi_cols;
                        (*cm).last_frame_seg_map = if same { (*pf).seg_map } else { null_mut() };
                        if s_ud == 0 && !pf.is_null() {
                            copy_segfeatures(&mut (*cm).seg, &(*pf).seg);
                        }
                    }
                    F::GetShear(p, ok) => *ok = f_sh(p as *mut WarpedMotionParams) != 0,
                    F::CheckTrail => {
                        f_tb(pbi, rb);
                    }
                    F::SetupMi => smi.expect("non-null")(mp),
                    F::CopyFc(d, ok) => {
                        let src = if d {
                            dfc
                        } else {
                            let p = f_prf(cm);
                            assert!(!p.is_null());
                            &raw const (*p).frame_context
                        };
                        assert!(!src.is_null());
                        *fc = *src;
                        *ok = (*fc).initialized != 0;
                    }
                }
            }
        }
    }

    enum HdrFfi<'a> {
        Raise(ErrTarget, aom_codec_err_t, &'a [u8]),
        RaiseDim(ErrTarget, i32, i32, u32),
        RaiseFg(ErrTarget, i32, [i32; 7]),
        Cm(unsafe extern "C-unwind" fn(*mut AV1_COMMON)),
        Pool(unsafe extern "C-unwind" fn(*mut BufferPool)),
        DecRef(RefDecTarget),
        ZeroUnusedIntFb,
        AssignCurFromRefMap(usize),
        GetFreeFb(&'a mut i32),
        ReallocFb(HdrFb, [i32; 7], &'a mut bool),
        AllocCtx(i32, i32, &'a mut bool),
        SetMbMi(i32, i32),
        InitMi,
        EnsureMv,
        Superres(i32, &'a mut i32, &'a mut i32),
        ReadRefDims(MV_REFERENCE_FRAME, &'a mut Option<(i32, i32, i32, i32)>),
        SetFrameRefs(i32, i32),
        SetupSf(MV_REFERENCE_FRAME, i32, i32, &'a mut bool),
        ReallocAbove(i32, &'a mut bool),
        ClearSegMapBuf,
        CopySegFromPrev,
        GetShear(&'a mut WarpedMotionParams, &'a mut bool),
        CheckTrail,
        SetupMi,
        CopyFc(bool, &'a mut bool),
    }

    impl core::HeaderOps for HeaderEnv {
        #[inline]
        fn with_cursor<R>(
            &mut self,
            f: impl FnOnce(&mut core::BitCursor<'_, &mut dyn FnMut()>) -> R,
        ) -> R {
            // SAFETY: `self.rb` is valid and exclusively owned by `self` for this call.
            unsafe { with_bit_cursor(self.rb, f) }
        }

        #[inline]
        fn with_pbi<R>(&mut self, f: impl FnOnce(&mut AV1Decoder) -> R) -> R {
            // SAFETY: single-threaded header parsing; `self.pbi` has exclusive access during `f`.
            unsafe { f(&mut *self.pbi) }
        }

        #[inline]
        fn with_seq<R>(&self, f: impl FnOnce(&SequenceHeader) -> R) -> R {
            // SAFETY: `(*self.cm).seq_params` is valid and immutable during frame-header parsing.
            unsafe {
                let s = (*self.cm).seq_params;
                assert!(!s.is_null());
                f(&*s)
            }
        }

        fn cur_frame_set(&mut self, set: core::CurFrameSet) {
            use core::CurFrameSet as S;
            self.with_cur_frame(|cf| match set {
                S::DefaultLfDeltas => {
                    av1_set_default_ref_deltas(&mut cf.ref_deltas);
                    av1_set_default_mode_deltas(&mut cf.mode_deltas);
                }
                S::GlobalMotion(gm) => cf.global_motion = gm,
                S::ResetGlobalMotion => {
                    for i in (LAST_FRAME as usize)..=(ALTREF_FRAME as usize) {
                        cf.global_motion[i] = default_warp_params;
                    }
                }
                S::FilmGrain(fg) => cf.film_grain_params = fg,
                S::ShowableFrame(v) => cf.showable_frame = v,
                S::FilmGrainPresent(v) => cf.film_grain_params_present = v,
                S::FrameType(ft) => cf.frame_type = ft,
                S::BufColorMetadata {
                    bit_depth,
                    color_primaries,
                    transfer_characteristics,
                    matrix_coefficients,
                    monochrome,
                    chroma_sample_position,
                    color_range,
                    render_width,
                    render_height,
                } => {
                    cf.buf.bit_depth = bit_depth;
                    cf.buf.color_primaries = color_primaries;
                    cf.buf.transfer_characteristics = transfer_characteristics;
                    cf.buf.matrix_coefficients = matrix_coefficients;
                    cf.buf.monochrome = monochrome;
                    cf.buf.chroma_sample_position = chroma_sample_position;
                    cf.buf.color_range = color_range;
                    cf.buf.render_width = render_width;
                    cf.buf.render_height = render_height;
                }
            });
        }

        fn query(&mut self, q: core::HeaderQuery) -> i32 {
            use core::HeaderQuery as Q;
            match q {
                Q::RefMapNonNull(i) => {
                    return self.with_pbi(|p| {
                        i32::from(
                            i < p.common.ref_frame_map.len()
                                && !p.common.ref_frame_map[i].is_null(),
                        )
                    });
                }
                Q::NumPlanes => return self.with_seq(num_planes_from_seq),
                Q::FrameIsIntraOnly => {
                    return self.with_pbi(|p| i32::from(is_intra_only_frame(&p.common)))
                }
                Q::FrameIsSframe => return self.with_pbi(|p| i32::from(is_sframe(&p.common))),
                Q::SuperresScaled => {
                    return self.with_pbi(|p| {
                        i32::from(superres_scaled(
                            p.common.width,
                            p.common.superres_upscaled_width,
                        ))
                    });
                }
                Q::IsMinTileWidthSatisfied => {
                    return self.with_pbi(|p| {
                        i32::from(is_min_tile_width_satisfied(
                            &p.common.tiles,
                            superres_scaled(p.common.width, p.common.superres_upscaled_width),
                        ))
                    });
                }
                Q::MightAllowRefFrameMvs => {
                    let sp = self.with_seq(|s| *s);
                    return self.with_pbi(|p| i32::from(might_allow_ref_frame_mvs(&p.common, &sp)));
                }
                Q::MightAllowWarpedMotion => {
                    let sp = self.with_seq(|s| *s);
                    return self.with_pbi(|p| i32::from(might_allow_warped_motion(&p.common, &sp)));
                }
                Q::GetQindex(sid, bq) => {
                    return self.with_pbi(|p| get_qindex(&p.common.seg, sid, bq))
                }
                Q::UseQmatrix(sid) => {
                    return self.with_pbi(|p| {
                        i32::from(use_qmatrix(&p.common.quant_params, &p.dcb.xd, sid))
                    });
                }
                Q::ValidRefFrameSize(rf, w, h) => {
                    let mut d = None;
                    self.ffi(HdrFfi::ReadRefDims(rf, &mut d));
                    let (rw, rh, _, _) = d.expect("valid ref frame");
                    return valid_ref_frame_size(rw, rh, w, h);
                }
                _ => {}
            }
            let seq = if matches!(q, Q::ValidRefFrameImgFmt(_)) {
                self.with_seq(|s| (s.bit_depth, s.subsampling_x, s.subsampling_y))
            } else {
                (0, 0, 0)
            };
            let (cm, xd, rb) = (self.cm, self.xd_ptr(), self.rb);
            // SAFETY: single-threaded header parsing; raw pointers are validated before deref.
            unsafe {
                match q {
                    Q::IsCodedLossless => is_coded_lossless(cm, xd),
                    Q::PrimaryRefNonNull => {
                        let p = get_primary_ref_frame_buf(cm);
                        (*cm).prev_frame = p;
                        i32::from(!p.is_null())
                    }
                    Q::RbBytesRead => aom_rb_bytes_read(&*rb) as i32,
                    Q::ValidRefFrameImgFmt(rf) => {
                        let b = &(*get_ref_frame_buf(cm, rf).as_ref().expect("rf")).buf;
                        i32::from(core::valid_ref_frame_img_fmt(
                            b.bit_depth as aom_bit_depth_t,
                            b.subsampling_x,
                            b.subsampling_y,
                            seq.0,
                            seq.1,
                            seq.2,
                        ))
                    }
                    _ => unreachable!(),
                }
            }
        }

        fn exec(&mut self, cmd: core::HeaderCmd<'_>) {
            use core::HeaderCmd as H;
            use HdrFfi as F;
            match cmd {
                H::Raise(c, m) => self.ffi(F::Raise(ErrTarget::Any, c, m)),
                H::RaiseDimLimit(w, h, l) => self.ffi(F::RaiseDim(ErrTarget::Cm, w, h, l)),
                H::RaiseInvalidFgRef(i, r) => self.ffi(F::RaiseFg(ErrTarget::Cm, i, r)),
                H::ResetFrameBuffers => {
                    self.ffi(F::Pool(lock_buffer_pool));
                    for i in 0..8 {
                        self.ffi(F::DecRef(RefDecTarget::RefMap(i)));
                        self.with_pbi(|p| p.common.ref_frame_map[i] = ::core::ptr::null_mut());
                    }
                    let (cur, pool) = self.with_pbi(|p| (p.common.cur_frame, p.common.buffer_pool));
                    let cur_rc = self.with_cur_frame(|cf| cf.ref_count);
                    c_assert!(
                        cur_rc == 1,
                        c"cm->cur_frame->ref_count == 1",
                        c"upstream/aom/av1/decoder/decodeframe.c",
                        4553,
                        c"reset_frame_buffers"
                    );
                    assert!(!pool.is_null());
                    // SAFETY: pool lock held; resets order hints on unused frame buffers in `pool.frame_bufs`.
                    unsafe {
                        for i in 0..((*pool).num_frame_bufs as isize) {
                            let fb = (*pool).frame_bufs.offset(i);
                            if !((*fb).ref_count > 0 && fb != cur) {
                                ((*fb).order_hint, (*fb).ref_order_hints) = (0, [0; 7]);
                            }
                        }
                    }
                    self.ffi(F::ZeroUnusedIntFb);
                    self.ffi(F::Pool(unlock_buffer_pool));
                }
                H::ResetRefFrameMap => {
                    for i in 0..8 {
                        self.ffi(F::DecRef(RefDecTarget::RefMap(i)));
                        self.with_pbi(|p| p.common.ref_frame_map[i] = ::core::ptr::null_mut());
                    }
                }
                H::ShowExistingFrameSwap(idx) => {
                    let fts = self.with_pbi(|p| {
                        assert!(idx < p.common.ref_frame_map.len());
                        p.common.ref_frame_map[idx]
                    });
                    assert!(!fts.is_null());
                    self.ffi(F::Pool(lock_buffer_pool));
                    let cur_ok = self.with_cur_frame(|cf| {
                        cf.ref_count == 1 && cf.raw_frame_buffer.data.is_null()
                    });
                    // SAFETY: `fts` is non-null from `ref_frame_map[idx]` under buffer pool lock.
                    let (rc, ft, oh, sh, fg) = unsafe {
                        (
                            (*fts).ref_count,
                            (*fts).frame_type,
                            (*fts).order_hint,
                            (*fts).showable_frame,
                            (*fts).film_grain_params,
                        )
                    };
                    c_assert!(
                        rc > 0 && cur_ok,
                        c"valid show_existing_frame buffer state",
                        c"upstream/aom/av1/decoder/decodeframe.c",
                        4639,
                        c"read_uncompressed_header"
                    );
                    self.ffi(F::AssignCurFromRefMap(idx));
                    let reset = i32::from(ft as i32 == KEY_FRAME as i32);
                    self.with_pbi(|p| p.reset_decoder_state = reset);
                    self.ffi(F::Pool(unlock_buffer_pool));
                    self.with_pbi(|p| {
                        p.common.lf.filter_level = [0, 0];
                        p.common.show_frame = 1;
                        p.common.current_frame.order_hint = oh;
                        p.common.film_grain_params = fg;
                    });
                    if sh == 0 {
                        self.ffi(F::Raise(
                            ErrTarget::Pbi,
                            AOM_CODEC_UNSUP_BITSTREAM,
                            b"Buffer does not contain a showable frame\0",
                        ));
                    }
                    if reset != 0 {
                        self.with_cur_frame(|cf| cf.showable_frame = 0);
                    }
                }
                H::AllocErrorResilientRef(ri, oh) => {
                    let buf = self.with_pbi(|p| {
                        assert!(ri < p.common.ref_frame_map.len());
                        p.common.ref_frame_map[ri]
                    });
                    let need = if buf.is_null() {
                        true
                    } else {
                        // SAFETY: `buf` is non-null and live in `ref_frame_map`.
                        let cur_oh = unsafe { (*buf).order_hint };
                        oh != cur_oh
                    };
                    if need {
                        if !buf.is_null() {
                            self.ffi(F::Pool(lock_buffer_pool));
                            self.ffi(F::DecRef(RefDecTarget::RefMap(ri)));
                            self.ffi(F::Pool(unlock_buffer_pool));
                            self.with_pbi(|p| p.common.ref_frame_map[ri] = ::core::ptr::null_mut());
                        }
                        let mut bi = 0;
                        self.ffi(F::GetFreeFb(&mut bi));
                        if bi == INVALID_IDX {
                            self.ffi(F::Raise(
                                ErrTarget::Pbi,
                                AOM_CODEC_MEM_ERROR,
                                b"Unable to find free frame buffer\0",
                            ));
                        }
                        let new_buf = self.resolve_fb(HdrFb::PoolIdx(bi));
                        let (mw, mh) = self.with_seq(|s| (s.max_frame_width, s.max_frame_height));
                        self.ffi(F::Pool(lock_buffer_pool));
                        let fail =
                            self.realloc_fb(HdrFb::PoolIdx(bi), mw, mh, AOM_BORDER_IN_PIXELS);
                        if fail {
                            self.ffi(F::DecRef(RefDecTarget::PoolIdx(bi)));
                            self.ffi(F::Pool(unlock_buffer_pool));
                            self.ffi(F::Raise(
                                ErrTarget::Pbi,
                                AOM_CODEC_MEM_ERROR,
                                b"Failed to allocate frame buffer\0",
                            ));
                        }
                        self.ffi(F::Pool(unlock_buffer_pool));
                        self.set_buf_neutral_grey(HdrFb::PoolIdx(bi), 0);
                        self.with_pbi(|p| {
                            p.valid_for_referencing[ri] = 1;
                            p.common.ref_frame_map[ri] = new_buf;
                        });
                        // SAFETY: `new_buf` is newly allocated and exclusively owned here.
                        unsafe {
                            (*new_buf).order_hint = oh;
                        }
                    }
                }
                H::CalcSuperresSize(w, h, d) => self.ffi(F::Superres(d, w, h)),
                H::ResizeContextBuffers(w, h) => {
                    let (cw, ch, cc, cr) = self.with_pbi(|p| {
                        (
                            p.common.width,
                            p.common.height,
                            p.common.mi_params.mi_cols,
                            p.common.mi_params.mi_rows,
                        )
                    });
                    if cw != w || ch != h {
                        if ((w + 3) >> 2) > cc || ((h + 3) >> 2) > cr {
                            let mut fail = false;
                            self.ffi(F::AllocCtx(w, h, &mut fail));
                            if fail {
                                self.with_pbi(|p| {
                                    p.common.width = 0;
                                    p.common.height = 0;
                                });
                                self.ffi(F::Raise(
                                    ErrTarget::Cm,
                                    AOM_CODEC_MEM_ERROR,
                                    b"Failed to allocate context buffers\0",
                                ));
                            }
                        } else {
                            self.ffi(F::SetMbMi(w, h));
                        }
                        self.ffi(F::InitMi);
                        self.with_pbi(|p| {
                            p.common.width = w;
                            p.common.height = h;
                        });
                    }
                    self.ffi(F::EnsureMv);
                    let (fw, fh) = self.with_pbi(|p| (p.common.width, p.common.height));
                    self.with_cur_frame(|cf| {
                        cf.width = fw;
                        cf.height = fh;
                    });
                }
                H::SetupBufferPool => {
                    let (w, h, rw, rh) = self.with_pbi(|p| {
                        (
                            p.common.width,
                            p.common.height,
                            p.common.render_width,
                            p.common.render_height,
                        )
                    });
                    self.ffi(F::Pool(lock_buffer_pool));
                    let fail = self.realloc_fb(HdrFb::Cur, w, h, AOM_DEC_BORDER_IN_PIXELS);
                    self.ffi(F::Pool(unlock_buffer_pool));
                    if fail {
                        self.ffi(F::Raise(
                            ErrTarget::Cm,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate frame buffer\0",
                        ));
                    }
                    let s = self.with_seq(|s| *s);
                    self.with_cur_frame(|cf| {
                        let b = &mut cf.buf;
                        b.bit_depth = s.bit_depth as u32;
                        b.color_primaries = s.color_primaries;
                        b.transfer_characteristics = s.transfer_characteristics;
                        b.matrix_coefficients = s.matrix_coefficients;
                        b.monochrome = s.monochrome;
                        b.chroma_sample_position = s.chroma_sample_position;
                        b.color_range = s.color_range as aom_color_range_t;
                        b.render_width = rw;
                        b.render_height = rh;
                    });
                }
                H::ReadRefDims(rf, o) => self.ffi(F::ReadRefDims(rf, o)),
                H::SetFrameRefs(l, g) => self.ffi(F::SetFrameRefs(l, g)),
                H::SetupScaleFactors(rf, w, h) => {
                    let mut ok = false;
                    self.ffi(F::SetupSf(rf, w, h, &mut ok));
                    if !ok {
                        self.ffi(F::Raise(
                            ErrTarget::Pbi,
                            AOM_CODEC_UNSUP_BITSTREAM,
                            b"Reference frame has invalid dimensions\0",
                        ));
                    }
                }
                H::SetupFrameBufRefsAndSignBias => {
                    self.ffi(F::Cm(av1_setup_frame_buf_refs));
                    self.ffi(F::Cm(av1_setup_frame_sign_bias));
                }
                H::TileLimits => {
                    let s = self.with_seq(|s| *s);
                    self.with_pbi(|p| {
                        let (mr, mc) = (p.common.mi_params.mi_rows, p.common.mi_params.mi_cols);
                        get_tile_limits(&s, mr, mc, &mut p.common.tiles);
                    });
                }
                H::CalcTileCols => {
                    let s = self.with_seq(|s| *s);
                    self.with_pbi(|p| {
                        let (mr, mc) = (p.common.mi_params.mi_rows, p.common.mi_params.mi_cols);
                        calculate_tile_cols(&s, mr, mc, &mut p.common.tiles);
                    });
                }
                H::CalcTileRows => {
                    let s = self.with_seq(|s| *s);
                    self.with_pbi(|p| {
                        let mr = p.common.mi_params.mi_rows;
                        calculate_tile_rows(&s, mr, &mut p.common.tiles);
                    });
                }
                H::ReallocAboveContexts(np) => {
                    let mut fail = false;
                    self.ffi(F::ReallocAbove(np, &mut fail));
                    if fail {
                        self.ffi(F::Raise(
                            ErrTarget::Pbi,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate context buffers\0",
                        ));
                    }
                }
                H::SetupPastIndependence => self.ffi(F::Cm(av1_setup_past_independence)),
                H::ClearSegMap => {
                    self.ffi(F::ClearSegMapBuf);
                    let z = segmentation {
                        enabled: 0,
                        update_map: 0,
                        update_data: 0,
                        temporal_update: 0,
                        feature_data: [[0; 8]; 8],
                        feature_mask: [0; 8],
                        last_active_segid: 0,
                        segid_preskip: 0,
                    };
                    self.with_pbi(|p| p.common.seg = z);
                    self.with_cur_frame(|cf| copy_segfeatures(&mut cf.seg, &z));
                }
                H::ApplySegFeatures(en, vals) => {
                    self.with_pbi(|p| {
                        let sg = &mut p.common.seg;
                        clearall_segfeatures(sg);
                        for i in 0..8 {
                            for j in 0..8 {
                                if en[i][j] {
                                    enable_segfeature(sg, i as i32, j as SEG_LVL_FEATURES);
                                }
                                set_segdata(sg, i as i32, j as SEG_LVL_FEATURES, vals[i][j]);
                            }
                        }
                        calculate_segdata(sg);
                    });
                }
                H::CopySegFromPrev => self.ffi(F::CopySegFromPrev),
                H::CopySegToCur => {
                    let sg = self.with_pbi(|p| p.common.seg);
                    self.with_cur_frame(|cf| copy_segfeatures(&mut cf.seg, &sg));
                }
                H::ResetLoopFilterDelta(np) => {
                    self.with_pbi(|p| {
                        reset_loop_filter_delta_fields(
                            &mut p.dcb.xd.delta_lf_from_base,
                            &mut p.dcb.xd.delta_lf,
                            np,
                        );
                    });
                }
                H::CopyPrevLfDeltas => {
                    let pf = self.with_pbi(|p| p.common.prev_frame);
                    let prev = if pf.is_null() {
                        None
                    } else {
                        // SAFETY: `prev_frame` is non-null and valid.
                        let pair = unsafe { ((*pf).ref_deltas, (*pf).mode_deltas) };
                        Some(pair)
                    };
                    self.with_pbi(|p| match prev {
                        Some((rd, md)) => {
                            p.common.lf.ref_deltas = rd;
                            p.common.lf.mode_deltas = md;
                        }
                        None => {
                            av1_set_default_ref_deltas(&mut p.common.lf.ref_deltas);
                            av1_set_default_mode_deltas(&mut p.common.lf.mode_deltas);
                        }
                    });
                }
                H::CopyCurLfDeltas => {
                    let (rd, md) =
                        self.with_pbi(|p| (p.common.lf.ref_deltas, p.common.lf.mode_deltas));
                    self.with_cur_frame(|cf| {
                        cf.ref_deltas = rd;
                        cf.mode_deltas = md;
                    });
                }
                H::SetupSkipModeAllowed => self.ffi(F::Cm(av1_setup_skip_mode_allowed)),
                H::ReadPrevGlobalMotion(f, o) => {
                    let pf = self.with_pbi(|p| p.common.prev_frame);
                    *o = if !pf.is_null() {
                        assert!(f < 8);
                        // SAFETY: `prev_frame` is non-null and `f < 8`.
                        unsafe { (*pf).global_motion[f] }
                    } else {
                        default_warp_params
                    };
                }
                H::GetShearParams(p, ok) => self.ffi(F::GetShear(p, ok)),
                H::CopyFilmGrainFromRef(ri, seed) => {
                    let buf = self.with_pbi(|p| {
                        assert!(ri < p.common.ref_frame_map.len());
                        p.common.ref_frame_map[ri]
                    });
                    if buf.is_null() {
                        self.ffi(F::Raise(
                            ErrTarget::Cm,
                            AOM_CODEC_UNSUP_BITSTREAM,
                            b"Invalid Film grain reference idx\0",
                        ));
                    }
                    // SAFETY: `buf` is non-null from `ref_frame_map`.
                    let (pres, fg) =
                        unsafe { ((*buf).film_grain_params_present, (*buf).film_grain_params) };
                    if pres == 0 {
                        self.ffi(F::Raise(
                            ErrTarget::Cm,
                            AOM_CODEC_UNSUP_BITSTREAM,
                            b"Film grain reference parameters not available\0",
                        ));
                    }
                    self.with_pbi(|p| {
                        p.common.film_grain_params = fg;
                        p.common.film_grain_params.random_seed = seed;
                    });
                }
                H::CheckTrailingBits => self.ffi(F::CheckTrail),
                H::FinalizeHeaderSetup(np) => {
                    let gm = self
                        .cm
                        .wrapping_byte_add(::core::mem::offset_of!(AV1_COMMON, global_motion))
                        .cast();
                    let cur_f = self.with_pbi(|p| p.common.cur_frame);
                    assert!(!cur_f.is_null());
                    let fb = cur_f
                        .wrapping_byte_add(::core::mem::offset_of!(RefCntBuffer, buf))
                        .cast();
                    self.with_pbi(|p| {
                        p.dcb.xd.global_motion = gm;
                        p.dcb.xd.cur_buf = fb;
                    });
                    // SAFETY: single-threaded header setup; checks `av1_allow_intrabc`.
                    let allow_ibc = unsafe { av1_allow_intrabc(self.cm) };
                    if allow_ibc != 0 {
                        let (w, h) = self.with_cur_frame(|c| {
                            // SAFETY: reading union crop dimensions on valid `cur_frame`.
                            unsafe {
                                (
                                    c.buf.c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
                                    c.buf.c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
                                )
                            }
                        });
                        self.with_pbi(|p| {
                            setup_scale_factors_for_frame(&mut p.common.sf_identity, w, h, w, h)
                        });
                    }
                    let (se, rds, mvs, prf) = self.with_pbi(|p| {
                        (
                            p.common.show_existing_frame,
                            p.reset_decoder_state,
                            p.common.features.allow_ref_frame_mvs,
                            p.common.features.primary_ref_frame,
                        )
                    });
                    if se != 0 {
                        if rds != 0 {
                            let mut init = false;
                            self.ffi(F::CopyFc(true, &mut init));
                            if !init {
                                self.ffi(F::Raise(
                                    ErrTarget::Pbi,
                                    AOM_CODEC_CORRUPT_FRAME,
                                    b"Uninitialized entropy context.\0",
                                ));
                            }
                        }
                        return;
                    }
                    self.ffi(F::SetupMi);
                    self.ffi(F::Cm(av1_calculate_ref_frame_side));
                    if mvs {
                        self.ffi(F::Cm(av1_setup_motion_field));
                    }
                    let (sx, sy) = self.with_seq(|s| (s.subsampling_x, s.subsampling_y));
                    self.with_pbi(|p| setup_block_planes_arr(&mut p.dcb.xd.plane, sx, sy, np));
                    let mut init = false;
                    self.ffi(F::CopyFc(prf == PRIMARY_REF_NONE, &mut init));
                    if !init {
                        self.ffi(F::Raise(
                            ErrTarget::Pbi,
                            AOM_CODEC_CORRUPT_FRAME,
                            b"Uninitialized entropy context.\0",
                        ));
                    }
                    self.with_pbi(|p| p.dcb.corrupted = 0);
                }
            }
        }
    }

    pub(super) struct FrameEnv<'a> {
        pbi: *mut AV1Decoder,
        cm: *mut AV1_COMMON,
        data: *const u8,
        data_end: *const u8,
        packet: &'a [u8],
        result_end: *const u8,
    }

    #[derive(Copy, Clone)]
    enum FrmSync {
        JobMutexInit(usize),
        RowSyncMutexInit(i32, i32),
        RowSyncCondInit(i32, i32),
        RowMtMutexInit,
        RowMtCondInit,
    }

    enum FrmFfi<'a> {
        Memalign(usize, usize, bool, &'a mut *mut u8),
        RaiseAlloc(&'a [u8]),
        AllocRest,
        AllocRestPlane(usize, i32),
        FreeMc(Option<i32>),
        DeallocRowSync(i32),
        FreeTileData,
        DeallocJobs,
        FreeCbBuf,
        Sync(FrmSync),
        WorkerOp(i32, u8, &'a mut i32),
        RunLaunchedWorkers(i32, &'a mut i32),
        SortJobs(usize),
        IntrabcDelay(&'a mut i32),
        AllocCdef(i32),
        RaiseCorrupt(&'static [u8]),
        RaiseColOob(i32),
        RaiseRowOff(i32, i32),
        LoopFilter(i32, i32),
        SaveLr(i32),
        RunCdefMt(i32),
        RunCdefSt,
        RunSuperres,
        RunLrMt(i32, i32),
        RunLrSt(i32),
        RefreshFc(i32),
        CopyFcToCur,
    }

    impl<'a> FrameEnv<'a> {
        // SAFETY: caller guarantees `pbi` is valid on the main thread (workers idle),
        // and `data..data_end` (when `data < data_end`) is readable for `'a`.
        #[inline]
        pub(super) unsafe fn new(
            pbi: *mut AV1Decoder,
            data: *const u8,
            data_end: *const u8,
        ) -> Self {
            assert!(!pbi.is_null());
            let len = if !data.is_null() && data < data_end {
                data_end.offset_from(data) as usize
            } else {
                0
            };
            let packet = if len > 0 {
                ::core::slice::from_raw_parts(data, len)
            } else {
                &[]
            };
            Self {
                pbi,
                cm: &raw mut (*pbi).common,
                data,
                data_end,
                packet,
                result_end: data,
            }
        }

        #[inline]
        pub(super) fn result_end(&self) -> *const u8 {
            self.result_end
        }

        fn ffi(&mut self, op: FrmFfi<'_>) {
            use super::{
                aom_get_worker_interface as f_wi, aom_internal_error as f_err,
                av1_alloc_cdef_buffers as f_acb, av1_alloc_cdef_sync as f_acs,
                av1_alloc_restoration_buffers as f_arb, av1_alloc_restoration_struct as f_ars,
                av1_cdef_frame as f_cfs, av1_cdef_frame_mt as f_cfm, av1_dealloc_dec_jobs as f_ddj,
                av1_dec_free_cb_buf as f_fcb, av1_dec_row_mt_dealloc as f_drm,
                av1_free_mc_tmp_buf as f_fmc, av1_get_intrabc_extra_top_right_sb_delay as f_ibd,
                av1_loop_filter_frame_mt as f_lf, av1_loop_restoration_filter_frame as f_lrs,
                av1_loop_restoration_filter_frame_mt as f_lrm,
                av1_loop_restoration_save_boundary_lines as f_slr,
                av1_reset_cdf_symbol_counters as f_rcf, av1_superres_upscale as f_sr,
            };
            use FrmFfi as F;
            let (pbi, cm) = (self.pbi, self.cm);
            let off = |o| pbi.wrapping_byte_add(o);
            let (ep, xd, tmi, lf_s, lr_s, lr_c, cd_s) = (
                off(::core::mem::offset_of!(AV1Decoder, error)).cast(),
                off(::core::mem::offset_of!(AV1Decoder, dcb.xd)).cast(),
                off(::core::mem::offset_of!(AV1Decoder, tile_mt_info)).cast(),
                off(::core::mem::offset_of!(AV1Decoder, lf_row_sync)).cast(),
                off(::core::mem::offset_of!(AV1Decoder, lr_row_sync)).cast(),
                off(::core::mem::offset_of!(AV1Decoder, lr_ctxt)).cast(),
                off(::core::mem::offset_of!(AV1Decoder, cdef_sync)).cast(),
            );
            let td_main: *mut ThreadData = off(::core::mem::offset_of!(AV1Decoder, td)).cast();
            let cd_wp: *mut *mut AV1CdefWorkerData =
                off(::core::mem::offset_of!(AV1Decoder, cdef_worker)).cast();
            let ri0: *mut RestorationInfo = cm
                .wrapping_byte_add(::core::mem::offset_of!(AV1_COMMON, rst_info))
                .cast();
            let (cb_mt, cb_st, ec) = (
                Some(av1_cdef_init_fb_row_mt as _),
                Some(av1_cdef_init_fb_row as _),
                AOM_CODEC_CORRUPT_FRAME,
            );
            let oob_f = c"tile_col_data_end[%d] is out of bound".as_ptr();
            let row_f = c"Invalid row offset in tile copy mode: row=%d offset=%d".as_ptr();
            let (tw, mt, td_p, at, cf, fc, cur_b, pl, cd_w, jq, err_cm, jm, rmm, rmc) = self
                .with_pbi(|p| {
                    (
                        p.tile_workers,
                        p.max_threads,
                        p.tile_data,
                        p.allocated_tiles,
                        p.common.cur_frame,
                        p.common.fc,
                        p.dcb.xd.cur_buf.cast_mut(),
                        p.common.buffer_pool,
                        p.cdef_worker,
                        p.tile_mt_info.job_queue,
                        p.common.error,
                        p.tile_mt_info.job_mutex,
                        p.row_mt_mutex_,
                        p.row_mt_cond_,
                    )
                });
            let cf_b: *mut YV12_BUFFER_CONFIG = if cf.is_null() {
                ::core::ptr::null_mut()
            } else {
                cf.wrapping_byte_add(::core::mem::offset_of!(RefCntBuffer, buf))
                    .cast()
            };
            let td_i = match op {
                F::DeallocRowSync(i)
                | F::Sync(FrmSync::RowSyncMutexInit(i, _) | FrmSync::RowSyncCondInit(i, _))
                | F::RefreshFc(i) => {
                    assert!(i >= 0 && i < at && !td_p.is_null());
                    td_p.wrapping_offset(i as isize)
                }
                _ => ::core::ptr::null_mut(),
            };
            let free_td = match op {
                F::FreeMc(None) => td_main,
                F::FreeMc(Some(i)) => self.with_td_mut(Some(i), |t| t as *mut ThreadData),
                _ => ::core::ptr::null_mut(),
            };
            let sync_target = match op {
                F::Sync(FrmSync::JobMutexInit(i)) => {
                    assert!(!jm.is_null());
                    Some(SyncOp::MutexInit(jm.wrapping_add(i), ::core::ptr::null()))
                }
                F::Sync(FrmSync::RowSyncMutexInit(i, r)) => {
                    let (rows, m) = self.with_tile_mut(i, |t| {
                        (
                            t.dec_row_mt_sync.allocated_sb_rows,
                            t.dec_row_mt_sync.mutex_,
                        )
                    });
                    assert!(r >= 0 && r < rows && !m.is_null());
                    Some(SyncOp::MutexInit(
                        m.wrapping_offset(r as isize),
                        ::core::ptr::null(),
                    ))
                }
                F::Sync(FrmSync::RowSyncCondInit(i, r)) => {
                    let (rows, c) = self.with_tile_mut(i, |t| {
                        (t.dec_row_mt_sync.allocated_sb_rows, t.dec_row_mt_sync.cond_)
                    });
                    assert!(r >= 0 && r < rows && !c.is_null());
                    Some(SyncOp::CondInit(
                        c.wrapping_offset(r as isize),
                        ::core::ptr::null(),
                    ))
                }
                F::Sync(FrmSync::RowMtMutexInit) => {
                    assert!(!rmm.is_null());
                    Some(SyncOp::MutexInit(rmm, ::core::ptr::null()))
                }
                F::Sync(FrmSync::RowMtCondInit) => {
                    assert!(!rmc.is_null());
                    Some(SyncOp::CondInit(rmc, ::core::ptr::null()))
                }
                _ => None,
            };
            match op {
                F::RaiseAlloc(_) => assert!(!err_cm.is_null()),
                F::AllocRestPlane(p, _) => assert!(p < 3),
                F::WorkerOp(idx, _, _) => assert!(idx >= 0 && idx < mt && !tw.is_null()),
                F::RunLaunchedWorkers(nw, _) => {
                    assert!(nw >= 0 && nw <= mt && (nw == 0 || !tw.is_null()))
                }
                F::SortJobs(_) => assert!(!jq.is_null()),
                F::LoopFilter(..) | F::SaveLr(_) | F::RunCdefSt => assert!(!cf_b.is_null()),
                F::RunSuperres => assert!(!pl.is_null()),
                F::RunLrMt(..) | F::RunLrSt(_) => assert!(!cur_b.is_null()),
                F::RefreshFc(_) => assert!(!fc.is_null()),
                F::CopyFcToCur => assert!(!cf.is_null() && !fc.is_null()),
                _ => {}
            }
            let (so_val, wi_p) = (sync_target, f_wi());
            // SAFETY: main-thread frame orchestration while workers are idle; all targets are
            // validated above, and `RunLaunchedWorkers` uses only the raw `tw` handle with no
            // live `&*pbi`/`&mut *pbi` borrows while workers execute.
            unsafe {
                match op {
                    F::Memalign(al, b, zero, o) => {
                        let p = aom_memalign(al, b).cast::<u8>();
                        if zero && !p.is_null() {
                            ::core::ptr::write_bytes(p, 0, b);
                        }
                        *o = p;
                    }
                    F::RaiseAlloc(m) => raise_alloc_error(err_cm, m),
                    F::AllocRest => f_arb(cm, true),
                    F::AllocRestPlane(p, ch) => f_ars(cm, ri0.add(p), ch),
                    F::FreeMc(_) if !free_td.is_null() => f_fmc(free_td),
                    F::FreeMc(_) => {}
                    F::DeallocRowSync(_) => f_drm(&raw mut (*td_i).dec_row_mt_sync),
                    F::FreeTileData => aom_free(td_p.cast()),
                    F::DeallocJobs => f_ddj(tmi),
                    F::FreeCbBuf => f_fcb(pbi),
                    F::Sync(_) => {
                        sync_op(so_val.unwrap());
                    }
                    F::WorkerOp(idx, k, r) => {
                        let (w, wi) = (tw.offset(idx as isize), &*wi_p);
                        match k {
                            1 => *r = wi.reset.unwrap()(w),
                            2 => *r = wi.sync.unwrap()(w),
                            _ => wi.init.unwrap()(w),
                        }
                    }
                    F::RunLaunchedWorkers(nw, out) => {
                        let (wi, mut c) = (&*wi_p, 0);
                        for i in (0..nw).rev() {
                            (if i == 0 { wi.execute } else { wi.launch }).unwrap()(
                                tw.offset(i as isize),
                            );
                        }
                        for i in (0..nw).rev() {
                            c |= i32::from(wi.sync.unwrap()(tw.offset(i as isize)) == 0);
                        }
                        *out = c;
                    }
                    F::SortJobs(n) => ::core::slice::from_raw_parts_mut(jq, n)
                        .sort_by(|a, b| (*b.tile_buffer).size.cmp(&(*a.tile_buffer).size)),
                    F::IntrabcDelay(o) => *o = f_ibd(cm),
                    F::AllocCdef(nw) => {
                        f_acb(cm, cd_wp, cd_s, nw, 1);
                        f_acs(cm, cd_s, nw);
                    }
                    F::RaiseCorrupt(m) => raise_error(ep, ec, m),
                    F::RaiseColOob(c) => f_err(ep, ec, oob_f, c),
                    F::RaiseRowOff(r, o) => f_err(ep, ec, row_f, r, o),
                    F::LoopFilter(np, nw) => f_lf(cf_b, cm, xd, 0, np, 0, tw, nw, lf_s, 0),
                    F::SaveLr(ac) => f_slr(cf_b, cm, ac),
                    F::RunCdefMt(nw) => f_cfm(cm, xd, cd_w, tw, cd_s, nw, cb_mt, 0),
                    F::RunCdefSt => f_cfs(cf_b, cm, xd, cb_st),
                    F::RunSuperres => f_sr(cm, pl, false),
                    F::RunLrMt(opt, nw) => f_lrm(cur_b, cm, opt, tw, nw, lr_s, lr_c, 0),
                    F::RunLrSt(opt) => f_lrs(cur_b, cm, opt, lr_c),
                    F::RefreshFc(_) => {
                        *fc = (*td_i).tctx;
                        f_rcf(&mut *fc);
                    }
                    F::CopyFcToCur => (*cf).frame_context = *fc,
                }
            }
        }

        fn worker_op(&mut self, i: i32, k: u8) -> i32 {
            let mut r = 0;
            self.ffi(FrmFfi::WorkerOp(i, k, &mut r));
            r
        }

        fn alloc_buf<T>(&mut self, align: usize, n: usize, zero: bool, msg: &[u8]) -> *mut T {
            let sz = ::core::mem::size_of::<T>();
            let bytes = n.checked_mul(sz).expect("allocation size overflow");
            let p = if align != 0 {
                let mut p = ::core::ptr::null_mut();
                self.ffi(FrmFfi::Memalign(align, bytes, zero, &mut p));
                p
            } else if zero {
                aom_calloc(n, sz).cast::<u8>()
            } else {
                aom_malloc(bytes).cast::<u8>()
            };
            if p.is_null() {
                self.ffi(FrmFfi::RaiseAlloc(msg));
            }
            p.cast()
        }

        fn with_seq<R>(&self, f: impl FnOnce(&SequenceHeader) -> R) -> R {
            // SAFETY: `self.cm` is valid, and nothing writes the sequence header while the
            // tiles of a frame are set up.
            unsafe {
                let s = (*self.cm).seq_params;
                assert!(!s.is_null());
                f(&*s)
            }
        }

        fn with_td_mut<R>(
            &mut self,
            worker: Option<i32>,
            f: impl FnOnce(&mut ThreadData) -> R,
        ) -> R {
            let (max_t, thd) = self.with_pbi(|p| (p.max_threads, p.thread_data));
            match worker {
                None => self.with_pbi(|p| f(&mut p.td)),
                Some(i) => {
                    assert!(i >= 0 && i < max_t && !thd.is_null());
                    // SAFETY: `i` is in `0..max_threads` and workers are idle.
                    unsafe {
                        let td = (*thd.offset(i as isize)).td;
                        assert!(!td.is_null());
                        f(&mut *td)
                    }
                }
            }
        }

        fn with_tile_mut<R>(&mut self, idx: i32, f: impl FnOnce(&mut TileDataDec) -> R) -> R {
            let (nt, tp) = self.with_pbi(|p| (p.allocated_tiles, p.tile_data));
            assert!(idx >= 0 && idx < nt && !tp.is_null());
            // SAFETY: `idx` is in `0..allocated_tiles` and workers are idle.
            unsafe { f(&mut *tp.offset(idx as isize)) }
        }

        fn with_worker_mut<R>(
            &mut self,
            i: i32,
            f: impl FnOnce(&mut AVxWorker, &mut DecWorkerData) -> R,
        ) -> R {
            let (max_t, tw, thd) =
                self.with_pbi(|p| (p.max_threads, p.tile_workers, p.thread_data));
            assert!(i >= 0 && i < max_t && !tw.is_null() && !thd.is_null());
            // SAFETY: `i` is in `0..max_threads` and workers are idle or synced.
            unsafe { f(&mut *tw.offset(i as isize), &mut *thd.offset(i as isize)) }
        }

        #[cfg(all(test, not(miri)))]
        pub(super) fn alloc_mc_for_test(&mut self, sz: i32, hbd: i32) {
            self.alloc_mc_for(None, sz, hbd);
        }

        fn alloc_mc_for(&mut self, worker: Option<i32>, sz: i32, hbd: i32) {
            let mc_msg = if hbd != 0 {
                b"Failed to allocate hbd_mc_buf\0".as_slice()
            } else {
                b"Failed to allocate thread_data->mc_buf[ref]\0".as_slice()
            };
            self.with_td_mut(worker, |td| {
                td.mc_buf_use_highbd = hbd;
            });
            for r in 0..2 {
                let raw = self.alloc_buf::<u8>(16, sz as usize, true, mc_msg);
                let enc = if hbd != 0 {
                    (raw.expose_provenance() >> 1) as *mut u8
                } else {
                    raw
                };
                self.with_td_mut(worker, |td| td.mc_buf[r] = enc);
            }
            self.with_td_mut(worker, |td| td.mc_buf_size = sz);
            let tmp = self.alloc_buf(
                32,
                1 << 14,
                false,
                b"Failed to allocate thread_data->tmp_conv_dst\0",
            );
            // Stored at once: if the next allocation fails, the decoder still frees this one.
            self.with_td_mut(worker, |td| {
                td.tmp_conv_dst = tmp;
            });
            let sm = self.alloc_buf(
                16,
                1 << 15,
                false,
                b"Failed to allocate thread_data->seg_mask\0",
            );
            self.with_td_mut(worker, |td| {
                td.seg_mask = sm;
            });
            for i in 0..2 {
                let ob = self.alloc_buf(
                    16,
                    6 << 14,
                    false,
                    b"Failed to allocate thread_data->tmp_obmc_bufs[i]\0",
                );
                self.with_td_mut(worker, |td| td.tmp_obmc_bufs[i] = ob);
            }
        }
    }

    impl core::FrameOps for FrameEnv<'_> {
        #[inline]
        fn packet(&self) -> &[u8] {
            self.packet
        }

        #[inline]
        fn with_pbi<R>(&mut self, f: impl FnOnce(&mut AV1Decoder) -> R) -> R {
            // SAFETY: main-thread frame orchestration while workers are idle.
            unsafe { f(&mut *self.pbi) }
        }

        #[inline]
        fn set_tile_buffer(&mut self, row: i32, col: i32, off: usize, size: usize) {
            assert!((0..64).contains(&row) && (0..64).contains(&col) && off <= self.packet.len());
            let p = if off == 0 {
                self.data
            } else {
                self.data.wrapping_add(off)
            };
            self.with_pbi(|pbi| {
                let e = &mut pbi.tile_buffers[row as usize][col as usize];
                e.data = p;
                e.size = size;
            });
        }

        #[inline]
        fn copy_tile_buffer(&mut self, dst_row: i32, src_row: i32, col: i32) {
            assert!(
                (0..64).contains(&dst_row) && (0..64).contains(&src_row) && (0..64).contains(&col)
            );
            self.with_pbi(|pbi| {
                pbi.tile_buffers[dst_row as usize][col as usize] =
                    pbi.tile_buffers[src_row as usize][col as usize]
            });
        }

        fn query(&mut self, q: core::FrameQuery) -> i32 {
            use core::FrameQuery as Q;
            match q {
                Q::NumPlanes => self.with_seq(num_planes_from_seq),
                Q::SuperresScaled => self.with_pbi(|p| {
                    i32::from(superres_scaled(
                        p.common.width,
                        p.common.superres_upscaled_width,
                    ))
                }),
                Q::UniformTileSize => {
                    let (mut w, mut h) = (0, 0);
                    // SAFETY: `self.cm` is valid and no worker runs; `w` and `h` are local.
                    if unsafe { !av1_get_uniform_tile_size(self.cm, &raw mut w, &raw mut h) } {
                        return -1;
                    }
                    i32::from((w.max(h) << MI_SIZE_LOG2) <= 256)
                }
                Q::SbRowsInTile(i) => {
                    let mlog2 = self.with_seq(|s| s.mib_size_log2);
                    self.with_tile_mut(i, |td| sb_rows_in_tile(mlog2, &td.tile_info))
                }
            }
        }

        fn alloc(&mut self, op: core::AllocOp) {
            use core::AllocOp as A;
            use FrmFfi as F;
            let (nw, max_t, alloc_t, alloc_r, td_null, seq_p, mi_r, mi_c, cb_sz, cm_w) = self
                .with_pbi(|p| {
                    (
                        p.num_workers,
                        p.max_threads,
                        p.allocated_tiles,
                        p.allocated_row_mt_sync_rows,
                        p.tile_data.is_null(),
                        p.common.seq_params,
                        p.common.mi_params.mi_rows,
                        p.common.mi_params.mi_cols,
                        p.cb_buffer_alloc_size,
                        p.common.width,
                    )
                });
            assert!(!seq_p.is_null());
            // SAFETY: `seq_p` is valid and immutable during frame decode.
            let (hbd, mlog2) =
                unsafe { ((*seq_p).use_highbitdepth as i32, (*seq_p).mib_size_log2) };
            let mc_sz = MC_TEMP_BUF_PELS << hbd;
            let td_main = self
                .pbi
                .wrapping_byte_add(::core::mem::offset_of!(AV1Decoder, td))
                .cast::<ThreadData>();
            match op {
                A::RestorationBuffers => {
                    let np = self.query(core::FrameQuery::NumPlanes);
                    self.ffi(F::AllocRest);
                    for p in 0..np {
                        self.ffi(F::AllocRestPlane(p as usize, i32::from(p > 0)));
                    }
                }
                A::MainMcTmpBuf => {
                    if self.with_td_mut(None, |td| td.mc_buf_size) != mc_sz {
                        self.ffi(F::FreeMc(None));
                        self.alloc_mc_for(None, mc_sz, hbd);
                    }
                }
                A::TileData(nt, ds) => {
                    if td_null || nt != alloc_t {
                        if ds && !td_null {
                            for i in 0..alloc_t {
                                self.ffi(F::DeallocRowSync(i));
                            }
                        }
                        self.ffi(F::FreeTileData);
                        self.with_pbi(|p| {
                            p.tile_data = ::core::ptr::null_mut();
                            p.allocated_tiles = 0;
                        });
                        let np = self.alloc_buf::<TileDataDec>(
                            32,
                            nt as usize,
                            false,
                            b"Failed to allocate pbi->tile_data\0",
                        );
                        self.with_pbi(|p| {
                            p.tile_data = np;
                            p.allocated_tiles = nt;
                            p.allocated_row_mt_sync_rows = 0;
                        });
                        for i in 0..nt {
                            self.with_tile_mut(i, |td| {
                                td.dec_row_mt_sync = AV1DecRowMTSync {
                                    mutex_: ::core::ptr::null_mut(),
                                    cond_: ::core::ptr::null_mut(),
                                    allocated_sb_rows: 0,
                                    cur_sb_col: ::core::ptr::null_mut(),
                                    sync_range: 0,
                                    mi_rows: 0,
                                    mi_cols: 0,
                                    mi_rows_parse_done: 0,
                                    mi_rows_decode_started: 0,
                                    num_threads_working: 0,
                                    intrabc_extra_top_right_sb_delay: 0,
                                }
                            });
                        }
                    }
                }
                A::SegMask => {
                    if self.with_pbi(|p| p.dcb.xd.seg_mask.is_null()) {
                        let ptr = self.alloc_buf(
                            16,
                            1 << 15,
                            false,
                            b"Failed to allocate pbi->dcb.xd.seg_mask\0",
                        );
                        self.with_pbi(|p| p.dcb.xd.seg_mask = ptr);
                    }
                }
                A::MtInit => {
                    if nw == 0 {
                        let tw = self.alloc_buf::<AVxWorker>(
                            0,
                            max_t as usize,
                            false,
                            b"Failed to allocate pbi->tile_workers\0",
                        );
                        self.with_pbi(|p| p.tile_workers = tw);
                        let th = self.alloc_buf::<DecWorkerData>(
                            0,
                            max_t as usize,
                            true,
                            b"Failed to allocate pbi->thread_data\0",
                        );
                        self.with_pbi(|p| p.thread_data = th);
                        for i in 0..max_t {
                            self.worker_op(i, 0);
                            self.with_worker_mut(i, |w, _| {
                                w.thread_name = c"aom tile worker".as_ptr()
                            });
                            if i != 0 && self.worker_op(i, 1) == 0 {
                                self.ffi(F::RaiseCorrupt(b"Tile decoder thread creation failed\0"));
                            }
                            self.with_pbi(|p| p.num_workers += 1);
                            let td = if i != 0 {
                                self.alloc_buf(32, 1, true, b"Failed to allocate thread_data->td\0")
                            } else {
                                td_main
                            };
                            self.with_worker_mut(i, |_, d| {
                                d.td = td;
                                d.error_info.error_code = AOM_CODEC_OK;
                                d.error_info.setjmp = 0;
                            });
                        }
                    }
                    for i in 1..max_t {
                        if self.with_td_mut(Some(i), |td| td.mc_buf_size) != mc_sz {
                            self.ffi(F::FreeMc(Some(i)));
                            self.alloc_mc_for(Some(i), mc_sz, hbd);
                        }
                    }
                }
                A::TileMtQueue {
                    tile_cols,
                    tile_rows,
                    win,
                    start_tile,
                    end_tile,
                } => {
                    let need = self.with_pbi(|p| {
                        p.tile_mt_info.alloc_tile_cols != tile_cols
                            || p.tile_mt_info.alloc_tile_rows != tile_rows
                    });
                    if need {
                        assert!((1..=64).contains(&tile_rows) && (1..=64).contains(&tile_cols));
                        self.ffi(F::DeallocJobs);
                        let nt = (tile_rows as usize)
                            .checked_mul(tile_cols as usize)
                            .expect("tile_mt_info count overflow");
                        self.with_pbi(|p| {
                            p.tile_mt_info.alloc_tile_rows = tile_rows;
                            p.tile_mt_info.alloc_tile_cols = tile_cols;
                        });
                        let jm: *mut pthread_mutex_t = self.alloc_buf(
                            0,
                            nt,
                            false,
                            b"Failed to allocate tile_mt_info->job_mutex\0",
                        );
                        self.with_pbi(|p| p.tile_mt_info.job_mutex = jm);
                        for i in 0..nt {
                            self.ffi(F::Sync(FrmSync::JobMutexInit(i)));
                        }
                        let jq = self.alloc_buf(
                            0,
                            nt,
                            false,
                            b"Failed to allocate tile_mt_info->job_queue\0",
                        );
                        self.with_pbi(|p| p.tile_mt_info.job_queue = jq);
                    }
                    let (jq, td_p, alloc_tr, alloc_tc, alloc_t) = self.with_pbi(|p| {
                        p.tile_mt_info.jobs_dequeued = 0;
                        (
                            p.tile_mt_info.job_queue,
                            p.tile_data,
                            p.tile_mt_info.alloc_tile_rows,
                            p.tile_mt_info.alloc_tile_cols,
                            p.allocated_tiles,
                        )
                    });
                    let cap = (alloc_tr.max(0) as usize)
                        .checked_mul(alloc_tc.max(0) as usize)
                        .expect("job_queue capacity overflow");
                    let mut enq = 0usize;
                    for r in win.tile_rows_start..win.tile_rows_end {
                        for c in win.tile_cols_start..win.tile_cols_end {
                            let idx = i64::from(r)
                                .checked_mul(i64::from(tile_cols))
                                .and_then(|v| v.checked_add(i64::from(c)))
                                .and_then(|v| i32::try_from(v).ok())
                                .expect("tile index overflow");
                            if idx < start_tile || idx > end_tile {
                                continue;
                            }
                            if !(enq < cap
                                && !jq.is_null()
                                && !td_p.is_null()
                                && (0..64).contains(&r)
                                && (0..64).contains(&c)
                                && idx >= 0
                                && idx < alloc_t)
                            {
                                oob_panic("TileMtQueue enqueue out of bounds");
                            }
                            let tb_ptr = self
                                .pbi
                                .wrapping_byte_add(
                                    ::core::mem::offset_of!(AV1Decoder, tile_buffers)
                                        + ((r as usize) * 64 + (c as usize))
                                            * ::core::mem::size_of::<TileBufferDec>(),
                                )
                                .cast();
                            let td_slot = td_p.wrapping_offset(idx as isize);
                            // SAFETY: `enq < alloc_tile_rows * alloc_tile_cols` inside `job_queue`.
                            unsafe {
                                let sl = jq.add(enq);
                                (*sl).tile_buffer = tb_ptr;
                                (*sl).tile_data = td_slot;
                            }
                            enq += 1;
                        }
                    }
                    self.with_pbi(|p| p.tile_mt_info.jobs_enqueued = enq as i32);
                    if enq > 1 {
                        self.ffi(F::SortJobs(enq));
                    }
                }
                A::RowMtSync(nt, rows) => {
                    if alloc_r != rows {
                        let sr = core::get_sync_range(cm_w);
                        for i in 0..nt {
                            self.ffi(F::DeallocRowSync(i));
                            let m: *mut pthread_mutex_t = self.alloc_buf(
                                0,
                                rows as usize,
                                false,
                                b"Failed to allocate dec_row_mt_sync->mutex_\0",
                            );
                            self.with_tile_mut(i, |td| {
                                td.dec_row_mt_sync.allocated_sb_rows = rows;
                                td.dec_row_mt_sync.sync_range = sr;
                                td.dec_row_mt_sync.mutex_ = m;
                            });
                            for r in 0..rows {
                                self.ffi(F::Sync(FrmSync::RowSyncMutexInit(i, r)));
                            }
                            let c: *mut pthread_cond_t = self.alloc_buf(
                                0,
                                rows as usize,
                                false,
                                b"Failed to allocate dec_row_mt_sync->cond_\0",
                            );
                            self.with_tile_mut(i, |td| td.dec_row_mt_sync.cond_ = c);
                            for r in 0..rows {
                                self.ffi(F::Sync(FrmSync::RowSyncCondInit(i, r)));
                            }
                            let sb = self.alloc_buf(
                                0,
                                rows as usize,
                                false,
                                b"Failed to allocate dec_row_mt_sync->cur_sb_col\0",
                            );
                            self.with_tile_mut(i, |td| td.dec_row_mt_sync.cur_sb_col = sb);
                        }
                        self.with_pbi(|p| p.allocated_row_mt_sync_rows = rows);
                    }
                }
                A::CbBuf => {
                    let sz = ((mi_r >> mlog2) + 1) * ((mi_c >> mlog2) + 1);
                    if cb_sz < sz {
                        self.ffi(F::FreeCbBuf);
                        let base = self.alloc_buf(
                            32,
                            sz as usize,
                            true,
                            b"Failed to allocate pbi->cb_buffer_base\0",
                        );
                        self.with_pbi(|p| {
                            p.cb_buffer_base = base;
                            p.cb_buffer_alloc_size = sz;
                        });
                    }
                }
                A::RowMtFrameInit {
                    win,
                    start_tile,
                    end_tile,
                    max_sb_rows,
                } => {
                    let (tc, nm, nc) = self.with_pbi(|p| {
                        let i = &mut p.frame_row_mt_info;
                        (
                            i.tile_rows_start,
                            i.tile_rows_end,
                            i.tile_cols_start,
                            i.tile_cols_end,
                        ) = (
                            win.tile_rows_start,
                            win.tile_rows_end,
                            win.tile_cols_start,
                            win.tile_cols_end,
                        );
                        (
                            i.start_tile,
                            i.end_tile,
                            i.mi_rows_to_decode,
                            i.mi_rows_parse_done,
                            i.mi_rows_decode_started,
                            i.row_mt_exit,
                        ) = (start_tile, end_tile, 0, 0, 0, 0);
                        (
                            p.common.tiles.cols,
                            p.row_mt_mutex_.is_null(),
                            p.row_mt_cond_.is_null(),
                        )
                    });
                    let mut delay = 0;
                    self.ffi(F::IntrabcDelay(&mut delay));
                    let (mask, mut tot) = ((1 << mlog2) - 1, 0);
                    for tr in win.tile_rows_start..win.tile_rows_end {
                        for c in win.tile_cols_start..win.tile_cols_end {
                            let idx = tr * tc + c;
                            if idx < start_tile || idx > end_tile {
                                continue;
                            }
                            let (cur_sb, alloc_sb_rows) = self.with_tile_mut(idx, |td| {
                                let (ti, s) = (&td.tile_info, &mut td.dec_row_mt_sync);
                                (
                                    s.mi_rows_parse_done,
                                    s.mi_rows_decode_started,
                                    s.num_threads_working,
                                    s.intrabc_extra_top_right_sb_delay,
                                ) = (0, 0, 0, delay);
                                (s.mi_rows, s.mi_cols) = (
                                    (ti.mi_row_end - ti.mi_row_start + mask) & !mask,
                                    (ti.mi_col_end - ti.mi_col_start + mask) & !mask,
                                );
                                tot += s.mi_rows;
                                (s.cur_sb_col, s.allocated_sb_rows)
                            });
                            if !(!cur_sb.is_null()
                                && max_sb_rows >= 0
                                && max_sb_rows <= alloc_sb_rows)
                            {
                                oob_panic("RowMtFrameInit max_sb_rows exceeds allocated_sb_rows");
                            }
                            // SAFETY: `cur_sb` has `allocated_sb_rows >= max_sb_rows` writable `i32` slots.
                            unsafe {
                                ::core::slice::from_raw_parts_mut(cur_sb, max_sb_rows as usize)
                            }
                            .fill(-1);
                        }
                    }
                    self.with_pbi(|p| p.frame_row_mt_info.mi_rows_to_decode = tot);
                    if nm {
                        let m =
                            self.alloc_buf(0, 1, false, b"Failed to allocate pbi->row_mt_mutex_\0");
                        self.with_pbi(|p| p.row_mt_mutex_ = m);
                        self.ffi(F::Sync(FrmSync::RowMtMutexInit));
                    }
                    if nc {
                        let c =
                            self.alloc_buf(0, 1, false, b"Failed to allocate pbi->row_mt_cond_\0");
                        self.with_pbi(|p| p.row_mt_cond_ = c);
                        self.ffi(F::Sync(FrmSync::RowMtCondInit));
                    }
                }
                A::CdefBuffers => self.ffi(F::AllocCdef(nw)),
            }
        }

        fn exec(&mut self, cmd: core::FrameCmd) {
            use core::FrameCmd as C;
            use FrmFfi as F;
            let (nw, tc, cid, alloc_t) = self.with_pbi(|p| {
                (
                    p.num_workers,
                    p.common.tiles.cols,
                    p.context_update_tile_id,
                    p.allocated_tiles,
                )
            });
            match cmd {
                C::DecodeSingleTileSt {
                    row,
                    col,
                    tile_idx,
                    allow_update_cdf,
                } => {
                    let td_main = self
                        .pbi
                        .wrapping_byte_add(::core::mem::offset_of!(AV1Decoder, td))
                        .cast::<ThreadData>();
                    // SAFETY: single-threaded decode; `pbi` and `pbi.td` are exclusively owned.
                    let mut tenv = unsafe {
                        TileEnv::new(self.pbi, td_main, ::core::ptr::null_mut(), self.data_end)
                    };
                    core::decode_tile_st_core(&mut tenv, row, col, tile_idx, allow_update_cdf);
                    if self.with_pbi(|p| {
                        p.dcb.corrupted |= p.td.dcb.corrupted;
                        p.dcb.corrupted != 0
                    }) {
                        self.ffi(F::RaiseCorrupt(b"Failed to decode tile data\0"));
                    }
                }
                C::RunWorkers {
                    row_mt,
                    num_workers,
                } => {
                    let hook: AVxWorkerHook = Some(if row_mt {
                        row_mt_worker_hook
                    } else {
                        tile_worker_hook
                    });
                    let (base_dcb, thd_base) = self.with_pbi(|p| (p.dcb, p.thread_data));
                    let pbi_void = self.pbi.cast();
                    let end = self.data_end;
                    for i in 0..num_workers {
                        self.with_td_mut(Some(i), |td| {
                            td.dcb = base_dcb;
                            td.dcb.corrupted = 0;
                            td.dcb.mc_buf = td.mc_buf;
                            td.dcb.xd.tmp_conv_dst = td.tmp_conv_dst;
                            if i != 0 {
                                td.dcb.xd.seg_mask = td.seg_mask;
                            }
                            td.dcb.xd.tmp_obmc_bufs = td.tmp_obmc_bufs;
                        });
                        self.worker_op(i, 2);
                        let d_ptr = thd_base.wrapping_offset(i as isize).cast();
                        self.with_worker_mut(i, |w, d| {
                            w.hook = hook;
                            w.data1 = d_ptr;
                            w.data2 = pbi_void;
                            d.data_end = end;
                            w.had_error = 0;
                        });
                    }
                    let mut c = 0;
                    self.ffi(F::RunLaunchedWorkers(num_workers, &mut c));
                    self.with_pbi(|p| p.dcb.corrupted = c);
                }
                C::NeutralGreyChroma => {
                    let (seq_p, cur_buf) =
                        self.with_pbi(|p| (p.common.seq_params, p.dcb.xd.cur_buf));
                    assert!(!seq_p.is_null() && !cur_buf.is_null());
                    // SAFETY: `seq_p` and `cur_buf` are null-checked and valid on the main thread.
                    unsafe {
                        let (s, b) = (&*seq_p, &*cur_buf);
                        fill_neutral_grey_planes(
                            s.use_highbitdepth != 0,
                            1u16 << (s.bit_depth as u32).wrapping_sub(1),
                            1,
                            b.c2rust_unnamed_2.crop_heights,
                            b.c2rust_unnamed_1.crop_widths,
                            b.c2rust_unnamed_3.strides,
                            b.c2rust_unnamed_4.buffers,
                        );
                    }
                }
                C::MaybeIncFrameNumber => {
                    let (show, seq_p) =
                        self.with_pbi(|p| (p.common.show_frame, p.common.seq_params));
                    if show != 0 {
                        assert!(!seq_p.is_null());
                        // SAFETY: `seq_p` is null-checked and valid during frame wrapup.
                        let eoh = unsafe { (*seq_p).order_hint_info.enable_order_hint };
                        if eoh == 0 {
                            self.with_pbi(|p| {
                                p.common.current_frame.frame_number =
                                    p.common.current_frame.frame_number.wrapping_add(1)
                            });
                        }
                    }
                }
                C::SetResultEndOffset(off) => {
                    self.result_end = if off == 0 {
                        self.data
                    } else {
                        self.data.wrapping_add(off)
                    }
                }
                C::SetResultEndNull => self.result_end = ::core::ptr::null(),
                C::RaiseCorrupt(m) => self.ffi(F::RaiseCorrupt(m)),
                C::RaiseColOob(c) => self.ffi(F::RaiseColOob(c)),
                C::RaiseRowOffset(r, o) => self.ffi(F::RaiseRowOff(r, o)),
                C::InitTileInfo(r, c) => {
                    let idx = (r as i64)
                        .checked_mul(tc as i64)
                        .and_then(|v| v.checked_add(c as i64))
                        .and_then(|v| i32::try_from(v).ok())
                        .expect("tile index overflow");
                    assert!(idx >= 0 && idx < alloc_t);
                    let mlog2 = self.with_seq(|s| s.mib_size_log2);
                    let (tiles, mr, mc) = self.with_pbi(|p| {
                        (
                            p.common.tiles,
                            p.common.mi_params.mi_rows,
                            p.common.mi_params.mi_cols,
                        )
                    });
                    self.with_tile_mut(idx, |td| {
                        tile_init(&mut td.tile_info, &tiles, mlog2, mr, mc, r, c)
                    });
                }
                C::LoopFilter(np) => self.ffi(F::LoopFilter(np, nw)),
                C::SaveLrBoundary(ac) => self.ffi(F::SaveLr(ac)),
                C::RunCdef => self.ffi(if nw > 1 {
                    F::RunCdefMt(nw)
                } else {
                    F::RunCdefSt
                }),
                C::RunSuperres => self.ffi(F::RunSuperres),
                C::RunLoopRestoration(opt) => self.ffi(if nw > 1 {
                    F::RunLrMt(opt, nw)
                } else {
                    F::RunLrSt(opt)
                }),
                C::RefreshFrameContextBackward => {
                    assert!(cid >= 0 && cid < alloc_t);
                    self.ffi(F::RefreshFc(cid));
                }
                C::CopyFrameContextToCur => self.ffi(F::CopyFcToCur),
                C::SetResultEndFromReader(i) => {
                    assert!(i >= 0 && i < alloc_t);
                    self.result_end =
                        self.with_tile_mut(i, |td| aom_reader_find_end(&td.bit_reader));
                }
            }
        }
    }

    pub(super) struct PredEnv {
        cm: *const AV1_COMMON,
        dcb: *mut DecoderCodingBlock,
        ipp: InterPredParams,
        obmc: ([*mut u8; 3], [*mut u8; 3]),
        ipp_ready: bool,
        obmc_ready: bool,
        mc_ext_dims: [(i32, i32); 2],
        intrabc_dims: (i32, i32),
    }

    enum PredFfi<'a> {
        PrepSub8x8(i32, i32, i32, [i32; 8], &'a mut MV),
        InitParams8x8([i32; 8], i32, i32, i32, int_interpfilters),
        InitComp,
        DistWtd(&'a MB_MODE_INFO, i32),
        GlobalMv(&'a MB_MODE_INFO, usize, &'a mut i32),
        InitWarp(&'a WarpTypesAllowed, i32, &'a MB_MODE_INFO),
        ScaleMv(
            &'a MV,
            [i32; 8],
            &'a mut (bool, i32, i32, i32, i32, mv32, MV),
        ),
        MakeInter(
            bool,
            i32,
            (i32, i32),
            i32,
            bool,
            (i32, i32),
            i32,
            isize,
            &'a mut SubpelParams,
        ),
        BuildInterIntra(i32, BLOCK_SIZE, &'a mut BUFFER_SET),
        SetupPre(i32, MV_REFERENCE_FRAME, i32, i32, i32),
        ObmcSetup,
        ObmcForeach(bool, i32, &'a mut build_prediction_ctxt),
        ObmcFinish(BLOCK_SIZE, i32),
    }

    impl PredEnv {
        // SAFETY: caller guarantees `cm` is valid for concurrent read access across tile
        // workers (only immutable leaf fields and reference frame buffers are read) and
        // `dcb` is exclusively owned by this worker thread.
        #[cfg_attr(not(debug_assertions), inline(always))]
        pub(super) unsafe fn new(cm: *const AV1_COMMON, dcb: *mut DecoderCodingBlock) -> Self {
            assert!(!cm.is_null() && !dcb.is_null());
            Self {
                cm,
                dcb,
                ipp: ::core::mem::zeroed(),
                obmc: ([::core::ptr::null_mut(); 3], [::core::ptr::null_mut(); 3]),
                ipp_ready: false,
                obmc_ready: false,
                mc_ext_dims: [(0, 0); 2],
                intrabc_dims: (0, 0),
            }
        }

        #[inline]
        fn xd_ptr(&self) -> *mut MACROBLOCKD {
            self.dcb
                .wrapping_byte_add(::core::mem::offset_of!(DecoderCodingBlock, xd))
                .cast()
        }

        #[inline]
        fn with_xd<R>(&self, f: impl FnOnce(&MACROBLOCKD) -> R) -> R {
            // SAFETY: `self.dcb` is exclusively owned by this worker; no alias lives across `f`.
            unsafe { f(&(*self.dcb).xd) }
        }

        #[inline]
        fn with_xd_mut<R>(&mut self, f: impl FnOnce(&mut MACROBLOCKD) -> R) -> R {
            // SAFETY: `self.dcb` is exclusively owned by this worker; no alias lives across `f`.
            unsafe { f(&mut (*self.dcb).xd) }
        }

        #[cfg_attr(not(debug_assertions), inline(always))]
        fn ffi(&mut self, op: PredFfi<'_>) {
            use super::{
                av1_build_interintra_predictor as f_bii, av1_build_obmc_inter_prediction as f_bo,
                av1_dist_wtd_comp_weight_assign as f_dw, av1_init_comp_mode as f_ic,
                av1_init_inter_params as f_ip, av1_init_warp_params as f_iw, av1_is_scaled as f_sc,
                av1_make_inter_predictor as f_mi, av1_make_masked_inter_predictor as f_mm,
                av1_scale_mv as f_smv, av1_scaled_x as f_sx, av1_scaled_y as f_sy,
                av1_setup_dst_planes as f_dp, av1_setup_obmc_dst_bufs as f_ob,
                av1_setup_pre_planes as f_pp, clamp_mv_to_umv_border_sb as f_cl,
                foreach_overlappable_nb_above as f_oa, foreach_overlappable_nb_left as f_ol,
                get_ref_frame_buf as f_rf, get_ref_scale_factors_const as f_rsf,
                is_cur_buf_hbd as f_hbd, is_global_mv_block as f_gm,
            };
            use PredFfi as F;
            let (cm, dcb, xd) = (self.cm, self.dcb, self.xd_ptr());
            let ipp: *mut InterPredParams = &raw mut self.ipp;
            let (o0, o1) = (self.obmc.0.as_mut_ptr(), self.obmc.1.as_mut_ptr());
            let mut so = [MAX_SB_SIZE; 3];
            let xpl: *mut macroblockd_plane = xd
                .wrapping_byte_add(::core::mem::offset_of!(MACROBLOCKD, plane))
                .cast();
            let fwd: *mut i32 = ipp
                .wrapping_byte_add(::core::mem::offset_of!(
                    InterPredParams,
                    conv_params.fwd_offset
                ))
                .cast();
            let bck: *mut i32 = ipp
                .wrapping_byte_add(::core::mem::offset_of!(
                    InterPredParams,
                    conv_params.bck_offset
                ))
                .cast();
            let udw: *mut i32 = ipp
                .wrapping_byte_add(::core::mem::offset_of!(
                    InterPredParams,
                    conv_params.use_dist_wtd_comp_avg
                ))
                .cast();
            let (cb_l, cb_a) = (
                Some(dec_build_prediction_by_left_pred as _),
                Some(dec_build_prediction_by_above_pred as _),
            );
            let (mi_row, mi_col, xd_mi, xd_gm) =
                self.with_xd(|x| (x.mi_row, x.mi_col, x.mi, x.global_motion));
            let sfi = cm
                .wrapping_byte_add(::core::mem::offset_of!(AV1_COMMON, sf_identity))
                .cast::<scale_factors>();
            let init_ptrs = match op {
                F::InitParams8x8(_, pl, ri, ibc, _) => {
                    let sf = if ibc != 0 {
                        sfi
                    } else {
                        let p = self.with_xd(|x| x.block_ref_scale_factors[ri as usize]);
                        assert!(!p.is_null());
                        p
                    };
                    let pre: *const buf_2d = xpl
                        .wrapping_add(pl as usize)
                        .wrapping_byte_add(if ibc != 0 {
                            ::core::mem::offset_of!(macroblockd_plane, dst)
                        } else {
                            ::core::mem::offset_of!(macroblockd_plane, pre)
                                + (ri as usize) * ::core::mem::size_of::<buf_2d>()
                        })
                        .cast();
                    (sf, pre)
                }
                F::PrepSub8x8(..) => {
                    assert!(!xd_mi.is_null());
                    (::core::ptr::null(), ::core::ptr::null())
                }
                F::GlobalMv(_, rf, _) => {
                    assert!(rf < 8 && !xd_gm.is_null());
                    (::core::ptr::null(), ::core::ptr::null())
                }
                F::ScaleMv(..) => {
                    assert!(!self.ipp.scale_factors.is_null());
                    (self.ipp.scale_factors, ::core::ptr::null())
                }
                _ => (::core::ptr::null(), ::core::ptr::null()),
            };
            let mk_dst = if let F::MakeInter(_, pl, (x, y), _, ext, (bx0, by0), _, _, _) = op {
                let db = self.with_xd(|d| d.plane[pl as usize].dst);
                let pb = self.ipp.ref_frame_buf;
                let dst_off = i64::from(db.stride)
                    .checked_mul(i64::from(y))
                    .and_then(|v| v.checked_add(i64::from(x)))
                    .and_then(|v| isize::try_from(v).ok())
                    .unwrap_or_else(|| oob_panic("MakeInter dst offset overflow"));
                let src_ptr = if ext || self.ipp.mode as u32 == WARP_PRED as u32 {
                    pb.buf0 as *const u8
                } else {
                    let src_off = i64::from(by0)
                        .checked_mul(i64::from(pb.stride))
                        .and_then(|v| v.checked_add(i64::from(bx0)))
                        .and_then(|v| isize::try_from(v).ok())
                        .unwrap_or_else(|| oob_panic("MakeInter src offset overflow"));
                    pb.buf0.wrapping_offset(src_off) as *const u8
                };
                (
                    db.buf.wrapping_offset(dst_off),
                    db.stride,
                    src_ptr,
                    pb.stride,
                )
            } else {
                (::core::ptr::null_mut(), 0, ::core::ptr::null(), 0)
            };
            let (bii_p, bii_s) = if let F::BuildInterIntra(pl, _, ref c) = op {
                (c.plane[pl as usize], c.stride[pl as usize])
            } else {
                (::core::ptr::null_mut(), 0)
            };
            let (mk_d, mk_ds, mk_p, mk_ps) = mk_dst;
            let (sf_i, pre_i) = init_ptrs;
            let mut pb_tmp = buf_2d {
                buf: ::core::ptr::null_mut(),
                buf0: ::core::ptr::null_mut(),
                width: 0,
                height: 0,
                stride: 0,
            };
            let mut init_args: Option<(
                i32,
                [i32; 8],
                *const scale_factors,
                *const buf_2d,
                int_interpfilters,
            )> = None;
            // SAFETY: `xd`/`ipp` are worker-owned; `cm` leaf fields and reference frame buffers are immutable and null-checked above.
            unsafe {
                match op {
                    F::PrepSub8x8(pl, row, col, a, out_mv) => {
                        let off = check_sub8x8_mi_bounds(
                            mi_row,
                            mi_col,
                            row,
                            col,
                            *(&raw const (*cm).mi_params.mi_rows),
                            *(&raw const (*cm).mi_params.mi_cols),
                            *(&raw const (*cm).mi_params.mi_stride),
                            *(&raw const (*cm).mi_params.mi_grid_size),
                            a[0],
                            a[1],
                        );
                        let m = *xd_mi.offset(off);
                        assert!(!m.is_null());
                        let (rf_p, sf) =
                            (f_rf(cm, (*m).ref_frame[0]), f_rsf(cm, (*m).ref_frame[0]));
                        assert!(!rf_p.is_null());
                        let b = &(*rf_p).buf;
                        let u0 = b.c2rust_unnamed_4.c2rust_unnamed;
                        pb_tmp.buf0 = if pl == 1 { u0.u_buffer } else { u0.v_buffer };
                        pb_tmp.width = b.c2rust_unnamed_1.c2rust_unnamed.uv_crop_width;
                        pb_tmp.height = b.c2rust_unnamed_2.c2rust_unnamed.uv_crop_height;
                        pb_tmp.stride = b.c2rust_unnamed_3.c2rust_unnamed.uv_stride;
                        assert!(
                            !pb_tmp.buf0.is_null()
                                && pb_tmp.width > 0
                                && pb_tmp.height > 0
                                && pb_tmp.stride > 0
                        );
                        init_args = Some((pl, a, sf, &raw const pb_tmp, (*m).interp_filters));
                        *out_mv = (*m).mv[0].as_mv;
                    }
                    F::InitParams8x8(a, pl, _, _, fl) => {
                        init_args = Some((pl, a, sf_i, pre_i, fl));
                    }
                    F::InitComp => f_ic(ipp),
                    F::DistWtd(mi, ic) => {
                        if (*(&raw const (*cm).seq_params)).is_null()
                            || (*(&raw const (*cm).cur_frame)).is_null()
                        {
                            oob_panic("DistWtd null seq_params or cur_frame");
                        }
                        f_dw(cm, mi, fwd, bck, udw, ic);
                    }
                    F::GlobalMv(mi, rf, o) => *o = f_gm(mi, (*xd_gm.add(rf)).wmtype),
                    F::InitWarp(wt, ri, mi) => f_iw(ipp, wt, ri, xd, mi),
                    F::ScaleMv(mv, a, o) => {
                        let (sc, cl) = (f_sc(sf_i) != 0, f_cl(xd, mv, a[0], a[1], a[2], a[3]));
                        let (z, zm) = (mv32 { row: 0, col: 0 }, MV { row: 0, col: 0 });
                        let (sx, sy) = if sc {
                            (f_sx(a[4], sf_i), f_sy(a[5], sf_i))
                        } else {
                            (0, 0)
                        };
                        let (sm, um) = if sc {
                            (f_smv(&cl, a[6], a[7], sf_i), zm)
                        } else {
                            (z, cl)
                        };
                        *o = (sc, (*sf_i).x_step_q4, (*sf_i).y_step_q4, sx, sy, sm, um);
                    }
                    F::MakeInter(uni, _, _, r0, ext, _, bw, pad, sp) => {
                        let (src, ss) = if ext {
                            let mc = (*dcb).mc_buf[r0 as usize];
                            assert!(!mc.is_null());
                            (mc.wrapping_offset(pad) as *const u8, bw)
                        } else {
                            (mk_p, mk_ps)
                        };
                        if uni {
                            f_mi(src, ss, mk_d, mk_ds, ipp, sp)
                        } else {
                            f_mm(src, ss, mk_d, mk_ds, ipp, sp)
                        }
                    }
                    F::BuildInterIntra(pl, bs, c) => f_bii(cm, xd, bii_p, bii_s, c, pl, bs),
                    F::SetupPre(ri, f, r, c, np) => {
                        let (rf_p, sf) = (f_rf(cm, f), f_rsf(cm, f));
                        assert!(!rf_p.is_null());
                        (*xd).block_ref_scale_factors[ri as usize] = sf;
                        f_pp(xd, ri, &(*rf_p).buf, r, c, sf, np);
                    }
                    F::ObmcSetup => f_ob(xd, o0, o1),
                    F::ObmcForeach(left, nb, c) => {
                        let cp = (c as *mut build_prediction_ctxt).cast();
                        if left {
                            f_ol(cm, xd, nb, cb_l, cp)
                        } else {
                            f_oa(cm, xd, nb, cb_a, cp)
                        }
                    }
                    F::ObmcFinish(bs, np) => {
                        let cf = *(&raw const (*cm).cur_frame);
                        assert!(!cf.is_null());
                        f_dp(xpl, bs, &raw mut (*cf).buf, mi_row, mi_col, 0, np);
                        f_bo(cm, xd, o0, so.as_mut_ptr(), o1, so.as_mut_ptr());
                    }
                }
                if let Some((pl, a, sf, pre, fl)) = init_args {
                    let cb = (*xd).cur_buf;
                    if cb.is_null() {
                        oob_panic("PredEnv null xd.cur_buf");
                    }
                    *ipp = ::core::mem::zeroed();
                    let h = f_hbd(xd);
                    f_ip(
                        ipp, a[0], a[1], a[2], a[3], a[4], a[5], a[6], h, a[7], sf, pre, fl,
                    );
                    self.intrabc_dims = if a[7] != 0 {
                        let u = usize::from(pl > 0);
                        (
                            (*(&raw const (*cb).c2rust_unnamed)).widths[u],
                            (*(&raw const (*cb).c2rust_unnamed_0)).heights[u],
                        )
                    } else {
                        (0, 0)
                    };
                }
            }
        }

        // SAFETY: caller guarantees `r` points to `p.w` readable samples per row up to row `p.h - 1`,
        // `d` points to `p.bw * p.bh` writable samples in `dcb.mc_buf`, and `p.left + p.copy + p.right == p.bw`.
        unsafe fn extend_rows<T: Copy>(mut r: *const T, mut d: *mut T, p: McRowParams) {
            let mut y0 = p.y0;
            for _ in 0..p.bh {
                let src = ::core::slice::from_raw_parts(r, p.w);
                let dst = ::core::slice::from_raw_parts_mut(d.cast(), p.bw as usize);
                core::fill_mc_border_row(src, dst, p.x0, p.left, p.copy, p.right);
                d = d.wrapping_offset(p.bw as isize);
                y0 += 1;
                if y0 > 0 && y0 < p.h {
                    r = r.wrapping_offset(p.s);
                }
            }
        }
    }

    #[derive(Copy, Clone)]
    struct McRowParams {
        w: usize,
        h: i32,
        s: isize,
        bw: i32,
        bh: i32,
        x0: i32,
        y0: i32,
        left: usize,
        copy: usize,
        right: usize,
    }

    impl core::PredOps for PredEnv {
        #[inline]
        fn xd_subsampling(&self, plane: i32) -> (i32, i32) {
            assert!((0..3).contains(&plane));
            self.with_xd(|x| {
                let p = &x.plane[plane as usize];
                (p.subsampling_x, p.subsampling_y)
            })
        }

        #[inline]
        fn xd_mi_pos(&self) -> (i32, i32) {
            self.with_xd(|x| (x.mi_row, x.mi_col))
        }

        #[inline]
        fn xd_is_chroma_ref(&self) -> bool {
            self.with_xd(|x| x.is_chroma_ref)
        }

        #[inline]
        fn xd_plane_dims(&self, plane: i32) -> (i32, i32) {
            assert!((0..3).contains(&plane));
            self.with_xd(|x| {
                let p = &x.plane[plane as usize];
                (p.width as i32, p.height as i32)
            })
        }

        #[inline]
        fn xd_obmc_avail(&self) -> (bool, bool) {
            self.with_xd(|x| (x.up_available, x.left_available))
        }

        #[inline]
        fn xd_obmc_begin_above(&mut self) -> (i32, i32, i32) {
            self.with_xd_mut(|xd| {
                let h = xd.height as i32 * MI_SIZE;
                let ph = (h / 2).min(32);
                xd.mb_to_bottom_edge += (h - ph) * 8;
                (h, ph, xd.mb_to_right_edge)
            })
        }

        #[inline]
        fn xd_obmc_end_above(&mut self, far: i32, h: i32, ph: i32) {
            self.with_xd_mut(|xd| {
                xd.mb_to_left_edge = -(xd.mi_col * (1 << 2) * 8);
                xd.mb_to_right_edge = far;
                xd.mb_to_bottom_edge -= (h - ph) * 8;
            });
        }

        #[inline]
        fn xd_obmc_begin_left(&mut self) -> (i32, i32, i32) {
            self.with_xd_mut(|xd| {
                let w = xd.width as i32 * MI_SIZE;
                let pw = (w / 2).min(32);
                xd.mb_to_right_edge += (w - pw) * 8;
                (w, pw, xd.mb_to_bottom_edge)
            })
        }

        #[inline]
        fn xd_obmc_end_left(&mut self, far: i32, w: i32, pw: i32) {
            self.with_xd_mut(|xd| {
                xd.mb_to_top_edge = -(xd.mi_row * (1 << 2) * 8);
                xd.mb_to_right_edge -= (w - pw) * 8;
                xd.mb_to_bottom_edge = far;
            });
        }

        #[inline]
        fn with_mbmi<R>(&mut self, f: impl FnOnce(&MB_MODE_INFO) -> R) -> R {
            // SAFETY: `*(*self.dcb).xd.mi` is initialized and owned by this worker's block.
            unsafe {
                let s = (*self.dcb).xd.mi;
                assert!(!s.is_null() && !(*s).is_null());
                f(&**s)
            }
        }

        #[cfg_attr(not(debug_assertions), inline(always))]
        fn query(&mut self, q: core::PredQuery) -> i32 {
            use core::PredQuery as Q;
            let xd = self.xd_ptr();
            let pl_p = if let Q::SkipU4x4Obmc { plane, .. } = q {
                assert!((0..3).contains(&plane));
                xd.wrapping_byte_add(
                    ::core::mem::offset_of!(MACROBLOCKD, plane)
                        + (plane as usize) * ::core::mem::size_of::<macroblockd_plane>(),
                )
                .cast()
            } else {
                ::core::ptr::null()
            };
            // SAFETY: passes raw pointers directly with no live `&mut` into `cm` or `xd`.
            unsafe {
                match q {
                    Q::NumPlanes => av1_num_planes(self.cm),
                    Q::IsSub8x8Inter {
                        plane: p,
                        bsize: b,
                        is_intrabc: i,
                        build_for_obmc: o,
                    } => i32::from(is_sub8x8_inter(xd, p, b, i, o)),
                    Q::SkipU4x4Obmc {
                        bsize: b, dir: d, ..
                    } => av1_skip_u4x4_pred_in_obmc(b, pl_p, d),
                }
            }
        }

        #[cfg_attr(not(debug_assertions), inline(always))]
        fn exec(&mut self, cmd: core::PredCmd<'_>) {
            use core::PredCmd as P;
            use PredFfi as F;
            match cmd {
                P::PrepSub8x8 {
                    plane,
                    row,
                    col,
                    b4_w,
                    b4_h,
                    pre_x,
                    pre_y,
                    use_intrabc,
                    out_mv,
                } => {
                    if !(1..3).contains(&plane) {
                        oob_panic("PrepSub8x8 plane out of bounds");
                    }
                    let (bd, sx, sy) = self.with_xd(|x| {
                        (
                            x.bd,
                            x.plane[plane as usize].subsampling_x,
                            x.plane[plane as usize].subsampling_y,
                        )
                    });
                    self.mc_ext_dims[0] = (0, 0);
                    self.ffi(F::PrepSub8x8(
                        plane,
                        row,
                        col,
                        [b4_w, b4_h, pre_y, pre_x, sx, sy, bd, use_intrabc],
                        out_mv,
                    ));
                    self.ipp.conv_params =
                        get_conv_params_no_round(0, plane, ::core::ptr::null_mut(), 0, 0, bd);
                    self.ipp_ready = true;
                }
                P::Prep8x8Plus {
                    plane,
                    mi,
                    ref_idx,
                    is_compound,
                    is_intrabc,
                    build_for_obmc,
                    bw,
                    bh,
                    pre_x,
                    pre_y,
                    out_mv,
                } => {
                    if !((0..3).contains(&plane) && (0..2).contains(&ref_idx)) {
                        oob_panic("Prep8x8Plus plane or ref_idx out of bounds");
                    }
                    if (is_intrabc != 0) != (mi.use_intrabc() != 0) {
                        oob_panic("Prep8x8Plus mismatched is_intrabc");
                    }
                    self.mc_ext_dims[ref_idx as usize] = (0, 0);
                    let (bd, sx, sy, tmp_c, smask) = self.with_xd(|x| {
                        (
                            x.bd,
                            x.plane[plane as usize].subsampling_x,
                            x.plane[plane as usize].subsampling_y,
                            x.tmp_conv_dst,
                            x.seg_mask,
                        )
                    });
                    self.ffi(F::InitParams8x8(
                        [bw, bh, pre_y, pre_x, sx, sy, bd, mi.use_intrabc() as i32],
                        plane,
                        ref_idx,
                        is_intrabc,
                        mi.interp_filters,
                    ));
                    if is_compound != 0 {
                        self.ffi(F::InitComp);
                    }
                    self.ipp.conv_params = get_conv_params_no_round(
                        ref_idx,
                        plane,
                        tmp_c,
                        MAX_SB_SIZE,
                        is_compound,
                        bd,
                    );
                    self.ffi(F::DistWtd(mi, is_compound));
                    if build_for_obmc == 0 {
                        let mut g_ok = 0;
                        self.ffi(F::GlobalMv(
                            mi,
                            mi.ref_frame[ref_idx as usize] as usize,
                            &mut g_ok,
                        ));
                        let wt = WarpTypesAllowed {
                            global_warp_allowed: g_ok,
                            local_warp_allowed: i32::from(
                                mi.motion_mode as i32 == WARPED_CAUSAL as i32,
                            ),
                        };
                        self.ffi(F::InitWarp(&wt, ref_idx, mi));
                    }
                    if is_masked_compound_type(mi.interinter_comp.type_0) != 0 {
                        self.ipp.sb_type = mi.bsize;
                        self.ipp.mask_comp = mi.interinter_comp;
                        if ref_idx == 1 {
                            self.ipp.conv_params.do_average = 0;
                            self.ipp.comp_mode = MASK_COMP;
                        }
                        self.ipp.mask_comp.seg_mask = smask;
                    }
                    self.ipp_ready = true;
                    // SAFETY: `mi.mv[ref_idx]` is initialized as `as_mv`.
                    *out_mv = unsafe { mi.mv[ref_idx as usize].as_mv };
                }
                P::ScaleAndClampMv(mv, mi_x, mi_y, out) => {
                    assert!(self.ipp_ready);
                    let p = self.ipp;
                    let (bw, bh, sx, sy) = (
                        p.block_width,
                        p.block_height,
                        p.subsampling_x,
                        p.subsampling_y,
                    );
                    let (ox, oy) = (
                        (p.pix_col << SUBPEL_BITS) + mv.col as i32 * (1 << (1 - sx)),
                        (p.pix_row << SUBPEL_BITS) + mv.row as i32 * (1 << (1 - sy)),
                    );
                    let mut r = (
                        false,
                        0,
                        0,
                        0,
                        0,
                        mv32 { row: 0, col: 0 },
                        MV { row: 0, col: 0 },
                    );
                    self.ffi(F::ScaleMv(mv, [bw, bh, sx, sy, ox, oy, mi_x, mi_y], &mut r));
                    *out = core::ScaledMvInfo {
                        is_scaled: r.0,
                        x_step_q4: r.1,
                        y_step_q4: r.2,
                        spx: r.3,
                        spy: r.4,
                        smv: r.5,
                        umv: r.6,
                        pix_col: p.pix_col,
                        pix_row: p.pix_row,
                        bw,
                        bh,
                        ssx: sx,
                        ssy: sy,
                        pre_w: p.ref_frame_buf.width,
                        pre_h: p.ref_frame_buf.height,
                        is_warp: p.mode as u32 == WARP_PRED as u32,
                        is_intrabc: p.is_intrabc != 0,
                    };
                }
                P::ExtendMcBorder {
                    ref_0,
                    b_w,
                    b_h,
                    x0,
                    y0,
                    left,
                    copy,
                    right,
                    row_off,
                } => {
                    assert!(self.ipp_ready && (0..2).contains(&ref_0));
                    let (pb, hbd) = (self.ipp.ref_frame_buf, self.ipp.use_hbd_buf != 0);
                    assert!(
                        b_w >= 0
                            && b_h >= 0
                            && pb.width > 0
                            && pb.height > 0
                            && row_off == y0.clamp(0, pb.height - 1)
                            && !pb.buf0.is_null()
                    );
                    let sum = left
                        .checked_add(copy)
                        .and_then(|v| v.checked_add(right))
                        .expect("mc border span overflow");
                    assert_eq!(sum, b_w as usize);
                    if copy != 0 {
                        let start = i64::from(x0)
                            .checked_add(i64::try_from(left).expect("mc border left overflow"))
                            .expect("mc border start overflow");
                        assert!(start >= 0);
                        assert!((start as usize)
                            .checked_add(copy)
                            .is_some_and(|e| e <= pb.width as usize));
                    }
                    assert!((b_w as u64)
                        .checked_mul(b_h as u64)
                        .is_some_and(|n| n <= MC_TEMP_BUF_PELS as u64));
                    let mp = McRowParams {
                        w: pb.width as usize,
                        h: pb.height,
                        s: pb.stride as isize,
                        bw: b_w,
                        bh: b_h,
                        x0,
                        y0,
                        left,
                        copy,
                        right,
                    };
                    let roff = (row_off as isize) * mp.s;
                    // SAFETY: `dcb.mc_buf[ref_0]` is owned by this worker; all row/col spans are validated above.
                    unsafe {
                        let dm = (*self.dcb).mc_buf[ref_0 as usize];
                        assert!(!dm.is_null());
                        if hbd {
                            let r = ::core::ptr::with_exposed_provenance::<u16>(
                                (pb.buf0 as usize) << 1,
                            )
                            .wrapping_offset(roff);
                            let d =
                                ::core::ptr::with_exposed_provenance_mut::<u16>((dm as usize) << 1);
                            Self::extend_rows(r, d, mp);
                        } else {
                            Self::extend_rows(pb.buf0.wrapping_offset(roff), dm, mp);
                        }
                    }
                    self.mc_ext_dims[ref_0 as usize] = (b_w, b_h);
                }
                P::RunMakeInterPred {
                    plane,
                    dst_xy,
                    ref_0,
                    extended,
                    block_x0,
                    block_y0,
                    b_w,
                    pad_off,
                    subpel,
                } => {
                    if !(self.ipp_ready && (0..3).contains(&plane) && (0..2).contains(&ref_0)) {
                        oob_panic("RunMakeInterPred unready or bad plane/ref");
                    }
                    let (db, pw, ph) = self.with_xd(|d| {
                        let pd = &d.plane[plane as usize];
                        (pd.dst, pd.width, pd.height)
                    });
                    let (bw, bh) = (self.ipp.block_width, self.ipp.block_height);
                    let (x, y) = dst_xy;
                    let dst_ok = !db.buf.is_null()
                        && db.stride > 0
                        && x >= 0
                        && y >= 0
                        && bw > 0
                        && bh > 0
                        && i64::from(x)
                            .checked_add(i64::from(bw))
                            .is_some_and(|e| e <= i64::from(db.stride) && e <= i64::from(pw))
                        && i64::from(y)
                            .checked_add(i64::from(bh))
                            .is_some_and(|e| e <= i64::from(ph))
                        && i64::from(y)
                            .checked_add(i64::from(bh) - 1)
                            .and_then(|r| r.checked_mul(i64::from(db.stride)))
                            .and_then(|v| v.checked_add(i64::from(x) + i64::from(bw)))
                            .is_some_and(|e| isize::try_from(e).is_ok());
                    if !dst_ok {
                        oob_panic("RunMakeInterPred dst bounds invalid");
                    }
                    let is_warp = self.ipp.mode as u32 == WARP_PRED as u32;
                    let need_x_pad = subpel.subpel_x != 0 || subpel.xs != SCALE_SUBPEL_SHIFTS;
                    let need_y_pad = subpel.subpel_y != 0 || subpel.ys != SCALE_SUBPEL_SHIFTS;
                    let is_scaled =
                        subpel.xs != SCALE_SUBPEL_SHIFTS || subpel.ys != SCALE_SUBPEL_SHIFTS;
                    if extended {
                        let (ext_w, ext_h) = self.mc_ext_dims[ref_0 as usize];
                        let ext_len = i64::from(ext_w) * i64::from(ext_h);
                        let ext_ok = ext_w > 0
                            && ext_h > 0
                            && b_w == ext_w
                            && pad_off >= 0
                            && (pad_off as i64) < ext_len;
                        if !ext_ok {
                            oob_panic("RunMakeInterPred extended mc_buf bounds invalid");
                        }
                        let (pad_r, pad_c) = (
                            pad_off as i64 / i64::from(ext_w),
                            pad_off as i64 % i64::from(ext_w),
                        );
                        let pad_ok = (!need_x_pad || pad_c >= i64::from(AOM_INTERP_EXTEND - 1))
                            && (!need_y_pad || pad_r >= i64::from(AOM_INTERP_EXTEND - 1))
                            && (is_scaled
                                || is_warp
                                || (pad_c + i64::from(bw) <= i64::from(ext_w)
                                    && pad_r + i64::from(bh) <= i64::from(ext_h)));
                        if !pad_ok {
                            oob_panic("RunMakeInterPred pad_off out of bounds");
                        }
                    } else if self.ipp.is_intrabc != 0 {
                        let pb = self.ipp.ref_frame_buf;
                        let (aligned_w, aligned_h) = self.intrabc_dims;
                        let x_extra = i64::from(subpel.subpel_x != 0);
                        let y_extra = i64::from(subpel.subpel_y != 0);
                        let src_ok = !pb.buf0.is_null()
                            && !is_scaled
                            && !is_warp
                            && pb.stride > 0
                            && aligned_w > 0
                            && aligned_h > 0
                            && aligned_w <= pb.stride
                            && block_x0 >= 0
                            && block_y0 >= 0
                            && i64::from(block_x0)
                                .checked_add(i64::from(bw) + x_extra)
                                .is_some_and(|e| e <= i64::from(aligned_w))
                            && i64::from(block_y0)
                                .checked_add(i64::from(bh) + y_extra)
                                .is_some_and(|e| e <= i64::from(aligned_h))
                            && i64::from(block_y0)
                                .checked_add(i64::from(bh) + y_extra - 1)
                                .and_then(|r| r.checked_mul(i64::from(pb.stride)))
                                .and_then(|v| {
                                    v.checked_add(i64::from(block_x0) + i64::from(bw) + x_extra)
                                })
                                .is_some_and(|e| isize::try_from(e).is_ok());
                        if !src_ok {
                            oob_panic("RunMakeInterPred IntraBC src bounds invalid");
                        }
                    } else {
                        let pb = self.ipp.ref_frame_buf;
                        let src_ok = !pb.buf0.is_null()
                            && pb.width > 0
                            && pb.height > 0
                            && pb.stride > 0
                            && (is_warp
                                || (block_x0 >= 0
                                    && block_y0 >= 0
                                    && block_x0 < pb.width
                                    && block_y0 < pb.height
                                    && (!need_x_pad || block_x0 >= AOM_INTERP_EXTEND - 1)
                                    && (!need_y_pad || block_y0 >= AOM_INTERP_EXTEND - 1)));
                        if !src_ok {
                            oob_panic("RunMakeInterPred ref_frame_buf src bounds invalid");
                        }
                    }
                    let uni = self.ipp.comp_mode as u32 == UNIFORM_SINGLE as u32
                        || self.ipp.comp_mode as u32 == UNIFORM_COMP as u32;
                    self.ffi(F::MakeInter(
                        uni,
                        plane,
                        dst_xy,
                        ref_0,
                        extended,
                        (block_x0, block_y0),
                        b_w,
                        pad_off,
                        subpel,
                    ));
                }
                P::BuildInterIntra(pl, bs) => {
                    assert!((0..3).contains(&pl));
                    let mut ctx = self.with_xd(|x| BUFFER_SET {
                        plane: [x.plane[0].dst.buf, x.plane[1].dst.buf, x.plane[2].dst.buf],
                        stride: [
                            x.plane[0].dst.stride,
                            x.plane[1].dst.stride,
                            x.plane[2].dst.stride,
                        ],
                    });
                    self.ffi(F::BuildInterIntra(pl, bs, &mut ctx));
                }
                P::SetupPrePlanes(ri, f, r, c, np) => {
                    assert!((0..2).contains(&ri) && (0..=3).contains(&np));
                    self.ffi(F::SetupPre(ri, f, r, c, np));
                }
                P::ObmcSetupBufs => {
                    self.ffi(F::ObmcSetup);
                    self.obmc_ready = true;
                }
                P::ObmcForeach(left, nb, far) => {
                    assert!(self.obmc_ready);
                    let (mut s, mut w, mut h) =
                        ([MAX_SB_SIZE; 3], [MAX_SB_SIZE; 3], [MAX_SB_SIZE; 3]);
                    let mut ctxt = build_prediction_ctxt {
                        cm: self.cm,
                        tmp_buf: if left {
                            self.obmc.1.as_mut_ptr()
                        } else {
                            self.obmc.0.as_mut_ptr()
                        },
                        tmp_width: w.as_mut_ptr(),
                        tmp_height: h.as_mut_ptr(),
                        tmp_stride: s.as_mut_ptr(),
                        mb_to_far_edge: *far,
                        dcb: self.dcb.cast(),
                    };
                    self.ffi(F::ObmcForeach(left, nb, &mut ctxt));
                    *far = ctxt.mb_to_far_edge;
                }
                P::ObmcFinish(bs, np) => {
                    assert!(self.obmc_ready && (0..=3).contains(&np));
                    self.ffi(F::ObmcFinish(bs, np));
                }
            }
        }
    }

    pub(super) struct TileEnv {
        pbi: *mut AV1Decoder,
        cm: *mut AV1_COMMON,
        td: *mut ThreadData,
        thread_data: *mut DecWorkerData,
        data_end: *const u8,
        info: core::TileFrameInfo,
        above_mi_cols: i32,
        mi_grid_size: i32,
        mi_stride: i32,
        cb_buffer_set: bool,
        cb_planes: usize,
    }

    #[derive(Copy, Clone)]
    enum TileSyncKind {
        Lock,
        Unlock,
        Wait,
        Signal,
        Broadcast,
    }

    #[derive(Copy, Clone)]
    enum TileSync {
        RowMt(TileSyncKind),
        RowSync(i32, i32, TileSyncKind),
    }

    #[derive(Copy, Clone)]
    enum TileErr {
        Xd,
        Pbi,
        Worker,
    }

    enum TileHotFfi {
        SetMiOffsets(i32, i32),
        FillMiRow(isize, usize),
        SetMiPtrs(isize, i32),
        SetPlaneN4(i32, i32, i32),
        SetEntropyCtx(i32, i32, i32),
        SetMiRowCol(i32, i32, i32, i32),
        SetupDstPlanes(BLOCK_SIZE, i32, i32, i32),
        ReadModeInfo(i32, i32),
        TxfmPartUpd(i32, i32, TX_SIZE, TX_SIZE, i64),
        SetTxfmCtxs(TX_SIZE, i32, i32, i32),
        ResetEntropyCtx(BLOCK_SIZE, i32),
        UpdExtPartCtx(i32, i32, BLOCK_SIZE, BLOCK_SIZE, PARTITION_TYPE),
        ReadCoeffsTxb(i32, i32, i32, TX_SIZE),
        PredictIntra(i32, i32, i32, TX_SIZE),
        CflStoreTx(i32, i32, TX_SIZE, BLOCK_SIZE),
        CflStoreBlock(BLOCK_SIZE, TX_SIZE),
        InvTx(i32, i32, i32, TX_SIZE, isize, u16, u16),
    }

    enum TileColdFfi<'a> {
        Sync(TileSync),
        CflInit,
        ReadCurSbCol(i32, i32, &'a mut i32),
        WriteCurSbCol(i32, i32, i32),
        VisitPalette(bool),
        LrCorners(i32, i32, i32, BLOCK_SIZE, &'a mut [i32; 4], &'a mut bool),
        ResetTileCtx(i32, i32, i32, &'a mut (i32, i32, i32, i32)),
        ZeroLeftCtx,
        RowMtTileState(i32, &'a mut [i32; 6]),
        RowMtAddParseDone(i32, i32),
        RowMtClaimJob(i32, i32, &'a mut i32),
        RowMtAdjWorking(i32, i32),
        RowMtSetExit,
        Raise(TileErr, aom_codec_err_t, &'a [u8]),
        RaiseFmt(
            TileErr,
            aom_codec_err_t,
            *const ::core::ffi::c_char,
            i32,
            i32,
        ),
        RaiseBool(TileErr),
    }

    fn build_tile_info(
        num_planes: i32,
        mi_rows: i32,
        mi_cols: i32,
        s: &SequenceHeader,
        tl: &CommonTileParams,
        f: &FeatureFlags,
        qp: &CommonQuantParams,
        delta_q_present: bool,
        rst_types: [RestorationType; 3],
    ) -> core::TileFrameInfo {
        core::TileFrameInfo {
            num_planes,
            mi_rows,
            mi_cols,
            tile_cols: tl.cols,
            large_scale: tl.large_scale != 0,
            disable_cdf_update: f.disable_cdf_update,
            tx_mode: f.tx_mode,
            delta_q_present,
            sb_size: s.sb_size,
            mib_size: s.mib_size,
            mib_size_log2: s.mib_size_log2,
            bit_depth: s.bit_depth,
            subsampling_x: s.subsampling_x,
            subsampling_y: s.subsampling_y,
            y_dc_delta_q: qp.y_dc_delta_q,
            u_dc_delta_q: qp.u_dc_delta_q,
            u_ac_delta_q: qp.u_ac_delta_q,
            v_dc_delta_q: qp.v_dc_delta_q,
            v_ac_delta_q: qp.v_ac_delta_q,
            rst_types,
        }
    }

    impl TileEnv {
        // SAFETY: caller guarantees `pbi` and `(*pbi).common` (with non-null `seq_params`) are
        // valid for concurrent tile-worker leaf reads and synchronized queue/row-MT accesses;
        // `td` (and non-null `thread_data`) are exclusively owned by this worker thread; and
        // `data_end` is the live packet end bound.
        #[inline]
        pub(super) unsafe fn new(
            pbi: *mut AV1Decoder,
            td: *mut ThreadData,
            thread_data: *mut DecWorkerData,
            data_end: *const u8,
        ) -> Self {
            assert!(!pbi.is_null() && !td.is_null());
            let cm = &raw mut (*pbi).common;
            let s = *(&raw const (*cm).seq_params);
            assert!(!s.is_null());
            let (mr, mc, ms, mgs) = (
                *(&raw const (*cm).mi_params.mi_rows),
                *(&raw const (*cm).mi_params.mi_cols),
                *(&raw const (*cm).mi_params.mi_stride),
                *(&raw const (*cm).mi_params.mi_grid_size),
            );
            let above_mi_cols = *(&raw const (*cm).above_contexts.num_mi_cols);
            let dq = *(&raw const (*cm).delta_q_info.delta_q_present_flag) != 0;
            let rt =
                ::core::array::from_fn(|p| *(&raw const (*cm).rst_info[p].frame_restoration_type));
            let (tl, fl, qp) = (
                &*(&raw const (*cm).tiles),
                &*(&raw const (*cm).features),
                &*(&raw const (*cm).quant_params),
            );
            let info = build_tile_info(av1_num_planes(cm), mr, mc, &*s, tl, fl, qp, dq, rt);
            Self {
                pbi,
                cm,
                td,
                thread_data,
                data_end,
                info,
                above_mi_cols,
                mi_grid_size: mgs,
                mi_stride: ms,
                cb_buffer_set: false,
                cb_planes: 0,
            }
        }

        #[inline]
        fn dcb_ptr(&self) -> *mut DecoderCodingBlock {
            self.td
                .wrapping_byte_add(::core::mem::offset_of!(ThreadData, dcb))
                .cast()
        }

        #[inline]
        fn xd_ptr(&self) -> *mut MACROBLOCKD {
            self.td
                .wrapping_byte_add(::core::mem::offset_of!(ThreadData, dcb.xd))
                .cast()
        }

        #[inline]
        fn with_dcb<R>(&self, f: impl FnOnce(&DecoderCodingBlock) -> R) -> R {
            // SAFETY: `(*self.td).dcb` is exclusively owned by this worker thread.
            unsafe { f(&(*self.td).dcb) }
        }

        #[inline]
        fn with_dcb_mut<R>(&mut self, f: impl FnOnce(&mut DecoderCodingBlock) -> R) -> R {
            // SAFETY: `(*self.td).dcb` is exclusively owned by this worker thread.
            unsafe { f(&mut (*self.td).dcb) }
        }

        #[inline]
        fn tile_data_ptr(&self, idx: i32) -> *mut TileDataDec {
            // SAFETY: reads immutable `allocated_tiles` and `tile_data` leaf fields via raw pointers.
            let (nt, base) = unsafe {
                (
                    *(&raw const (*self.pbi).allocated_tiles),
                    *(&raw const (*self.pbi).tile_data),
                )
            };
            assert!(idx >= 0 && idx < nt && !base.is_null());
            base.wrapping_offset(idx as isize)
        }

        #[inline]
        fn row_sync_ptrs(
            &self,
            idx: i32,
        ) -> (
            i32,
            i32,
            i32,
            *mut pthread_mutex_t,
            *mut pthread_cond_t,
            *mut i32,
        ) {
            let tp = self.tile_data_ptr(idx);
            // SAFETY: reads immutable sync metadata and buffer pointers of `tile_data[idx].dec_row_mt_sync`.
            unsafe {
                let s = &raw const (*tp).dec_row_mt_sync;
                (
                    *(&raw const (*s).sync_range),
                    *(&raw const (*s).intrabc_extra_top_right_sb_delay),
                    *(&raw const (*s).allocated_sb_rows),
                    *(&raw const (*s).mutex_),
                    *(&raw const (*s).cond_),
                    *(&raw const (*s).cur_sb_col),
                )
            }
        }

        #[inline]
        fn row_mt_sync_ptrs(&self) -> (*mut pthread_mutex_t, *mut pthread_cond_t) {
            // SAFETY: reads immutable `row_mt_mutex_` and `row_mt_cond_` leaf pointers via `&raw const`.
            unsafe {
                (
                    *(&raw const (*self.pbi).row_mt_mutex_),
                    *(&raw const (*self.pbi).row_mt_cond_),
                )
            }
        }

        #[inline]
        fn row_sync_info(&self, idx: i32) -> (i32, i32, i32) {
            let (sr, d, rows, _, _, _) = self.row_sync_ptrs(idx);
            (sr, d, rows)
        }

        #[cfg_attr(not(debug_assertions), inline(always))]
        fn hot_ffi(&mut self, op: TileHotFfi) {
            use super::{
                av1_get_tx_type as f_tt, av1_inverse_transform_block as f_itx,
                av1_predict_intra_block_facade as f_pi, av1_read_coeffs_txb as f_rc,
                av1_read_mode_info as f_rmi, av1_reset_entropy_context as f_rec,
                av1_setup_dst_planes as f_dp, cfl_store_block as f_csb, cfl_store_tx as f_cst,
                set_entropy_context as f_sec, set_mi_offsets as f_smo, set_mi_row_col as f_mrc,
                set_plane_n4 as f_sn4, set_txfm_ctxs as f_stc, txfm_partition_update as f_tpu,
                update_ext_partition_context as f_epc,
            };
            use TileHotFfi as H;
            let (pbi, cm, td, dcb, xd) =
                (self.pbi, self.cm, self.td, self.dcb_ptr(), self.xd_ptr());
            let mp: *const CommonModeInfoParams = cm
                .wrapping_byte_add(::core::mem::offset_of!(AV1_COMMON, mi_params))
                .cast();
            let xtl: *const TileInfo = xd
                .wrapping_byte_add(::core::mem::offset_of!(MACROBLOCKD, tile))
                .cast();
            let xpl: *mut macroblockd_plane = xd
                .wrapping_byte_add(::core::mem::offset_of!(MACROBLOCKD, plane))
                .cast();
            let (mr, mc) = (self.info.mi_rows, self.info.mi_cols);
            let inv = if let H::InvTx(pl, _, _, _, doff, cb_o, txb_o) = op {
                self.with_dcb(|d| {
                    let p = pl as usize;
                    let db = d.xd.plane[p].dst;
                    (
                        db.buf.wrapping_offset(doff),
                        db.stride,
                        d.dqcoeff_block[p].wrapping_offset(cb_o as isize),
                        d.eob_data[p].wrapping_offset(txb_o as isize),
                    )
                })
            } else {
                (
                    ::core::ptr::null_mut(),
                    0,
                    ::core::ptr::null_mut(),
                    ::core::ptr::null_mut(),
                )
            };
            let tpu = if let H::TxfmPartUpd(r, c, _, _, _) = op {
                self.with_dcb(|d| {
                    (
                        d.xd.above_txfm_context.wrapping_offset(c as isize),
                        d.xd.left_txfm_context.wrapping_offset(r as isize),
                    )
                })
            } else {
                (::core::ptr::null_mut(), ::core::ptr::null_mut())
            };
            // SAFETY: worker-owned `td`/`dcb`/`xd`, disjoint per-tile cells, and immutable `cm` leaf reads.
            unsafe {
                match op {
                    H::SetMiOffsets(r, c) => f_smo(mp, xd, r, c),
                    H::FillMiRow(o, n) => {
                        ::core::slice::from_raw_parts_mut((*xd).mi.offset(o), n).fill(*(*xd).mi)
                    }
                    H::SetMiPtrs(o, st) => {
                        ((*xd).mi, (*xd).tx_type_map, (*xd).tx_type_map_stride) = (
                            (*(&raw const (*mp).mi_grid_base)).offset(o),
                            (*(&raw const (*mp).tx_type_map)).offset(o),
                            st,
                        );
                    }
                    H::SetPlaneN4(bw, bh, np) => f_sn4(xd, bw, bh, np),
                    H::SetEntropyCtx(r, c, np) => f_sec(xd, r, c, np),
                    H::SetMiRowCol(r, bh, c, bw) => f_mrc(xd, xtl, r, bh, c, bw, mr, mc),
                    H::SetupDstPlanes(bs, r, c, np) => {
                        let cf = *(&raw const (*cm).cur_frame);
                        assert!(!cf.is_null());
                        f_dp(xpl, bs, &raw mut (*cf).buf, r, c, 0, np);
                    }
                    H::ReadModeInfo(xm, ym) => f_rmi(pbi, dcb, (*td).bit_reader, xm, ym),
                    H::TxfmPartUpd(_, _, f, s, end_c) => {
                        if end_c > i64::from(self.above_mi_cols) {
                            oob_panic("TxfmPartUpd exceeds above_contexts.num_mi_cols");
                        }
                        f_tpu(tpu.0, tpu.1, f, s);
                    }
                    H::SetTxfmCtxs(ts, w, h, sk) => f_stc(ts, w, h, sk, xd),
                    H::ResetEntropyCtx(bs, np) => f_rec(xd, bs, np),
                    H::UpdExtPartCtx(r, c, ss, bs, pt) => f_epc(xd, r, c, ss, bs, pt),
                    H::ReadCoeffsTxb(pl, r, c, ts) => {
                        if (*td).bit_reader.is_null() || (*xd).mi.is_null() || (*(*xd).mi).is_null()
                        {
                            oob_panic("ReadCoeffsTxb null bit_reader or mi");
                        }
                        f_rc(cm, dcb, (*td).bit_reader, pl, r, c, ts);
                    }
                    H::PredictIntra(pl, r, c, ts) => f_pi(cm, xd, pl, c, r, ts),
                    H::CflStoreTx(r, c, ts, bs) => f_cst(xd, r, c, ts, bs),
                    H::CflStoreBlock(bs, ts) => f_csb(xd, bs, ts),
                    H::InvTx(pl, r, c, ts, _, cb_o, _) => {
                        if (*xd).mi.is_null() || (*(*xd).mi).is_null() {
                            oob_panic("InvTx null mi");
                        }
                        let (e, red) = (
                            *inv.3,
                            *(&raw const (*cm).features.reduced_tx_set_used) as i32,
                        );
                        let zn = (e.max_scan_line as usize).checked_add(1).expect("overflow");
                        if !(cb_o as usize).checked_add(zn).is_some_and(|n| n <= 16384) {
                            oob_panic("InvTx max_scan_line exceeds dqcoeff_block");
                        }
                        let tt = f_tt(xd, get_plane_type(pl), r, c, ts, red);
                        f_itx(xd, inv.2, pl, tt, ts, inv.0, inv.1, e.eob as i32, red);
                        ::core::ptr::write_bytes(inv.2, 0, zn);
                    }
                }
            }
        }

        fn cold_ffi(&mut self, op: TileColdFfi<'_>) {
            use super::{
                aom_internal_error as f_err, av1_get_sb_rows_in_tile as f_sbr,
                av1_loop_restoration_corners_in_sb as f_lrc, av1_reset_loop_filter_delta as f_rlf,
                av1_reset_loop_restoration as f_rlr, av1_tile_set_col as f_tc,
                av1_tile_set_row as f_tr, av1_visit_palette as f_vp,
                av1_zero_above_context as f_zac, av1_zero_left_context as f_zlc, cfl_init as f_ci,
            };
            use TileColdFfi as F;
            let (pbi, cm, td, xd) = (self.pbi, self.cm, self.td, self.xd_ptr());
            let xcfl: *mut CFL_CTX = xd
                .wrapping_byte_add(::core::mem::offset_of!(MACROBLOCKD, cfl))
                .cast();
            let frmt: *mut AV1DecRowMTInfo = pbi
                .wrapping_byte_add(::core::mem::offset_of!(AV1Decoder, frame_row_mt_info))
                .cast();
            let bool_f = c"Failed to allocate bool decoder %d".as_ptr();
            let (pal_d, pal_o) = (
                Some(av1_decode_palette_tokens as _),
                Some(set_color_index_map_offset as _),
            );
            let tp_opt = match op {
                F::Sync(TileSync::RowSync(i, _, _))
                | F::ReadCurSbCol(i, _, _)
                | F::WriteCurSbCol(i, _, _)
                | F::RowMtTileState(i, _)
                | F::RowMtAddParseDone(i, _)
                | F::RowMtClaimJob(i, _, _)
                | F::RowMtAdjWorking(i, _) => self.tile_data_ptr(i),
                _ => ::core::ptr::null_mut(),
            };
            let err_for = |t: TileErr| -> *mut aom_internal_error_info {
                match t {
                    TileErr::Xd => self.with_dcb(|d| d.xd.error_info),
                    TileErr::Pbi => pbi
                        .wrapping_byte_add(::core::mem::offset_of!(AV1Decoder, error))
                        .cast(),
                    TileErr::Worker => {
                        assert!(!self.thread_data.is_null());
                        self.thread_data
                            .wrapping_byte_add(::core::mem::offset_of!(DecWorkerData, error_info))
                            .cast()
                    }
                }
            };
            let mk_sync = |m: *mut pthread_mutex_t, c: *mut pthread_cond_t, k: TileSyncKind| match k
            {
                TileSyncKind::Lock => {
                    assert!(!m.is_null());
                    SyncOp::MutexLock(m)
                }
                TileSyncKind::Unlock => {
                    assert!(!m.is_null());
                    SyncOp::MutexUnlock(m)
                }
                TileSyncKind::Wait => {
                    assert!(!m.is_null() && !c.is_null());
                    SyncOp::CondWait(c, m)
                }
                TileSyncKind::Signal => {
                    assert!(!c.is_null());
                    SyncOp::CondSignal(c)
                }
                TileSyncKind::Broadcast => {
                    assert!(!c.is_null());
                    SyncOp::CondBroadcast(c)
                }
            };
            let (sync_op_val, sb_col_ptr) = match op {
                F::Sync(TileSync::RowMt(k)) => {
                    let (m, c) = self.row_mt_sync_ptrs();
                    (Some(mk_sync(m, c, k)), ::core::ptr::null_mut())
                }
                F::Sync(TileSync::RowSync(i, r, k)) => {
                    let (_, _, rows, mp, cp, _) = self.row_sync_ptrs(i);
                    assert!(r >= 0 && r < rows);
                    let m = if mp.is_null() {
                        mp
                    } else {
                        mp.wrapping_offset(r as isize)
                    };
                    let c = if cp.is_null() {
                        cp
                    } else {
                        cp.wrapping_offset(r as isize)
                    };
                    (Some(mk_sync(m, c, k)), ::core::ptr::null_mut())
                }
                F::ReadCurSbCol(i, r, _) | F::WriteCurSbCol(i, r, _) => {
                    let (_, _, rows, _, _, p) = self.row_sync_ptrs(i);
                    assert!(r >= 0 && r < rows && !p.is_null());
                    (None, p.wrapping_offset(r as isize))
                }
                _ => (None, ::core::ptr::null_mut()),
            };
            // SAFETY: worker-owned `td`/`xd`, bounds-checked `tp_opt`/`sb_col_ptr`, immutable `cm` leaf reads, and synchronized row-MT ops.
            unsafe {
                match op {
                    F::Sync(_) => {
                        sync_op(sync_op_val.unwrap());
                    }
                    F::CflInit => f_ci(xcfl, *(&raw const (*cm).seq_params)),
                    F::ReadCurSbCol(_, _, o) => *o = *sb_col_ptr,
                    F::WriteCurSbCol(_, _, v) => *sb_col_ptr = v,
                    F::VisitPalette(dec) => {
                        let br = (*td).bit_reader;
                        let ms = (*xd).mi;
                        if (dec && br.is_null()) || ms.is_null() || (*ms).is_null() {
                            oob_panic("VisitPalette null bit_reader or mi");
                        }
                        f_vp(pbi, xd, br, if dec { pal_d } else { pal_o });
                    }
                    F::LrCorners(pl, r, c, bs, o, ok) => {
                        let p = o.as_mut_ptr();
                        *ok = f_lrc(cm, pl, r, c, bs, p, p.add(1), p.add(2), p.add(3)) != 0;
                    }
                    F::ResetTileCtx(tr, tc, np, o) => {
                        let mut ti: TileInfo = ::core::mem::zeroed();
                        f_tr(&raw mut ti, cm, tr);
                        f_tc(&raw mut ti, cm, tc);
                        f_zac(cm, xd, ti.mi_col_start, ti.mi_col_end, tr);
                        f_rlf(xd, np);
                        f_rlr(xd, np);
                        *o = (
                            ti.mi_row_start,
                            ti.mi_row_end,
                            ti.mi_col_start,
                            ti.mi_col_end,
                        );
                    }
                    F::ZeroLeftCtx => f_zlc(xd),
                    F::RowMtTileState(_, o) => {
                        let s = &raw const (*tp_opt).dec_row_mt_sync;
                        let r = f_sbr(cm, &raw const (*tp_opt).tile_info);
                        *o = [
                            (*s).num_threads_working,
                            (*s).mi_rows_parse_done,
                            (*s).mi_rows_decode_started,
                            (*s).mi_rows,
                            (*s).mi_cols,
                            r,
                        ];
                    }
                    F::RowMtAddParseDone(_, sb) => {
                        *(&raw mut (*tp_opt).dec_row_mt_sync.mi_rows_parse_done) += sb;
                        *(&raw mut (*frmt).mi_rows_parse_done) += sb;
                    }
                    F::RowMtClaimJob(_, sb, o) => {
                        let s = &raw mut (*tp_opt).dec_row_mt_sync;
                        *o = (*s).mi_rows_decode_started
                            + *(&raw const (*tp_opt).tile_info.mi_row_start);
                        (*s).num_threads_working += 1;
                        (*s).mi_rows_decode_started += sb;
                        *(&raw mut (*frmt).mi_rows_decode_started) += sb;
                    }
                    F::RowMtAdjWorking(_, d) => {
                        *(&raw mut (*tp_opt).dec_row_mt_sync.num_threads_working) += d
                    }
                    F::RowMtSetExit => *(&raw mut (*frmt).row_mt_exit) = 1,
                    F::Raise(t, c, m) => raise_error(err_for(t), c, m),
                    F::RaiseFmt(t, c, f, w, h) => f_err(err_for(t), c, f, w, h),
                    F::RaiseBool(t) => f_err(err_for(t), AOM_CODEC_MEM_ERROR, bool_f, 1),
                }
            }
        }

        fn init_mbd_from_cm(&mut self) {
            // SAFETY: reads immutable `quant_params`, `mi_stride`, and `error` via leaf raw pointers.
            let (np, qp, stride, err) = unsafe {
                let cm = self.cm;
                (
                    self.info.num_planes as usize,
                    ::core::ptr::read(&raw const (*cm).quant_params),
                    *(&raw const (*cm).mi_params.mi_stride),
                    *(&raw const (*cm).error),
                )
            };
            self.with_dcb_mut(|d| {
                core::init_macroblockd_planes(&mut d.xd, np, &qp);
                d.xd.mi_stride = stride;
                d.xd.error_info = err;
            });
            self.cold_ffi(TileColdFfi::CflInit);
        }

        pub(super) fn on_row_mt_unwind(&mut self) {
            self.with_dcb_mut(|d| d.corrupted = 1);
            core::row_mt_signal_exit_core(self);
            let info = self.info;
            let (tr, tc, mr, mrs) = self.with_dcb(|d| {
                (
                    d.xd.tile.tile_row,
                    d.xd.tile.tile_col,
                    d.xd.mi_row,
                    d.xd.tile.mi_row_start,
                )
            });
            let idx = tr * info.tile_cols + tc;
            let sb_cols = self.query(core::TileQuery::SbColsInTile(idx));
            let r = (mr - mrs) >> info.mib_size_log2;
            self.exec(core::TileCmd::RowMtSyncWrite(idx, r, sb_cols - 1, sb_cols));
        }
    }

    impl core::TileOps for TileEnv {
        #[inline]
        fn frame_info(&self) -> core::TileFrameInfo {
            self.info
        }

        #[inline]
        fn plane_subsampling(&self, plane: i32) -> (i32, i32) {
            assert!((0..3).contains(&plane));
            self.with_dcb(|d| {
                let pd = &d.xd.plane[plane as usize];
                (pd.subsampling_x, pd.subsampling_y)
            })
        }

        #[inline]
        fn is_chroma_ref(&self) -> bool {
            self.with_dcb(|d| d.xd.is_chroma_ref)
        }

        #[inline]
        fn is_lossless(&self, seg_id: usize) -> bool {
            assert!(seg_id < MAX_SEGMENTS as usize);
            self.with_dcb(|d| d.xd.lossless[seg_id] != 0)
        }

        #[inline]
        fn block_dims(&self) -> (i32, i32) {
            self.with_dcb(|d| (d.xd.width as i32, d.xd.height as i32))
        }

        #[inline]
        fn current_base_qindex(&self) -> i32 {
            self.with_dcb(|d| d.xd.current_base_qindex)
        }

        #[inline]
        fn set_seg_dequant(&mut self, seg_id: usize, plane: usize, dc: i16, ac: i16) {
            assert!(seg_id < MAX_SEGMENTS as usize && plane < 3);
            self.with_dcb_mut(|d| {
                d.xd.plane[plane].seg_dequant_QTX[seg_id] = [dc, ac];
            });
        }

        #[inline]
        fn advance_cb_offsets(&mut self, tx_size: TX_SIZE, plane: usize) {
            assert!(plane < 3);
            self.with_dcb_mut(|d| {
                core::advance_cb_offsets(&mut d.cb_offset, &mut d.txb_offset, tx_size, plane);
            });
        }

        #[inline]
        fn set_mi_row(&mut self, mi_row: i32) {
            self.with_dcb_mut(|d| d.xd.mi_row = mi_row);
        }

        #[inline]
        fn is_corrupted(&self) -> bool {
            self.with_dcb(|d| d.corrupted != 0)
        }

        #[inline]
        fn with_mbmi<R>(&mut self, f: impl FnOnce(&mut MB_MODE_INFO) -> R) -> R {
            // SAFETY: `*(*self.td).dcb.xd.mi` is exclusively owned by this worker for this block.
            unsafe {
                let s = (*self.td).dcb.xd.mi;
                assert!(!s.is_null() && !(*s).is_null());
                f(&mut **s)
            }
        }

        #[inline]
        fn with_reader_ctx<R>(
            &mut self,
            f: impl FnOnce(&mut core::TileSymbolReader<'_>, &mut FRAME_CONTEXT) -> R,
        ) -> R {
            // SAFETY: `bit_reader` and `tile_ctx` are exclusively owned by this worker and disjoint.
            unsafe {
                let (r, ctx) = ((*self.td).bit_reader, (*self.td).dcb.xd.tile_ctx);
                assert!(!r.is_null() && !ctx.is_null());
                let (upd, (ec, buf)) = ((*r).allow_update_cdf != 0, reader_parts(r));
                f(&mut core::TileSymbolReader::new(ec, buf, upd), &mut *ctx)
            }
        }

        #[cfg_attr(not(debug_assertions), inline(always))]
        fn query(&mut self, q: core::TileQuery) -> i32 {
            use core::TileQuery as Q;
            let (cm, td, xd) = (self.cm, self.td, self.xd_ptr());
            match q {
                Q::CheckTrailingBits => {
                    // SAFETY: `bit_reader` is null-checked and exclusively owned by this worker.
                    let (buf, tell, ovf) = unsafe {
                        let rp = (*td).bit_reader;
                        assert!(!rp.is_null());
                        let r = &*rp;
                        let (b, e) = (aom_reader_find_begin(r), aom_reader_find_end(r));
                        (
                            if b < e {
                                ::core::slice::from_raw_parts(b, e.offset_from(b) as usize)
                            } else {
                                &[]
                            },
                            aom_reader_tell(r),
                            aom_reader_has_overflowed(r) != 0,
                        )
                    };
                    return if core::check_trailing_bits_after_symbol_coder_slice(buf, tell, ovf) {
                        0
                    } else {
                        -1
                    };
                }
                Q::ReadCurrentEob(p) => {
                    if !(self.cb_buffer_set && (0..self.cb_planes as i32).contains(&p)) {
                        oob_panic("ReadCurrentEob before SetCbBuffer or bad plane");
                    }
                    let (ep, off) =
                        self.with_dcb(|d| (d.eob_data[p as usize], d.txb_offset[p as usize]));
                    if ep.is_null() || !(0..1024).contains(&off) {
                        oob_panic("ReadCurrentEob null eob_data or oob offset");
                    }
                    // SAFETY: `off` is bounds-checked in `0..1024` for `CB_BUFFER::eob_data`.
                    return unsafe { (*ep.offset(off as isize)).eob as i32 };
                }
                Q::RowMtExit => {
                    self.cold_ffi(TileColdFfi::Sync(TileSync::RowMt(TileSyncKind::Lock)));
                    // SAFETY: `row_mt_mutex_` is held; reads `row_mt_exit` leaf field.
                    let v = unsafe { *(&raw const (*self.pbi).frame_row_mt_info.row_mt_exit) };
                    self.cold_ffi(TileColdFfi::Sync(TileSync::RowMt(TileSyncKind::Unlock)));
                    return v;
                }
                Q::SbColsInTile(i) => {
                    let tp = self.tile_data_ptr(i);
                    // SAFETY: `tp` is bounds-checked against `allocated_tiles`.
                    return unsafe { av1_get_sb_cols_in_tile(cm, &raw const (*tp).tile_info) };
                }
                _ => {}
            }
            let sg: *mut segmentation = cm
                .wrapping_byte_add(::core::mem::offset_of!(AV1_COMMON, seg))
                .cast();
            let tmi: *mut AV1DecTileMT = self
                .pbi
                .wrapping_byte_add(::core::mem::offset_of!(AV1Decoder, tile_mt_info))
                .cast();
            let (mi_rows, mi_cols) = (self.info.mi_rows, self.info.mi_cols);
            let (tpc_col, tpc_a, tpc_l) = if let Q::TxfmPartitionContext(r, c, _, _) = q {
                let (mr, mc, atx, ltx) = self.with_dcb(|d| {
                    (
                        d.xd.mi_row,
                        d.xd.mi_col,
                        d.xd.above_txfm_context,
                        d.xd.left_txfm_context,
                    )
                });
                assert!(
                    !atx.is_null()
                        && !ltx.is_null()
                        && r >= 0
                        && c >= 0
                        && (mr & MAX_MIB_MASK) as i64 + (r as i64) < MAX_MIB_SIZE as i64
                );
                (
                    mc as i64 + c as i64,
                    atx.wrapping_offset(c as isize),
                    ltx.wrapping_offset(r as isize),
                )
            } else {
                (0, ::core::ptr::null_mut(), ::core::ptr::null_mut())
            };
            let gp_off = if let Q::GetPartition(r, c, bs) = q {
                check_get_partition_bounds(
                    r,
                    c,
                    bs,
                    mi_rows,
                    mi_cols,
                    self.mi_stride,
                    self.mi_grid_size,
                )
            } else {
                0
            };
            if let Q::PartitionPlaneContext(r, c, bs) = q {
                let ap = self.with_dcb(|d| d.xd.above_partition_context);
                if !(!ap.is_null()
                    && r >= 0
                    && c >= 0
                    && c < self.above_mi_cols
                    && (bs as usize) < BLOCK_SIZES_ALL as usize)
                {
                    oob_panic(
                        "PartitionPlaneContext out of bounds or null above_partition_context",
                    );
                }
            }
            use super::{
                aom_reader_has_overflowed as f_ovf, av1_get_qindex as f_qi,
                av1_get_tx_size as f_ts, get_partition as f_gp, get_vartx_max_txsize as f_vm,
                max_block_high as f_mh, max_block_wide as f_mw, partition_plane_context as f_ppc,
                store_cfl_required as f_cfl, txfm_partition_context as f_tpc,
            };
            // SAFETY: reads/queries worker-owned `xd`/`bit_reader`, immutable `cm` leaf fields, or mutex-guarded tile queue.
            unsafe {
                match q {
                    Q::MaxBlockWide(bs, p) => f_mw(xd, bs, p),
                    Q::MaxBlockHigh(bs, p) => f_mh(xd, bs, p),
                    Q::GetTxSize(p) => f_ts(p, xd) as i32,
                    Q::GetVartxMaxTxSize(pb, p) => f_vm(xd, pb, p) as i32,
                    Q::GetTxSizeContext => get_tx_size_context(xd) as i32,
                    Q::TxfmPartitionContext(_, _, bs, ts) => {
                        if tpc_col >= i64::from(self.above_mi_cols) {
                            oob_panic("TxfmPartitionContext exceeds above_contexts.num_mi_cols");
                        }
                        f_tpc(tpc_a, tpc_l, bs, ts) as i32
                    }
                    Q::PartitionPlaneContext(r, c, bs) => f_ppc(xd, r, c, bs),
                    Q::GetPartition(r, c, bs) => {
                        let base = *(&raw const (*cm).mi_params.mi_grid_base);
                        if base.is_null() || (*base.offset(gp_off)).is_null() {
                            oob_panic("GetPartition null mi_grid slot");
                        }
                        if (bs as i32) > BLOCK_8X8 as i32 {
                            let (bw2, bh2) = (
                                i32::from(mi_size_wide[bs as usize]) / 2,
                                i32::from(mi_size_high[bs as usize]) / 2,
                            );
                            if (r + bw2) < mi_rows
                                && (c + bh2) < mi_cols
                                && ((*base.offset(gp_off + bw2 as isize)).is_null()
                                    || (*base.offset(
                                        gp_off + (bh2 as isize) * (self.mi_stride as isize),
                                    ))
                                    .is_null())
                            {
                                oob_panic("GetPartition null neighbor mi_grid slot");
                            }
                        }
                        f_gp(cm, r, c, bs) as i32
                    }
                    Q::GetQindex(sid, bq) => f_qi(sg, sid, bq),
                    Q::ReaderHasOverflowed => {
                        let rp = (*td).bit_reader;
                        assert!(!rp.is_null());
                        f_ovf(&*rp)
                    }
                    Q::StoreCflRequired => f_cfl(cm, xd) as i32,
                    Q::DequeueTileJob => {
                        let m = *(&raw const (*tmi).job_mutex);
                        assert!(!m.is_null());
                        sync_op(SyncOp::MutexLock(m));
                        let dq = *(&raw const (*tmi).jobs_dequeued);
                        let i = if dq < *(&raw const (*tmi).jobs_enqueued) {
                            *(&raw mut (*tmi).jobs_dequeued) = dq + 1;
                            let jq = *(&raw const (*tmi).job_queue);
                            (*jq.offset(dq as isize))
                                .tile_data
                                .offset_from(*(&raw const (*self.pbi).tile_data))
                                as i32
                        } else {
                            -1
                        };
                        sync_op(SyncOp::MutexUnlock(m));
                        i
                    }
                    _ => unreachable!(),
                }
            }
        }

        #[cfg_attr(not(debug_assertions), inline(always))]
        fn exec(&mut self, cmd: core::TileCmd<'_>) {
            use core::TileCmd as C;
            use TileColdFfi as F;
            use TileHotFfi as H;
            let (pbi, cm, td, dcb, xd) =
                (self.pbi, self.cm, self.td, self.dcb_ptr(), self.xd_ptr());
            match cmd {
                C::PredictInterBlock(bs) => {
                    // SAFETY: `cm` reference buffers are immutable; `dcb` is worker-owned.
                    let mut penv = unsafe { PredEnv::new(cm, dcb) };
                    core::predict_inter_block_core(&mut penv, bs);
                }
                C::MergeCorrupted(c) => self.with_dcb_mut(|d| d.corrupted |= i32::from(c)),
                C::RowMtFrameState(out) => {
                    // SAFETY: caller holds `row_mt_mutex_`; reads `frame_row_mt_info` leaf fields.
                    let s = unsafe { ::core::ptr::read(&raw const (*pbi).frame_row_mt_info) };
                    *out = core::RowMtState {
                        started: s.mi_rows_decode_started,
                        to_dec: s.mi_rows_to_decode,
                        exit: s.row_mt_exit,
                        parsed: s.mi_rows_parse_done,
                        rs: s.tile_rows_start,
                        re: s.tile_rows_end,
                        cs: s.tile_cols_start,
                        ce: s.tile_cols_end,
                        st: s.start_tile,
                        et: s.end_tile,
                    };
                }
                C::ReadOneLrUnit(pl, rr, rc) => {
                    assert!((0..3).contains(&pl));
                    let p = pl as usize;
                    // SAFETY: reads immutable `rst_info[p]` and `features.all_lossless` leaf fields.
                    let (ui, hu, vu, rt, all_ll) = unsafe {
                        let rsi = &raw const (*cm).rst_info[p];
                        (
                            *(&raw const (*rsi).unit_info),
                            *(&raw const (*rsi).horz_units),
                            *(&raw const (*rsi).vert_units),
                            *(&raw const (*rsi).frame_restoration_type),
                            *(&raw const (*cm).features.all_lossless),
                        )
                    };
                    assert!(
                        !ui.is_null()
                            && hu > 0
                            && vu > 0
                            && rr >= 0
                            && rr < vu
                            && rc >= 0
                            && rc < hu
                    );
                    let idx = (rr as i64)
                        .checked_mul(hu as i64)
                        .and_then(|v| v.checked_add(rc as i64))
                        .and_then(|v| isize::try_from(v).ok())
                        .expect("lr unit index overflow");
                    // SAFETY: `ui[idx]` is bounds-checked and tile-owned; `xd` and `bit_reader` are worker-owned and disjoint.
                    let (rui, wi, si, tctx, ec, buf, upd) = unsafe {
                        let (r, tc_p) = ((*td).bit_reader, (*xd).tile_ctx);
                        assert!(!r.is_null() && !tc_p.is_null());
                        let (upd, (ec, buf)) = ((*r).allow_update_cdf != 0, reader_parts(r));
                        (
                            &mut *ui.offset(idx),
                            &mut (*xd).wiener_info[p],
                            &mut (*xd).sgrproj_info[p],
                            &mut *tc_p,
                            ec,
                            buf,
                            upd,
                        )
                    };
                    core::loop_restoration_read_unit_coeffs(
                        rt,
                        all_ll,
                        pl,
                        rui,
                        wi,
                        si,
                        tctx,
                        &mut core::TileSymbolReader::new(ec, buf, upd),
                    );
                }
                C::InitTileWorker(idx, upd, is_st, row, col) => {
                    assert!((0..64).contains(&row) && (0..64).contains(&col));
                    let td_p = self.tile_data_ptr(idx);
                    let err_t = if is_st { TileErr::Pbi } else { TileErr::Worker };
                    let err_ptr = if is_st {
                        pbi.wrapping_byte_add(::core::mem::offset_of!(AV1Decoder, error))
                            .cast::<aom_internal_error_info>()
                    } else {
                        assert!(!self.thread_data.is_null());
                        self.thread_data
                            .wrapping_byte_add(::core::mem::offset_of!(DecWorkerData, error_info))
                            .cast::<aom_internal_error_info>()
                    };
                    let ac: *mut CommonContexts = cm
                        .wrapping_byte_add(::core::mem::offset_of!(AV1_COMMON, above_contexts))
                        .cast();
                    let xt: *mut TileInfo = xd
                        .wrapping_byte_add(::core::mem::offset_of!(MACROBLOCKD, tile))
                        .cast();
                    let dq_b: *mut [[tran_low_t; 16384]; 3] = td
                        .wrapping_byte_add(::core::mem::offset_of!(
                            ThreadData,
                            cb_buffer_base.dqcoeff
                        ))
                        .cast();
                    // SAFETY: worker exclusively owns `td` and `tile_data[idx]`; `cm` leaf fields are immutable.
                    let (bad_len, bad_init) = unsafe {
                        let bs = ::core::ptr::read(
                            &raw const (*pbi).tile_buffers[row as usize][col as usize],
                        );
                        let br = &raw mut (*td_p).bit_reader;
                        (*td).bit_reader = br;
                        ::core::ptr::write_bytes(dq_b, 0, 1);
                        av1_tile_init(xt, cm, row, col);
                        (*xd).current_base_qindex = *(&raw const (*cm).quant_params.base_qindex);
                        let bl =
                            bs.size == 0 || bs.size > self.data_end.offset_from(bs.data) as usize;
                        let bi = !bl && aom_reader_init(br, bs.data, bs.size) != 0;
                        if !bl && !bi {
                            (*br).allow_update_cdf = upd;
                            av1_init_above_context(ac, self.info.num_planes, row, xd);
                            (*td_p).tctx = ::core::ptr::read(*(&raw const (*cm).fc));
                            (*xd).tile_ctx = &raw mut (*td_p).tctx;
                        }
                        (bl, bi)
                    };
                    if bad_len {
                        self.with_dcb_mut(|d| d.xd.mi_row = d.xd.tile.mi_row_start);
                        self.cold_ffi(F::Raise(
                            err_t,
                            AOM_CODEC_CORRUPT_FRAME,
                            b"Truncated packet or corrupt tile length\0",
                        ));
                    }
                    if bad_init {
                        self.with_dcb_mut(|d| d.xd.mi_row = d.xd.tile.mi_row_start);
                        self.cold_ffi(F::RaiseBool(err_t));
                    }
                    self.init_mbd_from_cm();
                    if !is_st {
                        self.with_dcb_mut(|d| d.xd.error_info = err_ptr);
                    }
                }
                C::RowMtPrepareDecodeTile(tr, tc, out) => {
                    let td_p = self.tile_data_ptr(tr * self.info.tile_cols + tc);
                    assert!(!self.thread_data.is_null());
                    let err = self
                        .thread_data
                        .wrapping_byte_add(::core::mem::offset_of!(DecWorkerData, error_info))
                        .cast::<aom_internal_error_info>();
                    // SAFETY: `td_p` is bounds-checked and read-only; `xd` is worker-owned.
                    unsafe {
                        av1_tile_init(&raw mut (*xd).tile, cm, tr, tc);
                        let ti = &raw const (*td_p).tile_info;
                        *out = (
                            (*ti).mi_row_start,
                            (*ti).mi_row_end,
                            (*ti).mi_col_start,
                            (*ti).mi_col_end,
                        );
                    }
                    self.init_mbd_from_cm();
                    self.with_dcb_mut(|d| d.xd.error_info = err);
                }
                C::SetCbBuffer(shared, np, off) => {
                    assert!(np <= 3);
                    let cb_local = td
                        .wrapping_byte_add(::core::mem::offset_of!(ThreadData, cb_buffer_base))
                        .cast::<CB_BUFFER>();
                    let cb = if shared {
                        // SAFETY: reads immutable `cb_buffer_base` and `cb_buffer_alloc_size` leaf fields.
                        let (base, alloc_sz) = unsafe {
                            (
                                *(&raw const (*pbi).cb_buffer_base),
                                *(&raw const (*pbi).cb_buffer_alloc_size),
                            )
                        };
                        assert!(!base.is_null() && off >= 0 && (off as i64) < (alloc_sz as i64));
                        base.wrapping_offset(off)
                    } else {
                        cb_local
                    };
                    let (mut dq_p, mut eob_p) =
                        ([::core::ptr::null_mut(); 3], [::core::ptr::null_mut(); 3]);
                    for p in 0..np {
                        dq_p[p] = cb
                            .wrapping_byte_add(
                                ::core::mem::offset_of!(CB_BUFFER, dqcoeff)
                                    + p * ::core::mem::size_of::<[tran_low_t; 16384]>(),
                            )
                            .cast();
                        eob_p[p] = cb
                            .wrapping_byte_add(
                                ::core::mem::offset_of!(CB_BUFFER, eob_data)
                                    + p * ::core::mem::size_of::<[eob_info; 1024]>(),
                            )
                            .cast();
                    }
                    let c0 = cb
                        .wrapping_byte_add(::core::mem::offset_of!(CB_BUFFER, color_index_map))
                        .cast();
                    let c1 = cb
                        .wrapping_byte_add(
                            ::core::mem::offset_of!(CB_BUFFER, color_index_map)
                                + ::core::mem::size_of::<[u8; 16384]>(),
                        )
                        .cast();
                    self.with_dcb_mut(|d| {
                        for p in 0..np {
                            (
                                d.dqcoeff_block[p],
                                d.eob_data[p],
                                d.cb_offset[p],
                                d.txb_offset[p],
                            ) = (dq_p[p], eob_p[p], 0, 0);
                        }
                        (
                            d.xd.plane[0].color_index_map,
                            d.xd.plane[1].color_index_map,
                            d.xd.color_index_map_offset,
                        ) = (c0, c1, [0; 2]);
                    });
                    self.cb_buffer_set = true;
                    self.cb_planes = np;
                }
                C::SetupBlock {
                    parse,
                    bsize,
                    mi_row,
                    mi_col,
                    bw,
                    bh,
                    x_mis,
                    y_mis,
                } => {
                    let (np, mr, mc, st) = (
                        self.info.num_planes,
                        self.info.mi_rows,
                        self.info.mi_cols,
                        self.with_dcb(|d| d.xd.mi_stride),
                    );
                    // SAFETY: reads immutable `mi_grid_size`, `mi_grid_base`, `tx_type_map`, `cur_frame` leaf fields.
                    let (grid_sz, mg_null, tt_null, cf_null) = unsafe {
                        (
                            *(&raw const (*cm).mi_params.mi_grid_size),
                            (*(&raw const (*cm).mi_params.mi_grid_base)).is_null(),
                            (*(&raw const (*cm).mi_params.tx_type_map)).is_null(),
                            (*(&raw const (*cm).cur_frame)).is_null(),
                        )
                    };
                    assert!(
                        !mg_null
                            && !tt_null
                            && !cf_null
                            && st > 0
                            && mi_row >= 0
                            && mi_col >= 0
                            && x_mis >= 0
                            && y_mis >= 0
                            && (mi_row as i64) < (mr as i64)
                            && (mi_col as i64) < (mc as i64)
                            && (mi_row as i64) + (y_mis as i64) <= (mr as i64)
                            && (mi_col as i64) + (x_mis as i64) <= (mc as i64)
                    );
                    let last_idx = ((mi_row as i64) + (y_mis.max(1) as i64 - 1))
                        .checked_mul(st as i64)
                        .and_then(|v| v.checked_add((mi_col as i64) + (x_mis.max(1) as i64 - 1)))
                        .expect("mi_grid index overflow");
                    assert!(last_idx >= 0 && last_idx < grid_sz as i64);
                    let base_off = (mi_row as i64 * st as i64 + mi_col as i64) as isize;
                    if parse {
                        self.hot_ffi(H::SetMiOffsets(mi_row, mi_col));
                        self.with_mbmi(|m| m.bsize = bsize);
                        for y in 0..y_mis {
                            self.hot_ffi(H::FillMiRow(
                                (y as i64 * st as i64) as isize,
                                x_mis as usize,
                            ));
                        }
                        self.hot_ffi(H::SetPlaneN4(bw, bh, np));
                        self.hot_ffi(H::SetEntropyCtx(mi_row, mi_col, np));
                    } else {
                        self.hot_ffi(H::SetMiPtrs(base_off, st));
                        self.hot_ffi(H::SetPlaneN4(bw, bh, np));
                    }
                    self.hot_ffi(H::SetMiRowCol(mi_row, bh, mi_col, bw));
                    self.hot_ffi(H::SetupDstPlanes(bsize, mi_row, mi_col, np));
                }
                C::ReadModeInfo(xm, ym) => self.hot_ffi(H::ReadModeInfo(xm, ym)),
                C::VisitPalette(dec) => {
                    if !self.cb_buffer_set {
                        oob_panic("VisitPalette called before SetCbBuffer");
                    }
                    let (c0_ok, c1_ok, off0, off1, ssx1, ssy1) = self.with_dcb(|d| {
                        (
                            !d.xd.plane[0].color_index_map.is_null(),
                            !d.xd.plane[1].color_index_map.is_null(),
                            d.xd.color_index_map_offset[0] as usize,
                            d.xd.color_index_map_offset[1] as usize,
                            d.xd.plane[1].subsampling_x,
                            d.xd.plane[1].subsampling_y,
                        )
                    });
                    let (bsize, ps) =
                        self.with_mbmi(|m| (m.bsize, m.palette_mode_info.palette_size));
                    let ok_bs = (bsize as usize) < BLOCK_SIZES_ALL as usize;
                    let (bw0, bh0) = if ok_bs {
                        (
                            usize::from(block_size_wide[bsize as usize]),
                            usize::from(block_size_high[bsize as usize]),
                        )
                    } else {
                        (0, 0)
                    };
                    let ok0 = ps[0] == 0
                        || (c0_ok && off0.checked_add(bw0 * bh0).is_some_and(|e| e <= 16384));
                    let ok1 = ps[1] == 0
                        || (c1_ok
                            && (0..=1).contains(&ssx1)
                            && (0..=1).contains(&ssy1)
                            && off1
                                .checked_add((bw0 >> ssx1) * (bh0 >> ssy1))
                                .is_some_and(|e| e <= 16384));
                    if !(ok_bs && ok0 && ok1) {
                        oob_panic("VisitPalette color_index_map bounds invalid");
                    }
                    self.cold_ffi(F::VisitPalette(dec));
                }
                C::TxfmPartitionUpdate(r, c, ft, st) => {
                    let (mr, mc, atx, ltx) = self.with_dcb(|d| {
                        (
                            d.xd.mi_row,
                            d.xd.mi_col,
                            d.xd.above_txfm_context,
                            d.xd.left_txfm_context,
                        )
                    });
                    assert!(
                        !atx.is_null()
                            && !ltx.is_null()
                            && r >= 0
                            && c >= 0
                            && (mr & MAX_MIB_MASK) as i64
                                + r as i64
                                + tx_size_high_unit[ft as usize] as i64
                                <= MAX_MIB_SIZE as i64
                    );
                    let end_c = mc as i64 + c as i64 + tx_size_wide_unit[ft as usize] as i64;
                    self.hot_ffi(H::TxfmPartUpd(r, c, ft, st, end_c));
                }
                C::SetTxfmCtxs(ts, w, h, sk) => {
                    let (mr, mc, atx, ltx) = self.with_dcb(|d| {
                        (
                            d.xd.mi_row,
                            d.xd.mi_col,
                            d.xd.above_txfm_context,
                            d.xd.left_txfm_context,
                        )
                    });
                    let ok = (ts as usize) < TX_SIZES_ALL as usize
                        && w >= 0
                        && h >= 0
                        && !atx.is_null()
                        && !ltx.is_null()
                        && mc >= 0
                        && mr >= 0
                        && i64::from(mc)
                            .checked_add(i64::from(w))
                            .is_some_and(|e| e <= i64::from(self.above_mi_cols))
                        && i64::from(mr & MAX_MIB_MASK)
                            .checked_add(i64::from(h))
                            .is_some_and(|e| e <= i64::from(MAX_MIB_SIZE));
                    if !ok {
                        oob_panic("SetTxfmCtxs out of bounds or null txfm context");
                    }
                    self.hot_ffi(H::SetTxfmCtxs(ts, w, h, sk));
                }
                C::ResetEntropyContext(bs, np) => {
                    if !((bs as usize) < BLOCK_SIZES_ALL as usize && (1..=3).contains(&np)) {
                        oob_panic("ResetEntropyContext invalid block size or num_planes");
                    }
                    let ok = self.with_dcb(|d| {
                        let (mr, mc) = (d.xd.mi_row, d.xd.mi_col);
                        if mr < 0 || mc < 0 {
                            return false;
                        }
                        let nplanes = if d.xd.is_chroma_ref { np as usize } else { 1 };
                        for p in 0..nplanes {
                            let pd = &d.xd.plane[p];
                            if pd.above_entropy_context.is_null()
                                || pd.left_entropy_context.is_null()
                                || !(0..=1).contains(&pd.subsampling_x)
                                || !(0..=1).contains(&pd.subsampling_y)
                            {
                                return false;
                            }
                            let pbs = get_plane_block_size(bs, pd.subsampling_x, pd.subsampling_y);
                            if (pbs as usize) >= BLOCK_SIZES_ALL as usize {
                                return false;
                            }
                            let tw = i64::from(mi_size_wide[pbs as usize]);
                            let th = i64::from(mi_size_high[pbs as usize]);
                            let above_ok = i64::from(mc >> pd.subsampling_x)
                                .checked_add(tw)
                                .is_some_and(|e| e <= i64::from(self.above_mi_cols));
                            let left_ok = i64::from((mr & MAX_MIB_MASK) >> pd.subsampling_y)
                                .checked_add(th)
                                .is_some_and(|e| e <= i64::from(MAX_MIB_SIZE));
                            if !(above_ok && left_ok) {
                                return false;
                            }
                        }
                        true
                    });
                    if !ok {
                        oob_panic("ResetEntropyContext out of bounds or null entropy context");
                    }
                    self.hot_ffi(H::ResetEntropyCtx(bs, np));
                }
                C::UpdateExtPartitionContext(r, c, ss, bs, pt) => {
                    if !((bs as usize) < BLOCK_SIZES_ALL as usize
                        && (ss as usize) < BLOCK_SIZES_ALL as usize)
                    {
                        oob_panic("UpdateExtPartitionContext invalid block size");
                    }
                    if (bs as i32) >= BLOCK_8X8 as i32 {
                        let ap = self.with_dcb(|d| d.xd.above_partition_context);
                        let (bw, bh) = (
                            i64::from(mi_size_wide[bs as usize]),
                            i64::from(mi_size_high[bs as usize]),
                        );
                        let hbs = bw / 2;
                        let ok = !ap.is_null()
                            && r >= 0
                            && c >= 0
                            && i64::from(c)
                                .checked_add(bw)
                                .is_some_and(|e| e <= i64::from(self.above_mi_cols))
                            && i64::from(r & MAX_MIB_MASK) + bh <= i64::from(MAX_MIB_SIZE)
                            && (!(u32::from(pt) == PARTITION_HORZ_A
                                || u32::from(pt) == PARTITION_HORZ_B)
                                || (((i64::from(r) + hbs) & i64::from(MAX_MIB_MASK))
                                    + i64::from(mi_size_high[ss as usize])
                                    <= i64::from(MAX_MIB_SIZE)))
                            && (!(u32::from(pt) == PARTITION_VERT_A
                                || u32::from(pt) == PARTITION_VERT_B)
                                || i64::from(c)
                                    .checked_add(hbs)
                                    .and_then(|v| {
                                        v.checked_add(i64::from(mi_size_wide[ss as usize]))
                                    })
                                    .is_some_and(|e| e <= i64::from(self.above_mi_cols)));
                        if !ok {
                            oob_panic("UpdateExtPartitionContext out of bounds or null context");
                        }
                    }
                    self.hot_ffi(H::UpdExtPartCtx(r, c, ss, bs, pt));
                }
                C::LrCorners(pl, r, c, bs, o, ok) => {
                    self.cold_ffi(F::LrCorners(pl, r, c, bs, o, ok))
                }
                C::ReadCoeffsTxb(pl, r, c, ts) => {
                    if !(self.cb_buffer_set
                        && (0..self.cb_planes as i32).contains(&pl)
                        && r >= 0
                        && c >= 0
                        && (ts as usize) < TX_SIZES_ALL as usize)
                    {
                        oob_panic("ReadCoeffsTxb before SetCbBuffer or invalid args");
                    }
                    let p = pl as usize;
                    let (
                        mr,
                        mc,
                        ssx,
                        ssy,
                        ae_ok,
                        le_ok,
                        dq_ok,
                        eb_ok,
                        tc_ok,
                        err_ok,
                        ttm_ok,
                        ttm_st,
                        cb_o,
                        txb_o,
                    ) = self.with_dcb(|d| {
                        let pd = &d.xd.plane[p];
                        (
                            d.xd.mi_row,
                            d.xd.mi_col,
                            pd.subsampling_x,
                            pd.subsampling_y,
                            !pd.above_entropy_context.is_null(),
                            !pd.left_entropy_context.is_null(),
                            !d.dqcoeff_block[p].is_null(),
                            !d.eob_data[p].is_null(),
                            !d.xd.tile_ctx.is_null(),
                            !d.xd.error_info.is_null(),
                            !d.xd.tx_type_map.is_null(),
                            d.xd.tx_type_map_stride,
                            d.cb_offset[p] as usize,
                            d.txb_offset[p] as usize,
                        )
                    });
                    let txw_u = i64::from(tx_size_wide_unit[ts as usize]);
                    let txh_u = i64::from(tx_size_high_unit[ts as usize]);
                    let txb_len = tx_size_2d[ts as usize] as usize;
                    let (max_tr, max_tc) = if pl == 0 {
                        (
                            i64::from(mr).checked_add(i64::from(r) + txh_u - 1),
                            i64::from(mc).checked_add(i64::from(c) + txw_u - 1),
                        )
                    } else {
                        (
                            i64::from(mr).checked_add(i64::from(r) << ssy),
                            i64::from(mc).checked_add(i64::from(c) << ssx),
                        )
                    };
                    let ttm_in_bounds = ttm_ok
                        && ttm_st > 0
                        && ttm_st == self.mi_stride
                        && mr >= 0
                        && mc >= 0
                        && max_tr
                            .zip(max_tc)
                            .and_then(|(tr, tc)| {
                                tr.checked_mul(i64::from(ttm_st))
                                    .and_then(|v| v.checked_add(tc))
                            })
                            .is_some_and(|idx| idx >= 0 && idx < i64::from(self.mi_grid_size));
                    let ctx_in_bounds = ae_ok
                        && le_ok
                        && (0..=1).contains(&ssx)
                        && (0..=1).contains(&ssy)
                        && i64::from(mc >> ssx)
                            .checked_add(i64::from(c))
                            .and_then(|v| v.checked_add(txw_u))
                            .is_some_and(|e| e >= 0 && e <= i64::from(self.above_mi_cols))
                        && i64::from((mr & MAX_MIB_MASK) >> ssy)
                            .checked_add(i64::from(r))
                            .and_then(|v| v.checked_add(txh_u))
                            .is_some_and(|e| e >= 0 && e <= i64::from(MAX_MIB_SIZE));
                    let ok = dq_ok
                        && eb_ok
                        && tc_ok
                        && err_ok
                        && ttm_in_bounds
                        && ctx_in_bounds
                        && txb_o < 1024
                        && cb_o.checked_add(txb_len).is_some_and(|e| e <= 16384);
                    if !ok {
                        oob_panic("ReadCoeffsTxb state or bounds invalid");
                    }
                    self.hot_ffi(H::ReadCoeffsTxb(pl, r, c, ts));
                }
                C::PredictIntraFacade(pl, r, c, ts) => self.hot_ffi(H::PredictIntra(pl, r, c, ts)),
                C::CflStoreTx(r, c, ts, bs) => {
                    if !(r >= 0
                        && c >= 0
                        && (ts as usize) < TX_SIZES_ALL as usize
                        && (bs as usize) < BLOCK_SIZES_ALL as usize)
                    {
                        oob_panic("CflStoreTx invalid args");
                    }
                    let txw_u = i64::from(tx_size_wide_unit[ts as usize]);
                    let txh_u = i64::from(tx_size_high_unit[ts as usize]);
                    let ok = self.with_dcb(|d| {
                        let pd = &d.xd.plane[0];
                        let (db, pw, ph) = (pd.dst, pd.width, pd.height);
                        let (cfl_sx, cfl_sy) = (d.xd.cfl.subsampling_x, d.xd.cfl.subsampling_y);
                        if d.xd.cur_buf.is_null()
                            || db.buf.is_null()
                            || db.stride <= 0
                            || !(0..=1).contains(&cfl_sx)
                            || !(0..=1).contains(&cfl_sy)
                        {
                            return false;
                        }
                        let doff_ok = i64::from(r)
                            .checked_mul(i64::from(db.stride))
                            .and_then(|v| v.checked_add(i64::from(c)))
                            .and_then(|v| v.checked_shl(MI_SIZE_LOG2 as u32))
                            .and_then(|v| isize::try_from(v).ok())
                            .is_some();
                        let last_row_ok = i64::from(r)
                            .checked_shl(MI_SIZE_LOG2 as u32)
                            .and_then(|y| y.checked_add(i64::from(tx_size_high[ts as usize]) - 1))
                            .and_then(|row| row.checked_mul(i64::from(db.stride)))
                            .and_then(|off| off.checked_add((i64::from(c) + txw_u) << MI_SIZE_LOG2))
                            .is_some_and(|e| isize::try_from(e).is_ok());
                        let dst_ok = doff_ok
                            && last_row_ok
                            && i64::from(c)
                                .checked_add(txw_u)
                                .and_then(|v| v.checked_shl(MI_SIZE_LOG2 as u32))
                                .is_some_and(|e| e <= i64::from(pw) && e <= i64::from(db.stride))
                            && i64::from(r)
                                .checked_add(txh_u)
                                .and_then(|v| v.checked_shl(MI_SIZE_LOG2 as u32))
                                .is_some_and(|e| e <= i64::from(ph));
                        if !dst_ok {
                            return false;
                        }
                        let (mut adj_r, mut adj_c) = (i64::from(r), i64::from(c));
                        if block_size_high[bs as usize] == 4 || block_size_wide[bs as usize] == 4 {
                            if (d.xd.mi_row & 1) != 0 && cfl_sy != 0 {
                                if r != 0 {
                                    return false;
                                }
                                adj_r += 1;
                            }
                            if (d.xd.mi_col & 1) != 0 && cfl_sx != 0 {
                                if c != 0 {
                                    return false;
                                }
                                adj_c += 1;
                            }
                        }
                        let store_r = adj_r << (MI_SIZE_LOG2 - cfl_sy);
                        let store_c = adj_c << (MI_SIZE_LOG2 - cfl_sx);
                        let store_w = i64::from(tx_size_wide[ts as usize]) >> cfl_sx;
                        let store_h = i64::from(tx_size_high[ts as usize]) >> cfl_sy;
                        store_r >= 0
                            && store_c >= 0
                            && store_r + store_h <= 32
                            && store_c + store_w <= 32
                    });
                    if !ok {
                        oob_panic("CflStoreTx dst or cfl buffer bounds invalid");
                    }
                    self.hot_ffi(H::CflStoreTx(r, c, ts, bs));
                }
                C::CflStoreBlock(bs, ts) => {
                    if !((bs as usize) < BLOCK_SIZES_ALL as usize
                        && (ts as usize) < TX_SIZES_ALL as usize)
                    {
                        oob_panic("CflStoreBlock invalid args");
                    }
                    let ok = self.with_dcb(|d| {
                        let pd = &d.xd.plane[0];
                        let (db, pw, ph, ssx0, ssy0) = (
                            pd.dst,
                            pd.width,
                            pd.height,
                            pd.subsampling_x,
                            pd.subsampling_y,
                        );
                        let (cfl_sx, cfl_sy) = (d.xd.cfl.subsampling_x, d.xd.cfl.subsampling_y);
                        if d.xd.cur_buf.is_null()
                            || db.buf.is_null()
                            || db.stride <= 0
                            || !(0..=1).contains(&ssx0)
                            || !(0..=1).contains(&ssy0)
                            || !(0..=1).contains(&cfl_sx)
                            || !(0..=1).contains(&cfl_sy)
                        {
                            return false;
                        }
                        let mut max_w_px = i64::from(block_size_wide[bs as usize]);
                        if d.xd.mb_to_right_edge < 0 {
                            max_w_px += i64::from(d.xd.mb_to_right_edge >> (3 + ssx0));
                        }
                        let mut max_h_px = i64::from(block_size_high[bs as usize]);
                        if d.xd.mb_to_bottom_edge < 0 {
                            max_h_px += i64::from(d.xd.mb_to_bottom_edge >> (3 + ssy0));
                        }
                        let (max_w_mi, max_h_mi) =
                            (max_w_px >> MI_SIZE_LOG2, max_h_px >> MI_SIZE_LOG2);
                        if max_w_mi <= 0 || max_h_mi <= 0 {
                            return false;
                        }
                        let tx_w_mask = (1i64 << tx_size_wide_log2[ts as usize]) - 1;
                        let tx_h_mask = (1i64 << tx_size_high_log2[ts as usize]) - 1;
                        let eff_w = ((max_w_mi << MI_SIZE_LOG2) + tx_w_mask) & !tx_w_mask;
                        let eff_h = ((max_h_mi << MI_SIZE_LOG2) + tx_h_mask) & !tx_h_mask;
                        let last_row_ok = (eff_h - 1)
                            .checked_mul(i64::from(db.stride))
                            .and_then(|off| off.checked_add(eff_w))
                            .is_some_and(|e| isize::try_from(e).is_ok());
                        if !(last_row_ok
                            && eff_w <= i64::from(pw)
                            && eff_w <= i64::from(db.stride)
                            && eff_h <= i64::from(ph)
                            && matches!(eff_w, 4 | 8 | 16 | 32)
                            && matches!(eff_h, 4 | 8 | 16 | 32)
                            && eff_w <= 4 * eff_h
                            && eff_h <= 4 * eff_w)
                        {
                            return false;
                        }
                        let (mut adj_r, mut adj_c) = (0i64, 0i64);
                        if block_size_high[bs as usize] == 4 || block_size_wide[bs as usize] == 4 {
                            if (d.xd.mi_row & 1) != 0 && cfl_sy != 0 {
                                adj_r = 1;
                            }
                            if (d.xd.mi_col & 1) != 0 && cfl_sx != 0 {
                                adj_c = 1;
                            }
                        }
                        let store_r = adj_r << (MI_SIZE_LOG2 - cfl_sy);
                        let store_c = adj_c << (MI_SIZE_LOG2 - cfl_sx);
                        let store_w = eff_w >> cfl_sx;
                        let store_h = eff_h >> cfl_sy;
                        store_r + store_h <= 32 && store_c + store_w <= 32
                    });
                    if !ok {
                        oob_panic("CflStoreBlock dst or cfl buffer bounds invalid");
                    }
                    self.hot_ffi(H::CflStoreBlock(bs, ts));
                }
                C::ResetTileContexts(tr, tc, np, o) => {
                    self.cold_ffi(F::ResetTileCtx(tr, tc, np, o))
                }
                C::ZeroLeftContext => self.cold_ffi(F::ZeroLeftCtx),
                C::RowMtSyncRead(idx, r, c) => {
                    let (nsync, d, rows) = self.row_sync_info(idx);
                    if r != 0 && (c & (nsync - 1)) == 0 {
                        assert!(r > 0 && r <= rows);
                        let p = r - 1;
                        self.cold_ffi(F::Sync(TileSync::RowSync(idx, p, TileSyncKind::Lock)));
                        loop {
                            let mut cur = 0;
                            self.cold_ffi(F::ReadCurSbCol(idx, p, &mut cur));
                            if c <= cur - nsync - d {
                                break;
                            }
                            self.cold_ffi(F::Sync(TileSync::RowSync(idx, p, TileSyncKind::Wait)));
                        }
                        self.cold_ffi(F::Sync(TileSync::RowSync(idx, p, TileSyncKind::Unlock)));
                    }
                }
                C::RowMtSyncWrite(idx, r, c, sc) => {
                    let (sr, delay, rows) = self.row_sync_info(idx);
                    if let Some(cur) = core::sync_write_value(c, sc, sr, delay) {
                        assert!(r >= 0 && r < rows);
                        self.cold_ffi(F::Sync(TileSync::RowSync(idx, r, TileSyncKind::Lock)));
                        self.cold_ffi(F::WriteCurSbCol(idx, r, cur));
                        self.cold_ffi(F::Sync(TileSync::RowSync(idx, r, TileSyncKind::Signal)));
                        self.cold_ffi(F::Sync(TileSync::RowSync(idx, r, TileSyncKind::Unlock)));
                    }
                }
                C::RowMtLock(lk) => self.cold_ffi(F::Sync(TileSync::RowMt(if lk {
                    TileSyncKind::Lock
                } else {
                    TileSyncKind::Unlock
                }))),
                C::RowMtCondWait => self.cold_ffi(F::Sync(TileSync::RowMt(TileSyncKind::Wait))),
                C::RowMtCondSignal(all) => self.cold_ffi(F::Sync(TileSync::RowMt(if all {
                    TileSyncKind::Broadcast
                } else {
                    TileSyncKind::Signal
                }))),
                C::RowMtTileState(idx, o) => self.cold_ffi(F::RowMtTileState(idx, o)),
                C::RowMtAddParseDone(idx, sb) => self.cold_ffi(F::RowMtAddParseDone(idx, sb)),
                C::RowMtClaimJob(idx, sb, o) => self.cold_ffi(F::RowMtClaimJob(idx, sb, o)),
                C::RowMtAdjustWorking(idx, d) => {
                    self.cold_ffi(F::Sync(TileSync::RowMt(TileSyncKind::Lock)));
                    self.cold_ffi(F::RowMtAdjWorking(idx, d));
                    self.cold_ffi(F::Sync(TileSync::RowMt(TileSyncKind::Unlock)));
                }
                C::RowMtSetExit => self.cold_ffi(F::RowMtSetExit),
                C::InvTxBlock(pl, r, c, ts) => {
                    if !(self.cb_buffer_set
                        && (0..self.cb_planes as i32).contains(&pl)
                        && r >= 0
                        && c >= 0
                        && (ts as usize) < TX_SIZES_ALL as usize)
                    {
                        oob_panic("InvTxBlock before SetCbBuffer or invalid args");
                    }
                    let p = pl as usize;
                    let (
                        mr,
                        mc,
                        ssx,
                        ssy,
                        pw,
                        ph,
                        db_null,
                        db_st,
                        dq_null,
                        eb_null,
                        ttm_null,
                        ttm_st,
                        cb_o,
                        txb_o,
                    ) = self.with_dcb(|d| {
                        let pd = &d.xd.plane[p];
                        (
                            d.xd.mi_row,
                            d.xd.mi_col,
                            pd.subsampling_x,
                            pd.subsampling_y,
                            pd.width,
                            pd.height,
                            pd.dst.buf.is_null(),
                            pd.dst.stride,
                            d.dqcoeff_block[p].is_null(),
                            d.eob_data[p].is_null(),
                            d.xd.tx_type_map.is_null(),
                            d.xd.tx_type_map_stride,
                            d.cb_offset[p],
                            d.txb_offset[p],
                        )
                    });
                    let txw_u = i64::from(tx_size_wide_unit[ts as usize]);
                    let txh_u = i64::from(tx_size_high_unit[ts as usize]);
                    let doff = i64::from(r)
                        .checked_mul(i64::from(db_st))
                        .and_then(|v| v.checked_add(i64::from(c)))
                        .and_then(|v| v.checked_shl(MI_SIZE_LOG2 as u32))
                        .and_then(|v| isize::try_from(v).ok());
                    let ttm_ok = !ttm_null
                        && ttm_st > 0
                        && ttm_st == self.mi_stride
                        && mr >= 0
                        && mc >= 0
                        && (0..=1).contains(&ssx)
                        && (0..=1).contains(&ssy)
                        && i64::from(mr)
                            .checked_add(i64::from(r) << ssy)
                            .and_then(|tr| tr.checked_mul(i64::from(ttm_st)))
                            .and_then(|v| v.checked_add(i64::from(mc) + (i64::from(c) << ssx)))
                            .is_some_and(|idx| idx >= 0 && idx < i64::from(self.mi_grid_size));
                    let ok = !db_null
                        && db_st > 0
                        && !dq_null
                        && !eb_null
                        && ttm_ok
                        && (0..16384).contains(&cb_o)
                        && (0..1024).contains(&txb_o)
                        && i64::from(c)
                            .checked_add(txw_u)
                            .and_then(|v| v.checked_shl(MI_SIZE_LOG2 as u32))
                            .is_some_and(|e| e <= i64::from(pw) && e <= i64::from(db_st))
                        && i64::from(r)
                            .checked_add(txh_u)
                            .and_then(|v| v.checked_shl(MI_SIZE_LOG2 as u32))
                            .is_some_and(|e| e <= i64::from(ph))
                        && doff.is_some();
                    if !ok {
                        oob_panic("InvTxBlock bounds or state invalid");
                    }
                    self.hot_ffi(H::InvTx(pl, r, c, ts, doff.unwrap(), cb_o, txb_o));
                }
                C::RaiseCorrupt(m) => {
                    self.cold_ffi(F::Raise(TileErr::Xd, AOM_CODEC_CORRUPT_FRAME, m))
                }
                C::RaiseInvalidPartition(w, h) => self.cold_ffi(F::RaiseFmt(
                    TileErr::Xd,
                    AOM_CODEC_CORRUPT_FRAME,
                    c"Partition is invalid for block size %dx%d".as_ptr(),
                    w,
                    h,
                )),
                C::RaiseInvalidSubsampling(w, h) => self.cold_ffi(F::RaiseFmt(
                    TileErr::Xd,
                    AOM_CODEC_CORRUPT_FRAME,
                    c"Block size %dx%d invalid with this subsampling mode".as_ptr(),
                    w,
                    h,
                )),
            }
        }
    }
}

// ---- Narrow `unsafe` shims ----

// SAFETY: caller guarantees `err` points to a valid `aom_internal_error_info`
// with an active `setjmp` target and `msg` is NUL-terminated.
#[inline]
unsafe fn raise_error(err: *mut aom_internal_error_info, code: aom_codec_err_t, msg: &[u8]) -> ! {
    aom_internal_error(err, code, msg.as_ptr().cast::<::core::ffi::c_char>());
    unreachable!("aom_internal_error must longjmp when setjmp is armed")
}

// SAFETY: caller guarantees `err` points to a valid `aom_internal_error_info`
// with `setjmp != 0` and `msg` is NUL-terminated.
#[inline]
unsafe fn raise_alloc_error(err: *mut aom_internal_error_info, msg: &[u8]) {
    c_assert!(
        (*err).setjmp != 0,
        c"((cm)->error)->setjmp",
        c"upstream/aom/av1/decoder/decodeframe.c",
        2530,
        c"alloc_check"
    );
    aom_internal_error(err, AOM_CODEC_MEM_ERROR, msg.as_ptr().cast());
}

// SAFETY: caller guarantees `rb` points to a valid `aom_read_bit_buffer`
// whose `bit_buffer..bit_buffer_end` slice (when non-empty) is readable for
// the call and whose optional `error_handler` is sound.
#[inline]
unsafe fn with_bit_cursor<R>(
    rb: *mut aom_read_bit_buffer,
    f: impl FnOnce(&mut core::BitCursor<'_, &mut dyn FnMut()>) -> R,
) -> R {
    let rb = &mut *rb;
    let buf = if rb.bit_buffer < rb.bit_buffer_end {
        let len = rb.bit_buffer_end.offset_from(rb.bit_buffer) as usize;
        ::core::slice::from_raw_parts(rb.bit_buffer, len)
    } else {
        &[]
    };
    let (h, d) = (rb.error_handler, rb.error_handler_data);
    let mut on_err = || {
        if let Some(cb) = h {
            cb(d);
        }
    };
    f(&mut core::BitCursor::new(
        buf,
        &mut rb.bit_offset,
        &mut on_err,
    ))
}

// SAFETY: caller guarantees `pbi` and `rb` point to valid initialized structs.
pub unsafe extern "C-unwind" fn av1_check_trailing_bits(
    pbi: *mut AV1Decoder,
    rb: *mut aom_read_bit_buffer,
) -> i32 {
    if !with_bit_cursor(rb, |c| core::check_trailing_bits(c)) {
        (*pbi).error.error_code = AOM_CODEC_CORRUPT_FRAME;
        return -1;
    }
    0
}

// SAFETY: OBMC callback helper; caller guarantees `xd`, `nb`, and `fc` are valid.
#[inline]
unsafe fn obmc_pred_cb(
    xd: *mut MACROBLOCKD,
    (r, c, sz, np, left): (i32, i32, u8, i32, bool),
    nb: *mut MB_MODE_INFO,
    fc: *mut ::core::ffi::c_void,
) {
    let (cx, mut m) = (fc.cast::<build_prediction_ctxt>(), *nb);
    if left {
        av1_setup_build_prediction_by_left_pred(xd, r, sz, &raw mut m, cx, np);
    } else {
        av1_setup_build_prediction_by_above_pred(xd, c, sz, &raw mut m, cx, np);
    }
    let mut env = env::PredEnv::new((*cx).cm, (*cx).dcb.cast());
    core::obmc_pred_planes_core(&mut env, &m, np, sz, r, c, left);
}

// SAFETY: OBMC callback invoked by `foreach_overlappable_nb_above` with valid `xd`, `nb`, and `fc`.
#[inline]
unsafe extern "C-unwind" fn dec_build_prediction_by_above_pred(
    xd: *mut MACROBLOCKD,
    _r: i32,
    c: i32,
    sz: u8,
    _d: i32,
    nb: *mut MB_MODE_INFO,
    fc: *mut ::core::ffi::c_void,
    np: i32,
) {
    obmc_pred_cb(xd, (0, c, sz, np, false), nb, fc);
}

// SAFETY: OBMC callback invoked by `foreach_overlappable_nb_left` with valid `xd`, `nb`, and `fc`.
#[inline]
unsafe extern "C-unwind" fn dec_build_prediction_by_left_pred(
    xd: *mut MACROBLOCKD,
    r: i32,
    _c: i32,
    sz: u8,
    _d: i32,
    nb: *mut MB_MODE_INFO,
    fc: *mut ::core::ffi::c_void,
    np: i32,
) {
    obmc_pred_cb(xd, (r, 0, sz, np, true), nb, fc);
}

// SAFETY: palette visitor callback invoked by `av1_visit_palette` with valid `xd`.
#[inline]
unsafe extern "C-unwind" fn set_color_index_map_offset(
    xd: *mut MACROBLOCKD,
    pl: i32,
    _r: *mut aom_reader,
) {
    let (mut w, mut h, n) = (0, 0, ::core::ptr::null_mut());
    av1_get_block_dimensions((*(*(*xd).mi)).bsize, pl, xd, &raw mut w, &raw mut h, n, n);
    let o = &mut (*xd).color_index_map_offset[pl as usize];
    *o = (*o as i32 + w * h) as u16;
}

// SAFETY: caller guarantees `cm` points to an initialized `AV1_COMMON`.
pub unsafe extern "C-unwind" fn av1_set_single_tile_decoding_mode(cm: *mut AV1_COMMON) {
    core::set_single_tile_decoding_mode(&mut *cm);
}

// SAFETY: caller guarantees `s` is null or points to a valid `AV1DecRowMTSync` with no active workers.
pub unsafe extern "C-unwind" fn av1_dec_row_mt_dealloc(s: *mut AV1DecRowMTSync) {
    use crate::platform::{sync_op, SyncOp};
    if s.is_null() {
        return;
    }
    let (n, m, c) = ((*s).allocated_sb_rows as isize, (*s).mutex_, (*s).cond_);
    if !m.is_null() {
        for i in 0..n {
            sync_op(SyncOp::MutexDestroy(m.offset(i)));
        }
        aom_free(m.cast());
    }
    if !c.is_null() {
        for i in 0..n {
            sync_op(SyncOp::CondDestroy(c.offset(i)));
        }
        aom_free(c.cast());
    }
    aom_free((*s).cur_sb_col.cast());
    ::core::ptr::write_bytes(s, 0, 1);
}

// SAFETY: C-ABI worker entry point invoked by `AVxWorker` with worker-owned `arg1` and shared `arg2`.
unsafe extern "C-unwind" fn tile_worker_hook(
    a1: *mut ::core::ffi::c_void,
    a2: *mut ::core::ffi::c_void,
) -> i32 {
    let (wd, pbi) = (a1.cast::<DecWorkerData>(), a2.cast::<AV1Decoder>());
    let mut env = env::TileEnv::new(pbi, (*wd).td, wd, (*wd).data_end);
    let r = crate::jump::scope((*wd).error_info.jmp.as_mut_ptr().cast(), || {
        (*wd).error_info.setjmp = 1;
        core::tile_worker_loop_core(&mut env)
    });
    (*wd).error_info.setjmp = 0;
    r.unwrap_or_else(|| {
        (*(*wd).td).dcb.corrupted = 1;
        0
    })
}

// SAFETY: C-ABI worker entry point invoked by `AVxWorker` with worker-owned `arg1` and shared `arg2`.
unsafe extern "C-unwind" fn row_mt_worker_hook(
    a1: *mut ::core::ffi::c_void,
    a2: *mut ::core::ffi::c_void,
) -> i32 {
    let (wd, pbi) = (a1.cast::<DecWorkerData>(), a2.cast::<AV1Decoder>());
    (*(*wd).td).dcb.corrupted = 0;
    let mut env = env::TileEnv::new(pbi, (*wd).td, wd, (*wd).data_end);
    let r = crate::jump::scope((*wd).error_info.jmp.as_mut_ptr().cast(), || {
        (*wd).error_info.setjmp = 1;
        core::row_mt_worker_loop_core(&mut env)
    });
    (*wd).error_info.setjmp = 0;
    r.unwrap_or_else(|| {
        env.on_row_mt_unwind();
        0
    })
}

// SAFETY: caller guarantees `td` is valid and its MC temporary buffers were allocated by `alloc_mc_buf` (or null).
pub unsafe extern "C-unwind" fn av1_free_mc_tmp_buf(td: *mut ThreadData) {
    let (hbd, n) = ((*td).mc_buf_use_highbd != 0, ::core::ptr::null_mut());
    let ptrs = [
        env::decode_mc_ptr((*td).mc_buf[0], hbd),
        env::decode_mc_ptr((*td).mc_buf[1], hbd),
        (*td).tmp_conv_dst.cast(),
        (*td).seg_mask.cast(),
        (*td).tmp_obmc_bufs[0].cast(),
        (*td).tmp_obmc_bufs[1].cast(),
    ];
    ((*td).mc_buf, (*td).mc_buf_size, (*td).mc_buf_use_highbd) = ([n; 2], 0, 0);
    ((*td).tmp_conv_dst, (*td).seg_mask, (*td).tmp_obmc_bufs) = (n.cast(), n, [n; 2]);
    for p in ptrs {
        aom_free(p);
    }
}

// SAFETY: C-ABI error callback invoked by `aom_read_bit_buffer` with `data` pointing to `AV1_COMMON`.
#[inline]
unsafe extern "C-unwind" fn error_handler(data: *mut ::core::ffi::c_void) {
    aom_internal_error(
        (*data.cast::<AV1_COMMON>()).error,
        AOM_CODEC_CORRUPT_FRAME,
        c"Truncated packet".as_ptr(),
    );
}

// SAFETY: caller guarantees `rb`, `seq_params`, and `error_info` are valid.
pub unsafe extern "C-unwind" fn av1_read_color_config(
    rb: *mut aom_read_bit_buffer,
    allow_lowbitdepth: i32,
    seq_params: *mut SequenceHeader,
    error_info: *mut aom_internal_error_info,
) {
    if let Err(e) = with_bit_cursor(rb, |cursor| {
        core::read_color_config(cursor, allow_lowbitdepth, &mut *seq_params)
    }) {
        raise_error(error_info, e.code, e.msg);
    }
}

// SAFETY: caller guarantees `timing_info`, `error`, and `rb` are valid.
pub unsafe extern "C-unwind" fn av1_read_timing_info_header(
    timing_info: *mut aom_timing_info_t,
    error: *mut aom_internal_error_info,
    rb: *mut aom_read_bit_buffer,
) {
    if let Err(e) = with_bit_cursor(rb, |cursor| {
        core::read_timing_info_header(&mut *timing_info, cursor)
    }) {
        raise_error(error, e.code, e.msg);
    }
}

// SAFETY: caller guarantees `decoder_model_info` and `rb` are valid.
pub unsafe extern "C-unwind" fn av1_read_decoder_model_info(
    decoder_model_info: *mut aom_dec_model_info_t,
    rb: *mut aom_read_bit_buffer,
) {
    with_bit_cursor(rb, |cursor| {
        core::read_decoder_model_info(&mut *decoder_model_info, cursor);
    });
}

// SAFETY: caller guarantees `op_params` and `rb` are valid.
pub unsafe extern "C-unwind" fn av1_read_op_parameters_info(
    op_params: *mut aom_dec_model_op_parameters_t,
    buffer_delay_length: i32,
    rb: *mut aom_read_bit_buffer,
) {
    with_bit_cursor(rb, |cursor| {
        core::read_op_parameters_info(&mut *op_params, buffer_delay_length, cursor);
    });
}

// SAFETY: caller guarantees `cm`, `rb`, and `seq_params` are valid.
pub unsafe extern "C-unwind" fn av1_read_sequence_header(
    cm: *mut AV1_COMMON,
    rb: *mut aom_read_bit_buffer,
    seq_params: *mut SequenceHeader,
) {
    if let Err(e) = with_bit_cursor(rb, |cursor| {
        core::read_sequence_header(cursor, &mut *seq_params)
    }) {
        raise_error((*cm).error, e.code, e.msg);
    }
}

// SAFETY: caller guarantees `pbi`, `rb`, and `data..data_end` are valid.
pub unsafe extern "C-unwind" fn av1_init_read_bit_buffer(
    pbi: *mut AV1Decoder,
    rb: *mut aom_read_bit_buffer,
    data: *const u8,
    data_end: *const u8,
) -> *mut aom_read_bit_buffer {
    (*rb).bit_offset = 0;
    (*rb).error_handler = Some(error_handler);
    (*rb).error_handler_data = (&raw mut (*pbi).common).cast::<::core::ffi::c_void>();
    (*rb).bit_buffer = data;
    (*rb).bit_buffer_end = data_end;
    rb
}

// SAFETY: caller guarantees `rb` points to a valid `aom_read_bit_buffer`.
pub unsafe extern "C-unwind" fn av1_read_profile(
    rb: *mut aom_read_bit_buffer,
) -> BITSTREAM_PROFILE {
    aom_rb_read_literal(rb, PROFILE_BITS) as BITSTREAM_PROFILE
}

// SAFETY: caller guarantees `pbi` and `rb` are valid during single-threaded frame header setup.
pub unsafe extern "C-unwind" fn av1_decode_frame_headers_and_setup(
    pbi: *mut AV1Decoder,
    rb: *mut aom_read_bit_buffer,
    trailing_bits_present: i32,
) -> u32 {
    (*pbi).dcb.xd.global_motion = (&raw mut (*pbi).common.global_motion).cast();
    let mut env = env::HeaderEnv::new(pbi, rb);
    core::decode_frame_headers_and_setup_core(&mut env, trailing_bits_present)
}

// SAFETY: caller guarantees `pbi`, `data..data_end`, and `p_data_end` are valid
// for decoding the tile group `[start_tile..=end_tile]` and running post-filters.
pub unsafe extern "C-unwind" fn av1_decode_tg_tiles_and_wrapup(
    pbi: *mut AV1Decoder,
    data: *const u8,
    data_end: *const u8,
    p_data_end: *mut *const u8,
    start_tile: i32,
    end_tile: i32,
    initialize_flag: i32,
) {
    let mut env = env::FrameEnv::new(pbi, data, data_end);
    core::decode_tg_tiles_and_wrapup_core(&mut env, start_tile, end_tile, initialize_flag);
    *p_data_end = env.result_end();
}

#[cfg(test)]
mod tests {
    use super::core::{
        check_trailing_bits, check_trailing_bits_after_symbol_coder_slice,
        compute_tile_decode_window, gather_horz_alike, gather_vert_alike, get_sync_range,
        invalidate_expired_ref_frame_ids, max_row_mt_workers_for_sb_rows, mc_border_row_spans,
        mem_get_varsize_slice, read_color_config, read_film_grain_params_core,
        read_sequence_header, read_timing_info_header, sync_write_value, tile_window_is_empty,
        validate_frame_id_delta, zeroed_film_grain, BitCursor, FilmGrainReadResult,
    };
    use crate::types::*;

    struct BitWriter {
        bytes: Vec<u8>,
        bit_len: usize,
    }

    impl BitWriter {
        fn new() -> Self {
            Self {
                bytes: Vec::new(),
                bit_len: 0,
            }
        }

        fn push_bit(&mut self, bit: u32) {
            let byte_idx = self.bit_len >> 3;
            let shift = 7 - (self.bit_len & 7);
            if byte_idx == self.bytes.len() {
                self.bytes.push(0);
            }
            if (bit & 1) != 0 {
                self.bytes[byte_idx] |= 1u8 << shift;
            }
            self.bit_len += 1;
        }

        fn push_bits(&mut self, val: u64, n: usize) {
            for i in (0..n).rev() {
                self.push_bit(((val >> i) & 1) as u32);
            }
        }

        fn push_uvlc(&mut self, value: u32) {
            if value == 0 {
                self.push_bit(1);
                return;
            }
            let x = (value as u64) + 1;
            let leading = 63 - x.leading_zeros() as usize;
            for _ in 0..leading {
                self.push_bit(0);
            }
            self.push_bit(1);
            self.push_bits(x - (1u64 << leading), leading);
        }
    }

    fn zeroed_seq_params() -> SequenceHeader {
        // SAFETY: `SequenceHeader` is a C POD struct of scalars and fixed arrays.
        unsafe { ::core::mem::zeroed() }
    }

    #[test]
    fn bit_cursor_primitives_and_trailing_bits() {
        let mut bw = BitWriter::new();
        bw.push_bits(0b10110, 5);
        bw.push_bits(0x1_ABCD, 17);
        bw.push_uvlc(0);
        bw.push_uvlc(1);
        bw.push_uvlc(42);
        // Trailing bit 1 followed by zeros to byte boundary.
        bw.push_bit(1);

        let mut offset = 0u32;
        let mut errors = 0usize;
        let mut on_err = || errors += 1;
        let mut cursor = BitCursor::new(&bw.bytes, &mut offset, &mut on_err);
        assert_eq!(cursor.read_literal(5), 0b10110);
        assert_eq!(cursor.read_unsigned_literal(17), 0x1_ABCD);
        assert_eq!(cursor.read_uvlc(), 0);
        assert_eq!(cursor.read_uvlc(), 1);
        assert_eq!(cursor.read_uvlc(), 42);
        assert!(check_trailing_bits(&mut cursor));
        assert_eq!(errors, 0);

        // Non-zero trailing padding must be rejected.
        let bad = [0b1000_0001u8];
        let mut off2 = 0u32;
        let mut err2 = 0usize;
        let mut on_err2 = || err2 += 1;
        let mut c2 = BitCursor::new(&bad, &mut off2, &mut on_err2);
        assert!(!check_trailing_bits(&mut c2));
        assert_eq!(err2, 0);
    }

    #[test]
    fn color_config_handles_8_10_12_bit_monochrome_and_srgb_errors() {
        // Profile 0, 8-bit 4:2:0, no color description, studio range.
        let mut bw = BitWriter::new();
        bw.push_bit(0); // high_bitdepth = 0
        bw.push_bit(0); // monochrome = 0
        bw.push_bit(0); // color_description_present_flag = 0
        bw.push_bit(0); // color_range = studio
        bw.push_bits(0, 2); // chroma_sample_position = unknown
        bw.push_bit(0); // separate_uv_delta_q = 0

        let mut seq = zeroed_seq_params();
        seq.profile = PROFILE_0 as BITSTREAM_PROFILE;
        let mut off = 0u32;
        let mut errs = 0;
        let mut cb = || errs += 1;
        let mut cur = BitCursor::new(&bw.bytes, &mut off, &mut cb);
        read_color_config(&mut cur, 1, &mut seq).expect("8-bit 4:2:0 valid");
        assert_eq!(seq.bit_depth, AOM_BITS_8);
        assert_eq!(seq.subsampling_x, 1);
        assert_eq!(seq.subsampling_y, 1);
        assert_eq!(seq.color_range, AOM_CR_STUDIO_RANGE as i32);
        assert_eq!(errs, 0);

        // Disallowing low bit depth forces `use_highbitdepth = 1` on 8-bit streams.
        let mut seq_no_lbd = zeroed_seq_params();
        let mut off2 = 0u32;
        let mut cb2 = || {};
        let mut cur2 = BitCursor::new(&bw.bytes, &mut off2, &mut cb2);
        read_color_config(&mut cur2, 0, &mut seq_no_lbd).expect("8-bit via HBD valid");
        assert_eq!(seq_no_lbd.bit_depth, AOM_BITS_8);
        assert_eq!(seq_no_lbd.use_highbitdepth, 1);

        // Profile 2, 12-bit monochrome.
        let mut bw12 = BitWriter::new();
        bw12.push_bit(1); // high_bitdepth = 1
        bw12.push_bit(1); // twelve_bit = 1
        bw12.push_bit(1); // monochrome = 1
        bw12.push_bit(0); // color_description_present = 0
        bw12.push_bit(1); // color_range = full

        let mut seq12 = zeroed_seq_params();
        seq12.profile = PROFILE_2 as BITSTREAM_PROFILE;
        let mut off3 = 0u32;
        let mut cb3 = || {};
        let mut cur3 = BitCursor::new(&bw12.bytes, &mut off3, &mut cb3);
        read_color_config(&mut cur3, 1, &mut seq12).expect("12-bit monochrome valid");
        assert_eq!(seq12.bit_depth, AOM_BITS_12);
        assert_eq!(seq12.monochrome, 1);
        assert_eq!(seq12.color_range, AOM_CR_FULL_RANGE as i32);

        // Invalid sRGB identity matrix with profile 0 (subsampled 4:2:0) must fail.
        let mut bw_bad_srgb = BitWriter::new();
        bw_bad_srgb.push_bit(0); // high_bitdepth = 0
        bw_bad_srgb.push_bit(0); // monochrome = 0
        bw_bad_srgb.push_bit(1); // color_description_present = 1
        bw_bad_srgb.push_bits(AOM_CICP_CP_BT_709 as u64, 8);
        bw_bad_srgb.push_bits(AOM_CICP_TC_SRGB as u64, 8);
        bw_bad_srgb.push_bits(AOM_CICP_MC_IDENTITY as u64, 8);
        let mut seq_bad = zeroed_seq_params();
        seq_bad.profile = PROFILE_0 as BITSTREAM_PROFILE;
        let mut off4 = 0u32;
        let mut cb4 = || {};
        let mut cur4 = BitCursor::new(&bw_bad_srgb.bytes, &mut off4, &mut cb4);
        assert!(read_color_config(&mut cur4, 1, &mut seq_bad).is_err());
    }

    #[test]
    fn timing_info_and_sequence_header_validate_bounds() {
        let mut bw = BitWriter::new();
        bw.push_bits(1001, 32); // num_units_in_display_tick
        bw.push_bits(30_000, 32); // time_scale
        bw.push_bit(1); // equal_picture_interval
        bw.push_uvlc(0); // num_ticks_per_picture_minus_1 = 0 -> 1

        let mut ti = aom_timing_info_t {
            num_units_in_display_tick: 0,
            time_scale: 0,
            equal_picture_interval: 0,
            num_ticks_per_picture: 0,
        };
        let mut off = 0u32;
        let mut cb = || {};
        let mut cur = BitCursor::new(&bw.bytes, &mut off, &mut cb);
        read_timing_info_header(&mut ti, &mut cur).expect("valid timing info");
        assert_eq!(ti.num_units_in_display_tick, 1001);
        assert_eq!(ti.time_scale, 30_000);
        assert_eq!(ti.num_ticks_per_picture, 1);

        // Zero num_units_in_display_tick must fail.
        let mut bw_zero = BitWriter::new();
        bw_zero.push_bits(0, 32);
        bw_zero.push_bits(30_000, 32);
        let mut off_z = 0u32;
        let mut cb_z = || {};
        let mut cur_z = BitCursor::new(&bw_zero.bytes, &mut off_z, &mut cb_z);
        assert!(read_timing_info_header(&mut ti, &mut cur_z).is_err());

        // Minimal reduced_still_picture_hdr sequence header (64x48, 64x64 SB).
        let mut bw_seq = BitWriter::new();
        bw_seq.push_bits(7, 4); // num_bits_width - 1 = 7 -> 8 bits
        bw_seq.push_bits(7, 4); // num_bits_height - 1 = 7 -> 8 bits
        bw_seq.push_bits(63, 8); // max_frame_width = 64
        bw_seq.push_bits(47, 8); // max_frame_height = 48
        bw_seq.push_bit(0); // use_128x128_superblock = 0 (64x64)
        bw_seq.push_bit(1); // enable_filter_intra
        bw_seq.push_bit(1); // enable_intra_edge_filter
        bw_seq.push_bit(0); // enable_superres
        bw_seq.push_bit(1); // enable_cdef
        bw_seq.push_bit(1); // enable_restoration

        let mut seq = zeroed_seq_params();
        seq.reduced_still_picture_hdr = 1;
        let mut off_s = 0u32;
        let mut cb_s = || {};
        let mut cur_s = BitCursor::new(&bw_seq.bytes, &mut off_s, &mut cb_s);
        read_sequence_header(&mut cur_s, &mut seq).expect("valid reduced sequence header");
        assert_eq!(seq.max_frame_width, 64);
        assert_eq!(seq.max_frame_height, 48);
        assert_eq!(seq.sb_size, BLOCK_64X64 as BLOCK_SIZE);
        assert_eq!(seq.mib_size, 16);
        assert_eq!(seq.mib_size_log2, 4);
    }

    #[test]
    fn film_grain_header_parser_checks_monotonicity_and_420_symmetry() {
        let mut seq = zeroed_seq_params();
        seq.bit_depth = AOM_BITS_8;
        seq.subsampling_x = 1;
        seq.subsampling_y = 1;

        // Valid film grain header with 2 luma points and chroma_scaling_from_luma = 1.
        let mut bw = BitWriter::new();
        bw.push_bit(1); // apply_grain
        bw.push_bits(0x1234, 16); // random_seed
        bw.push_bits(2, 4); // num_y_points = 2
        bw.push_bits(16, 8);
        bw.push_bits(20, 8);
        bw.push_bits(200, 8);
        bw.push_bits(40, 8);
        bw.push_bit(1); // chroma_scaling_from_luma = 1
        bw.push_bits(1, 2); // scaling_shift = 9
        bw.push_bits(0, 2); // ar_coeff_lag = 0 -> 0 luma coeffs, 1 chroma coeff
        bw.push_bits(128 + 5, 8); // ar_coeffs_cb[0] = 5
        bw.push_bits(128 - 3, 8); // ar_coeffs_cr[0] = -3
        bw.push_bits(1, 2); // ar_coeff_shift = 7
        bw.push_bits(0, 2); // grain_scale_shift = 0
        bw.push_bit(1); // overlap_flag
        bw.push_bit(0); // clip_to_restricted_range

        let mut pars = zeroed_film_grain();
        let remapped = [-1; 7];
        let mut off = 0u32;
        let mut cb = || {};
        let mut cur = BitCursor::new(&bw.bytes, &mut off, &mut cb);
        let res = read_film_grain_params_core(
            &mut pars,
            &seq,
            KEY_FRAME as FRAME_TYPE,
            &remapped,
            &mut cur,
        )
        .expect("valid film grain params");
        assert!(matches!(res, FilmGrainReadResult::Done));
        assert_eq!(pars.random_seed, 0x1234);
        assert_eq!(pars.num_y_points, 2);
        assert_eq!(pars.scaling_shift, 9);
        assert_eq!(pars.ar_coeffs_cb[0], 5);
        assert_eq!(pars.ar_coeffs_cr[0], -3);
        assert_eq!(pars.overlap_flag, 1);

        // Non-increasing luma points must be rejected.
        let mut bw_bad = BitWriter::new();
        bw_bad.push_bit(1); // apply_grain
        bw_bad.push_bits(1, 16); // random_seed
        bw_bad.push_bits(2, 4); // num_y_points = 2
        bw_bad.push_bits(100, 8);
        bw_bad.push_bits(10, 8);
        bw_bad.push_bits(100, 8); // equal -> invalid
        bw_bad.push_bits(20, 8);
        let mut pars2 = zeroed_film_grain();
        let mut off2 = 0u32;
        let mut cb2 = || {};
        let mut cur2 = BitCursor::new(&bw_bad.bytes, &mut off2, &mut cb2);
        assert!(read_film_grain_params_core(
            &mut pars2,
            &seq,
            KEY_FRAME as FRAME_TYPE,
            &remapped,
            &mut cur2,
        )
        .is_err());

        // Invalid film grain reference idx on INTER_FRAME must carry the exact ref_idx and
        // 7-element remapped_ref_idx for C-parity error detail formatting.
        let mut bw_ref = BitWriter::new();
        bw_ref.push_bit(1); // apply_grain
        bw_ref.push_bits(0x4321, 16); // random_seed
        bw_ref.push_bit(0); // update_parameters = 0
        bw_ref.push_bits(6, 3); // ref_idx = 6 (not in remapped_ref_idx)
        let remapped_valid = [0, 1, 2, 3, 4, 5, 7];
        let mut pars3 = zeroed_film_grain();
        let mut off3 = 0u32;
        let mut cb3 = || {};
        let mut cur3 = BitCursor::new(&bw_ref.bytes, &mut off3, &mut cb3);
        let err = read_film_grain_params_core(
            &mut pars3,
            &seq,
            INTER_FRAME as FRAME_TYPE,
            &remapped_valid,
            &mut cur3,
        )
        .unwrap_err();
        assert_eq!(
            err,
            super::core::FilmGrainReadError::InvalidRefIdx {
                ref_idx: 6,
                remapped_ref_idx: remapped_valid,
            }
        );
        assert_eq!(
            err.format_detail(),
            "Invalid film grain reference idx 6. ref_frame_idx = {0, 1, 2, 3, 4, 5, 7}"
        );

        // When ref_idx IS present in remapped_ref_idx, CopyFromRef is returned.
        let mut bw_ref_ok = BitWriter::new();
        bw_ref_ok.push_bit(1); // apply_grain
        bw_ref_ok.push_bits(0x9876, 16); // random_seed
        bw_ref_ok.push_bit(0); // update_parameters = 0
        bw_ref_ok.push_bits(2, 3); // ref_idx = 2 (in remapped_valid)
        let mut pars4 = zeroed_film_grain();
        let mut off4 = 0u32;
        let mut cb4 = || {};
        let mut cur4 = BitCursor::new(&bw_ref_ok.bytes, &mut off4, &mut cb4);
        assert_eq!(
            read_film_grain_params_core(
                &mut pars4,
                &seq,
                INTER_FRAME as FRAME_TYPE,
                &remapped_valid,
                &mut cur4,
            ),
            Ok(FilmGrainReadResult::CopyFromRef {
                ref_idx: 2,
                random_seed: 0x9876,
            })
        );
    }

    #[cfg(not(miri))]
    #[test]
    fn read_film_grain_shim_formats_exact_upstream_error_details() {
        let mut seq = zeroed_seq_params();
        seq.bit_depth = AOM_BITS_8;
        seq.film_grain_params_present = 1;
        let mut cur_frame: Box<RefCntBuffer> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut err_info: Box<aom_internal_error_info> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut pbi: Box<crate::av1::decoder::types::AV1Decoder> =
            Box::new(unsafe { ::core::mem::zeroed() });
        pbi.common.seq_params = &raw mut seq;
        pbi.common.cur_frame = &raw mut *cur_frame;
        pbi.common.error = &raw mut *err_info;
        pbi.common.show_frame = 1;
        pbi.common.current_frame.frame_type = INTER_FRAME as FRAME_TYPE;
        pbi.common.remapped_ref_idx = [0, 1, 2, 3, 4, 5, 7, -1];

        let run_case = |pbi: &mut crate::av1::decoder::types::AV1Decoder,
                        err: &mut aom_internal_error_info,
                        ref_idx: u64|
         -> (aom_codec_err_t, String) {
            let mut bw = BitWriter::new();
            bw.push_bit(1); // apply_grain
            bw.push_bits(0x1111, 16); // random_seed
            bw.push_bit(0); // update_parameters = 0
            bw.push_bits(ref_idx, 3);
            let mut rb = aom_read_bit_buffer {
                bit_buffer: bw.bytes.as_ptr(),
                bit_buffer_end: unsafe { bw.bytes.as_ptr().add(bw.bytes.len()) },
                bit_offset: 0,
                error_handler_data: ::core::ptr::null_mut(),
                error_handler: None,
            };
            err.error_code = AOM_CODEC_OK;
            err.has_detail = 0;
            err.detail.fill(0);
            let caught = unsafe {
                crate::jump::scope(err.jmp.as_mut_ptr().cast(), || {
                    err.setjmp = 1;
                    let mut env = super::env::HeaderEnv::new(&raw mut *pbi, &raw mut rb);
                    super::core::read_film_grain_core(&mut env);
                    err.setjmp = 0;
                })
            };
            err.setjmp = 0;
            assert!(caught.is_none(), "expected aom_internal_error longjmp");
            let detail = unsafe { ::core::ffi::CStr::from_ptr(err.detail.as_ptr()) }
                .to_str()
                .expect("utf-8 error detail")
                .to_owned();
            (err.error_code, detail)
        };

        // Case 1: ref_idx = 6 is absent from remapped_ref_idx[0..7].
        let (code1, detail1) = run_case(&mut pbi, &mut err_info, 6);
        assert_eq!(code1, AOM_CODEC_UNSUP_BITSTREAM);
        assert_eq!(
            detail1,
            "Invalid film grain reference idx 6. ref_frame_idx = {0, 1, 2, 3, 4, 5, 7}"
        );

        // Case 2: ref_idx = 2 is present in remapped_ref_idx, but ref_frame_map[2] is null.
        let (code2, detail2) = run_case(&mut pbi, &mut err_info, 2);
        assert_eq!(code2, AOM_CODEC_UNSUP_BITSTREAM);
        assert_eq!(detail2, "Invalid Film grain reference idx");
    }

    #[test]
    fn partition_gathering_tile_windows_and_sync_helpers() {
        let cdf: [aom_cdf_prob; 10] = [
            30000, 25000, 20000, 15000, 12000, 10000, 8000, 5000, 2000, 0,
        ];
        let out_h = gather_horz_alike(&cdf, BLOCK_32X32 as BLOCK_SIZE);
        // Sum of probabilities for HORZ(5000) + SPLIT(5000) + HORZ_A(3000)
        // + HORZ_B(2000) + VERT_A(2000) + HORZ_4(3000) = 20000 (inverse CDF entry 0).
        assert_eq!(out_h, [20000, 0]);
        let out_v = gather_vert_alike(&cdf, BLOCK_32X32 as BLOCK_SIZE);
        // Sum of probabilities for VERT(5000) + SPLIT(5000) + HORZ_A(3000)
        // + VERT_A(2000) + VERT_B(3000) + VERT_4(2000) = 20000 (inverse CDF entry 0).
        assert_eq!(out_v, [20000, 0]);

        // Tile decode window calculations.
        let win = compute_tile_decode_window(false, 2, 4, -1, -1, false, false);
        assert_eq!((win.tile_rows_start, win.tile_rows_end), (0, 2));
        assert_eq!((win.tile_cols_start, win.tile_cols_end), (0, 4));
        assert_eq!(win.allow_update_cdf, 1);
        assert!(!tile_window_is_empty(&win, 4, 0, 7));

        let ls_empty = compute_tile_decode_window(true, 2, 2, 1, 1, false, false);
        assert!(tile_window_is_empty(&ls_empty, 2, 0, 2));
        assert!(!tile_window_is_empty(&ls_empty, 2, 3, 3));

        // Row-MT sync helpers.
        assert_eq!(get_sync_range(512), 1);
        assert_eq!(get_sync_range(2048), 1);
        assert_eq!(get_sync_range(4096), 1);
        assert_eq!(
            max_row_mt_workers_for_sb_rows(1),
            super::AOM_MIN_THREADS_PER_TILE
        );
        assert_eq!(
            max_row_mt_workers_for_sb_rows(8),
            super::AOM_MAX_THREADS_PER_TILE
        );
        assert_eq!(sync_write_value(0, 4, 1, 0), Some(0));
        assert_eq!(sync_write_value(3, 4, 1, 1), Some(4 + 1 + 1));

        // Varsize and symbol trailing-bit checks.
        assert_eq!(mem_get_varsize_slice(&[0x12, 0x34], 2), 0x3412);
        assert_eq!(mem_get_varsize_slice(&[0x01, 0x02, 0x03], 3), 0x030201);
        assert!(check_trailing_bits_after_symbol_coder_slice(
            &[0x80],
            1,
            false
        ));
        assert!(!check_trailing_bits_after_symbol_coder_slice(
            &[0x00],
            1,
            false
        ));
        assert!(!check_trailing_bits_after_symbol_coder_slice(
            &[0x80],
            1,
            true
        ));

        // Frame ID validation & expiration.
        assert!(validate_frame_id_delta(5, 3, 8));
        assert!(!validate_frame_id_delta(3, 3, 8));
        let ref_ids = [1, 2, 3, 4, 5, 6, 7, 8];
        let mut valid = [1; 8];
        invalidate_expired_ref_frame_ids(6, 8, 2, &ref_ids, &mut valid);
        assert_eq!(valid[0], 0); // delta = 5 > 4 -> expired
        assert_eq!(valid[4], 1); // delta = 1 <= 4 -> valid

        // MC border row span clamping: (left_pad, mid_copy, right_pad).
        assert_eq!(mc_border_row_spans(-4, 16, 64), (4, 12, 0));
        assert_eq!(mc_border_row_spans(56, 16, 64), (0, 8, 8));
        assert_eq!(mc_border_row_spans(8, 16, 64), (0, 16, 0));
    }

    #[cfg(all(feature = "encode", not(miri)))]
    #[test]
    fn multitile_and_film_grain_round_trip_matches_across_threading_modes() {
        use crate::{
            DecodeConfig, Decoder, DecoderControl, EncodeConfig, EncodeFlags, Encoder,
            EncoderControl, Frame, Packet, PixelFormat, Usage,
        };

        let width = 128usize;
        let height = 128usize;
        let mut y = vec![0u8; width * height];
        let mut u = vec![0u8; (width / 2) * (height / 2)];
        let mut v = vec![0u8; (width / 2) * (height / 2)];
        for r in 0..height {
            for c in 0..width {
                y[r * width + c] = (((r * 3 + c * 5) ^ (r >> 2)) & 0xff) as u8;
            }
        }
        for r in 0..(height / 2) {
            for c in 0..(width / 2) {
                u[r * (width / 2) + c] = (80 + ((r + c * 2) & 0x3f)) as u8;
                v[r * (width / 2) + c] = (140 + ((r * 2 + c) & 0x3f)) as u8;
            }
        }

        let mut cfg = EncodeConfig::default_for(Usage::AllIntra).expect("default encode config");
        cfg.set_size(width as u32, height as u32)
            .set_threads(1)
            .set_bit_depth(8);
        let mut enc = Encoder::open(&cfg).expect("open encoder");
        enc.set_control(EncoderControl::CpuUsed(8)).unwrap();
        enc.set_control(EncoderControl::TileColumns(1)).unwrap(); // 2 tile cols
        enc.set_control(EncoderControl::TileRows(1)).unwrap(); // 2 tile rows
        enc.set_control(EncoderControl::FilmGrainTestVector(1))
            .unwrap();

        let frame = Frame::from_u8(
            width as u32,
            height as u32,
            PixelFormat::I420,
            [&y, &u, &v],
            [width, width / 2, width / 2],
        )
        .expect("build frame");

        let mut obu = Vec::new();
        {
            let mut pkts = enc.encode(&frame, 0, 1, EncodeFlags::NONE).unwrap();
            while let Some(pkt) = pkts.next_packet() {
                if let Packet::Frame(f) = pkt {
                    obu.extend_from_slice(f.data);
                }
            }
        }
        {
            let mut pkts = enc.flush(1, 1, EncodeFlags::NONE).unwrap();
            while let Some(pkt) = pkts.next_packet() {
                if let Packet::Frame(f) = pkt {
                    obu.extend_from_slice(f.data);
                }
            }
        }
        assert!(!obu.is_empty(), "encoded AV1 OBU should be non-empty");

        let decode_all_planes = |threads: u32, row_mt: bool, skip_grain: bool| -> Vec<Vec<u8>> {
            let mut dec = Decoder::open(DecodeConfig {
                threads,
                allow_lowbitdepth: true,
            })
            .expect("open decoder");
            dec.set_control(DecoderControl::RowMt(row_mt)).unwrap();
            dec.set_control(DecoderControl::SkipFilmGrain(skip_grain))
                .unwrap();
            dec.decode(&obu).expect("decode OBU");
            let pic = dec
                .next_picture()
                .expect("next_picture")
                .expect("expected decoded picture");
            assert_eq!(pic.width(), width as u32);
            assert_eq!(pic.height(), height as u32);
            (0..3)
                .map(|p| {
                    let plane = pic.plane(p).expect("plane");
                    let mut out = Vec::with_capacity(plane.width() * plane.height());
                    for row in 0..plane.height() {
                        out.extend_from_slice(plane.row(row));
                    }
                    out
                })
                .collect()
        };

        let st_grain = decode_all_planes(1, false, false);
        let tile_mt_grain = decode_all_planes(2, false, false);
        let row_mt_grain = decode_all_planes(4, true, false);
        let st_no_grain = decode_all_planes(1, false, true);

        // Single-threaded, tile-MT, and row-MT must be bit-identical.
        assert_eq!(st_grain, tile_mt_grain, "tile-MT must match single-thread");
        assert_eq!(st_grain, row_mt_grain, "row-MT must match single-thread");
        // Film grain synthesis must visibly modify the output relative to SkipFilmGrain(true).
        assert_ne!(
            st_grain[0], st_no_grain[0],
            "film grain test vector should alter luma samples"
        );
    }

    #[test]
    fn mc_border_and_neutral_grey_helpers_8bit_and_hbd() {
        let src_u8 = [10u8, 20, 30, 40];
        let mut dst_u8 = [::core::mem::MaybeUninit::<u8>::uninit(); 8];
        super::core::fill_mc_border_row(&src_u8, &mut dst_u8, -2, 2, 4, 2);
        let init_u8 = dst_u8.map(|v| unsafe { v.assume_init() });
        assert_eq!(init_u8, [10, 10, 10, 20, 30, 40, 40, 40]);

        let src_u16 = [100u16, 200, 300];
        let mut dst_u16 = [::core::mem::MaybeUninit::<u16>::uninit(); 6];
        super::core::fill_mc_border_row(&src_u16, &mut dst_u16, 0, 1, 2, 3);
        let init_u16 = dst_u16.map(|v| unsafe { v.assume_init() });
        assert_eq!(init_u16, [100, 200, 300, 300, 300, 300]);

        let mut g8 = [::core::mem::MaybeUninit::<u8>::uninit(); 5];
        super::core::fill_neutral_grey_row_u8(&mut g8);
        assert_eq!(g8.map(|v| unsafe { v.assume_init() }), [128; 5]);

        let mut g10 = [::core::mem::MaybeUninit::<u16>::uninit(); 4];
        super::core::fill_neutral_grey_row_u16(&mut g10, 512);
        assert_eq!(g10.map(|v| unsafe { v.assume_init() }), [512; 4]);
    }

    fn box_zeroed<T>() -> Box<T> {
        let layout = ::std::alloc::Layout::new::<T>();
        let ptr = unsafe { ::std::alloc::alloc_zeroed(layout) }.cast::<T>();
        assert!(!ptr.is_null());
        unsafe { Box::from_raw(ptr) }
    }

    #[test]
    fn tile_env_concurrent_threads_leaf_reads_miri_clean() {
        #[derive(Copy, Clone)]
        struct SendPtr<T>(*mut T);
        // SAFETY: test shares immutable `AV1Decoder`/`AV1_COMMON` leaf fields across worker threads
        // with disjoint per-worker `ThreadData` instances, matching AV1 multi-threaded tile decode.
        unsafe impl<T> Send for SendPtr<T> {}
        unsafe impl<T> Sync for SendPtr<T> {}

        use super::core::{TileCmd, TileOps, TileQuery};
        use super::{env, AV1Decoder, ThreadData};
        let mut pbi: Box<AV1Decoder> = box_zeroed();
        let mut seq: Box<SequenceHeader> = box_zeroed();
        seq.sb_size = BLOCK_64X64 as BLOCK_SIZE;
        seq.mib_size = 16;
        seq.mib_size_log2 = 4;
        seq.bit_depth = AOM_BITS_8;
        seq.subsampling_x = 1;
        seq.subsampling_y = 1;
        pbi.common.seq_params = &raw mut *seq;
        pbi.common.mi_params.mi_rows = 32;
        pbi.common.mi_params.mi_cols = 32;
        pbi.common.tiles.cols = 2;
        pbi.common.features.tx_mode = TX_MODE_SELECT as TX_MODE;

        let pbi_ptr = SendPtr(&raw mut *pbi);
        let mut td0: Box<ThreadData> = box_zeroed();
        let mut td1: Box<ThreadData> = box_zeroed();
        let tds = [SendPtr(&raw mut *td0), SendPtr(&raw mut *td1)];
        let dummy = [0u8; 4];
        let end_ptr = SendPtr(dummy.as_ptr().wrapping_add(dummy.len()).cast_mut());

        ::std::thread::scope(|s| {
            for (i, &td_p) in tds.iter().enumerate() {
                s.spawn(move || {
                    let (SendPtr(pbi_raw), SendPtr(td_raw), SendPtr(end_raw)) =
                        (pbi_ptr, td_p, end_ptr);
                    let mut env = unsafe {
                        env::TileEnv::new(
                            pbi_raw,
                            td_raw,
                            ::core::ptr::null_mut(),
                            end_raw.cast_const(),
                        )
                    };
                    let info = env.frame_info();
                    assert_eq!(info.mi_rows, 32);
                    assert_eq!(info.mi_cols, 32);
                    assert_eq!(info.tile_cols, 2);
                    assert_eq!(info.num_planes, 3);
                    env.exec(TileCmd::SetCbBuffer(false, 3, 0));
                    env.exec(TileCmd::MergeCorrupted(i != 0));
                    assert_eq!(env.query(TileQuery::ReadCurrentEob(0)), 0);
                });
            }
        });
        assert_eq!(td0.dcb.corrupted, 0);
        assert_eq!(td1.dcb.corrupted, 1);
    }

    #[test]
    #[should_panic]
    fn frame_env_rejects_null_pbi() {
        let _ = unsafe {
            super::env::FrameEnv::new(
                ::core::ptr::null_mut(),
                ::core::ptr::null(),
                ::core::ptr::null(),
            )
        };
    }

    #[test]
    #[should_panic]
    fn frame_env_rejects_oob_tile_buffer_row() {
        use super::core::FrameOps;
        let mut pbi: Box<super::AV1Decoder> = box_zeroed();
        let pkt = [0u8; 8];
        let mut env = unsafe {
            super::env::FrameEnv::new(&raw mut *pbi, pkt.as_ptr(), pkt.as_ptr().add(pkt.len()))
        };
        env.set_tile_buffer(64, 0, 0, 4);
    }

    #[test]
    #[should_panic]
    fn frame_env_rejects_oob_tile_buffer_offset() {
        use super::core::FrameOps;
        let mut pbi: Box<super::AV1Decoder> = box_zeroed();
        let pkt = [0u8; 8];
        let mut env = unsafe {
            super::env::FrameEnv::new(&raw mut *pbi, pkt.as_ptr(), pkt.as_ptr().add(pkt.len()))
        };
        env.set_tile_buffer(0, 0, 9, 0);
    }

    #[test]
    #[should_panic]
    fn tile_env_rejects_oob_plane_and_tile_idx() {
        use super::core::{TileOps, TileQuery};
        let mut pbi: Box<super::AV1Decoder> = box_zeroed();
        let mut seq: super::SequenceHeader = unsafe { ::core::mem::zeroed() };
        pbi.common.seq_params = &raw mut seq;
        let mut td: Box<super::ThreadData> = box_zeroed();
        let mut env = unsafe {
            super::env::TileEnv::new(
                &raw mut *pbi,
                &raw mut *td,
                ::core::ptr::null_mut(),
                ::core::ptr::null(),
            )
        };
        let _ = env.query(TileQuery::ReadCurrentEob(3));
    }

    #[test]
    #[should_panic]
    fn pred_env_rejects_null_inputs() {
        let _ = unsafe { super::env::PredEnv::new(::core::ptr::null(), ::core::ptr::null_mut()) };
    }

    #[test]
    #[should_panic]
    fn header_env_rejects_null_inputs() {
        let _ =
            unsafe { super::env::HeaderEnv::new(::core::ptr::null_mut(), ::core::ptr::null_mut()) };
    }

    #[cfg(not(miri))]
    #[test]
    fn alloc_mc_for_preserves_zero_size_on_oom_and_recovers() {
        let mut pbi: Box<super::AV1Decoder> = box_zeroed();
        let mut seq: Box<SequenceHeader> = box_zeroed();
        let mut err: Box<aom_internal_error_info> = box_zeroed();
        pbi.common.seq_params = &raw mut *seq;
        pbi.common.error = &raw mut *err;
        let pkt = [0u8; 4];

        let caught_oom = unsafe {
            crate::jump::scope(err.jmp.as_mut_ptr().cast(), || {
                err.setjmp = 1;
                let mut env =
                    super::env::FrameEnv::new(&raw mut *pbi, pkt.as_ptr(), pkt.as_ptr().add(4));
                env.alloc_mc_for_test(-1, 0);
                err.setjmp = 0;
            })
        };
        err.setjmp = 0;
        assert!(caught_oom.is_none(), "expected OOM longjmp on huge mc_buf");
        assert_eq!(err.error_code, AOM_CODEC_MEM_ERROR);
        assert_eq!(
            pbi.td.mc_buf_size, 0,
            "mc_buf_size must stay 0 when mc_buf allocation fails"
        );
        assert!(pbi.td.mc_buf[0].is_null());

        // Subsequent allocation on the same decoder state must succeed cleanly.
        err.error_code = AOM_CODEC_OK;
        let caught_ok = unsafe {
            crate::jump::scope(err.jmp.as_mut_ptr().cast(), || {
                err.setjmp = 1;
                let mut env =
                    super::env::FrameEnv::new(&raw mut *pbi, pkt.as_ptr(), pkt.as_ptr().add(4));
                env.alloc_mc_for_test(64, 0);
                err.setjmp = 0;
            })
        };
        err.setjmp = 0;
        assert!(caught_ok.is_some());
        assert_eq!(pbi.td.mc_buf_size, 64);
        assert!(!pbi.td.mc_buf[0].is_null() && !pbi.td.mc_buf[1].is_null());
        unsafe { super::av1_free_mc_tmp_buf(&raw mut pbi.td) };
        assert_eq!(pbi.td.mc_buf_size, 0);
    }

    #[test]
    fn frame_env_run_workers_multi_worker_miri_clean() {
        use super::core::{FrameCmd, FrameOps};
        use crate::platform::{sync_op, SyncOp};

        #[cfg(miri)]
        struct MiriWorkerGuard(super::AVxWorkerInterface);
        #[cfg(miri)]
        impl Drop for MiriWorkerGuard {
            fn drop(&mut self) {
                unsafe { crate::aom_util::aom_thread::aom_set_worker_interface(&raw const self.0) };
            }
        }
        #[cfg(miri)]
        let _miri_guard = {
            struct SendWorker(*mut super::AVxWorker);
            unsafe impl Send for SendWorker {}
            unsafe extern "C-unwind" fn init(w: *mut super::AVxWorker) {
                (*w).impl_ = ::core::ptr::null_mut();
                (*w).status_ = 0;
                (*w).had_error = 0;
            }
            unsafe extern "C-unwind" fn reset(w: *mut super::AVxWorker) -> i32 {
                (*w).status_ = 1;
                1
            }
            unsafe extern "C-unwind" fn execute(w: *mut super::AVxWorker) {
                if let Some(h) = (*w).hook {
                    (*w).had_error |= i32::from(h((*w).data1, (*w).data2) == 0);
                }
            }
            unsafe extern "C-unwind" fn launch(w: *mut super::AVxWorker) {
                let sw = SendWorker(w);
                let h = ::std::thread::spawn(move || {
                    let sw = sw;
                    execute(sw.0);
                });
                (*w).impl_ = Box::into_raw(Box::new(h)).cast();
            }
            unsafe extern "C-unwind" fn sync(w: *mut super::AVxWorker) -> i32 {
                let p = (*w).impl_;
                if !p.is_null() {
                    (*w).impl_ = ::core::ptr::null_mut();
                    let h = Box::from_raw(p.cast::<::std::thread::JoinHandle<()>>());
                    h.join().expect("worker join");
                }
                i32::from((*w).had_error == 0)
            }
            unsafe extern "C-unwind" fn end(w: *mut super::AVxWorker) {
                let _ = sync(w);
            }
            let saved = unsafe { *super::aom_get_worker_interface() };
            let custom = super::AVxWorkerInterface {
                init: Some(init),
                reset: Some(reset),
                sync: Some(sync),
                launch: Some(launch),
                execute: Some(execute),
                end: Some(end),
            };
            assert_ne!(
                unsafe { crate::aom_util::aom_thread::aom_set_worker_interface(&raw const custom) },
                0
            );
            MiriWorkerGuard(saved)
        };

        let mut pbi: Box<super::AV1Decoder> = box_zeroed();
        let mut seq: Box<SequenceHeader> = box_zeroed();
        let mut err: Box<aom_internal_error_info> = box_zeroed();
        seq.sb_size = BLOCK_64X64 as BLOCK_SIZE;
        seq.mib_size = 16;
        seq.mib_size_log2 = 4;
        seq.bit_depth = AOM_BITS_8;
        pbi.common.seq_params = &raw mut *seq;
        pbi.common.error = &raw mut *err;
        pbi.common.mi_params.mi_rows = 16;
        pbi.common.mi_params.mi_cols = 32;
        pbi.common.tiles.cols = 2;
        pbi.common.tiles.rows = 1;
        pbi.common.tiles.row_start_sb[1] = 1;
        pbi.common.tiles.col_start_sb[1] = 1;
        pbi.common.tiles.col_start_sb[2] = 2;
        pbi.max_threads = 2;
        pbi.num_workers = 2;
        pbi.allocated_tiles = 2;

        let mut workers: [super::AVxWorker; 2] = unsafe { ::core::mem::zeroed() };
        let mut wdata: [super::DecWorkerData; 2] = unsafe { ::core::mem::zeroed() };
        let mut tds: [Box<super::ThreadData>; 2] = [box_zeroed(), box_zeroed()];
        let tdata: [Box<super::TileDataDec>; 2] = [box_zeroed(), box_zeroed()];
        let mut tdata_arr = [*tdata[0], *tdata[1]];
        let mut jobs: [super::TileJobsDec; 2] = unsafe { ::core::mem::zeroed() };
        let mut job_mutex: super::pthread_mutex_t = unsafe { ::core::mem::zeroed() };
        let mut row_mt_mutex: super::pthread_mutex_t = unsafe { ::core::mem::zeroed() };
        let mut row_mt_cond: super::pthread_cond_t = unsafe { ::core::mem::zeroed() };
        unsafe {
            sync_op(SyncOp::MutexInit(&raw mut job_mutex, ::core::ptr::null()));
            sync_op(SyncOp::MutexInit(
                &raw mut row_mt_mutex,
                ::core::ptr::null(),
            ));
            sync_op(SyncOp::CondInit(&raw mut row_mt_cond, ::core::ptr::null()));
        }

        let pkt = [0u8; 8];
        for i in 0..2 {
            wdata[i].td = &raw mut *tds[i];
            tdata_arr[i].tile_info.tile_row = 0;
            tdata_arr[i].tile_info.tile_col = i as i32;
            pbi.tile_buffers[0][i] = super::TileBufferDec {
                data: pkt.as_ptr(),
                size: 0,
            };
            jobs[i].tile_data = unsafe { tdata_arr.as_mut_ptr().add(i) };
            jobs[i].tile_buffer = &raw mut pbi.tile_buffers[0][i];
        }
        pbi.tile_workers = workers.as_mut_ptr();
        pbi.thread_data = wdata.as_mut_ptr();
        pbi.tile_data = tdata_arr.as_mut_ptr();
        pbi.tile_mt_info.job_mutex = &raw mut job_mutex;
        pbi.tile_mt_info.job_queue = jobs.as_mut_ptr();
        pbi.tile_mt_info.jobs_enqueued = 0;
        pbi.tile_mt_info.jobs_dequeued = 0;
        pbi.row_mt_mutex_ = &raw mut row_mt_mutex;
        pbi.row_mt_cond_ = &raw mut row_mt_cond;
        pbi.frame_row_mt_info.mi_rows_to_decode = 0;
        pbi.frame_row_mt_info.row_mt_exit = 1;

        let wi = unsafe { &*super::aom_get_worker_interface() };
        for i in 0..2 {
            unsafe {
                let w = pbi.tile_workers.add(i);
                (wi.init.unwrap())(w);
                assert_ne!((wi.reset.unwrap())(w), 0);
            }
        }

        let mut env = unsafe {
            super::env::FrameEnv::new(&raw mut *pbi, pkt.as_ptr(), pkt.as_ptr().add(pkt.len()))
        };
        // Tile-MT multi-worker launch + sync: concurrent workers read `pbi` and lock `job_mutex`.
        env.exec(FrameCmd::RunWorkers {
            row_mt: false,
            num_workers: 2,
        });
        assert_eq!(pbi.dcb.corrupted, 0);

        // Row-MT multi-worker launch + sync: concurrent workers lock `row_mt_mutex_` and read `frame_row_mt_info`.
        env.exec(FrameCmd::RunWorkers {
            row_mt: true,
            num_workers: 2,
        });
        assert_eq!(pbi.dcb.corrupted, 0);

        for i in 0..2 {
            unsafe { (wi.end.unwrap())(pbi.tile_workers.add(i)) };
        }
        unsafe {
            sync_op(SyncOp::CondDestroy(&raw mut row_mt_cond));
            sync_op(SyncOp::MutexDestroy(&raw mut row_mt_mutex));
            sync_op(SyncOp::MutexDestroy(&raw mut job_mutex));
        }
        let _ = tdata;
    }

    #[test]
    #[should_panic]
    fn header_env_rejects_null_ref_on_valid_ref_img_fmt() {
        use super::core::{HeaderOps, HeaderQuery};
        let mut pbi: Box<super::AV1Decoder> = box_zeroed();
        let mut seq: Box<SequenceHeader> = box_zeroed();
        pbi.common.seq_params = &raw mut *seq;
        let mut rb: aom_read_bit_buffer = unsafe { ::core::mem::zeroed() };
        let mut env = unsafe { super::env::HeaderEnv::new(&raw mut *pbi, &raw mut rb) };
        let _ = env.query(HeaderQuery::ValidRefFrameImgFmt(
            LAST_FRAME as MV_REFERENCE_FRAME,
        ));
    }

    #[test]
    #[should_panic]
    fn header_env_rejects_null_ref_on_setup_scale_factors() {
        use super::core::{HeaderCmd, HeaderOps};
        let mut pbi: Box<super::AV1Decoder> = box_zeroed();
        let mut seq: Box<SequenceHeader> = box_zeroed();
        pbi.common.seq_params = &raw mut *seq;
        let mut rb: aom_read_bit_buffer = unsafe { ::core::mem::zeroed() };
        let mut env = unsafe { super::env::HeaderEnv::new(&raw mut *pbi, &raw mut rb) };
        env.exec(HeaderCmd::SetupScaleFactors(
            LAST_FRAME as MV_REFERENCE_FRAME,
            64,
            64,
        ));
    }

    #[test]
    #[should_panic]
    fn header_env_rejects_null_cur_frame_on_copy_seg_to_cur() {
        use super::core::{HeaderCmd, HeaderOps};
        let mut pbi: Box<super::AV1Decoder> = box_zeroed();
        let mut rb: aom_read_bit_buffer = unsafe { ::core::mem::zeroed() };
        let mut env = unsafe { super::env::HeaderEnv::new(&raw mut *pbi, &raw mut rb) };
        env.exec(HeaderCmd::CopySegToCur);
    }

    #[test]
    #[should_panic]
    fn frame_env_rejects_null_cur_buf_on_neutral_grey_chroma() {
        use super::core::{FrameCmd, FrameOps};
        let mut pbi: Box<super::AV1Decoder> = box_zeroed();
        let mut seq: Box<SequenceHeader> = box_zeroed();
        pbi.common.seq_params = &raw mut *seq;
        let pkt = [0u8; 4];
        let mut env =
            unsafe { super::env::FrameEnv::new(&raw mut *pbi, pkt.as_ptr(), pkt.as_ptr().add(4)) };
        env.exec(FrameCmd::NeutralGreyChroma);
    }

    #[test]
    #[should_panic]
    fn frame_env_rejects_null_cur_frame_on_copy_fc_to_cur() {
        use super::core::{FrameCmd, FrameOps};
        let mut pbi: Box<super::AV1Decoder> = box_zeroed();
        let pkt = [0u8; 4];
        let mut env =
            unsafe { super::env::FrameEnv::new(&raw mut *pbi, pkt.as_ptr(), pkt.as_ptr().add(4)) };
        env.exec(FrameCmd::CopyFrameContextToCur);
    }

    #[test]
    #[should_panic]
    fn pred_env_rejects_extend_mc_border_before_prep() {
        use super::core::{PredCmd, PredOps};
        let cm: Box<AV1_COMMON> = box_zeroed();
        let mut dcb: Box<super::DecoderCodingBlock> = box_zeroed();
        let mut env = unsafe { super::env::PredEnv::new(&raw const *cm, &raw mut *dcb) };
        env.exec(PredCmd::ExtendMcBorder {
            ref_0: 0,
            b_w: 8,
            b_h: 8,
            x0: 0,
            y0: 0,
            left: 0,
            copy: 8,
            right: 0,
            row_off: 0,
        });
    }

    #[test]
    #[should_panic]
    fn pred_env_rejects_obmc_finish_before_setup() {
        use super::core::{PredCmd, PredOps};
        let cm: Box<AV1_COMMON> = box_zeroed();
        let mut dcb: Box<super::DecoderCodingBlock> = box_zeroed();
        let mut env = unsafe { super::env::PredEnv::new(&raw const *cm, &raw mut *dcb) };
        env.exec(PredCmd::ObmcFinish(BLOCK_8X8 as BLOCK_SIZE, 3));
    }

    #[test]
    #[should_panic]
    fn pred_env_rejects_null_ref_on_setup_pre_planes() {
        use super::core::{PredCmd, PredOps};
        let cm: Box<AV1_COMMON> = box_zeroed();
        let mut dcb: Box<super::DecoderCodingBlock> = box_zeroed();
        let mut env = unsafe { super::env::PredEnv::new(&raw const *cm, &raw mut *dcb) };
        env.exec(PredCmd::SetupPrePlanes(
            0,
            LAST_FRAME as MV_REFERENCE_FRAME,
            0,
            0,
            3,
        ));
    }

    #[test]
    #[should_panic]
    fn tile_env_rejects_oob_read_one_lr_unit() {
        use super::core::{TileCmd, TileOps};
        let mut pbi: Box<super::AV1Decoder> = box_zeroed();
        let mut seq: Box<SequenceHeader> = box_zeroed();
        pbi.common.seq_params = &raw mut *seq;
        let mut td: Box<super::ThreadData> = box_zeroed();
        let mut env = unsafe {
            super::env::TileEnv::new(
                &raw mut *pbi,
                &raw mut *td,
                ::core::ptr::null_mut(),
                ::core::ptr::null(),
            )
        };
        env.exec(TileCmd::ReadOneLrUnit(0, 0, 0));
    }

    #[test]
    #[should_panic]
    fn tile_env_rejects_null_txfm_context_on_query() {
        use super::core::{TileOps, TileQuery};
        let mut pbi: Box<super::AV1Decoder> = box_zeroed();
        let mut seq: Box<SequenceHeader> = box_zeroed();
        pbi.common.seq_params = &raw mut *seq;
        let mut td: Box<super::ThreadData> = box_zeroed();
        let mut env = unsafe {
            super::env::TileEnv::new(
                &raw mut *pbi,
                &raw mut *td,
                ::core::ptr::null_mut(),
                ::core::ptr::null(),
            )
        };
        let _ = env.query(TileQuery::TxfmPartitionContext(
            0,
            0,
            BLOCK_8X8 as BLOCK_SIZE,
            TX_8X8 as TX_SIZE,
        ));
    }

    #[test]
    #[should_panic]
    fn tile_env_rejects_null_bit_reader_on_overflow_query() {
        use super::core::{TileOps, TileQuery};
        let mut pbi: Box<super::AV1Decoder> = box_zeroed();
        let mut seq: Box<SequenceHeader> = box_zeroed();
        pbi.common.seq_params = &raw mut *seq;
        let mut td: Box<super::ThreadData> = box_zeroed();
        let mut env = unsafe {
            super::env::TileEnv::new(
                &raw mut *pbi,
                &raw mut *td,
                ::core::ptr::null_mut(),
                ::core::ptr::null(),
            )
        };
        let _ = env.query(TileQuery::ReaderHasOverflowed);
    }

    #[test]
    #[should_panic]
    fn tile_env_rejects_negative_coords_on_setup_block() {
        use super::core::{TileCmd, TileOps};
        let mut pbi: Box<super::AV1Decoder> = box_zeroed();
        let mut seq: Box<SequenceHeader> = box_zeroed();
        pbi.common.seq_params = &raw mut *seq;
        let mut td: Box<super::ThreadData> = box_zeroed();
        let mut env = unsafe {
            super::env::TileEnv::new(
                &raw mut *pbi,
                &raw mut *td,
                ::core::ptr::null_mut(),
                ::core::ptr::null(),
            )
        };
        env.exec(TileCmd::SetupBlock {
            parse: true,
            bsize: BLOCK_8X8 as BLOCK_SIZE,
            mi_row: -1,
            mi_col: 0,
            bw: 2,
            bh: 2,
            x_mis: 2,
            y_mis: 2,
        });
    }

    #[test]
    #[should_panic(expected = "GetPartition coords out of bounds")]
    fn tile_env_rejects_oob_get_partition() {
        use super::core::{TileOps, TileQuery};
        let mut pbi: Box<super::AV1Decoder> = box_zeroed();
        let mut seq: Box<SequenceHeader> = box_zeroed();
        pbi.common.seq_params = &raw mut *seq;
        pbi.common.mi_params.mi_rows = 4;
        pbi.common.mi_params.mi_cols = 4;
        let mut td: Box<super::ThreadData> = box_zeroed();
        let mut env = unsafe {
            super::env::TileEnv::new(
                &raw mut *pbi,
                &raw mut *td,
                ::core::ptr::null_mut(),
                ::core::ptr::null(),
            )
        };
        let _ = env.query(TileQuery::GetPartition(4, 0, BLOCK_8X8 as BLOCK_SIZE));
    }

    #[test]
    #[should_panic(expected = "InvTxBlock bounds or state invalid")]
    fn tile_env_rejects_null_dst_on_inv_tx_block() {
        use super::core::{TileCmd, TileOps};
        let mut pbi: Box<super::AV1Decoder> = box_zeroed();
        let mut seq: Box<SequenceHeader> = box_zeroed();
        pbi.common.seq_params = &raw mut *seq;
        pbi.common.mi_params.mi_stride = 4;
        pbi.common.mi_params.mi_grid_size = 16;
        let mut td: Box<super::ThreadData> = box_zeroed();
        let mut ttm = [0u8; 16];
        td.dcb.xd.plane[0].dst.buf = ::core::ptr::null_mut();
        td.dcb.xd.plane[0].dst.stride = 8;
        td.dcb.xd.plane[0].width = 8;
        td.dcb.xd.plane[0].height = 8;
        td.dcb.xd.tx_type_map = ttm.as_mut_ptr();
        td.dcb.xd.tx_type_map_stride = 4;
        let mut env = unsafe {
            super::env::TileEnv::new(
                &raw mut *pbi,
                &raw mut *td,
                ::core::ptr::null_mut(),
                ::core::ptr::null(),
            )
        };
        env.exec(TileCmd::SetCbBuffer(false, 1, 0));
        env.exec(TileCmd::InvTxBlock(0, 0, 0, TX_4X4 as TX_SIZE));
    }

    #[test]
    #[should_panic(expected = "GetPartition index exceeds mi_grid_size")]
    fn tile_env_rejects_get_partition_exceeding_mi_grid_size() {
        use super::core::{TileOps, TileQuery};
        let mut pbi: Box<super::AV1Decoder> = box_zeroed();
        let mut seq: Box<SequenceHeader> = box_zeroed();
        pbi.common.seq_params = &raw mut *seq;
        let mut mbmi: MB_MODE_INFO = unsafe { ::core::mem::zeroed() };
        let mut grid = [&raw mut mbmi; 4];
        pbi.common.mi_params.mi_rows = 4;
        pbi.common.mi_params.mi_cols = 4;
        pbi.common.mi_params.mi_stride = 4;
        pbi.common.mi_params.mi_grid_size = 4;
        pbi.common.mi_params.mi_grid_base = grid.as_mut_ptr();
        let mut td: Box<super::ThreadData> = box_zeroed();
        let mut env = unsafe {
            super::env::TileEnv::new(
                &raw mut *pbi,
                &raw mut *td,
                ::core::ptr::null_mut(),
                ::core::ptr::null(),
            )
        };
        // Row 2, col 0 is < mi_rows/mi_cols, but 2*4 + 0 = 8 >= mi_grid_size (4).
        let _ = env.query(TileQuery::GetPartition(2, 0, BLOCK_8X8 as BLOCK_SIZE));
    }

    #[test]
    #[should_panic(expected = "TileMtQueue enqueue out of bounds")]
    fn frame_env_rejects_tile_mt_queue_window_exceeding_capacity() {
        use super::core::{AllocOp, FrameOps, TileDecodeWindow};
        let mut pbi: Box<super::AV1Decoder> = box_zeroed();
        let mut seq: Box<SequenceHeader> = box_zeroed();
        pbi.common.seq_params = &raw mut *seq;
        let mut jq: [super::TileJobsDec; 1] = [unsafe { ::core::mem::zeroed() }; 1];
        let mut tiles: [super::TileDataDec; 4] = [unsafe { ::core::mem::zeroed() }; 4];
        pbi.allocated_tiles = 4;
        pbi.tile_data = tiles.as_mut_ptr();
        pbi.tile_mt_info.alloc_tile_rows = 1;
        pbi.tile_mt_info.alloc_tile_cols = 1;
        pbi.tile_mt_info.job_queue = jq.as_mut_ptr();
        let pkt = [0u8; 4];
        let mut env =
            unsafe { super::env::FrameEnv::new(&raw mut *pbi, pkt.as_ptr(), pkt.as_ptr().add(4)) };
        env.alloc(AllocOp::TileMtQueue {
            tile_cols: 1,
            tile_rows: 1,
            win: TileDecodeWindow {
                tile_rows_start: 0,
                tile_rows_end: 2,
                tile_cols_start: 0,
                tile_cols_end: 1,
                inv_col_order: false,
                inv_row_order: false,
                allow_update_cdf: 0,
            },
            start_tile: 0,
            end_tile: 3,
        });
    }

    #[test]
    #[should_panic(expected = "RowMtFrameInit max_sb_rows exceeds allocated_sb_rows")]
    fn frame_env_rejects_row_mt_frame_init_exceeding_allocated_sb_rows() {
        use super::core::{AllocOp, FrameOps, TileDecodeWindow};
        let mut pbi: Box<super::AV1Decoder> = box_zeroed();
        let mut seq: Box<SequenceHeader> = box_zeroed();
        seq.mib_size_log2 = 4;
        pbi.common.seq_params = &raw mut *seq;
        pbi.common.tiles.cols = 1;
        let mut cur_sb = [0i32; 2];
        let mut tile: super::TileDataDec = unsafe { ::core::mem::zeroed() };
        tile.dec_row_mt_sync.cur_sb_col = cur_sb.as_mut_ptr();
        tile.dec_row_mt_sync.allocated_sb_rows = 2;
        pbi.allocated_tiles = 1;
        pbi.tile_data = &raw mut tile;
        let pkt = [0u8; 4];
        let mut env =
            unsafe { super::env::FrameEnv::new(&raw mut *pbi, pkt.as_ptr(), pkt.as_ptr().add(4)) };
        env.alloc(AllocOp::RowMtFrameInit {
            win: TileDecodeWindow {
                tile_rows_start: 0,
                tile_rows_end: 1,
                tile_cols_start: 0,
                tile_cols_end: 1,
                inv_col_order: false,
                inv_row_order: false,
                allow_update_cdf: 0,
            },
            start_tile: 0,
            end_tile: 0,
            max_sb_rows: 4,
        });
    }

    #[test]
    #[should_panic(
        expected = "PartitionPlaneContext out of bounds or null above_partition_context"
    )]
    fn tile_env_rejects_oob_partition_plane_context() {
        use super::core::{TileOps, TileQuery};
        let mut pbi: Box<super::AV1Decoder> = box_zeroed();
        let mut seq: Box<SequenceHeader> = box_zeroed();
        pbi.common.seq_params = &raw mut *seq;
        pbi.common.above_contexts.num_mi_cols = 4;
        let mut above_part = [0 as PARTITION_CONTEXT; 4];
        let mut td: Box<super::ThreadData> = box_zeroed();
        td.dcb.xd.above_partition_context = above_part.as_mut_ptr();
        let mut env = unsafe {
            super::env::TileEnv::new(
                &raw mut *pbi,
                &raw mut *td,
                ::core::ptr::null_mut(),
                ::core::ptr::null(),
            )
        };
        let _ = env.query(TileQuery::PartitionPlaneContext(
            0,
            4,
            BLOCK_8X8 as BLOCK_SIZE,
        ));
    }

    #[test]
    #[should_panic(expected = "UpdateExtPartitionContext out of bounds or null context")]
    fn tile_env_rejects_oob_update_ext_partition_context() {
        use super::core::{TileCmd, TileOps};
        let mut pbi: Box<super::AV1Decoder> = box_zeroed();
        let mut seq: Box<SequenceHeader> = box_zeroed();
        pbi.common.seq_params = &raw mut *seq;
        pbi.common.above_contexts.num_mi_cols = 4;
        let mut above_part = [0 as PARTITION_CONTEXT; 4];
        let mut td: Box<super::ThreadData> = box_zeroed();
        td.dcb.xd.above_partition_context = above_part.as_mut_ptr();
        let mut env = unsafe {
            super::env::TileEnv::new(
                &raw mut *pbi,
                &raw mut *td,
                ::core::ptr::null_mut(),
                ::core::ptr::null(),
            )
        };
        env.exec(TileCmd::UpdateExtPartitionContext(
            0,
            3,
            BLOCK_8X8 as BLOCK_SIZE,
            BLOCK_8X8 as BLOCK_SIZE,
            PARTITION_NONE as PARTITION_TYPE,
        ));
    }

    #[test]
    #[should_panic(expected = "SetTxfmCtxs out of bounds or null txfm context")]
    fn tile_env_rejects_oob_set_txfm_ctxs() {
        use super::core::{TileCmd, TileOps};
        let mut pbi: Box<super::AV1Decoder> = box_zeroed();
        let mut seq: Box<SequenceHeader> = box_zeroed();
        pbi.common.seq_params = &raw mut *seq;
        pbi.common.above_contexts.num_mi_cols = 4;
        let mut above_txfm = [0u8; 4];
        let mut td: Box<super::ThreadData> = box_zeroed();
        td.dcb.xd.mi_col = 3;
        td.dcb.xd.above_txfm_context = above_txfm.as_mut_ptr();
        td.dcb.xd.left_txfm_context = td.dcb.xd.left_txfm_context_buffer.as_mut_ptr();
        let mut env = unsafe {
            super::env::TileEnv::new(
                &raw mut *pbi,
                &raw mut *td,
                ::core::ptr::null_mut(),
                ::core::ptr::null(),
            )
        };
        env.exec(TileCmd::SetTxfmCtxs(TX_8X8 as TX_SIZE, 2, 2, 0));
    }

    #[test]
    #[should_panic(expected = "ReadCoeffsTxb before SetCbBuffer or invalid args")]
    fn tile_env_rejects_read_coeffs_txb_before_set_cb_buffer() {
        use super::core::{TileCmd, TileOps};
        let mut pbi: Box<super::AV1Decoder> = box_zeroed();
        let mut seq: Box<SequenceHeader> = box_zeroed();
        pbi.common.seq_params = &raw mut *seq;
        let mut td: Box<super::ThreadData> = box_zeroed();
        let mut env = unsafe {
            super::env::TileEnv::new(
                &raw mut *pbi,
                &raw mut *td,
                ::core::ptr::null_mut(),
                ::core::ptr::null(),
            )
        };
        env.exec(TileCmd::ReadCoeffsTxb(0, 0, 0, TX_4X4 as TX_SIZE));
    }

    #[test]
    #[should_panic(expected = "VisitPalette called before SetCbBuffer")]
    fn tile_env_rejects_visit_palette_before_set_cb_buffer() {
        use super::core::{TileCmd, TileOps};
        let mut pbi: Box<super::AV1Decoder> = box_zeroed();
        let mut seq: Box<SequenceHeader> = box_zeroed();
        pbi.common.seq_params = &raw mut *seq;
        let mut td: Box<super::ThreadData> = box_zeroed();
        let mut env = unsafe {
            super::env::TileEnv::new(
                &raw mut *pbi,
                &raw mut *td,
                ::core::ptr::null_mut(),
                ::core::ptr::null(),
            )
        };
        env.exec(TileCmd::VisitPalette(false));
    }

    #[test]
    #[should_panic(expected = "InvTxBlock bounds or state invalid")]
    fn tile_env_rejects_oob_inv_tx_block_after_set_cb_buffer() {
        use super::core::{TileCmd, TileOps};
        let mut pbi: Box<super::AV1Decoder> = box_zeroed();
        let mut seq: Box<SequenceHeader> = box_zeroed();
        pbi.common.seq_params = &raw mut *seq;
        pbi.common.mi_params.mi_stride = 4;
        pbi.common.mi_params.mi_grid_size = 16;
        let mut td: Box<super::ThreadData> = box_zeroed();
        let mut dst = [0u8; 64];
        let mut ttm = [0u8; 16];
        td.dcb.xd.plane[0].dst.buf = dst.as_mut_ptr();
        td.dcb.xd.plane[0].dst.stride = 8;
        td.dcb.xd.plane[0].width = 4;
        td.dcb.xd.plane[0].height = 4;
        td.dcb.xd.tx_type_map = ttm.as_mut_ptr();
        td.dcb.xd.tx_type_map_stride = 4;
        let mut env = unsafe {
            super::env::TileEnv::new(
                &raw mut *pbi,
                &raw mut *td,
                ::core::ptr::null_mut(),
                ::core::ptr::null(),
            )
        };
        env.exec(TileCmd::SetCbBuffer(false, 1, 0));
        // TX_8X8 (8px) exceeds plane[0].width (4px).
        env.exec(TileCmd::InvTxBlock(0, 0, 0, TX_8X8 as TX_SIZE));
    }

    #[test]
    #[should_panic(expected = "PrepSub8x8 mi offset out of bounds")]
    fn pred_env_rejects_oob_prep_sub8x8() {
        use super::core::{PredCmd, PredOps};
        let mut cm: Box<AV1_COMMON> = box_zeroed();
        cm.mi_params.mi_rows = 4;
        cm.mi_params.mi_cols = 4;
        cm.mi_params.mi_stride = 4;
        cm.mi_params.mi_grid_size = 16;
        let mut dcb: Box<super::DecoderCodingBlock> = box_zeroed();
        let mut mbmi: MB_MODE_INFO = unsafe { ::core::mem::zeroed() };
        let mut mi_slot: *mut MB_MODE_INFO = &raw mut mbmi;
        dcb.xd.mi = &raw mut mi_slot;
        dcb.xd.mi_row = 0;
        dcb.xd.mi_col = 0;
        let mut env = unsafe { super::env::PredEnv::new(&raw const *cm, &raw mut *dcb) };
        let mut mv = MV { row: 0, col: 0 };
        // row = -1 from mi_row = 0 is out of bounds of mi_grid.
        env.exec(PredCmd::PrepSub8x8 {
            plane: 1,
            row: -1,
            col: 0,
            b4_w: 4,
            b4_h: 4,
            pre_x: 0,
            pre_y: 0,
            use_intrabc: 0,
            out_mv: &mut mv,
        });
    }

    #[test]
    #[should_panic(expected = "PredEnv null xd.cur_buf")]
    fn pred_env_rejects_null_cur_buf_on_prep8x8plus() {
        use super::core::{PredCmd, PredOps};
        let mut cm: Box<AV1_COMMON> = box_zeroed();
        let mut seq: Box<SequenceHeader> = box_zeroed();
        cm.seq_params = &raw mut *seq;
        let mut dcb: Box<super::DecoderCodingBlock> = box_zeroed();
        dcb.xd.block_ref_scale_factors[0] = &raw const cm.sf_identity;
        let mi: MB_MODE_INFO = unsafe { ::core::mem::zeroed() };
        let mut env = unsafe { super::env::PredEnv::new(&raw const *cm, &raw mut *dcb) };
        let mut mv = MV { row: 0, col: 0 };
        env.exec(PredCmd::Prep8x8Plus {
            plane: 0,
            mi: &mi,
            ref_idx: 0,
            is_compound: 0,
            is_intrabc: 0,
            build_for_obmc: 1,
            bw: 8,
            bh: 8,
            pre_x: 0,
            pre_y: 0,
            out_mv: &mut mv,
        });
    }

    #[test]
    #[should_panic(expected = "RunMakeInterPred ref_frame_buf src bounds invalid")]
    fn pred_env_rejects_oob_run_make_inter_pred_unextended_src() {
        use super::core::{PredCmd, PredOps};
        let mut cm: Box<AV1_COMMON> = box_zeroed();
        let mut seq: Box<SequenceHeader> = box_zeroed();
        let mut cf: Box<RefCntBuffer> = box_zeroed();
        cm.seq_params = &raw mut *seq;
        cm.cur_frame = &raw mut *cf;
        let mut cur_buf: YV12_BUFFER_CONFIG = unsafe { ::core::mem::zeroed() };
        let mut dcb: Box<super::DecoderCodingBlock> = box_zeroed();
        dcb.xd.cur_buf = &raw mut cur_buf;
        let mut dst = [0u8; 64];
        let mut src = [0u8; 64];
        dcb.xd.plane[0].dst.buf = dst.as_mut_ptr();
        dcb.xd.plane[0].dst.stride = 8;
        dcb.xd.plane[0].dst.width = 8;
        dcb.xd.plane[0].dst.height = 8;
        dcb.xd.plane[0].width = 8;
        dcb.xd.plane[0].height = 8;
        dcb.xd.plane[0].pre[0].buf0 = src.as_mut_ptr();
        dcb.xd.plane[0].pre[0].buf = src.as_mut_ptr();
        dcb.xd.plane[0].pre[0].width = 8;
        dcb.xd.plane[0].pre[0].height = 8;
        dcb.xd.plane[0].pre[0].stride = 8;
        dcb.xd.block_ref_scale_factors[0] = &raw const cm.sf_identity;
        let mi: MB_MODE_INFO = unsafe { ::core::mem::zeroed() };
        let mut env = unsafe { super::env::PredEnv::new(&raw const *cm, &raw mut *dcb) };
        let mut mv = MV { row: 0, col: 0 };
        env.exec(PredCmd::Prep8x8Plus {
            plane: 0,
            mi: &mi,
            ref_idx: 0,
            is_compound: 0,
            is_intrabc: 0,
            build_for_obmc: 1,
            bw: 8,
            bh: 8,
            pre_x: 0,
            pre_y: 0,
            out_mv: &mut mv,
        });
        let mut sp: SubpelParams = unsafe { ::core::mem::zeroed() };
        sp.xs = SCALE_SUBPEL_SHIFTS;
        sp.ys = SCALE_SUBPEL_SHIFTS;
        env.exec(PredCmd::RunMakeInterPred {
            plane: 0,
            dst_xy: (0, 0),
            ref_0: 0,
            extended: false,
            block_x0: 100,
            block_y0: 0,
            b_w: 8,
            pad_off: 0,
            subpel: &mut sp,
        });
    }

    #[test]
    #[should_panic(expected = "RunMakeInterPred extended mc_buf bounds invalid")]
    fn pred_env_rejects_run_make_inter_pred_extended_without_extend_border() {
        use super::core::{PredCmd, PredOps};
        let mut cm: Box<AV1_COMMON> = box_zeroed();
        let mut seq: Box<SequenceHeader> = box_zeroed();
        let mut cf: Box<RefCntBuffer> = box_zeroed();
        cm.seq_params = &raw mut *seq;
        cm.cur_frame = &raw mut *cf;
        let mut cur_buf: YV12_BUFFER_CONFIG = unsafe { ::core::mem::zeroed() };
        let mut dcb: Box<super::DecoderCodingBlock> = box_zeroed();
        dcb.xd.cur_buf = &raw mut cur_buf;
        let mut dst = [0u8; 64];
        let mut src = [0u8; 64];
        dcb.xd.plane[0].dst.buf = dst.as_mut_ptr();
        dcb.xd.plane[0].dst.stride = 8;
        dcb.xd.plane[0].width = 8;
        dcb.xd.plane[0].height = 8;
        dcb.xd.plane[0].pre[0].buf0 = src.as_mut_ptr();
        dcb.xd.plane[0].pre[0].width = 8;
        dcb.xd.plane[0].pre[0].height = 8;
        dcb.xd.plane[0].pre[0].stride = 8;
        dcb.xd.block_ref_scale_factors[0] = &raw const cm.sf_identity;
        let mi: MB_MODE_INFO = unsafe { ::core::mem::zeroed() };
        let mut env = unsafe { super::env::PredEnv::new(&raw const *cm, &raw mut *dcb) };
        let mut mv = MV { row: 0, col: 0 };
        env.exec(PredCmd::Prep8x8Plus {
            plane: 0,
            mi: &mi,
            ref_idx: 0,
            is_compound: 0,
            is_intrabc: 0,
            build_for_obmc: 1,
            bw: 8,
            bh: 8,
            pre_x: 0,
            pre_y: 0,
            out_mv: &mut mv,
        });
        let mut sp: SubpelParams = unsafe { ::core::mem::zeroed() };
        sp.xs = SCALE_SUBPEL_SHIFTS;
        sp.ys = SCALE_SUBPEL_SHIFTS;
        env.exec(PredCmd::RunMakeInterPred {
            plane: 0,
            dst_xy: (0, 0),
            ref_0: 0,
            extended: true,
            block_x0: 0,
            block_y0: 0,
            b_w: 8,
            pad_off: 0,
            subpel: &mut sp,
        });
    }

    #[test]
    #[should_panic(expected = "RunMakeInterPred dst bounds invalid")]
    fn pred_env_rejects_oob_run_make_inter_pred_dst() {
        use super::core::{PredCmd, PredOps};
        let mut cm: Box<AV1_COMMON> = box_zeroed();
        let mut seq: Box<SequenceHeader> = box_zeroed();
        let mut cf: Box<RefCntBuffer> = box_zeroed();
        cm.seq_params = &raw mut *seq;
        cm.cur_frame = &raw mut *cf;
        let mut cur_buf: YV12_BUFFER_CONFIG = unsafe { ::core::mem::zeroed() };
        let mut dcb: Box<super::DecoderCodingBlock> = box_zeroed();
        dcb.xd.cur_buf = &raw mut cur_buf;
        let mut dst = [0u8; 64];
        let mut src = [0u8; 64];
        dcb.xd.plane[0].dst.buf = dst.as_mut_ptr();
        dcb.xd.plane[0].dst.stride = 8;
        dcb.xd.plane[0].width = 8;
        dcb.xd.plane[0].height = 8;
        dcb.xd.plane[0].pre[0].buf0 = src.as_mut_ptr();
        dcb.xd.plane[0].pre[0].width = 8;
        dcb.xd.plane[0].pre[0].height = 8;
        dcb.xd.plane[0].pre[0].stride = 8;
        dcb.xd.block_ref_scale_factors[0] = &raw const cm.sf_identity;
        let mi: MB_MODE_INFO = unsafe { ::core::mem::zeroed() };
        let mut env = unsafe { super::env::PredEnv::new(&raw const *cm, &raw mut *dcb) };
        let mut mv = MV { row: 0, col: 0 };
        env.exec(PredCmd::Prep8x8Plus {
            plane: 0,
            mi: &mi,
            ref_idx: 0,
            is_compound: 0,
            is_intrabc: 0,
            build_for_obmc: 1,
            bw: 8,
            bh: 8,
            pre_x: 0,
            pre_y: 0,
            out_mv: &mut mv,
        });
        let mut sp: SubpelParams = unsafe { ::core::mem::zeroed() };
        sp.xs = SCALE_SUBPEL_SHIFTS;
        sp.ys = SCALE_SUBPEL_SHIFTS;
        env.exec(PredCmd::RunMakeInterPred {
            plane: 0,
            dst_xy: (4, 0),
            ref_0: 0,
            extended: false,
            block_x0: 0,
            block_y0: 0,
            b_w: 8,
            pad_off: 0,
            subpel: &mut sp,
        });
    }

    #[test]
    fn tile_env_set_cb_buffer_palette_plane1_offset_is_16384() {
        use super::core::{TileCmd, TileOps};
        let mut pbi: Box<super::AV1Decoder> = box_zeroed();
        let mut seq: Box<SequenceHeader> = box_zeroed();
        pbi.common.seq_params = &raw mut *seq;
        let mut td: Box<super::ThreadData> = box_zeroed();
        let mut env = unsafe {
            super::env::TileEnv::new(
                &raw mut *pbi,
                &raw mut *td,
                ::core::ptr::null_mut(),
                ::core::ptr::null(),
            )
        };
        env.exec(TileCmd::SetCbBuffer(false, 3, 0));
        let p0 = td.dcb.xd.plane[0].color_index_map;
        let p1 = td.dcb.xd.plane[1].color_index_map;
        assert_eq!(p0, td.cb_buffer_base.color_index_map[0].as_mut_ptr());
        assert_eq!(p1, td.cb_buffer_base.color_index_map[1].as_mut_ptr());
        assert_eq!(unsafe { p1.offset_from(p0) }, 16384);
    }

    #[test]
    #[should_panic(expected = "VisitPalette color_index_map bounds invalid")]
    fn tile_env_rejects_visit_palette_exceeding_16384() {
        use super::core::{TileCmd, TileOps};
        let mut pbi: Box<super::AV1Decoder> = box_zeroed();
        let mut seq: Box<SequenceHeader> = box_zeroed();
        pbi.common.seq_params = &raw mut *seq;
        let mut td: Box<super::ThreadData> = box_zeroed();
        let mut mbmi: MB_MODE_INFO = unsafe { ::core::mem::zeroed() };
        mbmi.bsize = BLOCK_64X64 as BLOCK_SIZE;
        mbmi.palette_mode_info.palette_size[0] = 2;
        let mut mi_slot: *mut MB_MODE_INFO = &raw mut mbmi;
        td.dcb.xd.mi = &raw mut mi_slot;
        let mut env = unsafe {
            super::env::TileEnv::new(
                &raw mut *pbi,
                &raw mut *td,
                ::core::ptr::null_mut(),
                ::core::ptr::null(),
            )
        };
        env.exec(TileCmd::SetCbBuffer(false, 3, 0));
        // Set offset so offset + 64*64 (4096) > 16384.
        td.dcb.xd.color_index_map_offset[0] = 12289;
        env.exec(TileCmd::VisitPalette(false));
    }

    #[test]
    #[should_panic(expected = "ResetEntropyContext out of bounds or null entropy context")]
    fn tile_env_rejects_oob_reset_entropy_context() {
        use super::core::{TileCmd, TileOps};
        let mut pbi: Box<super::AV1Decoder> = box_zeroed();
        let mut seq: Box<SequenceHeader> = box_zeroed();
        pbi.common.seq_params = &raw mut *seq;
        pbi.common.above_contexts.num_mi_cols = 4;
        let mut above = [0 as ENTROPY_CONTEXT; 4];
        let mut td: Box<super::ThreadData> = box_zeroed();
        td.dcb.xd.mi_col = 3;
        td.dcb.xd.mi_row = 0;
        td.dcb.xd.plane[0].above_entropy_context = above.as_mut_ptr();
        td.dcb.xd.plane[0].left_entropy_context = td.dcb.xd.left_entropy_context[0].as_mut_ptr();
        let mut env = unsafe {
            super::env::TileEnv::new(
                &raw mut *pbi,
                &raw mut *td,
                ::core::ptr::null_mut(),
                ::core::ptr::null(),
            )
        };
        // BLOCK_8X8 needs 2 MI cols from mi_col = 3 -> end 5 > above_mi_cols (4).
        env.exec(TileCmd::ResetEntropyContext(BLOCK_8X8 as BLOCK_SIZE, 1));
    }

    #[test]
    #[should_panic(expected = "ResetEntropyContext out of bounds or null entropy context")]
    fn tile_env_rejects_null_above_on_reset_entropy_context() {
        use super::core::{TileCmd, TileOps};
        let mut pbi: Box<super::AV1Decoder> = box_zeroed();
        let mut seq: Box<SequenceHeader> = box_zeroed();
        pbi.common.seq_params = &raw mut *seq;
        pbi.common.above_contexts.num_mi_cols = 4;
        let mut td: Box<super::ThreadData> = box_zeroed();
        td.dcb.xd.plane[0].above_entropy_context = ::core::ptr::null_mut();
        td.dcb.xd.plane[0].left_entropy_context = td.dcb.xd.left_entropy_context[0].as_mut_ptr();
        let mut env = unsafe {
            super::env::TileEnv::new(
                &raw mut *pbi,
                &raw mut *td,
                ::core::ptr::null_mut(),
                ::core::ptr::null(),
            )
        };
        env.exec(TileCmd::ResetEntropyContext(BLOCK_4X4 as BLOCK_SIZE, 1));
    }

    #[test]
    #[should_panic(expected = "CflStoreTx dst or cfl buffer bounds invalid")]
    fn tile_env_rejects_oob_cfl_store_tx() {
        use super::core::{TileCmd, TileOps};
        let mut pbi: Box<super::AV1Decoder> = box_zeroed();
        let mut seq: Box<SequenceHeader> = box_zeroed();
        pbi.common.seq_params = &raw mut *seq;
        let mut cur_buf: YV12_BUFFER_CONFIG = unsafe { ::core::mem::zeroed() };
        let mut dst = [0u8; 64];
        let mut td: Box<super::ThreadData> = box_zeroed();
        td.dcb.xd.cur_buf = &raw mut cur_buf;
        td.dcb.xd.plane[0].dst.buf = dst.as_mut_ptr();
        td.dcb.xd.plane[0].dst.stride = 8;
        td.dcb.xd.plane[0].width = 4;
        td.dcb.xd.plane[0].height = 4;
        let mut env = unsafe {
            super::env::TileEnv::new(
                &raw mut *pbi,
                &raw mut *td,
                ::core::ptr::null_mut(),
                ::core::ptr::null(),
            )
        };
        // TX_8X8 (8px) exceeds plane[0].width (4px).
        env.exec(TileCmd::CflStoreTx(
            0,
            0,
            TX_8X8 as TX_SIZE,
            BLOCK_8X8 as BLOCK_SIZE,
        ));
    }

    #[test]
    #[should_panic(expected = "CflStoreTx dst or cfl buffer bounds invalid")]
    fn tile_env_rejects_null_dst_on_cfl_store_tx() {
        use super::core::{TileCmd, TileOps};
        let mut pbi: Box<super::AV1Decoder> = box_zeroed();
        let mut seq: Box<SequenceHeader> = box_zeroed();
        pbi.common.seq_params = &raw mut *seq;
        let mut cur_buf: YV12_BUFFER_CONFIG = unsafe { ::core::mem::zeroed() };
        let mut td: Box<super::ThreadData> = box_zeroed();
        td.dcb.xd.cur_buf = &raw mut cur_buf;
        td.dcb.xd.plane[0].dst.buf = ::core::ptr::null_mut();
        td.dcb.xd.plane[0].dst.stride = 8;
        td.dcb.xd.plane[0].width = 8;
        td.dcb.xd.plane[0].height = 8;
        let mut env = unsafe {
            super::env::TileEnv::new(
                &raw mut *pbi,
                &raw mut *td,
                ::core::ptr::null_mut(),
                ::core::ptr::null(),
            )
        };
        env.exec(TileCmd::CflStoreTx(
            0,
            0,
            TX_4X4 as TX_SIZE,
            BLOCK_8X8 as BLOCK_SIZE,
        ));
    }

    #[test]
    #[should_panic(expected = "CflStoreBlock dst or cfl buffer bounds invalid")]
    fn tile_env_rejects_oob_block_on_cfl_store_block() {
        use super::core::{TileCmd, TileOps};
        let mut pbi: Box<super::AV1Decoder> = box_zeroed();
        let mut seq: Box<SequenceHeader> = box_zeroed();
        pbi.common.seq_params = &raw mut *seq;
        let mut cur_buf: YV12_BUFFER_CONFIG = unsafe { ::core::mem::zeroed() };
        let mut dst = [0u8; 64];
        let mut td: Box<super::ThreadData> = box_zeroed();
        td.dcb.xd.cur_buf = &raw mut cur_buf;
        td.dcb.xd.plane[0].dst.buf = dst.as_mut_ptr();
        td.dcb.xd.plane[0].dst.stride = 8;
        td.dcb.xd.plane[0].width = 8;
        td.dcb.xd.plane[0].height = 8;
        let mut env = unsafe {
            super::env::TileEnv::new(
                &raw mut *pbi,
                &raw mut *td,
                ::core::ptr::null_mut(),
                ::core::ptr::null(),
            )
        };
        env.exec(TileCmd::CflStoreBlock(
            BLOCK_32X32 as BLOCK_SIZE,
            TX_32X32 as TX_SIZE,
        ));
    }

    #[test]
    #[should_panic(expected = "CflStoreBlock dst or cfl buffer bounds invalid")]
    fn tile_env_rejects_oob_tx_on_cfl_store_block() {
        use super::core::{TileCmd, TileOps};
        let mut pbi: Box<super::AV1Decoder> = box_zeroed();
        let mut seq: Box<SequenceHeader> = box_zeroed();
        pbi.common.seq_params = &raw mut *seq;
        let mut cur_buf: YV12_BUFFER_CONFIG = unsafe { ::core::mem::zeroed() };
        let mut dst = [0u8; 64];
        let mut td: Box<super::ThreadData> = box_zeroed();
        td.dcb.xd.cur_buf = &raw mut cur_buf;
        td.dcb.xd.plane[0].dst.buf = dst.as_mut_ptr();
        td.dcb.xd.plane[0].dst.stride = 8;
        td.dcb.xd.plane[0].width = 8;
        td.dcb.xd.plane[0].height = 8;
        let mut env = unsafe {
            super::env::TileEnv::new(
                &raw mut *pbi,
                &raw mut *td,
                ::core::ptr::null_mut(),
                ::core::ptr::null(),
            )
        };
        env.exec(TileCmd::CflStoreBlock(
            BLOCK_8X8 as BLOCK_SIZE,
            TX_32X32 as TX_SIZE,
        ));
    }

    #[test]
    fn tile_env_accepts_valid_cfl_store_block_miri_clean() {
        use super::core::{TileCmd, TileOps};
        crate::av1::common::av1_rtcd::av1_rtcd();
        let mut pbi: Box<super::AV1Decoder> = box_zeroed();
        let mut seq: Box<SequenceHeader> = box_zeroed();
        pbi.common.seq_params = &raw mut *seq;
        let mut cur_buf: YV12_BUFFER_CONFIG = unsafe { ::core::mem::zeroed() };
        let mut dst = [42u8; 64];
        let mut td: Box<super::ThreadData> = box_zeroed();
        td.dcb.xd.cur_buf = &raw mut cur_buf;
        td.dcb.xd.plane[0].dst.buf = dst.as_mut_ptr();
        td.dcb.xd.plane[0].dst.stride = 8;
        td.dcb.xd.plane[0].width = 8;
        td.dcb.xd.plane[0].height = 8;
        let mut env = unsafe {
            super::env::TileEnv::new(
                &raw mut *pbi,
                &raw mut *td,
                ::core::ptr::null_mut(),
                ::core::ptr::null(),
            )
        };
        env.exec(TileCmd::CflStoreBlock(
            BLOCK_8X8 as BLOCK_SIZE,
            TX_8X8 as TX_SIZE,
        ));
        assert_eq!(td.dcb.xd.cfl.buf_width, 8);
        assert_eq!(td.dcb.xd.cfl.buf_height, 8);
        assert_eq!(td.dcb.xd.cfl.recon_buf_q3[0], 42 << 3);
    }

    #[test]
    #[should_panic(expected = "CflStoreBlock dst or cfl buffer bounds invalid")]
    fn tile_env_rejects_non_pow2_width_on_cfl_store_block() {
        use super::core::{TileCmd, TileOps};
        let mut pbi: Box<super::AV1Decoder> = box_zeroed();
        let mut seq: Box<SequenceHeader> = box_zeroed();
        pbi.common.seq_params = &raw mut *seq;
        let mut cur_buf: YV12_BUFFER_CONFIG = unsafe { ::core::mem::zeroed() };
        let mut dst = [0u8; 16 * 8];
        let mut td: Box<super::ThreadData> = box_zeroed();
        td.dcb.xd.cur_buf = &raw mut cur_buf;
        td.dcb.xd.mb_to_right_edge = -32;
        td.dcb.xd.plane[0].dst.buf = dst.as_mut_ptr();
        td.dcb.xd.plane[0].dst.stride = 16;
        td.dcb.xd.plane[0].width = 16;
        td.dcb.xd.plane[0].height = 8;
        let mut env = unsafe {
            super::env::TileEnv::new(
                &raw mut *pbi,
                &raw mut *td,
                ::core::ptr::null_mut(),
                ::core::ptr::null(),
            )
        };
        env.exec(TileCmd::CflStoreBlock(
            BLOCK_16X8 as BLOCK_SIZE,
            TX_4X4 as TX_SIZE,
        ));
    }

    #[test]
    #[should_panic(expected = "CflStoreBlock dst or cfl buffer bounds invalid")]
    fn tile_env_rejects_non_pow2_height_on_cfl_store_block() {
        use super::core::{TileCmd, TileOps};
        let mut pbi: Box<super::AV1Decoder> = box_zeroed();
        let mut seq: Box<SequenceHeader> = box_zeroed();
        pbi.common.seq_params = &raw mut *seq;
        let mut cur_buf: YV12_BUFFER_CONFIG = unsafe { ::core::mem::zeroed() };
        let mut dst = [0u8; 8 * 16];
        let mut td: Box<super::ThreadData> = box_zeroed();
        td.dcb.xd.cur_buf = &raw mut cur_buf;
        td.dcb.xd.mb_to_bottom_edge = -32;
        td.dcb.xd.plane[0].dst.buf = dst.as_mut_ptr();
        td.dcb.xd.plane[0].dst.stride = 8;
        td.dcb.xd.plane[0].width = 8;
        td.dcb.xd.plane[0].height = 16;
        let mut env = unsafe {
            super::env::TileEnv::new(
                &raw mut *pbi,
                &raw mut *td,
                ::core::ptr::null_mut(),
                ::core::ptr::null(),
            )
        };
        env.exec(TileCmd::CflStoreBlock(
            BLOCK_8X16 as BLOCK_SIZE,
            TX_4X4 as TX_SIZE,
        ));
    }

    #[test]
    #[should_panic(expected = "RunMakeInterPred IntraBC src bounds invalid")]
    fn pred_env_rejects_oob_intrabc_2tap_src() {
        use super::core::{PredCmd, PredOps};
        let mut cm: Box<AV1_COMMON> = box_zeroed();
        let mut seq: Box<SequenceHeader> = box_zeroed();
        let mut cf: Box<RefCntBuffer> = box_zeroed();
        cm.seq_params = &raw mut *seq;
        cm.cur_frame = &raw mut *cf;
        let mut cur_buf: YV12_BUFFER_CONFIG = unsafe { ::core::mem::zeroed() };
        cur_buf.c2rust_unnamed = yv12_buffer_config_widths { widths: [136, 0] };
        cur_buf.c2rust_unnamed_0 = yv12_buffer_config_heights { heights: [16, 0] };
        let mut dcb: Box<super::DecoderCodingBlock> = box_zeroed();
        dcb.xd.cur_buf = &raw mut cur_buf;
        let mut buf = vec![0u8; 136 * 16];
        dcb.xd.plane[0].dst.buf0 = buf.as_mut_ptr();
        dcb.xd.plane[0].dst.buf = buf.as_mut_ptr();
        dcb.xd.plane[0].dst.stride = 136;
        dcb.xd.plane[0].dst.width = 131;
        dcb.xd.plane[0].dst.height = 16;
        dcb.xd.plane[0].width = 4;
        dcb.xd.plane[0].height = 4;
        dcb.xd.bd = 8;
        let mut mi: MB_MODE_INFO = unsafe { ::core::mem::zeroed() };
        mi.set_use_intrabc(1);
        let mut env = unsafe { super::env::PredEnv::new(&raw const *cm, &raw mut *dcb) };
        let mut mv = MV { row: 0, col: 0 };
        env.exec(PredCmd::Prep8x8Plus {
            plane: 0,
            mi: &mi,
            ref_idx: 0,
            is_compound: 0,
            is_intrabc: 1,
            build_for_obmc: 1,
            bw: 4,
            bh: 4,
            pre_x: 0,
            pre_y: 0,
            out_mv: &mut mv,
        });
        let mut sp: SubpelParams = unsafe { ::core::mem::zeroed() };
        sp.xs = SCALE_SUBPEL_SHIFTS;
        sp.ys = SCALE_SUBPEL_SHIFTS;
        sp.subpel_x = 1 << (SCALE_SUBPEL_BITS - 1);
        // x0 = 132, bw = 4, subpel_x != 0 needs 132 + 4 + 1 = 137 > aligned_w (136).
        env.exec(PredCmd::RunMakeInterPred {
            plane: 0,
            dst_xy: (0, 0),
            ref_0: 0,
            extended: false,
            block_x0: 132,
            block_y0: 0,
            b_w: 4,
            pad_off: 0,
            subpel: &mut sp,
        });
    }

    #[test]
    fn pred_env_accepts_intrabc_zero_margin_and_aligned_width_miri_clean() {
        use super::core::{PredCmd, PredOps};
        crate::av1::common::av1_rtcd::av1_rtcd();
        let mut cm: Box<AV1_COMMON> = box_zeroed();
        let mut seq: Box<SequenceHeader> = box_zeroed();
        let mut cf: Box<RefCntBuffer> = box_zeroed();
        cm.seq_params = &raw mut *seq;
        cm.cur_frame = &raw mut *cf;
        let mut cur_buf: YV12_BUFFER_CONFIG = unsafe { ::core::mem::zeroed() };
        cur_buf.c2rust_unnamed = yv12_buffer_config_widths { widths: [136, 0] };
        cur_buf.c2rust_unnamed_0 = yv12_buffer_config_heights { heights: [16, 0] };
        let mut dcb: Box<super::DecoderCodingBlock> = box_zeroed();
        dcb.xd.cur_buf = &raw mut cur_buf;
        let mut src = vec![0u8; 136 * 16];
        for (i, px) in src.iter_mut().enumerate() {
            *px = ((i * 7 + 13) & 0xff) as u8;
        }
        let mut dst = [0u8; 136 * 4];
        dcb.xd.plane[0].dst.buf0 = src.as_mut_ptr();
        dcb.xd.plane[0].dst.buf = dst.as_mut_ptr();
        dcb.xd.plane[0].dst.stride = 136;
        dcb.xd.plane[0].dst.width = 131;
        dcb.xd.plane[0].dst.height = 16;
        dcb.xd.plane[0].width = 4;
        dcb.xd.plane[0].height = 4;
        dcb.xd.bd = 8;
        let mut mi: MB_MODE_INFO = unsafe { ::core::mem::zeroed() };
        mi.set_use_intrabc(1);
        let mut env = unsafe { super::env::PredEnv::new(&raw const *cm, &raw mut *dcb) };
        let mut mv = MV { row: 0, col: 0 };
        env.exec(PredCmd::Prep8x8Plus {
            plane: 0,
            mi: &mi,
            ref_idx: 0,
            is_compound: 0,
            is_intrabc: 1,
            build_for_obmc: 1,
            bw: 4,
            bh: 4,
            pre_x: 0,
            pre_y: 0,
            out_mv: &mut mv,
        });
        // Case 1: 2-tap subpel at origin (x0 = 0, y0 = 0) with zero negative border margin.
        let mut sp_sub: SubpelParams = unsafe { ::core::mem::zeroed() };
        sp_sub.xs = SCALE_SUBPEL_SHIFTS;
        sp_sub.ys = SCALE_SUBPEL_SHIFTS;
        sp_sub.subpel_x = 1 << (SCALE_SUBPEL_BITS - 1);
        sp_sub.subpel_y = 1 << (SCALE_SUBPEL_BITS - 1);
        env.exec(PredCmd::RunMakeInterPred {
            plane: 0,
            dst_xy: (0, 0),
            ref_0: 0,
            extended: false,
            block_x0: 0,
            block_y0: 0,
            b_w: 4,
            pad_off: 0,
            subpel: &mut sp_sub,
        });
        // Case 2: aligned-width source past crop width (x0 = 132 in a 131-px crop / 136-px aligned plane).
        let mut sp_int: SubpelParams = unsafe { ::core::mem::zeroed() };
        sp_int.xs = SCALE_SUBPEL_SHIFTS;
        sp_int.ys = SCALE_SUBPEL_SHIFTS;
        env.exec(PredCmd::RunMakeInterPred {
            plane: 0,
            dst_xy: (0, 0),
            ref_0: 0,
            extended: false,
            block_x0: 132,
            block_y0: 0,
            b_w: 4,
            pad_off: 0,
            subpel: &mut sp_int,
        });
        for r in 0..4 {
            assert_eq!(
                &dst[r * 136..r * 136 + 4],
                &src[r * 136 + 132..r * 136 + 136]
            );
        }
    }

    #[cfg(all(feature = "encode", not(miri)))]
    #[test]
    fn intrabc_420_odd_offset_near_origin_decodes_bit_exact() {
        use crate::{
            DecodeConfig, Decoder, EncodeConfig, EncodeFlags, Encoder, EncoderControl, Frame,
            Packet, PixelFormat, Usage,
        };

        let (w, h) = (128usize, 128usize);
        let (cw, ch) = (w / 2, h / 2);
        let mut y = vec![128u8; w * h];
        let mut u = vec![128u8; cw * ch];
        let mut v = vec![128u8; cw * ch];
        // Build a sharp high-contrast top-left 64x64 motif starting at (0, 0), then replicate
        // it at odd luma offsets (+65, 0) and (+1, +65) so 4:2:0 IntraBC copies from x0/y0 in 0..=2
        // with chroma half-pel subpixel shifts.
        let motif = |r: usize, c: usize| -> u8 {
            let v0 = ((r * 37 + c * 73) ^ ((r >> 1) * 29) ^ ((c >> 2) * 53)) & 0xff;
            if ((r + c) & 3) == 0 {
                v0 as u8
            } else {
                (255 - v0) as u8
            }
        };
        for r in 0..64 {
            for c in 0..64 {
                let p = motif(r, c);
                y[r * w + c] = p;
                if c + 65 < w {
                    y[r * w + (c + 65)] = p;
                }
                if r + 65 < h && c + 1 < w {
                    y[(r + 65) * w + (c + 1)] = p;
                }
            }
        }
        for r in 0..32 {
            for c in 0..32 {
                let pu = (40 + ((r * 19 + c * 31) & 0x7f)) as u8;
                let pv = (90 + ((r * 23 + c * 17) & 0x7f)) as u8;
                u[r * cw + c] = pu;
                v[r * cw + c] = pv;
                if c + 32 < cw {
                    u[r * cw + (c + 32)] = pu;
                    v[r * cw + (c + 32)] = pv;
                }
                if r + 32 < ch {
                    u[(r + 32) * cw + c] = pu;
                    v[(r + 32) * cw + c] = pv;
                }
            }
        }

        let mut cfg = EncodeConfig::default_for(Usage::AllIntra).expect("default encode config");
        cfg.set_size(w as u32, h as u32)
            .set_threads(1)
            .set_bit_depth(8);
        let mut enc = Encoder::open(&cfg).expect("open encoder");
        enc.set_control(EncoderControl::CpuUsed(4)).unwrap();
        enc.set_control(EncoderControl::TuneContent(1)).unwrap(); // AOM_CONTENT_SCREEN
        enc.set_control(EncoderControl::EnableIntrabc(true))
            .unwrap();
        enc.set_control(EncoderControl::EnablePalette(false))
            .unwrap();
        enc.set_control(EncoderControl::Lossless(true)).unwrap();

        let frame = Frame::from_u8(
            w as u32,
            h as u32,
            PixelFormat::I420,
            [&y, &u, &v],
            [w, cw, cw],
        )
        .expect("build frame");
        let mut obu = Vec::new();
        {
            let mut pkts = enc.encode(&frame, 0, 1, EncodeFlags::NONE).unwrap();
            while let Some(pkt) = pkts.next_packet() {
                if let Packet::Frame(f) = pkt {
                    obu.extend_from_slice(f.data);
                }
            }
        }
        {
            let mut pkts = enc.flush(1, 1, EncodeFlags::NONE).unwrap();
            while let Some(pkt) = pkts.next_packet() {
                if let Packet::Frame(f) = pkt {
                    obu.extend_from_slice(f.data);
                }
            }
        }
        assert!(!obu.is_empty());

        let mut dec = Decoder::open(DecodeConfig {
            threads: 1,
            allow_lowbitdepth: true,
        })
        .expect("open decoder");
        dec.decode(&obu).expect("decode odd-offset 4:2:0 IntraBC");
        let pic = dec.next_picture().unwrap().expect("decoded picture");
        for (p_idx, expected) in [(&y, w, h), (&u, cw, ch), (&v, cw, ch)]
            .into_iter()
            .enumerate()
        {
            let plane = pic.plane(p_idx).unwrap();
            let mut actual = Vec::with_capacity(expected.1 * expected.2);
            for row in 0..expected.2 {
                actual.extend_from_slice(plane.row(row));
            }
            assert_eq!(&actual, expected.0, "plane {p_idx} must decode losslessly");
        }
    }

    #[cfg(all(feature = "encode", not(miri)))]
    #[test]
    fn intrabc_444_non_aligned_131px_width_decodes_bit_exact() {
        use crate::{
            DecodeConfig, Decoder, EncodeConfig, EncodeFlags, Encoder, EncoderControl, Frame,
            Packet, PixelFormat, Usage,
        };

        let (w, h) = (131usize, 131usize);
        let mut y = vec![0u8; w * h];
        let mut u = vec![0u8; w * h];
        let mut v = vec![0u8; w * h];
        // Populate rows 0..64 with a detailed screen pattern and repeat into rows 64..128
        // (including right-edge columns up to 131 so IntraBC exercises the aligned 136-px plane).
        for r in 0..64 {
            for c in 0..w {
                let py = (((r * 41 + c * 67) ^ ((r >> 1) * 19)) & 0xff) as u8;
                let pu = (((r * 29 + c * 53) ^ ((c >> 1) * 37)) & 0xff) as u8;
                let pv = (((r * 59 + c * 17) ^ ((r + c) * 13)) & 0xff) as u8;
                y[r * w + c] = py;
                u[r * w + c] = pu;
                v[r * w + c] = pv;
                if r + 64 < h {
                    y[(r + 64) * w + c] = py;
                    u[(r + 64) * w + c] = pu;
                    v[(r + 64) * w + c] = pv;
                }
            }
        }
        for r in 128..h {
            for c in 0..w {
                y[r * w + c] = y[(r - 64) * w + c];
                u[r * w + c] = u[(r - 64) * w + c];
                v[r * w + c] = v[(r - 64) * w + c];
            }
        }

        let mut cfg = EncodeConfig::default_for(Usage::AllIntra).expect("default encode config");
        cfg.set_size(w as u32, h as u32)
            .set_profile(1)
            .set_threads(1)
            .set_bit_depth(8);
        let mut enc = Encoder::open(&cfg).expect("open encoder");
        enc.set_control(EncoderControl::CpuUsed(4)).unwrap();
        enc.set_control(EncoderControl::TuneContent(1)).unwrap(); // AOM_CONTENT_SCREEN
        enc.set_control(EncoderControl::EnableIntrabc(true))
            .unwrap();
        enc.set_control(EncoderControl::EnablePalette(false))
            .unwrap();
        enc.set_control(EncoderControl::Lossless(true)).unwrap();

        let frame = Frame::from_u8(
            w as u32,
            h as u32,
            PixelFormat::I444,
            [&y, &u, &v],
            [w, w, w],
        )
        .expect("build frame");
        let mut obu = Vec::new();
        {
            let mut pkts = enc.encode(&frame, 0, 1, EncodeFlags::NONE).unwrap();
            while let Some(pkt) = pkts.next_packet() {
                if let Packet::Frame(f) = pkt {
                    obu.extend_from_slice(f.data);
                }
            }
        }
        {
            let mut pkts = enc.flush(1, 1, EncodeFlags::NONE).unwrap();
            while let Some(pkt) = pkts.next_packet() {
                if let Packet::Frame(f) = pkt {
                    obu.extend_from_slice(f.data);
                }
            }
        }
        assert!(!obu.is_empty());

        let mut dec = Decoder::open(DecodeConfig {
            threads: 1,
            allow_lowbitdepth: true,
        })
        .expect("open decoder");
        dec.decode(&obu).expect("decode 131px 4:4:4 IntraBC");
        let pic = dec.next_picture().unwrap().expect("decoded picture");
        for (p_idx, expected) in [&y, &u, &v].into_iter().enumerate() {
            let plane = pic.plane(p_idx).unwrap();
            let mut actual = Vec::with_capacity(w * h);
            for row in 0..h {
                actual.extend_from_slice(plane.row(row));
            }
            assert_eq!(&actual, expected, "plane {p_idx} must decode losslessly");
        }
    }

    #[cfg(all(feature = "encode", not(miri)))]
    #[test]
    fn palette_444_screen_content_matches_1_vs_4_threads() {
        use crate::{
            DecodeConfig, Decoder, DecoderControl, EncodeConfig, EncodeFlags, Encoder,
            EncoderControl, Frame, Packet, PixelFormat, SuperblockSize, Usage,
        };

        let (w, h) = (256usize, 256usize);
        let y_pal = [16u8, 84, 152, 220, 48, 192];
        let u_pal = [32u8, 96, 160, 224, 64, 192];
        let v_pal = [224u8, 160, 96, 32, 192, 64];
        let mut y = vec![0u8; w * h];
        let mut u = vec![0u8; w * h];
        let mut v = vec![0u8; w * h];
        // Crisp 6-color synthetic screen-content pattern across luma and both chroma planes
        // to trigger luma + chroma palette mode across 4:4:4 blocks and multiple tiles.
        for r in 0..h {
            for c in 0..w {
                let idx = ((r / 3 + c / 5) ^ ((r & 1) * 2) ^ ((c & 1) * 3)) % y_pal.len();
                y[r * w + c] = y_pal[idx];
                u[r * w + c] = u_pal[(idx + 1) % u_pal.len()];
                v[r * w + c] = v_pal[(idx + 2) % v_pal.len()];
            }
        }

        let mut cfg = EncodeConfig::default_for(Usage::AllIntra).expect("default encode config");
        cfg.set_size(w as u32, h as u32)
            .set_profile(1)
            .set_threads(1)
            .set_bit_depth(8);
        let mut enc = Encoder::open(&cfg).expect("open encoder");
        enc.set_control(EncoderControl::CpuUsed(4)).unwrap();
        enc.set_control(EncoderControl::TuneContent(1)).unwrap(); // AOM_CONTENT_SCREEN
        enc.set_control(EncoderControl::SuperblockSize(SuperblockSize::Size128x128))
            .unwrap();
        enc.set_control(EncoderControl::EnablePalette(true))
            .unwrap();
        enc.set_control(EncoderControl::EnableIntrabc(false))
            .unwrap();
        enc.set_control(EncoderControl::TileColumns(1)).unwrap();
        enc.set_control(EncoderControl::TileRows(1)).unwrap();
        enc.set_control(EncoderControl::Lossless(true)).unwrap();

        let frame = Frame::from_u8(
            w as u32,
            h as u32,
            PixelFormat::I444,
            [&y, &u, &v],
            [w, w, w],
        )
        .expect("build frame");
        let mut obu = Vec::new();
        {
            let mut pkts = enc.encode(&frame, 0, 1, EncodeFlags::NONE).unwrap();
            while let Some(pkt) = pkts.next_packet() {
                if let Packet::Frame(f) = pkt {
                    obu.extend_from_slice(f.data);
                }
            }
        }
        {
            let mut pkts = enc.flush(1, 1, EncodeFlags::NONE).unwrap();
            while let Some(pkt) = pkts.next_packet() {
                if let Packet::Frame(f) = pkt {
                    obu.extend_from_slice(f.data);
                }
            }
        }
        assert!(!obu.is_empty());

        let decode_planes = |threads: u32, row_mt: bool| -> Vec<Vec<u8>> {
            let mut dec = Decoder::open(DecodeConfig {
                threads,
                allow_lowbitdepth: true,
            })
            .expect("open decoder");
            dec.set_control(DecoderControl::RowMt(row_mt)).unwrap();
            dec.decode(&obu).expect("decode 4:4:4 palette stream");
            let pic = dec.next_picture().unwrap().expect("decoded picture");
            (0..3)
                .map(|p| {
                    let plane = pic.plane(p).unwrap();
                    let mut out = Vec::with_capacity(w * h);
                    for row in 0..h {
                        out.extend_from_slice(plane.row(row));
                    }
                    out
                })
                .collect()
        };

        let st = decode_planes(1, false);
        let mt_tile = decode_planes(4, false);
        let mt_row = decode_planes(4, true);
        assert_eq!(st, vec![y, u, v], "1-thread 4:4:4 palette must be lossless");
        assert_eq!(
            st, mt_tile,
            "4-thread tile-MT 4:4:4 palette must match 1-thread bit-identically"
        );
        assert_eq!(
            st, mt_row,
            "4-thread row-MT 4:4:4 palette must match 1-thread bit-identically"
        );
    }

    #[test]
    fn plan_subpel_and_extend_preserves_unpadded_origin_on_interior_subpel_mv() {
        let plan = super::core::plan_subpel_and_extend(
            false,
            super::SCALE_SUBPEL_SHIFTS,
            super::SCALE_SUBPEL_SHIFTS,
            0,
            0,
            super::mv32 { row: 0, col: 0 },
            super::MV { row: 4, col: 8 },
            16,
            16,
            8,
            8,
            0,
            0,
            64,
            64,
            false,
            false,
        );
        assert!(!plan.need_extend);
        assert_eq!((plan.orig_x0, plan.orig_y0), (16, 16));
        assert_eq!(
            (plan.block.x0, plan.block.y0),
            (
                16 - (super::AOM_INTERP_EXTEND - 1),
                16 - (super::AOM_INTERP_EXTEND - 1)
            )
        );
    }
}
