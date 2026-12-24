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

// Ported from upstream/aom/av1/common/resize.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::aom_convolve::aom_scaled_2d_c;
use crate::aom_mem::aom_mem::{aom_free, aom_malloc};
use crate::aom_scale::generic::yv12config::{
    aom_alloc_frame_buffer, aom_copy_metadata_to_frame_buffer, aom_free_frame_buffer,
    aom_realloc_frame_buffer,
};
use crate::aom_scale::generic::yv12extend::{aom_extend_frame_borders_c, aom_yv12_copy_frame_c};
use crate::av1::common::convolve::{av1_convolve_horiz_rs_c, av1_highbd_convolve_horiz_rs_c};
use crate::av1::common::tile_common::av1_tile_set_col;
use crate::types::*;
use libc::{memcpy, memset};

#[inline]
extern "C-unwind" fn clip_pixel(val: i32) -> u8 {
    return (if val > 255 {
        255
    } else if val < 0 {
        0
    } else {
        val
    }) as u8;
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
extern "C-unwind" fn clip_pixel_highbd(val: i32, bd: i32) -> u16 {
    match bd {
        10 => {
            return clamp(val, 0, 1023) as u16;
        }
        12 => {
            return clamp(val, 0, 4095) as u16;
        }
        8 | _ => {
            return clamp(val, 0, 255) as u16;
        }
    };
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
        let fresh0 = dest16;
        dest16 = dest16.offset(1);
        *fresh0 = val as u16;
        i = i.wrapping_add(1);
    }
    return dest;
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
unsafe extern "C-unwind" fn av1_num_planes(cm: *const AV1_COMMON) -> i32 {
    return if (*(*cm).seq_params).monochrome as i32 != 0 {
        1
    } else {
        MAX_MB_PLANE
    };
}
static av1_down2_symeven_half_filter: [i16; 4] = [56, 12, -3, -1];
static av1_down2_symodd_half_filter: [i16; 4] = [64, 35, 0, -3];
#[inline]
unsafe extern "C-unwind" fn av1_superres_scaled(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).width != (*cm).superres_upscaled_width) as i32;
}
#[inline]
extern "C-unwind" fn av1_has_optimized_scaler(
    src_width: i32,
    src_height: i32,
    dst_width: i32,
    dst_height: i32,
) -> bool {
    let has_optimized_scaler: bool = dst_width * 4 >= src_width
        && dst_height * 4 >= src_height
        && (dst_width <= src_width * 16 && dst_height <= src_height * 16)
        && 16 * dst_width % src_width == 0
        && 16 * src_width % dst_width == 0
        && 16 * dst_height % src_height == 0
        && 16 * src_height % dst_height == 0;
    return has_optimized_scaler;
}
static filteredinterp_filters500: [InterpKernel; 64] = [
    [-3, 0, 35, 64, 35, 0, -3, 0],
    [-3, 0, 34, 64, 36, 0, -3, 0],
    [-3, -1, 34, 64, 36, 1, -3, 0],
    [-3, -1, 33, 64, 37, 1, -3, 0],
    [-3, -1, 32, 64, 38, 1, -3, 0],
    [-3, -1, 31, 64, 39, 1, -3, 0],
    [-3, -1, 31, 63, 39, 2, -3, 0],
    [-2, -2, 30, 63, 40, 2, -3, 0],
    [-2, -2, 29, 63, 41, 2, -3, 0],
    [-2, -2, 29, 63, 41, 3, -4, 0],
    [-2, -2, 28, 63, 42, 3, -4, 0],
    [-2, -2, 27, 63, 43, 3, -4, 0],
    [-2, -3, 27, 63, 43, 4, -4, 0],
    [-2, -3, 26, 62, 44, 5, -4, 0],
    [-2, -3, 25, 62, 45, 5, -4, 0],
    [-2, -3, 25, 62, 45, 5, -4, 0],
    [-2, -3, 24, 62, 46, 5, -4, 0],
    [-2, -3, 23, 61, 47, 6, -4, 0],
    [-2, -3, 23, 61, 47, 6, -4, 0],
    [-2, -3, 22, 61, 48, 7, -4, -1],
    [-2, -3, 21, 60, 49, 7, -4, 0],
    [-1, -4, 20, 60, 49, 8, -4, 0],
    [-1, -4, 20, 60, 50, 8, -4, -1],
    [-1, -4, 19, 59, 51, 9, -4, -1],
    [-1, -4, 19, 59, 51, 9, -4, -1],
    [-1, -4, 18, 58, 52, 10, -4, -1],
    [-1, -4, 17, 58, 52, 11, -4, -1],
    [-1, -4, 16, 58, 53, 11, -4, -1],
    [-1, -4, 16, 57, 53, 12, -4, -1],
    [-1, -4, 15, 57, 54, 12, -4, -1],
    [-1, -4, 15, 56, 54, 13, -4, -1],
    [-1, -4, 14, 56, 55, 13, -4, -1],
    [-1, -4, 14, 55, 55, 14, -4, -1],
    [-1, -4, 13, 55, 56, 14, -4, -1],
    [-1, -4, 13, 54, 56, 15, -4, -1],
    [-1, -4, 12, 54, 57, 15, -4, -1],
    [-1, -4, 12, 53, 57, 16, -4, -1],
    [-1, -4, 11, 53, 58, 16, -4, -1],
    [-1, -4, 11, 52, 58, 17, -4, -1],
    [-1, -4, 10, 52, 58, 18, -4, -1],
    [-1, -4, 9, 51, 59, 19, -4, -1],
    [-1, -4, 9, 51, 59, 19, -4, -1],
    [-1, -4, 8, 50, 60, 20, -4, -1],
    [0, -4, 8, 49, 60, 20, -4, -1],
    [0, -4, 7, 49, 60, 21, -3, -2],
    [-1, -4, 7, 48, 61, 22, -3, -2],
    [0, -4, 6, 47, 61, 23, -3, -2],
    [0, -4, 6, 47, 61, 23, -3, -2],
    [0, -4, 5, 46, 62, 24, -3, -2],
    [0, -4, 5, 45, 62, 25, -3, -2],
    [0, -4, 5, 45, 62, 25, -3, -2],
    [0, -4, 5, 44, 62, 26, -3, -2],
    [0, -4, 4, 43, 63, 27, -3, -2],
    [0, -4, 3, 43, 63, 27, -2, -2],
    [0, -4, 3, 42, 63, 28, -2, -2],
    [0, -4, 3, 41, 63, 29, -2, -2],
    [0, -3, 2, 41, 63, 29, -2, -2],
    [0, -3, 2, 40, 63, 30, -2, -2],
    [0, -3, 2, 39, 63, 31, -1, -3],
    [0, -3, 1, 39, 64, 31, -1, -3],
    [0, -3, 1, 38, 64, 32, -1, -3],
    [0, -3, 1, 37, 64, 33, -1, -3],
    [0, -3, 1, 36, 64, 34, -1, -3],
    [0, -3, 0, 36, 64, 34, 0, -3],
];
static filteredinterp_filters625: [InterpKernel; 64] = [
    [-1, -8, 33, 80, 33, -8, -1, 0],
    [-1, -8, 31, 80, 34, -8, -1, 1],
    [-1, -8, 30, 80, 35, -8, -1, 1],
    [-1, -8, 29, 80, 36, -7, -2, 1],
    [-1, -8, 28, 80, 37, -7, -2, 1],
    [-1, -8, 27, 80, 38, -7, -2, 1],
    [0, -8, 26, 79, 39, -7, -2, 1],
    [0, -8, 25, 79, 40, -7, -2, 1],
    [0, -8, 24, 79, 41, -7, -2, 1],
    [0, -8, 23, 78, 42, -6, -2, 1],
    [0, -8, 22, 78, 43, -6, -2, 1],
    [0, -8, 21, 78, 44, -6, -2, 1],
    [0, -8, 20, 78, 45, -5, -3, 1],
    [0, -8, 19, 77, 47, -5, -3, 1],
    [0, -8, 18, 77, 48, -5, -3, 1],
    [0, -8, 17, 77, 49, -5, -3, 1],
    [0, -8, 16, 76, 50, -4, -3, 1],
    [0, -8, 15, 76, 51, -4, -3, 1],
    [0, -8, 15, 75, 52, -3, -4, 1],
    [0, -7, 14, 74, 53, -3, -4, 1],
    [0, -7, 13, 74, 54, -3, -4, 1],
    [0, -7, 12, 73, 55, -2, -4, 1],
    [0, -7, 11, 73, 56, -2, -4, 1],
    [0, -7, 10, 72, 57, -1, -4, 1],
    [1, -7, 10, 71, 58, -1, -5, 1],
    [0, -7, 9, 71, 59, 0, -5, 1],
    [1, -7, 8, 70, 60, 0, -5, 1],
    [1, -7, 7, 69, 61, 1, -5, 1],
    [1, -6, 6, 68, 62, 1, -5, 1],
    [0, -6, 6, 68, 62, 2, -5, 1],
    [1, -6, 5, 67, 63, 2, -5, 1],
    [1, -6, 5, 66, 64, 3, -6, 1],
    [1, -6, 4, 65, 65, 4, -6, 1],
    [1, -6, 3, 64, 66, 5, -6, 1],
    [1, -5, 2, 63, 67, 5, -6, 1],
    [1, -5, 2, 62, 68, 6, -6, 0],
    [1, -5, 1, 62, 68, 6, -6, 1],
    [1, -5, 1, 61, 69, 7, -7, 1],
    [1, -5, 0, 60, 70, 8, -7, 1],
    [1, -5, 0, 59, 71, 9, -7, 0],
    [1, -5, -1, 58, 71, 10, -7, 1],
    [1, -4, -1, 57, 72, 10, -7, 0],
    [1, -4, -2, 56, 73, 11, -7, 0],
    [1, -4, -2, 55, 73, 12, -7, 0],
    [1, -4, -3, 54, 74, 13, -7, 0],
    [1, -4, -3, 53, 74, 14, -7, 0],
    [1, -4, -3, 52, 75, 15, -8, 0],
    [1, -3, -4, 51, 76, 15, -8, 0],
    [1, -3, -4, 50, 76, 16, -8, 0],
    [1, -3, -5, 49, 77, 17, -8, 0],
    [1, -3, -5, 48, 77, 18, -8, 0],
    [1, -3, -5, 47, 77, 19, -8, 0],
    [1, -3, -5, 45, 78, 20, -8, 0],
    [1, -2, -6, 44, 78, 21, -8, 0],
    [1, -2, -6, 43, 78, 22, -8, 0],
    [1, -2, -6, 42, 78, 23, -8, 0],
    [1, -2, -7, 41, 79, 24, -8, 0],
    [1, -2, -7, 40, 79, 25, -8, 0],
    [1, -2, -7, 39, 79, 26, -8, 0],
    [1, -2, -7, 38, 80, 27, -8, -1],
    [1, -2, -7, 37, 80, 28, -8, -1],
    [1, -2, -7, 36, 80, 29, -8, -1],
    [1, -1, -8, 35, 80, 30, -8, -1],
    [1, -1, -8, 34, 80, 31, -8, -1],
];
static filteredinterp_filters750: [InterpKernel; 64] = [
    [2, -11, 25, 96, 25, -11, 2, 0],
    [2, -11, 24, 96, 26, -11, 2, 0],
    [2, -11, 22, 96, 28, -11, 2, 0],
    [2, -10, 21, 96, 29, -12, 2, 0],
    [2, -10, 19, 96, 31, -12, 2, 0],
    [2, -10, 18, 95, 32, -11, 2, 0],
    [2, -10, 17, 95, 34, -12, 2, 0],
    [2, -9, 15, 95, 35, -12, 2, 0],
    [2, -9, 14, 94, 37, -12, 2, 0],
    [2, -9, 13, 94, 38, -12, 2, 0],
    [2, -8, 12, 93, 40, -12, 1, 0],
    [2, -8, 11, 93, 41, -12, 1, 0],
    [2, -8, 9, 92, 43, -12, 1, 1],
    [2, -8, 8, 92, 44, -12, 1, 1],
    [2, -7, 7, 91, 46, -12, 1, 0],
    [2, -7, 6, 90, 47, -12, 1, 1],
    [2, -7, 5, 90, 49, -12, 1, 0],
    [2, -6, 4, 89, 50, -12, 1, 0],
    [2, -6, 3, 88, 52, -12, 0, 1],
    [2, -6, 2, 87, 54, -12, 0, 1],
    [2, -5, 1, 86, 55, -12, 0, 1],
    [2, -5, 0, 85, 57, -12, 0, 1],
    [2, -5, -1, 84, 58, -11, 0, 1],
    [2, -5, -2, 83, 60, -11, 0, 1],
    [2, -4, -2, 82, 61, -11, -1, 1],
    [1, -4, -3, 81, 63, -10, -1, 1],
    [2, -4, -4, 80, 64, -10, -1, 1],
    [1, -4, -4, 79, 66, -10, -1, 1],
    [1, -3, -5, 77, 67, -9, -1, 1],
    [1, -3, -6, 76, 69, -9, -1, 1],
    [1, -3, -6, 75, 70, -8, -2, 1],
    [1, -2, -7, 74, 71, -8, -2, 1],
    [1, -2, -7, 72, 72, -7, -2, 1],
    [1, -2, -8, 71, 74, -7, -2, 1],
    [1, -2, -8, 70, 75, -6, -3, 1],
    [1, -1, -9, 69, 76, -6, -3, 1],
    [1, -1, -9, 67, 77, -5, -3, 1],
    [1, -1, -10, 66, 79, -4, -4, 1],
    [1, -1, -10, 64, 80, -4, -4, 2],
    [1, -1, -10, 63, 81, -3, -4, 1],
    [1, -1, -11, 61, 82, -2, -4, 2],
    [1, 0, -11, 60, 83, -2, -5, 2],
    [1, 0, -11, 58, 84, -1, -5, 2],
    [1, 0, -12, 57, 85, 0, -5, 2],
    [1, 0, -12, 55, 86, 1, -5, 2],
    [1, 0, -12, 54, 87, 2, -6, 2],
    [1, 0, -12, 52, 88, 3, -6, 2],
    [0, 1, -12, 50, 89, 4, -6, 2],
    [0, 1, -12, 49, 90, 5, -7, 2],
    [1, 1, -12, 47, 90, 6, -7, 2],
    [0, 1, -12, 46, 91, 7, -7, 2],
    [1, 1, -12, 44, 92, 8, -8, 2],
    [1, 1, -12, 43, 92, 9, -8, 2],
    [0, 1, -12, 41, 93, 11, -8, 2],
    [0, 1, -12, 40, 93, 12, -8, 2],
    [0, 2, -12, 38, 94, 13, -9, 2],
    [0, 2, -12, 37, 94, 14, -9, 2],
    [0, 2, -12, 35, 95, 15, -9, 2],
    [0, 2, -12, 34, 95, 17, -10, 2],
    [0, 2, -11, 32, 95, 18, -10, 2],
    [0, 2, -12, 31, 96, 19, -10, 2],
    [0, 2, -12, 29, 96, 21, -10, 2],
    [0, 2, -11, 28, 96, 22, -11, 2],
    [0, 2, -11, 26, 96, 24, -11, 2],
];
static filteredinterp_filters875: [InterpKernel; 64] = [
    [3, -8, 13, 112, 13, -8, 3, 0],
    [2, -7, 12, 112, 15, -8, 3, -1],
    [3, -7, 10, 112, 17, -9, 3, -1],
    [2, -6, 8, 112, 19, -9, 3, -1],
    [2, -6, 7, 112, 21, -10, 3, -1],
    [2, -5, 6, 111, 22, -10, 3, -1],
    [2, -5, 4, 111, 24, -10, 3, -1],
    [2, -4, 3, 110, 26, -11, 3, -1],
    [2, -4, 1, 110, 28, -11, 3, -1],
    [2, -4, 0, 109, 30, -12, 4, -1],
    [1, -3, -1, 108, 32, -12, 4, -1],
    [1, -3, -2, 108, 34, -13, 4, -1],
    [1, -2, -4, 107, 36, -13, 4, -1],
    [1, -2, -5, 106, 38, -13, 4, -1],
    [1, -1, -6, 105, 40, -14, 4, -1],
    [1, -1, -7, 104, 42, -14, 4, -1],
    [1, -1, -7, 103, 44, -15, 4, -1],
    [1, 0, -8, 101, 46, -15, 4, -1],
    [1, 0, -9, 100, 48, -15, 4, -1],
    [1, 0, -10, 99, 50, -15, 4, -1],
    [1, 1, -11, 97, 53, -16, 4, -1],
    [0, 1, -11, 96, 55, -16, 4, -1],
    [0, 1, -12, 95, 57, -16, 4, -1],
    [0, 2, -13, 93, 59, -16, 4, -1],
    [0, 2, -13, 91, 61, -16, 4, -1],
    [0, 2, -14, 90, 63, -16, 4, -1],
    [0, 2, -14, 88, 65, -16, 4, -1],
    [0, 2, -15, 86, 67, -16, 4, 0],
    [0, 3, -15, 84, 69, -17, 4, 0],
    [0, 3, -16, 83, 71, -17, 4, 0],
    [0, 3, -16, 81, 73, -16, 3, 0],
    [0, 3, -16, 79, 75, -16, 3, 0],
    [0, 3, -16, 77, 77, -16, 3, 0],
    [0, 3, -16, 75, 79, -16, 3, 0],
    [0, 3, -16, 73, 81, -16, 3, 0],
    [0, 4, -17, 71, 83, -16, 3, 0],
    [0, 4, -17, 69, 84, -15, 3, 0],
    [0, 4, -16, 67, 86, -15, 2, 0],
    [-1, 4, -16, 65, 88, -14, 2, 0],
    [-1, 4, -16, 63, 90, -14, 2, 0],
    [-1, 4, -16, 61, 91, -13, 2, 0],
    [-1, 4, -16, 59, 93, -13, 2, 0],
    [-1, 4, -16, 57, 95, -12, 1, 0],
    [-1, 4, -16, 55, 96, -11, 1, 0],
    [-1, 4, -16, 53, 97, -11, 1, 1],
    [-1, 4, -15, 50, 99, -10, 0, 1],
    [-1, 4, -15, 48, 100, -9, 0, 1],
    [-1, 4, -15, 46, 101, -8, 0, 1],
    [-1, 4, -15, 44, 103, -7, -1, 1],
    [-1, 4, -14, 42, 104, -7, -1, 1],
    [-1, 4, -14, 40, 105, -6, -1, 1],
    [-1, 4, -13, 38, 106, -5, -2, 1],
    [-1, 4, -13, 36, 107, -4, -2, 1],
    [-1, 4, -13, 34, 108, -2, -3, 1],
    [-1, 4, -12, 32, 108, -1, -3, 1],
    [-1, 4, -12, 30, 109, 0, -4, 2],
    [-1, 3, -11, 28, 110, 1, -4, 2],
    [-1, 3, -11, 26, 110, 3, -4, 2],
    [-1, 3, -10, 24, 111, 4, -5, 2],
    [-1, 3, -10, 22, 111, 6, -5, 2],
    [-1, 3, -10, 21, 112, 7, -6, 2],
    [-1, 3, -9, 19, 112, 8, -6, 2],
    [-1, 3, -9, 17, 112, 10, -7, 3],
    [-1, 3, -8, 15, 112, 12, -7, 2],
];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_resize_filter_normative"
)]
pub static av1_resize_filter_normative: [[i16; 8]; 64] = [
    [0, 0, 0, 128, 0, 0, 0, 0],
    [0, 0, -1, 128, 2, -1, 0, 0],
    [0, 1, -3, 127, 4, -2, 1, 0],
    [0, 1, -4, 127, 6, -3, 1, 0],
    [0, 2, -6, 126, 8, -3, 1, 0],
    [0, 2, -7, 125, 11, -4, 1, 0],
    [-1, 2, -8, 125, 13, -5, 2, 0],
    [-1, 3, -9, 124, 15, -6, 2, 0],
    [-1, 3, -10, 123, 18, -6, 2, -1],
    [-1, 3, -11, 122, 20, -7, 3, -1],
    [-1, 4, -12, 121, 22, -8, 3, -1],
    [-1, 4, -13, 120, 25, -9, 3, -1],
    [-1, 4, -14, 118, 28, -9, 3, -1],
    [-1, 4, -15, 117, 30, -10, 4, -1],
    [-1, 5, -16, 116, 32, -11, 4, -1],
    [-1, 5, -16, 114, 35, -12, 4, -1],
    [-1, 5, -17, 112, 38, -12, 4, -1],
    [-1, 5, -18, 111, 40, -13, 5, -1],
    [-1, 5, -18, 109, 43, -14, 5, -1],
    [-1, 6, -19, 107, 45, -14, 5, -1],
    [-1, 6, -19, 105, 48, -15, 5, -1],
    [-1, 6, -19, 103, 51, -16, 5, -1],
    [-1, 6, -20, 101, 53, -16, 6, -1],
    [-1, 6, -20, 99, 56, -17, 6, -1],
    [-1, 6, -20, 97, 58, -17, 6, -1],
    [-1, 6, -20, 95, 61, -18, 6, -1],
    [-2, 7, -20, 93, 64, -18, 6, -2],
    [-2, 7, -20, 91, 66, -19, 6, -1],
    [-2, 7, -20, 88, 69, -19, 6, -1],
    [-2, 7, -20, 86, 71, -19, 6, -1],
    [-2, 7, -20, 84, 74, -20, 7, -2],
    [-2, 7, -20, 81, 76, -20, 7, -1],
    [-2, 7, -20, 79, 79, -20, 7, -2],
    [-1, 7, -20, 76, 81, -20, 7, -2],
    [-2, 7, -20, 74, 84, -20, 7, -2],
    [-1, 6, -19, 71, 86, -20, 7, -2],
    [-1, 6, -19, 69, 88, -20, 7, -2],
    [-1, 6, -19, 66, 91, -20, 7, -2],
    [-2, 6, -18, 64, 93, -20, 7, -2],
    [-1, 6, -18, 61, 95, -20, 6, -1],
    [-1, 6, -17, 58, 97, -20, 6, -1],
    [-1, 6, -17, 56, 99, -20, 6, -1],
    [-1, 6, -16, 53, 101, -20, 6, -1],
    [-1, 5, -16, 51, 103, -19, 6, -1],
    [-1, 5, -15, 48, 105, -19, 6, -1],
    [-1, 5, -14, 45, 107, -19, 6, -1],
    [-1, 5, -14, 43, 109, -18, 5, -1],
    [-1, 5, -13, 40, 111, -18, 5, -1],
    [-1, 4, -12, 38, 112, -17, 5, -1],
    [-1, 4, -12, 35, 114, -16, 5, -1],
    [-1, 4, -11, 32, 116, -16, 5, -1],
    [-1, 4, -10, 30, 117, -15, 4, -1],
    [-1, 3, -9, 28, 118, -14, 4, -1],
    [-1, 3, -9, 25, 120, -13, 4, -1],
    [-1, 3, -8, 22, 121, -12, 4, -1],
    [-1, 3, -7, 20, 122, -11, 3, -1],
    [-1, 2, -6, 18, 123, -10, 3, -1],
    [0, 2, -6, 15, 124, -9, 3, -1],
    [0, 2, -5, 13, 125, -8, 2, -1],
    [0, 1, -4, 11, 125, -7, 2, 0],
    [0, 1, -3, 8, 126, -6, 2, 0],
    [0, 1, -3, 6, 127, -4, 1, 0],
    [0, 1, -2, 4, 127, -3, 1, 0],
    [0, 0, -1, 2, 128, -1, 0, 0],
];
extern "C-unwind" fn choose_interp_filter(in_length: i32, out_length: i32) -> *const InterpKernel {
    let out_length16: i32 = out_length * 16;
    if out_length16 >= in_length * 16 {
        return av1_resize_filter_normative.as_ptr() as *const InterpKernel;
    } else if out_length16 >= in_length * 13 {
        return core::ptr::addr_of!(filteredinterp_filters875).cast::<InterpKernel>();
    } else if out_length16 >= in_length * 11 {
        return core::ptr::addr_of!(filteredinterp_filters750).cast::<InterpKernel>();
    } else if out_length16 >= in_length * 9 {
        return core::ptr::addr_of!(filteredinterp_filters625).cast::<InterpKernel>();
    } else {
        return core::ptr::addr_of!(filteredinterp_filters500).cast::<InterpKernel>();
    };
}
unsafe extern "C-unwind" fn interpolate_core(
    input: *const u8,
    in_length: i32,
    output: *mut u8,
    out_length: i32,
    interp_filters: *const i16,
    interp_taps: i32,
) {
    let delta: i32 = ((in_length as u32) << RS_SCALE_SUBPEL_BITS)
        .wrapping_add((out_length / 2) as u32)
        .wrapping_div(out_length as u32) as i32;
    let offset: i32 = if in_length > out_length {
        ((((in_length - out_length) as i32) << RS_SCALE_SUBPEL_BITS - 1) + out_length as i32 / 2)
            / out_length as i32
    } else {
        -((((out_length - in_length) as i32) << RS_SCALE_SUBPEL_BITS - 1) + out_length as i32 / 2)
            / out_length as i32
    };
    let mut optr: *mut u8 = output;
    let mut x: i32 = 0;
    let mut x1: i32 = 0;
    let mut x2: i32 = 0;
    let mut sum: i32 = 0;
    let mut k: i32 = 0;
    let mut int_pel: i32 = 0;
    let mut sub_pel: i32 = 0;
    let mut y: i32 = 0;
    x = 0;
    y = offset + RS_SCALE_EXTRA_OFF as i32;
    while y >> RS_SCALE_SUBPEL_BITS < interp_taps as i32 / 2 - 1 {
        x += 1;
        y += delta;
    }
    x1 = x;
    x = out_length - 1;
    y = delta * x as i32 + offset + RS_SCALE_EXTRA_OFF as i32;
    while (y >> RS_SCALE_SUBPEL_BITS) + (interp_taps / 2) as i32 >= in_length as i32 {
        x -= 1;
        y -= delta;
    }
    x2 = x;
    if x1 > x2 {
        x = 0;
        y = offset + RS_SCALE_EXTRA_OFF as i32;
        while x < out_length {
            int_pel = (y >> RS_SCALE_SUBPEL_BITS) as i32;
            sub_pel = (y >> RS_SCALE_EXTRA_BITS & RS_SUBPEL_MASK as i32) as i32;
            let filter: *const i16 =
                &*interp_filters.offset((sub_pel * interp_taps) as isize) as *const i16;
            sum = 0;
            k = 0;
            while k < interp_taps {
                let pk: i32 = int_pel - interp_taps / 2 + 1 + k;
                sum += *filter.offset(k as isize) as i32
                    * *input.offset(clamp(pk, 0, in_length - 1) as isize) as i32;
                k += 1;
            }
            let fresh7 = optr;
            optr = optr.offset(1);
            *fresh7 = clip_pixel(sum + (1 << 7 >> 1) >> 7);
            x += 1;
            y += delta;
        }
    } else {
        x = 0;
        y = offset + RS_SCALE_EXTRA_OFF as i32;
        while x < x1 {
            int_pel = (y >> RS_SCALE_SUBPEL_BITS) as i32;
            sub_pel = (y >> RS_SCALE_EXTRA_BITS & RS_SUBPEL_MASK as i32) as i32;
            let filter_0: *const i16 =
                &*interp_filters.offset((sub_pel * interp_taps) as isize) as *const i16;
            sum = 0;
            k = 0;
            while k < interp_taps {
                sum += *filter_0.offset(k as isize) as i32
                    * *input.offset(
                        (if int_pel - interp_taps / 2 + 1 + k > 0 {
                            int_pel - interp_taps / 2 + 1 + k
                        } else {
                            0
                        }) as isize,
                    ) as i32;
                k += 1;
            }
            let fresh8 = optr;
            optr = optr.offset(1);
            *fresh8 = clip_pixel(sum + (1 << 7 >> 1) >> 7);
            x += 1;
            y += delta;
        }
        while x <= x2 {
            int_pel = (y >> RS_SCALE_SUBPEL_BITS) as i32;
            sub_pel = (y >> RS_SCALE_EXTRA_BITS & RS_SUBPEL_MASK as i32) as i32;
            let filter_1: *const i16 =
                &*interp_filters.offset((sub_pel * interp_taps) as isize) as *const i16;
            sum = 0;
            k = 0;
            while k < interp_taps {
                sum += *filter_1.offset(k as isize) as i32
                    * *input.offset((int_pel - interp_taps / 2 + 1 + k) as isize) as i32;
                k += 1;
            }
            let fresh9 = optr;
            optr = optr.offset(1);
            *fresh9 = clip_pixel(sum + (1 << 7 >> 1) >> 7);
            x += 1;
            y += delta;
        }
        while x < out_length {
            int_pel = (y >> RS_SCALE_SUBPEL_BITS) as i32;
            sub_pel = (y >> RS_SCALE_EXTRA_BITS & RS_SUBPEL_MASK as i32) as i32;
            let filter_2: *const i16 =
                &*interp_filters.offset((sub_pel * interp_taps) as isize) as *const i16;
            sum = 0;
            k = 0;
            while k < interp_taps {
                sum += *filter_2.offset(k as isize) as i32
                    * *input.offset(
                        (if int_pel - interp_taps / 2 + 1 + k < in_length - 1 {
                            int_pel - interp_taps / 2 + 1 + k
                        } else {
                            in_length - 1
                        }) as isize,
                    ) as i32;
                k += 1;
            }
            let fresh10 = optr;
            optr = optr.offset(1);
            *fresh10 = clip_pixel(sum + (1 << 7 >> 1) >> 7);
            x += 1;
            y += delta;
        }
    };
}
unsafe extern "C-unwind" fn interpolate(
    input: *const u8,
    in_length: i32,
    output: *mut u8,
    out_length: i32,
) {
    let interp_filters: *const InterpKernel = choose_interp_filter(in_length, out_length);
    interpolate_core(
        input,
        in_length,
        output,
        out_length,
        &*(*interp_filters.offset(0)).as_ptr().offset(0),
        SUBPEL_TAPS,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_upscale_convolve_step"
)]
pub extern "C-unwind" fn av1_get_upscale_convolve_step(in_length: i32, out_length: i32) -> i32 {
    return (((in_length as i32) << RS_SCALE_SUBPEL_BITS) + out_length as i32 / 2)
        / out_length as i32;
}
extern "C-unwind" fn get_upscale_convolve_x0(
    in_length: i32,
    out_length: i32,
    x_step_qn: i32,
) -> i32 {
    let err: i32 = out_length * x_step_qn as i32 - (in_length << RS_SCALE_SUBPEL_BITS);
    let x0: i32 = (-((out_length as i32 - in_length as i32) << RS_SCALE_SUBPEL_BITS - 1)
        + out_length as i32 / 2)
        / out_length as i32
        + RS_SCALE_EXTRA_OFF as i32
        - err as i32 / 2;
    return (x0 as u32 & RS_SCALE_SUBPEL_MASK as u32) as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_down2_symeven")]
pub unsafe extern "C-unwind" fn down2_symeven(
    input: *const u8,
    length: i32,
    output: *mut u8,
    start_offset: i32,
) {
    let filter: *const i16 = core::ptr::addr_of!(av1_down2_symeven_half_filter).cast::<i16>();
    let filter_len_half: i32 =
        (::core::mem::size_of::<[i16; 4]>() as usize).wrapping_div(2 as usize) as i32;
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let mut optr: *mut u8 = output;
    let mut l1: i32 = filter_len_half;
    let mut l2: i32 = length - filter_len_half;
    l1 += l1 & 1;
    l2 += l2 & 1;
    if l1 > l2 {
        i = start_offset;
        while i < length {
            let mut sum: i32 = 1 << FILTER_BITS - 1;
            j = 0;
            while j < filter_len_half {
                sum += (*input.offset((if i - j > 0 { i - j } else { 0 }) as isize) as i32
                    + *input.offset(
                        (if i + 1 + j < length - 1 {
                            i + 1 + j
                        } else {
                            length - 1
                        }) as isize,
                    ) as i32)
                    * *filter.offset(j as isize) as i32;
                j += 1;
            }
            sum >>= FILTER_BITS;
            let fresh1 = optr;
            optr = optr.offset(1);
            *fresh1 = clip_pixel(sum);
            i += 2;
        }
    } else {
        i = start_offset;
        while i < l1 {
            let mut sum_0: i32 = 1 << FILTER_BITS - 1;
            j = 0;
            while j < filter_len_half {
                sum_0 += (*input.offset((if i - j > 0 { i - j } else { 0 }) as isize) as i32
                    + *input.offset((i + 1 + j) as isize) as i32)
                    * *filter.offset(j as isize) as i32;
                j += 1;
            }
            sum_0 >>= FILTER_BITS;
            let fresh2 = optr;
            optr = optr.offset(1);
            *fresh2 = clip_pixel(sum_0);
            i += 2;
        }
        while i < l2 {
            let mut sum_1: i32 = 1 << FILTER_BITS - 1;
            j = 0;
            while j < filter_len_half {
                sum_1 += (*input.offset((i - j) as isize) as i32
                    + *input.offset((i + 1 + j) as isize) as i32)
                    * *filter.offset(j as isize) as i32;
                j += 1;
            }
            sum_1 >>= FILTER_BITS;
            let fresh3 = optr;
            optr = optr.offset(1);
            *fresh3 = clip_pixel(sum_1);
            i += 2;
        }
        while i < length {
            let mut sum_2: i32 = 1 << FILTER_BITS - 1;
            j = 0;
            while j < filter_len_half {
                sum_2 += (*input.offset((i - j) as isize) as i32
                    + *input.offset(
                        (if i + 1 + j < length - 1 {
                            i + 1 + j
                        } else {
                            length - 1
                        }) as isize,
                    ) as i32)
                    * *filter.offset(j as isize) as i32;
                j += 1;
            }
            sum_2 >>= FILTER_BITS;
            let fresh4 = optr;
            optr = optr.offset(1);
            *fresh4 = clip_pixel(sum_2);
            i += 2;
        }
    };
}
unsafe extern "C-unwind" fn down2_symodd(input: *const u8, length: i32, output: *mut u8) {
    let filter: *const i16 = core::ptr::addr_of!(av1_down2_symodd_half_filter).cast::<i16>();
    let filter_len_half: i32 =
        (::core::mem::size_of::<[i16; 4]>() as usize).wrapping_div(2 as usize) as i32;
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let mut optr: *mut u8 = output;
    let mut l1: i32 = filter_len_half - 1;
    let mut l2: i32 = length - filter_len_half + 1;
    l1 += l1 & 1;
    l2 += l2 & 1;
    if l1 > l2 {
        i = 0;
        while i < length {
            let mut sum: i32 = (1 << FILTER_BITS - 1)
                + *input.offset(i as isize) as i32 * *filter.offset(0) as i32;
            j = 1;
            while j < filter_len_half {
                sum += (*input.offset((if i - j < 0 { 0 } else { i - j }) as isize) as i32
                    + *input.offset((if i + j >= length { length - 1 } else { i + j }) as isize)
                        as i32)
                    * *filter.offset(j as isize) as i32;
                j += 1;
            }
            sum >>= FILTER_BITS;
            let fresh11 = optr;
            optr = optr.offset(1);
            *fresh11 = clip_pixel(sum);
            i += 2;
        }
    } else {
        i = 0;
        while i < l1 {
            let mut sum_0: i32 = (1 << FILTER_BITS - 1)
                + *input.offset(i as isize) as i32 * *filter.offset(0) as i32;
            j = 1;
            while j < filter_len_half {
                sum_0 += (*input.offset((if i - j < 0 { 0 } else { i - j }) as isize) as i32
                    + *input.offset((i + j) as isize) as i32)
                    * *filter.offset(j as isize) as i32;
                j += 1;
            }
            sum_0 >>= FILTER_BITS;
            let fresh12 = optr;
            optr = optr.offset(1);
            *fresh12 = clip_pixel(sum_0);
            i += 2;
        }
        while i < l2 {
            let mut sum_1: i32 = (1 << FILTER_BITS - 1)
                + *input.offset(i as isize) as i32 * *filter.offset(0) as i32;
            j = 1;
            while j < filter_len_half {
                sum_1 += (*input.offset((i - j) as isize) as i32
                    + *input.offset((i + j) as isize) as i32)
                    * *filter.offset(j as isize) as i32;
                j += 1;
            }
            sum_1 >>= FILTER_BITS;
            let fresh13 = optr;
            optr = optr.offset(1);
            *fresh13 = clip_pixel(sum_1);
            i += 2;
        }
        while i < length {
            let mut sum_2: i32 = (1 << FILTER_BITS - 1)
                + *input.offset(i as isize) as i32 * *filter.offset(0) as i32;
            j = 1;
            while j < filter_len_half {
                sum_2 += (*input.offset((i - j) as isize) as i32
                    + *input.offset((if i + j >= length { length - 1 } else { i + j }) as isize)
                        as i32)
                    * *filter.offset(j as isize) as i32;
                j += 1;
            }
            sum_2 >>= FILTER_BITS;
            let fresh14 = optr;
            optr = optr.offset(1);
            *fresh14 = clip_pixel(sum_2);
            i += 2;
        }
    };
}
extern "C-unwind" fn get_down2_length(mut length: i32, steps: i32) -> i32 {
    let mut s: i32 = 0;
    while s < steps {
        length = length + 1 >> 1;
        s += 1;
    }
    return length;
}
extern "C-unwind" fn get_down2_steps(mut in_length: i32, out_length: i32) -> i32 {
    let mut steps: i32 = 0;
    let mut proj_in_length: i32 = 0;
    loop {
        proj_in_length = get_down2_length(in_length, 1);
        if !(proj_in_length >= out_length) {
            break;
        }
        steps += 1;
        in_length = proj_in_length;
        if in_length == 1 {
            break;
        }
    }
    return steps;
}
unsafe extern "C-unwind" fn resize_multistep(
    input: *const u8,
    length: i32,
    output: *mut u8,
    olength: i32,
    otmp: *mut u8,
) {
    if length == olength {
        memcpy(
            output as *mut core::ffi::c_void,
            input as *const core::ffi::c_void,
            (::core::mem::size_of::<u8>() as usize).wrapping_mul(length as usize),
        );
        return;
    }
    let steps: i32 = get_down2_steps(length, olength) as i32;
    if steps > 0 {
        let mut out: *mut u8 = 0 as *mut u8;
        let mut filteredlength: i32 = length;
        if cfg!(debug_assertions) as i32 != 0 && otmp.is_null() {
            crate::platform::ferrisma_assert_fail(
                b"otmp != NULL\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/resize.c\0" as *const u8 as *const core::ffi::c_char,
                482 as u32,
                (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                    *b"resize_multistep\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let otmp2: *mut u8 = otmp.offset(get_down2_length(length, 1) as isize);
        let mut s: i32 = 0;
        while s < steps {
            let proj_filteredlength: i32 = get_down2_length(filteredlength, 1) as i32;
            let in_0: *const u8 = if s == 0 { input } else { out as *const u8 };
            if s == steps - 1 && proj_filteredlength == olength {
                out = output;
            } else {
                out = if s & 1 != 0 { otmp2 } else { otmp };
            }
            if filteredlength & 1 != 0 {
                down2_symodd(in_0, filteredlength, out);
            } else {
                down2_symeven(in_0, filteredlength, out, 0);
            }
            filteredlength = proj_filteredlength;
            s += 1;
        }
        if filteredlength != olength {
            interpolate(out, filteredlength, output, olength);
        }
    } else {
        interpolate(input, length, output, olength);
    };
}
unsafe extern "C-unwind" fn fill_col_to_arr(img: *mut u8, stride: i32, len: i32, arr: *mut u8) {
    let mut i: i32 = 0;
    let mut iptr: *mut u8 = img;
    let mut aptr: *mut u8 = arr;
    i = 0;
    while i < len {
        let fresh6 = aptr;
        aptr = aptr.offset(1);
        *fresh6 = *iptr;
        i += 1;
        iptr = iptr.offset(stride as isize);
    }
}
unsafe extern "C-unwind" fn fill_arr_to_col(img: *mut u8, stride: i32, len: i32, arr: *mut u8) {
    let mut i: i32 = 0;
    let mut iptr: *mut u8 = img;
    let mut aptr: *mut u8 = arr;
    i = 0;
    while i < len {
        let fresh5 = aptr;
        aptr = aptr.offset(1);
        *iptr = *fresh5;
        i += 1;
        iptr = iptr.offset(stride as isize);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_resize_vert_dir_c")]
pub unsafe extern "C-unwind" fn av1_resize_vert_dir_c(
    intbuf: *mut u8,
    output: *mut u8,
    out_stride: i32,
    height: i32,
    height2: i32,
    width2: i32,
    start_col: i32,
) -> bool {
    let mut mem_status: bool = 1 != 0;
    let arrbuf: *mut u8 =
        aom_malloc((::core::mem::size_of::<u8>() as usize).wrapping_mul(height as usize))
            as *mut u8;
    let arrbuf2: *mut u8 =
        aom_malloc((::core::mem::size_of::<u8>() as usize).wrapping_mul(height2 as usize))
            as *mut u8;
    if arrbuf.is_null() || arrbuf2.is_null() {
        mem_status = 0 != 0;
    } else {
        let mut i: i32 = start_col;
        while i < width2 {
            fill_col_to_arr(intbuf.offset(i as isize), width2, height, arrbuf);
            down2_symeven(arrbuf, height, arrbuf2, 0);
            fill_arr_to_col(output.offset(i as isize), out_stride, height2, arrbuf2);
            i += 1;
        }
    }
    aom_free(arrbuf as *mut core::ffi::c_void);
    aom_free(arrbuf2 as *mut core::ffi::c_void);
    return mem_status;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_resize_horz_dir_c")]
pub unsafe extern "C-unwind" fn av1_resize_horz_dir_c(
    input: *const u8,
    in_stride: i32,
    intbuf: *mut u8,
    height: i32,
    filtered_length: i32,
    width2: i32,
) {
    let mut i: i32 = 0;
    while i < height {
        down2_symeven(
            input.offset((in_stride * i) as isize),
            filtered_length,
            intbuf.offset((width2 * i) as isize),
            0,
        );
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_resize_plane_to_half"
)]
pub unsafe extern "C-unwind" fn av1_resize_plane_to_half(
    input: *const u8,
    height: i32,
    width: i32,
    in_stride: i32,
    output: *mut u8,
    height2: i32,
    width2: i32,
    out_stride: i32,
) -> bool {
    let intbuf: *mut u8 = aom_malloc(
        (::core::mem::size_of::<u8>() as usize)
            .wrapping_mul(width2 as usize)
            .wrapping_mul(height as usize),
    ) as *mut u8;
    if intbuf.is_null() {
        return 0 != 0;
    }
    av1_resize_horz_dir_c(input, in_stride, intbuf, height, width, width2);
    let mem_status: bool =
        av1_resize_vert_dir_c(intbuf, output, out_stride, height, height2, width2, 0);
    aom_free(intbuf as *mut core::ffi::c_void);
    return mem_status;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_should_resize_by_half")]
pub extern "C-unwind" fn should_resize_by_half(
    height: i32,
    width: i32,
    height2: i32,
    width2: i32,
) -> bool {
    let is_width_by_2: bool = get_down2_length(width, 1) == width2;
    let is_height_by_2: bool = get_down2_length(height, 1) == height2;
    return is_width_by_2 as i32 != 0 && is_height_by_2 as i32 != 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_resize_plane")]
pub unsafe extern "C-unwind" fn av1_resize_plane(
    input: *const u8,
    height: i32,
    width: i32,
    in_stride: i32,
    output: *mut u8,
    height2: i32,
    width2: i32,
    out_stride: i32,
) -> bool {
    let mut i: i32 = 0;
    let mut mem_status: bool = 1 != 0;
    let intbuf: *mut u8 = aom_malloc(
        (::core::mem::size_of::<u8>() as usize)
            .wrapping_mul(width2 as usize)
            .wrapping_mul(height as usize),
    ) as *mut u8;
    let tmpbuf: *mut u8 = aom_malloc(
        (::core::mem::size_of::<u8>() as usize)
            .wrapping_mul((if width > height { width } else { height }) as usize),
    ) as *mut u8;
    let arrbuf: *mut u8 =
        aom_malloc((::core::mem::size_of::<u8>() as usize).wrapping_mul(height as usize))
            as *mut u8;
    let arrbuf2: *mut u8 =
        aom_malloc((::core::mem::size_of::<u8>() as usize).wrapping_mul(height2 as usize))
            as *mut u8;
    if intbuf.is_null() || tmpbuf.is_null() || arrbuf.is_null() || arrbuf2.is_null() {
        mem_status = 0 != 0;
    } else {
        if cfg!(debug_assertions) as i32 != 0 && !(width > 0) {
            crate::platform::ferrisma_assert_fail(
                b"width > 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/resize.c\0" as *const u8 as *const core::ffi::c_char,
                592 as u32,
                (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                    *b"av1_resize_plane\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0 && !(height > 0) {
            crate::platform::ferrisma_assert_fail(
                b"height > 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/resize.c\0" as *const u8 as *const core::ffi::c_char,
                593 as u32,
                (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                    *b"av1_resize_plane\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0 && !(width2 > 0) {
            crate::platform::ferrisma_assert_fail(
                b"width2 > 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/resize.c\0" as *const u8 as *const core::ffi::c_char,
                594 as u32,
                (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                    *b"av1_resize_plane\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0 && !(height2 > 0) {
            crate::platform::ferrisma_assert_fail(
                b"height2 > 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/resize.c\0" as *const u8 as *const core::ffi::c_char,
                595 as u32,
                (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                    *b"av1_resize_plane\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        i = 0;
        while i < height {
            resize_multistep(
                input.offset((in_stride * i) as isize),
                width,
                intbuf.offset((width2 * i) as isize),
                width2,
                tmpbuf,
            );
            i += 1;
        }
        i = 0;
        while i < width2 {
            fill_col_to_arr(intbuf.offset(i as isize), width2, height, arrbuf);
            resize_multistep(arrbuf, height, arrbuf2, height2, tmpbuf);
            fill_arr_to_col(output.offset(i as isize), out_stride, height2, arrbuf2);
            i += 1;
        }
    }
    aom_free(intbuf as *mut core::ffi::c_void);
    aom_free(tmpbuf as *mut core::ffi::c_void);
    aom_free(arrbuf as *mut core::ffi::c_void);
    aom_free(arrbuf2 as *mut core::ffi::c_void);
    return mem_status;
}
unsafe extern "C-unwind" fn upscale_normative_rect(
    input: *const u8,
    height: i32,
    width: i32,
    in_stride: i32,
    output: *mut u8,
    height2: i32,
    width2: i32,
    out_stride: i32,
    x_step_qn: i32,
    x0_qn: i32,
    pad_left: i32,
    pad_right: i32,
) -> bool {
    if cfg!(debug_assertions) as i32 != 0 && !(width > 0) {
        crate::platform::ferrisma_assert_fail(
            b"width > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/resize.c\0" as *const u8 as *const core::ffi::c_char,
            618 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"upscale_normative_rect\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(height > 0) {
        crate::platform::ferrisma_assert_fail(
            b"height > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/resize.c\0" as *const u8 as *const core::ffi::c_char,
            619 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"upscale_normative_rect\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(width2 > 0) {
        crate::platform::ferrisma_assert_fail(
            b"width2 > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/resize.c\0" as *const u8 as *const core::ffi::c_char,
            620 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"upscale_normative_rect\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(height2 > 0) {
        crate::platform::ferrisma_assert_fail(
            b"height2 > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/resize.c\0" as *const u8 as *const core::ffi::c_char,
            621 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"upscale_normative_rect\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(height2 == height) {
        crate::platform::ferrisma_assert_fail(
            b"height2 == height\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/resize.c\0" as *const u8 as *const core::ffi::c_char,
            622 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"upscale_normative_rect\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let border_cols: i32 = UPSCALE_NORMATIVE_TAPS / 2 + 1;
    let mut tmp_left: *mut u8 = 0 as *mut u8;
    let mut tmp_right: *mut u8 = 0 as *mut u8;
    let in_tl: *mut u8 = input.offset(-(border_cols as isize)) as *mut u8;
    let in_tr: *mut u8 = input.offset(width as isize) as *mut u8;
    if pad_left != 0 {
        tmp_left = aom_malloc(
            (::core::mem::size_of::<u8>() as usize)
                .wrapping_mul(border_cols as usize)
                .wrapping_mul(height as usize),
        ) as *mut u8;
        if tmp_left.is_null() {
            return 0 != 0;
        }
        let mut i: i32 = 0;
        while i < height {
            memcpy(
                tmp_left.offset((i * border_cols) as isize) as *mut core::ffi::c_void,
                in_tl.offset((i * in_stride) as isize) as *const core::ffi::c_void,
                border_cols as usize,
            );
            memset(
                in_tl.offset((i * in_stride) as isize) as *mut core::ffi::c_void,
                *input.offset((i * in_stride) as isize) as i32,
                border_cols as usize,
            );
            i += 1;
        }
    }
    if pad_right != 0 {
        tmp_right = aom_malloc(
            (::core::mem::size_of::<u8>() as usize)
                .wrapping_mul(border_cols as usize)
                .wrapping_mul(height as usize),
        ) as *mut u8;
        if tmp_right.is_null() {
            aom_free(tmp_left as *mut core::ffi::c_void);
            return 0 != 0;
        }
        let mut i_0: i32 = 0;
        while i_0 < height {
            memcpy(
                tmp_right.offset((i_0 * border_cols) as isize) as *mut core::ffi::c_void,
                in_tr.offset((i_0 * in_stride) as isize) as *const core::ffi::c_void,
                border_cols as usize,
            );
            memset(
                in_tr.offset((i_0 * in_stride) as isize) as *mut core::ffi::c_void,
                *input.offset((i_0 * in_stride + width - 1) as isize) as i32,
                border_cols as usize,
            );
            i_0 += 1;
        }
    }
    av1_convolve_horiz_rs_c(
        input.offset(-(1 as isize)),
        in_stride,
        output,
        out_stride,
        width2,
        height2,
        &*(*av1_resize_filter_normative.as_ptr().offset(0))
            .as_ptr()
            .offset(0),
        x0_qn,
        x_step_qn,
    );
    if pad_left != 0 {
        let mut i_1: i32 = 0;
        while i_1 < height {
            memcpy(
                in_tl.offset((i_1 * in_stride) as isize) as *mut core::ffi::c_void,
                tmp_left.offset((i_1 * border_cols) as isize) as *const core::ffi::c_void,
                border_cols as usize,
            );
            i_1 += 1;
        }
        aom_free(tmp_left as *mut core::ffi::c_void);
    }
    if pad_right != 0 {
        let mut i_2: i32 = 0;
        while i_2 < height {
            memcpy(
                in_tr.offset((i_2 * in_stride) as isize) as *mut core::ffi::c_void,
                tmp_right.offset((i_2 * border_cols) as isize) as *const core::ffi::c_void,
                border_cols as usize,
            );
            i_2 += 1;
        }
        aom_free(tmp_right as *mut core::ffi::c_void);
    }
    return 1 != 0;
}
unsafe extern "C-unwind" fn highbd_interpolate_core(
    input: *const u16,
    in_length: i32,
    output: *mut u16,
    out_length: i32,
    bd: i32,
    interp_filters: *const i16,
    interp_taps: i32,
) {
    let delta: i32 = ((in_length as u32) << RS_SCALE_SUBPEL_BITS)
        .wrapping_add((out_length / 2) as u32)
        .wrapping_div(out_length as u32) as i32;
    let offset: i32 = if in_length > out_length {
        ((((in_length - out_length) as i32) << RS_SCALE_SUBPEL_BITS - 1) + out_length as i32 / 2)
            / out_length as i32
    } else {
        -((((out_length - in_length) as i32) << RS_SCALE_SUBPEL_BITS - 1) + out_length as i32 / 2)
            / out_length as i32
    };
    let mut optr: *mut u16 = output;
    let mut x: i32 = 0;
    let mut x1: i32 = 0;
    let mut x2: i32 = 0;
    let mut sum: i32 = 0;
    let mut k: i32 = 0;
    let mut int_pel: i32 = 0;
    let mut sub_pel: i32 = 0;
    let mut y: i32 = 0;
    x = 0;
    y = offset + RS_SCALE_EXTRA_OFF as i32;
    while y >> RS_SCALE_SUBPEL_BITS < interp_taps as i32 / 2 - 1 {
        x += 1;
        y += delta;
    }
    x1 = x;
    x = out_length - 1;
    y = delta * x as i32 + offset + RS_SCALE_EXTRA_OFF as i32;
    while (y >> RS_SCALE_SUBPEL_BITS) + (interp_taps / 2) as i32 >= in_length as i32 {
        x -= 1;
        y -= delta;
    }
    x2 = x;
    if x1 > x2 {
        x = 0;
        y = offset + RS_SCALE_EXTRA_OFF as i32;
        while x < out_length {
            int_pel = (y >> RS_SCALE_SUBPEL_BITS) as i32;
            sub_pel = (y >> RS_SCALE_EXTRA_BITS & RS_SUBPEL_MASK as i32) as i32;
            let filter: *const i16 =
                &*interp_filters.offset((sub_pel * interp_taps) as isize) as *const i16;
            sum = 0;
            k = 0;
            while k < interp_taps {
                let pk: i32 = int_pel - interp_taps / 2 + 1 + k;
                sum += *filter.offset(k as isize) as i32
                    * *input.offset(clamp(pk, 0, in_length - 1) as isize) as i32;
                k += 1;
            }
            let fresh16 = optr;
            optr = optr.offset(1);
            *fresh16 = clip_pixel_highbd(sum + (1 << 7 >> 1) >> 7, bd);
            x += 1;
            y += delta;
        }
    } else {
        x = 0;
        y = offset + RS_SCALE_EXTRA_OFF as i32;
        while x < x1 {
            int_pel = (y >> RS_SCALE_SUBPEL_BITS) as i32;
            sub_pel = (y >> RS_SCALE_EXTRA_BITS & RS_SUBPEL_MASK as i32) as i32;
            let filter_0: *const i16 =
                &*interp_filters.offset((sub_pel * interp_taps) as isize) as *const i16;
            sum = 0;
            k = 0;
            while k < interp_taps {
                sum += *filter_0.offset(k as isize) as i32
                    * *input.offset(
                        (if int_pel - interp_taps / 2 + 1 + k > 0 {
                            int_pel - interp_taps / 2 + 1 + k
                        } else {
                            0
                        }) as isize,
                    ) as i32;
                k += 1;
            }
            let fresh17 = optr;
            optr = optr.offset(1);
            *fresh17 = clip_pixel_highbd(sum + (1 << 7 >> 1) >> 7, bd);
            x += 1;
            y += delta;
        }
        while x <= x2 {
            int_pel = (y >> RS_SCALE_SUBPEL_BITS) as i32;
            sub_pel = (y >> RS_SCALE_EXTRA_BITS & RS_SUBPEL_MASK as i32) as i32;
            let filter_1: *const i16 =
                &*interp_filters.offset((sub_pel * interp_taps) as isize) as *const i16;
            sum = 0;
            k = 0;
            while k < interp_taps {
                sum += *filter_1.offset(k as isize) as i32
                    * *input.offset((int_pel - interp_taps / 2 + 1 + k) as isize) as i32;
                k += 1;
            }
            let fresh18 = optr;
            optr = optr.offset(1);
            *fresh18 = clip_pixel_highbd(sum + (1 << 7 >> 1) >> 7, bd);
            x += 1;
            y += delta;
        }
        while x < out_length {
            int_pel = (y >> RS_SCALE_SUBPEL_BITS) as i32;
            sub_pel = (y >> RS_SCALE_EXTRA_BITS & RS_SUBPEL_MASK as i32) as i32;
            let filter_2: *const i16 =
                &*interp_filters.offset((sub_pel * interp_taps) as isize) as *const i16;
            sum = 0;
            k = 0;
            while k < interp_taps {
                sum += *filter_2.offset(k as isize) as i32
                    * *input.offset(
                        (if int_pel - interp_taps / 2 + 1 + k < in_length - 1 {
                            int_pel - interp_taps / 2 + 1 + k
                        } else {
                            in_length - 1
                        }) as isize,
                    ) as i32;
                k += 1;
            }
            let fresh19 = optr;
            optr = optr.offset(1);
            *fresh19 = clip_pixel_highbd(sum + (1 << 7 >> 1) >> 7, bd);
            x += 1;
            y += delta;
        }
    };
}
unsafe extern "C-unwind" fn highbd_interpolate(
    input: *const u16,
    in_length: i32,
    output: *mut u16,
    out_length: i32,
    bd: i32,
) {
    let interp_filters: *const InterpKernel = choose_interp_filter(in_length, out_length);
    highbd_interpolate_core(
        input,
        in_length,
        output,
        out_length,
        bd,
        &*(*interp_filters.offset(0)).as_ptr().offset(0),
        SUBPEL_TAPS,
    );
}
unsafe extern "C-unwind" fn highbd_down2_symeven(
    input: *const u16,
    length: i32,
    output: *mut u16,
    bd: i32,
) {
    static mut filter: *const i16 =
        core::ptr::addr_of!(av1_down2_symeven_half_filter).cast::<i16>();
    let filter_len_half: i32 =
        (::core::mem::size_of::<[i16; 4]>() as usize).wrapping_div(2 as usize) as i32;
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let mut optr: *mut u16 = output;
    let mut l1: i32 = filter_len_half;
    let mut l2: i32 = length - filter_len_half;
    l1 += l1 & 1;
    l2 += l2 & 1;
    if l1 > l2 {
        i = 0;
        while i < length {
            let mut sum: i32 = 1 << FILTER_BITS - 1;
            j = 0;
            while j < filter_len_half {
                sum += (*input.offset((if 0 > i - j { 0 } else { i - j }) as isize) as i32
                    + *input.offset(
                        (if i + 1 + j < length - 1 {
                            i + 1 + j
                        } else {
                            length - 1
                        }) as isize,
                    ) as i32)
                    * *filter.offset(j as isize) as i32;
                j += 1;
            }
            sum >>= FILTER_BITS;
            let fresh20 = optr;
            optr = optr.offset(1);
            *fresh20 = clip_pixel_highbd(sum, bd);
            i += 2;
        }
    } else {
        i = 0;
        while i < l1 {
            let mut sum_0: i32 = 1 << FILTER_BITS - 1;
            j = 0;
            while j < filter_len_half {
                sum_0 += (*input.offset((if 0 > i - j { 0 } else { i - j }) as isize) as i32
                    + *input.offset((i + 1 + j) as isize) as i32)
                    * *filter.offset(j as isize) as i32;
                j += 1;
            }
            sum_0 >>= FILTER_BITS;
            let fresh21 = optr;
            optr = optr.offset(1);
            *fresh21 = clip_pixel_highbd(sum_0, bd);
            i += 2;
        }
        while i < l2 {
            let mut sum_1: i32 = 1 << FILTER_BITS - 1;
            j = 0;
            while j < filter_len_half {
                sum_1 += (*input.offset((i - j) as isize) as i32
                    + *input.offset((i + 1 + j) as isize) as i32)
                    * *filter.offset(j as isize) as i32;
                j += 1;
            }
            sum_1 >>= FILTER_BITS;
            let fresh22 = optr;
            optr = optr.offset(1);
            *fresh22 = clip_pixel_highbd(sum_1, bd);
            i += 2;
        }
        while i < length {
            let mut sum_2: i32 = 1 << FILTER_BITS - 1;
            j = 0;
            while j < filter_len_half {
                sum_2 += (*input.offset((i - j) as isize) as i32
                    + *input.offset(
                        (if i + 1 + j < length - 1 {
                            i + 1 + j
                        } else {
                            length - 1
                        }) as isize,
                    ) as i32)
                    * *filter.offset(j as isize) as i32;
                j += 1;
            }
            sum_2 >>= FILTER_BITS;
            let fresh23 = optr;
            optr = optr.offset(1);
            *fresh23 = clip_pixel_highbd(sum_2, bd);
            i += 2;
        }
    };
}
unsafe extern "C-unwind" fn highbd_down2_symodd(
    input: *const u16,
    length: i32,
    output: *mut u16,
    bd: i32,
) {
    static mut filter: *const i16 = core::ptr::addr_of!(av1_down2_symodd_half_filter).cast::<i16>();
    let filter_len_half: i32 =
        (::core::mem::size_of::<[i16; 4]>() as usize).wrapping_div(2 as usize) as i32;
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let mut optr: *mut u16 = output;
    let mut l1: i32 = filter_len_half - 1;
    let mut l2: i32 = length - filter_len_half + 1;
    l1 += l1 & 1;
    l2 += l2 & 1;
    if l1 > l2 {
        i = 0;
        while i < length {
            let mut sum: i32 = (1 << FILTER_BITS - 1)
                + *input.offset(i as isize) as i32 * *filter.offset(0) as i32;
            j = 1;
            while j < filter_len_half {
                sum += (*input.offset((if i - j > 0 { i - j } else { 0 }) as isize) as i32
                    + *input.offset(
                        (if i + j < length - 1 {
                            i + j
                        } else {
                            length - 1
                        }) as isize,
                    ) as i32)
                    * *filter.offset(j as isize) as i32;
                j += 1;
            }
            sum >>= FILTER_BITS;
            let fresh24 = optr;
            optr = optr.offset(1);
            *fresh24 = clip_pixel_highbd(sum, bd);
            i += 2;
        }
    } else {
        i = 0;
        while i < l1 {
            let mut sum_0: i32 = (1 << FILTER_BITS - 1)
                + *input.offset(i as isize) as i32 * *filter.offset(0) as i32;
            j = 1;
            while j < filter_len_half {
                sum_0 += (*input.offset((if i - j > 0 { i - j } else { 0 }) as isize) as i32
                    + *input.offset((i + j) as isize) as i32)
                    * *filter.offset(j as isize) as i32;
                j += 1;
            }
            sum_0 >>= FILTER_BITS;
            let fresh25 = optr;
            optr = optr.offset(1);
            *fresh25 = clip_pixel_highbd(sum_0, bd);
            i += 2;
        }
        while i < l2 {
            let mut sum_1: i32 = (1 << FILTER_BITS - 1)
                + *input.offset(i as isize) as i32 * *filter.offset(0) as i32;
            j = 1;
            while j < filter_len_half {
                sum_1 += (*input.offset((i - j) as isize) as i32
                    + *input.offset((i + j) as isize) as i32)
                    * *filter.offset(j as isize) as i32;
                j += 1;
            }
            sum_1 >>= FILTER_BITS;
            let fresh26 = optr;
            optr = optr.offset(1);
            *fresh26 = clip_pixel_highbd(sum_1, bd);
            i += 2;
        }
        while i < length {
            let mut sum_2: i32 = (1 << FILTER_BITS - 1)
                + *input.offset(i as isize) as i32 * *filter.offset(0) as i32;
            j = 1;
            while j < filter_len_half {
                sum_2 += (*input.offset((i - j) as isize) as i32
                    + *input.offset(
                        (if i + j < length - 1 {
                            i + j
                        } else {
                            length - 1
                        }) as isize,
                    ) as i32)
                    * *filter.offset(j as isize) as i32;
                j += 1;
            }
            sum_2 >>= FILTER_BITS;
            let fresh27 = optr;
            optr = optr.offset(1);
            *fresh27 = clip_pixel_highbd(sum_2, bd);
            i += 2;
        }
    };
}
unsafe extern "C-unwind" fn highbd_resize_multistep(
    input: *const u16,
    length: i32,
    output: *mut u16,
    olength: i32,
    otmp: *mut u16,
    bd: i32,
) {
    if length == olength {
        memcpy(
            output as *mut core::ffi::c_void,
            input as *const core::ffi::c_void,
            (::core::mem::size_of::<u16>() as usize).wrapping_mul(length as usize),
        );
        return;
    }
    let steps: i32 = get_down2_steps(length, olength) as i32;
    if steps > 0 {
        let mut out: *mut u16 = 0 as *mut u16;
        let mut filteredlength: i32 = length;
        if cfg!(debug_assertions) as i32 != 0 && otmp.is_null() {
            crate::platform::ferrisma_assert_fail(
                b"otmp != NULL\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/resize.c\0" as *const u8 as *const core::ffi::c_char,
                892 as u32,
                (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                    *b"highbd_resize_multistep\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let otmp2: *mut u16 = otmp.offset(get_down2_length(length, 1) as isize);
        let mut s: i32 = 0;
        while s < steps {
            let proj_filteredlength: i32 = get_down2_length(filteredlength, 1) as i32;
            let in_0: *const u16 = if s == 0 { input } else { out as *const u16 };
            if s == steps - 1 && proj_filteredlength == olength {
                out = output;
            } else {
                out = if s & 1 != 0 { otmp2 } else { otmp };
            }
            if filteredlength & 1 != 0 {
                highbd_down2_symodd(in_0, filteredlength, out, bd);
            } else {
                highbd_down2_symeven(in_0, filteredlength, out, bd);
            }
            filteredlength = proj_filteredlength;
            s += 1;
        }
        if filteredlength != olength {
            highbd_interpolate(out, filteredlength, output, olength, bd);
        }
    } else {
        highbd_interpolate(input, length, output, olength, bd);
    };
}
unsafe extern "C-unwind" fn highbd_fill_col_to_arr(
    img: *mut u16,
    stride: i32,
    len: i32,
    arr: *mut u16,
) {
    let mut i: i32 = 0;
    let mut iptr: *mut u16 = img;
    let mut aptr: *mut u16 = arr;
    i = 0;
    while i < len {
        let fresh28 = aptr;
        aptr = aptr.offset(1);
        *fresh28 = *iptr;
        i += 1;
        iptr = iptr.offset(stride as isize);
    }
}
unsafe extern "C-unwind" fn highbd_fill_arr_to_col(
    img: *mut u16,
    stride: i32,
    len: i32,
    arr: *mut u16,
) {
    let mut i: i32 = 0;
    let mut iptr: *mut u16 = img;
    let mut aptr: *mut u16 = arr;
    i = 0;
    while i < len {
        let fresh15 = aptr;
        aptr = aptr.offset(1);
        *iptr = *fresh15;
        i += 1;
        iptr = iptr.offset(stride as isize);
    }
}
unsafe extern "C-unwind" fn highbd_resize_plane(
    input: *const u8,
    height: i32,
    width: i32,
    in_stride: i32,
    output: *mut u8,
    height2: i32,
    width2: i32,
    out_stride: i32,
    bd: i32,
) {
    let mut i: i32 = 0;
    let intbuf: *mut u16 = aom_malloc(
        (::core::mem::size_of::<u16>() as usize)
            .wrapping_mul(width2 as usize)
            .wrapping_mul(height as usize),
    ) as *mut u16;
    let tmpbuf: *mut u16 = aom_malloc(
        (::core::mem::size_of::<u16>() as usize)
            .wrapping_mul((if width > height { width } else { height }) as usize),
    ) as *mut u16;
    let arrbuf: *mut u16 =
        aom_malloc((::core::mem::size_of::<u16>() as usize).wrapping_mul(height as usize))
            as *mut u16;
    let arrbuf2: *mut u16 =
        aom_malloc((::core::mem::size_of::<u16>() as usize).wrapping_mul(height2 as usize))
            as *mut u16;
    if !(intbuf.is_null() || tmpbuf.is_null() || arrbuf.is_null() || arrbuf2.is_null()) {
        i = 0;
        while i < height {
            highbd_resize_multistep(
                ((input.offset((in_stride * i) as isize) as usize) << 1) as *mut u16,
                width,
                intbuf.offset((width2 * i) as isize),
                width2,
                tmpbuf,
                bd,
            );
            i += 1;
        }
        i = 0;
        while i < width2 {
            highbd_fill_col_to_arr(intbuf.offset(i as isize), width2, height, arrbuf);
            highbd_resize_multistep(arrbuf, height, arrbuf2, height2, tmpbuf, bd);
            highbd_fill_arr_to_col(
                ((output.offset(i as isize) as usize) << 1) as *mut u16,
                out_stride,
                height2,
                arrbuf2,
            );
            i += 1;
        }
    }
    aom_free(intbuf as *mut core::ffi::c_void);
    aom_free(tmpbuf as *mut core::ffi::c_void);
    aom_free(arrbuf as *mut core::ffi::c_void);
    aom_free(arrbuf2 as *mut core::ffi::c_void);
}
unsafe extern "C-unwind" fn highbd_upscale_normative_rect(
    input: *const u8,
    height: i32,
    width: i32,
    in_stride: i32,
    output: *mut u8,
    height2: i32,
    width2: i32,
    out_stride: i32,
    x_step_qn: i32,
    x0_qn: i32,
    pad_left: i32,
    pad_right: i32,
    bd: i32,
) -> bool {
    if cfg!(debug_assertions) as i32 != 0 && !(width > 0) {
        crate::platform::ferrisma_assert_fail(
            b"width > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/resize.c\0" as *const u8 as *const core::ffi::c_char,
            970 as u32,
            (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                *b"highbd_upscale_normative_rect\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(height > 0) {
        crate::platform::ferrisma_assert_fail(
            b"height > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/resize.c\0" as *const u8 as *const core::ffi::c_char,
            971 as u32,
            (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                *b"highbd_upscale_normative_rect\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(width2 > 0) {
        crate::platform::ferrisma_assert_fail(
            b"width2 > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/resize.c\0" as *const u8 as *const core::ffi::c_char,
            972 as u32,
            (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                *b"highbd_upscale_normative_rect\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(height2 > 0) {
        crate::platform::ferrisma_assert_fail(
            b"height2 > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/resize.c\0" as *const u8 as *const core::ffi::c_char,
            973 as u32,
            (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                *b"highbd_upscale_normative_rect\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(height2 == height) {
        crate::platform::ferrisma_assert_fail(
            b"height2 == height\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/resize.c\0" as *const u8 as *const core::ffi::c_char,
            974 as u32,
            (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                *b"highbd_upscale_normative_rect\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let border_cols: i32 = UPSCALE_NORMATIVE_TAPS / 2 + 1;
    let border_size: i32 =
        (border_cols as usize).wrapping_mul(::core::mem::size_of::<u16>() as usize) as i32;
    let mut tmp_left: *mut u16 = 0 as *mut u16;
    let mut tmp_right: *mut u16 = 0 as *mut u16;
    let input16: *mut u16 = ((input as usize) << 1) as *mut u16;
    let in_tl: *mut u16 = input16.offset(-(border_cols as isize));
    let in_tr: *mut u16 = input16.offset(width as isize);
    if pad_left != 0 {
        tmp_left = aom_malloc(
            (::core::mem::size_of::<u16>() as usize)
                .wrapping_mul(border_cols as usize)
                .wrapping_mul(height as usize),
        ) as *mut u16;
        if tmp_left.is_null() {
            return 0 != 0;
        }
        let mut i: i32 = 0;
        while i < height {
            memcpy(
                tmp_left.offset((i * border_cols) as isize) as *mut core::ffi::c_void,
                in_tl.offset((i * in_stride) as isize) as *const core::ffi::c_void,
                border_size as usize,
            );
            aom_memset16(
                in_tl.offset((i * in_stride) as isize) as *mut core::ffi::c_void,
                *input16.offset((i * in_stride) as isize) as i32,
                border_cols as usize,
            );
            i += 1;
        }
    }
    if pad_right != 0 {
        tmp_right = aom_malloc(
            (::core::mem::size_of::<u16>() as usize)
                .wrapping_mul(border_cols as usize)
                .wrapping_mul(height as usize),
        ) as *mut u16;
        if tmp_right.is_null() {
            aom_free(tmp_left as *mut core::ffi::c_void);
            return 0 != 0;
        }
        let mut i_0: i32 = 0;
        while i_0 < height {
            memcpy(
                tmp_right.offset((i_0 * border_cols) as isize) as *mut core::ffi::c_void,
                in_tr.offset((i_0 * in_stride) as isize) as *const core::ffi::c_void,
                border_size as usize,
            );
            aom_memset16(
                in_tr.offset((i_0 * in_stride) as isize) as *mut core::ffi::c_void,
                *input16.offset((i_0 * in_stride + width - 1) as isize) as i32,
                border_cols as usize,
            );
            i_0 += 1;
        }
    }
    av1_highbd_convolve_horiz_rs_c(
        ((input.offset(-(1 as isize)) as usize) << 1) as *mut u16,
        in_stride,
        ((output as usize) << 1) as *mut u16,
        out_stride,
        width2,
        height2,
        &*(*av1_resize_filter_normative.as_ptr().offset(0))
            .as_ptr()
            .offset(0),
        x0_qn,
        x_step_qn,
        bd,
    );
    if pad_left != 0 {
        let mut i_1: i32 = 0;
        while i_1 < height {
            memcpy(
                in_tl.offset((i_1 * in_stride) as isize) as *mut core::ffi::c_void,
                tmp_left.offset((i_1 * border_cols) as isize) as *const core::ffi::c_void,
                border_size as usize,
            );
            i_1 += 1;
        }
        aom_free(tmp_left as *mut core::ffi::c_void);
    }
    if pad_right != 0 {
        let mut i_2: i32 = 0;
        while i_2 < height {
            memcpy(
                in_tr.offset((i_2 * in_stride) as isize) as *mut core::ffi::c_void,
                tmp_right.offset((i_2 * border_cols) as isize) as *const core::ffi::c_void,
                border_size as usize,
            );
            i_2 += 1;
        }
        aom_free(tmp_right as *mut core::ffi::c_void);
    }
    return 1 != 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_resize_and_extend_frame_c"
)]
pub unsafe extern "C-unwind" fn av1_resize_and_extend_frame_c(
    src: *const YV12_BUFFER_CONFIG,
    dst: *mut YV12_BUFFER_CONFIG,
    filter: InterpFilter,
    phase_scaler: i32,
    num_planes: i32,
) {
    if cfg!(debug_assertions) as i32 != 0
        && !(filter as i32 == BILINEAR as i32
            || filter as i32 == EIGHTTAP_SMOOTH as i32
            || filter as i32 == EIGHTTAP_REGULAR as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"filter == BILINEAR || filter == EIGHTTAP_SMOOTH || filter == EIGHTTAP_REGULAR\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/resize.c\0" as *const u8 as *const core::ffi::c_char,
            1040 as u32,
            (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                *b"av1_resize_and_extend_frame_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let kernel: *const InterpKernel =
        av1_interp_filter_params_list[filter as usize].filter_ptr as *const InterpKernel;
    let mut i: i32 = 0;
    while i < (if num_planes < 3 { num_planes } else { 3 }) {
        let is_uv: i32 = (i > 0) as i32;
        let src_w: i32 = (*src).c2rust_unnamed_1.crop_widths[is_uv as usize];
        let src_h: i32 = (*src).c2rust_unnamed_2.crop_heights[is_uv as usize];
        let src_buffer: *const u8 = (*src).c2rust_unnamed_4.buffers[i as usize];
        let src_stride: i32 = (*src).c2rust_unnamed_3.strides[is_uv as usize];
        let dst_w: i32 = (*dst).c2rust_unnamed_1.crop_widths[is_uv as usize];
        let dst_h: i32 = (*dst).c2rust_unnamed_2.crop_heights[is_uv as usize];
        let dst_buffer: *mut u8 = (*dst).c2rust_unnamed_4.buffers[i as usize];
        let dst_stride: i32 = (*dst).c2rust_unnamed_3.strides[is_uv as usize];
        let mut y: i32 = 0;
        while y < dst_h {
            let y_q4: i32 = if src_h == dst_h {
                0
            } else {
                y * 16 * src_h / dst_h + phase_scaler
            };
            let mut x: i32 = 0;
            while x < dst_w {
                let x_q4: i32 = if src_w == dst_w {
                    0
                } else {
                    x * 16 * src_w / dst_w + phase_scaler
                };
                let src_ptr: *const u8 = src_buffer
                    .offset((y * src_h / dst_h * src_stride) as isize)
                    .offset((x * src_w / dst_w) as isize);
                let dst_ptr: *mut u8 = dst_buffer
                    .offset((y * dst_stride) as isize)
                    .offset(x as isize);
                let work_w: i32 = if 16 < dst_w - x { 16 } else { dst_w - x };
                let work_h: i32 = if 16 < dst_h - y { 16 } else { dst_h - y };
                if work_w != 16 || work_h != 16 {
                    aom_scaled_2d_c(
                        src_ptr,
                        src_stride as isize,
                        dst_ptr,
                        dst_stride as isize,
                        kernel,
                        x_q4 & 0xf,
                        16 * src_w / dst_w,
                        y_q4 & 0xf,
                        16 * src_h / dst_h,
                        work_w,
                        work_h,
                    );
                } else {
                    aom_scaled_2d_c(
                        src_ptr,
                        src_stride as isize,
                        dst_ptr,
                        dst_stride as isize,
                        kernel,
                        x_q4 & 0xf,
                        16 * src_w / dst_w,
                        y_q4 & 0xf,
                        16 * src_h / dst_h,
                        16,
                        16,
                    );
                }
                x += 16;
            }
            y += 16;
        }
        i += 1;
    }
    aom_extend_frame_borders_c(dst as *mut yv12_buffer_config, num_planes);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_resize_and_extend_frame_nonnormative"
)]
pub unsafe extern "C-unwind" fn av1_resize_and_extend_frame_nonnormative(
    src: *const YV12_BUFFER_CONFIG,
    dst: *mut YV12_BUFFER_CONFIG,
    bd: i32,
    num_planes: i32,
) -> bool {
    let mut i: i32 = 0;
    while i < (if num_planes < 3 { num_planes } else { 3 }) {
        let is_uv: i32 = (i > 0) as i32;
        if (*src).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
            highbd_resize_plane(
                (*src).c2rust_unnamed_4.buffers[i as usize],
                (*src).c2rust_unnamed_2.crop_heights[is_uv as usize],
                (*src).c2rust_unnamed_1.crop_widths[is_uv as usize],
                (*src).c2rust_unnamed_3.strides[is_uv as usize],
                (*dst).c2rust_unnamed_4.buffers[i as usize],
                (*dst).c2rust_unnamed_2.crop_heights[is_uv as usize],
                (*dst).c2rust_unnamed_1.crop_widths[is_uv as usize],
                (*dst).c2rust_unnamed_3.strides[is_uv as usize],
                bd,
            );
        } else if !av1_resize_plane(
            (*src).c2rust_unnamed_4.buffers[i as usize],
            (*src).c2rust_unnamed_2.crop_heights[is_uv as usize],
            (*src).c2rust_unnamed_1.crop_widths[is_uv as usize],
            (*src).c2rust_unnamed_3.strides[is_uv as usize],
            (*dst).c2rust_unnamed_4.buffers[i as usize],
            (*dst).c2rust_unnamed_2.crop_heights[is_uv as usize],
            (*dst).c2rust_unnamed_1.crop_widths[is_uv as usize],
            (*dst).c2rust_unnamed_3.strides[is_uv as usize],
        ) {
            return 0 != 0;
        }
        i += 1;
    }
    aom_extend_frame_borders_c(dst as *mut yv12_buffer_config, num_planes);
    return 1 != 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_upscale_normative_rows"
)]
pub unsafe extern "C-unwind" fn av1_upscale_normative_rows(
    cm: *const AV1_COMMON,
    src: *const u8,
    src_stride: i32,
    dst: *mut u8,
    dst_stride: i32,
    plane: i32,
    rows: i32,
) {
    let is_uv: i32 = (plane > 0) as i32;
    let ss_x: i32 = (is_uv != 0 && (*(*cm).seq_params).subsampling_x != 0) as i32;
    let downscaled_plane_width: i32 = (*cm).width + (1 << ss_x >> 1) >> ss_x;
    let upscaled_plane_width: i32 = (*cm).superres_upscaled_width + (1 << ss_x >> 1) >> ss_x;
    let superres_denom: i32 = (*cm).superres_scale_denominator as i32;
    let mut tile_col: TileInfo = TileInfo {
        mi_row_start: 0,
        mi_row_end: 0,
        mi_col_start: 0,
        mi_col_end: 0,
        tile_row: 0,
        tile_col: 0,
    };
    let x_step_qn: i32 =
        av1_get_upscale_convolve_step(downscaled_plane_width, upscaled_plane_width) as i32;
    let mut x0_qn: i32 =
        get_upscale_convolve_x0(downscaled_plane_width, upscaled_plane_width, x_step_qn);
    let mut j: i32 = 0;
    while j < (*cm).tiles.cols {
        av1_tile_set_col(&raw mut tile_col, cm as *const AV1Common, j);
        let downscaled_x0: i32 = tile_col.mi_col_start << MI_SIZE_LOG2 - ss_x;
        let downscaled_x1: i32 = tile_col.mi_col_end << MI_SIZE_LOG2 - ss_x;
        let src_width: i32 = downscaled_x1 - downscaled_x0;
        let upscaled_x0: i32 = downscaled_x0 * superres_denom / SCALE_NUMERATOR;
        let mut upscaled_x1: i32 = 0;
        if j == (*cm).tiles.cols - 1 {
            upscaled_x1 = upscaled_plane_width;
        } else {
            upscaled_x1 = downscaled_x1 * superres_denom / SCALE_NUMERATOR;
        }
        let src_ptr: *const u8 = src.offset(downscaled_x0 as isize);
        let dst_ptr: *mut u8 = dst.offset(upscaled_x0 as isize);
        let dst_width: i32 = upscaled_x1 - upscaled_x0;
        let pad_left: i32 = (j == 0) as i32;
        let pad_right: i32 = (j == (*cm).tiles.cols - 1) as i32;
        let mut success: bool = false;
        if (*(*cm).seq_params).use_highbitdepth != 0 {
            success = highbd_upscale_normative_rect(
                src_ptr,
                rows,
                src_width,
                src_stride,
                dst_ptr,
                rows,
                dst_width,
                dst_stride,
                x_step_qn as i32,
                x0_qn as i32,
                pad_left,
                pad_right,
                (*(*cm).seq_params).bit_depth as i32,
            );
        } else {
            success = upscale_normative_rect(
                src_ptr,
                rows,
                src_width,
                src_stride,
                dst_ptr,
                rows,
                dst_width,
                dst_stride,
                x_step_qn as i32,
                x0_qn as i32,
                pad_left,
                pad_right,
            );
        }
        if !success {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Error upscaling frame\0" as *const u8 as *const core::ffi::c_char,
            );
        }
        x0_qn = (x0_qn as i32
            + (dst_width as i32 * x_step_qn - ((src_width as i32) << RS_SCALE_SUBPEL_BITS)) as i32)
            as i32;
        j += 1;
    }
}
unsafe extern "C-unwind" fn upscale_normative_and_extend_frame(
    cm: *const AV1_COMMON,
    src: *const YV12_BUFFER_CONFIG,
    dst: *mut YV12_BUFFER_CONFIG,
) {
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let mut i: i32 = 0;
    while i < num_planes {
        let is_uv: i32 = (i > 0) as i32;
        av1_upscale_normative_rows(
            cm,
            (*src).c2rust_unnamed_4.buffers[i as usize],
            (*src).c2rust_unnamed_3.strides[is_uv as usize],
            (*dst).c2rust_unnamed_4.buffers[i as usize],
            (*dst).c2rust_unnamed_3.strides[is_uv as usize],
            i,
            (*src).c2rust_unnamed_2.crop_heights[is_uv as usize],
        );
        i += 1;
    }
    aom_extend_frame_borders_c(dst as *mut yv12_buffer_config, num_planes);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_realloc_and_scale_if_required"
)]
pub unsafe extern "C-unwind" fn av1_realloc_and_scale_if_required(
    cm: *mut AV1_COMMON,
    unscaled: *mut YV12_BUFFER_CONFIG,
    scaled: *mut YV12_BUFFER_CONFIG,
    filter: InterpFilter,
    phase: i32,
    use_optimized_scaler: bool,
    for_psnr: bool,
    border_in_pixels: i32,
    alloc_pyramid: bool,
) -> *mut YV12_BUFFER_CONFIG {
    let scaled_width: i32 = if for_psnr as i32 != 0 {
        (*cm).superres_upscaled_width
    } else {
        (*cm).width
    };
    let scaled_height: i32 = if for_psnr as i32 != 0 {
        (*cm).superres_upscaled_height
    } else {
        (*cm).height
    };
    let scaling_required: bool = scaled_width
        != (*unscaled).c2rust_unnamed_1.c2rust_unnamed.y_crop_width
        || scaled_height != (*unscaled).c2rust_unnamed_2.c2rust_unnamed.y_crop_height;
    if scaling_required {
        let num_planes: i32 = av1_num_planes(cm) as i32;
        let seq_params: *const SequenceHeader = (*cm).seq_params;
        if aom_realloc_frame_buffer(
            scaled,
            scaled_width,
            scaled_height,
            (*seq_params).subsampling_x,
            (*seq_params).subsampling_y,
            (*seq_params).use_highbitdepth as i32,
            border_in_pixels,
            (*cm).features.byte_alignment,
            0 as *mut aom_codec_frame_buffer_t,
            None,
            core::ptr::null_mut::<core::ffi::c_void>(),
            alloc_pyramid,
            0,
        ) != 0
        {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate scaled buffer\0" as *const u8 as *const core::ffi::c_char,
            );
        }
        let mut has_optimized_scaler: bool = av1_has_optimized_scaler(
            (*unscaled).c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
            (*unscaled).c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
            scaled_width,
            scaled_height,
        );
        if num_planes > 1 {
            has_optimized_scaler = has_optimized_scaler as i32 != 0
                && av1_has_optimized_scaler(
                    (*unscaled).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width,
                    (*unscaled).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height,
                    (*scaled).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width,
                    (*scaled).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height,
                ) as i32
                    != 0;
        }
        if use_optimized_scaler as i32 != 0
            && has_optimized_scaler as i32 != 0
            && (*(*cm).seq_params).bit_depth as u32 == AOM_BITS_8 as i32 as u32
        {
            av1_resize_and_extend_frame_c(unscaled, scaled, filter, phase, num_planes);
        } else if !av1_resize_and_extend_frame_nonnormative(
            unscaled,
            scaled,
            (*(*cm).seq_params).bit_depth as i32,
            num_planes,
        ) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate buffers during resize\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
        if !((*unscaled).metadata).is_null()
            && aom_copy_metadata_to_frame_buffer(scaled, (*unscaled).metadata) != 0
        {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to copy source metadata to scaled frame\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
        return scaled;
    }
    return unscaled;
}
unsafe extern "C-unwind" fn calculate_scaled_size_helper(dim: *mut i32, denom: i32) {
    if denom != SCALE_NUMERATOR {
        let min_dim: i32 = if 16 < *dim { 16 } else { *dim };
        *dim = (*dim * SCALE_NUMERATOR + denom / 2) / denom;
        *dim = if *dim > min_dim { *dim } else { min_dim };
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_calculate_scaled_size"
)]
pub unsafe extern "C-unwind" fn av1_calculate_scaled_size(
    width: *mut i32,
    height: *mut i32,
    resize_denom: i32,
) {
    calculate_scaled_size_helper(width, resize_denom);
    calculate_scaled_size_helper(height, resize_denom);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_calculate_scaled_superres_size"
)]
pub unsafe extern "C-unwind" fn av1_calculate_scaled_superres_size(
    width: *mut i32,
    height: *mut i32,
    superres_denom: i32,
) {
    calculate_scaled_size_helper(width, superres_denom);
}
unsafe extern "C-unwind" fn copy_buffer_config(
    src: *const YV12_BUFFER_CONFIG,
    dst: *mut YV12_BUFFER_CONFIG,
) {
    (*dst).bit_depth = (*src).bit_depth;
    (*dst).color_primaries = (*src).color_primaries;
    (*dst).transfer_characteristics = (*src).transfer_characteristics;
    (*dst).matrix_coefficients = (*src).matrix_coefficients;
    (*dst).monochrome = (*src).monochrome;
    (*dst).chroma_sample_position = (*src).chroma_sample_position;
    (*dst).color_range = (*src).color_range;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_superres_upscale")]
pub unsafe extern "C-unwind" fn av1_superres_upscale(
    cm: *mut AV1_COMMON,
    pool: *mut BufferPool,
    alloc_pyramid: bool,
) {
    let num_planes: i32 = av1_num_planes(cm) as i32;
    if av1_superres_scaled(cm) == 0 {
        return;
    }
    let seq_params: *const SequenceHeader = (*cm).seq_params;
    let byte_alignment: i32 = (*cm).features.byte_alignment;
    let mut copy_buffer: YV12_BUFFER_CONFIG = yv12_buffer_config {
        c2rust_unnamed: yv12_buffer_config_widths {
            c2rust_unnamed: yv12_buffer_config_plane_widths {
                y_width: 0,
                uv_width: 0,
            },
        },
        c2rust_unnamed_0: yv12_buffer_config_heights {
            c2rust_unnamed: yv12_buffer_config_plane_heights {
                y_height: 0,
                uv_height: 0,
            },
        },
        c2rust_unnamed_1: yv12_buffer_config_crop_widths {
            c2rust_unnamed: yv12_buffer_config_plane_crop_widths {
                y_crop_width: 0,
                uv_crop_width: 0,
            },
        },
        c2rust_unnamed_2: yv12_buffer_config_crop_heights {
            c2rust_unnamed: yv12_buffer_config_plane_crop_heights {
                y_crop_height: 0,
                uv_crop_height: 0,
            },
        },
        c2rust_unnamed_3: yv12_buffer_config_strides {
            c2rust_unnamed: yv12_buffer_config_plane_strides {
                y_stride: 0,
                uv_stride: 0,
            },
        },
        c2rust_unnamed_4: yv12_buffer_config_buffers {
            c2rust_unnamed: yv12_buffer_config_plane_buffers {
                y_buffer: 0 as *mut u8,
                u_buffer: 0 as *mut u8,
                v_buffer: 0 as *mut u8,
            },
        },
        use_external_reference_buffers: 0,
        store_buf_adr: [0 as *mut u8; 3],
        y_pyramid: 0 as *mut image_pyramid,
        corners: 0 as *mut corner_list,
        buffer_alloc: 0 as *mut u8,
        buffer_alloc_sz: 0,
        border: 0,
        frame_size: 0,
        subsampling_x: 0,
        subsampling_y: 0,
        bit_depth: 0,
        color_primaries: AOM_CICP_CP_RESERVED_0,
        transfer_characteristics: AOM_CICP_TC_RESERVED_0,
        matrix_coefficients: AOM_CICP_MC_IDENTITY,
        monochrome: 0,
        chroma_sample_position: AOM_CSP_UNKNOWN,
        color_range: AOM_CR_STUDIO_RANGE,
        render_width: 0,
        render_height: 0,
        corrupted: 0,
        flags: 0,
        metadata: 0 as *mut aom_metadata_array_t,
    };
    memset(
        &raw mut copy_buffer as *mut YV12_BUFFER_CONFIG as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<YV12_BUFFER_CONFIG>() as usize,
    );
    let frame_to_show: *mut YV12_BUFFER_CONFIG = &raw mut (*(*cm).cur_frame).buf;
    let aligned_width: i32 = (*cm).width + ((1 << 3) - 1) & !((1 << 3) - 1);
    if aom_alloc_frame_buffer(
        &raw mut copy_buffer,
        aligned_width,
        (*cm).height,
        (*seq_params).subsampling_x,
        (*seq_params).subsampling_y,
        (*seq_params).use_highbitdepth as i32,
        AOM_BORDER_IN_PIXELS,
        byte_alignment,
        0 != 0,
        0,
    ) != 0
    {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_MEM_ERROR,
            b"Failed to allocate copy buffer for superres upscaling\0" as *const u8
                as *const core::ffi::c_char,
        );
    }
    aom_yv12_copy_frame_c(frame_to_show, &raw mut copy_buffer, num_planes);
    if cfg!(debug_assertions) as i32 != 0
        && !(copy_buffer.c2rust_unnamed_1.c2rust_unnamed.y_crop_width == aligned_width)
    {
        crate::platform::ferrisma_assert_fail(
            b"copy_buffer.y_crop_width == aligned_width\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/resize.c\0" as *const u8 as *const core::ffi::c_char,
            1341 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"av1_superres_upscale\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(copy_buffer.c2rust_unnamed_2.c2rust_unnamed.y_crop_height == (*cm).height)
    {
        crate::platform::ferrisma_assert_fail(
            b"copy_buffer.y_crop_height == cm->height\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/resize.c\0" as *const u8 as *const core::ffi::c_char,
            1342 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"av1_superres_upscale\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if !pool.is_null() {
        let fb: *mut aom_codec_frame_buffer_t = &raw mut (*(*cm).cur_frame).raw_frame_buffer;
        let release_fb_cb: aom_release_frame_buffer_cb_fn_t = (*pool).release_fb_cb;
        let cb: aom_get_frame_buffer_cb_fn_t = (*pool).get_fb_cb;
        let cb_priv: *mut core::ffi::c_void = (*pool).cb_priv;
        lock_buffer_pool(pool);
        if release_fb_cb.expect("non-null function pointer")(cb_priv, fb) != 0 {
            unlock_buffer_pool(pool);
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to free current frame buffer before superres upscaling\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
        if aom_realloc_frame_buffer(
            frame_to_show,
            (*cm).superres_upscaled_width,
            (*cm).superres_upscaled_height,
            (*seq_params).subsampling_x,
            (*seq_params).subsampling_y,
            (*seq_params).use_highbitdepth as i32,
            AOM_BORDER_IN_PIXELS,
            byte_alignment,
            fb,
            cb,
            cb_priv,
            alloc_pyramid,
            0,
        ) != 0
        {
            unlock_buffer_pool(pool);
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate current frame buffer for superres upscaling\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
        unlock_buffer_pool(pool);
    } else {
        copy_buffer_config(frame_to_show, &raw mut copy_buffer);
        if aom_alloc_frame_buffer(
            frame_to_show,
            (*cm).superres_upscaled_width,
            (*cm).superres_upscaled_height,
            (*seq_params).subsampling_x,
            (*seq_params).subsampling_y,
            (*seq_params).use_highbitdepth as i32,
            AOM_BORDER_IN_PIXELS,
            byte_alignment,
            alloc_pyramid,
            0,
        ) != 0
        {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to reallocate current frame buffer for superres upscaling\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
        copy_buffer_config(&raw mut copy_buffer, frame_to_show);
    }
    if cfg!(debug_assertions) as i32 != 0
        && !((*frame_to_show)
            .c2rust_unnamed_1
            .c2rust_unnamed
            .y_crop_width
            == (*cm).superres_upscaled_width)
    {
        crate::platform::ferrisma_assert_fail(
            b"frame_to_show->y_crop_width == cm->superres_upscaled_width\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/resize.c\0" as *const u8 as *const core::ffi::c_char,
            1395 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"av1_superres_upscale\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*frame_to_show)
            .c2rust_unnamed_2
            .c2rust_unnamed
            .y_crop_height
            == (*cm).superres_upscaled_height)
    {
        crate::platform::ferrisma_assert_fail(
            b"frame_to_show->y_crop_height == cm->superres_upscaled_height\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/resize.c\0" as *const u8 as *const core::ffi::c_char,
            1396 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"av1_superres_upscale\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*frame_to_show)
            .c2rust_unnamed_1
            .c2rust_unnamed
            .y_crop_width
            != (*cm).width)
    {
        crate::platform::ferrisma_assert_fail(
            b"frame_to_show->y_crop_width != cm->width\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/resize.c\0" as *const u8 as *const core::ffi::c_char,
            1399 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"av1_superres_upscale\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    upscale_normative_and_extend_frame(cm, &raw mut copy_buffer, frame_to_show);
    aom_free_frame_buffer(&raw mut copy_buffer);
}
