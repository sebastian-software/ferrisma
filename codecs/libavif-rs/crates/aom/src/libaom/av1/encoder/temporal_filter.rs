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

// Ported from upstream/aom/av1/encoder/temporal_filter.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::odintrin::OD_DIVU_SMALL_CONSTS;
use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_memalign};
use crate::aom_scale::generic::yv12config::{aom_free_frame_buffer, aom_realloc_frame_buffer};
use crate::aom_scale::generic::yv12extend::aom_extend_frame_borders_c;
use crate::av1::common::blockd::av1_setup_block_planes;
use crate::av1::common::common_data::av1_ss_size_lookup;
use crate::av1::common::quant_common::av1_ac_quant_QTX;
use crate::av1::common::scale::av1_setup_scale_factors_for_frame;
use crate::av1::encoder::encodeframe::av1_setup_src_planes;
use crate::av1::encoder::ethread::av1_tf_do_filtering_mt;
use crate::av1::encoder::gop_structure::av1_gop_check_forward_keyframe;
use crate::av1::encoder::intra_mode_search::av1_calc_normalized_variance;
use crate::av1::encoder::lookahead::{av1_lookahead_depth, av1_lookahead_peek};
use crate::av1::encoder::mcomp::{
    av1_full_pixel_search, av1_init_motion_compensation, av1_init_search_range,
    av1_make_default_fullpel_ms_params, av1_make_default_subpel_ms_params,
};
use crate::av1::encoder::pass2_strategy::av1_calc_arf_boost;
use crate::av1::encoder::ratectrl::av1_convert_qindex_to_q;
use crate::av1::encoder::reconinter_enc::av1_enc_build_one_inter_predictor;
use crate::av1::encoder::types::*;
use crate::platform::libm::{exp, log, log1p, pow, sqrt};
use crate::types::*;
use libc::{abs, memset};

#[derive(Copy, Clone)]
#[repr(C)]
pub union FloatBits {
    pub as_float: f32,
    pub as_int32: i32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub union PredictionBuffer {
    pub __aom_align_buf16: [crate::platform::Align16; 0],

    pub buf16: [u16; 16384],
    pub __aom_align_buf8: [crate::platform::Align16; 0],
    pub buf8: [u8; 16384],
}
#[inline(always)]
unsafe extern "C-unwind" fn iroundpf(x: f32) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !(x as f64 >= 0.0f64) {
        crate::platform::ferrisma_assert_fail(
            b"x >= 0.0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/mathutils.h\0" as *const u8 as *const core::ffi::c_char,
            91 as u32,
            (::core::mem::transmute::<[u8; 9], [core::ffi::c_char; 9]>(*b"iroundpf\0")).as_ptr(),
        );
    } else {
    };
    return (x + 0.5f32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn approx_exp(y: f32) -> f32 {
    let mut container: FloatBits = FloatBits { as_float: 0. };
    container.as_int32 = (y * A) as i32 + (((B as i32) << 23) - C as i32);
    return container.as_float;
}
pub const A: f32 = (1 << 23) as f32 / 0.69314718056f32;
pub const B: i32 = 127;
pub const C: i32 = 60801;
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
static mi_size_wide_log2: [u8; 22] = [
    0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 4, 4, 4, 5, 5, 0, 2, 1, 3, 2, 4,
];
static mi_size_high_log2: [u8; 22] = [
    0, 1, 0, 1, 2, 1, 2, 3, 2, 3, 4, 3, 4, 5, 4, 5, 2, 0, 3, 1, 4, 2,
];
static block_size_wide: [u8; 22] = [
    4, 4, 8, 8, 8, 16, 16, 16, 32, 32, 32, 64, 64, 64, 128, 128, 4, 16, 8, 32, 16, 64,
];
static block_size_high: [u8; 22] = [
    4, 8, 4, 8, 16, 8, 16, 32, 16, 32, 64, 32, 64, 128, 64, 128, 16, 4, 32, 8, 64, 16,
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
unsafe extern "C-unwind" fn is_cur_buf_hbd(xd: *const MACROBLOCKD) -> i32 {
    return if (*(*xd).cur_buf).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        1
    } else {
        0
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
unsafe extern "C-unwind" fn init_interp_filter_params(
    interp_filter_params: *mut *const InterpFilterParams,
    filter: *const InterpFilters,
    block_width: i32,
    block_height: i32,
    is_intrabc: i32,
) {
    if is_intrabc as core::ffi::c_long != 0 {
        let fresh3 = &raw mut *interp_filter_params.offset(0);
        *fresh3 = &raw const av1_intrabc_filter_params;
        let fresh4 = &raw mut *interp_filter_params.offset(1);
        *fresh4 = &raw const av1_intrabc_filter_params;
    } else {
        let fresh5 = &raw mut *interp_filter_params.offset(0);
        *fresh5 = av1_get_interp_filter_params_with_block_size(
            (*filter).x_filter as InterpFilter,
            block_width,
        );
        let fresh6 = &raw mut *interp_filter_params.offset(1);
        *fresh6 = av1_get_interp_filter_params_with_block_size(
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
unsafe extern "C-unwind" fn av1_is_subpelmv_in_range(
    mv_limits: *const SubpelMvLimits,
    mv: MV,
) -> i32 {
    return (mv.col as i32 >= (*mv_limits).col_min
        && mv.col as i32 <= (*mv_limits).col_max
        && mv.row as i32 >= (*mv_limits).row_min
        && mv.row as i32 <= (*mv_limits).row_max) as i32;
}
static SQRT_PI_BY_2: f64 = 1.25331413732f64;
#[inline]
unsafe extern "C-unwind" fn tf_alloc_and_reset_data(
    tf_data: *mut TemporalFilterData,
    num_pels: i32,
    is_high_bitdepth: i32,
) -> bool {
    (*tf_data).tmp_mbmi = aom_calloc(1 as usize, ::core::mem::size_of::<MB_MODE_INFO>() as usize)
        as *mut MB_MODE_INFO;
    (*tf_data).accum = aom_memalign(
        16 as usize,
        (num_pels as usize).wrapping_mul(::core::mem::size_of::<u32>() as usize),
    ) as *mut u32;
    (*tf_data).count = aom_memalign(
        16 as usize,
        (num_pels as usize).wrapping_mul(::core::mem::size_of::<u16>() as usize),
    ) as *mut u16;
    if is_high_bitdepth != 0 {
        (*tf_data).pred = (aom_memalign(
            32 as usize,
            ((num_pels * 2) as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
        ) as usize
            >> 1) as *mut u8;
    } else {
        (*tf_data).pred = aom_memalign(
            32 as usize,
            (num_pels as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
        ) as *mut u8;
    }
    if !(!((*tf_data).tmp_mbmi).is_null()
        && !((*tf_data).accum).is_null()
        && !((*tf_data).count).is_null()
        && !((*tf_data).pred).is_null())
    {
        return 0 != 0;
    }
    memset(
        &raw mut (*tf_data).diff as *mut FRAME_DIFF as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<FRAME_DIFF>() as usize,
    );
    return 1 != 0;
}
#[inline]
unsafe extern "C-unwind" fn tf_setup_macroblockd(
    mbd: *mut MACROBLOCKD,
    tf_data: *mut TemporalFilterData,
    scale: *const scale_factors,
) {
    (*mbd).block_ref_scale_factors[0] = scale;
    (*mbd).block_ref_scale_factors[1] = scale;
    (*mbd).mi = &raw mut (*tf_data).tmp_mbmi;
    (**((*mbd).mi).offset(0)).motion_mode = SIMPLE_TRANSLATION as i32 as MOTION_MODE;
}
#[inline]
unsafe extern "C-unwind" fn tf_dealloc_data(
    tf_data: *mut TemporalFilterData,
    is_high_bitdepth: i32,
) {
    if is_high_bitdepth != 0 {
        (*tf_data).pred = (((*tf_data).pred as usize) << 1) as *mut u16 as *mut u8;
    }
    aom_free((*tf_data).tmp_mbmi as *mut core::ffi::c_void);
    (*tf_data).tmp_mbmi = 0 as *mut MB_MODE_INFO;
    aom_free((*tf_data).accum as *mut core::ffi::c_void);
    (*tf_data).accum = 0 as *mut u32;
    aom_free((*tf_data).count as *mut core::ffi::c_void);
    (*tf_data).count = 0 as *mut u16;
    aom_free((*tf_data).pred as *mut core::ffi::c_void);
    (*tf_data).pred = 0 as *mut u8;
}
#[inline]
unsafe extern "C-unwind" fn tf_save_state(
    mbd: *mut MACROBLOCKD,
    input_mbmi: *mut *mut *mut MB_MODE_INFO,
    input_buffer: *mut *mut u8,
    num_planes: i32,
) {
    let mut i: i32 = 0;
    while i < num_planes {
        let fresh10 = &raw mut *input_buffer.offset(i as isize);
        *fresh10 = (*mbd).plane[i as usize].pre[0].buf;
        i += 1;
    }
    *input_mbmi = (*mbd).mi;
}
#[inline]
unsafe extern "C-unwind" fn tf_restore_state(
    mbd: *mut MACROBLOCKD,
    input_mbmi: *mut *mut MB_MODE_INFO,
    input_buffer: *mut *mut u8,
    num_planes: i32,
) {
    let mut i: i32 = 0;
    while i < num_planes {
        (*mbd).plane[i as usize].pre[0].buf = *input_buffer.offset(i as isize);
        i += 1;
    }
    (*mbd).mi = input_mbmi;
}
#[inline]
extern "C-unwind" fn get_num_blocks(frame_length: i32, mb_length: i32) -> i32 {
    return (frame_length + mb_length - 1) / mb_length;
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
unsafe extern "C-unwind" fn subblock_motion_search(
    cpi: *mut AV1_COMP,
    mb: *mut MACROBLOCK,
    frame_to_filter: *const YV12_BUFFER_CONFIG,
    ref_frame: *const YV12_BUFFER_CONFIG,
    tf_block_size: BLOCK_SIZE,
    mb_row: i32,
    mb_col: i32,
    subblock_size: BLOCK_SIZE,
    idx: i32,
    subblock_ofst_i: i32,
    subblock_ofst_j: i32,
    full_ms_params: *mut FULLPEL_MOTION_SEARCH_PARAMS,
    ms_params: *mut SUBPEL_MOTION_SEARCH_PARAMS,
    ref_mv: *const MV,
    start_mv: FULLPEL_MV,
    search_site_cfg: *const search_site_config,
    search_method: SEARCH_METHODS,
    mv_cost_type: MV_COST_TYPE,
    step_param: i32,
    subpel_ms_type: SUBPEL_SEARCH_TYPE,
    subblock_mvs: *mut MV,
    subblock_mses: *mut i32,
    best_mv_stats: *mut FULLPEL_MV_STATS,
    q: i32,
) {
    let mbd: *mut MACROBLOCKD = &raw mut (*mb).e_mbd;
    let mb_height: i32 = block_size_high[tf_block_size as usize] as i32;
    let mb_width: i32 = block_size_wide[tf_block_size as usize] as i32;
    let mi_h: i32 = mi_size_high_log2[tf_block_size as usize] as i32;
    let mi_w: i32 = mi_size_wide_log2[tf_block_size as usize] as i32;
    let y_stride: i32 = (*frame_to_filter).c2rust_unnamed_3.c2rust_unnamed.y_stride;
    if cfg!(debug_assertions) as i32 != 0
        && !(y_stride == (*ref_frame).c2rust_unnamed_3.c2rust_unnamed.y_stride)
    {
        crate::platform::ferrisma_assert_fail(
            b"y_stride == ref_frame->y_stride\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/temporal_filter.c\0" as *const u8
                as *const core::ffi::c_char,
            74 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"subblock_motion_search\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let y_offset: i32 = mb_row * mb_height * y_stride + mb_col * mb_width;
    let subblock_height: i32 = block_size_high[subblock_size as usize] as i32;
    let subblock_width: i32 = block_size_wide[subblock_size as usize] as i32;
    let subblock_pels: i32 = subblock_height * subblock_width;
    let mut best_mv: int_mv = int_mv { as_int: 0 };
    let mut sse: u32 = 0;
    let mut error: u32 = 0;
    let mut distortion: i32 = 0;
    let mut cost_list: [i32; 5] = [0; 5];
    av1_set_mv_row_limits(
        &raw mut (*cpi).common.mi_params,
        &raw mut (*mb).mv_limits,
        (mb_row << mi_h) + (subblock_ofst_i >> MI_SIZE_LOG2),
        subblock_height >> MI_SIZE_LOG2,
        (*cpi).oxcf.border_in_pixels,
    );
    av1_set_mv_col_limits(
        &raw mut (*cpi).common.mi_params,
        &raw mut (*mb).mv_limits,
        (mb_col << mi_w) + (subblock_ofst_j >> MI_SIZE_LOG2),
        subblock_width >> MI_SIZE_LOG2,
        (*cpi).oxcf.border_in_pixels,
    );
    let boffset: i32 = subblock_ofst_i * y_stride + subblock_ofst_j;
    (*mb).plane[0].src.buf = ((*frame_to_filter).c2rust_unnamed_4.c2rust_unnamed.y_buffer)
        .offset(y_offset as isize)
        .offset(boffset as isize);
    (*mbd).plane[0].pre[0].buf = ((*ref_frame).c2rust_unnamed_4.c2rust_unnamed.y_buffer)
        .offset(y_offset as isize)
        .offset(boffset as isize);
    av1_make_default_fullpel_ms_params(
        full_ms_params,
        cpi,
        mb,
        subblock_size,
        ref_mv,
        start_mv,
        search_site_cfg as *const search_site_config,
        search_method,
        0,
    );
    (*full_ms_params).run_mesh_search = 1;
    (*full_ms_params).mv_cost_params.mv_cost_type = mv_cost_type;
    if (*cpi).sf.mv_sf.prune_mesh_search as u32 == PRUNE_MESH_SEARCH_LVL_1 as i32 as u32 {
        (*full_ms_params).prune_mesh_search = if q <= 20 { 0 } else { 1 };
        (*full_ms_params).mesh_search_mv_diff_threshold = 2;
    }
    av1_full_pixel_search(
        start_mv,
        full_ms_params,
        step_param,
        cond_cost_list(cpi, cost_list.as_mut_ptr()),
        &raw mut best_mv.as_fullmv,
        best_mv_stats,
        0 as *mut FULLPEL_MV,
    );
    av1_make_default_subpel_ms_params(
        ms_params,
        cpi,
        mb,
        subblock_size,
        ref_mv,
        cost_list.as_mut_ptr(),
    );
    (*ms_params).forced_stop = EIGHTH_PEL as i32 as SUBPEL_FORCE_STOP;
    (*ms_params).var_params.subpel_search_type = subpel_ms_type;
    (*ms_params).mv_cost_params.mv_cost_type = MV_COST_NONE as i32 as MV_COST_TYPE;
    (*best_mv_stats).err_cost = 0;
    let subpel_start_mv: MV = get_mv_from_fullmv(&raw mut best_mv.as_fullmv);
    if cfg!(debug_assertions) as i32 != 0
        && av1_is_subpelmv_in_range(&raw mut (*ms_params).mv_limits, subpel_start_mv) == 0
    {
        crate::platform::ferrisma_assert_fail(
            b"av1_is_subpelmv_in_range(&ms_params->mv_limits, subpel_start_mv)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/temporal_filter.c\0" as *const u8
                as *const core::ffi::c_char,
            126 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"subblock_motion_search\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    error = ((*cpi).mv_search_params.find_fractional_mv_step).expect("non-null function pointer")(
        &raw mut (*mb).e_mbd,
        &raw mut (*cpi).common,
        ms_params,
        subpel_start_mv,
        best_mv_stats,
        &raw mut best_mv.as_mv,
        &raw mut distortion,
        &raw mut sse,
        0 as *mut int_mv,
    ) as u32;
    *subblock_mses.offset(idx as isize) = error
        .wrapping_add((subblock_pels >> 1) as u32)
        .wrapping_div(subblock_pels as u32) as i32;
    *subblock_mvs.offset(idx as isize) = best_mv.as_mv;
}
#[inline]
unsafe extern "C-unwind" fn get_log_var_4x4sub_blk(
    cpi: *mut AV1_COMP,
    frame_to_filter: *const YV12_BUFFER_CONFIG,
    mb_row: i32,
    mb_col: i32,
    block_size: BLOCK_SIZE,
    blk_4x4_var_min: *mut f64,
    blk_4x4_var_max: *mut f64,
    is_hbd: i32,
) {
    let mb_height: i32 = block_size_high[block_size as usize] as i32;
    let mb_width: i32 = block_size_wide[block_size as usize] as i32;
    let mut var_min: i32 = i32::MAX;
    let mut var_max: i32 = 0;
    let src_stride: i32 = (*frame_to_filter).c2rust_unnamed_3.c2rust_unnamed.y_stride;
    let y_offset: i32 = mb_row * mb_height * src_stride + mb_col * mb_width;
    let src_buf: *const u8 =
        ((*frame_to_filter).c2rust_unnamed_4.c2rust_unnamed.y_buffer).offset(y_offset as isize);
    let vf: aom_variance_fn_t = (*(*cpi).ppi).fn_ptr[BLOCK_4X4 as i32 as usize].vf;
    let mut i: i32 = 0;
    while i < mb_height {
        let mut j: i32 = 0;
        while j < mb_width {
            let var: i32 = av1_calc_normalized_variance(
                vf,
                src_buf.offset((i * src_stride) as isize).offset(j as isize),
                src_stride,
                is_hbd,
            ) as i32;
            var_min = if var_min < var { var_min } else { var };
            var_max = if var_max > var { var_max } else { var };
            j += MI_SIZE;
        }
        i += MI_SIZE;
    }
    *blk_4x4_var_min = log1p(var_min as f64 / 16.0f64);
    *blk_4x4_var_max = log1p(var_max as f64 / 16.0f64);
}
unsafe extern "C-unwind" fn get_q(cpi: *const AV1_COMP) -> i32 {
    let gf_group: *const GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    let frame_type: FRAME_TYPE = (*gf_group).frame_type[(*cpi).gf_frame_index as usize];
    if (*cpi).oxcf.rc_cfg.mode as u32 == AOM_Q as i32 as u32 {
        let cq_level: i32 = (*cpi).oxcf.rc_cfg.cq_level;
        return av1_convert_qindex_to_q(cq_level, (*(*cpi).common.seq_params).bit_depth) as i32;
    }
    let q: i32 = av1_convert_qindex_to_q(
        (*(*cpi).ppi).p_rc.avg_frame_qindex[frame_type as usize],
        (*(*cpi).common.seq_params).bit_depth,
    ) as i32;
    return q;
}
unsafe extern "C-unwind" fn tf_motion_search(
    cpi: *mut AV1_COMP,
    mb: *mut MACROBLOCK,
    frame_to_filter: *const YV12_BUFFER_CONFIG,
    ref_frame: *const YV12_BUFFER_CONFIG,
    block_size: BLOCK_SIZE,
    mb_row: i32,
    mb_col: i32,
    ref_mv: *mut MV,
    allow_me_for_sub_blks: bool,
    subblock_mvs: *mut MV,
    subblock_mses: *mut i32,
    is_dc_diff_large: *mut i32,
    is_low_cntras: *mut i32,
) {
    let min_frame_size: i32 = if (*cpi).common.width < (*cpi).common.height {
        (*cpi).common.width
    } else {
        (*cpi).common.height
    };
    let mb_height: i32 = block_size_high[block_size as usize] as i32;
    let mb_width: i32 = block_size_wide[block_size as usize] as i32;
    let mb_pels: i32 = mb_height * mb_width;
    let y_stride: i32 = (*frame_to_filter).c2rust_unnamed_3.c2rust_unnamed.y_stride;
    let src_width: i32 = (*frame_to_filter).c2rust_unnamed.c2rust_unnamed.y_width;
    let ref_width: i32 = (*ref_frame).c2rust_unnamed.c2rust_unnamed.y_width;
    if cfg!(debug_assertions) as i32 != 0
        && !(y_stride == (*ref_frame).c2rust_unnamed_3.c2rust_unnamed.y_stride)
    {
        crate::platform::ferrisma_assert_fail(
            b"y_stride == ref_frame->y_stride\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/temporal_filter.c\0" as *const u8
                as *const core::ffi::c_char,
            246 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"tf_motion_search\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(src_width == ref_width) {
        crate::platform::ferrisma_assert_fail(
            b"src_width == ref_width\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/temporal_filter.c\0" as *const u8
                as *const core::ffi::c_char,
            247 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"tf_motion_search\0"))
                .as_ptr(),
        );
    } else {
    };
    let y_offset: i32 = mb_row * mb_height * y_stride + mb_col * mb_width;
    let mbd: *mut MACROBLOCKD = &raw mut (*mb).e_mbd;
    let ori_src_buf: buf_2d = (*mb).plane[0].src;
    let ori_pre_buf: buf_2d = (*mbd).plane[0].pre[0];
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
    let step_param: i32 = av1_init_search_range(
        if (*frame_to_filter)
            .c2rust_unnamed_1
            .c2rust_unnamed
            .y_crop_width
            > (*frame_to_filter)
                .c2rust_unnamed_2
                .c2rust_unnamed
                .y_crop_height
        {
            (*frame_to_filter)
                .c2rust_unnamed_1
                .c2rust_unnamed
                .y_crop_width
        } else {
            (*frame_to_filter)
                .c2rust_unnamed_2
                .c2rust_unnamed
                .y_crop_height
        },
    ) as i32;
    let subpel_search_type: SUBPEL_SEARCH_TYPE = USE_8_TAPS as i32 as SUBPEL_SEARCH_TYPE;
    let force_integer_mv: i32 = (*cpi).common.features.cur_frame_force_integer_mv as i32;
    let mv_cost_type: MV_COST_TYPE = (if min_frame_size >= 720 {
        MV_COST_L1_HDRES as i32
    } else if min_frame_size >= 480 {
        MV_COST_L1_MIDRES as i32
    } else {
        MV_COST_L1_LOWRES as i32
    }) as MV_COST_TYPE;
    let mut start_mv: FULLPEL_MV = get_fullmv_from_mv(ref_mv);
    let baseline_mv: MV = kZeroMv;
    (*mb).plane[0].src.buf =
        ((*frame_to_filter).c2rust_unnamed_4.c2rust_unnamed.y_buffer).offset(y_offset as isize);
    (*mb).plane[0].src.stride = y_stride;
    (*mb).plane[0].src.width = src_width;
    (*mbd).plane[0].pre[0].buf =
        ((*ref_frame).c2rust_unnamed_4.c2rust_unnamed.y_buffer).offset(y_offset as isize);
    (*mbd).plane[0].pre[0].stride = y_stride;
    (*mbd).plane[0].pre[0].width = ref_width;
    (*mbd).mi_row = mb_row
        * (block_size_high[block_size as usize] as i32
            / block_size_high[BLOCK_4X4 as i32 as usize] as i32);
    (*mbd).mi_col = mb_col
        * (block_size_wide[block_size as usize] as i32
            / block_size_wide[BLOCK_4X4 as i32 as usize] as i32);
    *is_dc_diff_large = 0;
    *is_low_cntras = 0;
    let search_method: SEARCH_METHODS = NSTEP as i32 as SEARCH_METHODS;
    let search_site_cfg: *const search_site_config =
        av1_get_search_site_config(cpi, mb, search_method);
    let mut sse: u32 = 0;
    let mut error: u32 = 0;
    let mut distortion: i32 = 0;
    let mut cost_list: [i32; 5] = [0; 5];
    let is_high_bitdepth: i32 = is_cur_buf_hbd(mbd) as i32;
    let mut dclevel: PredictionBuffer = PredictionBuffer { buf16: [0; 16384] };
    if is_high_bitdepth != 0 {
        memset(
            (dclevel.buf16).as_mut_ptr() as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<[u16; 16384]>() as usize,
        );
    } else {
        memset(
            (dclevel.buf8).as_mut_ptr() as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<[u8; 16384]>() as usize,
        );
    }
    let dclevel_stride: i32 = block_size_wide[block_size as usize] as i32;
    let mut src_var: i64 = i32::MAX as i64;
    if (*cpi).oxcf.algo_cfg.sharpness != 0 {
        src_var = ((*(*cpi).ppi).fn_ptr[block_size as usize].vf).expect("non-null function pointer")(
            (*mb).plane[0].src.buf,
            y_stride,
            if is_high_bitdepth != 0 {
                ((dclevel.buf16).as_mut_ptr() as usize >> 1) as *mut u8
            } else {
                (dclevel.buf8).as_mut_ptr()
            },
            dclevel_stride,
            &raw mut sse,
        ) as i64;
    }
    let mut best_mv: int_mv = int_mv { as_int: 0 };
    let mut best_mv_stats: FULLPEL_MV_STATS = FULLPEL_MV_STATS {
        err_cost: 0,
        distortion: 0,
        sse: 0,
    };
    let mut block_mse: i32 = i32::MAX;
    let mut block_mv: MV = kZeroMv;
    let mut midblock_mses: [i32; 4] = [i32::MAX, i32::MAX, i32::MAX, i32::MAX];
    let mut midblock_mvs: [MV; 4] = [kZeroMv, kZeroMv, kZeroMv, kZeroMv];
    av1_set_mv_row_limits(
        &raw mut (*cpi).common.mi_params,
        &raw mut (*mb).mv_limits,
        mb_row << mi_size_high_log2[block_size as usize] as i32,
        mb_height >> MI_SIZE_LOG2,
        (*cpi).oxcf.border_in_pixels,
    );
    av1_set_mv_col_limits(
        &raw mut (*cpi).common.mi_params,
        &raw mut (*mb).mv_limits,
        mb_col << mi_size_wide_log2[block_size as usize] as i32,
        mb_width >> MI_SIZE_LOG2,
        (*cpi).oxcf.border_in_pixels,
    );
    let q: i32 = get_q(cpi) as i32;
    av1_make_default_fullpel_ms_params(
        &raw mut full_ms_params,
        cpi,
        mb,
        block_size,
        &baseline_mv,
        start_mv,
        search_site_cfg as *const search_site_config,
        search_method,
        0,
    );
    full_ms_params.run_mesh_search = 1;
    full_ms_params.mv_cost_params.mv_cost_type = mv_cost_type;
    if (*cpi).sf.mv_sf.prune_mesh_search as u32 == PRUNE_MESH_SEARCH_LVL_1 as i32 as u32 {
        full_ms_params.prune_mesh_search = if q <= 20 { 0 } else { 1 };
        full_ms_params.mesh_search_mv_diff_threshold = 2;
    }
    av1_full_pixel_search(
        start_mv,
        &raw mut full_ms_params,
        step_param,
        cond_cost_list(cpi, cost_list.as_mut_ptr()),
        &raw mut best_mv.as_fullmv,
        &raw mut best_mv_stats,
        0 as *mut FULLPEL_MV,
    );
    if force_integer_mv == 1 {
        let mv_row: i32 = best_mv.as_mv.row as i32;
        let mv_col: i32 = best_mv.as_mv.col as i32;
        best_mv.as_mv.row = (mv_row * 8) as i16;
        best_mv.as_mv.col = (mv_col * 8) as i16;
        let mv_offset: i32 = mv_row * y_stride + mv_col;
        error = ((*(*cpi).ppi).fn_ptr[block_size as usize].vf).expect("non-null function pointer")(
            ((*ref_frame).c2rust_unnamed_4.c2rust_unnamed.y_buffer)
                .offset(y_offset as isize)
                .offset(mv_offset as isize),
            y_stride,
            ((*frame_to_filter).c2rust_unnamed_4.c2rust_unnamed.y_buffer).offset(y_offset as isize),
            y_stride,
            &raw mut sse,
        );
        block_mse = error
            .wrapping_add((mb_pels >> 1) as u32)
            .wrapping_div(mb_pels as u32) as i32;
        block_mv = best_mv.as_mv;
        if src_var <= 2 as i64 * error as i64 {
            *is_low_cntras = 1;
        }
    } else {
        av1_make_default_subpel_ms_params(
            &raw mut ms_params,
            cpi,
            mb,
            block_size,
            &baseline_mv,
            cost_list.as_mut_ptr(),
        );
        ms_params.forced_stop = EIGHTH_PEL as i32 as SUBPEL_FORCE_STOP;
        ms_params.var_params.subpel_search_type = subpel_search_type;
        ms_params.mv_cost_params.mv_cost_type = MV_COST_NONE as i32 as MV_COST_TYPE;
        best_mv_stats.err_cost = 0;
        let subpel_start_mv: MV = get_mv_from_fullmv(&raw mut best_mv.as_fullmv);
        if cfg!(debug_assertions) as i32 != 0
            && av1_is_subpelmv_in_range(&raw mut ms_params.mv_limits, subpel_start_mv) == 0
        {
            crate::platform::ferrisma_assert_fail(
                b"av1_is_subpelmv_in_range(&ms_params.mv_limits, subpel_start_mv)\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/temporal_filter.c\0" as *const u8
                    as *const core::ffi::c_char,
                375 as u32,
                (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                    *b"tf_motion_search\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        error = ((*cpi).mv_search_params.find_fractional_mv_step)
            .expect("non-null function pointer")(
            &raw mut (*mb).e_mbd,
            &raw mut (*cpi).common,
            &raw mut ms_params,
            subpel_start_mv,
            &raw mut best_mv_stats,
            &raw mut best_mv.as_mv,
            &raw mut distortion,
            &raw mut sse,
            0 as *mut int_mv,
        ) as u32;
        block_mse = error
            .wrapping_add((mb_pels >> 1) as u32)
            .wrapping_div(mb_pels as u32) as i32;
        block_mv = best_mv.as_mv;
        *ref_mv = best_mv.as_mv;
        *is_dc_diff_large = ((50 as u32).wrapping_mul(error) < sse) as i32;
        if src_var <= 2 as i64 * distortion as i64 {
            *is_low_cntras = 1;
        }
        if allow_me_for_sub_blks {
            let midblock_size: BLOCK_SIZE = av1_ss_size_lookup[block_size as usize][1][1];
            let midblock_height: i32 = block_size_high[midblock_size as usize] as i32;
            let midblock_width: i32 = block_size_wide[midblock_size as usize] as i32;
            let mut midblock_idx: i32 = 0;
            let mut i: i32 = 0;
            while i < mb_height {
                let mut j: i32 = 0;
                while j < mb_width {
                    start_mv = get_fullmv_from_mv(ref_mv);
                    subblock_motion_search(
                        cpi,
                        mb,
                        frame_to_filter,
                        ref_frame,
                        block_size,
                        mb_row,
                        mb_col,
                        midblock_size,
                        midblock_idx,
                        i,
                        j,
                        &raw mut full_ms_params,
                        &raw mut ms_params,
                        &baseline_mv,
                        start_mv,
                        search_site_cfg,
                        search_method,
                        mv_cost_type,
                        step_param,
                        subpel_search_type,
                        midblock_mvs.as_mut_ptr(),
                        midblock_mses.as_mut_ptr(),
                        &raw mut best_mv_stats,
                        q,
                    );
                    let subblock_size: BLOCK_SIZE =
                        av1_ss_size_lookup[midblock_size as usize][1][1];
                    let subblock_height: i32 = block_size_high[subblock_size as usize] as i32;
                    let subblock_width: i32 = block_size_wide[subblock_size as usize] as i32;
                    start_mv = get_fullmv_from_mv(
                        &raw mut *midblock_mvs.as_mut_ptr().offset(midblock_idx as isize),
                    );
                    let mut bidx: i32 = midblock_idx * 4;
                    let mut bi: i32 = 0;
                    while bi < midblock_height {
                        let mut bj: i32 = 0;
                        while bj < midblock_width {
                            subblock_motion_search(
                                cpi,
                                mb,
                                frame_to_filter,
                                ref_frame,
                                block_size,
                                mb_row,
                                mb_col,
                                subblock_size,
                                bidx,
                                i + bi,
                                j + bj,
                                &raw mut full_ms_params,
                                &raw mut ms_params,
                                &baseline_mv,
                                start_mv,
                                search_site_cfg,
                                search_method,
                                mv_cost_type,
                                step_param,
                                subpel_search_type,
                                subblock_mvs,
                                subblock_mses,
                                &raw mut best_mv_stats,
                                q,
                            );
                            bidx += 1;
                            bj += subblock_width;
                        }
                        bi += subblock_height;
                    }
                    midblock_idx += 1;
                    j += midblock_width;
                }
                i += midblock_height;
            }
        }
    }
    (*mb).plane[0].src = ori_src_buf;
    (*mbd).plane[0].pre[0] = ori_pre_buf;
    if allow_me_for_sub_blks {
        tf_determine_block_partition(
            block_mv,
            block_mse,
            midblock_mvs.as_mut_ptr(),
            midblock_mses.as_mut_ptr(),
            subblock_mvs,
            subblock_mses,
        );
    } else {
        let mut i_0: i32 = 0;
        while i_0 < NUM_16X16 {
            *subblock_mvs.offset(i_0 as isize) = block_mv;
            *subblock_mses.offset(i_0 as isize) = block_mse;
            i_0 += 1;
        }
    }
    let thresh: i32 = if min_frame_size >= 720 { 12 } else { 3 };
    if block_mse > thresh << (*mbd).bd - 8 {
        *ref_mv = kZeroMv;
    }
}
unsafe extern "C-unwind" fn tf_determine_block_partition(
    block_mv: MV,
    block_mse: i32,
    midblock_mvs: *const MV,
    midblock_mses: *const i32,
    subblock_mvs: *mut MV,
    subblock_mses: *mut i32,
) {
    let mut min_subblock_mse: i32 = i32::MAX;
    let mut max_subblock_mse: i32 = i32::MIN;
    let mut sum_subblock_mse: i64 = 0 as i64;
    let mut i: i32 = 0;
    let mut idx: i32 = 0;
    while idx < 4 {
        min_subblock_mse = i32::MAX;
        max_subblock_mse = i32::MIN;
        sum_subblock_mse = 0 as i64;
        let sub_idx: i32 = idx * 4;
        i = sub_idx;
        while i < sub_idx + 4 {
            sum_subblock_mse += *subblock_mses.offset(i as isize) as i64;
            min_subblock_mse = if min_subblock_mse < *subblock_mses.offset(i as isize) {
                min_subblock_mse
            } else {
                *subblock_mses.offset(i as isize)
            };
            max_subblock_mse = if max_subblock_mse > *subblock_mses.offset(i as isize) {
                max_subblock_mse
            } else {
                *subblock_mses.offset(i as isize)
            };
            i += 1;
        }
        if (*midblock_mses.offset(idx as isize) * 15) as i64 <= sum_subblock_mse * 4 as i64
            && max_subblock_mse - min_subblock_mse < 48
            || (*midblock_mses.offset(idx as isize) * 14) as i64 <= sum_subblock_mse * 4 as i64
                && max_subblock_mse - min_subblock_mse < 24
        {
            i = sub_idx;
            while i < sub_idx + 4 {
                *subblock_mvs.offset(i as isize) = *midblock_mvs.offset(idx as isize);
                *subblock_mses.offset(i as isize) = *midblock_mses.offset(idx as isize);
                i += 1;
            }
        }
        idx += 1;
    }
    min_subblock_mse = i32::MAX;
    max_subblock_mse = i32::MIN;
    sum_subblock_mse = 0 as i64;
    i = 0;
    while i < NUM_16X16 {
        sum_subblock_mse += *subblock_mses.offset(i as isize) as i64;
        min_subblock_mse = if min_subblock_mse < *subblock_mses.offset(i as isize) {
            min_subblock_mse
        } else {
            *subblock_mses.offset(i as isize)
        };
        max_subblock_mse = if max_subblock_mse > *subblock_mses.offset(i as isize) {
            max_subblock_mse
        } else {
            *subblock_mses.offset(i as isize)
        };
        i += 1;
    }
    if (block_mse * 15) as i64 <= sum_subblock_mse
        && (((max_subblock_mse - min_subblock_mse) * 16) as i64) < sum_subblock_mse * 3 as i64
        || (block_mse * 14) as i64 <= sum_subblock_mse
            && (((max_subblock_mse - min_subblock_mse) * 8) as i64) < sum_subblock_mse
    {
        i = 0;
        while i < NUM_16X16 {
            *subblock_mvs.offset(i as isize) = block_mv;
            *subblock_mses.offset(i as isize) = block_mse;
            i += 1;
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn is_frame_high_bitdepth(frame: *const YV12_BUFFER_CONFIG) -> i32 {
    return if (*frame).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        1
    } else {
        0
    };
}
unsafe extern "C-unwind" fn tf_build_predictor(
    ref_frame: *const YV12_BUFFER_CONFIG,
    mbd: *const MACROBLOCKD,
    block_size: BLOCK_SIZE,
    mb_row: i32,
    mb_col: i32,
    num_planes: i32,
    scale: *const scale_factors,
    subblock_mvs: *const MV,
    pred: *mut u8,
) {
    let mb_height: i32 = block_size_high[block_size as usize] as i32;
    let mb_width: i32 = block_size_wide[block_size as usize] as i32;
    let mb_y: i32 = mb_height * mb_row;
    let mb_x: i32 = mb_width * mb_col;
    let bit_depth: i32 = (*mbd).bd;
    let is_intrabc: i32 = 0;
    let is_high_bitdepth: i32 = is_frame_high_bitdepth(ref_frame) as i32;
    let interp_filters: int_interpfilters =
        av1_broadcast_interp_filter(MULTITAP_SHARP2) as int_interpfilters;
    let mut plane_offset: i32 = 0;
    let mut plane: i32 = 0;
    while plane < num_planes {
        let subsampling_y: i32 = (*mbd).plane[plane as usize].subsampling_y;
        let subsampling_x: i32 = (*mbd).plane[plane as usize].subsampling_x;
        let plane_h: i32 = mb_height >> subsampling_y;
        let plane_w: i32 = mb_width >> subsampling_x;
        let plane_y: i32 = mb_y >> subsampling_y;
        let plane_x: i32 = mb_x >> subsampling_x;
        let h32: i32 = plane_h >> 1;
        let w32: i32 = plane_w >> 1;
        let h16: i32 = plane_h >> 2;
        let w16: i32 = plane_w >> 2;
        let is_y_plane: i32 = (plane == 0) as i32;
        let ref_buf: buf_2d = {
            let init = buf_2d {
                buf: 0 as *mut u8,
                buf0: (*ref_frame).c2rust_unnamed_4.buffers[plane as usize],
                width: (*ref_frame).c2rust_unnamed.widths
                    [(if is_y_plane != 0 { 0 } else { 1 }) as usize],
                height: (*ref_frame).c2rust_unnamed_0.heights
                    [(if is_y_plane != 0 { 0 } else { 1 }) as usize],
                stride: (*ref_frame).c2rust_unnamed_3.strides
                    [(if is_y_plane != 0 { 0 } else { 1 }) as usize],
            };
            init
        };
        let sub_y: [i32; 4] = [0, 0, h32, h32];
        let sub_x: [i32; 4] = [0, w32, 0, w32];
        let mut idx: i32 = 0;
        while idx < 4 {
            let mut subblock_idx: i32 = idx * 4;
            let mut i: i32 = 0;
            while i < h32 {
                let mut j: i32 = 0;
                while j < w32 {
                    let fresh7 = subblock_idx;
                    subblock_idx = subblock_idx + 1;
                    let mv: MV = *subblock_mvs.offset(fresh7 as isize);
                    if cfg!(debug_assertions) as i32 != 0
                        && !(mv.row as i32 >= -32768
                            && mv.row as i32 <= 32767
                            && mv.col as i32 >= -32768
                            && mv.col as i32 <= 32767)
                    {
                        crate::platform::ferrisma_assert_fail(
                            b"mv.row >= INT16_MIN && mv.row <= INT16_MAX && mv.col >= INT16_MIN && mv.col <= INT16_MAX\0"
                                as *const u8 as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/temporal_filter.c\0" as *const u8
                                as *const core::ffi::c_char,
                            612 as u32,
                            (::core::mem::transmute::<
                                [u8; 19],
                                [core::ffi::c_char; 19],
                            >(*b"tf_build_predictor\0"))
                                .as_ptr(),
                        );
                    } else {
                    };
                    let y: i32 = plane_y + sub_y[idx as usize] + i;
                    let x: i32 = plane_x + sub_x[idx as usize] + j;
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
                        w16,
                        h16,
                        y,
                        x,
                        subsampling_x,
                        subsampling_y,
                        bit_depth,
                        is_high_bitdepth,
                        is_intrabc,
                        scale,
                        &ref_buf,
                        interp_filters,
                    );
                    inter_pred_params.conv_params = get_conv_params(0, plane, bit_depth);
                    av1_enc_build_one_inter_predictor(
                        &raw mut *pred.offset(
                            (plane_offset
                                + (*sub_y.as_ptr().offset(idx as isize) + i) * plane_w
                                + *sub_x.as_ptr().offset(idx as isize)
                                + j) as isize,
                        ),
                        plane_w,
                        &mv,
                        &raw mut inter_pred_params,
                    );
                    j += w16;
                }
                i += h16;
            }
            idx += 1;
        }
        plane_offset += plane_h * plane_w;
        plane += 1;
    }
}
unsafe extern "C-unwind" fn tf_apply_temporal_filter_self(
    ref_frame: *const YV12_BUFFER_CONFIG,
    mbd: *const MACROBLOCKD,
    block_size: BLOCK_SIZE,
    mb_row: i32,
    mb_col: i32,
    num_planes: i32,
    accum: *mut u32,
    count: *mut u16,
) {
    let mb_height: i32 = block_size_high[block_size as usize] as i32;
    let mb_width: i32 = block_size_wide[block_size as usize] as i32;
    let is_high_bitdepth: i32 = is_cur_buf_hbd(mbd) as i32;
    let mut plane_offset: i32 = 0;
    let mut plane: i32 = 0;
    while plane < num_planes {
        let subsampling_y: i32 = (*mbd).plane[plane as usize].subsampling_y;
        let subsampling_x: i32 = (*mbd).plane[plane as usize].subsampling_x;
        let h: i32 = mb_height >> subsampling_y;
        let w: i32 = mb_width >> subsampling_x;
        let frame_stride: i32 = (*ref_frame).c2rust_unnamed_3.strides
            [(if plane == AOM_PLANE_Y { 0 } else { 1 }) as usize];
        let buf8: *const u8 = (*ref_frame).c2rust_unnamed_4.buffers[plane as usize];
        let buf16: *const u16 = ((buf8 as usize) << 1) as *mut u16;
        let frame_offset: i32 = mb_row * h * frame_stride + mb_col * w;
        let mut pred_idx: i32 = 0;
        let mut pixel_idx: i32 = 0;
        let mut i: i32 = 0;
        while i < h {
            let mut j: i32 = 0;
            while j < w {
                let idx: i32 = plane_offset + pred_idx;
                let pred_value: i32 = if is_high_bitdepth != 0 {
                    *buf16.offset((frame_offset + pixel_idx) as isize) as i32
                } else {
                    *buf8.offset((frame_offset + pixel_idx) as isize) as i32
                };
                let fresh8 = &raw mut *accum.offset(idx as isize);
                *fresh8 = (*fresh8).wrapping_add((TF_WEIGHT_SCALE * pred_value) as u32);
                let fresh9 = &raw mut *count.offset(idx as isize);
                *fresh9 = (*fresh9 as i32 + TF_WEIGHT_SCALE) as u16;
                pred_idx += 1;
                pixel_idx += 1;
                j += 1;
            }
            pixel_idx += frame_stride - w;
            i += 1;
        }
        plane_offset += h * w;
        plane += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn compute_square_diff(
    ref_0: *const u8,
    ref_offset: i32,
    ref_stride: i32,
    tgt: *const u8,
    tgt_offset: i32,
    tgt_stride: i32,
    height: i32,
    width: i32,
    is_high_bitdepth: i32,
    square_diff: *mut u32,
) {
    let ref16: *const u16 = ((ref_0 as usize) << 1) as *mut u16;
    let tgt16: *const u16 = ((tgt as usize) << 1) as *mut u16;
    let mut ref_idx: i32 = 0;
    let mut tgt_idx: i32 = 0;
    let mut idx: i32 = 0;
    let mut i: i32 = 0;
    while i < height {
        let mut j: i32 = 0;
        while j < width {
            let ref_value: u16 = (if is_high_bitdepth != 0 {
                *ref16.offset((ref_offset + ref_idx) as isize) as i32
            } else {
                *ref_0.offset((ref_offset + ref_idx) as isize) as i32
            }) as u16;
            let tgt_value: u16 = (if is_high_bitdepth != 0 {
                *tgt16.offset((tgt_offset + tgt_idx) as isize) as i32
            } else {
                *tgt.offset((tgt_offset + tgt_idx) as isize) as i32
            }) as u16;
            let diff: u32 = (if ref_value as i32 > tgt_value as i32 {
                ref_value as i32 - tgt_value as i32
            } else {
                tgt_value as i32 - ref_value as i32
            }) as u32;
            *square_diff.offset(idx as isize) = diff.wrapping_mul(diff);
            ref_idx += 1;
            tgt_idx += 1;
            idx += 1;
            j += 1;
        }
        ref_idx += ref_stride - width;
        tgt_idx += tgt_stride - width;
        i += 1;
    }
}
unsafe extern "C-unwind" fn compute_luma_sq_error_sum(
    square_diff: *mut u32,
    luma_sse_sum: *mut u32,
    block_height: i32,
    block_width: i32,
    ss_x_shift: i32,
    ss_y_shift: i32,
) {
    let mut i: i32 = 0;
    while i < block_height {
        let mut j: i32 = 0;
        while j < block_width {
            let mut ii: i32 = 0;
            while ii < 1 << ss_y_shift {
                let mut jj: i32 = 0;
                while jj < 1 << ss_x_shift {
                    let yy: i32 = (i << ss_y_shift) + ii;
                    let xx: i32 = (j << ss_x_shift) + jj;
                    let ww: i32 = block_width << ss_x_shift;
                    let fresh2 = &raw mut *luma_sse_sum.offset((i * block_width + j) as isize);
                    *fresh2 = (*fresh2).wrapping_add(*square_diff.offset((yy * ww + xx) as isize));
                    jj += 1;
                }
                ii += 1;
            }
            j += 1;
        }
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_apply_temporal_filter_c"
)]
pub unsafe extern "C-unwind" fn av1_apply_temporal_filter_c(
    frame_to_filter: *const YV12_BUFFER_CONFIG,
    mbd: *const MACROBLOCKD,
    block_size: BLOCK_SIZE,
    mb_row: i32,
    mb_col: i32,
    num_planes: i32,
    noise_levels: *const f64,
    subblock_mvs: *const MV,
    subblock_mses: *const i32,
    q_factor: i32,
    filter_strength: i32,
    tf_wgt_calc_lvl: i32,
    pred: *const u8,
    accum: *mut u32,
    count: *mut u16,
) {
    let mb_height: i32 = block_size_high[block_size as usize] as i32;
    let mb_width: i32 = block_size_wide[block_size as usize] as i32;
    let mb_pels: i32 = mb_height * mb_width;
    let is_high_bitdepth: i32 = is_frame_high_bitdepth(frame_to_filter) as i32;
    let pred16: *const u16 = ((pred as usize) << 1) as *mut u16;
    let frame_height: i32 = (*frame_to_filter)
        .c2rust_unnamed_2
        .c2rust_unnamed
        .y_crop_height;
    let frame_width: i32 = (*frame_to_filter)
        .c2rust_unnamed_1
        .c2rust_unnamed
        .y_crop_width;
    let min_frame_size: i32 = if frame_height < frame_width {
        frame_height
    } else {
        frame_width
    };
    let inv_factor: f64 =
        1.0f64 / ((TF_WINDOW_BLOCK_BALANCE_WEIGHT + 1) * TF_SEARCH_ERROR_NORM_WEIGHT) as f64;
    let weight_factor: f64 = TF_WINDOW_BLOCK_BALANCE_WEIGHT as f64 * inv_factor;
    let mut decay_factor: [f64; 3] = [0 as f64, 0., 0.];
    let mut q_decay: f64 = pow(q_factor as f64 / TF_Q_DECAY_THRESHOLD as f64, 2 as f64);
    q_decay = if q_decay < 1e-5f64 {
        1e-5f64
    } else if q_decay > 1 as f64 {
        1 as f64
    } else {
        q_decay
    };
    if q_factor >= TF_QINDEX_CUTOFF {
        q_decay = 0.5f64 * pow(q_factor as f64 / 64 as f64, 2 as f64);
    }
    let mut s_decay: f64 = pow(
        filter_strength as f64 / TF_STRENGTH_THRESHOLD as f64,
        2 as f64,
    );
    s_decay = if s_decay < 1e-5f64 {
        1e-5f64
    } else if s_decay > 1 as f64 {
        1 as f64
    } else {
        s_decay
    };
    let mut plane: i32 = 0;
    while plane < num_planes {
        let n_decay: f64 =
            0.5f64 + log(2 as f64 * *noise_levels.offset(plane as isize) + 5.0f64) as f64;
        decay_factor[plane as usize] = 1 as f64 / (n_decay * q_decay * s_decay);
        plane += 1;
    }
    let mut d_factor: [f64; 16] = [
        0 as f64, 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0.,
    ];
    let mut subblock_idx: i32 = 0;
    while subblock_idx < NUM_16X16 {
        let mv: MV = *subblock_mvs.offset(subblock_idx as isize);
        let distance: f64 =
            sqrt(pow(mv.row as f64, 2 as f64) + pow(mv.col as f64, 2 as f64)) as f64;
        let mut distance_threshold: f64 = min_frame_size as f64 * TF_SEARCH_DISTANCE_THRESHOLD;
        distance_threshold = if distance_threshold > 1 as f64 {
            distance_threshold
        } else {
            1 as f64
        };
        d_factor[subblock_idx as usize] = distance / distance_threshold;
        d_factor[subblock_idx as usize] = if d_factor[subblock_idx as usize] > 1 as f64 {
            d_factor[subblock_idx as usize]
        } else {
            1 as f64
        };
        subblock_idx += 1;
    }
    let square_diff: *mut u32 = aom_memalign(
        16 as usize,
        (mb_pels as usize).wrapping_mul(::core::mem::size_of::<u32>() as usize),
    ) as *mut u32;
    if square_diff.is_null() {
        aom_internal_error(
            (*mbd).error_info as *mut aom_internal_error_info,
            AOM_CODEC_MEM_ERROR,
            b"Error allocating temporal filter data\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    memset(
        square_diff as *mut core::ffi::c_void,
        0,
        (mb_pels as usize).wrapping_mul(::core::mem::size_of::<u32>() as usize),
    );
    let luma_sse_sum: *mut u32 = aom_memalign(
        32 as usize,
        (mb_pels as usize).wrapping_mul(::core::mem::size_of::<u32>() as usize),
    ) as *mut u32;
    if luma_sse_sum.is_null() {
        aom_free(square_diff as *mut core::ffi::c_void);
        aom_internal_error(
            (*mbd).error_info as *mut aom_internal_error_info,
            AOM_CODEC_MEM_ERROR,
            b"Error allocating temporal filter data\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    memset(
        luma_sse_sum as *mut core::ffi::c_void,
        0,
        (mb_pels as usize).wrapping_mul(::core::mem::size_of::<u32>() as usize),
    );
    if cfg!(debug_assertions) as i32 != 0 && !(5 % 2 == 1) {
        crate::platform::ferrisma_assert_fail(
            b"TF_WINDOW_LENGTH % 2 == 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/temporal_filter.c\0" as *const u8
                as *const core::ffi::c_char,
            877 as u32,
            (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                *b"av1_apply_temporal_filter_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let half_window: i32 = TF_WINDOW_LENGTH >> 1;
    let mut plane_offset: i32 = 0;
    let mut plane_0: i32 = 0;
    while plane_0 < num_planes {
        let subsampling_y: i32 = (*mbd).plane[plane_0 as usize].subsampling_y;
        let subsampling_x: i32 = (*mbd).plane[plane_0 as usize].subsampling_x;
        let h: i32 = mb_height >> subsampling_y;
        let w: i32 = mb_width >> subsampling_x;
        let frame_stride: i32 = (*frame_to_filter).c2rust_unnamed_3.strides
            [(if plane_0 == AOM_PLANE_Y { 0 } else { 1 }) as usize];
        let frame_offset: i32 = mb_row * h * frame_stride + mb_col * w;
        let ref_0: *const u8 = (*frame_to_filter).c2rust_unnamed_4.buffers[plane_0 as usize];
        let ss_y_shift: i32 = subsampling_y - (*mbd).plane[AOM_PLANE_Y as usize].subsampling_y;
        let ss_x_shift: i32 = subsampling_x - (*mbd).plane[AOM_PLANE_Y as usize].subsampling_x;
        let num_ref_pixels: i32 = TF_WINDOW_LENGTH * TF_WINDOW_LENGTH
            + (if plane_0 != 0 {
                1 << ss_x_shift + ss_y_shift
            } else {
                0
            });
        let inv_num_ref_pixels: f64 = 1.0f64 / num_ref_pixels as f64;
        if plane_0 == AOM_PLANE_U {
            compute_luma_sq_error_sum(square_diff, luma_sse_sum, h, w, ss_x_shift, ss_y_shift);
        }
        compute_square_diff(
            ref_0,
            frame_offset,
            frame_stride,
            pred,
            plane_offset,
            w,
            h,
            w,
            is_high_bitdepth,
            square_diff,
        );
        let mut pred_idx: i32 = 0;
        let mut i: i32 = 0;
        while i < h {
            let mut j: i32 = 0;
            while j < w {
                let mut sum_square_diff: u64 = 0 as u64;
                let mut wi: i32 = -half_window;
                while wi <= half_window {
                    let mut wj: i32 = -half_window;
                    while wj <= half_window {
                        let y: i32 = if i + wi < 0 {
                            0
                        } else if i + wi > h - 1 {
                            h - 1
                        } else {
                            i + wi
                        };
                        let x: i32 = if j + wj < 0 {
                            0
                        } else if j + wj > w - 1 {
                            w - 1
                        } else {
                            j + wj
                        };
                        sum_square_diff = sum_square_diff
                            .wrapping_add(*square_diff.offset((y * w + x) as isize) as u64);
                        wj += 1;
                    }
                    wi += 1;
                }
                sum_square_diff =
                    sum_square_diff.wrapping_add(*luma_sse_sum.offset((i * w + j) as isize) as u64);
                if (*mbd).bd > 8 {
                    sum_square_diff >>= ((*mbd).bd - 8) * 2;
                }
                let window_error: f64 = sum_square_diff as f64 * inv_num_ref_pixels;
                let y32: i32 = i / (h / 2);
                let x32: i32 = j / (w / 2);
                let y16: i32 = i % (h / 2) / (h / 4);
                let x16: i32 = j % (w / 2) / (w / 4);
                let subblock_idx_0: i32 = (y32 * 2 + x32) * 4 + (y16 * 2 + x16);
                let block_error: f64 = *subblock_mses.offset(subblock_idx_0 as isize) as f64;
                let combined_error: f64 = weight_factor * window_error + block_error * inv_factor;
                let mut scaled_error: f64 = combined_error
                    * d_factor[subblock_idx_0 as usize]
                    * decay_factor[plane_0 as usize];
                scaled_error = if scaled_error < 7 as f64 {
                    scaled_error
                } else {
                    7 as f64
                };
                let mut weight: i32 = 0;
                if tf_wgt_calc_lvl == 0 {
                    weight = (exp(-scaled_error) * TF_WEIGHT_SCALE as f64) as i32;
                } else {
                    let fweight: f32 =
                        approx_exp(-scaled_error as f32) as f32 * TF_WEIGHT_SCALE as f32;
                    weight = iroundpf(fweight);
                }
                let idx: i32 = plane_offset + pred_idx;
                let pred_value: i32 = if is_high_bitdepth != 0 {
                    *pred16.offset(idx as isize) as i32
                } else {
                    *pred.offset(idx as isize) as i32
                };
                let fresh0 = &raw mut *accum.offset(idx as isize);
                *fresh0 = (*fresh0).wrapping_add((weight * pred_value) as u32);
                let fresh1 = &raw mut *count.offset(idx as isize);
                *fresh1 = (*fresh1 as i32 + weight) as u16;
                pred_idx += 1;
                j += 1;
            }
            i += 1;
        }
        plane_offset += h * w;
        plane_0 += 1;
    }
    aom_free(square_diff as *mut core::ffi::c_void);
    aom_free(luma_sse_sum as *mut core::ffi::c_void);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_highbd_apply_temporal_filter_c"
)]
pub unsafe extern "C-unwind" fn av1_highbd_apply_temporal_filter_c(
    frame_to_filter: *const YV12_BUFFER_CONFIG,
    mbd: *const MACROBLOCKD,
    block_size: BLOCK_SIZE,
    mb_row: i32,
    mb_col: i32,
    num_planes: i32,
    noise_levels: *const f64,
    subblock_mvs: *const MV,
    subblock_mses: *const i32,
    q_factor: i32,
    filter_strength: i32,
    tf_wgt_calc_lvl: i32,
    pred: *const u8,
    accum: *mut u32,
    count: *mut u16,
) {
    av1_apply_temporal_filter_c(
        frame_to_filter,
        mbd,
        block_size,
        mb_row,
        mb_col,
        num_planes,
        noise_levels,
        subblock_mvs,
        subblock_mses,
        q_factor,
        filter_strength,
        tf_wgt_calc_lvl,
        pred,
        accum,
        count,
    );
}
unsafe extern "C-unwind" fn tf_normalize_filtered_frame(
    mbd: *const MACROBLOCKD,
    block_size: BLOCK_SIZE,
    mb_row: i32,
    mb_col: i32,
    num_planes: i32,
    accum: *const u32,
    count: *const u16,
    result_buffer: *mut YV12_BUFFER_CONFIG,
) {
    let mb_height: i32 = block_size_high[block_size as usize] as i32;
    let mb_width: i32 = block_size_wide[block_size as usize] as i32;
    let is_high_bitdepth: i32 = is_frame_high_bitdepth(result_buffer) as i32;
    let mut plane_offset: i32 = 0;
    let mut plane: i32 = 0;
    while plane < num_planes {
        let plane_h: i32 = mb_height >> (*mbd).plane[plane as usize].subsampling_y;
        let plane_w: i32 = mb_width >> (*mbd).plane[plane as usize].subsampling_x;
        let frame_stride: i32 =
            (*result_buffer).c2rust_unnamed_3.strides[(if plane == 0 { 0 } else { 1 }) as usize];
        let frame_offset: i32 = mb_row * plane_h * frame_stride + mb_col * plane_w;
        let buf: *mut u8 = (*result_buffer).c2rust_unnamed_4.buffers[plane as usize];
        let buf16: *mut u16 = ((buf as usize) << 1) as *mut u16;
        let mut plane_idx: i32 = 0;
        let mut frame_idx: i32 = frame_offset;
        let mut i: i32 = 0;
        while i < plane_h {
            let mut j: i32 = 0;
            while j < plane_w {
                let idx: i32 = plane_idx + plane_offset;
                let rounding: u16 = (*count.offset(idx as isize) as i32 >> 1) as u16;
                if is_high_bitdepth != 0 {
                    *buf16.offset(frame_idx as isize) = (if (*count.offset(idx as isize) as i32)
                        < OD_DIVU_DMAX
                    {
                        ((OD_DIVU_SMALL_CONSTS[(*count.offset(idx as isize) as i32 - 1) as usize][0]
                            as u64)
                            .wrapping_mul(
                                (*accum.offset(idx as isize)).wrapping_add(rounding as u32) as u64,
                            )
                            .wrapping_add(
                                OD_DIVU_SMALL_CONSTS
                                    [(*count.offset(idx as isize) as i32 - 1) as usize][1]
                                    as u64,
                            ) >> 32) as u32
                            >> 1 + get_msb(*count.offset(idx as isize) as u32) - 1
                    } else {
                        (*accum.offset(idx as isize))
                            .wrapping_add(rounding as u32)
                            .wrapping_div(*count.offset(idx as isize) as u32)
                    }) as u16;
                } else {
                    *buf.offset(frame_idx as isize) = (if (*count.offset(idx as isize) as i32)
                        < OD_DIVU_DMAX
                    {
                        ((OD_DIVU_SMALL_CONSTS[(*count.offset(idx as isize) as i32 - 1) as usize][0]
                            as u64)
                            .wrapping_mul(
                                (*accum.offset(idx as isize)).wrapping_add(rounding as u32) as u64,
                            )
                            .wrapping_add(
                                OD_DIVU_SMALL_CONSTS
                                    [(*count.offset(idx as isize) as i32 - 1) as usize][1]
                                    as u64,
                            ) >> 32) as u32
                            >> 1 + get_msb(*count.offset(idx as isize) as u32) - 1
                    } else {
                        (*accum.offset(idx as isize))
                            .wrapping_add(rounding as u32)
                            .wrapping_div(*count.offset(idx as isize) as u32)
                    }) as u8;
                }
                plane_idx += 1;
                frame_idx += 1;
                j += 1;
            }
            frame_idx += frame_stride - plane_w;
            i += 1;
        }
        plane_offset += plane_h * plane_w;
        plane += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_tf_do_filtering_row"
)]
pub unsafe extern "C-unwind" fn av1_tf_do_filtering_row(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    mb_row: i32,
) {
    let tf_ctx: *mut TemporalFilterCtx = &raw mut (*cpi).tf_ctx;
    let frames: *mut *mut YV12_BUFFER_CONFIG = ((*tf_ctx).frames).as_mut_ptr();
    let num_frames: i32 = (*tf_ctx).num_frames;
    let filter_frame_idx: i32 = (*tf_ctx).filter_frame_idx;
    let compute_frame_diff: i32 = (*tf_ctx).compute_frame_diff;
    let scale: *const scale_factors = &raw mut (*tf_ctx).sf;
    let noise_levels: *const f64 = ((*tf_ctx).noise_levels).as_mut_ptr();
    let num_pels: i32 = (*tf_ctx).num_pels;
    let q_factor: i32 = (*tf_ctx).q_factor;
    let block_size: BLOCK_SIZE = BLOCK_64X64;
    let frame_to_filter: *const YV12_BUFFER_CONFIG = *frames.offset(filter_frame_idx as isize);
    let mb: *mut MACROBLOCK = &raw mut (*td).mb;
    let mbd: *mut MACROBLOCKD = &raw mut (*mb).e_mbd;
    let tf_data: *mut TemporalFilterData = &raw mut (*td).tf_data;
    let mb_height: i32 = block_size_high[block_size as usize] as i32;
    let mb_width: i32 = block_size_wide[block_size as usize] as i32;
    let num_planes: i32 = av1_num_planes(&raw mut (*cpi).common) as i32;
    let weight_calc_level_in_tf: i32 = (*cpi).sf.hl_sf.weight_calc_level_in_tf;
    let accum: *mut u32 = (*tf_data).accum;
    let count: *mut u16 = (*tf_data).count;
    let pred: *mut u8 = (*tf_data).pred;
    let mut filter_strength: i32 = (*cpi).oxcf.algo_cfg.arnr_strength;
    let gf_group: *const GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    let frame_type: FRAME_TYPE = (*gf_group).frame_type[(*cpi).gf_frame_index as usize];
    let mut is_yuv422_format: i32 = 0;
    let mut plane: i32 = 1;
    while plane < num_planes {
        if (*mbd).plane[plane as usize].subsampling_x != (*mbd).plane[plane as usize].subsampling_y
        {
            is_yuv422_format = 1;
            break;
        } else {
            plane += 1;
        }
    }
    let diff: *mut FRAME_DIFF = &raw mut (*td).tf_data.diff;
    let mut mb_col: i32 = 0;
    while mb_col < (*tf_ctx).mb_cols {
        memset(
            accum as *mut core::ffi::c_void,
            0,
            (num_pels as usize).wrapping_mul(::core::mem::size_of::<u32>() as usize),
        );
        memset(
            count as *mut core::ffi::c_void,
            0,
            (num_pels as usize).wrapping_mul(::core::mem::size_of::<u16>() as usize),
        );
        let mut ref_mv: MV = kZeroMv;
        let mut allow_me_for_sub_blks: bool = 1 != 0;
        if (*cpi).sf.hl_sf.allow_sub_blk_me_in_tf != 0 {
            let is_hbd: i32 = is_frame_high_bitdepth(frame_to_filter) as i32;
            let mut blk_4x4_var_min: f64 = f64::MAX;
            let mut blk_4x4_var_max: f64 = 0 as f64;
            get_log_var_4x4sub_blk(
                cpi,
                frame_to_filter,
                mb_row,
                mb_col,
                BLOCK_64X64,
                &raw mut blk_4x4_var_min,
                &raw mut blk_4x4_var_max,
                is_hbd,
            );
            if blk_4x4_var_max - blk_4x4_var_min <= 4.0f64 {
                allow_me_for_sub_blks = 0 != 0;
            }
        }
        let mut frame: i32 = 0;
        while frame < num_frames {
            if !(*frames.offset(frame as isize)).is_null() {
                let mut subblock_mvs: [MV; 16] = [
                    kZeroMv, kZeroMv, kZeroMv, kZeroMv, kZeroMv, kZeroMv, kZeroMv, kZeroMv,
                    kZeroMv, kZeroMv, kZeroMv, kZeroMv, kZeroMv, kZeroMv, kZeroMv, kZeroMv,
                ];
                let mut subblock_mses: [i32; 16] = [
                    i32::MAX,
                    i32::MAX,
                    i32::MAX,
                    i32::MAX,
                    i32::MAX,
                    i32::MAX,
                    i32::MAX,
                    i32::MAX,
                    i32::MAX,
                    i32::MAX,
                    i32::MAX,
                    i32::MAX,
                    i32::MAX,
                    i32::MAX,
                    i32::MAX,
                    i32::MAX,
                ];
                let mut is_dc_diff_large: i32 = 0;
                let mut is_low_cntras: i32 = 0;
                if frame == filter_frame_idx {
                    ref_mv.row = (ref_mv.row as i32 * -1) as i16;
                    ref_mv.col = (ref_mv.col as i32 * -1) as i16;
                } else {
                    tf_motion_search(
                        cpi,
                        mb,
                        frame_to_filter,
                        *frames.offset(frame as isize),
                        block_size,
                        mb_row,
                        mb_col,
                        &raw mut ref_mv,
                        allow_me_for_sub_blks,
                        subblock_mvs.as_mut_ptr(),
                        subblock_mses.as_mut_ptr(),
                        &raw mut is_dc_diff_large,
                        &raw mut is_low_cntras,
                    );
                }
                if (*cpi).oxcf.kf_cfg.enable_keyframe_filtering == 1
                    && frame_type as i32 == KEY_FRAME as i32
                    && is_dc_diff_large != 0
                {
                    filter_strength = if filter_strength < 1 {
                        filter_strength
                    } else {
                        1
                    };
                }
                if (*cpi).oxcf.algo_cfg.sharpness == 3 && is_low_cntras != 0 {
                    filter_strength = if filter_strength < 3 {
                        filter_strength
                    } else {
                        3
                    };
                }
                if frame == filter_frame_idx {
                    tf_apply_temporal_filter_self(
                        *frames.offset(frame as isize),
                        mbd,
                        block_size,
                        mb_row,
                        mb_col,
                        num_planes,
                        accum,
                        count,
                    );
                } else {
                    tf_build_predictor(
                        *frames.offset(frame as isize),
                        mbd,
                        block_size,
                        mb_row,
                        mb_col,
                        num_planes,
                        scale,
                        subblock_mvs.as_mut_ptr(),
                        pred,
                    );
                    if is_frame_high_bitdepth(frame_to_filter) != 0 {
                        if is_yuv422_format == 0
                            && BLOCK_64X64 as i32 == BLOCK_64X64 as i32
                            && TF_WINDOW_LENGTH == 5
                        {
                            av1_highbd_apply_temporal_filter_c(
                                frame_to_filter,
                                mbd,
                                block_size,
                                mb_row,
                                mb_col,
                                num_planes,
                                noise_levels,
                                subblock_mvs.as_mut_ptr(),
                                subblock_mses.as_mut_ptr(),
                                q_factor,
                                filter_strength,
                                weight_calc_level_in_tf,
                                pred,
                                accum,
                                count,
                            );
                        } else {
                            av1_apply_temporal_filter_c(
                                frame_to_filter,
                                mbd,
                                block_size,
                                mb_row,
                                mb_col,
                                num_planes,
                                noise_levels,
                                subblock_mvs.as_mut_ptr(),
                                subblock_mses.as_mut_ptr(),
                                q_factor,
                                filter_strength,
                                weight_calc_level_in_tf,
                                pred,
                                accum,
                                count,
                            );
                        }
                    } else if BLOCK_64X64 as i32 == BLOCK_64X64 as i32 && TF_WINDOW_LENGTH == 5 {
                        av1_apply_temporal_filter_c(
                            frame_to_filter,
                            mbd,
                            block_size,
                            mb_row,
                            mb_col,
                            num_planes,
                            noise_levels,
                            subblock_mvs.as_mut_ptr(),
                            subblock_mses.as_mut_ptr(),
                            q_factor,
                            filter_strength,
                            weight_calc_level_in_tf,
                            pred,
                            accum,
                            count,
                        );
                    } else {
                        av1_apply_temporal_filter_c(
                            frame_to_filter,
                            mbd,
                            block_size,
                            mb_row,
                            mb_col,
                            num_planes,
                            noise_levels,
                            subblock_mvs.as_mut_ptr(),
                            subblock_mses.as_mut_ptr(),
                            q_factor,
                            filter_strength,
                            weight_calc_level_in_tf,
                            pred,
                            accum,
                            count,
                        );
                    }
                }
            }
            frame += 1;
        }
        tf_normalize_filtered_frame(
            mbd,
            block_size,
            mb_row,
            mb_col,
            num_planes,
            accum,
            count,
            (*tf_ctx).output_frame,
        );
        if compute_frame_diff != 0 {
            let y_height: i32 = mb_height >> (*mbd).plane[0].subsampling_y;
            let y_width: i32 = mb_width >> (*mbd).plane[0].subsampling_x;
            let source_y_stride: i32 = (*frame_to_filter).c2rust_unnamed_3.c2rust_unnamed.y_stride;
            let filter_y_stride: i32 = (*(*tf_ctx).output_frame)
                .c2rust_unnamed_3
                .c2rust_unnamed
                .y_stride;
            let source_offset: i32 = mb_row * y_height * source_y_stride + mb_col * y_width;
            let filter_offset: i32 = mb_row * y_height * filter_y_stride + mb_col * y_width;
            let mut sse: u32 = 0 as u32;
            ((*(*cpi).ppi).fn_ptr[block_size as usize].vf).expect("non-null function pointer")(
                ((*frame_to_filter).c2rust_unnamed_4.c2rust_unnamed.y_buffer)
                    .offset(source_offset as isize),
                source_y_stride,
                ((*(*tf_ctx).output_frame)
                    .c2rust_unnamed_4
                    .c2rust_unnamed
                    .y_buffer)
                    .offset(filter_offset as isize),
                filter_y_stride,
                &raw mut sse,
            );
            (*diff).sum += sse as i64;
            (*diff).sse += sse as i64 * sse as i64;
        }
        mb_col += 1;
    }
}
unsafe extern "C-unwind" fn tf_do_filtering(cpi: *mut AV1_COMP) {
    let td: *mut ThreadData = &raw mut (*cpi).td;
    let tf_ctx: *mut TemporalFilterCtx = &raw mut (*cpi).tf_ctx;
    let scale: *const scale_factors = &raw mut (*tf_ctx).sf;
    let num_planes: i32 = av1_num_planes(&raw mut (*cpi).common) as i32;
    if cfg!(debug_assertions) as i32 != 0 && !(num_planes >= 1 && num_planes <= 3) {
        crate::platform::ferrisma_assert_fail(
            b"num_planes >= 1 && num_planes <= MAX_MB_PLANE\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/temporal_filter.c\0" as *const u8
                as *const core::ffi::c_char,
            1228 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"tf_do_filtering\0"))
                .as_ptr(),
        );
    } else {
    };
    let mbd: *mut MACROBLOCKD = &raw mut (*td).mb.e_mbd;
    let mut input_buffer: [*mut u8; 3] = [0 as *mut u8; 3];
    let mut input_mb_mode_info: *mut *mut MB_MODE_INFO = 0 as *mut *mut MB_MODE_INFO;
    tf_save_state(
        mbd,
        &raw mut input_mb_mode_info,
        input_buffer.as_mut_ptr(),
        num_planes,
    );
    tf_setup_macroblockd(mbd, &raw mut (*td).tf_data, scale);
    let mut mb_row: i32 = 0;
    while mb_row < (*tf_ctx).mb_rows {
        av1_tf_do_filtering_row(cpi, td, mb_row);
        mb_row += 1;
    }
    tf_restore_state(
        mbd,
        input_mb_mode_info,
        input_buffer.as_mut_ptr(),
        num_planes,
    );
}
unsafe extern "C-unwind" fn tf_setup_filtering_buffer(
    cpi: *mut AV1_COMP,
    filter_frame_lookahead_idx: i32,
    gf_frame_index: i32,
) {
    let gf_group: *const GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    let update_type: FRAME_UPDATE_TYPE = (*gf_group).update_type[gf_frame_index as usize];
    let frame_type: FRAME_TYPE = (*gf_group).frame_type[gf_frame_index as usize];
    let is_forward_keyframe: i32 = av1_gop_check_forward_keyframe(gf_group, gf_frame_index) as i32;
    let tf_ctx: *mut TemporalFilterCtx = &raw mut (*cpi).tf_ctx;
    let frames: *mut *mut YV12_BUFFER_CONFIG = ((*tf_ctx).frames).as_mut_ptr();
    let mut num_frames: i32 = if (*cpi).oxcf.algo_cfg.arnr_max_frames > 1 {
        (*cpi).oxcf.algo_cfg.arnr_max_frames
    } else {
        1
    };
    let mut num_before: i32 = 0;
    let mut num_after: i32 = 0;
    let lookahead_depth: i32 =
        av1_lookahead_depth((*(*cpi).ppi).lookahead, (*cpi).compressor_stage) as i32;
    let key_to_curframe: i32 = if (*cpi).rc.frames_since_key + filter_frame_lookahead_idx > 0 {
        (*cpi).rc.frames_since_key + filter_frame_lookahead_idx
    } else {
        0
    };
    let curframe_to_key: i32 = if (*cpi).rc.frames_to_key - filter_frame_lookahead_idx - 1 > 0 {
        (*cpi).rc.frames_to_key - filter_frame_lookahead_idx - 1
    } else {
        0
    };
    let mut max_before: i32 = if filter_frame_lookahead_idx < key_to_curframe {
        filter_frame_lookahead_idx
    } else {
        key_to_curframe
    };
    let mut max_after: i32 = if (lookahead_depth - filter_frame_lookahead_idx - 1) < curframe_to_key
    {
        lookahead_depth - filter_frame_lookahead_idx - 1
    } else {
        curframe_to_key
    };
    let to_filter_buf: *const lookahead_entry = av1_lookahead_peek(
        (*(*cpi).ppi).lookahead,
        filter_frame_lookahead_idx,
        (*cpi).compressor_stage,
    );
    if cfg!(debug_assertions) as i32 != 0 && to_filter_buf.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"to_filter_buf != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/temporal_filter.c\0" as *const u8
                as *const core::ffi::c_char,
            1292 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"tf_setup_filtering_buffer\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let to_filter_frame: *const YV12_BUFFER_CONFIG = &(*to_filter_buf).img;
    let num_planes: i32 = av1_num_planes(&raw mut (*cpi).common) as i32;
    let noise_levels: *mut f64 = ((*tf_ctx).noise_levels).as_mut_ptr();
    av1_estimate_noise_level(
        to_filter_frame,
        noise_levels,
        AOM_PLANE_Y,
        num_planes - 1,
        (*(*cpi).common.seq_params).bit_depth as i32,
        NOISE_ESTIMATION_EDGE_THRESHOLD,
    );
    let q: i32 = get_q(cpi) as i32;
    let stats: *const FIRSTPASS_STATS = ((*cpi).twopass_frame.stats_in)
        .offset(-(((*cpi).rc.frames_since_key == 0) as i32 as isize));
    let mut accu_coeff0: f64 = 1.0f64;
    let mut accu_coeff1: f64 = 1.0f64;
    let mut i: i32 = 1;
    while i <= max_after {
        if stats
            .offset(filter_frame_lookahead_idx as isize)
            .offset(i as isize)
            >= (*(*(*cpi).ppi).twopass.stats_buf_ctx).stats_in_end as *const FIRSTPASS_STATS
        {
            max_after = i - 1;
            break;
        } else {
            accu_coeff1 *= if (*stats.offset((filter_frame_lookahead_idx + i) as isize)).cor_coeff
                > 0.001f64
            {
                (*stats.offset((filter_frame_lookahead_idx + i) as isize)).cor_coeff
            } else {
                0.001f64
            };
            i += 1;
        }
    }
    if max_after >= 1 {
        accu_coeff1 = pow(accu_coeff1, 1.0f64 / max_after as f64);
    }
    let mut i_0: i32 = 1;
    while i_0 <= max_before {
        if stats
            .offset(filter_frame_lookahead_idx as isize)
            .offset(-(i_0 as isize))
            .offset(1)
            <= (*(*(*cpi).ppi).twopass.stats_buf_ctx).stats_in_start as *const FIRSTPASS_STATS
        {
            max_before = i_0 - 1;
            break;
        } else {
            accu_coeff0 *= if (*stats.offset((filter_frame_lookahead_idx - i_0 + 1) as isize))
                .cor_coeff
                > 0.001f64
            {
                (*stats.offset((filter_frame_lookahead_idx - i_0 + 1) as isize)).cor_coeff
            } else {
                0.001f64
            };
            i_0 += 1;
        }
    }
    if max_before >= 1 {
        accu_coeff0 = pow(accu_coeff0, 1.0f64 / max_before as f64);
    }
    let mut adjust_num: i32 = 6;
    let adjust_num_frames_for_arf_filtering: i32 =
        (*cpi).sf.hl_sf.adjust_num_frames_for_arf_filtering;
    if num_frames == 1 {
        adjust_num = 0;
    } else if update_type as i32 == KF_UPDATE as i32 && q <= 10 {
        adjust_num = 0;
    } else if adjust_num_frames_for_arf_filtering > 0
        && update_type as i32 != KF_UPDATE as i32
        && (*cpi).rc.frames_since_key > 0
    {
        let av1_adjust_num_using_noise_lvl: [[u8; 3]; 2] =
            [[6 as u8, 4 as u8, 2 as u8], [4 as u8, 2 as u8, 0 as u8]];
        let adjust_num_frames: *const u8 = (av1_adjust_num_using_noise_lvl
            [(adjust_num_frames_for_arf_filtering - 1) as usize])
            .as_ptr();
        if *noise_levels.offset(AOM_PLANE_Y as isize) < 0.5f64 {
            adjust_num = *adjust_num_frames.offset(0) as i32;
        } else if *noise_levels.offset(AOM_PLANE_Y as isize) < 1.0f64 {
            adjust_num = *adjust_num_frames.offset(1) as i32;
        } else {
            adjust_num = *adjust_num_frames.offset(2) as i32;
        }
    }
    num_frames = if num_frames + adjust_num < lookahead_depth {
        num_frames + adjust_num
    } else {
        lookahead_depth
    };
    if frame_type as i32 == KEY_FRAME as i32 {
        num_before = if (if is_forward_keyframe != 0 {
            num_frames / 2
        } else {
            0
        }) < max_before
        {
            if is_forward_keyframe != 0 {
                num_frames / 2
            } else {
                0
            }
        } else {
            max_before
        };
        num_after = if (num_frames - 1) < max_after {
            num_frames - 1
        } else {
            max_after
        };
    } else {
        let gfu_boost: i32 = av1_calc_arf_boost(
            &raw mut (*(*cpi).ppi).twopass,
            &raw mut (*cpi).twopass_frame,
            &raw mut (*(*cpi).ppi).p_rc,
            &raw mut (*cpi).frame_info,
            filter_frame_lookahead_idx,
            max_before,
            max_after,
            0 as *mut i32,
            0 as *mut i32,
            0,
            (*cpi).oxcf.mode as i32 != REALTIME as i32,
        );
        num_frames = if num_frames < gfu_boost / 150 {
            num_frames
        } else {
            gfu_boost / 150
        };
        num_frames += (num_frames & 1 == 0) as i32;
        if update_type as i32 == INTNL_ARF_UPDATE as i32 {
            num_frames = if num_frames < 3 { num_frames } else { 3 };
        }
        if (if max_after < max_before {
            max_after
        } else {
            max_before
        }) >= num_frames / 2
        {
            num_before = num_frames / 2;
            num_after = num_frames / 2;
        } else {
            if max_after < num_frames / 2 {
                num_after = max_after;
                num_before = if num_frames - 1 - num_after < max_before {
                    num_frames - 1 - num_after
                } else {
                    max_before
                };
            } else {
                num_before = max_before;
                num_after = if num_frames - 1 - num_before < max_after {
                    num_frames - 1 - num_before
                } else {
                    max_after
                };
            }
            if max_after > 0 && max_before > 0 {
                if num_after < num_before {
                    let insym: i32 = (0.4f64
                        / (if 1 as f64 - accu_coeff1 > 0.01f64 {
                            1 as f64 - accu_coeff1
                        } else {
                            0.01f64
                        })) as i32;
                    num_before = if num_before < num_after + insym {
                        num_before
                    } else {
                        num_after + insym
                    };
                } else {
                    let insym_0: i32 = (0.4f64
                        / (if 1 as f64 - accu_coeff0 > 0.01f64 {
                            1 as f64 - accu_coeff0
                        } else {
                            0.01f64
                        })) as i32;
                    num_after = if num_after < num_before + insym_0 {
                        num_after
                    } else {
                        num_before + insym_0
                    };
                }
            }
        }
    }
    num_frames = num_before + 1 + num_after;
    let mut frame: i32 = 0;
    while frame < num_frames {
        let lookahead_idx: i32 = frame - num_before + filter_frame_lookahead_idx;
        let buf: *mut lookahead_entry = av1_lookahead_peek(
            (*(*cpi).ppi).lookahead,
            lookahead_idx,
            (*cpi).compressor_stage,
        );
        if cfg!(debug_assertions) as i32 != 0 && buf.is_null() {
            crate::platform::ferrisma_assert_fail(
                b"buf != NULL\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/temporal_filter.c\0" as *const u8
                    as *const core::ffi::c_char,
                1409 as u32,
                (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                    *b"tf_setup_filtering_buffer\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let fresh11 = &raw mut *frames.offset(frame as isize);
        *fresh11 = &raw mut (*buf).img;
        frame += 1;
    }
    (*tf_ctx).num_frames = num_frames;
    (*tf_ctx).filter_frame_idx = num_before;
    if cfg!(debug_assertions) as i32 != 0
        && !(*frames.offset((*tf_ctx).filter_frame_idx as isize)
            == to_filter_frame as *mut YV12_BUFFER_CONFIG)
    {
        crate::platform::ferrisma_assert_fail(
            b"frames[tf_ctx->filter_frame_idx] == to_filter_frame\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/temporal_filter.c\0" as *const u8
                as *const core::ffi::c_char,
            1414 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"tf_setup_filtering_buffer\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    av1_setup_src_planes(
        &raw mut (*cpi).td.mb,
        &(*to_filter_buf).img,
        0,
        0,
        num_planes,
        (*(*cpi).common.seq_params).sb_size,
    );
    av1_setup_block_planes(
        &raw mut (*cpi).td.mb.e_mbd,
        (*(*cpi).common.seq_params).subsampling_x,
        (*(*cpi).common.seq_params).subsampling_y,
        num_planes,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_estimate_noise_from_single_plane_c"
)]
pub unsafe extern "C-unwind" fn av1_estimate_noise_from_single_plane_c(
    src: *const u8,
    height: i32,
    width: i32,
    stride: i32,
    edge_thresh: i32,
) -> f64 {
    let mut accum: i64 = 0 as i64;
    let mut count: i32 = 0;
    let mut i: i32 = 1;
    while i < height - 1 {
        let mut j: i32 = 1;
        while j < width - 1 {
            let center_idx: i32 = i * stride + j;
            let mut mat: [[i32; 3]; 3] = [[0; 3]; 3];
            let mut ii: i32 = -1;
            while ii <= 1 {
                let mut jj: i32 = -1;
                while jj <= 1 {
                    let idx: i32 = center_idx + ii * stride + jj;
                    mat[(ii + 1) as usize][(jj + 1) as usize] = *src.offset(idx as isize) as i32;
                    jj += 1;
                }
                ii += 1;
            }
            let Gx: i32 =
                mat[0][0] - mat[0][2] + (mat[2][0] - mat[2][2]) + 2 * (mat[1][0] - mat[1][2]);
            let Gy: i32 =
                mat[0][0] - mat[2][0] + (mat[0][2] - mat[2][2]) + 2 * (mat[0][1] - mat[2][1]);
            let Ga: i32 = abs(Gx) as i32 + abs(Gy) as i32 + (1 << 0 >> 1) >> 0;
            if Ga < edge_thresh {
                let v: i32 = 4 * mat[1][1] - 2 * (mat[0][1] + mat[2][1] + mat[1][0] + mat[1][2])
                    + (mat[0][0] + mat[0][2] + mat[2][0] + mat[2][2]);
                accum += (abs(v) + (1 << 0 >> 1) >> 0) as i64;
                count += 1;
            }
            j += 1;
        }
        i += 1;
    }
    return if count < 16 {
        -1.0f64
    } else {
        accum as f64 / (6 * count) as f64 * SQRT_PI_BY_2
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_highbd_estimate_noise_from_single_plane_c"
)]
pub unsafe extern "C-unwind" fn av1_highbd_estimate_noise_from_single_plane_c(
    src16: *const u16,
    height: i32,
    width: i32,
    stride: i32,
    bit_depth: i32,
    edge_thresh: i32,
) -> f64 {
    let mut accum: i64 = 0 as i64;
    let mut count: i32 = 0;
    let mut i: i32 = 1;
    while i < height - 1 {
        let mut j: i32 = 1;
        while j < width - 1 {
            let center_idx: i32 = i * stride + j;
            let mut mat: [[i32; 3]; 3] = [[0; 3]; 3];
            let mut ii: i32 = -1;
            while ii <= 1 {
                let mut jj: i32 = -1;
                while jj <= 1 {
                    let idx: i32 = center_idx + ii * stride + jj;
                    mat[(ii + 1) as usize][(jj + 1) as usize] = *src16.offset(idx as isize) as i32;
                    jj += 1;
                }
                ii += 1;
            }
            let Gx: i32 =
                mat[0][0] - mat[0][2] + (mat[2][0] - mat[2][2]) + 2 * (mat[1][0] - mat[1][2]);
            let Gy: i32 =
                mat[0][0] - mat[2][0] + (mat[0][2] - mat[2][2]) + 2 * (mat[0][1] - mat[2][1]);
            let Ga: i32 =
                abs(Gx) as i32 + abs(Gy) as i32 + (1 << bit_depth - 8 >> 1) >> bit_depth - 8;
            if Ga < edge_thresh {
                let v: i32 = 4 * mat[1][1] - 2 * (mat[0][1] + mat[2][1] + mat[1][0] + mat[1][2])
                    + (mat[0][0] + mat[0][2] + mat[2][0] + mat[2][2]);
                accum += (abs(v) + (1 << bit_depth - 8 >> 1) >> bit_depth - 8) as i64;
                count += 1;
            }
            j += 1;
        }
        i += 1;
    }
    return if count < 16 {
        -1.0f64
    } else {
        accum as f64 / (6 * count) as f64 * SQRT_PI_BY_2
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_estimate_noise_level"
)]
pub unsafe extern "C-unwind" fn av1_estimate_noise_level(
    frame: *const YV12_BUFFER_CONFIG,
    noise_level: *mut f64,
    plane_from: i32,
    plane_to: i32,
    bit_depth: i32,
    edge_thresh: i32,
) {
    let mut plane: i32 = plane_from;
    while plane <= plane_to {
        let is_uv_plane: bool = plane != AOM_PLANE_Y;
        let height: i32 = (*frame).c2rust_unnamed_2.crop_heights[is_uv_plane as usize];
        let width: i32 = (*frame).c2rust_unnamed_1.crop_widths[is_uv_plane as usize];
        let stride: i32 = (*frame).c2rust_unnamed_3.strides[is_uv_plane as usize];
        let src: *const u8 = (*frame).c2rust_unnamed_4.buffers[plane as usize];
        let src16: *const u16 = ((src as usize) << 1) as *mut u16;
        let is_high_bitdepth: i32 = is_frame_high_bitdepth(frame) as i32;
        if is_high_bitdepth != 0 {
            *noise_level.offset(plane as isize) = av1_highbd_estimate_noise_from_single_plane_c(
                src16,
                height,
                width,
                stride,
                bit_depth,
                edge_thresh,
            );
        } else {
            *noise_level.offset(plane as isize) =
                av1_estimate_noise_from_single_plane_c(src, height, width, stride, edge_thresh);
        }
        plane += 1;
    }
}
unsafe extern "C-unwind" fn init_tf_ctx(
    cpi: *mut AV1_COMP,
    filter_frame_lookahead_idx: i32,
    gf_frame_index: i32,
    compute_frame_diff: i32,
    output_frame: *mut YV12_BUFFER_CONFIG,
) {
    let tf_ctx: *mut TemporalFilterCtx = &raw mut (*cpi).tf_ctx;
    let frames: *mut *mut YV12_BUFFER_CONFIG = ((*tf_ctx).frames).as_mut_ptr();
    (*tf_ctx).num_frames = 0;
    (*tf_ctx).filter_frame_idx = -1;
    (*tf_ctx).output_frame = output_frame;
    (*tf_ctx).compute_frame_diff = compute_frame_diff;
    tf_setup_filtering_buffer(cpi, filter_frame_lookahead_idx, gf_frame_index);
    if cfg!(debug_assertions) as i32 != 0 && !((*tf_ctx).num_frames > 0) {
        crate::platform::ferrisma_assert_fail(
            b"tf_ctx->num_frames > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/temporal_filter.c\0" as *const u8
                as *const core::ffi::c_char,
            1552 as u32,
            (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"init_tf_ctx\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !((*tf_ctx).filter_frame_idx < (*tf_ctx).num_frames) {
        crate::platform::ferrisma_assert_fail(
            b"tf_ctx->filter_frame_idx < tf_ctx->num_frames\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/temporal_filter.c\0" as *const u8
                as *const core::ffi::c_char,
            1553 as u32,
            (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"init_tf_ctx\0"))
                .as_ptr(),
        );
    } else {
    };
    let sf: *mut scale_factors = &raw mut (*tf_ctx).sf;
    av1_setup_scale_factors_for_frame(
        sf,
        (**frames.offset(0))
            .c2rust_unnamed_1
            .c2rust_unnamed
            .y_crop_width,
        (**frames.offset(0))
            .c2rust_unnamed_2
            .c2rust_unnamed
            .y_crop_height,
        (**frames.offset(0))
            .c2rust_unnamed_1
            .c2rust_unnamed
            .y_crop_width,
        (**frames.offset(0))
            .c2rust_unnamed_2
            .c2rust_unnamed
            .y_crop_height,
    );
    let mbd: *mut MACROBLOCKD = &raw mut (*cpi).td.mb.e_mbd;
    let filter_frame_idx: i32 = (*tf_ctx).filter_frame_idx;
    let frame_to_filter: *const YV12_BUFFER_CONFIG = *frames.offset(filter_frame_idx as isize);
    let block_size: BLOCK_SIZE = BLOCK_64X64;
    let frame_height: i32 = (*frame_to_filter)
        .c2rust_unnamed_2
        .c2rust_unnamed
        .y_crop_height;
    let frame_width: i32 = (*frame_to_filter)
        .c2rust_unnamed_1
        .c2rust_unnamed
        .y_crop_width;
    let mb_width: i32 = block_size_wide[block_size as usize] as i32;
    let mb_height: i32 = block_size_high[block_size as usize] as i32;
    let mb_rows: i32 = get_num_blocks(frame_height, mb_height) as i32;
    let mb_cols: i32 = get_num_blocks(frame_width, mb_width) as i32;
    let mb_pels: i32 = mb_width * mb_height;
    let is_highbitdepth: i32 = is_frame_high_bitdepth(frame_to_filter) as i32;
    let num_planes: i32 = av1_num_planes(&raw mut (*cpi).common) as i32;
    let mut num_pels: i32 = 0;
    let mut i: i32 = 0;
    while i < num_planes {
        let subsampling_x: i32 = (*mbd).plane[i as usize].subsampling_x;
        let subsampling_y: i32 = (*mbd).plane[i as usize].subsampling_y;
        num_pels += mb_pels >> subsampling_x + subsampling_y;
        i += 1;
    }
    (*tf_ctx).num_pels = num_pels;
    (*tf_ctx).mb_rows = mb_rows;
    (*tf_ctx).mb_cols = mb_cols;
    (*tf_ctx).is_highbitdepth = is_highbitdepth;
    (*tf_ctx).q_factor = get_q(cpi);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_check_show_filtered_frame"
)]
pub unsafe extern "C-unwind" fn av1_check_show_filtered_frame(
    frame: *const YV12_BUFFER_CONFIG,
    frame_diff: *const FRAME_DIFF,
    q_index: i32,
    bit_depth: aom_bit_depth_t,
    enable_overlay: i32,
    is_second_arf: i32,
) -> i32 {
    if enable_overlay == 0 || is_second_arf != 0 {
        return 1;
    }
    let frame_height: i32 = (*frame).c2rust_unnamed_2.c2rust_unnamed.y_crop_height;
    let frame_width: i32 = (*frame).c2rust_unnamed_1.c2rust_unnamed.y_crop_width;
    let block_height: i32 = block_size_high[BLOCK_64X64 as i32 as usize] as i32;
    let block_width: i32 = block_size_wide[BLOCK_64X64 as i32 as usize] as i32;
    let mb_rows: i32 = get_num_blocks(frame_height, block_height) as i32;
    let mb_cols: i32 = get_num_blocks(frame_width, block_width) as i32;
    let num_mbs: i32 = if 1 > mb_rows * mb_cols {
        1
    } else {
        mb_rows * mb_cols
    };
    let mean: f32 = (*frame_diff).sum as f32 / num_mbs as f32;
    let std: f32 = sqrt(((*frame_diff).sse as f32 / num_mbs as f32 - mean * mean) as f64) as f32;
    let ac_q_step: i32 = av1_ac_quant_QTX(q_index, 0, bit_depth) as i32;
    let threshold: f32 = 0.7f32 * ac_q_step as f32 * ac_q_step as f32;
    if mean < threshold && (std as f64) < mean as f64 * 1.2f64 {
        return 1;
    }
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_temporal_filter")]
pub unsafe extern "C-unwind" fn av1_temporal_filter(
    cpi: *mut AV1_COMP,
    filter_frame_lookahead_idx: i32,
    gf_frame_index: i32,
    frame_diff: *mut FRAME_DIFF,
    output_frame: *mut YV12_BUFFER_CONFIG,
) {
    let mt_info: *mut MultiThreadInfo = &raw mut (*cpi).mt_info;
    let tf_ctx: *mut TemporalFilterCtx = &raw mut (*cpi).tf_ctx;
    let tf_data: *mut TemporalFilterData = &raw mut (*cpi).td.tf_data;
    let compute_frame_diff: i32 = (frame_diff != core::ptr::null_mut::<FRAME_DIFF>()) as i32;
    if cfg!(debug_assertions) as i32 != 0
        && !((*(*cpi).ppi).gf_group.frame_parallel_level[gf_frame_index as usize] == 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"cpi->ppi->gf_group.frame_parallel_level[gf_frame_index] == 0\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/temporal_filter.c\0" as *const u8
                as *const core::ffi::c_char,
            1627 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"av1_temporal_filter\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    init_tf_ctx(
        cpi,
        filter_frame_lookahead_idx,
        gf_frame_index,
        compute_frame_diff,
        output_frame,
    );
    let is_highbitdepth: i32 = (*tf_ctx).is_highbitdepth;
    if !tf_alloc_and_reset_data(tf_data, (*tf_ctx).num_pels, is_highbitdepth) {
        aom_internal_error(
            (*cpi).common.error,
            AOM_CODEC_MEM_ERROR,
            b"Error allocating temporal filter data\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    if (*mt_info).num_workers > 1 {
        av1_tf_do_filtering_mt(cpi);
    } else {
        tf_do_filtering(cpi);
    }
    if compute_frame_diff != 0 {
        *frame_diff = (*tf_data).diff;
    }
    tf_dealloc_data(tf_data, is_highbitdepth);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_is_temporal_filter_on"
)]
pub unsafe extern "C-unwind" fn av1_is_temporal_filter_on(oxcf: *const AV1EncoderConfig) -> i32 {
    return ((*oxcf).algo_cfg.arnr_max_frames > 0 && (*oxcf).gf_cfg.lag_in_frames > 1) as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_tf_info_alloc")]
pub unsafe extern "C-unwind" fn av1_tf_info_alloc(
    tf_info: *mut TEMPORAL_FILTER_INFO,
    cpi: *const AV1_COMP,
) -> bool {
    let oxcf: *const AV1EncoderConfig = &(*cpi).oxcf;
    (*tf_info).is_temporal_filter_on = av1_is_temporal_filter_on(oxcf);
    if (*tf_info).is_temporal_filter_on == 0 {
        return 1 != 0;
    }
    let cm: *const AV1_COMMON = &(*cpi).common;
    let seq_params: *const SequenceHeader = (*cm).seq_params;
    let mut i: i32 = 0;
    while i < TF_INFO_BUF_COUNT {
        if aom_realloc_frame_buffer(
            &raw mut *((*tf_info).tf_buf).as_mut_ptr().offset(i as isize),
            (*oxcf).frm_dim_cfg.width,
            (*oxcf).frm_dim_cfg.height,
            (*seq_params).subsampling_x,
            (*seq_params).subsampling_y,
            (*seq_params).use_highbitdepth as i32,
            (*cpi).oxcf.border_in_pixels,
            (*cm).features.byte_alignment,
            0 as *mut aom_codec_frame_buffer_t,
            None,
            core::ptr::null_mut::<core::ffi::c_void>(),
            (*cpi).alloc_pyramid,
            0,
        ) != 0
        {
            return 0 != 0;
        }
        i += 1;
    }
    return 1 != 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_tf_info_free")]
pub unsafe extern "C-unwind" fn av1_tf_info_free(tf_info: *mut TEMPORAL_FILTER_INFO) {
    if (*tf_info).is_temporal_filter_on == 0 {
        return;
    }
    let mut i: i32 = 0;
    while i < TF_INFO_BUF_COUNT {
        aom_free_frame_buffer(&raw mut *((*tf_info).tf_buf).as_mut_ptr().offset(i as isize));
        i += 1;
    }
    aom_free_frame_buffer(&raw mut (*tf_info).tf_buf_second_arf);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_tf_info_reset")]
pub unsafe extern "C-unwind" fn av1_tf_info_reset(tf_info: *mut TEMPORAL_FILTER_INFO) {
    memset(
        &raw mut (*tf_info).tf_buf_valid as *mut [i32; 2] as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[i32; 2]>() as usize,
    );
    memset(
        &raw mut (*tf_info).tf_buf_gf_index as *mut [i32; 2] as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[i32; 2]>() as usize,
    );
    memset(
        &raw mut (*tf_info).tf_buf_display_index_offset as *mut [i32; 2] as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[i32; 2]>() as usize,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_tf_info_filtering")]
pub unsafe extern "C-unwind" fn av1_tf_info_filtering(
    tf_info: *mut TEMPORAL_FILTER_INFO,
    cpi: *mut AV1_COMP,
    gf_group: *const GF_GROUP,
) {
    if (*tf_info).is_temporal_filter_on == 0 {
        return;
    }
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let mut gf_index: i32 = 0;
    while gf_index < (*gf_group).size {
        let update_type: i32 = (*gf_group).update_type[gf_index as usize] as i32;
        if update_type == KF_UPDATE as i32 || update_type == ARF_UPDATE as i32 {
            let buf_idx: i32 =
                ((*gf_group).frame_type[gf_index as usize] as i32 == INTER_FRAME as i32) as i32;
            let lookahead_idx: i32 = (*gf_group).arf_src_offset[gf_index as usize] as i32
                + (*gf_group).cur_frame_idx[gf_index as usize] as i32;
            if (*tf_info).tf_buf_valid[buf_idx as usize] == 0
                || (*tf_info).tf_buf_display_index_offset[buf_idx as usize] != lookahead_idx
            {
                let out_buf: *mut YV12_BUFFER_CONFIG =
                    &raw mut *((*tf_info).tf_buf).as_mut_ptr().offset(buf_idx as isize)
                        as *mut YV12_BUFFER_CONFIG;
                av1_temporal_filter(
                    cpi,
                    lookahead_idx,
                    gf_index,
                    &raw mut *((*tf_info).frame_diff)
                        .as_mut_ptr()
                        .offset(buf_idx as isize),
                    out_buf,
                );
                aom_extend_frame_borders_c(out_buf as *mut yv12_buffer_config, av1_num_planes(cm));
                (*tf_info).tf_buf_gf_index[buf_idx as usize] = gf_index;
                (*tf_info).tf_buf_display_index_offset[buf_idx as usize] = lookahead_idx;
                (*tf_info).tf_buf_valid[buf_idx as usize] = 1;
            }
        }
        gf_index += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_tf_info_get_filtered_buf"
)]
pub unsafe extern "C-unwind" fn av1_tf_info_get_filtered_buf(
    tf_info: *mut TEMPORAL_FILTER_INFO,
    gf_index: i32,
    frame_diff: *mut FRAME_DIFF,
) -> *mut YV12_BUFFER_CONFIG {
    if (*tf_info).is_temporal_filter_on == 0 {
        return 0 as *mut YV12_BUFFER_CONFIG;
    }
    let mut out_buf: *mut YV12_BUFFER_CONFIG = 0 as *mut YV12_BUFFER_CONFIG;
    let mut i: i32 = 0;
    while i < TF_INFO_BUF_COUNT {
        if (*tf_info).tf_buf_valid[i as usize] != 0
            && (*tf_info).tf_buf_gf_index[i as usize] == gf_index
        {
            out_buf = &raw mut *((*tf_info).tf_buf).as_mut_ptr().offset(i as isize)
                as *mut YV12_BUFFER_CONFIG;
            *frame_diff = (*tf_info).frame_diff[i as usize];
        }
        i += 1;
    }
    return out_buf;
}
