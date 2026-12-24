/*
 * Copyright (c) 2020, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/encoder/motion_search_facade.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::av1::common::reconinter::{
    av1_get_compound_type_mask, av1_setup_dst_planes, av1_setup_pre_planes,
};
use crate::av1::common::scale::av1_setup_scale_factors_for_frame;
use crate::av1::encoder::encodeframe::av1_setup_src_planes;
use crate::av1::encoder::encodemv::{av1_get_ref_mv, av1_get_ref_mv_from_stack};
use crate::av1::encoder::mcomp::{
    av1_find_best_obmc_sub_pixel_tree_up, av1_full_pixel_search, av1_init_motion_compensation,
    av1_init_search_range, av1_make_default_fullpel_ms_params, av1_make_default_subpel_ms_params,
    av1_mv_bit_cost, av1_obmc_full_pixel_search, av1_refining_search_8p_c,
};
use crate::av1::encoder::rd::av1_get_scaled_ref_frame;
use crate::av1::encoder::reconinter_enc::{
    av1_enc_build_inter_predictor, av1_enc_build_one_inter_predictor,
};
use crate::av1::encoder::tx_search::av1_estimate_txfm_yrd;
use crate::av1::encoder::types::*;
use crate::platform::libm::qsort;
use crate::types::*;
use libc::{abs, memset};

#[derive(Copy, Clone)]
#[repr(C)]
pub struct cand_mv_t {
    pub fmv: int_mv,
    pub weight: i32,
}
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
static kZeroMv: MV = {
    let init = mv { row: 0, col: 0 };
    init
};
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
unsafe extern "C-unwind" fn convert_fullmv_to_mv(mv: *mut int_mv) {
    (*mv).as_mv = get_mv_from_fullmv(&raw mut (*mv).as_fullmv);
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
extern "C-unwind" fn is_inter_compound_mode(mode: PREDICTION_MODE) -> i32 {
    return (mode as i32 >= COMP_INTER_MODE_START as i32
        && (mode as i32) < COMP_INTER_MODE_END as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn compound_ref1_mode(mode: PREDICTION_MODE) -> PREDICTION_MODE {
    static lut: [PREDICTION_MODE; 25] = [
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        NEARESTMV as i32 as PREDICTION_MODE,
        NEARMV as i32 as PREDICTION_MODE,
        NEWMV as i32 as PREDICTION_MODE,
        NEARESTMV as i32 as PREDICTION_MODE,
        NEWMV as i32 as PREDICTION_MODE,
        NEARMV as i32 as PREDICTION_MODE,
        GLOBALMV as i32 as PREDICTION_MODE,
        NEWMV as i32 as PREDICTION_MODE,
    ];
    if cfg!(debug_assertions) as i32 != 0
        && !((::core::mem::size_of::<[PREDICTION_MODE; 25]>() as usize)
            .wrapping_div(::core::mem::size_of::<PREDICTION_MODE>() as usize) as i32
            == MB_MODE_COUNT as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"NELEMENTS(lut) == MB_MODE_COUNT\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            146 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"compound_ref1_mode\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && is_inter_compound_mode(mode) == 0 {
        crate::platform::ferrisma_assert_fail(
            b"is_inter_compound_mode(mode)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            147 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"compound_ref1_mode\0"))
                .as_ptr(),
        );
    } else {
    };
    return lut[mode as usize];
}
#[inline]
unsafe extern "C-unwind" fn has_second_ref(mbmi: *const MB_MODE_INFO) -> i32 {
    return ((*mbmi).ref_frame[1] as i32 > INTRA_FRAME as i32) as i32;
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
unsafe extern "C-unwind" fn get_buf_by_bd(xd: *const MACROBLOCKD, buf16: *mut u8) -> *mut u8 {
    return if (*(*xd).cur_buf).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        (buf16 as usize >> 1) as *mut u8
    } else {
        buf16
    };
}
#[inline]
unsafe extern "C-unwind" fn is_interintra_mode(mbmi: *const MB_MODE_INFO) -> i32 {
    return ((*mbmi).ref_frame[0] as i32 > INTRA_FRAME as i32
        && (*mbmi).ref_frame[1] as i32 == INTRA_FRAME as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn frame_is_intra_only(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).current_frame.frame_type as i32 == KEY_FRAME as i32
        || (*cm).current_frame.frame_type as i32 == INTRA_ONLY_FRAME as i32) as i32;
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
unsafe extern "C-unwind" fn init_interp_filter_params(
    interp_filter_params: *mut *const InterpFilterParams,
    filter: *const InterpFilters,
    block_width: i32,
    block_height: i32,
    is_intrabc: i32,
) {
    if is_intrabc as core::ffi::c_long != 0 {
        let fresh1 = &raw mut *interp_filter_params.offset(0);
        *fresh1 = &raw const av1_intrabc_filter_params;
        let fresh2 = &raw mut *interp_filter_params.offset(1);
        *fresh2 = &raw const av1_intrabc_filter_params;
    } else {
        let fresh3 = &raw mut *interp_filter_params.offset(0);
        *fresh3 = av1_get_interp_filter_params_with_block_size(
            (*filter).x_filter as InterpFilter,
            block_width,
        );
        let fresh4 = &raw mut *interp_filter_params.offset(1);
        *fresh4 = av1_get_interp_filter_params_with_block_size(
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
unsafe extern "C-unwind" fn av1_init_rd_stats(rd_stats: *mut RD_STATS) {
    (*rd_stats).rate = 0;
    (*rd_stats).dist = 0 as i64;
    (*rd_stats).rdcost = 0 as i64;
    (*rd_stats).sse = 0 as i64;
    (*rd_stats).skip_txfm = 1 as u8;
    (*rd_stats).zero_rate = 0;
}
#[inline]
unsafe extern "C-unwind" fn av1_set_ms_compound_refs(
    ms_buffers: *mut MSBuffers,
    second_pred: *const u8,
    mask: *const u8,
    mask_stride: i32,
    invert_mask: i32,
) {
    (*ms_buffers).second_pred = second_pred;
    (*ms_buffers).mask = mask;
    (*ms_buffers).mask_stride = mask_stride;
    (*ms_buffers).inv_mask = invert_mask;
}
static search_method_lookup: [SEARCH_METHODS; 9] = [
    DIAMOND as i32 as SEARCH_METHODS,
    NSTEP as i32 as SEARCH_METHODS,
    NSTEP_8PT as i32 as SEARCH_METHODS,
    CLAMPED_DIAMOND as i32 as SEARCH_METHODS,
    HEX as i32 as SEARCH_METHODS,
    BIGDIA as i32 as SEARCH_METHODS,
    BIGDIA as i32 as SEARCH_METHODS,
    BIGDIA as i32 as SEARCH_METHODS,
    BIGDIA as i32 as SEARCH_METHODS,
];
#[inline]
unsafe extern "C-unwind" fn av1_refresh_search_site_config(
    ss_cfg_buf: *mut search_site_config,
    mut search_method: SEARCH_METHODS,
    ref_stride: i32,
) {
    let level: i32 = (search_method as i32 == NSTEP_8PT as i32
        || search_method as i32 == CLAMPED_DIAMOND as i32) as i32;
    search_method = search_method_lookup[search_method as usize];
    (av1_init_motion_compensation[search_method as usize]).expect("non-null function pointer")(
        &raw mut *ss_cfg_buf.offset(search_method as isize),
        ref_stride,
        level,
    );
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
unsafe extern "C-unwind" fn av1_set_mv_limits(
    mi_params: *const CommonModeInfoParams,
    mv_limits: *mut FullMvLimits,
    mi_row: i32,
    mi_col: i32,
    mi_height: i32,
    mi_width: i32,
    border: i32,
) {
    av1_set_mv_row_limits(mi_params, mv_limits, mi_row, mi_height, border);
    av1_set_mv_col_limits(mi_params, mv_limits, mi_col, mi_width, border);
}
#[inline]
unsafe extern "C-unwind" fn av1_set_fractional_mv(fractional_best_mv: *mut int_mv) {
    let mut z: i32 = 0;
    while z < 3 {
        (*fractional_best_mv.offset(z as isize)).as_int = INVALID_MV as u32;
        z += 1;
    }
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
unsafe extern "C-unwind" fn get_ref_frame_yv12_buf(
    cm: *const AV1_COMMON,
    ref_frame: MV_REFERENCE_FRAME,
) -> *const YV12_BUFFER_CONFIG {
    let buf: *const RefCntBuffer = get_ref_frame_buf(cm, ref_frame);
    return if !buf.is_null() {
        &(*buf).buf
    } else {
        0 as *const YV12_BUFFER_CONFIG
    };
}
#[inline]
unsafe extern "C-unwind" fn set_ref_ptrs(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    ref0: MV_REFERENCE_FRAME,
    ref1: MV_REFERENCE_FRAME,
) {
    (*xd).block_ref_scale_factors[0] = get_ref_scale_factors_const(
        cm,
        (if ref0 as i32 >= LAST_FRAME as i32 {
            ref0 as i32
        } else {
            1
        }) as MV_REFERENCE_FRAME,
    );
    (*xd).block_ref_scale_factors[1] = get_ref_scale_factors_const(
        cm,
        (if ref1 as i32 >= LAST_FRAME as i32 {
            ref1 as i32
        } else {
            1
        }) as MV_REFERENCE_FRAME,
    );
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
#[inline]
unsafe extern "C-unwind" fn av1_get_search_site_config(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    mut search_method: SEARCH_METHODS,
) -> *const search_site_config {
    let ref_stride: i32 = (*x).e_mbd.plane[0].pre[0].stride;
    let mv_search_params: *const MotionVectorSearchParams = &(*cpi).mv_search_params;
    if ref_stride
        == (*((*mv_search_params).search_site_cfg[SS_CFG_SRC as i32 as usize]).as_ptr()).stride
    {
        return ((*mv_search_params).search_site_cfg[SS_CFG_SRC as i32 as usize]).as_ptr();
    } else if ref_stride
        == (*((*mv_search_params).search_site_cfg[SS_CFG_LOOKAHEAD as i32 as usize]).as_ptr())
            .stride
    {
        return ((*mv_search_params).search_site_cfg[SS_CFG_LOOKAHEAD as i32 as usize]).as_ptr();
    }
    search_method = search_method_lookup[search_method as usize];
    if cfg!(debug_assertions) as i32 != 0
        && !(search_method_lookup[search_method as usize] as i32 == search_method as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"search_method_lookup[search_method] == search_method && \"The search_method_lookup table should be idempotent.\"\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/motion_search_facade.h\0" as *const u8
                as *const core::ffi::c_char,
            88 as u32,
            (::core::mem::transmute::<
                [u8; 27],
                [core::ffi::c_char; 27],
            >(*b"av1_get_search_site_config\0"))
                .as_ptr(),
        );
    } else {
    };
    if ref_stride != (*x).search_site_cfg_buf[search_method as usize].stride {
        av1_refresh_search_site_config(
            ((*x).search_site_cfg_buf).as_mut_ptr(),
            search_method,
            ref_stride,
        );
    }
    return ((*x).search_site_cfg_buf).as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_faster_search_method(
    search_method: SEARCH_METHODS,
) -> SEARCH_METHODS {
    match search_method as i32 {
        1 => return DIAMOND as i32 as SEARCH_METHODS,
        2 => return DIAMOND as i32 as SEARCH_METHODS,
        0 => return BIGDIA as i32 as SEARCH_METHODS,
        3 => return BIGDIA as i32 as SEARCH_METHODS,
        5 => return HEX as i32 as SEARCH_METHODS,
        4 => return FAST_DIAMOND as i32 as SEARCH_METHODS,
        6 => return VFAST_DIAMOND as i32 as SEARCH_METHODS,
        7 => return FAST_BIGDIA as i32 as SEARCH_METHODS,
        8 => return VFAST_DIAMOND as i32 as SEARCH_METHODS,
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"Invalid search method!\"\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/motion_search_facade.h\0" as *const u8
                        as *const core::ffi::c_char,
                    115 as u32,
                    (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                        *b"av1_get_faster_search_method\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            return DIAMOND as i32 as SEARCH_METHODS;
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn av1_get_default_mv_search_method(
    x: *const MACROBLOCK,
    mv_sf: *const MV_SPEED_FEATURES,
    bsize: BLOCK_SIZE,
) -> SEARCH_METHODS {
    let mut search_method: SEARCH_METHODS = (*mv_sf).search_method;
    let sf_blk_search_method: i32 = (*mv_sf).use_bsize_dependent_search_method;
    let min_dim: i32 =
        if (block_size_wide[bsize as usize] as i32) < block_size_high[bsize as usize] as i32 {
            block_size_wide[bsize as usize] as i32
        } else {
            block_size_high[bsize as usize] as i32
        };
    let qband: i32 = (*x).qindex >> QINDEX_BITS - 2;
    let min_dim_th: [i32; 4] = [128, 64, 32, 16];
    let mut use_faster_search_method: bool = 0 != 0;
    if sf_blk_search_method >= 1 && sf_blk_search_method <= 3 {
        use_faster_search_method = min_dim >= min_dim_th[(sf_blk_search_method - 1) as usize];
    } else if sf_blk_search_method == 4 {
        use_faster_search_method = min_dim >= min_dim_th[(sf_blk_search_method - 1) as usize]
            && (*x).content_state_sb.source_sad_nonrd as u32 <= kMedSad as i32 as u32
            && qband < 3;
    }
    if use_faster_search_method {
        search_method = av1_get_faster_search_method(search_method);
    }
    return search_method;
}
#[inline]
unsafe extern "C-unwind" fn set_offsets_for_motion_search(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let mi_params: *const CommonModeInfoParams = &(*cm).mi_params;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mi_width: i32 = mi_size_wide[bsize as usize] as i32;
    let mi_height: i32 = mi_size_high[bsize as usize] as i32;
    set_mode_info_offsets(
        &(*cpi).common.mi_params,
        &(*cpi).mbmi_ext_info,
        x,
        xd,
        mi_row,
        mi_col,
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
    av1_set_mv_limits(
        mi_params,
        &raw mut (*x).mv_limits,
        mi_row,
        mi_col,
        mi_height,
        mi_width,
        (*cpi).oxcf.border_in_pixels,
    );
    set_plane_n4(xd, mi_width, mi_height, num_planes);
    (*xd).mi_row = mi_row;
    (*xd).mi_col = mi_col;
    if cfg!(debug_assertions) as i32 != 0
        && !(mi_col & mi_width - 1 == 0 && mi_row & mi_height - 1 == 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"!(mi_col & (mi_width - 1)) && !(mi_row & (mi_height - 1))\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/partition_strategy.h\0" as *const u8
                as *const core::ffi::c_char,
            154 as u32,
            (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                *b"set_offsets_for_motion_search\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*xd).mb_to_top_edge = -(mi_row * (1 << 2) * 8);
    (*xd).mb_to_bottom_edge = ((*mi_params).mi_rows - mi_height - mi_row) * (1 << 2) * 8;
    (*xd).mb_to_left_edge = -(mi_col * (1 << 2) * 8);
    (*xd).mb_to_right_edge = ((*mi_params).mi_cols - mi_width - mi_col) * (1 << 2) * 8;
    av1_setup_src_planes(
        x as *mut macroblock,
        (*cpi).source,
        mi_row,
        mi_col,
        num_planes,
        bsize,
    );
}
unsafe extern "C-unwind" fn compare_weight(
    a: *const core::ffi::c_void,
    b: *const core::ffi::c_void,
) -> i32 {
    let diff: i32 = (*(a as *mut cand_mv_t)).weight - (*(b as *mut cand_mv_t)).weight;
    if diff < 0 {
        return 1;
    } else if diff > 0 {
        return -1;
    }
    return 0;
}
unsafe extern "C-unwind" fn use_fine_search_interval(cpi: *const AV1_COMP) -> i32 {
    return ((*cpi).is_screen_content_type != 0
        && (*(*cpi).ppi).gf_group.update_type[(*cpi).gf_frame_index as usize] as i32
            == ARF_UPDATE as i32
        && (*cpi).oxcf.speed <= 2) as i32;
}
#[inline]
unsafe extern "C-unwind" fn get_mv_candidate_from_tpl(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    bsize: BLOCK_SIZE,
    ref_0: i32,
    cand: *mut cand_mv_t,
    cand_count: *mut i32,
    total_cand_weight: *mut i32,
) {
    let sb_enc: *const SuperBlockEnc = &(*x).sb_enc;
    if (*sb_enc).tpl_data_count == 0 {
        return;
    }
    let cm: *const AV1_COMMON = &(*cpi).common;
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let mi_row: i32 = (*xd).mi_row;
    let mi_col: i32 = (*xd).mi_col;
    let tpl_bsize: BLOCK_SIZE =
        convert_length_to_bsize((*(*cpi).ppi).tpl_data.tpl_bsize_1d as i32) as BLOCK_SIZE;
    let tplw: i32 = mi_size_wide[tpl_bsize as usize] as i32;
    let tplh: i32 = mi_size_high[tpl_bsize as usize] as i32;
    let nw: i32 = mi_size_wide[bsize as usize] as i32 / tplw;
    let nh: i32 = mi_size_high[bsize as usize] as i32 / tplh;
    if nw >= 1 && nh >= 1 {
        let of_h: i32 = mi_row % mi_size_high[(*(*cm).seq_params).sb_size as usize] as i32;
        let of_w: i32 = mi_col % mi_size_wide[(*(*cm).seq_params).sb_size as usize] as i32;
        let start: i32 = of_h / tplh * (*sb_enc).tpl_stride + of_w / tplw;
        let mut valid: i32 = 1;
        (*cand.offset(0)).weight = nw * nh;
        let mut k: i32 = 0;
        while k < nh {
            let mut l: i32 = 0;
            while l < nw {
                let mv: int_mv = (*sb_enc).tpl_mv[(start + k * (*sb_enc).tpl_stride + l) as usize]
                    [(ref_0 - LAST_FRAME as i32) as usize];
                if mv.as_int == INVALID_MV as u32 {
                    valid = 0;
                    break;
                } else {
                    let fmv: FULLPEL_MV = {
                        let init = fullpel_mv {
                            row: (mv.as_mv.row as i32 + 3 + (mv.as_mv.row as i32 >= 0) as i32 >> 3)
                                as i16,
                            col: (mv.as_mv.col as i32 + 3 + (mv.as_mv.col as i32 >= 0) as i32 >> 3)
                                as i16,
                        };
                        init
                    };
                    let mut unique: i32 = 1;
                    let mut m: i32 = 0;
                    while m < *cand_count {
                        if fmv.row as i32 + 3 + (fmv.row as i32 >= 0) as i32 >> 3
                            == (*cand.offset(m as isize)).fmv.as_fullmv.row as i32
                                + 3
                                + ((*cand.offset(m as isize)).fmv.as_fullmv.row as i32 >= 0) as i32
                                >> 3
                            && fmv.col as i32 + 3 + (fmv.col as i32 >= 0) as i32 >> 3
                                == (*cand.offset(m as isize)).fmv.as_fullmv.col as i32
                                    + 3
                                    + ((*cand.offset(m as isize)).fmv.as_fullmv.col as i32 >= 0)
                                        as i32
                                    >> 3
                        {
                            unique = 0;
                            let fresh5 = &raw mut (*cand.offset(m as isize)).weight;
                            *fresh5 += 1;
                            break;
                        } else {
                            m += 1;
                        }
                    }
                    if unique != 0 {
                        (*cand.offset(*cand_count as isize)).fmv.as_fullmv = fmv;
                        (*cand.offset(*cand_count as isize)).weight = 1;
                        *cand_count += 1;
                    }
                    l += 1;
                }
            }
            if valid == 0 {
                break;
            }
            k += 1;
        }
        if valid != 0 {
            *total_cand_weight = 2 * nh * nw;
            if *cand_count > 2 {
                qsort(
                    cand as *mut core::ffi::c_void,
                    *cand_count as usize,
                    ::core::mem::size_of::<cand_mv_t>() as usize,
                    Some(compare_weight),
                );
            }
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_single_motion_search"
)]
pub unsafe extern "C-unwind" fn av1_single_motion_search(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    ref_idx: i32,
    rate_mv: *mut i32,
    search_range: i32,
    mode_info: *mut inter_mode_info,
    best_mv: *mut int_mv,
    args: *mut HandleInterModeArgs,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let cm: *const AV1_COMMON = &(*cpi).common;
    let mv_search_params: *const MotionVectorSearchParams = &(*cpi).mv_search_params;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let mut backup_yv12: [buf_2d; 3] = [
        {
            let init = buf_2d {
                buf: 0 as *mut u8,
                buf0: 0 as *mut u8,
                width: 0,
                height: 0,
                stride: 0,
            };
            init
        },
        buf_2d {
            buf: 0 as *mut u8,
            buf0: 0 as *mut u8,
            width: 0,
            height: 0,
            stride: 0,
        },
        buf_2d {
            buf: 0 as *mut u8,
            buf0: 0 as *mut u8,
            width: 0,
            height: 0,
            stride: 0,
        },
    ];
    let mut bestsme: i32 = i32::MAX;
    let ref_0: i32 = (*mbmi).ref_frame[ref_idx as usize] as i32;
    let scaled_ref_frame: *const YV12_BUFFER_CONFIG =
        av1_get_scaled_ref_frame(cpi as *const AV1_COMP, ref_0);
    let mi_row: i32 = (*xd).mi_row;
    let mi_col: i32 = (*xd).mi_col;
    let mv_costs: *const MvCosts = (*x).mv_costs;
    if !scaled_ref_frame.is_null() {
        let mut i: i32 = 0;
        while i < num_planes {
            backup_yv12[i as usize] = (*xd).plane[i as usize].pre[ref_idx as usize];
            i += 1;
        }
        av1_setup_pre_planes(
            xd,
            ref_idx,
            scaled_ref_frame,
            mi_row,
            mi_col,
            0 as *const scale_factors,
            num_planes,
        );
    }
    let mut step_param: i32 = 0;
    if (*cpi).sf.mv_sf.auto_mv_step_size != 0 && (*cm).show_frame != 0 {
        step_param = (av1_init_search_range((*x).max_mv_context[ref_0 as usize] as i32)
            + (*mv_search_params).mv_step_param)
            / 2;
    } else {
        step_param = (*mv_search_params).mv_step_param;
    }
    let ref_mv: MV = (av1_get_ref_mv(x, ref_idx)).as_mv as MV;
    let mut start_mv: FULLPEL_MV = fullpel_mv { row: 0, col: 0 };
    if (*mbmi).motion_mode as i32 != SIMPLE_TRANSLATION as i32 {
        start_mv = get_fullmv_from_mv(&raw mut (*((*mbmi).mv).as_mut_ptr().offset(0)).as_mv);
    } else {
        start_mv = get_fullmv_from_mv(&ref_mv);
    }
    let fullpel_ref_mv: FULLPEL_MV = start_mv;
    let mut cand: [cand_mv_t; 65] = [cand_mv_t {
        fmv: int_mv { as_int: 0 },
        weight: 0,
    }; 65];
    memset(
        &raw mut cand as *mut [cand_mv_t; 65] as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[cand_mv_t; 65]>() as usize,
    );
    cand[0].fmv.as_fullmv = start_mv;
    let mut cnt: i32 = 1;
    let mut total_weight: i32 = 0;
    if (*cpi).sf.mv_sf.full_pixel_search_level == 0
        && (*mbmi).motion_mode as i32 == SIMPLE_TRANSLATION as i32
    {
        get_mv_candidate_from_tpl(
            cpi,
            x,
            bsize,
            ref_0,
            cand.as_mut_ptr(),
            &raw mut cnt,
            &raw mut total_weight,
        );
    }
    let cand_cnt: i32 = if 2 < cnt { 2 } else { cnt };
    if (*cpi).sf.mv_sf.skip_fullpel_search_using_startmv_refmv != 0
        && (*mbmi).motion_mode as i32 == SIMPLE_TRANSLATION as i32
    {
        let mut cand_idx: i32 = 0;
        while cand_idx < cand_cnt {
            let fmv_cand: *mut int_mv = &raw mut (*cand.as_mut_ptr().offset(cand_idx as isize)).fmv;
            let mut skip_cand_mv: i32 = 0;
            let mut stack_idx: i32 = 0;
            while stack_idx < (*args).start_mv_cnt {
                let mut this_ref_mv_idx: u8 = (*args).ref_mv_idx_stack[stack_idx as usize];
                let this_newmv_valid: i32 = (*((*args).single_newmv_valid)
                    .offset(this_ref_mv_idx as isize))[ref_0 as usize];
                if !(this_newmv_valid == 0 && this_ref_mv_idx as i32 != (*mbmi).ref_mv_idx() as i32)
                {
                    let fmv_stack: *const FULLPEL_MV = &raw mut *((*args).start_mv_stack)
                        .as_mut_ptr()
                        .offset(stack_idx as isize)
                        as *mut FULLPEL_MV;
                    let start_mv_row_diff: i32 =
                        abs((*fmv_stack).row as i32 - (*fmv_cand).as_fullmv.row as i32) as i32;
                    let start_mv_col_diff: i32 =
                        abs((*fmv_stack).col as i32 - (*fmv_cand).as_fullmv.col as i32) as i32;
                    if (*mbmi).mode as i32 == NEAR_NEWMV as i32
                        || (*mbmi).mode as i32 == NEW_NEARMV as i32
                    {
                        if cfg!(debug_assertions) as i32 != 0 && has_second_ref(mbmi) == 0 {
                            crate::platform::ferrisma_assert_fail(
                                b"has_second_ref(mbmi)\0" as *const u8 as *const core::ffi::c_char,
                                b"upstream/aom/av1/encoder/motion_search_facade.c\0" as *const u8
                                    as *const core::ffi::c_char,
                                209 as u32,
                                (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                                    *b"av1_single_motion_search\0",
                                ))
                                .as_ptr(),
                            );
                        } else {
                        };
                        this_ref_mv_idx = (this_ref_mv_idx as i32 + 1) as u8;
                    }
                    let this_ref_mv: MV = (av1_get_ref_mv_from_stack(
                        ref_idx,
                        ((*mbmi).ref_frame).as_mut_ptr(),
                        this_ref_mv_idx as i32,
                        &raw mut (*x).mbmi_ext,
                    ))
                    .as_mv as MV;
                    if cfg!(debug_assertions) as i32 != 0
                        && !(!((*args).ref_mv_idx_stack[stack_idx as usize] as i32
                            == (*mbmi).ref_mv_idx() as i32)
                            || this_ref_mv.row as i32 == ref_mv.row as i32)
                    {
                        crate::platform::ferrisma_assert_fail(
                            b"IMPLIES(args->ref_mv_idx_stack[stack_idx] == mbmi->ref_mv_idx, this_ref_mv.row == ref_mv.row)\0"
                                as *const u8 as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/motion_search_facade.c\0"
                                as *const u8 as *const core::ffi::c_char,
                            218 as u32,
                            (::core::mem::transmute::<
                                [u8; 25],
                                [core::ffi::c_char; 25],
                            >(*b"av1_single_motion_search\0"))
                                .as_ptr(),
                        );
                    } else {
                    };
                    if cfg!(debug_assertions) as i32 != 0
                        && !(!((*args).ref_mv_idx_stack[stack_idx as usize] as i32
                            == (*mbmi).ref_mv_idx() as i32)
                            || this_ref_mv.col as i32 == ref_mv.col as i32)
                    {
                        crate::platform::ferrisma_assert_fail(
                            b"IMPLIES(args->ref_mv_idx_stack[stack_idx] == mbmi->ref_mv_idx, this_ref_mv.col == ref_mv.col)\0"
                                as *const u8 as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/motion_search_facade.c\0"
                                as *const u8 as *const core::ffi::c_char,
                            220 as u32,
                            (::core::mem::transmute::<
                                [u8; 25],
                                [core::ffi::c_char; 25],
                            >(*b"av1_single_motion_search\0"))
                                .as_ptr(),
                        );
                    } else {
                    };
                    let this_fullpel_ref_mv: FULLPEL_MV =
                        get_fullmv_from_mv(&this_ref_mv) as FULLPEL_MV;
                    let ref_mv_row_diff: i32 =
                        abs(this_fullpel_ref_mv.row as i32 - fullpel_ref_mv.row as i32) as i32;
                    let ref_mv_col_diff: i32 =
                        abs(this_fullpel_ref_mv.col as i32 - fullpel_ref_mv.col as i32) as i32;
                    if (*cpi).sf.mv_sf.skip_fullpel_search_using_startmv_refmv >= 2 {
                        if start_mv_row_diff <= 1
                            && start_mv_col_diff <= 1
                            && ref_mv_row_diff <= 1
                            && ref_mv_col_diff <= 1
                        {
                            skip_cand_mv = 1;
                            break;
                        }
                    } else if (*cpi).sf.mv_sf.skip_fullpel_search_using_startmv_refmv >= 1 {
                        if start_mv_row_diff + start_mv_col_diff <= 1
                            && ref_mv_row_diff + ref_mv_col_diff <= 1
                        {
                            skip_cand_mv = 1;
                            break;
                        }
                    }
                }
                stack_idx += 1;
            }
            if skip_cand_mv != 0 {
                cand[cand_idx as usize].fmv.as_int = INVALID_MV as u32;
            } else {
                if cfg!(debug_assertions) as i32 != 0 && !((*args).start_mv_cnt < 3 * 2) {
                    crate::platform::ferrisma_assert_fail(
                        b"args->start_mv_cnt < MAX_REF_MV_SEARCH * 2\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/motion_search_facade.c\0" as *const u8
                            as *const core::ffi::c_char,
                        252 as u32,
                        (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                            *b"av1_single_motion_search\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                (*args).start_mv_stack[(*args).start_mv_cnt as usize] = (*fmv_cand).as_fullmv;
                (*args).ref_mv_idx_stack[(*args).start_mv_cnt as usize] = (*mbmi).ref_mv_idx();
                (*args).start_mv_cnt += 1;
            }
            cand_idx += 1;
        }
    }
    let mv_sf: *const MV_SPEED_FEATURES = &(*cpi).sf.mv_sf;
    let search_method: SEARCH_METHODS =
        av1_get_default_mv_search_method(x, mv_sf, bsize) as SEARCH_METHODS;
    let src_search_site_cfg: *const search_site_config =
        av1_get_search_site_config(cpi, x, search_method);
    if search_range < i32::MAX {
        let search_site_cfg: *const search_site_config = &*src_search_site_cfg.offset(
            *core::ptr::addr_of!(search_method_lookup)
                .cast::<SEARCH_METHODS>()
                .offset(search_method as isize) as isize,
        ) as *const search_site_config;
        if search_range < 1 {
            step_param = (*search_site_cfg).num_search_steps;
        } else {
            while (*search_site_cfg).radius
                [((*search_site_cfg).num_search_steps - step_param - 1) as usize]
                > search_range << 1
                && (*search_site_cfg).num_search_steps - step_param - 1 > 0
            {
                step_param += 1;
            }
        }
    }
    let mut cost_list: [i32; 5] = [0; 5];
    let mut best_mv_stats: FULLPEL_MV_STATS = FULLPEL_MV_STATS {
        err_cost: 0,
        distortion: 0,
        sse: 0,
    };
    let mut second_best_mv: int_mv = int_mv { as_int: 0 };
    second_best_mv.as_int = INVALID_MV as u32;
    (*best_mv).as_int = second_best_mv.as_int;
    let fine_search_interval: i32 = use_fine_search_interval(cpi) as i32;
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
    match (*mbmi).motion_mode as i32 {
        0 => {
            let mut sum_weight: i32 = 0;
            let mut m: i32 = 0;
            while m < cand_cnt {
                let smv: int_mv = cand[m as usize].fmv;
                let mut this_best_mv: FULLPEL_MV = fullpel_mv { row: 0, col: 0 };
                let mut this_second_best_mv: FULLPEL_MV = fullpel_mv { row: 0, col: 0 };
                let mut this_mv_stats: FULLPEL_MV_STATS = FULLPEL_MV_STATS {
                    err_cost: 0,
                    distortion: 0,
                    sse: 0,
                };
                if !(smv.as_int == INVALID_MV as u32) {
                    av1_make_default_fullpel_ms_params(
                        &raw mut full_ms_params,
                        cpi as *const AV1_COMP,
                        x,
                        bsize,
                        &ref_mv,
                        smv.as_fullmv,
                        src_search_site_cfg as *const search_site_config,
                        search_method,
                        fine_search_interval,
                    );
                    let thissme: i32 = av1_full_pixel_search(
                        smv.as_fullmv,
                        &raw mut full_ms_params,
                        step_param,
                        cond_cost_list(cpi as *const AV1_COMP, cost_list.as_mut_ptr()),
                        &raw mut this_best_mv,
                        &raw mut this_mv_stats,
                        &raw mut this_second_best_mv,
                    ) as i32;
                    if thissme < bestsme {
                        bestsme = thissme;
                        (*best_mv).as_fullmv = this_best_mv;
                        best_mv_stats = this_mv_stats;
                        second_best_mv.as_fullmv = this_second_best_mv;
                    }
                    sum_weight += cand[m as usize].weight;
                    if 4 * sum_weight > 3 * total_weight {
                        break;
                    }
                }
                m += 1;
            }
        }
        1 => {
            av1_make_default_fullpel_ms_params(
                &raw mut full_ms_params,
                cpi as *const AV1_COMP,
                x,
                bsize,
                &ref_mv,
                start_mv,
                src_search_site_cfg as *const search_site_config,
                search_method,
                fine_search_interval,
            );
            bestsme = av1_obmc_full_pixel_search(
                start_mv,
                &raw mut full_ms_params,
                step_param,
                &raw mut (*best_mv).as_fullmv,
            );
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"Invalid motion mode!\\n\"\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/motion_search_facade.c\0" as *const u8
                        as *const core::ffi::c_char,
                    333 as u32,
                    (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                        *b"av1_single_motion_search\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
    }
    if (*best_mv).as_int == INVALID_MV as u32 {
        return;
    }
    if !scaled_ref_frame.is_null() {
        let mut i_0: i32 = 0;
        while i_0 < num_planes {
            (*xd).plane[i_0 as usize].pre[ref_idx as usize] = backup_yv12[i_0 as usize];
            i_0 += 1;
        }
    }
    if (*cpi).sf.inter_sf.skip_newmv_in_drl >= 2
        && (*mbmi).motion_mode as i32 == SIMPLE_TRANSLATION as i32
        && (*best_mv).as_int != INVALID_MV as u32
    {
        let mut this_mv: int_mv = int_mv { as_int: 0 };
        this_mv.as_mv = get_mv_from_fullmv(&raw mut (*best_mv).as_fullmv);
        let ref_mv_idx: i32 = (*mbmi).ref_mv_idx() as i32;
        let this_mv_rate: i32 = av1_mv_bit_cost(
            &raw mut this_mv.as_mv,
            &ref_mv,
            ((*mv_costs).nmv_joint_cost).as_ptr(),
            (*mv_costs).mv_cost_stack as *const *mut i32,
            MV_COST_WEIGHT,
        ) as i32;
        (*mode_info.offset(ref_mv_idx as isize))
            .full_search_mv
            .as_int = this_mv.as_int;
        (*mode_info.offset(ref_mv_idx as isize)).full_mv_rate = this_mv_rate;
        (*mode_info.offset(ref_mv_idx as isize)).full_mv_bestsme = bestsme;
        let mut prev_ref_idx: i32 = 0;
        while prev_ref_idx < ref_mv_idx {
            if this_mv.as_int
                == (*mode_info.offset(prev_ref_idx as isize))
                    .full_search_mv
                    .as_int
            {
                let prev_rate_cost: i32 = (*mode_info.offset(prev_ref_idx as isize)).full_mv_rate
                    + (*mode_info.offset(prev_ref_idx as isize)).drl_cost;
                let this_rate_cost: i32 =
                    this_mv_rate + (*mode_info.offset(ref_mv_idx as isize)).drl_cost;
                if prev_rate_cost <= this_rate_cost {
                    (*best_mv).as_int = INVALID_MV as u32;
                    return;
                }
            }
            let psme: i32 = (*mode_info.offset(prev_ref_idx as isize)).full_mv_bestsme;
            if !(psme == i32::MAX) {
                let thr: i32 = if (*cpi).sf.inter_sf.skip_newmv_in_drl == 3 {
                    psme + (psme >> 2)
                } else {
                    psme
                };
                if (*cpi).sf.inter_sf.skip_newmv_in_drl >= 3
                    && (*mode_info.offset(ref_mv_idx as isize)).full_mv_bestsme > thr
                    && (*mode_info.offset(prev_ref_idx as isize)).drl_cost
                        < (*mode_info.offset(ref_mv_idx as isize)).drl_cost
                {
                    (*best_mv).as_int = INVALID_MV as u32;
                    return;
                }
            }
            prev_ref_idx += 1;
        }
    }
    if (*cpi).common.features.cur_frame_force_integer_mv {
        convert_fullmv_to_mv(best_mv);
    }
    let use_fractional_mv: i32 = (bestsme < i32::MAX
        && (*cpi).common.features.cur_frame_force_integer_mv as i32 == 0)
        as i32;
    let mut best_mv_rate: i32 = 0;
    let mut mv_rate_calculated: i32 = 0;
    if use_fractional_mv != 0 {
        let mut fractional_ms_list: [int_mv; 3] = [int_mv { as_int: 0 }; 3];
        av1_set_fractional_mv(fractional_ms_list.as_mut_ptr());
        let mut dis: i32 = 0;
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
            cpi as *const AV1_COMP,
            x,
            bsize,
            &ref_mv,
            cost_list.as_mut_ptr(),
        );
        let mut subpel_start_mv: MV = get_mv_from_fullmv(&raw mut (*best_mv).as_fullmv);
        if cfg!(debug_assertions) as i32 != 0
            && av1_is_subpelmv_in_range(&raw mut ms_params.mv_limits, subpel_start_mv) == 0
        {
            crate::platform::ferrisma_assert_fail(
                b"av1_is_subpelmv_in_range(&ms_params.mv_limits, subpel_start_mv)\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/motion_search_facade.c\0" as *const u8
                    as *const core::ffi::c_char,
                411 as u32,
                (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                    *b"av1_single_motion_search\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        match (*mbmi).motion_mode as i32 {
            0 => {
                if (*mv_sf).use_accurate_subpel_search != 0 {
                    let try_second: i32 = (second_best_mv.as_int != INVALID_MV as u32
                        && second_best_mv.as_int != (*best_mv).as_int
                        && (*mv_sf).disable_second_mv <= 1)
                        as i32;
                    let best_mv_var: i32 = ((*mv_search_params).find_fractional_mv_step)
                        .expect("non-null function pointer")(
                        xd,
                        cm,
                        &raw mut ms_params,
                        subpel_start_mv,
                        &raw mut best_mv_stats,
                        &raw mut (*best_mv).as_mv,
                        &raw mut dis,
                        &raw mut *((*x).pred_sse).as_mut_ptr().offset(ref_0 as isize),
                        fractional_ms_list.as_mut_ptr(),
                    ) as i32;
                    if try_second != 0 {
                        let p: *mut macroblockd_plane = ((*xd).plane).as_mut_ptr();
                        let orig_dst: BUFFER_SET = {
                            let init = BUFFER_SET {
                                plane: [
                                    (*p.offset(0)).dst.buf,
                                    (*p.offset(1)).dst.buf,
                                    (*p.offset(2)).dst.buf,
                                ],
                                stride: [
                                    (*p.offset(0)).dst.stride,
                                    (*p.offset(1)).dst.stride,
                                    (*p.offset(2)).dst.stride,
                                ],
                            };
                            init
                        };
                        let mut this_best_mv_0: MV = mv { row: 0, col: 0 };
                        subpel_start_mv = get_mv_from_fullmv(&raw mut second_best_mv.as_fullmv);
                        if av1_is_subpelmv_in_range(&raw mut ms_params.mv_limits, subpel_start_mv)
                            != 0
                        {
                            let mut sse: u32 = 0;
                            let this_var: i32 = ((*mv_search_params).find_fractional_mv_step)
                                .expect("non-null function pointer")(
                                xd,
                                cm,
                                &raw mut ms_params,
                                subpel_start_mv,
                                0 as *const FULLPEL_MV_STATS,
                                &raw mut this_best_mv_0,
                                &raw mut dis,
                                &raw mut sse,
                                fractional_ms_list.as_mut_ptr(),
                            ) as i32;
                            if (*mv_sf).disable_second_mv == 0 && this_var != i32::MAX {
                                (*mbmi).mv[0].as_mv = (*best_mv).as_mv;
                                av1_enc_build_inter_predictor(
                                    cm, xd, mi_row, mi_col, &orig_dst, bsize, 0, 0,
                                );
                                let mut this_rd_stats: RD_STATS = RD_STATS {
                                    rate: 0,
                                    zero_rate: 0,
                                    dist: 0,
                                    rdcost: 0,
                                    sse: 0,
                                    skip_txfm: 0,
                                };
                                av1_init_rd_stats(&raw mut this_rd_stats);
                                av1_estimate_txfm_yrd(
                                    cpi,
                                    x,
                                    &raw mut this_rd_stats,
                                    i64::MAX as i64,
                                    bsize,
                                    max_txsize_rect_lookup[bsize as usize],
                                );
                                let this_mv_rate_0: i32 = av1_mv_bit_cost(
                                    &raw mut (*best_mv).as_mv,
                                    &ref_mv,
                                    ((*mv_costs).nmv_joint_cost).as_ptr(),
                                    (*mv_costs).mv_cost_stack as *const *mut i32,
                                    MV_COST_WEIGHT,
                                );
                                let rd: i64 = ((this_mv_rate_0 + this_rd_stats.rate) as i64
                                    * (*x).rdmult as i64
                                    + (1 << 9 >> 1) as i64
                                    >> 9)
                                    + this_rd_stats.dist * (1 << RDDIV_BITS) as i64;
                                (*mbmi).mv[0].as_mv = this_best_mv_0;
                                av1_enc_build_inter_predictor(
                                    cm, xd, mi_row, mi_col, &orig_dst, bsize, 0, 0,
                                );
                                let mut tmp_rd_stats: RD_STATS = RD_STATS {
                                    rate: 0,
                                    zero_rate: 0,
                                    dist: 0,
                                    rdcost: 0,
                                    sse: 0,
                                    skip_txfm: 0,
                                };
                                av1_init_rd_stats(&raw mut tmp_rd_stats);
                                av1_estimate_txfm_yrd(
                                    cpi,
                                    x,
                                    &raw mut tmp_rd_stats,
                                    i64::MAX as i64,
                                    bsize,
                                    max_txsize_rect_lookup[bsize as usize],
                                );
                                let tmp_mv_rate: i32 = av1_mv_bit_cost(
                                    &raw mut this_best_mv_0,
                                    &ref_mv,
                                    ((*mv_costs).nmv_joint_cost).as_ptr(),
                                    (*mv_costs).mv_cost_stack as *const *mut i32,
                                    MV_COST_WEIGHT,
                                );
                                let tmp_rd: i64 = ((tmp_rd_stats.rate + tmp_mv_rate) as i64
                                    * (*x).rdmult as i64
                                    + (1 << 9 >> 1) as i64
                                    >> 9)
                                    + tmp_rd_stats.dist * (1 << RDDIV_BITS) as i64;
                                if tmp_rd < rd {
                                    (*best_mv).as_mv = this_best_mv_0;
                                    (*x).pred_sse[ref_0 as usize] = sse;
                                }
                            } else if this_var < best_mv_var {
                                (*best_mv).as_mv = this_best_mv_0;
                                (*x).pred_sse[ref_0 as usize] = sse;
                            }
                        }
                    }
                } else {
                    ((*mv_search_params).find_fractional_mv_step)
                        .expect("non-null function pointer")(
                        xd,
                        cm,
                        &raw mut ms_params,
                        subpel_start_mv,
                        &raw mut best_mv_stats,
                        &raw mut (*best_mv).as_mv,
                        &raw mut dis,
                        &raw mut *((*x).pred_sse).as_mut_ptr().offset(ref_0 as isize),
                        0 as *mut int_mv,
                    );
                }
            }
            1 => {
                av1_find_best_obmc_sub_pixel_tree_up(
                    xd,
                    cm,
                    &raw mut ms_params,
                    subpel_start_mv,
                    0 as *const FULLPEL_MV_STATS,
                    &raw mut (*best_mv).as_mv,
                    &raw mut dis,
                    &raw mut *((*x).pred_sse).as_mut_ptr().offset(ref_0 as isize),
                    0 as *mut int_mv,
                );
            }
            _ => {
                if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                    crate::platform::ferrisma_assert_fail(
                        b"0 && \"Invalid motion mode!\\n\"\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/motion_search_facade.c\0" as *const u8
                            as *const core::ffi::c_char,
                        496 as u32,
                        (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                            *b"av1_single_motion_search\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
            }
        }
        if (*cpi).sf.inter_sf.skip_newmv_in_drl >= 1
            && !args.is_null()
            && (*mbmi).motion_mode as i32 == SIMPLE_TRANSLATION as i32
            && (*best_mv).as_int != INVALID_MV as u32
        {
            let ref_mv_idx_0: i32 = (*mbmi).ref_mv_idx() as i32;
            best_mv_rate = av1_mv_bit_cost(
                &raw mut (*best_mv).as_mv,
                &ref_mv,
                ((*mv_costs).nmv_joint_cost).as_ptr(),
                (*mv_costs).mv_cost_stack as *const *mut i32,
                MV_COST_WEIGHT,
            );
            mv_rate_calculated = 1;
            let mut prev_ref_idx_0: i32 = 0;
            while prev_ref_idx_0 < ref_mv_idx_0 {
                if !((*((*args).single_newmv_valid).offset(prev_ref_idx_0 as isize))
                    [ref_0 as usize]
                    == 0)
                {
                    if (*best_mv).as_int
                        == (*((*args).single_newmv).offset(prev_ref_idx_0 as isize))[ref_0 as usize]
                            .as_int
                    {
                        if (*mode_info.offset(prev_ref_idx_0 as isize)).skip != 0 {
                            (*mode_info.offset(ref_mv_idx_0 as isize)).skip = 1;
                            break;
                        } else {
                            let prev_rate_cost_0: i32 = (*((*args).single_newmv_rate)
                                .offset(prev_ref_idx_0 as isize))[ref_0 as usize]
                                + (*mode_info.offset(prev_ref_idx_0 as isize)).drl_cost;
                            let this_rate_cost_0: i32 =
                                best_mv_rate + (*mode_info.offset(ref_mv_idx_0 as isize)).drl_cost;
                            if prev_rate_cost_0 <= this_rate_cost_0 {
                                (*mode_info.offset(ref_mv_idx_0 as isize)).skip = 1;
                                break;
                            }
                        }
                    }
                }
                prev_ref_idx_0 += 1;
            }
        }
    }
    if mv_rate_calculated != 0 {
        *rate_mv = best_mv_rate;
    } else {
        *rate_mv = av1_mv_bit_cost(
            &raw mut (*best_mv).as_mv,
            &ref_mv,
            ((*mv_costs).nmv_joint_cost).as_ptr(),
            (*mv_costs).mv_cost_stack as *const *mut i32,
            MV_COST_WEIGHT,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_joint_motion_search"
)]
pub unsafe extern "C-unwind" fn av1_joint_motion_search(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    cur_mv: *mut int_mv,
    mask: *const u8,
    mask_stride: i32,
    rate_mv: *mut i32,
    allow_second_mv: i32,
    joint_me_num_refine_iter: i32,
    use_subpel_mv_cost_none: bool,
) -> i32 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let pw: i32 = block_size_wide[bsize as usize] as i32;
    let ph: i32 = block_size_high[bsize as usize] as i32;
    let plane: i32 = 0;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    if cfg!(debug_assertions) as i32 != 0 && has_second_ref(mbmi) == 0 {
        crate::platform::ferrisma_assert_fail(
            b"has_second_ref(mbmi)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/motion_search_facade.c\0" as *const u8
                as *const core::ffi::c_char,
            559 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"av1_joint_motion_search\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let init_mv: [int_mv; 2] = [*cur_mv.offset(0), *cur_mv.offset(1)];
    let refs: [i32; 2] = [(*mbmi).ref_frame[0] as i32, (*mbmi).ref_frame[1] as i32];
    let mv_costs: *const MvCosts = (*x).mv_costs;
    let mut ref_mv: [int_mv; 2] = [int_mv { as_int: 0 }; 2];
    let mut ite: i32 = 0;
    let mut ref_0: i32 = 0;
    let interp_filters: int_interpfilters =
        av1_broadcast_interp_filter(EIGHTTAP_REGULAR) as int_interpfilters;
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
    let mi_row: i32 = (*xd).mi_row;
    let mi_col: i32 = (*xd).mi_col;
    let mut backup_yv12: [[buf_2d; 3]; 2] = [[buf_2d {
        buf: 0 as *mut u8,
        buf0: 0 as *mut u8,
        width: 0,
        height: 0,
        stride: 0,
    }; 3]; 2];
    let mut last_besterr: [i32; 2] = [i32::MAX, i32::MAX];
    let scaled_ref_frame: [*const YV12_BUFFER_CONFIG; 2] = [
        av1_get_scaled_ref_frame(cpi as *const AV1_COMP, refs[0]) as *const YV12_BUFFER_CONFIG,
        av1_get_scaled_ref_frame(cpi as *const AV1_COMP, refs[1]) as *const YV12_BUFFER_CONFIG,
    ];
    let mut second_pred16: crate::platform::Aligned16<[u8; 32768]> =
        crate::platform::Aligned16([0; 32768]);
    let second_pred: *mut u8 = get_buf_by_bd(xd, second_pred16.0.as_mut_ptr());
    let mut best_mv: int_mv = int_mv { as_int: 0 };
    let mut second_best_mv: int_mv = int_mv { as_int: 0 };
    ite = 0;
    while ite < 2 * joint_me_num_refine_iter {
        let mut bestsme: i32 = i32::MAX;
        let id: i32 = ite % 2;
        if ite >= 2
            && (*cur_mv.offset((id == 0) as i32 as isize)).as_int
                == init_mv[(id == 0) as i32 as usize].as_int
        {
            if (*cur_mv.offset(id as isize)).as_int == init_mv[id as usize].as_int {
                break;
            }
            let mut cur_int_mv: int_mv = int_mv { as_int: 0 };
            let mut init_int_mv: int_mv = int_mv { as_int: 0 };
            cur_int_mv.as_mv.col = ((*cur_mv.offset(id as isize)).as_mv.col as i32 >> 3) as i16;
            cur_int_mv.as_mv.row = ((*cur_mv.offset(id as isize)).as_mv.row as i32 >> 3) as i16;
            init_int_mv.as_mv.row = (init_mv[id as usize].as_mv.row as i32 >> 3) as i16;
            init_int_mv.as_mv.col = (init_mv[id as usize].as_mv.col as i32 >> 3) as i16;
            if cur_int_mv.as_int == init_int_mv.as_int {
                break;
            }
        }
        ref_0 = 0;
        while ref_0 < 2 {
            ref_mv[ref_0 as usize] = av1_get_ref_mv(x, ref_0);
            if !(scaled_ref_frame[ref_0 as usize]).is_null() {
                let mut i: i32 = 0;
                i = 0;
                while i < num_planes {
                    backup_yv12[ref_0 as usize][i as usize] =
                        (*xd).plane[i as usize].pre[ref_0 as usize];
                    i += 1;
                }
                av1_setup_pre_planes(
                    xd,
                    ref_0,
                    scaled_ref_frame[ref_0 as usize],
                    mi_row,
                    mi_col,
                    0 as *const scale_factors,
                    num_planes,
                );
            }
            ref_0 += 1;
        }
        if cfg!(debug_assertions) as i32 != 0
            && !((scaled_ref_frame[0]).is_null()
                || (*cm).width
                    == (*scaled_ref_frame[0])
                        .c2rust_unnamed_1
                        .c2rust_unnamed
                        .y_crop_width
                    && (*cm).height
                        == (*scaled_ref_frame[0])
                            .c2rust_unnamed_2
                            .c2rust_unnamed
                            .y_crop_height)
        {
            crate::platform::ferrisma_assert_fail(
                b"IMPLIES(scaled_ref_frame[0] != NULL, cm->width == scaled_ref_frame[0]->y_crop_width && cm->height == scaled_ref_frame[0]->y_crop_height)\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/motion_search_facade.c\0" as *const u8
                    as *const core::ffi::c_char,
                625 as u32,
                (::core::mem::transmute::<
                    [u8; 24],
                    [core::ffi::c_char; 24],
                >(*b"av1_joint_motion_search\0"))
                    .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0
            && !((scaled_ref_frame[1]).is_null()
                || (*cm).width
                    == (*scaled_ref_frame[1])
                        .c2rust_unnamed_1
                        .c2rust_unnamed
                        .y_crop_width
                    && (*cm).height
                        == (*scaled_ref_frame[1])
                            .c2rust_unnamed_2
                            .c2rust_unnamed
                            .y_crop_height)
        {
            crate::platform::ferrisma_assert_fail(
                b"IMPLIES(scaled_ref_frame[1] != NULL, cm->width == scaled_ref_frame[1]->y_crop_width && cm->height == scaled_ref_frame[1]->y_crop_height)\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/motion_search_facade.c\0" as *const u8
                    as *const core::ffi::c_char,
                628 as u32,
                (::core::mem::transmute::<
                    [u8; 24],
                    [core::ffi::c_char; 24],
                >(*b"av1_joint_motion_search\0"))
                    .as_ptr(),
            );
        } else {
        };
        av1_init_inter_params(
            &raw mut inter_pred_params,
            pw,
            ph,
            mi_row * MI_SIZE,
            mi_col * MI_SIZE,
            0,
            0,
            (*xd).bd,
            is_cur_buf_hbd(xd),
            0,
            &(*cm).sf_identity,
            &raw mut *((*((*xd).plane).as_mut_ptr().offset(plane as isize)).pre)
                .as_mut_ptr()
                .offset((id == 0) as i32 as isize),
            interp_filters,
        );
        inter_pred_params.conv_params = get_conv_params(0, 0, (*xd).bd);
        av1_enc_build_one_inter_predictor(
            second_pred,
            pw,
            &raw mut (*cur_mv.offset((id == 0) as i32 as isize)).as_mv,
            &raw mut inter_pred_params,
        );
        let mut orig_yv12: buf_2d = buf_2d {
            buf: 0 as *mut u8,
            buf0: 0 as *mut u8,
            width: 0,
            height: 0,
            stride: 0,
        };
        if id != 0 {
            orig_yv12 = (*xd).plane[plane as usize].pre[0];
            (*xd).plane[plane as usize].pre[0] = (*xd).plane[plane as usize].pre[id as usize];
        }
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
        let mut best_mv_stats: FULLPEL_MV_STATS = FULLPEL_MV_STATS {
            err_cost: 0,
            distortion: 0,
            sse: 0,
        };
        let mv_sf: *const MV_SPEED_FEATURES = &(*cpi).sf.mv_sf;
        let search_method: SEARCH_METHODS =
            av1_get_default_mv_search_method(x, mv_sf, bsize) as SEARCH_METHODS;
        let src_search_sites: *const search_site_config =
            av1_get_search_site_config(cpi, x, search_method);
        let start_fullmv: FULLPEL_MV =
            get_fullmv_from_mv(&raw mut (*cur_mv.offset(id as isize)).as_mv) as FULLPEL_MV;
        av1_make_default_fullpel_ms_params(
            &raw mut full_ms_params,
            cpi as *const AV1_COMP,
            x,
            bsize,
            &raw mut (*ref_mv.as_mut_ptr().offset(id as isize)).as_mv,
            start_fullmv,
            src_search_sites as *const search_site_config,
            search_method,
            0,
        );
        av1_set_ms_compound_refs(
            &raw mut full_ms_params.ms_buffers,
            second_pred,
            mask,
            mask_stride,
            id,
        );
        if (*mv_sf).disable_extensive_joint_motion_search == 0
            && (*mbmi).interinter_comp.type_0 as i32 != COMPOUND_WEDGE as i32
        {
            bestsme = av1_full_pixel_search(
                start_fullmv,
                &raw mut full_ms_params,
                5,
                0 as *mut i32,
                &raw mut best_mv.as_fullmv,
                &raw mut best_mv_stats,
                &raw mut second_best_mv.as_fullmv,
            );
        } else {
            bestsme = av1_refining_search_8p_c(
                &raw mut full_ms_params,
                start_fullmv,
                &raw mut best_mv.as_fullmv,
            );
            second_best_mv = best_mv;
        }
        let try_second: i32 = (second_best_mv.as_int != INVALID_MV as u32
            && second_best_mv.as_int != best_mv.as_int
            && allow_second_mv != 0) as i32;
        if id != 0 {
            (*xd).plane[plane as usize].pre[0] = orig_yv12;
        }
        ref_0 = 0;
        while ref_0 < 2 {
            if !(scaled_ref_frame[ref_0 as usize]).is_null() {
                let mut i_0: i32 = 0;
                while i_0 < num_planes {
                    (*xd).plane[i_0 as usize].pre[ref_0 as usize] =
                        backup_yv12[ref_0 as usize][i_0 as usize];
                    i_0 += 1;
                }
            }
            ref_0 += 1;
        }
        let mut orig_sf: *const scale_factors = 0 as *const scale_factors;
        if id != 0 {
            orig_yv12 = (*xd).plane[plane as usize].pre[0];
            (*xd).plane[plane as usize].pre[0] = (*xd).plane[plane as usize].pre[id as usize];
            orig_sf = (*xd).block_ref_scale_factors[0];
            (*xd).block_ref_scale_factors[0] = (*xd).block_ref_scale_factors[id as usize];
        }
        if (*cpi).common.features.cur_frame_force_integer_mv {
            convert_fullmv_to_mv(&raw mut best_mv);
        }
        if bestsme < i32::MAX && (*cpi).common.features.cur_frame_force_integer_mv as i32 == 0 {
            let mut dis: i32 = 0;
            let mut sse: u32 = 0;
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
                cpi as *const AV1_COMP,
                x,
                bsize,
                &raw mut (*ref_mv.as_mut_ptr().offset(id as isize)).as_mv,
                0 as *const i32,
            );
            av1_set_ms_compound_refs(
                &raw mut ms_params.var_params.ms_buffers,
                second_pred,
                mask,
                mask_stride,
                id,
            );
            ms_params.forced_stop = EIGHTH_PEL as i32 as SUBPEL_FORCE_STOP;
            if use_subpel_mv_cost_none {
                ms_params.mv_cost_params.mv_cost_type = MV_COST_NONE as i32 as MV_COST_TYPE;
            }
            let start_mv: MV = get_mv_from_fullmv(&raw mut best_mv.as_fullmv);
            if cfg!(debug_assertions) as i32 != 0
                && av1_is_subpelmv_in_range(&raw mut ms_params.mv_limits, start_mv) == 0
            {
                crate::platform::ferrisma_assert_fail(
                    b"av1_is_subpelmv_in_range(&ms_params.mv_limits, start_mv)\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/motion_search_facade.c\0" as *const u8
                        as *const core::ffi::c_char,
                    727 as u32,
                    (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                        *b"av1_joint_motion_search\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            bestsme = ((*cpi).mv_search_params.find_fractional_mv_step)
                .expect("non-null function pointer")(
                xd,
                cm,
                &raw mut ms_params,
                start_mv,
                0 as *const FULLPEL_MV_STATS,
                &raw mut best_mv.as_mv,
                &raw mut dis,
                &raw mut sse,
                0 as *mut int_mv,
            );
            if try_second != 0 {
                let mut this_best_mv: MV = mv { row: 0, col: 0 };
                let subpel_start_mv: MV = get_mv_from_fullmv(&raw mut second_best_mv.as_fullmv);
                if av1_is_subpelmv_in_range(&raw mut ms_params.mv_limits, subpel_start_mv) != 0 {
                    let thissme: i32 = ((*cpi).mv_search_params.find_fractional_mv_step)
                        .expect("non-null function pointer")(
                        xd,
                        cm,
                        &raw mut ms_params,
                        subpel_start_mv,
                        0 as *const FULLPEL_MV_STATS,
                        &raw mut this_best_mv,
                        &raw mut dis,
                        &raw mut sse,
                        0 as *mut int_mv,
                    ) as i32;
                    if thissme < bestsme {
                        best_mv.as_mv = this_best_mv;
                        bestsme = thissme;
                    }
                }
            }
        }
        if id != 0 {
            (*xd).plane[plane as usize].pre[0] = orig_yv12;
            (*xd).block_ref_scale_factors[0] = orig_sf;
        }
        if !(bestsme < last_besterr[id as usize]) {
            break;
        }
        *cur_mv.offset(id as isize) = best_mv;
        last_besterr[id as usize] = bestsme;
        ite += 1;
    }
    *rate_mv = 0;
    ref_0 = 0;
    while ref_0 < 2 {
        let curr_ref_mv: int_mv = av1_get_ref_mv(x, ref_0) as int_mv;
        *rate_mv += av1_mv_bit_cost(
            &raw mut (*cur_mv.offset(ref_0 as isize)).as_mv,
            &curr_ref_mv.as_mv,
            ((*mv_costs).nmv_joint_cost).as_ptr(),
            (*mv_costs).mv_cost_stack as *const *mut i32,
            MV_COST_WEIGHT,
        );
        ref_0 += 1;
    }
    return if last_besterr[0] < last_besterr[1] {
        last_besterr[0]
    } else {
        last_besterr[1]
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_compound_single_motion_search"
)]
pub unsafe extern "C-unwind" fn av1_compound_single_motion_search(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    this_mv: *mut MV,
    second_pred: *const u8,
    mask: *const u8,
    mask_stride: i32,
    rate_mv: *mut i32,
    ref_idx: i32,
) -> i32 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let ref_0: i32 = (*mbmi).ref_frame[ref_idx as usize] as i32;
    let ref_mv: int_mv = av1_get_ref_mv(x, ref_idx) as int_mv;
    let pd: *mut macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(0) as *mut macroblockd_plane;
    let mv_costs: *const MvCosts = (*x).mv_costs;
    let mut backup_yv12: [buf_2d; 3] = [buf_2d {
        buf: 0 as *mut u8,
        buf0: 0 as *mut u8,
        width: 0,
        height: 0,
        stride: 0,
    }; 3];
    let scaled_ref_frame: *const YV12_BUFFER_CONFIG =
        av1_get_scaled_ref_frame(cpi as *const AV1_COMP, ref_0);
    if cfg!(debug_assertions) as i32 != 0
        && !(has_second_ref(mbmi) != 0 || ref_idx == 0 && is_interintra_mode(mbmi) != 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"has_second_ref(mbmi) || (ref_idx == 0 && is_interintra_mode(mbmi))\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/motion_search_facade.c\0" as *const u8
                as *const core::ffi::c_char,
            792 as u32,
            (::core::mem::transmute::<[u8; 34], [core::ffi::c_char; 34]>(
                *b"av1_compound_single_motion_search\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut orig_yv12: buf_2d = buf_2d {
        buf: 0 as *mut u8,
        buf0: 0 as *mut u8,
        width: 0,
        height: 0,
        stride: 0,
    };
    if ref_idx != 0 {
        orig_yv12 = (*pd).pre[0];
        (*pd).pre[0] = (*pd).pre[ref_idx as usize];
    }
    if !scaled_ref_frame.is_null() {
        let mut i: i32 = 0;
        while i < num_planes {
            backup_yv12[i as usize] = (*xd).plane[i as usize].pre[ref_idx as usize];
            i += 1;
        }
        let mi_row: i32 = (*xd).mi_row;
        let mi_col: i32 = (*xd).mi_col;
        av1_setup_pre_planes(
            xd,
            0,
            scaled_ref_frame,
            mi_row,
            mi_col,
            0 as *const scale_factors,
            num_planes,
        );
    }
    let mut bestsme: i32 = i32::MAX;
    let mut best_mv: int_mv = int_mv { as_int: 0 };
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
    let mut best_mv_stats: FULLPEL_MV_STATS = FULLPEL_MV_STATS {
        err_cost: 0,
        distortion: 0,
        sse: 0,
    };
    let search_method: SEARCH_METHODS =
        av1_get_default_mv_search_method(x, &(*cpi).sf.mv_sf, bsize) as SEARCH_METHODS;
    let src_search_sites: *const search_site_config =
        av1_get_search_site_config(cpi, x, search_method);
    let start_fullmv: FULLPEL_MV = get_fullmv_from_mv(this_mv) as FULLPEL_MV;
    av1_make_default_fullpel_ms_params(
        &raw mut full_ms_params,
        cpi as *const AV1_COMP,
        x,
        bsize,
        &ref_mv.as_mv,
        start_fullmv,
        src_search_sites as *const search_site_config,
        search_method,
        0,
    );
    av1_set_ms_compound_refs(
        &raw mut full_ms_params.ms_buffers,
        second_pred,
        mask,
        mask_stride,
        ref_idx,
    );
    bestsme = av1_full_pixel_search(
        start_fullmv,
        &raw mut full_ms_params,
        5,
        0 as *mut i32,
        &raw mut best_mv.as_fullmv,
        &raw mut best_mv_stats,
        0 as *mut FULLPEL_MV,
    );
    if !scaled_ref_frame.is_null() {
        let mut i_0: i32 = 0;
        while i_0 < num_planes {
            (*xd).plane[i_0 as usize].pre[0] = backup_yv12[i_0 as usize];
            i_0 += 1;
        }
    }
    let mut orig_sf: *const scale_factors = 0 as *const scale_factors;
    if ref_idx != 0 {
        orig_sf = (*xd).block_ref_scale_factors[0];
        (*xd).block_ref_scale_factors[0] = (*xd).block_ref_scale_factors[ref_idx as usize];
    }
    if (*cpi).common.features.cur_frame_force_integer_mv {
        convert_fullmv_to_mv(&raw mut best_mv);
    }
    let use_fractional_mv: i32 = (bestsme < i32::MAX
        && (*cpi).common.features.cur_frame_force_integer_mv as i32 == 0)
        as i32;
    if use_fractional_mv != 0 {
        let mut dis: i32 = 0;
        let mut sse: u32 = 0;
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
            cpi as *const AV1_COMP,
            x,
            bsize,
            &ref_mv.as_mv,
            0 as *const i32,
        );
        av1_set_ms_compound_refs(
            &raw mut ms_params.var_params.ms_buffers,
            second_pred,
            mask,
            mask_stride,
            ref_idx,
        );
        ms_params.forced_stop = EIGHTH_PEL as i32 as SUBPEL_FORCE_STOP;
        let start_mv: MV = get_mv_from_fullmv(&raw mut best_mv.as_fullmv);
        if cfg!(debug_assertions) as i32 != 0
            && av1_is_subpelmv_in_range(&raw mut ms_params.mv_limits, start_mv) == 0
        {
            crate::platform::ferrisma_assert_fail(
                b"av1_is_subpelmv_in_range(&ms_params.mv_limits, start_mv)\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/motion_search_facade.c\0" as *const u8
                    as *const core::ffi::c_char,
                871 as u32,
                (::core::mem::transmute::<[u8; 34], [core::ffi::c_char; 34]>(
                    *b"av1_compound_single_motion_search\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        bestsme = ((*cpi).mv_search_params.find_fractional_mv_step)
            .expect("non-null function pointer")(
            xd,
            cm,
            &raw mut ms_params,
            start_mv,
            &raw mut best_mv_stats,
            &raw mut best_mv.as_mv,
            &raw mut dis,
            &raw mut sse,
            0 as *mut int_mv,
        );
    }
    if ref_idx != 0 {
        (*pd).pre[0] = orig_yv12;
        (*xd).block_ref_scale_factors[0] = orig_sf;
    }
    if bestsme < i32::MAX {
        *this_mv = best_mv.as_mv;
    }
    *rate_mv = 0;
    *rate_mv += av1_mv_bit_cost(
        this_mv,
        &ref_mv.as_mv,
        ((*mv_costs).nmv_joint_cost).as_ptr(),
        (*mv_costs).mv_cost_stack as *const *mut i32,
        MV_COST_WEIGHT,
    );
    return bestsme;
}
#[inline]
unsafe extern "C-unwind" fn build_second_inter_pred(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    other_mv: *const MV,
    ref_idx: i32,
    second_pred: *mut u8,
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let pw: i32 = block_size_wide[bsize as usize] as i32;
    let ph: i32 = block_size_high[bsize as usize] as i32;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let pd: *mut macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(0) as *mut macroblockd_plane;
    let mi_row: i32 = (*xd).mi_row;
    let mi_col: i32 = (*xd).mi_col;
    let p_col: i32 = mi_col * MI_SIZE >> (*pd).subsampling_x;
    let p_row: i32 = mi_row * MI_SIZE >> (*pd).subsampling_y;
    if cfg!(debug_assertions) as i32 != 0 && has_second_ref(mbmi) == 0 {
        crate::platform::ferrisma_assert_fail(
            b"has_second_ref(mbmi)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/motion_search_facade.c\0" as *const u8
                as *const core::ffi::c_char,
            907 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"build_second_inter_pred\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let plane: i32 = 0;
    let mut ref_yv12: buf_2d = (*xd).plane[plane as usize].pre[(ref_idx == 0) as i32 as usize];
    let mut sf: scale_factors = scale_factors {
        x_scale_fp: 0,
        y_scale_fp: 0,
        x_step_q4: 0,
        y_step_q4: 0,
    };
    av1_setup_scale_factors_for_frame(
        &raw mut sf,
        ref_yv12.width,
        ref_yv12.height,
        (*cm).width,
        (*cm).height,
    );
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
        pw,
        ph,
        p_row,
        p_col,
        (*pd).subsampling_x,
        (*pd).subsampling_y,
        (*xd).bd,
        is_cur_buf_hbd(xd),
        0,
        &raw mut sf,
        &raw mut ref_yv12,
        (*mbmi).interp_filters,
    );
    inter_pred_params.conv_params = get_conv_params(0, plane, (*xd).bd);
    av1_enc_build_one_inter_predictor(second_pred, pw, other_mv, &raw mut inter_pred_params);
}
unsafe extern "C-unwind" fn compound_single_motion_search_interinter(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    cur_mv: *mut int_mv,
    mask: *const u8,
    mask_stride: i32,
    rate_mv: *mut i32,
    ref_idx: i32,
) -> i32 {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    if cfg!(debug_assertions) as i32 != 0 && has_second_ref(*((*xd).mi).offset(0)) == 0 {
        crate::platform::ferrisma_assert_fail(
            b"has_second_ref(xd->mi[0])\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/motion_search_facade.c\0" as *const u8
                as *const core::ffi::c_char,
            936 as u32,
            (::core::mem::transmute::<[u8; 41], [core::ffi::c_char; 41]>(
                *b"compound_single_motion_search_interinter\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut second_pred_alloc_16: crate::platform::Aligned16<[u16; 16384]> =
        crate::platform::Aligned16([0; 16384]);
    let mut second_pred: *mut u8 = 0 as *mut u8;
    if is_cur_buf_hbd(xd) != 0 {
        second_pred = (second_pred_alloc_16.0.as_mut_ptr() as usize >> 1) as *mut u8;
    } else {
        second_pred = second_pred_alloc_16.0.as_mut_ptr() as *mut u8;
    }
    let this_mv: *mut MV = &raw mut (*cur_mv.offset(ref_idx as isize)).as_mv;
    let other_mv: *const MV = &raw mut (*cur_mv.offset((ref_idx == 0) as i32 as isize)).as_mv;
    build_second_inter_pred(cpi, x, bsize, other_mv, ref_idx, second_pred);
    return av1_compound_single_motion_search(
        cpi,
        x,
        bsize,
        this_mv,
        second_pred,
        mask,
        mask_stride,
        rate_mv,
        ref_idx,
    );
}
#[inline]
unsafe extern "C-unwind" fn do_masked_motion_search_indexed(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    cur_mv: *const int_mv,
    comp_data: *const INTERINTER_COMPOUND_DATA,
    bsize: BLOCK_SIZE,
    tmp_mv: *mut int_mv,
    rate_mv: *mut i32,
    which: i32,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let sb_type: BLOCK_SIZE = (*mbmi).bsize;
    let mut mask: *const u8 = 0 as *const u8;
    let mask_stride: i32 = block_size_wide[bsize as usize] as i32;
    mask = av1_get_compound_type_mask(comp_data, sb_type);
    (*tmp_mv.offset(0)).as_int = (*cur_mv.offset(0)).as_int;
    (*tmp_mv.offset(1)).as_int = (*cur_mv.offset(1)).as_int;
    if which == 0 || which == 1 {
        compound_single_motion_search_interinter(
            cpi,
            x,
            bsize,
            tmp_mv,
            mask,
            mask_stride,
            rate_mv,
            which,
        );
    } else if which == 2 {
        let joint_me_num_refine_iter: i32 =
            if (*cpi).sf.inter_sf.enable_fast_compound_mode_search == 2 {
                REDUCED_JOINT_ME_REFINE_ITER
            } else {
                NUM_JOINT_ME_REFINE_ITER
            };
        av1_joint_motion_search(
            cpi,
            x,
            bsize,
            tmp_mv,
            mask,
            mask_stride,
            rate_mv,
            ((*cpi).sf.mv_sf.disable_second_mv == 0) as i32,
            joint_me_num_refine_iter,
            0 != 0,
        );
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_interinter_compound_motion_search"
)]
pub unsafe extern "C-unwind" fn av1_interinter_compound_motion_search(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    cur_mv: *const int_mv,
    bsize: BLOCK_SIZE,
    this_mode: PREDICTION_MODE,
) -> i32 {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let mut tmp_mv: [int_mv; 2] = [int_mv { as_int: 0 }; 2];
    let mut tmp_rate_mv: i32 = 0;
    (*mbmi).interinter_comp.seg_mask =
        if (*mbmi).interinter_comp.type_0 as i32 == COMPOUND_AVERAGE as i32 {
            0 as *mut u8
        } else {
            (*xd).seg_mask
        };
    let compound_data: *const INTERINTER_COMPOUND_DATA = &raw mut (*mbmi).interinter_comp;
    if this_mode as i32 == NEW_NEWMV as i32 {
        do_masked_motion_search_indexed(
            cpi,
            x,
            cur_mv,
            compound_data,
            bsize,
            tmp_mv.as_mut_ptr(),
            &raw mut tmp_rate_mv,
            2,
        );
        (*mbmi).mv[0].as_int = tmp_mv[0].as_int;
        (*mbmi).mv[1].as_int = tmp_mv[1].as_int;
    } else if this_mode as i32 >= NEAREST_NEWMV as i32 && this_mode as i32 <= NEW_NEARMV as i32 {
        let which: i32 = (NEWMV as i32 == compound_ref1_mode(this_mode) as i32) as i32;
        do_masked_motion_search_indexed(
            cpi,
            x,
            cur_mv,
            compound_data,
            bsize,
            tmp_mv.as_mut_ptr(),
            &raw mut tmp_rate_mv,
            which,
        );
        (*mbmi).mv[which as usize].as_int = tmp_mv[which as usize].as_int;
    }
    return tmp_rate_mv;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_simple_motion_search_sse_var"
)]
pub unsafe extern "C-unwind" fn av1_simple_motion_search_sse_var(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    ref_0: i32,
    start_mv: FULLPEL_MV,
    num_planes: i32,
    use_subpixel: i32,
    sse: *mut u32,
    var: *mut u32,
) -> int_mv {
    if cfg!(debug_assertions) as i32 != 0 && !(num_planes == 1) {
        crate::platform::ferrisma_assert_fail(
            b"num_planes == 1 && \"Currently simple_motion_search only supports luma plane\"\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/motion_search_facade.c\0" as *const u8
                as *const core::ffi::c_char,
            1022 as u32,
            (::core::mem::transmute::<[u8; 33], [core::ffi::c_char; 33]>(
                *b"av1_simple_motion_search_sse_var\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(frame_is_intra_only(&raw mut (*cpi).common) == 0) {
        crate::platform::ferrisma_assert_fail(
            b"!frame_is_intra_only(&cpi->common) && \"Simple motion search only enabled for non-key frames\"\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/motion_search_facade.c\0" as *const u8
                as *const core::ffi::c_char,
            1024 as u32,
            (::core::mem::transmute::<
                [u8; 33],
                [core::ffi::c_char; 33],
            >(*b"av1_simple_motion_search_sse_var\0"))
                .as_ptr(),
        );
    } else {
    };
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    set_offsets_for_motion_search(cpi, x, mi_row, mi_col, bsize);
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    (*mbmi).bsize = bsize;
    (*mbmi).ref_frame[0] = ref_0 as MV_REFERENCE_FRAME;
    (*mbmi).ref_frame[1] = NONE_FRAME as i32 as MV_REFERENCE_FRAME;
    (*mbmi).motion_mode = SIMPLE_TRANSLATION as i32 as MOTION_MODE;
    (*mbmi).interp_filters = av1_broadcast_interp_filter(EIGHTTAP_REGULAR);
    let yv12: *const YV12_BUFFER_CONFIG = get_ref_frame_yv12_buf(cm, ref_0 as MV_REFERENCE_FRAME);
    let scaled_ref_frame: *const YV12_BUFFER_CONFIG = av1_get_scaled_ref_frame(cpi, ref_0);
    let mut backup_yv12: buf_2d = buf_2d {
        buf: 0 as *mut u8,
        buf0: 0 as *mut u8,
        width: 0,
        height: 0,
        stride: 0,
    };
    let ref_mv: MV = kZeroMv;
    let step_param: i32 = if (*cpi).mv_search_params.mv_step_param
        + (*cpi).sf.part_sf.simple_motion_search_reduce_search_steps
        < 11 - 2
    {
        (*cpi).mv_search_params.mv_step_param
            + (*cpi).sf.part_sf.simple_motion_search_reduce_search_steps
    } else {
        11 - 2
    };
    let mut cost_list: [i32; 5] = [0; 5];
    let ref_idx: i32 = 0;
    let mut bestsme: i32 = 0;
    let mut best_mv: int_mv = int_mv { as_int: 0 };
    let mut best_mv_stats: FULLPEL_MV_STATS = FULLPEL_MV_STATS {
        err_cost: 0,
        distortion: 0,
        sse: 0,
    };
    av1_setup_pre_planes(
        xd,
        ref_idx,
        yv12,
        mi_row,
        mi_col,
        get_ref_scale_factors(cm, ref_0 as MV_REFERENCE_FRAME),
        num_planes,
    );
    set_ref_ptrs(cm, xd, (*mbmi).ref_frame[0], (*mbmi).ref_frame[1]);
    if !scaled_ref_frame.is_null() {
        backup_yv12 = (*xd).plane[AOM_PLANE_Y as usize].pre[ref_idx as usize];
        av1_setup_pre_planes(
            xd,
            ref_idx,
            scaled_ref_frame,
            mi_row,
            mi_col,
            0 as *const scale_factors,
            num_planes,
        );
    }
    let fine_search_interval: i32 = use_fine_search_interval(cpi) as i32;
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
    let mv_sf: *const MV_SPEED_FEATURES = &raw mut (*cpi).sf.mv_sf;
    let search_method: SEARCH_METHODS =
        av1_get_default_mv_search_method(x, mv_sf, bsize) as SEARCH_METHODS;
    let src_search_sites: *const search_site_config =
        av1_get_search_site_config(cpi, x, search_method);
    av1_make_default_fullpel_ms_params(
        &raw mut full_ms_params,
        cpi,
        x,
        bsize,
        &ref_mv,
        start_mv,
        src_search_sites as *const search_site_config,
        search_method,
        fine_search_interval,
    );
    bestsme = av1_full_pixel_search(
        start_mv,
        &raw mut full_ms_params,
        step_param,
        cond_cost_list(cpi, cost_list.as_mut_ptr()),
        &raw mut best_mv.as_fullmv,
        &raw mut best_mv_stats,
        0 as *mut FULLPEL_MV,
    );
    let use_subpel_search: i32 = (bestsme < i32::MAX
        && !(*cpi).common.features.cur_frame_force_integer_mv
        && use_subpixel != 0
        && (*cpi).sf.mv_sf.simple_motion_subpel_force_stop as i32 != FULL_PEL as i32)
        as i32;
    if !scaled_ref_frame.is_null() {
        (*xd).plane[AOM_PLANE_Y as usize].pre[ref_idx as usize] = backup_yv12;
    }
    if use_subpel_search != 0 {
        let mut not_used: i32 = 0;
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
            &ref_mv,
            cost_list.as_mut_ptr(),
        );
        ms_params.forced_stop = (*mv_sf).simple_motion_subpel_force_stop;
        let subpel_start_mv: MV = get_mv_from_fullmv(&raw mut best_mv.as_fullmv);
        if cfg!(debug_assertions) as i32 != 0
            && av1_is_subpelmv_in_range(&raw mut ms_params.mv_limits, subpel_start_mv) == 0
        {
            crate::platform::ferrisma_assert_fail(
                b"av1_is_subpelmv_in_range(&ms_params.mv_limits, subpel_start_mv)\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/motion_search_facade.c\0" as *const u8
                    as *const core::ffi::c_char,
                1095 as u32,
                (::core::mem::transmute::<[u8; 33], [core::ffi::c_char; 33]>(
                    *b"av1_simple_motion_search_sse_var\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        ((*cpi).mv_search_params.find_fractional_mv_step).expect("non-null function pointer")(
            xd,
            cm,
            &raw mut ms_params,
            subpel_start_mv,
            &raw mut best_mv_stats,
            &raw mut best_mv.as_mv,
            &raw mut not_used,
            &raw mut *((*x).pred_sse).as_mut_ptr().offset(ref_0 as isize),
            0 as *mut int_mv,
        );
        (*mbmi).mv[0] = best_mv;
        av1_enc_build_inter_predictor(
            cm,
            xd,
            mi_row,
            mi_col,
            0 as *const BUFFER_SET,
            bsize,
            AOM_PLANE_Y,
            AOM_PLANE_Y,
        );
        *var = ((*(*cpi).ppi).fn_ptr[bsize as usize].vf).expect("non-null function pointer")(
            (*x).plane[0].src.buf,
            (*x).plane[0].src.stride,
            (*xd).plane[0].dst.buf,
            (*xd).plane[0].dst.stride,
            sse,
        );
    } else {
        convert_fullmv_to_mv(&raw mut best_mv);
        *var = best_mv_stats.distortion;
        *sse = best_mv_stats.sse;
    }
    return best_mv;
}
