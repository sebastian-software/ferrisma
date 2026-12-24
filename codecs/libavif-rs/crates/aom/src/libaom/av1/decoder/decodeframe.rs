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
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_codec::{aom_internal_error, aom_merge_corrupted_flag};
use crate::aom_dsp::binary_codes_reader::aom_read_primitive_refsubexpfin_;
use crate::aom_dsp::bitreader::{
    aom_reader_find_begin, aom_reader_find_end, aom_reader_has_overflowed, aom_reader_init,
    aom_reader_tell,
};
use crate::aom_dsp::bitreader_buffer::{
    aom_rb_bytes_read, aom_rb_read_bit, aom_rb_read_inv_signed_literal, aom_rb_read_literal,
    aom_rb_read_signed_primitive_refsubexpfin, aom_rb_read_unsigned_literal, aom_rb_read_uvlc,
};
use crate::aom_dsp::entdec::{od_ec_decode_bool_q15, od_ec_decode_cdf_q15};
use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_malloc, aom_memalign};
use crate::aom_scale::generic::yv12config::aom_realloc_frame_buffer;
use crate::aom_util::aom_thread::aom_get_worker_interface;
use crate::av1::common::alloccommon::{
    av1_alloc_above_context_buffers, av1_alloc_cdef_buffers, av1_alloc_context_buffers,
    av1_alloc_restoration_buffers, av1_free_above_context_buffers, av1_init_mi_buffers,
};
use crate::av1::common::blockd::{
    av1_reset_entropy_context, av1_reset_loop_filter_delta, av1_reset_loop_restoration,
    av1_setup_block_planes,
};
use crate::av1::common::cdef::{av1_cdef_frame, av1_cdef_init_fb_row};
use crate::av1::common::cfl::{cfl_init, cfl_store_block, cfl_store_tx};
use crate::av1::common::common_data::av1_ss_size_lookup;
use crate::av1::common::entropy::av1_reset_cdf_symbol_counters;
use crate::av1::common::entropymode::{
    av1_set_default_mode_deltas, av1_set_default_ref_deltas, av1_setup_past_independence,
};
use crate::av1::common::frame_buffers::av1_zero_unused_internal_frame_buffers;
use crate::av1::common::idct::av1_inverse_transform_block;
use crate::av1::common::mvref_common::{
    av1_calculate_ref_frame_side, av1_set_frame_refs, av1_setup_frame_buf_refs,
    av1_setup_frame_sign_bias, av1_setup_motion_field, av1_setup_skip_mode_allowed,
};
use crate::av1::common::quant_common::{
    av1_ac_quant_QTX, av1_dc_quant_QTX, av1_get_qindex, av1_use_qmatrix,
};
use crate::av1::common::reconinter::{
    av1_build_interintra_predictor, av1_build_obmc_inter_prediction,
    av1_dist_wtd_comp_weight_assign, av1_init_warp_params, av1_make_inter_predictor,
    av1_make_masked_inter_predictor, av1_setup_build_prediction_by_above_pred,
    av1_setup_build_prediction_by_left_pred, av1_setup_dst_planes, av1_setup_obmc_dst_bufs,
    av1_setup_pre_planes, av1_skip_u4x4_pred_in_obmc,
};
use crate::av1::common::reconintra::av1_predict_intra_block_facade;
use crate::av1::common::resize::{av1_calculate_scaled_superres_size, av1_superres_upscale};
use crate::av1::common::restoration::{
    av1_alloc_restoration_struct, av1_loop_restoration_corners_in_sb,
    av1_loop_restoration_filter_frame, av1_loop_restoration_save_boundary_lines, av1_sgr_params,
};
use crate::av1::common::scale::{av1_scale_mv, av1_setup_scale_factors_for_frame};
use crate::av1::common::seg_common::{
    av1_calculate_segdata, av1_clearall_segfeatures, av1_enable_segfeature,
    av1_is_segfeature_signed, av1_seg_feature_data_max, av1_set_segdata,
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
use crate::av1::decoder::decoder::{av1_dealloc_dec_jobs, av1_dec_free_cb_buf, av1_visit_palette};
use crate::av1::decoder::decodetxb::av1_read_coeffs_txb;
use crate::av1::decoder::detokenize::av1_decode_palette_tokens;
use crate::av1::decoder::types::*;
use crate::platform::libm::qsort;
use crate::platform::{pthread_cond_t, pthread_condattr_t, pthread_mutex_t, pthread_mutexattr_t};
use crate::types::*;
use libc::{memcpy, memset};

#[derive(Copy, Clone)]
#[repr(C)]
pub struct PartitionContextLookup {
    pub above: PARTITION_CONTEXT,
    pub left: PARTITION_CONTEXT,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct PadBlock {
    pub x0: i32,
    pub x1: i32,
    pub y0: i32,
    pub y1: i32,
}
#[inline]
extern "C-unwind" fn clamp(value: i32, low: i32, high: i32) -> i32 {
    return if value < low {
        low
    } else if value > high {
        high
    } else {
        value
    };
}
#[inline]
unsafe extern "C-unwind" fn get_msb(n: u32) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !(n != 0 as u32) {
        crate::platform::ferrisma_assert_fail(
            b"n != 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_ports/bitops.h\0" as *const u8 as *const core::ffi::c_char,
            43 as u32,
            (::core::mem::transmute::<[u8; 8], [core::ffi::c_char; 8]>(*b"get_msb\0")).as_ptr(),
        );
    } else {
    };
    return 31 ^ n.leading_zeros() as i32;
}
#[inline]
unsafe extern "C-unwind" fn update_cdf(cdf: *mut aom_cdf_prob, val: i8, nsymbs: i32) {
    if cfg!(debug_assertions) as i32 != 0 && !(nsymbs < 17) {
        crate::platform::ferrisma_assert_fail(
            b"nsymbs < 17\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/prob.h\0" as *const u8 as *const core::ffi::c_char,
            111 as u32,
            (::core::mem::transmute::<[u8; 11], [core::ffi::c_char; 11]>(*b"update_cdf\0"))
                .as_ptr(),
        );
    } else {
    };
    let count: i32 = *cdf.offset(nsymbs as isize) as i32;
    let rate: i32 = 4 + (count >> 4) + (nsymbs > 3) as i32;
    let mut i: i32 = 0;
    loop {
        if i < val as i32 {
            let fresh0 = &raw mut *cdf.offset(i as isize);
            *fresh0 = (*fresh0 as i32 + (CDF_PROB_TOP - *cdf.offset(i as isize) as i32 >> rate))
                as aom_cdf_prob;
        } else {
            let fresh1 = &raw mut *cdf.offset(i as isize);
            *fresh1 = (*fresh1 as i32 - (*cdf.offset(i as isize) as i32 >> rate)) as aom_cdf_prob;
        }
        i += 1;
        if !(i < nsymbs - 1) {
            break;
        }
    }
    let fresh2 = &raw mut *cdf.offset(nsymbs as isize);
    *fresh2 = (*fresh2 as i32 + (count < 32) as i32) as aom_cdf_prob;
}
#[inline]
unsafe extern "C-unwind" fn aom_read_(r: *mut aom_reader, prob: i32) -> i32 {
    let p: i32 = 0x7fffff - (prob << 15) + prob >> 8;
    let bit: i32 = od_ec_decode_bool_q15(&raw mut (*r).ec, p as u32);
    return bit;
}
#[inline]
unsafe extern "C-unwind" fn aom_read_bit_(r: *mut aom_reader) -> i32 {
    let mut ret: i32 = 0;
    ret = aom_read_(r, 128);
    return ret;
}
#[inline]
unsafe extern "C-unwind" fn aom_read_literal_(r: *mut aom_reader, bits: i32) -> i32 {
    let mut literal: i32 = 0;
    let mut bit: i32 = 0;
    bit = bits - 1;
    while bit >= 0 {
        literal |= aom_read_bit_(r) << bit;
        bit -= 1;
    }
    return literal;
}
#[inline]
unsafe extern "C-unwind" fn aom_read_cdf_(
    r: *mut aom_reader,
    cdf: *const aom_cdf_prob,
    nsymbs: i32,
) -> i32 {
    let mut symb: i32 = 0;
    if cfg!(debug_assertions) as i32 != 0 && cdf.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"cdf != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/bitreader.h\0" as *const u8 as *const core::ffi::c_char,
            171 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"aom_read_cdf_\0"))
                .as_ptr(),
        );
    } else {
    };
    symb = od_ec_decode_cdf_q15(&raw mut (*r).ec, cdf as *const u16, nsymbs);
    return symb;
}
#[inline]
unsafe extern "C-unwind" fn aom_read_symbol_(
    r: *mut aom_reader,
    cdf: *mut aom_cdf_prob,
    nsymbs: i32,
) -> i32 {
    let mut ret: i32 = 0;
    ret = aom_read_cdf_(r, cdf, nsymbs);
    if (*r).allow_update_cdf != 0 {
        update_cdf(cdf, ret as i8, nsymbs);
    }
    return ret;
}
#[inline]
unsafe extern "C-unwind" fn aom_memset16(
    dest: *mut core::ffi::c_void,
    val: i32,
    length: usize,
) -> *mut core::ffi::c_void {
    let mut i: usize = 0;
    let mut dest16: *mut u16 = dest as *mut u16;
    i = 0 as usize;
    while i < length {
        let fresh3 = dest16;
        dest16 = dest16.offset(1);
        *fresh3 = val as u16;
        i = i.wrapping_add(1);
    }
    return dest;
}
unsafe extern "C-unwind" fn mem_get_le16_as_int(vmem: *const core::ffi::c_void) -> u32 {
    let mut val: u32 = 0;
    let mem: *const u8 = vmem as *const u8;
    val = ((*mem.offset(1) as i32) << 8) as u32;
    val |= *mem.offset(0) as u32;
    return val;
}
unsafe extern "C-unwind" fn mem_get_le24_as_int(vmem: *const core::ffi::c_void) -> u32 {
    let mut val: u32 = 0;
    let mem: *const u8 = vmem as *const u8;
    val = ((*mem.offset(2) as i32) << 16) as u32;
    val |= ((*mem.offset(1) as i32) << 8) as u32;
    val |= *mem.offset(0) as u32;
    return val;
}
unsafe extern "C-unwind" fn mem_get_le32_as_int(vmem: *const core::ffi::c_void) -> u32 {
    let mut val: u32 = 0;
    let mem: *const u8 = vmem as *const u8;
    val = (*mem.offset(3) as u32) << 24;
    val |= ((*mem.offset(2) as i32) << 16) as u32;
    val |= ((*mem.offset(1) as i32) << 8) as u32;
    val |= *mem.offset(0) as u32;
    return val;
}
static mi_size_wide_log2: [u8; 22] = [
    0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 4, 4, 4, 5, 5, 0, 2, 1, 3, 2, 4,
];
static mi_size_high_log2: [u8; 22] = [
    0, 1, 0, 1, 2, 1, 2, 3, 2, 3, 4, 3, 4, 5, 4, 5, 2, 0, 3, 1, 4, 2,
];
static mi_size_wide: [u8; 22] = [
    1, 1, 2, 2, 2, 4, 4, 4, 8, 8, 8, 16, 16, 16, 32, 32, 1, 4, 2, 8, 4, 16,
];
static mi_size_high: [u8; 22] = [
    1, 2, 1, 2, 4, 2, 4, 8, 4, 8, 16, 8, 16, 32, 16, 32, 4, 1, 8, 2, 16, 4,
];
static block_size_wide: [u8; 22] = [
    4, 4, 8, 8, 8, 16, 16, 16, 32, 32, 32, 64, 64, 64, 128, 128, 4, 16, 8, 32, 16, 64,
];
static block_size_high: [u8; 22] = [
    4, 8, 4, 8, 16, 8, 16, 32, 16, 32, 64, 32, 64, 128, 64, 128, 16, 4, 32, 8, 64, 16,
];
static subsize_lookup: [[BLOCK_SIZE; 6]; 10] = [
    [
        BLOCK_4X4,
        BLOCK_8X8,
        BLOCK_16X16,
        BLOCK_32X32,
        BLOCK_64X64,
        BLOCK_128X128,
    ],
    [
        BLOCK_INVALID,
        BLOCK_8X4,
        BLOCK_16X8,
        BLOCK_32X16,
        BLOCK_64X32,
        BLOCK_128X64,
    ],
    [
        BLOCK_INVALID,
        BLOCK_4X8,
        BLOCK_8X16,
        BLOCK_16X32,
        BLOCK_32X64,
        BLOCK_64X128,
    ],
    [
        BLOCK_INVALID,
        BLOCK_4X4,
        BLOCK_8X8,
        BLOCK_16X16,
        BLOCK_32X32,
        BLOCK_64X64,
    ],
    [
        BLOCK_INVALID,
        BLOCK_INVALID,
        BLOCK_16X8,
        BLOCK_32X16,
        BLOCK_64X32,
        BLOCK_128X64,
    ],
    [
        BLOCK_INVALID,
        BLOCK_INVALID,
        BLOCK_16X8,
        BLOCK_32X16,
        BLOCK_64X32,
        BLOCK_128X64,
    ],
    [
        BLOCK_INVALID,
        BLOCK_INVALID,
        BLOCK_8X16,
        BLOCK_16X32,
        BLOCK_32X64,
        BLOCK_64X128,
    ],
    [
        BLOCK_INVALID,
        BLOCK_INVALID,
        BLOCK_8X16,
        BLOCK_16X32,
        BLOCK_32X64,
        BLOCK_64X128,
    ],
    [
        BLOCK_INVALID,
        BLOCK_INVALID,
        BLOCK_16X4,
        BLOCK_32X8,
        BLOCK_64X16,
        BLOCK_INVALID,
    ],
    [
        BLOCK_INVALID,
        BLOCK_INVALID,
        BLOCK_4X16,
        BLOCK_8X32,
        BLOCK_16X64,
        BLOCK_INVALID,
    ],
];
static max_txsize_lookup: [TX_SIZE; 22] = [
    TX_4X4 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
];
static max_txsize_rect_lookup: [TX_SIZE; 22] = [
    TX_4X4 as i32 as TX_SIZE,
    TX_4X8 as i32 as TX_SIZE,
    TX_8X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X16 as i32 as TX_SIZE,
    TX_16X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X32 as i32 as TX_SIZE,
    TX_32X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_32X64 as i32 as TX_SIZE,
    TX_64X32 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_4X16 as i32 as TX_SIZE,
    TX_16X4 as i32 as TX_SIZE,
    TX_8X32 as i32 as TX_SIZE,
    TX_32X8 as i32 as TX_SIZE,
    TX_16X64 as i32 as TX_SIZE,
    TX_64X16 as i32 as TX_SIZE,
];
static sub_tx_size_map: [TX_SIZE; 19] = [
    TX_4X4 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_4X8 as i32 as TX_SIZE,
    TX_8X4 as i32 as TX_SIZE,
    TX_8X16 as i32 as TX_SIZE,
    TX_16X8 as i32 as TX_SIZE,
    TX_16X32 as i32 as TX_SIZE,
    TX_32X16 as i32 as TX_SIZE,
];
static tx_size_wide: [i32; 19] = [
    4, 8, 16, 32, 64, 4, 8, 8, 16, 16, 32, 32, 64, 4, 16, 8, 32, 16, 64,
];
static tx_size_high: [i32; 19] = [
    4, 8, 16, 32, 64, 8, 4, 16, 8, 32, 16, 64, 32, 16, 4, 32, 8, 64, 16,
];
static tx_size_wide_unit: [i32; 19] = [1, 2, 4, 8, 16, 1, 2, 2, 4, 4, 8, 8, 16, 1, 4, 2, 8, 4, 16];
static tx_size_high_unit: [i32; 19] = [1, 2, 4, 8, 16, 2, 1, 4, 2, 8, 4, 16, 8, 4, 1, 8, 2, 16, 4];
static tx_size_wide_log2: [i32; 19] = [2, 3, 4, 5, 6, 2, 3, 3, 4, 4, 5, 5, 6, 2, 4, 3, 5, 4, 6];
static tx_size_high_log2: [i32; 19] = [2, 3, 4, 5, 6, 3, 2, 4, 3, 5, 4, 6, 5, 4, 2, 5, 3, 6, 4];
static txsize_to_bsize: [BLOCK_SIZE; 19] = [
    BLOCK_4X4,
    BLOCK_8X8,
    BLOCK_16X16,
    BLOCK_32X32,
    BLOCK_64X64,
    BLOCK_4X8,
    BLOCK_8X4,
    BLOCK_8X16,
    BLOCK_16X8,
    BLOCK_16X32,
    BLOCK_32X16,
    BLOCK_32X64,
    BLOCK_64X32,
    BLOCK_4X16,
    BLOCK_16X4,
    BLOCK_8X32,
    BLOCK_32X8,
    BLOCK_16X64,
    BLOCK_64X16,
];
static txsize_sqr_map: [TX_SIZE; 19] = [
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
];
static txsize_sqr_up_map: [TX_SIZE; 19] = [
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
];
static tx_mode_to_biggest_tx_size: [TX_SIZE; 3] = [
    TX_4X4 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
];
static partition_context_lookup: [PartitionContextLookup; 22] = [
    {
        let init = PartitionContextLookup {
            above: 31 as PARTITION_CONTEXT,
            left: 31 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 31 as PARTITION_CONTEXT,
            left: 30 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 30 as PARTITION_CONTEXT,
            left: 31 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 30 as PARTITION_CONTEXT,
            left: 30 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 30 as PARTITION_CONTEXT,
            left: 28 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 28 as PARTITION_CONTEXT,
            left: 30 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 28 as PARTITION_CONTEXT,
            left: 28 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 28 as PARTITION_CONTEXT,
            left: 24 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 24 as PARTITION_CONTEXT,
            left: 28 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 24 as PARTITION_CONTEXT,
            left: 24 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 24 as PARTITION_CONTEXT,
            left: 16 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 16 as PARTITION_CONTEXT,
            left: 24 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 16 as PARTITION_CONTEXT,
            left: 16 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 16 as PARTITION_CONTEXT,
            left: 0 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 0 as PARTITION_CONTEXT,
            left: 16 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 0 as PARTITION_CONTEXT,
            left: 0 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 31 as PARTITION_CONTEXT,
            left: 28 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 28 as PARTITION_CONTEXT,
            left: 31 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 30 as PARTITION_CONTEXT,
            left: 24 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 24 as PARTITION_CONTEXT,
            left: 30 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 28 as PARTITION_CONTEXT,
            left: 16 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 16 as PARTITION_CONTEXT,
            left: 28 as PARTITION_CONTEXT,
        };
        init
    },
];
#[inline]
unsafe extern "C-unwind" fn segfeatures_copy(dst: *mut segmentation, src: *const segmentation) {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    i = 0;
    while i < MAX_SEGMENTS {
        (*dst).feature_mask[i as usize] = (*src).feature_mask[i as usize];
        j = 0;
        while j < SEG_LVL_MAX as i32 {
            (*dst).feature_data[i as usize][j as usize] =
                (*src).feature_data[i as usize][j as usize];
            j += 1;
        }
        i += 1;
    }
    (*dst).segid_preskip = (*src).segid_preskip;
    (*dst).last_active_segid = (*src).last_active_segid;
}
#[inline]
unsafe extern "C-unwind" fn get_unsigned_bits(num_values: u32) -> i32 {
    return if num_values > 0 as u32 {
        get_msb(num_values) + 1
    } else {
        0
    };
}
static default_warp_params: WarpedMotionParams = {
    let init = WarpedMotionParams {
        wmmat: [
            0,
            0,
            1 << WARPEDMODEL_PREC_BITS,
            0,
            0,
            1 << WARPEDMODEL_PREC_BITS,
        ],
        alpha: 0,
        beta: 0,
        gamma: 0,
        delta: 0,
        wmtype: IDENTITY as i32 as TransformationType,
        invalid: 0,
    };
    init
};
#[inline]
unsafe extern "C-unwind" fn clamp_mv(mv: *mut MV, mv_limits: *const SubpelMvLimits) {
    (*mv).col = clamp((*mv).col as i32, (*mv_limits).col_min, (*mv_limits).col_max) as i16;
    (*mv).row = clamp((*mv).row as i32, (*mv_limits).row_min, (*mv_limits).row_max) as i16;
}
static av1_bilinear_filters: crate::platform::Aligned256<[InterpKernel; 16]> =
    crate::platform::Aligned256([
        [0, 0, 0, 128, 0, 0, 0, 0],
        [0, 0, 0, 120, 8, 0, 0, 0],
        [0, 0, 0, 112, 16, 0, 0, 0],
        [0, 0, 0, 104, 24, 0, 0, 0],
        [0, 0, 0, 96, 32, 0, 0, 0],
        [0, 0, 0, 88, 40, 0, 0, 0],
        [0, 0, 0, 80, 48, 0, 0, 0],
        [0, 0, 0, 72, 56, 0, 0, 0],
        [0, 0, 0, 64, 64, 0, 0, 0],
        [0, 0, 0, 56, 72, 0, 0, 0],
        [0, 0, 0, 48, 80, 0, 0, 0],
        [0, 0, 0, 40, 88, 0, 0, 0],
        [0, 0, 0, 32, 96, 0, 0, 0],
        [0, 0, 0, 24, 104, 0, 0, 0],
        [0, 0, 0, 16, 112, 0, 0, 0],
        [0, 0, 0, 8, 120, 0, 0, 0],
    ]);
static av1_sub_pel_filters_8: crate::platform::Aligned256<[InterpKernel; 16]> =
    crate::platform::Aligned256([
        [0, 0, 0, 128, 0, 0, 0, 0],
        [0, 2, -6, 126, 8, -2, 0, 0],
        [0, 2, -10, 122, 18, -4, 0, 0],
        [0, 2, -12, 116, 28, -8, 2, 0],
        [0, 2, -14, 110, 38, -10, 2, 0],
        [0, 2, -14, 102, 48, -12, 2, 0],
        [0, 2, -16, 94, 58, -12, 2, 0],
        [0, 2, -14, 84, 66, -12, 2, 0],
        [0, 2, -14, 76, 76, -14, 2, 0],
        [0, 2, -12, 66, 84, -14, 2, 0],
        [0, 2, -12, 58, 94, -16, 2, 0],
        [0, 2, -12, 48, 102, -14, 2, 0],
        [0, 2, -10, 38, 110, -14, 2, 0],
        [0, 2, -8, 28, 116, -12, 2, 0],
        [0, 0, -4, 18, 122, -10, 2, 0],
        [0, 0, -2, 8, 126, -6, 2, 0],
    ]);
static av1_sub_pel_filters_8sharp: crate::platform::Aligned256<[InterpKernel; 16]> =
    crate::platform::Aligned256([
        [0, 0, 0, 128, 0, 0, 0, 0],
        [-2, 2, -6, 126, 8, -2, 2, 0],
        [-2, 6, -12, 124, 16, -6, 4, -2],
        [-2, 8, -18, 120, 26, -10, 6, -2],
        [-4, 10, -22, 116, 38, -14, 6, -2],
        [-4, 10, -22, 108, 48, -18, 8, -2],
        [-4, 10, -24, 100, 60, -20, 8, -2],
        [-4, 10, -24, 90, 70, -22, 10, -2],
        [-4, 12, -24, 80, 80, -24, 12, -4],
        [-2, 10, -22, 70, 90, -24, 10, -4],
        [-2, 8, -20, 60, 100, -24, 10, -4],
        [-2, 8, -18, 48, 108, -22, 10, -4],
        [-2, 6, -14, 38, 116, -22, 10, -4],
        [-2, 6, -10, 26, 120, -18, 8, -2],
        [-2, 4, -6, 16, 124, -12, 6, -2],
        [0, 2, -2, 8, 126, -6, 2, -2],
    ]);
static av1_sub_pel_filters_8smooth: crate::platform::Aligned256<[InterpKernel; 16]> =
    crate::platform::Aligned256([
        [0, 0, 0, 128, 0, 0, 0, 0],
        [0, 2, 28, 62, 34, 2, 0, 0],
        [0, 0, 26, 62, 36, 4, 0, 0],
        [0, 0, 22, 62, 40, 4, 0, 0],
        [0, 0, 20, 60, 42, 6, 0, 0],
        [0, 0, 18, 58, 44, 8, 0, 0],
        [0, 0, 16, 56, 46, 10, 0, 0],
        [0, -2, 16, 54, 48, 12, 0, 0],
        [0, -2, 14, 52, 52, 14, -2, 0],
        [0, 0, 12, 48, 54, 16, -2, 0],
        [0, 0, 10, 46, 56, 16, 0, 0],
        [0, 0, 8, 44, 58, 18, 0, 0],
        [0, 0, 6, 42, 60, 20, 0, 0],
        [0, 0, 4, 40, 62, 22, 0, 0],
        [0, 0, 4, 36, 62, 26, 0, 0],
        [0, 0, 2, 34, 62, 28, 2, 0],
    ]);
static av1_sub_pel_filters_12sharp: crate::platform::Aligned256<[[i16; 12]; 16]> =
    crate::platform::Aligned256([
        [0, 0, 0, 0, 0, 128, 0, 0, 0, 0, 0, 0],
        [0, 1, -2, 3, -7, 127, 8, -4, 2, -1, 1, 0],
        [-1, 2, -3, 6, -13, 124, 18, -8, 4, -2, 2, -1],
        [-1, 3, -4, 8, -18, 120, 28, -12, 7, -4, 2, -1],
        [-1, 3, -6, 10, -21, 115, 38, -15, 8, -5, 3, -1],
        [-2, 4, -6, 12, -24, 108, 49, -18, 10, -6, 3, -2],
        [-2, 4, -7, 13, -25, 100, 60, -21, 11, -7, 4, -2],
        [-2, 4, -7, 13, -26, 91, 71, -24, 13, -7, 4, -2],
        [-2, 4, -7, 13, -25, 81, 81, -25, 13, -7, 4, -2],
        [-2, 4, -7, 13, -24, 71, 91, -26, 13, -7, 4, -2],
        [-2, 4, -7, 11, -21, 60, 100, -25, 13, -7, 4, -2],
        [-2, 3, -6, 10, -18, 49, 108, -24, 12, -6, 4, -2],
        [-1, 3, -5, 8, -15, 38, 115, -21, 10, -6, 3, -1],
        [-1, 2, -4, 7, -12, 28, 120, -18, 8, -4, 3, -1],
        [-1, 2, -2, 4, -8, 18, 124, -13, 6, -3, 2, -1],
        [0, 1, -1, 2, -4, 8, 127, -7, 3, -2, 1, 0],
    ]);
static mut av1_interp_filter_params_list: [InterpFilterParams; 5] = {
    [
        {
            let init = InterpFilterParams {
                filter_ptr: core::ptr::addr_of!(av1_sub_pel_filters_8.0).cast::<InterpKernel>()
                    as *const i16,
                taps: SUBPEL_TAPS as u16,
                interp_filter: EIGHTTAP_REGULAR,
            };
            init
        },
        {
            let init = InterpFilterParams {
                filter_ptr: core::ptr::addr_of!(av1_sub_pel_filters_8smooth.0)
                    .cast::<InterpKernel>() as *const i16,
                taps: SUBPEL_TAPS as u16,
                interp_filter: EIGHTTAP_SMOOTH,
            };
            init
        },
        {
            let init = InterpFilterParams {
                filter_ptr: core::ptr::addr_of!(av1_sub_pel_filters_8sharp.0).cast::<InterpKernel>()
                    as *const i16,
                taps: SUBPEL_TAPS as u16,
                interp_filter: MULTITAP_SHARP,
            };
            init
        },
        {
            let init = InterpFilterParams {
                filter_ptr: core::ptr::addr_of!(av1_bilinear_filters.0).cast::<InterpKernel>()
                    as *const i16,
                taps: SUBPEL_TAPS as u16,
                interp_filter: BILINEAR,
            };
            init
        },
        {
            let init = InterpFilterParams {
                filter_ptr: core::ptr::addr_of!(av1_sub_pel_filters_12sharp.0).cast::<[i16; 12]>()
                    as *const i16,
                taps: 12,
                interp_filter: MULTITAP_SHARP2,
            };
            init
        },
    ]
};
static av1_intrabc_bilinear_filter: crate::platform::Aligned256<[i16; 32]> =
    crate::platform::Aligned256([
        128, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 64, 64, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0,
    ]);
static mut av1_intrabc_filter_params: InterpFilterParams = {
    let init = InterpFilterParams {
        filter_ptr: core::ptr::addr_of!(av1_intrabc_bilinear_filter.0).cast::<i16>(),
        taps: 2,
        interp_filter: BILINEAR,
    };
    init
};
static av1_sub_pel_filters_4: crate::platform::Aligned256<[InterpKernel; 16]> =
    crate::platform::Aligned256([
        [0, 0, 0, 128, 0, 0, 0, 0],
        [0, 0, -4, 126, 8, -2, 0, 0],
        [0, 0, -8, 122, 18, -4, 0, 0],
        [0, 0, -10, 116, 28, -6, 0, 0],
        [0, 0, -12, 110, 38, -8, 0, 0],
        [0, 0, -12, 102, 48, -10, 0, 0],
        [0, 0, -14, 94, 58, -10, 0, 0],
        [0, 0, -12, 84, 66, -10, 0, 0],
        [0, 0, -12, 76, 76, -12, 0, 0],
        [0, 0, -10, 66, 84, -12, 0, 0],
        [0, 0, -10, 58, 94, -14, 0, 0],
        [0, 0, -10, 48, 102, -12, 0, 0],
        [0, 0, -8, 38, 110, -12, 0, 0],
        [0, 0, -6, 28, 116, -10, 0, 0],
        [0, 0, -4, 18, 122, -8, 0, 0],
        [0, 0, -2, 8, 126, -4, 0, 0],
    ]);
static av1_sub_pel_filters_4smooth: crate::platform::Aligned256<[InterpKernel; 16]> =
    crate::platform::Aligned256([
        [0, 0, 0, 128, 0, 0, 0, 0],
        [0, 0, 30, 62, 34, 2, 0, 0],
        [0, 0, 26, 62, 36, 4, 0, 0],
        [0, 0, 22, 62, 40, 4, 0, 0],
        [0, 0, 20, 60, 42, 6, 0, 0],
        [0, 0, 18, 58, 44, 8, 0, 0],
        [0, 0, 16, 56, 46, 10, 0, 0],
        [0, 0, 14, 54, 48, 12, 0, 0],
        [0, 0, 12, 52, 52, 12, 0, 0],
        [0, 0, 12, 48, 54, 14, 0, 0],
        [0, 0, 10, 46, 56, 16, 0, 0],
        [0, 0, 8, 44, 58, 18, 0, 0],
        [0, 0, 6, 42, 60, 20, 0, 0],
        [0, 0, 4, 40, 62, 22, 0, 0],
        [0, 0, 4, 36, 62, 26, 0, 0],
        [0, 0, 2, 34, 62, 30, 0, 0],
    ]);
static mut av1_interp_4tap: [InterpFilterParams; 4] = [
    {
        let init = InterpFilterParams {
            filter_ptr: core::ptr::addr_of!(av1_sub_pel_filters_4.0).cast::<InterpKernel>()
                as *const i16,
            taps: SUBPEL_TAPS as u16,
            interp_filter: EIGHTTAP_REGULAR,
        };
        init
    },
    {
        let init = InterpFilterParams {
            filter_ptr: core::ptr::addr_of!(av1_sub_pel_filters_4smooth.0).cast::<InterpKernel>()
                as *const i16,
            taps: SUBPEL_TAPS as u16,
            interp_filter: EIGHTTAP_SMOOTH,
        };
        init
    },
    {
        let init = InterpFilterParams {
            filter_ptr: core::ptr::addr_of!(av1_sub_pel_filters_4.0).cast::<InterpKernel>()
                as *const i16,
            taps: SUBPEL_TAPS as u16,
            interp_filter: EIGHTTAP_REGULAR,
        };
        init
    },
    {
        let init = InterpFilterParams {
            filter_ptr: core::ptr::addr_of!(av1_bilinear_filters.0).cast::<InterpKernel>()
                as *const i16,
            taps: SUBPEL_TAPS as u16,
            interp_filter: BILINEAR,
        };
        init
    },
];
#[inline]
unsafe extern "C-unwind" fn av1_get_interp_filter_params_with_block_size(
    interp_filter: InterpFilter,
    w: i32,
) -> *const InterpFilterParams {
    if w <= 4 && interp_filter as i32 != MULTITAP_SHARP2 as i32 {
        return &*core::ptr::addr_of!(av1_interp_4tap)
            .cast::<InterpFilterParams>()
            .offset(interp_filter as isize) as *const InterpFilterParams;
    }
    return &*core::ptr::addr_of!(av1_interp_filter_params_list)
        .cast::<InterpFilterParams>()
        .offset(interp_filter as isize) as *const InterpFilterParams;
}
#[inline]
unsafe extern "C-unwind" fn get_conv_params_no_round(
    cmp_index: i32,
    plane: i32,
    dst: *mut CONV_BUF_TYPE,
    dst_stride: i32,
    is_compound: i32,
    bd: i32,
) -> ConvolveParams {
    let mut conv_params: ConvolveParams = ConvolveParams {
        do_average: 0,
        dst: 0 as *mut CONV_BUF_TYPE,
        dst_stride: 0,
        round_0: 0,
        round_1: 0,
        plane: 0,
        is_compound: 0,
        use_dist_wtd_comp_avg: 0,
        fwd_offset: 0,
        bck_offset: 0,
    };
    if cfg!(debug_assertions) as i32 != 0 && !(cmp_index == 0 || is_compound != 0) {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(cmp_index, is_compound)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/convolve.h\0" as *const u8 as *const core::ffi::c_char,
            73 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"get_conv_params_no_round\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    conv_params.is_compound = is_compound;
    conv_params.use_dist_wtd_comp_avg = 0;
    conv_params.round_0 = ROUND0_BITS;
    conv_params.round_1 = if is_compound != 0 {
        COMPOUND_ROUND1_BITS
    } else {
        2 * FILTER_BITS - conv_params.round_0
    };
    let intbufrange: i32 = bd + FILTER_BITS - conv_params.round_0 + 2;
    if cfg!(debug_assertions) as i32 != 0 && !(!(bd < 12) || intbufrange <= 16) {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(bd < 12, intbufrange <= 16)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/convolve.h\0" as *const u8 as *const core::ffi::c_char,
            82 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"get_conv_params_no_round\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if intbufrange > 16 {
        conv_params.round_0 += intbufrange - 16;
        if is_compound == 0 {
            conv_params.round_1 -= intbufrange - 16;
        }
    }
    conv_params.dst = dst;
    conv_params.dst_stride = dst_stride;
    conv_params.plane = plane;
    conv_params.do_average = cmp_index;
    return conv_params;
}
#[inline]
unsafe extern "C-unwind" fn av1_scaled_x(val: i32, sf: *const scale_factors) -> i32 {
    let off: i32 = ((*sf).x_scale_fp - (1 << REF_SCALE_SHIFT)) * (1 << SUBPEL_BITS - 1);
    let tval: i64 = val as i64 * (*sf).x_scale_fp as i64 + off as i64;
    return (if tval < 0 as i64 {
        -(-tval + ((1 as i64) << 14 - (10 - 4) >> 1) >> 14 - (10 - 4))
    } else {
        tval + ((1 as i64) << 14 - (10 - 4) >> 1) >> 14 - (10 - 4)
    }) as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_scaled_y(val: i32, sf: *const scale_factors) -> i32 {
    let off: i32 = ((*sf).y_scale_fp - (1 << REF_SCALE_SHIFT)) * (1 << SUBPEL_BITS - 1);
    let tval: i64 = val as i64 * (*sf).y_scale_fp as i64 + off as i64;
    return (if tval < 0 as i64 {
        -(-tval + ((1 as i64) << 14 - (10 - 4) >> 1) >> 14 - (10 - 4))
    } else {
        tval + ((1 as i64) << 14 - (10 - 4) >> 1) >> 14 - (10 - 4)
    }) as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_is_valid_scale(sf: *const scale_factors) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && sf.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"sf != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/scale.h\0" as *const u8 as *const core::ffi::c_char,
            65 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"av1_is_valid_scale\0"))
                .as_ptr(),
        );
    } else {
    };
    return ((*sf).x_scale_fp != REF_INVALID_SCALE && (*sf).y_scale_fp != REF_INVALID_SCALE) as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_is_scaled(sf: *const scale_factors) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && sf.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"sf != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/scale.h\0" as *const u8 as *const core::ffi::c_char,
            71 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"av1_is_scaled\0"))
                .as_ptr(),
        );
    } else {
    };
    return (av1_is_valid_scale(sf) != 0
        && ((*sf).x_scale_fp != REF_NO_SCALE || (*sf).y_scale_fp != REF_NO_SCALE))
        as i32;
}
#[inline]
extern "C-unwind" fn valid_ref_frame_size(
    ref_width: i32,
    ref_height: i32,
    this_width: i32,
    this_height: i32,
) -> i32 {
    return (2 * this_width >= ref_width
        && 2 * this_height >= ref_height
        && this_width <= 16 * ref_width
        && this_height <= 16 * ref_height) as i32;
}
#[inline]
extern "C-unwind" fn is_masked_compound_type(type_0: COMPOUND_TYPE) -> i32 {
    return (type_0 as i32 == COMPOUND_WEDGE as i32 || type_0 as i32 == COMPOUND_DIFFWTD as i32)
        as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_intrabc_block(mbmi: *const MB_MODE_INFO) -> i32 {
    return (*mbmi).use_intrabc() as i32;
}
#[inline]
unsafe extern "C-unwind" fn get_uv_mode(mode: UV_PREDICTION_MODE) -> PREDICTION_MODE {
    if cfg!(debug_assertions) as i32 != 0 && !((mode as i32) < UV_INTRA_MODES as i32) {
        crate::platform::ferrisma_assert_fail(
            b"mode < UV_INTRA_MODES\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            350 as u32,
            (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"get_uv_mode\0"))
                .as_ptr(),
        );
    } else {
    };
    static uv2y: [PREDICTION_MODE; 16] = [
        DC_PRED as i32 as PREDICTION_MODE,
        V_PRED as i32 as PREDICTION_MODE,
        H_PRED as i32 as PREDICTION_MODE,
        D45_PRED as i32 as PREDICTION_MODE,
        D135_PRED as i32 as PREDICTION_MODE,
        D113_PRED as i32 as PREDICTION_MODE,
        D157_PRED as i32 as PREDICTION_MODE,
        D203_PRED as i32 as PREDICTION_MODE,
        D67_PRED as i32 as PREDICTION_MODE,
        SMOOTH_PRED as i32 as PREDICTION_MODE,
        SMOOTH_V_PRED as i32 as PREDICTION_MODE,
        SMOOTH_H_PRED as i32 as PREDICTION_MODE,
        PAETH_PRED as i32 as PREDICTION_MODE,
        DC_PRED as i32 as PREDICTION_MODE,
        INTRA_INVALID as i32 as PREDICTION_MODE,
        INTRA_INVALID as i32 as PREDICTION_MODE,
    ];
    return uv2y[mode as usize];
}
#[inline]
unsafe extern "C-unwind" fn is_inter_block(mbmi: *const MB_MODE_INFO) -> i32 {
    return (is_intrabc_block(mbmi) != 0 || (*mbmi).ref_frame[0] as i32 > INTRA_FRAME as i32)
        as i32;
}
#[inline]
unsafe extern "C-unwind" fn has_second_ref(mbmi: *const MB_MODE_INFO) -> i32 {
    return ((*mbmi).ref_frame[1] as i32 > INTRA_FRAME as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_global_mv_block(
    mbmi: *const MB_MODE_INFO,
    type_0: TransformationType,
) -> i32 {
    let mode: PREDICTION_MODE = (*mbmi).mode;
    let bsize: BLOCK_SIZE = (*mbmi).bsize;
    let block_size_allowed: i32 =
        ((if (block_size_wide[bsize as usize] as i32) < block_size_high[bsize as usize] as i32 {
            block_size_wide[bsize as usize] as i32
        } else {
            block_size_high[bsize as usize] as i32
        }) >= 8) as i32;
    return ((mode as i32 == GLOBALMV as i32 || mode as i32 == GLOBAL_GLOBALMV as i32)
        && type_0 as i32 > TRANSLATION as i32
        && block_size_allowed != 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_cur_buf_hbd(xd: *const MACROBLOCKD) -> i32 {
    return if (*(*xd).cur_buf).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        1
    } else {
        0
    };
}
#[inline]
extern "C-unwind" fn get_sqr_bsize_idx(bsize: BLOCK_SIZE) -> i32 {
    match bsize as i32 {
        0 => return 0,
        3 => return 1,
        6 => return 2,
        9 => return 3,
        12 => return 4,
        15 => return 5,
        _ => return SQR_BLOCK_SIZES,
    };
}
#[inline]
extern "C-unwind" fn get_partition_subsize(
    bsize: BLOCK_SIZE,
    partition: PARTITION_TYPE,
) -> BLOCK_SIZE {
    if partition as i32 == PARTITION_INVALID as i32 {
        return BLOCK_INVALID;
    } else {
        let sqr_bsize_idx: i32 = get_sqr_bsize_idx(bsize) as i32;
        return (if sqr_bsize_idx >= SQR_BLOCK_SIZES {
            BLOCK_INVALID as i32
        } else {
            subsize_lookup[partition as usize][sqr_bsize_idx as usize] as i32
        }) as BLOCK_SIZE;
    };
}
unsafe extern "C-unwind" fn intra_mode_to_tx_type(
    mbmi: *const MB_MODE_INFO,
    plane_type: PLANE_TYPE,
) -> TX_TYPE {
    static _intra_mode_to_tx_type: [TX_TYPE; 13] = [
        DCT_DCT as i32 as TX_TYPE,
        ADST_DCT as i32 as TX_TYPE,
        DCT_ADST as i32 as TX_TYPE,
        DCT_DCT as i32 as TX_TYPE,
        ADST_ADST as i32 as TX_TYPE,
        ADST_DCT as i32 as TX_TYPE,
        DCT_ADST as i32 as TX_TYPE,
        DCT_ADST as i32 as TX_TYPE,
        ADST_DCT as i32 as TX_TYPE,
        ADST_ADST as i32 as TX_TYPE,
        ADST_DCT as i32 as TX_TYPE,
        DCT_ADST as i32 as TX_TYPE,
        ADST_ADST as i32 as TX_TYPE,
    ];
    let mode: PREDICTION_MODE = (if plane_type as i32 == PLANE_TYPE_Y as i32 {
        (*mbmi).mode as i32
    } else {
        get_uv_mode((*mbmi).uv_mode) as i32
    }) as PREDICTION_MODE;
    if cfg!(debug_assertions) as i32 != 0 && !((mode as i32) < INTRA_MODES as i32) {
        crate::platform::ferrisma_assert_fail(
            b"mode < INTRA_MODES\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1026 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"intra_mode_to_tx_type\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return _intra_mode_to_tx_type[mode as usize];
}
#[inline]
extern "C-unwind" fn block_signals_txsize(bsize: BLOCK_SIZE) -> i32 {
    return (bsize as i32 > BLOCK_4X4 as i32) as i32;
}
static av1_ext_tx_used: [[i32; 16]; 6] = [
    [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    [1, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0],
    [1, 1, 1, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0],
    [1, 1, 1, 1, 0, 0, 0, 0, 0, 1, 1, 1, 0, 0, 0, 0],
    [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0],
    [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1],
];
static av1_ext_tx_set_lookup: [[TxSetType; 2]; 2] = [
    [
        EXT_TX_SET_DTT4_IDTX_1DDCT as i32 as TxSetType,
        EXT_TX_SET_DTT4_IDTX as i32 as TxSetType,
    ],
    [
        EXT_TX_SET_ALL16 as i32 as TxSetType,
        EXT_TX_SET_DTT9_IDTX_1DDCT as i32 as TxSetType,
    ],
];
#[inline]
extern "C-unwind" fn av1_get_ext_tx_set_type(
    tx_size: TX_SIZE,
    is_inter: i32,
    use_reduced_set: i32,
) -> TxSetType {
    let tx_size_sqr_up: TX_SIZE = txsize_sqr_up_map[tx_size as usize];
    if tx_size_sqr_up as i32 > TX_32X32 as i32 {
        return EXT_TX_SET_DCTONLY as i32 as TxSetType;
    }
    if tx_size_sqr_up as i32 == TX_32X32 as i32 {
        return (if is_inter != 0 {
            EXT_TX_SET_DCT_IDTX as i32
        } else {
            EXT_TX_SET_DCTONLY as i32
        }) as TxSetType;
    }
    if use_reduced_set != 0 {
        return (if is_inter != 0 {
            EXT_TX_SET_DCT_IDTX as i32
        } else {
            EXT_TX_SET_DTT4_IDTX as i32
        }) as TxSetType;
    }
    let tx_size_sqr: TX_SIZE = txsize_sqr_map[tx_size as usize];
    return av1_ext_tx_set_lookup[is_inter as usize]
        [(tx_size_sqr as i32 == TX_16X16 as i32) as i32 as usize];
}
#[inline]
extern "C-unwind" fn tx_size_from_tx_mode(bsize: BLOCK_SIZE, tx_mode: TX_MODE) -> TX_SIZE {
    let largest_tx_size: TX_SIZE = tx_mode_to_biggest_tx_size[tx_mode as usize];
    let max_rect_tx_size: TX_SIZE = max_txsize_rect_lookup[bsize as usize];
    if bsize as i32 == BLOCK_4X4 as i32 {
        return (if (max_txsize_lookup[bsize as usize] as i32) < largest_tx_size as i32 {
            max_txsize_lookup[bsize as usize] as i32
        } else {
            largest_tx_size as i32
        }) as TX_SIZE;
    }
    if txsize_sqr_map[max_rect_tx_size as usize] as i32 <= largest_tx_size as i32 {
        return max_rect_tx_size;
    } else {
        return largest_tx_size;
    };
}
#[inline]
unsafe extern "C-unwind" fn get_plane_block_size(
    bsize: BLOCK_SIZE,
    subsampling_x: i32,
    subsampling_y: i32,
) -> BLOCK_SIZE {
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1194 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"get_plane_block_size\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(subsampling_x >= 0 && subsampling_x < 2) {
        crate::platform::ferrisma_assert_fail(
            b"subsampling_x >= 0 && subsampling_x < 2\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1195 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"get_plane_block_size\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(subsampling_y >= 0 && subsampling_y < 2) {
        crate::platform::ferrisma_assert_fail(
            b"subsampling_y >= 0 && subsampling_y < 2\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1196 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"get_plane_block_size\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return av1_ss_size_lookup[bsize as usize][subsampling_x as usize][subsampling_y as usize];
}
#[inline]
unsafe extern "C-unwind" fn av1_get_txb_size_index(
    bsize: BLOCK_SIZE,
    blk_row: i32,
    blk_col: i32,
) -> i32 {
    static tw_w_log2_table: [u8; 22] = [
        0 as u8, 0 as u8, 0 as u8, 0 as u8, 1 as u8, 1 as u8, 1 as u8, 2 as u8, 2 as u8, 2 as u8,
        3 as u8, 3 as u8, 3 as u8, 3 as u8, 3 as u8, 3 as u8, 0 as u8, 1 as u8, 1 as u8, 2 as u8,
        2 as u8, 3 as u8,
    ];
    static tw_h_log2_table: [u8; 22] = [
        0 as u8, 0 as u8, 0 as u8, 0 as u8, 1 as u8, 1 as u8, 1 as u8, 2 as u8, 2 as u8, 2 as u8,
        3 as u8, 3 as u8, 3 as u8, 3 as u8, 3 as u8, 3 as u8, 1 as u8, 0 as u8, 2 as u8, 1 as u8,
        3 as u8, 2 as u8,
    ];
    static stride_log2_table: [u8; 22] = [
        0 as u8, 0 as u8, 1 as u8, 1 as u8, 0 as u8, 1 as u8, 1 as u8, 0 as u8, 1 as u8, 1 as u8,
        0 as u8, 1 as u8, 1 as u8, 1 as u8, 2 as u8, 2 as u8, 0 as u8, 1 as u8, 0 as u8, 1 as u8,
        0 as u8, 1 as u8,
    ];
    let index: i32 = ((blk_row >> tw_h_log2_table[bsize as usize] as i32)
        << stride_log2_table[bsize as usize] as i32)
        + (blk_col >> tw_w_log2_table[bsize as usize] as i32);
    if cfg!(debug_assertions) as i32 != 0 && !(index < 16) {
        crate::platform::ferrisma_assert_fail(
            b"index < INTER_TX_SIZE_BUF_LEN\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1225 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"av1_get_txb_size_index\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return index;
}
#[inline]
unsafe extern "C-unwind" fn av1_get_tx_type(
    xd: *const MACROBLOCKD,
    plane_type: PLANE_TYPE,
    mut blk_row: i32,
    mut blk_col: i32,
    tx_size: TX_SIZE,
    reduced_tx_set: i32,
) -> TX_TYPE {
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    if (*xd).lossless[(*mbmi).segment_id() as usize] != 0
        || txsize_sqr_up_map[tx_size as usize] as i32 > TX_32X32 as i32
    {
        return DCT_DCT as i32 as TX_TYPE;
    }
    let mut tx_type: TX_TYPE = 0;
    if plane_type as i32 == PLANE_TYPE_Y as i32 {
        tx_type = *((*xd).tx_type_map)
            .offset((blk_row * (*xd).tx_type_map_stride + blk_col) as isize)
            as TX_TYPE;
    } else {
        if is_inter_block(mbmi) != 0 {
            let pd: *const macroblockd_plane =
                &*((*xd).plane).as_ptr().offset(plane_type as isize) as *const macroblockd_plane;
            blk_row <<= (*pd).subsampling_y;
            blk_col <<= (*pd).subsampling_x;
            tx_type = *((*xd).tx_type_map)
                .offset((blk_row * (*xd).tx_type_map_stride + blk_col) as isize)
                as TX_TYPE;
        } else {
            tx_type = intra_mode_to_tx_type(mbmi, PLANE_TYPE_UV as i32 as PLANE_TYPE);
        }
        let tx_set_type: TxSetType =
            av1_get_ext_tx_set_type(tx_size, is_inter_block(mbmi), reduced_tx_set) as TxSetType;
        if av1_ext_tx_used[tx_set_type as usize][tx_type as usize] == 0 {
            tx_type = DCT_DCT as i32 as TX_TYPE;
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && !((tx_type as i32) < TX_TYPES as i32) {
        crate::platform::ferrisma_assert_fail(
            b"tx_type < TX_TYPES\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1311 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"av1_get_tx_type\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && av1_ext_tx_used
            [av1_get_ext_tx_set_type(tx_size, is_inter_block(mbmi), reduced_tx_set) as usize]
            [tx_type as usize]
            == 0
    {
        crate::platform::ferrisma_assert_fail(
            b"av1_ext_tx_used[av1_get_ext_tx_set_type(tx_size, is_inter_block(mbmi), reduced_tx_set)][tx_type]\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8
                as *const core::ffi::c_char,
            1313 as u32,
            (::core::mem::transmute::<
                [u8; 16],
                [core::ffi::c_char; 16],
            >(*b"av1_get_tx_type\0"))
                .as_ptr(),
        );
    } else {
    };
    return tx_type;
}
#[inline]
extern "C-unwind" fn bsize_to_max_depth(bsize: BLOCK_SIZE) -> i32 {
    static bsize_to_max_depth_table: [u8; 22] = [
        0 as u8, 1 as u8, 1 as u8, 1 as u8, 2 as u8, 2 as u8, 2 as u8, 2 as u8, 2 as u8, 2 as u8,
        2 as u8, 2 as u8, 2 as u8, 2 as u8, 2 as u8, 2 as u8, 2 as u8, 2 as u8, 2 as u8, 2 as u8,
        2 as u8, 2 as u8,
    ];
    return bsize_to_max_depth_table[bsize as usize] as i32;
}
#[inline]
unsafe extern "C-unwind" fn bsize_to_tx_size_cat(bsize: BLOCK_SIZE) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1350 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"bsize_to_tx_size_cat\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    static bsize_to_tx_size_depth_table: [u8; 22] = [
        0 as u8, 1 as u8, 1 as u8, 1 as u8, 2 as u8, 2 as u8, 2 as u8, 3 as u8, 3 as u8, 3 as u8,
        4 as u8, 4 as u8, 4 as u8, 4 as u8, 4 as u8, 4 as u8, 2 as u8, 2 as u8, 3 as u8, 3 as u8,
        4 as u8, 4 as u8,
    ];
    let depth: i32 = bsize_to_tx_size_depth_table[bsize as usize] as i32;
    if cfg!(debug_assertions) as i32 != 0 && !(depth <= TX_SIZES as i32 - (TX_4X4 as i32 + 1)) {
        crate::platform::ferrisma_assert_fail(
            b"depth <= MAX_TX_CATS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1355 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"bsize_to_tx_size_cat\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return depth - 1;
}
#[inline]
extern "C-unwind" fn depth_to_tx_size(depth: i32, bsize: BLOCK_SIZE) -> TX_SIZE {
    let max_tx_size: TX_SIZE = max_txsize_rect_lookup[bsize as usize];
    let mut tx_size: TX_SIZE = max_tx_size;
    let mut d: i32 = 0;
    while d < depth {
        tx_size = sub_tx_size_map[tx_size as usize];
        d += 1;
    }
    return tx_size;
}
#[inline]
extern "C-unwind" fn av1_get_adjusted_tx_size(tx_size: TX_SIZE) -> TX_SIZE {
    match tx_size as i32 {
        4 | 12 | 11 => return TX_32X32 as i32 as TX_SIZE,
        18 => return TX_32X16 as i32 as TX_SIZE,
        17 => return TX_16X32 as i32 as TX_SIZE,
        _ => return tx_size,
    };
}
#[inline]
unsafe extern "C-unwind" fn av1_get_max_uv_txsize(
    bsize: BLOCK_SIZE,
    subsampling_x: i32,
    subsampling_y: i32,
) -> TX_SIZE {
    let plane_bsize: BLOCK_SIZE =
        get_plane_block_size(bsize, subsampling_x, subsampling_y) as BLOCK_SIZE;
    if cfg!(debug_assertions) as i32 != 0 && !((plane_bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"plane_bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1381 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"av1_get_max_uv_txsize\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let uv_tx: TX_SIZE = max_txsize_rect_lookup[plane_bsize as usize];
    return av1_get_adjusted_tx_size(uv_tx);
}
#[inline]
unsafe extern "C-unwind" fn av1_get_tx_size(plane: i32, xd: *const MACROBLOCKD) -> TX_SIZE {
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    if (*xd).lossless[(*mbmi).segment_id() as usize] != 0 {
        return TX_4X4 as i32 as TX_SIZE;
    }
    if plane == 0 {
        return (*mbmi).tx_size;
    }
    let pd: *const MACROBLOCKD_PLANE =
        &*((*xd).plane).as_ptr().offset(plane as isize) as *const MACROBLOCKD_PLANE;
    return av1_get_max_uv_txsize((*mbmi).bsize, (*pd).subsampling_x, (*pd).subsampling_y);
}
#[inline]
extern "C-unwind" fn is_interintra_allowed_bsize(bsize: BLOCK_SIZE) -> i32 {
    return (bsize as i32 >= BLOCK_8X8 as i32 && bsize as i32 <= BLOCK_32X32 as i32) as i32;
}
#[inline]
extern "C-unwind" fn is_interintra_allowed_mode(mode: PREDICTION_MODE) -> i32 {
    return (mode as i32 >= SINGLE_INTER_MODE_START as i32
        && (mode as i32) < SINGLE_INTER_MODE_END as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_interintra_allowed_ref(rf: *const MV_REFERENCE_FRAME) -> i32 {
    return (*rf.offset(0) as i32 > INTRA_FRAME as i32 && *rf.offset(1) as i32 <= INTRA_FRAME as i32)
        as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_interintra_allowed(mbmi: *const MB_MODE_INFO) -> i32 {
    return (is_interintra_allowed_bsize((*mbmi).bsize) != 0
        && is_interintra_allowed_mode((*mbmi).mode) != 0
        && is_interintra_allowed_ref(((*mbmi).ref_frame).as_ptr()) != 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_interintra_pred(mbmi: *const MB_MODE_INFO) -> i32 {
    return ((*mbmi).ref_frame[0] as i32 > INTRA_FRAME as i32
        && (*mbmi).ref_frame[1] as i32 == INTRA_FRAME as i32
        && is_interintra_allowed(mbmi) != 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn get_vartx_max_txsize(
    xd: *const MACROBLOCKD,
    bsize: BLOCK_SIZE,
    plane: i32,
) -> i32 {
    if (*xd).lossless[(**((*xd).mi).offset(0)).segment_id() as usize] != 0 {
        return TX_4X4 as i32;
    }
    let max_txsize: TX_SIZE = max_txsize_rect_lookup[bsize as usize];
    if plane == 0 {
        return max_txsize as i32;
    }
    return av1_get_adjusted_tx_size(max_txsize) as i32;
}
static max_neighbor_obmc: [i32; 6] = [0, 1, 2, 3, 4, 4];
#[inline]
unsafe extern "C-unwind" fn is_neighbor_overlappable(mbmi: *const MB_MODE_INFO) -> i32 {
    return is_inter_block(mbmi);
}
#[inline]
unsafe extern "C-unwind" fn av1_get_block_dimensions(
    bsize: BLOCK_SIZE,
    plane: i32,
    xd: *const MACROBLOCKD,
    width: *mut i32,
    height: *mut i32,
    rows_within_bounds: *mut i32,
    cols_within_bounds: *mut i32,
) {
    let block_height: i32 = block_size_high[bsize as usize] as i32;
    let block_width: i32 = block_size_wide[bsize as usize] as i32;
    let block_rows: i32 = if (*xd).mb_to_bottom_edge >= 0 {
        block_height
    } else {
        ((*xd).mb_to_bottom_edge >> 3) + block_height
    };
    let block_cols: i32 = if (*xd).mb_to_right_edge >= 0 {
        block_width
    } else {
        ((*xd).mb_to_right_edge >> 3) + block_width
    };
    let pd: *const macroblockd_plane =
        &*((*xd).plane).as_ptr().offset(plane as isize) as *const macroblockd_plane;
    if cfg!(debug_assertions) as i32 != 0
        && !(!(plane == PLANE_TYPE_Y as i32) || (*pd).subsampling_x == 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(plane == PLANE_TYPE_Y, pd->subsampling_x == 0)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1531 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"av1_get_block_dimensions\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(!(plane == PLANE_TYPE_Y as i32) || (*pd).subsampling_y == 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(plane == PLANE_TYPE_Y, pd->subsampling_y == 0)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1532 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"av1_get_block_dimensions\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(block_width >= block_cols) {
        crate::platform::ferrisma_assert_fail(
            b"block_width >= block_cols\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1533 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"av1_get_block_dimensions\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(block_height >= block_rows) {
        crate::platform::ferrisma_assert_fail(
            b"block_height >= block_rows\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1534 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"av1_get_block_dimensions\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let plane_block_width: i32 = block_width >> (*pd).subsampling_x;
    let plane_block_height: i32 = block_height >> (*pd).subsampling_y;
    let is_chroma_sub8_x: i32 = (plane > 0 && plane_block_width < 4) as i32;
    let is_chroma_sub8_y: i32 = (plane > 0 && plane_block_height < 4) as i32;
    if !width.is_null() {
        *width = plane_block_width + 2 * is_chroma_sub8_x;
        if cfg!(debug_assertions) as i32 != 0 && !(*width >= 0) {
            crate::platform::ferrisma_assert_fail(
                b"*width >= 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
                1542 as u32,
                (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                    *b"av1_get_block_dimensions\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    if !height.is_null() {
        *height = plane_block_height + 2 * is_chroma_sub8_y;
        if cfg!(debug_assertions) as i32 != 0 && !(*height >= 0) {
            crate::platform::ferrisma_assert_fail(
                b"*height >= 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
                1546 as u32,
                (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                    *b"av1_get_block_dimensions\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    if !rows_within_bounds.is_null() {
        *rows_within_bounds = (block_rows >> (*pd).subsampling_y) + 2 * is_chroma_sub8_y;
        if cfg!(debug_assertions) as i32 != 0 && !(*rows_within_bounds >= 0) {
            crate::platform::ferrisma_assert_fail(
                b"*rows_within_bounds >= 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
                1551 as u32,
                (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                    *b"av1_get_block_dimensions\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    if !cols_within_bounds.is_null() {
        *cols_within_bounds = (block_cols >> (*pd).subsampling_x) + 2 * is_chroma_sub8_x;
        if cfg!(debug_assertions) as i32 != 0 && !(*cols_within_bounds >= 0) {
            crate::platform::ferrisma_assert_fail(
                b"*cols_within_bounds >= 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
                1556 as u32,
                (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                    *b"av1_get_block_dimensions\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
}
#[inline]
extern "C-unwind" fn get_plane_type(plane: i32) -> PLANE_TYPE {
    return (if plane == 0 {
        PLANE_TYPE_Y as i32
    } else {
        PLANE_TYPE_UV as i32
    }) as PLANE_TYPE;
}
unsafe extern "C-unwind" fn lock_buffer_pool(pool: *mut BufferPool) {
    crate::platform::sync_op(crate::platform::SyncOp::MutexLock(
        &raw mut (*pool).pool_mutex,
    ));
}
unsafe extern "C-unwind" fn unlock_buffer_pool(pool: *mut BufferPool) {
    crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(
        &raw mut (*pool).pool_mutex,
    ));
}
#[inline]
unsafe extern "C-unwind" fn get_free_fb(cm: *mut AV1_COMMON) -> i32 {
    let frame_bufs: *mut RefCntBuffer = (*(*cm).buffer_pool).frame_bufs;
    let mut i: i32 = 0;
    lock_buffer_pool((*cm).buffer_pool);
    let num_frame_bufs: i32 = (*(*cm).buffer_pool).num_frame_bufs as i32;
    i = 0;
    while i < num_frame_bufs {
        if (*frame_bufs.offset(i as isize)).ref_count == 0 {
            break;
        }
        i += 1;
    }
    if i != num_frame_bufs {
        if (*frame_bufs.offset(i as isize))
            .buf
            .use_external_reference_buffers
            != 0
        {
            let ybf: *mut YV12_BUFFER_CONFIG = &raw mut (*frame_bufs.offset(i as isize)).buf;
            (*ybf).c2rust_unnamed_4.c2rust_unnamed.y_buffer = (*ybf).store_buf_adr[0];
            (*ybf).c2rust_unnamed_4.c2rust_unnamed.u_buffer = (*ybf).store_buf_adr[1];
            (*ybf).c2rust_unnamed_4.c2rust_unnamed.v_buffer = (*ybf).store_buf_adr[2];
            (*ybf).use_external_reference_buffers = 0;
        }
        (*frame_bufs.offset(i as isize)).ref_count = 1;
    } else {
        if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
            crate::platform::ferrisma_assert_fail(
                b"0 && \"Ran out of free frame buffers. Likely a reference leak.\"\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                    as *const core::ffi::c_char,
                1131 as u32,
                (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"get_free_fb\0"))
                    .as_ptr(),
            );
        } else {
        };
        i = INVALID_IDX;
    }
    unlock_buffer_pool((*cm).buffer_pool);
    return i;
}
#[inline]
unsafe extern "C-unwind" fn assign_frame_buffer_p(
    lhs_ptr: *mut *mut RefCntBuffer,
    rhs_ptr: *mut RefCntBuffer,
) {
    let old_ptr: *mut RefCntBuffer = *lhs_ptr;
    if !old_ptr.is_null() {
        if cfg!(debug_assertions) as i32 != 0 && !((*old_ptr).ref_count > 0) {
            crate::platform::ferrisma_assert_fail(
                b"old_ptr->ref_count > 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                    as *const core::ffi::c_char,
                1166 as u32,
                (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                    *b"assign_frame_buffer_p\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*old_ptr).ref_count -= 1;
    }
    *lhs_ptr = rhs_ptr;
    (*rhs_ptr).ref_count += 1;
}
#[inline]
unsafe extern "C-unwind" fn frame_is_intra_only(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).current_frame.frame_type as i32 == KEY_FRAME as i32
        || (*cm).current_frame.frame_type as i32 == INTRA_ONLY_FRAME as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn frame_is_sframe(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).current_frame.frame_type as i32 == S_FRAME as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn get_ref_frame_map_idx(
    cm: *const AV1_COMMON,
    ref_frame: MV_REFERENCE_FRAME,
) -> i32 {
    return if ref_frame as i32 >= LAST_FRAME as i32 && ref_frame as i32 <= EXTREF_FRAME as i32 {
        (*cm).remapped_ref_idx[(ref_frame as i32 - LAST_FRAME as i32) as usize]
    } else {
        INVALID_IDX
    };
}
#[inline]
unsafe extern "C-unwind" fn get_ref_frame_buf(
    cm: *const AV1_COMMON,
    ref_frame: MV_REFERENCE_FRAME,
) -> *mut RefCntBuffer {
    let map_idx: i32 = get_ref_frame_map_idx(cm, ref_frame) as i32;
    return if map_idx != INVALID_IDX {
        (*cm).ref_frame_map[map_idx as usize]
    } else {
        0 as *mut RefCntBuffer
    };
}
#[inline]
unsafe extern "C-unwind" fn get_ref_scale_factors_const(
    cm: *const AV1_COMMON,
    ref_frame: MV_REFERENCE_FRAME,
) -> *const scale_factors {
    let map_idx: i32 = get_ref_frame_map_idx(cm, ref_frame) as i32;
    return if map_idx != INVALID_IDX {
        &*((*cm).ref_scale_factors).as_ptr().offset(map_idx as isize) as *const scale_factors
    } else {
        0 as *const scale_factors
    };
}
#[inline]
unsafe extern "C-unwind" fn get_ref_scale_factors(
    cm: *mut AV1_COMMON,
    ref_frame: MV_REFERENCE_FRAME,
) -> *mut scale_factors {
    let map_idx: i32 = get_ref_frame_map_idx(cm, ref_frame) as i32;
    return if map_idx != INVALID_IDX {
        &raw mut *((*cm).ref_scale_factors)
            .as_mut_ptr()
            .offset(map_idx as isize) as *mut scale_factors
    } else {
        0 as *mut scale_factors
    };
}
#[inline]
unsafe extern "C-unwind" fn get_primary_ref_frame_buf(cm: *const AV1_COMMON) -> *mut RefCntBuffer {
    let primary_ref_frame: i32 = (*cm).features.primary_ref_frame;
    if primary_ref_frame == PRIMARY_REF_NONE {
        return 0 as *mut RefCntBuffer;
    }
    let map_idx: i32 =
        get_ref_frame_map_idx(cm, (primary_ref_frame + 1) as MV_REFERENCE_FRAME) as i32;
    return if map_idx != INVALID_IDX {
        (*cm).ref_frame_map[map_idx as usize]
    } else {
        0 as *mut RefCntBuffer
    };
}
#[inline]
unsafe extern "C-unwind" fn frame_might_allow_ref_frame_mvs(cm: *const AV1_COMMON) -> i32 {
    return (!(*cm).features.error_resilient_mode
        && (*(*cm).seq_params).order_hint_info.enable_ref_frame_mvs != 0
        && (*(*cm).seq_params).order_hint_info.enable_order_hint != 0
        && frame_is_intra_only(cm) == 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn frame_might_allow_warped_motion(cm: *const AV1_COMMON) -> i32 {
    return (!(*cm).features.error_resilient_mode
        && frame_is_intra_only(cm) == 0
        && (*(*cm).seq_params).enable_warped_motion as i32 != 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn ensure_mv_buffer(buf: *mut RefCntBuffer, cm: *mut AV1_COMMON) {
    let buf_rows: i32 = (*buf).mi_rows;
    let buf_cols: i32 = (*buf).mi_cols;
    let mi_params: *const CommonModeInfoParams = &raw mut (*cm).mi_params;
    if ((*buf).mvs).is_null()
        || buf_rows != (*mi_params).mi_rows
        || buf_cols != (*mi_params).mi_cols
    {
        aom_free((*buf).mvs as *mut core::ffi::c_void);
        (*buf).mi_rows = (*mi_params).mi_rows;
        (*buf).mi_cols = (*mi_params).mi_cols;
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                    as *const core::ffi::c_char,
                1250 as u32,
                (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                    *b"ensure_mv_buffer\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*buf).mvs = aom_calloc(
            (((*mi_params).mi_rows + 1 >> 1) * ((*mi_params).mi_cols + 1 >> 1)) as usize,
            ::core::mem::size_of::<MV_REF>() as usize,
        ) as *mut MV_REF;
        if ((*buf).mvs).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate buf->mvs at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                        as *const core::ffi::c_char,
                    1250,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate buf->mvs\0" as *const u8 as *const core::ffi::c_char,
                );
            }
        }
        aom_free((*buf).seg_map as *mut core::ffi::c_void);
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                    as *const core::ffi::c_char,
                1255 as u32,
                (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                    *b"ensure_mv_buffer\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*buf).seg_map = aom_calloc(
            ((*mi_params).mi_rows * (*mi_params).mi_cols) as usize,
            ::core::mem::size_of::<u8>() as usize,
        ) as *mut u8;
        if ((*buf).seg_map).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate buf->seg_map at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                        as *const core::ffi::c_char,
                    1255,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate buf->seg_map\0" as *const u8 as *const core::ffi::c_char,
                );
            }
        }
    }
    let mem_size: i32 = ((*mi_params).mi_rows + MAX_MIB_SIZE >> 1) * ((*mi_params).mi_stride >> 1);
    if ((*cm).tpl_mvs).is_null() || (*cm).tpl_mvs_mem_size < mem_size {
        aom_free((*cm).tpl_mvs as *mut core::ffi::c_void);
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                    as *const core::ffi::c_char,
                1264 as u32,
                (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                    *b"ensure_mv_buffer\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*cm).tpl_mvs = aom_calloc(
            mem_size as usize,
            ::core::mem::size_of::<TPL_MV_REF>() as usize,
        ) as *mut TPL_MV_REF;
        if ((*cm).tpl_mvs).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate cm->tpl_mvs at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                        as *const core::ffi::c_char,
                    1264,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate cm->tpl_mvs\0" as *const u8 as *const core::ffi::c_char,
                );
            }
        }
        (*cm).tpl_mvs_mem_size = mem_size;
    }
}
#[inline]
unsafe extern "C-unwind" fn av1_num_planes(cm: *const AV1_COMMON) -> i32 {
    return if (*(*cm).seq_params).monochrome as i32 != 0 {
        1
    } else {
        MAX_MB_PLANE
    };
}
#[inline]
unsafe extern "C-unwind" fn av1_init_above_context(
    above_contexts: *mut CommonContexts,
    num_planes: i32,
    tile_row: i32,
    xd: *mut MACROBLOCKD,
) {
    let mut i: i32 = 0;
    while i < num_planes {
        (*xd).above_entropy_context[i as usize] =
            *((*above_contexts).entropy[i as usize]).offset(tile_row as isize);
        i += 1;
    }
    (*xd).above_partition_context = *((*above_contexts).partition).offset(tile_row as isize);
    (*xd).above_txfm_context = *((*above_contexts).txfm).offset(tile_row as isize);
}
#[inline]
unsafe extern "C-unwind" fn av1_init_macroblockd(cm: *mut AV1_COMMON, xd: *mut MACROBLOCKD) {
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let quant_params: *const CommonQuantParams = &raw mut (*cm).quant_params;
    let mut i: i32 = 0;
    while i < num_planes {
        if (*xd).plane[i as usize].plane_type as i32 == PLANE_TYPE_Y as i32 {
            memcpy(
                ((*xd).plane[i as usize].seg_dequant_QTX).as_mut_ptr() as *mut core::ffi::c_void,
                ((*quant_params).y_dequant_QTX).as_ptr() as *const core::ffi::c_void,
                ::core::mem::size_of::<[[i16; 2]; 8]>() as usize,
            );
            memcpy(
                ((*xd).plane[i as usize].seg_iqmatrix).as_mut_ptr() as *mut core::ffi::c_void,
                ((*quant_params).y_iqmatrix).as_ptr() as *const core::ffi::c_void,
                ::core::mem::size_of::<[[*const qm_val_t; 19]; 8]>() as usize,
            );
        } else if i == AOM_PLANE_U {
            memcpy(
                ((*xd).plane[i as usize].seg_dequant_QTX).as_mut_ptr() as *mut core::ffi::c_void,
                ((*quant_params).u_dequant_QTX).as_ptr() as *const core::ffi::c_void,
                ::core::mem::size_of::<[[i16; 2]; 8]>() as usize,
            );
            memcpy(
                ((*xd).plane[i as usize].seg_iqmatrix).as_mut_ptr() as *mut core::ffi::c_void,
                ((*quant_params).u_iqmatrix).as_ptr() as *const core::ffi::c_void,
                ::core::mem::size_of::<[[*const qm_val_t; 19]; 8]>() as usize,
            );
        } else {
            memcpy(
                ((*xd).plane[i as usize].seg_dequant_QTX).as_mut_ptr() as *mut core::ffi::c_void,
                ((*quant_params).v_dequant_QTX).as_ptr() as *const core::ffi::c_void,
                ::core::mem::size_of::<[[i16; 2]; 8]>() as usize,
            );
            memcpy(
                ((*xd).plane[i as usize].seg_iqmatrix).as_mut_ptr() as *mut core::ffi::c_void,
                ((*quant_params).v_iqmatrix).as_ptr() as *const core::ffi::c_void,
                ::core::mem::size_of::<[[*const qm_val_t; 19]; 8]>() as usize,
            );
        }
        i += 1;
    }
    (*xd).mi_stride = (*cm).mi_params.mi_stride;
    (*xd).error_info = (*cm).error;
    cfl_init(&raw mut (*xd).cfl, (*cm).seq_params);
}
#[inline]
unsafe extern "C-unwind" fn set_entropy_context(
    xd: *mut MACROBLOCKD,
    mi_row: i32,
    mi_col: i32,
    num_planes: i32,
) {
    let mut i: i32 = 0;
    let mut row_offset: i32 = mi_row;
    let mut col_offset: i32 = mi_col;
    i = 0;
    while i < num_planes {
        let pd: *mut macroblockd_plane =
            &raw mut *((*xd).plane).as_mut_ptr().offset(i as isize) as *mut macroblockd_plane;
        let bsize: BLOCK_SIZE = (**((*xd).mi).offset(0)).bsize;
        if (*pd).subsampling_y != 0 && mi_row & 0x1 != 0 && mi_size_high[bsize as usize] as i32 == 1
        {
            row_offset = mi_row - 1;
        }
        if (*pd).subsampling_x != 0 && mi_col & 0x1 != 0 && mi_size_wide[bsize as usize] as i32 == 1
        {
            col_offset = mi_col - 1;
        }
        let above_idx: i32 = col_offset;
        let left_idx: i32 = row_offset & MAX_MIB_MASK;
        (*pd).above_entropy_context = &raw mut *(*((*xd).above_entropy_context)
            .as_mut_ptr()
            .offset(i as isize))
        .offset((above_idx >> (*pd).subsampling_x) as isize)
            as *mut ENTROPY_CONTEXT;
        (*pd).left_entropy_context =
            &raw mut *(*((*xd).left_entropy_context).as_mut_ptr().offset(i as isize))
                .as_mut_ptr()
                .offset((left_idx >> (*pd).subsampling_y) as isize)
                as *mut ENTROPY_CONTEXT;
        i += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn set_plane_n4(xd: *mut MACROBLOCKD, bw: i32, bh: i32, num_planes: i32) {
    let mut i: i32 = 0;
    i = 0;
    while i < num_planes {
        (*xd).plane[i as usize].width =
            (bw * MI_SIZE >> (*xd).plane[i as usize].subsampling_x) as u8;
        (*xd).plane[i as usize].height =
            (bh * MI_SIZE >> (*xd).plane[i as usize].subsampling_y) as u8;
        (*xd).plane[i as usize].width = (if (*xd).plane[i as usize].width as i32 > 4 {
            (*xd).plane[i as usize].width as i32
        } else {
            4
        }) as u8;
        (*xd).plane[i as usize].height = (if (*xd).plane[i as usize].height as i32 > 4 {
            (*xd).plane[i as usize].height as i32
        } else {
            4
        }) as u8;
        i += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn set_mi_row_col(
    xd: *mut MACROBLOCKD,
    tile: *const TileInfo,
    mi_row: i32,
    bh: i32,
    mi_col: i32,
    bw: i32,
    mi_rows: i32,
    mi_cols: i32,
) {
    (*xd).mb_to_top_edge = -(mi_row * (1 << 2) * 8);
    (*xd).mb_to_bottom_edge = (mi_rows - bh - mi_row) * (1 << 2) * 8;
    (*xd).mb_to_left_edge = -(mi_col * (1 << 2) * 8);
    (*xd).mb_to_right_edge = (mi_cols - bw - mi_col) * (1 << 2) * 8;
    (*xd).mi_row = mi_row;
    (*xd).mi_col = mi_col;
    (*xd).up_available = mi_row > (*tile).mi_row_start;
    let ss_x: i32 = (*xd).plane[1].subsampling_x;
    let ss_y: i32 = (*xd).plane[1].subsampling_y;
    (*xd).left_available = mi_col > (*tile).mi_col_start;
    (*xd).chroma_up_available = (*xd).up_available;
    (*xd).chroma_left_available = (*xd).left_available;
    if ss_x != 0 && bw < mi_size_wide[BLOCK_8X8 as i32 as usize] as i32 {
        (*xd).chroma_left_available = mi_col - 1 > (*tile).mi_col_start;
    }
    if ss_y != 0 && bh < mi_size_high[BLOCK_8X8 as i32 as usize] as i32 {
        (*xd).chroma_up_available = mi_row - 1 > (*tile).mi_row_start;
    }
    if (*xd).up_available {
        (*xd).above_mbmi = *((*xd).mi).offset(-(*xd).mi_stride as isize);
    } else {
        (*xd).above_mbmi = 0 as *mut MB_MODE_INFO;
    }
    if (*xd).left_available {
        (*xd).left_mbmi = *((*xd).mi).offset(-1 as isize);
    } else {
        (*xd).left_mbmi = 0 as *mut MB_MODE_INFO;
    }
    let chroma_ref: i32 = ((mi_row & 0x1 != 0 || bh & 0x1 == 0 || ss_y == 0)
        && (mi_col & 0x1 != 0 || bw & 0x1 == 0 || ss_x == 0)) as i32;
    (*xd).is_chroma_ref = chroma_ref != 0;
    if chroma_ref != 0 {
        let base_mi: *mut *mut MB_MODE_INFO = &raw mut *((*xd).mi)
            .offset((-(mi_row & ss_y) * (*xd).mi_stride - (mi_col & ss_x)) as isize)
            as *mut *mut MB_MODE_INFO;
        let chroma_above_mi: *mut MB_MODE_INFO = if (*xd).chroma_up_available as i32 != 0 {
            *base_mi.offset((-(*xd).mi_stride + ss_x) as isize)
        } else {
            0 as *mut MB_MODE_INFO
        };
        (*xd).chroma_above_mbmi = chroma_above_mi;
        let chroma_left_mi: *mut MB_MODE_INFO = if (*xd).chroma_left_available as i32 != 0 {
            *base_mi.offset((ss_y * (*xd).mi_stride - 1) as isize)
        } else {
            0 as *mut MB_MODE_INFO
        };
        (*xd).chroma_left_mbmi = chroma_left_mi;
    }
    (*xd).height = bh as u8;
    (*xd).width = bw as u8;
    (*xd).is_last_vertical_rect = 0 != 0;
    if ((*xd).width as i32) < (*xd).height as i32 {
        if mi_col + (*xd).width as i32 & (*xd).height as i32 - 1 == 0 {
            (*xd).is_last_vertical_rect = 1 != 0;
        }
    }
    (*xd).is_first_horizontal_rect = 0 != 0;
    if (*xd).width as i32 > (*xd).height as i32 {
        if mi_row & (*xd).width as i32 - 1 == 0 {
            (*xd).is_first_horizontal_rect = 1 != 0;
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn update_partition_context(
    xd: *mut MACROBLOCKD,
    mi_row: i32,
    mi_col: i32,
    subsize: BLOCK_SIZE,
    bsize: BLOCK_SIZE,
) {
    let above_ctx: *mut PARTITION_CONTEXT = ((*xd).above_partition_context).offset(mi_col as isize);
    let left_ctx: *mut PARTITION_CONTEXT = ((*xd).left_partition_context)
        .as_mut_ptr()
        .offset((mi_row & MAX_MIB_MASK) as isize);
    let bw: i32 = mi_size_wide[bsize as usize] as i32;
    let bh: i32 = mi_size_high[bsize as usize] as i32;
    memset(
        above_ctx as *mut core::ffi::c_void,
        partition_context_lookup[subsize as usize].above as i32,
        bw as usize,
    );
    memset(
        left_ctx as *mut core::ffi::c_void,
        partition_context_lookup[subsize as usize].left as i32,
        bh as usize,
    );
}
#[inline]
unsafe extern "C-unwind" fn cdf_element_prob(
    cdf: *const aom_cdf_prob,
    element: usize,
) -> aom_cdf_prob {
    if cfg!(debug_assertions) as i32 != 0 && cdf.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"cdf != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8 as *const core::ffi::c_char,
            1468 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"cdf_element_prob\0"))
                .as_ptr(),
        );
    } else {
    };
    return ((if element > 0 as usize {
        *cdf.offset(element.wrapping_sub(1 as usize) as isize) as i32
    } else {
        CDF_PROB_TOP
    }) - *cdf.offset(element as isize) as i32) as aom_cdf_prob;
}
#[inline]
unsafe extern "C-unwind" fn partition_gather_horz_alike(
    out: *mut aom_cdf_prob,
    in_0: *const aom_cdf_prob,
    bsize: BLOCK_SIZE,
) {
    *out.offset(0) = CDF_PROB_TOP as aom_cdf_prob;
    let fresh4 = &raw mut *out.offset(0);
    *fresh4 = (*fresh4 as i32 - cdf_element_prob(in_0, PARTITION_HORZ as i32 as usize) as i32)
        as aom_cdf_prob;
    let fresh5 = &raw mut *out.offset(0);
    *fresh5 = (*fresh5 as i32 - cdf_element_prob(in_0, PARTITION_SPLIT as i32 as usize) as i32)
        as aom_cdf_prob;
    let fresh6 = &raw mut *out.offset(0);
    *fresh6 = (*fresh6 as i32 - cdf_element_prob(in_0, PARTITION_HORZ_A as i32 as usize) as i32)
        as aom_cdf_prob;
    let fresh7 = &raw mut *out.offset(0);
    *fresh7 = (*fresh7 as i32 - cdf_element_prob(in_0, PARTITION_HORZ_B as i32 as usize) as i32)
        as aom_cdf_prob;
    let fresh8 = &raw mut *out.offset(0);
    *fresh8 = (*fresh8 as i32 - cdf_element_prob(in_0, PARTITION_VERT_A as i32 as usize) as i32)
        as aom_cdf_prob;
    if bsize as i32 != BLOCK_128X128 as i32 {
        let fresh9 = &raw mut *out.offset(0);
        *fresh9 = (*fresh9 as i32 - cdf_element_prob(in_0, PARTITION_HORZ_4 as i32 as usize) as i32)
            as aom_cdf_prob;
    }
    *out.offset(0) = (CDF_PROB_TOP - *out.offset(0) as i32) as aom_cdf_prob;
    *out.offset(1) = (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob;
}
#[inline]
unsafe extern "C-unwind" fn partition_gather_vert_alike(
    out: *mut aom_cdf_prob,
    in_0: *const aom_cdf_prob,
    bsize: BLOCK_SIZE,
) {
    *out.offset(0) = CDF_PROB_TOP as aom_cdf_prob;
    let fresh10 = &raw mut *out.offset(0);
    *fresh10 = (*fresh10 as i32 - cdf_element_prob(in_0, PARTITION_VERT as i32 as usize) as i32)
        as aom_cdf_prob;
    let fresh11 = &raw mut *out.offset(0);
    *fresh11 = (*fresh11 as i32 - cdf_element_prob(in_0, PARTITION_SPLIT as i32 as usize) as i32)
        as aom_cdf_prob;
    let fresh12 = &raw mut *out.offset(0);
    *fresh12 = (*fresh12 as i32 - cdf_element_prob(in_0, PARTITION_HORZ_A as i32 as usize) as i32)
        as aom_cdf_prob;
    let fresh13 = &raw mut *out.offset(0);
    *fresh13 = (*fresh13 as i32 - cdf_element_prob(in_0, PARTITION_VERT_A as i32 as usize) as i32)
        as aom_cdf_prob;
    let fresh14 = &raw mut *out.offset(0);
    *fresh14 = (*fresh14 as i32 - cdf_element_prob(in_0, PARTITION_VERT_B as i32 as usize) as i32)
        as aom_cdf_prob;
    if bsize as i32 != BLOCK_128X128 as i32 {
        let fresh15 = &raw mut *out.offset(0);
        *fresh15 = (*fresh15 as i32
            - cdf_element_prob(in_0, PARTITION_VERT_4 as i32 as usize) as i32)
            as aom_cdf_prob;
    }
    *out.offset(0) = (CDF_PROB_TOP - *out.offset(0) as i32) as aom_cdf_prob;
    *out.offset(1) = (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob;
}
#[inline]
unsafe extern "C-unwind" fn update_ext_partition_context(
    xd: *mut MACROBLOCKD,
    mi_row: i32,
    mi_col: i32,
    subsize: BLOCK_SIZE,
    bsize: BLOCK_SIZE,
    partition: PARTITION_TYPE,
) {
    if bsize as i32 >= BLOCK_8X8 as i32 {
        let hbs: i32 = mi_size_wide[bsize as usize] as i32 / 2;
        let bsize2: BLOCK_SIZE =
            get_partition_subsize(bsize, PARTITION_SPLIT as i32 as PARTITION_TYPE);
        let current_block_11: u64;
        match partition as i32 {
            3 => {
                if bsize as i32 != BLOCK_8X8 as i32 {
                    current_block_11 = 0;
                } else {
                    current_block_11 = 1;
                }
            }
            0 | 1 | 2 | 8 | 9 => {
                current_block_11 = 1;
            }
            4 => {
                update_partition_context(xd, mi_row, mi_col, bsize2, subsize);
                update_partition_context(xd, mi_row + hbs, mi_col, subsize, subsize);
                current_block_11 = 0;
            }
            5 => {
                update_partition_context(xd, mi_row, mi_col, subsize, subsize);
                update_partition_context(xd, mi_row + hbs, mi_col, bsize2, subsize);
                current_block_11 = 0;
            }
            6 => {
                update_partition_context(xd, mi_row, mi_col, bsize2, subsize);
                update_partition_context(xd, mi_row, mi_col + hbs, subsize, subsize);
                current_block_11 = 0;
            }
            7 => {
                update_partition_context(xd, mi_row, mi_col, subsize, subsize);
                update_partition_context(xd, mi_row, mi_col + hbs, bsize2, subsize);
                current_block_11 = 0;
            }
            _ => {
                if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                    crate::platform::ferrisma_assert_fail(
                        b"0 && \"Invalid partition type\"\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                            as *const core::ffi::c_char,
                        1536 as u32,
                        (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                            *b"update_ext_partition_context\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                current_block_11 = 0;
            }
        }
        match current_block_11 {
            1 => {
                update_partition_context(xd, mi_row, mi_col, subsize, bsize);
            }
            _ => {}
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn partition_plane_context(
    xd: *const MACROBLOCKD,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
) -> i32 {
    let above_ctx: *const PARTITION_CONTEXT =
        ((*xd).above_partition_context).offset(mi_col as isize);
    let left_ctx: *const PARTITION_CONTEXT = ((*xd).left_partition_context)
        .as_ptr()
        .offset((mi_row & MAX_MIB_MASK) as isize);
    let bsl: i32 = mi_size_wide_log2[bsize as usize] as i32
        - mi_size_wide_log2[BLOCK_8X8 as i32 as usize] as i32;
    let above: i32 = *above_ctx as i32 >> bsl & 1;
    let left: i32 = *left_ctx as i32 >> bsl & 1;
    if cfg!(debug_assertions) as i32 != 0
        && !(mi_size_wide_log2[bsize as usize] as i32 == mi_size_high_log2[bsize as usize] as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"mi_size_wide_log2[bsize] == mi_size_high_log2[bsize]\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8 as *const core::ffi::c_char,
            1550 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"partition_plane_context\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(bsl >= 0) {
        crate::platform::ferrisma_assert_fail(
            b"bsl >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8 as *const core::ffi::c_char,
            1551 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"partition_plane_context\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return left * 2 + above + bsl * PARTITION_PLOFFSET;
}
#[inline]
extern "C-unwind" fn partition_cdf_length(bsize: BLOCK_SIZE) -> i32 {
    if bsize as i32 <= BLOCK_8X8 as i32 {
        return PARTITION_TYPES as i32;
    } else if bsize as i32 == BLOCK_128X128 as i32 {
        return EXT_PARTITION_TYPES as i32 - 2;
    } else {
        return EXT_PARTITION_TYPES as i32;
    };
}
#[inline]
unsafe extern "C-unwind" fn max_block_wide(
    xd: *const MACROBLOCKD,
    bsize: BLOCK_SIZE,
    plane: i32,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8 as *const core::ffi::c_char,
            1569 as u32,
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"max_block_wide\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut max_blocks_wide: i32 = block_size_wide[bsize as usize] as i32;
    if (*xd).mb_to_right_edge < 0 {
        let pd: *const macroblockd_plane =
            &*((*xd).plane).as_ptr().offset(plane as isize) as *const macroblockd_plane;
        max_blocks_wide += (*xd).mb_to_right_edge >> 3 + (*pd).subsampling_x;
    }
    return max_blocks_wide >> MI_SIZE_LOG2;
}
#[inline]
unsafe extern "C-unwind" fn max_block_high(
    xd: *const MACROBLOCKD,
    bsize: BLOCK_SIZE,
    plane: i32,
) -> i32 {
    let mut max_blocks_high: i32 = block_size_high[bsize as usize] as i32;
    if (*xd).mb_to_bottom_edge < 0 {
        let pd: *const macroblockd_plane =
            &*((*xd).plane).as_ptr().offset(plane as isize) as *const macroblockd_plane;
        max_blocks_high += (*xd).mb_to_bottom_edge >> 3 + (*pd).subsampling_y;
    }
    return max_blocks_high >> MI_SIZE_LOG2;
}
#[inline]
unsafe extern "C-unwind" fn av1_zero_above_context(
    cm: *mut AV1_COMMON,
    xd: *const MACROBLOCKD,
    mi_col_start: i32,
    mi_col_end: i32,
    tile_row: i32,
) {
    let seq_params: *const SequenceHeader = (*cm).seq_params;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let width: i32 = mi_col_end - mi_col_start;
    let aligned_width: i32 = width + ((1 << (*seq_params).mib_size_log2) - 1)
        & !((1 << (*seq_params).mib_size_log2) - 1);
    let offset_y: i32 = mi_col_start;
    let width_y: i32 = aligned_width;
    let offset_uv: i32 = offset_y >> (*seq_params).subsampling_x;
    let width_uv: i32 = width_y >> (*seq_params).subsampling_x;
    let above_contexts: *mut CommonContexts = &raw mut (*cm).above_contexts;
    memset(
        (*((*above_contexts).entropy[0]).offset(tile_row as isize)).offset(offset_y as isize)
            as *mut core::ffi::c_void,
        0,
        (width_y as usize).wrapping_mul(::core::mem::size_of::<ENTROPY_CONTEXT>() as usize),
    );
    if num_planes > 1 {
        if !(*((*above_contexts).entropy[1]).offset(tile_row as isize)).is_null()
            && !(*((*above_contexts).entropy[2]).offset(tile_row as isize)).is_null()
        {
            memset(
                (*((*above_contexts).entropy[1]).offset(tile_row as isize))
                    .offset(offset_uv as isize) as *mut core::ffi::c_void,
                0,
                (width_uv as usize)
                    .wrapping_mul(::core::mem::size_of::<ENTROPY_CONTEXT>() as usize),
            );
            memset(
                (*((*above_contexts).entropy[2]).offset(tile_row as isize))
                    .offset(offset_uv as isize) as *mut core::ffi::c_void,
                0,
                (width_uv as usize)
                    .wrapping_mul(::core::mem::size_of::<ENTROPY_CONTEXT>() as usize),
            );
        } else {
            aom_internal_error(
                (*xd).error_info,
                AOM_CODEC_CORRUPT_FRAME,
                b"Invalid value of planes\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    memset(
        (*((*above_contexts).partition).offset(tile_row as isize)).offset(mi_col_start as isize)
            as *mut core::ffi::c_void,
        0,
        (aligned_width as usize).wrapping_mul(::core::mem::size_of::<PARTITION_CONTEXT>() as usize),
    );
    memset(
        (*((*above_contexts).txfm).offset(tile_row as isize)).offset(mi_col_start as isize)
            as *mut core::ffi::c_void,
        tx_size_wide[TX_SIZES_LARGEST as i32 as usize],
        (aligned_width as usize).wrapping_mul(::core::mem::size_of::<TXFM_CONTEXT>() as usize),
    );
}
#[inline]
unsafe extern "C-unwind" fn av1_zero_left_context(xd: *mut MACROBLOCKD) {
    memset(
        &raw mut (*xd).left_entropy_context as *mut [[ENTROPY_CONTEXT; 32]; 3]
            as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[[ENTROPY_CONTEXT; 32]; 3]>() as usize,
    );
    memset(
        &raw mut (*xd).left_partition_context as *mut [PARTITION_CONTEXT; 32]
            as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[PARTITION_CONTEXT; 32]>() as usize,
    );
    memset(
        ((*xd).left_txfm_context_buffer).as_mut_ptr() as *mut core::ffi::c_void,
        tx_size_high[TX_SIZES_LARGEST as i32 as usize],
        ::core::mem::size_of::<[TXFM_CONTEXT; 32]>() as usize,
    );
}
#[inline]
unsafe extern "C-unwind" fn set_txfm_ctx(txfm_ctx: *mut TXFM_CONTEXT, txs: u8, len: i32) {
    let mut i: i32 = 0;
    i = 0;
    while i < len {
        *txfm_ctx.offset(i as isize) = txs as TXFM_CONTEXT;
        i += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn set_txfm_ctxs(
    tx_size: TX_SIZE,
    n4_w: i32,
    n4_h: i32,
    skip: i32,
    xd: *const MACROBLOCKD,
) {
    let mut bw: u8 = tx_size_wide[tx_size as usize] as u8;
    let mut bh: u8 = tx_size_high[tx_size as usize] as u8;
    if skip != 0 {
        bw = (n4_w * MI_SIZE) as u8;
        bh = (n4_h * MI_SIZE) as u8;
    }
    set_txfm_ctx((*xd).above_txfm_context, bw, n4_w);
    set_txfm_ctx((*xd).left_txfm_context, bh, n4_h);
}
#[inline]
unsafe extern "C-unwind" fn get_mi_grid_idx(
    mi_params: *const CommonModeInfoParams,
    mi_row: i32,
    mi_col: i32,
) -> i32 {
    return mi_row * (*mi_params).mi_stride + mi_col;
}
#[inline]
unsafe extern "C-unwind" fn get_alloc_mi_idx(
    mi_params: *const CommonModeInfoParams,
    mi_row: i32,
    mi_col: i32,
) -> i32 {
    let mi_alloc_size_1d: i32 = mi_size_wide[(*mi_params).mi_alloc_bsize as usize] as i32;
    let mi_alloc_row: i32 = mi_row / mi_alloc_size_1d;
    let mi_alloc_col: i32 = mi_col / mi_alloc_size_1d;
    return mi_alloc_row * (*mi_params).mi_alloc_stride + mi_alloc_col;
}
#[inline]
unsafe extern "C-unwind" fn set_mi_offsets(
    mi_params: *const CommonModeInfoParams,
    xd: *mut MACROBLOCKD,
    mi_row: i32,
    mi_col: i32,
) {
    let mi_grid_idx: i32 = get_mi_grid_idx(mi_params, mi_row, mi_col) as i32;
    let mi_alloc_idx: i32 = get_alloc_mi_idx(mi_params, mi_row, mi_col) as i32;
    let fresh16 = &raw mut *((*mi_params).mi_grid_base).offset(mi_grid_idx as isize);
    *fresh16 = &raw mut *((*mi_params).mi_alloc).offset(mi_alloc_idx as isize) as *mut MB_MODE_INFO;
    (*xd).mi = ((*mi_params).mi_grid_base).offset(mi_grid_idx as isize);
    (*xd).tx_type_map = ((*mi_params).tx_type_map).offset(mi_grid_idx as isize) as *mut u8;
    (*xd).tx_type_map_stride = (*mi_params).mi_stride;
}
#[inline]
unsafe extern "C-unwind" fn txfm_partition_update(
    above_ctx: *mut TXFM_CONTEXT,
    left_ctx: *mut TXFM_CONTEXT,
    tx_size: TX_SIZE,
    txb_size: TX_SIZE,
) {
    let bsize: BLOCK_SIZE = txsize_to_bsize[txb_size as usize];
    let bh: i32 = mi_size_high[bsize as usize] as i32;
    let bw: i32 = mi_size_wide[bsize as usize] as i32;
    let txw: u8 = tx_size_wide[tx_size as usize] as u8;
    let txh: u8 = tx_size_high[tx_size as usize] as u8;
    let mut i: i32 = 0;
    i = 0;
    while i < bh {
        *left_ctx.offset(i as isize) = txh as TXFM_CONTEXT;
        i += 1;
    }
    i = 0;
    while i < bw {
        *above_ctx.offset(i as isize) = txw as TXFM_CONTEXT;
        i += 1;
    }
}
#[inline]
extern "C-unwind" fn get_sqr_tx_size(tx_dim: i32) -> TX_SIZE {
    match tx_dim {
        128 | 64 => return TX_64X64 as i32 as TX_SIZE,
        32 => return TX_32X32 as i32 as TX_SIZE,
        16 => return TX_16X16 as i32 as TX_SIZE,
        8 => return TX_8X8 as i32 as TX_SIZE,
        _ => return TX_4X4 as i32 as TX_SIZE,
    };
}
#[inline]
unsafe extern "C-unwind" fn txfm_partition_context(
    above_ctx: *const TXFM_CONTEXT,
    left_ctx: *const TXFM_CONTEXT,
    bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
) -> i32 {
    let txw: u8 = tx_size_wide[tx_size as usize] as u8;
    let txh: u8 = tx_size_high[tx_size as usize] as u8;
    let above: i32 = ((*above_ctx as i32) < txw as i32) as i32;
    let left: i32 = ((*left_ctx as i32) < txh as i32) as i32;
    let mut category: i32 = (TX_SIZES as i32 - TX_8X8 as i32) * 6 - 3;
    if tx_size as i32 <= TX_4X4 as i32 {
        return 0;
    }
    let max_tx_size: TX_SIZE = get_sqr_tx_size(
        if block_size_wide[bsize as usize] as i32 > block_size_high[bsize as usize] as i32 {
            block_size_wide[bsize as usize] as i32
        } else {
            block_size_high[bsize as usize] as i32
        },
    );
    if max_tx_size as i32 >= TX_8X8 as i32 {
        category = (txsize_sqr_up_map[tx_size as usize] as i32 != max_tx_size as i32
            && max_tx_size as i32 > TX_8X8 as i32) as i32
            + (TX_SIZES as i32 - 1 - max_tx_size as i32) * 2;
    }
    if cfg!(debug_assertions) as i32 != 0
        && !(category != (TX_SIZES as i32 - TX_8X8 as i32) * 6 - 3)
    {
        crate::platform::ferrisma_assert_fail(
            b"category != TXFM_PARTITION_CONTEXTS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8 as *const core::ffi::c_char,
            1769 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"txfm_partition_context\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return category * 3 + above + left;
}
#[inline]
unsafe extern "C-unwind" fn get_partition(
    cm: *const AV1_COMMON,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
) -> PARTITION_TYPE {
    let mi_params: *const CommonModeInfoParams = &(*cm).mi_params;
    if mi_row >= (*mi_params).mi_rows || mi_col >= (*mi_params).mi_cols {
        return PARTITION_INVALID as i32 as PARTITION_TYPE;
    }
    let offset: i32 = mi_row * (*mi_params).mi_stride + mi_col;
    let mi: *mut *mut MB_MODE_INFO = ((*mi_params).mi_grid_base).offset(offset as isize);
    let subsize: BLOCK_SIZE = (**mi.offset(0)).bsize;
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8 as *const core::ffi::c_char,
            1786 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"get_partition\0"))
                .as_ptr(),
        );
    } else {
    };
    if subsize as i32 == bsize as i32 {
        return PARTITION_NONE as i32 as PARTITION_TYPE;
    }
    let bhigh: i32 = mi_size_high[bsize as usize] as i32;
    let bwide: i32 = mi_size_wide[bsize as usize] as i32;
    let sshigh: i32 = mi_size_high[subsize as usize] as i32;
    let sswide: i32 = mi_size_wide[subsize as usize] as i32;
    if bsize as i32 > BLOCK_8X8 as i32
        && (mi_row + bwide / 2) < (*mi_params).mi_rows
        && (mi_col + bhigh / 2) < (*mi_params).mi_cols
    {
        let mbmi_right: *const MB_MODE_INFO = *mi.offset((bwide / 2) as isize);
        let mbmi_below: *const MB_MODE_INFO =
            *mi.offset((bhigh / 2 * (*mi_params).mi_stride) as isize);
        if sswide == bwide {
            if sshigh * 4 == bhigh {
                return PARTITION_HORZ_4 as i32 as PARTITION_TYPE;
            }
            if cfg!(debug_assertions) as i32 != 0 && !(sshigh * 2 == bhigh) {
                crate::platform::ferrisma_assert_fail(
                    b"sshigh * 2 == bhigh\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                        as *const core::ffi::c_char,
                    1807 as u32,
                    (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(
                        *b"get_partition\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if (*mbmi_below).bsize as i32 == subsize as i32 {
                return PARTITION_HORZ as i32 as PARTITION_TYPE;
            } else {
                return PARTITION_HORZ_B as i32 as PARTITION_TYPE;
            }
        } else if sshigh == bhigh {
            if sswide * 4 == bwide {
                return PARTITION_VERT_4 as i32 as PARTITION_TYPE;
            }
            if cfg!(debug_assertions) as i32 != 0 && !(sswide * 2 == bwide) {
                crate::platform::ferrisma_assert_fail(
                    b"sswide * 2 == bwide\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                        as *const core::ffi::c_char,
                    1818 as u32,
                    (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(
                        *b"get_partition\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if (*mbmi_right).bsize as i32 == subsize as i32 {
                return PARTITION_VERT as i32 as PARTITION_TYPE;
            } else {
                return PARTITION_VERT_B as i32 as PARTITION_TYPE;
            }
        } else {
            if sswide * 2 != bwide || sshigh * 2 != bhigh {
                return PARTITION_SPLIT as i32 as PARTITION_TYPE;
            }
            if mi_size_wide[(*mbmi_below).bsize as usize] as i32 == bwide {
                return PARTITION_HORZ_A as i32 as PARTITION_TYPE;
            }
            if mi_size_high[(*mbmi_right).bsize as usize] as i32 == bhigh {
                return PARTITION_VERT_A as i32 as PARTITION_TYPE;
            }
            return PARTITION_SPLIT as i32 as PARTITION_TYPE;
        }
    }
    let vert_split: i32 = (sswide < bwide) as i32;
    let horz_split: i32 = (sshigh < bhigh) as i32;
    let split_idx: i32 = vert_split << 1 | horz_split;
    if cfg!(debug_assertions) as i32 != 0 && !(split_idx != 0) {
        crate::platform::ferrisma_assert_fail(
            b"split_idx != 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8 as *const core::ffi::c_char,
            1843 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"get_partition\0"))
                .as_ptr(),
        );
    } else {
    };
    static base_partitions: [PARTITION_TYPE; 4] = [
        PARTITION_INVALID as i32 as PARTITION_TYPE,
        PARTITION_HORZ as i32 as PARTITION_TYPE,
        PARTITION_VERT as i32 as PARTITION_TYPE,
        PARTITION_SPLIT as i32 as PARTITION_TYPE,
    ];
    return base_partitions[split_idx as usize];
}
#[inline]
unsafe extern "C-unwind" fn set_sb_size(seq_params: *mut SequenceHeader, sb_size: BLOCK_SIZE) {
    (*seq_params).sb_size = sb_size;
    (*seq_params).mib_size = mi_size_wide[(*seq_params).sb_size as usize] as i32;
    (*seq_params).mib_size_log2 = mi_size_wide_log2[(*seq_params).sb_size as usize] as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_coded_lossless(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
) -> i32 {
    let mut coded_lossless: i32 = 1;
    if (*cm).seg.enabled != 0 {
        let mut i: i32 = 0;
        while i < MAX_SEGMENTS {
            if (*xd).lossless[i as usize] == 0 {
                coded_lossless = 0;
                break;
            } else {
                i += 1;
            }
        }
    } else {
        coded_lossless = (*xd).lossless[0];
    }
    return coded_lossless;
}
#[inline]
unsafe extern "C-unwind" fn store_cfl_required(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
) -> CFL_ALLOWED_TYPE {
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    if (*(*cm).seq_params).monochrome != 0 {
        return CFL_DISALLOWED as i32 as CFL_ALLOWED_TYPE;
    }
    if !(*xd).is_chroma_ref {
        return CFL_ALLOWED as i32 as CFL_ALLOWED_TYPE;
    }
    return (is_inter_block(mbmi) == 0 && (*mbmi).uv_mode as i32 == UV_CFL_PRED as i32) as i32
        as CFL_ALLOWED_TYPE;
}
#[inline]
unsafe extern "C-unwind" fn foreach_overlappable_nb_above(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    nb_max: i32,
    fun: overlappable_nb_visitor_t,
    fun_ctxt: *mut core::ffi::c_void,
) {
    if !(*xd).up_available {
        return;
    }
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let mut nb_count: i32 = 0;
    let mi_col: i32 = (*xd).mi_col;
    let prev_row_mi: *mut *mut MB_MODE_INFO = ((*xd).mi)
        .offset(-(mi_col as isize))
        .offset(-((1 * (*xd).mi_stride) as isize));
    let end_col: i32 = if (mi_col + (*xd).width as i32) < (*cm).mi_params.mi_cols {
        mi_col + (*xd).width as i32
    } else {
        (*cm).mi_params.mi_cols
    };
    let mut mi_step: u8 = 0;
    let mut above_mi_col: i32 = mi_col;
    while above_mi_col < end_col && nb_count < nb_max {
        let mut above_mi: *mut *mut MB_MODE_INFO = prev_row_mi.offset(above_mi_col as isize);
        mi_step = (if (mi_size_wide[(**above_mi.offset(0)).bsize as usize] as i32)
            < mi_size_wide[BLOCK_64X64 as i32 as usize] as i32
        {
            mi_size_wide[(**above_mi.offset(0)).bsize as usize] as i32
        } else {
            mi_size_wide[BLOCK_64X64 as i32 as usize] as i32
        }) as u8;
        if mi_step as i32 == 1 {
            above_mi_col &= !(1);
            above_mi = prev_row_mi.offset(above_mi_col as isize).offset(1);
            mi_step = 2 as u8;
        }
        if is_neighbor_overlappable(*above_mi) != 0 {
            nb_count += 1;
            fun.expect("non-null function pointer")(
                xd,
                0,
                above_mi_col - mi_col,
                (if ((*xd).width as i32) < mi_step as i32 {
                    (*xd).width as i32
                } else {
                    mi_step as i32
                }) as u8,
                0,
                *above_mi,
                fun_ctxt,
                num_planes,
            );
        }
        above_mi_col += mi_step as i32;
    }
}
#[inline]
unsafe extern "C-unwind" fn foreach_overlappable_nb_left(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    nb_max: i32,
    fun: overlappable_nb_visitor_t,
    fun_ctxt: *mut core::ffi::c_void,
) {
    if !(*xd).left_available {
        return;
    }
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let mut nb_count: i32 = 0;
    let mi_row: i32 = (*xd).mi_row;
    let prev_col_mi: *mut *mut MB_MODE_INFO = ((*xd).mi)
        .offset(-(1 as isize))
        .offset(-((mi_row * (*xd).mi_stride) as isize));
    let end_row: i32 = if (mi_row + (*xd).height as i32) < (*cm).mi_params.mi_rows {
        mi_row + (*xd).height as i32
    } else {
        (*cm).mi_params.mi_rows
    };
    let mut mi_step: u8 = 0;
    let mut left_mi_row: i32 = mi_row;
    while left_mi_row < end_row && nb_count < nb_max {
        let mut left_mi: *mut *mut MB_MODE_INFO =
            prev_col_mi.offset((left_mi_row * (*xd).mi_stride) as isize);
        mi_step = (if (mi_size_high[(**left_mi.offset(0)).bsize as usize] as i32)
            < mi_size_high[BLOCK_64X64 as i32 as usize] as i32
        {
            mi_size_high[(**left_mi.offset(0)).bsize as usize] as i32
        } else {
            mi_size_high[BLOCK_64X64 as i32 as usize] as i32
        }) as u8;
        if mi_step as i32 == 1 {
            left_mi_row &= !(1);
            left_mi = prev_col_mi.offset(((left_mi_row + 1) * (*xd).mi_stride) as isize);
            mi_step = 2 as u8;
        }
        if is_neighbor_overlappable(*left_mi) != 0 {
            nb_count += 1;
            fun.expect("non-null function pointer")(
                xd,
                left_mi_row - mi_row,
                0,
                (if ((*xd).height as i32) < mi_step as i32 {
                    (*xd).height as i32
                } else {
                    mi_step as i32
                }) as u8,
                1,
                *left_mi,
                fun_ctxt,
                num_planes,
            );
        }
        left_mi_row += mi_step as i32;
    }
}
#[inline]
unsafe extern "C-unwind" fn get_tx_size_context(xd: *const MACROBLOCKD) -> i32 {
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    let above_mbmi: *const MB_MODE_INFO = (*xd).above_mbmi;
    let left_mbmi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let max_tx_size: TX_SIZE = max_txsize_rect_lookup[(*mbmi).bsize as usize];
    let max_tx_wide: i32 = tx_size_wide[max_tx_size as usize];
    let max_tx_high: i32 = tx_size_high[max_tx_size as usize];
    let has_above: i32 = (*xd).up_available as i32;
    let has_left: i32 = (*xd).left_available as i32;
    let mut above: i32 = (*((*xd).above_txfm_context).offset(0) as i32 >= max_tx_wide) as i32;
    let mut left: i32 = (*((*xd).left_txfm_context).offset(0) as i32 >= max_tx_high) as i32;
    if has_above != 0 {
        if is_inter_block(above_mbmi) != 0 {
            above = (block_size_wide[(*above_mbmi).bsize as usize] as i32 >= max_tx_wide) as i32;
        }
    }
    if has_left != 0 {
        if is_inter_block(left_mbmi) != 0 {
            left = (block_size_high[(*left_mbmi).bsize as usize] as i32 >= max_tx_high) as i32;
        }
    }
    if has_above != 0 && has_left != 0 {
        return above + left;
    } else if has_above != 0 {
        return above;
    } else if has_left != 0 {
        return left;
    } else {
        return 0;
    };
}
#[inline]
unsafe extern "C-unwind" fn init_interp_filter_params(
    interp_filter_params: *mut *const InterpFilterParams,
    filter: *const InterpFilters,
    block_width: i32,
    block_height: i32,
    is_intrabc: i32,
) {
    if is_intrabc as core::ffi::c_long != 0 {
        let fresh17 = &raw mut *interp_filter_params.offset(0);
        *fresh17 = &raw const av1_intrabc_filter_params;
        let fresh18 = &raw mut *interp_filter_params.offset(1);
        *fresh18 = &raw const av1_intrabc_filter_params;
    } else {
        let fresh19 = &raw mut *interp_filter_params.offset(0);
        *fresh19 = av1_get_interp_filter_params_with_block_size(
            (*filter).x_filter as InterpFilter,
            block_width,
        );
        let fresh20 = &raw mut *interp_filter_params.offset(1);
        *fresh20 = av1_get_interp_filter_params_with_block_size(
            (*filter).y_filter as InterpFilter,
            block_height,
        );
    };
}
#[inline]
unsafe extern "C-unwind" fn init_inter_block_params(
    inter_pred_params: *mut InterPredParams,
    block_width: i32,
    block_height: i32,
    pix_row: i32,
    pix_col: i32,
    subsampling_x: i32,
    subsampling_y: i32,
    bit_depth: i32,
    use_hbd_buf: i32,
    is_intrabc: i32,
) {
    (*inter_pred_params).block_width = block_width;
    (*inter_pred_params).block_height = block_height;
    (*inter_pred_params).pix_row = pix_row;
    (*inter_pred_params).pix_col = pix_col;
    (*inter_pred_params).subsampling_x = subsampling_x;
    (*inter_pred_params).subsampling_y = subsampling_y;
    (*inter_pred_params).bit_depth = bit_depth;
    (*inter_pred_params).use_hbd_buf = use_hbd_buf;
    (*inter_pred_params).is_intrabc = is_intrabc;
    (*inter_pred_params).mode = TRANSLATION_PRED;
    (*inter_pred_params).comp_mode = UNIFORM_SINGLE;
    (*inter_pred_params).top =
        -((AOM_BORDER_IN_PIXELS >> subsampling_y) - AOM_INTERP_EXTEND << SCALE_SUBPEL_BITS);
    (*inter_pred_params).left =
        -((AOM_BORDER_IN_PIXELS >> subsampling_x) - AOM_INTERP_EXTEND << SCALE_SUBPEL_BITS);
}
#[inline]
unsafe extern "C-unwind" fn av1_init_inter_params(
    inter_pred_params: *mut InterPredParams,
    block_width: i32,
    block_height: i32,
    pix_row: i32,
    pix_col: i32,
    subsampling_x: i32,
    subsampling_y: i32,
    bit_depth: i32,
    use_hbd_buf: i32,
    is_intrabc: i32,
    sf: *const scale_factors,
    ref_buf: *const buf_2d,
    mut interp_filters: int_interpfilters,
) {
    init_inter_block_params(
        inter_pred_params,
        block_width,
        block_height,
        pix_row,
        pix_col,
        subsampling_x,
        subsampling_y,
        bit_depth,
        use_hbd_buf,
        is_intrabc,
    );
    init_interp_filter_params(
        ((*inter_pred_params).interp_filter_params).as_mut_ptr(),
        &raw mut interp_filters.as_filters,
        block_width,
        block_height,
        is_intrabc,
    );
    (*inter_pred_params).scale_factors = sf;
    (*inter_pred_params).ref_frame_buf = *ref_buf;
}
#[inline]
unsafe extern "C-unwind" fn av1_init_comp_mode(inter_pred_params: *mut InterPredParams) {
    (*inter_pred_params).comp_mode = UNIFORM_COMP;
}
#[inline]
unsafe extern "C-unwind" fn clamp_mv_to_umv_border_sb(
    xd: *const MACROBLOCKD,
    src_mv: *const MV,
    bw: i32,
    bh: i32,
    ss_x: i32,
    ss_y: i32,
) -> MV {
    let spel_left: i32 = AOM_INTERP_EXTEND + bw << SUBPEL_BITS;
    let spel_right: i32 = spel_left - SUBPEL_SHIFTS;
    let spel_top: i32 = AOM_INTERP_EXTEND + bh << SUBPEL_BITS;
    let spel_bottom: i32 = spel_top - SUBPEL_SHIFTS;
    let mut clamped_mv: MV = {
        let init = mv {
            row: ((*src_mv).row as i32 * (1 << 1 - ss_y)) as i16,
            col: ((*src_mv).col as i32 * (1 << 1 - ss_x)) as i16,
        };
        init
    };
    if cfg!(debug_assertions) as i32 != 0 && !(ss_x <= 1) {
        crate::platform::ferrisma_assert_fail(
            b"ss_x <= 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconinter.h\0" as *const u8 as *const core::ffi::c_char,
            360 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"clamp_mv_to_umv_border_sb\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(ss_y <= 1) {
        crate::platform::ferrisma_assert_fail(
            b"ss_y <= 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconinter.h\0" as *const u8 as *const core::ffi::c_char,
            361 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"clamp_mv_to_umv_border_sb\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mv_limits: SubpelMvLimits = {
        let init = SubpelMvLimits {
            col_min: (*xd).mb_to_left_edge * (1 << 1 - ss_x) - spel_left,
            col_max: (*xd).mb_to_right_edge * (1 << 1 - ss_x) + spel_right,
            row_min: (*xd).mb_to_top_edge * (1 << 1 - ss_y) - spel_top,
            row_max: (*xd).mb_to_bottom_edge * (1 << 1 - ss_y) + spel_bottom,
        };
        init
    };
    clamp_mv(&raw mut clamped_mv, &mv_limits);
    return clamped_mv;
}
#[inline]
unsafe extern "C-unwind" fn av1_allow_intrabc(cm: *const AV1_COMMON) -> i32 {
    return (frame_is_intra_only(cm) != 0
        && (*cm).features.allow_screen_content_tools as i32 != 0
        && (*cm).features.allow_intrabc as i32 != 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_superres_scaled(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).width != (*cm).superres_upscaled_width) as i32;
}
#[inline]
unsafe extern "C-unwind" fn decrease_ref_count(buf: *mut RefCntBuffer, pool: *mut BufferPool) {
    if !buf.is_null() {
        (*buf).ref_count -= 1;
        if cfg!(debug_assertions) as i32 != 0 && !((*buf).ref_count >= 0) {
            crate::platform::ferrisma_assert_fail(
                b"buf->ref_count >= 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/decoder.h\0" as *const u8 as *const core::ffi::c_char,
                473 as u32,
                (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                    *b"decrease_ref_count\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if (*buf).ref_count == 0 && !((*buf).raw_frame_buffer.data).is_null() {
            ((*pool).release_fb_cb).expect("non-null function pointer")(
                (*pool).cb_priv,
                &raw mut (*buf).raw_frame_buffer,
            );
            (*buf).raw_frame_buffer.data = 0 as *mut u8;
            (*buf).raw_frame_buffer.size = 0 as usize;
            (*buf).raw_frame_buffer.priv_0 = core::ptr::null_mut::<core::ffi::c_void>();
        }
    }
}
pub const AOM_MIN_THREADS_PER_TILE: i32 = 1;
pub const AOM_MAX_THREADS_PER_TILE: i32 = 2;
pub const MC_TEMP_BUF_PELS: i32 =
    ((1 << MAX_SB_SIZE_LOG2) * 2 + 4 * 2) * ((1 << MAX_SB_SIZE_LOG2) * 2 + 4 * 2);
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_check_trailing_bits"
)]
pub unsafe extern "C-unwind" fn av1_check_trailing_bits(
    pbi: *mut AV1Decoder,
    rb: *mut aom_read_bit_buffer,
) -> i32 {
    let bits_before_alignment: i32 =
        (8 as u32).wrapping_sub(((*rb).bit_offset).wrapping_rem(8 as u32)) as i32;
    let trailing: i32 = aom_rb_read_literal(rb, bits_before_alignment);
    if trailing != 1 << bits_before_alignment - 1 {
        (*pbi).error.error_code = AOM_CODEC_CORRUPT_FRAME;
        return -1;
    }
    return 0;
}
#[inline]
unsafe extern "C-unwind" fn set_planes_to_neutral_grey(
    seq_params: *const SequenceHeader,
    buf: *const YV12_BUFFER_CONFIG,
    only_chroma: i32,
) {
    if (*seq_params).use_highbitdepth != 0 {
        let val: i32 = 1 << ((*seq_params).bit_depth as u32).wrapping_sub(1 as u32);
        let mut plane: i32 = only_chroma;
        while plane < MAX_MB_PLANE {
            let is_uv: i32 = (plane > 0) as i32;
            let base: *mut u16 =
                (((*buf).c2rust_unnamed_4.buffers[plane as usize] as usize) << 1) as *mut u16;
            if (*buf).c2rust_unnamed_2.crop_heights[is_uv as usize] > 0 {
                aom_memset16(
                    base as *mut core::ffi::c_void,
                    val,
                    (*buf).c2rust_unnamed_1.crop_widths[is_uv as usize] as usize,
                );
                let mut row_idx: i32 = 1;
                while row_idx < (*buf).c2rust_unnamed_2.crop_heights[is_uv as usize] {
                    memcpy(
                        &raw mut *base.offset(
                            (row_idx
                                * *((*buf).c2rust_unnamed_3.strides)
                                    .as_ptr()
                                    .offset(is_uv as isize)) as isize,
                        ) as *mut u16 as *mut core::ffi::c_void,
                        base as *const core::ffi::c_void,
                        (::core::mem::size_of::<u16>() as usize).wrapping_mul(
                            (*buf).c2rust_unnamed_1.crop_widths[is_uv as usize] as usize,
                        ),
                    );
                    row_idx += 1;
                }
            }
            plane += 1;
        }
    } else {
        let mut plane_0: i32 = only_chroma;
        while plane_0 < MAX_MB_PLANE {
            let is_uv_0: i32 = (plane_0 > 0) as i32;
            let mut row_idx_0: i32 = 0;
            while row_idx_0 < (*buf).c2rust_unnamed_2.crop_heights[is_uv_0 as usize] {
                memset(
                    &raw mut *(*((*buf).c2rust_unnamed_4.buffers)
                        .as_ptr()
                        .offset(plane_0 as isize))
                    .offset(
                        (row_idx_0
                            * *((*buf).c2rust_unnamed_3.strides)
                                .as_ptr()
                                .offset(is_uv_0 as isize)) as isize,
                    ) as *mut u8 as *mut core::ffi::c_void,
                    1 << 7,
                    (*buf).c2rust_unnamed_1.crop_widths[is_uv_0 as usize] as usize,
                );
                row_idx_0 += 1;
            }
            plane_0 += 1;
        }
    };
}
unsafe extern "C-unwind" fn read_is_valid(start: *const u8, len: usize, end: *const u8) -> i32 {
    return (len != 0 as usize && len <= end.offset_from(start) as isize as usize) as i32;
}
unsafe extern "C-unwind" fn read_tx_mode(
    rb: *mut aom_read_bit_buffer,
    coded_lossless: i32,
) -> TX_MODE {
    if coded_lossless != 0 {
        return ONLY_4X4 as i32 as TX_MODE;
    }
    return (if aom_rb_read_bit(rb) != 0 {
        TX_MODE_SELECT as i32
    } else {
        TX_MODE_LARGEST as i32
    }) as TX_MODE;
}
unsafe extern "C-unwind" fn read_frame_reference_mode(
    cm: *const AV1_COMMON,
    rb: *mut aom_read_bit_buffer,
) -> REFERENCE_MODE {
    if frame_is_intra_only(cm) != 0 {
        return SINGLE_REFERENCE as i32 as REFERENCE_MODE;
    } else {
        return (if aom_rb_read_bit(rb) != 0 {
            REFERENCE_MODE_SELECT as i32
        } else {
            SINGLE_REFERENCE as i32
        }) as REFERENCE_MODE;
    };
}
#[inline]
unsafe extern "C-unwind" fn inverse_transform_block(
    dcb: *mut DecoderCodingBlock,
    plane: i32,
    tx_type: TX_TYPE,
    tx_size: TX_SIZE,
    dst: *mut u8,
    stride: i32,
    reduced_tx_set: i32,
) {
    let dqcoeff: *mut tran_low_t = ((*dcb).dqcoeff_block[plane as usize])
        .offset((*dcb).cb_offset[plane as usize] as i32 as isize);
    let eob_data: *mut eob_info =
        ((*dcb).eob_data[plane as usize]).offset((*dcb).txb_offset[plane as usize] as i32 as isize);
    let scan_line: u16 = (*eob_data).max_scan_line;
    let eob: u16 = (*eob_data).eob;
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
    memset(
        dqcoeff as *mut core::ffi::c_void,
        0,
        ((scan_line as i32 + 1) as usize)
            .wrapping_mul(::core::mem::size_of::<tran_low_t>() as usize),
    );
}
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
    let mbmi: *mut MB_MODE_INFO = *((*dcb).xd.mi).offset(0);
    if (*mbmi).skip_txfm == 0 {
        av1_read_coeffs_txb(
            cm as *const AV1Common,
            dcb as *mut DecoderCodingBlock,
            r as *mut aom_reader,
            plane,
            row,
            col,
            tx_size,
        );
    }
}
#[inline]
extern "C-unwind" fn decode_block_void(
    cm: *const AV1_COMMON,
    dcb: *mut DecoderCodingBlock,
    r: *mut aom_reader,
    plane: i32,
    row: i32,
    col: i32,
    tx_size: TX_SIZE,
) {
}
#[inline]
extern "C-unwind" fn predict_inter_block_void(
    cm: *mut AV1_COMMON,
    dcb: *mut DecoderCodingBlock,
    bsize: BLOCK_SIZE,
) {
}
#[inline]
extern "C-unwind" fn cfl_store_inter_block_void(cm: *mut AV1_COMMON, xd: *mut MACROBLOCKD) {}
#[inline]
unsafe extern "C-unwind" fn predict_and_reconstruct_intra_block(
    cm: *const AV1_COMMON,
    dcb: *mut DecoderCodingBlock,
    r: *mut aom_reader,
    plane: i32,
    row: i32,
    col: i32,
    tx_size: TX_SIZE,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*dcb).xd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let plane_type: PLANE_TYPE = get_plane_type(plane);
    av1_predict_intra_block_facade(cm, xd, plane, col, row, tx_size);
    if (*mbmi).skip_txfm == 0 {
        let eob_data: *mut eob_info = ((*dcb).eob_data[plane as usize])
            .offset((*dcb).txb_offset[plane as usize] as i32 as isize);
        if (*eob_data).eob != 0 {
            let reduced_tx_set_used: bool = (*cm).features.reduced_tx_set_used;
            let tx_type: TX_TYPE = av1_get_tx_type(
                xd,
                plane_type,
                row,
                col,
                tx_size,
                reduced_tx_set_used as i32,
            ) as TX_TYPE;
            let pd: *mut macroblockd_plane =
                &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize)
                    as *mut macroblockd_plane;
            let dst: *mut u8 = &raw mut *((*pd).dst.buf)
                .offset((row * (*pd).dst.stride + col << MI_SIZE_LOG2) as isize)
                as *mut u8;
            inverse_transform_block(
                dcb,
                plane,
                tx_type,
                tx_size,
                dst,
                (*pd).dst.stride,
                reduced_tx_set_used as i32,
            );
        }
    }
    if plane == AOM_PLANE_Y && store_cfl_required(cm, xd) as i32 != 0 {
        cfl_store_tx(xd, row, col, tx_size, (*mbmi).bsize);
    }
}
#[inline]
unsafe extern "C-unwind" fn inverse_transform_inter_block(
    cm: *const AV1_COMMON,
    dcb: *mut DecoderCodingBlock,
    r: *mut aom_reader,
    plane: i32,
    blk_row: i32,
    blk_col: i32,
    tx_size: TX_SIZE,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*dcb).xd;
    let plane_type: PLANE_TYPE = get_plane_type(plane);
    let pd: *const macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
    let reduced_tx_set_used: bool = (*cm).features.reduced_tx_set_used;
    let tx_type: TX_TYPE = av1_get_tx_type(
        xd,
        plane_type,
        blk_row,
        blk_col,
        tx_size,
        reduced_tx_set_used as i32,
    ) as TX_TYPE;
    let dst: *mut u8 = &raw mut *((*pd).dst.buf)
        .offset((blk_row * (*pd).dst.stride + blk_col << MI_SIZE_LOG2) as isize)
        as *mut u8;
    inverse_transform_block(
        dcb,
        plane,
        tx_type,
        tx_size,
        dst,
        (*pd).dst.stride,
        reduced_tx_set_used as i32,
    );
}
#[inline]
unsafe extern "C-unwind" fn set_cb_buffer_offsets(
    dcb: *mut DecoderCodingBlock,
    tx_size: TX_SIZE,
    plane: i32,
) {
    (*dcb).cb_offset[plane as usize] = ((*dcb).cb_offset[plane as usize] as i32
        + tx_size_wide[tx_size as usize] * tx_size_high[tx_size as usize])
        as u16;
    (*dcb).txb_offset[plane as usize] =
        ((*dcb).cb_offset[plane as usize] as i32 / (TX_SIZE_W_MIN * TX_SIZE_H_MIN)) as u16;
}
#[inline]
unsafe extern "C-unwind" fn decode_reconstruct_tx(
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
    eob_total: *mut i32,
) {
    let dcb: *mut DecoderCodingBlock = &raw mut (*td).dcb;
    let xd: *mut MACROBLOCKD = &raw mut (*dcb).xd;
    let pd: *const macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
    let plane_tx_size: TX_SIZE = (if plane != 0 {
        av1_get_max_uv_txsize((*mbmi).bsize, (*pd).subsampling_x, (*pd).subsampling_y) as i32
    } else {
        (*mbmi).inter_tx_size[av1_get_txb_size_index(plane_bsize, blk_row, blk_col) as usize] as i32
    }) as TX_SIZE;
    let max_blocks_high: i32 = max_block_high(xd, plane_bsize, plane) as i32;
    let max_blocks_wide: i32 = max_block_wide(xd, plane_bsize, plane) as i32;
    if blk_row >= max_blocks_high || blk_col >= max_blocks_wide {
        return;
    }
    if tx_size as i32 == plane_tx_size as i32 || plane != 0 {
        ((*td).read_coeffs_tx_inter_block_visit).expect("non-null function pointer")(
            cm, dcb, r, plane, blk_row, blk_col, tx_size,
        );
        ((*td).inverse_tx_inter_block_visit).expect("non-null function pointer")(
            cm, dcb, r, plane, blk_row, blk_col, tx_size,
        );
        let eob_data: *mut eob_info = ((*dcb).eob_data[plane as usize])
            .offset((*dcb).txb_offset[plane as usize] as i32 as isize);
        *eob_total += (*eob_data).eob as i32;
        set_cb_buffer_offsets(dcb, tx_size, plane);
    } else {
        let sub_txs: TX_SIZE = sub_tx_size_map[tx_size as usize];
        if cfg!(debug_assertions) as i32 != 0
            && !(!(tx_size as i32 <= TX_4X4 as i32) || sub_txs as i32 == tx_size as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"IMPLIES(tx_size <= TX_4X4, sub_txs == tx_size)\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                    as *const core::ffi::c_char,
                312 as u32,
                (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                    *b"decode_reconstruct_tx\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0
            && !(!(tx_size as i32 > TX_4X4 as i32) || (sub_txs as i32) < tx_size as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"IMPLIES(tx_size > TX_4X4, sub_txs < tx_size)\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                    as *const core::ffi::c_char,
                313 as u32,
                (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                    *b"decode_reconstruct_tx\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let bsw: i32 = tx_size_wide_unit[sub_txs as usize];
        let bsh: i32 = tx_size_high_unit[sub_txs as usize];
        let sub_step: i32 = bsw * bsh;
        let row_end: i32 = if tx_size_high_unit[tx_size as usize] < max_blocks_high - blk_row {
            tx_size_high_unit[tx_size as usize]
        } else {
            max_blocks_high - blk_row
        };
        let col_end: i32 = if tx_size_wide_unit[tx_size as usize] < max_blocks_wide - blk_col {
            tx_size_wide_unit[tx_size as usize]
        } else {
            max_blocks_wide - blk_col
        };
        if cfg!(debug_assertions) as i32 != 0 && !(bsw > 0 && bsh > 0) {
            crate::platform::ferrisma_assert_fail(
                b"bsw > 0 && bsh > 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                    as *const core::ffi::c_char,
                322 as u32,
                (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                    *b"decode_reconstruct_tx\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let mut row: i32 = 0;
        while row < row_end {
            let offsetr: i32 = blk_row + row;
            let mut col: i32 = 0;
            while col < col_end {
                let offsetc: i32 = blk_col + col;
                decode_reconstruct_tx(
                    cm,
                    td,
                    r,
                    mbmi,
                    plane,
                    plane_bsize,
                    offsetr,
                    offsetc,
                    block,
                    sub_txs,
                    eob_total,
                );
                block += sub_step;
                col += bsw;
            }
            row += bsh;
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn set_offsets(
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
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let mi_params: *const CommonModeInfoParams = &raw mut (*cm).mi_params;
    let tile: *const TileInfo = &raw mut (*xd).tile;
    set_mi_offsets(mi_params, xd, mi_row, mi_col);
    (**((*xd).mi).offset(0)).bsize = bsize;
    if cfg!(debug_assertions) as i32 != 0 && !(x_mis != 0 && y_mis != 0) {
        crate::platform::ferrisma_assert_fail(
            b"x_mis && y_mis\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            351 as u32,
            (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"set_offsets\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut x: i32 = 1;
    while x < x_mis {
        let fresh21 = &raw mut *((*xd).mi).offset(x as isize);
        *fresh21 = *((*xd).mi).offset(0);
        x += 1;
    }
    let mut idx: i32 = (*mi_params).mi_stride;
    let mut y: i32 = 1;
    while y < y_mis {
        memcpy(
            &raw mut *((*xd).mi).offset(idx as isize) as *mut *mut MB_MODE_INFO
                as *mut core::ffi::c_void,
            &raw mut *((*xd).mi).offset(0) as *mut *mut MB_MODE_INFO as *const core::ffi::c_void,
            (x_mis as usize).wrapping_mul(::core::mem::size_of::<*mut MB_MODE_INFO>() as usize),
        );
        idx += (*mi_params).mi_stride;
        y += 1;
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
        ((*xd).plane).as_mut_ptr(),
        bsize,
        &raw mut (*(*cm).cur_frame).buf,
        mi_row,
        mi_col,
        0,
        num_planes,
    );
}
#[inline]
unsafe extern "C-unwind" fn decode_mbmi_block(
    pbi: *mut AV1Decoder,
    dcb: *mut DecoderCodingBlock,
    mi_row: i32,
    mi_col: i32,
    r: *mut aom_reader,
    partition: PARTITION_TYPE,
    bsize: BLOCK_SIZE,
) {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let seq_params: *const SequenceHeader = (*cm).seq_params;
    let bw: i32 = mi_size_wide[bsize as usize] as i32;
    let bh: i32 = mi_size_high[bsize as usize] as i32;
    let x_mis: i32 = if bw < (*cm).mi_params.mi_cols - mi_col {
        bw
    } else {
        (*cm).mi_params.mi_cols - mi_col
    };
    let y_mis: i32 = if bh < (*cm).mi_params.mi_rows - mi_row {
        bh
    } else {
        (*cm).mi_params.mi_rows - mi_row
    };
    let xd: *mut MACROBLOCKD = &raw mut (*dcb).xd;
    set_offsets(cm, xd, bsize, mi_row, mi_col, bw, bh, x_mis, y_mis);
    (**((*xd).mi).offset(0)).partition = partition;
    av1_read_mode_info(pbi, dcb, r, x_mis, y_mis);
    if bsize as i32 >= BLOCK_8X8 as i32
        && ((*seq_params).subsampling_x != 0 || (*seq_params).subsampling_y != 0)
    {
        let uv_subsize: BLOCK_SIZE = av1_ss_size_lookup[bsize as usize]
            [(*seq_params).subsampling_x as usize][(*seq_params).subsampling_y as usize];
        if uv_subsize as i32 == BLOCK_INVALID as i32 {
            aom_internal_error(
                (*xd).error_info,
                AOM_CODEC_CORRUPT_FRAME,
                b"Invalid block size.\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn highbd_build_mc_border(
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
    let src: *const u16 = ((src8 as usize) << 1) as *mut u16;
    let mut dst: *mut u16 = ((dst8 as usize) << 1) as *mut u16;
    let mut ref_row: *const u16 = src
        .offset(-(x as isize))
        .offset(-((y * src_stride) as isize));
    if y >= h {
        ref_row = ref_row.offset(((h - 1) * src_stride) as isize);
    } else if y > 0 {
        ref_row = ref_row.offset((y * src_stride) as isize);
    }
    loop {
        let mut right: i32 = 0;
        let mut copy: i32 = 0;
        let mut left: i32 = if x < 0 { -x } else { 0 };
        if left > b_w {
            left = b_w;
        }
        if x + b_w > w {
            right = x + b_w - w;
        }
        if right > b_w {
            right = b_w;
        }
        copy = b_w - left - right;
        if left != 0 {
            aom_memset16(
                dst as *mut core::ffi::c_void,
                *ref_row.offset(0) as i32,
                left as usize,
            );
        }
        if copy != 0 {
            memcpy(
                dst.offset(left as isize) as *mut core::ffi::c_void,
                ref_row.offset(x as isize).offset(left as isize) as *const core::ffi::c_void,
                (copy as usize).wrapping_mul(::core::mem::size_of::<u16>() as usize),
            );
        }
        if right != 0 {
            aom_memset16(
                dst.offset(left as isize).offset(copy as isize) as *mut core::ffi::c_void,
                *ref_row.offset((w - 1) as isize) as i32,
                right as usize,
            );
        }
        dst = dst.offset(dst_stride as isize);
        y += 1;
        if y > 0 && y < h {
            ref_row = ref_row.offset(src_stride as isize);
        }
        b_h -= 1;
        if !(b_h != 0) {
            break;
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn build_mc_border(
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
    let mut ref_row: *const u8 = src
        .offset(-(x as isize))
        .offset(-((y * src_stride) as isize));
    if y >= h {
        ref_row = ref_row.offset(((h - 1) * src_stride) as isize);
    } else if y > 0 {
        ref_row = ref_row.offset((y * src_stride) as isize);
    }
    loop {
        let mut right: i32 = 0;
        let mut copy: i32 = 0;
        let mut left: i32 = if x < 0 { -x } else { 0 };
        if left > b_w {
            left = b_w;
        }
        if x + b_w > w {
            right = x + b_w - w;
        }
        if right > b_w {
            right = b_w;
        }
        copy = b_w - left - right;
        if left != 0 {
            memset(
                dst as *mut core::ffi::c_void,
                *ref_row.offset(0) as i32,
                left as usize,
            );
        }
        if copy != 0 {
            memcpy(
                dst.offset(left as isize) as *mut core::ffi::c_void,
                ref_row.offset(x as isize).offset(left as isize) as *const core::ffi::c_void,
                copy as usize,
            );
        }
        if right != 0 {
            memset(
                dst.offset(left as isize).offset(copy as isize) as *mut core::ffi::c_void,
                *ref_row.offset((w - 1) as isize) as i32,
                right as usize,
            );
        }
        dst = dst.offset(dst_stride as isize);
        y += 1;
        if y > 0 && y < h {
            ref_row = ref_row.offset(src_stride as isize);
        }
        b_h -= 1;
        if !(b_h != 0) {
            break;
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn update_extend_mc_border_params(
    sf: *const scale_factors,
    pre_buf: *mut buf_2d,
    scaled_mv: MV32,
    block: *mut PadBlock,
    subpel_x_mv: i32,
    subpel_y_mv: i32,
    do_warp: i32,
    is_intrabc: i32,
    x_pad: *mut i32,
    y_pad: *mut i32,
) -> i32 {
    let is_scaled: i32 = av1_is_scaled(sf) as i32;
    let frame_width: i32 = (*pre_buf).width;
    let frame_height: i32 = (*pre_buf).height;
    if is_intrabc == 0
        && do_warp == 0
        && (is_scaled != 0
            || scaled_mv.col != 0
            || scaled_mv.row != 0
            || frame_width & 0x7 != 0
            || frame_height & 0x7 != 0)
    {
        if subpel_x_mv != 0 || (*sf).x_step_q4 != SUBPEL_SHIFTS {
            (*block).x0 -= AOM_INTERP_EXTEND - 1;
            (*block).x1 += AOM_INTERP_EXTEND;
            *x_pad = 1;
        }
        if subpel_y_mv != 0 || (*sf).y_step_q4 != SUBPEL_SHIFTS {
            (*block).y0 -= AOM_INTERP_EXTEND - 1;
            (*block).y1 += AOM_INTERP_EXTEND;
            *y_pad = 1;
        }
        if (*block).x0 < 0
            || (*block).x1 > frame_width - 1
            || (*block).y0 < 0
            || (*block).y1 > frame_height - 1
        {
            return 1;
        }
    }
    return 0;
}
#[inline]
unsafe extern "C-unwind" fn extend_mc_border(
    sf: *const scale_factors,
    pre_buf: *mut buf_2d,
    scaled_mv: MV32,
    mut block: PadBlock,
    subpel_x_mv: i32,
    subpel_y_mv: i32,
    do_warp: i32,
    is_intrabc: i32,
    highbd: i32,
    mc_buf: *mut u8,
    pre: *mut *mut u8,
    src_stride: *mut i32,
) {
    let mut x_pad: i32 = 0;
    let mut y_pad: i32 = 0;
    if update_extend_mc_border_params(
        sf,
        pre_buf,
        scaled_mv,
        &raw mut block,
        subpel_x_mv,
        subpel_y_mv,
        do_warp,
        is_intrabc,
        &raw mut x_pad,
        &raw mut y_pad,
    ) != 0
    {
        let buf_ptr: *const u8 = ((*pre_buf).buf0)
            .offset((block.y0 * (*pre_buf).stride) as isize)
            .offset(block.x0 as isize);
        let buf_stride: i32 = (*pre_buf).stride;
        let b_w: i32 = block.x1 - block.x0;
        let b_h: i32 = block.y1 - block.y0;
        if highbd != 0 {
            highbd_build_mc_border(
                buf_ptr,
                buf_stride,
                mc_buf,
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
                buf_stride,
                mc_buf,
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
        *pre = mc_buf
            .offset((y_pad * (AOM_INTERP_EXTEND - 1) * b_w) as isize)
            .offset((x_pad * (AOM_INTERP_EXTEND - 1)) as isize);
    }
}
#[inline]
unsafe extern "C-unwind" fn dec_calc_subpel_params(
    src_mv: *const MV,
    inter_pred_params: *mut InterPredParams,
    xd: *const MACROBLOCKD,
    mi_x: i32,
    mi_y: i32,
    pre: *mut *mut u8,
    subpel_params: *mut SubpelParams,
    src_stride: *mut i32,
    block: *mut PadBlock,
    scaled_mv: *mut MV32,
    subpel_x_mv: *mut i32,
    subpel_y_mv: *mut i32,
) {
    let sf: *const scale_factors = (*inter_pred_params).scale_factors;
    let pre_buf: *mut buf_2d = &raw mut (*inter_pred_params).ref_frame_buf;
    let bw: i32 = (*inter_pred_params).block_width;
    let bh: i32 = (*inter_pred_params).block_height;
    let is_scaled: i32 = av1_is_scaled(sf) as i32;
    if is_scaled != 0 {
        let ssx: i32 = (*inter_pred_params).subsampling_x;
        let ssy: i32 = (*inter_pred_params).subsampling_y;
        let mut orig_pos_y: i32 = (*inter_pred_params).pix_row << SUBPEL_BITS;
        orig_pos_y += (*src_mv).row as i32 * (1 << 1 - ssy);
        let mut orig_pos_x: i32 = (*inter_pred_params).pix_col << SUBPEL_BITS;
        orig_pos_x += (*src_mv).col as i32 * (1 << 1 - ssx);
        let mut pos_y: i32 = av1_scaled_y(orig_pos_y, sf);
        let mut pos_x: i32 = av1_scaled_x(orig_pos_x, sf);
        pos_x += SCALE_EXTRA_OFF;
        pos_y += SCALE_EXTRA_OFF;
        let top: i32 = -((AOM_BORDER_IN_PIXELS >> ssy) - AOM_INTERP_EXTEND << SCALE_SUBPEL_BITS);
        let left: i32 = -((AOM_BORDER_IN_PIXELS >> ssx) - AOM_INTERP_EXTEND << SCALE_SUBPEL_BITS);
        let bottom: i32 = (*pre_buf).height + AOM_INTERP_EXTEND << SCALE_SUBPEL_BITS;
        let right: i32 = (*pre_buf).width + AOM_INTERP_EXTEND << SCALE_SUBPEL_BITS;
        pos_y = clamp(pos_y, top, bottom);
        pos_x = clamp(pos_x, left, right);
        (*subpel_params).subpel_x = pos_x & SCALE_SUBPEL_MASK;
        (*subpel_params).subpel_y = pos_y & SCALE_SUBPEL_MASK;
        (*subpel_params).xs = (*sf).x_step_q4;
        (*subpel_params).ys = (*sf).y_step_q4;
        (*block).x0 = pos_x >> SCALE_SUBPEL_BITS;
        (*block).y0 = pos_y >> SCALE_SUBPEL_BITS;
        (*block).x1 = (pos_x + (bw - 1) * (*subpel_params).xs >> SCALE_SUBPEL_BITS) + 1;
        (*block).y1 = (pos_y + (bh - 1) * (*subpel_params).ys >> SCALE_SUBPEL_BITS) + 1;
        let mut temp_mv: MV = mv { row: 0, col: 0 };
        temp_mv = clamp_mv_to_umv_border_sb(
            xd,
            src_mv,
            bw,
            bh,
            (*inter_pred_params).subsampling_x,
            (*inter_pred_params).subsampling_y,
        );
        *scaled_mv = av1_scale_mv(&raw mut temp_mv, mi_x, mi_y, sf);
        (*scaled_mv).row = ((*scaled_mv).row as i32 + SCALE_EXTRA_OFF) as i32;
        (*scaled_mv).col = ((*scaled_mv).col as i32 + SCALE_EXTRA_OFF) as i32;
        *subpel_x_mv = ((*scaled_mv).col & SCALE_SUBPEL_MASK as i32) as i32;
        *subpel_y_mv = ((*scaled_mv).row & SCALE_SUBPEL_MASK as i32) as i32;
    } else {
        let mut pos_x_0: i32 = (*inter_pred_params).pix_col << SUBPEL_BITS;
        let mut pos_y_0: i32 = (*inter_pred_params).pix_row << SUBPEL_BITS;
        let mv_q4: MV = clamp_mv_to_umv_border_sb(
            xd,
            src_mv,
            bw,
            bh,
            (*inter_pred_params).subsampling_x,
            (*inter_pred_params).subsampling_y,
        ) as MV;
        (*subpel_params).ys = SCALE_SUBPEL_SHIFTS;
        (*subpel_params).xs = (*subpel_params).ys;
        (*subpel_params).subpel_x = (mv_q4.col as i32 & SUBPEL_MASK) << SCALE_EXTRA_BITS;
        (*subpel_params).subpel_y = (mv_q4.row as i32 & SUBPEL_MASK) << SCALE_EXTRA_BITS;
        pos_x_0 += mv_q4.col as i32;
        pos_y_0 += mv_q4.row as i32;
        (*block).x0 = pos_x_0 >> SUBPEL_BITS;
        (*block).y0 = pos_y_0 >> SUBPEL_BITS;
        (*block).x1 = (pos_x_0 >> SUBPEL_BITS) + (bw - 1) + 1;
        (*block).y1 = (pos_y_0 >> SUBPEL_BITS) + (bh - 1) + 1;
        (*scaled_mv).row = mv_q4.row as i32;
        (*scaled_mv).col = mv_q4.col as i32;
        *subpel_x_mv = ((*scaled_mv).col & SUBPEL_MASK as i32) as i32;
        *subpel_y_mv = ((*scaled_mv).row & SUBPEL_MASK as i32) as i32;
    }
    *pre = ((*pre_buf).buf0)
        .offset(((*block).y0 * (*pre_buf).stride) as isize)
        .offset((*block).x0 as isize);
    *src_stride = (*pre_buf).stride;
}
#[inline]
unsafe extern "C-unwind" fn dec_calc_subpel_params_and_extend(
    src_mv: *const MV,
    inter_pred_params: *mut InterPredParams,
    xd: *mut MACROBLOCKD,
    mi_x: i32,
    mi_y: i32,
    ref_0: i32,
    mc_buf: *mut *mut u8,
    pre: *mut *mut u8,
    subpel_params: *mut SubpelParams,
    src_stride: *mut i32,
) {
    let mut block: PadBlock = PadBlock {
        x0: 0,
        x1: 0,
        y0: 0,
        y1: 0,
    };
    let mut scaled_mv: MV32 = mv32 { row: 0, col: 0 };
    let mut subpel_x_mv: i32 = 0;
    let mut subpel_y_mv: i32 = 0;
    dec_calc_subpel_params(
        src_mv,
        inter_pred_params,
        xd,
        mi_x,
        mi_y,
        pre,
        subpel_params,
        src_stride,
        &raw mut block,
        &raw mut scaled_mv,
        &raw mut subpel_x_mv,
        &raw mut subpel_y_mv,
    );
    extend_mc_border(
        (*inter_pred_params).scale_factors,
        &raw mut (*inter_pred_params).ref_frame_buf,
        scaled_mv,
        block,
        subpel_x_mv,
        subpel_y_mv,
        ((*inter_pred_params).mode as u32 == WARP_PRED as i32 as u32) as i32,
        (*inter_pred_params).is_intrabc,
        (*inter_pred_params).use_hbd_buf,
        *mc_buf.offset(ref_0 as isize),
        pre,
        src_stride,
    );
}
#[inline]
unsafe extern "C-unwind" fn build_one_inter_predictor(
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
    let mut subpel_params: SubpelParams = SubpelParams {
        xs: 0,
        ys: 0,
        subpel_x: 0,
        subpel_y: 0,
        pos_x: 0,
        pos_y: 0,
    };
    let mut src: *mut u8 = 0 as *mut u8;
    let mut src_stride: i32 = 0;
    dec_calc_subpel_params_and_extend(
        src_mv,
        inter_pred_params,
        xd,
        mi_x,
        mi_y,
        ref_0,
        mc_buf,
        &raw mut src,
        &raw mut subpel_params,
        &raw mut src_stride,
    );
    if (*inter_pred_params).comp_mode as u32 == UNIFORM_SINGLE as i32 as u32
        || (*inter_pred_params).comp_mode as u32 == UNIFORM_COMP as i32 as u32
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
    };
}
unsafe extern "C-unwind" fn is_sub8x8_inter(
    xd: *const MACROBLOCKD,
    plane: i32,
    bsize: BLOCK_SIZE,
    is_intrabc: i32,
    build_for_obmc: i32,
) -> bool {
    if is_intrabc != 0 || build_for_obmc != 0 {
        return 0 != 0;
    }
    let pd: *const macroblockd_plane =
        &*((*xd).plane).as_ptr().offset(plane as isize) as *const macroblockd_plane;
    let ss_x: i32 = (*pd).subsampling_x;
    let ss_y: i32 = (*pd).subsampling_y;
    let is_sub4_x: i32 = (block_size_wide[bsize as usize] as i32 == 4 && ss_x != 0) as i32;
    let is_sub4_y: i32 = (block_size_high[bsize as usize] as i32 == 4 && ss_y != 0) as i32;
    if is_sub4_x == 0 && is_sub4_y == 0 {
        return 0 != 0;
    }
    let row_start: i32 = if is_sub4_y != 0 { -1 } else { 0 };
    let col_start: i32 = if is_sub4_x != 0 { -1 } else { 0 };
    let mut row: i32 = row_start;
    while row <= 0 {
        let mut col: i32 = col_start;
        while col <= 0 {
            let this_mbmi: *const MB_MODE_INFO =
                *((*xd).mi).offset((row * (*xd).mi_stride + col) as isize);
            if is_inter_block(this_mbmi) == 0 {
                return 0 != 0;
            }
            if is_intrabc_block(this_mbmi) != 0 {
                return 0 != 0;
            }
            col += 1;
        }
        row += 1;
    }
    return 1 != 0;
}
#[inline]
unsafe extern "C-unwind" fn build_inter_predictors_sub8x8(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    plane: i32,
    mi: *const MB_MODE_INFO,
    mi_x: i32,
    mi_y: i32,
    mc_buf: *mut *mut u8,
) {
    let bsize: BLOCK_SIZE = (*mi).bsize;
    let pd: *mut macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
    let ss_x: bool = (*pd).subsampling_x != 0;
    let ss_y: bool = (*pd).subsampling_y != 0;
    let b4_w: i32 = block_size_wide[bsize as usize] as i32 >> ss_x as i32;
    let b4_h: i32 = block_size_high[bsize as usize] as i32 >> ss_y as i32;
    let plane_bsize: BLOCK_SIZE =
        get_plane_block_size(bsize, ss_x as i32, ss_y as i32) as BLOCK_SIZE;
    let b8_w: i32 = block_size_wide[plane_bsize as usize] as i32;
    let b8_h: i32 = block_size_high[plane_bsize as usize] as i32;
    let is_compound: i32 = has_second_ref(mi) as i32;
    if cfg!(debug_assertions) as i32 != 0 && is_compound != 0 {
        crate::platform::ferrisma_assert_fail(
            b"!is_compound\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconinter_template.inc\0" as *const u8
                as *const core::ffi::c_char,
            108 as u32,
            (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                *b"build_inter_predictors_sub8x8\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && is_intrabc_block(mi) != 0 {
        crate::platform::ferrisma_assert_fail(
            b"!is_intrabc_block(mi)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconinter_template.inc\0" as *const u8
                as *const core::ffi::c_char,
            109 as u32,
            (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                *b"build_inter_predictors_sub8x8\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let row_start: i32 = if block_size_high[bsize as usize] as i32 == 4 && ss_y as i32 != 0 {
        -1
    } else {
        0
    };
    let col_start: i32 = if block_size_wide[bsize as usize] as i32 == 4 && ss_x as i32 != 0 {
        -1
    } else {
        0
    };
    let pre_x: i32 = mi_x + MI_SIZE * col_start >> ss_x as i32;
    let pre_y: i32 = mi_y + MI_SIZE * row_start >> ss_y as i32;
    let mut row: i32 = row_start;
    let mut y: i32 = 0;
    while y < b8_h {
        let mut col: i32 = col_start;
        let mut x: i32 = 0;
        while x < b8_w {
            let this_mbmi: *mut MB_MODE_INFO =
                *((*xd).mi).offset((row * (*xd).mi_stride + col) as isize);
            let dst_buf: *mut buf_2d = &raw mut (*pd).dst;
            let dst: *mut u8 = ((*dst_buf).buf)
                .offset(((*dst_buf).stride * y) as isize)
                .offset(x as isize);
            let ref_0: i32 = 0;
            let ref_buf: *const RefCntBuffer =
                get_ref_frame_buf(cm, (*this_mbmi).ref_frame[ref_0 as usize]);
            let ref_scale_factors: *const scale_factors =
                get_ref_scale_factors_const(cm, (*this_mbmi).ref_frame[ref_0 as usize]);
            let sf: *const scale_factors = ref_scale_factors;
            let pre_buf: buf_2d = {
                let init = buf_2d {
                    buf: 0 as *mut u8,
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
                init
            };
            let mv: MV = (*this_mbmi).mv[ref_0 as usize].as_mv;
            let mut inter_pred_params: InterPredParams = InterPredParams {
                mode: TRANSLATION_PRED,
                comp_mode: UNIFORM_SINGLE,
                warp_params: WarpedMotionParams {
                    wmmat: [0; 6],
                    alpha: 0,
                    beta: 0,
                    gamma: 0,
                    delta: 0,
                    wmtype: 0,
                    invalid: 0,
                },
                conv_params: ConvolveParams {
                    do_average: 0,
                    dst: 0 as *mut CONV_BUF_TYPE,
                    dst_stride: 0,
                    round_0: 0,
                    round_1: 0,
                    plane: 0,
                    is_compound: 0,
                    use_dist_wtd_comp_avg: 0,
                    fwd_offset: 0,
                    bck_offset: 0,
                },
                interp_filter_params: [0 as *const InterpFilterParams; 2],
                block_width: 0,
                block_height: 0,
                pix_row: 0,
                pix_col: 0,
                ref_frame_buf: buf_2d {
                    buf: 0 as *mut u8,
                    buf0: 0 as *mut u8,
                    width: 0,
                    height: 0,
                    stride: 0,
                },
                subsampling_x: 0,
                subsampling_y: 0,
                scale_factors: 0 as *const scale_factors,
                bit_depth: 0,
                use_hbd_buf: 0,
                mask_comp: INTERINTER_COMPOUND_DATA {
                    seg_mask: 0 as *mut u8,
                    wedge_index: 0,
                    wedge_sign: 0,
                    mask_type: 0,
                    type_0: 0,
                },
                sb_type: BLOCK_4X4,
                is_intrabc: 0,
                top: 0,
                left: 0,
            };
            av1_init_inter_params(
                &raw mut inter_pred_params,
                b4_w,
                b4_h,
                pre_y + y,
                pre_x + x,
                (*pd).subsampling_x,
                (*pd).subsampling_y,
                (*xd).bd,
                is_cur_buf_hbd(xd),
                (*mi).use_intrabc() as i32,
                sf,
                &pre_buf,
                (*this_mbmi).interp_filters,
            );
            inter_pred_params.conv_params = get_conv_params_no_round(
                ref_0,
                plane,
                0 as *mut CONV_BUF_TYPE,
                0,
                is_compound,
                (*xd).bd,
            );
            build_one_inter_predictor(
                dst,
                (*dst_buf).stride,
                &mv,
                &raw mut inter_pred_params,
                xd,
                mi_x + x,
                mi_y + y,
                ref_0,
                mc_buf,
            );
            col += 1;
            x += b4_w;
        }
        row += 1;
        y += b4_h;
    }
}
#[inline]
unsafe extern "C-unwind" fn build_inter_predictors_8x8_and_bigger(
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
    let is_compound: i32 = has_second_ref(mi) as i32;
    let is_intrabc: i32 = is_intrabc_block(mi) as i32;
    if cfg!(debug_assertions) as i32 != 0 && !(is_intrabc == 0 || is_compound == 0) {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(is_intrabc, !is_compound)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconinter_template.inc\0" as *const u8
                as *const core::ffi::c_char,
            175 as u32,
            (::core::mem::transmute::<[u8; 38], [core::ffi::c_char; 38]>(
                *b"build_inter_predictors_8x8_and_bigger\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let pd: *mut macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
    let dst_buf: *mut buf_2d = &raw mut (*pd).dst;
    let dst: *mut u8 = (*dst_buf).buf;
    let mut is_global: [i32; 2] = [0, 0];
    let mut ref_0: i32 = 0;
    while ref_0 < 1 + is_compound {
        let wm: *const WarpedMotionParams = &*((*xd).global_motion)
            .offset(*((*mi).ref_frame).as_ptr().offset(ref_0 as isize) as isize)
            as *const WarpedMotionParams;
        is_global[ref_0 as usize] = is_global_mv_block(mi, (*wm).wmtype);
        ref_0 += 1;
    }
    let bsize: BLOCK_SIZE = (*mi).bsize;
    let ss_x: i32 = (*pd).subsampling_x;
    let ss_y: i32 = (*pd).subsampling_y;
    let row_start: i32 =
        if block_size_high[bsize as usize] as i32 == 4 && ss_y != 0 && build_for_obmc == 0 {
            -1
        } else {
            0
        };
    let col_start: i32 =
        if block_size_wide[bsize as usize] as i32 == 4 && ss_x != 0 && build_for_obmc == 0 {
            -1
        } else {
            0
        };
    let pre_x: i32 = mi_x + MI_SIZE * col_start >> ss_x;
    let pre_y: i32 = mi_y + MI_SIZE * row_start >> ss_y;
    let mut ref_1: i32 = 0;
    while ref_1 < 1 + is_compound {
        let sf: *const scale_factors = if is_intrabc != 0 {
            &(*cm).sf_identity
        } else {
            (*xd).block_ref_scale_factors[ref_1 as usize]
        };
        let pre_buf: *mut buf_2d = if is_intrabc != 0 {
            dst_buf
        } else {
            &raw mut *((*pd).pre).as_mut_ptr().offset(ref_1 as isize) as *mut buf_2d
        };
        let mv: MV = (*mi).mv[ref_1 as usize].as_mv;
        let warp_types: WarpTypesAllowed = {
            let init = WarpTypesAllowed {
                global_warp_allowed: is_global[ref_1 as usize],
                local_warp_allowed: ((*mi).motion_mode as i32 == WARPED_CAUSAL as i32) as i32,
            };
            init
        };
        let mut inter_pred_params: InterPredParams = InterPredParams {
            mode: TRANSLATION_PRED,
            comp_mode: UNIFORM_SINGLE,
            warp_params: WarpedMotionParams {
                wmmat: [0; 6],
                alpha: 0,
                beta: 0,
                gamma: 0,
                delta: 0,
                wmtype: 0,
                invalid: 0,
            },
            conv_params: ConvolveParams {
                do_average: 0,
                dst: 0 as *mut CONV_BUF_TYPE,
                dst_stride: 0,
                round_0: 0,
                round_1: 0,
                plane: 0,
                is_compound: 0,
                use_dist_wtd_comp_avg: 0,
                fwd_offset: 0,
                bck_offset: 0,
            },
            interp_filter_params: [0 as *const InterpFilterParams; 2],
            block_width: 0,
            block_height: 0,
            pix_row: 0,
            pix_col: 0,
            ref_frame_buf: buf_2d {
                buf: 0 as *mut u8,
                buf0: 0 as *mut u8,
                width: 0,
                height: 0,
                stride: 0,
            },
            subsampling_x: 0,
            subsampling_y: 0,
            scale_factors: 0 as *const scale_factors,
            bit_depth: 0,
            use_hbd_buf: 0,
            mask_comp: INTERINTER_COMPOUND_DATA {
                seg_mask: 0 as *mut u8,
                wedge_index: 0,
                wedge_sign: 0,
                mask_type: 0,
                type_0: 0,
            },
            sb_type: BLOCK_4X4,
            is_intrabc: 0,
            top: 0,
            left: 0,
        };
        av1_init_inter_params(
            &raw mut inter_pred_params,
            bw,
            bh,
            pre_y,
            pre_x,
            (*pd).subsampling_x,
            (*pd).subsampling_y,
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
        ref_1 += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn build_inter_predictors(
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
    if is_sub8x8_inter(xd, plane, (*mi).bsize, is_intrabc_block(mi), build_for_obmc) {
        if cfg!(debug_assertions) as i32 != 0 && !(bw < 8 || bh < 8) {
            crate::platform::ferrisma_assert_fail(
                b"bw < 8 || bh < 8\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/reconinter_template.inc\0" as *const u8
                    as *const core::ffi::c_char,
                249 as u32,
                (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                    *b"build_inter_predictors\0",
                ))
                .as_ptr(),
            );
        } else {
        };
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
    };
}
unsafe extern "C-unwind" fn dec_build_inter_predictors(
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
    build_inter_predictors(
        cm,
        &raw mut (*dcb).xd,
        plane,
        mi,
        build_for_obmc,
        bw,
        bh,
        mi_x,
        mi_y,
        ((*dcb).mc_buf).as_mut_ptr(),
    );
}
#[inline]
unsafe extern "C-unwind" fn dec_build_inter_predictor(
    cm: *const AV1_COMMON,
    dcb: *mut DecoderCodingBlock,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*dcb).xd;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let mut plane: i32 = 0;
    while plane < num_planes {
        if plane != 0 && !(*xd).is_chroma_ref {
            break;
        }
        let mi_x: i32 = mi_col * MI_SIZE;
        let mi_y: i32 = mi_row * MI_SIZE;
        dec_build_inter_predictors(
            cm,
            dcb,
            plane,
            *((*xd).mi).offset(0),
            0,
            (*xd).plane[plane as usize].width as i32,
            (*xd).plane[plane as usize].height as i32,
            mi_x,
            mi_y,
        );
        if is_interintra_pred(*((*xd).mi).offset(0)) != 0 {
            let mut ctx: BUFFER_SET = {
                let init = BUFFER_SET {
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
                init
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
        plane += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn dec_build_prediction_by_above_pred(
    xd: *mut MACROBLOCKD,
    rel_mi_row: i32,
    rel_mi_col: i32,
    op_mi_size: u8,
    dir: i32,
    above_mbmi: *mut MB_MODE_INFO,
    fun_ctxt: *mut core::ffi::c_void,
    num_planes: i32,
) {
    let ctxt: *mut build_prediction_ctxt = fun_ctxt as *mut build_prediction_ctxt;
    let above_mi_col: i32 = (*xd).mi_col + rel_mi_col;
    let mut mi_x: i32 = 0;
    let mut mi_y: i32 = 0;
    let mut backup_mbmi: MB_MODE_INFO = *above_mbmi;
    av1_setup_build_prediction_by_above_pred(
        xd,
        rel_mi_col,
        op_mi_size,
        &raw mut backup_mbmi,
        ctxt,
        num_planes,
    );
    mi_x = above_mi_col << MI_SIZE_LOG2;
    mi_y = (*xd).mi_row << MI_SIZE_LOG2;
    let bsize: BLOCK_SIZE = (**((*xd).mi).offset(0)).bsize;
    let mut j: i32 = 0;
    while j < num_planes {
        let pd: *const macroblockd_plane =
            &raw mut *((*xd).plane).as_mut_ptr().offset(j as isize) as *mut macroblockd_plane;
        let bw: i32 = op_mi_size as i32 * MI_SIZE >> (*pd).subsampling_x;
        let bh: i32 = clamp(
            block_size_high[bsize as usize] as i32 >> (*pd).subsampling_y + 1,
            4,
            block_size_high[BLOCK_64X64 as i32 as usize] as i32 >> (*pd).subsampling_y + 1,
        );
        if !(av1_skip_u4x4_pred_in_obmc(bsize, pd, 0) != 0) {
            dec_build_inter_predictors(
                (*ctxt).cm,
                (*ctxt).dcb as *mut DecoderCodingBlock,
                j,
                &raw mut backup_mbmi,
                1,
                bw,
                bh,
                mi_x,
                mi_y,
            );
        }
        j += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn dec_build_prediction_by_above_preds(
    cm: *const AV1_COMMON,
    dcb: *mut DecoderCodingBlock,
    tmp_buf: *mut *mut u8,
    tmp_width: *mut i32,
    tmp_height: *mut i32,
    tmp_stride: *mut i32,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*dcb).xd;
    if !(*xd).up_available {
        return;
    }
    let this_height: i32 = (*xd).height as i32 * MI_SIZE;
    let pred_height: i32 = if (this_height / 2) < 32 {
        this_height / 2
    } else {
        32
    };
    (*xd).mb_to_bottom_edge += (this_height - pred_height) * 8;
    let mut ctxt: build_prediction_ctxt = {
        let init = build_prediction_ctxt {
            cm: cm,
            tmp_buf: tmp_buf as *mut *mut u8,
            tmp_width: tmp_width as *mut i32,
            tmp_height: tmp_height as *mut i32,
            tmp_stride: tmp_stride as *mut i32,
            mb_to_far_edge: (*xd).mb_to_right_edge,
            dcb: dcb as *mut core::ffi::c_void,
        };
        init
    };
    let bsize: BLOCK_SIZE = (**((*xd).mi).offset(0)).bsize;
    foreach_overlappable_nb_above(
        cm,
        xd,
        max_neighbor_obmc[mi_size_wide_log2[bsize as usize] as usize],
        Some(dec_build_prediction_by_above_pred),
        &raw mut ctxt as *mut build_prediction_ctxt as *mut core::ffi::c_void,
    );
    (*xd).mb_to_left_edge = -((*xd).mi_col * (1 << 2) * 8);
    (*xd).mb_to_right_edge = ctxt.mb_to_far_edge;
    (*xd).mb_to_bottom_edge -= (this_height - pred_height) * 8;
}
#[inline]
unsafe extern "C-unwind" fn dec_build_prediction_by_left_pred(
    xd: *mut MACROBLOCKD,
    rel_mi_row: i32,
    rel_mi_col: i32,
    op_mi_size: u8,
    dir: i32,
    left_mbmi: *mut MB_MODE_INFO,
    fun_ctxt: *mut core::ffi::c_void,
    num_planes: i32,
) {
    let ctxt: *mut build_prediction_ctxt = fun_ctxt as *mut build_prediction_ctxt;
    let left_mi_row: i32 = (*xd).mi_row + rel_mi_row;
    let mut mi_x: i32 = 0;
    let mut mi_y: i32 = 0;
    let mut backup_mbmi: MB_MODE_INFO = *left_mbmi;
    av1_setup_build_prediction_by_left_pred(
        xd,
        rel_mi_row,
        op_mi_size,
        &raw mut backup_mbmi,
        ctxt,
        num_planes,
    );
    mi_x = (*xd).mi_col << MI_SIZE_LOG2;
    mi_y = left_mi_row << MI_SIZE_LOG2;
    let bsize: BLOCK_SIZE = (**((*xd).mi).offset(0)).bsize;
    let mut j: i32 = 0;
    while j < num_planes {
        let pd: *const macroblockd_plane =
            &raw mut *((*xd).plane).as_mut_ptr().offset(j as isize) as *mut macroblockd_plane;
        let bw: i32 = clamp(
            block_size_wide[bsize as usize] as i32 >> (*pd).subsampling_x + 1,
            4,
            block_size_wide[BLOCK_64X64 as i32 as usize] as i32 >> (*pd).subsampling_x + 1,
        );
        let bh: i32 = (op_mi_size as i32) << MI_SIZE_LOG2 >> (*pd).subsampling_y;
        if !(av1_skip_u4x4_pred_in_obmc(bsize, pd, 1) != 0) {
            dec_build_inter_predictors(
                (*ctxt).cm,
                (*ctxt).dcb as *mut DecoderCodingBlock,
                j,
                &raw mut backup_mbmi,
                1,
                bw,
                bh,
                mi_x,
                mi_y,
            );
        }
        j += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn dec_build_prediction_by_left_preds(
    cm: *const AV1_COMMON,
    dcb: *mut DecoderCodingBlock,
    tmp_buf: *mut *mut u8,
    tmp_width: *mut i32,
    tmp_height: *mut i32,
    tmp_stride: *mut i32,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*dcb).xd;
    if !(*xd).left_available {
        return;
    }
    let this_width: i32 = (*xd).width as i32 * MI_SIZE;
    let pred_width: i32 = if (this_width / 2) < 32 {
        this_width / 2
    } else {
        32
    };
    (*xd).mb_to_right_edge += (this_width - pred_width) * 8;
    let mut ctxt: build_prediction_ctxt = {
        let init = build_prediction_ctxt {
            cm: cm,
            tmp_buf: tmp_buf as *mut *mut u8,
            tmp_width: tmp_width as *mut i32,
            tmp_height: tmp_height as *mut i32,
            tmp_stride: tmp_stride as *mut i32,
            mb_to_far_edge: (*xd).mb_to_bottom_edge,
            dcb: dcb as *mut core::ffi::c_void,
        };
        init
    };
    let bsize: BLOCK_SIZE = (**((*xd).mi).offset(0)).bsize;
    foreach_overlappable_nb_left(
        cm,
        xd,
        max_neighbor_obmc[mi_size_high_log2[bsize as usize] as usize],
        Some(dec_build_prediction_by_left_pred),
        &raw mut ctxt as *mut build_prediction_ctxt as *mut core::ffi::c_void,
    );
    (*xd).mb_to_top_edge = -((*xd).mi_row * (1 << 2) * 8);
    (*xd).mb_to_right_edge -= (this_width - pred_width) * 8;
    (*xd).mb_to_bottom_edge = ctxt.mb_to_far_edge;
}
#[inline]
unsafe extern "C-unwind" fn dec_build_obmc_inter_predictors_sb(
    cm: *const AV1_COMMON,
    dcb: *mut DecoderCodingBlock,
) {
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let mut dst_buf1: [*mut u8; 3] = [0 as *mut u8; 3];
    let mut dst_buf2: [*mut u8; 3] = [0 as *mut u8; 3];
    let mut dst_stride1: [i32; 3] = [MAX_SB_SIZE, MAX_SB_SIZE, MAX_SB_SIZE];
    let mut dst_stride2: [i32; 3] = [MAX_SB_SIZE, MAX_SB_SIZE, MAX_SB_SIZE];
    let mut dst_width1: [i32; 3] = [MAX_SB_SIZE, MAX_SB_SIZE, MAX_SB_SIZE];
    let mut dst_width2: [i32; 3] = [MAX_SB_SIZE, MAX_SB_SIZE, MAX_SB_SIZE];
    let mut dst_height1: [i32; 3] = [MAX_SB_SIZE, MAX_SB_SIZE, MAX_SB_SIZE];
    let mut dst_height2: [i32; 3] = [MAX_SB_SIZE, MAX_SB_SIZE, MAX_SB_SIZE];
    let xd: *mut MACROBLOCKD = &raw mut (*dcb).xd;
    av1_setup_obmc_dst_bufs(xd, dst_buf1.as_mut_ptr(), dst_buf2.as_mut_ptr());
    dec_build_prediction_by_above_preds(
        cm,
        dcb,
        dst_buf1.as_mut_ptr(),
        dst_width1.as_mut_ptr(),
        dst_height1.as_mut_ptr(),
        dst_stride1.as_mut_ptr(),
    );
    dec_build_prediction_by_left_preds(
        cm,
        dcb,
        dst_buf2.as_mut_ptr(),
        dst_width2.as_mut_ptr(),
        dst_height2.as_mut_ptr(),
        dst_stride2.as_mut_ptr(),
    );
    let mi_row: i32 = (*xd).mi_row;
    let mi_col: i32 = (*xd).mi_col;
    av1_setup_dst_planes(
        ((*xd).plane).as_mut_ptr(),
        (**((*xd).mi).offset(0)).bsize,
        &raw mut (*(*cm).cur_frame).buf,
        mi_row,
        mi_col,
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
#[inline]
unsafe extern "C-unwind" fn cfl_store_inter_block(cm: *mut AV1_COMMON, xd: *mut MACROBLOCKD) {
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    if store_cfl_required(cm, xd) != 0 {
        cfl_store_block(xd, (*mbmi).bsize, (*mbmi).tx_size);
    }
}
#[inline]
unsafe extern "C-unwind" fn predict_inter_block(
    cm: *mut AV1_COMMON,
    dcb: *mut DecoderCodingBlock,
    bsize: BLOCK_SIZE,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*dcb).xd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let mi_row: i32 = (*xd).mi_row;
    let mi_col: i32 = (*xd).mi_col;
    let mut ref_0: i32 = 0;
    while ref_0 < 1 + has_second_ref(mbmi) {
        let frame: MV_REFERENCE_FRAME = (*mbmi).ref_frame[ref_0 as usize];
        if (frame as i32) < LAST_FRAME as i32 {
            if cfg!(debug_assertions) as i32 != 0 && is_intrabc_block(mbmi) == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"is_intrabc_block(mbmi)\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                        as *const core::ffi::c_char,
                    863 as u32,
                    (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                        *b"predict_inter_block\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if cfg!(debug_assertions) as i32 != 0 && !(frame as i32 == INTRA_FRAME as i32) {
                crate::platform::ferrisma_assert_fail(
                    b"frame == INTRA_FRAME\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                        as *const core::ffi::c_char,
                    864 as u32,
                    (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                        *b"predict_inter_block\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if cfg!(debug_assertions) as i32 != 0 && !(ref_0 == 0) {
                crate::platform::ferrisma_assert_fail(
                    b"ref == 0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                        as *const core::ffi::c_char,
                    865 as u32,
                    (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                        *b"predict_inter_block\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        } else {
            let ref_buf: *const RefCntBuffer = get_ref_frame_buf(cm, frame);
            let ref_scale_factors: *const scale_factors = get_ref_scale_factors_const(cm, frame);
            (*xd).block_ref_scale_factors[ref_0 as usize] = ref_scale_factors;
            av1_setup_pre_planes(
                xd,
                ref_0,
                &(*ref_buf).buf,
                mi_row,
                mi_col,
                ref_scale_factors,
                num_planes,
            );
        }
        ref_0 += 1;
    }
    dec_build_inter_predictor(cm, dcb, mi_row, mi_col, bsize);
    if (*mbmi).motion_mode as i32 == OBMC_CAUSAL as i32 {
        dec_build_obmc_inter_predictors_sb(cm, dcb);
    }
}
#[inline]
unsafe extern "C-unwind" fn set_color_index_map_offset(
    xd: *mut MACROBLOCKD,
    plane: i32,
    r: *mut aom_reader,
) {
    let mut params: Av1ColorMapParam = Av1ColorMapParam {
        rows: 0,
        cols: 0,
        n_colors: 0,
        plane_width: 0,
        plane_height: 0,
        color_map: 0 as *mut u8,
        map_cdf: 0 as *mut [[aom_cdf_prob; 9]; 5],
        color_cost: 0 as *const [[i32; 8]; 5],
    };
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    av1_get_block_dimensions(
        (*mbmi).bsize,
        plane,
        xd,
        &raw mut params.plane_width,
        &raw mut params.plane_height,
        0 as *mut i32,
        0 as *mut i32,
    );
    (*xd).color_index_map_offset[plane as usize] =
        ((*xd).color_index_map_offset[plane as usize] as i32
            + params.plane_width * params.plane_height) as u16;
}
#[inline]
unsafe extern "C-unwind" fn decode_token_recon_block(
    pbi: *mut AV1Decoder,
    td: *mut ThreadData,
    r: *mut aom_reader,
    bsize: BLOCK_SIZE,
) {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let dcb: *mut DecoderCodingBlock = &raw mut (*td).dcb;
    let xd: *mut MACROBLOCKD = &raw mut (*dcb).xd;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    if is_inter_block(mbmi) == 0 {
        let mut row: i32 = 0;
        let mut col: i32 = 0;
        if cfg!(debug_assertions) as i32 != 0
            && !(bsize as i32
                == get_plane_block_size(
                    bsize,
                    (*xd).plane[0].subsampling_x,
                    (*xd).plane[0].subsampling_y,
                ) as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"bsize == get_plane_block_size(bsize, xd->plane[0].subsampling_x, xd->plane[0].subsampling_y)\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                    as *const core::ffi::c_char,
                926 as u32,
                (::core::mem::transmute::<
                    [u8; 25],
                    [core::ffi::c_char; 25],
                >(*b"decode_token_recon_block\0"))
                    .as_ptr(),
            );
        } else {
        };
        let max_blocks_wide: i32 = max_block_wide(xd, bsize, 0) as i32;
        let max_blocks_high: i32 = max_block_high(xd, bsize, 0) as i32;
        let max_unit_bsize: BLOCK_SIZE = BLOCK_64X64;
        let mut mu_blocks_wide: i32 = mi_size_wide[max_unit_bsize as usize] as i32;
        let mut mu_blocks_high: i32 = mi_size_high[max_unit_bsize as usize] as i32;
        mu_blocks_wide = if max_blocks_wide < mu_blocks_wide {
            max_blocks_wide
        } else {
            mu_blocks_wide
        };
        mu_blocks_high = if max_blocks_high < mu_blocks_high {
            max_blocks_high
        } else {
            mu_blocks_high
        };
        row = 0;
        while row < max_blocks_high {
            col = 0;
            while col < max_blocks_wide {
                let mut plane: i32 = 0;
                while plane < num_planes {
                    if plane != 0 && !(*xd).is_chroma_ref {
                        break;
                    }
                    let pd: *const macroblockd_plane =
                        &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize)
                            as *mut macroblockd_plane;
                    let tx_size: TX_SIZE = av1_get_tx_size(plane, xd) as TX_SIZE;
                    let stepr: i32 = tx_size_high_unit[tx_size as usize];
                    let stepc: i32 = tx_size_wide_unit[tx_size as usize];
                    let unit_height: i32 = (if mu_blocks_high + row < max_blocks_high {
                        mu_blocks_high + row
                    } else {
                        max_blocks_high
                    }) + (1 << (*pd).subsampling_y >> 1)
                        >> (*pd).subsampling_y;
                    let unit_width: i32 = (if mu_blocks_wide + col < max_blocks_wide {
                        mu_blocks_wide + col
                    } else {
                        max_blocks_wide
                    }) + (1 << (*pd).subsampling_x >> 1)
                        >> (*pd).subsampling_x;
                    let mut blk_row: i32 = row >> (*pd).subsampling_y;
                    while blk_row < unit_height {
                        let mut blk_col: i32 = col >> (*pd).subsampling_x;
                        while blk_col < unit_width {
                            ((*td).read_coeffs_tx_intra_block_visit)
                                .expect("non-null function pointer")(
                                cm, dcb, r, plane, blk_row, blk_col, tx_size,
                            );
                            ((*td).predict_and_recon_intra_block_visit)
                                .expect("non-null function pointer")(
                                cm, dcb, r, plane, blk_row, blk_col, tx_size,
                            );
                            set_cb_buffer_offsets(dcb, tx_size, plane);
                            blk_col += stepc;
                        }
                        blk_row += stepr;
                    }
                    plane += 1;
                }
                col += mu_blocks_wide;
            }
            row += mu_blocks_high;
        }
    } else {
        ((*td).predict_inter_block_visit).expect("non-null function pointer")(cm, dcb, bsize);
        if (*mbmi).skip_txfm == 0 {
            let mut eobtotal: i32 = 0;
            let max_blocks_wide_0: i32 = max_block_wide(xd, bsize, 0) as i32;
            let max_blocks_high_0: i32 = max_block_high(xd, bsize, 0) as i32;
            let mut row_0: i32 = 0;
            let mut col_0: i32 = 0;
            let max_unit_bsize_0: BLOCK_SIZE = BLOCK_64X64;
            if cfg!(debug_assertions) as i32 != 0
                && !(max_unit_bsize_0 as i32
                    == get_plane_block_size(
                        BLOCK_64X64,
                        (*xd).plane[0].subsampling_x,
                        (*xd).plane[0].subsampling_y,
                    ) as i32)
            {
                crate::platform::ferrisma_assert_fail(
                    b"max_unit_bsize == get_plane_block_size(BLOCK_64X64, xd->plane[0].subsampling_x, xd->plane[0].subsampling_y)\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                        as *const core::ffi::c_char,
                    988 as u32,
                    (::core::mem::transmute::<
                        [u8; 25],
                        [core::ffi::c_char; 25],
                    >(*b"decode_token_recon_block\0"))
                        .as_ptr(),
                );
            } else {
            };
            let mut mu_blocks_wide_0: i32 = mi_size_wide[max_unit_bsize_0 as usize] as i32;
            let mut mu_blocks_high_0: i32 = mi_size_high[max_unit_bsize_0 as usize] as i32;
            mu_blocks_wide_0 = if max_blocks_wide_0 < mu_blocks_wide_0 {
                max_blocks_wide_0
            } else {
                mu_blocks_wide_0
            };
            mu_blocks_high_0 = if max_blocks_high_0 < mu_blocks_high_0 {
                max_blocks_high_0
            } else {
                mu_blocks_high_0
            };
            row_0 = 0;
            while row_0 < max_blocks_high_0 {
                col_0 = 0;
                while col_0 < max_blocks_wide_0 {
                    let mut plane_0: i32 = 0;
                    while plane_0 < num_planes {
                        if plane_0 != 0 && !(*xd).is_chroma_ref {
                            break;
                        }
                        let pd_0: *const macroblockd_plane =
                            &raw mut *((*xd).plane).as_mut_ptr().offset(plane_0 as isize)
                                as *mut macroblockd_plane;
                        let ss_x: i32 = (*pd_0).subsampling_x;
                        let ss_y: i32 = (*pd_0).subsampling_y;
                        let plane_bsize: BLOCK_SIZE =
                            get_plane_block_size(bsize, ss_x, ss_y) as BLOCK_SIZE;
                        let max_tx_size: TX_SIZE =
                            get_vartx_max_txsize(xd, plane_bsize, plane_0) as TX_SIZE;
                        let bh_var_tx: i32 = tx_size_high_unit[max_tx_size as usize];
                        let bw_var_tx: i32 = tx_size_wide_unit[max_tx_size as usize];
                        let mut block: i32 = 0;
                        let step: i32 = tx_size_wide_unit[max_tx_size as usize]
                            * tx_size_high_unit[max_tx_size as usize];
                        let mut blk_row_0: i32 = 0;
                        let mut blk_col_0: i32 = 0;
                        let unit_height_0: i32 = (if mu_blocks_high_0 + row_0 < max_blocks_high_0 {
                            mu_blocks_high_0 + row_0
                        } else {
                            max_blocks_high_0
                        }) + (1 << ss_y >> 1)
                            >> ss_y;
                        let unit_width_0: i32 = (if mu_blocks_wide_0 + col_0 < max_blocks_wide_0 {
                            mu_blocks_wide_0 + col_0
                        } else {
                            max_blocks_wide_0
                        }) + (1 << ss_x >> 1)
                            >> ss_x;
                        blk_row_0 = row_0 >> ss_y;
                        while blk_row_0 < unit_height_0 {
                            blk_col_0 = col_0 >> ss_x;
                            while blk_col_0 < unit_width_0 {
                                decode_reconstruct_tx(
                                    cm,
                                    td,
                                    r,
                                    mbmi,
                                    plane_0,
                                    plane_bsize,
                                    blk_row_0,
                                    blk_col_0,
                                    block,
                                    max_tx_size,
                                    &raw mut eobtotal,
                                );
                                block += step;
                                blk_col_0 += bw_var_tx;
                            }
                            blk_row_0 += bh_var_tx;
                        }
                        plane_0 += 1;
                    }
                    col_0 += mu_blocks_wide_0;
                }
                row_0 += mu_blocks_high_0;
            }
        }
        ((*td).cfl_store_inter_block_visit).expect("non-null function pointer")(cm, xd);
    }
    av1_visit_palette(pbi, xd, r, Some(set_color_index_map_offset));
}
#[inline]
unsafe extern "C-unwind" fn set_inter_tx_size(
    mbmi: *mut MB_MODE_INFO,
    stride_log2: i32,
    tx_w_log2: i32,
    tx_h_log2: i32,
    min_txs: i32,
    split_size: i32,
    txs: i32,
    blk_row: i32,
    blk_col: i32,
) {
    let mut idy: i32 = 0;
    while idy < tx_size_high_unit[split_size as usize] {
        let mut idx: i32 = 0;
        while idx < tx_size_wide_unit[split_size as usize] {
            let index: i32 =
                (blk_row + idy >> tx_h_log2 << stride_log2) + (blk_col + idx >> tx_w_log2);
            (*mbmi).inter_tx_size[index as usize] = txs as TX_SIZE;
            idx += tx_size_wide_unit[min_txs as usize];
        }
        idy += tx_size_high_unit[min_txs as usize];
    }
}
#[inline]
unsafe extern "C-unwind" fn read_tx_size_vartx(
    xd: *mut MACROBLOCKD,
    mbmi: *mut MB_MODE_INFO,
    tx_size: TX_SIZE,
    depth: i32,
    blk_row: i32,
    blk_col: i32,
    r: *mut aom_reader,
) {
    let ec_ctx: *mut FRAME_CONTEXT = (*xd).tile_ctx;
    let mut is_split: i32 = 0;
    let bsize: BLOCK_SIZE = (*mbmi).bsize;
    let max_blocks_high: i32 = max_block_high(xd, bsize, 0) as i32;
    let max_blocks_wide: i32 = max_block_wide(xd, bsize, 0) as i32;
    if blk_row >= max_blocks_high || blk_col >= max_blocks_wide {
        return;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(tx_size as i32 > TX_4X4 as i32) {
        crate::platform::ferrisma_assert_fail(
            b"tx_size > TX_4X4\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            1073 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"read_tx_size_vartx\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut txs: TX_SIZE = max_txsize_rect_lookup[bsize as usize];
    let mut level: i32 = 0;
    while level < MAX_VARTX_DEPTH - 1 {
        txs = sub_tx_size_map[txs as usize];
        level += 1;
    }
    let tx_w_log2: i32 = tx_size_wide_log2[txs as usize] - MI_SIZE_LOG2;
    let tx_h_log2: i32 = tx_size_high_log2[txs as usize] - MI_SIZE_LOG2;
    let bw_log2: i32 = mi_size_wide_log2[bsize as usize] as i32;
    let stride_log2: i32 = bw_log2 - tx_w_log2;
    if depth == MAX_VARTX_DEPTH {
        set_inter_tx_size(
            mbmi,
            stride_log2,
            tx_w_log2,
            tx_h_log2,
            txs as i32,
            tx_size as i32,
            tx_size as i32,
            blk_row,
            blk_col,
        );
        (*mbmi).tx_size = tx_size;
        txfm_partition_update(
            ((*xd).above_txfm_context).offset(blk_col as isize),
            ((*xd).left_txfm_context).offset(blk_row as isize),
            tx_size,
            tx_size,
        );
        return;
    }
    let ctx: i32 = txfm_partition_context(
        ((*xd).above_txfm_context).offset(blk_col as isize),
        ((*xd).left_txfm_context).offset(blk_row as isize),
        (*mbmi).bsize,
        tx_size,
    ) as i32;
    is_split = aom_read_symbol_(
        r,
        ((*ec_ctx).txfm_partition_cdf[ctx as usize]).as_mut_ptr(),
        2,
    );
    if is_split != 0 {
        let sub_txs: TX_SIZE = sub_tx_size_map[tx_size as usize];
        let bsw: i32 = tx_size_wide_unit[sub_txs as usize];
        let bsh: i32 = tx_size_high_unit[sub_txs as usize];
        if sub_txs as i32 == TX_4X4 as i32 {
            set_inter_tx_size(
                mbmi,
                stride_log2,
                tx_w_log2,
                tx_h_log2,
                txs as i32,
                tx_size as i32,
                sub_txs as i32,
                blk_row,
                blk_col,
            );
            (*mbmi).tx_size = sub_txs;
            txfm_partition_update(
                ((*xd).above_txfm_context).offset(blk_col as isize),
                ((*xd).left_txfm_context).offset(blk_row as isize),
                sub_txs,
                tx_size,
            );
            return;
        }
        if cfg!(debug_assertions) as i32 != 0 && !(bsw > 0 && bsh > 0) {
            crate::platform::ferrisma_assert_fail(
                b"bsw > 0 && bsh > 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                    as *const core::ffi::c_char,
                1110 as u32,
                (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                    *b"read_tx_size_vartx\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let mut row: i32 = 0;
        while row < tx_size_high_unit[tx_size as usize] {
            let mut col: i32 = 0;
            while col < tx_size_wide_unit[tx_size as usize] {
                let offsetr: i32 = blk_row + row;
                let offsetc: i32 = blk_col + col;
                read_tx_size_vartx(xd, mbmi, sub_txs, depth + 1, offsetr, offsetc, r);
                col += bsw;
            }
            row += bsh;
        }
    } else {
        set_inter_tx_size(
            mbmi,
            stride_log2,
            tx_w_log2,
            tx_h_log2,
            txs as i32,
            tx_size as i32,
            tx_size as i32,
            blk_row,
            blk_col,
        );
        (*mbmi).tx_size = tx_size;
        txfm_partition_update(
            ((*xd).above_txfm_context).offset(blk_col as isize),
            ((*xd).left_txfm_context).offset(blk_row as isize),
            tx_size,
            tx_size,
        );
    };
}
unsafe extern "C-unwind" fn read_selected_tx_size(
    xd: *const MACROBLOCKD,
    r: *mut aom_reader,
) -> TX_SIZE {
    let bsize: BLOCK_SIZE = (**((*xd).mi).offset(0)).bsize;
    let tx_size_cat: i32 = bsize_to_tx_size_cat(bsize) as i32;
    let max_depths: i32 = bsize_to_max_depth(bsize) as i32;
    let ctx: i32 = get_tx_size_context(xd) as i32;
    let ec_ctx: *mut FRAME_CONTEXT = (*xd).tile_ctx;
    let depth: i32 = aom_read_symbol_(
        r,
        ((*ec_ctx).tx_size_cdf[tx_size_cat as usize][ctx as usize]).as_mut_ptr(),
        max_depths + 1,
    ) as i32;
    if cfg!(debug_assertions) as i32 != 0 && !(depth >= 0 && depth <= max_depths) {
        crate::platform::ferrisma_assert_fail(
            b"depth >= 0 && depth <= max_depths\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            1138 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"read_selected_tx_size\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let tx_size: TX_SIZE = depth_to_tx_size(depth, bsize) as TX_SIZE;
    return tx_size;
}
unsafe extern "C-unwind" fn read_tx_size(
    xd: *const MACROBLOCKD,
    tx_mode: TX_MODE,
    is_inter: i32,
    allow_select_inter: i32,
    r: *mut aom_reader,
) -> TX_SIZE {
    let bsize: BLOCK_SIZE = (**((*xd).mi).offset(0)).bsize;
    if (*xd).lossless[(**((*xd).mi).offset(0)).segment_id() as usize] != 0 {
        return TX_4X4 as i32 as TX_SIZE;
    }
    if block_signals_txsize(bsize) != 0 {
        if (is_inter == 0 || allow_select_inter != 0) && tx_mode as i32 == TX_MODE_SELECT as i32 {
            let coded_tx_size: TX_SIZE = read_selected_tx_size(xd, r) as TX_SIZE;
            return coded_tx_size;
        } else {
            return tx_size_from_tx_mode(bsize, tx_mode);
        }
    } else {
        if cfg!(debug_assertions) as i32 != 0
            && !(!(tx_mode as i32 == ONLY_4X4 as i32) || bsize as i32 == BLOCK_4X4 as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"IMPLIES(tx_mode == ONLY_4X4, bsize == BLOCK_4X4)\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                    as *const core::ffi::c_char,
                1157 as u32,
                (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(*b"read_tx_size\0"))
                    .as_ptr(),
            );
        } else {
        };
        return max_txsize_rect_lookup[bsize as usize];
    };
}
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
    let dcb: *mut DecoderCodingBlock = &raw mut (*td).dcb;
    let xd: *mut MACROBLOCKD = &raw mut (*dcb).xd;
    decode_mbmi_block(pbi, dcb, mi_row, mi_col, r, partition, bsize);
    av1_visit_palette(pbi, xd, r, Some(av1_decode_palette_tokens));
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let inter_block_tx: i32 = (is_inter_block(mbmi) != 0 || is_intrabc_block(mbmi) != 0) as i32;
    if (*cm).features.tx_mode as i32 == TX_MODE_SELECT as i32
        && block_signals_txsize(bsize) != 0
        && (*mbmi).skip_txfm == 0
        && inter_block_tx != 0
        && (*xd).lossless[(*mbmi).segment_id() as usize] == 0
    {
        let max_tx_size: TX_SIZE = max_txsize_rect_lookup[bsize as usize];
        let bh: i32 = tx_size_high_unit[max_tx_size as usize];
        let bw: i32 = tx_size_wide_unit[max_tx_size as usize];
        let width: i32 = mi_size_wide[bsize as usize] as i32;
        let height: i32 = mi_size_high[bsize as usize] as i32;
        let mut idy: i32 = 0;
        while idy < height {
            let mut idx: i32 = 0;
            while idx < width {
                read_tx_size_vartx(xd, mbmi, max_tx_size, 0, idy, idx, r);
                idx += bw;
            }
            idy += bh;
        }
    } else {
        (*mbmi).tx_size = read_tx_size(
            xd,
            (*cm).features.tx_mode,
            inter_block_tx,
            ((*mbmi).skip_txfm == 0) as i32,
            r,
        );
        if inter_block_tx != 0 {
            memset(
                ((*mbmi).inter_tx_size).as_mut_ptr() as *mut core::ffi::c_void,
                (*mbmi).tx_size as i32,
                ::core::mem::size_of::<[TX_SIZE; 16]>() as usize,
            );
        }
        set_txfm_ctxs(
            (*mbmi).tx_size,
            (*xd).width as i32,
            (*xd).height as i32,
            ((*mbmi).skip_txfm as i32 != 0 && is_inter_block(mbmi) != 0) as i32,
            xd,
        );
    }
    if (*cm).delta_q_info.delta_q_present_flag != 0 {
        let mut i: i32 = 0;
        while i < MAX_SEGMENTS {
            let current_qindex: i32 =
                av1_get_qindex(&raw mut (*cm).seg, i, (*xd).current_base_qindex) as i32;
            let quant_params: *const CommonQuantParams = &raw mut (*cm).quant_params;
            let mut j: i32 = 0;
            while j < num_planes {
                let dc_delta_q: i32 = if j == 0 {
                    (*quant_params).y_dc_delta_q
                } else if j == 1 {
                    (*quant_params).u_dc_delta_q
                } else {
                    (*quant_params).v_dc_delta_q
                };
                let ac_delta_q: i32 = if j == 0 {
                    0
                } else if j == 1 {
                    (*quant_params).u_ac_delta_q
                } else {
                    (*quant_params).v_ac_delta_q
                };
                (*xd).plane[j as usize].seg_dequant_QTX[i as usize][0] =
                    av1_dc_quant_QTX(current_qindex, dc_delta_q, (*(*cm).seq_params).bit_depth);
                (*xd).plane[j as usize].seg_dequant_QTX[i as usize][1] =
                    av1_ac_quant_QTX(current_qindex, ac_delta_q, (*(*cm).seq_params).bit_depth);
                j += 1;
            }
            i += 1;
        }
    }
    if (*mbmi).skip_txfm != 0 {
        av1_reset_entropy_context(xd, bsize, num_planes);
    }
    decode_token_recon_block(pbi, td, r, bsize);
}
#[inline]
unsafe extern "C-unwind" fn set_offsets_for_pred_and_recon(
    pbi: *mut AV1Decoder,
    td: *mut ThreadData,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
) {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let mi_params: *const CommonModeInfoParams = &raw mut (*cm).mi_params;
    let dcb: *mut DecoderCodingBlock = &raw mut (*td).dcb;
    let xd: *mut MACROBLOCKD = &raw mut (*dcb).xd;
    let bw: i32 = mi_size_wide[bsize as usize] as i32;
    let bh: i32 = mi_size_high[bsize as usize] as i32;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let offset: i32 = mi_row * (*mi_params).mi_stride + mi_col;
    let tile: *const TileInfo = &raw mut (*xd).tile;
    (*xd).mi = ((*mi_params).mi_grid_base).offset(offset as isize);
    (*xd).tx_type_map = &raw mut *((*mi_params).tx_type_map)
        .offset((mi_row * (*mi_params).mi_stride + mi_col) as isize)
        as *mut TX_TYPE as *mut u8;
    (*xd).tx_type_map_stride = (*mi_params).mi_stride;
    set_plane_n4(xd, bw, bh, num_planes);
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
        ((*xd).plane).as_mut_ptr(),
        bsize,
        &raw mut (*(*cm).cur_frame).buf,
        mi_row,
        mi_col,
        0,
        num_planes,
    );
}
#[inline]
unsafe extern "C-unwind" fn decode_block(
    pbi: *mut AV1Decoder,
    td: *mut ThreadData,
    mi_row: i32,
    mi_col: i32,
    r: *mut aom_reader,
    partition: PARTITION_TYPE,
    bsize: BLOCK_SIZE,
) {
    set_offsets_for_pred_and_recon(pbi, td, mi_row, mi_col, bsize);
    decode_token_recon_block(pbi, td, r, bsize);
}
unsafe extern "C-unwind" fn read_partition(
    xd: *mut MACROBLOCKD,
    mi_row: i32,
    mi_col: i32,
    r: *mut aom_reader,
    has_rows: i32,
    has_cols: i32,
    bsize: BLOCK_SIZE,
) -> PARTITION_TYPE {
    let ctx: i32 = partition_plane_context(xd, mi_row, mi_col, bsize) as i32;
    let ec_ctx: *mut FRAME_CONTEXT = (*xd).tile_ctx;
    if has_rows == 0 && has_cols == 0 {
        return PARTITION_SPLIT as i32 as PARTITION_TYPE;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(ctx >= 0) {
        crate::platform::ferrisma_assert_fail(
            b"ctx >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            1274 as u32,
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"read_partition\0"))
                .as_ptr(),
        );
    } else {
    };
    let partition_cdf: *mut aom_cdf_prob = ((*ec_ctx).partition_cdf[ctx as usize]).as_mut_ptr();
    if has_rows != 0 && has_cols != 0 {
        return aom_read_symbol_(r, partition_cdf, partition_cdf_length(bsize)) as PARTITION_TYPE;
    } else if has_rows == 0 && has_cols != 0 {
        if cfg!(debug_assertions) as i32 != 0 && !(bsize as i32 > BLOCK_8X8 as i32) {
            crate::platform::ferrisma_assert_fail(
                b"bsize > BLOCK_8X8\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                    as *const core::ffi::c_char,
                1280 as u32,
                (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"read_partition\0"))
                    .as_ptr(),
            );
        } else {
        };
        let mut cdf: [aom_cdf_prob; 2] = [0; 2];
        partition_gather_vert_alike(cdf.as_mut_ptr(), partition_cdf, bsize);
        if cfg!(debug_assertions) as i32 != 0 && !(cdf[1] as i32 == (1 << 15) - (1 << 15)) {
            crate::platform::ferrisma_assert_fail(
                b"cdf[1] == AOM_ICDF(CDF_PROB_TOP)\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                    as *const core::ffi::c_char,
                1283 as u32,
                (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"read_partition\0"))
                    .as_ptr(),
            );
        } else {
        };
        return (if aom_read_cdf_(r, cdf.as_mut_ptr(), 2) != 0 {
            PARTITION_SPLIT as i32
        } else {
            PARTITION_HORZ as i32
        }) as PARTITION_TYPE;
    } else {
        if cfg!(debug_assertions) as i32 != 0 && !(has_rows != 0 && has_cols == 0) {
            crate::platform::ferrisma_assert_fail(
                b"has_rows && !has_cols\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                    as *const core::ffi::c_char,
                1286 as u32,
                (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"read_partition\0"))
                    .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0 && !(bsize as i32 > BLOCK_8X8 as i32) {
            crate::platform::ferrisma_assert_fail(
                b"bsize > BLOCK_8X8\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                    as *const core::ffi::c_char,
                1287 as u32,
                (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"read_partition\0"))
                    .as_ptr(),
            );
        } else {
        };
        let mut cdf_0: [aom_cdf_prob; 2] = [0; 2];
        partition_gather_horz_alike(cdf_0.as_mut_ptr(), partition_cdf, bsize);
        if cfg!(debug_assertions) as i32 != 0 && !(cdf_0[1] as i32 == (1 << 15) - (1 << 15)) {
            crate::platform::ferrisma_assert_fail(
                b"cdf[1] == AOM_ICDF(CDF_PROB_TOP)\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                    as *const core::ffi::c_char,
                1290 as u32,
                (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"read_partition\0"))
                    .as_ptr(),
            );
        } else {
        };
        return (if aom_read_cdf_(r, cdf_0.as_mut_ptr(), 2) != 0 {
            PARTITION_SPLIT as i32
        } else {
            PARTITION_VERT as i32
        }) as PARTITION_TYPE;
    };
}
#[inline]
unsafe extern "C-unwind" fn decode_partition(
    pbi: *mut AV1Decoder,
    td: *mut ThreadData,
    mi_row: i32,
    mi_col: i32,
    reader: *mut aom_reader,
    bsize: BLOCK_SIZE,
    parse_decode_flag: i32,
) {
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            1299 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"decode_partition\0"))
                .as_ptr(),
        );
    } else {
    };
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let dcb: *mut DecoderCodingBlock = &raw mut (*td).dcb;
    let xd: *mut MACROBLOCKD = &raw mut (*dcb).xd;
    let bw: i32 = mi_size_wide[bsize as usize] as i32;
    let hbs: i32 = bw >> 1;
    let mut partition: PARTITION_TYPE = 0;
    let mut subsize: BLOCK_SIZE = BLOCK_4X4;
    let quarter_step: i32 = bw / 4;
    let bsize2: BLOCK_SIZE = get_partition_subsize(bsize, PARTITION_SPLIT as i32 as PARTITION_TYPE);
    let has_rows: i32 = (mi_row + hbs < (*cm).mi_params.mi_rows) as i32;
    let has_cols: i32 = (mi_col + hbs < (*cm).mi_params.mi_cols) as i32;
    if mi_row >= (*cm).mi_params.mi_rows || mi_col >= (*cm).mi_params.mi_cols {
        return;
    }
    static block_visit: [block_visitor_fn_t; 4] = [
        None,
        Some(parse_decode_block),
        Some(decode_block),
        Some(parse_decode_block),
    ];
    if parse_decode_flag & 1 != 0 {
        let num_planes: i32 = av1_num_planes(cm) as i32;
        let mut plane: i32 = 0;
        while plane < num_planes {
            let mut rcol0: i32 = 0;
            let mut rcol1: i32 = 0;
            let mut rrow0: i32 = 0;
            let mut rrow1: i32 = 0;
            if !((*cm).rst_info[plane as usize].frame_restoration_type as u32
                == RESTORE_NONE as i32 as u32)
            {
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
                    let rstride: i32 = (*cm).rst_info[plane as usize].horz_units;
                    let mut rrow: i32 = rrow0;
                    while rrow < rrow1 {
                        let mut rcol: i32 = rcol0;
                        while rcol < rcol1 {
                            let runit_idx: i32 = rcol + rrow * rstride;
                            loop_restoration_read_sb_coeffs(cm, xd, reader, plane, runit_idx);
                            rcol += 1;
                        }
                        rrow += 1;
                    }
                }
            }
            plane += 1;
        }
        partition = (if (bsize as i32) < BLOCK_8X8 as i32 {
            PARTITION_NONE as i32
        } else {
            read_partition(xd, mi_row, mi_col, reader, has_rows, has_cols, bsize) as i32
        }) as PARTITION_TYPE;
    } else {
        partition = get_partition(cm, mi_row, mi_col, bsize);
    }
    subsize = get_partition_subsize(bsize, partition);
    if subsize as i32 == BLOCK_INVALID as i32 {
        (*xd).mi_row = mi_row;
        aom_internal_error(
            (*xd).error_info,
            AOM_CODEC_CORRUPT_FRAME,
            b"Partition is invalid for block size %dx%d\0" as *const u8 as *const core::ffi::c_char,
            block_size_wide[bsize as usize] as i32,
            block_size_high[bsize as usize] as i32,
        );
    }
    let pd_u: *const macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(1) as *mut macroblockd_plane;
    if get_plane_block_size(subsize, (*pd_u).subsampling_x, (*pd_u).subsampling_y) as i32
        == BLOCK_INVALID as i32
    {
        (*xd).mi_row = mi_row;
        aom_internal_error(
            (*xd).error_info,
            AOM_CODEC_CORRUPT_FRAME,
            b"Block size %dx%d invalid with this subsampling mode\0" as *const u8
                as *const core::ffi::c_char,
            block_size_wide[subsize as usize] as i32,
            block_size_high[subsize as usize] as i32,
        );
    }
    match partition as i32 {
        0 => {
            (block_visit[parse_decode_flag as usize]).expect("non-null function pointer")(
                pbi, td, mi_row, mi_col, reader, partition, subsize,
            );
        }
        1 => {
            (block_visit[parse_decode_flag as usize]).expect("non-null function pointer")(
                pbi, td, mi_row, mi_col, reader, partition, subsize,
            );
            if has_rows != 0 {
                (block_visit[parse_decode_flag as usize]).expect("non-null function pointer")(
                    pbi,
                    td,
                    mi_row + hbs,
                    mi_col,
                    reader,
                    partition,
                    subsize,
                );
            }
        }
        2 => {
            (block_visit[parse_decode_flag as usize]).expect("non-null function pointer")(
                pbi, td, mi_row, mi_col, reader, partition, subsize,
            );
            if has_cols != 0 {
                (block_visit[parse_decode_flag as usize]).expect("non-null function pointer")(
                    pbi,
                    td,
                    mi_row,
                    mi_col + hbs,
                    reader,
                    partition,
                    subsize,
                );
            }
        }
        3 => {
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
        4 => {
            (block_visit[parse_decode_flag as usize]).expect("non-null function pointer")(
                pbi, td, mi_row, mi_col, reader, partition, bsize2,
            );
            (block_visit[parse_decode_flag as usize]).expect("non-null function pointer")(
                pbi,
                td,
                mi_row,
                mi_col + hbs,
                reader,
                partition,
                bsize2,
            );
            (block_visit[parse_decode_flag as usize]).expect("non-null function pointer")(
                pbi,
                td,
                mi_row + hbs,
                mi_col,
                reader,
                partition,
                subsize,
            );
        }
        5 => {
            (block_visit[parse_decode_flag as usize]).expect("non-null function pointer")(
                pbi, td, mi_row, mi_col, reader, partition, subsize,
            );
            (block_visit[parse_decode_flag as usize]).expect("non-null function pointer")(
                pbi,
                td,
                mi_row + hbs,
                mi_col,
                reader,
                partition,
                bsize2,
            );
            (block_visit[parse_decode_flag as usize]).expect("non-null function pointer")(
                pbi,
                td,
                mi_row + hbs,
                mi_col + hbs,
                reader,
                partition,
                bsize2,
            );
        }
        6 => {
            (block_visit[parse_decode_flag as usize]).expect("non-null function pointer")(
                pbi, td, mi_row, mi_col, reader, partition, bsize2,
            );
            (block_visit[parse_decode_flag as usize]).expect("non-null function pointer")(
                pbi,
                td,
                mi_row + hbs,
                mi_col,
                reader,
                partition,
                bsize2,
            );
            (block_visit[parse_decode_flag as usize]).expect("non-null function pointer")(
                pbi,
                td,
                mi_row,
                mi_col + hbs,
                reader,
                partition,
                subsize,
            );
        }
        7 => {
            (block_visit[parse_decode_flag as usize]).expect("non-null function pointer")(
                pbi, td, mi_row, mi_col, reader, partition, subsize,
            );
            (block_visit[parse_decode_flag as usize]).expect("non-null function pointer")(
                pbi,
                td,
                mi_row,
                mi_col + hbs,
                reader,
                partition,
                bsize2,
            );
            (block_visit[parse_decode_flag as usize]).expect("non-null function pointer")(
                pbi,
                td,
                mi_row + hbs,
                mi_col + hbs,
                reader,
                partition,
                bsize2,
            );
        }
        8 => {
            let mut i: i32 = 0;
            while i < 4 {
                let this_mi_row: i32 = mi_row + i * quarter_step;
                if i > 0 && this_mi_row >= (*cm).mi_params.mi_rows {
                    break;
                }
                (block_visit[parse_decode_flag as usize]).expect("non-null function pointer")(
                    pbi,
                    td,
                    this_mi_row,
                    mi_col,
                    reader,
                    partition,
                    subsize,
                );
                i += 1;
            }
        }
        9 => {
            let mut i_0: i32 = 0;
            while i_0 < 4 {
                let this_mi_col: i32 = mi_col + i_0 * quarter_step;
                if i_0 > 0 && this_mi_col >= (*cm).mi_params.mi_cols {
                    break;
                }
                (block_visit[parse_decode_flag as usize]).expect("non-null function pointer")(
                    pbi,
                    td,
                    mi_row,
                    this_mi_col,
                    reader,
                    partition,
                    subsize,
                );
                i_0 += 1;
            }
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"Invalid partition type\"\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1432 as u32,
                    (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                        *b"decode_partition\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
    }
    if parse_decode_flag & 1 != 0 {
        update_ext_partition_context(xd, mi_row, mi_col, subsize, bsize, partition);
    }
}
#[inline]
unsafe extern "C-unwind" fn setup_bool_decoder(
    xd: *mut MACROBLOCKD,
    data: *const u8,
    data_end: *const u8,
    read_size: usize,
    error_info: *mut aom_internal_error_info,
    r: *mut aom_reader,
    allow_update_cdf: u8,
) {
    if read_is_valid(data, read_size, data_end) == 0 {
        (*xd).mi_row = (*xd).tile.mi_row_start;
        aom_internal_error(
            error_info,
            AOM_CODEC_CORRUPT_FRAME,
            b"Truncated packet or corrupt tile length\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    if aom_reader_init(r, data, read_size) != 0 {
        (*xd).mi_row = (*xd).tile.mi_row_start;
        aom_internal_error(
            error_info,
            AOM_CODEC_MEM_ERROR,
            b"Failed to allocate bool decoder %d\0" as *const u8 as *const core::ffi::c_char,
            1,
        );
    }
    (*r).allow_update_cdf = allow_update_cdf;
}
#[inline]
unsafe extern "C-unwind" fn setup_segmentation(cm: *mut AV1_COMMON, rb: *mut aom_read_bit_buffer) {
    let seg: *mut segmentation = &raw mut (*cm).seg;
    (*seg).update_map = 0 as u8;
    (*seg).update_data = 0 as u8;
    (*seg).temporal_update = 0 as u8;
    (*seg).enabled = aom_rb_read_bit(rb) as u8;
    if (*seg).enabled == 0 {
        if !((*(*cm).cur_frame).seg_map).is_null() {
            memset(
                (*(*cm).cur_frame).seg_map as *mut core::ffi::c_void,
                0,
                ((*(*cm).cur_frame).mi_rows * (*(*cm).cur_frame).mi_cols) as usize,
            );
        }
        memset(
            seg as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<segmentation>() as usize,
        );
        segfeatures_copy(&raw mut (*(*cm).cur_frame).seg, seg);
        return;
    }
    if (*cm).seg.enabled as i32 != 0
        && !((*cm).prev_frame).is_null()
        && (*cm).mi_params.mi_rows == (*(*cm).prev_frame).mi_rows
        && (*cm).mi_params.mi_cols == (*(*cm).prev_frame).mi_cols
    {
        (*cm).last_frame_seg_map = (*(*cm).prev_frame).seg_map;
    } else {
        (*cm).last_frame_seg_map = 0 as *mut u8;
    }
    if (*cm).features.primary_ref_frame == PRIMARY_REF_NONE {
        (*seg).update_map = 1 as u8;
        (*seg).temporal_update = 0 as u8;
        (*seg).update_data = 1 as u8;
    } else {
        (*seg).update_map = aom_rb_read_bit(rb) as u8;
        if (*seg).update_map != 0 {
            (*seg).temporal_update = aom_rb_read_bit(rb) as u8;
        } else {
            (*seg).temporal_update = 0 as u8;
        }
        (*seg).update_data = aom_rb_read_bit(rb) as u8;
    }
    if (*seg).update_data != 0 {
        av1_clearall_segfeatures(seg);
        let mut i: i32 = 0;
        while i < MAX_SEGMENTS {
            let mut j: i32 = 0;
            while j < SEG_LVL_MAX as i32 {
                let mut data: i32 = 0;
                let feature_enabled: i32 = aom_rb_read_bit(rb) as i32;
                if feature_enabled != 0 {
                    av1_enable_segfeature(seg, i, j as SEG_LVL_FEATURES);
                    let data_max: i32 = av1_seg_feature_data_max(j as SEG_LVL_FEATURES) as i32;
                    let data_min: i32 = -data_max;
                    let ubits: i32 = get_unsigned_bits(data_max as u32) as i32;
                    if av1_is_segfeature_signed(j as SEG_LVL_FEATURES) != 0 {
                        data = aom_rb_read_inv_signed_literal(rb, ubits);
                    } else {
                        data = aom_rb_read_literal(rb, ubits);
                    }
                    data = clamp(data, data_min, data_max);
                }
                av1_set_segdata(seg, i, j as SEG_LVL_FEATURES, data);
                j += 1;
            }
            i += 1;
        }
        av1_calculate_segdata(seg);
    } else if !((*cm).prev_frame).is_null() {
        segfeatures_copy(seg, &raw mut (*(*cm).prev_frame).seg);
    }
    segfeatures_copy(&raw mut (*(*cm).cur_frame).seg, seg);
}
#[inline]
unsafe extern "C-unwind" fn decode_restoration_mode(
    cm: *mut AV1_COMMON,
    rb: *mut aom_read_bit_buffer,
) {
    if cfg!(debug_assertions) as i32 != 0 && (*cm).features.all_lossless {
        crate::platform::ferrisma_assert_fail(
            b"!cm->features.all_lossless\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            1550 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"decode_restoration_mode\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let num_planes: i32 = av1_num_planes(cm) as i32;
    if (*cm).features.allow_intrabc {
        return;
    }
    let mut all_none: i32 = 1;
    let mut chroma_none: i32 = 1;
    let mut p: i32 = 0;
    while p < num_planes {
        let rsi: *mut RestorationInfo =
            &raw mut *((*cm).rst_info).as_mut_ptr().offset(p as isize) as *mut RestorationInfo;
        if aom_rb_read_bit(rb) != 0 {
            (*rsi).frame_restoration_type = (if aom_rb_read_bit(rb) != 0 {
                RESTORE_SGRPROJ as i32
            } else {
                RESTORE_WIENER as i32
            }) as RestorationType;
        } else {
            (*rsi).frame_restoration_type = (if aom_rb_read_bit(rb) != 0 {
                RESTORE_SWITCHABLE as i32
            } else {
                RESTORE_NONE as i32
            }) as RestorationType;
        }
        if (*rsi).frame_restoration_type as u32 != RESTORE_NONE as i32 as u32 {
            all_none = 0;
            chroma_none &= (p == 0) as i32;
        }
        p += 1;
    }
    if all_none == 0 {
        if cfg!(debug_assertions) as i32 != 0
            && !((*(*cm).seq_params).sb_size as i32 == BLOCK_64X64 as i32
                || (*(*cm).seq_params).sb_size as i32 == BLOCK_128X128 as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"cm->seq_params->sb_size == BLOCK_64X64 || cm->seq_params->sb_size == BLOCK_128X128\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                    as *const core::ffi::c_char,
                1570 as u32,
                (::core::mem::transmute::<
                    [u8; 24],
                    [core::ffi::c_char; 24],
                >(*b"decode_restoration_mode\0"))
                    .as_ptr(),
            );
        } else {
        };
        let sb_size: i32 = if (*(*cm).seq_params).sb_size as i32 == BLOCK_128X128 as i32 {
            128
        } else {
            64
        };
        let mut p_0: i32 = 0;
        while p_0 < num_planes {
            (*cm).rst_info[p_0 as usize].restoration_unit_size = sb_size;
            p_0 += 1;
        }
        let rsi_0: *mut RestorationInfo =
            &raw mut *((*cm).rst_info).as_mut_ptr().offset(0) as *mut RestorationInfo;
        if sb_size == 64 {
            (*rsi_0).restoration_unit_size <<= aom_rb_read_bit(rb);
        }
        if (*rsi_0).restoration_unit_size > 64 {
            (*rsi_0).restoration_unit_size <<= aom_rb_read_bit(rb);
        }
    } else {
        let size: i32 = RESTORATION_UNITSIZE_MAX;
        let mut p_1: i32 = 0;
        while p_1 < num_planes {
            (*cm).rst_info[p_1 as usize].restoration_unit_size = size;
            p_1 += 1;
        }
    }
    if num_planes > 1 {
        let s: i32 = if (*(*cm).seq_params).subsampling_x < (*(*cm).seq_params).subsampling_y {
            (*(*cm).seq_params).subsampling_x
        } else {
            (*(*cm).seq_params).subsampling_y
        };
        if s != 0 && chroma_none == 0 {
            (*cm).rst_info[1].restoration_unit_size =
                (*cm).rst_info[0].restoration_unit_size >> aom_rb_read_bit(rb) * s;
        } else {
            (*cm).rst_info[1].restoration_unit_size = (*cm).rst_info[0].restoration_unit_size;
        }
        (*cm).rst_info[2].restoration_unit_size = (*cm).rst_info[1].restoration_unit_size;
    }
}
#[inline]
unsafe extern "C-unwind" fn read_wiener_filter(
    wiener_win: i32,
    wiener_info: *mut WienerInfo,
    ref_wiener_info: *mut WienerInfo,
    rb: *mut aom_reader,
) {
    memset(
        ((*wiener_info).vfilter).as_mut_ptr() as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<InterpKernel>() as usize,
    );
    memset(
        ((*wiener_info).hfilter).as_mut_ptr() as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<InterpKernel>() as usize,
    );
    if wiener_win == WIENER_WIN {
        (*wiener_info).vfilter[(WIENER_WIN - 1) as usize] = (aom_read_primitive_refsubexpfin_(
            rb,
            (3 - 1 + (1 << 4) / 2 - (3 - (1 << 4) / 2) + 1) as u16,
            1 as u16,
            ((*ref_wiener_info).vfilter[0] as i32 - (3 - (1 << 4) / 2)) as u16,
        ) as i32
            + WIENER_FILT_TAP0_MINV)
            as i16;
        (*wiener_info).vfilter[0] = (*wiener_info).vfilter[(WIENER_WIN - 1) as usize];
    } else {
        (*wiener_info).vfilter[(WIENER_WIN - 1) as usize] = 0 as i16;
        (*wiener_info).vfilter[0] = (*wiener_info).vfilter[(WIENER_WIN - 1) as usize];
    }
    (*wiener_info).vfilter[(WIENER_WIN - 2) as usize] = (aom_read_primitive_refsubexpfin_(
        rb,
        (-7 - 1 + (1 << 5) / 2 - (-7 - (1 << 5) / 2) + 1) as u16,
        2 as u16,
        ((*ref_wiener_info).vfilter[1] as i32 - (-7 - (1 << 5) / 2)) as u16,
    ) as i32
        + WIENER_FILT_TAP1_MINV) as i16;
    (*wiener_info).vfilter[1] = (*wiener_info).vfilter[(WIENER_WIN - 2) as usize];
    (*wiener_info).vfilter[(WIENER_WIN - 3) as usize] = (aom_read_primitive_refsubexpfin_(
        rb,
        (15 - 1 + (1 << 6) / 2 - (15 - (1 << 6) / 2) + 1) as u16,
        3 as u16,
        ((*ref_wiener_info).vfilter[2] as i32 - (15 - (1 << 6) / 2)) as u16,
    ) as i32
        + WIENER_FILT_TAP2_MINV) as i16;
    (*wiener_info).vfilter[2] = (*wiener_info).vfilter[(WIENER_WIN - 3) as usize];
    (*wiener_info).vfilter[WIENER_HALFWIN as usize] =
        (-2 * ((*wiener_info).vfilter[0] as i32
            + (*wiener_info).vfilter[1] as i32
            + (*wiener_info).vfilter[2] as i32)) as i16;
    if wiener_win == WIENER_WIN {
        (*wiener_info).hfilter[(WIENER_WIN - 1) as usize] = (aom_read_primitive_refsubexpfin_(
            rb,
            (3 - 1 + (1 << 4) / 2 - (3 - (1 << 4) / 2) + 1) as u16,
            1 as u16,
            ((*ref_wiener_info).hfilter[0] as i32 - (3 - (1 << 4) / 2)) as u16,
        ) as i32
            + WIENER_FILT_TAP0_MINV)
            as i16;
        (*wiener_info).hfilter[0] = (*wiener_info).hfilter[(WIENER_WIN - 1) as usize];
    } else {
        (*wiener_info).hfilter[(WIENER_WIN - 1) as usize] = 0 as i16;
        (*wiener_info).hfilter[0] = (*wiener_info).hfilter[(WIENER_WIN - 1) as usize];
    }
    (*wiener_info).hfilter[(WIENER_WIN - 2) as usize] = (aom_read_primitive_refsubexpfin_(
        rb,
        (-7 - 1 + (1 << 5) / 2 - (-7 - (1 << 5) / 2) + 1) as u16,
        2 as u16,
        ((*ref_wiener_info).hfilter[1] as i32 - (-7 - (1 << 5) / 2)) as u16,
    ) as i32
        + WIENER_FILT_TAP1_MINV) as i16;
    (*wiener_info).hfilter[1] = (*wiener_info).hfilter[(WIENER_WIN - 2) as usize];
    (*wiener_info).hfilter[(WIENER_WIN - 3) as usize] = (aom_read_primitive_refsubexpfin_(
        rb,
        (15 - 1 + (1 << 6) / 2 - (15 - (1 << 6) / 2) + 1) as u16,
        3 as u16,
        ((*ref_wiener_info).hfilter[2] as i32 - (15 - (1 << 6) / 2)) as u16,
    ) as i32
        + WIENER_FILT_TAP2_MINV) as i16;
    (*wiener_info).hfilter[2] = (*wiener_info).hfilter[(WIENER_WIN - 3) as usize];
    (*wiener_info).hfilter[WIENER_HALFWIN as usize] =
        (-2 * ((*wiener_info).hfilter[0] as i32
            + (*wiener_info).hfilter[1] as i32
            + (*wiener_info).hfilter[2] as i32)) as i16;
    *ref_wiener_info = *wiener_info;
}
#[inline]
unsafe extern "C-unwind" fn read_sgrproj_filter(
    sgrproj_info: *mut SgrprojInfo,
    ref_sgrproj_info: *mut SgrprojInfo,
    rb: *mut aom_reader,
) {
    (*sgrproj_info).ep = aom_read_literal_(rb, 4);
    let params: *const sgr_params_type =
        &*av1_sgr_params.as_ptr().offset((*sgrproj_info).ep as isize) as *const sgr_params_type;
    if (*params).r[0] == 0 {
        (*sgrproj_info).xqd[0] = 0;
        (*sgrproj_info).xqd[1] = aom_read_primitive_refsubexpfin_(
            rb,
            (-(1 << 7) / 4 + (1 << 7) - 1 - -(1 << 7) / 4 + 1) as u16,
            4 as u16,
            ((*ref_sgrproj_info).xqd[1] - -(1 << 7) / 4) as u16,
        ) as i32
            + SGRPROJ_PRJ_MIN1;
    } else if (*params).r[1] == 0 {
        (*sgrproj_info).xqd[0] = aom_read_primitive_refsubexpfin_(
            rb,
            (-(1 << 7) * 3 / 4 + (1 << 7) - 1 - -(1 << 7) * 3 / 4 + 1) as u16,
            4 as u16,
            ((*ref_sgrproj_info).xqd[0] - -(1 << 7) * 3 / 4) as u16,
        ) as i32
            + SGRPROJ_PRJ_MIN0;
        (*sgrproj_info).xqd[1] = clamp(
            (1 << SGRPROJ_PRJ_BITS) - (*sgrproj_info).xqd[0],
            SGRPROJ_PRJ_MIN1,
            SGRPROJ_PRJ_MAX1,
        );
    } else {
        (*sgrproj_info).xqd[0] = aom_read_primitive_refsubexpfin_(
            rb,
            (-(1 << 7) * 3 / 4 + (1 << 7) - 1 - -(1 << 7) * 3 / 4 + 1) as u16,
            4 as u16,
            ((*ref_sgrproj_info).xqd[0] - -(1 << 7) * 3 / 4) as u16,
        ) as i32
            + SGRPROJ_PRJ_MIN0;
        (*sgrproj_info).xqd[1] = aom_read_primitive_refsubexpfin_(
            rb,
            (-(1 << 7) / 4 + (1 << 7) - 1 - -(1 << 7) / 4 + 1) as u16,
            4 as u16,
            ((*ref_sgrproj_info).xqd[1] - -(1 << 7) / 4) as u16,
        ) as i32
            + SGRPROJ_PRJ_MIN1;
    }
    *ref_sgrproj_info = *sgrproj_info;
}
#[inline]
unsafe extern "C-unwind" fn loop_restoration_read_sb_coeffs(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    r: *mut aom_reader,
    plane: i32,
    runit_idx: i32,
) {
    let rsi: *const RestorationInfo =
        &*((*cm).rst_info).as_ptr().offset(plane as isize) as *const RestorationInfo;
    let rui: *mut RestorationUnitInfo =
        &raw mut *((*rsi).unit_info).offset(runit_idx as isize) as *mut RestorationUnitInfo;
    if cfg!(debug_assertions) as i32 != 0
        && !((*rsi).frame_restoration_type as u32 != RESTORE_NONE as i32 as u32)
    {
        crate::platform::ferrisma_assert_fail(
            b"rsi->frame_restoration_type != RESTORE_NONE\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            1708 as u32,
            (::core::mem::transmute::<[u8; 32], [core::ffi::c_char; 32]>(
                *b"loop_restoration_read_sb_coeffs\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && (*cm).features.all_lossless {
        crate::platform::ferrisma_assert_fail(
            b"!cm->features.all_lossless\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            1710 as u32,
            (::core::mem::transmute::<[u8; 32], [core::ffi::c_char; 32]>(
                *b"loop_restoration_read_sb_coeffs\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let wiener_win: i32 = if plane > 0 {
        WIENER_WIN_CHROMA
    } else {
        WIENER_WIN
    };
    let wiener_info: *mut WienerInfo = ((*xd).wiener_info).as_mut_ptr().offset(plane as isize);
    let sgrproj_info: *mut SgrprojInfo = ((*xd).sgrproj_info).as_mut_ptr().offset(plane as isize);
    if (*rsi).frame_restoration_type as u32 == RESTORE_SWITCHABLE as i32 as u32 {
        (*rui).restoration_type = aom_read_symbol_(
            r,
            ((*(*xd).tile_ctx).switchable_restore_cdf).as_mut_ptr(),
            RESTORE_SWITCHABLE_TYPES as i32,
        ) as RestorationType;
        match (*rui).restoration_type as u32 {
            1 => {
                read_wiener_filter(wiener_win, &raw mut (*rui).wiener_info, wiener_info, r);
            }
            2 => {
                read_sgrproj_filter(&raw mut (*rui).sgrproj_info, sgrproj_info, r);
            }
            _ => {
                if cfg!(debug_assertions) as i32 != 0
                    && !((*rui).restoration_type as u32 == RESTORE_NONE as i32 as u32)
                {
                    crate::platform::ferrisma_assert_fail(
                        b"rui->restoration_type == RESTORE_NONE\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                            as *const core::ffi::c_char,
                        1727 as u32,
                        (::core::mem::transmute::<[u8; 32], [core::ffi::c_char; 32]>(
                            *b"loop_restoration_read_sb_coeffs\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
            }
        }
    } else if (*rsi).frame_restoration_type as u32 == RESTORE_WIENER as i32 as u32 {
        if aom_read_symbol_(r, ((*(*xd).tile_ctx).wiener_restore_cdf).as_mut_ptr(), 2) != 0 {
            (*rui).restoration_type = RESTORE_WIENER;
            read_wiener_filter(wiener_win, &raw mut (*rui).wiener_info, wiener_info, r);
        } else {
            (*rui).restoration_type = RESTORE_NONE;
        }
    } else if (*rsi).frame_restoration_type as u32 == RESTORE_SGRPROJ as i32 as u32 {
        if aom_read_symbol_(r, ((*(*xd).tile_ctx).sgrproj_restore_cdf).as_mut_ptr(), 2) != 0 {
            (*rui).restoration_type = RESTORE_SGRPROJ;
            read_sgrproj_filter(&raw mut (*rui).sgrproj_info, sgrproj_info, r);
        } else {
            (*rui).restoration_type = RESTORE_NONE;
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn setup_loopfilter(cm: *mut AV1_COMMON, rb: *mut aom_read_bit_buffer) {
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let lf: *mut loopfilter = &raw mut (*cm).lf;
    if (*cm).features.allow_intrabc as i32 != 0 || (*cm).features.coded_lossless as i32 != 0 {
        av1_set_default_ref_deltas(((*(*cm).cur_frame).ref_deltas).as_mut_ptr());
        av1_set_default_mode_deltas(((*(*cm).cur_frame).mode_deltas).as_mut_ptr());
        return;
    }
    if cfg!(debug_assertions) as i32 != 0 && (*cm).features.coded_lossless {
        crate::platform::ferrisma_assert_fail(
            b"!cm->features.coded_lossless\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            1757 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"setup_loopfilter\0"))
                .as_ptr(),
        );
    } else {
    };
    if !((*cm).prev_frame).is_null() {
        memcpy(
            ((*lf).ref_deltas).as_mut_ptr() as *mut core::ffi::c_void,
            ((*(*cm).prev_frame).ref_deltas).as_mut_ptr() as *const core::ffi::c_void,
            REF_FRAMES as i32 as usize,
        );
        memcpy(
            ((*lf).mode_deltas).as_mut_ptr() as *mut core::ffi::c_void,
            ((*(*cm).prev_frame).mode_deltas).as_mut_ptr() as *const core::ffi::c_void,
            MAX_MODE_LF_DELTAS as usize,
        );
    } else {
        av1_set_default_ref_deltas(((*lf).ref_deltas).as_mut_ptr());
        av1_set_default_mode_deltas(((*lf).mode_deltas).as_mut_ptr());
    }
    (*lf).filter_level[0] = aom_rb_read_literal(rb, 6);
    (*lf).filter_level[1] = aom_rb_read_literal(rb, 6);
    if num_planes > 1 {
        if (*lf).filter_level[0] != 0 || (*lf).filter_level[1] != 0 {
            (*lf).filter_level_u = aom_rb_read_literal(rb, 6);
            (*lf).filter_level_v = aom_rb_read_literal(rb, 6);
        }
    }
    (*lf).sharpness_level = aom_rb_read_literal(rb, 3);
    (*lf).mode_ref_delta_update = 0 as u8;
    (*lf).mode_ref_delta_enabled = aom_rb_read_bit(rb) as u8;
    if (*lf).mode_ref_delta_enabled != 0 {
        (*lf).mode_ref_delta_update = aom_rb_read_bit(rb) as u8;
        if (*lf).mode_ref_delta_update != 0 {
            let mut i: i32 = 0;
            while i < REF_FRAMES as i32 {
                if aom_rb_read_bit(rb) != 0 {
                    (*lf).ref_deltas[i as usize] = aom_rb_read_inv_signed_literal(rb, 6) as i8;
                }
                i += 1;
            }
            let mut i_0: i32 = 0;
            while i_0 < MAX_MODE_LF_DELTAS {
                if aom_rb_read_bit(rb) != 0 {
                    (*lf).mode_deltas[i_0 as usize] = aom_rb_read_inv_signed_literal(rb, 6) as i8;
                }
                i_0 += 1;
            }
        }
    }
    memcpy(
        ((*(*cm).cur_frame).ref_deltas).as_mut_ptr() as *mut core::ffi::c_void,
        ((*lf).ref_deltas).as_mut_ptr() as *const core::ffi::c_void,
        REF_FRAMES as i32 as usize,
    );
    memcpy(
        ((*(*cm).cur_frame).mode_deltas).as_mut_ptr() as *mut core::ffi::c_void,
        ((*lf).mode_deltas).as_mut_ptr() as *const core::ffi::c_void,
        MAX_MODE_LF_DELTAS as usize,
    );
}
#[inline]
unsafe extern "C-unwind" fn setup_cdef(cm: *mut AV1_COMMON, rb: *mut aom_read_bit_buffer) {
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let cdef_info: *mut CdefInfo = &raw mut (*cm).cdef_info;
    if (*cm).features.allow_intrabc {
        return;
    }
    (*cdef_info).cdef_damping = aom_rb_read_literal(rb, 2) + 3;
    (*cdef_info).cdef_bits = aom_rb_read_literal(rb, 2);
    (*cdef_info).nb_cdef_strengths = 1 << (*cdef_info).cdef_bits;
    let mut i: i32 = 0;
    while i < (*cdef_info).nb_cdef_strengths {
        (*cdef_info).cdef_strengths[i as usize] = aom_rb_read_literal(rb, CDEF_STRENGTH_BITS);
        (*cdef_info).cdef_uv_strengths[i as usize] = if num_planes > 1 {
            aom_rb_read_literal(rb, CDEF_STRENGTH_BITS)
        } else {
            0
        };
        i += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn read_delta_q(rb: *mut aom_read_bit_buffer) -> i32 {
    return if aom_rb_read_bit(rb) != 0 {
        aom_rb_read_inv_signed_literal(rb, 6)
    } else {
        0
    };
}
#[inline]
unsafe extern "C-unwind" fn setup_quantization(
    quant_params: *mut CommonQuantParams,
    num_planes: i32,
    separate_uv_delta_q: bool,
    rb: *mut aom_read_bit_buffer,
) {
    (*quant_params).base_qindex = aom_rb_read_literal(rb, QINDEX_BITS);
    (*quant_params).y_dc_delta_q = read_delta_q(rb);
    if num_planes > 1 {
        let mut diff_uv_delta: i32 = 0;
        if separate_uv_delta_q {
            diff_uv_delta = aom_rb_read_bit(rb);
        }
        (*quant_params).u_dc_delta_q = read_delta_q(rb);
        (*quant_params).u_ac_delta_q = read_delta_q(rb);
        if diff_uv_delta != 0 {
            (*quant_params).v_dc_delta_q = read_delta_q(rb);
            (*quant_params).v_ac_delta_q = read_delta_q(rb);
        } else {
            (*quant_params).v_dc_delta_q = (*quant_params).u_dc_delta_q;
            (*quant_params).v_ac_delta_q = (*quant_params).u_ac_delta_q;
        }
    } else {
        (*quant_params).u_dc_delta_q = 0;
        (*quant_params).u_ac_delta_q = 0;
        (*quant_params).v_dc_delta_q = 0;
        (*quant_params).v_ac_delta_q = 0;
    }
    (*quant_params).using_qmatrix = aom_rb_read_bit(rb) != 0;
    if (*quant_params).using_qmatrix {
        (*quant_params).qmatrix_level_y = aom_rb_read_literal(rb, QM_LEVEL_BITS);
        (*quant_params).qmatrix_level_u = aom_rb_read_literal(rb, QM_LEVEL_BITS);
        if !separate_uv_delta_q {
            (*quant_params).qmatrix_level_v = (*quant_params).qmatrix_level_u;
        } else {
            (*quant_params).qmatrix_level_v = aom_rb_read_literal(rb, QM_LEVEL_BITS);
        }
    } else {
        (*quant_params).qmatrix_level_y = 0;
        (*quant_params).qmatrix_level_u = 0;
        (*quant_params).qmatrix_level_v = 0;
    };
}
unsafe extern "C-unwind" fn get_iqmatrix(
    quant_params: *const CommonQuantParams,
    qmlevel: i32,
    plane: i32,
    tx_size: TX_SIZE,
) -> *const qm_val_t {
    if cfg!(debug_assertions) as i32 != 0
        && !(!((*quant_params).giqmatrix[qmlevel as usize][plane as usize][tx_size as usize])
            .is_null()
            || qmlevel == (1 << 4) - 1)
    {
        crate::platform::ferrisma_assert_fail(
            b"quant_params->giqmatrix[qmlevel][plane][tx_size] != NULL || qmlevel == NUM_QM_LEVELS - 1\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                as *const core::ffi::c_char,
            1860 as u32,
            (::core::mem::transmute::<
                [u8; 13],
                [core::ffi::c_char; 13],
            >(*b"get_iqmatrix\0"))
                .as_ptr(),
        );
    } else {
    };
    return (*quant_params).giqmatrix[qmlevel as usize][plane as usize][tx_size as usize];
}
#[inline]
unsafe extern "C-unwind" fn setup_segmentation_dequant(cm: *mut AV1_COMMON, xd: *mut MACROBLOCKD) {
    let bit_depth: i32 = (*(*cm).seq_params).bit_depth as i32;
    let max_segments: i32 = if (*cm).seg.enabled as i32 != 0 {
        MAX_SEGMENTS
    } else {
        1
    };
    let quant_params: *mut CommonQuantParams = &raw mut (*cm).quant_params;
    let mut i: i32 = 0;
    while i < max_segments {
        let qindex: i32 = (*xd).qindex[i as usize];
        (*quant_params).y_dequant_QTX[i as usize][0] = av1_dc_quant_QTX(
            qindex,
            (*quant_params).y_dc_delta_q,
            bit_depth as aom_bit_depth_t,
        );
        (*quant_params).y_dequant_QTX[i as usize][1] =
            av1_ac_quant_QTX(qindex, 0, bit_depth as aom_bit_depth_t);
        (*quant_params).u_dequant_QTX[i as usize][0] = av1_dc_quant_QTX(
            qindex,
            (*quant_params).u_dc_delta_q,
            bit_depth as aom_bit_depth_t,
        );
        (*quant_params).u_dequant_QTX[i as usize][1] = av1_ac_quant_QTX(
            qindex,
            (*quant_params).u_ac_delta_q,
            bit_depth as aom_bit_depth_t,
        );
        (*quant_params).v_dequant_QTX[i as usize][0] = av1_dc_quant_QTX(
            qindex,
            (*quant_params).v_dc_delta_q,
            bit_depth as aom_bit_depth_t,
        );
        (*quant_params).v_dequant_QTX[i as usize][1] = av1_ac_quant_QTX(
            qindex,
            (*quant_params).v_ac_delta_q,
            bit_depth as aom_bit_depth_t,
        );
        let use_qmatrix: i32 = av1_use_qmatrix(quant_params, xd, i) as i32;
        let qmlevel_y: i32 = if use_qmatrix != 0 {
            (*quant_params).qmatrix_level_y
        } else {
            NUM_QM_LEVELS - 1
        };
        let mut j: i32 = 0;
        while j < TX_SIZES_ALL as i32 {
            (*quant_params).y_iqmatrix[i as usize][j as usize] =
                get_iqmatrix(quant_params, qmlevel_y, AOM_PLANE_Y, j as TX_SIZE);
            j += 1;
        }
        let qmlevel_u: i32 = if use_qmatrix != 0 {
            (*quant_params).qmatrix_level_u
        } else {
            NUM_QM_LEVELS - 1
        };
        let mut j_0: i32 = 0;
        while j_0 < TX_SIZES_ALL as i32 {
            (*quant_params).u_iqmatrix[i as usize][j_0 as usize] =
                get_iqmatrix(quant_params, qmlevel_u, AOM_PLANE_U, j_0 as TX_SIZE);
            j_0 += 1;
        }
        let qmlevel_v: i32 = if use_qmatrix != 0 {
            (*quant_params).qmatrix_level_v
        } else {
            NUM_QM_LEVELS - 1
        };
        let mut j_1: i32 = 0;
        while j_1 < TX_SIZES_ALL as i32 {
            (*quant_params).v_iqmatrix[i as usize][j_1 as usize] =
                get_iqmatrix(quant_params, qmlevel_v, AOM_PLANE_V, j_1 as TX_SIZE);
            j_1 += 1;
        }
        i += 1;
    }
}
unsafe extern "C-unwind" fn read_frame_interp_filter(rb: *mut aom_read_bit_buffer) -> InterpFilter {
    return (if aom_rb_read_bit(rb) != 0 {
        SWITCHABLE as i32
    } else {
        aom_rb_read_literal(rb, LOG_SWITCHABLE_FILTERS)
    }) as InterpFilter;
}
unsafe extern "C-unwind" fn read_frame_size(
    rb: *mut aom_read_bit_buffer,
    num_bits_width: i32,
    num_bits_height: i32,
    width: *mut i32,
    height: *mut i32,
) {
    *width = aom_rb_read_literal(rb, num_bits_width) + 1;
    *height = aom_rb_read_literal(rb, num_bits_height) + 1;
}
#[inline]
unsafe extern "C-unwind" fn setup_render_size(cm: *mut AV1_COMMON, rb: *mut aom_read_bit_buffer) {
    (*cm).render_width = (*cm).superres_upscaled_width;
    (*cm).render_height = (*cm).superres_upscaled_height;
    if aom_rb_read_bit(rb) != 0 {
        read_frame_size(
            rb,
            16,
            16,
            &raw mut (*cm).render_width,
            &raw mut (*cm).render_height,
        );
    }
}
#[inline]
unsafe extern "C-unwind" fn setup_superres(
    cm: *mut AV1_COMMON,
    rb: *mut aom_read_bit_buffer,
    width: *mut i32,
    height: *mut i32,
) {
    (*cm).superres_upscaled_width = *width;
    (*cm).superres_upscaled_height = *height;
    let seq_params: *const SequenceHeader = (*cm).seq_params;
    if (*seq_params).enable_superres == 0 {
        return;
    }
    if aom_rb_read_bit(rb) != 0 {
        (*cm).superres_scale_denominator = aom_rb_read_literal(rb, SUPERRES_SCALE_BITS) as u8;
        (*cm).superres_scale_denominator =
            ((*cm).superres_scale_denominator as i32 + SUPERRES_SCALE_DENOMINATOR_MIN) as u8;
        av1_calculate_scaled_superres_size(width, height, (*cm).superres_scale_denominator as i32);
    } else {
        (*cm).superres_scale_denominator = SCALE_NUMERATOR as u8;
    };
}
#[inline]
unsafe extern "C-unwind" fn resize_context_buffers(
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
            b"Dimensions of %dx%d beyond allowed size of %u.\0" as *const u8
                as *const core::ffi::c_char,
            width,
            height,
            frame_size_limit,
        );
    }
    if (*cm).width != width || (*cm).height != height {
        let new_mi_rows: i32 = height + (1 << 2) - 1 >> 2;
        let new_mi_cols: i32 = width + (1 << 2) - 1 >> 2;
        if new_mi_cols > (*cm).mi_params.mi_cols || new_mi_rows > (*cm).mi_params.mi_rows {
            if av1_alloc_context_buffers(cm as *mut AV1Common, width, height, BLOCK_4X4) != 0 {
                (*cm).width = 0;
                (*cm).height = 0;
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate context buffers\0" as *const u8
                        as *const core::ffi::c_char,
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
#[inline]
unsafe extern "C-unwind" fn setup_buffer_pool(cm: *mut AV1_COMMON) {
    let pool: *mut BufferPool = (*cm).buffer_pool;
    let seq_params: *const SequenceHeader = (*cm).seq_params;
    lock_buffer_pool(pool);
    if aom_realloc_frame_buffer(
        &raw mut (*(*cm).cur_frame).buf,
        (*cm).width,
        (*cm).height,
        (*seq_params).subsampling_x,
        (*seq_params).subsampling_y,
        (*seq_params).use_highbitdepth as i32,
        AOM_DEC_BORDER_IN_PIXELS,
        (*cm).features.byte_alignment,
        &raw mut (*(*cm).cur_frame).raw_frame_buffer,
        (*pool).get_fb_cb,
        (*pool).cb_priv,
        0 != 0,
        0,
    ) != 0
    {
        unlock_buffer_pool(pool);
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_MEM_ERROR,
            b"Failed to allocate frame buffer\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    unlock_buffer_pool(pool);
    (*(*cm).cur_frame).buf.bit_depth = (*seq_params).bit_depth as u32;
    (*(*cm).cur_frame).buf.color_primaries = (*seq_params).color_primaries;
    (*(*cm).cur_frame).buf.transfer_characteristics = (*seq_params).transfer_characteristics;
    (*(*cm).cur_frame).buf.matrix_coefficients = (*seq_params).matrix_coefficients;
    (*(*cm).cur_frame).buf.monochrome = (*seq_params).monochrome;
    (*(*cm).cur_frame).buf.chroma_sample_position = (*seq_params).chroma_sample_position;
    (*(*cm).cur_frame).buf.color_range = (*seq_params).color_range as aom_color_range_t;
    (*(*cm).cur_frame).buf.render_width = (*cm).render_width;
    (*(*cm).cur_frame).buf.render_height = (*cm).render_height;
}
#[inline]
unsafe extern "C-unwind" fn setup_frame_size(
    cm: *mut AV1_COMMON,
    frame_size_override_flag: i32,
    frame_size_limit: u32,
    rb: *mut aom_read_bit_buffer,
) {
    let seq_params: *const SequenceHeader = (*cm).seq_params;
    let mut width: i32 = 0;
    let mut height: i32 = 0;
    if frame_size_override_flag != 0 {
        let num_bits_width: i32 = (*seq_params).num_bits_width;
        let num_bits_height: i32 = (*seq_params).num_bits_height;
        read_frame_size(
            rb,
            num_bits_width,
            num_bits_height,
            &raw mut width,
            &raw mut height,
        );
        if width > (*seq_params).max_frame_width || height > (*seq_params).max_frame_height {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_CORRUPT_FRAME,
                b"Frame dimensions are larger than the maximum values\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    } else {
        width = (*seq_params).max_frame_width;
        height = (*seq_params).max_frame_height;
    }
    setup_superres(cm, rb, &raw mut width, &raw mut height);
    resize_context_buffers(cm, width, height, frame_size_limit);
    setup_render_size(cm, rb);
    setup_buffer_pool(cm);
}
#[inline]
unsafe extern "C-unwind" fn setup_sb_size(
    seq_params: *mut SequenceHeader,
    rb: *mut aom_read_bit_buffer,
) {
    set_sb_size(
        seq_params,
        (if aom_rb_read_bit(rb) != 0 {
            BLOCK_128X128 as i32
        } else {
            BLOCK_64X64 as i32
        }) as BLOCK_SIZE,
    );
}
#[inline]
extern "C-unwind" fn valid_ref_frame_img_fmt(
    ref_bit_depth: aom_bit_depth_t,
    ref_xss: i32,
    ref_yss: i32,
    this_bit_depth: aom_bit_depth_t,
    this_xss: i32,
    this_yss: i32,
) -> i32 {
    return (ref_bit_depth as u32 == this_bit_depth as u32
        && ref_xss == this_xss
        && ref_yss == this_yss) as i32;
}
#[inline]
unsafe extern "C-unwind" fn setup_frame_size_with_refs(
    cm: *mut AV1_COMMON,
    frame_size_limit: u32,
    rb: *mut aom_read_bit_buffer,
) {
    let mut width: i32 = 0;
    let mut height: i32 = 0;
    let mut found: i32 = 0;
    let mut has_valid_ref_frame: i32 = 0;
    let mut i: i32 = LAST_FRAME as i32;
    while i <= ALTREF_FRAME as i32 {
        if aom_rb_read_bit(rb) != 0 {
            let ref_buf: *const RefCntBuffer = get_ref_frame_buf(cm, i as MV_REFERENCE_FRAME);
            if ref_buf.is_null() {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_CORRUPT_FRAME,
                    b"Invalid condition: invalid reference buffer\0" as *const u8
                        as *const core::ffi::c_char,
                );
            } else {
                let buf: *const YV12_BUFFER_CONFIG = &(*ref_buf).buf;
                width = (*buf).c2rust_unnamed_1.c2rust_unnamed.y_crop_width;
                height = (*buf).c2rust_unnamed_2.c2rust_unnamed.y_crop_height;
                (*cm).render_width = (*buf).render_width;
                (*cm).render_height = (*buf).render_height;
                setup_superres(cm, rb, &raw mut width, &raw mut height);
                resize_context_buffers(cm, width, height, frame_size_limit);
                found = 1;
                break;
            }
        }
        i += 1;
    }
    let seq_params: *const SequenceHeader = (*cm).seq_params;
    if found == 0 {
        let num_bits_width: i32 = (*seq_params).num_bits_width;
        let num_bits_height: i32 = (*seq_params).num_bits_height;
        read_frame_size(
            rb,
            num_bits_width,
            num_bits_height,
            &raw mut width,
            &raw mut height,
        );
        setup_superres(cm, rb, &raw mut width, &raw mut height);
        resize_context_buffers(cm, width, height, frame_size_limit);
        setup_render_size(cm, rb);
    }
    if width <= 0 || height <= 0 {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_CORRUPT_FRAME,
            b"Invalid frame size\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    let mut i_0: i32 = LAST_FRAME as i32;
    while i_0 <= ALTREF_FRAME as i32 {
        let ref_frame: *const RefCntBuffer = get_ref_frame_buf(cm, i_0 as MV_REFERENCE_FRAME);
        has_valid_ref_frame |= valid_ref_frame_size(
            (*ref_frame)
                .buf
                .c2rust_unnamed_1
                .c2rust_unnamed
                .y_crop_width,
            (*ref_frame)
                .buf
                .c2rust_unnamed_2
                .c2rust_unnamed
                .y_crop_height,
            width,
            height,
        );
        i_0 += 1;
    }
    if has_valid_ref_frame == 0 {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_CORRUPT_FRAME,
            b"Referenced frame has invalid size\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    let mut i_1: i32 = LAST_FRAME as i32;
    while i_1 <= ALTREF_FRAME as i32 {
        let ref_frame_0: *const RefCntBuffer = get_ref_frame_buf(cm, i_1 as MV_REFERENCE_FRAME);
        if valid_ref_frame_img_fmt(
            (*ref_frame_0).buf.bit_depth as aom_bit_depth_t,
            (*ref_frame_0).buf.subsampling_x,
            (*ref_frame_0).buf.subsampling_y,
            (*seq_params).bit_depth,
            (*seq_params).subsampling_x,
            (*seq_params).subsampling_y,
        ) == 0
        {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_CORRUPT_FRAME,
                b"Referenced frame has incompatible color format\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
        i_1 += 1;
    }
    setup_buffer_pool(cm);
}
unsafe extern "C-unwind" fn rb_read_uniform(rb: *mut aom_read_bit_buffer, n: i32) -> i32 {
    let l: i32 = get_unsigned_bits(n as u32) as i32;
    let m: i32 = (1 << l) - n;
    let v: i32 = aom_rb_read_literal(rb, l - 1) as i32;
    if cfg!(debug_assertions) as i32 != 0 && !(l != 0) {
        crate::platform::ferrisma_assert_fail(
            b"l != 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            2139 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"rb_read_uniform\0"))
                .as_ptr(),
        );
    } else {
    };
    if v < m {
        return v;
    } else {
        return (v << 1) - m + aom_rb_read_bit(rb);
    };
}
#[inline]
unsafe extern "C-unwind" fn read_tile_info_max_tile(
    cm: *mut AV1_COMMON,
    rb: *mut aom_read_bit_buffer,
) {
    let seq_params: *const SequenceHeader = (*cm).seq_params;
    let tiles: *mut CommonTileParams = &raw mut (*cm).tiles;
    let mut width_sb: i32 = (*cm).mi_params.mi_cols + (1 << (*seq_params).mib_size_log2) - 1
        >> (*seq_params).mib_size_log2;
    let mut height_sb: i32 = (*cm).mi_params.mi_rows + (1 << (*seq_params).mib_size_log2) - 1
        >> (*seq_params).mib_size_log2;
    av1_get_tile_limits(cm as *mut AV1Common);
    (*tiles).uniform_spacing = aom_rb_read_bit(rb);
    if (*tiles).uniform_spacing != 0 {
        (*tiles).log2_cols = (*tiles).min_log2_cols;
        while (*tiles).log2_cols < (*tiles).max_log2_cols {
            if aom_rb_read_bit(rb) == 0 {
                break;
            }
            (*tiles).log2_cols += 1;
        }
    } else {
        let mut i: i32 = 0;
        let mut start_sb: i32 = 0;
        i = 0;
        start_sb = 0;
        while width_sb > 0 && i < MAX_TILE_COLS {
            let size_sb: i32 = 1 + rb_read_uniform(
                rb,
                if width_sb < (*tiles).max_width_sb {
                    width_sb
                } else {
                    (*tiles).max_width_sb
                },
            ) as i32;
            (*tiles).col_start_sb[i as usize] = start_sb;
            start_sb += size_sb;
            width_sb -= size_sb;
            i += 1;
        }
        (*tiles).cols = i;
        (*tiles).col_start_sb[i as usize] = start_sb + width_sb;
    }
    av1_calculate_tile_cols(
        seq_params as *const SequenceHeader,
        (*cm).mi_params.mi_rows,
        (*cm).mi_params.mi_cols,
        tiles as *mut CommonTileParams,
    );
    if (*tiles).uniform_spacing != 0 {
        (*tiles).log2_rows = (*tiles).min_log2_rows;
        while (*tiles).log2_rows < (*tiles).max_log2_rows {
            if aom_rb_read_bit(rb) == 0 {
                break;
            }
            (*tiles).log2_rows += 1;
        }
    } else {
        let mut i_0: i32 = 0;
        let mut start_sb_0: i32 = 0;
        i_0 = 0;
        start_sb_0 = 0;
        while height_sb > 0 && i_0 < MAX_TILE_ROWS {
            let size_sb_0: i32 = 1 + rb_read_uniform(
                rb,
                if height_sb < (*tiles).max_height_sb {
                    height_sb
                } else {
                    (*tiles).max_height_sb
                },
            ) as i32;
            (*tiles).row_start_sb[i_0 as usize] = start_sb_0;
            start_sb_0 += size_sb_0;
            height_sb -= size_sb_0;
            i_0 += 1;
        }
        (*tiles).rows = i_0;
        (*tiles).row_start_sb[i_0 as usize] = start_sb_0 + height_sb;
    }
    av1_calculate_tile_rows(
        seq_params as *const SequenceHeader,
        (*cm).mi_params.mi_rows,
        tiles as *mut CommonTileParams,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_set_single_tile_decoding_mode"
)]
pub unsafe extern "C-unwind" fn av1_set_single_tile_decoding_mode(cm: *mut AV1_COMMON) {
    (*cm).tiles.single_tile_decoding = 0 as u32;
    if (*cm).tiles.large_scale != 0 {
        let lf: *mut loopfilter = &raw mut (*cm).lf;
        let rst_info: *mut RestorationInfo = ((*cm).rst_info).as_mut_ptr();
        let cdef_info: *const CdefInfo = &raw mut (*cm).cdef_info;
        let no_loopfilter: i32 = !((*lf).filter_level[0] != 0 || (*lf).filter_level[1] != 0) as i32;
        let no_cdef: i32 = ((*cdef_info).cdef_bits == 0
            && (*cdef_info).cdef_strengths[0] == 0
            && (*cdef_info).cdef_uv_strengths[0] == 0) as i32;
        let no_restoration: i32 = ((*rst_info.offset(0)).frame_restoration_type as u32
            == RESTORE_NONE as i32 as u32
            && (*rst_info.offset(1)).frame_restoration_type as u32 == RESTORE_NONE as i32 as u32
            && (*rst_info.offset(2)).frame_restoration_type as u32 == RESTORE_NONE as i32 as u32)
            as i32;
        if cfg!(debug_assertions) as i32 != 0
            && !(!(*cm).features.coded_lossless || no_loopfilter != 0 && no_cdef != 0)
        {
            crate::platform::ferrisma_assert_fail(
                b"IMPLIES(cm->features.coded_lossless, no_loopfilter && no_cdef)\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                    as *const core::ffi::c_char,
                2224 as u32,
                (::core::mem::transmute::<[u8; 34], [core::ffi::c_char; 34]>(
                    *b"av1_set_single_tile_decoding_mode\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0
            && !(!(*cm).features.all_lossless || no_restoration != 0)
        {
            crate::platform::ferrisma_assert_fail(
                b"IMPLIES(cm->features.all_lossless, no_restoration)\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                    as *const core::ffi::c_char,
                2225 as u32,
                (::core::mem::transmute::<[u8; 34], [core::ffi::c_char; 34]>(
                    *b"av1_set_single_tile_decoding_mode\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*cm).tiles.single_tile_decoding =
            (no_loopfilter != 0 && no_cdef != 0 && no_restoration != 0) as i32 as u32;
    }
}
#[inline]
unsafe extern "C-unwind" fn read_tile_info(pbi: *mut AV1Decoder, rb: *mut aom_read_bit_buffer) {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    read_tile_info_max_tile(cm, rb);
    (*pbi).context_update_tile_id = 0;
    if (*cm).tiles.rows * (*cm).tiles.cols > 1 {
        (*pbi).context_update_tile_id =
            aom_rb_read_literal(rb, (*cm).tiles.log2_rows + (*cm).tiles.log2_cols);
        if (*pbi).context_update_tile_id >= (*cm).tiles.rows * (*cm).tiles.cols {
            aom_internal_error(
                &raw mut (*pbi).error as *mut aom_internal_error_info,
                AOM_CODEC_CORRUPT_FRAME,
                b"Invalid context_update_tile_id\0" as *const u8 as *const core::ffi::c_char,
            );
        }
        (*pbi).tile_size_bytes = aom_rb_read_literal(rb, 2) + 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn read_ext_tile_info(pbi: *mut AV1Decoder, rb: *mut aom_read_bit_buffer) {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let mod_0: i32 = ((*rb).bit_offset).wrapping_rem(8 as u32) as i32;
    if mod_0 > 0 {
        aom_rb_read_literal(rb, 8 - mod_0);
    }
    if cfg!(debug_assertions) as i32 != 0
        && !(((*rb).bit_offset).wrapping_rem(8 as u32) == 0 as u32)
    {
        crate::platform::ferrisma_assert_fail(
            b"rb->bit_offset % CHAR_BIT == 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            2258 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"read_ext_tile_info\0"))
                .as_ptr(),
        );
    } else {
    };
    if (*cm).tiles.cols * (*cm).tiles.rows > 1 {
        (*pbi).tile_col_size_bytes = aom_rb_read_literal(rb, 2) + 1;
        (*pbi).tile_size_bytes = aom_rb_read_literal(rb, 2) + 1;
    }
}
unsafe extern "C-unwind" fn mem_get_varsize(src: *const u8, sz: i32) -> usize {
    match sz {
        1 => return *src.offset(0) as usize,
        2 => return mem_get_le16_as_int(src as *const core::ffi::c_void) as usize,
        3 => return mem_get_le24_as_int(src as *const core::ffi::c_void) as usize,
        4 => return mem_get_le32_as_int(src as *const core::ffi::c_void) as usize,
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"Invalid size\"\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                        as *const core::ffi::c_char,
                    2274 as u32,
                    (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                        *b"mem_get_varsize\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            return usize::MAX;
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn get_ls_tile_buffer(
    data_end: *const u8,
    error_info: *mut aom_internal_error_info,
    data: *mut *const u8,
    tile_buffers: *mut [TileBufferDec; 64],
    tile_size_bytes: i32,
    col: i32,
    row: i32,
    tile_copy_mode: i32,
) {
    let mut size: usize = 0;
    let mut copy_size: usize = 0 as usize;
    let mut copy_data: *const u8 = 0 as *const u8;
    if read_is_valid(*data, tile_size_bytes as usize, data_end) == 0 {
        aom_internal_error(
            error_info,
            AOM_CODEC_CORRUPT_FRAME,
            b"Truncated packet or corrupt tile length\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    size = mem_get_varsize(*data, tile_size_bytes);
    if tile_copy_mode != 0 && size >> tile_size_bytes * 8 - 1 == 1 as usize {
        let offset: i32 = (size >> (tile_size_bytes - 1) * 8 & 0x7f as usize) as i32;
        if offset > row {
            aom_internal_error(
                error_info,
                AOM_CODEC_CORRUPT_FRAME,
                b"Invalid row offset in tile copy mode: row=%d offset=%d\0" as *const u8
                    as *const core::ffi::c_char,
                row,
                offset,
            );
        }
        copy_data = (*tile_buffers.offset((row - offset) as isize))[col as usize].data;
        copy_size = (*tile_buffers.offset((row - offset) as isize))[col as usize].size;
        size = 0 as usize;
    } else {
        size = size.wrapping_add(AV1_MIN_TILE_SIZE_BYTES as usize);
    }
    *data = (*data).offset(tile_size_bytes as isize);
    if size > data_end.offset_from(*data) as isize as usize {
        aom_internal_error(
            error_info,
            AOM_CODEC_CORRUPT_FRAME,
            b"Truncated packet or corrupt tile size\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    if size > 0 as usize {
        let fresh23 = &raw mut (*tile_buffers.offset(row as isize))[col as usize].data;
        *fresh23 = *data;
        (*tile_buffers.offset(row as isize))[col as usize].size = size;
    } else {
        let fresh24 = &raw mut (*tile_buffers.offset(row as isize))[col as usize].data;
        *fresh24 = copy_data;
        (*tile_buffers.offset(row as isize))[col as usize].size = copy_size;
    }
    *data = (*data).offset(size as isize);
}
unsafe extern "C-unwind" fn get_ls_tile_buffers(
    pbi: *mut AV1Decoder,
    mut data: *const u8,
    data_end: *const u8,
    tile_buffers: *mut [TileBufferDec; 64],
) -> *const u8 {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let tile_cols: i32 = (*cm).tiles.cols;
    let tile_rows: i32 = (*cm).tiles.rows;
    let have_tiles: i32 = (tile_cols * tile_rows > 1) as i32;
    let mut raw_data_end: *const u8 = 0 as *const u8;
    if have_tiles == 0 {
        let tile_size: usize = data_end.offset_from(data) as isize as usize;
        let fresh22 = &raw mut (*tile_buffers.offset(0))[0].data;
        *fresh22 = data;
        (*tile_buffers.offset(0))[0].size = tile_size;
        raw_data_end = 0 as *const u8;
    } else {
        let mut tile_col_data_end: [*const u8; 64] = [
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
            0 as *const u8,
        ];
        let data_start: *const u8 = data;
        let dec_tile_row: i32 = if (*pbi).dec_tile_row < tile_rows {
            (*pbi).dec_tile_row
        } else {
            tile_rows
        };
        let single_row: i32 = ((*pbi).dec_tile_row >= 0) as i32;
        let tile_rows_start: i32 = if single_row != 0 { dec_tile_row } else { 0 };
        let tile_rows_end: i32 = if single_row != 0 {
            tile_rows_start + 1
        } else {
            tile_rows
        };
        let dec_tile_col: i32 = if (*pbi).dec_tile_col < tile_cols {
            (*pbi).dec_tile_col
        } else {
            tile_cols
        };
        let single_col: i32 = ((*pbi).dec_tile_col >= 0) as i32;
        let tile_cols_start: i32 = if single_col != 0 { dec_tile_col } else { 0 };
        let tile_cols_end: i32 = if single_col != 0 {
            tile_cols_start + 1
        } else {
            tile_cols
        };
        let tile_col_size_bytes: i32 = (*pbi).tile_col_size_bytes;
        let tile_size_bytes: i32 = (*pbi).tile_size_bytes;
        let mut tile_width: i32 = 0;
        let mut tile_height: i32 = 0;
        if !av1_get_uniform_tile_size(cm, &raw mut tile_width, &raw mut tile_height) {
            aom_internal_error(
                &raw mut (*pbi).error as *mut aom_internal_error_info,
                AOM_CODEC_CORRUPT_FRAME,
                b"Not all the tiles in the tile list have the same size.\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
        let tile_copy_mode: i32 = if (if tile_width > tile_height {
            tile_width
        } else {
            tile_height
        }) << MI_SIZE_LOG2
            <= 256
        {
            1
        } else {
            0
        };
        let mut c: i32 = 0;
        while c < tile_cols {
            let is_last: i32 = (c == tile_cols - 1) as i32;
            let mut tile_col_size: usize = 0;
            if is_last == 0 {
                if tile_col_size_bytes as isize > data_end.offset_from(data) as isize {
                    aom_internal_error(
                        &raw mut (*pbi).error as *mut aom_internal_error_info,
                        AOM_CODEC_CORRUPT_FRAME,
                        b"Not enough data to read tile_col_size\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
                tile_col_size = mem_get_varsize(data, tile_col_size_bytes);
                data = data.offset(tile_col_size_bytes as isize);
                if tile_col_size > data_end.offset_from(data) as isize as usize {
                    aom_internal_error(
                        &raw mut (*pbi).error as *mut aom_internal_error_info,
                        AOM_CODEC_CORRUPT_FRAME,
                        b"tile_col_data_end[%d] is out of bound\0" as *const u8
                            as *const core::ffi::c_char,
                        c,
                    );
                }
                tile_col_data_end[c as usize] = data.offset(tile_col_size as isize);
            } else {
                tile_col_size = data_end.offset_from(data) as isize as usize;
                tile_col_data_end[c as usize] = data_end;
            }
            data = data.offset(tile_col_size as isize);
            c += 1;
        }
        data = data_start;
        let mut c_0: i32 = tile_cols_start;
        while c_0 < tile_cols_end {
            let is_last_0: i32 = (c_0 == tile_cols - 1) as i32;
            if c_0 > 0 {
                data = tile_col_data_end[(c_0 - 1) as usize];
            }
            if is_last_0 == 0 {
                data = data.offset(tile_col_size_bytes as isize);
            }
            let mut r: i32 = 0;
            while r
                < (if is_last_0 != 0 {
                    tile_rows
                } else {
                    tile_rows_end
                })
            {
                get_ls_tile_buffer(
                    tile_col_data_end[c_0 as usize],
                    &raw mut (*pbi).error,
                    &raw mut data,
                    tile_buffers,
                    tile_size_bytes,
                    c_0,
                    r,
                    tile_copy_mode,
                );
                r += 1;
            }
            c_0 += 1;
        }
        if tile_cols_end != tile_cols {
            let c_1: i32 = tile_cols - 1;
            data = tile_col_data_end[(c_1 - 1) as usize];
            let mut r_0: i32 = 0;
            while r_0 < tile_rows {
                get_ls_tile_buffer(
                    tile_col_data_end[c_1 as usize],
                    &raw mut (*pbi).error,
                    &raw mut data,
                    tile_buffers,
                    tile_size_bytes,
                    c_1,
                    r_0,
                    tile_copy_mode,
                );
                r_0 += 1;
            }
        }
        raw_data_end = data;
    }
    return raw_data_end;
}
unsafe extern "C-unwind" fn get_ls_single_tile_buffer(
    pbi: *mut AV1Decoder,
    data: *const u8,
    tile_buffers: *mut [TileBufferDec; 64],
) -> *const u8 {
    if cfg!(debug_assertions) as i32 != 0 && !((*pbi).dec_tile_row >= 0 && (*pbi).dec_tile_col >= 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"pbi->dec_tile_row >= 0 && pbi->dec_tile_col >= 0\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            2438 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"get_ls_single_tile_buffer\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let fresh25 = &raw mut (*tile_buffers.offset((*pbi).dec_tile_row as isize))
        [(*pbi).dec_tile_col as usize]
        .data;
    *fresh25 = data;
    (*tile_buffers.offset((*pbi).dec_tile_row as isize))[(*pbi).dec_tile_col as usize].size =
        (*pbi).coded_tile_data_size as usize;
    return data.offset((*pbi).coded_tile_data_size as isize);
}
#[inline]
unsafe extern "C-unwind" fn get_tile_buffer(
    data_end: *const u8,
    tile_size_bytes: i32,
    is_last: i32,
    error_info: *mut aom_internal_error_info,
    data: *mut *const u8,
    buf: *mut TileBufferDec,
) {
    let mut size: usize = 0;
    if is_last == 0 {
        if read_is_valid(*data, tile_size_bytes as usize, data_end) == 0 {
            aom_internal_error(
                error_info,
                AOM_CODEC_CORRUPT_FRAME,
                b"Not enough data to read tile size\0" as *const u8 as *const core::ffi::c_char,
            );
        }
        size = (mem_get_varsize(*data, tile_size_bytes))
            .wrapping_add(AV1_MIN_TILE_SIZE_BYTES as usize);
        *data = (*data).offset(tile_size_bytes as isize);
        if size > data_end.offset_from(*data) as isize as usize {
            aom_internal_error(
                error_info,
                AOM_CODEC_CORRUPT_FRAME,
                b"Truncated packet or corrupt tile size\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    } else {
        size = data_end.offset_from(*data) as isize as usize;
    }
    (*buf).data = *data;
    (*buf).size = size;
    *data = (*data).offset(size as isize);
}
#[inline]
unsafe extern "C-unwind" fn get_tile_buffers(
    pbi: *mut AV1Decoder,
    mut data: *const u8,
    data_end: *const u8,
    tile_buffers: *mut [TileBufferDec; 64],
    start_tile: i32,
    end_tile: i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let tile_cols: i32 = (*cm).tiles.cols;
    let tile_rows: i32 = (*cm).tiles.rows;
    let mut tc: i32 = 0;
    let mut r: i32 = 0;
    while r < tile_rows {
        let mut c: i32 = 0;
        while c < tile_cols {
            let buf: *mut TileBufferDec = &raw mut *(*tile_buffers.offset(r as isize))
                .as_mut_ptr()
                .offset(c as isize) as *mut TileBufferDec;
            let is_last: i32 = (tc == end_tile) as i32;
            let hdr_offset: usize = 0 as usize;
            if !(tc < start_tile || tc > end_tile) {
                if data.offset(hdr_offset as isize) >= data_end {
                    aom_internal_error(
                        &raw mut (*pbi).error as *mut aom_internal_error_info,
                        AOM_CODEC_CORRUPT_FRAME,
                        b"Data ended before all tiles were read.\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
                data = data.offset(hdr_offset as isize);
                get_tile_buffer(
                    data_end,
                    (*pbi).tile_size_bytes,
                    is_last,
                    &raw mut (*pbi).error,
                    &raw mut data,
                    buf,
                );
            }
            c += 1;
            tc += 1;
        }
        r += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn set_cb_buffer(
    pbi: *mut AV1Decoder,
    dcb: *mut DecoderCodingBlock,
    cb_buffer_base: *mut CB_BUFFER,
    num_planes: i32,
    mi_row: i32,
    mi_col: i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let mib_size_log2: i32 = (*(*cm).seq_params).mib_size_log2;
    let stride: i32 = ((*cm).mi_params.mi_cols >> mib_size_log2) + 1;
    let offset: i32 = (mi_row >> mib_size_log2) * stride + (mi_col >> mib_size_log2);
    let cb_buffer: *mut CB_BUFFER = cb_buffer_base.offset(offset as isize);
    let mut plane: i32 = 0;
    while plane < num_planes {
        (*dcb).dqcoeff_block[plane as usize] = ((*cb_buffer).dqcoeff[plane as usize]).as_mut_ptr();
        (*dcb).eob_data[plane as usize] = ((*cb_buffer).eob_data[plane as usize]).as_mut_ptr();
        (*dcb).cb_offset[plane as usize] = 0 as u16;
        (*dcb).txb_offset[plane as usize] = 0 as u16;
        plane += 1;
    }
    let xd: *mut MACROBLOCKD = &raw mut (*dcb).xd;
    (*xd).plane[0].color_index_map = ((*cb_buffer).color_index_map[0]).as_mut_ptr();
    (*xd).plane[1].color_index_map = ((*cb_buffer).color_index_map[1]).as_mut_ptr();
    (*xd).color_index_map_offset[0] = 0 as u16;
    (*xd).color_index_map_offset[1] = 0 as u16;
}
#[inline]
unsafe extern "C-unwind" fn decoder_alloc_tile_data(pbi: *mut AV1Decoder, n_tiles: i32) {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    aom_free((*pbi).tile_data as *mut core::ffi::c_void);
    (*pbi).allocated_tiles = 0;
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            2530 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"decoder_alloc_tile_data\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*pbi).tile_data = aom_memalign(
        32 as usize,
        (n_tiles as usize).wrapping_mul(::core::mem::size_of::<TileDataDec>() as usize),
    ) as *mut TileDataDec;
    if ((*pbi).tile_data).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate pbi->tile_data at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                    as *const core::ffi::c_char,
                2530,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate pbi->tile_data\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    (*pbi).allocated_tiles = n_tiles;
    let mut i: i32 = 0;
    while i < n_tiles {
        let tile_data: *mut TileDataDec = ((*pbi).tile_data).offset(i as isize);
        memset(
            &raw mut (*tile_data).dec_row_mt_sync as *mut AV1DecRowMTSync as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<AV1DecRowMTSync>() as usize,
        );
        i += 1;
    }
    (*pbi).allocated_row_mt_sync_rows = 0;
}
#[inline]
extern "C-unwind" fn get_sync_range(width: i32) -> i32 {
    return 1;
}
#[inline]
unsafe extern "C-unwind" fn dec_row_mt_alloc(
    dec_row_mt_sync: *mut AV1DecRowMTSync,
    cm: *mut AV1_COMMON,
    rows: i32,
) {
    (*dec_row_mt_sync).allocated_sb_rows = rows;
    let mut i: i32 = 0;
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            2566 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"dec_row_mt_alloc\0"))
                .as_ptr(),
        );
    } else {
    };
    (*dec_row_mt_sync).mutex_ = aom_malloc(
        (::core::mem::size_of::<pthread_mutex_t>() as usize).wrapping_mul(rows as usize),
    ) as *mut pthread_mutex_t;
    if ((*dec_row_mt_sync).mutex_).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate dec_row_mt_sync->mutex_ at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                    as *const core::ffi::c_char,
                2566,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate dec_row_mt_sync->mutex_\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    if !((*dec_row_mt_sync).mutex_).is_null() {
        i = 0;
        while i < rows {
            crate::platform::sync_op(crate::platform::SyncOp::MutexInit(
                &raw mut *((*dec_row_mt_sync).mutex_).offset(i as isize),
                0 as *const pthread_mutexattr_t,
            ));
            i += 1;
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            2574 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"dec_row_mt_alloc\0"))
                .as_ptr(),
        );
    } else {
    };
    (*dec_row_mt_sync).cond_ =
        aom_malloc((::core::mem::size_of::<pthread_cond_t>() as usize).wrapping_mul(rows as usize))
            as *mut pthread_cond_t;
    if ((*dec_row_mt_sync).cond_).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate dec_row_mt_sync->cond_ at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                    as *const core::ffi::c_char,
                2574,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate dec_row_mt_sync->cond_\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    if !((*dec_row_mt_sync).cond_).is_null() {
        i = 0;
        while i < rows {
            crate::platform::sync_op(crate::platform::SyncOp::CondInit(
                &raw mut *((*dec_row_mt_sync).cond_).offset(i as isize),
                0 as *const pthread_condattr_t,
            ));
            i += 1;
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            2584 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"dec_row_mt_alloc\0"))
                .as_ptr(),
        );
    } else {
    };
    (*dec_row_mt_sync).cur_sb_col =
        aom_malloc((::core::mem::size_of::<i32>() as usize).wrapping_mul(rows as usize))
            as *mut i32;
    if ((*dec_row_mt_sync).cur_sb_col).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate dec_row_mt_sync->cur_sb_col at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                    as *const core::ffi::c_char,
                2584,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate dec_row_mt_sync->cur_sb_col\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    (*dec_row_mt_sync).sync_range = get_sync_range((*cm).width);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_dec_row_mt_dealloc"
)]
pub unsafe extern "C-unwind" fn av1_dec_row_mt_dealloc(dec_row_mt_sync: *mut AV1DecRowMTSync) {
    if !dec_row_mt_sync.is_null() {
        let mut i: i32 = 0;
        if !((*dec_row_mt_sync).mutex_).is_null() {
            i = 0;
            while i < (*dec_row_mt_sync).allocated_sb_rows {
                crate::platform::sync_op(crate::platform::SyncOp::MutexDestroy(
                    &raw mut *((*dec_row_mt_sync).mutex_).offset(i as isize),
                ));
                i += 1;
            }
            aom_free((*dec_row_mt_sync).mutex_ as *mut core::ffi::c_void);
        }
        if !((*dec_row_mt_sync).cond_).is_null() {
            i = 0;
            while i < (*dec_row_mt_sync).allocated_sb_rows {
                crate::platform::sync_op(crate::platform::SyncOp::CondDestroy(
                    &raw mut *((*dec_row_mt_sync).cond_).offset(i as isize),
                ));
                i += 1;
            }
            aom_free((*dec_row_mt_sync).cond_ as *mut core::ffi::c_void);
        }
        aom_free((*dec_row_mt_sync).cur_sb_col as *mut core::ffi::c_void);
        memset(
            dec_row_mt_sync as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<AV1DecRowMTSync>() as usize,
        );
    }
}
#[inline]
unsafe extern "C-unwind" fn sync_read(dec_row_mt_sync: *mut AV1DecRowMTSync, r: i32, c: i32) {
    let nsync: i32 = (*dec_row_mt_sync).sync_range;
    if r != 0 && c & nsync - 1 == 0 {
        let mutex: *mut pthread_mutex_t =
            &raw mut *((*dec_row_mt_sync).mutex_).offset((r - 1) as isize) as *mut pthread_mutex_t;
        crate::platform::sync_op(crate::platform::SyncOp::MutexLock(mutex));
        while c > *((*dec_row_mt_sync).cur_sb_col).offset((r - 1) as isize)
            - nsync
            - (*dec_row_mt_sync).intrabc_extra_top_right_sb_delay
        {
            crate::platform::sync_op(crate::platform::SyncOp::CondWait(
                &raw mut *((*dec_row_mt_sync).cond_).offset((r - 1) as isize),
                mutex,
            ));
        }
        crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(mutex));
    }
}
#[inline]
unsafe extern "C-unwind" fn sync_write(
    dec_row_mt_sync: *mut AV1DecRowMTSync,
    r: i32,
    c: i32,
    sb_cols: i32,
) {
    let nsync: i32 = (*dec_row_mt_sync).sync_range;
    let mut cur: i32 = 0;
    let mut sig: i32 = 1;
    if c < sb_cols - 1 {
        cur = c;
        if c % nsync != 0 {
            sig = 0;
        }
    } else {
        cur = sb_cols + nsync + (*dec_row_mt_sync).intrabc_extra_top_right_sb_delay;
    }
    if sig != 0 {
        crate::platform::sync_op(crate::platform::SyncOp::MutexLock(
            &raw mut *((*dec_row_mt_sync).mutex_).offset(r as isize),
        ));
        *((*dec_row_mt_sync).cur_sb_col).offset(r as isize) = cur;
        crate::platform::sync_op(crate::platform::SyncOp::CondSignal(
            &raw mut *((*dec_row_mt_sync).cond_).offset(r as isize),
        ));
        crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(
            &raw mut *((*dec_row_mt_sync).mutex_).offset(r as isize),
        ));
    }
}
#[inline]
unsafe extern "C-unwind" fn signal_decoding_done_for_erroneous_row(
    pbi: *mut AV1Decoder,
    xd: *const MACROBLOCKD,
) {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let tile: *const TileInfo = &(*xd).tile;
    let sb_row_in_tile: i32 =
        (*xd).mi_row - (*tile).mi_row_start >> (*(*cm).seq_params).mib_size_log2;
    let sb_cols_in_tile: i32 = av1_get_sb_cols_in_tile(cm, tile) as i32;
    let tile_data: *mut TileDataDec = ((*pbi).tile_data)
        .offset(((*tile).tile_row * (*cm).tiles.cols) as isize)
        .offset((*tile).tile_col as isize);
    let dec_row_mt_sync: *mut AV1DecRowMTSync = &raw mut (*tile_data).dec_row_mt_sync;
    sync_write(
        dec_row_mt_sync,
        sb_row_in_tile,
        sb_cols_in_tile - 1,
        sb_cols_in_tile,
    );
}
#[inline]
unsafe extern "C-unwind" fn decode_tile_sb_row(
    pbi: *mut AV1Decoder,
    td: *mut ThreadData,
    tile_info: *const TileInfo,
    mi_row: i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let tile_data: *mut TileDataDec = ((*pbi).tile_data)
        .offset(((*tile_info).tile_row * (*cm).tiles.cols) as isize)
        .offset((*tile_info).tile_col as isize);
    let sb_cols_in_tile: i32 = av1_get_sb_cols_in_tile(cm, tile_info) as i32;
    let sb_row_in_tile: i32 =
        mi_row - (*tile_info).mi_row_start >> (*(*cm).seq_params).mib_size_log2;
    let mut sb_col_in_tile: i32 = 0;
    let mut row_mt_exit: i32 = 0;
    let mut mi_col: i32 = (*tile_info).mi_col_start;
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
        row_mt_exit = (*pbi).frame_row_mt_info.row_mt_exit;
        crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock((*pbi).row_mt_mutex_));
        if row_mt_exit == 0 {
            decode_partition(
                pbi,
                td,
                mi_row,
                mi_col,
                (*td).bit_reader,
                (*(*cm).seq_params).sb_size,
                0x2,
            );
        }
        sync_write(
            &raw mut (*tile_data).dec_row_mt_sync,
            sb_row_in_tile,
            sb_col_in_tile,
            sb_cols_in_tile,
        );
        mi_col += (*(*cm).seq_params).mib_size;
        sb_col_in_tile += 1;
    }
}
unsafe extern "C-unwind" fn check_trailing_bits_after_symbol_coder(r: *mut aom_reader) -> i32 {
    if aom_reader_has_overflowed(r) != 0 {
        return -1;
    }
    let nb_bits: u32 = aom_reader_tell(r);
    let nb_bytes: u32 = nb_bits.wrapping_add(7 as u32) >> 3;
    let mut p: *const u8 = (aom_reader_find_begin(r)).offset(nb_bytes as isize);
    let last_byte: u8 = *p.offset(-1 as isize);
    let pattern: u8 = (128 >> (nb_bits.wrapping_sub(1 as u32) & 7 as u32)) as u8;
    if last_byte as i32 & 2 * pattern as i32 - 1 != pattern as i32 {
        return -1;
    }
    let p_end: *const u8 = aom_reader_find_end(r);
    while p < p_end {
        if *p as i32 != 0 {
            return -1;
        }
        p = p.offset(1);
    }
    return 0;
}
#[inline]
unsafe extern "C-unwind" fn set_decode_func_pointers(td: *mut ThreadData, parse_decode_flag: i32) {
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
#[inline]
unsafe extern "C-unwind" fn decode_tile(
    pbi: *mut AV1Decoder,
    td: *mut ThreadData,
    tile_row: i32,
    tile_col: i32,
) {
    let mut tile_info: TileInfo = TileInfo {
        mi_row_start: 0,
        mi_row_end: 0,
        mi_col_start: 0,
        mi_col_end: 0,
        tile_row: 0,
        tile_col: 0,
    };
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    av1_tile_set_row(&raw mut tile_info, cm, tile_row);
    av1_tile_set_col(&raw mut tile_info, cm, tile_col);
    let dcb: *mut DecoderCodingBlock = &raw mut (*td).dcb;
    let xd: *mut MACROBLOCKD = &raw mut (*dcb).xd;
    av1_zero_above_context(
        cm,
        xd,
        tile_info.mi_col_start,
        tile_info.mi_col_end,
        tile_row,
    );
    av1_reset_loop_filter_delta(xd, num_planes);
    av1_reset_loop_restoration(xd, num_planes);
    let mut mi_row: i32 = tile_info.mi_row_start;
    while mi_row < tile_info.mi_row_end {
        av1_zero_left_context(xd);
        let mut mi_col: i32 = tile_info.mi_col_start;
        while mi_col < tile_info.mi_col_end {
            set_cb_buffer(pbi, dcb, &raw mut (*td).cb_buffer_base, num_planes, 0, 0);
            decode_partition(
                pbi,
                td,
                mi_row,
                mi_col,
                (*td).bit_reader,
                (*(*cm).seq_params).sb_size,
                0x3,
            );
            if aom_reader_has_overflowed((*td).bit_reader) != 0 {
                aom_merge_corrupted_flag(&raw mut (*dcb).corrupted, 1);
                return;
            }
            mi_col += (*(*cm).seq_params).mib_size;
        }
        mi_row += (*(*cm).seq_params).mib_size;
    }
    let corrupted: i32 = if check_trailing_bits_after_symbol_coder((*td).bit_reader) != 0 {
        1
    } else {
        0
    };
    aom_merge_corrupted_flag(&raw mut (*dcb).corrupted, corrupted);
}
unsafe extern "C-unwind" fn decode_tiles(
    pbi: *mut AV1Decoder,
    data: *const u8,
    data_end: *const u8,
    start_tile: i32,
    end_tile: i32,
) -> *const u8 {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let td: *mut ThreadData = &raw mut (*pbi).td;
    let tiles: *mut CommonTileParams = &raw mut (*cm).tiles;
    let tile_cols: i32 = (*tiles).cols;
    let tile_rows: i32 = (*tiles).rows;
    let n_tiles: i32 = tile_cols * tile_rows;
    let tile_buffers: *mut [TileBufferDec; 64] =
        ((*pbi).tile_buffers).as_mut_ptr() as *mut [TileBufferDec; 64];
    let dec_tile_row: i32 = if (*pbi).dec_tile_row < tile_rows {
        (*pbi).dec_tile_row
    } else {
        tile_rows
    };
    let single_row: i32 = ((*pbi).dec_tile_row >= 0) as i32;
    let dec_tile_col: i32 = if (*pbi).dec_tile_col < tile_cols {
        (*pbi).dec_tile_col
    } else {
        tile_cols
    };
    let single_col: i32 = ((*pbi).dec_tile_col >= 0) as i32;
    let mut tile_rows_start: i32 = 0;
    let mut tile_rows_end: i32 = 0;
    let mut tile_cols_start: i32 = 0;
    let mut tile_cols_end: i32 = 0;
    let mut inv_col_order: i32 = 0;
    let mut inv_row_order: i32 = 0;
    let mut tile_row: i32 = 0;
    let mut tile_col: i32 = 0;
    let mut allow_update_cdf: u8 = 0;
    let mut raw_data_end: *const u8 = 0 as *const u8;
    if (*tiles).large_scale != 0 {
        tile_rows_start = if single_row != 0 { dec_tile_row } else { 0 };
        tile_rows_end = if single_row != 0 {
            dec_tile_row + 1
        } else {
            tile_rows
        };
        tile_cols_start = if single_col != 0 { dec_tile_col } else { 0 };
        tile_cols_end = if single_col != 0 {
            tile_cols_start + 1
        } else {
            tile_cols
        };
        inv_col_order = ((*pbi).inv_tile_order != 0 && single_col == 0) as i32;
        inv_row_order = ((*pbi).inv_tile_order != 0 && single_row == 0) as i32;
        allow_update_cdf = 0 as u8;
    } else {
        tile_rows_start = 0;
        tile_rows_end = tile_rows;
        tile_cols_start = 0;
        tile_cols_end = tile_cols;
        inv_col_order = (*pbi).inv_tile_order;
        inv_row_order = (*pbi).inv_tile_order;
        allow_update_cdf = 1 as u8;
    }
    if tile_rows_end <= tile_rows_start
        || tile_cols_end <= tile_cols_start
        || tile_rows_start * (*tiles).cols + tile_cols_start > end_tile
        || ((tile_rows_end - 1) * (*tiles).cols + tile_cols_end - 1) < start_tile
    {
        return data;
    }
    allow_update_cdf =
        (allow_update_cdf as i32 != 0 && !(*cm).features.disable_cdf_update) as i32 as u8;
    if cfg!(debug_assertions) as i32 != 0 && !(tile_rows <= 64) {
        crate::platform::ferrisma_assert_fail(
            b"tile_rows <= MAX_TILE_ROWS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            2895 as u32,
            (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(*b"decode_tiles\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(tile_cols <= 64) {
        crate::platform::ferrisma_assert_fail(
            b"tile_cols <= MAX_TILE_COLS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            2896 as u32,
            (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(*b"decode_tiles\0"))
                .as_ptr(),
        );
    } else {
    };
    if (*tiles).large_scale != 0 && (*pbi).ext_tile_debug == 0 {
        raw_data_end = get_ls_single_tile_buffer(pbi, data, tile_buffers);
    } else if (*tiles).large_scale != 0 && (*pbi).ext_tile_debug != 0 {
        raw_data_end = get_ls_tile_buffers(pbi, data, data_end, tile_buffers);
    } else {
        get_tile_buffers(pbi, data, data_end, tile_buffers, start_tile, end_tile);
    }
    if ((*pbi).tile_data).is_null() || n_tiles != (*pbi).allocated_tiles {
        decoder_alloc_tile_data(pbi, n_tiles);
    }
    if ((*pbi).dcb.xd.seg_mask).is_null() {
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                    as *const core::ffi::c_char,
                2913 as u32,
                (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(*b"decode_tiles\0"))
                    .as_ptr(),
            );
        } else {
        };
        (*pbi).dcb.xd.seg_mask = aom_memalign(
            16 as usize,
            ((2 * ((1 << 7) * (1 << 7))) as usize)
                .wrapping_mul(::core::mem::size_of::<u8>() as usize),
        ) as *mut u8;
        if ((*pbi).dcb.xd.seg_mask).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate pbi->dcb.xd.seg_mask at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                        as *const core::ffi::c_char,
                    2913,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate pbi->dcb.xd.seg_mask\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
    }
    set_decode_func_pointers(&raw mut (*pbi).td, 0x3);
    (*td).dcb = (*pbi).dcb;
    (*td).dcb.corrupted = 0;
    (*td).dcb.mc_buf[0] = (*td).mc_buf[0];
    (*td).dcb.mc_buf[1] = (*td).mc_buf[1];
    (*td).dcb.xd.tmp_conv_dst = (*td).tmp_conv_dst;
    let mut j: i32 = 0;
    while j < 2 {
        (*td).dcb.xd.tmp_obmc_bufs[j as usize] = (*td).tmp_obmc_bufs[j as usize];
        j += 1;
    }
    tile_row = tile_rows_start;
    while tile_row < tile_rows_end {
        let row: i32 = if inv_row_order != 0 {
            tile_rows - 1 - tile_row
        } else {
            tile_row
        };
        tile_col = tile_cols_start;
        while tile_col < tile_cols_end {
            let col: i32 = if inv_col_order != 0 {
                tile_cols - 1 - tile_col
            } else {
                tile_col
            };
            let tile_data: *mut TileDataDec = ((*pbi).tile_data)
                .offset((row * (*tiles).cols) as isize)
                .offset(col as isize);
            let tile_bs_buf: *const TileBufferDec = &raw mut *(*tile_buffers.offset(row as isize))
                .as_mut_ptr()
                .offset(col as isize)
                as *mut TileBufferDec;
            if !(row * (*tiles).cols + col < start_tile || row * (*tiles).cols + col > end_tile) {
                (*td).bit_reader = &raw mut (*tile_data).bit_reader;
                memset(
                    &raw mut (*td).cb_buffer_base.dqcoeff as *mut [[tran_low_t; 16384]; 3]
                        as *mut core::ffi::c_void,
                    0,
                    ::core::mem::size_of::<[[tran_low_t; 16384]; 3]>() as usize,
                );
                av1_tile_init(&raw mut (*td).dcb.xd.tile, cm, row, col);
                (*td).dcb.xd.current_base_qindex = (*cm).quant_params.base_qindex;
                setup_bool_decoder(
                    &raw mut (*td).dcb.xd,
                    (*tile_bs_buf).data,
                    data_end,
                    (*tile_bs_buf).size,
                    &raw mut (*pbi).error,
                    (*td).bit_reader,
                    allow_update_cdf,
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
                        &raw mut (*pbi).error as *mut aom_internal_error_info,
                        AOM_CODEC_CORRUPT_FRAME,
                        b"Failed to decode tile data\0" as *const u8 as *const core::ffi::c_char,
                    );
                }
            }
            tile_col += 1;
        }
        tile_row += 1;
    }
    if (*tiles).large_scale != 0 {
        if n_tiles == 1 {
            return aom_reader_find_end(&raw mut (*(*pbi).tile_data).bit_reader);
        }
        return raw_data_end;
    }
    let tile_data_0: *mut TileDataDec = ((*pbi).tile_data).offset(end_tile as isize);
    return aom_reader_find_end(&raw mut (*tile_data_0).bit_reader);
}
unsafe extern "C-unwind" fn get_dec_job_info(tile_mt_info: *mut AV1DecTileMT) -> *mut TileJobsDec {
    let mut cur_job_info: *mut TileJobsDec = 0 as *mut TileJobsDec;
    crate::platform::sync_op(crate::platform::SyncOp::MutexLock(
        (*tile_mt_info).job_mutex,
    ));
    if (*tile_mt_info).jobs_dequeued < (*tile_mt_info).jobs_enqueued {
        cur_job_info = ((*tile_mt_info).job_queue).offset((*tile_mt_info).jobs_dequeued as isize);
        (*tile_mt_info).jobs_dequeued += 1;
    }
    crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(
        (*tile_mt_info).job_mutex,
    ));
    return cur_job_info;
}
#[inline]
unsafe extern "C-unwind" fn tile_worker_hook_init(
    pbi: *mut AV1Decoder,
    thread_data: *mut DecWorkerData,
    tile_buffer: *const TileBufferDec,
    tile_data: *mut TileDataDec,
    allow_update_cdf: u8,
) {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let td: *mut ThreadData = (*thread_data).td as *mut ThreadData;
    let tile_row: i32 = (*tile_data).tile_info.tile_row;
    let tile_col: i32 = (*tile_data).tile_info.tile_col;
    (*td).bit_reader = &raw mut (*tile_data).bit_reader;
    memset(
        &raw mut (*td).cb_buffer_base.dqcoeff as *mut [[tran_low_t; 16384]; 3]
            as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[[tran_low_t; 16384]; 3]>() as usize,
    );
    let xd: *mut MACROBLOCKD = &raw mut (*td).dcb.xd;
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
unsafe extern "C-unwind" fn tile_worker_hook(
    arg1: *mut core::ffi::c_void,
    arg2: *mut core::ffi::c_void,
) -> i32 {
    let thread_data: *mut DecWorkerData = arg1 as *mut DecWorkerData;
    let pbi: *mut AV1Decoder = arg2 as *mut AV1Decoder;
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let td: *mut ThreadData = (*thread_data).td as *mut ThreadData;
    let mut allow_update_cdf: u8 = 0;
    loop {
        match crate::jump::scope(
            (((*thread_data).error_info.jmp).as_mut_ptr()).cast(),
            || {
                (*thread_data).error_info.setjmp = 1;
                allow_update_cdf = (if (*cm).tiles.large_scale != 0 { 0 } else { 1 }) as u8;
                allow_update_cdf = (allow_update_cdf as i32 != 0
                    && !(*cm).features.disable_cdf_update) as i32
                    as u8;
                set_decode_func_pointers(td, 0x3);
                if cfg!(debug_assertions) as i32 != 0 && !((*cm).tiles.cols > 0) {
                    crate::platform::ferrisma_assert_fail(
                        b"cm->tiles.cols > 0\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                            as *const core::ffi::c_char,
                        3074 as u32,
                        (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                            *b"tile_worker_hook\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                while (*td).dcb.corrupted == 0 {
                    let cur_job_info: *mut TileJobsDec =
                        get_dec_job_info(&raw mut (*pbi).tile_mt_info);
                    if cur_job_info.is_null() {
                        break;
                    }
                    let tile_buffer: *const TileBufferDec = (*cur_job_info).tile_buffer;
                    let tile_data: *mut TileDataDec = (*cur_job_info).tile_data;
                    tile_worker_hook_init(
                        pbi,
                        thread_data,
                        tile_buffer,
                        tile_data,
                        allow_update_cdf,
                    );
                    let tile_row: i32 = (*tile_data).tile_info.tile_row;
                    let tile_col: i32 = (*tile_data).tile_info.tile_col;
                    decode_tile(pbi, td, tile_row, tile_col);
                }
                (*thread_data).error_info.setjmp = 0;
                return ((*td).dcb.corrupted == 0) as i32;
            },
        ) {
            Some(value) => return value,
            None => {
                (*thread_data).error_info.setjmp = 0;
                (*(*thread_data).td).dcb.corrupted = 1;
                return 0;
            }
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn get_max_row_mt_workers_per_tile(
    cm: *mut AV1_COMMON,
    tile: *const TileInfo,
) -> i32 {
    let sb_rows: i32 = av1_get_sb_rows_in_tile(cm, tile);
    let max_workers: i32 = if sb_rows == 1 {
        AOM_MIN_THREADS_PER_TILE
    } else {
        AOM_MAX_THREADS_PER_TILE
    };
    return max_workers;
}
unsafe extern "C-unwind" fn get_next_job_info(
    pbi: *mut AV1Decoder,
    next_job_info: *mut AV1DecRowMTJobInfo,
    end_of_frame: *mut i32,
) -> i32 {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let mut tile_data: *mut TileDataDec = 0 as *mut TileDataDec;
    let mut dec_row_mt_sync: *mut AV1DecRowMTSync = 0 as *mut AV1DecRowMTSync;
    let frame_row_mt_info: *mut AV1DecRowMTInfo = &raw mut (*pbi).frame_row_mt_info;
    let tile_rows_start: i32 = (*frame_row_mt_info).tile_rows_start;
    let tile_rows_end: i32 = (*frame_row_mt_info).tile_rows_end;
    let tile_cols_start: i32 = (*frame_row_mt_info).tile_cols_start;
    let tile_cols_end: i32 = (*frame_row_mt_info).tile_cols_end;
    let start_tile: i32 = (*frame_row_mt_info).start_tile;
    let end_tile: i32 = (*frame_row_mt_info).end_tile;
    let sb_mi_size: i32 = mi_size_wide[(*(*cm).seq_params).sb_size as usize] as i32;
    let mut num_mis_to_decode: i32 = 0;
    let mut num_threads_working: i32 = 0;
    let mut num_mis_waiting_for_decode: i32 = 0;
    let mut min_threads_working: i32 = i32::MAX;
    let mut max_mis_to_decode: i32 = 0;
    let mut tile_row_idx: i32 = 0;
    let mut tile_col_idx: i32 = 0;
    let mut tile_row: i32 = -1;
    let mut tile_col: i32 = -1;
    memset(
        next_job_info as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<AV1DecRowMTJobInfo>() as usize,
    );
    *end_of_frame = ((*frame_row_mt_info).mi_rows_decode_started
        == (*frame_row_mt_info).mi_rows_to_decode
        || (*frame_row_mt_info).row_mt_exit == 1) as i32;
    if *end_of_frame != 0 {
        return 1;
    }
    if cfg!(debug_assertions) as i32 != 0
        && !((*frame_row_mt_info).mi_rows_parse_done >= (*frame_row_mt_info).mi_rows_decode_started)
    {
        crate::platform::ferrisma_assert_fail(
            b"frame_row_mt_info->mi_rows_parse_done >= frame_row_mt_info->mi_rows_decode_started\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            3153 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"get_next_job_info\0"))
                .as_ptr(),
        );
    } else {
    };
    if (*frame_row_mt_info).mi_rows_parse_done == (*frame_row_mt_info).mi_rows_decode_started {
        return 0;
    }
    tile_row_idx = tile_rows_start;
    while tile_row_idx < tile_rows_end {
        tile_col_idx = tile_cols_start;
        while tile_col_idx < tile_cols_end {
            if !(tile_row_idx * (*cm).tiles.cols + tile_col_idx < start_tile
                || tile_row_idx * (*cm).tiles.cols + tile_col_idx > end_tile)
            {
                tile_data = ((*pbi).tile_data)
                    .offset((tile_row_idx * (*cm).tiles.cols) as isize)
                    .offset(tile_col_idx as isize);
                dec_row_mt_sync = &raw mut (*tile_data).dec_row_mt_sync;
                num_threads_working = (*dec_row_mt_sync).num_threads_working;
                num_mis_waiting_for_decode = ((*dec_row_mt_sync).mi_rows_parse_done
                    - (*dec_row_mt_sync).mi_rows_decode_started)
                    * (*dec_row_mt_sync).mi_cols;
                num_mis_to_decode = ((*dec_row_mt_sync).mi_rows
                    - (*dec_row_mt_sync).mi_rows_decode_started)
                    * (*dec_row_mt_sync).mi_cols;
                if cfg!(debug_assertions) as i32 != 0
                    && !(num_mis_to_decode >= num_mis_waiting_for_decode)
                {
                    crate::platform::ferrisma_assert_fail(
                        b"num_mis_to_decode >= num_mis_waiting_for_decode\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                            as *const core::ffi::c_char,
                        3178 as u32,
                        (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                            *b"get_next_job_info\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                if num_mis_waiting_for_decode > 0 {
                    if num_threads_working < min_threads_working {
                        min_threads_working = num_threads_working;
                        max_mis_to_decode = 0;
                    }
                    if num_threads_working == min_threads_working
                        && num_mis_to_decode > max_mis_to_decode
                        && num_threads_working
                            < get_max_row_mt_workers_per_tile(cm, &raw mut (*tile_data).tile_info)
                    {
                        max_mis_to_decode = num_mis_to_decode;
                        tile_row = tile_row_idx;
                        tile_col = tile_col_idx;
                    }
                }
            }
            tile_col_idx += 1;
        }
        tile_row_idx += 1;
    }
    if tile_row == -1 || tile_col == -1 {
        return 0;
    }
    tile_data = ((*pbi).tile_data)
        .offset((tile_row * (*cm).tiles.cols) as isize)
        .offset(tile_col as isize);
    dec_row_mt_sync = &raw mut (*tile_data).dec_row_mt_sync;
    (*next_job_info).tile_row = tile_row;
    (*next_job_info).tile_col = tile_col;
    (*next_job_info).mi_row =
        (*dec_row_mt_sync).mi_rows_decode_started + (*tile_data).tile_info.mi_row_start;
    (*dec_row_mt_sync).num_threads_working += 1;
    (*dec_row_mt_sync).mi_rows_decode_started += sb_mi_size;
    (*frame_row_mt_info).mi_rows_decode_started += sb_mi_size;
    if cfg!(debug_assertions) as i32 != 0
        && !((*frame_row_mt_info).mi_rows_parse_done >= (*frame_row_mt_info).mi_rows_decode_started)
    {
        crate::platform::ferrisma_assert_fail(
            b"frame_row_mt_info->mi_rows_parse_done >= frame_row_mt_info->mi_rows_decode_started\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            3212 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"get_next_job_info\0"))
                .as_ptr(),
        );
    } else {
    };
    if (*frame_row_mt_info).mi_rows_decode_started == (*frame_row_mt_info).mi_rows_to_decode {
        crate::platform::sync_op(crate::platform::SyncOp::CondBroadcast((*pbi).row_mt_cond_));
    }
    return 1;
}
#[inline]
unsafe extern "C-unwind" fn signal_parse_sb_row_done(
    pbi: *mut AV1Decoder,
    tile_data: *mut TileDataDec,
    sb_mi_size: i32,
) {
    let frame_row_mt_info: *mut AV1DecRowMTInfo = &raw mut (*pbi).frame_row_mt_info;
    crate::platform::sync_op(crate::platform::SyncOp::MutexLock((*pbi).row_mt_mutex_));
    if cfg!(debug_assertions) as i32 != 0
        && !((*frame_row_mt_info).mi_rows_parse_done >= (*frame_row_mt_info).mi_rows_decode_started)
    {
        crate::platform::ferrisma_assert_fail(
            b"frame_row_mt_info->mi_rows_parse_done >= frame_row_mt_info->mi_rows_decode_started\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            3231 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"signal_parse_sb_row_done\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*tile_data).dec_row_mt_sync.mi_rows_parse_done += sb_mi_size;
    (*frame_row_mt_info).mi_rows_parse_done += sb_mi_size;
    crate::platform::sync_op(crate::platform::SyncOp::CondSignal((*pbi).row_mt_cond_));
    crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock((*pbi).row_mt_mutex_));
}
#[inline]
unsafe extern "C-unwind" fn parse_tile_row_mt(
    pbi: *mut AV1Decoder,
    td: *mut ThreadData,
    tile_data: *mut TileDataDec,
) {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let sb_mi_size: i32 = mi_size_wide[(*(*cm).seq_params).sb_size as usize] as i32;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let tile_info: *const TileInfo = &raw mut (*tile_data).tile_info;
    let tile_row: i32 = (*tile_info).tile_row;
    let dcb: *mut DecoderCodingBlock = &raw mut (*td).dcb;
    let xd: *mut MACROBLOCKD = &raw mut (*dcb).xd;
    av1_zero_above_context(
        cm,
        xd,
        (*tile_info).mi_col_start,
        (*tile_info).mi_col_end,
        tile_row,
    );
    av1_reset_loop_filter_delta(xd, num_planes);
    av1_reset_loop_restoration(xd, num_planes);
    let mut mi_row: i32 = (*tile_info).mi_row_start;
    while mi_row < (*tile_info).mi_row_end {
        av1_zero_left_context(xd);
        let mut mi_col: i32 = (*tile_info).mi_col_start;
        while mi_col < (*tile_info).mi_col_end {
            set_cb_buffer(pbi, dcb, (*pbi).cb_buffer_base, num_planes, mi_row, mi_col);
            decode_partition(
                pbi,
                td,
                mi_row,
                mi_col,
                (*td).bit_reader,
                (*(*cm).seq_params).sb_size,
                0x1,
            );
            if aom_reader_has_overflowed((*td).bit_reader) != 0 {
                aom_merge_corrupted_flag(&raw mut (*dcb).corrupted, 1);
                return;
            }
            mi_col += (*(*cm).seq_params).mib_size;
        }
        signal_parse_sb_row_done(pbi, tile_data, sb_mi_size);
        mi_row += (*(*cm).seq_params).mib_size;
    }
    let corrupted: i32 = if check_trailing_bits_after_symbol_coder((*td).bit_reader) != 0 {
        1
    } else {
        0
    };
    aom_merge_corrupted_flag(&raw mut (*dcb).corrupted, corrupted);
}
unsafe extern "C-unwind" fn row_mt_worker_hook(
    arg1: *mut core::ffi::c_void,
    arg2: *mut core::ffi::c_void,
) -> i32 {
    let thread_data: *mut DecWorkerData = arg1 as *mut DecWorkerData;
    let pbi: *mut AV1Decoder = arg2 as *mut AV1Decoder;
    let td: *mut ThreadData = (*thread_data).td as *mut ThreadData;
    let mut allow_update_cdf: u8 = 0;
    let frame_row_mt_info: *mut AV1DecRowMTInfo = &raw mut (*pbi).frame_row_mt_info;
    (*td).dcb.corrupted = 0;
    loop {
        match crate::jump::scope(
            (((*thread_data).error_info.jmp).as_mut_ptr()).cast(),
            || {
                (*thread_data).error_info.setjmp = 1;
                let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
                allow_update_cdf = (if (*cm).tiles.large_scale != 0 { 0 } else { 1 }) as u8;
                allow_update_cdf = (allow_update_cdf as i32 != 0
                    && !(*cm).features.disable_cdf_update) as i32
                    as u8;
                set_decode_func_pointers(td, 0x1);
                if cfg!(debug_assertions) as i32 != 0 && !((*cm).tiles.cols > 0) {
                    crate::platform::ferrisma_assert_fail(
                        b"cm->tiles.cols > 0\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                            as *const core::ffi::c_char,
                        3324 as u32,
                        (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                            *b"row_mt_worker_hook\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                while (*td).dcb.corrupted == 0 {
                    let cur_job_info: *mut TileJobsDec =
                        get_dec_job_info(&raw mut (*pbi).tile_mt_info);
                    if cur_job_info.is_null() {
                        break;
                    }
                    let tile_buffer: *const TileBufferDec = (*cur_job_info).tile_buffer;
                    let tile_data: *mut TileDataDec = (*cur_job_info).tile_data;
                    tile_worker_hook_init(
                        pbi,
                        thread_data,
                        tile_buffer,
                        tile_data,
                        allow_update_cdf,
                    );
                    crate::platform::sync_op(crate::platform::SyncOp::MutexLock(
                        (*pbi).row_mt_mutex_,
                    ));
                    (*tile_data).dec_row_mt_sync.num_threads_working += 1;
                    crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(
                        (*pbi).row_mt_mutex_,
                    ));
                    parse_tile_row_mt(pbi, td, tile_data);
                    crate::platform::sync_op(crate::platform::SyncOp::MutexLock(
                        (*pbi).row_mt_mutex_,
                    ));
                    (*tile_data).dec_row_mt_sync.num_threads_working -= 1;
                    crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(
                        (*pbi).row_mt_mutex_,
                    ));
                }
                if (*td).dcb.corrupted != 0 {
                    (*thread_data).error_info.setjmp = 0;
                    crate::platform::sync_op(crate::platform::SyncOp::MutexLock(
                        (*pbi).row_mt_mutex_,
                    ));
                    (*frame_row_mt_info).row_mt_exit = 1;
                    crate::platform::sync_op(crate::platform::SyncOp::CondBroadcast(
                        (*pbi).row_mt_cond_,
                    ));
                    crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(
                        (*pbi).row_mt_mutex_,
                    ));
                    return 0;
                }
                set_decode_func_pointers(td, 0x2);
                loop {
                    let mut next_job_info: AV1DecRowMTJobInfo = AV1DecRowMTJobInfo {
                        tile_row: 0,
                        tile_col: 0,
                        mi_row: 0,
                    };
                    let mut end_of_frame: i32 = 0;
                    crate::platform::sync_op(crate::platform::SyncOp::MutexLock(
                        (*pbi).row_mt_mutex_,
                    ));
                    while get_next_job_info(pbi, &raw mut next_job_info, &raw mut end_of_frame) == 0
                    {
                        crate::platform::sync_op(crate::platform::SyncOp::CondWait(
                            (*pbi).row_mt_cond_,
                            (*pbi).row_mt_mutex_,
                        ));
                    }
                    crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(
                        (*pbi).row_mt_mutex_,
                    ));
                    if end_of_frame != 0 {
                        break;
                    }
                    let tile_row: i32 = next_job_info.tile_row;
                    let tile_col: i32 = next_job_info.tile_col;
                    let mi_row: i32 = next_job_info.mi_row;
                    let tile_data_0: *mut TileDataDec = ((*pbi).tile_data)
                        .offset((tile_row * (*cm).tiles.cols) as isize)
                        .offset(tile_col as isize);
                    let dec_row_mt_sync: *mut AV1DecRowMTSync =
                        &raw mut (*tile_data_0).dec_row_mt_sync;
                    av1_tile_init(&raw mut (*td).dcb.xd.tile, cm, tile_row, tile_col);
                    av1_init_macroblockd(cm, &raw mut (*td).dcb.xd);
                    (*td).dcb.xd.error_info = &raw mut (*thread_data).error_info;
                    decode_tile_sb_row(pbi, td, &raw mut (*tile_data_0).tile_info, mi_row);
                    crate::platform::sync_op(crate::platform::SyncOp::MutexLock(
                        (*pbi).row_mt_mutex_,
                    ));
                    (*dec_row_mt_sync).num_threads_working -= 1;
                    crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(
                        (*pbi).row_mt_mutex_,
                    ));
                }
                (*thread_data).error_info.setjmp = 0;
                return ((*td).dcb.corrupted == 0) as i32;
            },
        ) {
            Some(value) => return value,
            None => {
                (*thread_data).error_info.setjmp = 0;
                (*(*thread_data).td).dcb.corrupted = 1;
                crate::platform::sync_op(crate::platform::SyncOp::MutexLock((*pbi).row_mt_mutex_));
                (*frame_row_mt_info).row_mt_exit = 1;
                crate::platform::sync_op(crate::platform::SyncOp::CondBroadcast(
                    (*pbi).row_mt_cond_,
                ));
                crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(
                    (*pbi).row_mt_mutex_,
                ));
                signal_decoding_done_for_erroneous_row(pbi, &raw mut (*(*thread_data).td).dcb.xd);
                return 0;
            }
        }
    }
}
unsafe extern "C-unwind" fn compare_tile_buffers(
    a: *const core::ffi::c_void,
    b: *const core::ffi::c_void,
) -> i32 {
    let buf1: *const TileJobsDec = a as *const TileJobsDec;
    let buf2: *const TileJobsDec = b as *const TileJobsDec;
    return (*(*buf2).tile_buffer).size as i32 - (*(*buf1).tile_buffer).size as i32;
}
#[inline]
unsafe extern "C-unwind" fn enqueue_tile_jobs(
    pbi: *mut AV1Decoder,
    cm: *mut AV1_COMMON,
    tile_rows_start: i32,
    tile_rows_end: i32,
    tile_cols_start: i32,
    tile_cols_end: i32,
    start_tile: i32,
    end_tile: i32,
) {
    let tile_mt_info: *mut AV1DecTileMT = &raw mut (*pbi).tile_mt_info;
    let mut tile_job_queue: *mut TileJobsDec = (*tile_mt_info).job_queue;
    (*tile_mt_info).jobs_enqueued = 0;
    (*tile_mt_info).jobs_dequeued = 0;
    let mut row: i32 = tile_rows_start;
    while row < tile_rows_end {
        let mut col: i32 = tile_cols_start;
        while col < tile_cols_end {
            if !(row * (*cm).tiles.cols + col < start_tile
                || row * (*cm).tiles.cols + col > end_tile)
            {
                (*tile_job_queue).tile_buffer =
                    &raw mut *(*((*pbi).tile_buffers).as_mut_ptr().offset(row as isize))
                        .as_mut_ptr()
                        .offset(col as isize) as *mut TileBufferDec;
                (*tile_job_queue).tile_data = ((*pbi).tile_data)
                    .offset((row * (*cm).tiles.cols) as isize)
                    .offset(col as isize);
                tile_job_queue = tile_job_queue.offset(1);
                (*tile_mt_info).jobs_enqueued += 1;
            }
            col += 1;
        }
        row += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn alloc_dec_jobs(
    tile_mt_info: *mut AV1DecTileMT,
    cm: *mut AV1_COMMON,
    tile_rows: i32,
    tile_cols: i32,
) {
    (*tile_mt_info).alloc_tile_rows = tile_rows;
    (*tile_mt_info).alloc_tile_cols = tile_cols;
    let num_tiles: i32 = tile_rows * tile_cols;
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            3450 as u32,
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"alloc_dec_jobs\0"))
                .as_ptr(),
        );
    } else {
    };
    (*tile_mt_info).job_mutex = aom_malloc(
        (::core::mem::size_of::<pthread_mutex_t>() as usize).wrapping_mul(num_tiles as usize),
    ) as *mut pthread_mutex_t;
    if ((*tile_mt_info).job_mutex).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate tile_mt_info->job_mutex at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                    as *const core::ffi::c_char,
                3450,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate tile_mt_info->job_mutex\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    let mut i: i32 = 0;
    while i < num_tiles {
        crate::platform::sync_op(crate::platform::SyncOp::MutexInit(
            &raw mut *((*tile_mt_info).job_mutex).offset(i as isize),
            0 as *const pthread_mutexattr_t,
        ));
        i += 1;
    }
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            3458 as u32,
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"alloc_dec_jobs\0"))
                .as_ptr(),
        );
    } else {
    };
    (*tile_mt_info).job_queue = aom_malloc(
        (::core::mem::size_of::<TileJobsDec>() as usize).wrapping_mul(num_tiles as usize),
    ) as *mut TileJobsDec;
    if ((*tile_mt_info).job_queue).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate tile_mt_info->job_queue at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                    as *const core::ffi::c_char,
                3458,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate tile_mt_info->job_queue\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_free_mc_tmp_buf")]
pub unsafe extern "C-unwind" fn av1_free_mc_tmp_buf(thread_data: *mut ThreadData) {
    let mut ref_0: i32 = 0;
    ref_0 = 0;
    while ref_0 < 2 {
        if (*thread_data).mc_buf_use_highbd != 0 {
            aom_free(
                (((*thread_data).mc_buf[ref_0 as usize] as usize) << 1) as *mut u16
                    as *mut core::ffi::c_void,
            );
        } else {
            aom_free((*thread_data).mc_buf[ref_0 as usize] as *mut core::ffi::c_void);
        }
        (*thread_data).mc_buf[ref_0 as usize] = 0 as *mut u8;
        ref_0 += 1;
    }
    (*thread_data).mc_buf_size = 0;
    (*thread_data).mc_buf_use_highbd = 0;
    aom_free((*thread_data).tmp_conv_dst as *mut core::ffi::c_void);
    (*thread_data).tmp_conv_dst = 0 as *mut CONV_BUF_TYPE;
    aom_free((*thread_data).seg_mask as *mut core::ffi::c_void);
    (*thread_data).seg_mask = 0 as *mut u8;
    let mut i: i32 = 0;
    while i < 2 {
        aom_free((*thread_data).tmp_obmc_bufs[i as usize] as *mut core::ffi::c_void);
        (*thread_data).tmp_obmc_bufs[i as usize] = 0 as *mut u8;
        i += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn allocate_mc_tmp_buf(
    cm: *mut AV1_COMMON,
    thread_data: *mut ThreadData,
    buf_size: i32,
    use_highbd: i32,
) {
    let mut ref_0: i32 = 0;
    while ref_0 < 2 {
        if use_highbd != 0 {
            let mut hbd_mc_buf: *mut u16 = 0 as *mut u16;
            if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                        as *const core::ffi::c_char,
                    3494 as u32,
                    (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                        *b"allocate_mc_tmp_buf\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            hbd_mc_buf = aom_memalign(16 as usize, buf_size as usize) as *mut u16;
            if hbd_mc_buf.is_null() {
                if cfg!(debug_assertions) {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate hbd_mc_buf at %s:%d\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                            as *const core::ffi::c_char,
                        3494,
                    );
                } else {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate hbd_mc_buf\0" as *const u8 as *const core::ffi::c_char,
                    );
                }
            }
            memset(hbd_mc_buf as *mut core::ffi::c_void, 0, buf_size as usize);
            (*thread_data).mc_buf[ref_0 as usize] = (hbd_mc_buf as usize >> 1) as *mut u8;
        } else {
            if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                        as *const core::ffi::c_char,
                    3499 as u32,
                    (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                        *b"allocate_mc_tmp_buf\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            (*thread_data).mc_buf[ref_0 as usize] =
                aom_memalign(16 as usize, buf_size as usize) as *mut u8;
            if ((*thread_data).mc_buf[ref_0 as usize]).is_null() {
                if cfg!(debug_assertions) {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate thread_data->mc_buf[ref] at %s:%d\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                            as *const core::ffi::c_char,
                        3499,
                    );
                } else {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate thread_data->mc_buf[ref]\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
            }
            memset(
                (*thread_data).mc_buf[ref_0 as usize] as *mut core::ffi::c_void,
                0,
                buf_size as usize,
            );
        }
        ref_0 += 1;
    }
    (*thread_data).mc_buf_size = buf_size as i32;
    (*thread_data).mc_buf_use_highbd = use_highbd;
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            3508 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"allocate_mc_tmp_buf\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*thread_data).tmp_conv_dst = aom_memalign(
        32 as usize,
        (((1 << 7) * (1 << 7)) as usize)
            .wrapping_mul(::core::mem::size_of::<CONV_BUF_TYPE>() as usize),
    ) as *mut CONV_BUF_TYPE;
    if ((*thread_data).tmp_conv_dst).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate thread_data->tmp_conv_dst at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                    as *const core::ffi::c_char,
                3508,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate thread_data->tmp_conv_dst\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            3511 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"allocate_mc_tmp_buf\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*thread_data).seg_mask = aom_memalign(
        16 as usize,
        ((2 * ((1 << 7) * (1 << 7))) as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
    ) as *mut u8;
    if ((*thread_data).seg_mask).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate thread_data->seg_mask at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                    as *const core::ffi::c_char,
                3511,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate thread_data->seg_mask\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    let mut i: i32 = 0;
    while i < 2 {
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                    as *const core::ffi::c_char,
                3517 as u32,
                (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                    *b"allocate_mc_tmp_buf\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*thread_data).tmp_obmc_bufs[i as usize] = aom_memalign(
            16 as usize,
            ((2 * 3 * ((1 << 7) * (1 << 7))) as usize)
                .wrapping_mul(::core::mem::size_of::<u8>() as usize),
        ) as *mut u8;
        if ((*thread_data).tmp_obmc_bufs[i as usize]).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate thread_data->tmp_obmc_bufs[i] at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                        as *const core::ffi::c_char,
                    3517,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate thread_data->tmp_obmc_bufs[i]\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
        i += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn reset_dec_workers(
    pbi: *mut AV1Decoder,
    worker_hook: AVxWorkerHook,
    num_workers: i32,
) {
    let winterface: *const AVxWorkerInterface =
        aom_get_worker_interface() as *const AVxWorkerInterface;
    let mut worker_idx: i32 = 0;
    while worker_idx < num_workers {
        let worker: *mut AVxWorker =
            &raw mut *((*pbi).tile_workers).offset(worker_idx as isize) as *mut AVxWorker;
        let thread_data: *mut DecWorkerData = ((*pbi).thread_data).offset(worker_idx as isize);
        (*(*thread_data).td).dcb = (*pbi).dcb;
        (*(*thread_data).td).dcb.corrupted = 0;
        (*(*thread_data).td).dcb.mc_buf[0] = (*(*thread_data).td).mc_buf[0];
        (*(*thread_data).td).dcb.mc_buf[1] = (*(*thread_data).td).mc_buf[1];
        (*(*thread_data).td).dcb.xd.tmp_conv_dst = (*(*thread_data).td).tmp_conv_dst;
        if worker_idx != 0 {
            (*(*thread_data).td).dcb.xd.seg_mask = (*(*thread_data).td).seg_mask;
        }
        let mut j: i32 = 0;
        while j < 2 {
            (*(*thread_data).td).dcb.xd.tmp_obmc_bufs[j as usize] =
                (*(*thread_data).td).tmp_obmc_bufs[j as usize];
            j += 1;
        }
        ((*winterface).sync).expect("non-null function pointer")(worker);
        (*worker).hook = worker_hook;
        (*worker).data1 = thread_data as *mut core::ffi::c_void;
        (*worker).data2 = pbi as *mut core::ffi::c_void;
        worker_idx += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn launch_dec_workers(
    pbi: *mut AV1Decoder,
    data_end: *const u8,
    num_workers: i32,
) {
    let winterface: *const AVxWorkerInterface =
        aom_get_worker_interface() as *const AVxWorkerInterface;
    let mut worker_idx: i32 = num_workers - 1;
    while worker_idx >= 0 {
        let worker: *mut AVxWorker =
            &raw mut *((*pbi).tile_workers).offset(worker_idx as isize) as *mut AVxWorker;
        let thread_data: *mut DecWorkerData = (*worker).data1 as *mut DecWorkerData;
        (*thread_data).data_end = data_end;
        (*worker).had_error = 0;
        if worker_idx == 0 {
            ((*winterface).execute).expect("non-null function pointer")(worker);
        } else {
            ((*winterface).launch).expect("non-null function pointer")(worker);
        }
        worker_idx -= 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn sync_dec_workers(pbi: *mut AV1Decoder, num_workers: i32) {
    let winterface: *const AVxWorkerInterface =
        aom_get_worker_interface() as *const AVxWorkerInterface;
    let mut corrupted: i32 = 0;
    let mut worker_idx: i32 = num_workers;
    while worker_idx > 0 {
        let worker: *mut AVxWorker =
            &raw mut *((*pbi).tile_workers).offset((worker_idx - 1) as isize) as *mut AVxWorker;
        aom_merge_corrupted_flag(
            &raw mut corrupted,
            (((*winterface).sync).expect("non-null function pointer")(worker) == 0) as i32,
        );
        worker_idx -= 1;
    }
    (*pbi).dcb.corrupted = corrupted;
}
#[inline]
unsafe extern "C-unwind" fn decode_mt_init(pbi: *mut AV1Decoder) {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let winterface: *const AVxWorkerInterface =
        aom_get_worker_interface() as *const AVxWorkerInterface;
    let mut worker_idx: i32 = 0;
    if (*pbi).num_workers == 0 {
        let num_threads: i32 = (*pbi).max_threads;
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                    as *const core::ffi::c_char,
                3593 as u32,
                (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"decode_mt_init\0"))
                    .as_ptr(),
            );
        } else {
        };
        (*pbi).tile_workers = aom_malloc(
            (num_threads as usize).wrapping_mul(::core::mem::size_of::<AVxWorker>() as usize),
        ) as *mut AVxWorker;
        if ((*pbi).tile_workers).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate pbi->tile_workers at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                        as *const core::ffi::c_char,
                    3593,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate pbi->tile_workers\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                    as *const core::ffi::c_char,
                3595 as u32,
                (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"decode_mt_init\0"))
                    .as_ptr(),
            );
        } else {
        };
        (*pbi).thread_data = aom_calloc(
            num_threads as usize,
            ::core::mem::size_of::<DecWorkerData>() as usize,
        ) as *mut DecWorkerData;
        if ((*pbi).thread_data).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate pbi->thread_data at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                        as *const core::ffi::c_char,
                    3595,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate pbi->thread_data\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
        worker_idx = 0;
        while worker_idx < num_threads {
            let worker: *mut AVxWorker =
                &raw mut *((*pbi).tile_workers).offset(worker_idx as isize) as *mut AVxWorker;
            let thread_data: *mut DecWorkerData = ((*pbi).thread_data).offset(worker_idx as isize);
            ((*winterface).init).expect("non-null function pointer")(worker);
            (*worker).thread_name = b"aom tile worker\0" as *const u8 as *const core::ffi::c_char;
            if worker_idx != 0
                && ((*winterface).reset).expect("non-null function pointer")(worker) == 0
            {
                aom_internal_error(
                    &raw mut (*pbi).error as *mut aom_internal_error_info,
                    AOM_CODEC_ERROR,
                    b"Tile decoder thread creation failed\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
            (*pbi).num_workers += 1;
            if worker_idx != 0 {
                if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
                    crate::platform::ferrisma_assert_fail(
                        b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                            as *const core::ffi::c_char,
                        3612 as u32,
                        (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(
                            *b"decode_mt_init\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                (*thread_data).td =
                    aom_memalign(32 as usize, ::core::mem::size_of::<ThreadData>() as usize)
                        as *mut ThreadData;
                if ((*thread_data).td).is_null() {
                    if cfg!(debug_assertions) {
                        aom_internal_error(
                            (*cm).error,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate thread_data->td at %s:%d\0" as *const u8
                                as *const core::ffi::c_char,
                            b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                                as *const core::ffi::c_char,
                            3612,
                        );
                    } else {
                        aom_internal_error(
                            (*cm).error,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate thread_data->td\0" as *const u8
                                as *const core::ffi::c_char,
                        );
                    }
                }
                memset(
                    (*thread_data).td as *mut core::ffi::c_void,
                    0,
                    ::core::mem::size_of::<ThreadData>() as usize,
                );
            } else {
                (*thread_data).td = &raw mut (*pbi).td as *mut ThreadData;
            }
            (*thread_data).error_info.error_code = AOM_CODEC_OK;
            (*thread_data).error_info.setjmp = 0;
            worker_idx += 1;
        }
    }
    let use_highbd: i32 = (*(*cm).seq_params).use_highbitdepth as i32;
    let buf_size: i32 = MC_TEMP_BUF_PELS << use_highbd;
    worker_idx = 1;
    while worker_idx < (*pbi).max_threads {
        let thread_data_0: *mut DecWorkerData = ((*pbi).thread_data).offset(worker_idx as isize);
        if (*(*thread_data_0).td).mc_buf_size != buf_size as i32 {
            av1_free_mc_tmp_buf((*thread_data_0).td as *mut ThreadData);
            allocate_mc_tmp_buf(
                cm,
                (*thread_data_0).td as *mut ThreadData,
                buf_size,
                use_highbd,
            );
        }
        worker_idx += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn tile_mt_queue(
    pbi: *mut AV1Decoder,
    tile_cols: i32,
    tile_rows: i32,
    tile_rows_start: i32,
    tile_rows_end: i32,
    tile_cols_start: i32,
    tile_cols_end: i32,
    start_tile: i32,
    end_tile: i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    if (*pbi).tile_mt_info.alloc_tile_cols != tile_cols
        || (*pbi).tile_mt_info.alloc_tile_rows != tile_rows
    {
        av1_dealloc_dec_jobs(&raw mut (*pbi).tile_mt_info);
        alloc_dec_jobs(&raw mut (*pbi).tile_mt_info, cm, tile_rows, tile_cols);
    }
    enqueue_tile_jobs(
        pbi,
        cm,
        tile_rows_start,
        tile_rows_end,
        tile_cols_start,
        tile_cols_end,
        start_tile,
        end_tile,
    );
    qsort(
        (*pbi).tile_mt_info.job_queue as *mut core::ffi::c_void,
        (*pbi).tile_mt_info.jobs_enqueued as usize,
        ::core::mem::size_of::<TileJobsDec>() as usize,
        Some(compare_tile_buffers),
    );
}
unsafe extern "C-unwind" fn decode_tiles_mt(
    pbi: *mut AV1Decoder,
    data: *const u8,
    data_end: *const u8,
    start_tile: i32,
    end_tile: i32,
) -> *const u8 {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let tiles: *mut CommonTileParams = &raw mut (*cm).tiles;
    let tile_cols: i32 = (*tiles).cols;
    let tile_rows: i32 = (*tiles).rows;
    let n_tiles: i32 = tile_cols * tile_rows;
    let tile_buffers: *mut [TileBufferDec; 64] =
        ((*pbi).tile_buffers).as_mut_ptr() as *mut [TileBufferDec; 64];
    let dec_tile_row: i32 = if (*pbi).dec_tile_row < tile_rows {
        (*pbi).dec_tile_row
    } else {
        tile_rows
    };
    let single_row: i32 = ((*pbi).dec_tile_row >= 0) as i32;
    let dec_tile_col: i32 = if (*pbi).dec_tile_col < tile_cols {
        (*pbi).dec_tile_col
    } else {
        tile_cols
    };
    let single_col: i32 = ((*pbi).dec_tile_col >= 0) as i32;
    let mut tile_rows_start: i32 = 0;
    let mut tile_rows_end: i32 = 0;
    let mut tile_cols_start: i32 = 0;
    let mut tile_cols_end: i32 = 0;
    let mut tile_count_tg: i32 = 0;
    let mut num_workers: i32 = 0;
    let mut raw_data_end: *const u8 = 0 as *const u8;
    if (*tiles).large_scale != 0 {
        tile_rows_start = if single_row != 0 { dec_tile_row } else { 0 };
        tile_rows_end = if single_row != 0 {
            dec_tile_row + 1
        } else {
            tile_rows
        };
        tile_cols_start = if single_col != 0 { dec_tile_col } else { 0 };
        tile_cols_end = if single_col != 0 {
            tile_cols_start + 1
        } else {
            tile_cols
        };
    } else {
        tile_rows_start = 0;
        tile_rows_end = tile_rows;
        tile_cols_start = 0;
        tile_cols_end = tile_cols;
    }
    tile_count_tg = end_tile - start_tile + 1;
    num_workers = if (*pbi).max_threads < tile_count_tg {
        (*pbi).max_threads
    } else {
        tile_count_tg
    };
    if tile_rows_end <= tile_rows_start
        || tile_cols_end <= tile_cols_start
        || tile_rows_start * tile_cols + tile_cols_start > end_tile
        || ((tile_rows_end - 1) * tile_cols + tile_cols_end - 1) < start_tile
    {
        return data;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(tile_rows <= 64) {
        crate::platform::ferrisma_assert_fail(
            b"tile_rows <= MAX_TILE_ROWS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            3692 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"decode_tiles_mt\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(tile_cols <= 64) {
        crate::platform::ferrisma_assert_fail(
            b"tile_cols <= MAX_TILE_COLS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            3693 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"decode_tiles_mt\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(tile_count_tg > 0) {
        crate::platform::ferrisma_assert_fail(
            b"tile_count_tg > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            3694 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"decode_tiles_mt\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(num_workers > 0) {
        crate::platform::ferrisma_assert_fail(
            b"num_workers > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            3695 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"decode_tiles_mt\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(start_tile <= end_tile) {
        crate::platform::ferrisma_assert_fail(
            b"start_tile <= end_tile\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            3696 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"decode_tiles_mt\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(start_tile >= 0 && end_tile < n_tiles) {
        crate::platform::ferrisma_assert_fail(
            b"start_tile >= 0 && end_tile < n_tiles\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            3697 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"decode_tiles_mt\0"))
                .as_ptr(),
        );
    } else {
    };
    decode_mt_init(pbi);
    if (*tiles).large_scale != 0 {
        if cfg!(debug_assertions) as i32 != 0 && !((*pbi).ext_tile_debug == 1 as u32) {
            crate::platform::ferrisma_assert_fail(
                b"pbi->ext_tile_debug == 1\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                    as *const core::ffi::c_char,
                3703 as u32,
                (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                    *b"decode_tiles_mt\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    if (*tiles).large_scale != 0 {
        raw_data_end = get_ls_tile_buffers(pbi, data, data_end, tile_buffers);
    } else {
        get_tile_buffers(pbi, data, data_end, tile_buffers, start_tile, end_tile);
    }
    if ((*pbi).tile_data).is_null() || n_tiles != (*pbi).allocated_tiles {
        decoder_alloc_tile_data(pbi, n_tiles);
    }
    if ((*pbi).dcb.xd.seg_mask).is_null() {
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                    as *const core::ffi::c_char,
                3716 as u32,
                (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                    *b"decode_tiles_mt\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*pbi).dcb.xd.seg_mask = aom_memalign(
            16 as usize,
            ((2 * ((1 << 7) * (1 << 7))) as usize)
                .wrapping_mul(::core::mem::size_of::<u8>() as usize),
        ) as *mut u8;
        if ((*pbi).dcb.xd.seg_mask).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate pbi->dcb.xd.seg_mask at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                        as *const core::ffi::c_char,
                    3716,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate pbi->dcb.xd.seg_mask\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
    }
    let mut row: i32 = 0;
    while row < tile_rows {
        let mut col: i32 = 0;
        while col < tile_cols {
            let tile_data: *mut TileDataDec = ((*pbi).tile_data)
                .offset((row * (*tiles).cols) as isize)
                .offset(col as isize);
            av1_tile_init(&raw mut (*tile_data).tile_info, cm, row, col);
            col += 1;
        }
        row += 1;
    }
    tile_mt_queue(
        pbi,
        tile_cols,
        tile_rows,
        tile_rows_start,
        tile_rows_end,
        tile_cols_start,
        tile_cols_end,
        start_tile,
        end_tile,
    );
    reset_dec_workers(pbi, Some(tile_worker_hook), num_workers);
    launch_dec_workers(pbi, data_end, num_workers);
    sync_dec_workers(pbi, num_workers);
    if (*pbi).dcb.corrupted != 0 {
        aom_internal_error(
            &raw mut (*pbi).error as *mut aom_internal_error_info,
            AOM_CODEC_CORRUPT_FRAME,
            b"Failed to decode tile data\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    if (*tiles).large_scale != 0 {
        if n_tiles == 1 {
            return aom_reader_find_end(&raw mut (*(*pbi).tile_data).bit_reader);
        }
        return raw_data_end;
    }
    let tile_data_0: *mut TileDataDec = ((*pbi).tile_data).offset(end_tile as isize);
    return aom_reader_find_end(&raw mut (*tile_data_0).bit_reader);
}
#[inline]
unsafe extern "C-unwind" fn dec_alloc_cb_buf(pbi: *mut AV1Decoder) {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let size: i32 = (((*cm).mi_params.mi_rows >> (*(*cm).seq_params).mib_size_log2) + 1)
        * (((*cm).mi_params.mi_cols >> (*(*cm).seq_params).mib_size_log2) + 1);
    if (*pbi).cb_buffer_alloc_size < size {
        av1_dec_free_cb_buf(pbi);
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                    as *const core::ffi::c_char,
                3757 as u32,
                (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                    *b"dec_alloc_cb_buf\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*pbi).cb_buffer_base = aom_memalign(
            32 as usize,
            (::core::mem::size_of::<CB_BUFFER>() as usize).wrapping_mul(size as usize),
        ) as *mut CB_BUFFER;
        if ((*pbi).cb_buffer_base).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate pbi->cb_buffer_base at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                        as *const core::ffi::c_char,
                    3757,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate pbi->cb_buffer_base\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
        memset(
            (*pbi).cb_buffer_base as *mut core::ffi::c_void,
            0,
            (::core::mem::size_of::<CB_BUFFER>() as usize).wrapping_mul(size as usize),
        );
        (*pbi).cb_buffer_alloc_size = size;
    }
}
#[inline]
unsafe extern "C-unwind" fn row_mt_frame_init(
    pbi: *mut AV1Decoder,
    tile_rows_start: i32,
    tile_rows_end: i32,
    tile_cols_start: i32,
    tile_cols_end: i32,
    start_tile: i32,
    end_tile: i32,
    max_sb_rows: i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let frame_row_mt_info: *mut AV1DecRowMTInfo = &raw mut (*pbi).frame_row_mt_info;
    (*frame_row_mt_info).tile_rows_start = tile_rows_start;
    (*frame_row_mt_info).tile_rows_end = tile_rows_end;
    (*frame_row_mt_info).tile_cols_start = tile_cols_start;
    (*frame_row_mt_info).tile_cols_end = tile_cols_end;
    (*frame_row_mt_info).start_tile = start_tile;
    (*frame_row_mt_info).end_tile = end_tile;
    (*frame_row_mt_info).mi_rows_to_decode = 0;
    (*frame_row_mt_info).mi_rows_parse_done = 0;
    (*frame_row_mt_info).mi_rows_decode_started = 0;
    (*frame_row_mt_info).row_mt_exit = 0;
    let mut tile_row: i32 = tile_rows_start;
    while tile_row < tile_rows_end {
        let mut tile_col: i32 = tile_cols_start;
        while tile_col < tile_cols_end {
            if !(tile_row * (*cm).tiles.cols + tile_col < start_tile
                || tile_row * (*cm).tiles.cols + tile_col > end_tile)
            {
                let tile_data: *mut TileDataDec = ((*pbi).tile_data)
                    .offset((tile_row * (*cm).tiles.cols) as isize)
                    .offset(tile_col as isize);
                let tile_info: *const TileInfo = &raw mut (*tile_data).tile_info;
                (*tile_data).dec_row_mt_sync.mi_rows_parse_done = 0;
                (*tile_data).dec_row_mt_sync.mi_rows_decode_started = 0;
                (*tile_data).dec_row_mt_sync.num_threads_working = 0;
                (*tile_data).dec_row_mt_sync.mi_rows = (*tile_info).mi_row_end
                    - (*tile_info).mi_row_start
                    + ((1 << (*(*cm).seq_params).mib_size_log2) - 1)
                    & !((1 << (*(*cm).seq_params).mib_size_log2) - 1);
                (*tile_data).dec_row_mt_sync.mi_cols = (*tile_info).mi_col_end
                    - (*tile_info).mi_col_start
                    + ((1 << (*(*cm).seq_params).mib_size_log2) - 1)
                    & !((1 << (*(*cm).seq_params).mib_size_log2) - 1);
                (*tile_data)
                    .dec_row_mt_sync
                    .intrabc_extra_top_right_sb_delay =
                    av1_get_intrabc_extra_top_right_sb_delay(cm);
                (*frame_row_mt_info).mi_rows_to_decode += (*tile_data).dec_row_mt_sync.mi_rows;
                memset(
                    (*tile_data).dec_row_mt_sync.cur_sb_col as *mut core::ffi::c_void,
                    -1,
                    (::core::mem::size_of::<i32>() as usize).wrapping_mul(max_sb_rows as usize),
                );
            }
            tile_col += 1;
        }
        tile_row += 1;
    }
    if ((*pbi).row_mt_mutex_).is_null() {
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                    as *const core::ffi::c_char,
                3815 as u32,
                (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                    *b"row_mt_frame_init\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*pbi).row_mt_mutex_ =
            aom_malloc(::core::mem::size_of::<pthread_mutex_t>() as usize) as *mut pthread_mutex_t;
        if ((*pbi).row_mt_mutex_).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate pbi->row_mt_mutex_ at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                        as *const core::ffi::c_char,
                    3815,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate pbi->row_mt_mutex_\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
        if !((*pbi).row_mt_mutex_).is_null() {
            crate::platform::sync_op(crate::platform::SyncOp::MutexInit(
                (*pbi).row_mt_mutex_,
                0 as *const pthread_mutexattr_t,
            ));
        }
    }
    if ((*pbi).row_mt_cond_).is_null() {
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                    as *const core::ffi::c_char,
                3823 as u32,
                (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                    *b"row_mt_frame_init\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*pbi).row_mt_cond_ =
            aom_malloc(::core::mem::size_of::<pthread_cond_t>() as usize) as *mut pthread_cond_t;
        if ((*pbi).row_mt_cond_).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate pbi->row_mt_cond_ at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                        as *const core::ffi::c_char,
                    3823,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate pbi->row_mt_cond_\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
        if !((*pbi).row_mt_cond_).is_null() {
            crate::platform::sync_op(crate::platform::SyncOp::CondInit(
                (*pbi).row_mt_cond_,
                0 as *const pthread_condattr_t,
            ));
        }
    }
}
unsafe extern "C-unwind" fn decode_tiles_row_mt(
    pbi: *mut AV1Decoder,
    data: *const u8,
    data_end: *const u8,
    start_tile: i32,
    end_tile: i32,
) -> *const u8 {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let tiles: *mut CommonTileParams = &raw mut (*cm).tiles;
    let tile_cols: i32 = (*tiles).cols;
    let tile_rows: i32 = (*tiles).rows;
    let n_tiles: i32 = tile_cols * tile_rows;
    let tile_buffers: *mut [TileBufferDec; 64] =
        ((*pbi).tile_buffers).as_mut_ptr() as *mut [TileBufferDec; 64];
    let dec_tile_row: i32 = if (*pbi).dec_tile_row < tile_rows {
        (*pbi).dec_tile_row
    } else {
        tile_rows
    };
    let single_row: i32 = ((*pbi).dec_tile_row >= 0) as i32;
    let dec_tile_col: i32 = if (*pbi).dec_tile_col < tile_cols {
        (*pbi).dec_tile_col
    } else {
        tile_cols
    };
    let single_col: i32 = ((*pbi).dec_tile_col >= 0) as i32;
    let mut tile_rows_start: i32 = 0;
    let mut tile_rows_end: i32 = 0;
    let mut tile_cols_start: i32 = 0;
    let mut tile_cols_end: i32 = 0;
    let mut tile_count_tg: i32 = 0;
    let mut num_workers: i32 = 0;
    let mut max_threads: i32 = 0;
    let mut raw_data_end: *const u8 = 0 as *const u8;
    let mut max_sb_rows: i32 = 0;
    if (*tiles).large_scale != 0 {
        tile_rows_start = if single_row != 0 { dec_tile_row } else { 0 };
        tile_rows_end = if single_row != 0 {
            dec_tile_row + 1
        } else {
            tile_rows
        };
        tile_cols_start = if single_col != 0 { dec_tile_col } else { 0 };
        tile_cols_end = if single_col != 0 {
            tile_cols_start + 1
        } else {
            tile_cols
        };
    } else {
        tile_rows_start = 0;
        tile_rows_end = tile_rows;
        tile_cols_start = 0;
        tile_cols_end = tile_cols;
    }
    tile_count_tg = end_tile - start_tile + 1;
    max_threads = (*pbi).max_threads;
    if tile_rows_end <= tile_rows_start
        || tile_cols_end <= tile_cols_start
        || tile_rows_start * tile_cols + tile_cols_start > end_tile
        || ((tile_rows_end - 1) * tile_cols + tile_cols_end - 1) < start_tile
    {
        return data;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(tile_rows <= 64) {
        crate::platform::ferrisma_assert_fail(
            b"tile_rows <= MAX_TILE_ROWS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            3876 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"decode_tiles_row_mt\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(tile_cols <= 64) {
        crate::platform::ferrisma_assert_fail(
            b"tile_cols <= MAX_TILE_COLS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            3877 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"decode_tiles_row_mt\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(tile_count_tg > 0) {
        crate::platform::ferrisma_assert_fail(
            b"tile_count_tg > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            3878 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"decode_tiles_row_mt\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(max_threads > 0) {
        crate::platform::ferrisma_assert_fail(
            b"max_threads > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            3879 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"decode_tiles_row_mt\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(start_tile <= end_tile) {
        crate::platform::ferrisma_assert_fail(
            b"start_tile <= end_tile\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            3880 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"decode_tiles_row_mt\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(start_tile >= 0 && end_tile < n_tiles) {
        crate::platform::ferrisma_assert_fail(
            b"start_tile >= 0 && end_tile < n_tiles\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            3881 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"decode_tiles_row_mt\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    decode_mt_init(pbi);
    if (*tiles).large_scale != 0 {
        if cfg!(debug_assertions) as i32 != 0 && !((*pbi).ext_tile_debug == 1 as u32) {
            crate::platform::ferrisma_assert_fail(
                b"pbi->ext_tile_debug == 1\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                    as *const core::ffi::c_char,
                3889 as u32,
                (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                    *b"decode_tiles_row_mt\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    if (*tiles).large_scale != 0 {
        raw_data_end = get_ls_tile_buffers(pbi, data, data_end, tile_buffers);
    } else {
        get_tile_buffers(pbi, data, data_end, tile_buffers, start_tile, end_tile);
    }
    if ((*pbi).tile_data).is_null() || n_tiles != (*pbi).allocated_tiles {
        if !((*pbi).tile_data).is_null() {
            let mut i: i32 = 0;
            while i < (*pbi).allocated_tiles {
                let tile_data: *mut TileDataDec = ((*pbi).tile_data).offset(i as isize);
                av1_dec_row_mt_dealloc(&raw mut (*tile_data).dec_row_mt_sync);
                i += 1;
            }
        }
        decoder_alloc_tile_data(pbi, n_tiles);
    }
    if ((*pbi).dcb.xd.seg_mask).is_null() {
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                    as *const core::ffi::c_char,
                3908 as u32,
                (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                    *b"decode_tiles_row_mt\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*pbi).dcb.xd.seg_mask = aom_memalign(
            16 as usize,
            ((2 * ((1 << 7) * (1 << 7))) as usize)
                .wrapping_mul(::core::mem::size_of::<u8>() as usize),
        ) as *mut u8;
        if ((*pbi).dcb.xd.seg_mask).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate pbi->dcb.xd.seg_mask at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                        as *const core::ffi::c_char,
                    3908,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate pbi->dcb.xd.seg_mask\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
    }
    let mut row: i32 = 0;
    while row < tile_rows {
        let mut col: i32 = 0;
        while col < tile_cols {
            let tile_data_0: *mut TileDataDec = ((*pbi).tile_data)
                .offset((row * (*tiles).cols) as isize)
                .offset(col as isize);
            av1_tile_init(&raw mut (*tile_data_0).tile_info, cm, row, col);
            max_sb_rows =
                if max_sb_rows > av1_get_sb_rows_in_tile(cm, &raw mut (*tile_data_0).tile_info) {
                    max_sb_rows
                } else {
                    av1_get_sb_rows_in_tile(cm, &raw mut (*tile_data_0).tile_info)
                };
            num_workers += get_max_row_mt_workers_per_tile(cm, &raw mut (*tile_data_0).tile_info);
            col += 1;
        }
        row += 1;
    }
    num_workers = if num_workers < max_threads {
        num_workers
    } else {
        max_threads
    };
    if (*pbi).allocated_row_mt_sync_rows != max_sb_rows {
        let mut i_0: i32 = 0;
        while i_0 < n_tiles {
            let tile_data_1: *mut TileDataDec = ((*pbi).tile_data).offset(i_0 as isize);
            av1_dec_row_mt_dealloc(&raw mut (*tile_data_1).dec_row_mt_sync);
            dec_row_mt_alloc(&raw mut (*tile_data_1).dec_row_mt_sync, cm, max_sb_rows);
            i_0 += 1;
        }
        (*pbi).allocated_row_mt_sync_rows = max_sb_rows;
    }
    tile_mt_queue(
        pbi,
        tile_cols,
        tile_rows,
        tile_rows_start,
        tile_rows_end,
        tile_cols_start,
        tile_cols_end,
        start_tile,
        end_tile,
    );
    dec_alloc_cb_buf(pbi);
    row_mt_frame_init(
        pbi,
        tile_rows_start,
        tile_rows_end,
        tile_cols_start,
        tile_cols_end,
        start_tile,
        end_tile,
        max_sb_rows,
    );
    reset_dec_workers(pbi, Some(row_mt_worker_hook), num_workers);
    launch_dec_workers(pbi, data_end, num_workers);
    sync_dec_workers(pbi, num_workers);
    if (*pbi).dcb.corrupted != 0 {
        aom_internal_error(
            &raw mut (*pbi).error as *mut aom_internal_error_info,
            AOM_CODEC_CORRUPT_FRAME,
            b"Failed to decode tile data\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    if (*tiles).large_scale != 0 {
        if n_tiles == 1 {
            return aom_reader_find_end(&raw mut (*(*pbi).tile_data).bit_reader);
        }
        return raw_data_end;
    }
    let tile_data_2: *mut TileDataDec = ((*pbi).tile_data).offset(end_tile as isize);
    return aom_reader_find_end(&raw mut (*tile_data_2).bit_reader);
}
#[inline]
unsafe extern "C-unwind" fn error_handler(data: *mut core::ffi::c_void) {
    let cm: *mut AV1_COMMON = data as *mut AV1_COMMON;
    aom_internal_error(
        (*cm).error,
        AOM_CODEC_CORRUPT_FRAME,
        b"Truncated packet\0" as *const u8 as *const core::ffi::c_char,
    );
}
#[inline]
unsafe extern "C-unwind" fn read_bitdepth(
    rb: *mut aom_read_bit_buffer,
    seq_params: *mut SequenceHeader,
    error_info: *mut aom_internal_error_info,
) {
    let high_bitdepth: i32 = aom_rb_read_bit(rb) as i32;
    if (*seq_params).profile as i32 == PROFILE_2 as i32 && high_bitdepth != 0 {
        let twelve_bit: i32 = aom_rb_read_bit(rb) as i32;
        (*seq_params).bit_depth = (if twelve_bit != 0 {
            AOM_BITS_12 as i32
        } else {
            AOM_BITS_10 as i32
        }) as aom_bit_depth_t;
    } else if (*seq_params).profile as i32 <= PROFILE_2 as i32 {
        (*seq_params).bit_depth = (if high_bitdepth != 0 {
            AOM_BITS_10 as i32
        } else {
            AOM_BITS_8 as i32
        }) as aom_bit_depth_t;
    } else {
        aom_internal_error(
            error_info,
            AOM_CODEC_UNSUP_BITSTREAM,
            b"Unsupported profile/bit-depth combination\0" as *const u8 as *const core::ffi::c_char,
        );
    };
}
unsafe extern "C-unwind" fn read_film_grain_params(
    cm: *mut AV1_COMMON,
    rb: *mut aom_read_bit_buffer,
) {
    let pars: *mut aom_film_grain_t = &raw mut (*cm).film_grain_params;
    let seq_params: *const SequenceHeader = (*cm).seq_params;
    (*pars).apply_grain = aom_rb_read_bit(rb);
    if (*pars).apply_grain == 0 {
        memset(
            pars as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<aom_film_grain_t>() as usize,
        );
        return;
    }
    (*pars).random_seed = aom_rb_read_literal(rb, 16) as u16;
    if (*cm).current_frame.frame_type as i32 == INTER_FRAME as i32 {
        (*pars).update_parameters = aom_rb_read_bit(rb);
    } else {
        (*pars).update_parameters = 1;
    }
    (*pars).bit_depth = (*seq_params).bit_depth as u32;
    if (*pars).update_parameters == 0 {
        let film_grain_params_ref_idx: i32 = aom_rb_read_literal(rb, 3);
        let mut found: i32 = 0;
        let mut i: i32 = 0;
        while i < INTER_REFS_PER_FRAME as i32 {
            if film_grain_params_ref_idx == (*cm).remapped_ref_idx[i as usize] {
                found = 1;
                break;
            } else {
                i += 1;
            }
        }
        if found == 0 {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_UNSUP_BITSTREAM,
                b"Invalid film grain reference idx %d. ref_frame_idx = {%d, %d, %d, %d, %d, %d, %d}\0"
                    as *const u8 as *const core::ffi::c_char,
                film_grain_params_ref_idx,
                (*cm).remapped_ref_idx[0],
                (*cm).remapped_ref_idx[1],
                (*cm).remapped_ref_idx[2],
                (*cm).remapped_ref_idx[3],
                (*cm).remapped_ref_idx[4],
                (*cm).remapped_ref_idx[5],
                (*cm).remapped_ref_idx[6],
            );
        }
        let buf: *mut RefCntBuffer = (*cm).ref_frame_map[film_grain_params_ref_idx as usize];
        if buf.is_null() {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_UNSUP_BITSTREAM,
                b"Invalid Film grain reference idx\0" as *const u8 as *const core::ffi::c_char,
            );
        }
        if (*buf).film_grain_params_present == 0 {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_UNSUP_BITSTREAM,
                b"Film grain reference parameters not available\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
        let random_seed: u16 = (*pars).random_seed;
        *pars = (*buf).film_grain_params;
        (*pars).random_seed = random_seed;
        return;
    }
    (*pars).num_y_points = aom_rb_read_literal(rb, 4);
    if (*pars).num_y_points > 14 {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_UNSUP_BITSTREAM,
            b"Number of points for film grain luma scaling function exceeds the maximum value.\0"
                as *const u8 as *const core::ffi::c_char,
        );
    }
    let mut i_0: i32 = 0;
    while i_0 < (*pars).num_y_points {
        (*pars).scaling_points_y[i_0 as usize][0] = aom_rb_read_literal(rb, 8);
        if i_0 != 0
            && (*pars).scaling_points_y[(i_0 - 1) as usize][0]
                >= (*pars).scaling_points_y[i_0 as usize][0]
        {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_UNSUP_BITSTREAM,
                b"First coordinate of the scaling function points shall be increasing.\0"
                    as *const u8 as *const core::ffi::c_char,
            );
        }
        (*pars).scaling_points_y[i_0 as usize][1] = aom_rb_read_literal(rb, 8);
        i_0 += 1;
    }
    if (*seq_params).monochrome == 0 {
        (*pars).chroma_scaling_from_luma = aom_rb_read_bit(rb);
    } else {
        (*pars).chroma_scaling_from_luma = 0;
    }
    if (*seq_params).monochrome as i32 != 0
        || (*pars).chroma_scaling_from_luma != 0
        || (*seq_params).subsampling_x == 1
            && (*seq_params).subsampling_y == 1
            && (*pars).num_y_points == 0
    {
        (*pars).num_cb_points = 0;
        (*pars).num_cr_points = 0;
    } else {
        (*pars).num_cb_points = aom_rb_read_literal(rb, 4);
        if (*pars).num_cb_points > 10 {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_UNSUP_BITSTREAM,
                b"Number of points for film grain cb scaling function exceeds the maximum value.\0"
                    as *const u8 as *const core::ffi::c_char,
            );
        }
        let mut i_1: i32 = 0;
        while i_1 < (*pars).num_cb_points {
            (*pars).scaling_points_cb[i_1 as usize][0] = aom_rb_read_literal(rb, 8);
            if i_1 != 0
                && (*pars).scaling_points_cb[(i_1 - 1) as usize][0]
                    >= (*pars).scaling_points_cb[i_1 as usize][0]
            {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_UNSUP_BITSTREAM,
                    b"First coordinate of the scaling function points shall be increasing.\0"
                        as *const u8 as *const core::ffi::c_char,
                );
            }
            (*pars).scaling_points_cb[i_1 as usize][1] = aom_rb_read_literal(rb, 8);
            i_1 += 1;
        }
        (*pars).num_cr_points = aom_rb_read_literal(rb, 4);
        if (*pars).num_cr_points > 10 {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_UNSUP_BITSTREAM,
                b"Number of points for film grain cr scaling function exceeds the maximum value.\0"
                    as *const u8 as *const core::ffi::c_char,
            );
        }
        let mut i_2: i32 = 0;
        while i_2 < (*pars).num_cr_points {
            (*pars).scaling_points_cr[i_2 as usize][0] = aom_rb_read_literal(rb, 8);
            if i_2 != 0
                && (*pars).scaling_points_cr[(i_2 - 1) as usize][0]
                    >= (*pars).scaling_points_cr[i_2 as usize][0]
            {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_UNSUP_BITSTREAM,
                    b"First coordinate of the scaling function points shall be increasing.\0"
                        as *const u8 as *const core::ffi::c_char,
                );
            }
            (*pars).scaling_points_cr[i_2 as usize][1] = aom_rb_read_literal(rb, 8);
            i_2 += 1;
        }
        if (*seq_params).subsampling_x == 1
            && (*seq_params).subsampling_y == 1
            && ((*pars).num_cb_points == 0 && (*pars).num_cr_points != 0
                || (*pars).num_cb_points != 0 && (*pars).num_cr_points == 0)
        {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_UNSUP_BITSTREAM,
                b"In YCbCr 4:2:0, film grain shall be applied to both chroma components or neither.\0"
                    as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    (*pars).scaling_shift = aom_rb_read_literal(rb, 2) + 8;
    (*pars).ar_coeff_lag = aom_rb_read_literal(rb, 2);
    let num_pos_luma: i32 = 2 * (*pars).ar_coeff_lag * ((*pars).ar_coeff_lag + 1);
    let mut num_pos_chroma: i32 = num_pos_luma;
    if (*pars).num_y_points > 0 {
        num_pos_chroma += 1;
    }
    if (*pars).num_y_points != 0 {
        let mut i_3: i32 = 0;
        while i_3 < num_pos_luma {
            (*pars).ar_coeffs_y[i_3 as usize] = aom_rb_read_literal(rb, 8) - 128;
            i_3 += 1;
        }
    }
    if (*pars).num_cb_points != 0 || (*pars).chroma_scaling_from_luma != 0 {
        let mut i_4: i32 = 0;
        while i_4 < num_pos_chroma {
            (*pars).ar_coeffs_cb[i_4 as usize] = aom_rb_read_literal(rb, 8) - 128;
            i_4 += 1;
        }
    }
    if (*pars).num_cr_points != 0 || (*pars).chroma_scaling_from_luma != 0 {
        let mut i_5: i32 = 0;
        while i_5 < num_pos_chroma {
            (*pars).ar_coeffs_cr[i_5 as usize] = aom_rb_read_literal(rb, 8) - 128;
            i_5 += 1;
        }
    }
    (*pars).ar_coeff_shift = aom_rb_read_literal(rb, 2) + 6;
    (*pars).grain_scale_shift = aom_rb_read_literal(rb, 2);
    if (*pars).num_cb_points != 0 {
        (*pars).cb_mult = aom_rb_read_literal(rb, 8);
        (*pars).cb_luma_mult = aom_rb_read_literal(rb, 8);
        (*pars).cb_offset = aom_rb_read_literal(rb, 9);
    }
    if (*pars).num_cr_points != 0 {
        (*pars).cr_mult = aom_rb_read_literal(rb, 8);
        (*pars).cr_luma_mult = aom_rb_read_literal(rb, 8);
        (*pars).cr_offset = aom_rb_read_literal(rb, 9);
    }
    (*pars).overlap_flag = aom_rb_read_bit(rb);
    (*pars).clip_to_restricted_range = aom_rb_read_bit(rb);
}
#[inline]
unsafe extern "C-unwind" fn read_film_grain(cm: *mut AV1_COMMON, rb: *mut aom_read_bit_buffer) {
    if (*(*cm).seq_params).film_grain_params_present as i32 != 0
        && ((*cm).show_frame != 0 || (*cm).showable_frame != 0)
    {
        read_film_grain_params(cm, rb);
    } else {
        memset(
            &raw mut (*cm).film_grain_params as *mut aom_film_grain_t as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<aom_film_grain_t>() as usize,
        );
    }
    (*cm).film_grain_params.bit_depth = (*(*cm).seq_params).bit_depth as u32;
    (*(*cm).cur_frame).film_grain_params = (*cm).film_grain_params;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_read_color_config")]
pub unsafe extern "C-unwind" fn av1_read_color_config(
    rb: *mut aom_read_bit_buffer,
    allow_lowbitdepth: i32,
    seq_params: *mut SequenceHeader,
    error_info: *mut aom_internal_error_info,
) {
    read_bitdepth(rb, seq_params, error_info);
    (*seq_params).use_highbitdepth = ((*seq_params).bit_depth as u32 > AOM_BITS_8 as i32 as u32
        || allow_lowbitdepth == 0) as i32 as u8;
    let is_monochrome: i32 = if (*seq_params).profile as i32 != PROFILE_1 as i32 {
        aom_rb_read_bit(rb) as i32
    } else {
        0
    };
    (*seq_params).monochrome = is_monochrome as u8;
    let color_description_present_flag: i32 = aom_rb_read_bit(rb);
    if color_description_present_flag != 0 {
        (*seq_params).color_primaries = aom_rb_read_literal(rb, 8) as aom_color_primaries_t;
        (*seq_params).transfer_characteristics =
            aom_rb_read_literal(rb, 8) as aom_transfer_characteristics_t;
        (*seq_params).matrix_coefficients = aom_rb_read_literal(rb, 8) as aom_matrix_coefficients_t;
    } else {
        (*seq_params).color_primaries = AOM_CICP_CP_UNSPECIFIED;
        (*seq_params).transfer_characteristics = AOM_CICP_TC_UNSPECIFIED;
        (*seq_params).matrix_coefficients = AOM_CICP_MC_UNSPECIFIED;
    }
    if is_monochrome != 0 {
        (*seq_params).color_range = aom_rb_read_bit(rb);
        (*seq_params).subsampling_x = 1;
        (*seq_params).subsampling_y = (*seq_params).subsampling_x;
        (*seq_params).chroma_sample_position = AOM_CSP_UNKNOWN;
        (*seq_params).separate_uv_delta_q = 0 as u8;
        return;
    }
    if (*seq_params).color_primaries as u32 == AOM_CICP_CP_BT_709 as i32 as u32
        && (*seq_params).transfer_characteristics as u32 == AOM_CICP_TC_SRGB as i32 as u32
        && (*seq_params).matrix_coefficients as u32 == AOM_CICP_MC_IDENTITY as i32 as u32
    {
        (*seq_params).subsampling_x = 0;
        (*seq_params).subsampling_y = (*seq_params).subsampling_x;
        (*seq_params).color_range = 1;
        if !((*seq_params).profile as i32 == PROFILE_1 as i32
            || (*seq_params).profile as i32 == PROFILE_2 as i32
                && (*seq_params).bit_depth as u32 == AOM_BITS_12 as i32 as u32)
        {
            aom_internal_error(
                error_info,
                AOM_CODEC_UNSUP_BITSTREAM,
                b"sRGB colorspace not compatible with specified profile\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    } else {
        (*seq_params).color_range = aom_rb_read_bit(rb);
        if (*seq_params).profile as i32 == PROFILE_0 as i32 {
            (*seq_params).subsampling_y = 1;
            (*seq_params).subsampling_x = (*seq_params).subsampling_y;
        } else if (*seq_params).profile as i32 == PROFILE_1 as i32 {
            (*seq_params).subsampling_y = 0;
            (*seq_params).subsampling_x = (*seq_params).subsampling_y;
        } else {
            if cfg!(debug_assertions) as i32 != 0
                && !((*seq_params).profile as i32 == PROFILE_2 as i32)
            {
                crate::platform::ferrisma_assert_fail(
                    b"seq_params->profile == PROFILE_2\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                        as *const core::ffi::c_char,
                    4218 as u32,
                    (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                        *b"av1_read_color_config\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if (*seq_params).bit_depth as u32 == AOM_BITS_12 as i32 as u32 {
                (*seq_params).subsampling_x = aom_rb_read_bit(rb);
                if (*seq_params).subsampling_x != 0 {
                    (*seq_params).subsampling_y = aom_rb_read_bit(rb);
                } else {
                    (*seq_params).subsampling_y = 0;
                }
            } else {
                (*seq_params).subsampling_x = 1;
                (*seq_params).subsampling_y = 0;
            }
        }
        if (*seq_params).matrix_coefficients as u32 == AOM_CICP_MC_IDENTITY as i32 as u32
            && ((*seq_params).subsampling_x != 0 || (*seq_params).subsampling_y != 0)
        {
            aom_internal_error(
                error_info,
                AOM_CODEC_UNSUP_BITSTREAM,
                b"Identity CICP Matrix incompatible with non 4:4:4 color sampling\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
        if (*seq_params).subsampling_x != 0 && (*seq_params).subsampling_y != 0 {
            (*seq_params).chroma_sample_position =
                aom_rb_read_literal(rb, 2) as aom_chroma_sample_position_t;
        }
    }
    (*seq_params).separate_uv_delta_q = aom_rb_read_bit(rb) as u8;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_read_timing_info_header"
)]
pub unsafe extern "C-unwind" fn av1_read_timing_info_header(
    timing_info: *mut aom_timing_info_t,
    error: *mut aom_internal_error_info,
    rb: *mut aom_read_bit_buffer,
) {
    (*timing_info).num_units_in_display_tick = aom_rb_read_unsigned_literal(rb, 32);
    (*timing_info).time_scale = aom_rb_read_unsigned_literal(rb, 32);
    if (*timing_info).num_units_in_display_tick == 0 as u32 || (*timing_info).time_scale == 0 as u32
    {
        aom_internal_error(
            error,
            AOM_CODEC_UNSUP_BITSTREAM,
            b"num_units_in_display_tick and time_scale must be greater than 0.\0" as *const u8
                as *const core::ffi::c_char,
        );
    }
    (*timing_info).equal_picture_interval = aom_rb_read_bit(rb);
    if (*timing_info).equal_picture_interval != 0 {
        let num_ticks_per_picture_minus_1: u32 = aom_rb_read_uvlc(rb) as u32;
        if num_ticks_per_picture_minus_1 == u32::MAX as u32 {
            aom_internal_error(
                error,
                AOM_CODEC_UNSUP_BITSTREAM,
                b"num_ticks_per_picture_minus_1 cannot be (1 << 32) - 1.\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
        (*timing_info).num_ticks_per_picture = num_ticks_per_picture_minus_1.wrapping_add(1 as u32);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_read_decoder_model_info"
)]
pub unsafe extern "C-unwind" fn av1_read_decoder_model_info(
    decoder_model_info: *mut aom_dec_model_info_t,
    rb: *mut aom_read_bit_buffer,
) {
    (*decoder_model_info).encoder_decoder_buffer_delay_length = aom_rb_read_literal(rb, 5) + 1;
    (*decoder_model_info).num_units_in_decoding_tick = aom_rb_read_unsigned_literal(rb, 32);
    (*decoder_model_info).buffer_removal_time_length = aom_rb_read_literal(rb, 5) + 1;
    (*decoder_model_info).frame_presentation_time_length = aom_rb_read_literal(rb, 5) + 1;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_read_op_parameters_info"
)]
pub unsafe extern "C-unwind" fn av1_read_op_parameters_info(
    op_params: *mut aom_dec_model_op_parameters_t,
    buffer_delay_length: i32,
    rb: *mut aom_read_bit_buffer,
) {
    (*op_params).decoder_buffer_delay = aom_rb_read_unsigned_literal(rb, buffer_delay_length);
    (*op_params).encoder_buffer_delay = aom_rb_read_unsigned_literal(rb, buffer_delay_length);
    (*op_params).low_delay_mode_flag = aom_rb_read_bit(rb);
}
#[inline]
unsafe extern "C-unwind" fn read_temporal_point_info(
    cm: *mut AV1_COMMON,
    rb: *mut aom_read_bit_buffer,
) {
    (*cm).frame_presentation_time = aom_rb_read_unsigned_literal(
        rb,
        (*(*cm).seq_params)
            .decoder_model_info
            .frame_presentation_time_length,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_read_sequence_header"
)]
pub unsafe extern "C-unwind" fn av1_read_sequence_header(
    cm: *mut AV1_COMMON,
    rb: *mut aom_read_bit_buffer,
    seq_params: *mut SequenceHeader,
) {
    let num_bits_width: i32 = aom_rb_read_literal(rb, 4) as i32 + 1;
    let num_bits_height: i32 = aom_rb_read_literal(rb, 4) as i32 + 1;
    let max_frame_width: i32 = aom_rb_read_literal(rb, num_bits_width) as i32 + 1;
    let max_frame_height: i32 = aom_rb_read_literal(rb, num_bits_height) as i32 + 1;
    (*seq_params).num_bits_width = num_bits_width;
    (*seq_params).num_bits_height = num_bits_height;
    (*seq_params).max_frame_width = max_frame_width;
    (*seq_params).max_frame_height = max_frame_height;
    if (*seq_params).reduced_still_picture_hdr != 0 {
        (*seq_params).frame_id_numbers_present_flag = 0 as u8;
    } else {
        (*seq_params).frame_id_numbers_present_flag = aom_rb_read_bit(rb) as u8;
    }
    if (*seq_params).frame_id_numbers_present_flag != 0 {
        (*seq_params).delta_frame_id_length = aom_rb_read_literal(rb, 4) + 2;
        (*seq_params).frame_id_length =
            aom_rb_read_literal(rb, 3) + (*seq_params).delta_frame_id_length + 1;
        if (*seq_params).frame_id_length > 16 {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_CORRUPT_FRAME,
                b"Invalid frame_id_length\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    setup_sb_size(seq_params, rb);
    (*seq_params).enable_filter_intra = aom_rb_read_bit(rb) as u8;
    (*seq_params).enable_intra_edge_filter = aom_rb_read_bit(rb) as u8;
    if (*seq_params).reduced_still_picture_hdr != 0 {
        (*seq_params).enable_interintra_compound = 0 as u8;
        (*seq_params).enable_masked_compound = 0 as u8;
        (*seq_params).enable_warped_motion = 0 as u8;
        (*seq_params).enable_dual_filter = 0 as u8;
        (*seq_params).order_hint_info.enable_order_hint = 0;
        (*seq_params).order_hint_info.enable_dist_wtd_comp = 0;
        (*seq_params).order_hint_info.enable_ref_frame_mvs = 0;
        (*seq_params).force_screen_content_tools = 2 as u8;
        (*seq_params).force_integer_mv = 2 as u8;
        (*seq_params).order_hint_info.order_hint_bits_minus_1 = -1;
    } else {
        (*seq_params).enable_interintra_compound = aom_rb_read_bit(rb) as u8;
        (*seq_params).enable_masked_compound = aom_rb_read_bit(rb) as u8;
        (*seq_params).enable_warped_motion = aom_rb_read_bit(rb) as u8;
        (*seq_params).enable_dual_filter = aom_rb_read_bit(rb) as u8;
        (*seq_params).order_hint_info.enable_order_hint = aom_rb_read_bit(rb);
        (*seq_params).order_hint_info.enable_dist_wtd_comp =
            if (*seq_params).order_hint_info.enable_order_hint != 0 {
                aom_rb_read_bit(rb)
            } else {
                0
            };
        (*seq_params).order_hint_info.enable_ref_frame_mvs =
            if (*seq_params).order_hint_info.enable_order_hint != 0 {
                aom_rb_read_bit(rb)
            } else {
                0
            };
        if aom_rb_read_bit(rb) != 0 {
            (*seq_params).force_screen_content_tools = 2 as u8;
        } else {
            (*seq_params).force_screen_content_tools = aom_rb_read_bit(rb) as u8;
        }
        if (*seq_params).force_screen_content_tools as i32 > 0 {
            if aom_rb_read_bit(rb) != 0 {
                (*seq_params).force_integer_mv = 2 as u8;
            } else {
                (*seq_params).force_integer_mv = aom_rb_read_bit(rb) as u8;
            }
        } else {
            (*seq_params).force_integer_mv = 2 as u8;
        }
        (*seq_params).order_hint_info.order_hint_bits_minus_1 =
            if (*seq_params).order_hint_info.enable_order_hint != 0 {
                aom_rb_read_literal(rb, 3)
            } else {
                -1
            };
    }
    (*seq_params).enable_superres = aom_rb_read_bit(rb) as u8;
    (*seq_params).enable_cdef = aom_rb_read_bit(rb) as u8;
    (*seq_params).enable_restoration = aom_rb_read_bit(rb) as u8;
}
unsafe extern "C-unwind" fn read_global_motion_params(
    params: *mut WarpedMotionParams,
    ref_params: *const WarpedMotionParams,
    rb: *mut aom_read_bit_buffer,
    allow_hp: i32,
) -> i32 {
    let mut type_0: TransformationType = aom_rb_read_bit(rb) as TransformationType;
    if type_0 as i32 != IDENTITY as i32 {
        if aom_rb_read_bit(rb) != 0 {
            type_0 = ROTZOOM as i32 as TransformationType;
        } else {
            type_0 = (if aom_rb_read_bit(rb) != 0 {
                TRANSLATION as i32
            } else {
                AFFINE as i32
            }) as TransformationType;
        }
    }
    *params = default_warp_params;
    (*params).wmtype = type_0;
    if type_0 as i32 >= ROTZOOM as i32 {
        (*params).wmmat[2] = (aom_rb_read_signed_primitive_refsubexpfin(
            rb,
            (GM_ALPHA_MAX + 1) as u16,
            SUBEXPFIN_K as u16,
            (((*ref_params).wmmat[2] >> GM_ALPHA_PREC_DIFF) - (1 << GM_ALPHA_PREC_BITS)) as i16,
        ) as i32
            * GM_ALPHA_DECODE_FACTOR
            + (1 << WARPEDMODEL_PREC_BITS)) as i32;
        (*params).wmmat[3] = (aom_rb_read_signed_primitive_refsubexpfin(
            rb,
            (GM_ALPHA_MAX + 1) as u16,
            SUBEXPFIN_K as u16,
            ((*ref_params).wmmat[3] >> GM_ALPHA_PREC_DIFF) as i16,
        ) as i32
            * GM_ALPHA_DECODE_FACTOR) as i32;
    }
    if type_0 as i32 >= AFFINE as i32 {
        (*params).wmmat[4] = (aom_rb_read_signed_primitive_refsubexpfin(
            rb,
            (GM_ALPHA_MAX + 1) as u16,
            SUBEXPFIN_K as u16,
            ((*ref_params).wmmat[4] >> GM_ALPHA_PREC_DIFF) as i16,
        ) as i32
            * GM_ALPHA_DECODE_FACTOR) as i32;
        (*params).wmmat[5] = (aom_rb_read_signed_primitive_refsubexpfin(
            rb,
            (GM_ALPHA_MAX + 1) as u16,
            SUBEXPFIN_K as u16,
            (((*ref_params).wmmat[5] >> GM_ALPHA_PREC_DIFF) - (1 << GM_ALPHA_PREC_BITS)) as i16,
        ) as i32
            * GM_ALPHA_DECODE_FACTOR
            + (1 << WARPEDMODEL_PREC_BITS)) as i32;
    } else {
        (*params).wmmat[4] = -(*params).wmmat[3];
        (*params).wmmat[5] = (*params).wmmat[2];
    }
    if type_0 as i32 >= TRANSLATION as i32 {
        let trans_bits: i32 = if type_0 as i32 == TRANSLATION as i32 {
            GM_ABS_TRANS_ONLY_BITS - (allow_hp == 0) as i32
        } else {
            GM_ABS_TRANS_BITS
        };
        let trans_dec_factor: i32 = if type_0 as i32 == TRANSLATION as i32 {
            GM_TRANS_ONLY_DECODE_FACTOR * (1 << (allow_hp == 0) as i32)
        } else {
            GM_TRANS_DECODE_FACTOR
        };
        let trans_prec_diff: i32 = if type_0 as i32 == TRANSLATION as i32 {
            GM_TRANS_ONLY_PREC_DIFF + (allow_hp == 0) as i32
        } else {
            GM_TRANS_PREC_DIFF
        };
        (*params).wmmat[0] = (aom_rb_read_signed_primitive_refsubexpfin(
            rb,
            ((1 << trans_bits) + 1) as u16,
            SUBEXPFIN_K as u16,
            ((*ref_params).wmmat[0] >> trans_prec_diff) as i16,
        ) as i32
            * trans_dec_factor) as i32;
        (*params).wmmat[1] = (aom_rb_read_signed_primitive_refsubexpfin(
            rb,
            ((1 << trans_bits) + 1) as u16,
            SUBEXPFIN_K as u16,
            ((*ref_params).wmmat[1] >> trans_prec_diff) as i16,
        ) as i32
            * trans_dec_factor) as i32;
    }
    let good_shear_params: i32 = av1_get_shear_params(params);
    if good_shear_params == 0 {
        return 0;
    }
    return 1;
}
#[inline]
unsafe extern "C-unwind" fn read_global_motion(cm: *mut AV1_COMMON, rb: *mut aom_read_bit_buffer) {
    let mut frame: i32 = LAST_FRAME as i32;
    while frame <= ALTREF_FRAME as i32 {
        let ref_params: *const WarpedMotionParams = if !((*cm).prev_frame).is_null() {
            &raw mut *((*(*cm).prev_frame).global_motion)
                .as_mut_ptr()
                .offset(frame as isize) as *mut WarpedMotionParams
                as *const WarpedMotionParams
        } else {
            &raw const default_warp_params
        };
        let good_params: i32 = read_global_motion_params(
            &raw mut *((*cm).global_motion).as_mut_ptr().offset(frame as isize),
            ref_params,
            rb,
            (*cm).features.allow_high_precision_mv as i32,
        );
        if good_params == 0 {
            (*cm).global_motion[frame as usize].invalid = 1 as i8;
        }
        frame += 1;
    }
    memcpy(
        ((*(*cm).cur_frame).global_motion).as_mut_ptr() as *mut core::ffi::c_void,
        ((*cm).global_motion).as_mut_ptr() as *const core::ffi::c_void,
        (REF_FRAMES as i32 as usize)
            .wrapping_mul(::core::mem::size_of::<WarpedMotionParams>() as usize),
    );
}
#[inline]
unsafe extern "C-unwind" fn reset_ref_frame_map(cm: *mut AV1_COMMON) {
    let pool: *mut BufferPool = (*cm).buffer_pool;
    let mut i: i32 = 0;
    while i < REF_FRAMES as i32 {
        decrease_ref_count((*cm).ref_frame_map[i as usize], pool);
        (*cm).ref_frame_map[i as usize] = 0 as *mut RefCntBuffer;
        i += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn update_ref_frame_id(pbi: *mut AV1Decoder) {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let refresh_frame_flags: i32 = (*cm).current_frame.refresh_frame_flags;
    let mut i: i32 = 0;
    while i < REF_FRAMES as i32 {
        if refresh_frame_flags >> i & 1 != 0 {
            (*cm).ref_frame_id[i as usize] = (*cm).current_frame_id;
            (*pbi).valid_for_referencing[i as usize] = 1;
        }
        i += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn show_existing_frame_reset(
    pbi: *mut AV1Decoder,
    existing_frame_idx: i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    if cfg!(debug_assertions) as i32 != 0 && (*cm).show_existing_frame == 0 {
        crate::platform::ferrisma_assert_fail(
            b"cm->show_existing_frame\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            4524 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"show_existing_frame_reset\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*cm).current_frame.frame_type = KEY_FRAME as i32 as FRAME_TYPE;
    (*cm).current_frame.refresh_frame_flags = (1 << REF_FRAMES as i32) - 1;
    let mut i: i32 = 0;
    while i < INTER_REFS_PER_FRAME as i32 {
        (*cm).remapped_ref_idx[i as usize] = INVALID_IDX;
        i += 1;
    }
    if (*pbi).need_resync != 0 {
        reset_ref_frame_map(cm);
        (*pbi).need_resync = 0;
    }
    (*cm).current_frame_id = (*cm).ref_frame_id[existing_frame_idx as usize];
    update_ref_frame_id(pbi);
    (*cm).features.refresh_frame_context =
        REFRESH_FRAME_CONTEXT_DISABLED as i32 as REFRESH_FRAME_CONTEXT_MODE;
}
#[inline]
unsafe extern "C-unwind" fn reset_frame_buffers(cm: *mut AV1_COMMON) {
    let frame_bufs: *mut RefCntBuffer = (*(*cm).buffer_pool).frame_bufs;
    let mut i: i32 = 0;
    lock_buffer_pool((*cm).buffer_pool);
    reset_ref_frame_map(cm);
    if cfg!(debug_assertions) as i32 != 0 && !((*(*cm).cur_frame).ref_count == 1) {
        crate::platform::ferrisma_assert_fail(
            b"cm->cur_frame->ref_count == 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            4553 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"reset_frame_buffers\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    i = 0;
    while i < (*(*cm).buffer_pool).num_frame_bufs as i32 {
        if !((*frame_bufs.offset(i as isize)).ref_count > 0
            && &raw mut *frame_bufs.offset(i as isize) as *mut RefCntBuffer != (*cm).cur_frame)
        {
            (*frame_bufs.offset(i as isize)).order_hint = 0 as u32;
            memset(
                &raw mut (*frame_bufs.offset(i as isize)).ref_order_hints as *mut [u32; 7]
                    as *mut core::ffi::c_void,
                0,
                ::core::mem::size_of::<[u32; 7]>() as usize,
            );
        }
        i += 1;
    }
    av1_zero_unused_internal_frame_buffers(&raw mut (*(*cm).buffer_pool).int_frame_buffers);
    unlock_buffer_pool((*cm).buffer_pool);
}
unsafe extern "C-unwind" fn read_uncompressed_header(
    pbi: *mut AV1Decoder,
    rb: *mut aom_read_bit_buffer,
) -> i32 {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let seq_params: *const SequenceHeader = (*cm).seq_params;
    let current_frame: *mut CurrentFrame = &raw mut (*cm).current_frame;
    let features: *mut FeatureFlags = &raw mut (*cm).features;
    let xd: *mut MACROBLOCKD = &raw mut (*pbi).dcb.xd;
    let pool: *mut BufferPool = (*cm).buffer_pool;
    let frame_bufs: *mut RefCntBuffer = (*pool).frame_bufs;
    let sframe_info: *mut aom_s_frame_info = &raw mut (*pbi).sframe_info;
    (*sframe_info).is_s_frame = 0;
    (*sframe_info).is_s_frame_at_altref = 0;
    if (*pbi).sequence_header_ready == 0 {
        aom_internal_error(
            &raw mut (*pbi).error as *mut aom_internal_error_info,
            AOM_CODEC_CORRUPT_FRAME,
            b"No sequence header\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    if (*seq_params).reduced_still_picture_hdr != 0 {
        (*cm).show_existing_frame = 0;
        (*cm).show_frame = 1;
        (*current_frame).frame_type = KEY_FRAME as i32 as FRAME_TYPE;
        if (*pbi).sequence_header_changed != 0 {
            (*pbi).sequence_header_changed = 0;
            (*pbi).decoding_first_frame = 1;
            reset_frame_buffers(cm);
        }
        (*features).error_resilient_mode = 1 != 0;
    } else {
        (*cm).show_existing_frame = aom_rb_read_bit(rb);
        (*pbi).reset_decoder_state = 0;
        if (*cm).show_existing_frame != 0 {
            if (*pbi).sequence_header_changed != 0 {
                aom_internal_error(
                    &raw mut (*pbi).error as *mut aom_internal_error_info,
                    AOM_CODEC_CORRUPT_FRAME,
                    b"New sequence header starts with a show_existing_frame.\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
            let existing_frame_idx: i32 = aom_rb_read_literal(rb, 3) as i32;
            let frame_to_show: *mut RefCntBuffer = (*cm).ref_frame_map[existing_frame_idx as usize];
            if frame_to_show.is_null() {
                aom_internal_error(
                    &raw mut (*pbi).error as *mut aom_internal_error_info,
                    AOM_CODEC_UNSUP_BITSTREAM,
                    b"Buffer does not contain a decoded frame\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
            if (*seq_params).decoder_model_info_present_flag as i32 != 0
                && (*seq_params).timing_info.equal_picture_interval == 0
            {
                read_temporal_point_info(cm, rb);
            }
            if (*seq_params).frame_id_numbers_present_flag != 0 {
                let frame_id_length: i32 = (*seq_params).frame_id_length;
                let display_frame_id: i32 = aom_rb_read_literal(rb, frame_id_length);
                if display_frame_id != (*cm).ref_frame_id[existing_frame_idx as usize]
                    || (*pbi).valid_for_referencing[existing_frame_idx as usize] == 0
                {
                    aom_internal_error(
                        &raw mut (*pbi).error as *mut aom_internal_error_info,
                        AOM_CODEC_CORRUPT_FRAME,
                        b"Reference buffer frame ID mismatch\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
            }
            lock_buffer_pool(pool);
            if cfg!(debug_assertions) as i32 != 0 && !((*frame_to_show).ref_count > 0) {
                crate::platform::ferrisma_assert_fail(
                    b"frame_to_show->ref_count > 0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                        as *const core::ffi::c_char,
                    4630 as u32,
                    (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                        *b"read_uncompressed_header\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if cfg!(debug_assertions) as i32 != 0 && !((*(*cm).cur_frame).ref_count == 1) {
                crate::platform::ferrisma_assert_fail(
                    b"cm->cur_frame->ref_count == 1\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                        as *const core::ffi::c_char,
                    4634 as u32,
                    (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                        *b"read_uncompressed_header\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if cfg!(debug_assertions) as i32 != 0
                && !((*(*cm).cur_frame).raw_frame_buffer.data).is_null()
            {
                crate::platform::ferrisma_assert_fail(
                    b"!cm->cur_frame->raw_frame_buffer.data\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                        as *const core::ffi::c_char,
                    4639 as u32,
                    (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                        *b"read_uncompressed_header\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            assign_frame_buffer_p(&raw mut (*cm).cur_frame, frame_to_show);
            (*pbi).reset_decoder_state =
                ((*frame_to_show).frame_type as i32 == KEY_FRAME as i32) as i32;
            unlock_buffer_pool(pool);
            (*cm).lf.filter_level[0] = 0;
            (*cm).lf.filter_level[1] = 0;
            (*cm).show_frame = 1;
            (*current_frame).order_hint = (*frame_to_show).order_hint;
            if (*frame_to_show).showable_frame == 0 {
                aom_internal_error(
                    &raw mut (*pbi).error as *mut aom_internal_error_info,
                    AOM_CODEC_UNSUP_BITSTREAM,
                    b"Buffer does not contain a showable frame\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
            if (*pbi).reset_decoder_state != 0 {
                (*frame_to_show).showable_frame = 0;
            }
            (*cm).film_grain_params = (*frame_to_show).film_grain_params;
            if (*pbi).reset_decoder_state != 0 {
                show_existing_frame_reset(pbi, existing_frame_idx);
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
                aom_internal_error(
                    &raw mut (*pbi).error as *mut aom_internal_error_info,
                    AOM_CODEC_CORRUPT_FRAME,
                    b"Sequence header has changed without a keyframe.\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
        (*cm).show_frame = aom_rb_read_bit(rb);
        if (*cm).show_frame == 0 {
            (*pbi).is_arf_frame_present = 1;
        }
        if (*cm).show_frame == 0 && (*cm).current_frame.frame_type as i32 == KEY_FRAME as i32 {
            (*pbi).is_fwd_kf_present = 1;
        }
        if (*cm).current_frame.frame_type as i32 == S_FRAME as i32 {
            (*sframe_info).is_s_frame = 1;
            (*sframe_info).is_s_frame_at_altref = if (*cm).show_frame != 0 { 0 } else { 1 };
        }
        if (*seq_params).still_picture as i32 != 0
            && ((*current_frame).frame_type as i32 != KEY_FRAME as i32 || (*cm).show_frame == 0)
        {
            aom_internal_error(
                &raw mut (*pbi).error as *mut aom_internal_error_info,
                AOM_CODEC_CORRUPT_FRAME,
                b"Still pictures must be coded as shown keyframes\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
        (*cm).showable_frame = ((*current_frame).frame_type as i32 != KEY_FRAME as i32) as i32;
        if (*cm).show_frame != 0 {
            if (*seq_params).decoder_model_info_present_flag as i32 != 0
                && (*seq_params).timing_info.equal_picture_interval == 0
            {
                read_temporal_point_info(cm, rb);
            }
        } else {
            (*cm).showable_frame = aom_rb_read_bit(rb);
        }
        (*(*cm).cur_frame).showable_frame = (*cm).showable_frame;
        (*features).error_resilient_mode = if frame_is_sframe(cm) != 0
            || (*current_frame).frame_type as i32 == KEY_FRAME as i32 && (*cm).show_frame != 0
        {
            1
        } else {
            aom_rb_read_bit(rb)
        } != 0;
    }
    if (*current_frame).frame_type as i32 == KEY_FRAME as i32 && (*cm).show_frame != 0 {
        let mut i: i32 = 0;
        while i < REF_FRAMES as i32 {
            (*pbi).valid_for_referencing[i as usize] = 0;
            i += 1;
        }
    }
    (*features).disable_cdf_update = aom_rb_read_bit(rb) != 0;
    if (*seq_params).force_screen_content_tools as i32 == 2 {
        (*features).allow_screen_content_tools = aom_rb_read_bit(rb) != 0;
    } else {
        (*features).allow_screen_content_tools = (*seq_params).force_screen_content_tools != 0;
    }
    if (*features).allow_screen_content_tools {
        if (*seq_params).force_integer_mv as i32 == 2 {
            (*features).cur_frame_force_integer_mv = aom_rb_read_bit(rb) != 0;
        } else {
            (*features).cur_frame_force_integer_mv = (*seq_params).force_integer_mv != 0;
        }
    } else {
        (*features).cur_frame_force_integer_mv = 0 != 0;
    }
    let mut frame_size_override_flag: i32 = 0;
    (*features).allow_intrabc = 0 != 0;
    (*features).primary_ref_frame = PRIMARY_REF_NONE;
    if (*seq_params).reduced_still_picture_hdr == 0 {
        if (*seq_params).frame_id_numbers_present_flag != 0 {
            let frame_id_length_0: i32 = (*seq_params).frame_id_length;
            let diff_len: i32 = (*seq_params).delta_frame_id_length;
            let mut prev_frame_id: i32 = 0;
            let have_prev_frame_id: i32 = ((*pbi).decoding_first_frame == 0
                && !((*current_frame).frame_type as i32 == KEY_FRAME as i32
                    && (*cm).show_frame != 0)) as i32;
            if have_prev_frame_id != 0 {
                prev_frame_id = (*cm).current_frame_id;
            }
            (*cm).current_frame_id = aom_rb_read_literal(rb, frame_id_length_0);
            if have_prev_frame_id != 0 {
                let mut diff_frame_id: i32 = 0;
                if (*cm).current_frame_id > prev_frame_id {
                    diff_frame_id = (*cm).current_frame_id - prev_frame_id;
                } else {
                    diff_frame_id =
                        (1 << frame_id_length_0) + (*cm).current_frame_id - prev_frame_id;
                }
                if prev_frame_id == (*cm).current_frame_id
                    || diff_frame_id >= 1 << frame_id_length_0 - 1
                {
                    aom_internal_error(
                        &raw mut (*pbi).error as *mut aom_internal_error_info,
                        AOM_CODEC_CORRUPT_FRAME,
                        b"Invalid value of current_frame_id\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
            }
            let mut i_0: i32 = 0;
            while i_0 < REF_FRAMES as i32 {
                if (*cm).current_frame_id - (1 << diff_len) > 0 {
                    if (*cm).ref_frame_id[i_0 as usize] > (*cm).current_frame_id
                        || (*cm).ref_frame_id[i_0 as usize]
                            < (*cm).current_frame_id - (1 << diff_len)
                    {
                        (*pbi).valid_for_referencing[i_0 as usize] = 0;
                    }
                } else if (*cm).ref_frame_id[i_0 as usize] > (*cm).current_frame_id
                    && (*cm).ref_frame_id[i_0 as usize]
                        < (1 << frame_id_length_0) + (*cm).current_frame_id - (1 << diff_len)
                {
                    (*pbi).valid_for_referencing[i_0 as usize] = 0;
                }
                i_0 += 1;
            }
        }
        frame_size_override_flag = if frame_is_sframe(cm) != 0 {
            1
        } else {
            aom_rb_read_bit(rb)
        };
        (*current_frame).order_hint = aom_rb_read_literal(
            rb,
            (*seq_params).order_hint_info.order_hint_bits_minus_1 + 1,
        ) as u32;
        if (*seq_params).order_hint_info.enable_order_hint != 0 {
            (*current_frame).frame_number = (*current_frame).order_hint;
        }
        if !(*features).error_resilient_mode && frame_is_intra_only(cm) == 0 {
            (*features).primary_ref_frame = aom_rb_read_literal(rb, PRIMARY_REF_BITS);
        }
    }
    if (*seq_params).decoder_model_info_present_flag != 0 {
        (*pbi).buffer_removal_time_present = aom_rb_read_bit(rb) != 0;
        if (*pbi).buffer_removal_time_present {
            let mut op_num: i32 = 0;
            while op_num < (*seq_params).operating_points_cnt_minus_1 + 1 {
                if (*seq_params).op_params[op_num as usize].decoder_model_param_present_flag != 0 {
                    if (*seq_params).operating_point_idc[op_num as usize] == 0
                        || (*seq_params).operating_point_idc[op_num as usize]
                            >> (*cm).temporal_layer_id
                            & 0x1
                            != 0
                            && (*seq_params).operating_point_idc[op_num as usize]
                                >> (*cm).spatial_layer_id + 8
                                & 0x1
                                != 0
                    {
                        (*cm).buffer_removal_times[op_num as usize] = aom_rb_read_unsigned_literal(
                            rb,
                            (*seq_params).decoder_model_info.buffer_removal_time_length,
                        );
                    } else {
                        (*cm).buffer_removal_times[op_num as usize] = 0 as u32;
                    }
                } else {
                    (*cm).buffer_removal_times[op_num as usize] = 0 as u32;
                }
                op_num += 1;
            }
        }
    }
    if (*current_frame).frame_type as i32 == KEY_FRAME as i32 {
        if (*cm).show_frame == 0 {
            (*current_frame).refresh_frame_flags = aom_rb_read_literal(rb, REF_FRAMES as i32);
        } else {
            (*current_frame).refresh_frame_flags = (1 << REF_FRAMES as i32) - 1;
        }
        let mut i_1: i32 = 0;
        while i_1 < INTER_REFS_PER_FRAME as i32 {
            (*cm).remapped_ref_idx[i_1 as usize] = INVALID_IDX;
            i_1 += 1;
        }
        if (*pbi).need_resync != 0 {
            reset_ref_frame_map(cm);
            (*pbi).need_resync = 0;
        }
    } else if (*current_frame).frame_type as i32 == INTRA_ONLY_FRAME as i32 {
        (*current_frame).refresh_frame_flags = aom_rb_read_literal(rb, REF_FRAMES as i32);
        if (*current_frame).refresh_frame_flags == 0xff {
            aom_internal_error(
                &raw mut (*pbi).error as *mut aom_internal_error_info,
                AOM_CODEC_UNSUP_BITSTREAM,
                b"Intra only frames cannot have refresh flags 0xFF\0" as *const u8
                    as *const core::ffi::c_char,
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
    if frame_is_intra_only(cm) == 0 || (*current_frame).refresh_frame_flags != 0xff {
        if (*features).error_resilient_mode as i32 != 0
            && (*seq_params).order_hint_info.enable_order_hint != 0
        {
            let mut ref_idx: i32 = 0;
            while ref_idx < REF_FRAMES as i32 {
                let order_hint: u32 = aom_rb_read_literal(
                    rb,
                    (*seq_params).order_hint_info.order_hint_bits_minus_1 + 1,
                ) as u32;
                let mut buf: *mut RefCntBuffer = (*cm).ref_frame_map[ref_idx as usize];
                if buf.is_null() || order_hint != (*buf).order_hint {
                    if !buf.is_null() {
                        lock_buffer_pool(pool);
                        decrease_ref_count(buf, pool);
                        unlock_buffer_pool(pool);
                        (*cm).ref_frame_map[ref_idx as usize] = 0 as *mut RefCntBuffer;
                    }
                    let buf_idx: i32 = get_free_fb(cm);
                    if buf_idx == INVALID_IDX {
                        aom_internal_error(
                            &raw mut (*pbi).error as *mut aom_internal_error_info,
                            AOM_CODEC_MEM_ERROR,
                            b"Unable to find free frame buffer\0" as *const u8
                                as *const core::ffi::c_char,
                        );
                    }
                    buf = &raw mut *frame_bufs.offset(buf_idx as isize) as *mut RefCntBuffer;
                    lock_buffer_pool(pool);
                    if aom_realloc_frame_buffer(
                        &raw mut (*buf).buf,
                        (*seq_params).max_frame_width,
                        (*seq_params).max_frame_height,
                        (*seq_params).subsampling_x,
                        (*seq_params).subsampling_y,
                        (*seq_params).use_highbitdepth as i32,
                        AOM_BORDER_IN_PIXELS,
                        (*features).byte_alignment,
                        &raw mut (*buf).raw_frame_buffer,
                        (*pool).get_fb_cb,
                        (*pool).cb_priv,
                        0 != 0,
                        0,
                    ) != 0
                    {
                        decrease_ref_count(buf, pool);
                        unlock_buffer_pool(pool);
                        aom_internal_error(
                            &raw mut (*pbi).error as *mut aom_internal_error_info,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate frame buffer\0" as *const u8
                                as *const core::ffi::c_char,
                        );
                    }
                    unlock_buffer_pool(pool);
                    set_planes_to_neutral_grey(seq_params, &raw mut (*buf).buf, 0);
                    (*pbi).valid_for_referencing[ref_idx as usize] = 1;
                    (*cm).ref_frame_map[ref_idx as usize] = buf;
                    (*buf).order_hint = order_hint;
                }
                ref_idx += 1;
            }
        }
    }
    if (*current_frame).frame_type as i32 == KEY_FRAME as i32 {
        setup_frame_size(cm, frame_size_override_flag, (*pbi).frame_size_limit, rb);
        if (*features).allow_screen_content_tools as i32 != 0 && av1_superres_scaled(cm) == 0 {
            (*features).allow_intrabc = aom_rb_read_bit(rb) != 0;
        }
        (*features).allow_ref_frame_mvs = 0 != 0;
        (*cm).prev_frame = 0 as *mut RefCntBuffer;
    } else {
        (*features).allow_ref_frame_mvs = 0 != 0;
        if (*current_frame).frame_type as i32 == INTRA_ONLY_FRAME as i32 {
            (*(*cm).cur_frame).film_grain_params_present = (*seq_params).film_grain_params_present;
            setup_frame_size(cm, frame_size_override_flag, (*pbi).frame_size_limit, rb);
            if (*features).allow_screen_content_tools as i32 != 0 && av1_superres_scaled(cm) == 0 {
                (*features).allow_intrabc = aom_rb_read_bit(rb) != 0;
            }
        } else if (*pbi).need_resync != 1 {
            let mut frame_refs_short_signaling: i32 = 0;
            if (*seq_params).order_hint_info.enable_order_hint != 0 {
                frame_refs_short_signaling = aom_rb_read_bit(rb);
            }
            if frame_refs_short_signaling != 0 {
                let lst_ref: i32 = aom_rb_read_literal(rb, REF_FRAMES_LOG2) as i32;
                let lst_buf: *const RefCntBuffer = (*cm).ref_frame_map[lst_ref as usize];
                let gld_ref: i32 = aom_rb_read_literal(rb, REF_FRAMES_LOG2) as i32;
                let gld_buf: *const RefCntBuffer = (*cm).ref_frame_map[gld_ref as usize];
                if lst_buf.is_null() {
                    aom_internal_error(
                        &raw mut (*pbi).error as *mut aom_internal_error_info,
                        AOM_CODEC_CORRUPT_FRAME,
                        b"Inter frame requests nonexistent reference\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
                if gld_buf.is_null() {
                    aom_internal_error(
                        &raw mut (*pbi).error as *mut aom_internal_error_info,
                        AOM_CODEC_CORRUPT_FRAME,
                        b"Inter frame requests nonexistent reference\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
                av1_set_frame_refs(cm, ((*cm).remapped_ref_idx).as_mut_ptr(), lst_ref, gld_ref);
            }
            let mut i_2: i32 = 0;
            while i_2 < INTER_REFS_PER_FRAME as i32 {
                let mut ref_0: i32 = 0;
                if frame_refs_short_signaling == 0 {
                    ref_0 = aom_rb_read_literal(rb, REF_FRAMES_LOG2);
                    if ((*cm).ref_frame_map[ref_0 as usize]).is_null() {
                        aom_internal_error(
                            &raw mut (*pbi).error as *mut aom_internal_error_info,
                            AOM_CODEC_CORRUPT_FRAME,
                            b"Inter frame requests nonexistent reference\0" as *const u8
                                as *const core::ffi::c_char,
                        );
                    }
                    (*cm).remapped_ref_idx[i_2 as usize] = ref_0;
                } else {
                    ref_0 = (*cm).remapped_ref_idx[i_2 as usize];
                }
                if (*pbi).valid_for_referencing[ref_0 as usize] == 0 {
                    aom_internal_error(
                        &raw mut (*pbi).error as *mut aom_internal_error_info,
                        AOM_CODEC_CORRUPT_FRAME,
                        b"Reference frame not valid for referencing\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
                (*cm).ref_frame_sign_bias[(LAST_FRAME as i32 + i_2) as usize] = 0;
                if (*seq_params).frame_id_numbers_present_flag != 0 {
                    let frame_id_length_1: i32 = (*seq_params).frame_id_length;
                    let diff_len_0: i32 = (*seq_params).delta_frame_id_length;
                    let delta_frame_id_minus_1: i32 = aom_rb_read_literal(rb, diff_len_0);
                    let ref_frame_id: i32 = ((*cm).current_frame_id - (delta_frame_id_minus_1 + 1)
                        + (1 << frame_id_length_1))
                        % (1 << frame_id_length_1);
                    if ref_frame_id != (*cm).ref_frame_id[ref_0 as usize] {
                        aom_internal_error(
                            &raw mut (*pbi).error as *mut aom_internal_error_info,
                            AOM_CODEC_CORRUPT_FRAME,
                            b"Reference buffer frame ID mismatch\0" as *const u8
                                as *const core::ffi::c_char,
                        );
                    }
                }
                i_2 += 1;
            }
            if !(*features).error_resilient_mode && frame_size_override_flag != 0 {
                setup_frame_size_with_refs(cm, (*pbi).frame_size_limit, rb);
            } else {
                setup_frame_size(cm, frame_size_override_flag, (*pbi).frame_size_limit, rb);
            }
            if (*features).cur_frame_force_integer_mv {
                (*features).allow_high_precision_mv = 0 != 0;
            } else {
                (*features).allow_high_precision_mv = aom_rb_read_bit(rb) != 0;
            }
            (*features).interp_filter = read_frame_interp_filter(rb);
            (*features).switchable_motion_mode = aom_rb_read_bit(rb) != 0;
        }
        (*cm).prev_frame = get_primary_ref_frame_buf(cm);
        if (*features).primary_ref_frame != PRIMARY_REF_NONE
            && (get_primary_ref_frame_buf(cm)).is_null()
        {
            aom_internal_error(
                &raw mut (*pbi).error as *mut aom_internal_error_info,
                AOM_CODEC_CORRUPT_FRAME,
                b"Reference frame containing this frame's initial frame context is unavailable.\0"
                    as *const u8 as *const core::ffi::c_char,
            );
        }
        if !((*current_frame).frame_type as i32 == INTRA_ONLY_FRAME as i32)
            && (*pbi).need_resync != 1
        {
            if frame_might_allow_ref_frame_mvs(cm) != 0 {
                (*features).allow_ref_frame_mvs = aom_rb_read_bit(rb) != 0;
            } else {
                (*features).allow_ref_frame_mvs = 0 != 0;
            }
            let mut i_3: i32 = LAST_FRAME as i32;
            while i_3 <= ALTREF_FRAME as i32 {
                let ref_buf: *const RefCntBuffer = get_ref_frame_buf(cm, i_3 as MV_REFERENCE_FRAME);
                let ref_scale_factors: *mut scale_factors =
                    get_ref_scale_factors(cm, i_3 as MV_REFERENCE_FRAME) as *mut scale_factors;
                av1_setup_scale_factors_for_frame(
                    ref_scale_factors,
                    (*ref_buf).buf.c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
                    (*ref_buf).buf.c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
                    (*cm).width,
                    (*cm).height,
                );
                if av1_is_valid_scale(ref_scale_factors) == 0 {
                    aom_internal_error(
                        &raw mut (*pbi).error as *mut aom_internal_error_info,
                        AOM_CODEC_UNSUP_BITSTREAM,
                        b"Reference frame has invalid dimensions\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
                i_3 += 1;
            }
        }
    }
    av1_setup_frame_buf_refs(cm);
    av1_setup_frame_sign_bias(cm);
    (*(*cm).cur_frame).frame_type = (*current_frame).frame_type;
    update_ref_frame_id(pbi);
    let might_bwd_adapt: i32 =
        ((*seq_params).reduced_still_picture_hdr == 0 && !(*features).disable_cdf_update) as i32;
    if might_bwd_adapt != 0 {
        (*features).refresh_frame_context = (if aom_rb_read_bit(rb) != 0 {
            REFRESH_FRAME_CONTEXT_DISABLED as i32
        } else {
            REFRESH_FRAME_CONTEXT_BACKWARD as i32
        }) as REFRESH_FRAME_CONTEXT_MODE;
    } else {
        (*features).refresh_frame_context =
            REFRESH_FRAME_CONTEXT_DISABLED as i32 as REFRESH_FRAME_CONTEXT_MODE;
    }
    (*(*cm).cur_frame).buf.bit_depth = (*seq_params).bit_depth as u32;
    (*(*cm).cur_frame).buf.color_primaries = (*seq_params).color_primaries;
    (*(*cm).cur_frame).buf.transfer_characteristics = (*seq_params).transfer_characteristics;
    (*(*cm).cur_frame).buf.matrix_coefficients = (*seq_params).matrix_coefficients;
    (*(*cm).cur_frame).buf.monochrome = (*seq_params).monochrome;
    (*(*cm).cur_frame).buf.chroma_sample_position = (*seq_params).chroma_sample_position;
    (*(*cm).cur_frame).buf.color_range = (*seq_params).color_range as aom_color_range_t;
    (*(*cm).cur_frame).buf.render_width = (*cm).render_width;
    (*(*cm).cur_frame).buf.render_height = (*cm).render_height;
    if (*pbi).need_resync != 0 {
        aom_internal_error(
            &raw mut (*pbi).error as *mut aom_internal_error_info,
            AOM_CODEC_CORRUPT_FRAME,
            b"Keyframe / intra-only frame required to reset decoder state\0" as *const u8
                as *const core::ffi::c_char,
        );
    }
    if (*features).allow_intrabc {
        let lf: *mut loopfilter = &raw mut (*cm).lf;
        (*lf).filter_level[0] = 0;
        (*lf).filter_level[1] = 0;
        (*cm).cdef_info.cdef_bits = 0;
        (*cm).cdef_info.cdef_strengths[0] = 0;
        (*cm).cdef_info.nb_cdef_strengths = 1;
        (*cm).cdef_info.cdef_uv_strengths[0] = 0;
        (*cm).rst_info[0].frame_restoration_type = RESTORE_NONE;
        (*cm).rst_info[1].frame_restoration_type = RESTORE_NONE;
        (*cm).rst_info[2].frame_restoration_type = RESTORE_NONE;
    }
    read_tile_info(pbi, rb);
    if av1_is_min_tile_width_satisfied(cm) == 0 {
        aom_internal_error(
            &raw mut (*pbi).error as *mut aom_internal_error_info,
            AOM_CODEC_CORRUPT_FRAME,
            b"Minimum tile width requirement not satisfied\0" as *const u8
                as *const core::ffi::c_char,
        );
    }
    let quant_params: *mut CommonQuantParams = &raw mut (*cm).quant_params;
    setup_quantization(
        quant_params,
        av1_num_planes(cm),
        (*(*cm).seq_params).separate_uv_delta_q != 0,
        rb,
    );
    (*xd).bd = (*seq_params).bit_depth as i32;
    let above_contexts: *mut CommonContexts = &raw mut (*cm).above_contexts;
    if (*above_contexts).num_planes < av1_num_planes(cm)
        || (*above_contexts).num_mi_cols < (*cm).mi_params.mi_cols
        || (*above_contexts).num_tile_rows < (*cm).tiles.rows
    {
        av1_free_above_context_buffers(above_contexts as *mut CommonContexts);
        if av1_alloc_above_context_buffers(
            above_contexts as *mut CommonContexts,
            (*cm).tiles.rows,
            (*cm).mi_params.mi_cols,
            av1_num_planes(cm),
        ) != 0
        {
            aom_internal_error(
                &raw mut (*pbi).error as *mut aom_internal_error_info,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate context buffers\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    if (*features).primary_ref_frame == PRIMARY_REF_NONE {
        av1_setup_past_independence(cm as *mut AV1Common);
    }
    setup_segmentation(cm, rb);
    (*cm).delta_q_info.delta_q_res = 1;
    (*cm).delta_q_info.delta_lf_res = 1;
    (*cm).delta_q_info.delta_lf_present_flag = 0;
    (*cm).delta_q_info.delta_lf_multi = 0;
    (*cm).delta_q_info.delta_q_present_flag = if (*quant_params).base_qindex > 0 {
        aom_rb_read_bit(rb)
    } else {
        0
    };
    if (*cm).delta_q_info.delta_q_present_flag != 0 {
        (*xd).current_base_qindex = (*quant_params).base_qindex;
        (*cm).delta_q_info.delta_q_res = 1 << aom_rb_read_literal(rb, 2);
        if !(*features).allow_intrabc {
            (*cm).delta_q_info.delta_lf_present_flag = aom_rb_read_bit(rb);
        }
        if (*cm).delta_q_info.delta_lf_present_flag != 0 {
            (*cm).delta_q_info.delta_lf_res = 1 << aom_rb_read_literal(rb, 2);
            (*cm).delta_q_info.delta_lf_multi = aom_rb_read_bit(rb);
            av1_reset_loop_filter_delta(xd, av1_num_planes(cm));
        }
    }
    (*xd).cur_frame_force_integer_mv = (*features).cur_frame_force_integer_mv as i32;
    let mut i_4: i32 = 0;
    while i_4 < MAX_SEGMENTS {
        let qindex: i32 =
            av1_get_qindex(&raw mut (*cm).seg, i_4, (*quant_params).base_qindex) as i32;
        (*xd).lossless[i_4 as usize] = (qindex == 0
            && (*quant_params).y_dc_delta_q == 0
            && (*quant_params).u_dc_delta_q == 0
            && (*quant_params).u_ac_delta_q == 0
            && (*quant_params).v_dc_delta_q == 0
            && (*quant_params).v_ac_delta_q == 0) as i32;
        (*xd).qindex[i_4 as usize] = qindex;
        i_4 += 1;
    }
    (*features).coded_lossless = is_coded_lossless(cm, xd) != 0;
    (*features).all_lossless =
        (*features).coded_lossless as i32 != 0 && av1_superres_scaled(cm) == 0;
    setup_segmentation_dequant(cm, xd);
    if (*features).coded_lossless {
        (*cm).lf.filter_level[0] = 0;
        (*cm).lf.filter_level[1] = 0;
    }
    if (*features).coded_lossless as i32 != 0 || (*seq_params).enable_cdef == 0 {
        (*cm).cdef_info.cdef_bits = 0;
        (*cm).cdef_info.cdef_strengths[0] = 0;
        (*cm).cdef_info.cdef_uv_strengths[0] = 0;
    }
    if (*features).all_lossless as i32 != 0 || (*seq_params).enable_restoration == 0 {
        (*cm).rst_info[0].frame_restoration_type = RESTORE_NONE;
        (*cm).rst_info[1].frame_restoration_type = RESTORE_NONE;
        (*cm).rst_info[2].frame_restoration_type = RESTORE_NONE;
    }
    setup_loopfilter(cm, rb);
    if !(*features).coded_lossless && (*seq_params).enable_cdef as i32 != 0 {
        setup_cdef(cm, rb);
    }
    if !(*features).all_lossless && (*seq_params).enable_restoration as i32 != 0 {
        decode_restoration_mode(cm, rb);
    }
    (*features).tx_mode = read_tx_mode(rb, (*features).coded_lossless as i32);
    (*current_frame).reference_mode = read_frame_reference_mode(cm, rb);
    av1_setup_skip_mode_allowed(cm);
    (*current_frame).skip_mode_info.skip_mode_flag =
        if (*current_frame).skip_mode_info.skip_mode_allowed != 0 {
            aom_rb_read_bit(rb)
        } else {
            0
        };
    if frame_might_allow_warped_motion(cm) != 0 {
        (*features).allow_warped_motion = aom_rb_read_bit(rb) != 0;
    } else {
        (*features).allow_warped_motion = 0 != 0;
    }
    (*features).reduced_tx_set_used = aom_rb_read_bit(rb) != 0;
    if (*features).allow_ref_frame_mvs as i32 != 0 && frame_might_allow_ref_frame_mvs(cm) == 0 {
        aom_internal_error(
            &raw mut (*pbi).error as *mut aom_internal_error_info,
            AOM_CODEC_CORRUPT_FRAME,
            b"Frame wrongly requests reference frame MVs\0" as *const u8
                as *const core::ffi::c_char,
        );
    }
    if frame_is_intra_only(cm) == 0 {
        read_global_motion(cm, rb);
    }
    (*(*cm).cur_frame).film_grain_params_present = (*seq_params).film_grain_params_present;
    read_film_grain(cm, rb);
    if (*pbi).ext_tile_debug != 0 && (*cm).tiles.large_scale != 0 {
        read_ext_tile_info(pbi, rb);
        av1_set_single_tile_decoding_mode(cm);
    }
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_init_read_bit_buffer"
)]
pub unsafe extern "C-unwind" fn av1_init_read_bit_buffer(
    pbi: *mut AV1Decoder,
    rb: *mut aom_read_bit_buffer,
    data: *const u8,
    data_end: *const u8,
) -> *mut aom_read_bit_buffer {
    (*rb).bit_offset = 0 as u32;
    (*rb).error_handler = Some(error_handler);
    (*rb).error_handler_data = &raw mut (*pbi).common as *mut AV1_COMMON as *mut core::ffi::c_void;
    (*rb).bit_buffer = data;
    (*rb).bit_buffer_end = data_end;
    return rb;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_read_profile")]
pub unsafe extern "C-unwind" fn av1_read_profile(
    rb: *mut aom_read_bit_buffer,
) -> BITSTREAM_PROFILE {
    let profile: i32 = aom_rb_read_literal(rb, PROFILE_BITS);
    return profile as BITSTREAM_PROFILE;
}
#[inline]
unsafe extern "C-unwind" fn superres_post_decode(pbi: *mut AV1Decoder) {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let pool: *mut BufferPool = (*cm).buffer_pool;
    if av1_superres_scaled(cm) == 0 {
        return;
    }
    if cfg!(debug_assertions) as i32 != 0 && (*cm).features.all_lossless {
        crate::platform::ferrisma_assert_fail(
            b"!cm->features.all_lossless\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            5253 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"superres_post_decode\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    av1_superres_upscale(cm, pool, 0 != 0);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_decode_frame_headers_and_setup"
)]
pub unsafe extern "C-unwind" fn av1_decode_frame_headers_and_setup(
    pbi: *mut AV1Decoder,
    rb: *mut aom_read_bit_buffer,
    trailing_bits_present: i32,
) -> u32 {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let xd: *mut MACROBLOCKD = &raw mut (*pbi).dcb.xd;
    let mut i: i32 = LAST_FRAME as i32;
    while i <= ALTREF_FRAME as i32 {
        (*cm).global_motion[i as usize] = default_warp_params;
        (*(*cm).cur_frame).global_motion[i as usize] = default_warp_params;
        i += 1;
    }
    (*xd).global_motion = ((*cm).global_motion).as_mut_ptr();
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
    let uncomp_hdr_size: u32 = aom_rb_bytes_read(rb) as u32;
    let new_fb: *mut YV12_BUFFER_CONFIG = &raw mut (*(*cm).cur_frame).buf;
    (*xd).cur_buf = new_fb;
    if av1_allow_intrabc(cm) != 0 {
        av1_setup_scale_factors_for_frame(
            &raw mut (*cm).sf_identity,
            (*(*xd).cur_buf)
                .c2rust_unnamed_1
                .c2rust_unnamed
                .y_crop_width,
            (*(*xd).cur_buf)
                .c2rust_unnamed_2
                .c2rust_unnamed
                .y_crop_height,
            (*(*xd).cur_buf)
                .c2rust_unnamed_1
                .c2rust_unnamed
                .y_crop_width,
            (*(*xd).cur_buf)
                .c2rust_unnamed_2
                .c2rust_unnamed
                .y_crop_height,
        );
    }
    if (*cm).show_existing_frame != 0 {
        if (*pbi).reset_decoder_state != 0 {
            *(*cm).fc = *(*cm).default_frame_context;
            if (*(*cm).fc).initialized == 0 {
                aom_internal_error(
                    &raw mut (*pbi).error as *mut aom_internal_error_info,
                    AOM_CODEC_CORRUPT_FRAME,
                    b"Uninitialized entropy context.\0" as *const u8 as *const core::ffi::c_char,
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
        aom_internal_error(
            &raw mut (*pbi).error as *mut aom_internal_error_info,
            AOM_CODEC_CORRUPT_FRAME,
            b"Uninitialized entropy context.\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    (*pbi).dcb.corrupted = 0;
    return uncomp_hdr_size;
}
#[inline]
unsafe extern "C-unwind" fn setup_frame_info(pbi: *mut AV1Decoder) {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    if (*cm).rst_info[0].frame_restoration_type as u32 != RESTORE_NONE as i32 as u32
        || (*cm).rst_info[1].frame_restoration_type as u32 != RESTORE_NONE as i32 as u32
        || (*cm).rst_info[2].frame_restoration_type as u32 != RESTORE_NONE as i32 as u32
    {
        av1_alloc_restoration_buffers(cm as *mut AV1Common, 1 != 0);
        let mut p: i32 = 0;
        while p < av1_num_planes(cm) {
            av1_alloc_restoration_struct(
                cm as *mut AV1Common,
                &raw mut *((*cm).rst_info).as_mut_ptr().offset(p as isize),
                (p > 0) as i32,
            );
            p += 1;
        }
    }
    let use_highbd: i32 = (*(*cm).seq_params).use_highbitdepth as i32;
    let buf_size: i32 = MC_TEMP_BUF_PELS << use_highbd;
    if (*pbi).td.mc_buf_size != buf_size as i32 {
        av1_free_mc_tmp_buf(&raw mut (*pbi).td);
        allocate_mc_tmp_buf(cm, &raw mut (*pbi).td, buf_size, use_highbd);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_decode_tg_tiles_and_wrapup"
)]
pub unsafe extern "C-unwind" fn av1_decode_tg_tiles_and_wrapup(
    pbi: *mut AV1Decoder,
    data: *const u8,
    data_end: *const u8,
    p_data_end: *mut *const u8,
    start_tile: i32,
    end_tile: i32,
    initialize_flag: i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let tiles: *mut CommonTileParams = &raw mut (*cm).tiles;
    let xd: *mut MACROBLOCKD = &raw mut (*pbi).dcb.xd;
    let tile_count_tg: i32 = end_tile - start_tile + 1;
    (*xd).error_info = (*cm).error;
    if initialize_flag != 0 {
        setup_frame_info(pbi);
    }
    let num_planes: i32 = av1_num_planes(cm) as i32;
    if (*pbi).max_threads > 1
        && !((*tiles).large_scale != 0 && (*pbi).ext_tile_debug == 0)
        && (*pbi).row_mt != 0
    {
        *p_data_end = decode_tiles_row_mt(pbi, data, data_end, start_tile, end_tile);
    } else if (*pbi).max_threads > 1
        && tile_count_tg > 1
        && !((*tiles).large_scale != 0 && (*pbi).ext_tile_debug == 0)
    {
        *p_data_end = decode_tiles_mt(pbi, data, data_end, start_tile, end_tile);
    } else {
        *p_data_end = decode_tiles(pbi, data, data_end, start_tile, end_tile);
    }
    if num_planes < 3 {
        set_planes_to_neutral_grey((*cm).seq_params, (*xd).cur_buf, 1);
    }
    if end_tile != (*tiles).rows * (*tiles).cols - 1 {
        return;
    }
    av1_alloc_cdef_buffers(
        cm as *mut AV1Common,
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
                cm as *mut AV1Common,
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
        let do_cdef: i32 = ((*pbi).skip_loop_filter == 0
            && !(*cm).features.coded_lossless
            && ((*cm).cdef_info.cdef_bits != 0
                || (*cm).cdef_info.cdef_strengths[0] != 0
                || (*cm).cdef_info.cdef_uv_strengths[0] != 0)) as i32;
        let do_superres: i32 = av1_superres_scaled(cm) as i32;
        let optimized_loop_restoration: i32 = (do_cdef == 0 && do_superres == 0) as i32;
        let do_loop_restoration: i32 = ((*cm).rst_info[0].frame_restoration_type as u32
            != RESTORE_NONE as i32 as u32
            || (*cm).rst_info[1].frame_restoration_type as u32 != RESTORE_NONE as i32 as u32
            || (*cm).rst_info[2].frame_restoration_type as u32 != RESTORE_NONE as i32 as u32)
            as i32;
        let do_extend_border_mt: i32 = 0;
        if optimized_loop_restoration == 0 {
            if do_loop_restoration != 0 {
                av1_loop_restoration_save_boundary_lines(
                    &raw mut (*(*pbi).common.cur_frame).buf,
                    cm as *mut AV1Common,
                    0,
                );
            }
            if do_cdef != 0 {
                if (*pbi).num_workers > 1 {
                    av1_cdef_frame_mt(
                        cm,
                        &raw mut (*pbi).dcb.xd,
                        (*pbi).cdef_worker,
                        (*pbi).tile_workers,
                        &raw mut (*pbi).cdef_sync,
                        (*pbi).num_workers,
                        Some(av1_cdef_init_fb_row_mt),
                        do_extend_border_mt,
                    );
                } else {
                    av1_cdef_frame(
                        &raw mut (*(*pbi).common.cur_frame).buf,
                        cm,
                        &raw mut (*pbi).dcb.xd,
                        Some(av1_cdef_init_fb_row),
                    );
                }
            }
            superres_post_decode(pbi);
            if do_loop_restoration != 0 {
                av1_loop_restoration_save_boundary_lines(
                    &raw mut (*(*pbi).common.cur_frame).buf,
                    cm as *mut AV1Common,
                    1,
                );
                if (*pbi).num_workers > 1 {
                    av1_loop_restoration_filter_frame_mt(
                        (*xd).cur_buf as *mut YV12_BUFFER_CONFIG,
                        cm as *mut AV1Common,
                        optimized_loop_restoration,
                        (*pbi).tile_workers,
                        (*pbi).num_workers,
                        &raw mut (*pbi).lr_row_sync,
                        &raw mut (*pbi).lr_ctxt as *mut AV1LrStruct as *mut core::ffi::c_void,
                        do_extend_border_mt,
                    );
                } else {
                    av1_loop_restoration_filter_frame(
                        (*xd).cur_buf as *mut YV12_BUFFER_CONFIG,
                        cm as *mut AV1Common,
                        optimized_loop_restoration,
                        &raw mut (*pbi).lr_ctxt as *mut AV1LrStruct as *mut core::ffi::c_void,
                    );
                }
            }
        } else if do_loop_restoration != 0 {
            if (*pbi).num_workers > 1 {
                av1_loop_restoration_filter_frame_mt(
                    (*xd).cur_buf as *mut YV12_BUFFER_CONFIG,
                    cm as *mut AV1Common,
                    optimized_loop_restoration,
                    (*pbi).tile_workers,
                    (*pbi).num_workers,
                    &raw mut (*pbi).lr_row_sync,
                    &raw mut (*pbi).lr_ctxt as *mut AV1LrStruct as *mut core::ffi::c_void,
                    do_extend_border_mt,
                );
            } else {
                av1_loop_restoration_filter_frame(
                    (*xd).cur_buf as *mut YV12_BUFFER_CONFIG,
                    cm as *mut AV1Common,
                    optimized_loop_restoration,
                    &raw mut (*pbi).lr_ctxt as *mut AV1LrStruct as *mut core::ffi::c_void,
                );
            }
        }
    }
    if (*pbi).dcb.corrupted == 0 {
        if (*cm).features.refresh_frame_context as i32 == REFRESH_FRAME_CONTEXT_BACKWARD as i32 {
            if cfg!(debug_assertions) as i32 != 0
                && !((*pbi).context_update_tile_id < (*pbi).allocated_tiles)
            {
                crate::platform::ferrisma_assert_fail(
                    b"pbi->context_update_tile_id < pbi->allocated_tiles\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/decoder/decodeframe.c\0" as *const u8
                        as *const core::ffi::c_char,
                    5490 as u32,
                    (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                        *b"av1_decode_tg_tiles_and_wrapup\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            *(*cm).fc = (*((*pbi).tile_data).offset((*pbi).context_update_tile_id as isize)).tctx;
            av1_reset_cdf_symbol_counters((*cm).fc as *mut frame_contexts);
        }
    } else {
        aom_internal_error(
            &raw mut (*pbi).error as *mut aom_internal_error_info,
            AOM_CODEC_CORRUPT_FRAME,
            b"Decode failed. Frame data is corrupted.\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    if (*tiles).large_scale == 0 {
        (*(*cm).cur_frame).frame_context = *(*cm).fc;
    }
    if (*cm).show_frame != 0 && (*(*cm).seq_params).order_hint_info.enable_order_hint == 0 {
        (*cm).current_frame.frame_number = ((*cm).current_frame.frame_number).wrapping_add(1);
    }
}

#[cfg(feature = "port-test-bridges")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_port_aom_inline_get_partition_subsize"
)]
pub extern "C-unwind" fn port_aom_inline_get_partition_subsize(
    bsize: BLOCK_SIZE,
    partition: PARTITION_TYPE,
) -> BLOCK_SIZE {
    get_partition_subsize(bsize, partition)
}
