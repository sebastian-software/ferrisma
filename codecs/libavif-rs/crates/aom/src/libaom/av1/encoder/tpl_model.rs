/*
 * Copyright (c) 2019, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/encoder/tpl_model.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::aom_dsp_rtcd::{aom_highbd_subtract_block, aom_subtract_block};
use crate::aom_dsp::avg::aom_satd_c;
use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_memalign};
use crate::aom_scale::generic::yv12config::aom_alloc_frame_buffer;
use crate::aom_scale::generic::yv12extend::aom_extend_frame_borders_c;
use crate::av1::common::av1_rtcd::{av1_block_error, av1_highbd_block_error};
use crate::av1::common::common_data::av1_ss_size_lookup;
use crate::av1::common::entropymv::av1_init_mv_probs;
use crate::av1::common::idct::av1_inverse_transform_block;
use crate::av1::common::quant_common::av1_dc_quant_QTX;
use crate::av1::common::reconintra::av1_predict_intra_block;
use crate::av1::common::scale::av1_setup_scale_factors_for_frame;
use crate::av1::common::scan::av1_scan_orders;
use crate::av1::common::tile_common::av1_tile_init;
use crate::av1::encoder::av1_ext_ratectrl::av1_extrc_send_tpl_stats;
use crate::av1::encoder::av1_quantize::{
    av1_frame_init_quantizer, av1_highbd_quantize_fp_facade, av1_quantize_fp_facade,
};
use crate::av1::encoder::encode_strategy::{
    av1_configure_buffer_updates, av1_get_ref_frames, av1_get_refresh_frame_flags,
    av1_get_refresh_ref_frame_map,
};
use crate::av1::encoder::encodemb::av1_setup_quant;
use crate::av1::encoder::ethread::{
    av1_mc_flow_dispenser_mt, av1_tpl_row_mt_sync_read, av1_tpl_row_mt_sync_read_dummy,
    av1_tpl_row_mt_sync_write, av1_tpl_row_mt_sync_write_dummy,
};
use crate::av1::encoder::hybrid_fwd_txfm::av1_quick_txfm;
use crate::av1::encoder::lookahead::av1_lookahead_peek;
use crate::av1::encoder::mcomp::{
    av1_full_pixel_search, av1_make_default_fullpel_ms_params, av1_make_default_subpel_ms_params,
};
use crate::av1::encoder::motion_search_facade::av1_joint_motion_search;
use crate::av1::encoder::ratectrl::{
    av1_compute_qdelta, av1_convert_qindex_to_q, av1_rc_pick_q_and_bounds,
};
use crate::av1::encoder::rd::{
    av1_compute_rd_mult, av1_compute_rd_mult_based_on_qindex, av1_fill_mv_costs,
    av1_set_sad_per_bit, av1_setup_pred_block,
};
use crate::av1::encoder::reconinter_enc::av1_enc_build_one_inter_predictor;
use crate::av1::encoder::temporal_filter::av1_tf_info_get_filtered_buf;
use crate::av1::encoder::types::*;
use crate::platform::libm::{exp, fmax, log, log2, pow, qsort, sqrt};
use crate::types::*;
use libc::{abs, memcpy, memset};

#[derive(Copy, Clone)]
#[repr(C)]
pub struct center_mv_t {
    pub mv: int_mv,
    pub sad: i32,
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
static num_pels_log2_lookup: [u8; 22] = [
    4, 5, 5, 6, 7, 7, 8, 9, 9, 10, 11, 11, 12, 13, 13, 14, 6, 6, 8, 8, 10, 10,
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
static tx_size_high_unit: [i32; 19] = [1, 2, 4, 8, 16, 2, 1, 4, 2, 8, 4, 16, 8, 4, 1, 8, 2, 16, 4];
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
unsafe extern "C-unwind" fn get_fullmv_from_mv(subpel_mv: *const MV) -> FULLPEL_MV {
    let full_mv: FULLPEL_MV = {
        let init = fullpel_mv {
            row: ((*subpel_mv).row as i32 + 3 + ((*subpel_mv).row as i32 >= 0) as i32 >> 3) as i16,
            col: ((*subpel_mv).col as i32 + 3 + ((*subpel_mv).col as i32 >= 0) as i32 >> 3) as i16,
        };
        init
    };
    return full_mv;
}
#[inline]
unsafe extern "C-unwind" fn get_mv_from_fullmv(full_mv: *const FULLPEL_MV) -> MV {
    let subpel_mv: MV = {
        let init = mv {
            row: ((*full_mv).row as i32 * 8) as i16,
            col: ((*full_mv).col as i32 * 8) as i16,
        };
        init
    };
    return subpel_mv;
}
#[inline]
unsafe extern "C-unwind" fn clamp_fullmv(mv: *mut FULLPEL_MV, mv_limits: *const FullMvLimits) {
    (*mv).col = clamp((*mv).col as i32, (*mv_limits).col_min, (*mv_limits).col_max) as i16;
    (*mv).row = clamp((*mv).row as i32, (*mv_limits).row_min, (*mv_limits).row_max) as i16;
}
#[inline]
extern "C-unwind" fn av1_broadcast_interp_filter(filter: InterpFilter) -> int_interpfilters {
    let mut filters: int_interpfilters = int_interpfilters { as_int: 0 };
    filters.as_filters.x_filter = filter as u16;
    filters.as_filters.y_filter = filter as u16;
    return filters;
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
unsafe extern "C-unwind" fn get_conv_params(
    do_average: i32,
    plane: i32,
    bd: i32,
) -> ConvolveParams {
    return get_conv_params_no_round(do_average, plane, 0 as *mut CONV_BUF_TYPE, 0, 0, bd);
}
#[inline]
extern "C-unwind" fn is_inter_mode(mode: PREDICTION_MODE) -> i32 {
    return (mode as i32 >= INTER_MODE_START as i32 && (mode as i32) < INTER_MODE_END as i32)
        as i32;
}
#[inline]
unsafe extern "C-unwind" fn comp_ref0(ref_idx: i32) -> MV_REFERENCE_FRAME {
    static lut: [MV_REFERENCE_FRAME; 9] = [
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
        BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
    ];
    if cfg!(debug_assertions) as i32 != 0
        && !((::core::mem::size_of::<[MV_REFERENCE_FRAME; 9]>() as usize)
            .wrapping_div(::core::mem::size_of::<MV_REFERENCE_FRAME>() as usize)
            as i32
            == TOTAL_UNIDIR_COMP_REFS as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"NELEMENTS(lut) == TOTAL_UNIDIR_COMP_REFS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            397 as u32,
            (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(*b"comp_ref0\0")).as_ptr(),
        );
    } else {
    };
    return lut[ref_idx as usize];
}
#[inline]
unsafe extern "C-unwind" fn comp_ref1(ref_idx: i32) -> MV_REFERENCE_FRAME {
    static lut: [MV_REFERENCE_FRAME; 9] = [
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ];
    if cfg!(debug_assertions) as i32 != 0
        && !((::core::mem::size_of::<[MV_REFERENCE_FRAME; 9]>() as usize)
            .wrapping_div(::core::mem::size_of::<MV_REFERENCE_FRAME>() as usize)
            as i32
            == TOTAL_UNIDIR_COMP_REFS as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"NELEMENTS(lut) == TOTAL_UNIDIR_COMP_REFS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            413 as u32,
            (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(*b"comp_ref1\0")).as_ptr(),
        );
    } else {
    };
    return lut[ref_idx as usize];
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
unsafe extern "C-unwind" fn get_bit_depth_info(xd: *const MACROBLOCKD) -> BitDepthInfo {
    let mut bit_depth_info: BitDepthInfo = BitDepthInfo {
        bit_depth: 0,
        use_highbitdepth_buf: 0,
    };
    bit_depth_info.bit_depth = (*xd).bd;
    bit_depth_info.use_highbitdepth_buf = is_cur_buf_hbd(xd);
    if cfg!(debug_assertions) as i32 != 0
        && !(bit_depth_info.use_highbitdepth_buf != 0 || bit_depth_info.bit_depth == 8)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(!bit_depth_info.use_highbitdepth_buf, bit_depth_info.bit_depth == 8)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            972 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"get_bit_depth_info\0"))
                .as_ptr(),
        );
    } else {
    };
    return bit_depth_info;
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
    let fresh0 = &raw mut *((*mi_params).mi_grid_base).offset(mi_grid_idx as isize);
    *fresh0 = &raw mut *((*mi_params).mi_alloc).offset(mi_alloc_idx as isize) as *mut MB_MODE_INFO;
    (*xd).mi = ((*mi_params).mi_grid_base).offset(mi_grid_idx as isize);
    (*xd).tx_type_map = ((*mi_params).tx_type_map).offset(mi_grid_idx as isize) as *mut u8;
    (*xd).tx_type_map_stride = (*mi_params).mi_stride;
}
#[inline]
unsafe extern "C-unwind" fn get_uni_comp_ref_idx(rf: *const MV_REFERENCE_FRAME) -> i8 {
    if *rf.offset(1) as i32 <= INTRA_FRAME as i32 {
        return -1 as i8;
    }
    if (*rf.offset(0) as i32) < BWDREF_FRAME as i32 && *rf.offset(1) as i32 >= BWDREF_FRAME as i32 {
        return -1 as i8;
    }
    let mut ref_idx: i8 = 0 as i8;
    while (ref_idx as i32) < TOTAL_UNIDIR_COMP_REFS as i32 {
        if *rf.offset(0) as i32 == comp_ref0(ref_idx as i32) as i32
            && *rf.offset(1) as i32 == comp_ref1(ref_idx as i32) as i32
        {
            return ref_idx;
        }
        ref_idx += 1;
    }
    return -1 as i8;
}
#[inline]
unsafe extern "C-unwind" fn av1_ref_frame_type(rf: *const MV_REFERENCE_FRAME) -> i8 {
    if *rf.offset(1) as i32 > INTRA_FRAME as i32 {
        let uni_comp_ref_idx: i8 = get_uni_comp_ref_idx(rf) as i8;
        if uni_comp_ref_idx as i32 >= 0 {
            if cfg!(debug_assertions) as i32 != 0
                && !((REF_FRAMES as i32
                    + FWD_REFS as i32 * BWD_REFS as i32
                    + uni_comp_ref_idx as i32)
                    < REF_FRAMES as i32
                        + (FWD_REFS as i32 * BWD_REFS as i32 + TOTAL_UNIDIR_COMP_REFS as i32))
            {
                crate::platform::ferrisma_assert_fail(
                    b"(REF_FRAMES + FWD_REFS * BWD_REFS + uni_comp_ref_idx) < MODE_CTX_REF_FRAMES\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/mvref_common.h\0" as *const u8
                        as *const core::ffi::c_char,
                    118 as u32,
                    (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                        *b"av1_ref_frame_type\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            return (REF_FRAMES as i32 + FWD_REFS as i32 * BWD_REFS as i32 + uni_comp_ref_idx as i32)
                as i8;
        } else {
            return (REF_FRAMES as i32
                + (*rf.offset(0) as i32 - LAST_FRAME as i32)
                + (*rf.offset(1) as i32 - BWDREF_FRAME as i32) * FWD_REFS as i32)
                as i8;
        }
    }
    return *rf.offset(0);
}
#[inline]
unsafe extern "C-unwind" fn av1_set_error_per_bit(errorperbit: *mut i32, rdmult: i32) {
    *errorperbit = if rdmult >> 6 > 1 { rdmult >> 6 } else { 1 };
}
#[inline]
unsafe extern "C-unwind" fn av1_set_mv_row_limits(
    mi_params: *const CommonModeInfoParams,
    mv_limits: *mut FullMvLimits,
    mi_row: i32,
    mi_height: i32,
    border: i32,
) {
    let min1: i32 = -(mi_row * MI_SIZE + border - 2 * AOM_INTERP_EXTEND);
    let min2: i32 = -((mi_row + mi_height) * MI_SIZE + 2 * AOM_INTERP_EXTEND);
    (*mv_limits).row_min = if min1 > min2 { min1 } else { min2 };
    let max1: i32 =
        ((*mi_params).mi_rows - mi_row - mi_height) * MI_SIZE + border - 2 * AOM_INTERP_EXTEND;
    let max2: i32 = ((*mi_params).mi_rows - mi_row) * MI_SIZE + 2 * AOM_INTERP_EXTEND;
    (*mv_limits).row_max = if max1 < max2 { max1 } else { max2 };
}
#[inline]
unsafe extern "C-unwind" fn av1_set_mv_col_limits(
    mi_params: *const CommonModeInfoParams,
    mv_limits: *mut FullMvLimits,
    mi_col: i32,
    mi_width: i32,
    border: i32,
) {
    let min1: i32 = -(mi_col * MI_SIZE + border - 2 * AOM_INTERP_EXTEND);
    let min2: i32 = -((mi_col + mi_width) * MI_SIZE + 2 * AOM_INTERP_EXTEND);
    (*mv_limits).col_min = if min1 > min2 { min1 } else { min2 };
    let max1: i32 =
        ((*mi_params).mi_cols - mi_col - mi_width) * MI_SIZE + border - 2 * AOM_INTERP_EXTEND;
    let max2: i32 = ((*mi_params).mi_cols - mi_col) * MI_SIZE + 2 * AOM_INTERP_EXTEND;
    (*mv_limits).col_max = if max1 < max2 { max1 } else { max2 };
}
#[inline]
unsafe extern "C-unwind" fn av1_is_subpelmv_in_range(
    mv_limits: *const SubpelMvLimits,
    mv: MV,
) -> i32 {
    return (mv.col as i32 >= (*mv_limits).col_min
        && mv.col as i32 <= (*mv_limits).col_max
        && mv.row as i32 >= (*mv_limits).row_min
        && mv.row as i32 <= (*mv_limits).row_max) as i32;
}
#[inline]
unsafe extern "C-unwind" fn convert_length_to_bsize(length: i32) -> BLOCK_SIZE {
    match length {
        64 => return BLOCK_64X64,
        32 => return BLOCK_32X32,
        16 => return BLOCK_16X16,
        8 => return BLOCK_8X8,
        4 => return BLOCK_4X4,
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"Invalid block size for tpl model\"\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/tpl_model.h\0" as *const u8
                        as *const core::ffi::c_char,
                    51 as u32,
                    (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                        *b"convert_length_to_bsize\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            return BLOCK_16X16;
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn av1_use_tpl_for_extrc(ext_rc: *const AOM_EXT_RATECTRL) -> bool {
    return (*ext_rc).ready != 0 && ((*ext_rc).funcs.send_tpl_gop_stats).is_some();
}
#[inline]
unsafe extern "C-unwind" fn tpl_dealloc_temp_buffers(tpl_tmp_buffers: *mut TplBuffers) {
    aom_free((*tpl_tmp_buffers).predictor8 as *mut core::ffi::c_void);
    (*tpl_tmp_buffers).predictor8 = 0 as *mut u8;
    aom_free((*tpl_tmp_buffers).src_diff as *mut core::ffi::c_void);
    (*tpl_tmp_buffers).src_diff = 0 as *mut i16;
    aom_free((*tpl_tmp_buffers).coeff as *mut core::ffi::c_void);
    (*tpl_tmp_buffers).coeff = 0 as *mut tran_low_t;
    aom_free((*tpl_tmp_buffers).qcoeff as *mut core::ffi::c_void);
    (*tpl_tmp_buffers).qcoeff = 0 as *mut tran_low_t;
    aom_free((*tpl_tmp_buffers).dqcoeff as *mut core::ffi::c_void);
    (*tpl_tmp_buffers).dqcoeff = 0 as *mut tran_low_t;
}
#[inline]
unsafe extern "C-unwind" fn tpl_alloc_temp_buffers(
    tpl_tmp_buffers: *mut TplBuffers,
    tpl_bsize_1d: u8,
) -> bool {
    let tpl_block_pels: i32 = tpl_bsize_1d as i32 * tpl_bsize_1d as i32;
    (*tpl_tmp_buffers).predictor8 = aom_memalign(
        32 as usize,
        ((tpl_block_pels * 2) as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
    ) as *mut u8;
    (*tpl_tmp_buffers).src_diff = aom_memalign(
        32 as usize,
        (tpl_block_pels as usize).wrapping_mul(::core::mem::size_of::<i16>() as usize),
    ) as *mut i16;
    (*tpl_tmp_buffers).coeff = aom_memalign(
        32 as usize,
        (tpl_block_pels as usize).wrapping_mul(::core::mem::size_of::<tran_low_t>() as usize),
    ) as *mut tran_low_t;
    (*tpl_tmp_buffers).qcoeff = aom_memalign(
        32 as usize,
        (tpl_block_pels as usize).wrapping_mul(::core::mem::size_of::<tran_low_t>() as usize),
    ) as *mut tran_low_t;
    (*tpl_tmp_buffers).dqcoeff = aom_memalign(
        32 as usize,
        (tpl_block_pels as usize).wrapping_mul(::core::mem::size_of::<tran_low_t>() as usize),
    ) as *mut tran_low_t;
    if !(!((*tpl_tmp_buffers).predictor8).is_null()
        && !((*tpl_tmp_buffers).src_diff).is_null()
        && !((*tpl_tmp_buffers).coeff).is_null()
        && !((*tpl_tmp_buffers).qcoeff).is_null()
        && !((*tpl_tmp_buffers).dqcoeff).is_null())
    {
        tpl_dealloc_temp_buffers(tpl_tmp_buffers);
        return 0 != 0;
    }
    return 1 != 0;
}
#[inline]
extern "C-unwind" fn get_true_pyr_level(
    frame_level: i32,
    frame_order: i32,
    max_layer_depth: i32,
) -> i32 {
    if frame_order == 0 {
        return MIN_PYR_LEVEL;
    } else if frame_level == MAX_ARF_LAYERS {
        return max_layer_depth;
    } else if frame_level == MAX_ARF_LAYERS + 1 {
        return MIN_PYR_LEVEL;
    }
    return if 1 > frame_level { 1 } else { frame_level };
}
#[inline]
unsafe extern "C-unwind" fn init_ref_map_pair(
    cpi: *mut AV1_COMP,
    ref_frame_map_pairs: *mut RefFrameMapPair,
) {
    if (*(*cpi).ppi).gf_group.update_type[(*cpi).gf_frame_index as usize] as i32 == KF_UPDATE as i32
    {
        memset(
            ref_frame_map_pairs as *mut core::ffi::c_void,
            -1,
            (::core::mem::size_of::<RefFrameMapPair>() as usize)
                .wrapping_mul(REF_FRAMES as i32 as usize),
        );
        return;
    }
    memset(
        ref_frame_map_pairs as *mut core::ffi::c_void,
        0,
        (::core::mem::size_of::<RefFrameMapPair>() as usize)
            .wrapping_mul(REF_FRAMES as i32 as usize),
    );
    let mut map_idx: i32 = 0;
    while map_idx < REF_FRAMES as i32 {
        let buf: *const RefCntBuffer = (*cpi).common.ref_frame_map[map_idx as usize];
        if !((*ref_frame_map_pairs.offset(map_idx as isize)).disp_order == -1) {
            if buf.is_null() {
                (*ref_frame_map_pairs.offset(map_idx as isize)).disp_order = -1;
                (*ref_frame_map_pairs.offset(map_idx as isize)).pyr_level = -1;
            } else {
                if (*buf).ref_count > 1 {
                    let mut idx2: i32 = map_idx + 1;
                    while idx2 < REF_FRAMES as i32 {
                        let buf2: *const RefCntBuffer = (*cpi).common.ref_frame_map[idx2 as usize];
                        if buf2 == buf {
                            (*ref_frame_map_pairs.offset(idx2 as isize)).disp_order = -1;
                            (*ref_frame_map_pairs.offset(idx2 as isize)).pyr_level = -1;
                        }
                        idx2 += 1;
                    }
                }
                (*ref_frame_map_pairs.offset(map_idx as isize)).disp_order =
                    (*buf).display_order_hint as i32;
                (*ref_frame_map_pairs.offset(map_idx as isize)).pyr_level =
                    (*buf).pyramid_level as i32;
            }
        }
        map_idx += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn is_stat_consumption_stage_twopass(cpi: *const AV1_COMP) -> i32 {
    return ((*cpi).oxcf.pass as u32 >= AOM_RC_SECOND_PASS as i32 as u32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_stat_consumption_stage(cpi: *const AV1_COMP) -> i32 {
    return (is_stat_consumption_stage_twopass(cpi) != 0
        || (*cpi).oxcf.pass as u32 == AOM_RC_ONE_PASS as i32 as u32
            && (*cpi).compressor_stage as i32 == ENCODE_STAGE as i32
            && (*(*cpi).ppi).lap_enabled != 0
            && (*cpi).oxcf.mode as i32 != REALTIME as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn has_no_stats_stage(cpi: *const AV1_COMP) -> i32 {
    if cfg!(debug_assertions) as i32 != 0
        && !((*(*cpi).ppi).lap_enabled != 0
            || (*cpi).compressor_stage as i32 == ENCODE_STAGE as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(!cpi->ppi->lap_enabled, cpi->compressor_stage == ENCODE_STAGE)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder.h\0" as *const u8 as *const core::ffi::c_char,
            4176 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"has_no_stats_stage\0"))
                .as_ptr(),
        );
    } else {
    };
    return ((*cpi).oxcf.pass as u32 == AOM_RC_ONE_PASS as i32 as u32
        && ((*(*cpi).ppi).lap_enabled == 0 || (*cpi).oxcf.mode as i32 == REALTIME as i32))
        as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_one_pass_rt_params(cpi: *const AV1_COMP) -> i32 {
    return (has_no_stats_stage(cpi) != 0
        && (*cpi).oxcf.gf_cfg.lag_in_frames == 0
        && ((*cpi).oxcf.mode as i32 == REALTIME as i32 || (*cpi).svc.number_spatial_layers > 1))
        as i32;
}
#[inline]
unsafe extern "C-unwind" fn cond_cost_list(cpi: *const AV1_COMP, cost_list: *mut i32) -> *mut i32 {
    let use_cost_list: i32 = ((*cpi).sf.mv_sf.subpel_search_method as i32 != SUBPEL_TREE as i32
        && (*cpi).sf.mv_sf.use_fullpel_costlist != 0) as i32;
    return if use_cost_list != 0 {
        cost_list
    } else {
        0 as *mut i32
    };
}
#[inline]
extern "C-unwind" fn get_mi_ext_idx(
    mi_row: i32,
    mi_col: i32,
    mi_alloc_bsize: BLOCK_SIZE,
    mbmi_ext_stride: i32,
) -> i32 {
    let mi_ext_size_1d: i32 = mi_size_wide[mi_alloc_bsize as usize] as i32;
    let mi_ext_row: i32 = mi_row / mi_ext_size_1d;
    let mi_ext_col: i32 = mi_col / mi_ext_size_1d;
    return mi_ext_row * mbmi_ext_stride + mi_ext_col;
}
#[inline]
unsafe extern "C-unwind" fn set_mode_info_offsets(
    mi_params: *const CommonModeInfoParams,
    mbmi_ext_info: *const MBMIExtFrameBufferInfo,
    x: *mut MACROBLOCK,
    xd: *mut MACROBLOCKD,
    mi_row: i32,
    mi_col: i32,
) {
    set_mi_offsets(mi_params, xd, mi_row, mi_col);
    let ext_idx: i32 = get_mi_ext_idx(
        mi_row,
        mi_col,
        (*mi_params).mi_alloc_bsize,
        (*mbmi_ext_info).stride,
    ) as i32;
    (*x).mbmi_ext_frame = ((*mbmi_ext_info).frame_base).offset(ext_idx as isize);
}
static av1_ref_frame_flag_list: [u8; 8] = [
    0,
    AOM_LAST_FLAG as i32 as u8,
    AOM_LAST2_FLAG as i32 as u8,
    AOM_LAST3_FLAG as i32 as u8,
    AOM_GOLD_FLAG as i32 as u8,
    AOM_BWD_FLAG as i32 as u8,
    AOM_ALT2_FLAG as i32 as u8,
    AOM_ALT_FLAG as i32 as u8,
];
static disable_order: [MV_REFERENCE_FRAME; 4] = [
    LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
    LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
    ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
    BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
];
static ref_frame_priority_order: [MV_REFERENCE_FRAME; 7] = [
    LAST_FRAME as i32 as MV_REFERENCE_FRAME,
    ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
    BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
    GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
    ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
    LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
    LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
];
#[inline]
unsafe extern "C-unwind" fn get_ref_frame_flags(
    sf: *const SPEED_FEATURES,
    use_one_pass_rt_params: i32,
    ref_frames: *mut *const YV12_BUFFER_CONFIG,
    ext_ref_frame_flags: i32,
) -> i32 {
    let mut flags: i32 = ext_ref_frame_flags;
    let mut i: i32 = 1;
    while i < INTER_REFS_PER_FRAME as i32 {
        let this_ref: *const YV12_BUFFER_CONFIG = *ref_frames.offset(i as isize);
        let index: i32 = if use_one_pass_rt_params != 0
            && ref_frame_priority_order[i as usize] as i32 == GOLDEN_FRAME as i32
        {
            1 + (*sf).rt_sf.use_nonrd_altref_frame
        } else {
            i
        };
        let mut j: i32 = 0;
        while j < index {
            if this_ref == *ref_frames.offset(j as isize)
                && flags & 1 << ref_frame_priority_order[j as usize] as i32 - 1 != 0
            {
                flags &= !(1 << ref_frame_priority_order[i as usize] as i32 - 1);
                break;
            } else {
                j += 1;
            }
        }
        i += 1;
    }
    return flags;
}
#[inline]
unsafe extern "C-unwind" fn is_frame_tpl_eligible(gf_group: *const GF_GROUP, index: u8) -> i32 {
    let update_type: FRAME_UPDATE_TYPE = (*gf_group).update_type[index as usize];
    return (update_type as i32 == ARF_UPDATE as i32
        || update_type as i32 == GF_UPDATE as i32
        || update_type as i32 == KF_UPDATE as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_frame_eligible_for_ref_pruning(
    gf_group: *const GF_GROUP,
    selective_ref_frame: i32,
    prune_ref_frames: i32,
    gf_index: i32,
) -> i32 {
    return (selective_ref_frame > 0
        && prune_ref_frames > 0
        && is_frame_tpl_eligible(gf_group, gf_index as u8) == 0) as i32;
}
#[inline]
extern "C-unwind" fn av1_pixels_to_mi(pixels: i32) -> i32 {
    return (pixels + ((1 << 3) - 1) & !((1 << 3) - 1)) >> MI_SIZE_LOG2;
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
        let fresh10 = &raw mut *interp_filter_params.offset(0);
        *fresh10 = &raw const av1_intrabc_filter_params;
        let fresh11 = &raw mut *interp_filter_params.offset(1);
        *fresh11 = &raw const av1_intrabc_filter_params;
    } else {
        let fresh12 = &raw mut *interp_filter_params.offset(0);
        *fresh12 = av1_get_interp_filter_params_with_block_size(
            (*filter).x_filter as InterpFilter,
            block_width,
        );
        let fresh13 = &raw mut *interp_filter_params.offset(1);
        *fresh13 = av1_get_interp_filter_params_with_block_size(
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
extern "C-unwind" fn coded_to_superres_mi(mi_col: i32, denom: i32) -> i32 {
    return (mi_col * denom + SCALE_NUMERATOR / 2) / SCALE_NUMERATOR;
}
#[inline]
unsafe extern "C-unwind" fn av1_encoder_get_relative_dist(a: i32, b: i32) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !(a >= 0 && b >= 0) {
        crate::platform::ferrisma_assert_fail(
            b"a >= 0 && b >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt.h\0" as *const u8 as *const core::ffi::c_char,
            174 as u32,
            (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                *b"av1_encoder_get_relative_dist\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return a - b;
}
#[inline]
unsafe extern "C-unwind" fn prune_ref(
    ref_frame: *const MV_REFERENCE_FRAME,
    ref_display_order_hint: *const u32,
    frame_display_order_hint: u32,
    ref_frame_list: *const i32,
) -> i32 {
    let mut i: i32 = 0;
    while i < 2 {
        if !(*ref_frame_list.offset(i as isize) == NONE_FRAME as i32) {
            if *ref_frame.offset(0) as i32 == *ref_frame_list.offset(i as isize)
                || *ref_frame.offset(1) as i32 == *ref_frame_list.offset(i as isize)
            {
                if av1_encoder_get_relative_dist(
                    *ref_display_order_hint
                        .offset((*ref_frame_list.offset(i as isize) - LAST_FRAME as i32) as isize)
                        as i32,
                    frame_display_order_hint as i32,
                ) < 0
                {
                    return 1;
                }
            }
        }
        i += 1;
    }
    return 0;
}
#[inline]
unsafe extern "C-unwind" fn has_closest_ref_frames(
    ref_frame: *const MV_REFERENCE_FRAME,
    closest_past_ref: i8,
    closest_future_ref: i8,
) -> i32 {
    let has_closest_past_ref: i32 = (*ref_frame.offset(0) as i32 == closest_past_ref as i32
        || *ref_frame.offset(1) as i32 == closest_past_ref as i32)
        as i32;
    let has_closest_future_ref: i32 = (*ref_frame.offset(0) as i32 == closest_future_ref as i32
        || *ref_frame.offset(1) as i32 == closest_future_ref as i32)
        as i32;
    return (has_closest_past_ref != 0 && has_closest_future_ref != 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn has_best_pred_mv_sad(
    ref_frame: *const MV_REFERENCE_FRAME,
    x: *const MACROBLOCK,
) -> i32 {
    let mut has_best_past_pred_mv_sad: i32 = 0;
    let mut has_best_future_pred_mv_sad: i32 = 0;
    if (*x).best_pred_mv_sad[0] < i32::MAX && (*x).best_pred_mv_sad[1] < i32::MAX {
        has_best_past_pred_mv_sad = ((*x).pred_mv_sad[*ref_frame.offset(0) as usize]
            == (*x).best_pred_mv_sad[0]
            || (*x).pred_mv_sad[*ref_frame.offset(1) as usize] == (*x).best_pred_mv_sad[0])
            as i32;
        has_best_future_pred_mv_sad = ((*x).pred_mv_sad[*ref_frame.offset(0) as usize]
            == (*x).best_pred_mv_sad[1]
            || (*x).pred_mv_sad[*ref_frame.offset(1) as usize] == (*x).best_pred_mv_sad[1])
            as i32;
    }
    return (has_best_past_pred_mv_sad != 0 && has_best_future_pred_mv_sad != 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn prune_ref_by_selective_ref_frame(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    ref_frame: *const MV_REFERENCE_FRAME,
    ref_display_order_hint: *const u32,
) -> i32 {
    let sf: *const SPEED_FEATURES = &(*cpi).sf;
    if (*sf).inter_sf.selective_ref_frame == 0 {
        return 0;
    }
    let comp_pred: i32 = (*ref_frame.offset(1) as i32 > INTRA_FRAME as i32) as i32;
    if (*sf).inter_sf.selective_ref_frame >= 2
        || (*sf).inter_sf.selective_ref_frame == 1 && comp_pred != 0
    {
        let mut ref_frame_list: [i32; 2] = [LAST3_FRAME as i32, LAST2_FRAME as i32];
        if !x.is_null() {
            if (*x).tpl_keep_ref_frame[LAST3_FRAME as i32 as usize] as i32 != 0
                || (*x).pred_mv_sad[LAST3_FRAME as i32 as usize] == (*x).best_pred_mv_sad[0]
            {
                ref_frame_list[0] = NONE_FRAME as i32;
            }
            if (*x).tpl_keep_ref_frame[LAST2_FRAME as i32 as usize] as i32 != 0
                || (*x).pred_mv_sad[LAST2_FRAME as i32 as usize] == (*x).best_pred_mv_sad[0]
            {
                ref_frame_list[1] = NONE_FRAME as i32;
            }
        }
        if prune_ref(
            ref_frame,
            ref_display_order_hint,
            *ref_display_order_hint.offset((GOLDEN_FRAME as i32 - LAST_FRAME as i32) as isize),
            ref_frame_list.as_mut_ptr(),
        ) != 0
        {
            return 1;
        }
    }
    if (*sf).inter_sf.selective_ref_frame >= 3 {
        let mut ref_frame_list_0: [i32; 2] = [ALTREF2_FRAME as i32, BWDREF_FRAME as i32];
        if !x.is_null() {
            if (*x).tpl_keep_ref_frame[ALTREF2_FRAME as i32 as usize] as i32 != 0
                || (*x).pred_mv_sad[ALTREF2_FRAME as i32 as usize] == (*x).best_pred_mv_sad[0]
            {
                ref_frame_list_0[0] = NONE_FRAME as i32;
            }
            if (*x).tpl_keep_ref_frame[BWDREF_FRAME as i32 as usize] as i32 != 0
                || (*x).pred_mv_sad[BWDREF_FRAME as i32 as usize] == (*x).best_pred_mv_sad[0]
            {
                ref_frame_list_0[1] = NONE_FRAME as i32;
            }
        }
        if prune_ref(
            ref_frame,
            ref_display_order_hint,
            *ref_display_order_hint.offset((LAST_FRAME as i32 - LAST_FRAME as i32) as isize),
            ref_frame_list_0.as_mut_ptr(),
        ) != 0
        {
            return 1;
        }
    }
    if !x.is_null() && (*sf).inter_sf.prune_comp_ref_frames != 0 && comp_pred != 0 {
        let closest_ref_frames: i32 = has_closest_ref_frames(
            ref_frame,
            (*cpi).ref_frame_dist_info.nearest_past_ref,
            (*cpi).ref_frame_dist_info.nearest_future_ref,
        );
        let ref_idx0: i32 = *ref_frame.offset(0) as i32 - LAST_FRAME as i32 as i32;
        let ref_idx1: i32 = *ref_frame.offset(1) as i32 - LAST_FRAME as i32 as i32;
        let keep_comp_ref_pair_mask: i32 = ((*cpi).keep_comp_ref_frame_mask & 1 << ref_idx0 != 0
            && (*cpi).keep_comp_ref_frame_mask & 1 << ref_idx1 != 0)
            as i32;
        if !(keep_comp_ref_pair_mask != 0 || closest_ref_frames != 0) {
            if (*sf).inter_sf.prune_comp_ref_frames >= 3 {
                return 1;
            } else if (*sf).inter_sf.prune_comp_ref_frames >= 1 {
                if has_best_pred_mv_sad(ref_frame, x) == 0 {
                    return 1;
                }
            }
        }
    }
    return 0;
}
#[inline]
unsafe extern "C-unwind" fn read_one_frame_stats(
    p: *const TWO_PASS,
    frm: i32,
) -> *const FIRSTPASS_STATS {
    if cfg!(debug_assertions) as i32 != 0 && !(frm >= 0) {
        crate::platform::ferrisma_assert_fail(
            b"frm >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodeframe_utils.h\0" as *const u8
                as *const core::ffi::c_char,
            331 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"read_one_frame_stats\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if frm < 0
        || ((*(*p).stats_buf_ctx).stats_in_start).offset(frm as isize)
            > (*(*p).stats_buf_ctx).stats_in_end
    {
        return 0 as *const FIRSTPASS_STATS;
    }
    return &raw mut *((*(*p).stats_buf_ctx).stats_in_start).offset(frm as isize)
        as *mut FIRSTPASS_STATS;
}
#[inline]
unsafe extern "C-unwind" fn get_num_refs_to_disable(
    cpi: *const AV1_COMP,
    ref_frame_flags: *const i32,
    ref_display_order_hint: *const u32,
    cur_frame_display_index: u32,
) -> u32 {
    let mut num_refs_to_disable: u32 = 0 as u32;
    if (*cpi).sf.inter_sf.selective_ref_frame >= 3 {
        num_refs_to_disable = num_refs_to_disable.wrapping_add(1);
        if (*cpi).sf.inter_sf.selective_ref_frame >= 6 {
            num_refs_to_disable = num_refs_to_disable.wrapping_add(2 as u32);
        } else if (*cpi).sf.inter_sf.selective_ref_frame == 5
            && *ref_frame_flags & av1_ref_frame_flag_list[LAST2_FRAME as i32 as usize] as i32 != 0
        {
            let last2_frame_dist: i32 = av1_encoder_get_relative_dist(
                *ref_display_order_hint.offset((LAST2_FRAME as i32 - LAST_FRAME as i32) as isize)
                    as i32,
                cur_frame_display_index as i32,
            ) as i32;
            if abs(last2_frame_dist) > 2 {
                num_refs_to_disable = num_refs_to_disable.wrapping_add(1);
            } else if is_stat_consumption_stage_twopass(cpi) != 0 {
                let this_frame_stats: *const FIRSTPASS_STATS = read_one_frame_stats(
                    &raw mut (*(*cpi).ppi).twopass,
                    cur_frame_display_index as i32,
                )
                    as *const FIRSTPASS_STATS;
                let coded_error_per_mb: f64 = (*this_frame_stats).coded_error;
                if coded_error_per_mb < 100.0f64 {
                    num_refs_to_disable = num_refs_to_disable.wrapping_add(1);
                }
            }
        }
    }
    return num_refs_to_disable;
}
#[inline]
unsafe extern "C-unwind" fn get_max_allowed_ref_frames(
    cpi: *const AV1_COMP,
    ref_frame_flags: *const i32,
    ref_display_order_hint: *const u32,
    cur_frame_display_index: u32,
) -> i32 {
    let max_reference_frames: u32 = (*cpi).oxcf.ref_frm_cfg.max_reference_frames;
    let num_refs_to_disable: u32 = get_num_refs_to_disable(
        cpi,
        ref_frame_flags,
        ref_display_order_hint,
        cur_frame_display_index,
    ) as u32;
    let max_allowed_refs_for_given_speed: u32 =
        (INTER_REFS_PER_FRAME as i32 as u32).wrapping_sub(num_refs_to_disable);
    return (if max_allowed_refs_for_given_speed < max_reference_frames {
        max_allowed_refs_for_given_speed
    } else {
        max_reference_frames
    }) as i32;
}
#[inline]
unsafe extern "C-unwind" fn enforce_max_ref_frames(
    cpi: *mut AV1_COMP,
    ref_frame_flags: *mut i32,
    ref_display_order_hint: *const u32,
    cur_frame_display_index: u32,
) {
    let mut ref_frame: MV_REFERENCE_FRAME = 0;
    let mut total_valid_refs: i32 = 0;
    ref_frame = LAST_FRAME as i32 as MV_REFERENCE_FRAME;
    while ref_frame as i32 <= ALTREF_FRAME as i32 {
        if *ref_frame_flags & av1_ref_frame_flag_list[ref_frame as usize] as i32 != 0 {
            total_valid_refs += 1;
        }
        ref_frame += 1;
    }
    let max_allowed_refs: i32 = get_max_allowed_ref_frames(
        cpi,
        ref_frame_flags,
        ref_display_order_hint,
        cur_frame_display_index,
    ) as i32;
    let mut i: i32 = 0;
    while i < 4 && total_valid_refs > max_allowed_refs {
        let ref_frame_to_disable: MV_REFERENCE_FRAME = disable_order[i as usize];
        if !(*ref_frame_flags & av1_ref_frame_flag_list[ref_frame_to_disable as usize] as i32 == 0)
        {
            match ref_frame_to_disable as i32 {
                3 => {
                    *ref_frame_flags &= !(AOM_LAST3_FLAG as i32);
                }
                2 => {
                    *ref_frame_flags &= !(AOM_LAST2_FLAG as i32);
                }
                6 => {
                    *ref_frame_flags &= !(AOM_ALT2_FLAG as i32);
                }
                5 => {
                    *ref_frame_flags &= !(AOM_GOLD_FLAG as i32);
                }
                _ => {
                    if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                        crate::platform::ferrisma_assert_fail(
                            b"0\0" as *const u8 as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/encodeframe_utils.h\0" as *const u8
                                as *const core::ffi::c_char,
                            578 as u32,
                            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                                *b"enforce_max_ref_frames\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                }
            }
            total_valid_refs -= 1;
        }
        i += 1;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(total_valid_refs <= max_allowed_refs) {
        crate::platform::ferrisma_assert_fail(
            b"total_valid_refs <= max_allowed_refs\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodeframe_utils.h\0" as *const u8
                as *const core::ffi::c_char,
            582 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"enforce_max_ref_frames\0",
            ))
            .as_ptr(),
        );
    } else {
    };
}
#[inline]
unsafe extern "C-unwind" fn exp_bounded(v: f64) -> f64 {
    if v > 700 as f64 {
        return f64::MAX;
    } else if v < -700 as f64 {
        return 0 as f64;
    }
    return exp(v);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_init_tpl_txfm_stats"
)]
pub unsafe extern "C-unwind" fn av1_init_tpl_txfm_stats(tpl_txfm_stats: *mut TplTxfmStats) {
    (*tpl_txfm_stats).ready = 0;
    (*tpl_txfm_stats).coeff_num = 256;
    (*tpl_txfm_stats).txfm_block_count = 0;
    memset(
        ((*tpl_txfm_stats).abs_coeff_sum).as_mut_ptr() as *mut core::ffi::c_void,
        0,
        (::core::mem::size_of::<f64>() as usize).wrapping_mul((*tpl_txfm_stats).coeff_num as usize),
    );
    memset(
        ((*tpl_txfm_stats).abs_coeff_mean).as_mut_ptr() as *mut core::ffi::c_void,
        0,
        (::core::mem::size_of::<f64>() as usize).wrapping_mul((*tpl_txfm_stats).coeff_num as usize),
    );
}
#[inline]
unsafe extern "C-unwind" fn get_quantize_error(
    x: *const MACROBLOCK,
    plane: i32,
    coeff: *const tran_low_t,
    qcoeff: *mut tran_low_t,
    dqcoeff: *mut tran_low_t,
    tx_size: TX_SIZE,
    eob: *mut u16,
    recon_error: *mut i64,
    sse: *mut i64,
) {
    let p: *const macroblock_plane =
        &*((*x).plane).as_ptr().offset(plane as isize) as *const macroblock_plane;
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let scan_order: *const SCAN_ORDER = &*(*(&raw const av1_scan_orders)
        .cast::<[SCAN_ORDER; 16]>()
        .offset(tx_size as isize))
    .as_ptr()
    .offset(DCT_DCT as i32 as isize) as *const SCAN_ORDER;
    let pix_num: i32 = 1 << num_pels_log2_lookup[txsize_to_bsize[tx_size as usize] as usize] as i32;
    let shift: i32 = if tx_size as i32 == TX_32X32 as i32 {
        0
    } else {
        2
    };
    let mut quant_param: QUANT_PARAM = QUANT_PARAM {
        log_scale: 0,
        tx_size: 0,
        qmatrix: 0 as *const qm_val_t,
        iqmatrix: 0 as *const qm_val_t,
        use_quant_b_adapt: 0,
        use_optimize_b: 0,
        xform_quant_idx: 0,
    };
    av1_setup_quant(
        tx_size,
        0,
        AV1_XFORM_QUANT_FP as i32,
        0,
        &raw mut quant_param,
    );
    if is_cur_buf_hbd(xd) != 0 {
        av1_highbd_quantize_fp_facade(
            coeff,
            pix_num as isize,
            p as *const MACROBLOCK_PLANE,
            qcoeff,
            dqcoeff,
            eob,
            scan_order,
            &raw mut quant_param,
        );
        *recon_error = av1_highbd_block_error.expect("non-null function pointer")(
            coeff,
            dqcoeff,
            pix_num as isize,
            sse,
            (*xd).bd,
        ) >> shift;
    } else {
        av1_quantize_fp_facade(
            coeff,
            pix_num as isize,
            p as *const MACROBLOCK_PLANE,
            qcoeff,
            dqcoeff,
            eob,
            scan_order,
            &raw mut quant_param,
        );
        *recon_error = av1_block_error.expect("non-null function pointer")(
            coeff,
            dqcoeff,
            pix_num as isize,
            sse,
        ) >> shift;
    }
    *recon_error = if *recon_error > 1 as i64 {
        *recon_error
    } else {
        1 as i64
    };
    *sse = *sse >> shift;
    *sse = if *sse > 1 as i64 { *sse } else { 1 as i64 };
}
#[inline]
unsafe extern "C-unwind" fn set_tpl_stats_block_size(
    block_mis_log2: *mut u8,
    tpl_bsize_1d: *mut u8,
) {
    *block_mis_log2 = 2 as u8;
    *tpl_bsize_1d = 16 as u8;
    if cfg!(debug_assertions) as i32 != 0 && !(*tpl_bsize_1d as i32 >= 16) {
        crate::platform::ferrisma_assert_fail(
            b"*tpl_bsize_1d >= 16\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8 as *const core::ffi::c_char,
            149 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"set_tpl_stats_block_size\0",
            ))
            .as_ptr(),
        );
    } else {
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_setup_tpl_buffers")]
pub unsafe extern "C-unwind" fn av1_setup_tpl_buffers(
    ppi: *mut AV1_PRIMARY,
    mi_params: *mut CommonModeInfoParams,
    width: i32,
    height: i32,
    byte_alignment: i32,
    lag_in_frames: i32,
) {
    let seq_params: *mut SequenceHeader = &raw mut (*ppi).seq_params;
    let tpl_data: *mut TplParams = &raw mut (*ppi).tpl_data;
    set_tpl_stats_block_size(
        &raw mut (*tpl_data).tpl_stats_block_mis_log2,
        &raw mut (*tpl_data).tpl_bsize_1d,
    );
    let block_mis_log2: u8 = (*tpl_data).tpl_stats_block_mis_log2;
    (*tpl_data).border_in_pixels =
        (*tpl_data).tpl_bsize_1d as i32 + 2 * 4 + ((1 << 5) - 1) & !((1 << 5) - 1);
    let alloc_y_plane_only: i32 = if (*(*ppi).cpi).sf.tpl_sf.use_y_only_rate_distortion != 0 {
        1
    } else {
        0
    };
    let mut frame: i32 = 0;
    while frame < MAX_TPL_FRAME_IDX + REF_FRAMES as i32 + 1 {
        let mi_cols: i32 = (*mi_params).mi_cols + ((1 << 7 - 2) - 1) & !((1 << 7 - 2) - 1);
        let mi_rows: i32 = (*mi_params).mi_rows + ((1 << 7 - 2) - 1) & !((1 << 7 - 2) - 1);
        let tpl_frame: *mut TplDepFrame = &raw mut *((*tpl_data).tpl_stats_buffer)
            .as_mut_ptr()
            .offset(frame as isize) as *mut TplDepFrame;
        (*tpl_frame).is_valid = 0 as u8;
        (*tpl_frame).width = mi_cols >> block_mis_log2 as i32;
        (*tpl_frame).height = mi_rows >> block_mis_log2 as i32;
        (*tpl_frame).stride = (*tpl_data).tpl_stats_buffer[frame as usize].width;
        (*tpl_frame).mi_rows = (*mi_params).mi_rows;
        (*tpl_frame).mi_cols = (*mi_params).mi_cols;
        frame += 1;
    }
    (*tpl_data).tpl_frame = &raw mut *((*tpl_data).tpl_stats_buffer)
        .as_mut_ptr()
        .offset((REF_FRAMES as i32 + 1) as isize) as *mut TplDepFrame;
    if lag_in_frames <= 1 {
        return;
    }
    if cfg!(debug_assertions) as i32 != 0 && (*ppi).error.setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"(&ppi->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8 as *const core::ffi::c_char,
            186 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"av1_setup_tpl_buffers\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*tpl_data).txfm_stats_list = aom_calloc(
        (2 * 48 + REF_FRAMES as i32 + 1) as usize,
        ::core::mem::size_of::<TplTxfmStats>() as usize,
    ) as *mut TplTxfmStats;
    if ((*tpl_data).txfm_stats_list).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                &raw mut (*ppi).error as *mut aom_internal_error_info,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate tpl_data->txfm_stats_list at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8 as *const core::ffi::c_char,
                186,
            );
        } else {
            aom_internal_error(
                &raw mut (*ppi).error as *mut aom_internal_error_info,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate tpl_data->txfm_stats_list\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    let mut frame_0: i32 = 0;
    while frame_0 < lag_in_frames {
        if cfg!(debug_assertions) as i32 != 0 && (*ppi).error.setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"(&ppi->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8 as *const core::ffi::c_char,
                193 as u32,
                (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                    *b"av1_setup_tpl_buffers\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*tpl_data).tpl_stats_pool[frame_0 as usize] = aom_calloc(
            ((*tpl_data).tpl_stats_buffer[frame_0 as usize].width
                * (*tpl_data).tpl_stats_buffer[frame_0 as usize].height) as usize,
            ::core::mem::size_of::<TplDepStats>() as usize,
        ) as *mut TplDepStats;
        if ((*tpl_data).tpl_stats_pool[frame_0 as usize]).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    &raw mut (*ppi).error as *mut aom_internal_error_info,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate tpl_data->tpl_stats_pool[frame] at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8
                        as *const core::ffi::c_char,
                    193,
                );
            } else {
                aom_internal_error(
                    &raw mut (*ppi).error as *mut aom_internal_error_info,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate tpl_data->tpl_stats_pool[frame]\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
        if aom_alloc_frame_buffer(
            &raw mut *((*tpl_data).tpl_rec_pool)
                .as_mut_ptr()
                .offset(frame_0 as isize),
            width,
            height,
            (*seq_params).subsampling_x,
            (*seq_params).subsampling_y,
            (*seq_params).use_highbitdepth as i32,
            (*tpl_data).border_in_pixels,
            byte_alignment,
            0 != 0,
            alloc_y_plane_only,
        ) != 0
        {
            aom_internal_error(
                &raw mut (*ppi).error as *mut aom_internal_error_info,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate frame buffer\0" as *const u8 as *const core::ffi::c_char,
            );
        }
        frame_0 += 1;
    }
    if aom_alloc_frame_buffer(
        &raw mut (*tpl_data).prev_gop_arf_src,
        width,
        height,
        (*seq_params).subsampling_x,
        (*seq_params).subsampling_y,
        (*seq_params).use_highbitdepth as i32,
        (*tpl_data).border_in_pixels,
        byte_alignment,
        0 != 0,
        alloc_y_plane_only,
    ) != 0
    {
        aom_internal_error(
            &raw mut (*ppi).error as *mut aom_internal_error_info,
            AOM_CODEC_MEM_ERROR,
            b"Failed to allocate prev gop arf buffer\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    (*tpl_data).prev_gop_arf_disp_order = -1 as i64;
}
#[inline]
unsafe extern "C-unwind" fn tpl_subtract_block(
    bd_info: BitDepthInfo,
    rows: i32,
    cols: i32,
    diff: *mut i16,
    diff_stride: isize,
    src8: *const u8,
    src_stride: isize,
    pred8: *const u8,
    pred_stride: isize,
) {
    if cfg!(debug_assertions) as i32 != 0 && !(rows >= 4 && cols >= 4) {
        crate::platform::ferrisma_assert_fail(
            b"rows >= 4 && cols >= 4\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8 as *const core::ffi::c_char,
            220 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"tpl_subtract_block\0"))
                .as_ptr(),
        );
    } else {
    };
    if bd_info.use_highbitdepth_buf != 0 {
        aom_highbd_subtract_block.expect("non-null function pointer")(
            rows,
            cols,
            diff,
            diff_stride,
            src8,
            src_stride,
            pred8,
            pred_stride,
        );
        return;
    }
    aom_subtract_block.expect("non-null function pointer")(
        rows,
        cols,
        diff,
        diff_stride,
        src8,
        src_stride,
        pred8,
        pred_stride,
    );
}
#[inline]
unsafe extern "C-unwind" fn tpl_get_satd_cost(
    bd_info: BitDepthInfo,
    src_diff: *mut i16,
    diff_stride: i32,
    src: *const u8,
    src_stride: i32,
    dst: *const u8,
    dst_stride: i32,
    coeff: *mut tran_low_t,
    bw: i32,
    bh: i32,
    tx_size: TX_SIZE,
) -> i32 {
    let pix_num: i32 = bw * bh;
    tpl_subtract_block(
        bd_info,
        bh,
        bw,
        src_diff,
        diff_stride as isize,
        src,
        src_stride as isize,
        dst,
        dst_stride as isize,
    );
    av1_quick_txfm(0, tx_size, bd_info, src_diff, bw, coeff);
    return aom_satd_c(coeff, pix_num) as i32;
}
unsafe extern "C-unwind" fn rate_estimator(
    qcoeff: *const tran_low_t,
    eob: i32,
    tx_size: TX_SIZE,
) -> i32 {
    let scan_order: *const SCAN_ORDER = &*(*(&raw const av1_scan_orders)
        .cast::<[SCAN_ORDER; 16]>()
        .offset(tx_size as isize))
    .as_ptr()
    .offset(DCT_DCT as i32 as isize) as *const SCAN_ORDER;
    if cfg!(debug_assertions) as i32 != 0
        && !(1 << num_pels_log2_lookup[txsize_to_bsize[tx_size as usize] as usize] as i32 >= eob)
    {
        crate::platform::ferrisma_assert_fail(
            b"(1 << num_pels_log2_lookup[txsize_to_bsize[tx_size]]) >= eob\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8 as *const core::ffi::c_char,
            249 as u32,
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"rate_estimator\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut rate_cost: i32 = 1;
    let mut idx: i32 = 0;
    while idx < eob {
        let abs_level: u32 =
            abs(*qcoeff.offset(*((*scan_order).scan).offset(idx as isize) as isize)) as u32;
        rate_cost += get_msb(abs_level.wrapping_add(1 as u32)) + 1 + (abs_level > 0 as u32) as i32;
        idx += 1;
    }
    return rate_cost << AV1_PROB_COST_SHIFT;
}
#[inline]
unsafe extern "C-unwind" fn txfm_quant_rdcost(
    x: *const MACROBLOCK,
    src_diff: *mut i16,
    diff_stride: i32,
    src: *mut u8,
    src_stride: i32,
    dst: *mut u8,
    dst_stride: i32,
    coeff: *mut tran_low_t,
    qcoeff: *mut tran_low_t,
    dqcoeff: *mut tran_low_t,
    bw: i32,
    bh: i32,
    tx_size: TX_SIZE,
    do_recon: i32,
    rate_cost: *mut i32,
    recon_error: *mut i64,
    sse: *mut i64,
) {
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let bd_info: BitDepthInfo = get_bit_depth_info(xd) as BitDepthInfo;
    let mut eob: u16 = 0;
    tpl_subtract_block(
        bd_info,
        bh,
        bw,
        src_diff,
        diff_stride as isize,
        src,
        src_stride as isize,
        dst,
        dst_stride as isize,
    );
    av1_quick_txfm(0, tx_size, bd_info, src_diff, bw, coeff);
    get_quantize_error(
        x,
        0,
        coeff,
        qcoeff,
        dqcoeff,
        tx_size,
        &raw mut eob,
        recon_error,
        sse,
    );
    *rate_cost = rate_estimator(qcoeff, eob as i32, tx_size);
    if do_recon != 0 {
        av1_inverse_transform_block(
            xd,
            dqcoeff,
            0,
            DCT_DCT as i32 as TX_TYPE,
            tx_size,
            dst,
            dst_stride,
            eob as i32,
            0,
        );
    }
}
unsafe extern "C-unwind" fn motion_estimation(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    cur_frame_buf: *mut u8,
    ref_frame_buf: *mut u8,
    stride: i32,
    ref_stride: i32,
    width: i32,
    ref_width: i32,
    bsize: BLOCK_SIZE,
    mut center_mv: MV,
    best_mv: *mut int_mv,
) -> u32 {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let tpl_sf: *mut TPL_SPEED_FEATURES = &raw mut (*cpi).sf.tpl_sf;
    let mut step_param: i32 = 0;
    let mut bestsme: u32 = u32::MAX as u32;
    let mut best_mv_stats: FULLPEL_MV_STATS = FULLPEL_MV_STATS {
        err_cost: 0,
        distortion: 0,
        sse: 0,
    };
    let mut distortion: i32 = 0;
    let mut sse: u32 = 0;
    let mut cost_list: [i32; 5] = [0; 5];
    let start_mv: FULLPEL_MV = get_fullmv_from_mv(&raw mut center_mv);
    (*x).plane[0].src.buf = cur_frame_buf;
    (*x).plane[0].src.stride = stride;
    (*x).plane[0].src.width = width;
    (*xd).plane[0].pre[0].buf = ref_frame_buf;
    (*xd).plane[0].pre[0].stride = ref_stride;
    (*xd).plane[0].pre[0].width = ref_width;
    step_param = (*tpl_sf).reduce_first_step_size;
    step_param = if step_param < 11 - 2 {
        step_param
    } else {
        11 - 2
    };
    let mut search_site_cfg: *const search_site_config =
        ((*cpi).mv_search_params.search_site_cfg[SS_CFG_SRC as i32 as usize]).as_mut_ptr();
    if (*search_site_cfg).stride != ref_stride {
        search_site_cfg = ((*cpi).mv_search_params.search_site_cfg
            [SS_CFG_LOOKAHEAD as i32 as usize])
            .as_mut_ptr();
    }
    if cfg!(debug_assertions) as i32 != 0 && !((*search_site_cfg).stride == ref_stride) {
        crate::platform::ferrisma_assert_fail(
            b"search_site_cfg->stride == ref_stride\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8 as *const core::ffi::c_char,
            314 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"motion_estimation\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut full_ms_params: FULLPEL_MOTION_SEARCH_PARAMS = FULLPEL_MOTION_SEARCH_PARAMS {
        bsize: BLOCK_4X4,
        vfp: 0 as *const aom_variance_fn_ptr_t,
        ms_buffers: MSBuffers {
            ref_0: 0 as *const buf_2d,
            src: 0 as *const buf_2d,
            second_pred: 0 as *const u8,
            mask: 0 as *const u8,
            mask_stride: 0,
            inv_mask: 0,
            wsrc: 0 as *const i32,
            obmc_mask: 0 as *const i32,
        },
        search_method: 0,
        search_sites: 0 as *const search_site_config,
        mv_limits: FullMvLimits {
            col_min: 0,
            col_max: 0,
            row_min: 0,
            row_max: 0,
        },
        run_mesh_search: 0,
        prune_mesh_search: 0,
        mesh_search_mv_diff_threshold: 0,
        force_mesh_thresh: 0,
        mesh_patterns: [0 as *const MESH_PATTERN; 2],
        fine_search_interval: 0,
        is_intra_mode: 0,
        fast_obmc_search: 0,
        mv_cost_params: MV_COST_PARAMS {
            ref_mv: 0 as *const MV,
            full_ref_mv: fullpel_mv { row: 0, col: 0 },
            mv_cost_type: 0,
            mvjcost: 0 as *const i32,
            mvcost: [0 as *const i32; 2],
            error_per_bit: 0,
            sad_per_bit: 0,
        },
        sdf: None,
        sdx4df: None,
        sdx3df: None,
    };
    av1_make_default_fullpel_ms_params(
        &raw mut full_ms_params,
        cpi,
        x,
        bsize,
        &raw mut center_mv,
        start_mv,
        search_site_cfg as *const search_site_config,
        (*tpl_sf).search_method,
        0,
    );
    bestsme = av1_full_pixel_search(
        start_mv,
        &raw mut full_ms_params,
        step_param,
        cond_cost_list(cpi, cost_list.as_mut_ptr()),
        &raw mut (*best_mv).as_fullmv,
        &raw mut best_mv_stats,
        0 as *mut FULLPEL_MV,
    ) as u32;
    if (*tpl_sf).subpel_force_stop as i32 == FULL_PEL as i32 {
        (*best_mv).as_mv = get_mv_from_fullmv(&raw mut (*best_mv).as_fullmv);
        return bestsme;
    }
    let mut ms_params: SUBPEL_MOTION_SEARCH_PARAMS = SUBPEL_MOTION_SEARCH_PARAMS {
        allow_hp: 0,
        cost_list: 0 as *const i32,
        forced_stop: 0,
        iters_per_step: 0,
        mv_limits: SubpelMvLimits {
            col_min: 0,
            col_max: 0,
            row_min: 0,
            row_max: 0,
        },
        mv_cost_params: MV_COST_PARAMS {
            ref_mv: 0 as *const MV,
            full_ref_mv: fullpel_mv { row: 0, col: 0 },
            mv_cost_type: 0,
            mvjcost: 0 as *const i32,
            mvcost: [0 as *const i32; 2],
            error_per_bit: 0,
            sad_per_bit: 0,
        },
        var_params: SUBPEL_SEARCH_VAR_PARAMS {
            vfp: 0 as *const aom_variance_fn_ptr_t,
            subpel_search_type: 0,
            ms_buffers: MSBuffers {
                ref_0: 0 as *const buf_2d,
                src: 0 as *const buf_2d,
                second_pred: 0 as *const u8,
                mask: 0 as *const u8,
                mask_stride: 0,
                inv_mask: 0,
                wsrc: 0 as *const i32,
                obmc_mask: 0 as *const i32,
            },
            w: 0,
            h: 0,
        },
    };
    av1_make_default_subpel_ms_params(
        &raw mut ms_params,
        cpi,
        x,
        bsize,
        &raw mut center_mv,
        cost_list.as_mut_ptr(),
    );
    ms_params.forced_stop = (*tpl_sf).subpel_force_stop;
    ms_params.var_params.subpel_search_type = USE_2_TAPS as i32 as SUBPEL_SEARCH_TYPE;
    ms_params.mv_cost_params.mv_cost_type = MV_COST_NONE as i32 as MV_COST_TYPE;
    best_mv_stats.err_cost = 0;
    let subpel_start_mv: MV = get_mv_from_fullmv(&raw mut (*best_mv).as_fullmv);
    if cfg!(debug_assertions) as i32 != 0
        && av1_is_subpelmv_in_range(&raw mut ms_params.mv_limits, subpel_start_mv) == 0
    {
        crate::platform::ferrisma_assert_fail(
            b"av1_is_subpelmv_in_range(&ms_params.mv_limits, subpel_start_mv)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8 as *const core::ffi::c_char,
            341 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"motion_estimation\0"))
                .as_ptr(),
        );
    } else {
    };
    bestsme = ((*cpi).mv_search_params.find_fractional_mv_step).expect("non-null function pointer")(
        xd,
        cm,
        &raw mut ms_params,
        subpel_start_mv,
        &raw mut best_mv_stats,
        &raw mut (*best_mv).as_mv,
        &raw mut distortion,
        &raw mut sse,
        0 as *mut int_mv,
    ) as u32;
    return bestsme;
}
unsafe extern "C-unwind" fn compare_sad(
    a: *const core::ffi::c_void,
    b: *const core::ffi::c_void,
) -> i32 {
    let diff: i32 = (*(a as *mut center_mv_t)).sad - (*(b as *mut center_mv_t)).sad;
    if diff < 0 {
        return -1;
    } else if diff > 0 {
        return 1;
    }
    return 0;
}
unsafe extern "C-unwind" fn is_alike_mv(
    candidate_mv: int_mv,
    center_mvs: *mut center_mv_t,
    center_mvs_count: i32,
    skip_alike_starting_mv: i32,
) -> i32 {
    let mv_diff_thr: [i32; 3] = [1, 8 << 3, 16 << 3];
    let thr: i32 = mv_diff_thr[skip_alike_starting_mv as usize];
    let mut i: i32 = 0;
    i = 0;
    while i < center_mvs_count {
        if abs((*center_mvs.offset(i as isize)).mv.as_mv.col as i32 - candidate_mv.as_mv.col as i32)
            < thr
            && abs((*center_mvs.offset(i as isize)).mv.as_mv.row as i32
                - candidate_mv.as_mv.row as i32)
                < thr
        {
            return 1;
        }
        i += 1;
    }
    return 0;
}
unsafe extern "C-unwind" fn get_rate_distortion(
    rate_cost: *mut i32,
    recon_error: *mut i64,
    pred_error: *mut i64,
    src_diff: *mut i16,
    coeff: *mut tran_low_t,
    qcoeff: *mut tran_low_t,
    dqcoeff: *mut tran_low_t,
    cm: *mut AV1_COMMON,
    x: *mut MACROBLOCK,
    ref_frame_ptr: *mut *const YV12_BUFFER_CONFIG,
    rec_buffer_pool: *mut *mut u8,
    rec_stride_pool: *const i32,
    tx_size: TX_SIZE,
    best_mode: PREDICTION_MODE,
    mi_row: i32,
    mi_col: i32,
    use_y_only_rate_distortion: i32,
    do_recon: i32,
    tpl_txfm_stats: *mut TplTxfmStats,
) {
    let seq_params: *const SequenceHeader = (*cm).seq_params;
    *rate_cost = 0;
    *recon_error = 1 as i64;
    *pred_error = 1 as i64;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let is_compound: i32 = (best_mode as i32 == NEW_NEWMV as i32) as i32;
    let num_planes: i32 = if use_y_only_rate_distortion != 0 {
        1
    } else {
        MAX_MB_PLANE
    };
    let src_buffer_pool: [*mut u8; 3] = [
        (*(*xd).cur_buf).c2rust_unnamed_4.c2rust_unnamed.y_buffer,
        (*(*xd).cur_buf).c2rust_unnamed_4.c2rust_unnamed.u_buffer,
        (*(*xd).cur_buf).c2rust_unnamed_4.c2rust_unnamed.v_buffer,
    ];
    let src_stride_pool: [i32; 3] = [
        (*(*xd).cur_buf).c2rust_unnamed_3.c2rust_unnamed.y_stride,
        (*(*xd).cur_buf).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
        (*(*xd).cur_buf).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
    ];
    let kernel: int_interpfilters =
        av1_broadcast_interp_filter(EIGHTTAP_REGULAR) as int_interpfilters;
    let mut plane: i32 = 0;
    while plane < num_planes {
        let pd: *mut macroblockd_plane =
            &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
        let bsize_plane: BLOCK_SIZE = av1_ss_size_lookup
            [txsize_to_bsize[tx_size as usize] as usize][(*pd).subsampling_x as usize]
            [(*pd).subsampling_y as usize];
        let dst_buffer_stride: i32 = *rec_stride_pool.offset(plane as isize);
        let dst_mb_offset: i32 = (mi_row * MI_SIZE * dst_buffer_stride >> (*pd).subsampling_y)
            + (mi_col * MI_SIZE >> (*pd).subsampling_x);
        let dst_buffer: *mut u8 =
            (*rec_buffer_pool.offset(plane as isize)).offset(dst_mb_offset as isize);
        let mut ref_0: i32 = 0;
        while ref_0 < 1 + is_compound {
            if is_inter_mode(best_mode) == 0 {
                av1_predict_intra_block(
                    xd,
                    (*seq_params).sb_size,
                    (*seq_params).enable_intra_edge_filter as i32,
                    block_size_wide[bsize_plane as usize] as i32,
                    block_size_high[bsize_plane as usize] as i32,
                    max_txsize_rect_lookup[bsize_plane as usize],
                    best_mode,
                    0,
                    0,
                    FILTER_INTRA_MODES as i32 as FILTER_INTRA_MODE,
                    dst_buffer,
                    dst_buffer_stride,
                    dst_buffer,
                    dst_buffer_stride,
                    0,
                    0,
                    plane,
                );
            } else {
                let mut best_mv: int_mv = (**((*xd).mi).offset(0)).mv[ref_0 as usize];
                let ref_buffer_pool: [*mut u8; 3] = [
                    (**ref_frame_ptr.offset(ref_0 as isize))
                        .c2rust_unnamed_4
                        .c2rust_unnamed
                        .y_buffer,
                    (**ref_frame_ptr.offset(ref_0 as isize))
                        .c2rust_unnamed_4
                        .c2rust_unnamed
                        .u_buffer,
                    (**ref_frame_ptr.offset(ref_0 as isize))
                        .c2rust_unnamed_4
                        .c2rust_unnamed
                        .v_buffer,
                ];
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
                let mut ref_buf: buf_2d = {
                    let init = buf_2d {
                        buf: 0 as *mut u8,
                        buf0: ref_buffer_pool[plane as usize],
                        width: if plane != 0 {
                            (**ref_frame_ptr.offset(ref_0 as isize))
                                .c2rust_unnamed
                                .c2rust_unnamed
                                .uv_width
                        } else {
                            (**ref_frame_ptr.offset(ref_0 as isize))
                                .c2rust_unnamed
                                .c2rust_unnamed
                                .y_width
                        },
                        height: if plane != 0 {
                            (**ref_frame_ptr.offset(ref_0 as isize))
                                .c2rust_unnamed_0
                                .c2rust_unnamed
                                .uv_height
                        } else {
                            (**ref_frame_ptr.offset(ref_0 as isize))
                                .c2rust_unnamed_0
                                .c2rust_unnamed
                                .y_height
                        },
                        stride: if plane != 0 {
                            (**ref_frame_ptr.offset(ref_0 as isize))
                                .c2rust_unnamed_3
                                .c2rust_unnamed
                                .uv_stride
                        } else {
                            (**ref_frame_ptr.offset(ref_0 as isize))
                                .c2rust_unnamed_3
                                .c2rust_unnamed
                                .y_stride
                        },
                    };
                    init
                };
                av1_init_inter_params(
                    &raw mut inter_pred_params,
                    block_size_wide[bsize_plane as usize] as i32,
                    block_size_high[bsize_plane as usize] as i32,
                    mi_row * MI_SIZE >> (*pd).subsampling_y,
                    mi_col * MI_SIZE >> (*pd).subsampling_x,
                    (*pd).subsampling_x,
                    (*pd).subsampling_y,
                    (*xd).bd,
                    is_cur_buf_hbd(xd),
                    0,
                    (*xd).block_ref_scale_factors[0],
                    &raw mut ref_buf,
                    kernel,
                );
                if is_compound != 0 {
                    av1_init_comp_mode(&raw mut inter_pred_params);
                }
                inter_pred_params.conv_params = get_conv_params_no_round(
                    ref_0,
                    plane,
                    (*xd).tmp_conv_dst,
                    MAX_SB_SIZE,
                    is_compound,
                    (*xd).bd,
                );
                av1_enc_build_one_inter_predictor(
                    dst_buffer,
                    dst_buffer_stride,
                    &raw mut best_mv.as_mv,
                    &raw mut inter_pred_params,
                );
            }
            ref_0 += 1;
        }
        let src_stride: i32 = src_stride_pool[plane as usize];
        let src_mb_offset: i32 = (mi_row * MI_SIZE * src_stride >> (*pd).subsampling_y)
            + (mi_col * MI_SIZE >> (*pd).subsampling_x);
        let mut this_rate: i32 = 1;
        let mut this_recon_error: i64 = 1 as i64;
        let mut sse: i64 = 0;
        txfm_quant_rdcost(
            x,
            src_diff,
            block_size_wide[bsize_plane as usize] as i32,
            (src_buffer_pool[plane as usize]).offset(src_mb_offset as isize),
            src_stride,
            dst_buffer,
            dst_buffer_stride,
            coeff,
            qcoeff,
            dqcoeff,
            block_size_wide[bsize_plane as usize] as i32,
            block_size_high[bsize_plane as usize] as i32,
            max_txsize_rect_lookup[bsize_plane as usize],
            do_recon,
            &raw mut this_rate,
            &raw mut this_recon_error,
            &raw mut sse,
        );
        *recon_error += this_recon_error;
        *pred_error += sse;
        *rate_cost += this_rate;
        plane += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn get_inter_cost(
    cpi: *const AV1_COMP,
    xd: *mut MACROBLOCKD,
    src_mb_buffer: *const u8,
    src_stride: i32,
    tpl_tmp_buffers: *mut TplBuffers,
    bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    mi_row: i32,
    mi_col: i32,
    rf_idx: i32,
    rfidx_mv: *mut MV,
    use_pred_sad: i32,
) -> i32 {
    let bd_info: BitDepthInfo = get_bit_depth_info(xd) as BitDepthInfo;
    let tpl_data: *mut TplParams = &raw mut (*(*cpi).ppi).tpl_data;
    let ref_frame_ptr: *const YV12_BUFFER_CONFIG = (*tpl_data).src_ref_frame[rf_idx as usize];
    let src_diff: *mut i16 = (*tpl_tmp_buffers).src_diff;
    let coeff: *mut tran_low_t = (*tpl_tmp_buffers).coeff;
    let bw: i32 = 4 << mi_size_wide_log2[bsize as usize] as i32;
    let bh: i32 = 4 << mi_size_high_log2[bsize as usize] as i32;
    let mut inter_cost: i32 = 0;
    if (*cpi).sf.tpl_sf.subpel_force_stop as i32 != FULL_PEL as i32 {
        let kernel: int_interpfilters =
            av1_broadcast_interp_filter(EIGHTTAP_REGULAR) as int_interpfilters;
        let predictor8: *mut u8 = (*tpl_tmp_buffers).predictor8;
        let predictor: *mut u8 = if is_cur_buf_hbd(xd) != 0 {
            (predictor8 as usize >> 1) as *mut u8
        } else {
            predictor8
        };
        let mut ref_buf: buf_2d = {
            let init = buf_2d {
                buf: 0 as *mut u8,
                buf0: (*ref_frame_ptr).c2rust_unnamed_4.c2rust_unnamed.y_buffer,
                width: (*ref_frame_ptr).c2rust_unnamed.c2rust_unnamed.y_width,
                height: (*ref_frame_ptr).c2rust_unnamed_0.c2rust_unnamed.y_height,
                stride: (*ref_frame_ptr).c2rust_unnamed_3.c2rust_unnamed.y_stride,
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
            mi_row * MI_SIZE,
            mi_col * MI_SIZE,
            0,
            0,
            (*xd).bd,
            is_cur_buf_hbd(xd),
            0,
            &raw mut (*tpl_data).sf,
            &raw mut ref_buf,
            kernel,
        );
        inter_pred_params.conv_params = get_conv_params(0, 0, (*xd).bd);
        av1_enc_build_one_inter_predictor(predictor, bw, rfidx_mv, &raw mut inter_pred_params);
        if use_pred_sad != 0 {
            inter_cost = ((*(*cpi).ppi).fn_ptr[bsize as usize].sdf)
                .expect("non-null function pointer")(
                src_mb_buffer, src_stride, predictor, bw
            ) as i32 as i32;
        } else {
            inter_cost = tpl_get_satd_cost(
                bd_info,
                src_diff,
                bw,
                src_mb_buffer,
                src_stride,
                predictor,
                bw,
                coeff,
                bw,
                bh,
                tx_size,
            );
        }
    } else {
        let ref_mb_offset: i32 =
            mi_row * MI_SIZE * (*ref_frame_ptr).c2rust_unnamed_3.c2rust_unnamed.y_stride
                + mi_col * MI_SIZE;
        let ref_mb: *mut u8 = ((*ref_frame_ptr).c2rust_unnamed_4.c2rust_unnamed.y_buffer)
            .offset(ref_mb_offset as isize);
        let ref_stride: i32 = (*ref_frame_ptr).c2rust_unnamed_3.c2rust_unnamed.y_stride;
        let fullmv: FULLPEL_MV = get_fullmv_from_mv(rfidx_mv) as FULLPEL_MV;
        if use_pred_sad != 0 {
            inter_cost = ((*(*cpi).ppi).fn_ptr[bsize as usize].sdf)
                .expect("non-null function pointer")(
                src_mb_buffer,
                src_stride,
                &raw mut *ref_mb
                    .offset((fullmv.row as i32 * ref_stride + fullmv.col as i32) as isize),
                ref_stride,
            ) as i32 as i32;
        } else {
            inter_cost = tpl_get_satd_cost(
                bd_info,
                src_diff,
                bw,
                src_mb_buffer,
                src_stride,
                &raw mut *ref_mb
                    .offset((fullmv.row as i32 * ref_stride + fullmv.col as i32) as isize),
                ref_stride,
                coeff,
                bw,
                bh,
                tx_size,
            );
        }
    }
    return inter_cost;
}
#[inline]
unsafe extern "C-unwind" fn mode_estimation(
    cpi: *mut AV1_COMP,
    tpl_txfm_stats: *mut TplTxfmStats,
    tpl_tmp_buffers: *mut TplBuffers,
    x: *mut MACROBLOCK,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    tpl_stats: *mut TplDepStats,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let gf_group: *const GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    let tpl_sf: *mut TPL_SPEED_FEATURES = &raw mut (*cpi).sf.tpl_sf;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let bd_info: BitDepthInfo = get_bit_depth_info(xd) as BitDepthInfo;
    let tpl_data: *mut TplParams = &raw mut (*(*cpi).ppi).tpl_data;
    let tpl_frame: *mut TplDepFrame = &raw mut *((*tpl_data).tpl_frame)
        .offset((*tpl_data).frame_idx as isize)
        as *mut TplDepFrame;
    let block_mis_log2: u8 = (*tpl_data).tpl_stats_block_mis_log2;
    let bw: i32 = 4 << mi_size_wide_log2[bsize as usize] as i32;
    let bh: i32 = 4 << mi_size_high_log2[bsize as usize] as i32;
    let mut best_intra_cost: i32 = i32::MAX as i32;
    let mut intra_cost: i32 = 0;
    let mut best_mode: PREDICTION_MODE = DC_PRED as i32 as PREDICTION_MODE;
    let mb_y_offset: i32 =
        mi_row * MI_SIZE * (*(*xd).cur_buf).c2rust_unnamed_3.c2rust_unnamed.y_stride
            + mi_col * MI_SIZE;
    let src_mb_buffer: *mut u8 =
        ((*(*xd).cur_buf).c2rust_unnamed_4.c2rust_unnamed.y_buffer).offset(mb_y_offset as isize);
    let src_stride: i32 = (*(*xd).cur_buf).c2rust_unnamed_3.c2rust_unnamed.y_stride;
    let src_width: i32 = (*(*xd).cur_buf).c2rust_unnamed.c2rust_unnamed.y_width;
    let dst_mb_offset: i32 = mi_row
        * MI_SIZE
        * (*(*tpl_frame).rec_picture)
            .c2rust_unnamed_3
            .c2rust_unnamed
            .y_stride
        + mi_col * MI_SIZE;
    let dst_buffer: *mut u8 = ((*(*tpl_frame).rec_picture)
        .c2rust_unnamed_4
        .c2rust_unnamed
        .y_buffer)
        .offset(dst_mb_offset as isize);
    let dst_buffer_stride: i32 = (*(*tpl_frame).rec_picture)
        .c2rust_unnamed_3
        .c2rust_unnamed
        .y_stride;
    let use_y_only_rate_distortion: i32 = (*tpl_sf).use_y_only_rate_distortion;
    let mut rec_buffer_pool: [*mut u8; 3] = [
        (*(*tpl_frame).rec_picture)
            .c2rust_unnamed_4
            .c2rust_unnamed
            .y_buffer,
        (*(*tpl_frame).rec_picture)
            .c2rust_unnamed_4
            .c2rust_unnamed
            .u_buffer,
        (*(*tpl_frame).rec_picture)
            .c2rust_unnamed_4
            .c2rust_unnamed
            .v_buffer,
    ];
    let rec_stride_pool: [i32; 3] = [
        (*(*tpl_frame).rec_picture)
            .c2rust_unnamed_3
            .c2rust_unnamed
            .y_stride,
        (*(*tpl_frame).rec_picture)
            .c2rust_unnamed_3
            .c2rust_unnamed
            .uv_stride,
        (*(*tpl_frame).rec_picture)
            .c2rust_unnamed_3
            .c2rust_unnamed
            .uv_stride,
    ];
    let mut plane: i32 = 1;
    while plane < MAX_MB_PLANE {
        let pd: *mut macroblockd_plane =
            &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
        (*pd).subsampling_x = (*(*xd).cur_buf).subsampling_x;
        (*pd).subsampling_y = (*(*xd).cur_buf).subsampling_y;
        plane += 1;
    }
    let predictor8: *mut u8 = (*tpl_tmp_buffers).predictor8;
    let src_diff: *mut i16 = (*tpl_tmp_buffers).src_diff;
    let coeff: *mut tran_low_t = (*tpl_tmp_buffers).coeff;
    let qcoeff: *mut tran_low_t = (*tpl_tmp_buffers).qcoeff;
    let dqcoeff: *mut tran_low_t = (*tpl_tmp_buffers).dqcoeff;
    let predictor: *mut u8 = if is_cur_buf_hbd(xd) != 0 {
        (predictor8 as usize >> 1) as *mut u8
    } else {
        predictor8
    };
    let mut recon_error: i64 = 1 as i64;
    let mut pred_error: i64 = 1 as i64;
    memset(
        tpl_stats as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<TplDepStats>() as usize,
    );
    (*tpl_stats).ref_frame_index[0] = -1 as i8;
    (*tpl_stats).ref_frame_index[1] = -1 as i8;
    let mi_width: i32 = mi_size_wide[bsize as usize] as i32;
    let mi_height: i32 = mi_size_high[bsize as usize] as i32;
    set_mode_info_offsets(
        &raw mut (*cpi).common.mi_params,
        &raw mut (*cpi).mbmi_ext_info,
        x,
        xd,
        mi_row,
        mi_col,
    );
    set_mi_row_col(
        xd,
        &raw mut (*xd).tile,
        mi_row,
        mi_height,
        mi_col,
        mi_width,
        (*cm).mi_params.mi_rows,
        (*cm).mi_params.mi_cols,
    );
    set_plane_n4(
        xd,
        mi_size_wide[bsize as usize] as i32,
        mi_size_high[bsize as usize] as i32,
        av1_num_planes(cm),
    );
    (**((*xd).mi).offset(0)).bsize = bsize;
    (**((*xd).mi).offset(0)).motion_mode = SIMPLE_TRANSLATION as i32 as MOTION_MODE;
    (**((*xd).mi).offset(0)).ref_frame[0] = INTRA_FRAME as i32 as MV_REFERENCE_FRAME;
    if (*xd).left_available as i32 != 0
        && mi_row + tx_size_high_unit[tx_size as usize] < (*xd).tile.mi_row_end
    {
        if is_cur_buf_hbd(xd) != 0 {
            let dst: *mut u16 = ((dst_buffer as usize) << 1) as *mut u16;
            let mut i: i32 = 0;
            while i < bw {
                *dst.offset(((bw + i) * dst_buffer_stride - 1) as isize) =
                    *dst.offset(((bw - 1) * dst_buffer_stride - 1) as isize);
                i += 1;
            }
        } else {
            let mut i_0: i32 = 0;
            while i_0 < bw {
                *dst_buffer.offset(((bw + i_0) * dst_buffer_stride - 1) as isize) =
                    *dst_buffer.offset(((bw - 1) * dst_buffer_stride - 1) as isize);
                i_0 += 1;
            }
        }
    }
    let last_intra_mode: PREDICTION_MODE = (if (*tpl_sf).prune_intra_modes != 0 {
        D45_PRED as i32
    } else {
        INTRA_MODE_END as i32
    }) as PREDICTION_MODE;
    let seq_params: *const SequenceHeader = (*cm).seq_params;
    let mut mode: PREDICTION_MODE = INTRA_MODE_START as i32 as PREDICTION_MODE;
    while (mode as i32) < last_intra_mode as i32 {
        av1_predict_intra_block(
            xd,
            (*seq_params).sb_size,
            (*seq_params).enable_intra_edge_filter as i32,
            block_size_wide[bsize as usize] as i32,
            block_size_high[bsize as usize] as i32,
            tx_size,
            mode,
            0,
            0,
            FILTER_INTRA_MODES as i32 as FILTER_INTRA_MODE,
            dst_buffer,
            dst_buffer_stride,
            predictor,
            bw,
            0,
            0,
            0,
        );
        if (*tpl_frame).use_pred_sad != 0 {
            intra_cost = ((*(*cpi).ppi).fn_ptr[bsize as usize].sdf)
                .expect("non-null function pointer")(
                src_mb_buffer, src_stride, predictor, bw
            ) as i32;
        } else {
            intra_cost = tpl_get_satd_cost(
                bd_info,
                src_diff,
                bw,
                src_mb_buffer,
                src_stride,
                predictor,
                bw,
                coeff,
                bw,
                bh,
                tx_size,
            );
        }
        if intra_cost < best_intra_cost {
            best_intra_cost = intra_cost;
            best_mode = mode;
        }
        mode = mode.wrapping_add(1);
    }
    if (*tpl_frame).use_pred_sad != 0 {
        av1_predict_intra_block(
            xd,
            (*seq_params).sb_size,
            (*seq_params).enable_intra_edge_filter as i32,
            block_size_wide[bsize as usize] as i32,
            block_size_high[bsize as usize] as i32,
            tx_size,
            best_mode,
            0,
            0,
            FILTER_INTRA_MODES as i32 as FILTER_INTRA_MODE,
            dst_buffer,
            dst_buffer_stride,
            predictor,
            bw,
            0,
            0,
            0,
        );
        best_intra_cost = tpl_get_satd_cost(
            bd_info,
            src_diff,
            bw,
            src_mb_buffer,
            src_stride,
            predictor,
            bw,
            coeff,
            bw,
            bh,
            tx_size,
        );
    }
    let mut rate_cost: i32 = 1;
    if (*cpi).use_ducky_encode != 0 {
        get_rate_distortion(
            &raw mut rate_cost,
            &raw mut recon_error,
            &raw mut pred_error,
            src_diff,
            coeff,
            qcoeff,
            dqcoeff,
            cm,
            x,
            0 as *mut *const YV12_BUFFER_CONFIG,
            rec_buffer_pool.as_mut_ptr(),
            rec_stride_pool.as_ptr(),
            tx_size,
            best_mode,
            mi_row,
            mi_col,
            use_y_only_rate_distortion,
            1,
            0 as *mut TplTxfmStats,
        );
        (*tpl_stats).intra_dist = recon_error << TPL_DEP_COST_SCALE_LOG2;
        (*tpl_stats).intra_sse = pred_error << TPL_DEP_COST_SCALE_LOG2;
        (*tpl_stats).intra_rate = rate_cost as i32;
    }
    (**((*xd).mi).offset(0)).ref_frame[0] = INTRA_FRAME as i32 as MV_REFERENCE_FRAME;
    (**((*xd).mi).offset(0)).ref_frame[1] = NONE_FRAME as i32 as MV_REFERENCE_FRAME;
    let fresh8 = &raw mut **((*xd).mi).offset(0);
    (*fresh8).set_compound_idx(1 as u8 as u8);
    let mut best_rf_idx: i32 = -1;
    let mut best_mv: [int_mv; 2] = [int_mv { as_int: 0 }; 2];
    let mut inter_cost: i32 = 0;
    let mut best_inter_cost: i32 = i32::MAX as i32;
    let mut rf_idx: i32 = 0;
    let mut single_mv: [int_mv; 7] = [int_mv { as_int: 0 }; 7];
    best_mv[0].as_int = INVALID_MV as u32;
    best_mv[1].as_int = INVALID_MV as u32;
    rf_idx = 0;
    while rf_idx < INTER_REFS_PER_FRAME as i32 {
        single_mv[rf_idx as usize].as_int = INVALID_MV as u32;
        if ((*tpl_data).ref_frame[rf_idx as usize]).is_null()
            || ((*tpl_data).src_ref_frame[rf_idx as usize]).is_null()
        {
            (*tpl_stats).mv[rf_idx as usize].as_int = INVALID_MV as u32;
        } else {
            let ref_frame_ptr: *const YV12_BUFFER_CONFIG =
                (*tpl_data).src_ref_frame[rf_idx as usize];
            let ref_mb_offset: i32 =
                mi_row * MI_SIZE * (*ref_frame_ptr).c2rust_unnamed_3.c2rust_unnamed.y_stride
                    + mi_col * MI_SIZE;
            let ref_mb: *mut u8 = ((*ref_frame_ptr).c2rust_unnamed_4.c2rust_unnamed.y_buffer)
                .offset(ref_mb_offset as isize);
            let ref_stride: i32 = (*ref_frame_ptr).c2rust_unnamed_3.c2rust_unnamed.y_stride;
            let ref_width: i32 = (*ref_frame_ptr).c2rust_unnamed.c2rust_unnamed.y_width;
            let mut best_rfidx_mv: int_mv = int_mv { as_int: 0 as u32 };
            let mut bestsme: u32 = u32::MAX as u32;
            let mut center_mvs: [center_mv_t; 4] = [
                {
                    let init = center_mv_t {
                        mv: int_mv { as_int: 0 as u32 },
                        sad: i32::MAX,
                    };
                    init
                },
                {
                    let init = center_mv_t {
                        mv: int_mv { as_int: 0 as u32 },
                        sad: i32::MAX,
                    };
                    init
                },
                {
                    let init = center_mv_t {
                        mv: int_mv { as_int: 0 as u32 },
                        sad: i32::MAX,
                    };
                    init
                },
                {
                    let init = center_mv_t {
                        mv: int_mv { as_int: 0 as u32 },
                        sad: i32::MAX,
                    };
                    init
                },
            ];
            let mut refmv_count: i32 = 1;
            let mut idx: i32 = 0;
            if (*xd).up_available {
                let ref_tpl_stats: *mut TplDepStats =
                    &raw mut *((*tpl_frame).tpl_stats_ptr).offset((av1_tpl_ptr_pos
                        as unsafe extern "C-unwind" fn(i32, i32, i32, u8) -> i32)(
                        mi_row - mi_height,
                        mi_col,
                        (*tpl_frame).stride,
                        block_mis_log2,
                    ) as isize) as *mut TplDepStats;
                if is_alike_mv(
                    (*ref_tpl_stats).mv[rf_idx as usize],
                    center_mvs.as_mut_ptr(),
                    refmv_count,
                    (*tpl_sf).skip_alike_starting_mv,
                ) == 0
                {
                    center_mvs[refmv_count as usize].mv.as_int =
                        (*ref_tpl_stats).mv[rf_idx as usize].as_int;
                    refmv_count += 1;
                }
            }
            if (*xd).left_available {
                let ref_tpl_stats_0: *mut TplDepStats =
                    &raw mut *((*tpl_frame).tpl_stats_ptr).offset((av1_tpl_ptr_pos
                        as unsafe extern "C-unwind" fn(i32, i32, i32, u8) -> i32)(
                        mi_row,
                        mi_col - mi_width,
                        (*tpl_frame).stride,
                        block_mis_log2,
                    ) as isize) as *mut TplDepStats;
                if is_alike_mv(
                    (*ref_tpl_stats_0).mv[rf_idx as usize],
                    center_mvs.as_mut_ptr(),
                    refmv_count,
                    (*tpl_sf).skip_alike_starting_mv,
                ) == 0
                {
                    center_mvs[refmv_count as usize].mv.as_int =
                        (*ref_tpl_stats_0).mv[rf_idx as usize].as_int;
                    refmv_count += 1;
                }
            }
            if (*xd).up_available as i32 != 0 && mi_col + mi_width < (*xd).tile.mi_col_end {
                let ref_tpl_stats_1: *mut TplDepStats =
                    &raw mut *((*tpl_frame).tpl_stats_ptr).offset((av1_tpl_ptr_pos
                        as unsafe extern "C-unwind" fn(i32, i32, i32, u8) -> i32)(
                        mi_row - mi_height,
                        mi_col + mi_width,
                        (*tpl_frame).stride,
                        block_mis_log2,
                    ) as isize) as *mut TplDepStats;
                if is_alike_mv(
                    (*ref_tpl_stats_1).mv[rf_idx as usize],
                    center_mvs.as_mut_ptr(),
                    refmv_count,
                    (*tpl_sf).skip_alike_starting_mv,
                ) == 0
                {
                    center_mvs[refmv_count as usize].mv.as_int =
                        (*ref_tpl_stats_1).mv[rf_idx as usize].as_int;
                    refmv_count += 1;
                }
            }
            if (*tpl_sf).prune_starting_mv != 0 && refmv_count > 1 {
                idx = 0;
                while idx < refmv_count {
                    let mut mv: FULLPEL_MV = get_fullmv_from_mv(
                        &raw mut (*center_mvs.as_mut_ptr().offset(idx as isize)).mv.as_mv,
                    );
                    clamp_fullmv(&raw mut mv, &raw mut (*x).mv_limits);
                    center_mvs[idx as usize].sad = ((*(*cpi).ppi).fn_ptr[bsize as usize].sdf)
                        .expect("non-null function pointer")(
                        src_mb_buffer,
                        src_stride,
                        &raw mut *ref_mb
                            .offset((mv.row as i32 * ref_stride + mv.col as i32) as isize),
                        ref_stride,
                    ) as i32;
                    idx += 1;
                }
                qsort(
                    center_mvs.as_mut_ptr() as *mut core::ffi::c_void,
                    refmv_count as usize,
                    ::core::mem::size_of::<center_mv_t>() as usize,
                    Some(compare_sad),
                );
                refmv_count = if 4 - (*tpl_sf).prune_starting_mv < refmv_count {
                    4 - (*tpl_sf).prune_starting_mv
                } else {
                    refmv_count
                };
                if refmv_count > 1 {
                    let last_sad: i32 = center_mvs[(refmv_count - 1) as usize].sad;
                    let second_to_last_sad: i32 = center_mvs[(refmv_count - 2) as usize].sad;
                    if (last_sad - second_to_last_sad) * 5 > second_to_last_sad {
                        refmv_count -= 1;
                    }
                }
            }
            idx = 0;
            while idx < refmv_count {
                let mut this_mv: int_mv = int_mv { as_int: 0 };
                let thissme: u32 = motion_estimation(
                    cpi,
                    x,
                    src_mb_buffer,
                    ref_mb,
                    src_stride,
                    ref_stride,
                    src_width,
                    ref_width,
                    bsize,
                    center_mvs[idx as usize].mv.as_mv,
                    &raw mut this_mv,
                );
                if thissme < bestsme {
                    bestsme = thissme;
                    best_rfidx_mv = this_mv;
                }
                idx += 1;
            }
            (*tpl_stats).mv[rf_idx as usize].as_int = best_rfidx_mv.as_int;
            single_mv[rf_idx as usize] = best_rfidx_mv;
            inter_cost = get_inter_cost(
                cpi,
                xd,
                src_mb_buffer,
                src_stride,
                tpl_tmp_buffers,
                bsize,
                tx_size,
                mi_row,
                mi_col,
                rf_idx,
                &raw mut best_rfidx_mv.as_mv,
                (*tpl_frame).use_pred_sad,
            );
            (*tpl_stats).pred_error[rf_idx as usize] =
                (if 1 > inter_cost { 1 } else { inter_cost }) as i64;
            if inter_cost < best_inter_cost
                && ((*tpl_data).prev_gop_arf_disp_order < 0 as i64
                    || (*tpl_data).src_ref_frame[rf_idx as usize]
                        != (*tpl_data).ref_frame[rf_idx as usize])
            {
                best_rf_idx = rf_idx;
                best_inter_cost = inter_cost;
                best_mv[0].as_int = best_rfidx_mv.as_int;
            }
        }
        rf_idx += 1;
    }
    if best_inter_cost < i32::MAX as i32 && (*tpl_frame).use_pred_sad != 0 {
        if cfg!(debug_assertions) as i32 != 0 && !(best_rf_idx != -1) {
            crate::platform::ferrisma_assert_fail(
                b"best_rf_idx != -1\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8 as *const core::ffi::c_char,
                886 as u32,
                (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                    *b"mode_estimation\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        best_inter_cost = get_inter_cost(
            cpi,
            xd,
            src_mb_buffer,
            src_stride,
            tpl_tmp_buffers,
            bsize,
            tx_size,
            mi_row,
            mi_col,
            best_rf_idx,
            &raw mut (*best_mv.as_mut_ptr().offset(0)).as_mv,
            0,
        );
    }
    if best_rf_idx != -1 && best_inter_cost < best_intra_cost {
        best_mode = NEWMV as i32 as PREDICTION_MODE;
        (**((*xd).mi).offset(0)).ref_frame[0] =
            (best_rf_idx + LAST_FRAME as i32) as MV_REFERENCE_FRAME;
        (**((*xd).mi).offset(0)).mv[0].as_int = best_mv[0].as_int;
    }
    let comp_ref_frames: [[i32; 2]; 3] = [[0, 4], [0, 6], [3, 6]];
    let start_rf: i32 = 0;
    let mut end_rf: i32 = 3;
    if (*tpl_sf).allow_compound_pred == 0 {
        end_rf = 0;
    }
    (*xd).mi_row = mi_row;
    (*xd).mi_col = mi_col;
    let mut best_cmp_rf_idx: i32 = -1;
    let kernel: int_interpfilters =
        av1_broadcast_interp_filter(EIGHTTAP_REGULAR) as int_interpfilters;
    let mut cmp_rf_idx: i32 = start_rf;
    while cmp_rf_idx < end_rf {
        let rf_idx0: i32 = comp_ref_frames[cmp_rf_idx as usize][0];
        let rf_idx1: i32 = comp_ref_frames[cmp_rf_idx as usize][1];
        if !(((*tpl_data).ref_frame[rf_idx0 as usize]).is_null()
            || ((*tpl_data).src_ref_frame[rf_idx0 as usize]).is_null()
            || ((*tpl_data).ref_frame[rf_idx1 as usize]).is_null()
            || ((*tpl_data).src_ref_frame[rf_idx1 as usize]).is_null())
        {
            let ref_frame_ptr_0: [*const YV12_BUFFER_CONFIG; 2] = [
                (*tpl_data).src_ref_frame[rf_idx0 as usize],
                (*tpl_data).src_ref_frame[rf_idx1 as usize],
            ];
            (**((*xd).mi).offset(0)).ref_frame[0] =
                (rf_idx0 + LAST_FRAME as i32) as MV_REFERENCE_FRAME;
            (**((*xd).mi).offset(0)).ref_frame[1] =
                (rf_idx1 + LAST_FRAME as i32) as MV_REFERENCE_FRAME;
            (**((*xd).mi).offset(0)).mode = NEW_NEWMV as i32 as PREDICTION_MODE;
            let ref_frame_type: i8 =
                av1_ref_frame_type(((**((*xd).mi).offset(0)).ref_frame).as_mut_ptr()) as i8;
            let this_ref_mv_stack: *mut CANDIDATE_MV =
                ((*x).mbmi_ext.ref_mv_stack[ref_frame_type as usize]).as_mut_ptr();
            (*this_ref_mv_stack.offset((**((*xd).mi).offset(0)).ref_mv_idx() as isize)).this_mv =
                single_mv[rf_idx0 as usize];
            (*this_ref_mv_stack.offset((**((*xd).mi).offset(0)).ref_mv_idx() as isize)).comp_mv =
                single_mv[rf_idx1 as usize];
            let mut yv12_mb: [[buf_2d; 3]; 2] = [[buf_2d {
                buf: 0 as *mut u8,
                buf0: 0 as *mut u8,
                width: 0,
                height: 0,
                stride: 0,
            }; 3]; 2];
            let mut i_1: i32 = 0;
            while i_1 < 2 {
                av1_setup_pred_block(
                    xd,
                    (yv12_mb[i_1 as usize]).as_mut_ptr(),
                    ref_frame_ptr_0[i_1 as usize],
                    (*xd).block_ref_scale_factors[i_1 as usize],
                    (*xd).block_ref_scale_factors[i_1 as usize],
                    MAX_MB_PLANE,
                );
                let mut plane_0: i32 = 0;
                while plane_0 < MAX_MB_PLANE {
                    (*xd).plane[plane_0 as usize].pre[i_1 as usize] =
                        yv12_mb[i_1 as usize][plane_0 as usize];
                    plane_0 += 1;
                }
                i_1 += 1;
            }
            let mut tmp_mv: [int_mv; 2] =
                [single_mv[rf_idx0 as usize], single_mv[rf_idx1 as usize]];
            let mut rate_mv: i32 = 0;
            av1_joint_motion_search(
                cpi,
                x,
                bsize,
                tmp_mv.as_mut_ptr(),
                0 as *const u8,
                0,
                &raw mut rate_mv,
                ((*cpi).sf.mv_sf.disable_second_mv == 0) as i32,
                NUM_JOINT_ME_REFINE_ITER,
                1 != 0,
            );
            let mut ref_0: i32 = 0;
            while ref_0 < 2 {
                let mut ref_buf: buf_2d = {
                    let init = buf_2d {
                        buf: 0 as *mut u8,
                        buf0: (*ref_frame_ptr_0[ref_0 as usize])
                            .c2rust_unnamed_4
                            .c2rust_unnamed
                            .y_buffer,
                        width: (*ref_frame_ptr_0[ref_0 as usize])
                            .c2rust_unnamed
                            .c2rust_unnamed
                            .y_width,
                        height: (*ref_frame_ptr_0[ref_0 as usize])
                            .c2rust_unnamed_0
                            .c2rust_unnamed
                            .y_height,
                        stride: (*ref_frame_ptr_0[ref_0 as usize])
                            .c2rust_unnamed_3
                            .c2rust_unnamed
                            .y_stride,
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
                    mi_row * MI_SIZE,
                    mi_col * MI_SIZE,
                    0,
                    0,
                    (*xd).bd,
                    is_cur_buf_hbd(xd),
                    0,
                    &raw mut (*tpl_data).sf,
                    &raw mut ref_buf,
                    kernel,
                );
                av1_init_comp_mode(&raw mut inter_pred_params);
                inter_pred_params.conv_params = get_conv_params_no_round(
                    ref_0,
                    0,
                    (*xd).tmp_conv_dst,
                    MAX_SB_SIZE,
                    1,
                    (*xd).bd,
                );
                av1_enc_build_one_inter_predictor(
                    predictor,
                    bw,
                    &raw mut (*tmp_mv.as_mut_ptr().offset(ref_0 as isize)).as_mv,
                    &raw mut inter_pred_params,
                );
                ref_0 += 1;
            }
            inter_cost = tpl_get_satd_cost(
                bd_info,
                src_diff,
                bw,
                src_mb_buffer,
                src_stride,
                predictor,
                bw,
                coeff,
                bw,
                bh,
                tx_size,
            );
            if inter_cost < best_inter_cost
                && ((*tpl_data).prev_gop_arf_disp_order < 0 as i64
                    || (*tpl_data).src_ref_frame[rf_idx0 as usize]
                        != (*tpl_data).ref_frame[rf_idx0 as usize]
                        && (*tpl_data).src_ref_frame[rf_idx1 as usize]
                            != (*tpl_data).ref_frame[rf_idx1 as usize])
            {
                best_cmp_rf_idx = cmp_rf_idx;
                best_inter_cost = inter_cost;
                best_mv[0] = tmp_mv[0];
                best_mv[1] = tmp_mv[1];
            }
        }
        cmp_rf_idx += 1;
    }
    if best_cmp_rf_idx != -1 && best_inter_cost < best_intra_cost {
        best_mode = NEW_NEWMV as i32 as PREDICTION_MODE;
        let best_rf_idx0: i32 = comp_ref_frames[best_cmp_rf_idx as usize][0];
        let best_rf_idx1: i32 = comp_ref_frames[best_cmp_rf_idx as usize][1];
        (**((*xd).mi).offset(0)).ref_frame[0] =
            (best_rf_idx0 + LAST_FRAME as i32) as MV_REFERENCE_FRAME;
        (**((*xd).mi).offset(0)).ref_frame[1] =
            (best_rf_idx1 + LAST_FRAME as i32) as MV_REFERENCE_FRAME;
    }
    if best_inter_cost < i32::MAX as i32 && is_inter_mode(best_mode) != 0 {
        (**((*xd).mi).offset(0)).mv[0].as_int = best_mv[0].as_int;
        (**((*xd).mi).offset(0)).mv[1].as_int = best_mv[1].as_int;
        let mut ref_frame_ptr_1: [*const YV12_BUFFER_CONFIG; 2] = [
            if best_cmp_rf_idx >= 0 {
                (*tpl_data).src_ref_frame[comp_ref_frames[best_cmp_rf_idx as usize][0] as usize]
            } else {
                (*tpl_data).src_ref_frame[best_rf_idx as usize]
            },
            if best_cmp_rf_idx >= 0 {
                (*tpl_data).src_ref_frame[comp_ref_frames[best_cmp_rf_idx as usize][1] as usize]
            } else {
                0 as *const YV12_BUFFER_CONFIG
            },
        ];
        rate_cost = 1;
        get_rate_distortion(
            &raw mut rate_cost,
            &raw mut recon_error,
            &raw mut pred_error,
            src_diff,
            coeff,
            qcoeff,
            dqcoeff,
            cm,
            x,
            ref_frame_ptr_1.as_mut_ptr(),
            rec_buffer_pool.as_mut_ptr(),
            rec_stride_pool.as_ptr(),
            tx_size,
            best_mode,
            mi_row,
            mi_col,
            use_y_only_rate_distortion,
            0,
            0 as *mut TplTxfmStats,
        );
        (*tpl_stats).srcrf_rate = rate_cost as i32;
    }
    best_intra_cost = if best_intra_cost > 1 {
        best_intra_cost
    } else {
        1
    };
    best_inter_cost = if best_intra_cost < best_inter_cost {
        best_intra_cost
    } else {
        best_inter_cost
    };
    (*tpl_stats).inter_cost = best_inter_cost;
    (*tpl_stats).intra_cost = best_intra_cost;
    (*tpl_stats).srcrf_dist = recon_error << TPL_DEP_COST_SCALE_LOG2;
    (*tpl_stats).srcrf_sse = pred_error << TPL_DEP_COST_SCALE_LOG2;
    let mut ref_frame_ptr_2: [*const YV12_BUFFER_CONFIG; 2] = [0 as *const YV12_BUFFER_CONFIG; 2];
    if best_mode as i32 == NEW_NEWMV as i32 {
        ref_frame_ptr_2[0] =
            (*tpl_data).ref_frame[comp_ref_frames[best_cmp_rf_idx as usize][0] as usize];
        ref_frame_ptr_2[1] =
            (*tpl_data).src_ref_frame[comp_ref_frames[best_cmp_rf_idx as usize][1] as usize];
        get_rate_distortion(
            &raw mut rate_cost,
            &raw mut recon_error,
            &raw mut pred_error,
            src_diff,
            coeff,
            qcoeff,
            dqcoeff,
            cm,
            x,
            ref_frame_ptr_2.as_mut_ptr(),
            rec_buffer_pool.as_mut_ptr(),
            rec_stride_pool.as_ptr(),
            tx_size,
            best_mode,
            mi_row,
            mi_col,
            use_y_only_rate_distortion,
            0,
            0 as *mut TplTxfmStats,
        );
        (*tpl_stats).cmp_recrf_dist[0] = recon_error << TPL_DEP_COST_SCALE_LOG2;
        (*tpl_stats).cmp_recrf_rate[0] = rate_cost as i32;
        rate_cost = 0;
        ref_frame_ptr_2[0] =
            (*tpl_data).src_ref_frame[comp_ref_frames[best_cmp_rf_idx as usize][0] as usize];
        ref_frame_ptr_2[1] =
            (*tpl_data).ref_frame[comp_ref_frames[best_cmp_rf_idx as usize][1] as usize];
        get_rate_distortion(
            &raw mut rate_cost,
            &raw mut recon_error,
            &raw mut pred_error,
            src_diff,
            coeff,
            qcoeff,
            dqcoeff,
            cm,
            x,
            ref_frame_ptr_2.as_mut_ptr(),
            rec_buffer_pool.as_mut_ptr(),
            rec_stride_pool.as_ptr(),
            tx_size,
            best_mode,
            mi_row,
            mi_col,
            use_y_only_rate_distortion,
            0,
            0 as *mut TplTxfmStats,
        );
        (*tpl_stats).cmp_recrf_dist[1] = recon_error << TPL_DEP_COST_SCALE_LOG2;
        (*tpl_stats).cmp_recrf_rate[1] = rate_cost as i32;
    }
    rate_cost = 0;
    if best_mode as i32 == D203_PRED as i32
        && (*xd).left_available as i32 != 0
        && mi_row + tx_size_high_unit[tx_size as usize] < (*xd).tile.mi_row_end
    {
        let num_planes: i32 = if use_y_only_rate_distortion != 0 {
            1
        } else {
            av1_num_planes(cm) as i32
        };
        let mut plane_1: i32 = 1;
        while plane_1 < num_planes {
            let pd_0: *mut macroblockd_plane =
                &raw mut *((*xd).plane).as_mut_ptr().offset(plane_1 as isize)
                    as *mut macroblockd_plane;
            let dst_mb_offset_uv: i32 = (mi_row * MI_SIZE >> (*pd_0).subsampling_y)
                * rec_stride_pool[plane_1 as usize]
                + (mi_col * MI_SIZE >> (*pd_0).subsampling_x);
            let dst_uv_buffer: *mut u8 =
                (rec_buffer_pool[plane_1 as usize]).offset(dst_mb_offset_uv as isize);
            let dst_uv_buffer_stride: i32 = rec_stride_pool[plane_1 as usize];
            let bh_uv: i32 = bh >> (*pd_0).subsampling_y;
            if is_cur_buf_hbd(xd) != 0 {
                let dst_uv: *mut u16 = ((dst_uv_buffer as usize) << 1) as *mut u16;
                let mut i_2: i32 = 0;
                while i_2 < bh_uv {
                    *dst_uv.offset(((bh_uv + i_2) * dst_uv_buffer_stride - 1) as isize) =
                        *dst_uv.offset(((bh_uv - 1) * dst_uv_buffer_stride - 1) as isize);
                    i_2 += 1;
                }
            } else {
                let mut i_3: i32 = 0;
                while i_3 < bh_uv {
                    *dst_uv_buffer.offset(((bh_uv + i_3) * dst_uv_buffer_stride - 1) as isize) =
                        *dst_uv_buffer.offset(((bh_uv - 1) * dst_uv_buffer_stride - 1) as isize);
                    i_3 += 1;
                }
            }
            plane_1 += 1;
        }
    }
    ref_frame_ptr_2[0] = if best_mode as i32 == NEW_NEWMV as i32 {
        (*tpl_data).ref_frame[comp_ref_frames[best_cmp_rf_idx as usize][0] as usize]
    } else if best_rf_idx >= 0 {
        (*tpl_data).ref_frame[best_rf_idx as usize]
    } else {
        0 as *const YV12_BUFFER_CONFIG
    };
    ref_frame_ptr_2[1] = if best_mode as i32 == NEW_NEWMV as i32 {
        (*tpl_data).ref_frame[comp_ref_frames[best_cmp_rf_idx as usize][1] as usize]
    } else {
        0 as *const YV12_BUFFER_CONFIG
    };
    get_rate_distortion(
        &raw mut rate_cost,
        &raw mut recon_error,
        &raw mut pred_error,
        src_diff,
        coeff,
        qcoeff,
        dqcoeff,
        cm,
        x,
        ref_frame_ptr_2.as_mut_ptr(),
        rec_buffer_pool.as_mut_ptr(),
        rec_stride_pool.as_ptr(),
        tx_size,
        best_mode,
        mi_row,
        mi_col,
        use_y_only_rate_distortion,
        1,
        tpl_txfm_stats,
    );
    (*tpl_stats).recrf_dist = recon_error << TPL_DEP_COST_SCALE_LOG2;
    (*tpl_stats).recrf_sse = pred_error << TPL_DEP_COST_SCALE_LOG2;
    (*tpl_stats).recrf_rate = rate_cost as i32;
    if is_inter_mode(best_mode) == 0 {
        (*tpl_stats).srcrf_dist = recon_error << TPL_DEP_COST_SCALE_LOG2;
        (*tpl_stats).srcrf_rate = rate_cost as i32;
        (*tpl_stats).srcrf_sse = pred_error << TPL_DEP_COST_SCALE_LOG2;
    }
    (*tpl_stats).recrf_dist = if (*tpl_stats).srcrf_dist > (*tpl_stats).recrf_dist {
        (*tpl_stats).srcrf_dist
    } else {
        (*tpl_stats).recrf_dist
    };
    (*tpl_stats).recrf_rate = if (*tpl_stats).srcrf_rate > (*tpl_stats).recrf_rate {
        (*tpl_stats).srcrf_rate
    } else {
        (*tpl_stats).recrf_rate
    };
    if best_mode as i32 == NEWMV as i32 {
        (*tpl_stats).mv[best_rf_idx as usize] = best_mv[0];
        (*tpl_stats).ref_frame_index[0] = best_rf_idx as i8;
        (*tpl_stats).ref_frame_index[1] = NONE_FRAME as i32 as i8;
    } else if best_mode as i32 == NEW_NEWMV as i32 {
        (*tpl_stats).cmp_recrf_dist[0] = if (*tpl_stats).srcrf_dist > (*tpl_stats).cmp_recrf_dist[0]
        {
            (*tpl_stats).srcrf_dist
        } else {
            (*tpl_stats).cmp_recrf_dist[0]
        };
        (*tpl_stats).cmp_recrf_rate[0] = if (*tpl_stats).srcrf_rate > (*tpl_stats).cmp_recrf_rate[0]
        {
            (*tpl_stats).srcrf_rate
        } else {
            (*tpl_stats).cmp_recrf_rate[0]
        };
        (*tpl_stats).cmp_recrf_dist[0] = if (*tpl_stats).recrf_dist < (*tpl_stats).cmp_recrf_dist[0]
        {
            (*tpl_stats).recrf_dist
        } else {
            (*tpl_stats).cmp_recrf_dist[0]
        };
        (*tpl_stats).cmp_recrf_rate[0] = if (*tpl_stats).recrf_rate < (*tpl_stats).cmp_recrf_rate[0]
        {
            (*tpl_stats).recrf_rate
        } else {
            (*tpl_stats).cmp_recrf_rate[0]
        };
        (*tpl_stats).cmp_recrf_dist[1] = if (*tpl_stats).srcrf_dist > (*tpl_stats).cmp_recrf_dist[1]
        {
            (*tpl_stats).srcrf_dist
        } else {
            (*tpl_stats).cmp_recrf_dist[1]
        };
        (*tpl_stats).cmp_recrf_rate[1] = if (*tpl_stats).srcrf_rate > (*tpl_stats).cmp_recrf_rate[1]
        {
            (*tpl_stats).srcrf_rate
        } else {
            (*tpl_stats).cmp_recrf_rate[1]
        };
        (*tpl_stats).cmp_recrf_dist[1] = if (*tpl_stats).recrf_dist < (*tpl_stats).cmp_recrf_dist[1]
        {
            (*tpl_stats).recrf_dist
        } else {
            (*tpl_stats).cmp_recrf_dist[1]
        };
        (*tpl_stats).cmp_recrf_rate[1] = if (*tpl_stats).recrf_rate < (*tpl_stats).cmp_recrf_rate[1]
        {
            (*tpl_stats).recrf_rate
        } else {
            (*tpl_stats).cmp_recrf_rate[1]
        };
        (*tpl_stats).ref_frame_index[0] = comp_ref_frames[best_cmp_rf_idx as usize][0] as i8;
        (*tpl_stats).ref_frame_index[1] = comp_ref_frames[best_cmp_rf_idx as usize][1] as i8;
        (*tpl_stats).mv[(*tpl_stats).ref_frame_index[0] as usize] = best_mv[0];
        (*tpl_stats).mv[(*tpl_stats).ref_frame_index[1] as usize] = best_mv[1];
    }
    let mut idy: i32 = 0;
    while idy < mi_height {
        let mut idx_0: i32 = 0;
        while idx_0 < mi_width {
            if ((*xd).mb_to_right_edge >> 3 + MI_SIZE_LOG2) + mi_width > idx_0
                && ((*xd).mb_to_bottom_edge >> 3 + MI_SIZE_LOG2) + mi_height > idy
            {
                let fresh9 =
                    &raw mut *((*xd).mi).offset((idx_0 + idy * (*cm).mi_params.mi_stride) as isize);
                *fresh9 = *((*xd).mi).offset(0);
            }
            idx_0 += 1;
        }
        idy += 1;
    }
}
extern "C-unwind" fn round_floor(ref_pos: i32, bsize_pix: i32) -> i32 {
    let mut round: i32 = 0;
    if ref_pos < 0 {
        round = -(1 + (-ref_pos - 1) / bsize_pix);
    } else {
        round = ref_pos / bsize_pix;
    }
    return round;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_get_overlap_area")]
pub extern "C-unwind" fn av1_get_overlap_area(
    row_a: i32,
    col_a: i32,
    row_b: i32,
    col_b: i32,
    width: i32,
    height: i32,
) -> i32 {
    let min_row: i32 = if row_a > row_b { row_a } else { row_b };
    let max_row: i32 = if row_a + height < row_b + height {
        row_a + height
    } else {
        row_b + height
    };
    let min_col: i32 = if col_a > col_b { col_a } else { col_b };
    let max_col: i32 = if col_a + width < col_b + width {
        col_a + width
    } else {
        col_b + width
    };
    if min_row < max_row && min_col < max_col {
        return (max_row - min_row) * (max_col - min_col);
    }
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_tpl_ptr_pos")]
pub extern "C-unwind" fn av1_tpl_ptr_pos(
    mi_row: i32,
    mi_col: i32,
    stride: i32,
    right_shift: u8,
) -> i32 {
    return (mi_row >> right_shift as i32) * stride + (mi_col >> right_shift as i32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_delta_rate_cost")]
pub unsafe extern "C-unwind" fn av1_delta_rate_cost(
    delta_rate: i64,
    recrf_dist: i64,
    srcrf_dist: i64,
    pix_num: i32,
) -> i64 {
    let beta: f64 = srcrf_dist as f64 / recrf_dist as f64;
    let mut rate_cost: i64 = delta_rate;
    if srcrf_dist <= 128 as i64 {
        return rate_cost;
    }
    let dr: f64 =
        (delta_rate >> TPL_DEP_COST_SCALE_LOG2 + AV1_PROB_COST_SHIFT) as f64 / pix_num as f64;
    let log_den: f64 = log(beta) / log(2.0f64) + 2.0f64 * dr;
    if log_den > log(10.0f64) / log(2.0f64) {
        rate_cost = (log(1.0f64 / beta) * pix_num as f64 / log(2.0f64) / 2.0f64) as i64;
        rate_cost <<= TPL_DEP_COST_SCALE_LOG2 + AV1_PROB_COST_SHIFT;
        return rate_cost;
    }
    let num: f64 = pow(2.0f64, log_den);
    let den: f64 = num * beta + (1 as f64 - beta) * beta;
    rate_cost = (pix_num as f64 * log(num / den) / log(2.0f64) / 2.0f64) as i64;
    rate_cost <<= TPL_DEP_COST_SCALE_LOG2 + AV1_PROB_COST_SHIFT;
    return rate_cost;
}
#[inline]
unsafe extern "C-unwind" fn tpl_model_update_b(
    tpl_data: *mut TplParams,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    frame_idx: i32,
    ref_0: i32,
) {
    let tpl_frame_ptr: *mut TplDepFrame =
        &raw mut *((*tpl_data).tpl_frame).offset(frame_idx as isize) as *mut TplDepFrame;
    let tpl_ptr: *mut TplDepStats = (*tpl_frame_ptr).tpl_stats_ptr;
    let tpl_frame: *mut TplDepFrame = (*tpl_data).tpl_frame;
    let block_mis_log2: u8 = (*tpl_data).tpl_stats_block_mis_log2;
    let tpl_stats_ptr: *mut TplDepStats = &raw mut *tpl_ptr.offset((av1_tpl_ptr_pos
        as unsafe extern "C-unwind" fn(i32, i32, i32, u8) -> i32)(
        mi_row,
        mi_col,
        (*tpl_frame).stride,
        block_mis_log2,
    ) as isize) as *mut TplDepStats;
    let is_compound: i32 = ((*tpl_stats_ptr).ref_frame_index[1] as i32 >= 0) as i32;
    if ((*tpl_stats_ptr).ref_frame_index[ref_0 as usize] as i32) < 0 {
        return;
    }
    let ref_frame_index: i32 = (*tpl_stats_ptr).ref_frame_index[ref_0 as usize] as i32;
    let ref_tpl_frame: *mut TplDepFrame = &raw mut *tpl_frame.offset(
        *((*tpl_frame.offset(frame_idx as isize)).ref_map_index)
            .as_mut_ptr()
            .offset(ref_frame_index as isize) as isize,
    ) as *mut TplDepFrame;
    let ref_stats_ptr: *mut TplDepStats = (*ref_tpl_frame).tpl_stats_ptr;
    if (*tpl_frame.offset(frame_idx as isize)).ref_map_index[ref_frame_index as usize] < 0 {
        return;
    }
    let full_mv: FULLPEL_MV = get_fullmv_from_mv(
        &raw mut (*((*tpl_stats_ptr).mv)
            .as_mut_ptr()
            .offset(ref_frame_index as isize))
        .as_mv,
    ) as FULLPEL_MV;
    let ref_pos_row: i32 = mi_row * MI_SIZE + full_mv.row as i32;
    let ref_pos_col: i32 = mi_col * MI_SIZE + full_mv.col as i32;
    let bw: i32 = 4 << mi_size_wide_log2[bsize as usize] as i32;
    let bh: i32 = 4 << mi_size_high_log2[bsize as usize] as i32;
    let mi_height: i32 = mi_size_high[bsize as usize] as i32;
    let mi_width: i32 = mi_size_wide[bsize as usize] as i32;
    let pix_num: i32 = bw * bh;
    let grid_pos_row_base: i32 = round_floor(ref_pos_row, bh) * bh;
    let grid_pos_col_base: i32 = round_floor(ref_pos_col, bw) * bw;
    let mut block: i32 = 0;
    let srcrf_dist: i64 = if is_compound != 0 {
        (*tpl_stats_ptr).cmp_recrf_dist[(ref_0 == 0) as i32 as usize]
    } else {
        (*tpl_stats_ptr).srcrf_dist
    };
    let srcrf_rate: i64 = (if is_compound != 0 {
        (*tpl_stats_ptr).cmp_recrf_rate[(ref_0 == 0) as i32 as usize] << TPL_DEP_COST_SCALE_LOG2
    } else {
        (*tpl_stats_ptr).srcrf_rate << TPL_DEP_COST_SCALE_LOG2
    }) as i64;
    let cur_dep_dist: i64 = (*tpl_stats_ptr).recrf_dist - srcrf_dist;
    let mc_dep_dist: i64 = ((*tpl_stats_ptr).mc_dep_dist as f64
        * (((*tpl_stats_ptr).recrf_dist - srcrf_dist) as f64 / (*tpl_stats_ptr).recrf_dist as f64))
        as i64;
    let delta_rate: i64 =
        ((*tpl_stats_ptr).recrf_rate << TPL_DEP_COST_SCALE_LOG2) as i64 - srcrf_rate;
    let mc_dep_rate: i64 = av1_delta_rate_cost(
        (*tpl_stats_ptr).mc_dep_rate,
        (*tpl_stats_ptr).recrf_dist,
        srcrf_dist,
        pix_num,
    );
    block = 0;
    while block < 4 {
        let grid_pos_row: i32 = grid_pos_row_base + bh * (block >> 1);
        let grid_pos_col: i32 = grid_pos_col_base + bw * (block & 0x1);
        if grid_pos_row >= 0
            && grid_pos_row < (*ref_tpl_frame).mi_rows * MI_SIZE
            && grid_pos_col >= 0
            && grid_pos_col < (*ref_tpl_frame).mi_cols * MI_SIZE
        {
            let overlap_area: i32 =
                av1_get_overlap_area(grid_pos_row, grid_pos_col, ref_pos_row, ref_pos_col, bw, bh);
            let ref_mi_row: i32 = round_floor(grid_pos_row, bh) * mi_height;
            let ref_mi_col: i32 = round_floor(grid_pos_col, bw) * mi_width;
            if cfg!(debug_assertions) as i32 != 0 && !(1 << block_mis_log2 as i32 == mi_height) {
                crate::platform::ferrisma_assert_fail(
                    b"(1 << block_mis_log2) == mi_height\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1297 as u32,
                    (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                        *b"tpl_model_update_b\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if cfg!(debug_assertions) as i32 != 0 && !(1 << block_mis_log2 as i32 == mi_width) {
                crate::platform::ferrisma_assert_fail(
                    b"(1 << block_mis_log2) == mi_width\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1298 as u32,
                    (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                        *b"tpl_model_update_b\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            let des_stats: *mut TplDepStats = &raw mut *ref_stats_ptr.offset((av1_tpl_ptr_pos
                as unsafe extern "C-unwind" fn(i32, i32, i32, u8) -> i32)(
                ref_mi_row,
                ref_mi_col,
                (*ref_tpl_frame).stride,
                block_mis_log2,
            ) as isize) as *mut TplDepStats;
            (*des_stats).mc_dep_dist +=
                (cur_dep_dist + mc_dep_dist) * overlap_area as i64 / pix_num as i64;
            (*des_stats).mc_dep_rate +=
                (delta_rate + mc_dep_rate) * overlap_area as i64 / pix_num as i64;
        }
        block += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn tpl_model_update(
    tpl_data: *mut TplParams,
    mi_row: i32,
    mi_col: i32,
    frame_idx: i32,
) {
    let tpl_stats_block_size: BLOCK_SIZE =
        convert_length_to_bsize(MI_SIZE << (*tpl_data).tpl_stats_block_mis_log2 as i32)
            as BLOCK_SIZE;
    tpl_model_update_b(tpl_data, mi_row, mi_col, tpl_stats_block_size, frame_idx, 0);
    tpl_model_update_b(tpl_data, mi_row, mi_col, tpl_stats_block_size, frame_idx, 1);
}
#[inline]
unsafe extern "C-unwind" fn tpl_model_store(
    tpl_stats_ptr: *mut TplDepStats,
    mi_row: i32,
    mi_col: i32,
    stride: i32,
    src_stats: *const TplDepStats,
    block_mis_log2: u8,
) {
    let index: i32 = av1_tpl_ptr_pos(mi_row, mi_col, stride, block_mis_log2);
    let tpl_ptr: *mut TplDepStats =
        &raw mut *tpl_stats_ptr.offset(index as isize) as *mut TplDepStats;
    *tpl_ptr = *src_stats;
    (*tpl_ptr).intra_cost = if 1 > (*tpl_ptr).intra_cost {
        1
    } else {
        (*tpl_ptr).intra_cost
    };
    (*tpl_ptr).inter_cost = if 1 > (*tpl_ptr).inter_cost {
        1
    } else {
        (*tpl_ptr).inter_cost
    };
    (*tpl_ptr).srcrf_dist = if 1 as i64 > (*tpl_ptr).srcrf_dist {
        1 as i64
    } else {
        (*tpl_ptr).srcrf_dist
    };
    (*tpl_ptr).srcrf_sse = if 1 as i64 > (*tpl_ptr).srcrf_sse {
        1 as i64
    } else {
        (*tpl_ptr).srcrf_sse
    };
    (*tpl_ptr).recrf_dist = if 1 as i64 > (*tpl_ptr).recrf_dist {
        1 as i64
    } else {
        (*tpl_ptr).recrf_dist
    };
    (*tpl_ptr).srcrf_rate = if 1 > (*tpl_ptr).srcrf_rate {
        1
    } else {
        (*tpl_ptr).srcrf_rate
    };
    (*tpl_ptr).recrf_rate = if 1 > (*tpl_ptr).recrf_rate {
        1
    } else {
        (*tpl_ptr).recrf_rate
    };
    (*tpl_ptr).cmp_recrf_dist[0] = if 1 as i64 > (*tpl_ptr).cmp_recrf_dist[0] {
        1 as i64
    } else {
        (*tpl_ptr).cmp_recrf_dist[0]
    };
    (*tpl_ptr).cmp_recrf_dist[1] = if 1 as i64 > (*tpl_ptr).cmp_recrf_dist[1] {
        1 as i64
    } else {
        (*tpl_ptr).cmp_recrf_dist[1]
    };
    (*tpl_ptr).cmp_recrf_rate[0] = if 1 > (*tpl_ptr).cmp_recrf_rate[0] {
        1
    } else {
        (*tpl_ptr).cmp_recrf_rate[0]
    };
    (*tpl_ptr).cmp_recrf_rate[1] = if 1 > (*tpl_ptr).cmp_recrf_rate[1] {
        1
    } else {
        (*tpl_ptr).cmp_recrf_rate[1]
    };
}
#[inline]
unsafe extern "C-unwind" fn tpl_reset_src_ref_frames(tpl_data: *mut TplParams) {
    let mut i: i32 = 0;
    while i < INTER_REFS_PER_FRAME as i32 {
        (*tpl_data).ref_frame[i as usize] = 0 as *const YV12_BUFFER_CONFIG;
        (*tpl_data).src_ref_frame[i as usize] = 0 as *const YV12_BUFFER_CONFIG;
        i += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn get_gop_length(gf_group: *const GF_GROUP) -> i32 {
    let gop_length: i32 = if (*gf_group).size < 2 * 48 - 1 {
        (*gf_group).size
    } else {
        2 * 48 - 1
    };
    return gop_length;
}
#[inline]
unsafe extern "C-unwind" fn init_mc_flow_dispenser(
    cpi: *mut AV1_COMP,
    frame_idx: i32,
    pframe_qindex: i32,
) {
    let tpl_data: *mut TplParams = &raw mut (*(*cpi).ppi).tpl_data;
    let tpl_frame: *mut TplDepFrame =
        &raw mut *((*tpl_data).tpl_frame).offset(frame_idx as isize) as *mut TplDepFrame;
    let this_frame: *const YV12_BUFFER_CONFIG = (*tpl_frame).gf_picture;
    let mut ref_frames_ordered: [*const YV12_BUFFER_CONFIG; 7] =
        [0 as *const YV12_BUFFER_CONFIG; 7];
    let mut ref_frame_display_indices: [u32; 7] = [0; 7];
    let gf_group: *const GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    let tpl_sf: *mut TPL_SPEED_FEATURES = &raw mut (*cpi).sf.tpl_sf;
    let ref_pruning_enabled: i32 = is_frame_eligible_for_ref_pruning(
        gf_group,
        (*cpi).sf.inter_sf.selective_ref_frame,
        (*tpl_sf).prune_ref_frames_in_tpl,
        frame_idx,
    );
    let gop_length: i32 = get_gop_length(gf_group);
    let mut ref_frame_flags: i32 = 0;
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mut rdmult: i32 = 0;
    let mut idx: i32 = 0;
    let td: *mut ThreadData = &raw mut (*cpi).td;
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let tpl_txfm_stats: *mut TplTxfmStats = &raw mut (*td).tpl_txfm_stats;
    (*tpl_data).frame_idx = frame_idx;
    tpl_reset_src_ref_frames(tpl_data);
    av1_tile_init(&raw mut (*xd).tile, cm, 0, 0);
    let boost_index: i32 = if 15 < (*(*cpi).ppi).p_rc.gfu_boost / 100 {
        15
    } else {
        (*(*cpi).ppi).p_rc.gfu_boost / 100
    };
    let layer_depth: i32 = if (*gf_group).layer_depth[(*cpi).gf_frame_index as usize] < 6 {
        (*gf_group).layer_depth[(*cpi).gf_frame_index as usize]
    } else {
        6
    };
    let frame_type: FRAME_TYPE = (*cm).current_frame.frame_type;
    av1_setup_scale_factors_for_frame(
        &raw mut (*tpl_data).sf,
        (*this_frame).c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
        (*this_frame).c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
        (*this_frame).c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
        (*this_frame).c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
    );
    (*xd).cur_buf = this_frame;
    idx = 0;
    while idx < INTER_REFS_PER_FRAME as i32 {
        let tpl_ref_frame: *mut TplDepFrame = &raw mut *((*tpl_data).tpl_frame).offset(
            *((*tpl_frame).ref_map_index)
                .as_mut_ptr()
                .offset(idx as isize) as isize,
        ) as *mut TplDepFrame;
        (*tpl_data).ref_frame[idx as usize] = (*tpl_ref_frame).rec_picture;
        (*tpl_data).src_ref_frame[idx as usize] = (*tpl_ref_frame).gf_picture;
        ref_frame_display_indices[idx as usize] = (*tpl_ref_frame).frame_display_index;
        idx += 1;
    }
    let mut i: i32 = 0;
    while i < INTER_REFS_PER_FRAME as i32 {
        ref_frames_ordered[i as usize] =
            (*tpl_data).ref_frame[(ref_frame_priority_order[i as usize] as i32 - 1) as usize];
        i += 1;
    }
    ref_frame_flags = get_ref_frame_flags(
        &raw mut (*cpi).sf,
        is_one_pass_rt_params(cpi),
        ref_frames_ordered.as_mut_ptr(),
        (*cpi).ext_flags.ref_frame_flags,
    );
    enforce_max_ref_frames(
        cpi,
        &raw mut ref_frame_flags,
        ref_frame_display_indices.as_mut_ptr(),
        (*tpl_frame).frame_display_index as u32,
    );
    idx = 0;
    while idx < INTER_REFS_PER_FRAME as i32 {
        if ref_frame_flags & 1 << idx == 0 {
            (*tpl_data).ref_frame[idx as usize] = 0 as *const YV12_BUFFER_CONFIG;
        }
        idx += 1;
    }
    if ref_pruning_enabled != 0 && frame_idx < gop_length {
        idx = 0;
        while idx < INTER_REFS_PER_FRAME as i32 {
            let refs: [MV_REFERENCE_FRAME; 2] = [
                (idx + 1) as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ];
            if prune_ref_by_selective_ref_frame(
                cpi,
                0 as *const MACROBLOCK,
                refs.as_ptr(),
                ref_frame_display_indices.as_mut_ptr(),
            ) != 0
            {
                (*tpl_data).ref_frame[idx as usize] = 0 as *const YV12_BUFFER_CONFIG;
            }
            idx += 1;
        }
    }
    let mut mbmi: MB_MODE_INFO = MB_MODE_INFO {
        bsize: BLOCK_4X4,
        partition: 0,
        mode: 0,
        uv_mode: 0,
        current_qindex: 0,
        mv: [int_mv { as_int: 0 }; 2],
        ref_frame: [0; 2],
        interp_filters: int_interpfilters { as_int: 0 },
        motion_mode: 0,
        num_proj_ref: 0,
        overlappable_neighbors: 0,
        wm_params: WarpedMotionParams {
            wmmat: [0; 6],
            alpha: 0,
            beta: 0,
            gamma: 0,
            delta: 0,
            wmtype: 0,
            invalid: 0,
        },
        interintra_mode: 0,
        interintra_wedge_index: 0,
        interinter_comp: INTERINTER_COMPOUND_DATA {
            seg_mask: 0 as *mut u8,
            wedge_index: 0,
            wedge_sign: 0,
            mask_type: 0,
            type_0: 0,
        },
        angle_delta: [0; 2],
        filter_intra_mode_info: FILTER_INTRA_MODE_INFO {
            filter_intra_mode: 0,
            use_filter_intra: 0,
        },
        cfl_alpha_signs: 0,
        cfl_alpha_idx: 0,
        palette_mode_info: PALETTE_MODE_INFO {
            palette_colors: [0; 24],
            palette_size: [0; 2],
        },
        skip_txfm: 0,
        tx_size: 0,
        inter_tx_size: [0; 16],
        delta_lf_from_base: 0,
        delta_lf: [0; 4],
        segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength: [0; 2],
        c2rust_padding: [0; 7],
    };
    memset(
        &raw mut mbmi as *mut MB_MODE_INFO as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<MB_MODE_INFO>() as usize,
    );
    let mut mbmi_ptr: *mut MB_MODE_INFO = &raw mut mbmi;
    (*xd).mi = &raw mut mbmi_ptr;
    (*xd).block_ref_scale_factors[0] = &raw mut (*tpl_data).sf;
    (*xd).block_ref_scale_factors[1] = &raw mut (*tpl_data).sf;
    let base_qindex: i32 = if (*cpi).use_ducky_encode != 0 {
        (*gf_group).q_val[frame_idx as usize]
    } else {
        pframe_qindex
    };
    rdmult = av1_compute_rd_mult(
        base_qindex,
        (*(*cm).seq_params).bit_depth,
        (*(*cpi).ppi).gf_group.update_type[(*cpi).gf_frame_index as usize],
        layer_depth,
        boost_index,
        frame_type,
        (*cpi).oxcf.q_cfg.use_fixed_qp_offsets,
        is_stat_consumption_stage(cpi),
        (*cpi).oxcf.tune_cfg.tuning,
        (*cpi).oxcf.mode,
    );
    if rdmult < 1 {
        rdmult = 1;
    }
    av1_set_error_per_bit(&raw mut (*x).errorperbit, rdmult);
    av1_set_sad_per_bit(cpi, &raw mut (*x).sadperbit, base_qindex);
    (*tpl_frame).is_valid = 1 as u8;
    (*cm).quant_params.base_qindex = base_qindex;
    av1_frame_init_quantizer(cpi as *mut AV1_COMP);
    let bd_info: BitDepthInfo = get_bit_depth_info(xd) as BitDepthInfo;
    let update_type: FRAME_UPDATE_TYPE = (*gf_group).update_type[(*cpi).gf_frame_index as usize];
    (*tpl_frame).base_rdmult = av1_compute_rd_mult_based_on_qindex(
        bd_info.bit_depth as aom_bit_depth_t,
        update_type,
        base_qindex,
        (*cpi).oxcf.tune_cfg.tuning,
        (*cpi).oxcf.mode,
    ) / 6;
    if (*cpi).use_ducky_encode != 0 {
        (*tpl_frame).base_rdmult = (*gf_group).rdmult_val[frame_idx as usize];
    }
    av1_init_tpl_txfm_stats(tpl_txfm_stats);
    if (*tpl_sf).allow_compound_pred != 0 {
        memset(
            &raw mut (*x).mbmi_ext as *mut MB_MODE_INFO_EXT as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<MB_MODE_INFO_EXT>() as usize,
        );
    }
    if cfg!(debug_assertions) as i32 != 0
        && !((*xd).mi == &raw mut mbmi_ptr as *mut *mut MB_MODE_INFO)
    {
        crate::platform::ferrisma_assert_fail(
            b"xd->mi == &mbmi_ptr\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8 as *const core::ffi::c_char,
            1478 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"init_mc_flow_dispenser\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*xd).mi = 0 as *mut *mut MB_MODE_INFO;
    let layer_depth_th: i32 = if (*tpl_sf).use_sad_for_mode_decision == 1 {
        5
    } else {
        0
    };
    (*tpl_frame).use_pred_sad = ((*tpl_sf).use_sad_for_mode_decision != 0
        && (*gf_group).update_type[(*cpi).gf_frame_index as usize] as i32 != KF_UPDATE as i32
        && (*gf_group).layer_depth[frame_idx as usize] >= layer_depth_th)
        as i32;
}
unsafe extern "C-unwind" fn tpl_store_before_propagation(
    cpi: *mut AV1_COMP,
    tpl_block_stats: *mut AomTplBlockStats,
    src_stats: *mut TplDepStats,
    mi_row: i32,
    mi_col: i32,
) {
    let tpl_data: *mut TplParams = &raw mut (*(*cpi).ppi).tpl_data;
    let gf_group: *mut GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    (*tpl_block_stats).row = (mi_row * MI_SIZE) as i16;
    (*tpl_block_stats).col = (mi_col * MI_SIZE) as i16;
    (*tpl_block_stats).srcrf_sse = (*src_stats).srcrf_sse;
    (*tpl_block_stats).srcrf_dist = (*src_stats).srcrf_dist >> TPL_DEP_COST_SCALE_LOG2;
    (*tpl_block_stats).recrf_sse = (*src_stats).recrf_sse >> TPL_DEP_COST_SCALE_LOG2;
    (*tpl_block_stats).recrf_dist = (*src_stats).recrf_dist >> TPL_DEP_COST_SCALE_LOG2;
    (*tpl_block_stats).intra_sse = (*src_stats).intra_sse >> TPL_DEP_COST_SCALE_LOG2;
    (*tpl_block_stats).intra_dist = (*src_stats).intra_dist >> TPL_DEP_COST_SCALE_LOG2;
    (*tpl_block_stats).cmp_recrf_dist[0] = (*src_stats).cmp_recrf_dist[0];
    (*tpl_block_stats).cmp_recrf_dist[1] = (*src_stats).cmp_recrf_dist[1];
    (*tpl_block_stats).mc_dep_rate = (*src_stats).mc_dep_rate;
    (*tpl_block_stats).mc_dep_dist = (*src_stats).mc_dep_dist;
    (*tpl_block_stats).inter_cost = (*src_stats).inter_cost;
    (*tpl_block_stats).intra_cost = (*src_stats).intra_cost;
    (*tpl_block_stats).srcrf_rate = (*src_stats).srcrf_rate;
    (*tpl_block_stats).recrf_rate = (*src_stats).recrf_rate;
    (*tpl_block_stats).intra_rate = (*src_stats).intra_rate;
    (*tpl_block_stats).cmp_recrf_rate[0] = (*src_stats).cmp_recrf_rate[0];
    (*tpl_block_stats).cmp_recrf_rate[1] = (*src_stats).cmp_recrf_rate[1];
    let mut ref_0: i32 = 0;
    while ref_0 < 2 {
        let ref_frame_index: i32 = (*src_stats).ref_frame_index[ref_0 as usize] as i32;
        if ref_frame_index < 0 {
            (*tpl_block_stats).ref_frame_index[ref_0 as usize] = -1 as i8;
        } else {
            (*tpl_block_stats).ref_frame_index[ref_0 as usize] = (*gf_group).ref_frame_list
                [(*tpl_data).frame_idx as usize][(LAST_FRAME as i32 + ref_frame_index) as usize];
            let full_mv: FULLPEL_MV = get_fullmv_from_mv(
                &raw mut (*((*src_stats).mv)
                    .as_mut_ptr()
                    .offset(ref_frame_index as isize))
                .as_mv,
            ) as FULLPEL_MV;
            (*tpl_block_stats).mv[ref_0 as usize].as_mv.row = full_mv.row;
            (*tpl_block_stats).mv[ref_0 as usize].as_mv.col = full_mv.col;
            (*tpl_block_stats).pred_error[ref_0 as usize] =
                (*src_stats).pred_error[ref_frame_index as usize];
        }
        ref_0 += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_mc_flow_dispenser_row"
)]
pub unsafe extern "C-unwind" fn av1_mc_flow_dispenser_row(
    cpi: *mut AV1_COMP,
    tpl_txfm_stats: *mut TplTxfmStats,
    tpl_tmp_buffers: *mut TplBuffers,
    x: *mut MACROBLOCK,
    mi_row: i32,
    bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mt_info: *mut MultiThreadInfo = &raw mut (*cpi).mt_info;
    let tpl_row_mt: *mut AV1TplRowMultiThreadInfo = &raw mut (*mt_info).tpl_row_mt;
    let mi_params: *const CommonModeInfoParams = &raw mut (*cm).mi_params;
    let mi_width: i32 = mi_size_wide[bsize as usize] as i32;
    let tpl_data: *mut TplParams = &raw mut (*(*cpi).ppi).tpl_data;
    let tpl_frame: *mut TplDepFrame = &raw mut *((*tpl_data).tpl_frame)
        .offset((*tpl_data).frame_idx as isize)
        as *mut TplDepFrame;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let tplb_cols_in_tile: i32 = (*mi_params).mi_cols
        + (1 << mi_size_wide_log2[bsize as usize] as i32 >> 1)
        >> mi_size_wide_log2[bsize as usize] as i32;
    let tplb_row: i32 = mi_row + (1 << mi_size_high_log2[bsize as usize] as i32 >> 1)
        >> mi_size_high_log2[bsize as usize] as i32;
    let block_mis_log2: i32 = (*tpl_data).tpl_stats_block_mis_log2 as i32;
    if cfg!(debug_assertions) as i32 != 0
        && !(mi_size_high[bsize as usize] as i32 == 1 << block_mis_log2)
    {
        crate::platform::ferrisma_assert_fail(
            b"mi_size_high[bsize] == (1 << block_mis_log2)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8 as *const core::ffi::c_char,
            1559 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"av1_mc_flow_dispenser_row\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(mi_size_wide[bsize as usize] as i32 == 1 << block_mis_log2)
    {
        crate::platform::ferrisma_assert_fail(
            b"mi_size_wide[bsize] == (1 << block_mis_log2)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8 as *const core::ffi::c_char,
            1560 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"av1_mc_flow_dispenser_row\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let use_extrc: i32 = av1_use_tpl_for_extrc(&raw mut (*cpi).ext_ratectrl) as i32;
    let mut tpl_frame_stats_before_propagation: *mut AomTplFrameStats = 0 as *mut AomTplFrameStats;
    let mut cols: i32 = 0;
    if use_extrc != 0 {
        tpl_frame_stats_before_propagation = &raw mut *((*cpi).extrc_tpl_gop_stats.frame_stats_list)
            .offset((*tpl_data).frame_idx as isize)
            as *mut AomTplFrameStats;
        let mi_to_blocks: i32 = 1 << block_mis_log2;
        cols = ((*mi_params).mi_cols + mi_to_blocks - 1) / mi_to_blocks;
    }
    let mut mi_col: i32 = 0;
    let mut tplb_col_in_tile: i32 = 0;
    while mi_col < (*mi_params).mi_cols {
        (Some(((*tpl_row_mt).sync_read_ptr).expect("non-null function pointer")))
            .expect("non-null function pointer")(
            &raw mut (*tpl_data).tpl_mt_sync,
            tplb_row,
            tplb_col_in_tile,
        );
        if (*mt_info).num_workers > 1 {
            crate::platform::sync_op(crate::platform::SyncOp::MutexLock((*tpl_row_mt).mutex_));
            let tpl_mt_exit: bool = (*tpl_row_mt).tpl_mt_exit;
            crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock((*tpl_row_mt).mutex_));
            if tpl_mt_exit {
                return;
            }
        }
        let mut tpl_stats: TplDepStats = TplDepStats {
            srcrf_sse: 0,
            srcrf_dist: 0,
            recrf_sse: 0,
            recrf_dist: 0,
            intra_sse: 0,
            intra_dist: 0,
            cmp_recrf_dist: [0; 2],
            mc_dep_rate: 0,
            mc_dep_dist: 0,
            pred_error: [0; 7],
            intra_cost: 0,
            inter_cost: 0,
            srcrf_rate: 0,
            recrf_rate: 0,
            intra_rate: 0,
            cmp_recrf_rate: [0; 2],
            mv: [int_mv { as_int: 0 }; 7],
            ref_frame_index: [0; 2],
        };
        av1_set_mv_col_limits(
            mi_params,
            &raw mut (*x).mv_limits,
            mi_col,
            mi_width,
            (*tpl_data).border_in_pixels,
        );
        (*xd).mb_to_left_edge = -(mi_col * (1 << 2) * 8);
        (*xd).mb_to_right_edge = ((*mi_params).mi_cols - mi_width - mi_col) * 8;
        mode_estimation(
            cpi,
            tpl_txfm_stats,
            tpl_tmp_buffers,
            x,
            mi_row,
            mi_col,
            bsize,
            tx_size,
            &raw mut tpl_stats,
        );
        tpl_model_store(
            (*tpl_frame).tpl_stats_ptr,
            mi_row,
            mi_col,
            (*tpl_frame).stride,
            &raw mut tpl_stats,
            block_mis_log2 as u8,
        );
        if use_extrc != 0 {
            let block_index: i32 =
                av1_tpl_ptr_pos(mi_row, mi_col, cols, block_mis_log2 as u8) as i32;
            if cfg!(debug_assertions) as i32 != 0
                && !(block_index < (*tpl_frame_stats_before_propagation).num_blocks)
            {
                crate::platform::ferrisma_assert_fail(
                    b"block_index < tpl_frame_stats_before_propagation->num_blocks\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1605 as u32,
                    (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                        *b"av1_mc_flow_dispenser_row\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            let block_stats: *mut AomTplBlockStats =
                &raw mut *((*tpl_frame_stats_before_propagation).block_stats_list)
                    .offset(block_index as isize) as *mut AomTplBlockStats;
            tpl_store_before_propagation(cpi, block_stats, &raw mut tpl_stats, mi_row, mi_col);
        }
        (Some(((*tpl_row_mt).sync_write_ptr).expect("non-null function pointer")))
            .expect("non-null function pointer")(
            &raw mut (*tpl_data).tpl_mt_sync,
            tplb_row,
            tplb_col_in_tile,
            tplb_cols_in_tile,
        );
        mi_col += mi_width;
        tplb_col_in_tile += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn mc_flow_dispenser(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mi_params: *const CommonModeInfoParams = &raw mut (*cm).mi_params;
    let td: *mut ThreadData = &raw mut (*cpi).td;
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let bsize: BLOCK_SIZE =
        convert_length_to_bsize((*(*cpi).ppi).tpl_data.tpl_bsize_1d as i32) as BLOCK_SIZE;
    let tx_size: TX_SIZE = max_txsize_lookup[bsize as usize];
    let mi_height: i32 = mi_size_high[bsize as usize] as i32;
    let mut mi_row: i32 = 0;
    while mi_row < (*mi_params).mi_rows {
        av1_set_mv_row_limits(
            mi_params,
            &raw mut (*x).mv_limits,
            mi_row,
            mi_height,
            (*(*cpi).ppi).tpl_data.border_in_pixels,
        );
        (*xd).mb_to_top_edge = -(mi_row * (1 << 2) * 8);
        (*xd).mb_to_bottom_edge = ((*mi_params).mi_rows - mi_height - mi_row) * (1 << 2) * 8;
        av1_mc_flow_dispenser_row(
            cpi,
            &raw mut (*td).tpl_txfm_stats,
            &raw mut (*td).tpl_tmp_buffers,
            x,
            mi_row,
            bsize,
            tx_size,
        );
        mi_row += mi_height;
    }
}
unsafe extern "C-unwind" fn mc_flow_synthesizer(
    tpl_data: *mut TplParams,
    frame_idx: i32,
    mi_rows: i32,
    mi_cols: i32,
) {
    if frame_idx == 0 {
        return;
    }
    let bsize: BLOCK_SIZE = convert_length_to_bsize((*tpl_data).tpl_bsize_1d as i32) as BLOCK_SIZE;
    let mi_height: i32 = mi_size_high[bsize as usize] as i32;
    let mi_width: i32 = mi_size_wide[bsize as usize] as i32;
    if cfg!(debug_assertions) as i32 != 0
        && !(mi_height == 1 << (*tpl_data).tpl_stats_block_mis_log2 as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"mi_height == (1 << tpl_data->tpl_stats_block_mis_log2)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8 as *const core::ffi::c_char,
            1647 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"mc_flow_synthesizer\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(mi_width == 1 << (*tpl_data).tpl_stats_block_mis_log2 as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"mi_width == (1 << tpl_data->tpl_stats_block_mis_log2)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8 as *const core::ffi::c_char,
            1648 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"mc_flow_synthesizer\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut mi_row: i32 = 0;
    while mi_row < mi_rows {
        let mut mi_col: i32 = 0;
        while mi_col < mi_cols {
            tpl_model_update(tpl_data, mi_row, mi_col, frame_idx);
            mi_col += mi_width;
        }
        mi_row += mi_height;
    }
}
#[inline]
unsafe extern "C-unwind" fn init_gop_frames_for_tpl(
    cpi: *mut AV1_COMP,
    init_frame_params: *const EncodeFrameParams,
    gf_group: *mut GF_GROUP,
    tpl_group_frames: *mut i32,
    pframe_qindex: *mut i32,
) -> i32 {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    if cfg!(debug_assertions) as i32 != 0 && !((*cpi).gf_frame_index as i32 == 0) {
        crate::platform::ferrisma_assert_fail(
            b"cpi->gf_frame_index == 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8 as *const core::ffi::c_char,
            1664 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"init_gop_frames_for_tpl\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    *pframe_qindex = 0;
    let mut leaf_frame_qindex: i32 = *pframe_qindex;
    let mut ref_frame_map_pairs: [RefFrameMapPair; 8] = [RefFrameMapPair {
        pyr_level: 0,
        disp_order: 0,
    }; 8];
    init_ref_map_pair(cpi, ref_frame_map_pairs.as_mut_ptr());
    let mut remapped_ref_idx: [i32; 8] = [0; 8];
    let mut frame_params: EncodeFrameParams = *init_frame_params;
    let tpl_data: *mut TplParams = &raw mut (*(*cpi).ppi).tpl_data;
    let mut ref_picture_map: [i32; 8] = [0; 8];
    let mut has_prev_arf: i32 = 0;
    let mut i: i32 = 0;
    while i < REF_FRAMES as i32 {
        if frame_params.frame_type as i32 == KEY_FRAME as i32 {
            let fresh1 = &raw mut (*((*tpl_data).tpl_frame).offset((-i - 1) as isize)).gf_picture;
            *fresh1 = 0 as *const YV12_BUFFER_CONFIG;
            let fresh2 = &raw mut (*((*tpl_data).tpl_frame).offset((-i - 1) as isize)).rec_picture;
            *fresh2 = 0 as *mut YV12_BUFFER_CONFIG;
            (*((*tpl_data).tpl_frame).offset((-i - 1) as isize)).frame_display_index = 0 as u32;
        } else {
            if (*(*cm).ref_frame_map[i as usize]).display_order_hint as i64
                == (*tpl_data).prev_gop_arf_disp_order
            {
                let fresh3 =
                    &raw mut (*((*tpl_data).tpl_frame).offset((-i - 1) as isize)).gf_picture;
                *fresh3 = &raw mut (*tpl_data).prev_gop_arf_src;
                let fresh4 =
                    &raw mut (*((*tpl_data).tpl_frame).offset((-i - 1) as isize)).rec_picture;
                *fresh4 = &raw mut (*tpl_data).prev_gop_arf_tpl_recon;
                has_prev_arf = 1;
            } else {
                let fresh5 =
                    &raw mut (*((*tpl_data).tpl_frame).offset((-i - 1) as isize)).gf_picture;
                *fresh5 = &raw mut (**((*cm).ref_frame_map).as_mut_ptr().offset(i as isize)).buf;
                let fresh6 =
                    &raw mut (*((*tpl_data).tpl_frame).offset((-i - 1) as isize)).rec_picture;
                *fresh6 = &raw mut (**((*cm).ref_frame_map).as_mut_ptr().offset(i as isize)).buf;
            }
            (*((*tpl_data).tpl_frame).offset((-i - 1) as isize)).frame_display_index =
                (*(*cm).ref_frame_map[i as usize]).display_order_hint as u32;
        }
        ref_picture_map[i as usize] = -i - 1;
        i += 1;
    }
    if frame_params.frame_type as i32 != KEY_FRAME as i32 && has_prev_arf == 0 {
        (*tpl_data).prev_gop_arf_disp_order = -1 as i64;
    }
    *tpl_group_frames = 0;
    let mut gf_index: i32 = 0;
    let mut process_frame_count: i32 = 0;
    let gop_length: i32 = get_gop_length(gf_group) as i32;
    gf_index = 0;
    while gf_index < gop_length {
        let tpl_frame: *mut TplDepFrame =
            &raw mut *((*tpl_data).tpl_frame).offset(gf_index as isize) as *mut TplDepFrame;
        let frame_update_type: FRAME_UPDATE_TYPE = (*gf_group).update_type[gf_index as usize];
        let lookahead_index: i32 = (*gf_group).cur_frame_idx[gf_index as usize] as i32
            + (*gf_group).arf_src_offset[gf_index as usize] as i32;
        frame_params.show_frame = (frame_update_type as i32 != ARF_UPDATE as i32
            && frame_update_type as i32 != INTNL_ARF_UPDATE as i32)
            as i32;
        frame_params.show_existing_frame = (frame_update_type as i32 == INTNL_OVERLAY_UPDATE as i32
            || frame_update_type as i32 == OVERLAY_UPDATE as i32)
            as i32;
        frame_params.frame_type = (*gf_group).frame_type[gf_index as usize];
        if frame_update_type as i32 == LF_UPDATE as i32 {
            *pframe_qindex = (*gf_group).q_val[gf_index as usize];
            leaf_frame_qindex = *pframe_qindex;
            if (*cpi).oxcf.rc_cfg.mode as u32 == AOM_VBR as i32 as u32 {
                let bit_depth: i32 = (*(*cm).seq_params).bit_depth as i32;
                let q_val: f64 =
                    av1_convert_qindex_to_q(*pframe_qindex, bit_depth as aom_bit_depth_t) as f64;
                let qindex_ratio: f64 = *pframe_qindex as f64 / MAXQ as f64;
                let qstep_ratio: f64 = 1.0f64 - qindex_ratio * qindex_ratio * 0.5f64;
                let delta_qindex: i32 = av1_compute_qdelta(
                    &raw mut (*cpi).rc,
                    q_val,
                    q_val * qstep_ratio,
                    bit_depth as aom_bit_depth_t,
                ) as i32;
                *pframe_qindex = if *pframe_qindex + delta_qindex < 120 {
                    120
                } else if *pframe_qindex + delta_qindex > 220 {
                    220
                } else {
                    *pframe_qindex + delta_qindex
                };
            }
        }
        let buf: *const lookahead_entry = av1_lookahead_peek(
            (*(*cpi).ppi).lookahead,
            lookahead_index,
            (*cpi).compressor_stage,
        );
        if buf.is_null() {
            break;
        }
        (*tpl_frame).gf_picture = &(*buf).img;
        let mut frame_diff: FRAME_DIFF = FRAME_DIFF { sum: 0, sse: 0 };
        let tf_buf: *const YV12_BUFFER_CONFIG = av1_tf_info_get_filtered_buf(
            &raw mut (*(*cpi).ppi).tf_info,
            gf_index,
            &raw mut frame_diff,
        );
        if !tf_buf.is_null() {
            (*tpl_frame).gf_picture = tf_buf;
        }
        (*tpl_frame).frame_display_index =
            (lookahead_index as u32).wrapping_add((*cm).current_frame.frame_number) as u32;
        if cfg!(debug_assertions) as i32 != 0
            && !((*buf).display_idx == (*cpi).frame_index_set.show_frame_count + lookahead_index)
        {
            crate::platform::ferrisma_assert_fail(
                b"buf->display_idx == cpi->frame_index_set.show_frame_count + lookahead_index\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8 as *const core::ffi::c_char,
                1761 as u32,
                (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                    *b"init_gop_frames_for_tpl\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if frame_update_type as i32 != OVERLAY_UPDATE as i32
            && frame_update_type as i32 != INTNL_OVERLAY_UPDATE as i32
        {
            (*tpl_frame).rec_picture = &raw mut *((*tpl_data).tpl_rec_pool)
                .as_mut_ptr()
                .offset(process_frame_count as isize)
                as *mut YV12_BUFFER_CONFIG;
            (*tpl_frame).tpl_stats_ptr = (*tpl_data).tpl_stats_pool[process_frame_count as usize];
            process_frame_count += 1;
        }
        let true_disp: i32 = (*tpl_frame).frame_display_index as i32;
        av1_get_ref_frames(
            ref_frame_map_pairs.as_mut_ptr(),
            true_disp,
            cpi,
            gf_index,
            0,
            remapped_ref_idx.as_mut_ptr(),
        );
        let mut refresh_mask: i32 = av1_get_refresh_frame_flags(
            cpi,
            &raw mut frame_params,
            frame_update_type,
            gf_index,
            true_disp,
            ref_frame_map_pairs.as_mut_ptr(),
        );
        if (*(*cpi).ppi).gf_group.is_frame_non_ref[gf_index as usize] {
            refresh_mask = 0;
        }
        let refresh_frame_map_index: i32 = av1_get_refresh_ref_frame_map(refresh_mask);
        if refresh_frame_map_index < REF_FRAMES as i32 && refresh_frame_map_index != INVALID_IDX {
            ref_frame_map_pairs[refresh_frame_map_index as usize].disp_order =
                if 0 > true_disp { 0 } else { true_disp };
            ref_frame_map_pairs[refresh_frame_map_index as usize].pyr_level = get_true_pyr_level(
                (*gf_group).layer_depth[gf_index as usize],
                true_disp,
                (*(*cpi).ppi).gf_group.max_layer_depth,
            );
        }
        let mut i_0: i32 = LAST_FRAME as i32;
        while i_0 <= ALTREF_FRAME as i32 {
            (*tpl_frame).ref_map_index[(i_0 - LAST_FRAME as i32) as usize] =
                ref_picture_map[remapped_ref_idx[(i_0 - LAST_FRAME as i32) as usize] as usize];
            i_0 += 1;
        }
        if refresh_mask != 0 {
            ref_picture_map[refresh_frame_map_index as usize] = gf_index;
        }
        *tpl_group_frames += 1;
        gf_index += 1;
    }
    let tpl_extend: i32 = (*cpi).oxcf.gf_cfg.lag_in_frames - MAX_GF_INTERVAL;
    let mut extend_frame_count: i32 = 0;
    let extend_frame_length: i32 =
        if tpl_extend < (*cpi).rc.frames_to_key - (*(*cpi).ppi).p_rc.baseline_gf_interval {
            tpl_extend
        } else {
            (*cpi).rc.frames_to_key - (*(*cpi).ppi).p_rc.baseline_gf_interval
        };
    let mut frame_display_index: i32 = (*gf_group).cur_frame_idx[(gop_length - 1) as usize] as i32
        + (*gf_group).arf_src_offset[(gop_length - 1) as usize] as i32
        + 1;
    while gf_index < MAX_TPL_FRAME_IDX && extend_frame_count < extend_frame_length {
        let tpl_frame_0: *mut TplDepFrame =
            &raw mut *((*tpl_data).tpl_frame).offset(gf_index as isize) as *mut TplDepFrame;
        let frame_update_type_0: FRAME_UPDATE_TYPE = LF_UPDATE as i32 as FRAME_UPDATE_TYPE;
        frame_params.show_frame = (frame_update_type_0 as i32 != ARF_UPDATE as i32
            && frame_update_type_0 as i32 != INTNL_ARF_UPDATE as i32)
            as i32;
        frame_params.show_existing_frame =
            (frame_update_type_0 as i32 == INTNL_OVERLAY_UPDATE as i32) as i32;
        frame_params.frame_type = INTER_FRAME as i32 as FRAME_TYPE;
        let lookahead_index_0: i32 = frame_display_index;
        let buf_0: *mut lookahead_entry = av1_lookahead_peek(
            (*(*cpi).ppi).lookahead,
            lookahead_index_0,
            (*cpi).compressor_stage,
        );
        if buf_0.is_null() {
            break;
        }
        (*tpl_frame_0).gf_picture = &raw mut (*buf_0).img;
        (*tpl_frame_0).rec_picture = &raw mut *((*tpl_data).tpl_rec_pool)
            .as_mut_ptr()
            .offset(process_frame_count as isize)
            as *mut YV12_BUFFER_CONFIG;
        (*tpl_frame_0).tpl_stats_ptr = (*tpl_data).tpl_stats_pool[process_frame_count as usize];
        (*tpl_frame_0).frame_display_index =
            (frame_display_index as u32).wrapping_add((*cm).current_frame.frame_number) as u32;
        process_frame_count += 1;
        (*gf_group).update_type[gf_index as usize] = LF_UPDATE as i32 as FRAME_UPDATE_TYPE;
        (*gf_group).q_val[gf_index as usize] = leaf_frame_qindex;
        let true_disp_0: i32 = (*tpl_frame_0).frame_display_index as i32;
        av1_get_ref_frames(
            ref_frame_map_pairs.as_mut_ptr(),
            true_disp_0,
            cpi,
            gf_index,
            0,
            remapped_ref_idx.as_mut_ptr(),
        );
        let refresh_mask_0: i32 = av1_get_refresh_frame_flags(
            cpi,
            &raw mut frame_params,
            frame_update_type_0,
            gf_index,
            true_disp_0,
            ref_frame_map_pairs.as_mut_ptr(),
        );
        let refresh_frame_map_index_0: i32 = av1_get_refresh_ref_frame_map(refresh_mask_0);
        if refresh_frame_map_index_0 < REF_FRAMES as i32 && refresh_frame_map_index_0 != INVALID_IDX
        {
            ref_frame_map_pairs[refresh_frame_map_index_0 as usize].disp_order =
                if 0 > true_disp_0 { 0 } else { true_disp_0 };
            ref_frame_map_pairs[refresh_frame_map_index_0 as usize].pyr_level = get_true_pyr_level(
                (*gf_group).layer_depth[gf_index as usize],
                true_disp_0,
                (*(*cpi).ppi).gf_group.max_layer_depth,
            );
        }
        let mut i_1: i32 = LAST_FRAME as i32;
        while i_1 <= ALTREF_FRAME as i32 {
            (*tpl_frame_0).ref_map_index[(i_1 - LAST_FRAME as i32) as usize] =
                ref_picture_map[remapped_ref_idx[(i_1 - LAST_FRAME as i32) as usize] as usize];
            i_1 += 1;
        }
        (*tpl_frame_0).ref_map_index[(ALTREF_FRAME as i32 - LAST_FRAME as i32) as usize] = -1;
        (*tpl_frame_0).ref_map_index[(LAST3_FRAME as i32 - LAST_FRAME as i32) as usize] = -1;
        (*tpl_frame_0).ref_map_index[(BWDREF_FRAME as i32 - LAST_FRAME as i32) as usize] = -1;
        (*tpl_frame_0).ref_map_index[(ALTREF2_FRAME as i32 - LAST_FRAME as i32) as usize] = -1;
        if refresh_mask_0 != 0 {
            ref_picture_map[refresh_frame_map_index_0 as usize] = gf_index;
        }
        *tpl_group_frames += 1;
        extend_frame_count += 1;
        frame_display_index += 1;
        gf_index += 1;
    }
    return extend_frame_count;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_init_tpl_stats")]
pub unsafe extern "C-unwind" fn av1_init_tpl_stats(tpl_data: *mut TplParams) {
    (*tpl_data).ready = 0;
    set_tpl_stats_block_size(
        &raw mut (*tpl_data).tpl_stats_block_mis_log2,
        &raw mut (*tpl_data).tpl_bsize_1d,
    );
    let mut frame_idx: i32 = 0;
    while frame_idx < MAX_TPL_FRAME_IDX + REF_FRAMES as i32 + 1 {
        let tpl_frame: *mut TplDepFrame = &raw mut *((*tpl_data).tpl_stats_buffer)
            .as_mut_ptr()
            .offset(frame_idx as isize)
            as *mut TplDepFrame;
        (*tpl_frame).is_valid = 0 as u8;
        frame_idx += 1;
    }
    let mut frame_idx_0: i32 = 0;
    while frame_idx_0 < MAX_LAG_BUFFERS {
        let tpl_frame_0: *mut TplDepFrame = &raw mut *((*tpl_data).tpl_stats_buffer)
            .as_mut_ptr()
            .offset(frame_idx_0 as isize)
            as *mut TplDepFrame;
        if !((*tpl_data).tpl_stats_pool[frame_idx_0 as usize]).is_null() {
            memset(
                (*tpl_data).tpl_stats_pool[frame_idx_0 as usize] as *mut core::ffi::c_void,
                0,
                (((*tpl_frame_0).height * (*tpl_frame_0).width) as usize)
                    .wrapping_mul(::core::mem::size_of::<TplDepStats>() as usize),
            );
        }
        frame_idx_0 += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_tpl_stats_ready")]
pub unsafe extern "C-unwind" fn av1_tpl_stats_ready(
    tpl_data: *const TplParams,
    gf_frame_index: i32,
) -> i32 {
    if (*tpl_data).ready == 0 {
        return 0;
    }
    if gf_frame_index >= MAX_TPL_FRAME_IDX {
        return 0;
    }
    return (*((*tpl_data).tpl_frame).offset(gf_frame_index as isize)).is_valid as i32;
}
#[inline]
unsafe extern "C-unwind" fn eval_gop_length(beta: *mut f64, gop_eval: i32) -> i32 {
    match gop_eval {
        1 => {
            return (*beta.offset(0) >= *beta.offset(1) + 0.7f64 && *beta.offset(0) > 3.0f64)
                as i32;
        }
        2 => {
            if *beta.offset(0) >= *beta.offset(1) + 0.4f64 && *beta.offset(0) > 1.6f64 {
                return 1;
            } else if *beta.offset(0) < *beta.offset(1) + 0.1f64 || *beta.offset(0) <= 1.4f64 {
                return 0;
            } else {
                return 2;
            }
        }
        3 => {
            return (*beta.offset(0) > 1.1f64) as i32;
        }
        _ => return 2,
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_tpl_preload_rc_estimate"
)]
pub unsafe extern "C-unwind" fn av1_tpl_preload_rc_estimate(
    cpi: *mut AV1_COMP,
    frame_params: *const EncodeFrameParams,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let gf_group: *mut GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    let mut bottom_index: i32 = 0;
    let mut top_index: i32 = 0;
    if (*cpi).use_ducky_encode != 0 {
        return;
    }
    (*cm).current_frame.frame_type = (*frame_params).frame_type;
    let mut gf_index: i32 = (*cpi).gf_frame_index as i32;
    while gf_index < (*gf_group).size {
        (*cm).current_frame.frame_type = (*gf_group).frame_type[gf_index as usize];
        (*cm).show_frame = ((*gf_group).update_type[gf_index as usize] as i32 != ARF_UPDATE as i32
            && (*gf_group).update_type[gf_index as usize] as i32 != INTNL_ARF_UPDATE as i32)
            as i32;
        (*gf_group).q_val[gf_index as usize] = av1_rc_pick_q_and_bounds(
            cpi as *mut AV1_COMP,
            (*cm).width,
            (*cm).height,
            gf_index,
            &raw mut bottom_index,
            &raw mut top_index,
        );
        gf_index += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn skip_tpl_for_frame(
    gf_group: *const GF_GROUP,
    frame_idx: i32,
    gop_eval: i32,
    approx_gop_eval: i32,
    reduce_num_frames: i32,
) -> i32 {
    let num_arf_layers: i32 = if gop_eval == 2 { 3 } else { 2 };
    let gop_length: i32 = get_gop_length(gf_group) as i32;
    if (*gf_group).update_type[frame_idx as usize] as i32 == INTNL_OVERLAY_UPDATE as i32
        || (*gf_group).update_type[frame_idx as usize] as i32 == OVERLAY_UPDATE as i32
    {
        return 1;
    }
    if approx_gop_eval != 0
        && ((*gf_group).layer_depth[frame_idx as usize] > num_arf_layers || frame_idx >= gop_length)
    {
        return 1;
    }
    if reduce_num_frames != 0
        && (*gf_group).update_type[frame_idx as usize] as i32 == LF_UPDATE as i32
        && frame_idx < gop_length
    {
        return 1;
    }
    return 0;
}
unsafe extern "C-unwind" fn get_frame_importance(
    tpl_data: *const TplParams,
    gf_frame_index: i32,
) -> f64 {
    let tpl_frame: *const TplDepFrame =
        &raw mut *((*tpl_data).tpl_frame).offset(gf_frame_index as isize) as *mut TplDepFrame;
    let tpl_stats: *const TplDepStats = (*tpl_frame).tpl_stats_ptr;
    let tpl_stride: i32 = (*tpl_frame).stride;
    let mut intra_cost_base: f64 = 0 as f64;
    let mut mc_dep_cost_base: f64 = 0 as f64;
    let mut cbcmp_base: f64 = 1 as f64;
    let step: i32 = 1 << (*tpl_data).tpl_stats_block_mis_log2 as i32;
    let mut row: i32 = 0;
    while row < (*tpl_frame).mi_rows {
        let mut col: i32 = 0;
        while col < (*tpl_frame).mi_cols {
            let this_stats: *const TplDepStats = &*tpl_stats.offset((av1_tpl_ptr_pos
                as unsafe extern "C-unwind" fn(i32, i32, i32, u8) -> i32)(
                row,
                col,
                tpl_stride,
                (*tpl_data).tpl_stats_block_mis_log2,
            ) as isize) as *const TplDepStats;
            let cbcmp: f64 = (*this_stats).srcrf_dist as f64;
            let mc_dep_delta: i64 = ((*this_stats).mc_dep_rate * (*tpl_frame).base_rdmult as i64
                + (1 << 9 >> 1) as i64
                >> 9)
                + (*this_stats).mc_dep_dist * (1 << RDDIV_BITS) as i64;
            let mut dist_scaled: f64 = ((*this_stats).recrf_dist << RDDIV_BITS) as f64;
            dist_scaled = if dist_scaled > 1 as f64 {
                dist_scaled
            } else {
                1 as f64
            };
            intra_cost_base += log(dist_scaled) * cbcmp;
            mc_dep_cost_base += log(dist_scaled + mc_dep_delta as f64) * cbcmp;
            cbcmp_base += cbcmp;
            col += step;
        }
        row += step;
    }
    return exp((mc_dep_cost_base - intra_cost_base) / cbcmp_base);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_free_tpl_gop_stats"
)]
pub unsafe extern "C-unwind" fn av1_free_tpl_gop_stats(extrc_tpl_gop_stats: *mut AomTplGopStats) {
    if extrc_tpl_gop_stats.is_null() || ((*extrc_tpl_gop_stats).frame_stats_list).is_null() {
        return;
    }
    let mut frame_index: i32 = 0;
    while frame_index < (*extrc_tpl_gop_stats).size {
        let this_frame_stats: *mut AomTplFrameStats =
            &raw mut *((*extrc_tpl_gop_stats).frame_stats_list).offset(frame_index as isize)
                as *mut AomTplFrameStats;
        aom_free((*this_frame_stats).block_stats_list as *mut core::ffi::c_void);
        (*this_frame_stats).block_stats_list = 0 as *mut AomTplBlockStats;
        frame_index += 1;
    }
    aom_free((*extrc_tpl_gop_stats).frame_stats_list as *mut core::ffi::c_void);
    (*extrc_tpl_gop_stats).frame_stats_list = 0 as *mut AomTplFrameStats;
    (*extrc_tpl_gop_stats).size = 0;
}
unsafe extern "C-unwind" fn init_tpl_stats_before_propagation(
    mi_params: *mut CommonModeInfoParams,
    error_info: *mut aom_internal_error_info,
    extrc_tpl_gop_stats: *mut AomTplGopStats,
    tpl_stats: *mut TplParams,
    tpl_gop_frames: i32,
    frame_width: i32,
    frame_height: i32,
) {
    av1_free_tpl_gop_stats(extrc_tpl_gop_stats);
    if cfg!(debug_assertions) as i32 != 0 && (*error_info).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"(error_info)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8 as *const core::ffi::c_char,
            2051 as u32,
            (::core::mem::transmute::<[u8; 34], [core::ffi::c_char; 34]>(
                *b"init_tpl_stats_before_propagation\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*extrc_tpl_gop_stats).frame_stats_list = aom_calloc(
        tpl_gop_frames as usize,
        ::core::mem::size_of::<AomTplFrameStats>() as usize,
    ) as *mut AomTplFrameStats;
    if ((*extrc_tpl_gop_stats).frame_stats_list).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                error_info,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate extrc_tpl_gop_stats->frame_stats_list at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8 as *const core::ffi::c_char,
                2051,
            );
        } else {
            aom_internal_error(
                error_info,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate extrc_tpl_gop_stats->frame_stats_list\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    (*extrc_tpl_gop_stats).size = tpl_gop_frames;
    let mut frame_index: i32 = 0;
    while frame_index < tpl_gop_frames {
        let block_mis_log2: i32 = (*tpl_stats).tpl_stats_block_mis_log2 as i32;
        let mi_to_blocks: i32 = 1 << block_mis_log2;
        let block_rows: i32 = ((*mi_params).mi_rows + mi_to_blocks - 1) / mi_to_blocks;
        let block_cols: i32 = ((*mi_params).mi_cols + mi_to_blocks - 1) / mi_to_blocks;
        let this_frame_stats: *mut AomTplFrameStats =
            &raw mut *((*extrc_tpl_gop_stats).frame_stats_list).offset(frame_index as isize)
                as *mut AomTplFrameStats;
        if cfg!(debug_assertions) as i32 != 0 && (*error_info).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"(error_info)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8 as *const core::ffi::c_char,
                2065 as u32,
                (::core::mem::transmute::<[u8; 34], [core::ffi::c_char; 34]>(
                    *b"init_tpl_stats_before_propagation\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*this_frame_stats).block_stats_list = aom_calloc(
            (block_rows * block_cols) as usize,
            ::core::mem::size_of::<AomTplBlockStats>() as usize,
        ) as *mut AomTplBlockStats;
        if ((*this_frame_stats).block_stats_list).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    error_info,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate this_frame_stats->block_stats_list at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8
                        as *const core::ffi::c_char,
                    2065,
                );
            } else {
                aom_internal_error(
                    error_info,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate this_frame_stats->block_stats_list\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
        (*this_frame_stats).num_blocks = block_rows * block_cols;
        (*this_frame_stats).frame_width = frame_width;
        (*this_frame_stats).frame_height = frame_height;
        frame_index += 1;
    }
}
unsafe extern "C-unwind" fn trim_tpl_stats(
    error_info: *mut aom_internal_error_info,
    extrc_tpl_gop_stats: *mut AomTplGopStats,
    extra_frames: i32,
) {
    let mut i: i32 = 0;
    let mut new_frame_stats: *mut AomTplFrameStats = 0 as *mut AomTplFrameStats;
    let new_size: i32 = (*extrc_tpl_gop_stats).size - extra_frames;
    if (*extrc_tpl_gop_stats).size <= extra_frames {
        aom_internal_error(
            error_info,
            AOM_CODEC_ERROR,
            b"The number of frames in AomTplGopStats is fewer than expected.\0" as *const u8
                as *const core::ffi::c_char,
        );
    }
    if cfg!(debug_assertions) as i32 != 0 && (*error_info).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"(error_info)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8 as *const core::ffi::c_char,
            2083 as u32,
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"trim_tpl_stats\0"))
                .as_ptr(),
        );
    } else {
    };
    new_frame_stats = aom_calloc(
        new_size as usize,
        ::core::mem::size_of::<AomTplFrameStats>() as usize,
    ) as *mut AomTplFrameStats;
    if new_frame_stats.is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                error_info,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate new_frame_stats at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8 as *const core::ffi::c_char,
                2083,
            );
        } else {
            aom_internal_error(
                error_info,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate new_frame_stats\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    i = 0;
    while i < new_size {
        let frame_stats: *mut AomTplFrameStats = &raw mut *((*extrc_tpl_gop_stats).frame_stats_list)
            .offset(i as isize)
            as *mut AomTplFrameStats;
        let num_blocks: i32 = (*frame_stats).num_blocks;
        (*new_frame_stats.offset(i as isize)).num_blocks = (*frame_stats).num_blocks;
        (*new_frame_stats.offset(i as isize)).frame_width = (*frame_stats).frame_width;
        (*new_frame_stats.offset(i as isize)).frame_height = (*frame_stats).frame_height;
        (*new_frame_stats.offset(i as isize)).num_blocks = num_blocks;
        if cfg!(debug_assertions) as i32 != 0 && (*error_info).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"(error_info)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8 as *const core::ffi::c_char,
                2093 as u32,
                (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"trim_tpl_stats\0"))
                    .as_ptr(),
            );
        } else {
        };
        let fresh7 = &raw mut (*new_frame_stats.offset(i as isize)).block_stats_list;
        *fresh7 = aom_calloc(
            num_blocks as usize,
            ::core::mem::size_of::<AomTplBlockStats>() as usize,
        ) as *mut AomTplBlockStats;
        if ((*new_frame_stats.offset(i as isize)).block_stats_list).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    error_info,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate new_frame_stats[i].block_stats_list at %s:%d\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8
                        as *const core::ffi::c_char,
                    2093,
                );
            } else {
                aom_internal_error(
                    error_info,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate new_frame_stats[i].block_stats_list\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
        memcpy(
            (*new_frame_stats.offset(i as isize)).block_stats_list as *mut core::ffi::c_void,
            (*frame_stats).block_stats_list as *const core::ffi::c_void,
            (num_blocks as usize).wrapping_mul(::core::mem::size_of::<AomTplBlockStats>() as usize),
        );
        i += 1;
    }
    av1_free_tpl_gop_stats(extrc_tpl_gop_stats);
    (*extrc_tpl_gop_stats).size = new_size;
    (*extrc_tpl_gop_stats).frame_stats_list = new_frame_stats;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_tpl_setup_stats")]
pub unsafe extern "C-unwind" fn av1_tpl_setup_stats(
    cpi: *mut AV1_COMP,
    gop_eval: i32,
    frame_params: *const EncodeFrameParams,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !((*cpi).gf_frame_index as i32 == 0) {
        crate::platform::ferrisma_assert_fail(
            b"cpi->gf_frame_index == 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8 as *const core::ffi::c_char,
            2107 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"av1_tpl_setup_stats\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mt_info: *mut MultiThreadInfo = &raw mut (*cpi).mt_info;
    let tpl_row_mt: *mut AV1TplRowMultiThreadInfo = &raw mut (*mt_info).tpl_row_mt;
    let gf_group: *mut GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    let mut this_frame_params: EncodeFrameParams = *frame_params;
    let tpl_data: *mut TplParams = &raw mut (*(*cpi).ppi).tpl_data;
    let approx_gop_eval: i32 = (gop_eval > 1) as i32;
    if (*cpi).superres_mode as u32 != AOM_SUPERRES_NONE as i32 as u32 {
        if cfg!(debug_assertions) as i32 != 0
            && !((*cpi).superres_mode as u32 != AOM_SUPERRES_AUTO as i32 as u32)
        {
            crate::platform::ferrisma_assert_fail(
                b"cpi->superres_mode != AOM_SUPERRES_AUTO\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8 as *const core::ffi::c_char,
                2117 as u32,
                (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                    *b"av1_tpl_setup_stats\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        av1_init_tpl_stats(tpl_data);
        return 0;
    }
    (*cm).current_frame.frame_type = (*frame_params).frame_type;
    let mut gf_index: i32 = (*cpi).gf_frame_index as i32;
    while gf_index < (*gf_group).size {
        (*cm).current_frame.frame_type = (*gf_group).frame_type[gf_index as usize];
        av1_configure_buffer_updates(
            cpi,
            &raw mut this_frame_params.refresh_frame,
            (*gf_group).update_type[gf_index as usize],
            (*gf_group).refbuf_state[gf_index as usize],
            0,
        );
        memcpy(
            &raw mut (*cpi).refresh_frame as *mut RefreshFrameInfo as *mut core::ffi::c_void,
            &raw mut this_frame_params.refresh_frame as *mut RefreshFrameInfo
                as *const core::ffi::c_void,
            ::core::mem::size_of::<RefreshFrameInfo>() as usize,
        );
        gf_index += 1;
    }
    let mut pframe_qindex: i32 = 0;
    let mut tpl_gf_group_frames: i32 = 0;
    let extended_frame_count: i32 = init_gop_frames_for_tpl(
        cpi,
        frame_params,
        gf_group,
        &raw mut tpl_gf_group_frames,
        &raw mut pframe_qindex,
    );
    (*(*cpi).ppi).p_rc.base_layer_qp = pframe_qindex;
    av1_init_tpl_stats(tpl_data);
    if av1_use_tpl_for_extrc(&raw mut (*cpi).ext_ratectrl) {
        init_tpl_stats_before_propagation(
            &raw mut (*cm).mi_params,
            (*cpi).common.error,
            &raw mut (*cpi).extrc_tpl_gop_stats,
            tpl_data,
            tpl_gf_group_frames,
            (*cpi).common.width,
            (*cpi).common.height,
        );
    }
    let tpl_tmp_buffers: *mut TplBuffers = &raw mut (*cpi).td.tpl_tmp_buffers;
    if !tpl_alloc_temp_buffers(tpl_tmp_buffers, (*tpl_data).tpl_bsize_1d) {
        aom_internal_error(
            (*cpi).common.error,
            AOM_CODEC_MEM_ERROR,
            b"Error allocating tpl data\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    (*tpl_row_mt).sync_read_ptr = Some(av1_tpl_row_mt_sync_read_dummy);
    (*tpl_row_mt).sync_write_ptr = Some(av1_tpl_row_mt_sync_write_dummy);
    av1_setup_scale_factors_for_frame(
        &raw mut (*cm).sf_identity,
        (*cm).width,
        (*cm).height,
        (*cm).width,
        (*cm).height,
    );
    if (*frame_params).frame_type as i32 == KEY_FRAME as i32 {
        av1_init_mv_probs(cm as *mut AV1Common);
    }
    av1_fill_mv_costs(
        &raw mut (*(*cm).fc).nmvc,
        (*cm).features.cur_frame_force_integer_mv as i32,
        (*cm).features.allow_high_precision_mv as i32,
        (*cpi).td.mb.mv_costs,
    );
    let num_planes: i32 = if (*cpi).sf.tpl_sf.use_y_only_rate_distortion != 0 {
        1
    } else {
        av1_num_planes(cm) as i32
    };
    let reduce_num_frames: i32 = ((*cpi).sf.tpl_sf.reduce_num_frames != 0
        && (*gf_group).update_type[(*cpi).gf_frame_index as usize] as i32 != KF_UPDATE as i32
        && (*gf_group).max_layer_depth > 2) as i32;
    (*tpl_data).r0_adjust_factor = if reduce_num_frames != 0 {
        1.6f64
    } else {
        1.0f64
    };
    let mut frame_idx: i32 = (*cpi).gf_frame_index as i32;
    while frame_idx < tpl_gf_group_frames {
        if !(skip_tpl_for_frame(
            gf_group,
            frame_idx,
            gop_eval,
            approx_gop_eval,
            reduce_num_frames,
        ) != 0)
        {
            init_mc_flow_dispenser(cpi, frame_idx, pframe_qindex);
            if (*mt_info).num_workers > 1 {
                (*tpl_row_mt).sync_read_ptr = Some(av1_tpl_row_mt_sync_read);
                (*tpl_row_mt).sync_write_ptr = Some(av1_tpl_row_mt_sync_write);
                av1_mc_flow_dispenser_mt(cpi);
            } else {
                mc_flow_dispenser(cpi);
            }
            aom_extend_frame_borders_c(
                (*((*tpl_data).tpl_frame).offset(frame_idx as isize)).rec_picture
                    as *mut yv12_buffer_config,
                num_planes,
            );
        }
        frame_idx += 1;
    }
    if av1_use_tpl_for_extrc(&raw mut (*cpi).ext_ratectrl) {
        trim_tpl_stats(
            (*cpi).common.error,
            &raw mut (*cpi).extrc_tpl_gop_stats,
            extended_frame_count,
        );
        let codec_status: aom_codec_err_t = av1_extrc_send_tpl_stats(
            &raw mut (*cpi).ext_ratectrl,
            &raw mut (*cpi).extrc_tpl_gop_stats,
        ) as aom_codec_err_t;
        if codec_status as u32 != AOM_CODEC_OK as i32 as u32 {
            aom_internal_error(
                (*cpi).common.error,
                codec_status,
                b"av1_extrc_send_tpl_stats() failed\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    let mut frame_idx_0: i32 = tpl_gf_group_frames - 1;
    while frame_idx_0 >= (*cpi).gf_frame_index as i32 {
        if !(skip_tpl_for_frame(
            gf_group,
            frame_idx_0,
            gop_eval,
            approx_gop_eval,
            reduce_num_frames,
        ) != 0)
        {
            mc_flow_synthesizer(
                tpl_data,
                frame_idx_0,
                (*cm).mi_params.mi_rows,
                (*cm).mi_params.mi_cols,
            );
        }
        frame_idx_0 -= 1;
    }
    av1_configure_buffer_updates(
        cpi,
        &raw mut this_frame_params.refresh_frame,
        (*gf_group).update_type[(*cpi).gf_frame_index as usize],
        (*gf_group).update_type[(*cpi).gf_frame_index as usize],
        0,
    );
    (*cm).current_frame.frame_type = (*frame_params).frame_type;
    (*cm).show_frame = (*frame_params).show_frame;
    tpl_dealloc_temp_buffers(tpl_tmp_buffers);
    if approx_gop_eval == 0 {
        (*tpl_data).ready = 1;
    }
    if (*cpi).common.tiles.large_scale != 0 {
        return 0;
    }
    if (*gf_group).max_layer_depth_allowed == 0 {
        return 1;
    }
    if gop_eval == 0 {
        return 0;
    }
    if cfg!(debug_assertions) as i32 != 0 && !((*gf_group).arf_index >= 0) {
        crate::platform::ferrisma_assert_fail(
            b"gf_group->arf_index >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8 as *const core::ffi::c_char,
            2258 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"av1_tpl_setup_stats\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut beta: [f64; 2] = [0.0f64, 0.];
    let frame_idx_0_0: i32 = (*gf_group).arf_index;
    let frame_idx_1: i32 = if (tpl_gf_group_frames - 1) < (*gf_group).arf_index + 1 {
        tpl_gf_group_frames - 1
    } else {
        (*gf_group).arf_index + 1
    };
    beta[0] = get_frame_importance(tpl_data, frame_idx_0_0);
    beta[1] = get_frame_importance(tpl_data, frame_idx_1);
    return eval_gop_length(beta.as_mut_ptr(), gop_eval);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_tpl_rdmult_setup")]
pub unsafe extern "C-unwind" fn av1_tpl_rdmult_setup(cpi: *mut AV1_COMP) {
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let tpl_idx: i32 = (*cpi).gf_frame_index as i32;
    if cfg!(debug_assertions) as i32 != 0
        && !(!((*(*cpi).ppi).gf_group.size > 0) || tpl_idx < (*(*cpi).ppi).gf_group.size)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(cpi->ppi->gf_group.size > 0, tpl_idx < cpi->ppi->gf_group.size)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8 as *const core::ffi::c_char,
            2277 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"av1_tpl_rdmult_setup\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let tpl_data: *mut TplParams = &raw mut (*(*cpi).ppi).tpl_data;
    let tpl_frame: *const TplDepFrame =
        &raw mut *((*tpl_data).tpl_frame).offset(tpl_idx as isize) as *mut TplDepFrame;
    if (*tpl_frame).is_valid == 0 {
        return;
    }
    let tpl_stats: *const TplDepStats = (*tpl_frame).tpl_stats_ptr;
    let tpl_stride: i32 = (*tpl_frame).stride;
    let mi_cols_sr: i32 = av1_pixels_to_mi((*cm).superres_upscaled_width) as i32;
    let block_size: i32 = BLOCK_16X16 as i32 as i32;
    let num_mi_w: i32 = mi_size_wide[block_size as usize] as i32;
    let num_mi_h: i32 = mi_size_high[block_size as usize] as i32;
    let num_cols: i32 = (mi_cols_sr + num_mi_w - 1) / num_mi_w;
    let num_rows: i32 = ((*cm).mi_params.mi_rows + num_mi_h - 1) / num_mi_h;
    let c: f64 = 1.2f64;
    let step: i32 = 1 << (*tpl_data).tpl_stats_block_mis_log2 as i32;
    let mut row: i32 = 0;
    while row < num_rows {
        let mut col: i32 = 0;
        while col < num_cols {
            let mut intra_cost: f64 = 0.0f64;
            let mut mc_dep_cost: f64 = 0.0f64;
            let mut mi_row: i32 = row * num_mi_h;
            while mi_row < (row + 1) * num_mi_h {
                let mut mi_col: i32 = col * num_mi_w;
                while mi_col < (col + 1) * num_mi_w {
                    if !(mi_row >= (*cm).mi_params.mi_rows || mi_col >= mi_cols_sr) {
                        let this_stats: *const TplDepStats =
                            &*tpl_stats.offset((av1_tpl_ptr_pos
                                as unsafe extern "C-unwind" fn(i32, i32, i32, u8) -> i32)(
                                mi_row,
                                mi_col,
                                tpl_stride,
                                (*tpl_data).tpl_stats_block_mis_log2,
                            ) as isize) as *const TplDepStats;
                        let mc_dep_delta: i64 = ((*this_stats).mc_dep_rate
                            * (*tpl_frame).base_rdmult as i64
                            + (1 << 9 >> 1) as i64
                            >> 9)
                            + (*this_stats).mc_dep_dist * (1 << RDDIV_BITS) as i64;
                        intra_cost += ((*this_stats).recrf_dist << RDDIV_BITS) as f64;
                        mc_dep_cost +=
                            ((*this_stats).recrf_dist << RDDIV_BITS) as f64 + mc_dep_delta as f64;
                    }
                    mi_col += step;
                }
                mi_row += step;
            }
            let rk: f64 = intra_cost / mc_dep_cost;
            let index: i32 = row * num_cols + col;
            *((*cpi).tpl_rdmult_scaling_factors).offset(index as isize) = rk / (*cpi).rd.r0 + c;
            col += 1;
        }
        row += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_tpl_rdmult_setup_sb"
)]
pub unsafe extern "C-unwind" fn av1_tpl_rdmult_setup_sb(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    sb_size: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let gf_group: *mut GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    if cfg!(debug_assertions) as i32 != 0
        && !(!((*(*cpi).ppi).gf_group.size > 0)
            || ((*cpi).gf_frame_index as i32) < (*(*cpi).ppi).gf_group.size)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(cpi->ppi->gf_group.size > 0, cpi->gf_frame_index < cpi->ppi->gf_group.size)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8 as *const core::ffi::c_char,
            2328 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"av1_tpl_rdmult_setup_sb\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let tpl_idx: i32 = (*cpi).gf_frame_index as i32;
    let boost_index: i32 = if 15 < (*(*cpi).ppi).p_rc.gfu_boost / 100 {
        15
    } else {
        (*(*cpi).ppi).p_rc.gfu_boost / 100
    };
    let layer_depth: i32 = if (*gf_group).layer_depth[(*cpi).gf_frame_index as usize] < 6 {
        (*gf_group).layer_depth[(*cpi).gf_frame_index as usize]
    } else {
        6
    };
    let frame_type: FRAME_TYPE = (*cm).current_frame.frame_type;
    if tpl_idx >= MAX_TPL_FRAME_IDX {
        return;
    }
    let tpl_frame: *mut TplDepFrame =
        &raw mut *((*(*cpi).ppi).tpl_data.tpl_frame).offset(tpl_idx as isize) as *mut TplDepFrame;
    if (*tpl_frame).is_valid == 0 {
        return;
    }
    if is_frame_tpl_eligible(gf_group, (*cpi).gf_frame_index as u8) == 0 {
        return;
    }
    if (*cpi).oxcf.q_cfg.aq_mode as i32 != NO_AQ as i32 {
        return;
    }
    let mi_col_sr: i32 =
        coded_to_superres_mi(mi_col, (*cm).superres_scale_denominator as i32) as i32;
    let mi_cols_sr: i32 = av1_pixels_to_mi((*cm).superres_upscaled_width) as i32;
    let sb_mi_width_sr: i32 = coded_to_superres_mi(
        mi_size_wide[sb_size as usize] as i32,
        (*cm).superres_scale_denominator as i32,
    ) as i32;
    let bsize_base: i32 = BLOCK_16X16 as i32 as i32;
    let num_mi_w: i32 = mi_size_wide[bsize_base as usize] as i32;
    let num_mi_h: i32 = mi_size_high[bsize_base as usize] as i32;
    let num_cols: i32 = (mi_cols_sr + num_mi_w - 1) / num_mi_w;
    let num_rows: i32 = ((*cm).mi_params.mi_rows + num_mi_h - 1) / num_mi_h;
    let num_bcols: i32 = (sb_mi_width_sr + num_mi_w - 1) / num_mi_w;
    let num_brows: i32 = (mi_size_high[sb_size as usize] as i32 + num_mi_h - 1) / num_mi_h;
    let mut row: i32 = 0;
    let mut col: i32 = 0;
    let mut base_block_count: f64 = 0.0f64;
    let mut log_sum: f64 = 0.0f64;
    row = mi_row / num_mi_w;
    while row < num_rows && row < mi_row / num_mi_w + num_brows {
        col = mi_col_sr / num_mi_h;
        while col < num_cols && col < mi_col_sr / num_mi_h + num_bcols {
            let index: i32 = row * num_cols + col;
            log_sum += log(*((*cpi).tpl_rdmult_scaling_factors).offset(index as isize));
            base_block_count += 1.0f64;
            col += 1;
        }
        row += 1;
    }
    let quant_params: *const CommonQuantParams = &raw mut (*cm).quant_params;
    let orig_qindex_rdmult: i32 = (*quant_params).base_qindex + (*quant_params).y_dc_delta_q;
    let orig_rdmult: i32 = av1_compute_rd_mult(
        orig_qindex_rdmult,
        (*(*cm).seq_params).bit_depth,
        (*(*cpi).ppi).gf_group.update_type[(*cpi).gf_frame_index as usize],
        layer_depth,
        boost_index,
        frame_type,
        (*cpi).oxcf.q_cfg.use_fixed_qp_offsets,
        is_stat_consumption_stage(cpi),
        (*cpi).oxcf.tune_cfg.tuning,
        (*cpi).oxcf.mode,
    ) as i32;
    let new_qindex_rdmult: i32 =
        (*quant_params).base_qindex + (*x).rdmult_delta_qindex + (*quant_params).y_dc_delta_q;
    let new_rdmult: i32 = av1_compute_rd_mult(
        new_qindex_rdmult,
        (*(*cm).seq_params).bit_depth,
        (*(*cpi).ppi).gf_group.update_type[(*cpi).gf_frame_index as usize],
        layer_depth,
        boost_index,
        frame_type,
        (*cpi).oxcf.q_cfg.use_fixed_qp_offsets,
        is_stat_consumption_stage(cpi),
        (*cpi).oxcf.tune_cfg.tuning,
        (*cpi).oxcf.mode,
    ) as i32;
    let scaling_factor: f64 = new_rdmult as f64 / orig_rdmult as f64;
    let mut scale_adj: f64 = log(scaling_factor) - log_sum / base_block_count;
    scale_adj = exp_bounded(scale_adj);
    row = mi_row / num_mi_w;
    while row < num_rows && row < mi_row / num_mi_w + num_brows {
        col = mi_col_sr / num_mi_h;
        while col < num_cols && col < mi_col_sr / num_mi_h + num_bcols {
            let index_0: i32 = row * num_cols + col;
            *((*(*cpi).ppi).tpl_sb_rdmult_scaling_factors).offset(index_0 as isize) =
                scale_adj * *((*cpi).tpl_rdmult_scaling_factors).offset(index_0 as isize);
            col += 1;
        }
        row += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_exponential_entropy"
)]
pub unsafe extern "C-unwind" fn av1_exponential_entropy(q_step: f64, mut b: f64) -> f64 {
    b = if b > 0.0000001f64 { b } else { 0.0000001f64 };
    let z: f64 = fmax(exp_bounded(-q_step / b), TPL_EPSILON);
    return -log2(1 as f64 - z) - z * log2(z) / (1 as f64 - z);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_laplace_entropy")]
pub unsafe extern "C-unwind" fn av1_laplace_entropy(
    q_step: f64,
    mut b: f64,
    zero_bin_ratio: f64,
) -> f64 {
    b = if b > 0.0000001f64 { b } else { 0.0000001f64 };
    let z: f64 = fmax(
        exp_bounded(-zero_bin_ratio / 2 as f64 * q_step / b),
        TPL_EPSILON,
    );
    let h: f64 = av1_exponential_entropy(q_step, b);
    let r: f64 = -(1 as f64 - z) * log2(1 as f64 - z) - z * log2(z) + z * (h + 1 as f64);
    return r;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_estimate_coeff_entropy"
)]
pub unsafe extern "C-unwind" fn av1_estimate_coeff_entropy(
    q_step: f64,
    mut b: f64,
    zero_bin_ratio: f64,
    qcoeff: i32,
) -> f64 {
    b = if b > 0.0000001f64 { b } else { 0.0000001f64 };
    let abs_qcoeff: i32 = abs(qcoeff);
    let z0: f64 = fmax(
        exp_bounded(-zero_bin_ratio / 2 as f64 * q_step / b),
        TPL_EPSILON,
    );
    if abs_qcoeff == 0 {
        let r: f64 = -log2(1 as f64 - z0);
        return r;
    } else {
        let z: f64 = fmax(exp_bounded(-q_step / b), TPL_EPSILON);
        let r_0: f64 = 1 as f64 - log2(z0) - log2(1 as f64 - z) - (abs_qcoeff - 1) as f64 * log2(z);
        return r_0;
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_tpl_get_qstep_ratio"
)]
pub unsafe extern "C-unwind" fn av1_tpl_get_qstep_ratio(
    tpl_data: *const TplParams,
    gf_frame_index: i32,
) -> f64 {
    if av1_tpl_stats_ready(tpl_data, gf_frame_index) == 0 {
        return 1 as f64;
    }
    let frame_importance: f64 = get_frame_importance(tpl_data, gf_frame_index) as f64;
    return sqrt(1 as f64 / frame_importance);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_q_index_from_qstep_ratio"
)]
pub unsafe extern "C-unwind" fn av1_get_q_index_from_qstep_ratio(
    leaf_qindex: i32,
    qstep_ratio: f64,
    bit_depth: aom_bit_depth_t,
) -> i32 {
    let leaf_qstep: f64 = av1_dc_quant_QTX(leaf_qindex, 0, bit_depth) as f64;
    let target_qstep: f64 = leaf_qstep * qstep_ratio;
    let mut qindex: i32 = leaf_qindex;
    if qstep_ratio < 1.0f64 {
        qindex = leaf_qindex;
        while qindex > 0 {
            let qstep: f64 = av1_dc_quant_QTX(qindex, 0, bit_depth) as f64;
            if qstep <= target_qstep {
                break;
            }
            qindex -= 1;
        }
    } else {
        qindex = leaf_qindex;
        while qindex < MAXQ {
            let qstep_0: f64 = av1_dc_quant_QTX(qindex, 0, bit_depth) as f64;
            if qstep_0 >= target_qstep {
                break;
            }
            qindex += 1;
        }
    }
    return qindex;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_tpl_get_q_index")]
pub unsafe extern "C-unwind" fn av1_tpl_get_q_index(
    tpl_data: *const TplParams,
    gf_frame_index: i32,
    leaf_qindex: i32,
    bit_depth: aom_bit_depth_t,
) -> i32 {
    let qstep_ratio: f64 = av1_tpl_get_qstep_ratio(tpl_data, gf_frame_index) as f64;
    return av1_get_q_index_from_qstep_ratio(leaf_qindex, qstep_ratio, bit_depth);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_compute_mv_difference"
)]
pub unsafe extern "C-unwind" fn av1_compute_mv_difference(
    tpl_frame: *const TplDepFrame,
    row: i32,
    col: i32,
    step: i32,
    tpl_stride: i32,
    right_shift: i32,
) -> int_mv {
    let mut tpl_stats: *const TplDepStats =
        &raw mut *((*tpl_frame).tpl_stats_ptr).offset((av1_tpl_ptr_pos
            as unsafe extern "C-unwind" fn(i32, i32, i32, u8) -> i32)(
            row,
            col,
            tpl_stride,
            right_shift as u8,
        ) as isize) as *mut TplDepStats;
    let current_mv: int_mv = (*tpl_stats).mv[(*tpl_stats).ref_frame_index[0] as usize];
    let current_mv_magnitude: i32 =
        abs(current_mv.as_mv.row as i32) + abs(current_mv.as_mv.col as i32);
    let mut up_error: i32 = i32::MAX;
    let mut up_mv_diff: int_mv = int_mv { as_int: 0 };
    if row - step >= 0 {
        tpl_stats = &raw mut *((*tpl_frame).tpl_stats_ptr).offset((av1_tpl_ptr_pos
            as unsafe extern "C-unwind" fn(i32, i32, i32, u8) -> i32)(
            row - step,
            col,
            tpl_stride,
            right_shift as u8,
        ) as isize) as *mut TplDepStats;
        up_mv_diff = (*tpl_stats).mv[(*tpl_stats).ref_frame_index[0] as usize];
        up_mv_diff.as_mv.row = (current_mv.as_mv.row as i32 - up_mv_diff.as_mv.row as i32) as i16;
        up_mv_diff.as_mv.col = (current_mv.as_mv.col as i32 - up_mv_diff.as_mv.col as i32) as i16;
        up_error = abs(up_mv_diff.as_mv.row as i32) + abs(up_mv_diff.as_mv.col as i32);
    }
    let mut left_error: i32 = i32::MAX;
    let mut left_mv_diff: int_mv = int_mv { as_int: 0 };
    if col - step >= 0 {
        tpl_stats = &raw mut *((*tpl_frame).tpl_stats_ptr).offset((av1_tpl_ptr_pos
            as unsafe extern "C-unwind" fn(i32, i32, i32, u8) -> i32)(
            row,
            col - step,
            tpl_stride,
            right_shift as u8,
        ) as isize) as *mut TplDepStats;
        left_mv_diff = (*tpl_stats).mv[(*tpl_stats).ref_frame_index[0] as usize];
        left_mv_diff.as_mv.row =
            (current_mv.as_mv.row as i32 - left_mv_diff.as_mv.row as i32) as i16;
        left_mv_diff.as_mv.col =
            (current_mv.as_mv.col as i32 - left_mv_diff.as_mv.col as i32) as i16;
        left_error = abs(left_mv_diff.as_mv.row as i32) + abs(left_mv_diff.as_mv.col as i32);
    }
    if up_error < left_error && up_error < current_mv_magnitude {
        return up_mv_diff;
    } else if left_error < up_error && left_error < current_mv_magnitude {
        return left_mv_diff;
    }
    return current_mv;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_tpl_compute_frame_mv_entropy"
)]
pub unsafe extern "C-unwind" fn av1_tpl_compute_frame_mv_entropy(
    tpl_frame: *const TplDepFrame,
    right_shift: u8,
) -> f64 {
    if (*tpl_frame).is_valid == 0 {
        return 0 as f64;
    }
    let mut count_row: [i32; 500] = [0; 500];
    let mut count_col: [i32; 500] = [0; 500];
    let mut n: i32 = 0;
    let tpl_stride: i32 = (*tpl_frame).stride;
    let step: i32 = 1 << right_shift as i32;
    let mut row: i32 = 0;
    while row < (*tpl_frame).mi_rows {
        let mut col: i32 = 0;
        while col < (*tpl_frame).mi_cols {
            let mv: int_mv = av1_compute_mv_difference(
                tpl_frame,
                row,
                col,
                step,
                tpl_stride,
                right_shift as i32,
            );
            count_row[clamp(mv.as_mv.row as i32, 0, 499) as usize] += 1;
            count_col[clamp(mv.as_mv.row as i32, 0, 499) as usize] += 1;
            n += 1;
            col += step;
        }
        row += step;
    }
    let mut rate_row: f64 = 0 as f64;
    let mut rate_col: f64 = 0 as f64;
    let mut i: i32 = 0;
    while i < 500 {
        if count_row[i as usize] != 0 {
            let p: f64 = count_row[i as usize] as f64 / n as f64;
            rate_row += count_row[i as usize] as f64 * -log2(p);
        }
        if count_col[i as usize] != 0 {
            let p_0: f64 = count_col[i as usize] as f64 / n as f64;
            rate_col += count_col[i as usize] as f64 * -log2(p_0);
        }
        i += 1;
    }
    return rate_row + rate_col;
}
