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

// Ported from upstream/aom/av1/encoder/reconinter_enc.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::aom_convolve::{
    aom_convolve8_horiz_c, aom_convolve8_vert_c, aom_convolve_copy_c, aom_highbd_convolve8_horiz_c,
    aom_highbd_convolve8_vert_c, aom_highbd_convolve_copy_c,
};
use crate::aom_dsp::blend_a64_mask::{aom_blend_a64_mask_c, aom_highbd_blend_a64_mask_c};
use crate::aom_dsp::variance::{aom_comp_mask_pred_c, aom_highbd_comp_mask_pred_c};
use crate::av1::common::common_data::av1_ss_size_lookup;
use crate::av1::common::reconinter::{
    av1_build_compound_diffwtd_mask_c, av1_build_compound_diffwtd_mask_highbd_c,
    av1_build_interintra_predictor, av1_build_obmc_inter_prediction,
    av1_dist_wtd_comp_weight_assign, av1_get_compound_type_mask, av1_init_warp_params,
    av1_make_inter_predictor, av1_make_masked_inter_predictor, av1_setup_dst_planes,
    av1_setup_obmc_dst_bufs, av1_setup_pre_planes, av1_skip_u4x4_pred_in_obmc,
};
use crate::types::*;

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
unsafe extern "C-unwind" fn av1_get_interp_filter_subpel_kernel(
    filter_params: *const InterpFilterParams,
    subpel: i32,
) -> *const i16 {
    return ((*filter_params).filter_ptr).offset(((*filter_params).taps as i32 * subpel) as isize);
}
#[inline]
unsafe extern "C-unwind" fn av1_get_filter(subpel_search: i32) -> *const InterpFilterParams {
    if cfg!(debug_assertions) as i32 != 0 && !(subpel_search >= USE_2_TAPS as i32) {
        crate::platform::ferrisma_assert_fail(
            b"subpel_search >= USE_2_TAPS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/filter.h\0" as *const u8 as *const core::ffi::c_char,
            272 as u32,
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"av1_get_filter\0"))
                .as_ptr(),
        );
    } else {
    };
    match subpel_search {
        1 => {
            return &*core::ptr::addr_of!(av1_interp_4tap)
                .cast::<InterpFilterParams>()
                .offset(BILINEAR as i32 as isize) as *const InterpFilterParams;
        }
        2 => {
            return &*core::ptr::addr_of!(av1_interp_4tap)
                .cast::<InterpFilterParams>()
                .offset(EIGHTTAP_REGULAR as i32 as isize)
                as *const InterpFilterParams;
        }
        3 => {
            return &*core::ptr::addr_of!(av1_interp_filter_params_list)
                .cast::<InterpFilterParams>()
                .offset(EIGHTTAP_REGULAR as i32 as isize)
                as *const InterpFilterParams;
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/filter.h\0" as *const u8 as *const core::ffi::c_char,
                    278 as u32,
                    (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(
                        *b"av1_get_filter\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            return 0 as *const InterpFilterParams;
        }
    };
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
extern "C-unwind" fn av1_unscaled_value(val: i32, sf: *const scale_factors) -> i32 {
    return val * (1 << SCALE_EXTRA_BITS);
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
extern "C-unwind" fn is_masked_compound_type(type_0: COMPOUND_TYPE) -> i32 {
    return (type_0 as i32 == COMPOUND_WEDGE as i32 || type_0 as i32 == COMPOUND_DIFFWTD as i32)
        as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_intrabc_block(mbmi: *const MB_MODE_INFO) -> i32 {
    return (*mbmi).use_intrabc() as i32;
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
unsafe extern "C-unwind" fn get_buf_by_bd(xd: *const MACROBLOCKD, buf16: *mut u8) -> *mut u8 {
    return if (*(*xd).cur_buf).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        (buf16 as usize >> 1) as *mut u8
    } else {
        buf16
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
static max_neighbor_obmc: [i32; 6] = [0, 1, 2, 3, 4, 4];
#[inline]
unsafe extern "C-unwind" fn is_neighbor_overlappable(mbmi: *const MB_MODE_INFO) -> i32 {
    return is_inter_block(mbmi);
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
unsafe extern "C-unwind" fn av1_num_planes(cm: *const AV1_COMMON) -> i32 {
    return if (*(*cm).seq_params).monochrome as i32 != 0 {
        1
    } else {
        MAX_MB_PLANE
    };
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
unsafe extern "C-unwind" fn init_subpel_params(
    src_mv: *const MV,
    inter_pred_params: *mut InterPredParams,
    subpel_params: *mut SubpelParams,
    width: i32,
    height: i32,
) {
    let sf: *const scale_factors = (*inter_pred_params).scale_factors;
    let ssx: i32 = (*inter_pred_params).subsampling_x;
    let ssy: i32 = (*inter_pred_params).subsampling_y;
    let mut orig_pos_y: i32 = (*inter_pred_params).pix_row << SUBPEL_BITS;
    orig_pos_y += (*src_mv).row as i32 * (1 << 1 - ssy);
    let mut orig_pos_x: i32 = (*inter_pred_params).pix_col << SUBPEL_BITS;
    orig_pos_x += (*src_mv).col as i32 * (1 << 1 - ssx);
    let is_scaled: i32 = av1_is_scaled(sf) as i32;
    let mut pos_x: i32 = 0;
    let mut pos_y: i32 = 0;
    if (is_scaled == 0) as i32 as core::ffi::c_long != 0 {
        pos_y = av1_unscaled_value(orig_pos_y, sf);
        pos_x = av1_unscaled_value(orig_pos_x, sf);
    } else {
        pos_y = av1_scaled_y(orig_pos_y, sf);
        pos_x = av1_scaled_x(orig_pos_x, sf);
    }
    pos_x += SCALE_EXTRA_OFF;
    pos_y += SCALE_EXTRA_OFF;
    let bottom: i32 = height + AOM_INTERP_EXTEND << SCALE_SUBPEL_BITS;
    let right: i32 = width + AOM_INTERP_EXTEND << SCALE_SUBPEL_BITS;
    pos_y = clamp(pos_y, (*inter_pred_params).top, bottom);
    pos_x = clamp(pos_x, (*inter_pred_params).left, right);
    (*subpel_params).pos_x = pos_x;
    (*subpel_params).pos_y = pos_y;
    (*subpel_params).subpel_x = pos_x & SCALE_SUBPEL_MASK;
    (*subpel_params).subpel_y = pos_y & SCALE_SUBPEL_MASK;
    (*subpel_params).xs = (*sf).x_step_q4;
    (*subpel_params).ys = (*sf).y_step_q4;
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
        let fresh0 = &raw mut *interp_filter_params.offset(0);
        *fresh0 = &raw const av1_intrabc_filter_params;
        let fresh1 = &raw mut *interp_filter_params.offset(1);
        *fresh1 = &raw const av1_intrabc_filter_params;
    } else {
        let fresh2 = &raw mut *interp_filter_params.offset(0);
        *fresh2 = av1_get_interp_filter_params_with_block_size(
            (*filter).x_filter as InterpFilter,
            block_width,
        );
        let fresh3 = &raw mut *interp_filter_params.offset(1);
        *fresh3 = av1_get_interp_filter_params_with_block_size(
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
unsafe extern "C-unwind" fn scaled_buffer_offset(
    x_offset: i32,
    y_offset: i32,
    stride: i32,
    sf: *const scale_factors,
) -> i64 {
    let mut x: i32 = 0;
    let mut y: i32 = 0;
    if sf.is_null() {
        x = x_offset;
        y = y_offset;
    } else if av1_is_scaled(sf) != 0 {
        x = av1_scaled_x(x_offset, sf) >> SCALE_EXTRA_BITS;
        y = av1_scaled_y(y_offset, sf) >> SCALE_EXTRA_BITS;
    } else {
        x = av1_unscaled_value(x_offset, sf) >> SCALE_EXTRA_BITS;
        y = av1_unscaled_value(y_offset, sf) >> SCALE_EXTRA_BITS;
    }
    return y as i64 * stride as i64 + x as i64;
}
#[inline]
unsafe extern "C-unwind" fn setup_pred_plane(
    dst: *mut buf_2d,
    bsize: BLOCK_SIZE,
    src: *mut u8,
    width: i32,
    height: i32,
    stride: i32,
    mut mi_row: i32,
    mut mi_col: i32,
    scale: *const scale_factors,
    subsampling_x: i32,
    subsampling_y: i32,
) {
    if subsampling_y != 0 && mi_row & 0x1 != 0 && mi_size_high[bsize as usize] as i32 == 1 {
        mi_row -= 1;
    }
    if subsampling_x != 0 && mi_col & 0x1 != 0 && mi_size_wide[bsize as usize] as i32 == 1 {
        mi_col -= 1;
    }
    let x: i32 = MI_SIZE * mi_col >> subsampling_x;
    let y: i32 = MI_SIZE * mi_row >> subsampling_y;
    (*dst).buf = src.offset(scaled_buffer_offset(x, y, stride, scale) as isize);
    (*dst).buf0 = src;
    (*dst).width = width;
    (*dst).height = height;
    (*dst).stride = stride;
}
#[inline]
unsafe extern "C-unwind" fn enc_calc_subpel_params(
    src_mv: *const MV,
    inter_pred_params: *mut InterPredParams,
    pre: *mut *mut u8,
    subpel_params: *mut SubpelParams,
    src_stride: *mut i32,
) {
    let pre_buf: *mut buf_2d = &raw mut (*inter_pred_params).ref_frame_buf;
    init_subpel_params(
        src_mv,
        inter_pred_params,
        subpel_params,
        (*pre_buf).width,
        (*pre_buf).height,
    );
    *pre = ((*pre_buf).buf0)
        .offset((((*subpel_params).pos_y >> SCALE_SUBPEL_BITS) * (*pre_buf).stride) as isize)
        .offset(((*subpel_params).pos_x >> SCALE_SUBPEL_BITS) as isize);
    *src_stride = (*pre_buf).stride;
}
#[inline]
unsafe extern "C-unwind" fn build_one_inter_predictor(
    dst: *mut u8,
    dst_stride: i32,
    src_mv: *const MV,
    inter_pred_params: *mut InterPredParams,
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
    enc_calc_subpel_params(
        src_mv,
        inter_pred_params,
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
            build_one_inter_predictor(dst, (*dst_buf).stride, &mv, &raw mut inter_pred_params);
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
        build_one_inter_predictor(dst, (*dst_buf).stride, &mv, &raw mut inter_pred_params);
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
) {
    if is_sub8x8_inter(xd, plane, (*mi).bsize, is_intrabc_block(mi), build_for_obmc) {
        if cfg!(debug_assertions) as i32 != 0 && !(bw < 8 || bh < 8) {
            crate::platform::ferrisma_assert_fail(
                b"bw < 8 || bh < 8\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/reconinter_template.inc\0" as *const u8
                    as *const core::ffi::c_char,
                263 as u32,
                (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                    *b"build_inter_predictors\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        build_inter_predictors_sub8x8(cm, xd, plane, mi, mi_x, mi_y);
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
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_enc_build_one_inter_predictor"
)]
pub unsafe extern "C-unwind" fn av1_enc_build_one_inter_predictor(
    dst: *mut u8,
    dst_stride: i32,
    src_mv: *const MV,
    inter_pred_params: *mut InterPredParams,
) {
    build_one_inter_predictor(dst, dst_stride, src_mv, inter_pred_params);
}
unsafe extern "C-unwind" fn enc_build_inter_predictors(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    plane: i32,
    mi: *const MB_MODE_INFO,
    bw: i32,
    bh: i32,
    mi_x: i32,
    mi_y: i32,
) {
    build_inter_predictors(cm, xd, plane, mi, 0, bw, bh, mi_x, mi_y);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_enc_build_inter_predictor_y"
)]
pub unsafe extern "C-unwind" fn av1_enc_build_inter_predictor_y(
    xd: *mut MACROBLOCKD,
    mi_row: i32,
    mi_col: i32,
) {
    let mi_x: i32 = mi_col * MI_SIZE;
    let mi_y: i32 = mi_row * MI_SIZE;
    let pd: *mut macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(AOM_PLANE_Y as isize) as *mut macroblockd_plane;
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
    let dst_buf: *mut buf_2d = &raw mut (*pd).dst;
    let dst: *mut u8 = (*dst_buf).buf;
    let mv: MV = (**((*xd).mi).offset(0)).mv[0].as_mv;
    let sf: *const scale_factors = (*xd).block_ref_scale_factors[0];
    av1_init_inter_params(
        &raw mut inter_pred_params,
        (*pd).width as i32,
        (*pd).height as i32,
        mi_y,
        mi_x,
        (*pd).subsampling_x,
        (*pd).subsampling_y,
        (*xd).bd,
        is_cur_buf_hbd(xd),
        0,
        sf,
        ((*pd).pre).as_mut_ptr(),
        (**((*xd).mi).offset(0)).interp_filters,
    );
    inter_pred_params.conv_params =
        get_conv_params_no_round(0, AOM_PLANE_Y, (*xd).tmp_conv_dst, MAX_SB_SIZE, 0, (*xd).bd);
    inter_pred_params.conv_params.use_dist_wtd_comp_avg = 0;
    av1_enc_build_one_inter_predictor(dst, (*dst_buf).stride, &mv, &raw mut inter_pred_params);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_enc_build_inter_predictor_y_nonrd"
)]
pub unsafe extern "C-unwind" fn av1_enc_build_inter_predictor_y_nonrd(
    xd: *mut MACROBLOCKD,
    inter_pred_params: *mut InterPredParams,
    subpel_params: *const SubpelParams,
) {
    let pd: *mut macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(AOM_PLANE_Y as isize) as *mut macroblockd_plane;
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    let dst_buf: *mut buf_2d = &raw mut (*pd).dst;
    let pre_buf: *const buf_2d = &raw mut *((*pd).pre).as_mut_ptr().offset(0) as *mut buf_2d;
    let src: *const u8 = ((*pre_buf).buf0)
        .offset((((*subpel_params).pos_y >> SCALE_SUBPEL_BITS) * (*pre_buf).stride) as isize)
        .offset(((*subpel_params).pos_x >> SCALE_SUBPEL_BITS) as isize);
    let dst: *mut u8 = (*dst_buf).buf;
    let src_stride: i32 = (*pre_buf).stride;
    let dst_stride: i32 = (*dst_buf).stride;
    (*inter_pred_params).ref_frame_buf = *pre_buf;
    init_interp_filter_params(
        ((*inter_pred_params).interp_filter_params).as_mut_ptr(),
        &(*mbmi).interp_filters.as_filters,
        (*pd).width as i32,
        (*pd).height as i32,
        0,
    );
    av1_make_inter_predictor(
        src,
        src_stride,
        dst,
        dst_stride,
        inter_pred_params,
        subpel_params,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_enc_build_inter_predictor"
)]
pub unsafe extern "C-unwind" fn av1_enc_build_inter_predictor(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    mi_row: i32,
    mi_col: i32,
    mut ctx: *const BUFFER_SET,
    bsize: BLOCK_SIZE,
    plane_from: i32,
    plane_to: i32,
) {
    let mut plane: i32 = plane_from;
    while plane <= plane_to {
        if plane != 0 && !(*xd).is_chroma_ref {
            break;
        }
        let mi_x: i32 = mi_col * MI_SIZE;
        let mi_y: i32 = mi_row * MI_SIZE;
        enc_build_inter_predictors(
            cm,
            xd,
            plane,
            *((*xd).mi).offset(0),
            (*xd).plane[plane as usize].width as i32,
            (*xd).plane[plane as usize].height as i32,
            mi_x,
            mi_y,
        );
        if is_interintra_pred(*((*xd).mi).offset(0)) != 0 {
            let mut default_ctx: BUFFER_SET = {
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
            if ctx.is_null() {
                ctx = &raw mut default_ctx;
            }
            av1_build_interintra_predictor(
                cm,
                xd,
                (*xd).plane[plane as usize].dst.buf,
                (*xd).plane[plane as usize].dst.stride,
                ctx,
                plane,
                bsize,
            );
        }
        plane += 1;
    }
}
unsafe extern "C-unwind" fn setup_address_for_obmc(
    xd: *mut MACROBLOCKD,
    mi_row_offset: i32,
    mi_col_offset: i32,
    ref_mbmi: *mut MB_MODE_INFO,
    ctxt: *mut build_prediction_ctxt,
    num_planes: i32,
) {
    let ref_bsize: BLOCK_SIZE = (if BLOCK_8X8 as i32 > (*ref_mbmi).bsize as i32 {
        BLOCK_8X8 as i32
    } else {
        (*ref_mbmi).bsize as i32
    }) as BLOCK_SIZE;
    let ref_mi_row: i32 = (*xd).mi_row + mi_row_offset;
    let ref_mi_col: i32 = (*xd).mi_col + mi_col_offset;
    let mut plane: i32 = 0;
    while plane < num_planes {
        let pd: *mut macroblockd_plane =
            &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
        setup_pred_plane(
            &raw mut (*pd).dst,
            ref_bsize,
            *((*ctxt).tmp_buf).offset(plane as isize),
            *((*ctxt).tmp_width).offset(plane as isize),
            *((*ctxt).tmp_height).offset(plane as isize),
            *((*ctxt).tmp_stride).offset(plane as isize),
            mi_row_offset,
            mi_col_offset,
            0 as *const scale_factors,
            (*pd).subsampling_x,
            (*pd).subsampling_y,
        );
        plane += 1;
    }
    let frame: MV_REFERENCE_FRAME = (*ref_mbmi).ref_frame[0];
    let ref_buf: *const RefCntBuffer = get_ref_frame_buf((*ctxt).cm, frame);
    let sf: *const scale_factors =
        get_ref_scale_factors_const((*ctxt).cm, frame) as *const scale_factors;
    (*xd).block_ref_scale_factors[0] = sf;
    if av1_is_valid_scale(sf) == 0 {
        aom_internal_error(
            (*xd).error_info as *mut aom_internal_error_info,
            AOM_CODEC_UNSUP_BITSTREAM,
            b"Reference frame has invalid dimensions\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    av1_setup_pre_planes(
        xd,
        0,
        &(*ref_buf).buf,
        ref_mi_row,
        ref_mi_col,
        sf,
        num_planes,
    );
}
#[inline]
unsafe extern "C-unwind" fn build_obmc_prediction(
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
    setup_address_for_obmc(xd, rel_mi_row, rel_mi_col, above_mbmi, ctxt, num_planes);
    let mi_x: i32 = (*xd).mi_col + rel_mi_col << MI_SIZE_LOG2;
    let mi_y: i32 = (*xd).mi_row + rel_mi_row << MI_SIZE_LOG2;
    let bsize: BLOCK_SIZE = (**((*xd).mi).offset(0)).bsize;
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
    let mut j: i32 = 0;
    while j < num_planes {
        let pd: *const macroblockd_plane =
            &raw mut *((*xd).plane).as_mut_ptr().offset(j as isize) as *mut macroblockd_plane;
        let mut bw: i32 = 0;
        let mut bh: i32 = 0;
        if dir != 0 {
            bw = clamp(
                block_size_wide[bsize as usize] as i32 >> (*pd).subsampling_x + 1,
                4,
                block_size_wide[BLOCK_64X64 as i32 as usize] as i32 >> (*pd).subsampling_x + 1,
            );
            bh = (op_mi_size as i32) << MI_SIZE_LOG2 >> (*pd).subsampling_y;
        } else {
            bw = op_mi_size as i32 * MI_SIZE >> (*pd).subsampling_x;
            bh = clamp(
                block_size_high[bsize as usize] as i32 >> (*pd).subsampling_y + 1,
                4,
                block_size_high[BLOCK_64X64 as i32 as usize] as i32 >> (*pd).subsampling_y + 1,
            );
        }
        if !(av1_skip_u4x4_pred_in_obmc(bsize, pd, dir) != 0) {
            let pre_buf: *const buf_2d = &*((*pd).pre).as_ptr().offset(0) as *const buf_2d;
            let mv: MV = (*above_mbmi).mv[0].as_mv;
            av1_init_inter_params(
                &raw mut inter_pred_params,
                bw,
                bh,
                mi_y >> (*pd).subsampling_y,
                mi_x >> (*pd).subsampling_x,
                (*pd).subsampling_x,
                (*pd).subsampling_y,
                (*xd).bd,
                is_cur_buf_hbd(xd),
                0,
                (*xd).block_ref_scale_factors[0],
                pre_buf,
                (*above_mbmi).interp_filters,
            );
            inter_pred_params.conv_params = get_conv_params(0, j, (*xd).bd);
            av1_enc_build_one_inter_predictor(
                (*pd).dst.buf,
                (*pd).dst.stride,
                &mv,
                &raw mut inter_pred_params,
            );
        }
        j += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_build_prediction_by_above_preds"
)]
pub unsafe extern "C-unwind" fn av1_build_prediction_by_above_preds(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    tmp_buf: *mut *mut u8,
    tmp_width: *mut i32,
    tmp_height: *mut i32,
    tmp_stride: *mut i32,
) {
    if !(*xd).up_available {
        return;
    }
    let mut ctxt: build_prediction_ctxt = {
        let init = build_prediction_ctxt {
            cm: cm,
            tmp_buf: tmp_buf as *mut *mut u8,
            tmp_width: tmp_width as *mut i32,
            tmp_height: tmp_height as *mut i32,
            tmp_stride: tmp_stride as *mut i32,
            mb_to_far_edge: (*xd).mb_to_right_edge,
            dcb: core::ptr::null_mut::<core::ffi::c_void>(),
        };
        init
    };
    let bsize: BLOCK_SIZE = (**((*xd).mi).offset(0)).bsize;
    foreach_overlappable_nb_above(
        cm,
        xd,
        max_neighbor_obmc[mi_size_wide_log2[bsize as usize] as usize],
        Some(build_obmc_prediction),
        &raw mut ctxt as *mut build_prediction_ctxt as *mut core::ffi::c_void,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_build_prediction_by_left_preds"
)]
pub unsafe extern "C-unwind" fn av1_build_prediction_by_left_preds(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    tmp_buf: *mut *mut u8,
    tmp_width: *mut i32,
    tmp_height: *mut i32,
    tmp_stride: *mut i32,
) {
    if !(*xd).left_available {
        return;
    }
    let mut ctxt: build_prediction_ctxt = {
        let init = build_prediction_ctxt {
            cm: cm,
            tmp_buf: tmp_buf as *mut *mut u8,
            tmp_width: tmp_width as *mut i32,
            tmp_height: tmp_height as *mut i32,
            tmp_stride: tmp_stride as *mut i32,
            mb_to_far_edge: (*xd).mb_to_bottom_edge,
            dcb: core::ptr::null_mut::<core::ffi::c_void>(),
        };
        init
    };
    let bsize: BLOCK_SIZE = (**((*xd).mi).offset(0)).bsize;
    foreach_overlappable_nb_left(
        cm,
        xd,
        max_neighbor_obmc[mi_size_high_log2[bsize as usize] as usize],
        Some(build_obmc_prediction),
        &raw mut ctxt as *mut build_prediction_ctxt as *mut core::ffi::c_void,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_build_obmc_inter_predictors_sb"
)]
pub unsafe extern "C-unwind" fn av1_build_obmc_inter_predictors_sb(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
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
    av1_setup_obmc_dst_bufs(xd, dst_buf1.as_mut_ptr(), dst_buf2.as_mut_ptr());
    let mi_row: i32 = (*xd).mi_row;
    let mi_col: i32 = (*xd).mi_col;
    av1_build_prediction_by_above_preds(
        cm,
        xd,
        dst_buf1.as_mut_ptr(),
        dst_width1.as_mut_ptr(),
        dst_height1.as_mut_ptr(),
        dst_stride1.as_mut_ptr(),
    );
    av1_build_prediction_by_left_preds(
        cm,
        xd,
        dst_buf2.as_mut_ptr(),
        dst_width2.as_mut_ptr(),
        dst_height2.as_mut_ptr(),
        dst_stride2.as_mut_ptr(),
    );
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
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_build_inter_predictors_for_planes_single_buf"
)]
pub unsafe extern "C-unwind" fn av1_build_inter_predictors_for_planes_single_buf(
    xd: *mut MACROBLOCKD,
    bsize: BLOCK_SIZE,
    plane_from: i32,
    plane_to: i32,
    ref_0: i32,
    ext_dst: *mut *mut u8,
    ext_dst_stride: *mut i32,
) {
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/reconinter_enc.c\0" as *const u8 as *const core::ffi::c_char,
            274 as u32,
            (::core::mem::transmute::<[u8; 49], [core::ffi::c_char; 49]>(
                *b"av1_build_inter_predictors_for_planes_single_buf\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    let mi_row: i32 = (*xd).mi_row;
    let mi_col: i32 = (*xd).mi_col;
    let mi_x: i32 = mi_col * MI_SIZE;
    let mi_y: i32 = mi_row * MI_SIZE;
    let mut warp_types: WarpTypesAllowed = WarpTypesAllowed {
        global_warp_allowed: 0,
        local_warp_allowed: 0,
    };
    let wm: *const WarpedMotionParams = &*((*xd).global_motion)
        .offset(*((*mi).ref_frame).as_ptr().offset(ref_0 as isize) as isize)
        as *const WarpedMotionParams;
    warp_types.global_warp_allowed = is_global_mv_block(mi, (*wm).wmtype);
    warp_types.local_warp_allowed = ((*mi).motion_mode as i32 == WARPED_CAUSAL as i32) as i32;
    let mut plane: i32 = plane_from;
    while plane <= plane_to {
        let pd: *const macroblockd_plane =
            &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
        let plane_bsize: BLOCK_SIZE =
            get_plane_block_size(bsize, (*pd).subsampling_x, (*pd).subsampling_y) as BLOCK_SIZE;
        let bw: i32 = block_size_wide[plane_bsize as usize] as i32;
        let bh: i32 = block_size_high[plane_bsize as usize] as i32;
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
            mi_y >> (*pd).subsampling_y,
            mi_x >> (*pd).subsampling_x,
            (*pd).subsampling_x,
            (*pd).subsampling_y,
            (*xd).bd,
            is_cur_buf_hbd(xd),
            0,
            (*xd).block_ref_scale_factors[ref_0 as usize],
            &*((*pd).pre).as_ptr().offset(ref_0 as isize),
            (*mi).interp_filters,
        );
        inter_pred_params.conv_params = get_conv_params(0, plane, (*xd).bd);
        av1_init_warp_params(
            &raw mut inter_pred_params,
            &raw mut warp_types,
            ref_0,
            xd,
            mi,
        );
        let dst: *mut u8 = get_buf_by_bd(xd, *ext_dst.offset(plane as isize)) as *mut u8;
        let mv: MV = (*mi).mv[ref_0 as usize].as_mv;
        av1_enc_build_one_inter_predictor(
            dst,
            *ext_dst_stride.offset(plane as isize),
            &mv,
            &raw mut inter_pred_params,
        );
        plane += 1;
    }
}
unsafe extern "C-unwind" fn build_masked_compound(
    dst: *mut u8,
    dst_stride: i32,
    src0: *const u8,
    src0_stride: i32,
    src1: *const u8,
    src1_stride: i32,
    comp_data: *const INTERINTER_COMPOUND_DATA,
    sb_type: BLOCK_SIZE,
    h: i32,
    w: i32,
) {
    let subh: i32 = (2 << mi_size_high_log2[sb_type as usize] as i32 == h) as i32;
    let subw: i32 = (2 << mi_size_wide_log2[sb_type as usize] as i32 == w) as i32;
    let mask: *const u8 = av1_get_compound_type_mask(comp_data, sb_type);
    aom_blend_a64_mask_c(
        dst,
        dst_stride as u32,
        src0,
        src0_stride as u32,
        src1,
        src1_stride as u32,
        mask,
        block_size_wide[sb_type as usize] as u32,
        w,
        h,
        subw,
        subh,
    );
}
unsafe extern "C-unwind" fn build_masked_compound_highbd(
    dst_8: *mut u8,
    dst_stride: i32,
    src0_8: *const u8,
    src0_stride: i32,
    src1_8: *const u8,
    src1_stride: i32,
    comp_data: *const INTERINTER_COMPOUND_DATA,
    sb_type: BLOCK_SIZE,
    h: i32,
    w: i32,
    bd: i32,
) {
    let subh: i32 = (2 << mi_size_high_log2[sb_type as usize] as i32 == h) as i32;
    let subw: i32 = (2 << mi_size_wide_log2[sb_type as usize] as i32 == w) as i32;
    let mask: *const u8 = av1_get_compound_type_mask(comp_data, sb_type);
    aom_highbd_blend_a64_mask_c(
        dst_8,
        dst_stride as u32,
        src0_8,
        src0_stride as u32,
        src1_8,
        src1_stride as u32,
        mask,
        block_size_wide[sb_type as usize] as u32,
        w,
        h,
        subw,
        subh,
        bd,
    );
}
unsafe extern "C-unwind" fn build_wedge_inter_predictor_from_buf(
    xd: *mut MACROBLOCKD,
    plane: i32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    ext_dst0: *mut u8,
    ext_dst_stride0: i32,
    ext_dst1: *mut u8,
    ext_dst_stride1: i32,
) {
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let is_compound: i32 = has_second_ref(mbmi) as i32;
    let pd: *mut MACROBLOCKD_PLANE =
        &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut MACROBLOCKD_PLANE;
    let dst_buf: *mut buf_2d = &raw mut (*pd).dst;
    let dst: *mut u8 = ((*dst_buf).buf)
        .offset(((*dst_buf).stride * y) as isize)
        .offset(x as isize);
    (*mbmi).interinter_comp.seg_mask = (*xd).seg_mask;
    let comp_data: *const INTERINTER_COMPOUND_DATA = &raw mut (*mbmi).interinter_comp;
    let is_hbd: i32 = is_cur_buf_hbd(xd) as i32;
    if is_compound != 0 && is_masked_compound_type((*comp_data).type_0) != 0 {
        if plane == 0 && (*comp_data).type_0 as i32 == COMPOUND_DIFFWTD as i32 {
            if is_hbd != 0 {
                av1_build_compound_diffwtd_mask_highbd_c(
                    (*comp_data).seg_mask,
                    (*comp_data).mask_type,
                    (ext_dst0 as usize >> 1) as *mut u8,
                    ext_dst_stride0,
                    (ext_dst1 as usize >> 1) as *mut u8,
                    ext_dst_stride1,
                    h,
                    w,
                    (*xd).bd,
                );
            } else {
                av1_build_compound_diffwtd_mask_c(
                    (*comp_data).seg_mask,
                    (*comp_data).mask_type,
                    ext_dst0,
                    ext_dst_stride0,
                    ext_dst1,
                    ext_dst_stride1,
                    h,
                    w,
                );
            }
        }
        if is_hbd != 0 {
            build_masked_compound_highbd(
                dst,
                (*dst_buf).stride,
                (ext_dst0 as usize >> 1) as *mut u8,
                ext_dst_stride0,
                (ext_dst1 as usize >> 1) as *mut u8,
                ext_dst_stride1,
                comp_data,
                (*mbmi).bsize,
                h,
                w,
                (*xd).bd,
            );
        } else {
            build_masked_compound(
                dst,
                (*dst_buf).stride,
                ext_dst0,
                ext_dst_stride0,
                ext_dst1,
                ext_dst_stride1,
                comp_data,
                (*mbmi).bsize,
                h,
                w,
            );
        }
    } else if is_hbd != 0 {
        aom_highbd_convolve_copy_c(
            ((ext_dst0 as usize) << 1) as *mut u16,
            ext_dst_stride0 as isize,
            ((dst as usize) << 1) as *mut u16,
            (*dst_buf).stride as isize,
            w,
            h,
        );
    } else {
        aom_convolve_copy_c(
            ext_dst0,
            ext_dst_stride0 as isize,
            dst,
            (*dst_buf).stride as isize,
            w,
            h,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_build_wedge_inter_predictor_from_buf"
)]
pub unsafe extern "C-unwind" fn av1_build_wedge_inter_predictor_from_buf(
    xd: *mut MACROBLOCKD,
    bsize: BLOCK_SIZE,
    plane_from: i32,
    plane_to: i32,
    ext_dst0: *mut *mut u8,
    ext_dst_stride0: *mut i32,
    ext_dst1: *mut *mut u8,
    ext_dst_stride1: *mut i32,
) {
    let mut plane: i32 = 0;
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/reconinter_enc.c\0" as *const u8 as *const core::ffi::c_char,
            412 as u32,
            (::core::mem::transmute::<[u8; 41], [core::ffi::c_char; 41]>(
                *b"av1_build_wedge_inter_predictor_from_buf\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    plane = plane_from;
    while plane <= plane_to {
        let plane_bsize: BLOCK_SIZE = get_plane_block_size(
            bsize,
            (*xd).plane[plane as usize].subsampling_x,
            (*xd).plane[plane as usize].subsampling_y,
        ) as BLOCK_SIZE;
        let bw: i32 = block_size_wide[plane_bsize as usize] as i32;
        let bh: i32 = block_size_high[plane_bsize as usize] as i32;
        build_wedge_inter_predictor_from_buf(
            xd,
            plane,
            0,
            0,
            bw,
            bh,
            *ext_dst0.offset(plane as isize),
            *ext_dst_stride0.offset(plane as isize),
            *ext_dst1.offset(plane as isize),
            *ext_dst_stride1.offset(plane as isize),
        );
        plane += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_upsampled_pred_scaled"
)]
pub unsafe extern "C-unwind" fn aom_upsampled_pred_scaled(
    xd: *mut MACROBLOCKD,
    cm: *const AV1_COMMON,
    mi_row: i32,
    mi_col: i32,
    mv: *const MV,
    comp_pred: *mut u8,
    width: i32,
    height: i32,
) -> bool {
    if !xd.is_null() {
        let mi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
        let ref_num: i32 = 0;
        let is_intrabc: i32 = is_intrabc_block(mi) as i32;
        let sf: *const scale_factors = if is_intrabc != 0 {
            &(*cm).sf_identity
        } else {
            (*xd).block_ref_scale_factors[ref_num as usize]
        };
        let is_scaled: i32 = av1_is_scaled(sf) as i32;
        if is_scaled != 0 {
            let plane: i32 = 0;
            let mi_x: i32 = mi_col * MI_SIZE;
            let mi_y: i32 = mi_row * MI_SIZE;
            let pd: *const macroblockd_plane =
                &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize)
                    as *mut macroblockd_plane;
            let dst_buf: *const buf_2d = &(*pd).dst;
            let pre_buf: *const buf_2d = if is_intrabc != 0 {
                dst_buf
            } else {
                &*((*pd).pre).as_ptr().offset(ref_num as isize) as *const buf_2d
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
            inter_pred_params.conv_params = get_conv_params(0, plane, (*xd).bd);
            let filters: int_interpfilters =
                av1_broadcast_interp_filter(EIGHTTAP_REGULAR) as int_interpfilters;
            av1_init_inter_params(
                &raw mut inter_pred_params,
                width,
                height,
                mi_y >> (*pd).subsampling_y,
                mi_x >> (*pd).subsampling_x,
                (*pd).subsampling_x,
                (*pd).subsampling_y,
                (*xd).bd,
                is_cur_buf_hbd(xd),
                is_intrabc,
                sf,
                pre_buf,
                filters,
            );
            av1_enc_build_one_inter_predictor(comp_pred, width, mv, &raw mut inter_pred_params);
            return 1 != 0;
        }
    }
    return 0 != 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_upsampled_pred_c")]
pub unsafe extern "C-unwind" fn aom_upsampled_pred_c(
    xd: *mut MACROBLOCKD,
    cm: *const AV1_COMMON,
    mi_row: i32,
    mi_col: i32,
    mv: *const MV,
    comp_pred: *mut u8,
    width: i32,
    height: i32,
    subpel_x_q3: i32,
    subpel_y_q3: i32,
    ref_0: *const u8,
    ref_stride: i32,
    subpel_search: i32,
) {
    if aom_upsampled_pred_scaled(xd, cm, mi_row, mi_col, mv, comp_pred, width, height) {
        return;
    }
    let filter: *const InterpFilterParams = av1_get_filter(subpel_search);
    if subpel_x_q3 == 0 && subpel_y_q3 == 0 {
        aom_convolve_copy_c(
            ref_0,
            ref_stride as isize,
            comp_pred,
            width as isize,
            width,
            height,
        );
    } else if subpel_y_q3 == 0 {
        let kernel: *const i16 =
            av1_get_interp_filter_subpel_kernel(filter, subpel_x_q3 << 1) as *const i16;
        aom_convolve8_horiz_c(
            ref_0,
            ref_stride as isize,
            comp_pred,
            width as isize,
            kernel,
            16,
            0 as *const i16,
            -1,
            width,
            height,
        );
    } else if subpel_x_q3 == 0 {
        let kernel_0: *const i16 =
            av1_get_interp_filter_subpel_kernel(filter, subpel_y_q3 << 1) as *const i16;
        aom_convolve8_vert_c(
            ref_0,
            ref_stride as isize,
            comp_pred,
            width as isize,
            0 as *const i16,
            -1,
            kernel_0,
            16,
            width,
            height,
        );
    } else {
        let temp: *mut u8 = comp_pred;
        let kernel_x: *const i16 =
            av1_get_interp_filter_subpel_kernel(filter, subpel_x_q3 << 1) as *const i16;
        let kernel_y: *const i16 =
            av1_get_interp_filter_subpel_kernel(filter, subpel_y_q3 << 1) as *const i16;
        let intermediate_height: i32 =
            ((height - 1) * 8 + subpel_y_q3 >> 3) + (*filter).taps as i32;
        if cfg!(debug_assertions) as i32 != 0 && !(intermediate_height <= (1 << 7) * 2 + 16 + 16) {
            crate::platform::ferrisma_assert_fail(
                b"intermediate_height <= (MAX_SB_SIZE * 2 + 16) + 16\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/reconinter_enc.c\0" as *const u8
                    as *const core::ffi::c_char,
                494 as u32,
                (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                    *b"aom_upsampled_pred_c\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        aom_convolve8_horiz_c(
            ref_0.offset(-((ref_stride * (((*filter).taps as i32 >> 1) - 1)) as isize)),
            ref_stride as isize,
            temp,
            MAX_SB_SIZE as isize,
            kernel_x,
            16,
            0 as *const i16,
            -1,
            width,
            intermediate_height,
        );
        aom_convolve8_vert_c(
            temp.offset((MAX_SB_SIZE * (((*filter).taps as i32 >> 1) - 1)) as isize),
            MAX_SB_SIZE as isize,
            comp_pred,
            width as isize,
            0 as *const i16,
            -1,
            kernel_y,
            16,
            width,
            height,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_comp_avg_upsampled_pred_c"
)]
pub unsafe extern "C-unwind" fn aom_comp_avg_upsampled_pred_c(
    xd: *mut MACROBLOCKD,
    cm: *const AV1_COMMON,
    mi_row: i32,
    mi_col: i32,
    mv: *const MV,
    mut comp_pred: *mut u8,
    mut pred: *const u8,
    width: i32,
    height: i32,
    subpel_x_q3: i32,
    subpel_y_q3: i32,
    ref_0: *const u8,
    ref_stride: i32,
    subpel_search: i32,
) {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    aom_upsampled_pred_c(
        xd,
        cm,
        mi_row,
        mi_col,
        mv,
        comp_pred,
        width,
        height,
        subpel_x_q3,
        subpel_y_q3,
        ref_0,
        ref_stride,
        subpel_search,
    );
    i = 0;
    while i < height {
        j = 0;
        while j < width {
            *comp_pred.offset(j as isize) = (*comp_pred.offset(j as isize) as i32
                + *pred.offset(j as isize) as i32
                + (1 << 1 >> 1)
                >> 1) as u8;
            j += 1;
        }
        comp_pred = comp_pred.offset(width as isize);
        pred = pred.offset(width as isize);
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_comp_mask_upsampled_pred"
)]
pub unsafe extern "C-unwind" fn aom_comp_mask_upsampled_pred(
    xd: *mut MACROBLOCKD,
    cm: *const AV1_COMMON,
    mi_row: i32,
    mi_col: i32,
    mv: *const MV,
    comp_pred: *mut u8,
    pred: *const u8,
    width: i32,
    height: i32,
    subpel_x_q3: i32,
    subpel_y_q3: i32,
    ref_0: *const u8,
    ref_stride: i32,
    mask: *const u8,
    mask_stride: i32,
    invert_mask: i32,
    subpel_search: i32,
) {
    aom_upsampled_pred_c(
        xd,
        cm,
        mi_row,
        mi_col,
        mv,
        comp_pred,
        width,
        height,
        subpel_x_q3,
        subpel_y_q3,
        ref_0,
        ref_stride,
        subpel_search,
    );
    aom_comp_mask_pred_c(
        comp_pred,
        pred,
        width,
        height,
        comp_pred,
        width,
        mask,
        mask_stride,
        invert_mask,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_upsampled_pred_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_upsampled_pred_c(
    xd: *mut MACROBLOCKD,
    cm: *const AV1Common,
    mi_row: i32,
    mi_col: i32,
    mv: *const MV,
    comp_pred8: *mut u8,
    width: i32,
    height: i32,
    subpel_x_q3: i32,
    subpel_y_q3: i32,
    ref8: *const u8,
    ref_stride: i32,
    bd: i32,
    subpel_search: i32,
) {
    if aom_upsampled_pred_scaled(
        xd,
        cm as *const AV1_COMMON,
        mi_row,
        mi_col,
        mv,
        comp_pred8,
        width,
        height,
    ) {
        return;
    }
    let filter: *const InterpFilterParams = av1_get_filter(subpel_search);
    if subpel_x_q3 == 0 && subpel_y_q3 == 0 {
        let ref_0: *const u16 = ((ref8 as usize) << 1) as *mut u16;
        let comp_pred: *mut u16 = ((comp_pred8 as usize) << 1) as *mut u16;
        aom_highbd_convolve_copy_c(
            ref_0,
            ref_stride as isize,
            comp_pred,
            width as isize,
            width,
            height,
        );
    } else if subpel_y_q3 == 0 {
        let kernel: *const i16 =
            av1_get_interp_filter_subpel_kernel(filter, subpel_x_q3 << 1) as *const i16;
        aom_highbd_convolve8_horiz_c(
            ref8,
            ref_stride as isize,
            comp_pred8,
            width as isize,
            kernel,
            16,
            0 as *const i16,
            -1,
            width,
            height,
            bd,
        );
    } else if subpel_x_q3 == 0 {
        let kernel_0: *const i16 =
            av1_get_interp_filter_subpel_kernel(filter, subpel_y_q3 << 1) as *const i16;
        aom_highbd_convolve8_vert_c(
            ref8,
            ref_stride as isize,
            comp_pred8,
            width as isize,
            0 as *const i16,
            -1,
            kernel_0,
            16,
            width,
            height,
            bd,
        );
    } else {
        let temp: *mut u16 = ((comp_pred8 as usize) << 1) as *mut u16;
        let ref_1: *const u16 = ((ref8 as usize) << 1) as *mut u16;
        let kernel_x: *const i16 =
            av1_get_interp_filter_subpel_kernel(filter, subpel_x_q3 << 1) as *const i16;
        let kernel_y: *const i16 =
            av1_get_interp_filter_subpel_kernel(filter, subpel_y_q3 << 1) as *const i16;
        let intermediate_height: i32 =
            ((height - 1) * 8 + subpel_y_q3 >> 3) + (*filter).taps as i32;
        if cfg!(debug_assertions) as i32 != 0 && !(intermediate_height <= (1 << 7) * 2 + 16 + 16) {
            crate::platform::ferrisma_assert_fail(
                b"intermediate_height <= (MAX_SB_SIZE * 2 + 16) + 16\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/reconinter_enc.c\0" as *const u8
                    as *const core::ffi::c_char,
                577 as u32,
                (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                    *b"aom_highbd_upsampled_pred_c\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        aom_highbd_convolve8_horiz_c(
            (ref_1.offset(-((ref_stride * (((*filter).taps as i32 >> 1) - 1)) as isize)) as usize
                >> 1) as *mut u8,
            ref_stride as isize,
            (temp as usize >> 1) as *mut u8,
            MAX_SB_SIZE as isize,
            kernel_x,
            16,
            0 as *const i16,
            -1,
            width,
            intermediate_height,
            bd,
        );
        aom_highbd_convolve8_vert_c(
            (temp.offset(((1 << 7) * (((*filter).taps as i32 >> 1) - 1)) as isize) as usize >> 1)
                as *mut u8,
            MAX_SB_SIZE as isize,
            comp_pred8,
            width as isize,
            0 as *const i16,
            -1,
            kernel_y,
            16,
            width,
            height,
            bd,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_comp_avg_upsampled_pred_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_comp_avg_upsampled_pred_c(
    xd: *mut MACROBLOCKD,
    cm: *const AV1Common,
    mi_row: i32,
    mi_col: i32,
    mv: *const MV,
    comp_pred8: *mut u8,
    pred8: *const u8,
    width: i32,
    height: i32,
    subpel_x_q3: i32,
    subpel_y_q3: i32,
    ref8: *const u8,
    ref_stride: i32,
    bd: i32,
    subpel_search: i32,
) {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let mut pred: *const u16 = ((pred8 as usize) << 1) as *mut u16;
    let mut comp_pred: *mut u16 = ((comp_pred8 as usize) << 1) as *mut u16;
    aom_highbd_upsampled_pred_c(
        xd,
        cm,
        mi_row,
        mi_col,
        mv,
        comp_pred8,
        width,
        height,
        subpel_x_q3,
        subpel_y_q3,
        ref8,
        ref_stride,
        bd,
        subpel_search,
    );
    i = 0;
    while i < height {
        j = 0;
        while j < width {
            *comp_pred.offset(j as isize) = (*pred.offset(j as isize) as i32
                + *comp_pred.offset(j as isize) as i32
                + (1 << 1 >> 1)
                >> 1) as u16;
            j += 1;
        }
        comp_pred = comp_pred.offset(width as isize);
        pred = pred.offset(width as isize);
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_comp_mask_upsampled_pred"
)]
pub unsafe extern "C-unwind" fn aom_highbd_comp_mask_upsampled_pred(
    xd: *mut MACROBLOCKD,
    cm: *const AV1Common,
    mi_row: i32,
    mi_col: i32,
    mv: *const MV,
    comp_pred8: *mut u8,
    pred8: *const u8,
    width: i32,
    height: i32,
    subpel_x_q3: i32,
    subpel_y_q3: i32,
    ref8: *const u8,
    ref_stride: i32,
    mask: *const u8,
    mask_stride: i32,
    invert_mask: i32,
    bd: i32,
    subpel_search: i32,
) {
    aom_highbd_upsampled_pred_c(
        xd,
        cm,
        mi_row,
        mi_col,
        mv,
        comp_pred8,
        width,
        height,
        subpel_x_q3,
        subpel_y_q3,
        ref8,
        ref_stride,
        bd,
        subpel_search,
    );
    aom_highbd_comp_mask_pred_c(
        comp_pred8,
        pred8,
        width,
        height,
        comp_pred8,
        width,
        mask,
        mask_stride,
        invert_mask,
    );
}
