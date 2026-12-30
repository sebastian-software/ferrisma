/*
 * Copyright (c) 2016, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 *
 */

// Ported from upstream/aom/av1/common/restoration.c.

use core::mem::MaybeUninit;

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::aom_dsp_common::clip_pixel_highbd;
use crate::aom_mem::aom_mem::{aom_free, aom_memalign};
use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::aom_scale::generic::yv12config::aom_realloc_frame_buffer;
use crate::aom_scale::generic::yv12extend::{
    aom_yv12_partial_coloc_copy_u_c, aom_yv12_partial_coloc_copy_v_c,
    aom_yv12_partial_coloc_copy_y_c,
};
use crate::av1::common::av1_common_int::av1_num_planes;
use crate::av1::common::av1_rtcd::{
    av1_apply_selfguided_restoration, av1_highbd_wiener_convolve_add_src,
    av1_wiener_convolve_add_src,
};
use crate::av1::common::common_data::{mi_size_high, mi_size_wide};
use crate::av1::common::resize::{av1_superres_scaled, av1_upscale_normative_rows};
use crate::platform::c_assert;
use crate::types::*;

pub type stripe_filter_fun = Option<
    unsafe extern "C-unwind" fn(
        *const RestorationUnitInfo,
        i32,
        i32,
        i32,
        *const u8,
        i32,
        *mut u8,
        i32,
        *mut i32,
        i32,
        *mut aom_internal_error_info,
    ) -> (),
>;

pub type copy_fun = Option<
    unsafe extern "C-unwind" fn(
        *const YV12_BUFFER_CONFIG,
        *mut YV12_BUFFER_CONFIG,
        i32,
        i32,
        i32,
        i32,
    ) -> (),
>;

#[inline(always)]
fn convert_to_byteptr(x: *const u16) -> *mut u8 {
    ((x as usize) >> 1) as *mut u8
}

#[inline]
fn get_conv_params_wiener(bd: i32) -> WienerConvolveParams {
    let mut conv_params = WienerConvolveParams {
        round_0: WIENER_ROUND0_BITS,
        round_1: 2 * FILTER_BITS - WIENER_ROUND0_BITS,
    };
    let intbufrange = bd + FILTER_BITS - conv_params.round_0 + 2;
    c_assert!(
        !(bd < 12) || intbufrange <= 16,
        c"IMPLIES(bd < 12, intbufrange <= 16)",
        c"upstream/aom/av1/common/convolve.h",
        112,
        c"get_conv_params_wiener"
    );
    if intbufrange > 16 {
        conv_params.round_0 += intbufrange - 16;
        conv_params.round_1 -= intbufrange - 16;
    }
    conv_params
}

pub static av1_sgr_params: [sgr_params_type; 16] = [
    sgr_params_type {
        r: [2, 1],
        s: [140, 3236],
    },
    sgr_params_type {
        r: [2, 1],
        s: [112, 2158],
    },
    sgr_params_type {
        r: [2, 1],
        s: [93, 1618],
    },
    sgr_params_type {
        r: [2, 1],
        s: [80, 1438],
    },
    sgr_params_type {
        r: [2, 1],
        s: [70, 1295],
    },
    sgr_params_type {
        r: [2, 1],
        s: [58, 1177],
    },
    sgr_params_type {
        r: [2, 1],
        s: [47, 1079],
    },
    sgr_params_type {
        r: [2, 1],
        s: [37, 996],
    },
    sgr_params_type {
        r: [2, 1],
        s: [30, 925],
    },
    sgr_params_type {
        r: [2, 1],
        s: [25, 863],
    },
    sgr_params_type {
        r: [0, 1],
        s: [-1, 2589],
    },
    sgr_params_type {
        r: [0, 1],
        s: [-1, 1618],
    },
    sgr_params_type {
        r: [0, 1],
        s: [-1, 1177],
    },
    sgr_params_type {
        r: [0, 1],
        s: [-1, 925],
    },
    sgr_params_type {
        r: [2, 0],
        s: [56, -1],
    },
    sgr_params_type {
        r: [2, 0],
        s: [22, -1],
    },
];

pub static av1_x_by_xplus1: [i32; 256] = [
    1, 128, 171, 192, 205, 213, 219, 224, 228, 230, 233, 235, 236, 238, 239, 240, 241, 242, 243,
    243, 244, 244, 245, 245, 246, 246, 247, 247, 247, 247, 248, 248, 248, 248, 249, 249, 249, 249,
    249, 250, 250, 250, 250, 250, 250, 250, 251, 251, 251, 251, 251, 251, 251, 251, 251, 251, 252,
    252, 252, 252, 252, 252, 252, 252, 252, 252, 252, 252, 252, 252, 252, 252, 252, 253, 253, 253,
    253, 253, 253, 253, 253, 253, 253, 253, 253, 253, 253, 253, 253, 253, 253, 253, 253, 253, 253,
    253, 253, 253, 253, 253, 253, 253, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254,
    254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254,
    254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254,
    254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 256,
];

pub static av1_one_by_x: [i32; 25] = [
    4096, 2048, 1365, 1024, 819, 683, 585, 512, 455, 410, 372, 341, 315, 293, 273, 256, 241, 228,
    216, 205, 195, 186, 178, 171, 164,
];

#[inline]
fn upsampled_plane_size(
    superres_upscaled_width: i32,
    height: i32,
    subsampling_x: i32,
    subsampling_y: i32,
    is_uv: i32,
) -> (i32, i32) {
    let ss_x = i32::from(is_uv != 0 && subsampling_x != 0);
    let ss_y = i32::from(is_uv != 0 && subsampling_y != 0);
    let plane_w = (superres_upscaled_width + ((1 << ss_x) >> 1)) >> ss_x;
    let plane_h = (height + ((1 << ss_y) >> 1)) >> ss_y;
    (plane_w, plane_h)
}

// SAFETY: caller guarantees `cm` and `(*cm).seq_params` are valid for reading,
// and `plane_w` and `plane_h` are valid writable `i32` pointers.
pub unsafe extern "C-unwind" fn av1_get_upsampled_plane_size(
    cm: *const AV1_COMMON,
    is_uv: i32,
    plane_w: *mut i32,
    plane_h: *mut i32,
) {
    let seq = (*cm).seq_params;
    let (w, h) = upsampled_plane_size(
        (*cm).superres_upscaled_width,
        (*cm).height,
        (*seq).subsampling_x,
        (*seq).subsampling_y,
        is_uv,
    );
    plane_w.write(w);
    plane_h.write(h);
}

pub extern "C-unwind" fn av1_lr_count_units(unit_size: i32, plane_size: i32) -> i32 {
    ((plane_size + (unit_size >> 1)) / unit_size).max(1)
}

// SAFETY: caller guarantees `cm` (with `seq_params` and `error` with `setjmp`)
// and `rsi` are valid pointers.
pub unsafe extern "C-unwind" fn av1_alloc_restoration_struct(
    cm: *mut AV1_COMMON,
    rsi: *mut RestorationInfo,
    is_uv: i32,
) {
    let mut plane_w = 0;
    let mut plane_h = 0;
    av1_get_upsampled_plane_size(cm, is_uv, &raw mut plane_w, &raw mut plane_h);
    let unit_size = (*rsi).restoration_unit_size;
    let horz_units = av1_lr_count_units(unit_size, plane_w);
    let vert_units = av1_lr_count_units(unit_size, plane_h);
    (*rsi).num_rest_units = horz_units * vert_units;
    (*rsi).horz_units = horz_units;
    (*rsi).vert_units = vert_units;
    aom_free((*rsi).unit_info as *mut core::ffi::c_void);
    c_assert!(
        (*(*cm).error).setjmp != 0,
        c"((cm)->error)->setjmp",
        c"upstream/aom/av1/common/restoration.c",
        83,
        c"av1_alloc_restoration_struct"
    );
    (*rsi).unit_info = aom_memalign(
        16,
        core::mem::size_of::<RestorationUnitInfo>().wrapping_mul((*rsi).num_rest_units as usize),
    ) as *mut RestorationUnitInfo;
    if (*rsi).unit_info.is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate rsi->unit_info at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/common/restoration.c\0" as *const u8 as *const core::ffi::c_char,
                83,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate rsi->unit_info\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
}

// SAFETY: caller guarantees `rst_info` points to a valid `RestorationInfo`
// whose `unit_info` was allocated by `aom_memalign` or is null.
pub unsafe extern "C-unwind" fn av1_free_restoration_struct(rst_info: *mut RestorationInfo) {
    aom_free((*rst_info).unit_info as *mut core::ffi::c_void);
    (*rst_info).unit_info = core::ptr::null_mut();
}

pub extern "C-unwind" fn av1_loop_restoration_precal() {}

#[inline]
fn copy_slice_to_uninit<T: Copy>(src: &[T], dst: &mut [MaybeUninit<T>]) {
    for (d, &s) in dst.iter_mut().zip(src) {
        d.write(s);
    }
}

#[inline]
fn fill_uninit<T: Copy>(dst: &mut [MaybeUninit<T>], val: T) {
    dst.fill(MaybeUninit::new(val));
}

// SAFETY: caller guarantees `data` is aligned for `T` and covers `height`
// initialized rows of `width` `T` elements at `stride`, surrounded by writable
// (possibly uninitialized) `border_horz` left/right columns and `border_vert`
// top/bottom rows.
unsafe fn extend_frame_raw<T: Copy>(
    data: *mut T,
    width: i32,
    height: i32,
    stride: isize,
    border_horz: i32,
    border_vert: i32,
) {
    if width <= 0 || height <= 0 {
        return;
    }
    let w = width as usize;
    let h = height as usize;
    let bh = border_horz as usize;
    let bv = border_vert as usize;
    let bh_isize = border_horz as isize;
    for i in 0..h {
        let row = data.offset(i as isize * stride);
        let first = *row;
        let last = *row.add(w - 1);
        if bh > 0 {
            let left =
                core::slice::from_raw_parts_mut(row.offset(-bh_isize).cast::<MaybeUninit<T>>(), bh);
            fill_uninit(left, first);
            let right = core::slice::from_raw_parts_mut(row.add(w).cast::<MaybeUninit<T>>(), bh);
            fill_uninit(right, last);
        }
    }
    let full_w = w + 2 * bh;
    let base = data.offset(-bh_isize);
    if bv > 0 {
        let top_src = core::slice::from_raw_parts(base, full_w);
        for i in -(border_vert as isize)..0 {
            let dst_row = core::slice::from_raw_parts_mut(
                base.offset(i * stride).cast::<MaybeUninit<T>>(),
                full_w,
            );
            copy_slice_to_uninit(top_src, dst_row);
        }
        let bot_src = core::slice::from_raw_parts(base.offset((h as isize - 1) * stride), full_w);
        for i in h as isize..(h + bv) as isize {
            let dst_row = core::slice::from_raw_parts_mut(
                base.offset(i * stride).cast::<MaybeUninit<T>>(),
                full_w,
            );
            copy_slice_to_uninit(bot_src, dst_row);
        }
    }
}

// SAFETY: caller guarantees `data` (raw `u8` when `highbd == 0`,
// `CONVERT_TO_BYTEPTR`-encoded `u16` when `highbd != 0`) satisfies
// `extend_frame_raw` preconditions.
pub unsafe extern "C-unwind" fn av1_extend_frame(
    data: *mut u8,
    width: i32,
    height: i32,
    stride: i32,
    border_horz: i32,
    border_vert: i32,
    highbd: i32,
) {
    if highbd != 0 {
        extend_frame_raw::<u16>(
            CONVERT_TO_SHORTPTR(data),
            width,
            height,
            stride as isize,
            border_horz,
            border_vert,
        );
    } else {
        extend_frame_raw::<u8>(
            data,
            width,
            height,
            stride as isize,
            border_horz,
            border_vert,
        );
    }
}

// SAFETY: caller guarantees `src` covers `height` readable rows of `width` `T`
// at `src_stride`, and `dst` covers `height` writable (possibly uninitialized)
// rows of `width` `T` at `dst_stride` not aliasing `src`.
unsafe fn copy_rest_unit_raw<T: Copy>(
    width: i32,
    height: i32,
    src: *const T,
    src_stride: i32,
    dst: *mut T,
    dst_stride: i32,
) {
    if width <= 0 || height <= 0 {
        return;
    }
    let w = width as usize;
    let ss = src_stride as isize;
    let ds = dst_stride as isize;
    for i in 0..height as usize {
        let s_row = core::slice::from_raw_parts(src.offset(i as isize * ss), w);
        let d_row = core::slice::from_raw_parts_mut(
            dst.offset(i as isize * ds).cast::<MaybeUninit<T>>(),
            w,
        );
        copy_slice_to_uninit(s_row, d_row);
    }
}

#[inline]
fn get_stripe_boundary_info_safe(v_start: i32, plane_h: i32, ss_y: i32) -> (bool, bool) {
    let full_stripe_height = RESTORATION_PROC_UNIT_SIZE >> ss_y;
    let runit_offset = RESTORATION_UNIT_OFFSET >> ss_y;
    let first_stripe_in_plane = v_start == 0;
    let this_stripe_height = full_stripe_height
        - if first_stripe_in_plane {
            runit_offset
        } else {
            0
        };
    let last_stripe_in_plane = v_start + this_stripe_height >= plane_h;
    (!first_stripe_in_plane, !last_stripe_in_plane)
}

// SAFETY: caller guarantees `limits`, `rsb`, `rlbs`, and `data8` (encoded with
// `CONVERT_TO_BYTEPTR` when `use_highbd != 0`) are valid for the stripe
// boundaries being saved and swapped, and `rlbs` is exclusively owned by the
// calling thread.
#[allow(clippy::too_many_arguments)]
unsafe fn setup_processing_stripe_boundary(
    limits: &RestorationTileLimits,
    rsb: *const RestorationStripeBoundaries,
    rsb_row: i32,
    use_highbd: i32,
    h: i32,
    data8: *mut u8,
    data_stride: i32,
    rlbs: *mut RestorationLineBuffers,
    copy_above: bool,
    copy_below: bool,
    opt: i32,
) {
    let buf_stride = (*rsb).stripe_boundary_stride as isize;
    let buf_x0_off = limits.h_start as isize;
    let line_width = (limits.h_end - limits.h_start + 2 * RESTORATION_EXTRA_HORZ) as usize;
    let data_x0 = (limits.h_start - RESTORATION_EXTRA_HORZ) as isize;
    let data_stride = data_stride as isize;

    if use_highbd != 0 {
        let data16 = CONVERT_TO_SHORTPTR(data8);
        if opt == 0 {
            if copy_above {
                let data_tl = data16.offset(limits.v_start as isize * data_stride + data_x0);
                let above_base = (*rsb).stripe_boundary_above.cast::<u16>();
                for i in -RESTORATION_BORDER..0 {
                    let buf_row = (rsb_row + (i + 2).max(0)) as isize;
                    let src_ptr = above_base.offset(buf_row * buf_stride + buf_x0_off);
                    let dst_ptr = data_tl.offset(i as isize * data_stride);
                    let save_ptr = (&raw mut (*rlbs).tmp_save_above
                        [(i + RESTORATION_BORDER) as usize])
                        .cast::<u16>();
                    core::ptr::copy_nonoverlapping(dst_ptr, save_ptr, line_width);
                    core::ptr::copy_nonoverlapping(src_ptr, dst_ptr, line_width);
                }
            }
            if copy_below {
                let data_bl = data16.offset((limits.v_start + h) as isize * data_stride + data_x0);
                let below_base = (*rsb).stripe_boundary_below.cast::<u16>();
                for i in 0..RESTORATION_BORDER {
                    let buf_row = (rsb_row + i.min(1)) as isize;
                    let src_ptr = below_base.offset(buf_row * buf_stride + buf_x0_off);
                    let dst_ptr = data_bl.offset(i as isize * data_stride);
                    let save_ptr = (&raw mut (*rlbs).tmp_save_below[i as usize]).cast::<u16>();
                    core::ptr::copy_nonoverlapping(dst_ptr, save_ptr, line_width);
                    core::ptr::copy_nonoverlapping(src_ptr, dst_ptr, line_width);
                }
            }
        } else {
            if copy_above {
                let data_tl = data16.offset(limits.v_start as isize * data_stride + data_x0);
                let dst_ptr = data_tl.offset((-RESTORATION_BORDER as isize) * data_stride);
                let src_ptr = data_tl.offset((-RESTORATION_BORDER as isize + 1) * data_stride);
                let save_ptr = (&raw mut (*rlbs).tmp_save_above[0]).cast::<u16>();
                core::ptr::copy_nonoverlapping(dst_ptr, save_ptr, line_width);
                core::ptr::copy_nonoverlapping(src_ptr, dst_ptr, line_width);
            }
            if copy_below {
                let data_bl = data16.offset((limits.v_start + h) as isize * data_stride + data_x0);
                let dst_ptr = data_bl.offset(2 * data_stride);
                let src_ptr = data_bl.offset(data_stride);
                let save_ptr = (&raw mut (*rlbs).tmp_save_below[2]).cast::<u16>();
                core::ptr::copy_nonoverlapping(dst_ptr, save_ptr, line_width);
                core::ptr::copy_nonoverlapping(src_ptr, dst_ptr, line_width);
            }
        }
    } else if opt == 0 {
        if copy_above {
            let data_tl = data8.offset(limits.v_start as isize * data_stride + data_x0);
            let above_base = (*rsb).stripe_boundary_above;
            for i in -RESTORATION_BORDER..0 {
                let buf_row = (rsb_row + (i + 2).max(0)) as isize;
                let src_ptr = above_base.offset(buf_row * buf_stride + buf_x0_off);
                let dst_ptr = data_tl.offset(i as isize * data_stride);
                let save_ptr = (&raw mut (*rlbs).tmp_save_above[(i + RESTORATION_BORDER) as usize])
                    .cast::<u8>();
                core::ptr::copy_nonoverlapping(dst_ptr, save_ptr, line_width);
                core::ptr::copy_nonoverlapping(src_ptr, dst_ptr, line_width);
            }
        }
        if copy_below {
            let data_bl = data8.offset((limits.v_start + h) as isize * data_stride + data_x0);
            let below_base = (*rsb).stripe_boundary_below;
            for i in 0..RESTORATION_BORDER {
                let buf_row = (rsb_row + i.min(1)) as isize;
                let src_ptr = below_base.offset(buf_row * buf_stride + buf_x0_off);
                let dst_ptr = data_bl.offset(i as isize * data_stride);
                let save_ptr = (&raw mut (*rlbs).tmp_save_below[i as usize]).cast::<u8>();
                core::ptr::copy_nonoverlapping(dst_ptr, save_ptr, line_width);
                core::ptr::copy_nonoverlapping(src_ptr, dst_ptr, line_width);
            }
        }
    } else {
        if copy_above {
            let data_tl = data8.offset(limits.v_start as isize * data_stride + data_x0);
            let dst_ptr = data_tl.offset((-RESTORATION_BORDER as isize) * data_stride);
            let src_ptr = data_tl.offset((-RESTORATION_BORDER as isize + 1) * data_stride);
            let save_ptr = (&raw mut (*rlbs).tmp_save_above[0]).cast::<u8>();
            core::ptr::copy_nonoverlapping(dst_ptr, save_ptr, line_width);
            core::ptr::copy_nonoverlapping(src_ptr, dst_ptr, line_width);
        }
        if copy_below {
            let data_bl = data8.offset((limits.v_start + h) as isize * data_stride + data_x0);
            let dst_ptr = data_bl.offset(2 * data_stride);
            let src_ptr = data_bl.offset(data_stride);
            let save_ptr = (&raw mut (*rlbs).tmp_save_below[2]).cast::<u8>();
            core::ptr::copy_nonoverlapping(dst_ptr, save_ptr, line_width);
            core::ptr::copy_nonoverlapping(src_ptr, dst_ptr, line_width);
        }
    }
}

// SAFETY: caller guarantees `limits`, `rlbs`, and `data8` match the preceding
// `setup_processing_stripe_boundary` call.
#[allow(clippy::too_many_arguments)]
unsafe fn restore_processing_stripe_boundary(
    limits: &RestorationTileLimits,
    rlbs: *const RestorationLineBuffers,
    use_highbd: i32,
    h: i32,
    data8: *mut u8,
    data_stride: i32,
    copy_above: bool,
    copy_below: bool,
    opt: i32,
) {
    let line_width = (limits.h_end - limits.h_start + 2 * RESTORATION_EXTRA_HORZ) as usize;
    let data_x0 = (limits.h_start - RESTORATION_EXTRA_HORZ) as isize;
    let data_stride = data_stride as isize;

    if use_highbd != 0 {
        let data16 = CONVERT_TO_SHORTPTR(data8);
        if opt == 0 {
            if copy_above {
                let data_tl = data16.offset(limits.v_start as isize * data_stride + data_x0);
                for i in -RESTORATION_BORDER..0 {
                    let dst_ptr = data_tl.offset(i as isize * data_stride);
                    let save_ptr = (&raw const (*rlbs).tmp_save_above
                        [(i + RESTORATION_BORDER) as usize])
                        .cast::<u16>();
                    core::ptr::copy_nonoverlapping(save_ptr, dst_ptr, line_width);
                }
            }
            if copy_below {
                let stripe_bottom = limits.v_start + h;
                let data_bl = data16.offset(stripe_bottom as isize * data_stride + data_x0);
                for i in 0..RESTORATION_BORDER {
                    if stripe_bottom + i >= limits.v_end + RESTORATION_BORDER {
                        break;
                    }
                    let dst_ptr = data_bl.offset(i as isize * data_stride);
                    let save_ptr = (&raw const (*rlbs).tmp_save_below[i as usize]).cast::<u16>();
                    core::ptr::copy_nonoverlapping(save_ptr, dst_ptr, line_width);
                }
            }
        } else {
            if copy_above {
                let data_tl = data16.offset(limits.v_start as isize * data_stride + data_x0);
                let dst_ptr = data_tl.offset((-RESTORATION_BORDER as isize) * data_stride);
                let save_ptr = (&raw const (*rlbs).tmp_save_above[0]).cast::<u16>();
                core::ptr::copy_nonoverlapping(save_ptr, dst_ptr, line_width);
            }
            if copy_below {
                let stripe_bottom = limits.v_start + h;
                if stripe_bottom + 2 < limits.v_end + RESTORATION_BORDER {
                    let data_bl = data16.offset(stripe_bottom as isize * data_stride + data_x0);
                    let dst_ptr = data_bl.offset(2 * data_stride);
                    let save_ptr = (&raw const (*rlbs).tmp_save_below[2]).cast::<u16>();
                    core::ptr::copy_nonoverlapping(save_ptr, dst_ptr, line_width);
                }
            }
        }
    } else if opt == 0 {
        if copy_above {
            let data_tl = data8.offset(limits.v_start as isize * data_stride + data_x0);
            for i in -RESTORATION_BORDER..0 {
                let dst_ptr = data_tl.offset(i as isize * data_stride);
                let save_ptr = (&raw const (*rlbs).tmp_save_above
                    [(i + RESTORATION_BORDER) as usize])
                    .cast::<u8>();
                core::ptr::copy_nonoverlapping(save_ptr, dst_ptr, line_width);
            }
        }
        if copy_below {
            let stripe_bottom = limits.v_start + h;
            let data_bl = data8.offset(stripe_bottom as isize * data_stride + data_x0);
            for i in 0..RESTORATION_BORDER {
                if stripe_bottom + i >= limits.v_end + RESTORATION_BORDER {
                    break;
                }
                let dst_ptr = data_bl.offset(i as isize * data_stride);
                let save_ptr = (&raw const (*rlbs).tmp_save_below[i as usize]).cast::<u8>();
                core::ptr::copy_nonoverlapping(save_ptr, dst_ptr, line_width);
            }
        }
    } else {
        if copy_above {
            let data_tl = data8.offset(limits.v_start as isize * data_stride + data_x0);
            let dst_ptr = data_tl.offset((-RESTORATION_BORDER as isize) * data_stride);
            let save_ptr = (&raw const (*rlbs).tmp_save_above[0]).cast::<u8>();
            core::ptr::copy_nonoverlapping(save_ptr, dst_ptr, line_width);
        }
        if copy_below {
            let stripe_bottom = limits.v_start + h;
            if stripe_bottom + 2 < limits.v_end + RESTORATION_BORDER {
                let data_bl = data8.offset(stripe_bottom as isize * data_stride + data_x0);
                let dst_ptr = data_bl.offset(2 * data_stride);
                let save_ptr = (&raw const (*rlbs).tmp_save_below[2]).cast::<u8>();
                core::ptr::copy_nonoverlapping(save_ptr, dst_ptr, line_width);
            }
        }
    }
}

fn boxsum1_slice(
    src: &[i32],
    width: usize,
    height: usize,
    src_stride: usize,
    sqr: bool,
    dst: &mut [i32],
    dst_stride: usize,
) {
    c_assert!(
        width > 2 * 3,
        c"width > 2 * SGRPROJ_BORDER_HORZ",
        c"upstream/aom/av1/common/restoration.c",
        421,
        c"boxsum1"
    );
    c_assert!(
        height > 2 * 3,
        c"height > 2 * SGRPROJ_BORDER_VERT",
        c"upstream/aom/av1/common/restoration.c",
        422,
        c"boxsum1"
    );
    if !sqr {
        for j in 0..width {
            let mut a = src[j];
            let mut b = src[src_stride + j];
            let mut c = src[2 * src_stride + j];
            dst[j] = a + b;
            for i in 1..(height - 2) {
                dst[i * dst_stride + j] = a + b + c;
                a = b;
                b = c;
                c = src[(i + 2) * src_stride + j];
            }
            dst[(height - 2) * dst_stride + j] = a + b + c;
            dst[(height - 1) * dst_stride + j] = b + c;
        }
    } else {
        for j in 0..width {
            let s0 = src[j];
            let s1 = src[src_stride + j];
            let s2 = src[2 * src_stride + j];
            let mut a = s0 * s0;
            let mut b = s1 * s1;
            let mut c = s2 * s2;
            dst[j] = a + b;
            for i in 1..(height - 2) {
                dst[i * dst_stride + j] = a + b + c;
                a = b;
                b = c;
                let s = src[(i + 2) * src_stride + j];
                c = s * s;
            }
            dst[(height - 2) * dst_stride + j] = a + b + c;
            dst[(height - 1) * dst_stride + j] = b + c;
        }
    }
    for i in 0..height {
        let row = &mut dst[i * dst_stride..i * dst_stride + width];
        let mut a = row[0];
        let mut b = row[1];
        let mut c = row[2];
        row[0] = a + b;
        for j in 1..(width - 2) {
            row[j] = a + b + c;
            a = b;
            b = c;
            c = row[j + 2];
        }
        row[width - 2] = a + b + c;
        row[width - 1] = b + c;
    }
}

fn boxsum2_slice(
    src: &[i32],
    width: usize,
    height: usize,
    src_stride: usize,
    sqr: bool,
    dst: &mut [i32],
    dst_stride: usize,
) {
    c_assert!(
        width > 2 * 3,
        c"width > 2 * SGRPROJ_BORDER_HORZ",
        c"upstream/aom/av1/common/restoration.c",
        488,
        c"boxsum2"
    );
    c_assert!(
        height > 2 * 3,
        c"height > 2 * SGRPROJ_BORDER_VERT",
        c"upstream/aom/av1/common/restoration.c",
        489,
        c"boxsum2"
    );
    if !sqr {
        for j in 0..width {
            let mut a = src[j];
            let mut b = src[src_stride + j];
            let mut c = src[2 * src_stride + j];
            let mut d = src[3 * src_stride + j];
            let mut e = src[4 * src_stride + j];
            dst[j] = a + b + c;
            dst[dst_stride + j] = a + b + c + d;
            for i in 2..(height - 3) {
                dst[i * dst_stride + j] = a + b + c + d + e;
                a = b;
                b = c;
                c = d;
                d = e;
                e = src[(i + 3) * src_stride + j];
            }
            dst[(height - 3) * dst_stride + j] = a + b + c + d + e;
            dst[(height - 2) * dst_stride + j] = b + c + d + e;
            dst[(height - 1) * dst_stride + j] = c + d + e;
        }
    } else {
        for j in 0..width {
            let s0 = src[j];
            let s1 = src[src_stride + j];
            let s2 = src[2 * src_stride + j];
            let s3 = src[3 * src_stride + j];
            let s4 = src[4 * src_stride + j];
            let mut a = s0 * s0;
            let mut b = s1 * s1;
            let mut c = s2 * s2;
            let mut d = s3 * s3;
            let mut e = s4 * s4;
            dst[j] = a + b + c;
            dst[dst_stride + j] = a + b + c + d;
            for i in 2..(height - 3) {
                dst[i * dst_stride + j] = a + b + c + d + e;
                a = b;
                b = c;
                c = d;
                d = e;
                let s = src[(i + 3) * src_stride + j];
                e = s * s;
            }
            dst[(height - 3) * dst_stride + j] = a + b + c + d + e;
            dst[(height - 2) * dst_stride + j] = b + c + d + e;
            dst[(height - 1) * dst_stride + j] = c + d + e;
        }
    }
    for i in 0..height {
        let row = &mut dst[i * dst_stride..i * dst_stride + width];
        let mut a = row[0];
        let mut b = row[1];
        let mut c = row[2];
        let mut d = row[3];
        let mut e = row[4];
        row[0] = a + b + c;
        row[1] = a + b + c + d;
        for j in 2..(width - 3) {
            row[j] = a + b + c + d + e;
            a = b;
            b = c;
            c = d;
            d = e;
            e = row[j + 3];
        }
        row[width - 3] = a + b + c + d + e;
        row[width - 2] = b + c + d + e;
        row[width - 1] = c + d + e;
    }
}

#[inline]
fn boxsum_slice(
    src: &[i32],
    width: usize,
    height: usize,
    src_stride: usize,
    r: i32,
    sqr: bool,
    dst: &mut [i32],
    dst_stride: usize,
) {
    if r == 1 {
        boxsum1_slice(src, width, height, src_stride, sqr, dst, dst_stride);
    } else if r == 2 {
        boxsum2_slice(src, width, height, src_stride, sqr, dst, dst_stride);
    } else {
        c_assert!(
            false,
            c"0 && \"Invalid value of r in self-guided filter\"",
            c"upstream/aom/av1/common/restoration.c",
            581,
            c"boxsum"
        );
    }
}

#[inline]
fn decode_xq_safe(xqd: &[i32; 2], params: &sgr_params_type) -> [i32; 2] {
    if params.r[0] == 0 {
        [0, (1 << SGRPROJ_PRJ_BITS) - xqd[1]]
    } else if params.r[1] == 0 {
        [xqd[0], 0]
    } else {
        let xq0 = xqd[0];
        [xq0, (1 << SGRPROJ_PRJ_BITS) - xq0 - xqd[1]]
    }
}

// SAFETY: caller guarantees `xqd` points to 2 readable `i32`s, `xq` points to
// 2 writable (possibly uninitialized) `i32`s, and `params` points to a valid
// `sgr_params_type`.
pub unsafe extern "C-unwind" fn av1_decode_xq(
    xqd: *const i32,
    xq: *mut i32,
    params: *const sgr_params_type,
) {
    let xqd_arr = [*xqd, *xqd.add(1)];
    let out = decode_xq_safe(&xqd_arr, &*params);
    xq.write(out[0]);
    xq.add(1).write(out[1]);
}

#[allow(clippy::too_many_arguments)]
fn calculate_intermediate_result_slice(
    dgd32_padded: &[i32],
    width: usize,
    height: usize,
    dgd_stride: usize,
    bit_depth: i32,
    sgr_params_idx: usize,
    radius_idx: usize,
    pass: i32,
    a_buf: &mut [i32],
    b_buf: &mut [i32],
) -> usize {
    let params = &av1_sgr_params[sgr_params_idx];
    let r = params.r[radius_idx];
    let border_h = SGRPROJ_BORDER_HORZ as usize;
    let border_v = SGRPROJ_BORDER_VERT as usize;
    let width_ext = width + 2 * border_h;
    let height_ext = height + 2 * border_v;
    let buf_stride = ((width_ext + 3) & !3) + 16;
    let step = if pass == 0 { 1usize } else { 2usize };

    c_assert!(
        r <= 2,
        c"r <= MAX_RADIUS && \"Need MAX_RADIUS >= r\"",
        c"upstream/aom/av1/common/restoration.c",
        641,
        c"calculate_intermediate_result"
    );
    c_assert!(
        r <= 3 - 1 && r <= 3 - 1,
        c"r <= SGRPROJ_BORDER_VERT - 1 && r <= SGRPROJ_BORDER_HORZ - 1 && \"Need SGRPROJ_BORDER_* >= r+1\"",
        c"upstream/aom/av1/common/restoration.c",
        643,
        c"calculate_intermediate_result"
    );

    boxsum_slice(
        dgd32_padded,
        width_ext,
        height_ext,
        dgd_stride,
        r,
        false,
        b_buf,
        buf_stride,
    );
    boxsum_slice(
        dgd32_padded,
        width_ext,
        height_ext,
        dgd_stride,
        r,
        true,
        a_buf,
        buf_stride,
    );

    let n = ((2 * r + 1) * (2 * r + 1)) as u32;
    let one_by_n = av1_one_by_x[(n - 1) as usize] as u32;
    let s = params.s[radius_idx] as u32;
    let bd_shift = bit_depth - 8;
    let bd_shift2 = 2 * bd_shift;
    let a_round = (1 << bd_shift2) >> 1;
    let b_round = (1 << bd_shift) >> 1;
    let mut i = border_v - 1;
    let i_end = border_v + height + 1;
    while i < i_end {
        let row_off = i * buf_stride;
        for j in (border_h - 1)..(border_h + width + 1) {
            let k = row_off + j;
            let a = ((a_buf[k] + a_round) >> bd_shift2) as u32;
            let b = ((b_buf[k] + b_round) >> bd_shift) as u32;
            let an = a.wrapping_mul(n);
            let bb = b.wrapping_mul(b);
            let p = if an < bb { 0 } else { an.wrapping_sub(bb) };
            let z = p.wrapping_mul(s).wrapping_add(1u32 << 19) >> 20;
            let av = av1_x_by_xplus1[z.min(255) as usize];
            a_buf[k] = av;
            b_buf[k] = ((((1 << 8) - av) as u32)
                .wrapping_mul(b_buf[k] as u32)
                .wrapping_mul(one_by_n)
                .wrapping_add(1u32 << 11)
                >> 12) as i32;
        }
        i += step;
    }
    buf_stride
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn sgr_fast_row(
    a_buf: &[i32],
    b_buf: &[i32],
    buf_stride: usize,
    dgd_row: &[i32],
    dst_row: &mut [MaybeUninit<i32>],
    i: usize,
) {
    let border_v = SGRPROJ_BORDER_VERT as usize;
    let border_h = SGRPROJ_BORDER_HORZ as usize;
    let row_y = border_v + i;
    if i & 1 == 0 {
        let a_prev = &a_buf[(row_y - 1) * buf_stride..];
        let a_next = &a_buf[(row_y + 1) * buf_stride..];
        let b_prev = &b_buf[(row_y - 1) * buf_stride..];
        let b_next = &b_buf[(row_y + 1) * buf_stride..];
        for (j, (dst_px, &dgd_px)) in dst_row.iter_mut().zip(dgd_row).enumerate() {
            let col = border_h + j;
            let a = (a_prev[col] + a_next[col]) * 6
                + (a_prev[col - 1] + a_next[col - 1] + a_prev[col + 1] + a_next[col + 1]) * 5;
            let b = (b_prev[col] + b_next[col]) * 6
                + (b_prev[col - 1] + b_next[col - 1] + b_prev[col + 1] + b_next[col + 1]) * 5;
            let v = a * dgd_px + b;
            dst_px.write((v + (1 << 8)) >> 9);
        }
    } else {
        let a_cur = &a_buf[row_y * buf_stride..];
        let b_cur = &b_buf[row_y * buf_stride..];
        for (j, (dst_px, &dgd_px)) in dst_row.iter_mut().zip(dgd_row).enumerate() {
            let col = border_h + j;
            let a = a_cur[col] * 6 + (a_cur[col - 1] + a_cur[col + 1]) * 5;
            let b = b_cur[col] * 6 + (b_cur[col - 1] + b_cur[col + 1]) * 5;
            let v = a * dgd_px + b;
            dst_px.write((v + (1 << 7)) >> 8);
        }
    }
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn sgr_full_row(
    a_buf: &[i32],
    b_buf: &[i32],
    buf_stride: usize,
    dgd_row: &[i32],
    dst_row: &mut [MaybeUninit<i32>],
    i: usize,
) {
    let border_v = SGRPROJ_BORDER_VERT as usize;
    let border_h = SGRPROJ_BORDER_HORZ as usize;
    let row_y = border_v + i;
    let a_prev = &a_buf[(row_y - 1) * buf_stride..];
    let a_cur = &a_buf[row_y * buf_stride..];
    let a_next = &a_buf[(row_y + 1) * buf_stride..];
    let b_prev = &b_buf[(row_y - 1) * buf_stride..];
    let b_cur = &b_buf[row_y * buf_stride..];
    let b_next = &b_buf[(row_y + 1) * buf_stride..];
    for (j, (dst_px, &dgd_px)) in dst_row.iter_mut().zip(dgd_row).enumerate() {
        let col = border_h + j;
        let a = (a_cur[col] + a_cur[col - 1] + a_cur[col + 1] + a_prev[col] + a_next[col]) * 4
            + (a_prev[col - 1] + a_next[col - 1] + a_prev[col + 1] + a_next[col + 1]) * 3;
        let b = (b_cur[col] + b_cur[col - 1] + b_cur[col + 1] + b_prev[col] + b_next[col]) * 4
            + (b_prev[col - 1] + b_next[col - 1] + b_prev[col + 1] + b_next[col + 1]) * 3;
        let v = a * dgd_px + b;
        dst_px.write((v + (1 << 8)) >> 9);
    }
}

// SAFETY: caller guarantees `dgd8` (raw `u8` when `highbd == 0`,
// `CONVERT_TO_BYTEPTR`-encoded `u16` when `highbd != 0`) has a 3-pixel readable
// border around `width x height` at `dgd_stride`, `flt0` (when `r[0] > 0`) and
// `flt1` (when `r[1] > 0`) each cover `height` writable (possibly
// uninitialized) rows of `width` `i32` at `flt_stride`, and `sgr_params_idx` is
// in `0..16`.
pub unsafe extern "C-unwind" fn av1_selfguided_restoration_c(
    dgd8: *const u8,
    width: i32,
    height: i32,
    dgd_stride: i32,
    flt0: *mut i32,
    flt1: *mut i32,
    flt_stride: i32,
    sgr_params_idx: i32,
    bit_depth: i32,
    highbd: i32,
) -> i32 {
    let w = width as usize;
    let h = height as usize;
    let bh = SGRPROJ_BORDER_HORZ as usize;
    let bv = SGRPROJ_BORDER_VERT as usize;
    let dgd32_stride = w + 2 * bh;
    let mut dgd32 = [0i32; 8100];
    let dgd_stride = dgd_stride as isize;
    let flt_stride = flt_stride as isize;

    if highbd != 0 {
        let dgd16 = CONVERT_TO_SHORTPTR(dgd8);
        for row_i in 0..(h + 2 * bv) {
            let sy = row_i as isize - bv as isize;
            let src_row = core::slice::from_raw_parts(
                dgd16.offset(sy * dgd_stride - bh as isize),
                dgd32_stride,
            );
            let dst_row = &mut dgd32[row_i * dgd32_stride..(row_i + 1) * dgd32_stride];
            for (d, &s) in dst_row.iter_mut().zip(src_row) {
                *d = i32::from(s);
            }
        }
    } else {
        for row_i in 0..(h + 2 * bv) {
            let sy = row_i as isize - bv as isize;
            let src_row = core::slice::from_raw_parts(
                dgd8.offset(sy * dgd_stride - bh as isize),
                dgd32_stride,
            );
            let dst_row = &mut dgd32[row_i * dgd32_stride..(row_i + 1) * dgd32_stride];
            for (d, &s) in dst_row.iter_mut().zip(src_row) {
                *d = i32::from(s);
            }
        }
    }

    let params = &av1_sgr_params[sgr_params_idx as usize];
    c_assert!(
        !(params.r[0] == 0 && params.r[1] == 0),
        c"!(params->r[0] == 0 && params->r[1] == 0)",
        c"upstream/aom/av1/common/restoration.c",
        851,
        c"av1_selfguided_restoration_c"
    );

    let mut a_buf = [0i32; 8100];
    let mut b_buf = [0i32; 8100];
    if params.r[0] > 0 {
        c_assert!(
            params.r[0] == 2,
            c"r == 2",
            c"upstream/aom/av1/common/restoration.c",
            741,
            c"selfguided_restoration_fast_internal"
        );
        let buf_stride = calculate_intermediate_result_slice(
            &dgd32,
            w,
            h,
            dgd32_stride,
            bit_depth,
            sgr_params_idx as usize,
            0,
            1,
            &mut a_buf,
            &mut b_buf,
        );
        for i in 0..h {
            let dgd_row = &dgd32[(bv + i) * dgd32_stride + bh..(bv + i) * dgd32_stride + bh + w];
            let dst_row = core::slice::from_raw_parts_mut(
                flt0.offset(i as isize * flt_stride)
                    .cast::<MaybeUninit<i32>>(),
                w,
            );
            sgr_fast_row(&a_buf, &b_buf, buf_stride, dgd_row, dst_row, i);
        }
    }
    if params.r[1] > 0 {
        let buf_stride = calculate_intermediate_result_slice(
            &dgd32,
            w,
            h,
            dgd32_stride,
            bit_depth,
            sgr_params_idx as usize,
            1,
            0,
            &mut a_buf,
            &mut b_buf,
        );
        for i in 0..h {
            let dgd_row = &dgd32[(bv + i) * dgd32_stride + bh..(bv + i) * dgd32_stride + bh + w];
            let dst_row = core::slice::from_raw_parts_mut(
                flt1.offset(i as isize * flt_stride)
                    .cast::<MaybeUninit<i32>>(),
                w,
            );
            sgr_full_row(&a_buf, &b_buf, buf_stride, dgd_row, dst_row, i);
        }
    }
    0
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn sgr_combine_row_u8(
    dat_row: &[u8],
    flt0_row: &[i32],
    flt1_row: &[i32],
    dst_row: &mut [MaybeUninit<u8>],
    has_r0: bool,
    has_r1: bool,
    xq: [i32; 2],
    bit_depth: i32,
) {
    for (j, (dst_px, &dat_px)) in dst_row.iter_mut().zip(dat_row).enumerate() {
        let u = i32::from(dat_px) << SGRPROJ_RST_BITS;
        let mut v = u << SGRPROJ_PRJ_BITS;
        if has_r0 {
            v += xq[0] * (flt0_row[j] - u);
        }
        if has_r1 {
            v += xq[1] * (flt1_row[j] - u);
        }
        let w = ((v + (1 << (7 + 4 - 1))) >> (7 + 4)) as i16;
        dst_px.write(clip_pixel_highbd(i32::from(w), bit_depth) as u8);
    }
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn sgr_combine_row_u16(
    dat_row: &[u16],
    flt0_row: &[i32],
    flt1_row: &[i32],
    dst_row: &mut [MaybeUninit<u16>],
    has_r0: bool,
    has_r1: bool,
    xq: [i32; 2],
    bit_depth: i32,
) {
    for (j, (dst_px, &dat_px)) in dst_row.iter_mut().zip(dat_row).enumerate() {
        let u = i32::from(dat_px) << SGRPROJ_RST_BITS;
        let mut v = u << SGRPROJ_PRJ_BITS;
        if has_r0 {
            v += xq[0] * (flt0_row[j] - u);
        }
        if has_r1 {
            v += xq[1] * (flt1_row[j] - u);
        }
        let w = ((v + (1 << (7 + 4 - 1))) >> (7 + 4)) as i16;
        dst_px.write(clip_pixel_highbd(i32::from(w), bit_depth));
    }
}

// SAFETY: caller guarantees `dat8` and `dst8` (encoded with
// `CONVERT_TO_BYTEPTR` when `highbd != 0`) cover `width x height` pixels with
// 3-pixel readable border on `dat8`, `xqd` points to 2 readable `i32`s,
// `tmpbuf` has at least `2 * RESTORATION_UNITPELS_MAX` writable `i32`s, and
// `eps` is in `0..16`.
pub unsafe extern "C-unwind" fn av1_apply_selfguided_restoration_c(
    dat8: *const u8,
    width: i32,
    height: i32,
    stride: i32,
    eps: i32,
    xqd: *const i32,
    dst8: *mut u8,
    dst_stride: i32,
    tmpbuf: *mut i32,
    bit_depth: i32,
    highbd: i32,
) -> i32 {
    let flt0 = tmpbuf;
    let flt1 = flt0.offset(RESTORATION_UNITPELS_MAX as isize);
    c_assert!(
        width * height <= (256 * 3 / 2 + 2 * 3 + 16) * (256 * 3 / 2 + 2 * 3 + 8),
        c"width * height <= RESTORATION_UNITPELS_MAX",
        c"upstream/aom/av1/common/restoration.c",
        870,
        c"av1_apply_selfguided_restoration_c"
    );
    let ret = av1_selfguided_restoration_c(
        dat8, width, height, stride, flt0, flt1, width, eps, bit_depth, highbd,
    );
    if ret != 0 {
        return ret;
    }
    let params = &av1_sgr_params[eps as usize];
    let xq = decode_xq_safe(&[*xqd, *xqd.add(1)], params);
    let has_r0 = params.r[0] > 0;
    let has_r1 = params.r[1] > 0;
    let w = width as usize;
    let h = height as usize;
    let stride = stride as isize;
    let dst_stride = dst_stride as isize;

    if highbd != 0 {
        let dat16 = CONVERT_TO_SHORTPTR(dat8);
        let dst16 = CONVERT_TO_SHORTPTR(dst8);
        for i in 0..h {
            let dat_row = core::slice::from_raw_parts(dat16.offset(i as isize * stride), w);
            let dst_row = core::slice::from_raw_parts_mut(
                dst16
                    .offset(i as isize * dst_stride)
                    .cast::<MaybeUninit<u16>>(),
                w,
            );
            let f0 = if has_r0 {
                core::slice::from_raw_parts(flt0.add(i * w), w)
            } else {
                &[]
            };
            let f1 = if has_r1 {
                core::slice::from_raw_parts(flt1.add(i * w), w)
            } else {
                &[]
            };
            sgr_combine_row_u16(dat_row, f0, f1, dst_row, has_r0, has_r1, xq, bit_depth);
        }
    } else {
        for i in 0..h {
            let dat_row = core::slice::from_raw_parts(dat8.offset(i as isize * stride), w);
            let dst_row = core::slice::from_raw_parts_mut(
                dst8.offset(i as isize * dst_stride)
                    .cast::<MaybeUninit<u8>>(),
                w,
            );
            let f0 = if has_r0 {
                core::slice::from_raw_parts(flt0.add(i * w), w)
            } else {
                &[]
            };
            let f1 = if has_r1 {
                core::slice::from_raw_parts(flt1.add(i * w), w)
            } else {
                &[]
            };
            sgr_combine_row_u8(dat_row, f0, f1, dst_row, has_r0, has_r1, xq, bit_depth);
        }
    }
    0
}

// SAFETY: caller guarantees `rui` is valid, `src` and `dst` cover the stripe
// with restoration borders at `src_stride`/`dst_stride`, and
// `av1_wiener_convolve_add_src` RTCD pointer is initialized.
unsafe extern "C-unwind" fn wiener_filter_stripe(
    rui: *const RestorationUnitInfo,
    stripe_width: i32,
    stripe_height: i32,
    procunit_width: i32,
    src: *const u8,
    src_stride: i32,
    dst: *mut u8,
    dst_stride: i32,
    _tmpbuf: *mut i32,
    bit_depth: i32,
    _error_info: *mut aom_internal_error_info,
) {
    c_assert!(
        bit_depth == 8,
        c"bit_depth == 8",
        c"upstream/aom/av1/common/restoration.c",
        398,
        c"wiener_filter_stripe"
    );
    let conv_params = get_conv_params_wiener(8);
    let hfilter = (&raw const (*rui).wiener_info.hfilter).cast::<i16>();
    let vfilter = (&raw const (*rui).wiener_info.vfilter).cast::<i16>();
    let mut j = 0;
    while j < stripe_width {
        let w = procunit_width.min((stripe_width - j + 15) & !15);
        av1_wiener_convolve_add_src.expect("non-null function pointer")(
            src.offset(j as isize),
            src_stride as isize,
            dst.offset(j as isize),
            dst_stride as isize,
            hfilter,
            16,
            vfilter,
            16,
            w,
            stripe_height,
            &conv_params,
        );
        j += procunit_width;
    }
}

// SAFETY: caller guarantees `rui`, `src`, `dst`, `tmpbuf`, and `error_info`
// satisfy `av1_apply_selfguided_restoration` for 8-bit input.
unsafe extern "C-unwind" fn sgrproj_filter_stripe(
    rui: *const RestorationUnitInfo,
    stripe_width: i32,
    stripe_height: i32,
    procunit_width: i32,
    src: *const u8,
    src_stride: i32,
    dst: *mut u8,
    dst_stride: i32,
    tmpbuf: *mut i32,
    bit_depth: i32,
    error_info: *mut aom_internal_error_info,
) {
    c_assert!(
        bit_depth == 8,
        c"bit_depth == 8",
        c"upstream/aom/av1/common/restoration.c",
        911,
        c"sgrproj_filter_stripe"
    );
    let ep = (*rui).sgrproj_info.ep;
    let xqd = (&raw const (*rui).sgrproj_info.xqd).cast::<i32>();
    let mut j = 0;
    while j < stripe_width {
        let w = procunit_width.min(stripe_width - j);
        if av1_apply_selfguided_restoration.expect("non-null function pointer")(
            src.offset(j as isize),
            w,
            stripe_height,
            src_stride,
            ep,
            xqd,
            dst.offset(j as isize),
            dst_stride,
            tmpbuf,
            bit_depth,
            0,
        ) != 0
        {
            aom_internal_error(
                error_info,
                AOM_CODEC_MEM_ERROR,
                b"Error allocating buffer in av1_apply_selfguided_restoration\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
        j += procunit_width;
    }
}

// SAFETY: caller guarantees `rui` is valid, `src8` and `dst8` are
// `CONVERT_TO_BYTEPTR`-encoded `u16` stripe buffers, and
// `av1_highbd_wiener_convolve_add_src` RTCD pointer is initialized.
unsafe extern "C-unwind" fn wiener_filter_stripe_highbd(
    rui: *const RestorationUnitInfo,
    stripe_width: i32,
    stripe_height: i32,
    procunit_width: i32,
    src8: *const u8,
    src_stride: i32,
    dst8: *mut u8,
    dst_stride: i32,
    _tmpbuf: *mut i32,
    bit_depth: i32,
    _error_info: *mut aom_internal_error_info,
) {
    let conv_params = get_conv_params_wiener(bit_depth);
    let hfilter = (&raw const (*rui).wiener_info.hfilter).cast::<i16>();
    let vfilter = (&raw const (*rui).wiener_info.vfilter).cast::<i16>();
    let src16 = CONVERT_TO_SHORTPTR(src8);
    let dst16 = CONVERT_TO_SHORTPTR(dst8);
    let mut j = 0;
    while j < stripe_width {
        let w = procunit_width.min((stripe_width - j + 15) & !15);
        av1_highbd_wiener_convolve_add_src.expect("non-null function pointer")(
            convert_to_byteptr(src16.offset(j as isize)),
            src_stride as isize,
            convert_to_byteptr(dst16.offset(j as isize)),
            dst_stride as isize,
            hfilter,
            16,
            vfilter,
            16,
            w,
            stripe_height,
            &conv_params,
            bit_depth,
        );
        j += procunit_width;
    }
}

// SAFETY: caller guarantees `rui`, `src8`/`dst8` (`CONVERT_TO_BYTEPTR`-encoded
// `u16` buffers), `tmpbuf`, and `error_info` satisfy
// `av1_apply_selfguided_restoration` for highbd input.
unsafe extern "C-unwind" fn sgrproj_filter_stripe_highbd(
    rui: *const RestorationUnitInfo,
    stripe_width: i32,
    stripe_height: i32,
    procunit_width: i32,
    src8: *const u8,
    src_stride: i32,
    dst8: *mut u8,
    dst_stride: i32,
    tmpbuf: *mut i32,
    bit_depth: i32,
    error_info: *mut aom_internal_error_info,
) {
    let ep = (*rui).sgrproj_info.ep;
    let xqd = (&raw const (*rui).sgrproj_info.xqd).cast::<i32>();
    let src16 = CONVERT_TO_SHORTPTR(src8);
    let dst16 = CONVERT_TO_SHORTPTR(dst8);
    let mut j = 0;
    while j < stripe_width {
        let w = procunit_width.min(stripe_width - j);
        if av1_apply_selfguided_restoration.expect("non-null function pointer")(
            convert_to_byteptr(src16.offset(j as isize)),
            w,
            stripe_height,
            src_stride,
            ep,
            xqd,
            convert_to_byteptr(dst16.offset(j as isize)),
            dst_stride,
            tmpbuf,
            bit_depth,
            1,
        ) != 0
        {
            aom_internal_error(
                error_info,
                AOM_CODEC_MEM_ERROR,
                b"Error allocating buffer in av1_apply_selfguided_restoration\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
        j += procunit_width;
    }
}

static stripe_filters: [stripe_filter_fun; 4] = [
    Some(wiener_filter_stripe),
    Some(sgrproj_filter_stripe),
    Some(wiener_filter_stripe_highbd),
    Some(sgrproj_filter_stripe_highbd),
];

// SAFETY: caller guarantees `limits`, `rui`, `rsb`, `rlbs`, `tmpbuf`,
// `error_info`, and `data8`/`dst8` (`CONVERT_TO_BYTEPTR`-encoded when
// `highbd != 0`) are valid for this restoration unit, and `rlbs`/`tmpbuf` and
// the destination unit region are exclusively owned by this thread.
pub unsafe extern "C-unwind" fn av1_loop_restoration_filter_unit(
    limits: *const RestorationTileLimits,
    rui: *const RestorationUnitInfo,
    rsb: *const RestorationStripeBoundaries,
    rlbs: *mut RestorationLineBuffers,
    _plane_w: i32,
    plane_h: i32,
    ss_x: i32,
    ss_y: i32,
    highbd: i32,
    bit_depth: i32,
    data8: *mut u8,
    stride: i32,
    dst8: *mut u8,
    dst_stride: i32,
    tmpbuf: *mut i32,
    optimized_lr: i32,
    error_info: *mut aom_internal_error_info,
) {
    let lim = *limits;
    let unit_rtype = (*rui).restoration_type;
    let unit_h = lim.v_end - lim.v_start;
    let unit_w = lim.h_end - lim.h_start;
    let tl_src_off = lim.v_start as isize * stride as isize + lim.h_start as isize;
    let tl_dst_off = lim.v_start as isize * dst_stride as isize + lim.h_start as isize;

    if unit_rtype as u32 == RESTORE_NONE as u32 {
        if highbd != 0 {
            copy_rest_unit_raw::<u16>(
                unit_w,
                unit_h,
                CONVERT_TO_SHORTPTR(data8).offset(tl_src_off),
                stride,
                CONVERT_TO_SHORTPTR(dst8).offset(tl_dst_off),
                dst_stride,
            );
        } else {
            copy_rest_unit_raw::<u8>(
                unit_w,
                unit_h,
                data8.offset(tl_src_off),
                stride,
                dst8.offset(tl_dst_off),
                dst_stride,
            );
        }
        return;
    }

    let filter_idx = 2 * highbd + i32::from(unit_rtype as u32 == RESTORE_SGRPROJ as u32);
    c_assert!(
        filter_idx < 4,
        c"filter_idx < NUM_STRIPE_FILTERS",
        c"upstream/aom/av1/common/restoration.c",
        1009,
        c"av1_loop_restoration_filter_unit"
    );
    let stripe_filter = stripe_filters[filter_idx as usize].expect("non-null function pointer");
    let procunit_width = RESTORATION_PROC_UNIT_SIZE >> ss_x;
    let full_stripe_height = RESTORATION_PROC_UNIT_SIZE >> ss_y;
    let runit_offset = RESTORATION_UNIT_OFFSET >> ss_y;
    let mut remaining_stripes = lim;
    let mut i = 0;
    while i < unit_h {
        remaining_stripes.v_start = lim.v_start + i;
        let (copy_above, copy_below) =
            get_stripe_boundary_info_safe(remaining_stripes.v_start, plane_h, ss_y);
        let frame_stripe = (remaining_stripes.v_start + runit_offset) / full_stripe_height;
        let rsb_row = RESTORATION_CTX_VERT * frame_stripe;
        let nominal_stripe_height =
            full_stripe_height - if frame_stripe == 0 { runit_offset } else { 0 };
        let h = nominal_stripe_height.min(remaining_stripes.v_end - remaining_stripes.v_start);

        setup_processing_stripe_boundary(
            &remaining_stripes,
            rsb,
            rsb_row,
            highbd,
            h,
            data8,
            stride,
            rlbs,
            copy_above,
            copy_below,
            optimized_lr,
        );

        let (stripe_src, stripe_dst) = if highbd != 0 {
            (
                convert_to_byteptr(
                    CONVERT_TO_SHORTPTR(data8).offset(tl_src_off + i as isize * stride as isize),
                ),
                convert_to_byteptr(
                    CONVERT_TO_SHORTPTR(dst8).offset(tl_dst_off + i as isize * dst_stride as isize),
                ),
            )
        } else {
            (
                data8.offset(tl_src_off + i as isize * stride as isize),
                dst8.offset(tl_dst_off + i as isize * dst_stride as isize),
            )
        };
        stripe_filter(
            rui,
            unit_w,
            h,
            procunit_width,
            stripe_src,
            stride,
            stripe_dst,
            dst_stride,
            tmpbuf,
            bit_depth,
            error_info,
        );

        restore_processing_stripe_boundary(
            &remaining_stripes,
            rlbs,
            highbd,
            h,
            data8,
            stride,
            copy_above,
            copy_below,
            optimized_lr,
        );
        i += h;
    }
}

// SAFETY: caller guarantees `priv_0` points to a valid `FilterFrameCtxt` and
// `limits`, `tmpbuf`, `rlbs`, and `error_info` satisfy
// `av1_loop_restoration_filter_unit` for `rest_unit_idx`.
unsafe extern "C-unwind" fn filter_frame_on_unit(
    limits: *const RestorationTileLimits,
    rest_unit_idx: i32,
    priv_0: *mut core::ffi::c_void,
    tmpbuf: *mut i32,
    rlbs: *mut RestorationLineBuffers,
    error_info: *mut aom_internal_error_info,
) {
    let ctxt = priv_0 as *const FilterFrameCtxt;
    let rsi = (*ctxt).rsi;
    av1_loop_restoration_filter_unit(
        limits,
        (*rsi).unit_info.offset(rest_unit_idx as isize),
        &raw const (*rsi).boundaries,
        rlbs,
        (*ctxt).plane_w,
        (*ctxt).plane_h,
        (*ctxt).ss_x,
        (*ctxt).ss_y,
        (*ctxt).highbd,
        (*ctxt).bit_depth,
        (*ctxt).data8,
        (*ctxt).data_stride,
        (*ctxt).dst8,
        (*ctxt).dst_stride,
        tmpbuf,
        (*rsi).optimized_lr,
        error_info,
    );
}

// SAFETY: caller guarantees `lr_ctxt`, `frame`, and `cm` are valid pointers
// with `cm.seq_params` and `cm.error` initialized.
pub unsafe extern "C-unwind" fn av1_loop_restoration_filter_frame_init(
    lr_ctxt: *mut AV1LrStruct,
    frame: *mut YV12_BUFFER_CONFIG,
    cm: *mut AV1_COMMON,
    optimized_lr: i32,
    num_planes: i32,
) {
    let seq_params = (*cm).seq_params;
    let bit_depth = (*seq_params).bit_depth as i32;
    let highbd = i32::from((*seq_params).use_highbitdepth);
    let dst = &raw mut (*cm).rst_frame;
    (*lr_ctxt).dst = dst;
    let frame_width = (*frame).c2rust_unnamed_1.crop_widths[0];
    let frame_height = (*frame).c2rust_unnamed_2.crop_heights[0];
    if aom_realloc_frame_buffer(
        dst,
        frame_width,
        frame_height,
        (*seq_params).subsampling_x,
        (*seq_params).subsampling_y,
        highbd,
        AOM_RESTORATION_FRAME_BORDER,
        (*cm).features.byte_alignment,
        core::ptr::null_mut(),
        None,
        core::ptr::null_mut(),
        false,
        0,
    ) != AOM_CODEC_OK as i32
    {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_MEM_ERROR,
            b"Failed to allocate restoration dst buffer\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    (*lr_ctxt).on_rest_unit = Some(filter_frame_on_unit);
    (*lr_ctxt).frame = frame;
    for plane in 0..num_planes {
        let rsi = (&raw mut (*cm).rst_info)
            .cast::<RestorationInfo>()
            .offset(plane as isize);
        let rtype = (*rsi).frame_restoration_type;
        (*rsi).optimized_lr = optimized_lr;
        let lr_plane_ctxt = (&raw mut (*lr_ctxt).ctxt)
            .cast::<FilterFrameCtxt>()
            .offset(plane as isize);
        (*lr_plane_ctxt).rsi = rsi;
        if rtype as u32 != RESTORE_NONE as u32 {
            let is_uv = i32::from(plane > 0);
            let mut plane_w = 0;
            let mut plane_h = 0;
            av1_get_upsampled_plane_size(cm, is_uv, &raw mut plane_w, &raw mut plane_h);
            c_assert!(
                plane_w == (*frame).c2rust_unnamed_1.crop_widths[is_uv as usize],
                c"plane_w == frame->crop_widths[is_uv]",
                c"upstream/aom/av1/common/restoration.c",
                1105,
                c"av1_loop_restoration_filter_frame_init"
            );
            c_assert!(
                plane_h == (*frame).c2rust_unnamed_2.crop_heights[is_uv as usize],
                c"plane_h == frame->crop_heights[is_uv]",
                c"upstream/aom/av1/common/restoration.c",
                1106,
                c"av1_loop_restoration_filter_frame_init"
            );
            av1_extend_frame(
                (*frame).c2rust_unnamed_4.buffers[plane as usize],
                plane_w,
                plane_h,
                (*frame).c2rust_unnamed_3.strides[is_uv as usize],
                RESTORATION_BORDER,
                RESTORATION_BORDER,
                highbd,
            );
            (*lr_plane_ctxt).ss_x = i32::from(is_uv != 0 && (*seq_params).subsampling_x != 0);
            (*lr_plane_ctxt).ss_y = i32::from(is_uv != 0 && (*seq_params).subsampling_y != 0);
            (*lr_plane_ctxt).plane_w = plane_w;
            (*lr_plane_ctxt).plane_h = plane_h;
            (*lr_plane_ctxt).highbd = highbd;
            (*lr_plane_ctxt).bit_depth = bit_depth;
            (*lr_plane_ctxt).data8 = (*frame).c2rust_unnamed_4.buffers[plane as usize];
            (*lr_plane_ctxt).dst8 = (*dst).c2rust_unnamed_4.buffers[plane as usize];
            (*lr_plane_ctxt).data_stride = (*frame).c2rust_unnamed_3.strides[is_uv as usize];
            (*lr_plane_ctxt).dst_stride = (*dst).c2rust_unnamed_3.strides[is_uv as usize];
        }
    }
}

// SAFETY: caller guarantees `frame`, `cm`, and `lr_ctxt` (pointing to a valid
// `AV1LrStruct`) are valid and `cm.features.all_lossless` is false.
pub unsafe extern "C-unwind" fn av1_loop_restoration_filter_frame(
    frame: *mut YV12_BUFFER_CONFIG,
    cm: *mut AV1_COMMON,
    optimized_lr: i32,
    lr_ctxt: *mut core::ffi::c_void,
) {
    static COPY_FUNS: [copy_fun; 3] = [
        Some(aom_yv12_partial_coloc_copy_y_c),
        Some(aom_yv12_partial_coloc_copy_u_c),
        Some(aom_yv12_partial_coloc_copy_v_c),
    ];
    c_assert!(
        !(*cm).features.all_lossless,
        c"!cm->features.all_lossless",
        c"upstream/aom/av1/common/restoration.c",
        1200,
        c"av1_loop_restoration_filter_frame"
    );
    let num_planes = av1_num_planes(cm);
    let loop_rest_ctxt = lr_ctxt as *mut AV1LrStruct;
    av1_loop_restoration_filter_frame_init(loop_rest_ctxt, frame, cm, optimized_lr, num_planes);

    for plane in 0..num_planes {
        let rsi = (&raw const (*cm).rst_info)
            .cast::<RestorationInfo>()
            .offset(plane as isize);
        if (*rsi).frame_restoration_type as u32 == RESTORE_NONE as u32 {
            continue;
        }
        let hnum_rest_units = (*rsi).horz_units;
        let vnum_rest_units = (*rsi).vert_units;
        let unit_size = (*rsi).restoration_unit_size;
        let is_uv = i32::from(plane > 0);
        let ss_y = i32::from(is_uv != 0 && (*(*cm).seq_params).subsampling_y != 0);
        let ext_size = unit_size * 3 / 2;
        let mut plane_w = 0;
        let mut plane_h = 0;
        av1_get_upsampled_plane_size(cm, is_uv, &raw mut plane_w, &raw mut plane_h);

        let priv_0 = (&raw mut (*loop_rest_ctxt).ctxt)
            .cast::<FilterFrameCtxt>()
            .offset(plane as isize) as *mut core::ffi::c_void;
        let mut y0 = 0;
        let mut i = 0;
        while y0 < plane_h {
            let remaining_h = plane_h - y0;
            let h = if remaining_h < ext_size {
                remaining_h
            } else {
                unit_size
            };
            let voffset = RESTORATION_UNIT_OFFSET >> ss_y;
            let v_end = y0 + h;
            c_assert!(
                v_end <= plane_h,
                c"limits.v_end <= plane_h",
                c"upstream/aom/av1/common/restoration.c",
                1167,
                c"foreach_rest_unit_in_plane"
            );
            let mut limits = RestorationTileLimits {
                h_start: 0,
                h_end: 0,
                v_start: (y0 - voffset).max(0),
                v_end: if v_end < plane_h {
                    v_end - voffset
                } else {
                    v_end
                },
            };
            av1_foreach_rest_unit_in_row(
                &raw mut limits,
                plane_w,
                (*loop_rest_ctxt).on_rest_unit,
                i,
                unit_size,
                hnum_rest_units,
                vnum_rest_units,
                plane,
                priv_0,
                (*cm).rst_tmpbuf,
                (*cm).rlbs,
                Some(av1_lr_sync_read_dummy),
                Some(av1_lr_sync_write_dummy),
                core::ptr::null_mut(),
                (*cm).error,
            );
            y0 += h;
            i += 1;
        }
    }

    c_assert!(
        num_planes <= 3,
        c"num_planes <= 3",
        c"upstream/aom/av1/common/restoration.c",
        1134,
        c"loop_restoration_copy_planes"
    );
    for plane in 0..num_planes {
        if (*cm).rst_info[plane as usize].frame_restoration_type as u32 != RESTORE_NONE as u32 {
            let lr_plane_ctxt = (&raw const (*loop_rest_ctxt).ctxt)
                .cast::<FilterFrameCtxt>()
                .offset(plane as isize);
            COPY_FUNS[plane as usize].expect("non-null function pointer")(
                (*loop_rest_ctxt).dst,
                (*loop_rest_ctxt).frame,
                0,
                (*lr_plane_ctxt).plane_w,
                0,
                (*lr_plane_ctxt).plane_h,
            );
        }
    }
}

// SAFETY: caller guarantees `limits` is exclusively owned by this thread,
// `on_rest_unit`, `on_sync_read`, and `on_sync_write` are non-null, `tmpbuf`
// and `rlbs` are thread-local scratch buffers, and `lr_sync` (when non-null
// with `num_workers > 1`) has an initialized `job_mutex`.
pub unsafe extern "C-unwind" fn av1_foreach_rest_unit_in_row(
    limits: *mut RestorationTileLimits,
    plane_w: i32,
    on_rest_unit: rest_unit_visitor_t,
    row_number: i32,
    unit_size: i32,
    hnum_rest_units: i32,
    vnum_rest_units: i32,
    plane: i32,
    priv_0: *mut core::ffi::c_void,
    tmpbuf: *mut i32,
    rlbs: *mut RestorationLineBuffers,
    on_sync_read: sync_read_fn_t,
    on_sync_write: sync_write_fn_t,
    lr_sync: *mut AV1LrSyncData,
    error_info: *mut aom_internal_error_info,
) {
    let ext_size = unit_size * 3 / 2;
    let read_fn = on_sync_read.expect("non-null function pointer");
    let write_fn = on_sync_write.expect("non-null function pointer");
    let unit_fn = on_rest_unit.expect("non-null function pointer");
    let mut x0 = 0;
    let mut j = 0;
    while x0 < plane_w {
        let remaining_w = plane_w - x0;
        let w = if remaining_w < ext_size {
            remaining_w
        } else {
            unit_size
        };
        (*limits).h_start = x0;
        (*limits).h_end = x0 + w;
        c_assert!(
            (*limits).h_end <= plane_w,
            c"limits->h_end <= plane_w",
            c"upstream/aom/av1/common/restoration.c",
            1228,
            c"av1_foreach_rest_unit_in_row"
        );
        let unit_idx = row_number * hnum_rest_units + j;
        read_fn(lr_sync as *mut core::ffi::c_void, row_number, j, plane);
        if row_number + 1 < vnum_rest_units {
            read_fn(lr_sync as *mut core::ffi::c_void, row_number + 2, j, plane);
        }
        if !lr_sync.is_null() && (*lr_sync).num_workers > 1 {
            let mutex = (*lr_sync).job_mutex;
            crate::platform::sync_op(crate::platform::SyncOp::MutexLock(mutex));
            let lr_mt_exit = (*lr_sync).lr_mt_exit;
            crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(mutex));
            if lr_mt_exit {
                return;
            }
        }
        unit_fn(limits, unit_idx, priv_0, tmpbuf, rlbs, error_info);
        write_fn(
            lr_sync as *mut core::ffi::c_void,
            row_number,
            j,
            hnum_rest_units,
            plane,
        );
        x0 += w;
        j += 1;
    }
}

pub extern "C-unwind" fn av1_lr_sync_read_dummy(
    _lr_sync: *mut core::ffi::c_void,
    _r: i32,
    _c: i32,
    _plane: i32,
) {
}

pub extern "C-unwind" fn av1_lr_sync_write_dummy(
    _lr_sync: *mut core::ffi::c_void,
    _r: i32,
    _c: i32,
    _sb_cols: i32,
    _plane: i32,
) {
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn compute_lr_corners_in_sb(
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    size: i32,
    horz_units: i32,
    vert_units: i32,
    ss_x: i32,
    ss_y: i32,
    superres_scaled: bool,
    superres_denom: i32,
) -> (i32, i32, i32, i32) {
    let mi_row1 = mi_row + i32::from(mi_size_high[bsize as usize]);
    let mi_col1 = mi_col + i32::from(mi_size_wide[bsize as usize]);
    let mi_size_x = MI_SIZE >> ss_x;
    let mi_size_y = MI_SIZE >> ss_y;
    let (mi_to_num_x, denom_x) = if superres_scaled {
        (mi_size_x * superres_denom, size * SCALE_NUMERATOR)
    } else {
        (mi_size_x, size)
    };
    let mi_to_num_y = mi_size_y;
    let denom_y = size;
    let rnd_x = denom_x - 1;
    let rnd_y = denom_y - 1;
    let c0 = (mi_col * mi_to_num_x + rnd_x) / denom_x;
    let r0 = (mi_row * mi_to_num_y + rnd_y) / denom_y;
    let c1 = ((mi_col1 * mi_to_num_x + rnd_x) / denom_x).min(horz_units);
    let r1 = ((mi_row1 * mi_to_num_y + rnd_y) / denom_y).min(vert_units);
    (c0, c1, r0, r1)
}

// SAFETY: caller guarantees `cm` and `(*cm).seq_params` are valid for reading,
// and `rcol0`, `rcol1`, `rrow0`, `rrow1` are valid writable `i32` pointers.
pub unsafe extern "C-unwind" fn av1_loop_restoration_corners_in_sb(
    cm: *const AV1Common,
    plane: i32,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    rcol0: *mut i32,
    rcol1: *mut i32,
    rrow0: *mut i32,
    rrow1: *mut i32,
) -> i32 {
    c_assert!(
        !rcol0.is_null() && !rcol1.is_null() && !rrow0.is_null() && !rrow1.is_null(),
        c"rcol0 && rcol1 && rrow0 && rrow1",
        c"upstream/aom/av1/common/restoration.c",
        1281,
        c"av1_loop_restoration_corners_in_sb"
    );
    let seq = (*cm).seq_params;
    if bsize != (*seq).sb_size {
        return 0;
    }
    c_assert!(
        !(*cm).features.all_lossless,
        c"!cm->features.all_lossless",
        c"upstream/aom/av1/common/restoration.c",
        1285,
        c"av1_loop_restoration_corners_in_sb"
    );
    let is_uv = plane > 0;
    let rsi = (&raw const (*cm).rst_info)
        .cast::<RestorationInfo>()
        .offset(plane as isize);
    let ss_x = i32::from(is_uv && (*seq).subsampling_x != 0);
    let ss_y = i32::from(is_uv && (*seq).subsampling_y != 0);
    let (c0, c1, r0, r1) = compute_lr_corners_in_sb(
        mi_row,
        mi_col,
        bsize,
        (*rsi).restoration_unit_size,
        (*rsi).horz_units,
        (*rsi).vert_units,
        ss_x,
        ss_y,
        av1_superres_scaled(cm as *const AV1_COMMON) != 0,
        i32::from((*cm).superres_scale_denominator),
    );
    rcol0.write(c0);
    rcol1.write(c1);
    rrow0.write(r0);
    rrow1.write(r1);
    i32::from(c0 < c1 && r0 < r1)
}

// SAFETY: caller guarantees `buf` is aligned for `T` and covers `height`
// initialized rows of `width` `T` at element stride `stride_elems`, surrounded
// by `extend` writable (possibly uninitialized) columns on left and right.
unsafe fn extend_lines_raw<T: Copy>(
    buf: *mut T,
    width: i32,
    height: i32,
    stride_elems: isize,
    extend: i32,
) {
    if width <= 0 || height <= 0 || extend <= 0 {
        return;
    }
    let w = width as usize;
    let ext = extend as usize;
    let ext_isize = extend as isize;
    for i in 0..height as usize {
        let row = buf.offset(i as isize * stride_elems);
        let first = *row;
        let last = *row.add(w - 1);
        let left =
            core::slice::from_raw_parts_mut(row.offset(-ext_isize).cast::<MaybeUninit<T>>(), ext);
        fill_uninit(left, first);
        let right = core::slice::from_raw_parts_mut(row.add(w).cast::<MaybeUninit<T>>(), ext);
        fill_uninit(right, last);
    }
}

// SAFETY: caller guarantees `frame`, `cm`, and `boundaries` are valid and
// `boundaries` has allocated `stripe_boundary_above`/`below` for all stripes.
#[allow(clippy::too_many_arguments)]
unsafe fn save_deblock_boundary_lines(
    frame: *const YV12_BUFFER_CONFIG,
    cm: *const AV1_COMMON,
    plane: i32,
    row: i32,
    stripe: i32,
    use_highbd: i32,
    is_above: bool,
    boundaries: *mut RestorationStripeBoundaries,
) {
    let is_uv = usize::from(plane > 0);
    let src_stride_elems = (*frame).c2rust_unnamed_3.strides[is_uv];
    let bdry_stride_elems = (*boundaries).stripe_boundary_stride;
    let bdry_buf = if is_above {
        (*boundaries).stripe_boundary_above
    } else {
        (*boundaries).stripe_boundary_below
    };
    let lines_to_save = 2.min((*frame).c2rust_unnamed_2.crop_heights[is_uv] - row);
    c_assert!(
        lines_to_save == 1 || lines_to_save == 2,
        c"lines_to_save == 1 || lines_to_save == 2",
        c"upstream/aom/av1/common/restoration.c",
        1377,
        c"save_deblock_boundary_lines"
    );

    let superres = av1_superres_scaled(cm) != 0;
    let ss_x = i32::from(is_uv != 0 && (*(*cm).seq_params).subsampling_x != 0);
    let upscaled_width = if superres {
        ((*cm).superres_upscaled_width + ss_x) >> ss_x
    } else {
        (*frame).c2rust_unnamed_1.crop_widths[is_uv]
    };
    let bdry_row_off = (RESTORATION_CTX_VERT * stripe) as isize * bdry_stride_elems as isize
        + RESTORATION_EXTRA_HORZ as isize;

    if use_highbd != 0 {
        let src16 = CONVERT_TO_SHORTPTR((*frame).c2rust_unnamed_4.buffers[plane as usize])
            .offset(row as isize * src_stride_elems as isize);
        let bdry16 = bdry_buf.cast::<u16>().offset(bdry_row_off);
        if superres {
            av1_upscale_normative_rows(
                cm,
                convert_to_byteptr(src16),
                src_stride_elems,
                convert_to_byteptr(bdry16),
                bdry_stride_elems,
                plane,
                lines_to_save,
            );
        } else {
            copy_rest_unit_raw::<u16>(
                upscaled_width,
                lines_to_save,
                src16,
                src_stride_elems,
                bdry16,
                bdry_stride_elems,
            );
        }
        if lines_to_save == 1 {
            let r0 = core::slice::from_raw_parts(bdry16, upscaled_width as usize);
            let r1 = core::slice::from_raw_parts_mut(
                bdry16
                    .offset(bdry_stride_elems as isize)
                    .cast::<MaybeUninit<u16>>(),
                upscaled_width as usize,
            );
            copy_slice_to_uninit(r0, r1);
        }
        extend_lines_raw::<u16>(
            bdry16,
            upscaled_width,
            RESTORATION_CTX_VERT,
            bdry_stride_elems as isize,
            RESTORATION_EXTRA_HORZ,
        );
    } else {
        let src8 = (*frame).c2rust_unnamed_4.buffers[plane as usize]
            .offset(row as isize * src_stride_elems as isize);
        let bdry8 = bdry_buf.offset(bdry_row_off);
        if superres {
            av1_upscale_normative_rows(
                cm,
                src8,
                src_stride_elems,
                bdry8,
                bdry_stride_elems,
                plane,
                lines_to_save,
            );
        } else {
            copy_rest_unit_raw::<u8>(
                upscaled_width,
                lines_to_save,
                src8,
                src_stride_elems,
                bdry8,
                bdry_stride_elems,
            );
        }
        if lines_to_save == 1 {
            let r0 = core::slice::from_raw_parts(bdry8, upscaled_width as usize);
            let r1 = core::slice::from_raw_parts_mut(
                bdry8
                    .offset(bdry_stride_elems as isize)
                    .cast::<MaybeUninit<u8>>(),
                upscaled_width as usize,
            );
            copy_slice_to_uninit(r0, r1);
        }
        extend_lines_raw::<u8>(
            bdry8,
            upscaled_width,
            RESTORATION_CTX_VERT,
            bdry_stride_elems as isize,
            RESTORATION_EXTRA_HORZ,
        );
    }
}

// SAFETY: caller guarantees `frame`, `cm`, and `boundaries` are valid and
// `boundaries` has allocated `stripe_boundary_above`/`below` for all stripes.
#[allow(clippy::too_many_arguments)]
unsafe fn save_cdef_boundary_lines(
    frame: *const YV12_BUFFER_CONFIG,
    cm: *const AV1_COMMON,
    plane: i32,
    row: i32,
    stripe: i32,
    use_highbd: i32,
    is_above: bool,
    boundaries: *mut RestorationStripeBoundaries,
) {
    let is_uv = usize::from(plane > 0);
    let src_stride_elems = (*frame).c2rust_unnamed_3.strides[is_uv];
    let bdry_stride_elems = (*boundaries).stripe_boundary_stride;
    let bdry_buf = if is_above {
        (*boundaries).stripe_boundary_above
    } else {
        (*boundaries).stripe_boundary_below
    };
    let src_width = (*frame).c2rust_unnamed_1.crop_widths[is_uv];
    let ss_x = i32::from(is_uv != 0 && (*(*cm).seq_params).subsampling_x != 0);
    let upscaled_width = if av1_superres_scaled(cm) != 0 {
        ((*cm).superres_upscaled_width + ss_x) >> ss_x
    } else {
        src_width
    };
    let bdry_row_off = (RESTORATION_CTX_VERT * stripe) as isize * bdry_stride_elems as isize
        + RESTORATION_EXTRA_HORZ as isize;
    let w = upscaled_width as usize;

    if use_highbd != 0 {
        let src16 = CONVERT_TO_SHORTPTR((*frame).c2rust_unnamed_4.buffers[plane as usize])
            .offset(row as isize * src_stride_elems as isize);
        let bdry16 = bdry_buf.cast::<u16>().offset(bdry_row_off);
        let src_row = core::slice::from_raw_parts(src16, w);
        for i in 0..RESTORATION_CTX_VERT as isize {
            let dst_row = core::slice::from_raw_parts_mut(
                bdry16
                    .offset(i * bdry_stride_elems as isize)
                    .cast::<MaybeUninit<u16>>(),
                w,
            );
            copy_slice_to_uninit(src_row, dst_row);
        }
        extend_lines_raw::<u16>(
            bdry16,
            upscaled_width,
            RESTORATION_CTX_VERT,
            bdry_stride_elems as isize,
            RESTORATION_EXTRA_HORZ,
        );
    } else {
        let src8 = (*frame).c2rust_unnamed_4.buffers[plane as usize]
            .offset(row as isize * src_stride_elems as isize);
        let bdry8 = bdry_buf.offset(bdry_row_off);
        let src_row = core::slice::from_raw_parts(src8, w);
        for i in 0..RESTORATION_CTX_VERT as isize {
            let dst_row = core::slice::from_raw_parts_mut(
                bdry8
                    .offset(i * bdry_stride_elems as isize)
                    .cast::<MaybeUninit<u8>>(),
                w,
            );
            copy_slice_to_uninit(src_row, dst_row);
        }
        extend_lines_raw::<u8>(
            bdry8,
            upscaled_width,
            RESTORATION_CTX_VERT,
            bdry_stride_elems as isize,
            RESTORATION_EXTRA_HORZ,
        );
    }
}

// SAFETY: caller guarantees `frame` and `cm` are valid with allocated
// restoration stripe boundary buffers for all active planes.
pub unsafe extern "C-unwind" fn av1_loop_restoration_save_boundary_lines(
    frame: *const YV12_BUFFER_CONFIG,
    cm: *mut AV1_COMMON,
    after_cdef: i32,
) {
    let num_planes = av1_num_planes(cm);
    let use_highbd = i32::from((*(*cm).seq_params).use_highbitdepth);
    for plane in 0..num_planes {
        let is_uv = i32::from(plane > 0);
        let ss_y = i32::from(is_uv != 0 && (*(*cm).seq_params).subsampling_y != 0);
        let stripe_height = RESTORATION_PROC_UNIT_SIZE >> ss_y;
        let stripe_off = RESTORATION_UNIT_OFFSET >> ss_y;
        let mut plane_w = 0;
        let mut plane_h = 0;
        av1_get_upsampled_plane_size(cm, is_uv, &raw mut plane_w, &raw mut plane_h);
        let boundaries = &raw mut (*(&raw mut (*cm).rst_info)
            .cast::<RestorationInfo>()
            .offset(plane as isize))
        .boundaries;
        let plane_height = ((*cm).height + ((1 << ss_y) >> 1)) >> ss_y;
        let mut stripe_idx = 0;
        loop {
            let y0 = (stripe_idx * stripe_height - stripe_off).max(0);
            if y0 >= plane_h {
                break;
            }
            let y1 = ((stripe_idx + 1) * stripe_height - stripe_off).min(plane_h);
            let use_deblock_above = stripe_idx > 0;
            let use_deblock_below = y1 < plane_height;
            if after_cdef == 0 {
                if use_deblock_above {
                    save_deblock_boundary_lines(
                        frame,
                        cm,
                        plane,
                        y0 - RESTORATION_CTX_VERT,
                        stripe_idx,
                        use_highbd,
                        true,
                        boundaries,
                    );
                }
                if use_deblock_below {
                    save_deblock_boundary_lines(
                        frame, cm, plane, y1, stripe_idx, use_highbd, false, boundaries,
                    );
                }
            } else {
                if !use_deblock_above {
                    save_cdef_boundary_lines(
                        frame, cm, plane, y0, stripe_idx, use_highbd, true, boundaries,
                    );
                }
                if !use_deblock_below {
                    save_cdef_boundary_lines(
                        frame,
                        cm,
                        plane,
                        y1 - 1,
                        stripe_idx,
                        use_highbd,
                        false,
                        boundaries,
                    );
                }
            }
            stripe_idx += 1;
        }
    }
}

#[inline]
fn set_default_sgrproj_safe(sgrproj_info: &mut SgrprojInfo) {
    sgrproj_info.xqd[0] = (SGRPROJ_PRJ_MIN0 + SGRPROJ_PRJ_MAX0) / 2;
    sgrproj_info.xqd[1] = (SGRPROJ_PRJ_MIN1 + SGRPROJ_PRJ_MAX1) / 2;
}

#[inline]
fn set_default_wiener_safe(wiener_info: &mut WienerInfo) {
    let t0 = WIENER_FILT_TAP0_MIDV as i16;
    let t1 = WIENER_FILT_TAP1_MIDV as i16;
    let t2 = WIENER_FILT_TAP2_MIDV as i16;
    let center =
        (-2 * (WIENER_FILT_TAP2_MIDV + WIENER_FILT_TAP1_MIDV + WIENER_FILT_TAP0_MIDV)) as i16;
    let filter = [t0, t1, t2, center, t2, t1, t0];
    for (i, &val) in filter.iter().enumerate() {
        wiener_info.hfilter[i] = val;
        wiener_info.vfilter[i] = val;
    }
}

// SAFETY: caller guarantees `sgrproj_info` points to a valid writable
// `SgrprojInfo`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn set_default_sgrproj(sgrproj_info: *mut SgrprojInfo) {
    set_default_sgrproj_safe(&mut *sgrproj_info);
}

// SAFETY: caller guarantees `wiener_info` points to a valid writable
// `WienerInfo`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn set_default_wiener(wiener_info: *mut WienerInfo) {
    set_default_wiener_safe(&mut *wiener_info);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lr_unit_count_decode_xq_and_defaults() {
        assert_eq!(av1_lr_count_units(64, 64), 1);
        assert_eq!(av1_lr_count_units(64, 95), 1);
        assert_eq!(av1_lr_count_units(64, 96), 2);
        assert_eq!(av1_lr_count_units(64, 256), 4);

        let mut xq = [0i32; 2];
        let xqd = [12i32, -8];
        // SAFETY: `xqd` and `xq` each hold 2 `i32` elements.
        unsafe {
            av1_decode_xq(xqd.as_ptr(), xq.as_mut_ptr(), &raw const av1_sgr_params[0]);
        }
        assert_eq!(xq[0], 12);
        assert_eq!(xq[1], (1 << SGRPROJ_PRJ_BITS) - 12 - (-8));

        // SAFETY: zero-initialized POD `WienerInfo`.
        let mut wiener: WienerInfo = unsafe { core::mem::zeroed() };
        let mut sgr = SgrprojInfo { ep: 0, xqd: [0; 2] };
        // SAFETY: `wiener` and `sgr` are valid mutable locals.
        unsafe {
            set_default_wiener(&raw mut wiener);
            set_default_sgrproj(&raw mut sgr);
        }
        assert_eq!(wiener.hfilter[..7], wiener.vfilter[..7]);
        assert_eq!(
            wiener.hfilter[..7]
                .iter()
                .map(|&v| i32::from(v))
                .sum::<i32>(),
            0
        );
        assert_eq!(sgr.xqd[0], (SGRPROJ_PRJ_MIN0 + SGRPROJ_PRJ_MAX0) / 2);
    }

    #[test]
    fn extend_frame_8bit_and_highbd_positive_and_negative_stride() {
        const W: usize = 6;
        const H: usize = 4;
        const BH: usize = 3;
        const BV: usize = 3;
        const STRIDE: usize = W + 2 * BH;

        let mut buf_pos = [0u8; (H + 2 * BV) * STRIDE];
        let mut buf_neg = [0u8; (H + 2 * BV) * STRIDE];
        for r in 0..H {
            for c in 0..W {
                let v = (r * 17 + c * 5 + 11) as u8;
                buf_pos[(BV + r) * STRIDE + BH + c] = v;
                buf_neg[(BV + H - 1 - r) * STRIDE + BH + c] = v;
            }
        }
        // SAFETY: both buffers have `BH` horizontal and `BV` vertical border elements around
        // `H x W`.
        unsafe {
            av1_extend_frame(
                buf_pos.as_mut_ptr().add(BV * STRIDE + BH),
                W as i32,
                H as i32,
                STRIDE as i32,
                BH as i32,
                BV as i32,
                0,
            );
            av1_extend_frame(
                buf_neg.as_mut_ptr().add((BV + H - 1) * STRIDE + BH),
                W as i32,
                H as i32,
                -(STRIDE as i32),
                BH as i32,
                BV as i32,
                0,
            );
        }
        for r in 0..(H + 2 * BV) {
            for c in 0..STRIDE {
                assert_eq!(
                    buf_pos[r * STRIDE + c],
                    buf_neg[(H + 2 * BV - 1 - r) * STRIDE + c]
                );
            }
        }
        // Verify corner replication matches (0, 0) pixel.
        assert_eq!(buf_pos[0], buf_pos[BV * STRIDE + BH]);

        // High-bitdepth direct raw helper (Miri-safe).
        let mut buf16 = [0u16; (H + 2 * BV) * STRIDE];
        for r in 0..H {
            for c in 0..W {
                buf16[(BV + r) * STRIDE + BH + c] = (r * 257 + c * 31 + 9) as u16;
            }
        }
        // SAFETY: `buf16` has `BH`/`BV` borders around `H x W`.
        unsafe {
            extend_frame_raw::<u16>(
                buf16.as_mut_ptr().add(BV * STRIDE + BH),
                W as i32,
                H as i32,
                STRIDE as isize,
                BH as i32,
                BV as i32,
            );
        }
        assert_eq!(buf16[0], buf16[BV * STRIDE + BH]);
        assert_eq!(
            buf16[(H + 2 * BV - 1) * STRIDE + STRIDE - 1],
            buf16[(BV + H - 1) * STRIDE + BH + W - 1]
        );
    }

    #[test]
    fn stripe_boundary_setup_and_restore_handle_uninit_rlbs() {
        const W: usize = 8;
        const H: usize = 8;
        const PAD: usize = RESTORATION_EXTRA_HORZ as usize;
        const STRIDE: usize = W + 2 * PAD;
        let limits = RestorationTileLimits {
            h_start: 0,
            h_end: W as i32,
            v_start: RESTORATION_BORDER,
            v_end: RESTORATION_BORDER + H as i32,
        };
        let mut frame = [0u8; (H + 2 * RESTORATION_BORDER as usize) * STRIDE];
        for (i, slot) in frame.iter_mut().enumerate() {
            *slot = ((i * 13 + 7) & 0xff) as u8;
        }
        let orig = frame;
        let mut above = [200u8; 2 * STRIDE];
        let mut below = [210u8; 2 * STRIDE];
        let rsb = RestorationStripeBoundaries {
            stripe_boundary_above: above.as_mut_ptr(),
            stripe_boundary_below: below.as_mut_ptr(),
            stripe_boundary_size: (2 * STRIDE) as i32,
            stripe_boundary_stride: STRIDE as i32,
        };
        for opt in [0, 1] {
            let mut rlbs = MaybeUninit::<RestorationLineBuffers>::uninit();
            // SAFETY: `frame` has `RESTORATION_BORDER` rows above/below and `PAD` columns on each
            // side, `rsb` covers 2 rows of `STRIDE` bytes, and `setup/restore` only touch
            // initialized slices via raw field projections into `rlbs`.
            unsafe {
                let data_base = frame.as_mut_ptr().add(PAD);
                setup_processing_stripe_boundary(
                    &limits,
                    &raw const rsb,
                    0,
                    0,
                    H as i32,
                    data_base,
                    STRIDE as i32,
                    rlbs.as_mut_ptr(),
                    true,
                    true,
                    opt,
                );
                restore_processing_stripe_boundary(
                    &limits,
                    rlbs.as_ptr(),
                    0,
                    H as i32,
                    data_base,
                    STRIDE as i32,
                    true,
                    true,
                    opt,
                );
            }
            assert_eq!(frame, orig, "opt={opt}");
        }
    }

    #[test]
    fn selfguided_restoration_scalar_8bit_dual_and_single_radius_and_negative_stride() {
        const W: usize = 8;
        const H: usize = 8;
        const BH: usize = SGRPROJ_BORDER_HORZ as usize;
        const BV: usize = SGRPROJ_BORDER_VERT as usize;
        const SSTRIDE: usize = 32;

        let mut dat = [0u8; (H + 2 * BV) * SSTRIDE];
        let mut dat_rev = [0u8; (H + 2 * BV) * SSTRIDE];
        for r in 0..(H + 2 * BV) {
            for c in 0..(W + 2 * BH) {
                let v = ((r * 21 + c * 13 + 30) & 0xff) as u8;
                dat[r * SSTRIDE + c] = v;
                dat_rev[(H + 2 * BV - 1 - r) * SSTRIDE + c] = v;
            }
        }

        let xqd = [16i32, -8];
        // eps=0 uses both radii, eps=10 uses only r[1], eps=14 uses only r[0].
        for eps in [0, 10, 14] {
            let mut flt0_pos = [MaybeUninit::<i32>::uninit(); H * W];
            let mut flt1_pos = [MaybeUninit::<i32>::uninit(); H * W];
            let mut flt0_neg = [MaybeUninit::<i32>::uninit(); H * W];
            let mut flt1_neg = [MaybeUninit::<i32>::uninit(); H * W];
            let params = &av1_sgr_params[eps as usize];
            // SAFETY: `dat`/`dat_rev` have `BH`/`BV` borders around `H x W` and `flt0`/`flt1`
            // have `H * W` writable `i32` slots.
            let (rc_pos, rc_neg) = unsafe {
                let rc_pos = av1_selfguided_restoration_c(
                    dat.as_ptr().add(BV * SSTRIDE + BH),
                    W as i32,
                    H as i32,
                    SSTRIDE as i32,
                    flt0_pos.as_mut_ptr().cast(),
                    flt1_pos.as_mut_ptr().cast(),
                    W as i32,
                    eps,
                    8,
                    0,
                );
                let rc_neg = av1_selfguided_restoration_c(
                    dat_rev.as_ptr().add((BV + H - 1) * SSTRIDE + BH),
                    W as i32,
                    H as i32,
                    -(SSTRIDE as i32),
                    flt0_neg.as_mut_ptr().cast(),
                    flt1_neg.as_mut_ptr().cast(),
                    W as i32,
                    eps,
                    8,
                    0,
                );
                (rc_pos, rc_neg)
            };
            assert_eq!(rc_pos, 0);
            assert_eq!(rc_neg, 0);
            let xq = decode_xq_safe(&xqd, params);
            let has_r0 = params.r[0] > 0;
            let has_r1 = params.r[1] > 0;
            for r in 0..H {
                let mut row_pos = [MaybeUninit::<u8>::uninit(); W];
                let mut row_neg = [MaybeUninit::<u8>::uninit(); W];
                // SAFETY: only active filter outputs (where `params.r[k] > 0`) are read.
                unsafe {
                    let f0p = if has_r0 {
                        core::slice::from_raw_parts(flt0_pos.as_ptr().add(r * W).cast::<i32>(), W)
                    } else {
                        &[]
                    };
                    let f1p = if has_r1 {
                        core::slice::from_raw_parts(flt1_pos.as_ptr().add(r * W).cast::<i32>(), W)
                    } else {
                        &[]
                    };
                    let f0n = if has_r0 {
                        core::slice::from_raw_parts(flt0_neg.as_ptr().add(r * W).cast::<i32>(), W)
                    } else {
                        &[]
                    };
                    let f1n = if has_r1 {
                        core::slice::from_raw_parts(flt1_neg.as_ptr().add(r * W).cast::<i32>(), W)
                    } else {
                        &[]
                    };
                    let src_pos = &dat[(BV + r) * SSTRIDE + BH..(BV + r) * SSTRIDE + BH + W];
                    let src_neg = &dat_rev
                        [(BV + H - 1 - r) * SSTRIDE + BH..(BV + H - 1 - r) * SSTRIDE + BH + W];
                    sgr_combine_row_u8(src_pos, f0p, f1p, &mut row_pos, has_r0, has_r1, xq, 8);
                    sgr_combine_row_u8(src_neg, f0n, f1n, &mut row_neg, has_r0, has_r1, xq, 8);
                    for c in 0..W {
                        assert_eq!(
                            row_pos[c].assume_init(),
                            row_neg[c].assume_init(),
                            "eps={eps} r={r} c={c}"
                        );
                    }
                }
            }
        }
    }

    #[cfg(not(miri))]
    #[test]
    fn selfguided_restoration_8bit_dual_and_single_radius_and_negative_stride() {
        // SAFETY: idempotent RTCD table initialization.
        unsafe {
            crate::av1::common::av1_rtcd::av1_rtcd();
        }
        // Width = 16 matches AVX2's 16-pixel batch size so `flt0`/`flt1` reads never overrun
        // past `width * height`; strides >= 32 with guard rows and 32-byte alignment keep
        // AVX2 16-byte stores and over-reads strictly within allocation bounds.
        const W: usize = 16;
        const H: usize = 8;
        const BH: usize = SGRPROJ_BORDER_HORZ as usize;
        const BV: usize = SGRPROJ_BORDER_VERT as usize;
        const SSTRIDE: usize = 48;
        const DSTRIDE: usize = 32;
        const GUARD_ROWS: usize = 2;

        let mut dat = crate::platform::Aligned32([0u8; (H + 2 * BV + 2 * GUARD_ROWS) * SSTRIDE]);
        let mut dat_rev =
            crate::platform::Aligned32([0u8; (H + 2 * BV + 2 * GUARD_ROWS) * SSTRIDE]);
        for r in 0..(H + 2 * BV) {
            for c in 0..(W + 2 * BH) {
                let v = ((r * 21 + c * 13 + 30) & 0xff) as u8;
                dat.0[(GUARD_ROWS + r) * SSTRIDE + c] = v;
                dat_rev.0[(GUARD_ROWS + H + 2 * BV - 1 - r) * SSTRIDE + c] = v;
            }
        }

        let xqd = [16i32, -8];
        // eps=0 uses both radii, eps=10 uses only r[1], eps=14 uses only r[0].
        for eps in [0, 10, 14] {
            let mut tmpbuf = vec![0i32; 2 * RESTORATION_UNITPELS_MAX as usize];
            let mut dst_pos =
                crate::platform::Aligned32([MaybeUninit::<u8>::uninit(); (H + 2) * DSTRIDE]);
            let mut dst_neg =
                crate::platform::Aligned32([MaybeUninit::<u8>::uninit(); (H + 2) * DSTRIDE]);
            // SAFETY: `dat`/`dat_rev` have `BH`/`BV` borders plus guard rows around `H x W`,
            // `tmpbuf` has `2 * RESTORATION_UNITPELS_MAX` `i32` slots, and `dst_pos`/`dst_neg`
            // have `DSTRIDE = 32` (>= 16) with guard rows for AVX2 16-byte stores.
            unsafe {
                let apply_sgr = av1_apply_selfguided_restoration.expect("rtcd initialized");
                assert_eq!(
                    apply_sgr(
                        dat.0.as_ptr().add((GUARD_ROWS + BV) * SSTRIDE + BH),
                        W as i32,
                        H as i32,
                        SSTRIDE as i32,
                        eps,
                        xqd.as_ptr(),
                        dst_pos.0.as_mut_ptr().add(DSTRIDE).cast(),
                        DSTRIDE as i32,
                        tmpbuf.as_mut_ptr(),
                        8,
                        0,
                    ),
                    0
                );
                assert_eq!(
                    apply_sgr(
                        dat_rev
                            .0
                            .as_ptr()
                            .add((GUARD_ROWS + BV + H - 1) * SSTRIDE + BH),
                        W as i32,
                        H as i32,
                        -(SSTRIDE as i32),
                        eps,
                        xqd.as_ptr(),
                        dst_neg.0.as_mut_ptr().add((1 + H - 1) * DSTRIDE).cast(),
                        -(DSTRIDE as i32),
                        tmpbuf.as_mut_ptr(),
                        8,
                        0,
                    ),
                    0
                );
            }
            for r in 0..H {
                for c in 0..W {
                    // SAFETY: initialized by `av1_apply_selfguided_restoration`.
                    let p = unsafe { dst_pos.0[(1 + r) * DSTRIDE + c].assume_init() };
                    let n = unsafe { dst_neg.0[(1 + H - 1 - r) * DSTRIDE + c].assume_init() };
                    assert_eq!(p, n, "eps={eps} r={r} c={c}");
                }
            }
        }
    }
}
