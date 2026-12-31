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

use crate::aom::aom_codec::{aom_internal_error, aom_merge_corrupted_flag};
use crate::aom_dsp::aom_dsp_common::clamp;
use crate::aom_dsp::bitreader::{
    aom_reader_find_begin, aom_reader_find_end, aom_reader_has_overflowed, aom_reader_init,
    aom_reader_tell, reader_parts,
};
use crate::aom_dsp::bitreader_buffer::{aom_rb_bytes_read, aom_rb_read_bit, aom_rb_read_literal};
use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_malloc, aom_memalign, aom_memset16};
use crate::aom_scale::generic::yv12config::aom_realloc_frame_buffer;
use crate::aom_util::aom_thread::aom_get_worker_interface;
use crate::av1::common::alloccommon::{
    av1_alloc_above_context_buffers, av1_alloc_cdef_buffers, av1_alloc_context_buffers,
    av1_alloc_restoration_buffers, av1_free_above_context_buffers, av1_init_mi_buffers,
};
use crate::av1::common::av1_common_int::{
    assign_frame_buffer_p, av1_init_above_context, av1_num_planes, av1_zero_above_context,
    av1_zero_left_context, ensure_mv_buffer, frame_is_intra_only, frame_is_sframe,
    frame_might_allow_ref_frame_mvs, frame_might_allow_warped_motion, get_free_fb, get_partition,
    get_primary_ref_frame_buf, get_ref_frame_buf, get_ref_scale_factors,
    get_ref_scale_factors_const, is_coded_lossless, lock_buffer_pool, max_block_high,
    max_block_wide, partition_plane_context, set_entropy_context, set_mi_offsets, set_mi_row_col,
    set_plane_n4, set_txfm_ctxs, txfm_partition_context, txfm_partition_update, unlock_buffer_pool,
    update_ext_partition_context,
};
use crate::av1::common::blockd::{
    av1_get_block_dimensions, av1_get_max_uv_txsize, av1_get_tx_size, av1_get_tx_type,
    av1_get_txb_size_index, av1_reset_entropy_context, av1_reset_loop_filter_delta,
    av1_reset_loop_restoration, av1_setup_block_planes, block_signals_txsize,
    get_partition_subsize, get_plane_block_size, get_plane_type, get_vartx_max_txsize,
    has_second_ref, is_cur_buf_hbd, is_global_mv_block, is_inter_block, is_interintra_pred,
    is_intrabc_block, is_masked_compound_type, max_neighbor_obmc,
};
use crate::av1::common::cdef::{av1_cdef_frame, av1_cdef_init_fb_row};
use crate::av1::common::cfl::{cfl_init, cfl_store_block, cfl_store_tx, store_cfl_required};
use crate::av1::common::common_data::{
    av1_ss_size_lookup, block_size_high, block_size_wide, max_txsize_rect_lookup, mi_size_high,
    mi_size_high_log2, mi_size_wide, mi_size_wide_log2, sub_tx_size_map, tx_size_high_log2,
    tx_size_high_unit, tx_size_wide_log2, tx_size_wide_unit,
};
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
use crate::av1::common::quant_common::{
    av1_ac_quant_QTX, av1_dc_quant_QTX, av1_get_qindex, av1_use_qmatrix,
};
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
    av1_calculate_scaled_superres_size, av1_superres_scaled, av1_superres_upscale,
};
use crate::av1::common::restoration::{
    av1_alloc_restoration_struct, av1_loop_restoration_corners_in_sb,
    av1_loop_restoration_filter_frame, av1_loop_restoration_save_boundary_lines,
};
use crate::av1::common::scale::{
    av1_is_scaled, av1_is_valid_scale, av1_scale_mv, av1_scaled_x, av1_scaled_y,
    av1_setup_scale_factors_for_frame, valid_ref_frame_size,
};
use crate::av1::common::seg_common::{
    av1_calculate_segdata, av1_clearall_segfeatures, av1_enable_segfeature, av1_set_segdata,
    segfeatures_copy,
};
use crate::av1::common::thread_common::{
    av1_alloc_cdef_sync, av1_cdef_frame_mt, av1_cdef_init_fb_row_mt,
    av1_get_intrabc_extra_top_right_sb_delay, av1_loop_filter_frame_mt,
    av1_loop_restoration_filter_frame_mt,
};
use crate::av1::common::tile_common::{
    av1_calculate_tile_cols, av1_calculate_tile_rows, av1_get_sb_cols_in_tile,
    av1_get_sb_rows_in_tile, av1_get_tile_limits, av1_get_uniform_tile_size,
    av1_is_min_tile_width_satisfied, av1_tile_init, av1_tile_set_col, av1_tile_set_row,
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
use crate::platform::{pthread_cond_t, pthread_mutex_t};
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
        block_signals_txsize, bsize_to_max_depth, bsize_to_tx_size_cat, tx_size_from_tx_mode,
    };
    use crate::av1::common::common::get_unsigned_bits;
    use crate::av1::common::common_data::{
        max_txsize_rect_lookup, mi_size_wide, mi_size_wide_log2, sub_tx_size_map, tx_size_high,
        tx_size_high_unit, tx_size_wide, tx_size_wide_unit,
    };
    use crate::av1::common::mv::default_warp_params;
    use crate::av1::common::restoration::av1_sgr_params;
    use crate::av1::common::seg_common::{av1_is_segfeature_signed, av1_seg_feature_data_max};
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
    aom_internal_error(
        err,
        AOM_CODEC_MEM_ERROR,
        msg.as_ptr().cast::<::core::ffi::c_char>(),
    );
}

// SAFETY: caller guarantees `rb` points to a valid `aom_read_bit_buffer`
// whose `bit_buffer..bit_buffer_end` slice (when non-empty) is readable for
// the call and whose optional `error_handler` is sound.
#[inline]
unsafe fn with_bit_cursor<R>(
    rb: *mut aom_read_bit_buffer,
    f: impl FnOnce(&mut core::BitCursor<'_, &mut dyn FnMut()>) -> R,
) -> R {
    let rb_ref = &mut *rb;
    let buf = if rb_ref.bit_buffer < rb_ref.bit_buffer_end {
        let len = rb_ref.bit_buffer_end.offset_from(rb_ref.bit_buffer) as usize;
        ::core::slice::from_raw_parts(rb_ref.bit_buffer, len)
    } else {
        &[]
    };
    let handler = rb_ref.error_handler;
    let data = rb_ref.error_handler_data;
    let mut on_error = || {
        if let Some(cb) = handler {
            cb(data);
        }
    };
    let mut cursor = core::BitCursor::new(
        buf,
        &mut rb_ref.bit_offset,
        &mut on_error as &mut dyn FnMut(),
    );
    f(&mut cursor)
}

// SAFETY: caller guarantees `cm` and `xd` point to valid initialized structs
// for the current thread's decoder context.
#[inline]
unsafe fn av1_init_macroblockd(cm: *mut AV1_COMMON, xd: *mut MACROBLOCKD) {
    let num_planes = av1_num_planes(cm) as usize;
    let qp = &(*cm).quant_params;
    for i in 0..num_planes {
        let src_iq = if (*xd).plane[i].plane_type as i32 == PLANE_TYPE_Y as i32 {
            (*xd).plane[i].seg_dequant_QTX = qp.y_dequant_QTX;
            &qp.y_iqmatrix
        } else if i == AOM_PLANE_U as usize {
            (*xd).plane[i].seg_dequant_QTX = qp.u_dequant_QTX;
            &qp.u_iqmatrix
        } else {
            (*xd).plane[i].seg_dequant_QTX = qp.v_dequant_QTX;
            &qp.v_iqmatrix
        };
        for seg in 0..src_iq.len() {
            for tx in 0..src_iq[seg].len() {
                (*xd).plane[i].seg_iqmatrix[seg][tx] = src_iq[seg][tx].cast_mut();
            }
        }
    }
    (*xd).mi_stride = (*cm).mi_params.mi_stride;
    (*xd).error_info = (*cm).error;
    cfl_init(&raw mut (*xd).cfl, (*cm).seq_params);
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

// SAFETY: caller guarantees `seq_params` and `buf` are valid and each plane
// in `only_chroma..MAX_MB_PLANE` has writable storage for `crop_heights x crop_widths`
// samples at `strides`.
#[inline]
unsafe fn set_planes_to_neutral_grey(
    seq_params: *const SequenceHeader,
    buf: *const YV12_BUFFER_CONFIG,
    only_chroma: i32,
) {
    if (*seq_params).use_highbitdepth != 0 {
        let val = 1 << ((*seq_params).bit_depth as u32).wrapping_sub(1);
        for plane in only_chroma..MAX_MB_PLANE {
            let is_uv = usize::from(plane > 0);
            let base =
                (((*buf).c2rust_unnamed_4.buffers[plane as usize] as usize) << 1) as *mut u16;
            let h = (*buf).c2rust_unnamed_2.crop_heights[is_uv];
            let w = (*buf).c2rust_unnamed_1.crop_widths[is_uv] as usize;
            let stride = (*buf).c2rust_unnamed_3.strides[is_uv] as isize;
            if h > 0 {
                aom_memset16(base.cast::<::core::ffi::c_void>(), val, w);
                for row_idx in 1..h {
                    ::core::ptr::copy_nonoverlapping(
                        base,
                        base.offset(row_idx as isize * stride),
                        w,
                    );
                }
            }
        }
    } else {
        for plane in only_chroma..MAX_MB_PLANE {
            let is_uv = usize::from(plane > 0);
            let base = (*buf).c2rust_unnamed_4.buffers[plane as usize];
            let h = (*buf).c2rust_unnamed_2.crop_heights[is_uv];
            let w = (*buf).c2rust_unnamed_1.crop_widths[is_uv] as usize;
            let stride = (*buf).c2rust_unnamed_3.strides[is_uv] as isize;
            for row_idx in 0..h {
                ::core::ptr::write_bytes(base.offset(row_idx as isize * stride), 1 << 7, w);
            }
        }
    }
}

// SAFETY: caller guarantees `start` and `end` lie in the same allocation with `start <= end`.
#[inline]
unsafe fn read_is_valid(start: *const u8, len: usize, end: *const u8) -> bool {
    len != 0 && len <= end.offset_from(start) as usize
}

// SAFETY: caller guarantees `dcb` and `dst` are valid for the transform block at `plane`.
#[inline]
unsafe fn inverse_transform_block(
    dcb: *mut DecoderCodingBlock,
    plane: i32,
    tx_type: TX_TYPE,
    tx_size: TX_SIZE,
    dst: *mut u8,
    stride: i32,
    reduced_tx_set: i32,
) {
    let dqcoeff =
        (*dcb).dqcoeff_block[plane as usize].offset((*dcb).cb_offset[plane as usize] as isize);
    let eob_data =
        (*dcb).eob_data[plane as usize].offset((*dcb).txb_offset[plane as usize] as isize);
    let scan_line = (*eob_data).max_scan_line;
    let eob = (*eob_data).eob;
    av1_inverse_transform_block(
        &raw mut (*dcb).xd,
        dqcoeff,
        plane,
        tx_type,
        tx_size,
        dst,
        stride,
        eob as i32,
        reduced_tx_set,
    );
    ::core::ptr::write_bytes(dqcoeff, 0, (scan_line as usize) + 1);
}

// SAFETY: caller guarantees `cm`, `dcb`, and `r` are valid initialized decoder pointers.
#[inline]
unsafe extern "C-unwind" fn read_coeffs_tx_intra_block(
    cm: *const AV1_COMMON,
    dcb: *mut DecoderCodingBlock,
    r: *mut aom_reader,
    plane: i32,
    row: i32,
    col: i32,
    tx_size: TX_SIZE,
) {
    let mbmi = *(*dcb).xd.mi;
    if (*mbmi).skip_txfm == 0 {
        av1_read_coeffs_txb(cm, dcb, r, plane, row, col, tx_size);
    }
}

#[inline]
extern "C-unwind" fn decode_block_void(
    _cm: *const AV1_COMMON,
    _dcb: *mut DecoderCodingBlock,
    _r: *mut aom_reader,
    _plane: i32,
    _row: i32,
    _col: i32,
    _tx_size: TX_SIZE,
) {
}

#[inline]
extern "C-unwind" fn predict_inter_block_void(
    _cm: *mut AV1_COMMON,
    _dcb: *mut DecoderCodingBlock,
    _bsize: BLOCK_SIZE,
) {
}

#[inline]
extern "C-unwind" fn cfl_store_inter_block_void(_cm: *mut AV1_COMMON, _xd: *mut MACROBLOCKD) {}

// SAFETY: caller guarantees `cm`, `dcb`, and `r` are valid for the intra block at `(row, col)`.
#[inline]
unsafe extern "C-unwind" fn predict_and_reconstruct_intra_block(
    cm: *const AV1_COMMON,
    dcb: *mut DecoderCodingBlock,
    _r: *mut aom_reader,
    plane: i32,
    row: i32,
    col: i32,
    tx_size: TX_SIZE,
) {
    let xd = &raw mut (*dcb).xd;
    let mbmi = *(*xd).mi;
    let plane_type = get_plane_type(plane);
    av1_predict_intra_block_facade(cm, xd, plane, col, row, tx_size);
    if (*mbmi).skip_txfm == 0 {
        let eob_data =
            (*dcb).eob_data[plane as usize].offset((*dcb).txb_offset[plane as usize] as isize);
        if (*eob_data).eob != 0 {
            let reduced_tx_set_used = (*cm).features.reduced_tx_set_used as i32;
            let tx_type = av1_get_tx_type(xd, plane_type, row, col, tx_size, reduced_tx_set_used);
            let pd = &raw mut (*xd).plane[plane as usize];
            let dst = (*pd)
                .dst
                .buf
                .offset(((row * (*pd).dst.stride + col) << MI_SIZE_LOG2) as isize);
            inverse_transform_block(
                dcb,
                plane,
                tx_type,
                tx_size,
                dst,
                (*pd).dst.stride,
                reduced_tx_set_used,
            );
        }
    }
    if plane == AOM_PLANE_Y && store_cfl_required(cm, xd) != 0 {
        cfl_store_tx(xd, row, col, tx_size, (*mbmi).bsize);
    }
}

// SAFETY: caller guarantees `cm`, `dcb`, and `r` are valid for the inter block at `(blk_row, blk_col)`.
#[inline]
unsafe extern "C-unwind" fn inverse_transform_inter_block(
    cm: *const AV1_COMMON,
    dcb: *mut DecoderCodingBlock,
    _r: *mut aom_reader,
    plane: i32,
    blk_row: i32,
    blk_col: i32,
    tx_size: TX_SIZE,
) {
    let xd = &raw mut (*dcb).xd;
    let plane_type = get_plane_type(plane);
    let pd = &raw const (*xd).plane[plane as usize];
    let reduced_tx_set_used = (*cm).features.reduced_tx_set_used as i32;
    let tx_type = av1_get_tx_type(
        xd,
        plane_type,
        blk_row,
        blk_col,
        tx_size,
        reduced_tx_set_used,
    );
    let dst = (*pd)
        .dst
        .buf
        .offset(((blk_row * (*pd).dst.stride + blk_col) << MI_SIZE_LOG2) as isize);
    inverse_transform_block(
        dcb,
        plane,
        tx_type,
        tx_size,
        dst,
        (*pd).dst.stride,
        reduced_tx_set_used,
    );
}

// SAFETY: caller guarantees `cm`, `td`, `r`, `mbmi`, and `eob_total` are valid for this tile worker.
#[inline]
unsafe fn decode_reconstruct_tx(
    cm: *mut AV1_COMMON,
    td: *mut ThreadData,
    r: *mut aom_reader,
    mbmi: *mut MB_MODE_INFO,
    plane: i32,
    plane_bsize: BLOCK_SIZE,
    blk_row: i32,
    blk_col: i32,
    mut block: i32,
    tx_size: TX_SIZE,
    eob_total: &mut i32,
) {
    let dcb = &raw mut (*td).dcb;
    let xd = &raw mut (*dcb).xd;
    let pd = &raw const (*xd).plane[plane as usize];
    let plane_tx_size = if plane != 0 {
        av1_get_max_uv_txsize((*mbmi).bsize, (*pd).subsampling_x, (*pd).subsampling_y)
    } else {
        (*mbmi).inter_tx_size[av1_get_txb_size_index(plane_bsize, blk_row, blk_col) as usize]
    };
    let max_blocks_high = max_block_high(xd, plane_bsize, plane);
    let max_blocks_wide = max_block_wide(xd, plane_bsize, plane);
    if blk_row >= max_blocks_high || blk_col >= max_blocks_wide {
        return;
    }
    if tx_size == plane_tx_size || plane != 0 {
        ((*td).read_coeffs_tx_inter_block_visit).expect("non-null function pointer")(
            cm, dcb, r, plane, blk_row, blk_col, tx_size,
        );
        ((*td).inverse_tx_inter_block_visit).expect("non-null function pointer")(
            cm, dcb, r, plane, blk_row, blk_col, tx_size,
        );
        let eob_data =
            (*dcb).eob_data[plane as usize].offset((*dcb).txb_offset[plane as usize] as isize);
        *eob_total += (*eob_data).eob as i32;
        core::advance_cb_offsets(
            &mut (*dcb).cb_offset,
            &mut (*dcb).txb_offset,
            tx_size,
            plane as usize,
        );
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
                decode_reconstruct_tx(
                    cm,
                    td,
                    r,
                    mbmi,
                    plane,
                    plane_bsize,
                    blk_row + row,
                    blk_col + col,
                    block,
                    sub_txs,
                    eob_total,
                );
                block += sub_step;
                col += bsw;
            }
            row += bsh;
        }
    }
}

// SAFETY: caller guarantees `cm` and `xd` are valid and this tile worker owns
// the MI grid cells `[mi_row..mi_row + y_mis] x [mi_col..mi_col + x_mis]`.
#[inline]
unsafe fn set_offsets(
    cm: *mut AV1_COMMON,
    xd: *mut MACROBLOCKD,
    bsize: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
    bw: i32,
    bh: i32,
    x_mis: i32,
    y_mis: i32,
) {
    let num_planes = av1_num_planes(cm);
    let mi_params = &raw const (*cm).mi_params;
    let tile = &raw const (*xd).tile;
    set_mi_offsets(mi_params, xd, mi_row, mi_col);
    (**(*xd).mi).bsize = bsize;
    c_assert!(
        x_mis != 0 && y_mis != 0,
        c"x_mis && y_mis",
        c"upstream/aom/av1/decoder/decodeframe.c",
        351,
        c"set_offsets"
    );
    let mi0 = *(*xd).mi;
    for x in 1..x_mis {
        *(*xd).mi.offset(x as isize) = mi0;
    }
    let mi_stride = (*mi_params).mi_stride;
    for y in 1..y_mis {
        ::core::ptr::copy_nonoverlapping(
            (*xd).mi,
            (*xd).mi.offset((y * mi_stride) as isize),
            x_mis as usize,
        );
    }
    set_plane_n4(xd, bw, bh, num_planes);
    set_entropy_context(xd, mi_row, mi_col, num_planes);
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
    av1_setup_dst_planes(
        (*xd).plane.as_mut_ptr(),
        bsize,
        &raw mut (*(*cm).cur_frame).buf,
        mi_row,
        mi_col,
        0,
        num_planes,
    );
}

// SAFETY: caller guarantees `pbi`, `dcb`, and `r` are valid for this tile worker.
#[inline]
unsafe fn decode_mbmi_block(
    pbi: *mut AV1Decoder,
    dcb: *mut DecoderCodingBlock,
    mi_row: i32,
    mi_col: i32,
    r: *mut aom_reader,
    partition: PARTITION_TYPE,
    bsize: BLOCK_SIZE,
) {
    let cm = &raw mut (*pbi).common;
    let seq_params = (*cm).seq_params;
    let bw = mi_size_wide[bsize as usize] as i32;
    let bh = mi_size_high[bsize as usize] as i32;
    let x_mis = bw.min((*cm).mi_params.mi_cols - mi_col);
    let y_mis = bh.min((*cm).mi_params.mi_rows - mi_row);
    let xd = &raw mut (*dcb).xd;
    set_offsets(cm, xd, bsize, mi_row, mi_col, bw, bh, x_mis, y_mis);
    (**(*xd).mi).partition = partition;
    av1_read_mode_info(pbi, dcb, r, x_mis, y_mis);
    if bsize as i32 >= BLOCK_8X8 as i32
        && ((*seq_params).subsampling_x != 0 || (*seq_params).subsampling_y != 0)
    {
        let uv_subsize = av1_ss_size_lookup[bsize as usize][(*seq_params).subsampling_x as usize]
            [(*seq_params).subsampling_y as usize];
        if uv_subsize as i32 == BLOCK_INVALID as i32 {
            aom_internal_error(
                (*xd).error_info,
                AOM_CODEC_CORRUPT_FRAME,
                b"Invalid block size.\0"
                    .as_ptr()
                    .cast::<::core::ffi::c_char>(),
            );
        }
    }
}

// SAFETY: caller guarantees `src8` and `dst8` are `CONVERT_TO_BYTEPTR`-encoded
// pointers to readable reference rows (size `h x w` at `src_stride`) and
// writable output buffer (size `b_h x b_w` at `dst_stride`).
#[inline]
unsafe fn highbd_build_mc_border(
    src8: *const u8,
    src_stride: i32,
    dst8: *mut u8,
    dst_stride: i32,
    x: i32,
    mut y: i32,
    b_w: i32,
    mut b_h: i32,
    w: i32,
    h: i32,
) {
    let src = ((src8 as usize) << 1) as *const u16;
    let mut dst = ((dst8 as usize) << 1) as *mut u16;
    let mut ref_row = src
        .offset(-(x as isize))
        .offset(-((y * src_stride) as isize));
    if y >= h {
        ref_row = ref_row.offset(((h - 1) * src_stride) as isize);
    } else if y > 0 {
        ref_row = ref_row.offset((y * src_stride) as isize);
    }
    let (left, copy, right) = core::mc_border_row_spans(x, b_w, w);
    while b_h != 0 {
        if left != 0 {
            aom_memset16(dst.cast::<::core::ffi::c_void>(), *ref_row as i32, left);
        }
        if copy != 0 {
            ::core::ptr::copy_nonoverlapping(
                ref_row.offset(x as isize).add(left),
                dst.add(left),
                copy,
            );
        }
        if right != 0 {
            aom_memset16(
                dst.add(left + copy).cast::<::core::ffi::c_void>(),
                *ref_row.offset((w - 1) as isize) as i32,
                right,
            );
        }
        dst = dst.offset(dst_stride as isize);
        y += 1;
        if y > 0 && y < h {
            ref_row = ref_row.offset(src_stride as isize);
        }
        b_h -= 1;
    }
}

// SAFETY: caller guarantees `src` points to readable reference rows (size `h x w`
// at `src_stride` relative to origin `src - x - y * src_stride`) and `dst` points
// to writable storage of size `b_h x b_w` at `dst_stride`.
#[inline]
unsafe fn build_mc_border(
    src: *const u8,
    src_stride: i32,
    mut dst: *mut u8,
    dst_stride: i32,
    x: i32,
    mut y: i32,
    b_w: i32,
    mut b_h: i32,
    w: i32,
    h: i32,
) {
    let mut ref_row = src
        .offset(-(x as isize))
        .offset(-((y * src_stride) as isize));
    if y >= h {
        ref_row = ref_row.offset(((h - 1) * src_stride) as isize);
    } else if y > 0 {
        ref_row = ref_row.offset((y * src_stride) as isize);
    }
    let (left, copy, right) = core::mc_border_row_spans(x, b_w, w);
    while b_h != 0 {
        if left != 0 {
            ::core::ptr::write_bytes(dst, *ref_row, left);
        }
        if copy != 0 {
            ::core::ptr::copy_nonoverlapping(
                ref_row.offset(x as isize).add(left),
                dst.add(left),
                copy,
            );
        }
        if right != 0 {
            ::core::ptr::write_bytes(
                dst.add(left + copy),
                *ref_row.offset((w - 1) as isize),
                right,
            );
        }
        dst = dst.offset(dst_stride as isize);
        y += 1;
        if y > 0 && y < h {
            ref_row = ref_row.offset(src_stride as isize);
        }
        b_h -= 1;
    }
}

// SAFETY: caller guarantees `src_mv`, `inter_pred_params`, `xd`, and `mc_buf`
// are valid initialized pointers for this worker's inter prediction.
#[inline]
unsafe fn dec_calc_subpel_params_and_extend(
    src_mv: *const MV,
    inter_pred_params: *mut InterPredParams,
    xd: *mut MACROBLOCKD,
    mi_x: i32,
    mi_y: i32,
    ref_0: i32,
    mc_buf: *mut *mut u8,
    pre: &mut *mut u8,
    subpel_params: *mut SubpelParams,
    src_stride: &mut i32,
) {
    let sf = (*inter_pred_params).scale_factors;
    let pre_buf = &raw mut (*inter_pred_params).ref_frame_buf;
    let bw = (*inter_pred_params).block_width;
    let bh = (*inter_pred_params).block_height;
    let is_scaled = av1_is_scaled(sf) != 0;
    let mut block = PadBlock {
        x0: 0,
        x1: 0,
        y0: 0,
        y1: 0,
    };
    let mut scaled_mv = mv32 { row: 0, col: 0 };
    let subpel_x_mv;
    let subpel_y_mv;

    if is_scaled {
        let ssx = (*inter_pred_params).subsampling_x;
        let ssy = (*inter_pred_params).subsampling_y;
        let orig_pos_y =
            ((*inter_pred_params).pix_row << SUBPEL_BITS) + (*src_mv).row as i32 * (1 << (1 - ssy));
        let orig_pos_x =
            ((*inter_pred_params).pix_col << SUBPEL_BITS) + (*src_mv).col as i32 * (1 << (1 - ssx));
        let top = -(((AOM_BORDER_IN_PIXELS >> ssy) - AOM_INTERP_EXTEND) << SCALE_SUBPEL_BITS);
        let left = -(((AOM_BORDER_IN_PIXELS >> ssx) - AOM_INTERP_EXTEND) << SCALE_SUBPEL_BITS);
        let bottom = ((*pre_buf).height + AOM_INTERP_EXTEND) << SCALE_SUBPEL_BITS;
        let right = ((*pre_buf).width + AOM_INTERP_EXTEND) << SCALE_SUBPEL_BITS;
        let pos_y = clamp(av1_scaled_y(orig_pos_y, sf) + SCALE_EXTRA_OFF, top, bottom);
        let pos_x = clamp(av1_scaled_x(orig_pos_x, sf) + SCALE_EXTRA_OFF, left, right);
        (*subpel_params).subpel_x = pos_x & SCALE_SUBPEL_MASK;
        (*subpel_params).subpel_y = pos_y & SCALE_SUBPEL_MASK;
        (*subpel_params).xs = (*sf).x_step_q4;
        (*subpel_params).ys = (*sf).y_step_q4;
        block.x0 = pos_x >> SCALE_SUBPEL_BITS;
        block.y0 = pos_y >> SCALE_SUBPEL_BITS;
        block.x1 = ((pos_x + (bw - 1) * (*subpel_params).xs) >> SCALE_SUBPEL_BITS) + 1;
        block.y1 = ((pos_y + (bh - 1) * (*subpel_params).ys) >> SCALE_SUBPEL_BITS) + 1;
        let temp_mv = clamp_mv_to_umv_border_sb(xd, src_mv, bw, bh, ssx, ssy);
        scaled_mv = av1_scale_mv(&raw const temp_mv, mi_x, mi_y, sf);
        scaled_mv.row += SCALE_EXTRA_OFF;
        scaled_mv.col += SCALE_EXTRA_OFF;
        subpel_x_mv = scaled_mv.col & SCALE_SUBPEL_MASK;
        subpel_y_mv = scaled_mv.row & SCALE_SUBPEL_MASK;
    } else {
        let mv_q4 = clamp_mv_to_umv_border_sb(
            xd,
            src_mv,
            bw,
            bh,
            (*inter_pred_params).subsampling_x,
            (*inter_pred_params).subsampling_y,
        );
        (*subpel_params).xs = SCALE_SUBPEL_SHIFTS;
        (*subpel_params).ys = SCALE_SUBPEL_SHIFTS;
        (*subpel_params).subpel_x = (mv_q4.col as i32 & SUBPEL_MASK) << SCALE_EXTRA_BITS;
        (*subpel_params).subpel_y = (mv_q4.row as i32 & SUBPEL_MASK) << SCALE_EXTRA_BITS;
        let pos_x = ((*inter_pred_params).pix_col << SUBPEL_BITS) + mv_q4.col as i32;
        let pos_y = ((*inter_pred_params).pix_row << SUBPEL_BITS) + mv_q4.row as i32;
        block.x0 = pos_x >> SUBPEL_BITS;
        block.y0 = pos_y >> SUBPEL_BITS;
        block.x1 = block.x0 + bw;
        block.y1 = block.y0 + bh;
        scaled_mv.row = mv_q4.row as i32;
        scaled_mv.col = mv_q4.col as i32;
        subpel_x_mv = scaled_mv.col & SUBPEL_MASK;
        subpel_y_mv = scaled_mv.row & SUBPEL_MASK;
    }

    *pre = (*pre_buf)
        .buf0
        .offset((block.y0 * (*pre_buf).stride + block.x0) as isize);
    *src_stride = (*pre_buf).stride;

    let (need_extend, x_pad, y_pad) = core::update_extend_mc_border_params(
        is_scaled,
        (*sf).x_step_q4,
        (*sf).y_step_q4,
        (*pre_buf).width,
        (*pre_buf).height,
        scaled_mv,
        &mut block,
        subpel_x_mv,
        subpel_y_mv,
        (*inter_pred_params).mode as u32 == WARP_PRED as u32,
        (*inter_pred_params).is_intrabc != 0,
    );
    if need_extend {
        let buf_ptr = (*pre_buf)
            .buf0
            .offset((block.y0 * (*pre_buf).stride + block.x0) as isize);
        let b_w = block.x1 - block.x0;
        let b_h = block.y1 - block.y0;
        let dst_mc = *mc_buf.offset(ref_0 as isize);
        if (*inter_pred_params).use_hbd_buf != 0 {
            highbd_build_mc_border(
                buf_ptr,
                (*pre_buf).stride,
                dst_mc,
                b_w,
                block.x0,
                block.y0,
                b_w,
                b_h,
                (*pre_buf).width,
                (*pre_buf).height,
            );
        } else {
            build_mc_border(
                buf_ptr,
                (*pre_buf).stride,
                dst_mc,
                b_w,
                block.x0,
                block.y0,
                b_w,
                b_h,
                (*pre_buf).width,
                (*pre_buf).height,
            );
        }
        *src_stride = b_w;
        *pre = dst_mc.offset(
            (y_pad * (AOM_INTERP_EXTEND - 1) * b_w + x_pad * (AOM_INTERP_EXTEND - 1)) as isize,
        );
    }
}

// SAFETY: caller guarantees `dst`, `src_mv`, `inter_pred_params`, `xd`, and `mc_buf`
// are valid for the inter-prediction block.
#[inline]
unsafe fn build_one_inter_predictor(
    dst: *mut u8,
    dst_stride: i32,
    src_mv: *const MV,
    inter_pred_params: *mut InterPredParams,
    xd: *mut MACROBLOCKD,
    mi_x: i32,
    mi_y: i32,
    ref_0: i32,
    mc_buf: *mut *mut u8,
) {
    let mut subpel_params = SubpelParams {
        xs: 0,
        ys: 0,
        subpel_x: 0,
        subpel_y: 0,
        pos_x: 0,
        pos_y: 0,
    };
    let mut src = ::core::ptr::null_mut();
    let mut src_stride = 0;
    dec_calc_subpel_params_and_extend(
        src_mv,
        inter_pred_params,
        xd,
        mi_x,
        mi_y,
        ref_0,
        mc_buf,
        &mut src,
        &raw mut subpel_params,
        &mut src_stride,
    );
    if (*inter_pred_params).comp_mode as u32 == UNIFORM_SINGLE as u32
        || (*inter_pred_params).comp_mode as u32 == UNIFORM_COMP as u32
    {
        av1_make_inter_predictor(
            src,
            src_stride,
            dst,
            dst_stride,
            inter_pred_params,
            &raw mut subpel_params,
        );
    } else {
        av1_make_masked_inter_predictor(
            src,
            src_stride,
            dst,
            dst_stride,
            inter_pred_params,
            &raw mut subpel_params,
        );
    }
}

// SAFETY: caller guarantees `cm`, `xd`, `mi`, and `mc_buf` are valid for this
// sub-8x8 chroma block and its neighbor MI entries are initialized.
#[inline]
unsafe fn build_inter_predictors_sub8x8(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    plane: i32,
    mi: *const MB_MODE_INFO,
    mi_x: i32,
    mi_y: i32,
    mc_buf: *mut *mut u8,
) {
    let bsize = (*mi).bsize;
    let pd = &raw mut (*xd).plane[plane as usize];
    let ss_x = (*pd).subsampling_x;
    let ss_y = (*pd).subsampling_y;
    let b4_w = block_size_wide[bsize as usize] as i32 >> ss_x;
    let b4_h = block_size_high[bsize as usize] as i32 >> ss_y;
    let plane_bsize = get_plane_block_size(bsize, ss_x, ss_y);
    let b8_w = block_size_wide[plane_bsize as usize] as i32;
    let b8_h = block_size_high[plane_bsize as usize] as i32;
    let is_compound = has_second_ref(mi);
    c_assert!(
        is_compound == 0,
        c"!is_compound",
        c"upstream/aom/av1/common/reconinter_template.inc",
        108,
        c"build_inter_predictors_sub8x8"
    );
    c_assert!(
        is_intrabc_block(mi) == 0,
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
    let mut row = row_start;
    let mut y = 0;
    while y < b8_h {
        let mut col = col_start;
        let mut x = 0;
        while x < b8_w {
            let this_mbmi = *(*xd).mi.offset((row * (*xd).mi_stride + col) as isize);
            let dst = (*pd).dst.buf.offset(((*pd).dst.stride * y + x) as isize);
            let ref_buf = get_ref_frame_buf(cm, (*this_mbmi).ref_frame[0]);
            let sf = get_ref_scale_factors_const(cm, (*this_mbmi).ref_frame[0]);
            let pre_buf = buf_2d {
                buf: ::core::ptr::null_mut(),
                buf0: if plane == 1 {
                    (*ref_buf).buf.c2rust_unnamed_4.c2rust_unnamed.u_buffer
                } else {
                    (*ref_buf).buf.c2rust_unnamed_4.c2rust_unnamed.v_buffer
                },
                width: (*ref_buf).buf.c2rust_unnamed_1.c2rust_unnamed.uv_crop_width,
                height: (*ref_buf)
                    .buf
                    .c2rust_unnamed_2
                    .c2rust_unnamed
                    .uv_crop_height,
                stride: (*ref_buf).buf.c2rust_unnamed_3.c2rust_unnamed.uv_stride,
            };
            let mv = (*this_mbmi).mv[0].as_mv;
            let mut inter_pred_params: InterPredParams = ::core::mem::zeroed();
            av1_init_inter_params(
                &raw mut inter_pred_params,
                b4_w,
                b4_h,
                pre_y + y,
                pre_x + x,
                ss_x,
                ss_y,
                (*xd).bd,
                is_cur_buf_hbd(xd),
                (*mi).use_intrabc() as i32,
                sf,
                &pre_buf,
                (*this_mbmi).interp_filters,
            );
            inter_pred_params.conv_params = get_conv_params_no_round(
                0,
                plane,
                ::core::ptr::null_mut(),
                0,
                is_compound,
                (*xd).bd,
            );
            build_one_inter_predictor(
                dst,
                (*pd).dst.stride,
                &mv,
                &raw mut inter_pred_params,
                xd,
                mi_x + x,
                mi_y + y,
                0,
                mc_buf,
            );
            col += 1;
            x += b4_w;
        }
        row += 1;
        y += b4_h;
    }
}

// SAFETY: caller guarantees `cm`, `xd`, `mi`, and `mc_buf` are valid for the
// inter prediction block of size `bw x bh`.
#[inline]
unsafe fn build_inter_predictors_8x8_and_bigger(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    plane: i32,
    mi: *const MB_MODE_INFO,
    build_for_obmc: i32,
    bw: i32,
    bh: i32,
    mi_x: i32,
    mi_y: i32,
    mc_buf: *mut *mut u8,
) {
    let is_compound = has_second_ref(mi);
    let is_intrabc = is_intrabc_block(mi);
    c_assert!(
        is_intrabc == 0 || is_compound == 0,
        c"IMPLIES(is_intrabc, !is_compound)",
        c"upstream/aom/av1/common/reconinter_template.inc",
        175,
        c"build_inter_predictors_8x8_and_bigger"
    );
    let pd = &raw mut (*xd).plane[plane as usize];
    let dst_buf = &raw mut (*pd).dst;
    let dst = (*dst_buf).buf;
    let mut is_global = [0i32; 2];
    for r in 0..(1 + is_compound as usize) {
        let wm = (*xd).global_motion.offset((*mi).ref_frame[r] as isize);
        is_global[r] = is_global_mv_block(mi, (*wm).wmtype);
    }
    let bsize = (*mi).bsize;
    let ss_x = (*pd).subsampling_x;
    let ss_y = (*pd).subsampling_y;
    let row_start = if block_size_high[bsize as usize] == 4 && ss_y != 0 && build_for_obmc == 0 {
        -1
    } else {
        0
    };
    let col_start = if block_size_wide[bsize as usize] == 4 && ss_x != 0 && build_for_obmc == 0 {
        -1
    } else {
        0
    };
    let pre_x = (mi_x + MI_SIZE * col_start) >> ss_x;
    let pre_y = (mi_y + MI_SIZE * row_start) >> ss_y;
    for ref_1 in 0..(1 + is_compound) {
        let sf = if is_intrabc != 0 {
            &(*cm).sf_identity
        } else {
            (*xd).block_ref_scale_factors[ref_1 as usize]
        };
        let pre_buf = if is_intrabc != 0 {
            dst_buf
        } else {
            &raw mut (*pd).pre[ref_1 as usize]
        };
        let mv = (*mi).mv[ref_1 as usize].as_mv;
        let warp_types = WarpTypesAllowed {
            global_warp_allowed: is_global[ref_1 as usize],
            local_warp_allowed: i32::from((*mi).motion_mode as i32 == WARPED_CAUSAL as i32),
        };
        let mut inter_pred_params: InterPredParams = ::core::mem::zeroed();
        av1_init_inter_params(
            &raw mut inter_pred_params,
            bw,
            bh,
            pre_y,
            pre_x,
            ss_x,
            ss_y,
            (*xd).bd,
            is_cur_buf_hbd(xd),
            (*mi).use_intrabc() as i32,
            sf,
            pre_buf,
            (*mi).interp_filters,
        );
        if is_compound != 0 {
            av1_init_comp_mode(&raw mut inter_pred_params);
        }
        inter_pred_params.conv_params = get_conv_params_no_round(
            ref_1,
            plane,
            (*xd).tmp_conv_dst,
            MAX_SB_SIZE,
            is_compound,
            (*xd).bd,
        );
        av1_dist_wtd_comp_weight_assign(
            cm,
            mi,
            &raw mut inter_pred_params.conv_params.fwd_offset,
            &raw mut inter_pred_params.conv_params.bck_offset,
            &raw mut inter_pred_params.conv_params.use_dist_wtd_comp_avg,
            is_compound,
        );
        if build_for_obmc == 0 {
            av1_init_warp_params(&raw mut inter_pred_params, &warp_types, ref_1, xd, mi);
        }
        if is_masked_compound_type((*mi).interinter_comp.type_0) != 0 {
            inter_pred_params.sb_type = (*mi).bsize;
            inter_pred_params.mask_comp = (*mi).interinter_comp;
            if ref_1 == 1 {
                inter_pred_params.conv_params.do_average = 0;
                inter_pred_params.comp_mode = MASK_COMP;
            }
            inter_pred_params.mask_comp.seg_mask = (*xd).seg_mask;
        }
        build_one_inter_predictor(
            dst,
            (*dst_buf).stride,
            &mv,
            &raw mut inter_pred_params,
            xd,
            mi_x,
            mi_y,
            ref_1,
            mc_buf,
        );
    }
}

// SAFETY: caller guarantees `cm`, `dcb`, and `mi` are valid for inter prediction.
unsafe fn dec_build_inter_predictors(
    cm: *const AV1_COMMON,
    dcb: *mut DecoderCodingBlock,
    plane: i32,
    mi: *const MB_MODE_INFO,
    build_for_obmc: i32,
    bw: i32,
    bh: i32,
    mi_x: i32,
    mi_y: i32,
) {
    let xd = &raw mut (*dcb).xd;
    let mc_buf = (*dcb).mc_buf.as_mut_ptr();
    if is_sub8x8_inter(xd, plane, (*mi).bsize, is_intrabc_block(mi), build_for_obmc) {
        c_assert!(
            bw < 8 || bh < 8,
            c"bw < 8 || bh < 8",
            c"upstream/aom/av1/common/reconinter_template.inc",
            249,
            c"build_inter_predictors"
        );
        build_inter_predictors_sub8x8(cm, xd, plane, mi, mi_x, mi_y, mc_buf);
    } else {
        build_inter_predictors_8x8_and_bigger(
            cm,
            xd,
            plane,
            mi,
            build_for_obmc,
            bw,
            bh,
            mi_x,
            mi_y,
            mc_buf,
        );
    }
}

// SAFETY: caller guarantees `cm` and `dcb` are valid for inter prediction of `bsize`.
#[inline]
unsafe fn dec_build_inter_predictor(
    cm: *const AV1_COMMON,
    dcb: *mut DecoderCodingBlock,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
) {
    let xd = &raw mut (*dcb).xd;
    let num_planes = av1_num_planes(cm);
    for plane in 0..num_planes {
        if plane != 0 && !(*xd).is_chroma_ref {
            break;
        }
        dec_build_inter_predictors(
            cm,
            dcb,
            plane,
            *(*xd).mi,
            0,
            (*xd).plane[plane as usize].width as i32,
            (*xd).plane[plane as usize].height as i32,
            mi_col * MI_SIZE,
            mi_row * MI_SIZE,
        );
        if is_interintra_pred(*(*xd).mi) != 0 {
            let mut ctx = BUFFER_SET {
                plane: [
                    (*xd).plane[0].dst.buf,
                    (*xd).plane[1].dst.buf,
                    (*xd).plane[2].dst.buf,
                ],
                stride: [
                    (*xd).plane[0].dst.stride,
                    (*xd).plane[1].dst.stride,
                    (*xd).plane[2].dst.stride,
                ],
            };
            av1_build_interintra_predictor(
                cm,
                xd,
                (*xd).plane[plane as usize].dst.buf,
                (*xd).plane[plane as usize].dst.stride,
                &raw mut ctx,
                plane,
                bsize,
            );
        }
    }
}

// SAFETY: OBMC callback invoked by `foreach_overlappable_nb_above` with valid
// `xd`, `above_mbmi`, and `fun_ctxt` pointing to `build_prediction_ctxt`.
#[inline]
unsafe extern "C-unwind" fn dec_build_prediction_by_above_pred(
    xd: *mut MACROBLOCKD,
    _rel_mi_row: i32,
    rel_mi_col: i32,
    op_mi_size: u8,
    _dir: i32,
    above_mbmi: *mut MB_MODE_INFO,
    fun_ctxt: *mut ::core::ffi::c_void,
    num_planes: i32,
) {
    let ctxt = fun_ctxt.cast::<build_prediction_ctxt>();
    let mut backup_mbmi = *above_mbmi;
    av1_setup_build_prediction_by_above_pred(
        xd,
        rel_mi_col,
        op_mi_size,
        &raw mut backup_mbmi,
        ctxt,
        num_planes,
    );
    let mi_x = ((*xd).mi_col + rel_mi_col) << MI_SIZE_LOG2;
    let mi_y = (*xd).mi_row << MI_SIZE_LOG2;
    let bsize = (**(*xd).mi).bsize;
    for j in 0..num_planes {
        let pd = &raw const (*xd).plane[j as usize];
        let bw = (op_mi_size as i32 * MI_SIZE) >> (*pd).subsampling_x;
        let bh = clamp(
            block_size_high[bsize as usize] as i32 >> ((*pd).subsampling_y + 1),
            4,
            block_size_high[BLOCK_64X64 as usize] as i32 >> ((*pd).subsampling_y + 1),
        );
        if av1_skip_u4x4_pred_in_obmc(bsize, pd, 0) == 0 {
            dec_build_inter_predictors(
                (*ctxt).cm,
                (*ctxt).dcb.cast::<DecoderCodingBlock>(),
                j,
                &raw mut backup_mbmi,
                1,
                bw,
                bh,
                mi_x,
                mi_y,
            );
        }
    }
}

// SAFETY: OBMC callback invoked by `foreach_overlappable_nb_left` with valid
// `xd`, `left_mbmi`, and `fun_ctxt` pointing to `build_prediction_ctxt`.
#[inline]
unsafe extern "C-unwind" fn dec_build_prediction_by_left_pred(
    xd: *mut MACROBLOCKD,
    rel_mi_row: i32,
    _rel_mi_col: i32,
    op_mi_size: u8,
    _dir: i32,
    left_mbmi: *mut MB_MODE_INFO,
    fun_ctxt: *mut ::core::ffi::c_void,
    num_planes: i32,
) {
    let ctxt = fun_ctxt.cast::<build_prediction_ctxt>();
    let mut backup_mbmi = *left_mbmi;
    av1_setup_build_prediction_by_left_pred(
        xd,
        rel_mi_row,
        op_mi_size,
        &raw mut backup_mbmi,
        ctxt,
        num_planes,
    );
    let mi_x = (*xd).mi_col << MI_SIZE_LOG2;
    let mi_y = ((*xd).mi_row + rel_mi_row) << MI_SIZE_LOG2;
    let bsize = (**(*xd).mi).bsize;
    for j in 0..num_planes {
        let pd = &raw const (*xd).plane[j as usize];
        let bw = clamp(
            block_size_wide[bsize as usize] as i32 >> ((*pd).subsampling_x + 1),
            4,
            block_size_wide[BLOCK_64X64 as usize] as i32 >> ((*pd).subsampling_x + 1),
        );
        let bh = ((op_mi_size as i32) << MI_SIZE_LOG2) >> (*pd).subsampling_y;
        if av1_skip_u4x4_pred_in_obmc(bsize, pd, 1) == 0 {
            dec_build_inter_predictors(
                (*ctxt).cm,
                (*ctxt).dcb.cast::<DecoderCodingBlock>(),
                j,
                &raw mut backup_mbmi,
                1,
                bw,
                bh,
                mi_x,
                mi_y,
            );
        }
    }
}

// SAFETY: caller guarantees `cm` and `dcb` are valid and `(*dcb).xd.tmp_obmc_bufs`
// are allocated for OBMC blending.
#[inline]
unsafe fn dec_build_obmc_inter_predictors_sb(cm: *const AV1_COMMON, dcb: *mut DecoderCodingBlock) {
    let num_planes = av1_num_planes(cm);
    let mut dst_buf1 = [::core::ptr::null_mut::<u8>(); 3];
    let mut dst_buf2 = [::core::ptr::null_mut::<u8>(); 3];
    let mut dst_stride1 = [MAX_SB_SIZE; 3];
    let mut dst_stride2 = [MAX_SB_SIZE; 3];
    let mut dst_width1 = [MAX_SB_SIZE; 3];
    let mut dst_width2 = [MAX_SB_SIZE; 3];
    let mut dst_height1 = [MAX_SB_SIZE; 3];
    let mut dst_height2 = [MAX_SB_SIZE; 3];
    let xd = &raw mut (*dcb).xd;
    av1_setup_obmc_dst_bufs(xd, dst_buf1.as_mut_ptr(), dst_buf2.as_mut_ptr());

    let bsize = (**(*xd).mi).bsize;
    if (*xd).up_available {
        let this_height = (*xd).height as i32 * MI_SIZE;
        let pred_height = (this_height / 2).min(32);
        (*xd).mb_to_bottom_edge += (this_height - pred_height) * 8;
        let mut ctxt = build_prediction_ctxt {
            cm,
            tmp_buf: dst_buf1.as_mut_ptr(),
            tmp_width: dst_width1.as_mut_ptr(),
            tmp_height: dst_height1.as_mut_ptr(),
            tmp_stride: dst_stride1.as_mut_ptr(),
            mb_to_far_edge: (*xd).mb_to_right_edge,
            dcb: dcb.cast::<::core::ffi::c_void>(),
        };
        foreach_overlappable_nb_above(
            cm,
            xd,
            max_neighbor_obmc[mi_size_wide_log2[bsize as usize] as usize],
            Some(dec_build_prediction_by_above_pred),
            (&raw mut ctxt).cast::<::core::ffi::c_void>(),
        );
        (*xd).mb_to_left_edge = -((*xd).mi_col * (1 << 2) * 8);
        (*xd).mb_to_right_edge = ctxt.mb_to_far_edge;
        (*xd).mb_to_bottom_edge -= (this_height - pred_height) * 8;
    }

    if (*xd).left_available {
        let this_width = (*xd).width as i32 * MI_SIZE;
        let pred_width = (this_width / 2).min(32);
        (*xd).mb_to_right_edge += (this_width - pred_width) * 8;
        let mut ctxt = build_prediction_ctxt {
            cm,
            tmp_buf: dst_buf2.as_mut_ptr(),
            tmp_width: dst_width2.as_mut_ptr(),
            tmp_height: dst_height2.as_mut_ptr(),
            tmp_stride: dst_stride2.as_mut_ptr(),
            mb_to_far_edge: (*xd).mb_to_bottom_edge,
            dcb: dcb.cast::<::core::ffi::c_void>(),
        };
        foreach_overlappable_nb_left(
            cm,
            xd,
            max_neighbor_obmc[mi_size_high_log2[bsize as usize] as usize],
            Some(dec_build_prediction_by_left_pred),
            (&raw mut ctxt).cast::<::core::ffi::c_void>(),
        );
        (*xd).mb_to_top_edge = -((*xd).mi_row * (1 << 2) * 8);
        (*xd).mb_to_right_edge -= (this_width - pred_width) * 8;
        (*xd).mb_to_bottom_edge = ctxt.mb_to_far_edge;
    }

    av1_setup_dst_planes(
        (*xd).plane.as_mut_ptr(),
        bsize,
        &raw mut (*(*cm).cur_frame).buf,
        (*xd).mi_row,
        (*xd).mi_col,
        0,
        num_planes,
    );
    av1_build_obmc_inter_prediction(
        cm,
        xd,
        dst_buf1.as_mut_ptr(),
        dst_stride1.as_mut_ptr(),
        dst_buf2.as_mut_ptr(),
        dst_stride2.as_mut_ptr(),
    );
}

// SAFETY: caller guarantees `cm` and `xd` are valid for the current inter block.
#[inline]
unsafe extern "C-unwind" fn cfl_store_inter_block(cm: *mut AV1_COMMON, xd: *mut MACROBLOCKD) {
    let mbmi = *(*xd).mi;
    if store_cfl_required(cm, xd) != 0 {
        cfl_store_block(xd, (*mbmi).bsize, (*mbmi).tx_size);
    }
}

// SAFETY: caller guarantees `cm` and `dcb` are valid for the current inter block.
#[inline]
unsafe extern "C-unwind" fn predict_inter_block(
    cm: *mut AV1_COMMON,
    dcb: *mut DecoderCodingBlock,
    bsize: BLOCK_SIZE,
) {
    let xd = &raw mut (*dcb).xd;
    let mbmi = *(*xd).mi;
    let num_planes = av1_num_planes(cm);
    let mi_row = (*xd).mi_row;
    let mi_col = (*xd).mi_col;
    for ref_0 in 0..(1 + has_second_ref(mbmi)) {
        let frame = (*mbmi).ref_frame[ref_0 as usize];
        if (frame as i32) < LAST_FRAME as i32 {
            c_assert!(
                is_intrabc_block(mbmi) != 0,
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
            let ref_buf = get_ref_frame_buf(cm, frame);
            let ref_sf = get_ref_scale_factors_const(cm, frame);
            (*xd).block_ref_scale_factors[ref_0 as usize] = ref_sf;
            av1_setup_pre_planes(
                xd,
                ref_0,
                &(*ref_buf).buf,
                mi_row,
                mi_col,
                ref_sf,
                num_planes,
            );
        }
    }
    dec_build_inter_predictor(cm, dcb, mi_row, mi_col, bsize);
    if (*mbmi).motion_mode as i32 == OBMC_CAUSAL as i32 {
        dec_build_obmc_inter_predictors_sb(cm, dcb);
    }
}

// SAFETY: palette visitor callback invoked by `av1_visit_palette` with valid `xd`.
#[inline]
unsafe extern "C-unwind" fn set_color_index_map_offset(
    xd: *mut MACROBLOCKD,
    plane: i32,
    _r: *mut aom_reader,
) {
    let mut plane_width = 0;
    let mut plane_height = 0;
    let mbmi = *(*xd).mi;
    av1_get_block_dimensions(
        (*mbmi).bsize,
        plane,
        xd,
        &raw mut plane_width,
        &raw mut plane_height,
        ::core::ptr::null_mut(),
        ::core::ptr::null_mut(),
    );
    (*xd).color_index_map_offset[plane as usize] =
        ((*xd).color_index_map_offset[plane as usize] as i32 + plane_width * plane_height) as u16;
}

// SAFETY: caller guarantees `pbi`, `td`, and `r` are valid for this tile worker's block.
#[inline]
unsafe fn decode_token_recon_block(
    pbi: *mut AV1Decoder,
    td: *mut ThreadData,
    r: *mut aom_reader,
    bsize: BLOCK_SIZE,
) {
    let cm = &raw mut (*pbi).common;
    let dcb = &raw mut (*td).dcb;
    let xd = &raw mut (*dcb).xd;
    let num_planes = av1_num_planes(cm);
    let mbmi = *(*xd).mi;
    if is_inter_block(mbmi) == 0 {
        c_assert!(
            bsize == get_plane_block_size(bsize, (*xd).plane[0].subsampling_x, (*xd).plane[0].subsampling_y),
            c"bsize == get_plane_block_size(bsize, xd->plane[0].subsampling_x, xd->plane[0].subsampling_y)",
            c"upstream/aom/av1/decoder/decodeframe.c",
            926,
            c"decode_token_recon_block"
        );
        let max_blocks_wide = max_block_wide(xd, bsize, 0);
        let max_blocks_high = max_block_high(xd, bsize, 0);
        let mu_blocks_wide = max_blocks_wide.min(mi_size_wide[BLOCK_64X64 as usize] as i32);
        let mu_blocks_high = max_blocks_high.min(mi_size_high[BLOCK_64X64 as usize] as i32);
        let mut row = 0;
        while row < max_blocks_high {
            let mut col = 0;
            while col < max_blocks_wide {
                for plane in 0..num_planes {
                    if plane != 0 && !(*xd).is_chroma_ref {
                        break;
                    }
                    let pd = &raw const (*xd).plane[plane as usize];
                    let ss_x = (*pd).subsampling_x;
                    let ss_y = (*pd).subsampling_y;
                    let tx_size = av1_get_tx_size(plane, xd);
                    let stepr = tx_size_high_unit[tx_size as usize];
                    let stepc = tx_size_wide_unit[tx_size as usize];
                    let unit_height =
                        ((mu_blocks_high + row).min(max_blocks_high) + ((1 << ss_y) >> 1)) >> ss_y;
                    let unit_width =
                        ((mu_blocks_wide + col).min(max_blocks_wide) + ((1 << ss_x) >> 1)) >> ss_x;
                    let mut blk_row = row >> ss_y;
                    while blk_row < unit_height {
                        let mut blk_col = col >> ss_x;
                        while blk_col < unit_width {
                            ((*td).read_coeffs_tx_intra_block_visit)
                                .expect("non-null function pointer")(
                                cm, dcb, r, plane, blk_row, blk_col, tx_size,
                            );
                            ((*td).predict_and_recon_intra_block_visit)
                                .expect("non-null function pointer")(
                                cm, dcb, r, plane, blk_row, blk_col, tx_size,
                            );
                            core::advance_cb_offsets(
                                &mut (*dcb).cb_offset,
                                &mut (*dcb).txb_offset,
                                tx_size,
                                plane as usize,
                            );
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
        ((*td).predict_inter_block_visit).expect("non-null function pointer")(cm, dcb, bsize);
        if (*mbmi).skip_txfm == 0 {
            let mut eobtotal = 0;
            let max_blocks_wide = max_block_wide(xd, bsize, 0);
            let max_blocks_high = max_block_high(xd, bsize, 0);
            c_assert!(
                BLOCK_64X64 == get_plane_block_size(BLOCK_64X64, (*xd).plane[0].subsampling_x, (*xd).plane[0].subsampling_y),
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
                    for plane in 0..num_planes {
                        if plane != 0 && !(*xd).is_chroma_ref {
                            break;
                        }
                        let pd = &raw const (*xd).plane[plane as usize];
                        let ss_x = (*pd).subsampling_x;
                        let ss_y = (*pd).subsampling_y;
                        let plane_bsize = get_plane_block_size(bsize, ss_x, ss_y);
                        let max_tx_size = get_vartx_max_txsize(xd, plane_bsize, plane);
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
                                decode_reconstruct_tx(
                                    cm,
                                    td,
                                    r,
                                    mbmi,
                                    plane,
                                    plane_bsize,
                                    blk_row,
                                    blk_col,
                                    block,
                                    max_tx_size as TX_SIZE,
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
        ((*td).cfl_store_inter_block_visit).expect("non-null function pointer")(cm, xd);
    }
    av1_visit_palette(pbi, xd, r, Some(set_color_index_map_offset));
}

// SAFETY: caller guarantees `xd`, `mbmi`, and `r` are valid for the current block.
#[inline]
unsafe fn read_tx_size_vartx(
    xd: *mut MACROBLOCKD,
    mbmi: *mut MB_MODE_INFO,
    tx_size: TX_SIZE,
    depth: i32,
    blk_row: i32,
    blk_col: i32,
    r: *mut aom_reader,
) {
    let bsize = (*mbmi).bsize;
    if blk_row >= max_block_high(xd, bsize, 0) || blk_col >= max_block_wide(xd, bsize, 0) {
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

    let commit_tx =
        |xd: *mut MACROBLOCKD, mbmi: *mut MB_MODE_INFO, final_tx: TX_SIZE, split_tx: TX_SIZE| {
            core::set_inter_tx_size(
                &mut (*mbmi).inter_tx_size,
                stride_log2,
                tx_w_log2,
                tx_h_log2,
                txs,
                split_tx,
                final_tx,
                blk_row,
                blk_col,
            );
            (*mbmi).tx_size = final_tx;
            txfm_partition_update(
                (*xd).above_txfm_context.offset(blk_col as isize),
                (*xd).left_txfm_context.offset(blk_row as isize),
                final_tx,
                split_tx,
            );
        };

    if depth == MAX_VARTX_DEPTH {
        commit_tx(xd, mbmi, tx_size, tx_size);
        return;
    }
    let ctx = txfm_partition_context(
        (*xd).above_txfm_context.offset(blk_col as isize),
        (*xd).left_txfm_context.offset(blk_row as isize),
        bsize,
        tx_size,
    ) as usize;
    let is_split = {
        let allow_update_cdf = (*r).allow_update_cdf != 0;
        let (ec, buf) = reader_parts(r);
        let mut reader = core::TileSymbolReader::new(ec, buf, allow_update_cdf);
        let ec_ctx = &mut *(*xd).tile_ctx;
        reader.read_symbol(&mut ec_ctx.txfm_partition_cdf[ctx], 2)
    };
    if is_split != 0 {
        let sub_txs = sub_tx_size_map[tx_size as usize];
        let bsw = tx_size_wide_unit[sub_txs as usize];
        let bsh = tx_size_high_unit[sub_txs as usize];
        if sub_txs as i32 == TX_4X4 as i32 {
            commit_tx(xd, mbmi, sub_txs, tx_size);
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
                read_tx_size_vartx(
                    xd,
                    mbmi,
                    sub_txs,
                    depth + 1,
                    blk_row + row,
                    blk_col + col,
                    r,
                );
                col += bsw;
            }
            row += bsh;
        }
    } else {
        commit_tx(xd, mbmi, tx_size, tx_size);
    }
}

// SAFETY: block visitor callback invoked during partition decoding with valid
// `pbi`, `td`, and `r`.
#[inline]
unsafe extern "C-unwind" fn parse_decode_block(
    pbi: *mut AV1Decoder,
    td: *mut ThreadData,
    mi_row: i32,
    mi_col: i32,
    r: *mut aom_reader,
    partition: PARTITION_TYPE,
    bsize: BLOCK_SIZE,
) {
    let dcb = &raw mut (*td).dcb;
    let xd = &raw mut (*dcb).xd;
    decode_mbmi_block(pbi, dcb, mi_row, mi_col, r, partition, bsize);
    av1_visit_palette(pbi, xd, r, Some(av1_decode_palette_tokens));
    let cm = &raw mut (*pbi).common;
    let num_planes = av1_num_planes(cm);
    let mbmi = *(*xd).mi;
    let inter_block_tx = is_inter_block(mbmi) != 0 || is_intrabc_block(mbmi) != 0;
    if (*cm).features.tx_mode as i32 == TX_MODE_SELECT as i32
        && block_signals_txsize(bsize) != 0
        && (*mbmi).skip_txfm == 0
        && inter_block_tx
        && (*xd).lossless[(*mbmi).segment_id() as usize] == 0
    {
        let max_tx_size = max_txsize_rect_lookup[bsize as usize];
        let bh = tx_size_high_unit[max_tx_size as usize];
        let bw = tx_size_wide_unit[max_tx_size as usize];
        let width = mi_size_wide[bsize as usize] as i32;
        let height = mi_size_high[bsize as usize] as i32;
        let mut idy = 0;
        while idy < height {
            let mut idx = 0;
            while idx < width {
                read_tx_size_vartx(xd, mbmi, max_tx_size, 0, idy, idx, r);
                idx += bw;
            }
            idy += bh;
        }
    } else {
        let lossless = (*xd).lossless[(*mbmi).segment_id() as usize] != 0;
        let tx_mode = (*cm).features.tx_mode;
        let allow_select_inter = (*mbmi).skip_txfm == 0;
        let tx_size_ctx = if !lossless
            && block_signals_txsize(bsize) != 0
            && (!inter_block_tx || allow_select_inter)
            && tx_mode as i32 == TX_MODE_SELECT as i32
        {
            get_tx_size_context(xd) as usize
        } else {
            0
        };
        let tx_size = {
            let allow_update_cdf = (*r).allow_update_cdf != 0;
            let (ec, buf) = reader_parts(r);
            let mut reader = core::TileSymbolReader::new(ec, buf, allow_update_cdf);
            let ec_ctx = &mut *(*xd).tile_ctx;
            core::read_tx_size_core(
                ec_ctx,
                &mut reader,
                bsize,
                tx_mode,
                lossless,
                inter_block_tx,
                allow_select_inter,
                tx_size_ctx,
            )
        };
        (*mbmi).tx_size = tx_size;
        if inter_block_tx {
            (*mbmi).inter_tx_size.fill(tx_size);
        }
        set_txfm_ctxs(
            tx_size,
            (*xd).width as i32,
            (*xd).height as i32,
            i32::from((*mbmi).skip_txfm != 0 && is_inter_block(mbmi) != 0),
            xd,
        );
    }
    if (*cm).delta_q_info.delta_q_present_flag != 0 {
        let qp = &(*cm).quant_params;
        let bd = (*(*cm).seq_params).bit_depth;
        for i in 0..MAX_SEGMENTS {
            let current_qindex = av1_get_qindex(&raw mut (*cm).seg, i, (*xd).current_base_qindex);
            for j in 0..num_planes {
                let (dc_dq, ac_dq) = if j == 0 {
                    (qp.y_dc_delta_q, 0)
                } else if j == 1 {
                    (qp.u_dc_delta_q, qp.u_ac_delta_q)
                } else {
                    (qp.v_dc_delta_q, qp.v_ac_delta_q)
                };
                (*xd).plane[j as usize].seg_dequant_QTX[i as usize][0] =
                    av1_dc_quant_QTX(current_qindex, dc_dq, bd);
                (*xd).plane[j as usize].seg_dequant_QTX[i as usize][1] =
                    av1_ac_quant_QTX(current_qindex, ac_dq, bd);
            }
        }
    }
    if (*mbmi).skip_txfm != 0 {
        av1_reset_entropy_context(xd, bsize, num_planes);
    }
    decode_token_recon_block(pbi, td, r, bsize);
}

// SAFETY: block visitor callback invoked during row-MT decode phase with valid
// `pbi`, `td`, and `r`.
#[inline]
unsafe extern "C-unwind" fn decode_block(
    pbi: *mut AV1Decoder,
    td: *mut ThreadData,
    mi_row: i32,
    mi_col: i32,
    r: *mut aom_reader,
    _partition: PARTITION_TYPE,
    bsize: BLOCK_SIZE,
) {
    let cm = &raw mut (*pbi).common;
    let mi_params = &raw const (*cm).mi_params;
    let xd = &raw mut (*td).dcb.xd;
    let bw = mi_size_wide[bsize as usize] as i32;
    let bh = mi_size_high[bsize as usize] as i32;
    let num_planes = av1_num_planes(cm);
    let offset = mi_row * (*mi_params).mi_stride + mi_col;
    (*xd).mi = (*mi_params).mi_grid_base.offset(offset as isize);
    (*xd).tx_type_map = (*mi_params).tx_type_map.offset(offset as isize);
    (*xd).tx_type_map_stride = (*mi_params).mi_stride;
    set_plane_n4(xd, bw, bh, num_planes);
    set_mi_row_col(
        xd,
        &raw const (*xd).tile,
        mi_row,
        bh,
        mi_col,
        bw,
        (*mi_params).mi_rows,
        (*mi_params).mi_cols,
    );
    av1_setup_dst_planes(
        (*xd).plane.as_mut_ptr(),
        bsize,
        &raw mut (*(*cm).cur_frame).buf,
        mi_row,
        mi_col,
        0,
        num_planes,
    );
    decode_token_recon_block(pbi, td, r, bsize);
}

// SAFETY: caller guarantees `pbi`, `td`, and `reader` are valid for this tile
// worker's superblock at `(mi_row, mi_col)`.
#[inline]
unsafe fn decode_partition(
    pbi: *mut AV1Decoder,
    td: *mut ThreadData,
    mi_row: i32,
    mi_col: i32,
    reader: *mut aom_reader,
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
    let cm = &raw mut (*pbi).common;
    let xd = &raw mut (*td).dcb.xd;
    let mi_rows = (*cm).mi_params.mi_rows;
    let mi_cols = (*cm).mi_params.mi_cols;
    if mi_row >= mi_rows || mi_col >= mi_cols {
        return;
    }
    let bw = mi_size_wide[bsize as usize] as i32;
    let hbs = bw >> 1;
    let quarter_step = bw / 4;
    let bsize2 = get_partition_subsize(bsize, PARTITION_SPLIT as PARTITION_TYPE);
    let has_rows = mi_row + hbs < mi_rows;
    let has_cols = mi_col + hbs < mi_cols;

    static BLOCK_VISIT: [block_visitor_fn_t; 4] = [
        None,
        Some(parse_decode_block),
        Some(decode_block),
        Some(parse_decode_block),
    ];
    let visit = BLOCK_VISIT[parse_decode_flag as usize].expect("non-null function pointer");

    let partition = if parse_decode_flag & 1 != 0 {
        let num_planes = av1_num_planes(cm);
        for plane in 0..num_planes {
            let rsi = &raw const (*cm).rst_info[plane as usize];
            if (*rsi).frame_restoration_type as u32 != RESTORE_NONE as u32 {
                let mut rcol0 = 0;
                let mut rcol1 = 0;
                let mut rrow0 = 0;
                let mut rrow1 = 0;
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
                    let rstride = (*rsi).horz_units;
                    let allow_update_cdf = (*reader).allow_update_cdf != 0;
                    for rrow in rrow0..rrow1 {
                        for rcol in rcol0..rcol1 {
                            let rui =
                                &mut *(*rsi).unit_info.offset((rcol + rrow * rstride) as isize);
                            let (ec, buf) = reader_parts(reader);
                            let mut sr = core::TileSymbolReader::new(ec, buf, allow_update_cdf);
                            let tile_ctx = &mut *(*xd).tile_ctx;
                            core::loop_restoration_read_unit_coeffs(
                                (*rsi).frame_restoration_type,
                                (*cm).features.all_lossless,
                                plane,
                                rui,
                                &mut (*xd).wiener_info[plane as usize],
                                &mut (*xd).sgrproj_info[plane as usize],
                                tile_ctx,
                                &mut sr,
                            );
                        }
                    }
                }
            }
        }
        if (bsize as i32) < BLOCK_8X8 as i32 {
            PARTITION_NONE as PARTITION_TYPE
        } else {
            let ctx = partition_plane_context(xd, mi_row, mi_col, bsize);
            let allow_update_cdf = (*reader).allow_update_cdf != 0;
            let (ec, buf) = reader_parts(reader);
            let mut sr = core::TileSymbolReader::new(ec, buf, allow_update_cdf);
            let ec_ctx = &mut *(*xd).tile_ctx;
            core::read_partition_core(ec_ctx, &mut sr, ctx, has_rows, has_cols, bsize)
        }
    } else {
        get_partition(cm, mi_row, mi_col, bsize)
    };

    let subsize = get_partition_subsize(bsize, partition);
    if subsize as i32 == BLOCK_INVALID as i32 {
        (*xd).mi_row = mi_row;
        aom_internal_error(
            (*xd).error_info,
            AOM_CODEC_CORRUPT_FRAME,
            b"Partition is invalid for block size %dx%d\0"
                .as_ptr()
                .cast::<::core::ffi::c_char>(),
            block_size_wide[bsize as usize] as i32,
            block_size_high[bsize as usize] as i32,
        );
    }
    let pd_u = &raw const (*xd).plane[1];
    if get_plane_block_size(subsize, (*pd_u).subsampling_x, (*pd_u).subsampling_y) as i32
        == BLOCK_INVALID as i32
    {
        (*xd).mi_row = mi_row;
        aom_internal_error(
            (*xd).error_info,
            AOM_CODEC_CORRUPT_FRAME,
            b"Block size %dx%d invalid with this subsampling mode\0"
                .as_ptr()
                .cast::<::core::ffi::c_char>(),
            block_size_wide[subsize as usize] as i32,
            block_size_high[subsize as usize] as i32,
        );
    }

    match partition as u32 {
        PARTITION_NONE => visit(pbi, td, mi_row, mi_col, reader, partition, subsize),
        PARTITION_HORZ => {
            visit(pbi, td, mi_row, mi_col, reader, partition, subsize);
            if has_rows {
                visit(pbi, td, mi_row + hbs, mi_col, reader, partition, subsize);
            }
        }
        PARTITION_VERT => {
            visit(pbi, td, mi_row, mi_col, reader, partition, subsize);
            if has_cols {
                visit(pbi, td, mi_row, mi_col + hbs, reader, partition, subsize);
            }
        }
        PARTITION_SPLIT => {
            decode_partition(pbi, td, mi_row, mi_col, reader, subsize, parse_decode_flag);
            decode_partition(
                pbi,
                td,
                mi_row,
                mi_col + hbs,
                reader,
                subsize,
                parse_decode_flag,
            );
            decode_partition(
                pbi,
                td,
                mi_row + hbs,
                mi_col,
                reader,
                subsize,
                parse_decode_flag,
            );
            decode_partition(
                pbi,
                td,
                mi_row + hbs,
                mi_col + hbs,
                reader,
                subsize,
                parse_decode_flag,
            );
        }
        PARTITION_HORZ_A => {
            visit(pbi, td, mi_row, mi_col, reader, partition, bsize2);
            visit(pbi, td, mi_row, mi_col + hbs, reader, partition, bsize2);
            visit(pbi, td, mi_row + hbs, mi_col, reader, partition, subsize);
        }
        PARTITION_HORZ_B => {
            visit(pbi, td, mi_row, mi_col, reader, partition, subsize);
            visit(pbi, td, mi_row + hbs, mi_col, reader, partition, bsize2);
            visit(
                pbi,
                td,
                mi_row + hbs,
                mi_col + hbs,
                reader,
                partition,
                bsize2,
            );
        }
        PARTITION_VERT_A => {
            visit(pbi, td, mi_row, mi_col, reader, partition, bsize2);
            visit(pbi, td, mi_row + hbs, mi_col, reader, partition, bsize2);
            visit(pbi, td, mi_row, mi_col + hbs, reader, partition, subsize);
        }
        PARTITION_VERT_B => {
            visit(pbi, td, mi_row, mi_col, reader, partition, subsize);
            visit(pbi, td, mi_row, mi_col + hbs, reader, partition, bsize2);
            visit(
                pbi,
                td,
                mi_row + hbs,
                mi_col + hbs,
                reader,
                partition,
                bsize2,
            );
        }
        PARTITION_HORZ_4 => {
            for i in 0..4 {
                let this_mi_row = mi_row + i * quarter_step;
                if i > 0 && this_mi_row >= mi_rows {
                    break;
                }
                visit(pbi, td, this_mi_row, mi_col, reader, partition, subsize);
            }
        }
        PARTITION_VERT_4 => {
            for i in 0..4 {
                let this_mi_col = mi_col + i * quarter_step;
                if i > 0 && this_mi_col >= mi_cols {
                    break;
                }
                visit(pbi, td, mi_row, this_mi_col, reader, partition, subsize);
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
        update_ext_partition_context(xd, mi_row, mi_col, subsize, bsize, partition);
    }
}

// SAFETY: caller guarantees `xd`, `data..data_end`, `error_info`, and `r` are valid.
#[inline]
unsafe fn setup_bool_decoder(
    xd: *mut MACROBLOCKD,
    data: *const u8,
    data_end: *const u8,
    read_size: usize,
    error_info: *mut aom_internal_error_info,
    r: *mut aom_reader,
    allow_update_cdf: u8,
) {
    if !read_is_valid(data, read_size, data_end) {
        (*xd).mi_row = (*xd).tile.mi_row_start;
        aom_internal_error(
            error_info,
            AOM_CODEC_CORRUPT_FRAME,
            b"Truncated packet or corrupt tile length\0"
                .as_ptr()
                .cast::<::core::ffi::c_char>(),
        );
    }
    if aom_reader_init(r, data, read_size) != 0 {
        (*xd).mi_row = (*xd).tile.mi_row_start;
        aom_internal_error(
            error_info,
            AOM_CODEC_MEM_ERROR,
            b"Failed to allocate bool decoder %d\0"
                .as_ptr()
                .cast::<::core::ffi::c_char>(),
            1,
        );
    }
    (*r).allow_update_cdf = allow_update_cdf;
}

// SAFETY: caller guarantees `cm` and `rb` are valid during single-threaded frame header parsing.
#[inline]
unsafe fn setup_segmentation(cm: *mut AV1_COMMON, rb: *mut aom_read_bit_buffer) {
    let seg = &raw mut (*cm).seg;
    (*seg).update_map = 0;
    (*seg).update_data = 0;
    (*seg).temporal_update = 0;
    (*seg).enabled = aom_rb_read_bit(rb) as u8;
    if (*seg).enabled == 0 {
        if !(*(*cm).cur_frame).seg_map.is_null() {
            ::core::ptr::write_bytes(
                (*(*cm).cur_frame).seg_map,
                0,
                ((*(*cm).cur_frame).mi_rows * (*(*cm).cur_frame).mi_cols) as usize,
            );
        }
        ::core::ptr::write_bytes(seg, 0, 1);
        segfeatures_copy(&raw mut (*(*cm).cur_frame).seg, seg);
        return;
    }
    if !(*cm).prev_frame.is_null()
        && (*cm).mi_params.mi_rows == (*(*cm).prev_frame).mi_rows
        && (*cm).mi_params.mi_cols == (*(*cm).prev_frame).mi_cols
    {
        (*cm).last_frame_seg_map = (*(*cm).prev_frame).seg_map;
    } else {
        (*cm).last_frame_seg_map = ::core::ptr::null_mut();
    }
    if (*cm).features.primary_ref_frame == PRIMARY_REF_NONE {
        (*seg).update_map = 1;
        (*seg).temporal_update = 0;
        (*seg).update_data = 1;
    } else {
        (*seg).update_map = aom_rb_read_bit(rb) as u8;
        (*seg).temporal_update = if (*seg).update_map != 0 {
            aom_rb_read_bit(rb) as u8
        } else {
            0
        };
        (*seg).update_data = aom_rb_read_bit(rb) as u8;
    }
    if (*seg).update_data != 0 {
        av1_clearall_segfeatures(seg);
        let (enabled, values) = with_bit_cursor(rb, |c| core::read_seg_features(c));
        for i in 0..(MAX_SEGMENTS as usize) {
            for j in 0..(SEG_LVL_MAX as usize) {
                if enabled[i][j] {
                    av1_enable_segfeature(seg, i as i32, j as SEG_LVL_FEATURES);
                }
                av1_set_segdata(seg, i as i32, j as SEG_LVL_FEATURES, values[i][j]);
            }
        }
        av1_calculate_segdata(seg);
    } else if !(*cm).prev_frame.is_null() {
        segfeatures_copy(seg, &raw mut (*(*cm).prev_frame).seg);
    }
    segfeatures_copy(&raw mut (*(*cm).cur_frame).seg, seg);
}

// SAFETY: caller guarantees `cm` and `rb` are valid during single-threaded frame header parsing.
#[inline]
unsafe fn setup_loopfilter(cm: *mut AV1_COMMON, rb: *mut aom_read_bit_buffer) {
    let num_planes = av1_num_planes(cm);
    if (*cm).features.allow_intrabc || (*cm).features.coded_lossless {
        av1_set_default_ref_deltas(&mut (*(*cm).cur_frame).ref_deltas);
        av1_set_default_mode_deltas(&mut (*(*cm).cur_frame).mode_deltas);
        return;
    }
    if !(*cm).prev_frame.is_null() {
        (*cm).lf.ref_deltas = (*(*cm).prev_frame).ref_deltas;
        (*cm).lf.mode_deltas = (*(*cm).prev_frame).mode_deltas;
    } else {
        av1_set_default_ref_deltas(&mut (*cm).lf.ref_deltas);
        av1_set_default_mode_deltas(&mut (*cm).lf.mode_deltas);
    }
    with_bit_cursor(rb, |cursor| {
        core::read_loopfilter_header(&mut (*cm).lf, num_planes, cursor);
    });
    (*(*cm).cur_frame).ref_deltas = (*cm).lf.ref_deltas;
    (*(*cm).cur_frame).mode_deltas = (*cm).lf.mode_deltas;
}

// SAFETY: caller guarantees `cm` and `xd` are valid and `(*cm).quant_params.giqmatrix`
// is initialized.
#[inline]
unsafe fn setup_segmentation_dequant(cm: *mut AV1_COMMON, xd: *mut MACROBLOCKD) {
    let bit_depth = (*(*cm).seq_params).bit_depth;
    let max_segments = if (*cm).seg.enabled != 0 {
        MAX_SEGMENTS as usize
    } else {
        1
    };
    let qp = &raw mut (*cm).quant_params;
    for i in 0..max_segments {
        let qindex = (*xd).qindex[i];
        (*qp).y_dequant_QTX[i][0] = av1_dc_quant_QTX(qindex, (*qp).y_dc_delta_q, bit_depth);
        (*qp).y_dequant_QTX[i][1] = av1_ac_quant_QTX(qindex, 0, bit_depth);
        (*qp).u_dequant_QTX[i][0] = av1_dc_quant_QTX(qindex, (*qp).u_dc_delta_q, bit_depth);
        (*qp).u_dequant_QTX[i][1] = av1_ac_quant_QTX(qindex, (*qp).u_ac_delta_q, bit_depth);
        (*qp).v_dequant_QTX[i][0] = av1_dc_quant_QTX(qindex, (*qp).v_dc_delta_q, bit_depth);
        (*qp).v_dequant_QTX[i][1] = av1_ac_quant_QTX(qindex, (*qp).v_ac_delta_q, bit_depth);
        let use_qm = av1_use_qmatrix(qp, xd, i as i32);
        let qm_y = if use_qm {
            (*qp).qmatrix_level_y
        } else {
            NUM_QM_LEVELS - 1
        } as usize;
        let qm_u = if use_qm {
            (*qp).qmatrix_level_u
        } else {
            NUM_QM_LEVELS - 1
        } as usize;
        let qm_v = if use_qm {
            (*qp).qmatrix_level_v
        } else {
            NUM_QM_LEVELS - 1
        } as usize;
        for j in 0..(TX_SIZES_ALL as usize) {
            c_assert!(
                !(*qp).giqmatrix[qm_y][AOM_PLANE_Y as usize][j].is_null()
                    || qm_y == (NUM_QM_LEVELS - 1) as usize,
                c"quant_params->giqmatrix[qmlevel][plane][tx_size] != NULL || qmlevel == NUM_QM_LEVELS - 1",
                c"upstream/aom/av1/decoder/decodeframe.c",
                1860,
                c"get_iqmatrix"
            );
            (*qp).y_iqmatrix[i][j] = (*qp).giqmatrix[qm_y][AOM_PLANE_Y as usize][j];
            (*qp).u_iqmatrix[i][j] = (*qp).giqmatrix[qm_u][AOM_PLANE_U as usize][j];
            (*qp).v_iqmatrix[i][j] = (*qp).giqmatrix[qm_v][AOM_PLANE_V as usize][j];
        }
    }
}

// SAFETY: caller guarantees `cm` and `rb` are valid during single-threaded frame header parsing.
#[inline]
unsafe fn setup_superres(
    cm: *mut AV1_COMMON,
    rb: *mut aom_read_bit_buffer,
    width: &mut i32,
    height: &mut i32,
) {
    (*cm).superres_upscaled_width = *width;
    (*cm).superres_upscaled_height = *height;
    if (*(*cm).seq_params).enable_superres == 0 {
        return;
    }
    if aom_rb_read_bit(rb) != 0 {
        let denom = aom_rb_read_literal(rb, SUPERRES_SCALE_BITS) + SUPERRES_SCALE_DENOMINATOR_MIN;
        (*cm).superres_scale_denominator = denom as u8;
        av1_calculate_scaled_superres_size(width, height, denom);
    } else {
        (*cm).superres_scale_denominator = SCALE_NUMERATOR as u8;
    }
}

// SAFETY: caller guarantees `cm` is valid with an active `error` `setjmp` target.
#[inline]
unsafe fn resize_context_buffers(
    cm: *mut AV1_COMMON,
    width: i32,
    height: i32,
    frame_size_limit: u32,
) {
    if frame_size_limit != 0 && (width as u64).wrapping_mul(height as u64) > frame_size_limit as u64
    {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_CORRUPT_FRAME,
            b"Dimensions of %dx%d beyond allowed size of %u.\0"
                .as_ptr()
                .cast::<::core::ffi::c_char>(),
            width,
            height,
            frame_size_limit,
        );
    }
    if (*cm).width != width || (*cm).height != height {
        let new_mi_rows = (height + 3) >> 2;
        let new_mi_cols = (width + 3) >> 2;
        if new_mi_cols > (*cm).mi_params.mi_cols || new_mi_rows > (*cm).mi_params.mi_rows {
            if av1_alloc_context_buffers(cm, width, height, BLOCK_4X4) != 0 {
                (*cm).width = 0;
                (*cm).height = 0;
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate context buffers\0"
                        .as_ptr()
                        .cast::<::core::ffi::c_char>(),
                );
            }
        } else {
            ((*cm).mi_params.set_mb_mi).expect("non-null function pointer")(
                &raw mut (*cm).mi_params,
                width,
                height,
                BLOCK_4X4,
            );
        }
        av1_init_mi_buffers(&raw mut (*cm).mi_params);
        (*cm).width = width;
        (*cm).height = height;
    }
    ensure_mv_buffer((*cm).cur_frame, cm);
    (*(*cm).cur_frame).width = (*cm).width;
    (*(*cm).cur_frame).height = (*cm).height;
}

// SAFETY: caller guarantees `cm` is valid and `(*cm).cur_frame` / `(*cm).buffer_pool` are live.
#[inline]
unsafe fn setup_buffer_pool(cm: *mut AV1_COMMON) {
    let pool = (*cm).buffer_pool;
    let seq = (*cm).seq_params;
    lock_buffer_pool(pool);
    if aom_realloc_frame_buffer(
        &raw mut (*(*cm).cur_frame).buf,
        (*cm).width,
        (*cm).height,
        (*seq).subsampling_x,
        (*seq).subsampling_y,
        (*seq).use_highbitdepth as i32,
        AOM_DEC_BORDER_IN_PIXELS,
        (*cm).features.byte_alignment,
        &raw mut (*(*cm).cur_frame).raw_frame_buffer,
        (*pool).get_fb_cb,
        (*pool).cb_priv,
        false,
        0,
    ) != 0
    {
        unlock_buffer_pool(pool);
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_MEM_ERROR,
            b"Failed to allocate frame buffer\0"
                .as_ptr()
                .cast::<::core::ffi::c_char>(),
        );
    }
    unlock_buffer_pool(pool);
    let buf = &raw mut (*(*cm).cur_frame).buf;
    (*buf).bit_depth = (*seq).bit_depth as u32;
    (*buf).color_primaries = (*seq).color_primaries;
    (*buf).transfer_characteristics = (*seq).transfer_characteristics;
    (*buf).matrix_coefficients = (*seq).matrix_coefficients;
    (*buf).monochrome = (*seq).monochrome;
    (*buf).chroma_sample_position = (*seq).chroma_sample_position;
    (*buf).color_range = (*seq).color_range as aom_color_range_t;
    (*buf).render_width = (*cm).render_width;
    (*buf).render_height = (*cm).render_height;
}

// SAFETY: caller guarantees `cm` and `rb` are valid during single-threaded header parsing.
#[inline]
unsafe fn setup_frame_size(
    cm: *mut AV1_COMMON,
    frame_size_override_flag: i32,
    frame_size_limit: u32,
    rb: *mut aom_read_bit_buffer,
) {
    let seq = (*cm).seq_params;
    let (mut width, mut height) = if frame_size_override_flag != 0 {
        let (w, h) = with_bit_cursor(rb, |cursor| {
            core::read_frame_size(cursor, (*seq).num_bits_width, (*seq).num_bits_height)
        });
        if w > (*seq).max_frame_width || h > (*seq).max_frame_height {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_CORRUPT_FRAME,
                b"Frame dimensions are larger than the maximum values\0"
                    .as_ptr()
                    .cast::<::core::ffi::c_char>(),
            );
        }
        (w, h)
    } else {
        ((*seq).max_frame_width, (*seq).max_frame_height)
    };
    setup_superres(cm, rb, &mut width, &mut height);
    resize_context_buffers(cm, width, height, frame_size_limit);
    let (rw, rh) = with_bit_cursor(rb, |cursor| {
        core::setup_render_size(
            (*cm).superres_upscaled_width,
            (*cm).superres_upscaled_height,
            cursor,
        )
    });
    (*cm).render_width = rw;
    (*cm).render_height = rh;
    setup_buffer_pool(cm);
}

// SAFETY: caller guarantees `cm` and `rb` are valid during single-threaded header parsing.
#[inline]
unsafe fn setup_frame_size_with_refs(
    cm: *mut AV1_COMMON,
    frame_size_limit: u32,
    rb: *mut aom_read_bit_buffer,
) {
    let mut width = 0;
    let mut height = 0;
    let mut found = false;
    for i in (LAST_FRAME as i32)..=(ALTREF_FRAME as i32) {
        if aom_rb_read_bit(rb) != 0 {
            let ref_buf = get_ref_frame_buf(cm, i as MV_REFERENCE_FRAME);
            if ref_buf.is_null() {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_CORRUPT_FRAME,
                    b"Invalid condition: invalid reference buffer\0"
                        .as_ptr()
                        .cast::<::core::ffi::c_char>(),
                );
            }
            let buf = &(*ref_buf).buf;
            width = buf.c2rust_unnamed_1.c2rust_unnamed.y_crop_width;
            height = buf.c2rust_unnamed_2.c2rust_unnamed.y_crop_height;
            (*cm).render_width = buf.render_width;
            (*cm).render_height = buf.render_height;
            setup_superres(cm, rb, &mut width, &mut height);
            resize_context_buffers(cm, width, height, frame_size_limit);
            found = true;
            break;
        }
    }
    let seq = (*cm).seq_params;
    if !found {
        let (w, h) = with_bit_cursor(rb, |cursor| {
            core::read_frame_size(cursor, (*seq).num_bits_width, (*seq).num_bits_height)
        });
        width = w;
        height = h;
        setup_superres(cm, rb, &mut width, &mut height);
        resize_context_buffers(cm, width, height, frame_size_limit);
        let (rw, rh) = with_bit_cursor(rb, |cursor| {
            core::setup_render_size(
                (*cm).superres_upscaled_width,
                (*cm).superres_upscaled_height,
                cursor,
            )
        });
        (*cm).render_width = rw;
        (*cm).render_height = rh;
    }
    if width <= 0 || height <= 0 {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_CORRUPT_FRAME,
            b"Invalid frame size\0"
                .as_ptr()
                .cast::<::core::ffi::c_char>(),
        );
    }
    let mut has_valid_ref = false;
    for i in (LAST_FRAME as i32)..=(ALTREF_FRAME as i32) {
        let rf = get_ref_frame_buf(cm, i as MV_REFERENCE_FRAME);
        if valid_ref_frame_size(
            (*rf).buf.c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
            (*rf).buf.c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
            width,
            height,
        ) != 0
        {
            has_valid_ref = true;
        }
    }
    if !has_valid_ref {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_CORRUPT_FRAME,
            b"Referenced frame has invalid size\0"
                .as_ptr()
                .cast::<::core::ffi::c_char>(),
        );
    }
    for i in (LAST_FRAME as i32)..=(ALTREF_FRAME as i32) {
        let rf = get_ref_frame_buf(cm, i as MV_REFERENCE_FRAME);
        if !core::valid_ref_frame_img_fmt(
            (*rf).buf.bit_depth as aom_bit_depth_t,
            (*rf).buf.subsampling_x,
            (*rf).buf.subsampling_y,
            (*seq).bit_depth,
            (*seq).subsampling_x,
            (*seq).subsampling_y,
        ) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_CORRUPT_FRAME,
                b"Referenced frame has incompatible color format\0"
                    .as_ptr()
                    .cast::<::core::ffi::c_char>(),
            );
        }
    }
    setup_buffer_pool(cm);
}

// SAFETY: caller guarantees `cm` points to an initialized `AV1_COMMON`.
pub unsafe extern "C-unwind" fn av1_set_single_tile_decoding_mode(cm: *mut AV1_COMMON) {
    (*cm).tiles.single_tile_decoding = core::compute_single_tile_decoding_mode(
        (*cm).tiles.large_scale,
        (*cm).features.coded_lossless,
        (*cm).features.all_lossless,
        &(*cm).lf,
        &(*cm).cdef_info,
        &(*cm).rst_info,
    );
}

// SAFETY: caller guarantees `pbi` and `rb` are valid during single-threaded header parsing.
#[inline]
unsafe fn read_tile_info(pbi: *mut AV1Decoder, rb: *mut aom_read_bit_buffer) {
    let cm = &raw mut (*pbi).common;
    let seq = (*cm).seq_params;
    let mib_log2 = (*seq).mib_size_log2;
    let width_sb = ((*cm).mi_params.mi_cols + (1 << mib_log2) - 1) >> mib_log2;
    let height_sb = ((*cm).mi_params.mi_rows + (1 << mib_log2) - 1) >> mib_log2;
    av1_get_tile_limits(cm);
    with_bit_cursor(rb, |cursor| {
        core::read_tile_cols_header(&mut (*cm).tiles, width_sb, cursor);
    });
    av1_calculate_tile_cols(
        seq,
        (*cm).mi_params.mi_rows,
        (*cm).mi_params.mi_cols,
        &raw mut (*cm).tiles,
    );
    with_bit_cursor(rb, |cursor| {
        core::read_tile_rows_header(&mut (*cm).tiles, height_sb, cursor);
    });
    av1_calculate_tile_rows(seq, (*cm).mi_params.mi_rows, &raw mut (*cm).tiles);
    match with_bit_cursor(rb, |cursor| {
        core::read_tile_context_and_size_bytes(&(*cm).tiles, cursor)
    }) {
        Ok((ctx_id, tile_sz)) => {
            (*pbi).context_update_tile_id = ctx_id;
            if let Some(sz) = tile_sz {
                (*pbi).tile_size_bytes = sz;
            }
        }
        Err(e) => raise_error(&raw mut (*pbi).error, e.code, e.msg),
    }
}

// SAFETY: caller guarantees `data..data_end` is readable, `error_info` is valid,
// and `tile_buffers` points to `[TileBufferDec; 64]` rows covering `row`.
#[inline]
unsafe fn get_ls_tile_buffer(
    data_end: *const u8,
    error_info: *mut aom_internal_error_info,
    data: &mut *const u8,
    tile_buffers: *mut [TileBufferDec; 64],
    tile_size_bytes: i32,
    col: i32,
    row: i32,
    tile_copy_mode: bool,
) {
    if !read_is_valid(*data, tile_size_bytes as usize, data_end) {
        aom_internal_error(
            error_info,
            AOM_CODEC_CORRUPT_FRAME,
            b"Truncated packet or corrupt tile length\0"
                .as_ptr()
                .cast::<::core::ffi::c_char>(),
        );
    }
    let hdr = ::core::slice::from_raw_parts(*data, tile_size_bytes as usize);
    let mut size = core::mem_get_varsize_slice(hdr, tile_size_bytes);
    let mut copy_size = 0usize;
    let mut copy_data = ::core::ptr::null();
    if tile_copy_mode && (size >> (tile_size_bytes * 8 - 1)) == 1 {
        let offset = ((size >> ((tile_size_bytes - 1) * 8)) & 0x7f) as i32;
        if offset > row {
            aom_internal_error(
                error_info,
                AOM_CODEC_CORRUPT_FRAME,
                b"Invalid row offset in tile copy mode: row=%d offset=%d\0"
                    .as_ptr()
                    .cast::<::core::ffi::c_char>(),
                row,
                offset,
            );
        }
        copy_data = (*tile_buffers.offset((row - offset) as isize))[col as usize].data;
        copy_size = (*tile_buffers.offset((row - offset) as isize))[col as usize].size;
        size = 0;
    } else {
        size = size.wrapping_add(AV1_MIN_TILE_SIZE_BYTES as usize);
    }
    *data = (*data).offset(tile_size_bytes as isize);
    if size > data_end.offset_from(*data) as usize {
        aom_internal_error(
            error_info,
            AOM_CODEC_CORRUPT_FRAME,
            b"Truncated packet or corrupt tile size\0"
                .as_ptr()
                .cast::<::core::ffi::c_char>(),
        );
    }
    let dst_entry = &mut (*tile_buffers.offset(row as isize))[col as usize];
    if size > 0 {
        dst_entry.data = *data;
        dst_entry.size = size;
    } else {
        dst_entry.data = copy_data;
        dst_entry.size = copy_size;
    }
    *data = (*data).offset(size as isize);
}

// SAFETY: caller guarantees `pbi`, `data..data_end`, and `tile_buffers` are valid.
unsafe fn get_ls_tile_buffers(
    pbi: *mut AV1Decoder,
    mut data: *const u8,
    data_end: *const u8,
    tile_buffers: *mut [TileBufferDec; 64],
) -> *const u8 {
    let cm = &raw mut (*pbi).common;
    let tile_cols = (*cm).tiles.cols;
    let tile_rows = (*cm).tiles.rows;
    if tile_cols * tile_rows <= 1 {
        (*tile_buffers)[0].data = data;
        (*tile_buffers)[0].size = data_end.offset_from(data) as usize;
        return ::core::ptr::null();
    }
    let mut tile_col_data_end = [::core::ptr::null::<u8>(); 64];
    let data_start = data;
    let win = core::compute_tile_decode_window(
        true,
        tile_rows,
        tile_cols,
        (*pbi).dec_tile_row,
        (*pbi).dec_tile_col,
        false,
        false,
    );
    let tile_col_size_bytes = (*pbi).tile_col_size_bytes;
    let tile_size_bytes = (*pbi).tile_size_bytes;
    let mut tile_width = 0;
    let mut tile_height = 0;
    if !av1_get_uniform_tile_size(cm, &raw mut tile_width, &raw mut tile_height) {
        aom_internal_error(
            &raw mut (*pbi).error,
            AOM_CODEC_CORRUPT_FRAME,
            b"Not all the tiles in the tile list have the same size.\0"
                .as_ptr()
                .cast::<::core::ffi::c_char>(),
        );
    }
    let tile_copy_mode = (tile_width.max(tile_height) << MI_SIZE_LOG2) <= 256;
    for c in 0..tile_cols {
        let is_last = c == tile_cols - 1;
        let tile_col_size = if !is_last {
            if tile_col_size_bytes as isize > data_end.offset_from(data) {
                aom_internal_error(
                    &raw mut (*pbi).error,
                    AOM_CODEC_CORRUPT_FRAME,
                    b"Not enough data to read tile_col_size\0"
                        .as_ptr()
                        .cast::<::core::ffi::c_char>(),
                );
            }
            let hdr = ::core::slice::from_raw_parts(data, tile_col_size_bytes as usize);
            let sz = core::mem_get_varsize_slice(hdr, tile_col_size_bytes);
            data = data.offset(tile_col_size_bytes as isize);
            if sz > data_end.offset_from(data) as usize {
                aom_internal_error(
                    &raw mut (*pbi).error,
                    AOM_CODEC_CORRUPT_FRAME,
                    b"tile_col_data_end[%d] is out of bound\0"
                        .as_ptr()
                        .cast::<::core::ffi::c_char>(),
                    c,
                );
            }
            tile_col_data_end[c as usize] = data.offset(sz as isize);
            sz
        } else {
            tile_col_data_end[c as usize] = data_end;
            data_end.offset_from(data) as usize
        };
        data = data.offset(tile_col_size as isize);
    }
    data = data_start;
    for c in win.tile_cols_start..win.tile_cols_end {
        let is_last = c == tile_cols - 1;
        if c > 0 {
            data = tile_col_data_end[(c - 1) as usize];
        }
        if !is_last {
            data = data.offset(tile_col_size_bytes as isize);
        }
        let r_end = if is_last {
            tile_rows
        } else {
            win.tile_rows_end
        };
        for r in 0..r_end {
            get_ls_tile_buffer(
                tile_col_data_end[c as usize],
                &raw mut (*pbi).error,
                &mut data,
                tile_buffers,
                tile_size_bytes,
                c,
                r,
                tile_copy_mode,
            );
        }
    }
    if win.tile_cols_end != tile_cols {
        let c = tile_cols - 1;
        data = tile_col_data_end[(c - 1) as usize];
        for r in 0..tile_rows {
            get_ls_tile_buffer(
                tile_col_data_end[c as usize],
                &raw mut (*pbi).error,
                &mut data,
                tile_buffers,
                tile_size_bytes,
                c,
                r,
                tile_copy_mode,
            );
        }
    }
    data
}

// SAFETY: caller guarantees `pbi`, `data..data_end`, and `tile_buffers` are valid.
#[inline]
unsafe fn get_tile_buffers(
    pbi: *mut AV1Decoder,
    mut data: *const u8,
    data_end: *const u8,
    tile_buffers: *mut [TileBufferDec; 64],
    start_tile: i32,
    end_tile: i32,
) {
    let tile_cols = (*pbi).common.tiles.cols;
    let tile_rows = (*pbi).common.tiles.rows;
    let tile_size_bytes = (*pbi).tile_size_bytes;
    let mut tc = 0;
    for r in 0..tile_rows {
        for c in 0..tile_cols {
            if tc >= start_tile && tc <= end_tile {
                if data >= data_end {
                    aom_internal_error(
                        &raw mut (*pbi).error,
                        AOM_CODEC_CORRUPT_FRAME,
                        b"Data ended before all tiles were read.\0"
                            .as_ptr()
                            .cast::<::core::ffi::c_char>(),
                    );
                }
                let size = if tc != end_tile {
                    if !read_is_valid(data, tile_size_bytes as usize, data_end) {
                        aom_internal_error(
                            &raw mut (*pbi).error,
                            AOM_CODEC_CORRUPT_FRAME,
                            b"Not enough data to read tile size\0"
                                .as_ptr()
                                .cast::<::core::ffi::c_char>(),
                        );
                    }
                    let hdr = ::core::slice::from_raw_parts(data, tile_size_bytes as usize);
                    let sz = core::mem_get_varsize_slice(hdr, tile_size_bytes)
                        .wrapping_add(AV1_MIN_TILE_SIZE_BYTES as usize);
                    data = data.offset(tile_size_bytes as isize);
                    if sz > data_end.offset_from(data) as usize {
                        aom_internal_error(
                            &raw mut (*pbi).error,
                            AOM_CODEC_CORRUPT_FRAME,
                            b"Truncated packet or corrupt tile size\0"
                                .as_ptr()
                                .cast::<::core::ffi::c_char>(),
                        );
                    }
                    sz
                } else {
                    data_end.offset_from(data) as usize
                };
                let entry = &mut (*tile_buffers.offset(r as isize))[c as usize];
                entry.data = data;
                entry.size = size;
                data = data.offset(size as isize);
            }
            tc += 1;
        }
    }
}

// SAFETY: caller guarantees `pbi`, `dcb`, and `cb_buffer_base` cover `(mi_row, mi_col)`.
#[inline]
unsafe fn set_cb_buffer(
    pbi: *mut AV1Decoder,
    dcb: *mut DecoderCodingBlock,
    cb_buffer_base: *mut CB_BUFFER,
    num_planes: i32,
    mi_row: i32,
    mi_col: i32,
) {
    let cm = &raw const (*pbi).common;
    let mib_size_log2 = (*(*cm).seq_params).mib_size_log2;
    let stride = ((*cm).mi_params.mi_cols >> mib_size_log2) + 1;
    let offset = (mi_row >> mib_size_log2) * stride + (mi_col >> mib_size_log2);
    let cb_buffer = cb_buffer_base.offset(offset as isize);
    for plane in 0..(num_planes as usize) {
        (*dcb).dqcoeff_block[plane] = (*cb_buffer).dqcoeff[plane].as_mut_ptr();
        (*dcb).eob_data[plane] = (*cb_buffer).eob_data[plane].as_mut_ptr();
        (*dcb).cb_offset[plane] = 0;
        (*dcb).txb_offset[plane] = 0;
    }
    let xd = &raw mut (*dcb).xd;
    (*xd).plane[0].color_index_map = (*cb_buffer).color_index_map[0].as_mut_ptr();
    (*xd).plane[1].color_index_map = (*cb_buffer).color_index_map[1].as_mut_ptr();
    (*xd).color_index_map_offset = [0; 2];
}

// SAFETY: caller guarantees `pbi` is valid and no workers are active.
#[inline]
unsafe fn decoder_alloc_tile_data(pbi: *mut AV1Decoder, n_tiles: i32) {
    let err = (*pbi).common.error;
    aom_free((*pbi).tile_data.cast::<::core::ffi::c_void>());
    (*pbi).allocated_tiles = 0;
    (*pbi).tile_data = aom_memalign(
        32,
        (n_tiles as usize).wrapping_mul(::core::mem::size_of::<TileDataDec>()),
    )
    .cast::<TileDataDec>();
    if (*pbi).tile_data.is_null() {
        raise_alloc_error(err, b"Failed to allocate pbi->tile_data\0");
    }
    (*pbi).allocated_tiles = n_tiles;
    for i in 0..n_tiles {
        ::core::ptr::write_bytes(
            &raw mut (*(*pbi).tile_data.offset(i as isize)).dec_row_mt_sync,
            0,
            1,
        );
    }
    (*pbi).allocated_row_mt_sync_rows = 0;
}

// SAFETY: caller guarantees `dec_row_mt_sync` and `cm` are valid and no workers
// are accessing `dec_row_mt_sync`.
#[inline]
unsafe fn dec_row_mt_alloc(dec_row_mt_sync: *mut AV1DecRowMTSync, cm: *mut AV1_COMMON, rows: i32) {
    (*dec_row_mt_sync).allocated_sb_rows = rows;
    let err = (*cm).error;
    (*dec_row_mt_sync).mutex_ =
        aom_malloc(::core::mem::size_of::<pthread_mutex_t>().wrapping_mul(rows as usize))
            .cast::<pthread_mutex_t>();
    if (*dec_row_mt_sync).mutex_.is_null() {
        raise_alloc_error(err, b"Failed to allocate dec_row_mt_sync->mutex_\0");
    }
    for i in 0..rows {
        crate::platform::sync_op(crate::platform::SyncOp::MutexInit(
            (*dec_row_mt_sync).mutex_.offset(i as isize),
            ::core::ptr::null(),
        ));
    }
    (*dec_row_mt_sync).cond_ =
        aom_malloc(::core::mem::size_of::<pthread_cond_t>().wrapping_mul(rows as usize))
            .cast::<pthread_cond_t>();
    if (*dec_row_mt_sync).cond_.is_null() {
        raise_alloc_error(err, b"Failed to allocate dec_row_mt_sync->cond_\0");
    }
    for i in 0..rows {
        crate::platform::sync_op(crate::platform::SyncOp::CondInit(
            (*dec_row_mt_sync).cond_.offset(i as isize),
            ::core::ptr::null(),
        ));
    }
    (*dec_row_mt_sync).cur_sb_col =
        aom_malloc(::core::mem::size_of::<i32>().wrapping_mul(rows as usize)).cast::<i32>();
    if (*dec_row_mt_sync).cur_sb_col.is_null() {
        raise_alloc_error(err, b"Failed to allocate dec_row_mt_sync->cur_sb_col\0");
    }
    (*dec_row_mt_sync).sync_range = core::get_sync_range((*cm).width);
}

// SAFETY: caller guarantees `dec_row_mt_sync` is null or points to a valid
// `AV1DecRowMTSync` with no active worker threads holding its locks/condvars.
pub unsafe extern "C-unwind" fn av1_dec_row_mt_dealloc(dec_row_mt_sync: *mut AV1DecRowMTSync) {
    if !dec_row_mt_sync.is_null() {
        let rows = (*dec_row_mt_sync).allocated_sb_rows;
        if !(*dec_row_mt_sync).mutex_.is_null() {
            for i in 0..rows {
                crate::platform::sync_op(crate::platform::SyncOp::MutexDestroy(
                    (*dec_row_mt_sync).mutex_.offset(i as isize),
                ));
            }
            aom_free((*dec_row_mt_sync).mutex_.cast::<::core::ffi::c_void>());
        }
        if !(*dec_row_mt_sync).cond_.is_null() {
            for i in 0..rows {
                crate::platform::sync_op(crate::platform::SyncOp::CondDestroy(
                    (*dec_row_mt_sync).cond_.offset(i as isize),
                ));
            }
            aom_free((*dec_row_mt_sync).cond_.cast::<::core::ffi::c_void>());
        }
        aom_free((*dec_row_mt_sync).cur_sb_col.cast::<::core::ffi::c_void>());
        ::core::ptr::write_bytes(dec_row_mt_sync, 0, 1);
    }
}

// SAFETY: caller guarantees `dec_row_mt_sync` is initialized with `allocated_sb_rows > r`
// and raw pointers only (no whole-struct borrows across synchronization).
#[inline]
unsafe fn sync_read(dec_row_mt_sync: *mut AV1DecRowMTSync, r: i32, c: i32) {
    let nsync = (*dec_row_mt_sync).sync_range;
    if r != 0 && (c & (nsync - 1)) == 0 {
        let prev = (r - 1) as isize;
        let mutex = (*dec_row_mt_sync).mutex_.offset(prev);
        let cond = (*dec_row_mt_sync).cond_.offset(prev);
        let delay = (*dec_row_mt_sync).intrabc_extra_top_right_sb_delay;
        crate::platform::sync_op(crate::platform::SyncOp::MutexLock(mutex));
        while c > *(*dec_row_mt_sync).cur_sb_col.offset(prev) - nsync - delay {
            crate::platform::sync_op(crate::platform::SyncOp::CondWait(cond, mutex));
        }
        crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(mutex));
    }
}

// SAFETY: caller guarantees `dec_row_mt_sync` is initialized with `allocated_sb_rows > r`.
#[inline]
unsafe fn sync_write(dec_row_mt_sync: *mut AV1DecRowMTSync, r: i32, c: i32, sb_cols: i32) {
    let nsync = (*dec_row_mt_sync).sync_range;
    let delay = (*dec_row_mt_sync).intrabc_extra_top_right_sb_delay;
    if let Some(cur) = core::sync_write_value(c, sb_cols, nsync, delay) {
        let idx = r as isize;
        let mutex = (*dec_row_mt_sync).mutex_.offset(idx);
        let cond = (*dec_row_mt_sync).cond_.offset(idx);
        crate::platform::sync_op(crate::platform::SyncOp::MutexLock(mutex));
        *(*dec_row_mt_sync).cur_sb_col.offset(idx) = cur;
        crate::platform::sync_op(crate::platform::SyncOp::CondSignal(cond));
        crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(mutex));
    }
}

// SAFETY: caller guarantees `pbi` and `xd` are valid during row-MT error unwinding.
#[inline]
unsafe fn signal_decoding_done_for_erroneous_row(pbi: *mut AV1Decoder, xd: *const MACROBLOCKD) {
    let cm = &raw mut (*pbi).common;
    let tile = &raw const (*xd).tile;
    let sb_row_in_tile = ((*xd).mi_row - (*tile).mi_row_start) >> (*(*cm).seq_params).mib_size_log2;
    let sb_cols_in_tile = av1_get_sb_cols_in_tile(cm, tile);
    let tile_data = (*pbi)
        .tile_data
        .offset(((*tile).tile_row * (*cm).tiles.cols + (*tile).tile_col) as isize);
    sync_write(
        &raw mut (*tile_data).dec_row_mt_sync,
        sb_row_in_tile,
        sb_cols_in_tile - 1,
        sb_cols_in_tile,
    );
}

// SAFETY: caller guarantees `pbi`, `td`, and `tile_info` are valid for this row-MT worker.
#[inline]
unsafe fn decode_tile_sb_row(
    pbi: *mut AV1Decoder,
    td: *mut ThreadData,
    tile_info: *const TileInfo,
    mi_row: i32,
) {
    let cm = &raw mut (*pbi).common;
    let num_planes = av1_num_planes(cm);
    let tile_data = (*pbi)
        .tile_data
        .offset(((*tile_info).tile_row * (*cm).tiles.cols + (*tile_info).tile_col) as isize);
    let sb_cols_in_tile = av1_get_sb_cols_in_tile(cm, tile_info);
    let mib_log2 = (*(*cm).seq_params).mib_size_log2;
    let mib_size = (*(*cm).seq_params).mib_size;
    let sb_size = (*(*cm).seq_params).sb_size;
    let sb_row_in_tile = (mi_row - (*tile_info).mi_row_start) >> mib_log2;
    let mut sb_col_in_tile = 0;
    let mut mi_col = (*tile_info).mi_col_start;
    while mi_col < (*tile_info).mi_col_end {
        set_cb_buffer(
            pbi,
            &raw mut (*td).dcb,
            (*pbi).cb_buffer_base,
            num_planes,
            mi_row,
            mi_col,
        );
        sync_read(
            &raw mut (*tile_data).dec_row_mt_sync,
            sb_row_in_tile,
            sb_col_in_tile,
        );
        crate::platform::sync_op(crate::platform::SyncOp::MutexLock((*pbi).row_mt_mutex_));
        let row_mt_exit = (*pbi).frame_row_mt_info.row_mt_exit;
        crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock((*pbi).row_mt_mutex_));
        if row_mt_exit == 0 {
            decode_partition(pbi, td, mi_row, mi_col, (*td).bit_reader, sb_size, 0x2);
        }
        sync_write(
            &raw mut (*tile_data).dec_row_mt_sync,
            sb_row_in_tile,
            sb_col_in_tile,
            sb_cols_in_tile,
        );
        mi_col += mib_size;
        sb_col_in_tile += 1;
    }
}

// SAFETY: caller guarantees `r` points to an initialized `aom_reader` with a live buffer.
unsafe fn check_trailing_bits_after_symbol_coder(r: *mut aom_reader) -> i32 {
    let reader = &*r;
    let has_overflowed = aom_reader_has_overflowed(reader) != 0;
    let nb_bits = aom_reader_tell(reader);
    let begin = aom_reader_find_begin(reader);
    let end = aom_reader_find_end(reader);
    let buf = if begin < end {
        ::core::slice::from_raw_parts(begin, end.offset_from(begin) as usize)
    } else {
        &[]
    };
    if core::check_trailing_bits_after_symbol_coder_slice(buf, nb_bits, has_overflowed) {
        0
    } else {
        -1
    }
}

// SAFETY: caller guarantees `td` points to a valid `ThreadData` owned by this thread.
#[inline]
unsafe fn set_decode_func_pointers(td: *mut ThreadData, parse_decode_flag: i32) {
    (*td).read_coeffs_tx_intra_block_visit = Some(decode_block_void);
    (*td).predict_and_recon_intra_block_visit = Some(decode_block_void);
    (*td).read_coeffs_tx_inter_block_visit = Some(decode_block_void);
    (*td).inverse_tx_inter_block_visit = Some(decode_block_void);
    (*td).predict_inter_block_visit = Some(predict_inter_block_void);
    (*td).cfl_store_inter_block_visit = Some(cfl_store_inter_block_void);
    if parse_decode_flag & 0x1 != 0 {
        (*td).read_coeffs_tx_intra_block_visit = Some(read_coeffs_tx_intra_block);
        (*td).read_coeffs_tx_inter_block_visit = Some(av1_read_coeffs_txb);
    }
    if parse_decode_flag & 0x2 != 0 {
        (*td).predict_and_recon_intra_block_visit = Some(predict_and_reconstruct_intra_block);
        (*td).inverse_tx_inter_block_visit = Some(inverse_transform_inter_block);
        (*td).predict_inter_block_visit = Some(predict_inter_block);
        (*td).cfl_store_inter_block_visit = Some(cfl_store_inter_block);
    }
}

// SAFETY: caller guarantees `pbi` and `td` are valid and this worker exclusively
// owns tile `(tile_row, tile_col)`.
#[inline]
unsafe fn decode_tile(pbi: *mut AV1Decoder, td: *mut ThreadData, tile_row: i32, tile_col: i32) {
    let mut tile_info = TileInfo {
        mi_row_start: 0,
        mi_row_end: 0,
        mi_col_start: 0,
        mi_col_end: 0,
        tile_row: 0,
        tile_col: 0,
    };
    let cm = &raw mut (*pbi).common;
    let num_planes = av1_num_planes(cm);
    av1_tile_set_row(&raw mut tile_info, cm, tile_row);
    av1_tile_set_col(&raw mut tile_info, cm, tile_col);
    let dcb = &raw mut (*td).dcb;
    let xd = &raw mut (*dcb).xd;
    av1_zero_above_context(
        cm,
        xd,
        tile_info.mi_col_start,
        tile_info.mi_col_end,
        tile_row,
    );
    av1_reset_loop_filter_delta(xd, num_planes);
    av1_reset_loop_restoration(xd, num_planes);
    let sb_size = (*(*cm).seq_params).sb_size;
    let mib_size = (*(*cm).seq_params).mib_size;
    let mut mi_row = tile_info.mi_row_start;
    while mi_row < tile_info.mi_row_end {
        av1_zero_left_context(xd);
        let mut mi_col = tile_info.mi_col_start;
        while mi_col < tile_info.mi_col_end {
            set_cb_buffer(pbi, dcb, &raw mut (*td).cb_buffer_base, num_planes, 0, 0);
            decode_partition(pbi, td, mi_row, mi_col, (*td).bit_reader, sb_size, 0x3);
            if aom_reader_has_overflowed(&*(*td).bit_reader) != 0 {
                aom_merge_corrupted_flag(&raw mut (*dcb).corrupted, 1);
                return;
            }
            mi_col += mib_size;
        }
        mi_row += mib_size;
    }
    let corrupted = i32::from(check_trailing_bits_after_symbol_coder((*td).bit_reader) != 0);
    aom_merge_corrupted_flag(&raw mut (*dcb).corrupted, corrupted);
}

// SAFETY: caller guarantees `pbi` is valid and `(*pbi).dcb.xd.seg_mask` can be
// lazily allocated using `aom_memalign` on the main thread.
#[inline]
unsafe fn ensure_seg_mask_allocated(pbi: *mut AV1Decoder) {
    if (*pbi).dcb.xd.seg_mask.is_null() {
        (*pbi).dcb.xd.seg_mask = aom_memalign(16, 2 * (1 << 7) * (1 << 7)).cast::<u8>();
        if (*pbi).dcb.xd.seg_mask.is_null() {
            raise_alloc_error(
                (*pbi).common.error,
                b"Failed to allocate pbi->dcb.xd.seg_mask\0",
            );
        }
    }
}

// SAFETY: caller guarantees `pbi` and `data..data_end` are valid for single-threaded tile decoding.
unsafe fn decode_tiles(
    pbi: *mut AV1Decoder,
    data: *const u8,
    data_end: *const u8,
    start_tile: i32,
    end_tile: i32,
) -> *const u8 {
    let cm = &raw mut (*pbi).common;
    let td = &raw mut (*pbi).td;
    let tile_cols = (*cm).tiles.cols;
    let tile_rows = (*cm).tiles.rows;
    let n_tiles = tile_cols * tile_rows;
    let large_scale = (*cm).tiles.large_scale != 0;
    let win = core::compute_tile_decode_window(
        large_scale,
        tile_rows,
        tile_cols,
        (*pbi).dec_tile_row,
        (*pbi).dec_tile_col,
        (*pbi).inv_tile_order != 0,
        (*cm).features.disable_cdf_update,
    );
    if core::tile_window_is_empty(&win, tile_cols, start_tile, end_tile) {
        return data;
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
    let tile_buffers = (*pbi).tile_buffers.as_mut_ptr();
    let mut raw_data_end = ::core::ptr::null();
    if large_scale && (*pbi).ext_tile_debug == 0 {
        c_assert!(
            (*pbi).dec_tile_row >= 0 && (*pbi).dec_tile_col >= 0,
            c"pbi->dec_tile_row >= 0 && pbi->dec_tile_col >= 0",
            c"upstream/aom/av1/decoder/decodeframe.c",
            2438,
            c"get_ls_single_tile_buffer"
        );
        let entry =
            &mut (*tile_buffers.offset((*pbi).dec_tile_row as isize))[(*pbi).dec_tile_col as usize];
        entry.data = data;
        entry.size = (*pbi).coded_tile_data_size as usize;
        raw_data_end = data.offset((*pbi).coded_tile_data_size as isize);
    } else if large_scale && (*pbi).ext_tile_debug != 0 {
        raw_data_end = get_ls_tile_buffers(pbi, data, data_end, tile_buffers);
    } else {
        get_tile_buffers(pbi, data, data_end, tile_buffers, start_tile, end_tile);
    }
    if (*pbi).tile_data.is_null() || n_tiles != (*pbi).allocated_tiles {
        decoder_alloc_tile_data(pbi, n_tiles);
    }
    ensure_seg_mask_allocated(pbi);
    set_decode_func_pointers(td, 0x3);
    (*td).dcb = (*pbi).dcb;
    (*td).dcb.corrupted = 0;
    (*td).dcb.mc_buf = (*td).mc_buf;
    (*td).dcb.xd.tmp_conv_dst = (*td).tmp_conv_dst;
    (*td).dcb.xd.tmp_obmc_bufs = (*td).tmp_obmc_bufs;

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
            let tile_data = (*pbi).tile_data.offset(tile_idx as isize);
            let tile_bs_buf = &(*tile_buffers.offset(row as isize))[col as usize];
            (*td).bit_reader = &raw mut (*tile_data).bit_reader;
            ::core::ptr::write_bytes(&raw mut (*td).cb_buffer_base.dqcoeff, 0, 1);
            av1_tile_init(&raw mut (*td).dcb.xd.tile, cm, row, col);
            (*td).dcb.xd.current_base_qindex = (*cm).quant_params.base_qindex;
            setup_bool_decoder(
                &raw mut (*td).dcb.xd,
                tile_bs_buf.data,
                data_end,
                tile_bs_buf.size,
                &raw mut (*pbi).error,
                (*td).bit_reader,
                win.allow_update_cdf,
            );
            av1_init_macroblockd(cm, &raw mut (*td).dcb.xd);
            av1_init_above_context(
                &raw mut (*cm).above_contexts,
                av1_num_planes(cm),
                row,
                &raw mut (*td).dcb.xd,
            );
            (*tile_data).tctx = *(*cm).fc;
            (*td).dcb.xd.tile_ctx = &raw mut (*tile_data).tctx;
            decode_tile(pbi, td, row, col);
            aom_merge_corrupted_flag(&raw mut (*pbi).dcb.corrupted, (*td).dcb.corrupted);
            if (*pbi).dcb.corrupted != 0 {
                aom_internal_error(
                    &raw mut (*pbi).error,
                    AOM_CODEC_CORRUPT_FRAME,
                    b"Failed to decode tile data\0"
                        .as_ptr()
                        .cast::<::core::ffi::c_char>(),
                );
            }
        }
    }
    if large_scale {
        if n_tiles == 1 {
            return aom_reader_find_end(&(*(*pbi).tile_data).bit_reader);
        }
        return raw_data_end;
    }
    aom_reader_find_end(&(*(*pbi).tile_data.offset(end_tile as isize)).bit_reader)
}

// SAFETY: caller guarantees `tile_mt_info` has an initialized `job_mutex` and `job_queue`.
unsafe fn get_dec_job_info(tile_mt_info: *mut AV1DecTileMT) -> *mut TileJobsDec {
    let mut cur_job_info = ::core::ptr::null_mut();
    crate::platform::sync_op(crate::platform::SyncOp::MutexLock(
        (*tile_mt_info).job_mutex,
    ));
    if (*tile_mt_info).jobs_dequeued < (*tile_mt_info).jobs_enqueued {
        cur_job_info = (*tile_mt_info)
            .job_queue
            .offset((*tile_mt_info).jobs_dequeued as isize);
        (*tile_mt_info).jobs_dequeued += 1;
    }
    crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(
        (*tile_mt_info).job_mutex,
    ));
    cur_job_info
}

// SAFETY: caller guarantees `pbi`, `thread_data`, `tile_buffer`, and `tile_data`
// are valid and this worker exclusively owns `thread_data` and `tile_data`.
#[inline]
unsafe fn tile_worker_hook_init(
    pbi: *mut AV1Decoder,
    thread_data: *mut DecWorkerData,
    tile_buffer: *const TileBufferDec,
    tile_data: *mut TileDataDec,
    allow_update_cdf: u8,
) {
    let cm = &raw mut (*pbi).common;
    let td = (*thread_data).td;
    let tile_row = (*tile_data).tile_info.tile_row;
    let tile_col = (*tile_data).tile_info.tile_col;
    (*td).bit_reader = &raw mut (*tile_data).bit_reader;
    ::core::ptr::write_bytes(&raw mut (*td).cb_buffer_base.dqcoeff, 0, 1);
    let xd = &raw mut (*td).dcb.xd;
    av1_tile_init(&raw mut (*xd).tile, cm, tile_row, tile_col);
    (*xd).current_base_qindex = (*cm).quant_params.base_qindex;
    setup_bool_decoder(
        xd,
        (*tile_buffer).data,
        (*thread_data).data_end,
        (*tile_buffer).size,
        &raw mut (*thread_data).error_info,
        (*td).bit_reader,
        allow_update_cdf,
    );
    av1_init_macroblockd(cm, xd);
    (*xd).error_info = &raw mut (*thread_data).error_info;
    av1_init_above_context(
        &raw mut (*cm).above_contexts,
        av1_num_planes(cm),
        tile_row,
        xd,
    );
    (*tile_data).tctx = *(*cm).fc;
    (*xd).tile_ctx = &raw mut (*tile_data).tctx;
}

// SAFETY: C-ABI worker entry point invoked by `AVxWorker` with `arg1` pointing
// to this worker's exclusive `DecWorkerData` and `arg2` pointing to shared `AV1Decoder`.
unsafe extern "C-unwind" fn tile_worker_hook(
    arg1: *mut ::core::ffi::c_void,
    arg2: *mut ::core::ffi::c_void,
) -> i32 {
    let thread_data = arg1.cast::<DecWorkerData>();
    let pbi = arg2.cast::<AV1Decoder>();
    let cm = &raw mut (*pbi).common;
    let td = (*thread_data).td;
    match crate::jump::scope((*thread_data).error_info.jmp.as_mut_ptr().cast(), || {
        (*thread_data).error_info.setjmp = 1;
        let allow_update_cdf =
            u8::from((*cm).tiles.large_scale == 0 && !(*cm).features.disable_cdf_update);
        set_decode_func_pointers(td, 0x3);
        c_assert!(
            (*cm).tiles.cols > 0,
            c"cm->tiles.cols > 0",
            c"upstream/aom/av1/decoder/decodeframe.c",
            3074,
            c"tile_worker_hook"
        );
        while (*td).dcb.corrupted == 0 {
            let cur_job_info = get_dec_job_info(&raw mut (*pbi).tile_mt_info);
            if cur_job_info.is_null() {
                break;
            }
            let tile_buffer = (*cur_job_info).tile_buffer;
            let tile_data = (*cur_job_info).tile_data;
            tile_worker_hook_init(pbi, thread_data, tile_buffer, tile_data, allow_update_cdf);
            decode_tile(
                pbi,
                td,
                (*tile_data).tile_info.tile_row,
                (*tile_data).tile_info.tile_col,
            );
        }
        (*thread_data).error_info.setjmp = 0;
        i32::from((*td).dcb.corrupted == 0)
    }) {
        Some(value) => value,
        None => {
            (*thread_data).error_info.setjmp = 0;
            (*(*thread_data).td).dcb.corrupted = 1;
            0
        }
    }
}

// SAFETY: caller holds `(*pbi).row_mt_mutex_` and guarantees `pbi` is valid.
unsafe fn get_next_job_info(
    pbi: *mut AV1Decoder,
    next_job_info: &mut AV1DecRowMTJobInfo,
    end_of_frame: &mut i32,
) -> i32 {
    let cm = &raw mut (*pbi).common;
    let info = &raw mut (*pbi).frame_row_mt_info;
    let sb_mi_size = mi_size_wide[(*(*cm).seq_params).sb_size as usize] as i32;
    *next_job_info = AV1DecRowMTJobInfo {
        tile_row: 0,
        tile_col: 0,
        mi_row: 0,
    };
    *end_of_frame = i32::from(
        (*info).mi_rows_decode_started == (*info).mi_rows_to_decode || (*info).row_mt_exit == 1,
    );
    if *end_of_frame != 0 {
        return 1;
    }
    c_assert!(
        (*info).mi_rows_parse_done >= (*info).mi_rows_decode_started,
        c"frame_row_mt_info->mi_rows_parse_done >= frame_row_mt_info->mi_rows_decode_started",
        c"upstream/aom/av1/decoder/decodeframe.c",
        3153,
        c"get_next_job_info"
    );
    if (*info).mi_rows_parse_done == (*info).mi_rows_decode_started {
        return 0;
    }
    let tile_cols = (*cm).tiles.cols;
    let mut min_threads_working = i32::MAX;
    let mut max_mis_to_decode = 0;
    let mut best_row = -1;
    let mut best_col = -1;
    for r in (*info).tile_rows_start..(*info).tile_rows_end {
        for c in (*info).tile_cols_start..(*info).tile_cols_end {
            let idx = r * tile_cols + c;
            if idx < (*info).start_tile || idx > (*info).end_tile {
                continue;
            }
            let tile_data = (*pbi).tile_data.offset(idx as isize);
            let sync = &raw const (*tile_data).dec_row_mt_sync;
            let working = (*sync).num_threads_working;
            let waiting =
                ((*sync).mi_rows_parse_done - (*sync).mi_rows_decode_started) * (*sync).mi_cols;
            let to_decode = ((*sync).mi_rows - (*sync).mi_rows_decode_started) * (*sync).mi_cols;
            c_assert!(
                to_decode >= waiting,
                c"num_mis_to_decode >= num_mis_waiting_for_decode",
                c"upstream/aom/av1/decoder/decodeframe.c",
                3178,
                c"get_next_job_info"
            );
            if waiting > 0 {
                if working < min_threads_working {
                    min_threads_working = working;
                    max_mis_to_decode = 0;
                }
                let max_w = core::max_row_mt_workers_for_sb_rows(av1_get_sb_rows_in_tile(
                    cm,
                    &raw const (*tile_data).tile_info,
                ));
                if working == min_threads_working
                    && to_decode > max_mis_to_decode
                    && working < max_w
                {
                    max_mis_to_decode = to_decode;
                    best_row = r;
                    best_col = c;
                }
            }
        }
    }
    if best_row == -1 || best_col == -1 {
        return 0;
    }
    let tile_data = (*pbi)
        .tile_data
        .offset((best_row * tile_cols + best_col) as isize);
    let sync = &raw mut (*tile_data).dec_row_mt_sync;
    next_job_info.tile_row = best_row;
    next_job_info.tile_col = best_col;
    next_job_info.mi_row = (*sync).mi_rows_decode_started + (*tile_data).tile_info.mi_row_start;
    (*sync).num_threads_working += 1;
    (*sync).mi_rows_decode_started += sb_mi_size;
    (*info).mi_rows_decode_started += sb_mi_size;
    c_assert!(
        (*info).mi_rows_parse_done >= (*info).mi_rows_decode_started,
        c"frame_row_mt_info->mi_rows_parse_done >= frame_row_mt_info->mi_rows_decode_started",
        c"upstream/aom/av1/decoder/decodeframe.c",
        3212,
        c"get_next_job_info"
    );
    if (*info).mi_rows_decode_started == (*info).mi_rows_to_decode {
        crate::platform::sync_op(crate::platform::SyncOp::CondBroadcast((*pbi).row_mt_cond_));
    }
    1
}

// SAFETY: caller guarantees `pbi`, `td`, and `tile_data` are valid for this row-MT parse worker.
#[inline]
unsafe fn parse_tile_row_mt(
    pbi: *mut AV1Decoder,
    td: *mut ThreadData,
    tile_data: *mut TileDataDec,
) {
    let cm = &raw mut (*pbi).common;
    let sb_size = (*(*cm).seq_params).sb_size;
    let sb_mi_size = mi_size_wide[sb_size as usize] as i32;
    let mib_size = (*(*cm).seq_params).mib_size;
    let num_planes = av1_num_planes(cm);
    let tile_info = &raw const (*tile_data).tile_info;
    let dcb = &raw mut (*td).dcb;
    let xd = &raw mut (*dcb).xd;
    av1_zero_above_context(
        cm,
        xd,
        (*tile_info).mi_col_start,
        (*tile_info).mi_col_end,
        (*tile_info).tile_row,
    );
    av1_reset_loop_filter_delta(xd, num_planes);
    av1_reset_loop_restoration(xd, num_planes);
    let mut mi_row = (*tile_info).mi_row_start;
    while mi_row < (*tile_info).mi_row_end {
        av1_zero_left_context(xd);
        let mut mi_col = (*tile_info).mi_col_start;
        while mi_col < (*tile_info).mi_col_end {
            set_cb_buffer(pbi, dcb, (*pbi).cb_buffer_base, num_planes, mi_row, mi_col);
            decode_partition(pbi, td, mi_row, mi_col, (*td).bit_reader, sb_size, 0x1);
            if aom_reader_has_overflowed(&*(*td).bit_reader) != 0 {
                aom_merge_corrupted_flag(&raw mut (*dcb).corrupted, 1);
                return;
            }
            mi_col += mib_size;
        }
        crate::platform::sync_op(crate::platform::SyncOp::MutexLock((*pbi).row_mt_mutex_));
        c_assert!(
            (*pbi).frame_row_mt_info.mi_rows_parse_done
                >= (*pbi).frame_row_mt_info.mi_rows_decode_started,
            c"frame_row_mt_info->mi_rows_parse_done >= frame_row_mt_info->mi_rows_decode_started",
            c"upstream/aom/av1/decoder/decodeframe.c",
            3231,
            c"signal_parse_sb_row_done"
        );
        (*tile_data).dec_row_mt_sync.mi_rows_parse_done += sb_mi_size;
        (*pbi).frame_row_mt_info.mi_rows_parse_done += sb_mi_size;
        crate::platform::sync_op(crate::platform::SyncOp::CondSignal((*pbi).row_mt_cond_));
        crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock((*pbi).row_mt_mutex_));
        mi_row += mib_size;
    }
    let corrupted = i32::from(check_trailing_bits_after_symbol_coder((*td).bit_reader) != 0);
    aom_merge_corrupted_flag(&raw mut (*dcb).corrupted, corrupted);
}

// SAFETY: C-ABI worker entry point invoked by `AVxWorker` with `arg1` pointing
// to this worker's exclusive `DecWorkerData` and `arg2` pointing to shared `AV1Decoder`.
unsafe extern "C-unwind" fn row_mt_worker_hook(
    arg1: *mut ::core::ffi::c_void,
    arg2: *mut ::core::ffi::c_void,
) -> i32 {
    let thread_data = arg1.cast::<DecWorkerData>();
    let pbi = arg2.cast::<AV1Decoder>();
    let td = (*thread_data).td;
    let frame_row_mt_info = &raw mut (*pbi).frame_row_mt_info;
    (*td).dcb.corrupted = 0;
    match crate::jump::scope((*thread_data).error_info.jmp.as_mut_ptr().cast(), || {
        (*thread_data).error_info.setjmp = 1;
        let cm = &raw mut (*pbi).common;
        let allow_update_cdf =
            u8::from((*cm).tiles.large_scale == 0 && !(*cm).features.disable_cdf_update);
        set_decode_func_pointers(td, 0x1);
        c_assert!(
            (*cm).tiles.cols > 0,
            c"cm->tiles.cols > 0",
            c"upstream/aom/av1/decoder/decodeframe.c",
            3324,
            c"row_mt_worker_hook"
        );
        while (*td).dcb.corrupted == 0 {
            let cur_job_info = get_dec_job_info(&raw mut (*pbi).tile_mt_info);
            if cur_job_info.is_null() {
                break;
            }
            let tile_buffer = (*cur_job_info).tile_buffer;
            let tile_data = (*cur_job_info).tile_data;
            tile_worker_hook_init(pbi, thread_data, tile_buffer, tile_data, allow_update_cdf);
            crate::platform::sync_op(crate::platform::SyncOp::MutexLock((*pbi).row_mt_mutex_));
            (*tile_data).dec_row_mt_sync.num_threads_working += 1;
            crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock((*pbi).row_mt_mutex_));
            parse_tile_row_mt(pbi, td, tile_data);
            crate::platform::sync_op(crate::platform::SyncOp::MutexLock((*pbi).row_mt_mutex_));
            (*tile_data).dec_row_mt_sync.num_threads_working -= 1;
            crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock((*pbi).row_mt_mutex_));
        }
        if (*td).dcb.corrupted != 0 {
            (*thread_data).error_info.setjmp = 0;
            crate::platform::sync_op(crate::platform::SyncOp::MutexLock((*pbi).row_mt_mutex_));
            (*frame_row_mt_info).row_mt_exit = 1;
            crate::platform::sync_op(crate::platform::SyncOp::CondBroadcast((*pbi).row_mt_cond_));
            crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock((*pbi).row_mt_mutex_));
            return 0;
        }
        set_decode_func_pointers(td, 0x2);
        loop {
            let mut next_job = AV1DecRowMTJobInfo {
                tile_row: 0,
                tile_col: 0,
                mi_row: 0,
            };
            let mut end_of_frame = 0;
            crate::platform::sync_op(crate::platform::SyncOp::MutexLock((*pbi).row_mt_mutex_));
            while get_next_job_info(pbi, &mut next_job, &mut end_of_frame) == 0 {
                crate::platform::sync_op(crate::platform::SyncOp::CondWait(
                    (*pbi).row_mt_cond_,
                    (*pbi).row_mt_mutex_,
                ));
            }
            crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock((*pbi).row_mt_mutex_));
            if end_of_frame != 0 {
                break;
            }
            let tile_data = (*pbi)
                .tile_data
                .offset((next_job.tile_row * (*cm).tiles.cols + next_job.tile_col) as isize);
            av1_tile_init(
                &raw mut (*td).dcb.xd.tile,
                cm,
                next_job.tile_row,
                next_job.tile_col,
            );
            av1_init_macroblockd(cm, &raw mut (*td).dcb.xd);
            (*td).dcb.xd.error_info = &raw mut (*thread_data).error_info;
            decode_tile_sb_row(pbi, td, &raw const (*tile_data).tile_info, next_job.mi_row);
            crate::platform::sync_op(crate::platform::SyncOp::MutexLock((*pbi).row_mt_mutex_));
            (*tile_data).dec_row_mt_sync.num_threads_working -= 1;
            crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock((*pbi).row_mt_mutex_));
        }
        (*thread_data).error_info.setjmp = 0;
        i32::from((*td).dcb.corrupted == 0)
    }) {
        Some(value) => value,
        None => {
            (*thread_data).error_info.setjmp = 0;
            (*(*thread_data).td).dcb.corrupted = 1;
            crate::platform::sync_op(crate::platform::SyncOp::MutexLock((*pbi).row_mt_mutex_));
            (*frame_row_mt_info).row_mt_exit = 1;
            crate::platform::sync_op(crate::platform::SyncOp::CondBroadcast((*pbi).row_mt_cond_));
            crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock((*pbi).row_mt_mutex_));
            signal_decoding_done_for_erroneous_row(pbi, &raw const (*(*thread_data).td).dcb.xd);
            0
        }
    }
}

// SAFETY: caller guarantees `tile_mt_info` and `cm` are valid and no workers are active.
#[inline]
unsafe fn alloc_dec_jobs(
    tile_mt_info: *mut AV1DecTileMT,
    cm: *mut AV1_COMMON,
    tile_rows: i32,
    tile_cols: i32,
) {
    (*tile_mt_info).alloc_tile_rows = tile_rows;
    (*tile_mt_info).alloc_tile_cols = tile_cols;
    let num_tiles = tile_rows * tile_cols;
    let err = (*cm).error;
    (*tile_mt_info).job_mutex =
        aom_malloc(::core::mem::size_of::<pthread_mutex_t>().wrapping_mul(num_tiles as usize))
            .cast::<pthread_mutex_t>();
    if (*tile_mt_info).job_mutex.is_null() {
        raise_alloc_error(err, b"Failed to allocate tile_mt_info->job_mutex\0");
    }
    for i in 0..num_tiles {
        crate::platform::sync_op(crate::platform::SyncOp::MutexInit(
            (*tile_mt_info).job_mutex.offset(i as isize),
            ::core::ptr::null(),
        ));
    }
    (*tile_mt_info).job_queue =
        aom_malloc(::core::mem::size_of::<TileJobsDec>().wrapping_mul(num_tiles as usize))
            .cast::<TileJobsDec>();
    if (*tile_mt_info).job_queue.is_null() {
        raise_alloc_error(err, b"Failed to allocate tile_mt_info->job_queue\0");
    }
}

// SAFETY: caller guarantees `thread_data` is valid and its MC temporary buffers
// were allocated by `allocate_mc_tmp_buf` (or null).
pub unsafe extern "C-unwind" fn av1_free_mc_tmp_buf(thread_data: *mut ThreadData) {
    for ref_0 in 0..2 {
        let ptr = (*thread_data).mc_buf[ref_0];
        if (*thread_data).mc_buf_use_highbd != 0 {
            aom_free((((ptr as usize) << 1) as *mut u16).cast::<::core::ffi::c_void>());
        } else {
            aom_free(ptr.cast::<::core::ffi::c_void>());
        }
        (*thread_data).mc_buf[ref_0] = ::core::ptr::null_mut();
    }
    (*thread_data).mc_buf_size = 0;
    (*thread_data).mc_buf_use_highbd = 0;
    aom_free((*thread_data).tmp_conv_dst.cast::<::core::ffi::c_void>());
    (*thread_data).tmp_conv_dst = ::core::ptr::null_mut();
    aom_free((*thread_data).seg_mask.cast::<::core::ffi::c_void>());
    (*thread_data).seg_mask = ::core::ptr::null_mut();
    for i in 0..2 {
        aom_free((*thread_data).tmp_obmc_bufs[i].cast::<::core::ffi::c_void>());
        (*thread_data).tmp_obmc_bufs[i] = ::core::ptr::null_mut();
    }
}

// SAFETY: caller guarantees `cm` and `thread_data` are valid and no worker is
// accessing `thread_data`.
#[inline]
unsafe fn allocate_mc_tmp_buf(
    cm: *mut AV1_COMMON,
    thread_data: *mut ThreadData,
    buf_size: i32,
    use_highbd: i32,
) {
    let err = (*cm).error;
    // Record the pointer representation before storing `mc_buf[0]` so that an
    // OOM on `ref_0 == 1` still frees `mc_buf[0]` via the matching highbd path.
    (*thread_data).mc_buf_use_highbd = use_highbd;
    for ref_0 in 0..2 {
        if use_highbd != 0 {
            let hbd_mc_buf = aom_memalign(16, buf_size as usize).cast::<u16>();
            if hbd_mc_buf.is_null() {
                raise_alloc_error(err, b"Failed to allocate hbd_mc_buf\0");
            }
            ::core::ptr::write_bytes(hbd_mc_buf.cast::<u8>(), 0, buf_size as usize);
            (*thread_data).mc_buf[ref_0] = (hbd_mc_buf as usize >> 1) as *mut u8;
        } else {
            let mc_buf = aom_memalign(16, buf_size as usize).cast::<u8>();
            if mc_buf.is_null() {
                raise_alloc_error(err, b"Failed to allocate thread_data->mc_buf[ref]\0");
            }
            ::core::ptr::write_bytes(mc_buf, 0, buf_size as usize);
            (*thread_data).mc_buf[ref_0] = mc_buf;
        }
    }
    (*thread_data).mc_buf_size = buf_size;
    (*thread_data).tmp_conv_dst = aom_memalign(
        32,
        ((1 << 7) * (1 << 7)) * ::core::mem::size_of::<CONV_BUF_TYPE>(),
    )
    .cast::<CONV_BUF_TYPE>();
    if (*thread_data).tmp_conv_dst.is_null() {
        raise_alloc_error(err, b"Failed to allocate thread_data->tmp_conv_dst\0");
    }
    (*thread_data).seg_mask = aom_memalign(16, 2 * (1 << 7) * (1 << 7)).cast::<u8>();
    if (*thread_data).seg_mask.is_null() {
        raise_alloc_error(err, b"Failed to allocate thread_data->seg_mask\0");
    }
    for i in 0..2 {
        (*thread_data).tmp_obmc_bufs[i] =
            aom_memalign(16, 2 * 3 * (1 << 7) * (1 << 7)).cast::<u8>();
        if (*thread_data).tmp_obmc_bufs[i].is_null() {
            raise_alloc_error(err, b"Failed to allocate thread_data->tmp_obmc_bufs[i]\0");
        }
    }
}

// SAFETY: caller guarantees `pbi` is valid and all workers are idle or being synced.
#[inline]
unsafe fn run_dec_workers(
    pbi: *mut AV1Decoder,
    worker_hook: AVxWorkerHook,
    data_end: *const u8,
    num_workers: i32,
) {
    let winterface = aom_get_worker_interface();
    for worker_idx in 0..num_workers {
        let worker = (*pbi).tile_workers.offset(worker_idx as isize);
        let thread_data = (*pbi).thread_data.offset(worker_idx as isize);
        let td = (*thread_data).td;
        (*td).dcb = (*pbi).dcb;
        (*td).dcb.corrupted = 0;
        (*td).dcb.mc_buf = (*td).mc_buf;
        (*td).dcb.xd.tmp_conv_dst = (*td).tmp_conv_dst;
        if worker_idx != 0 {
            (*td).dcb.xd.seg_mask = (*td).seg_mask;
        }
        (*td).dcb.xd.tmp_obmc_bufs = (*td).tmp_obmc_bufs;
        ((*winterface).sync).expect("non-null function pointer")(worker);
        (*worker).hook = worker_hook;
        (*worker).data1 = thread_data.cast::<::core::ffi::c_void>();
        (*worker).data2 = pbi.cast::<::core::ffi::c_void>();
    }
    for worker_idx in (0..num_workers).rev() {
        let worker = (*pbi).tile_workers.offset(worker_idx as isize);
        let thread_data = (*worker).data1.cast::<DecWorkerData>();
        (*thread_data).data_end = data_end;
        (*worker).had_error = 0;
        if worker_idx == 0 {
            ((*winterface).execute).expect("non-null function pointer")(worker);
        } else {
            ((*winterface).launch).expect("non-null function pointer")(worker);
        }
    }
    let mut corrupted = 0;
    for worker_idx in (0..num_workers).rev() {
        let worker = (*pbi).tile_workers.offset(worker_idx as isize);
        let ok = ((*winterface).sync).expect("non-null function pointer")(worker);
        aom_merge_corrupted_flag(&raw mut corrupted, i32::from(ok == 0));
    }
    (*pbi).dcb.corrupted = corrupted;
}

// SAFETY: caller guarantees `pbi` is valid and no workers are currently running.
#[inline]
unsafe fn decode_mt_init(pbi: *mut AV1Decoder) {
    let cm = &raw mut (*pbi).common;
    let err = (*cm).error;
    let winterface = aom_get_worker_interface();
    if (*pbi).num_workers == 0 {
        let num_threads = (*pbi).max_threads;
        (*pbi).tile_workers =
            aom_malloc((num_threads as usize).wrapping_mul(::core::mem::size_of::<AVxWorker>()))
                .cast::<AVxWorker>();
        if (*pbi).tile_workers.is_null() {
            raise_alloc_error(err, b"Failed to allocate pbi->tile_workers\0");
        }
        (*pbi).thread_data = aom_calloc(
            num_threads as usize,
            ::core::mem::size_of::<DecWorkerData>(),
        )
        .cast::<DecWorkerData>();
        if (*pbi).thread_data.is_null() {
            raise_alloc_error(err, b"Failed to allocate pbi->thread_data\0");
        }
        for worker_idx in 0..num_threads {
            let worker = (*pbi).tile_workers.offset(worker_idx as isize);
            let thread_data = (*pbi).thread_data.offset(worker_idx as isize);
            ((*winterface).init).expect("non-null function pointer")(worker);
            (*worker).thread_name = b"aom tile worker\0".as_ptr().cast::<::core::ffi::c_char>();
            if worker_idx != 0
                && ((*winterface).reset).expect("non-null function pointer")(worker) == 0
            {
                aom_internal_error(
                    &raw mut (*pbi).error,
                    AOM_CODEC_ERROR,
                    b"Tile decoder thread creation failed\0"
                        .as_ptr()
                        .cast::<::core::ffi::c_char>(),
                );
            }
            (*pbi).num_workers += 1;
            if worker_idx != 0 {
                let td =
                    aom_memalign(32, ::core::mem::size_of::<ThreadData>()).cast::<ThreadData>();
                if td.is_null() {
                    raise_alloc_error(err, b"Failed to allocate thread_data->td\0");
                }
                ::core::ptr::write_bytes(td, 0, 1);
                (*thread_data).td = td;
            } else {
                (*thread_data).td = &raw mut (*pbi).td;
            }
            (*thread_data).error_info.error_code = AOM_CODEC_OK;
            (*thread_data).error_info.setjmp = 0;
        }
    }
    let use_highbd = (*(*cm).seq_params).use_highbitdepth as i32;
    let buf_size = MC_TEMP_BUF_PELS << use_highbd;
    for worker_idx in 1..(*pbi).max_threads {
        let td = (*(*pbi).thread_data.offset(worker_idx as isize)).td;
        if (*td).mc_buf_size != buf_size {
            av1_free_mc_tmp_buf(td);
            allocate_mc_tmp_buf(cm, td, buf_size, use_highbd);
        }
    }
}

// SAFETY: caller guarantees `pbi` is valid, `tile_data` and `tile_buffers` cover
// the requested window, and no workers are running.
#[inline]
unsafe fn tile_mt_queue(
    pbi: *mut AV1Decoder,
    tile_cols: i32,
    tile_rows: i32,
    win: &core::TileDecodeWindow,
    start_tile: i32,
    end_tile: i32,
) {
    let cm = &raw mut (*pbi).common;
    let tile_mt_info = &raw mut (*pbi).tile_mt_info;
    if (*tile_mt_info).alloc_tile_cols != tile_cols || (*tile_mt_info).alloc_tile_rows != tile_rows
    {
        av1_dealloc_dec_jobs(tile_mt_info);
        alloc_dec_jobs(tile_mt_info, cm, tile_rows, tile_cols);
    }
    let mut enqueued = 0i32;
    (*tile_mt_info).jobs_dequeued = 0;
    for row in win.tile_rows_start..win.tile_rows_end {
        for col in win.tile_cols_start..win.tile_cols_end {
            let idx = row * tile_cols + col;
            if idx < start_tile || idx > end_tile {
                continue;
            }
            let slot = (*tile_mt_info).job_queue.offset(enqueued as isize);
            (*slot).tile_buffer = &raw mut (*pbi).tile_buffers[row as usize][col as usize];
            (*slot).tile_data = (*pbi).tile_data.offset(idx as isize);
            enqueued += 1;
        }
    }
    (*tile_mt_info).jobs_enqueued = enqueued;
    if enqueued > 1 {
        let jobs = ::core::slice::from_raw_parts_mut((*tile_mt_info).job_queue, enqueued as usize);
        jobs.sort_by(|a, b| (*b.tile_buffer).size.cmp(&(*a.tile_buffer).size));
    }
}

// SAFETY: caller guarantees `pbi` and `data..data_end` are valid for multi-threaded tile decoding.
unsafe fn decode_tiles_mt(
    pbi: *mut AV1Decoder,
    data: *const u8,
    data_end: *const u8,
    start_tile: i32,
    end_tile: i32,
) -> *const u8 {
    let cm = &raw mut (*pbi).common;
    let tile_cols = (*cm).tiles.cols;
    let tile_rows = (*cm).tiles.rows;
    let n_tiles = tile_cols * tile_rows;
    let large_scale = (*cm).tiles.large_scale != 0;
    let win = core::compute_tile_decode_window(
        large_scale,
        tile_rows,
        tile_cols,
        (*pbi).dec_tile_row,
        (*pbi).dec_tile_col,
        false,
        (*cm).features.disable_cdf_update,
    );
    let tile_count_tg = end_tile - start_tile + 1;
    let num_workers = (*pbi).max_threads.min(tile_count_tg);
    if core::tile_window_is_empty(&win, tile_cols, start_tile, end_tile) {
        return data;
    }
    c_assert!(
        tile_rows <= 64
            && tile_cols <= 64
            && tile_count_tg > 0
            && num_workers > 0
            && start_tile <= end_tile
            && start_tile >= 0
            && end_tile < n_tiles,
        c"valid tile_mt bounds",
        c"upstream/aom/av1/decoder/decodeframe.c",
        3697,
        c"decode_tiles_mt"
    );
    decode_mt_init(pbi);
    let tile_buffers = (*pbi).tile_buffers.as_mut_ptr();
    let raw_data_end = if large_scale {
        c_assert!(
            (*pbi).ext_tile_debug == 1,
            c"pbi->ext_tile_debug == 1",
            c"upstream/aom/av1/decoder/decodeframe.c",
            3703,
            c"decode_tiles_mt"
        );
        get_ls_tile_buffers(pbi, data, data_end, tile_buffers)
    } else {
        get_tile_buffers(pbi, data, data_end, tile_buffers, start_tile, end_tile);
        ::core::ptr::null()
    };
    if (*pbi).tile_data.is_null() || n_tiles != (*pbi).allocated_tiles {
        decoder_alloc_tile_data(pbi, n_tiles);
    }
    ensure_seg_mask_allocated(pbi);
    for row in 0..tile_rows {
        for col in 0..tile_cols {
            let td = (*pbi).tile_data.offset((row * tile_cols + col) as isize);
            av1_tile_init(&raw mut (*td).tile_info, cm, row, col);
        }
    }
    tile_mt_queue(pbi, tile_cols, tile_rows, &win, start_tile, end_tile);
    run_dec_workers(pbi, Some(tile_worker_hook), data_end, num_workers);
    if (*pbi).dcb.corrupted != 0 {
        aom_internal_error(
            &raw mut (*pbi).error,
            AOM_CODEC_CORRUPT_FRAME,
            b"Failed to decode tile data\0"
                .as_ptr()
                .cast::<::core::ffi::c_char>(),
        );
    }
    if large_scale {
        if n_tiles == 1 {
            return aom_reader_find_end(&(*(*pbi).tile_data).bit_reader);
        }
        return raw_data_end;
    }
    aom_reader_find_end(&(*(*pbi).tile_data.offset(end_tile as isize)).bit_reader)
}

// SAFETY: caller guarantees `pbi` is valid and no workers are running.
#[inline]
unsafe fn dec_alloc_cb_buf(pbi: *mut AV1Decoder) {
    let cm = &raw mut (*pbi).common;
    let mib_log2 = (*(*cm).seq_params).mib_size_log2;
    let size =
        (((*cm).mi_params.mi_rows >> mib_log2) + 1) * (((*cm).mi_params.mi_cols >> mib_log2) + 1);
    if (*pbi).cb_buffer_alloc_size < size {
        av1_dec_free_cb_buf(pbi);
        let bytes = ::core::mem::size_of::<CB_BUFFER>().wrapping_mul(size as usize);
        (*pbi).cb_buffer_base = aom_memalign(32, bytes).cast::<CB_BUFFER>();
        if (*pbi).cb_buffer_base.is_null() {
            raise_alloc_error((*cm).error, b"Failed to allocate pbi->cb_buffer_base\0");
        }
        ::core::ptr::write_bytes((*pbi).cb_buffer_base.cast::<u8>(), 0, bytes);
        (*pbi).cb_buffer_alloc_size = size;
    }
}

// SAFETY: caller guarantees `pbi` is valid, `tile_data` is allocated with
// `max_sb_rows` sync rows, and no workers are running.
#[inline]
unsafe fn row_mt_frame_init(
    pbi: *mut AV1Decoder,
    win: &core::TileDecodeWindow,
    start_tile: i32,
    end_tile: i32,
    max_sb_rows: i32,
) {
    let cm = &raw mut (*pbi).common;
    let info = &raw mut (*pbi).frame_row_mt_info;
    (*info).tile_rows_start = win.tile_rows_start;
    (*info).tile_rows_end = win.tile_rows_end;
    (*info).tile_cols_start = win.tile_cols_start;
    (*info).tile_cols_end = win.tile_cols_end;
    (*info).start_tile = start_tile;
    (*info).end_tile = end_tile;
    (*info).mi_rows_to_decode = 0;
    (*info).mi_rows_parse_done = 0;
    (*info).mi_rows_decode_started = 0;
    (*info).row_mt_exit = 0;

    let tile_cols = (*cm).tiles.cols;
    let mask = (1 << (*(*cm).seq_params).mib_size_log2) - 1;
    let intrabc_delay = av1_get_intrabc_extra_top_right_sb_delay(cm);
    for tile_row in win.tile_rows_start..win.tile_rows_end {
        for tile_col in win.tile_cols_start..win.tile_cols_end {
            let idx = tile_row * tile_cols + tile_col;
            if idx < start_tile || idx > end_tile {
                continue;
            }
            let tile_data = (*pbi).tile_data.offset(idx as isize);
            let ti = &(*tile_data).tile_info;
            let sync = &raw mut (*tile_data).dec_row_mt_sync;
            (*sync).mi_rows_parse_done = 0;
            (*sync).mi_rows_decode_started = 0;
            (*sync).num_threads_working = 0;
            (*sync).mi_rows = (ti.mi_row_end - ti.mi_row_start + mask) & !mask;
            (*sync).mi_cols = (ti.mi_col_end - ti.mi_col_start + mask) & !mask;
            (*sync).intrabc_extra_top_right_sb_delay = intrabc_delay;
            (*info).mi_rows_to_decode += (*sync).mi_rows;
            ::core::ptr::write_bytes(
                (*sync).cur_sb_col.cast::<u8>(),
                0xff,
                ::core::mem::size_of::<i32>().wrapping_mul(max_sb_rows as usize),
            );
        }
    }
    if (*pbi).row_mt_mutex_.is_null() {
        (*pbi).row_mt_mutex_ =
            aom_malloc(::core::mem::size_of::<pthread_mutex_t>()).cast::<pthread_mutex_t>();
        if (*pbi).row_mt_mutex_.is_null() {
            raise_alloc_error((*cm).error, b"Failed to allocate pbi->row_mt_mutex_\0");
        }
        crate::platform::sync_op(crate::platform::SyncOp::MutexInit(
            (*pbi).row_mt_mutex_,
            ::core::ptr::null(),
        ));
    }
    if (*pbi).row_mt_cond_.is_null() {
        (*pbi).row_mt_cond_ =
            aom_malloc(::core::mem::size_of::<pthread_cond_t>()).cast::<pthread_cond_t>();
        if (*pbi).row_mt_cond_.is_null() {
            raise_alloc_error((*cm).error, b"Failed to allocate pbi->row_mt_cond_\0");
        }
        crate::platform::sync_op(crate::platform::SyncOp::CondInit(
            (*pbi).row_mt_cond_,
            ::core::ptr::null(),
        ));
    }
}

// SAFETY: caller guarantees `pbi` and `data..data_end` are valid for row-MT tile decoding.
unsafe fn decode_tiles_row_mt(
    pbi: *mut AV1Decoder,
    data: *const u8,
    data_end: *const u8,
    start_tile: i32,
    end_tile: i32,
) -> *const u8 {
    let cm = &raw mut (*pbi).common;
    let tile_cols = (*cm).tiles.cols;
    let tile_rows = (*cm).tiles.rows;
    let n_tiles = tile_cols * tile_rows;
    let large_scale = (*cm).tiles.large_scale != 0;
    let win = core::compute_tile_decode_window(
        large_scale,
        tile_rows,
        tile_cols,
        (*pbi).dec_tile_row,
        (*pbi).dec_tile_col,
        false,
        (*cm).features.disable_cdf_update,
    );
    let tile_count_tg = end_tile - start_tile + 1;
    let max_threads = (*pbi).max_threads;
    if core::tile_window_is_empty(&win, tile_cols, start_tile, end_tile) {
        return data;
    }
    c_assert!(
        tile_rows <= 64
            && tile_cols <= 64
            && tile_count_tg > 0
            && max_threads > 0
            && start_tile <= end_tile
            && start_tile >= 0
            && end_tile < n_tiles,
        c"valid row_mt bounds",
        c"upstream/aom/av1/decoder/decodeframe.c",
        3881,
        c"decode_tiles_row_mt"
    );
    decode_mt_init(pbi);
    let tile_buffers = (*pbi).tile_buffers.as_mut_ptr();
    let raw_data_end = if large_scale {
        c_assert!(
            (*pbi).ext_tile_debug == 1,
            c"pbi->ext_tile_debug == 1",
            c"upstream/aom/av1/decoder/decodeframe.c",
            3889,
            c"decode_tiles_row_mt"
        );
        get_ls_tile_buffers(pbi, data, data_end, tile_buffers)
    } else {
        get_tile_buffers(pbi, data, data_end, tile_buffers, start_tile, end_tile);
        ::core::ptr::null()
    };
    if (*pbi).tile_data.is_null() || n_tiles != (*pbi).allocated_tiles {
        if !(*pbi).tile_data.is_null() {
            for i in 0..(*pbi).allocated_tiles {
                av1_dec_row_mt_dealloc(
                    &raw mut (*(*pbi).tile_data.offset(i as isize)).dec_row_mt_sync,
                );
            }
        }
        decoder_alloc_tile_data(pbi, n_tiles);
    }
    ensure_seg_mask_allocated(pbi);
    let mut max_sb_rows = 0;
    let mut num_workers = 0;
    for row in 0..tile_rows {
        for col in 0..tile_cols {
            let td = (*pbi).tile_data.offset((row * tile_cols + col) as isize);
            av1_tile_init(&raw mut (*td).tile_info, cm, row, col);
            let sb_rows = av1_get_sb_rows_in_tile(cm, &raw const (*td).tile_info);
            max_sb_rows = max_sb_rows.max(sb_rows);
            num_workers += core::max_row_mt_workers_for_sb_rows(sb_rows);
        }
    }
    num_workers = num_workers.min(max_threads);
    if (*pbi).allocated_row_mt_sync_rows != max_sb_rows {
        for i in 0..n_tiles {
            let sync = &raw mut (*(*pbi).tile_data.offset(i as isize)).dec_row_mt_sync;
            av1_dec_row_mt_dealloc(sync);
            dec_row_mt_alloc(sync, cm, max_sb_rows);
        }
        (*pbi).allocated_row_mt_sync_rows = max_sb_rows;
    }
    tile_mt_queue(pbi, tile_cols, tile_rows, &win, start_tile, end_tile);
    dec_alloc_cb_buf(pbi);
    row_mt_frame_init(pbi, &win, start_tile, end_tile, max_sb_rows);
    run_dec_workers(pbi, Some(row_mt_worker_hook), data_end, num_workers);
    if (*pbi).dcb.corrupted != 0 {
        aom_internal_error(
            &raw mut (*pbi).error,
            AOM_CODEC_CORRUPT_FRAME,
            b"Failed to decode tile data\0"
                .as_ptr()
                .cast::<::core::ffi::c_char>(),
        );
    }
    if large_scale {
        if n_tiles == 1 {
            return aom_reader_find_end(&(*(*pbi).tile_data).bit_reader);
        }
        return raw_data_end;
    }
    aom_reader_find_end(&(*(*pbi).tile_data.offset(end_tile as isize)).bit_reader)
}

// SAFETY: C-ABI error callback invoked by `aom_read_bit_buffer` when `data`
// points to an initialized `AV1_COMMON` with an active `error` `setjmp` target.
#[inline]
unsafe extern "C-unwind" fn error_handler(data: *mut ::core::ffi::c_void) {
    let cm = data.cast::<AV1_COMMON>();
    aom_internal_error(
        (*cm).error,
        AOM_CODEC_CORRUPT_FRAME,
        b"Truncated packet\0".as_ptr().cast::<::core::ffi::c_char>(),
    );
}

// SAFETY: caller guarantees `cm` and `rb` are valid during single-threaded header parsing.
#[inline]
unsafe fn read_film_grain(cm: *mut AV1_COMMON, rb: *mut aom_read_bit_buffer) {
    let seq = &*(*cm).seq_params;
    if seq.film_grain_params_present != 0 && ((*cm).show_frame != 0 || (*cm).showable_frame != 0) {
        let remapped = (*cm).remapped_ref_idx;
        let remapped_7 = [
            remapped[0],
            remapped[1],
            remapped[2],
            remapped[3],
            remapped[4],
            remapped[5],
            remapped[6],
        ];
        let res = with_bit_cursor(rb, |cursor| {
            core::read_film_grain_params_core(
                &mut (*cm).film_grain_params,
                seq,
                (*cm).current_frame.frame_type,
                &remapped_7,
                cursor,
            )
        });
        match res {
            Ok(core::FilmGrainReadResult::Done) => {}
            Ok(core::FilmGrainReadResult::CopyFromRef {
                ref_idx,
                random_seed,
            }) => {
                let buf = (*cm).ref_frame_map[ref_idx];
                if buf.is_null() {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_UNSUP_BITSTREAM,
                        b"Invalid Film grain reference idx\0"
                            .as_ptr()
                            .cast::<::core::ffi::c_char>(),
                    );
                }
                if (*buf).film_grain_params_present == 0 {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_UNSUP_BITSTREAM,
                        b"Film grain reference parameters not available\0"
                            .as_ptr()
                            .cast::<::core::ffi::c_char>(),
                    );
                }
                (*cm).film_grain_params = (*buf).film_grain_params;
                (*cm).film_grain_params.random_seed = random_seed;
            }
            Err(core::FilmGrainReadError::Static(e)) => raise_error((*cm).error, e.code, e.msg),
            Err(core::FilmGrainReadError::InvalidRefIdx {
                ref_idx,
                remapped_ref_idx,
            }) => {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_UNSUP_BITSTREAM,
                    b"Invalid film grain reference idx %d. ref_frame_idx = {%d, %d, %d, %d, %d, %d, %d}\0"
                        .as_ptr()
                        .cast::<::core::ffi::c_char>(),
                    ref_idx,
                    remapped_ref_idx[0],
                    remapped_ref_idx[1],
                    remapped_ref_idx[2],
                    remapped_ref_idx[3],
                    remapped_ref_idx[4],
                    remapped_ref_idx[5],
                    remapped_ref_idx[6],
                );
            }
        }
    } else {
        (*cm).film_grain_params = core::zeroed_film_grain();
    }
    (*cm).film_grain_params.bit_depth = seq.bit_depth as u32;
    (*(*cm).cur_frame).film_grain_params = (*cm).film_grain_params;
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

// SAFETY: caller guarantees `cm` and `rb` are valid during single-threaded header parsing.
#[inline]
unsafe fn read_global_motion(cm: *mut AV1_COMMON, rb: *mut aom_read_bit_buffer) {
    let allow_hp = (*cm).features.allow_high_precision_mv;
    for frame in (LAST_FRAME as usize)..=(ALTREF_FRAME as usize) {
        let ref_params = if !(*cm).prev_frame.is_null() {
            &(*(*cm).prev_frame).global_motion[frame]
        } else {
            &default_warp_params
        };
        let mut params = with_bit_cursor(rb, |cursor| {
            core::read_global_motion_params_core(ref_params, cursor, allow_hp)
        });
        if av1_get_shear_params(&raw mut params) == 0 {
            params.invalid = 1;
        }
        (*cm).global_motion[frame] = params;
    }
    (*(*cm).cur_frame).global_motion = (*cm).global_motion;
}

// SAFETY: caller guarantees `cm` is valid and buffer pool is either locked or unused by workers.
#[inline]
unsafe fn reset_ref_frame_map(cm: *mut AV1_COMMON) {
    let pool = (*cm).buffer_pool;
    for slot in &mut (*cm).ref_frame_map {
        decrease_ref_count(*slot, pool);
        *slot = ::core::ptr::null_mut();
    }
}

// SAFETY: caller guarantees `pbi` is valid during single-threaded header parsing.
#[inline]
unsafe fn update_ref_frame_id(pbi: *mut AV1Decoder) {
    let flags = (*pbi).common.current_frame.refresh_frame_flags;
    let cur_id = (*pbi).common.current_frame_id;
    for i in 0..(REF_FRAMES as usize) {
        if ((flags >> i) & 1) != 0 {
            (*pbi).common.ref_frame_id[i] = cur_id;
            (*pbi).valid_for_referencing[i] = 1;
        }
    }
}

// SAFETY: caller guarantees `cm` is valid with an initialized `buffer_pool`.
#[inline]
unsafe fn reset_frame_buffers(cm: *mut AV1_COMMON) {
    let pool = (*cm).buffer_pool;
    let frame_bufs = (*pool).frame_bufs;
    lock_buffer_pool(pool);
    reset_ref_frame_map(cm);
    c_assert!(
        (*(*cm).cur_frame).ref_count == 1,
        c"cm->cur_frame->ref_count == 1",
        c"upstream/aom/av1/decoder/decodeframe.c",
        4553,
        c"reset_frame_buffers"
    );
    for i in 0..((*pool).num_frame_bufs as isize) {
        let fb = frame_bufs.offset(i);
        if !((*fb).ref_count > 0 && fb != (*cm).cur_frame) {
            (*fb).order_hint = 0;
            (*fb).ref_order_hints = [0; 7];
        }
    }
    av1_zero_unused_internal_frame_buffers(&raw mut (*pool).int_frame_buffers);
    unlock_buffer_pool(pool);
}

// SAFETY: caller guarantees `pbi` and `rb` are valid during single-threaded header parsing.
unsafe fn read_uncompressed_header(pbi: *mut AV1Decoder, rb: *mut aom_read_bit_buffer) -> i32 {
    let cm = &raw mut (*pbi).common;
    let seq = (*cm).seq_params;
    let current_frame = &raw mut (*cm).current_frame;
    let features = &raw mut (*cm).features;
    let xd = &raw mut (*pbi).dcb.xd;
    let pool = (*cm).buffer_pool;
    let frame_bufs = (*pool).frame_bufs;

    (*pbi).sframe_info.is_s_frame = 0;
    (*pbi).sframe_info.is_s_frame_at_altref = 0;
    if (*pbi).sequence_header_ready == 0 {
        raise_error(
            &raw mut (*pbi).error,
            AOM_CODEC_CORRUPT_FRAME,
            b"No sequence header\0",
        );
    }

    if (*seq).reduced_still_picture_hdr != 0 {
        (*cm).show_existing_frame = 0;
        (*cm).show_frame = 1;
        (*current_frame).frame_type = KEY_FRAME as FRAME_TYPE;
        if (*pbi).sequence_header_changed != 0 {
            (*pbi).sequence_header_changed = 0;
            (*pbi).decoding_first_frame = 1;
            reset_frame_buffers(cm);
        }
        (*features).error_resilient_mode = true;
    } else {
        (*cm).show_existing_frame = aom_rb_read_bit(rb);
        (*pbi).reset_decoder_state = 0;
        if (*cm).show_existing_frame != 0 {
            if (*pbi).sequence_header_changed != 0 {
                raise_error(
                    &raw mut (*pbi).error,
                    AOM_CODEC_CORRUPT_FRAME,
                    b"New sequence header starts with a show_existing_frame.\0",
                );
            }
            let existing_idx = aom_rb_read_literal(rb, 3) as usize;
            let frame_to_show = (*cm).ref_frame_map[existing_idx];
            if frame_to_show.is_null() {
                raise_error(
                    &raw mut (*pbi).error,
                    AOM_CODEC_UNSUP_BITSTREAM,
                    b"Buffer does not contain a decoded frame\0",
                );
            }
            if (*seq).decoder_model_info_present_flag != 0
                && (*seq).timing_info.equal_picture_interval == 0
            {
                let len = (*seq).decoder_model_info.frame_presentation_time_length;
                (*cm).frame_presentation_time =
                    with_bit_cursor(rb, |cursor| cursor.read_unsigned_literal(len));
            }
            if (*seq).frame_id_numbers_present_flag != 0 {
                let display_id = aom_rb_read_literal(rb, (*seq).frame_id_length);
                if display_id != (*cm).ref_frame_id[existing_idx]
                    || (*pbi).valid_for_referencing[existing_idx] == 0
                {
                    raise_error(
                        &raw mut (*pbi).error,
                        AOM_CODEC_CORRUPT_FRAME,
                        b"Reference buffer frame ID mismatch\0",
                    );
                }
            }
            lock_buffer_pool(pool);
            c_assert!(
                (*frame_to_show).ref_count > 0
                    && (*(*cm).cur_frame).ref_count == 1
                    && (*(*cm).cur_frame).raw_frame_buffer.data.is_null(),
                c"valid show_existing_frame buffer state",
                c"upstream/aom/av1/decoder/decodeframe.c",
                4639,
                c"read_uncompressed_header"
            );
            assign_frame_buffer_p(&raw mut (*cm).cur_frame, frame_to_show);
            (*pbi).reset_decoder_state =
                i32::from((*frame_to_show).frame_type as i32 == KEY_FRAME as i32);
            unlock_buffer_pool(pool);
            (*cm).lf.filter_level = [0, 0];
            (*cm).show_frame = 1;
            (*current_frame).order_hint = (*frame_to_show).order_hint;
            if (*frame_to_show).showable_frame == 0 {
                raise_error(
                    &raw mut (*pbi).error,
                    AOM_CODEC_UNSUP_BITSTREAM,
                    b"Buffer does not contain a showable frame\0",
                );
            }
            if (*pbi).reset_decoder_state != 0 {
                (*frame_to_show).showable_frame = 0;
            }
            (*cm).film_grain_params = (*frame_to_show).film_grain_params;
            if (*pbi).reset_decoder_state != 0 {
                (*current_frame).frame_type = KEY_FRAME as FRAME_TYPE;
                (*current_frame).refresh_frame_flags = (1 << REF_FRAMES as i32) - 1;
                (*cm).remapped_ref_idx.fill(INVALID_IDX);
                if (*pbi).need_resync != 0 {
                    reset_ref_frame_map(cm);
                    (*pbi).need_resync = 0;
                }
                (*cm).current_frame_id = (*cm).ref_frame_id[existing_idx];
                update_ref_frame_id(pbi);
                (*features).refresh_frame_context =
                    REFRESH_FRAME_CONTEXT_DISABLED as REFRESH_FRAME_CONTEXT_MODE;
            } else {
                (*current_frame).refresh_frame_flags = 0;
            }
            return 0;
        }
        (*current_frame).frame_type = aom_rb_read_literal(rb, 2) as FRAME_TYPE;
        if (*pbi).sequence_header_changed != 0 {
            if (*current_frame).frame_type as i32 == KEY_FRAME as i32 {
                (*pbi).sequence_header_changed = 0;
                (*pbi).decoding_first_frame = 1;
                reset_frame_buffers(cm);
            } else {
                raise_error(
                    &raw mut (*pbi).error,
                    AOM_CODEC_CORRUPT_FRAME,
                    b"Sequence header has changed without a keyframe.\0",
                );
            }
        }
        (*cm).show_frame = aom_rb_read_bit(rb);
        if (*cm).show_frame == 0 {
            (*pbi).is_arf_frame_present = 1;
        }
        if (*cm).show_frame == 0 && (*current_frame).frame_type as i32 == KEY_FRAME as i32 {
            (*pbi).is_fwd_kf_present = 1;
        }
        if (*current_frame).frame_type as i32 == S_FRAME as i32 {
            (*pbi).sframe_info.is_s_frame = 1;
            (*pbi).sframe_info.is_s_frame_at_altref = i32::from((*cm).show_frame == 0);
        }
        if (*seq).still_picture != 0
            && ((*current_frame).frame_type as i32 != KEY_FRAME as i32 || (*cm).show_frame == 0)
        {
            raise_error(
                &raw mut (*pbi).error,
                AOM_CODEC_CORRUPT_FRAME,
                b"Still pictures must be coded as shown keyframes\0",
            );
        }
        (*cm).showable_frame = i32::from((*current_frame).frame_type as i32 != KEY_FRAME as i32);
        if (*cm).show_frame != 0 {
            if (*seq).decoder_model_info_present_flag != 0
                && (*seq).timing_info.equal_picture_interval == 0
            {
                let len = (*seq).decoder_model_info.frame_presentation_time_length;
                (*cm).frame_presentation_time =
                    with_bit_cursor(rb, |cursor| cursor.read_unsigned_literal(len));
            }
        } else {
            (*cm).showable_frame = aom_rb_read_bit(rb);
        }
        (*(*cm).cur_frame).showable_frame = (*cm).showable_frame;
        (*features).error_resilient_mode = frame_is_sframe(cm) != 0
            || ((*current_frame).frame_type as i32 == KEY_FRAME as i32 && (*cm).show_frame != 0)
            || aom_rb_read_bit(rb) != 0;
    }

    if (*current_frame).frame_type as i32 == KEY_FRAME as i32 && (*cm).show_frame != 0 {
        (*pbi).valid_for_referencing = [0; 8];
    }
    (*features).disable_cdf_update = aom_rb_read_bit(rb) != 0;
    (*features).allow_screen_content_tools = if (*seq).force_screen_content_tools == 2 {
        aom_rb_read_bit(rb) != 0
    } else {
        (*seq).force_screen_content_tools != 0
    };
    (*features).cur_frame_force_integer_mv = if (*features).allow_screen_content_tools {
        if (*seq).force_integer_mv == 2 {
            aom_rb_read_bit(rb) != 0
        } else {
            (*seq).force_integer_mv != 0
        }
    } else {
        false
    };

    let mut frame_size_override_flag = 0;
    (*features).allow_intrabc = false;
    (*features).primary_ref_frame = PRIMARY_REF_NONE;
    if (*seq).reduced_still_picture_hdr == 0 {
        if (*seq).frame_id_numbers_present_flag != 0 {
            let id_len = (*seq).frame_id_length;
            let diff_len = (*seq).delta_frame_id_length;
            let have_prev = (*pbi).decoding_first_frame == 0
                && !((*current_frame).frame_type as i32 == KEY_FRAME as i32
                    && (*cm).show_frame != 0);
            let prev_id = if have_prev { (*cm).current_frame_id } else { 0 };
            (*cm).current_frame_id = aom_rb_read_literal(rb, id_len);
            if have_prev && !core::validate_frame_id_delta((*cm).current_frame_id, prev_id, id_len)
            {
                raise_error(
                    &raw mut (*pbi).error,
                    AOM_CODEC_CORRUPT_FRAME,
                    b"Invalid value of current_frame_id\0",
                );
            }
            core::invalidate_expired_ref_frame_ids(
                (*cm).current_frame_id,
                id_len,
                diff_len,
                &(*cm).ref_frame_id,
                &mut (*pbi).valid_for_referencing,
            );
        }
        frame_size_override_flag = if frame_is_sframe(cm) != 0 {
            1
        } else {
            aom_rb_read_bit(rb)
        };
        (*current_frame).order_hint =
            aom_rb_read_literal(rb, (*seq).order_hint_info.order_hint_bits_minus_1 + 1) as u32;
        if (*seq).order_hint_info.enable_order_hint != 0 {
            (*current_frame).frame_number = (*current_frame).order_hint;
        }
        if !(*features).error_resilient_mode && frame_is_intra_only(cm) == 0 {
            (*features).primary_ref_frame = aom_rb_read_literal(rb, PRIMARY_REF_BITS);
        }
    }

    if (*seq).decoder_model_info_present_flag != 0 {
        (*pbi).buffer_removal_time_present = aom_rb_read_bit(rb) != 0;
        if (*pbi).buffer_removal_time_present {
            with_bit_cursor(rb, |cursor| {
                core::read_buffer_removal_times(
                    &*seq,
                    (*cm).temporal_layer_id,
                    (*cm).spatial_layer_id,
                    &mut (*cm).buffer_removal_times,
                    cursor,
                );
            });
        }
    }

    if (*current_frame).frame_type as i32 == KEY_FRAME as i32 {
        (*current_frame).refresh_frame_flags = if (*cm).show_frame == 0 {
            aom_rb_read_literal(rb, REF_FRAMES as i32)
        } else {
            (1 << REF_FRAMES as i32) - 1
        };
        (*cm).remapped_ref_idx.fill(INVALID_IDX);
        if (*pbi).need_resync != 0 {
            reset_ref_frame_map(cm);
            (*pbi).need_resync = 0;
        }
    } else if (*current_frame).frame_type as i32 == INTRA_ONLY_FRAME as i32 {
        (*current_frame).refresh_frame_flags = aom_rb_read_literal(rb, REF_FRAMES as i32);
        if (*current_frame).refresh_frame_flags == 0xff {
            raise_error(
                &raw mut (*pbi).error,
                AOM_CODEC_UNSUP_BITSTREAM,
                b"Intra only frames cannot have refresh flags 0xFF\0",
            );
        }
        if (*pbi).need_resync != 0 {
            reset_ref_frame_map(cm);
            (*pbi).need_resync = 0;
        }
    } else if (*pbi).need_resync != 1 {
        (*current_frame).refresh_frame_flags = if frame_is_sframe(cm) != 0 {
            0xff
        } else {
            aom_rb_read_literal(rb, REF_FRAMES as i32)
        };
    }

    if (frame_is_intra_only(cm) == 0 || (*current_frame).refresh_frame_flags != 0xff)
        && (*features).error_resilient_mode
        && (*seq).order_hint_info.enable_order_hint != 0
    {
        for ref_idx in 0..(REF_FRAMES as usize) {
            let order_hint =
                aom_rb_read_literal(rb, (*seq).order_hint_info.order_hint_bits_minus_1 + 1) as u32;
            let mut buf = (*cm).ref_frame_map[ref_idx];
            if buf.is_null() || order_hint != (*buf).order_hint {
                if !buf.is_null() {
                    lock_buffer_pool(pool);
                    decrease_ref_count(buf, pool);
                    unlock_buffer_pool(pool);
                    (*cm).ref_frame_map[ref_idx] = ::core::ptr::null_mut();
                }
                let buf_idx = get_free_fb(cm);
                if buf_idx == INVALID_IDX {
                    raise_error(
                        &raw mut (*pbi).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Unable to find free frame buffer\0",
                    );
                }
                buf = frame_bufs.offset(buf_idx as isize);
                lock_buffer_pool(pool);
                if aom_realloc_frame_buffer(
                    &raw mut (*buf).buf,
                    (*seq).max_frame_width,
                    (*seq).max_frame_height,
                    (*seq).subsampling_x,
                    (*seq).subsampling_y,
                    (*seq).use_highbitdepth as i32,
                    AOM_BORDER_IN_PIXELS,
                    (*features).byte_alignment,
                    &raw mut (*buf).raw_frame_buffer,
                    (*pool).get_fb_cb,
                    (*pool).cb_priv,
                    false,
                    0,
                ) != 0
                {
                    decrease_ref_count(buf, pool);
                    unlock_buffer_pool(pool);
                    raise_error(
                        &raw mut (*pbi).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate frame buffer\0",
                    );
                }
                unlock_buffer_pool(pool);
                set_planes_to_neutral_grey(seq, &raw const (*buf).buf, 0);
                (*pbi).valid_for_referencing[ref_idx] = 1;
                (*cm).ref_frame_map[ref_idx] = buf;
                (*buf).order_hint = order_hint;
            }
        }
    }

    if (*current_frame).frame_type as i32 == KEY_FRAME as i32 {
        setup_frame_size(cm, frame_size_override_flag, (*pbi).frame_size_limit, rb);
        if (*features).allow_screen_content_tools && av1_superres_scaled(cm) == 0 {
            (*features).allow_intrabc = aom_rb_read_bit(rb) != 0;
        }
        (*features).allow_ref_frame_mvs = false;
        (*cm).prev_frame = ::core::ptr::null_mut();
    } else {
        (*features).allow_ref_frame_mvs = false;
        if (*current_frame).frame_type as i32 == INTRA_ONLY_FRAME as i32 {
            (*(*cm).cur_frame).film_grain_params_present = (*seq).film_grain_params_present;
            setup_frame_size(cm, frame_size_override_flag, (*pbi).frame_size_limit, rb);
            if (*features).allow_screen_content_tools && av1_superres_scaled(cm) == 0 {
                (*features).allow_intrabc = aom_rb_read_bit(rb) != 0;
            }
        } else if (*pbi).need_resync != 1 {
            let short_sig = if (*seq).order_hint_info.enable_order_hint != 0 {
                aom_rb_read_bit(rb) != 0
            } else {
                false
            };
            if short_sig {
                let lst_ref = aom_rb_read_literal(rb, REF_FRAMES_LOG2);
                let gld_ref = aom_rb_read_literal(rb, REF_FRAMES_LOG2);
                if (*cm).ref_frame_map[lst_ref as usize].is_null()
                    || (*cm).ref_frame_map[gld_ref as usize].is_null()
                {
                    raise_error(
                        &raw mut (*pbi).error,
                        AOM_CODEC_CORRUPT_FRAME,
                        b"Inter frame requests nonexistent reference\0",
                    );
                }
                av1_set_frame_refs(cm, (*cm).remapped_ref_idx.as_mut_ptr(), lst_ref, gld_ref);
            }
            for i in 0..(INTER_REFS_PER_FRAME as usize) {
                let ref_0 = if !short_sig {
                    let r_idx = aom_rb_read_literal(rb, REF_FRAMES_LOG2);
                    if (*cm).ref_frame_map[r_idx as usize].is_null() {
                        raise_error(
                            &raw mut (*pbi).error,
                            AOM_CODEC_CORRUPT_FRAME,
                            b"Inter frame requests nonexistent reference\0",
                        );
                    }
                    (*cm).remapped_ref_idx[i] = r_idx;
                    r_idx as usize
                } else {
                    (*cm).remapped_ref_idx[i] as usize
                };
                if (*pbi).valid_for_referencing[ref_0] == 0 {
                    raise_error(
                        &raw mut (*pbi).error,
                        AOM_CODEC_CORRUPT_FRAME,
                        b"Reference frame not valid for referencing\0",
                    );
                }
                (*cm).ref_frame_sign_bias[LAST_FRAME as usize + i] = 0;
                if (*seq).frame_id_numbers_present_flag != 0 {
                    let id_len = (*seq).frame_id_length;
                    let delta_m1 = aom_rb_read_literal(rb, (*seq).delta_frame_id_length);
                    let ref_id =
                        ((*cm).current_frame_id - (delta_m1 + 1) + (1 << id_len)) % (1 << id_len);
                    if ref_id != (*cm).ref_frame_id[ref_0] {
                        raise_error(
                            &raw mut (*pbi).error,
                            AOM_CODEC_CORRUPT_FRAME,
                            b"Reference buffer frame ID mismatch\0",
                        );
                    }
                }
            }
            if !(*features).error_resilient_mode && frame_size_override_flag != 0 {
                setup_frame_size_with_refs(cm, (*pbi).frame_size_limit, rb);
            } else {
                setup_frame_size(cm, frame_size_override_flag, (*pbi).frame_size_limit, rb);
            }
            (*features).allow_high_precision_mv = if (*features).cur_frame_force_integer_mv {
                false
            } else {
                aom_rb_read_bit(rb) != 0
            };
            (*features).interp_filter = with_bit_cursor(rb, |c| core::read_frame_interp_filter(c));
            (*features).switchable_motion_mode = aom_rb_read_bit(rb) != 0;
        }
        (*cm).prev_frame = get_primary_ref_frame_buf(cm);
        if (*features).primary_ref_frame != PRIMARY_REF_NONE && (*cm).prev_frame.is_null() {
            raise_error(
                &raw mut (*pbi).error,
                AOM_CODEC_CORRUPT_FRAME,
                b"Reference frame containing this frame's initial frame context is unavailable.\0",
            );
        }
        if (*current_frame).frame_type as i32 != INTRA_ONLY_FRAME as i32 && (*pbi).need_resync != 1
        {
            (*features).allow_ref_frame_mvs =
                frame_might_allow_ref_frame_mvs(cm) != 0 && aom_rb_read_bit(rb) != 0;
            for i in (LAST_FRAME as i32)..=(ALTREF_FRAME as i32) {
                let ref_buf = get_ref_frame_buf(cm, i as MV_REFERENCE_FRAME);
                let ref_sf = get_ref_scale_factors(cm, i as MV_REFERENCE_FRAME);
                av1_setup_scale_factors_for_frame(
                    ref_sf,
                    (*ref_buf).buf.c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
                    (*ref_buf).buf.c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
                    (*cm).width,
                    (*cm).height,
                );
                if av1_is_valid_scale(ref_sf) == 0 {
                    raise_error(
                        &raw mut (*pbi).error,
                        AOM_CODEC_UNSUP_BITSTREAM,
                        b"Reference frame has invalid dimensions\0",
                    );
                }
            }
        }
    }

    av1_setup_frame_buf_refs(cm);
    av1_setup_frame_sign_bias(cm);
    (*(*cm).cur_frame).frame_type = (*current_frame).frame_type;
    update_ref_frame_id(pbi);
    (*features).refresh_frame_context =
        if (*seq).reduced_still_picture_hdr == 0 && !(*features).disable_cdf_update {
            if aom_rb_read_bit(rb) != 0 {
                REFRESH_FRAME_CONTEXT_DISABLED as REFRESH_FRAME_CONTEXT_MODE
            } else {
                REFRESH_FRAME_CONTEXT_BACKWARD as REFRESH_FRAME_CONTEXT_MODE
            }
        } else {
            REFRESH_FRAME_CONTEXT_DISABLED as REFRESH_FRAME_CONTEXT_MODE
        };

    let cur_buf = &raw mut (*(*cm).cur_frame).buf;
    (*cur_buf).bit_depth = (*seq).bit_depth as u32;
    (*cur_buf).color_primaries = (*seq).color_primaries;
    (*cur_buf).transfer_characteristics = (*seq).transfer_characteristics;
    (*cur_buf).matrix_coefficients = (*seq).matrix_coefficients;
    (*cur_buf).monochrome = (*seq).monochrome;
    (*cur_buf).chroma_sample_position = (*seq).chroma_sample_position;
    (*cur_buf).color_range = (*seq).color_range as aom_color_range_t;
    (*cur_buf).render_width = (*cm).render_width;
    (*cur_buf).render_height = (*cm).render_height;

    if (*pbi).need_resync != 0 {
        raise_error(
            &raw mut (*pbi).error,
            AOM_CODEC_CORRUPT_FRAME,
            b"Keyframe / intra-only frame required to reset decoder state\0",
        );
    }
    if (*features).allow_intrabc {
        (*cm).lf.filter_level = [0, 0];
        (*cm).cdef_info.cdef_bits = 0;
        (*cm).cdef_info.cdef_strengths[0] = 0;
        (*cm).cdef_info.nb_cdef_strengths = 1;
        (*cm).cdef_info.cdef_uv_strengths[0] = 0;
        for r in &mut (*cm).rst_info {
            r.frame_restoration_type = RESTORE_NONE;
        }
    }
    read_tile_info(pbi, rb);
    if av1_is_min_tile_width_satisfied(cm) == 0 {
        raise_error(
            &raw mut (*pbi).error,
            AOM_CODEC_CORRUPT_FRAME,
            b"Minimum tile width requirement not satisfied\0",
        );
    }
    let num_planes = av1_num_planes(cm);
    with_bit_cursor(rb, |cursor| {
        core::setup_quantization(
            &mut (*cm).quant_params,
            num_planes,
            (*seq).separate_uv_delta_q != 0,
            cursor,
        );
    });
    (*xd).bd = (*seq).bit_depth as i32;
    let above_contexts = &raw mut (*cm).above_contexts;
    if (*above_contexts).num_planes < num_planes
        || (*above_contexts).num_mi_cols < (*cm).mi_params.mi_cols
        || (*above_contexts).num_tile_rows < (*cm).tiles.rows
    {
        av1_free_above_context_buffers(above_contexts);
        if av1_alloc_above_context_buffers(
            above_contexts,
            (*cm).tiles.rows,
            (*cm).mi_params.mi_cols,
            num_planes,
        ) != 0
        {
            raise_error(
                &raw mut (*pbi).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate context buffers\0",
            );
        }
    }
    if (*features).primary_ref_frame == PRIMARY_REF_NONE {
        av1_setup_past_independence(cm);
    }
    setup_segmentation(cm, rb);
    let base_qindex = (*cm).quant_params.base_qindex;
    let need_reset_lf = with_bit_cursor(rb, |cursor| {
        core::read_delta_q_header(
            &mut (*cm).delta_q_info,
            base_qindex,
            (*features).allow_intrabc,
            cursor,
        )
    });
    if (*cm).delta_q_info.delta_q_present_flag != 0 {
        (*xd).current_base_qindex = base_qindex;
        if need_reset_lf {
            av1_reset_loop_filter_delta(xd, num_planes);
        }
    }
    (*xd).cur_frame_force_integer_mv = i32::from((*features).cur_frame_force_integer_mv);
    let qp = &(*cm).quant_params;
    for i in 0..MAX_SEGMENTS {
        let qindex = av1_get_qindex(&raw mut (*cm).seg, i, qp.base_qindex);
        (*xd).lossless[i as usize] = i32::from(
            qindex == 0
                && qp.y_dc_delta_q == 0
                && qp.u_dc_delta_q == 0
                && qp.u_ac_delta_q == 0
                && qp.v_dc_delta_q == 0
                && qp.v_ac_delta_q == 0,
        );
        (*xd).qindex[i as usize] = qindex;
    }
    (*features).coded_lossless = is_coded_lossless(cm, xd) != 0;
    (*features).all_lossless = (*features).coded_lossless && av1_superres_scaled(cm) == 0;
    setup_segmentation_dequant(cm, xd);
    if (*features).coded_lossless {
        (*cm).lf.filter_level = [0, 0];
    }
    if (*features).coded_lossless || (*seq).enable_cdef == 0 {
        (*cm).cdef_info.cdef_bits = 0;
        (*cm).cdef_info.cdef_strengths[0] = 0;
        (*cm).cdef_info.cdef_uv_strengths[0] = 0;
    }
    if (*features).all_lossless || (*seq).enable_restoration == 0 {
        for r in &mut (*cm).rst_info {
            r.frame_restoration_type = RESTORE_NONE;
        }
    }
    setup_loopfilter(cm, rb);
    if !(*features).coded_lossless && (*seq).enable_cdef != 0 {
        with_bit_cursor(rb, |cursor| {
            core::setup_cdef(
                &mut (*cm).cdef_info,
                num_planes,
                (*features).allow_intrabc,
                cursor,
            );
        });
    }
    if !(*features).all_lossless && (*seq).enable_restoration != 0 {
        with_bit_cursor(rb, |cursor| {
            core::decode_restoration_mode(
                &mut (*cm).rst_info,
                num_planes,
                (*features).all_lossless,
                (*features).allow_intrabc,
                (*seq).sb_size,
                (*seq).subsampling_x,
                (*seq).subsampling_y,
                cursor,
            );
        });
    }
    (*features).tx_mode = with_bit_cursor(rb, |cursor| {
        core::read_tx_mode(cursor, (*features).coded_lossless)
    });
    let intra_only = frame_is_intra_only(cm) != 0;
    (*current_frame).reference_mode = with_bit_cursor(rb, |cursor| {
        core::read_frame_reference_mode(intra_only, cursor)
    });
    av1_setup_skip_mode_allowed(cm);
    (*current_frame).skip_mode_info.skip_mode_flag =
        if (*current_frame).skip_mode_info.skip_mode_allowed != 0 {
            aom_rb_read_bit(rb)
        } else {
            0
        };
    (*features).allow_warped_motion =
        frame_might_allow_warped_motion(cm) != 0 && aom_rb_read_bit(rb) != 0;
    (*features).reduced_tx_set_used = aom_rb_read_bit(rb) != 0;
    if (*features).allow_ref_frame_mvs && frame_might_allow_ref_frame_mvs(cm) == 0 {
        raise_error(
            &raw mut (*pbi).error,
            AOM_CODEC_CORRUPT_FRAME,
            b"Frame wrongly requests reference frame MVs\0",
        );
    }
    if !intra_only {
        read_global_motion(cm, rb);
    }
    (*(*cm).cur_frame).film_grain_params_present = (*seq).film_grain_params_present;
    read_film_grain(cm, rb);
    if (*pbi).ext_tile_debug != 0 && (*cm).tiles.large_scale != 0 {
        if let Some((col_sz, tile_sz)) = with_bit_cursor(rb, |cursor| {
            core::read_ext_tile_info_core(&(*cm).tiles, cursor)
        }) {
            (*pbi).tile_col_size_bytes = col_sz;
            (*pbi).tile_size_bytes = tile_sz;
        }
        av1_set_single_tile_decoding_mode(cm);
    }
    0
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
    let cm = &raw mut (*pbi).common;
    let num_planes = av1_num_planes(cm);
    let xd = &raw mut (*pbi).dcb.xd;
    for i in (LAST_FRAME as usize)..=(ALTREF_FRAME as usize) {
        (*cm).global_motion[i] = default_warp_params;
        (*(*cm).cur_frame).global_motion[i] = default_warp_params;
    }
    (*xd).global_motion = (&raw mut (*cm).global_motion).cast();
    read_uncompressed_header(pbi, rb);
    if trailing_bits_present != 0 {
        av1_check_trailing_bits(pbi, rb);
    }
    if (*cm).tiles.single_tile_decoding == 0
        && ((*pbi).dec_tile_row >= 0 || (*pbi).dec_tile_col >= 0)
    {
        (*pbi).dec_tile_row = -1;
        (*pbi).dec_tile_col = -1;
    }
    let uncomp_hdr_size = aom_rb_bytes_read(&*rb) as u32;
    let new_fb = &raw mut (*(*cm).cur_frame).buf;
    (*xd).cur_buf = new_fb;
    if av1_allow_intrabc(cm) != 0 {
        let w = (*new_fb).c2rust_unnamed_1.c2rust_unnamed.y_crop_width;
        let h = (*new_fb).c2rust_unnamed_2.c2rust_unnamed.y_crop_height;
        av1_setup_scale_factors_for_frame(&raw mut (*cm).sf_identity, w, h, w, h);
    }
    if (*cm).show_existing_frame != 0 {
        if (*pbi).reset_decoder_state != 0 {
            *(*cm).fc = *(*cm).default_frame_context;
            if (*(*cm).fc).initialized == 0 {
                raise_error(
                    &raw mut (*pbi).error,
                    AOM_CODEC_CORRUPT_FRAME,
                    b"Uninitialized entropy context.\0",
                );
            }
        }
        return uncomp_hdr_size;
    }
    ((*cm).mi_params.setup_mi).expect("non-null function pointer")(&raw mut (*cm).mi_params);
    av1_calculate_ref_frame_side(cm);
    if (*cm).features.allow_ref_frame_mvs {
        av1_setup_motion_field(cm);
    }
    av1_setup_block_planes(
        xd,
        (*(*cm).seq_params).subsampling_x,
        (*(*cm).seq_params).subsampling_y,
        num_planes,
    );
    if (*cm).features.primary_ref_frame == PRIMARY_REF_NONE {
        *(*cm).fc = *(*cm).default_frame_context;
    } else {
        *(*cm).fc = (*get_primary_ref_frame_buf(cm)).frame_context;
    }
    if (*(*cm).fc).initialized == 0 {
        raise_error(
            &raw mut (*pbi).error,
            AOM_CODEC_CORRUPT_FRAME,
            b"Uninitialized entropy context.\0",
        );
    }
    (*pbi).dcb.corrupted = 0;
    uncomp_hdr_size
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
    let cm = &raw mut (*pbi).common;
    let tiles = &raw mut (*cm).tiles;
    let xd = &raw mut (*pbi).dcb.xd;
    let tile_count_tg = end_tile - start_tile + 1;
    (*xd).error_info = (*cm).error;
    if initialize_flag != 0 {
        if (*cm).rst_info[0].frame_restoration_type as u32 != RESTORE_NONE as u32
            || (*cm).rst_info[1].frame_restoration_type as u32 != RESTORE_NONE as u32
            || (*cm).rst_info[2].frame_restoration_type as u32 != RESTORE_NONE as u32
        {
            av1_alloc_restoration_buffers(cm, true);
            for p in 0..av1_num_planes(cm) {
                av1_alloc_restoration_struct(
                    cm,
                    &raw mut (*cm).rst_info[p as usize],
                    i32::from(p > 0),
                );
            }
        }
        let use_highbd = (*(*cm).seq_params).use_highbitdepth as i32;
        let buf_size = MC_TEMP_BUF_PELS << use_highbd;
        if (*pbi).td.mc_buf_size != buf_size {
            av1_free_mc_tmp_buf(&raw mut (*pbi).td);
            allocate_mc_tmp_buf(cm, &raw mut (*pbi).td, buf_size, use_highbd);
        }
    }
    let num_planes = av1_num_planes(cm);
    let ls_single = (*tiles).large_scale != 0 && (*pbi).ext_tile_debug == 0;
    *p_data_end = if (*pbi).max_threads > 1 && !ls_single && (*pbi).row_mt != 0 {
        decode_tiles_row_mt(pbi, data, data_end, start_tile, end_tile)
    } else if (*pbi).max_threads > 1 && tile_count_tg > 1 && !ls_single {
        decode_tiles_mt(pbi, data, data_end, start_tile, end_tile)
    } else {
        decode_tiles(pbi, data, data_end, start_tile, end_tile)
    };
    if num_planes < 3 {
        set_planes_to_neutral_grey((*cm).seq_params, (*xd).cur_buf, 1);
    }
    if end_tile != (*tiles).rows * (*tiles).cols - 1 {
        return;
    }
    av1_alloc_cdef_buffers(
        cm,
        &raw mut (*pbi).cdef_worker,
        &raw mut (*pbi).cdef_sync,
        (*pbi).num_workers,
        1,
    );
    av1_alloc_cdef_sync(cm, &raw mut (*pbi).cdef_sync, (*pbi).num_workers);
    if !(*cm).features.allow_intrabc && (*tiles).single_tile_decoding == 0 {
        if (*cm).lf.filter_level[0] != 0 || (*cm).lf.filter_level[1] != 0 {
            av1_loop_filter_frame_mt(
                &raw mut (*(*cm).cur_frame).buf,
                cm,
                &raw mut (*pbi).dcb.xd,
                0,
                num_planes,
                0,
                (*pbi).tile_workers,
                (*pbi).num_workers,
                &raw mut (*pbi).lf_row_sync,
                0,
            );
        }
        let do_cdef = (*pbi).skip_loop_filter == 0
            && !(*cm).features.coded_lossless
            && ((*cm).cdef_info.cdef_bits != 0
                || (*cm).cdef_info.cdef_strengths[0] != 0
                || (*cm).cdef_info.cdef_uv_strengths[0] != 0);
        let do_superres = av1_superres_scaled(cm) != 0;
        let optimized_lr = i32::from(!do_cdef && !do_superres);
        let do_lr = (*cm).rst_info[0].frame_restoration_type as u32 != RESTORE_NONE as u32
            || (*cm).rst_info[1].frame_restoration_type as u32 != RESTORE_NONE as u32
            || (*cm).rst_info[2].frame_restoration_type as u32 != RESTORE_NONE as u32;
        if optimized_lr == 0 {
            if do_lr {
                av1_loop_restoration_save_boundary_lines(&raw mut (*(*cm).cur_frame).buf, cm, 0);
            }
            if do_cdef {
                if (*pbi).num_workers > 1 {
                    av1_cdef_frame_mt(
                        cm,
                        &raw mut (*pbi).dcb.xd,
                        (*pbi).cdef_worker,
                        (*pbi).tile_workers,
                        &raw mut (*pbi).cdef_sync,
                        (*pbi).num_workers,
                        Some(av1_cdef_init_fb_row_mt),
                        0,
                    );
                } else {
                    av1_cdef_frame(
                        &raw mut (*(*cm).cur_frame).buf,
                        cm,
                        &raw mut (*pbi).dcb.xd,
                        Some(av1_cdef_init_fb_row),
                    );
                }
            }
            if do_superres {
                c_assert!(
                    !(*cm).features.all_lossless,
                    c"!cm->features.all_lossless",
                    c"upstream/aom/av1/decoder/decodeframe.c",
                    5253,
                    c"superres_post_decode"
                );
                av1_superres_upscale(cm, (*cm).buffer_pool, false);
            }
            if do_lr {
                av1_loop_restoration_save_boundary_lines(&raw mut (*(*cm).cur_frame).buf, cm, 1);
                if (*pbi).num_workers > 1 {
                    av1_loop_restoration_filter_frame_mt(
                        (*xd).cur_buf.cast_mut(),
                        cm,
                        optimized_lr,
                        (*pbi).tile_workers,
                        (*pbi).num_workers,
                        &raw mut (*pbi).lr_row_sync,
                        (&raw mut (*pbi).lr_ctxt).cast::<::core::ffi::c_void>(),
                        0,
                    );
                } else {
                    av1_loop_restoration_filter_frame(
                        (*xd).cur_buf.cast_mut(),
                        cm,
                        optimized_lr,
                        (&raw mut (*pbi).lr_ctxt).cast::<::core::ffi::c_void>(),
                    );
                }
            }
        } else if do_lr {
            if (*pbi).num_workers > 1 {
                av1_loop_restoration_filter_frame_mt(
                    (*xd).cur_buf.cast_mut(),
                    cm,
                    optimized_lr,
                    (*pbi).tile_workers,
                    (*pbi).num_workers,
                    &raw mut (*pbi).lr_row_sync,
                    (&raw mut (*pbi).lr_ctxt).cast::<::core::ffi::c_void>(),
                    0,
                );
            } else {
                av1_loop_restoration_filter_frame(
                    (*xd).cur_buf.cast_mut(),
                    cm,
                    optimized_lr,
                    (&raw mut (*pbi).lr_ctxt).cast::<::core::ffi::c_void>(),
                );
            }
        }
    }
    if (*pbi).dcb.corrupted == 0 {
        if (*cm).features.refresh_frame_context as i32 == REFRESH_FRAME_CONTEXT_BACKWARD as i32 {
            c_assert!(
                (*pbi).context_update_tile_id < (*pbi).allocated_tiles,
                c"pbi->context_update_tile_id < pbi->allocated_tiles",
                c"upstream/aom/av1/decoder/decodeframe.c",
                5490,
                c"av1_decode_tg_tiles_and_wrapup"
            );
            *(*cm).fc = (*(*pbi)
                .tile_data
                .offset((*pbi).context_update_tile_id as isize))
            .tctx;
            av1_reset_cdf_symbol_counters(&mut *(*cm).fc);
        }
    } else {
        raise_error(
            &raw mut (*pbi).error,
            AOM_CODEC_CORRUPT_FRAME,
            b"Decode failed. Frame data is corrupted.\0",
        );
    }
    if (*tiles).large_scale == 0 {
        (*(*cm).cur_frame).frame_context = *(*cm).fc;
    }
    if (*cm).show_frame != 0 && (*(*cm).seq_params).order_hint_info.enable_order_hint == 0 {
        (*cm).current_frame.frame_number = (*cm).current_frame.frame_number.wrapping_add(1);
    }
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
        let mut cm: Box<AV1_COMMON> = Box::new(unsafe { ::core::mem::zeroed() });
        cm.seq_params = &raw mut seq;
        cm.cur_frame = &raw mut *cur_frame;
        cm.error = &raw mut *err_info;
        cm.show_frame = 1;
        cm.current_frame.frame_type = INTER_FRAME as FRAME_TYPE;
        cm.remapped_ref_idx = [0, 1, 2, 3, 4, 5, 7, -1];

        let run_case = |cm: &mut AV1_COMMON,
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
                    super::read_film_grain(cm, &raw mut rb);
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
        let (code1, detail1) = run_case(&mut cm, &mut err_info, 6);
        assert_eq!(code1, AOM_CODEC_UNSUP_BITSTREAM);
        assert_eq!(
            detail1,
            "Invalid film grain reference idx 6. ref_frame_idx = {0, 1, 2, 3, 4, 5, 7}"
        );

        // Case 2: ref_idx = 2 is present in remapped_ref_idx, but ref_frame_map[2] is null.
        let (code2, detail2) = run_case(&mut cm, &mut err_info, 2);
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
}
