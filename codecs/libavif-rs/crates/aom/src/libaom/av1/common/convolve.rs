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

// Ported from upstream/aom/av1/common/convolve.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom_dsp::aom_convolve::{
    aom_convolve_copy_c, aom_highbd_convolve_copy_c, get_filter_base, get_filter_offset,
    highbd_horz_scalar_product, highbd_vert_scalar_product, horz_scalar_product,
};
use crate::aom_dsp::aom_dsp_common::{clamp, clip_pixel, clip_pixel_highbd};
use crate::av1::common::filter::av1_get_interp_filter_subpel_kernel;
use crate::platform::c_assert;
use crate::types::*;
use libc::memset;

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_convolve_horiz_rs_c"
)]
pub unsafe extern "C-unwind" fn av1_convolve_horiz_rs_c(
    mut src: *const u8,
    src_stride: i32,
    mut dst: *mut u8,
    dst_stride: i32,
    w: i32,
    h: i32,
    x_filters: *const i16,
    x0_qn: i32,
    x_step_qn: i32,
) {
    src = src.offset(-((UPSCALE_NORMATIVE_TAPS / 2 - 1) as isize));
    let mut y: i32 = 0;
    while y < h {
        let mut x_qn: i32 = x0_qn;
        let mut x: i32 = 0;
        while x < w {
            let src_x: *const u8 =
                &*src.offset((x_qn >> RS_SCALE_SUBPEL_BITS) as isize) as *const u8;
            let x_filter_idx: i32 = (x_qn & RS_SCALE_SUBPEL_MASK) >> RS_SCALE_EXTRA_BITS;
            c_assert!(
                x_filter_idx <= (1 << 6) - 1,
                c"x_filter_idx <= RS_SUBPEL_MASK",
                c"upstream/aom/av1/common/convolve.c",
                37,
                c"av1_convolve_horiz_rs_c"
            );
            let x_filter: *const i16 =
                &*x_filters.offset((x_filter_idx * UPSCALE_NORMATIVE_TAPS) as isize) as *const i16;
            let mut sum: i32 = 0;
            let mut k: i32 = 0;
            while k < UPSCALE_NORMATIVE_TAPS {
                sum += *src_x.offset(k as isize) as i32 * *x_filter.offset(k as isize) as i32;
                k += 1;
            }
            *dst.offset(x as isize) = clip_pixel(sum + (1 << 7 >> 1) >> 7);
            x_qn += x_step_qn;
            x += 1;
        }
        src = src.offset(src_stride as isize);
        dst = dst.offset(dst_stride as isize);
        y += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_highbd_convolve_horiz_rs_c"
)]
pub unsafe extern "C-unwind" fn av1_highbd_convolve_horiz_rs_c(
    mut src: *const u16,
    src_stride: i32,
    mut dst: *mut u16,
    dst_stride: i32,
    w: i32,
    h: i32,
    x_filters: *const i16,
    x0_qn: i32,
    x_step_qn: i32,
    bd: i32,
) {
    src = src.offset(-((UPSCALE_NORMATIVE_TAPS / 2 - 1) as isize));
    let mut y: i32 = 0;
    while y < h {
        let mut x_qn: i32 = x0_qn;
        let mut x: i32 = 0;
        while x < w {
            let src_x: *const u16 =
                &*src.offset((x_qn >> RS_SCALE_SUBPEL_BITS) as isize) as *const u16;
            let x_filter_idx: i32 = (x_qn & RS_SCALE_SUBPEL_MASK) >> RS_SCALE_EXTRA_BITS;
            c_assert!(
                x_filter_idx <= (1 << 6) - 1,
                c"x_filter_idx <= RS_SUBPEL_MASK",
                c"upstream/aom/av1/common/convolve.c",
                63,
                c"av1_highbd_convolve_horiz_rs_c"
            );
            let x_filter: *const i16 =
                &*x_filters.offset((x_filter_idx * UPSCALE_NORMATIVE_TAPS) as isize) as *const i16;
            let mut sum: i32 = 0;
            let mut k: i32 = 0;
            while k < UPSCALE_NORMATIVE_TAPS {
                sum += *src_x.offset(k as isize) as i32 * *x_filter.offset(k as isize) as i32;
                k += 1;
            }
            *dst.offset(x as isize) = clip_pixel_highbd(sum + (1 << 7 >> 1) >> 7, bd);
            x_qn += x_step_qn;
            x += 1;
        }
        src = src.offset(src_stride as isize);
        dst = dst.offset(dst_stride as isize);
        y += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_convolve_2d_sr_c")]
pub unsafe extern "C-unwind" fn av1_convolve_2d_sr_c(
    src: *const u8,
    src_stride: i32,
    dst: *mut u8,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_x: *const InterpFilterParams,
    filter_params_y: *const InterpFilterParams,
    subpel_x_qn: i32,
    subpel_y_qn: i32,
    conv_params: *mut ConvolveParams,
) {
    let mut im_block: [i16; 17792] = [0; 17792];
    let im_h: i32 = h + (*filter_params_y).taps as i32 - 1;
    let im_stride: i32 = w;
    c_assert!(
        w <= 1 << 7 && h <= 1 << 7,
        c"w <= MAX_SB_SIZE && h <= MAX_SB_SIZE",
        c"upstream/aom/av1/common/convolve.c",
        87,
        c"av1_convolve_2d_sr_c"
    );
    let fo_vert: i32 = (*filter_params_y).taps as i32 / 2 - 1;
    let fo_horiz: i32 = (*filter_params_x).taps as i32 / 2 - 1;
    let bd: i32 = 8;
    let bits: i32 = FILTER_BITS * 2 - (*conv_params).round_0 - (*conv_params).round_1;
    let src_horiz: *const u8 = src.offset(-((fo_vert * src_stride) as isize));
    let x_filter: *const i16 =
        av1_get_interp_filter_subpel_kernel(filter_params_x, subpel_x_qn & SUBPEL_MASK);
    let mut y: i32 = 0;
    while y < im_h {
        let mut x: i32 = 0;
        while x < w {
            let mut sum: i32 = 1 << bd + FILTER_BITS - 1;
            let mut k: i32 = 0;
            while k < (*filter_params_x).taps as i32 {
                sum = (sum as i32
                    + *x_filter.offset(k as isize) as i32
                        * *src_horiz.offset((y * src_stride + x - fo_horiz + k) as isize) as i32)
                    as i32;
                k += 1;
            }
            c_assert!(
                (*filter_params_x).taps as i32 > 8 || 0 <= sum && sum < 1 << bd + 7 + 1,
                c"filter_params_x->taps > 8 || (0 <= sum && sum < (1 << (bd + FILTER_BITS + 1)))",
                c"upstream/aom/av1/common/convolve.c",
                110,
                c"av1_convolve_2d_sr_c"
            );
            im_block[(y * im_stride + x) as usize] =
                (sum + (1 << (*conv_params).round_0 >> 1) >> (*conv_params).round_0) as i16;
            x += 1;
        }
        y += 1;
    }
    let src_vert: *mut i16 = im_block.as_mut_ptr().offset((fo_vert * im_stride) as isize);
    let y_filter: *const i16 =
        av1_get_interp_filter_subpel_kernel(filter_params_y, subpel_y_qn & SUBPEL_MASK);
    let offset_bits: i32 = bd + 2 * FILTER_BITS - (*conv_params).round_0;
    let mut y_0: i32 = 0;
    while y_0 < h {
        let mut x_0: i32 = 0;
        while x_0 < w {
            let mut sum_0: i32 = 1 << offset_bits;
            let mut k_0: i32 = 0;
            while k_0 < (*filter_params_y).taps as i32 {
                sum_0 = (sum_0 as i32
                    + *y_filter.offset(k_0 as isize) as i32
                        * *src_vert.offset(((y_0 - fo_vert + k_0) * im_stride + x_0) as isize)
                            as i32) as i32;
                k_0 += 1;
            }
            c_assert!(
                (*filter_params_y).taps as i32 > 8 || 0 <= sum_0 && sum_0 < 1 << offset_bits + 2,
                c"filter_params_y->taps > 8 || (0 <= sum && sum < (1 << (offset_bits + 2)))",
                c"upstream/aom/av1/common/convolve.c",
                128,
                c"av1_convolve_2d_sr_c"
            );
            let res: i16 = ((sum_0 + (1 << (*conv_params).round_1 >> 1) >> (*conv_params).round_1)
                - ((1 << offset_bits - (*conv_params).round_1)
                    + (1 << offset_bits - (*conv_params).round_1 - 1)))
                as i16;
            *dst.offset((y_0 * dst_stride + x_0) as isize) =
                clip_pixel(res as i32 + (1 << bits >> 1) >> bits);
            x_0 += 1;
        }
        y_0 += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_convolve_y_sr_c")]
pub unsafe extern "C-unwind" fn av1_convolve_y_sr_c(
    src: *const u8,
    src_stride: i32,
    dst: *mut u8,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_y: *const InterpFilterParams,
    subpel_y_qn: i32,
) {
    let fo_vert: i32 = (*filter_params_y).taps as i32 / 2 - 1;
    let y_filter: *const i16 =
        av1_get_interp_filter_subpel_kernel(filter_params_y, subpel_y_qn & SUBPEL_MASK);
    let mut y: i32 = 0;
    while y < h {
        let mut x: i32 = 0;
        while x < w {
            let mut res: i32 = 0;
            let mut k: i32 = 0;
            while k < (*filter_params_y).taps as i32 {
                res = (res as i32
                    + *y_filter.offset(k as isize) as i32
                        * *src.offset(((y - fo_vert + k) * src_stride + x) as isize) as i32)
                    as i32;
                k += 1;
            }
            *dst.offset((y * dst_stride + x) as isize) =
                clip_pixel(res as i32 + (1 << 7 >> 1) >> 7);
            x += 1;
        }
        y += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_convolve_x_sr_c")]
pub unsafe extern "C-unwind" fn av1_convolve_x_sr_c(
    src: *const u8,
    src_stride: i32,
    dst: *mut u8,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_x: *const InterpFilterParams,
    subpel_x_qn: i32,
    conv_params: *mut ConvolveParams,
) {
    let fo_horiz: i32 = (*filter_params_x).taps as i32 / 2 - 1;
    let bits: i32 = FILTER_BITS - (*conv_params).round_0;
    c_assert!(
        bits >= 0,
        c"bits >= 0",
        c"upstream/aom/av1/common/convolve.c",
        165,
        c"av1_convolve_x_sr_c"
    );
    c_assert!(7 - (*conv_params).round_1 >= 0
            || (*conv_params).round_0 + (*conv_params).round_1 == 2 * 7, c"(FILTER_BITS - conv_params->round_1) >= 0 || ((conv_params->round_0 + conv_params->round_1) == 2 * FILTER_BITS)", c"upstream/aom/av1/common/convolve.c", 167, c"av1_convolve_x_sr_c");
    let x_filter: *const i16 =
        av1_get_interp_filter_subpel_kernel(filter_params_x, subpel_x_qn & SUBPEL_MASK);
    let mut y: i32 = 0;
    while y < h {
        let mut x: i32 = 0;
        while x < w {
            let mut res: i32 = 0;
            let mut k: i32 = 0;
            while k < (*filter_params_x).taps as i32 {
                res = (res as i32
                    + *x_filter.offset(k as isize) as i32
                        * *src.offset((y * src_stride + x - fo_horiz + k) as isize) as i32)
                    as i32;
                k += 1;
            }
            res = res + (1 << (*conv_params).round_0 >> 1) >> (*conv_params).round_0;
            *dst.offset((y * dst_stride + x) as isize) =
                clip_pixel(res as i32 + (1 << bits >> 1) >> bits);
            x += 1;
        }
        y += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_convolve_2d_sr_intrabc_c"
)]
pub unsafe extern "C-unwind" fn av1_convolve_2d_sr_intrabc_c(
    mut src: *const u8,
    src_stride: i32,
    mut dst: *mut u8,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_x: *const InterpFilterParams,
    filter_params_y: *const InterpFilterParams,
    subpel_x_qn: i32,
    subpel_y_qn: i32,
    conv_params: *mut ConvolveParams,
) {
    c_assert!(
        subpel_x_qn == 8,
        c"subpel_x_qn == 8",
        c"upstream/aom/av1/common/convolve.c",
        198,
        c"av1_convolve_2d_sr_intrabc_c"
    );
    c_assert!(
        subpel_y_qn == 8,
        c"subpel_y_qn == 8",
        c"upstream/aom/av1/common/convolve.c",
        199,
        c"av1_convolve_2d_sr_intrabc_c"
    );
    c_assert!(
        (*filter_params_x).taps as i32 == 2 && (*filter_params_y).taps as i32 == 2,
        c"filter_params_x->taps == 2 && filter_params_y->taps == 2",
        c"upstream/aom/av1/common/convolve.c",
        200,
        c"av1_convolve_2d_sr_intrabc_c"
    );
    c_assert!(
        (*conv_params).round_0 + (*conv_params).round_1 == 2 * 7,
        c"(conv_params->round_0 + conv_params->round_1) == 2 * FILTER_BITS",
        c"upstream/aom/av1/common/convolve.c",
        201,
        c"av1_convolve_2d_sr_intrabc_c"
    );
    let mut im_block: [i16; 17792] = [0; 17792];
    let im_h: i32 = h + 1;
    let im_stride: i32 = w;
    c_assert!(
        w <= 1 << 7 && h <= 1 << 7,
        c"w <= MAX_SB_SIZE && h <= MAX_SB_SIZE",
        c"upstream/aom/av1/common/convolve.c",
        211,
        c"av1_convolve_2d_sr_intrabc_c"
    );
    let bd: i32 = 8;
    let mut im: *mut i16 = im_block.as_mut_ptr();
    let mut y: i32 = 0;
    while y < im_h {
        let mut x: i32 = 0;
        while x < w {
            let sum: i32 =
                (1 << bd) + *src.offset(x as isize) as i32 + *src.offset((x + 1) as isize) as i32;
            c_assert!(
                0 <= sum && sum < 1 << bd + 2,
                c"0 <= sum && sum < (1 << (bd + 2))",
                c"upstream/aom/av1/common/convolve.c",
                220,
                c"av1_convolve_2d_sr_intrabc_c"
            );
            *im.offset(x as isize) = sum as i16;
            x += 1;
        }
        src = src.offset(src_stride as isize);
        im = im.offset(im_stride as isize);
        y += 1;
    }
    let mut src_vert: *mut i16 = im_block.as_mut_ptr();
    let mut y_0: i32 = 0;
    while y_0 < h {
        let mut x_0: i32 = 0;
        while x_0 < w {
            let sum_0: i32 = (1 << bd + 2)
                + *src_vert.offset(x_0 as isize) as i32
                + *src_vert.offset((im_stride + x_0) as isize) as i32;
            c_assert!(
                0 <= sum_0 && sum_0 < 1 << bd + 4,
                c"0 <= sum && sum < (1 << (bd + 4))",
                c"upstream/aom/av1/common/convolve.c",
                234,
                c"av1_convolve_2d_sr_intrabc_c"
            );
            let res: i16 = ((sum_0 + (1 << 2 >> 1) >> 2) - ((1 << bd) + (1 << bd - 1))) as i16;
            *dst.offset(x_0 as isize) = clip_pixel(res as i32);
            x_0 += 1;
        }
        src_vert = src_vert.offset(im_stride as isize);
        dst = dst.offset(dst_stride as isize);
        y_0 += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_convolve_y_sr_intrabc_c"
)]
pub unsafe extern "C-unwind" fn av1_convolve_y_sr_intrabc_c(
    mut src: *const u8,
    src_stride: i32,
    mut dst: *mut u8,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_y: *const InterpFilterParams,
    subpel_y_qn: i32,
) {
    c_assert!(
        subpel_y_qn == 8,
        c"subpel_y_qn == 8",
        c"upstream/aom/av1/common/convolve.c",
        250,
        c"av1_convolve_y_sr_intrabc_c"
    );
    c_assert!(
        (*filter_params_y).taps as i32 == 2,
        c"filter_params_y->taps == 2",
        c"upstream/aom/av1/common/convolve.c",
        251,
        c"av1_convolve_y_sr_intrabc_c"
    );
    let mut y: i32 = 0;
    while y < h {
        let mut x: i32 = 0;
        while x < w {
            let res: i32 =
                *src.offset(x as isize) as i32 + *src.offset((src_stride + x) as isize) as i32;
            *dst.offset(x as isize) = clip_pixel(res as i32 + (1 << 1 >> 1) >> 1);
            x += 1;
        }
        src = src.offset(src_stride as isize);
        dst = dst.offset(dst_stride as isize);
        y += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_convolve_x_sr_intrabc_c"
)]
pub unsafe extern "C-unwind" fn av1_convolve_x_sr_intrabc_c(
    mut src: *const u8,
    src_stride: i32,
    mut dst: *mut u8,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_x: *const InterpFilterParams,
    subpel_x_qn: i32,
    conv_params: *mut ConvolveParams,
) {
    c_assert!(
        subpel_x_qn == 8,
        c"subpel_x_qn == 8",
        c"upstream/aom/av1/common/convolve.c",
        274,
        c"av1_convolve_x_sr_intrabc_c"
    );
    c_assert!(
        (*filter_params_x).taps as i32 == 2,
        c"filter_params_x->taps == 2",
        c"upstream/aom/av1/common/convolve.c",
        275,
        c"av1_convolve_x_sr_intrabc_c"
    );
    c_assert!(
        (*conv_params).round_0 + (*conv_params).round_1 == 2 * 7,
        c"(conv_params->round_0 + conv_params->round_1) == 2 * FILTER_BITS",
        c"upstream/aom/av1/common/convolve.c",
        276,
        c"av1_convolve_x_sr_intrabc_c"
    );
    let mut y: i32 = 0;
    while y < h {
        let mut x: i32 = 0;
        while x < w {
            let res: i32 = *src.offset(x as isize) as i32 + *src.offset((x + 1) as isize) as i32;
            *dst.offset(x as isize) = clip_pixel(res as i32 + (1 << 1 >> 1) >> 1);
            x += 1;
        }
        src = src.offset(src_stride as isize);
        dst = dst.offset(dst_stride as isize);
        y += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_dist_wtd_convolve_2d_c"
)]
pub unsafe extern "C-unwind" fn av1_dist_wtd_convolve_2d_c(
    src: *const u8,
    src_stride: i32,
    dst: *mut u8,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_x: *const InterpFilterParams,
    filter_params_y: *const InterpFilterParams,
    subpel_x_qn: i32,
    subpel_y_qn: i32,
    conv_params: *mut ConvolveParams,
) {
    let dst16: *mut CONV_BUF_TYPE = (*conv_params).dst;
    let dst16_stride: i32 = (*conv_params).dst_stride;
    let mut im_block: [i16; 17792] = [0; 17792];
    let im_h: i32 = h + (*filter_params_y).taps as i32 - 1;
    let im_stride: i32 = w;
    let fo_vert: i32 = (*filter_params_y).taps as i32 / 2 - 1;
    let fo_horiz: i32 = (*filter_params_x).taps as i32 / 2 - 1;
    let bd: i32 = 8;
    let round_bits: i32 = 2 * FILTER_BITS - (*conv_params).round_0 - (*conv_params).round_1;
    let src_horiz: *const u8 = src.offset(-((fo_vert * src_stride) as isize));
    let x_filter: *const i16 =
        av1_get_interp_filter_subpel_kernel(filter_params_x, subpel_x_qn & SUBPEL_MASK);
    let mut y: i32 = 0;
    while y < im_h {
        let mut x: i32 = 0;
        while x < w {
            let mut sum: i32 = 1 << bd + FILTER_BITS - 1;
            let mut k: i32 = 0;
            while k < (*filter_params_x).taps as i32 {
                sum = (sum as i32
                    + *x_filter.offset(k as isize) as i32
                        * *src_horiz.offset((y * src_stride + x - fo_horiz + k) as isize) as i32)
                    as i32;
                k += 1;
            }
            c_assert!(
                (*filter_params_x).taps as i32 > 8 || 0 <= sum && sum < 1 << bd + 7 + 1,
                c"filter_params_x->taps > 8 || (0 <= sum && sum < (1 << (bd + FILTER_BITS + 1)))",
                c"upstream/aom/av1/common/convolve.c",
                321,
                c"av1_dist_wtd_convolve_2d_c"
            );
            im_block[(y * im_stride + x) as usize] =
                (sum + (1 << (*conv_params).round_0 >> 1) >> (*conv_params).round_0) as i16;
            x += 1;
        }
        y += 1;
    }
    let src_vert: *mut i16 = im_block.as_mut_ptr().offset((fo_vert * im_stride) as isize);
    let y_filter: *const i16 =
        av1_get_interp_filter_subpel_kernel(filter_params_y, subpel_y_qn & SUBPEL_MASK);
    let offset_bits: i32 = bd + 2 * FILTER_BITS - (*conv_params).round_0;
    let mut y_0: i32 = 0;
    while y_0 < h {
        let mut x_0: i32 = 0;
        while x_0 < w {
            let mut sum_0: i32 = 1 << offset_bits;
            let mut k_0: i32 = 0;
            while k_0 < (*filter_params_y).taps as i32 {
                sum_0 = (sum_0 as i32
                    + *y_filter.offset(k_0 as isize) as i32
                        * *src_vert.offset(((y_0 - fo_vert + k_0) * im_stride + x_0) as isize)
                            as i32) as i32;
                k_0 += 1;
            }
            c_assert!(
                (*filter_params_y).taps as i32 > 8 || 0 <= sum_0 && sum_0 < 1 << offset_bits + 2,
                c"filter_params_y->taps > 8 || (0 <= sum && sum < (1 << (offset_bits + 2)))",
                c"upstream/aom/av1/common/convolve.c",
                339,
                c"av1_dist_wtd_convolve_2d_c"
            );
            let res: CONV_BUF_TYPE = (sum_0 + (1 << (*conv_params).round_1 >> 1)
                >> (*conv_params).round_1) as CONV_BUF_TYPE;
            if (*conv_params).do_average != 0 {
                let mut tmp: i32 = *dst16.offset((y_0 * dst16_stride + x_0) as isize) as i32;
                if (*conv_params).use_dist_wtd_comp_avg != 0 {
                    tmp = tmp * (*conv_params).fwd_offset as i32
                        + res as i32 * (*conv_params).bck_offset as i32;
                    tmp = tmp >> DIST_PRECISION_BITS;
                } else {
                    tmp = (tmp as i32 + res as i32) as i32;
                    tmp = tmp >> 1;
                }
                tmp = (tmp as i32
                    - ((1 << offset_bits - (*conv_params).round_1)
                        + (1 << offset_bits - (*conv_params).round_1 - 1)))
                    as i32;
                *dst.offset((y_0 * dst_stride + x_0) as isize) =
                    clip_pixel(tmp as i32 + (1 << round_bits >> 1) >> round_bits);
            } else {
                *dst16.offset((y_0 * dst16_stride + x_0) as isize) = res;
            }
            x_0 += 1;
        }
        y_0 += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_dist_wtd_convolve_y_c"
)]
pub unsafe extern "C-unwind" fn av1_dist_wtd_convolve_y_c(
    src: *const u8,
    src_stride: i32,
    dst: *mut u8,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_y: *const InterpFilterParams,
    subpel_y_qn: i32,
    conv_params: *mut ConvolveParams,
) {
    let dst16: *mut CONV_BUF_TYPE = (*conv_params).dst;
    let dst16_stride: i32 = (*conv_params).dst_stride;
    let fo_vert: i32 = (*filter_params_y).taps as i32 / 2 - 1;
    let bits: i32 = FILTER_BITS - (*conv_params).round_0;
    let bd: i32 = 8;
    let offset_bits: i32 = bd + 2 * FILTER_BITS - (*conv_params).round_0;
    let round_offset: i32 = (1 << offset_bits - (*conv_params).round_1)
        + (1 << offset_bits - (*conv_params).round_1 - 1);
    let round_bits: i32 = 2 * FILTER_BITS - (*conv_params).round_0 - (*conv_params).round_1;
    let y_filter: *const i16 =
        av1_get_interp_filter_subpel_kernel(filter_params_y, subpel_y_qn & SUBPEL_MASK);
    let mut y: i32 = 0;
    while y < h {
        let mut x: i32 = 0;
        while x < w {
            let mut res: i32 = 0;
            let mut k: i32 = 0;
            while k < (*filter_params_y).taps as i32 {
                res = (res as i32
                    + *y_filter.offset(k as isize) as i32
                        * *src.offset(((y - fo_vert + k) * src_stride + x) as isize) as i32)
                    as i32;
                k += 1;
            }
            res = (res as i32 * (1 << bits)) as i32;
            res = (res + (1 << (*conv_params).round_1 >> 1) >> (*conv_params).round_1)
                + round_offset as i32;
            if (*conv_params).do_average != 0 {
                let mut tmp: i32 = *dst16.offset((y * dst16_stride + x) as isize) as i32;
                if (*conv_params).use_dist_wtd_comp_avg != 0 {
                    tmp = tmp * (*conv_params).fwd_offset as i32
                        + res * (*conv_params).bck_offset as i32;
                    tmp = tmp >> DIST_PRECISION_BITS;
                } else {
                    tmp += res;
                    tmp = tmp >> 1;
                }
                tmp = (tmp as i32 - round_offset) as i32;
                *dst.offset((y * dst_stride + x) as isize) =
                    clip_pixel(tmp as i32 + (1 << round_bits >> 1) >> round_bits);
            } else {
                *dst16.offset((y * dst16_stride + x) as isize) = res as CONV_BUF_TYPE;
            }
            x += 1;
        }
        y += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_dist_wtd_convolve_x_c"
)]
pub unsafe extern "C-unwind" fn av1_dist_wtd_convolve_x_c(
    src: *const u8,
    src_stride: i32,
    dst: *mut u8,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_x: *const InterpFilterParams,
    subpel_x_qn: i32,
    conv_params: *mut ConvolveParams,
) {
    let dst16: *mut CONV_BUF_TYPE = (*conv_params).dst;
    let dst16_stride: i32 = (*conv_params).dst_stride;
    let fo_horiz: i32 = (*filter_params_x).taps as i32 / 2 - 1;
    let bits: i32 = FILTER_BITS - (*conv_params).round_1;
    let bd: i32 = 8;
    let offset_bits: i32 = bd + 2 * FILTER_BITS - (*conv_params).round_0;
    let round_offset: i32 = (1 << offset_bits - (*conv_params).round_1)
        + (1 << offset_bits - (*conv_params).round_1 - 1);
    let round_bits: i32 = 2 * FILTER_BITS - (*conv_params).round_0 - (*conv_params).round_1;
    let x_filter: *const i16 =
        av1_get_interp_filter_subpel_kernel(filter_params_x, subpel_x_qn & SUBPEL_MASK);
    let mut y: i32 = 0;
    while y < h {
        let mut x: i32 = 0;
        while x < w {
            let mut res: i32 = 0;
            let mut k: i32 = 0;
            while k < (*filter_params_x).taps as i32 {
                res = (res as i32
                    + *x_filter.offset(k as isize) as i32
                        * *src.offset((y * src_stride + x - fo_horiz + k) as isize) as i32)
                    as i32;
                k += 1;
            }
            res =
                (1 << bits) * (res + (1 << (*conv_params).round_0 >> 1) >> (*conv_params).round_0);
            res = (res as i32 + round_offset) as i32;
            if (*conv_params).do_average != 0 {
                let mut tmp: i32 = *dst16.offset((y * dst16_stride + x) as isize) as i32;
                if (*conv_params).use_dist_wtd_comp_avg != 0 {
                    tmp = tmp * (*conv_params).fwd_offset as i32
                        + res * (*conv_params).bck_offset as i32;
                    tmp = tmp >> DIST_PRECISION_BITS;
                } else {
                    tmp += res;
                    tmp = tmp >> 1;
                }
                tmp = (tmp as i32 - round_offset) as i32;
                *dst.offset((y * dst_stride + x) as isize) =
                    clip_pixel(tmp as i32 + (1 << round_bits >> 1) >> round_bits);
            } else {
                *dst16.offset((y * dst16_stride + x) as isize) = res as CONV_BUF_TYPE;
            }
            x += 1;
        }
        y += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_dist_wtd_convolve_2d_copy_c"
)]
pub unsafe extern "C-unwind" fn av1_dist_wtd_convolve_2d_copy_c(
    src: *const u8,
    src_stride: i32,
    dst: *mut u8,
    dst_stride: i32,
    w: i32,
    h: i32,
    conv_params: *mut ConvolveParams,
) {
    let dst16: *mut CONV_BUF_TYPE = (*conv_params).dst;
    let dst16_stride: i32 = (*conv_params).dst_stride;
    let bits: i32 = FILTER_BITS * 2 - (*conv_params).round_1 - (*conv_params).round_0;
    let bd: i32 = 8;
    let offset_bits: i32 = bd + 2 * FILTER_BITS - (*conv_params).round_0;
    let round_offset: i32 = (1 << offset_bits - (*conv_params).round_1)
        + (1 << offset_bits - (*conv_params).round_1 - 1);
    let mut y: i32 = 0;
    while y < h {
        let mut x: i32 = 0;
        while x < w {
            let mut res: CONV_BUF_TYPE =
                ((*src.offset((y * src_stride + x) as isize) as i32) << bits) as CONV_BUF_TYPE;
            res = (res as i32 + round_offset) as CONV_BUF_TYPE;
            if (*conv_params).do_average != 0 {
                let mut tmp: i32 = *dst16.offset((y * dst16_stride + x) as isize) as i32;
                if (*conv_params).use_dist_wtd_comp_avg != 0 {
                    tmp = tmp * (*conv_params).fwd_offset as i32
                        + res as i32 * (*conv_params).bck_offset as i32;
                    tmp = tmp >> DIST_PRECISION_BITS;
                } else {
                    tmp = (tmp as i32 + res as i32) as i32;
                    tmp = tmp >> 1;
                }
                tmp = (tmp as i32 - round_offset) as i32;
                *dst.offset((y * dst_stride + x) as isize) =
                    clip_pixel(tmp as i32 + (1 << bits >> 1) >> bits);
            } else {
                *dst16.offset((y * dst16_stride + x) as isize) = res;
            }
            x += 1;
        }
        y += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_convolve_2d_scale_c"
)]
pub unsafe extern "C-unwind" fn av1_convolve_2d_scale_c(
    src: *const u8,
    src_stride: i32,
    dst: *mut u8,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_x: *const InterpFilterParams,
    filter_params_y: *const InterpFilterParams,
    subpel_x_qn: i32,
    x_step_qn: i32,
    subpel_y_qn: i32,
    y_step_qn: i32,
    conv_params: *mut ConvolveParams,
) {
    let mut im_block: [i16; 34304] = [0; 34304];
    let im_h: i32 =
        ((h - 1) * y_step_qn + subpel_y_qn >> SCALE_SUBPEL_BITS) + (*filter_params_y).taps as i32;
    let dst16: *mut CONV_BUF_TYPE = (*conv_params).dst;
    let dst16_stride: i32 = (*conv_params).dst_stride;
    let bits: i32 = FILTER_BITS * 2 - (*conv_params).round_0 - (*conv_params).round_1;
    c_assert!(
        bits >= 0,
        c"bits >= 0",
        c"upstream/aom/av1/common/convolve.c",
        504,
        c"av1_convolve_2d_scale_c"
    );
    let im_stride: i32 = w;
    let fo_vert: i32 = (*filter_params_y).taps as i32 / 2 - 1;
    let fo_horiz: i32 = (*filter_params_x).taps as i32 / 2 - 1;
    let bd: i32 = 8;
    let mut src_horiz: *const u8 = src.offset(-((fo_vert * src_stride) as isize));
    let mut y: i32 = 0;
    while y < im_h {
        let mut x_qn: i32 = subpel_x_qn;
        let mut x: i32 = 0;
        while x < w {
            let src_x: *const u8 =
                &*src_horiz.offset((x_qn >> SCALE_SUBPEL_BITS) as isize) as *const u8;
            let x_filter_idx: i32 = (x_qn & SCALE_SUBPEL_MASK) >> SCALE_EXTRA_BITS;
            c_assert!(
                x_filter_idx < 1 << 4,
                c"x_filter_idx < SUBPEL_SHIFTS",
                c"upstream/aom/av1/common/convolve.c",
                517,
                c"av1_convolve_2d_scale_c"
            );
            let x_filter: *const i16 =
                av1_get_interp_filter_subpel_kernel(filter_params_x, x_filter_idx);
            let mut sum: i32 = 1 << bd + FILTER_BITS - 1;
            let mut k: i32 = 0;
            while k < (*filter_params_x).taps as i32 {
                sum = (sum as i32
                    + *x_filter.offset(k as isize) as i32
                        * *src_x.offset((k - fo_horiz) as isize) as i32)
                    as i32;
                k += 1;
            }
            c_assert!(
                (*filter_params_x).taps as i32 > 8 || 0 <= sum && sum < 1 << bd + 7 + 1,
                c"filter_params_x->taps > 8 || (0 <= sum && sum < (1 << (bd + FILTER_BITS + 1)))",
                c"upstream/aom/av1/common/convolve.c",
                525,
                c"av1_convolve_2d_scale_c"
            );
            im_block[(y * im_stride + x) as usize] =
                (sum + (1 << (*conv_params).round_0 >> 1) >> (*conv_params).round_0) as i16;
            x += 1;
            x_qn += x_step_qn;
        }
        src_horiz = src_horiz.offset(src_stride as isize);
        y += 1;
    }
    let mut src_vert: *mut i16 = im_block.as_mut_ptr().offset((fo_vert * im_stride) as isize);
    let offset_bits: i32 = bd + 2 * FILTER_BITS - (*conv_params).round_0;
    let mut x_0: i32 = 0;
    while x_0 < w {
        let mut y_qn: i32 = subpel_y_qn;
        let mut y_0: i32 = 0;
        while y_0 < h {
            let src_y: *const i16 = &raw mut *src_vert
                .offset(((y_qn >> SCALE_SUBPEL_BITS) * im_stride) as isize)
                as *mut i16;
            let y_filter_idx: i32 = (y_qn & SCALE_SUBPEL_MASK) >> SCALE_EXTRA_BITS;
            c_assert!(
                y_filter_idx < 1 << 4,
                c"y_filter_idx < SUBPEL_SHIFTS",
                c"upstream/aom/av1/common/convolve.c",
                540,
                c"av1_convolve_2d_scale_c"
            );
            let y_filter: *const i16 =
                av1_get_interp_filter_subpel_kernel(filter_params_y, y_filter_idx);
            let mut sum_0: i32 = 1 << offset_bits;
            let mut k_0: i32 = 0;
            while k_0 < (*filter_params_y).taps as i32 {
                sum_0 = (sum_0 as i32
                    + *y_filter.offset(k_0 as isize) as i32
                        * *src_y.offset(((k_0 - fo_vert) * im_stride) as isize) as i32)
                    as i32;
                k_0 += 1;
            }
            c_assert!(
                (*filter_params_y).taps as i32 > 8 || 0 <= sum_0 && sum_0 < 1 << offset_bits + 2,
                c"filter_params_y->taps > 8 || (0 <= sum && sum < (1 << (offset_bits + 2)))",
                c"upstream/aom/av1/common/convolve.c",
                548,
                c"av1_convolve_2d_scale_c"
            );
            let res: CONV_BUF_TYPE = (sum_0 + (1 << (*conv_params).round_1 >> 1)
                >> (*conv_params).round_1) as CONV_BUF_TYPE;
            if (*conv_params).is_compound != 0 {
                if (*conv_params).do_average != 0 {
                    let mut tmp: i32 = *dst16.offset((y_0 * dst16_stride + x_0) as isize) as i32;
                    if (*conv_params).use_dist_wtd_comp_avg != 0 {
                        tmp = tmp * (*conv_params).fwd_offset as i32
                            + res as i32 * (*conv_params).bck_offset as i32;
                        tmp = tmp >> DIST_PRECISION_BITS;
                    } else {
                        tmp = (tmp as i32 + res as i32) as i32;
                        tmp = tmp >> 1;
                    }
                    tmp = tmp
                        - ((1 << offset_bits - (*conv_params).round_1)
                            + (1 << offset_bits - (*conv_params).round_1 - 1));
                    *dst.offset((y_0 * dst_stride + x_0) as isize) =
                        clip_pixel(tmp as i32 + (1 << bits >> 1) >> bits);
                } else {
                    *dst16.offset((y_0 * dst16_stride + x_0) as isize) = res;
                }
            } else {
                let tmp_0: i32 = res as i32
                    - ((1 << offset_bits - (*conv_params).round_1)
                        + (1 << offset_bits - (*conv_params).round_1 - 1));
                *dst.offset((y_0 * dst_stride + x_0) as isize) =
                    clip_pixel(tmp_0 as i32 + (1 << bits >> 1) >> bits);
            }
            y_0 += 1;
            y_qn += y_step_qn;
        }
        src_vert = src_vert.offset(1);
        x_0 += 1;
    }
}
unsafe extern "C-unwind" fn convolve_2d_scale_wrapper(
    src: *const u8,
    src_stride: i32,
    dst: *mut u8,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_x: *const InterpFilterParams,
    filter_params_y: *const InterpFilterParams,
    subpel_x_qn: i32,
    x_step_qn: i32,
    subpel_y_qn: i32,
    y_step_qn: i32,
    conv_params: *mut ConvolveParams,
) {
    if (*conv_params).is_compound != 0 {
        c_assert!(
            !((*conv_params).dst).is_null(),
            c"conv_params->dst != NULL",
            c"upstream/aom/av1/common/convolve.c",
            585,
            c"convolve_2d_scale_wrapper"
        );
    }
    av1_convolve_2d_scale_c(
        src,
        src_stride,
        dst,
        dst_stride,
        w,
        h,
        filter_params_x,
        filter_params_y,
        subpel_x_qn,
        x_step_qn,
        subpel_y_qn,
        y_step_qn,
        conv_params,
    );
}
unsafe extern "C-unwind" fn convolve_2d_facade_compound(
    src: *const u8,
    src_stride: i32,
    dst: *mut u8,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_x: *const InterpFilterParams,
    filter_params_y: *const InterpFilterParams,
    subpel_x_qn: i32,
    subpel_y_qn: i32,
    conv_params: *mut ConvolveParams,
) {
    let need_x: bool = subpel_x_qn != 0;
    let need_y: bool = subpel_y_qn != 0;
    if !need_x && !need_y {
        av1_dist_wtd_convolve_2d_copy_c(src, src_stride, dst, dst_stride, w, h, conv_params);
    } else if need_x as i32 != 0 && !need_y {
        av1_dist_wtd_convolve_x_c(
            src,
            src_stride,
            dst,
            dst_stride,
            w,
            h,
            filter_params_x,
            subpel_x_qn,
            conv_params,
        );
    } else if !need_x && need_y as i32 != 0 {
        av1_dist_wtd_convolve_y_c(
            src,
            src_stride,
            dst,
            dst_stride,
            w,
            h,
            filter_params_y,
            subpel_y_qn,
            conv_params,
        );
    } else {
        c_assert!(
            need_y as i32 != 0 && need_x as i32 != 0,
            c"need_y && need_x",
            c"upstream/aom/av1/common/convolve.c",
            609,
            c"convolve_2d_facade_compound"
        );
        av1_dist_wtd_convolve_2d_c(
            src,
            src_stride,
            dst,
            dst_stride,
            w,
            h,
            filter_params_x,
            filter_params_y,
            subpel_x_qn,
            subpel_y_qn,
            conv_params,
        );
    };
}
unsafe extern "C-unwind" fn convolve_2d_facade_single(
    src: *const u8,
    src_stride: i32,
    dst: *mut u8,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_x: *const InterpFilterParams,
    filter_params_y: *const InterpFilterParams,
    subpel_x_qn: i32,
    subpel_y_qn: i32,
    conv_params: *mut ConvolveParams,
) {
    let need_x: bool = subpel_x_qn != 0;
    let need_y: bool = subpel_y_qn != 0;
    if !need_x && !need_y {
        aom_convolve_copy_c(src, src_stride as isize, dst, dst_stride as isize, w, h);
    } else if need_x as i32 != 0 && !need_y {
        av1_convolve_x_sr_c(
            src,
            src_stride,
            dst,
            dst_stride,
            w,
            h,
            filter_params_x,
            subpel_x_qn,
            conv_params,
        );
    } else if !need_x && need_y as i32 != 0 {
        av1_convolve_y_sr_c(
            src,
            src_stride,
            dst,
            dst_stride,
            w,
            h,
            filter_params_y,
            subpel_y_qn,
        );
    } else {
        c_assert!(
            need_x as i32 != 0 && need_y as i32 != 0,
            c"need_x && need_y",
            c"upstream/aom/av1/common/convolve.c",
            632,
            c"convolve_2d_facade_single"
        );
        av1_convolve_2d_sr_c(
            src,
            src_stride,
            dst,
            dst_stride,
            w,
            h,
            filter_params_x,
            filter_params_y,
            subpel_x_qn,
            subpel_y_qn,
            conv_params,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_convolve_2d_facade"
)]
pub unsafe extern "C-unwind" fn av1_convolve_2d_facade(
    src: *const u8,
    src_stride: i32,
    dst: *mut u8,
    dst_stride: i32,
    w: i32,
    h: i32,
    interp_filters: *mut *const InterpFilterParams,
    subpel_x_qn: i32,
    x_step_q4: i32,
    subpel_y_qn: i32,
    y_step_q4: i32,
    scaled: i32,
    conv_params: *mut ConvolveParams,
) {
    let filter_params_x: *const InterpFilterParams = *interp_filters.offset(0);
    let filter_params_y: *const InterpFilterParams = *interp_filters.offset(1);
    if (*filter_params_x).taps as i32 == 2 || (*filter_params_y).taps as i32 == 2 {
        c_assert!(
            (*filter_params_x).taps as i32 == 2 && (*filter_params_y).taps as i32 == 2,
            c"filter_params_x->taps == 2 && filter_params_y->taps == 2",
            c"upstream/aom/av1/common/convolve.c",
            655,
            c"av1_convolve_2d_facade"
        );
        c_assert!(
            scaled == 0,
            c"!scaled",
            c"upstream/aom/av1/common/convolve.c",
            656,
            c"av1_convolve_2d_facade"
        );
        if subpel_x_qn != 0 && subpel_y_qn != 0 {
            av1_convolve_2d_sr_intrabc_c(
                src,
                src_stride,
                dst,
                dst_stride,
                w,
                h,
                filter_params_x,
                filter_params_y,
                subpel_x_qn,
                subpel_y_qn,
                conv_params,
            );
            return;
        } else if subpel_x_qn != 0 {
            av1_convolve_x_sr_intrabc_c(
                src,
                src_stride,
                dst,
                dst_stride,
                w,
                h,
                filter_params_x,
                subpel_x_qn,
                conv_params,
            );
            return;
        } else if subpel_y_qn != 0 {
            av1_convolve_y_sr_intrabc_c(
                src,
                src_stride,
                dst,
                dst_stride,
                w,
                h,
                filter_params_y,
                subpel_y_qn,
            );
            return;
        }
    }
    if scaled != 0 {
        convolve_2d_scale_wrapper(
            src,
            src_stride,
            dst,
            dst_stride,
            w,
            h,
            filter_params_x,
            filter_params_y,
            subpel_x_qn,
            x_step_q4,
            subpel_y_qn,
            y_step_q4,
            conv_params,
        );
    } else if (*conv_params).is_compound != 0 {
        convolve_2d_facade_compound(
            src,
            src_stride,
            dst,
            dst_stride,
            w,
            h,
            filter_params_x,
            filter_params_y,
            subpel_x_qn,
            subpel_y_qn,
            conv_params,
        );
    } else {
        convolve_2d_facade_single(
            src,
            src_stride,
            dst,
            dst_stride,
            w,
            h,
            filter_params_x,
            filter_params_y,
            subpel_x_qn,
            subpel_y_qn,
            conv_params,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_highbd_convolve_x_sr_c"
)]
pub unsafe extern "C-unwind" fn av1_highbd_convolve_x_sr_c(
    src: *const u16,
    src_stride: i32,
    dst: *mut u16,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_x: *const InterpFilterParams,
    subpel_x_qn: i32,
    conv_params: *mut ConvolveParams,
    bd: i32,
) {
    let fo_horiz: i32 = (*filter_params_x).taps as i32 / 2 - 1;
    let bits: i32 = FILTER_BITS - (*conv_params).round_0;
    c_assert!(
        bits >= 0,
        c"bits >= 0",
        c"upstream/aom/av1/common/convolve.c",
        697,
        c"av1_highbd_convolve_x_sr_c"
    );
    c_assert!(7 - (*conv_params).round_1 >= 0
            || (*conv_params).round_0 + (*conv_params).round_1 == 2 * 7, c"(FILTER_BITS - conv_params->round_1) >= 0 || ((conv_params->round_0 + conv_params->round_1) == 2 * FILTER_BITS)", c"upstream/aom/av1/common/convolve.c", 699, c"av1_highbd_convolve_x_sr_c");
    let x_filter: *const i16 =
        av1_get_interp_filter_subpel_kernel(filter_params_x, subpel_x_qn & SUBPEL_MASK);
    let mut y: i32 = 0;
    while y < h {
        let mut x: i32 = 0;
        while x < w {
            let mut res: i32 = 0;
            let mut k: i32 = 0;
            while k < (*filter_params_x).taps as i32 {
                res = (res as i32
                    + *x_filter.offset(k as isize) as i32
                        * *src.offset((y * src_stride + x - fo_horiz + k) as isize) as i32)
                    as i32;
                k += 1;
            }
            res = res + (1 << (*conv_params).round_0 >> 1) >> (*conv_params).round_0;
            *dst.offset((y * dst_stride + x) as isize) =
                clip_pixel_highbd(res as i32 + (1 << bits >> 1) >> bits, bd);
            x += 1;
        }
        y += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_highbd_convolve_y_sr_c"
)]
pub unsafe extern "C-unwind" fn av1_highbd_convolve_y_sr_c(
    src: *const u16,
    src_stride: i32,
    dst: *mut u16,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_y: *const InterpFilterParams,
    subpel_y_qn: i32,
    bd: i32,
) {
    let fo_vert: i32 = (*filter_params_y).taps as i32 / 2 - 1;
    let y_filter: *const i16 =
        av1_get_interp_filter_subpel_kernel(filter_params_y, subpel_y_qn & SUBPEL_MASK);
    let mut y: i32 = 0;
    while y < h {
        let mut x: i32 = 0;
        while x < w {
            let mut res: i32 = 0;
            let mut k: i32 = 0;
            while k < (*filter_params_y).taps as i32 {
                res = (res as i32
                    + *y_filter.offset(k as isize) as i32
                        * *src.offset(((y - fo_vert + k) * src_stride + x) as isize) as i32)
                    as i32;
                k += 1;
            }
            *dst.offset((y * dst_stride + x) as isize) =
                clip_pixel_highbd(res as i32 + (1 << 7 >> 1) >> 7, bd);
            x += 1;
        }
        y += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_highbd_convolve_2d_sr_c"
)]
pub unsafe extern "C-unwind" fn av1_highbd_convolve_2d_sr_c(
    src: *const u16,
    src_stride: i32,
    dst: *mut u16,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_x: *const InterpFilterParams,
    filter_params_y: *const InterpFilterParams,
    subpel_x_qn: i32,
    subpel_y_qn: i32,
    conv_params: *mut ConvolveParams,
    bd: i32,
) {
    let mut im_block: [i16; 17792] = [0; 17792];
    let im_h: i32 = h + (*filter_params_y).taps as i32 - 1;
    let im_stride: i32 = w;
    c_assert!(
        w <= 1 << 7 && h <= 1 << 7,
        c"w <= MAX_SB_SIZE && h <= MAX_SB_SIZE",
        c"upstream/aom/av1/common/convolve.c",
        746,
        c"av1_highbd_convolve_2d_sr_c"
    );
    let fo_vert: i32 = (*filter_params_y).taps as i32 / 2 - 1;
    let fo_horiz: i32 = (*filter_params_x).taps as i32 / 2 - 1;
    let bits: i32 = FILTER_BITS * 2 - (*conv_params).round_0 - (*conv_params).round_1;
    c_assert!(
        bits >= 0,
        c"bits >= 0",
        c"upstream/aom/av1/common/convolve.c",
        751,
        c"av1_highbd_convolve_2d_sr_c"
    );
    let src_horiz: *const u16 = src.offset(-((fo_vert * src_stride) as isize));
    let x_filter: *const i16 =
        av1_get_interp_filter_subpel_kernel(filter_params_x, subpel_x_qn & SUBPEL_MASK);
    let mut y: i32 = 0;
    while y < im_h {
        let mut x: i32 = 0;
        while x < w {
            let mut sum: i32 = 1 << bd + FILTER_BITS - 1;
            let mut k: i32 = 0;
            while k < (*filter_params_x).taps as i32 {
                sum = (sum as i32
                    + *x_filter.offset(k as isize) as i32
                        * *src_horiz.offset((y * src_stride + x - fo_horiz + k) as isize) as i32)
                    as i32;
                k += 1;
            }
            c_assert!(
                (*filter_params_x).taps as i32 > 8 || 0 <= sum && sum < 1 << bd + 7 + 1,
                c"filter_params_x->taps > 8 || (0 <= sum && sum < (1 << (bd + FILTER_BITS + 1)))",
                c"upstream/aom/av1/common/convolve.c",
                764,
                c"av1_highbd_convolve_2d_sr_c"
            );
            im_block[(y * im_stride + x) as usize] =
                (sum + (1 << (*conv_params).round_0 >> 1) >> (*conv_params).round_0) as i16;
            x += 1;
        }
        y += 1;
    }
    let src_vert: *mut i16 = im_block.as_mut_ptr().offset((fo_vert * im_stride) as isize);
    let y_filter: *const i16 =
        av1_get_interp_filter_subpel_kernel(filter_params_y, subpel_y_qn & SUBPEL_MASK);
    let offset_bits: i32 = bd + 2 * FILTER_BITS - (*conv_params).round_0;
    let mut y_0: i32 = 0;
    while y_0 < h {
        let mut x_0: i32 = 0;
        while x_0 < w {
            let mut sum_0: i32 = 1 << offset_bits;
            let mut k_0: i32 = 0;
            while k_0 < (*filter_params_y).taps as i32 {
                sum_0 = (sum_0 as i32
                    + *y_filter.offset(k_0 as isize) as i32
                        * *src_vert.offset(((y_0 - fo_vert + k_0) * im_stride + x_0) as isize)
                            as i32) as i32;
                k_0 += 1;
            }
            c_assert!(
                (*filter_params_y).taps as i32 > 8 || 0 <= sum_0 && sum_0 < 1 << offset_bits + 2,
                c"filter_params_y->taps > 8 || (0 <= sum && sum < (1 << (offset_bits + 2)))",
                c"upstream/aom/av1/common/convolve.c",
                782,
                c"av1_highbd_convolve_2d_sr_c"
            );
            let res: i32 = (sum_0 + (1 << (*conv_params).round_1 >> 1) >> (*conv_params).round_1)
                - ((1 << offset_bits - (*conv_params).round_1)
                    + (1 << offset_bits - (*conv_params).round_1 - 1));
            *dst.offset((y_0 * dst_stride + x_0) as isize) =
                clip_pixel_highbd(res as i32 + (1 << bits >> 1) >> bits, bd);
            x_0 += 1;
        }
        y_0 += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_highbd_convolve_2d_sr_intrabc_c"
)]
pub unsafe extern "C-unwind" fn av1_highbd_convolve_2d_sr_intrabc_c(
    mut src: *const u16,
    src_stride: i32,
    mut dst: *mut u16,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_x: *const InterpFilterParams,
    filter_params_y: *const InterpFilterParams,
    subpel_x_qn: i32,
    subpel_y_qn: i32,
    conv_params: *mut ConvolveParams,
    bd: i32,
) {
    let bits: i32 = FILTER_BITS * 2 - (*conv_params).round_0 - (*conv_params).round_1;
    c_assert!(
        bits >= 0,
        c"bits >= 0",
        c"upstream/aom/av1/common/convolve.c",
        806,
        c"av1_highbd_convolve_2d_sr_intrabc_c"
    );
    c_assert!(
        subpel_x_qn == 8,
        c"subpel_x_qn == 8",
        c"upstream/aom/av1/common/convolve.c",
        807,
        c"av1_highbd_convolve_2d_sr_intrabc_c"
    );
    c_assert!(
        subpel_y_qn == 8,
        c"subpel_y_qn == 8",
        c"upstream/aom/av1/common/convolve.c",
        808,
        c"av1_highbd_convolve_2d_sr_intrabc_c"
    );
    c_assert!(
        (*filter_params_x).taps as i32 == 2 && (*filter_params_y).taps as i32 == 2,
        c"filter_params_x->taps == 2 && filter_params_y->taps == 2",
        c"upstream/aom/av1/common/convolve.c",
        809,
        c"av1_highbd_convolve_2d_sr_intrabc_c"
    );
    c_assert!(
        (*conv_params).round_0 + (*conv_params).round_1 == 2 * 7,
        c"(conv_params->round_0 + conv_params->round_1) == 2 * FILTER_BITS",
        c"upstream/aom/av1/common/convolve.c",
        810,
        c"av1_highbd_convolve_2d_sr_intrabc_c"
    );
    let mut im_block: [i16; 17792] = [0; 17792];
    let im_h: i32 = h + 1;
    let im_stride: i32 = w;
    c_assert!(
        w <= 1 << 7 && h <= 1 << 7,
        c"w <= MAX_SB_SIZE && h <= MAX_SB_SIZE",
        c"upstream/aom/av1/common/convolve.c",
        820,
        c"av1_highbd_convolve_2d_sr_intrabc_c"
    );
    let mut im: *mut i16 = im_block.as_mut_ptr();
    let mut y: i32 = 0;
    while y < im_h {
        let mut x: i32 = 0;
        while x < w {
            let mut sum: i32 = (1 << bd + FILTER_BITS - 1)
                + 64 * (*src.offset(x as isize) as i32 + *src.offset((x + 1) as isize) as i32);
            c_assert!(
                0 <= sum && sum < 1 << bd + 7 + 1,
                c"0 <= sum && sum < (1 << (bd + FILTER_BITS + 1))",
                c"upstream/aom/av1/common/convolve.c",
                828,
                c"av1_highbd_convolve_2d_sr_intrabc_c"
            );
            sum = sum + (1 << (*conv_params).round_0 >> 1) >> (*conv_params).round_0;
            *im.offset(x as isize) = sum as i16;
            x += 1;
        }
        src = src.offset(src_stride as isize);
        im = im.offset(im_stride as isize);
        y += 1;
    }
    let mut src_vert: *mut i16 = im_block.as_mut_ptr();
    let offset_bits: i32 = bd + 2 * FILTER_BITS - (*conv_params).round_0;
    let mut y_0: i32 = 0;
    while y_0 < h {
        let mut x_0: i32 = 0;
        while x_0 < w {
            let sum_0: i32 = (1 << offset_bits)
                + 64 * (*src_vert.offset(x_0 as isize) as i32
                    + *src_vert.offset((im_stride + x_0) as isize) as i32);
            c_assert!(
                0 <= sum_0 && sum_0 < 1 << offset_bits + 2,
                c"0 <= sum && sum < (1 << (offset_bits + 2))",
                c"upstream/aom/av1/common/convolve.c",
                844,
                c"av1_highbd_convolve_2d_sr_intrabc_c"
            );
            let res: i32 = (sum_0 + (1 << (*conv_params).round_1 >> 1) >> (*conv_params).round_1)
                - ((1 << offset_bits - (*conv_params).round_1)
                    + (1 << offset_bits - (*conv_params).round_1 - 1));
            *dst.offset(x_0 as isize) =
                clip_pixel_highbd(res as i32 + (1 << bits >> 1) >> bits, bd);
            x_0 += 1;
        }
        src_vert = src_vert.offset(im_stride as isize);
        dst = dst.offset(dst_stride as isize);
        y_0 += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_highbd_convolve_y_sr_intrabc_c"
)]
pub unsafe extern "C-unwind" fn av1_highbd_convolve_y_sr_intrabc_c(
    mut src: *const u16,
    src_stride: i32,
    mut dst: *mut u16,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_y: *const InterpFilterParams,
    subpel_y_qn: i32,
    bd: i32,
) {
    c_assert!(
        subpel_y_qn == 8,
        c"subpel_y_qn == 8",
        c"upstream/aom/av1/common/convolve.c",
        862,
        c"av1_highbd_convolve_y_sr_intrabc_c"
    );
    c_assert!(
        (*filter_params_y).taps as i32 == 2,
        c"filter_params_y->taps == 2",
        c"upstream/aom/av1/common/convolve.c",
        863,
        c"av1_highbd_convolve_y_sr_intrabc_c"
    );
    let mut y: i32 = 0;
    while y < h {
        let mut x: i32 = 0;
        while x < w {
            let res: i32 =
                *src.offset(x as isize) as i32 + *src.offset((src_stride + x) as isize) as i32;
            *dst.offset(x as isize) = clip_pixel_highbd(res as i32 + (1 << 1 >> 1) >> 1, bd);
            x += 1;
        }
        src = src.offset(src_stride as isize);
        dst = dst.offset(dst_stride as isize);
        y += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_highbd_convolve_x_sr_intrabc_c"
)]
pub unsafe extern "C-unwind" fn av1_highbd_convolve_x_sr_intrabc_c(
    mut src: *const u16,
    src_stride: i32,
    mut dst: *mut u16,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_x: *const InterpFilterParams,
    subpel_x_qn: i32,
    conv_params: *mut ConvolveParams,
    bd: i32,
) {
    let bits: i32 = FILTER_BITS - (*conv_params).round_0;
    c_assert!(
        bits >= 0,
        c"bits >= 0",
        c"upstream/aom/av1/common/convolve.c",
        886,
        c"av1_highbd_convolve_x_sr_intrabc_c"
    );
    c_assert!(
        subpel_x_qn == 8,
        c"subpel_x_qn == 8",
        c"upstream/aom/av1/common/convolve.c",
        887,
        c"av1_highbd_convolve_x_sr_intrabc_c"
    );
    c_assert!(
        (*filter_params_x).taps as i32 == 2,
        c"filter_params_x->taps == 2",
        c"upstream/aom/av1/common/convolve.c",
        888,
        c"av1_highbd_convolve_x_sr_intrabc_c"
    );
    c_assert!(
        (*conv_params).round_0 + (*conv_params).round_1 == 2 * 7,
        c"(conv_params->round_0 + conv_params->round_1) == 2 * FILTER_BITS",
        c"upstream/aom/av1/common/convolve.c",
        889,
        c"av1_highbd_convolve_x_sr_intrabc_c"
    );
    let mut y: i32 = 0;
    while y < h {
        let mut x: i32 = 0;
        while x < w {
            let mut res: i32 =
                64 * (*src.offset(x as isize) as i32 + *src.offset((x + 1) as isize) as i32);
            res = res + (1 << (*conv_params).round_0 >> 1) >> (*conv_params).round_0;
            *dst.offset(x as isize) = clip_pixel_highbd(res as i32 + (1 << bits >> 1) >> bits, bd);
            x += 1;
        }
        src = src.offset(src_stride as isize);
        dst = dst.offset(dst_stride as isize);
        y += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_highbd_dist_wtd_convolve_2d_c"
)]
pub unsafe extern "C-unwind" fn av1_highbd_dist_wtd_convolve_2d_c(
    src: *const u16,
    src_stride: i32,
    dst: *mut u16,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_x: *const InterpFilterParams,
    filter_params_y: *const InterpFilterParams,
    subpel_x_qn: i32,
    subpel_y_qn: i32,
    conv_params: *mut ConvolveParams,
    bd: i32,
) {
    let mut x: i32 = 0;
    let mut y: i32 = 0;
    let mut k: i32 = 0;
    let mut im_block: [i16; 17792] = [0; 17792];
    let dst16: *mut CONV_BUF_TYPE = (*conv_params).dst;
    let dst16_stride: i32 = (*conv_params).dst_stride;
    let im_h: i32 = h + (*filter_params_y).taps as i32 - 1;
    let im_stride: i32 = w;
    let fo_vert: i32 = (*filter_params_y).taps as i32 / 2 - 1;
    let fo_horiz: i32 = (*filter_params_x).taps as i32 / 2 - 1;
    let round_bits: i32 = 2 * FILTER_BITS - (*conv_params).round_0 - (*conv_params).round_1;
    c_assert!(
        round_bits >= 0,
        c"round_bits >= 0",
        c"upstream/aom/av1/common/convolve.c",
        921,
        c"av1_highbd_dist_wtd_convolve_2d_c"
    );
    let src_horiz: *const u16 = src.offset(-((fo_vert * src_stride) as isize));
    let x_filter: *const i16 =
        av1_get_interp_filter_subpel_kernel(filter_params_x, subpel_x_qn & SUBPEL_MASK);
    y = 0;
    while y < im_h {
        x = 0;
        while x < w {
            let mut sum: i32 = 1 << bd + FILTER_BITS - 1;
            k = 0;
            while k < (*filter_params_x).taps as i32 {
                sum = (sum as i32
                    + *x_filter.offset(k as isize) as i32
                        * *src_horiz.offset((y * src_stride + x - fo_horiz + k) as isize) as i32)
                    as i32;
                k += 1;
            }
            c_assert!(
                (*filter_params_x).taps as i32 > 8 || 0 <= sum && sum < 1 << bd + 7 + 1,
                c"filter_params_x->taps > 8 || (0 <= sum && sum < (1 << (bd + FILTER_BITS + 1)))",
                c"upstream/aom/av1/common/convolve.c",
                934,
                c"av1_highbd_dist_wtd_convolve_2d_c"
            );
            im_block[(y * im_stride + x) as usize] =
                (sum + (1 << (*conv_params).round_0 >> 1) >> (*conv_params).round_0) as i16;
            x += 1;
        }
        y += 1;
    }
    let src_vert: *mut i16 = im_block.as_mut_ptr().offset((fo_vert * im_stride) as isize);
    let offset_bits: i32 = bd + 2 * FILTER_BITS - (*conv_params).round_0;
    let y_filter: *const i16 =
        av1_get_interp_filter_subpel_kernel(filter_params_y, subpel_y_qn & SUBPEL_MASK);
    y = 0;
    while y < h {
        x = 0;
        while x < w {
            let mut sum_0: i32 = 1 << offset_bits;
            k = 0;
            while k < (*filter_params_y).taps as i32 {
                sum_0 = (sum_0 as i32
                    + *y_filter.offset(k as isize) as i32
                        * *src_vert.offset(((y - fo_vert + k) * im_stride + x) as isize) as i32)
                    as i32;
                k += 1;
            }
            c_assert!(
                (*filter_params_y).taps as i32 > 8 || 0 <= sum_0 && sum_0 < 1 << offset_bits + 2,
                c"filter_params_y->taps > 8 || (0 <= sum && sum < (1 << (offset_bits + 2)))",
                c"upstream/aom/av1/common/convolve.c",
                953,
                c"av1_highbd_dist_wtd_convolve_2d_c"
            );
            let res: CONV_BUF_TYPE = (sum_0 + (1 << (*conv_params).round_1 >> 1)
                >> (*conv_params).round_1) as CONV_BUF_TYPE;
            if (*conv_params).do_average != 0 {
                let mut tmp: i32 = *dst16.offset((y * dst16_stride + x) as isize) as i32;
                if (*conv_params).use_dist_wtd_comp_avg != 0 {
                    tmp = tmp * (*conv_params).fwd_offset as i32
                        + res as i32 * (*conv_params).bck_offset as i32;
                    tmp = tmp >> DIST_PRECISION_BITS;
                } else {
                    tmp = (tmp as i32 + res as i32) as i32;
                    tmp = tmp >> 1;
                }
                tmp = (tmp as i32
                    - ((1 << offset_bits - (*conv_params).round_1)
                        + (1 << offset_bits - (*conv_params).round_1 - 1)))
                    as i32;
                *dst.offset((y * dst_stride + x) as isize) =
                    clip_pixel_highbd(tmp as i32 + (1 << round_bits >> 1) >> round_bits, bd);
            } else {
                *dst16.offset((y * dst16_stride + x) as isize) = res;
            }
            x += 1;
        }
        y += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_highbd_dist_wtd_convolve_x_c"
)]
pub unsafe extern "C-unwind" fn av1_highbd_dist_wtd_convolve_x_c(
    src: *const u16,
    src_stride: i32,
    dst: *mut u16,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_x: *const InterpFilterParams,
    subpel_x_qn: i32,
    conv_params: *mut ConvolveParams,
    bd: i32,
) {
    let dst16: *mut CONV_BUF_TYPE = (*conv_params).dst;
    let dst16_stride: i32 = (*conv_params).dst_stride;
    let fo_horiz: i32 = (*filter_params_x).taps as i32 / 2 - 1;
    let bits: i32 = FILTER_BITS - (*conv_params).round_1;
    let offset_bits: i32 = bd + 2 * FILTER_BITS - (*conv_params).round_0;
    let round_offset: i32 = (1 << offset_bits - (*conv_params).round_1)
        + (1 << offset_bits - (*conv_params).round_1 - 1);
    let round_bits: i32 = 2 * FILTER_BITS - (*conv_params).round_0 - (*conv_params).round_1;
    c_assert!(
        round_bits >= 0,
        c"round_bits >= 0",
        c"upstream/aom/av1/common/convolve.c",
        990,
        c"av1_highbd_dist_wtd_convolve_x_c"
    );
    c_assert!(
        bits >= 0,
        c"bits >= 0",
        c"upstream/aom/av1/common/convolve.c",
        991,
        c"av1_highbd_dist_wtd_convolve_x_c"
    );
    let x_filter: *const i16 =
        av1_get_interp_filter_subpel_kernel(filter_params_x, subpel_x_qn & SUBPEL_MASK);
    let mut y: i32 = 0;
    while y < h {
        let mut x: i32 = 0;
        while x < w {
            let mut res: i32 = 0;
            let mut k: i32 = 0;
            while k < (*filter_params_x).taps as i32 {
                res = (res as i32
                    + *x_filter.offset(k as isize) as i32
                        * *src.offset((y * src_stride + x - fo_horiz + k) as isize) as i32)
                    as i32;
                k += 1;
            }
            res =
                (1 << bits) * (res + (1 << (*conv_params).round_0 >> 1) >> (*conv_params).round_0);
            res = (res as i32 + round_offset) as i32;
            if (*conv_params).do_average != 0 {
                let mut tmp: i32 = *dst16.offset((y * dst16_stride + x) as isize) as i32;
                if (*conv_params).use_dist_wtd_comp_avg != 0 {
                    tmp = tmp * (*conv_params).fwd_offset as i32
                        + res * (*conv_params).bck_offset as i32;
                    tmp = tmp >> DIST_PRECISION_BITS;
                } else {
                    tmp += res;
                    tmp = tmp >> 1;
                }
                tmp = (tmp as i32 - round_offset) as i32;
                *dst.offset((y * dst_stride + x) as isize) =
                    clip_pixel_highbd(tmp as i32 + (1 << round_bits >> 1) >> round_bits, bd);
            } else {
                *dst16.offset((y * dst16_stride + x) as isize) = res as CONV_BUF_TYPE;
            }
            x += 1;
        }
        y += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_highbd_dist_wtd_convolve_y_c"
)]
pub unsafe extern "C-unwind" fn av1_highbd_dist_wtd_convolve_y_c(
    src: *const u16,
    src_stride: i32,
    dst: *mut u16,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_y: *const InterpFilterParams,
    subpel_y_qn: i32,
    conv_params: *mut ConvolveParams,
    bd: i32,
) {
    let dst16: *mut CONV_BUF_TYPE = (*conv_params).dst;
    let dst16_stride: i32 = (*conv_params).dst_stride;
    let fo_vert: i32 = (*filter_params_y).taps as i32 / 2 - 1;
    let bits: i32 = FILTER_BITS - (*conv_params).round_0;
    let offset_bits: i32 = bd + 2 * FILTER_BITS - (*conv_params).round_0;
    let round_offset: i32 = (1 << offset_bits - (*conv_params).round_1)
        + (1 << offset_bits - (*conv_params).round_1 - 1);
    let round_bits: i32 = 2 * FILTER_BITS - (*conv_params).round_0 - (*conv_params).round_1;
    c_assert!(
        round_bits >= 0,
        c"round_bits >= 0",
        c"upstream/aom/av1/common/convolve.c",
        1038,
        c"av1_highbd_dist_wtd_convolve_y_c"
    );
    c_assert!(
        bits >= 0,
        c"bits >= 0",
        c"upstream/aom/av1/common/convolve.c",
        1039,
        c"av1_highbd_dist_wtd_convolve_y_c"
    );
    let y_filter: *const i16 =
        av1_get_interp_filter_subpel_kernel(filter_params_y, subpel_y_qn & SUBPEL_MASK);
    let mut y: i32 = 0;
    while y < h {
        let mut x: i32 = 0;
        while x < w {
            let mut res: i32 = 0;
            let mut k: i32 = 0;
            while k < (*filter_params_y).taps as i32 {
                res = (res as i32
                    + *y_filter.offset(k as isize) as i32
                        * *src.offset(((y - fo_vert + k) * src_stride + x) as isize) as i32)
                    as i32;
                k += 1;
            }
            res = (res as i32 * (1 << bits)) as i32;
            res = (res + (1 << (*conv_params).round_1 >> 1) >> (*conv_params).round_1)
                + round_offset as i32;
            if (*conv_params).do_average != 0 {
                let mut tmp: i32 = *dst16.offset((y * dst16_stride + x) as isize) as i32;
                if (*conv_params).use_dist_wtd_comp_avg != 0 {
                    tmp = tmp * (*conv_params).fwd_offset as i32
                        + res * (*conv_params).bck_offset as i32;
                    tmp = tmp >> DIST_PRECISION_BITS;
                } else {
                    tmp += res;
                    tmp = tmp >> 1;
                }
                tmp = (tmp as i32 - round_offset) as i32;
                *dst.offset((y * dst_stride + x) as isize) =
                    clip_pixel_highbd(tmp as i32 + (1 << round_bits >> 1) >> round_bits, bd);
            } else {
                *dst16.offset((y * dst16_stride + x) as isize) = res as CONV_BUF_TYPE;
            }
            x += 1;
        }
        y += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_highbd_dist_wtd_convolve_2d_copy_c"
)]
pub unsafe extern "C-unwind" fn av1_highbd_dist_wtd_convolve_2d_copy_c(
    src: *const u16,
    src_stride: i32,
    dst: *mut u16,
    dst_stride: i32,
    w: i32,
    h: i32,
    conv_params: *mut ConvolveParams,
    bd: i32,
) {
    let dst16: *mut CONV_BUF_TYPE = (*conv_params).dst;
    let dst16_stride: i32 = (*conv_params).dst_stride;
    let bits: i32 = FILTER_BITS * 2 - (*conv_params).round_1 - (*conv_params).round_0;
    let offset_bits: i32 = bd + 2 * FILTER_BITS - (*conv_params).round_0;
    let round_offset: i32 = (1 << offset_bits - (*conv_params).round_1)
        + (1 << offset_bits - (*conv_params).round_1 - 1);
    c_assert!(
        bits >= 0,
        c"bits >= 0",
        c"upstream/aom/av1/common/convolve.c",
        1083,
        c"av1_highbd_dist_wtd_convolve_2d_copy_c"
    );
    let mut y: i32 = 0;
    while y < h {
        let mut x: i32 = 0;
        while x < w {
            let mut res: CONV_BUF_TYPE =
                ((*src.offset((y * src_stride + x) as isize) as i32) << bits) as CONV_BUF_TYPE;
            res = (res as i32 + round_offset) as CONV_BUF_TYPE;
            if (*conv_params).do_average != 0 {
                let mut tmp: i32 = *dst16.offset((y * dst16_stride + x) as isize) as i32;
                if (*conv_params).use_dist_wtd_comp_avg != 0 {
                    tmp = tmp * (*conv_params).fwd_offset as i32
                        + res as i32 * (*conv_params).bck_offset as i32;
                    tmp = tmp >> DIST_PRECISION_BITS;
                } else {
                    tmp = (tmp as i32 + res as i32) as i32;
                    tmp = tmp >> 1;
                }
                tmp = (tmp as i32 - round_offset) as i32;
                *dst.offset((y * dst_stride + x) as isize) =
                    clip_pixel_highbd(tmp as i32 + (1 << bits >> 1) >> bits, bd);
            } else {
                *dst16.offset((y * dst16_stride + x) as isize) = res;
            }
            x += 1;
        }
        y += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_highbd_convolve_2d_scale_c"
)]
pub unsafe extern "C-unwind" fn av1_highbd_convolve_2d_scale_c(
    src: *const u16,
    src_stride: i32,
    dst: *mut u16,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_x: *const InterpFilterParams,
    filter_params_y: *const InterpFilterParams,
    subpel_x_qn: i32,
    x_step_qn: i32,
    subpel_y_qn: i32,
    y_step_qn: i32,
    conv_params: *mut ConvolveParams,
    bd: i32,
) {
    let mut im_block: [i16; 34304] = [0; 34304];
    let im_h: i32 =
        ((h - 1) * y_step_qn + subpel_y_qn >> SCALE_SUBPEL_BITS) + (*filter_params_y).taps as i32;
    let im_stride: i32 = w;
    let fo_vert: i32 = (*filter_params_y).taps as i32 / 2 - 1;
    let fo_horiz: i32 = (*filter_params_x).taps as i32 / 2 - 1;
    let dst16: *mut CONV_BUF_TYPE = (*conv_params).dst;
    let dst16_stride: i32 = (*conv_params).dst_stride;
    let bits: i32 = FILTER_BITS * 2 - (*conv_params).round_0 - (*conv_params).round_1;
    c_assert!(
        bits >= 0,
        c"bits >= 0",
        c"upstream/aom/av1/common/convolve.c",
        1125,
        c"av1_highbd_convolve_2d_scale_c"
    );
    let mut src_horiz: *const u16 = src.offset(-((fo_vert * src_stride) as isize));
    let mut y: i32 = 0;
    while y < im_h {
        let mut x_qn: i32 = subpel_x_qn;
        let mut x: i32 = 0;
        while x < w {
            let src_x: *const u16 =
                &*src_horiz.offset((x_qn >> SCALE_SUBPEL_BITS) as isize) as *const u16;
            let x_filter_idx: i32 = (x_qn & SCALE_SUBPEL_MASK) >> SCALE_EXTRA_BITS;
            c_assert!(
                x_filter_idx < 1 << 4,
                c"x_filter_idx < SUBPEL_SHIFTS",
                c"upstream/aom/av1/common/convolve.c",
                1133,
                c"av1_highbd_convolve_2d_scale_c"
            );
            let x_filter: *const i16 =
                av1_get_interp_filter_subpel_kernel(filter_params_x, x_filter_idx);
            let mut sum: i32 = 1 << bd + FILTER_BITS - 1;
            let mut k: i32 = 0;
            while k < (*filter_params_x).taps as i32 {
                sum = (sum as i32
                    + *x_filter.offset(k as isize) as i32
                        * *src_x.offset((k - fo_horiz) as isize) as i32)
                    as i32;
                k += 1;
            }
            c_assert!(
                (*filter_params_x).taps as i32 > 8 || 0 <= sum && sum < 1 << bd + 7 + 1,
                c"filter_params_x->taps > 8 || (0 <= sum && sum < (1 << (bd + FILTER_BITS + 1)))",
                c"upstream/aom/av1/common/convolve.c",
                1141,
                c"av1_highbd_convolve_2d_scale_c"
            );
            im_block[(y * im_stride + x) as usize] =
                (sum + (1 << (*conv_params).round_0 >> 1) >> (*conv_params).round_0) as i16;
            x += 1;
            x_qn += x_step_qn;
        }
        src_horiz = src_horiz.offset(src_stride as isize);
        y += 1;
    }
    let mut src_vert: *mut i16 = im_block.as_mut_ptr().offset((fo_vert * im_stride) as isize);
    let offset_bits: i32 = bd + 2 * FILTER_BITS - (*conv_params).round_0;
    let mut x_0: i32 = 0;
    while x_0 < w {
        let mut y_qn: i32 = subpel_y_qn;
        let mut y_0: i32 = 0;
        while y_0 < h {
            let src_y: *const i16 = &raw mut *src_vert
                .offset(((y_qn >> SCALE_SUBPEL_BITS) * im_stride) as isize)
                as *mut i16;
            let y_filter_idx: i32 = (y_qn & SCALE_SUBPEL_MASK) >> SCALE_EXTRA_BITS;
            c_assert!(
                y_filter_idx < 1 << 4,
                c"y_filter_idx < SUBPEL_SHIFTS",
                c"upstream/aom/av1/common/convolve.c",
                1156,
                c"av1_highbd_convolve_2d_scale_c"
            );
            let y_filter: *const i16 =
                av1_get_interp_filter_subpel_kernel(filter_params_y, y_filter_idx);
            let mut sum_0: i32 = 1 << offset_bits;
            let mut k_0: i32 = 0;
            while k_0 < (*filter_params_y).taps as i32 {
                sum_0 = (sum_0 as i32
                    + *y_filter.offset(k_0 as isize) as i32
                        * *src_y.offset(((k_0 - fo_vert) * im_stride) as isize) as i32)
                    as i32;
                k_0 += 1;
            }
            c_assert!(
                (*filter_params_y).taps as i32 > 8 || 0 <= sum_0 && sum_0 < 1 << offset_bits + 2,
                c"filter_params_y->taps > 8 || (0 <= sum && sum < (1 << (offset_bits + 2)))",
                c"upstream/aom/av1/common/convolve.c",
                1164,
                c"av1_highbd_convolve_2d_scale_c"
            );
            let res: CONV_BUF_TYPE = (sum_0 + (1 << (*conv_params).round_1 >> 1)
                >> (*conv_params).round_1) as CONV_BUF_TYPE;
            if (*conv_params).is_compound != 0 {
                if (*conv_params).do_average != 0 {
                    let mut tmp: i32 = *dst16.offset((y_0 * dst16_stride + x_0) as isize) as i32;
                    if (*conv_params).use_dist_wtd_comp_avg != 0 {
                        tmp = tmp * (*conv_params).fwd_offset as i32
                            + res as i32 * (*conv_params).bck_offset as i32;
                        tmp = tmp >> DIST_PRECISION_BITS;
                    } else {
                        tmp = (tmp as i32 + res as i32) as i32;
                        tmp = tmp >> 1;
                    }
                    tmp = tmp
                        - ((1 << offset_bits - (*conv_params).round_1)
                            + (1 << offset_bits - (*conv_params).round_1 - 1));
                    *dst.offset((y_0 * dst_stride + x_0) as isize) =
                        clip_pixel_highbd(tmp as i32 + (1 << bits >> 1) >> bits, bd);
                } else {
                    *dst16.offset((y_0 * dst16_stride + x_0) as isize) = res;
                }
            } else {
                let tmp_0: i32 = res as i32
                    - ((1 << offset_bits - (*conv_params).round_1)
                        + (1 << offset_bits - (*conv_params).round_1 - 1));
                *dst.offset((y_0 * dst_stride + x_0) as isize) =
                    clip_pixel_highbd(tmp_0 as i32 + (1 << bits >> 1) >> bits, bd);
            }
            y_0 += 1;
            y_qn += y_step_qn;
        }
        src_vert = src_vert.offset(1);
        x_0 += 1;
    }
}
unsafe extern "C-unwind" fn highbd_convolve_2d_facade_compound(
    src: *const u16,
    src_stride: i32,
    dst: *mut u16,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_x: *const InterpFilterParams,
    filter_params_y: *const InterpFilterParams,
    subpel_x_qn: i32,
    subpel_y_qn: i32,
    conv_params: *mut ConvolveParams,
    bd: i32,
) {
    let need_x: bool = subpel_x_qn != 0;
    let need_y: bool = subpel_y_qn != 0;
    if !need_x && !need_y {
        av1_highbd_dist_wtd_convolve_2d_copy_c(
            src,
            src_stride,
            dst,
            dst_stride,
            w,
            h,
            conv_params,
            bd,
        );
    } else if need_x as i32 != 0 && !need_y {
        av1_highbd_dist_wtd_convolve_x_c(
            src,
            src_stride,
            dst,
            dst_stride,
            w,
            h,
            filter_params_x,
            subpel_x_qn,
            conv_params,
            bd,
        );
    } else if !need_x && need_y as i32 != 0 {
        av1_highbd_dist_wtd_convolve_y_c(
            src,
            src_stride,
            dst,
            dst_stride,
            w,
            h,
            filter_params_y,
            subpel_y_qn,
            conv_params,
            bd,
        );
    } else {
        c_assert!(
            need_x as i32 != 0 && need_y as i32 != 0,
            c"need_x && need_y",
            c"upstream/aom/av1/common/convolve.c",
            1215,
            c"highbd_convolve_2d_facade_compound"
        );
        av1_highbd_dist_wtd_convolve_2d_c(
            src,
            src_stride,
            dst,
            dst_stride,
            w,
            h,
            filter_params_x,
            filter_params_y,
            subpel_x_qn,
            subpel_y_qn,
            conv_params,
            bd,
        );
    };
}
unsafe extern "C-unwind" fn highbd_convolve_2d_facade_single(
    src: *const u16,
    src_stride: i32,
    dst: *mut u16,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_x: *const InterpFilterParams,
    filter_params_y: *const InterpFilterParams,
    subpel_x_qn: i32,
    subpel_y_qn: i32,
    conv_params: *mut ConvolveParams,
    bd: i32,
) {
    let need_x: bool = subpel_x_qn != 0;
    let need_y: bool = subpel_y_qn != 0;
    if !need_x && !need_y {
        aom_highbd_convolve_copy_c(src, src_stride as isize, dst, dst_stride as isize, w, h);
    } else if need_x as i32 != 0 && !need_y {
        av1_highbd_convolve_x_sr_c(
            src,
            src_stride,
            dst,
            dst_stride,
            w,
            h,
            filter_params_x,
            subpel_x_qn,
            conv_params,
            bd,
        );
    } else if !need_x && need_y as i32 != 0 {
        av1_highbd_convolve_y_sr_c(
            src,
            src_stride,
            dst,
            dst_stride,
            w,
            h,
            filter_params_y,
            subpel_y_qn,
            bd,
        );
    } else {
        c_assert!(
            need_x as i32 != 0 && need_y as i32 != 0,
            c"need_x && need_y",
            c"upstream/aom/av1/common/convolve.c",
            1239,
            c"highbd_convolve_2d_facade_single"
        );
        av1_highbd_convolve_2d_sr_c(
            src,
            src_stride,
            dst,
            dst_stride,
            w,
            h,
            filter_params_x,
            filter_params_y,
            subpel_x_qn,
            subpel_y_qn,
            conv_params,
            bd,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_highbd_convolve_2d_facade"
)]
pub unsafe extern "C-unwind" fn av1_highbd_convolve_2d_facade(
    src8: *const u8,
    src_stride: i32,
    dst8: *mut u8,
    dst_stride: i32,
    w: i32,
    h: i32,
    interp_filters: *mut *const InterpFilterParams,
    subpel_x_qn: i32,
    x_step_q4: i32,
    subpel_y_qn: i32,
    y_step_q4: i32,
    scaled: i32,
    conv_params: *mut ConvolveParams,
    bd: i32,
) {
    let src: *const u16 = ((src8 as usize) << 1) as *mut u16;
    let filter_params_x: *const InterpFilterParams = *interp_filters.offset(0);
    let filter_params_y: *const InterpFilterParams = *interp_filters.offset(1);
    let dst: *mut u16 = ((dst8 as usize) << 1) as *mut u16;
    if (*filter_params_x).taps as i32 == 2 || (*filter_params_y).taps as i32 == 2 {
        c_assert!(
            (*filter_params_x).taps as i32 == 2 && (*filter_params_y).taps as i32 == 2,
            c"filter_params_x->taps == 2 && filter_params_y->taps == 2",
            c"upstream/aom/av1/common/convolve.c",
            1264,
            c"av1_highbd_convolve_2d_facade"
        );
        c_assert!(
            scaled == 0,
            c"!scaled",
            c"upstream/aom/av1/common/convolve.c",
            1265,
            c"av1_highbd_convolve_2d_facade"
        );
        if subpel_x_qn != 0 && subpel_y_qn != 0 {
            av1_highbd_convolve_2d_sr_intrabc_c(
                src,
                src_stride,
                dst,
                dst_stride,
                w,
                h,
                filter_params_x,
                filter_params_y,
                subpel_x_qn,
                subpel_y_qn,
                conv_params,
                bd,
            );
            return;
        } else if subpel_x_qn != 0 {
            av1_highbd_convolve_x_sr_intrabc_c(
                src,
                src_stride,
                dst,
                dst_stride,
                w,
                h,
                filter_params_x,
                subpel_x_qn,
                conv_params,
                bd,
            );
            return;
        } else if subpel_y_qn != 0 {
            av1_highbd_convolve_y_sr_intrabc_c(
                src,
                src_stride,
                dst,
                dst_stride,
                w,
                h,
                filter_params_y,
                subpel_y_qn,
                bd,
            );
            return;
        }
    }
    if scaled != 0 {
        if (*conv_params).is_compound != 0 {
            c_assert!(
                !((*conv_params).dst).is_null(),
                c"conv_params->dst != NULL",
                c"upstream/aom/av1/common/convolve.c",
                1285,
                c"av1_highbd_convolve_2d_facade"
            );
        }
        av1_highbd_convolve_2d_scale_c(
            src,
            src_stride,
            dst,
            dst_stride,
            w,
            h,
            filter_params_x,
            filter_params_y,
            subpel_x_qn,
            x_step_q4,
            subpel_y_qn,
            y_step_q4,
            conv_params,
            bd,
        );
    } else if (*conv_params).is_compound != 0 {
        highbd_convolve_2d_facade_compound(
            src,
            src_stride,
            dst,
            dst_stride,
            w,
            h,
            filter_params_x,
            filter_params_y,
            subpel_x_qn,
            subpel_y_qn,
            conv_params,
            bd,
        );
    } else {
        highbd_convolve_2d_facade_single(
            src,
            src_stride,
            dst,
            dst_stride,
            w,
            h,
            filter_params_x,
            filter_params_y,
            subpel_x_qn,
            subpel_y_qn,
            conv_params,
            bd,
        );
    };
}
unsafe extern "C-unwind" fn convolve_add_src_horiz_hip(
    mut src: *const u8,
    src_stride: isize,
    mut dst: *mut u16,
    dst_stride: isize,
    x_filters: *const InterpKernel,
    x0_q4: i32,
    x_step_q4: i32,
    w: i32,
    h: i32,
    round0_bits: i32,
) {
    let bd: i32 = 8;
    src = src.offset(-((SUBPEL_TAPS / 2 - 1) as isize));
    let mut y: i32 = 0;
    while y < h {
        let mut x_q4: i32 = x0_q4;
        let mut x: i32 = 0;
        while x < w {
            let src_x: *const u8 = &*src.offset((x_q4 >> SUBPEL_BITS) as isize) as *const u8;
            let x_filter: *const i16 = (*x_filters.offset((x_q4 & SUBPEL_MASK) as isize)).as_ptr();
            let rounding: i32 = ((*src_x.offset((SUBPEL_TAPS / 2 - 1) as isize) as i32)
                << FILTER_BITS)
                + (1 << bd + FILTER_BITS - 1);
            let sum: i32 = horz_scalar_product(src_x, x_filter) as i32 + rounding;
            *dst.offset(x as isize) = clamp(
                sum + (1 << round0_bits >> 1) >> round0_bits,
                0,
                (1 << bd + 1 + FILTER_BITS - round0_bits) - 1,
            ) as u16;
            x_q4 += x_step_q4;
            x += 1;
        }
        src = src.offset(src_stride as isize);
        dst = dst.offset(dst_stride as isize);
        y += 1;
    }
}
unsafe extern "C-unwind" fn convolve_add_src_vert_hip(
    mut src: *const u16,
    src_stride: isize,
    mut dst: *mut u8,
    dst_stride: isize,
    y_filters: *const InterpKernel,
    y0_q4: i32,
    y_step_q4: i32,
    w: i32,
    h: i32,
    round1_bits: i32,
) {
    let bd: i32 = 8;
    src = src.offset(-((src_stride * (SUBPEL_TAPS / 2 - 1) as isize) as isize));
    let mut x: i32 = 0;
    while x < w {
        let mut y_q4: i32 = y0_q4;
        let mut y: i32 = 0;
        while y < h {
            let src_y: *const u16 =
                &*src.offset(((y_q4 >> SUBPEL_BITS) as isize * src_stride) as isize) as *const u16;
            let y_filter: *const i16 = (*y_filters.offset((y_q4 & SUBPEL_MASK) as isize)).as_ptr();
            let rounding: i32 =
                ((*src_y.offset(((SUBPEL_TAPS / 2 - 1) as isize * src_stride) as isize) as i32)
                    << FILTER_BITS)
                    - (1 << bd + round1_bits - 1);
            let sum: i32 =
                highbd_vert_scalar_product(src_y, src_stride, y_filter) as i32 + rounding;
            *dst.offset((y as isize * dst_stride) as isize) =
                clip_pixel(sum + (1 << round1_bits >> 1) >> round1_bits);
            y_q4 += y_step_q4;
            y += 1;
        }
        src = src.offset(1);
        dst = dst.offset(1);
        x += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_wiener_convolve_add_src_c"
)]
pub unsafe extern "C-unwind" fn av1_wiener_convolve_add_src_c(
    src: *const u8,
    src_stride: isize,
    dst: *mut u8,
    dst_stride: isize,
    filter_x: *const i16,
    x_step_q4: i32,
    filter_y: *const i16,
    y_step_q4: i32,
    w: i32,
    h: i32,
    conv_params: *const WienerConvolveParams,
) {
    let filters_x: *const InterpKernel = get_filter_base(filter_x) as *const InterpKernel;
    let x0_q4: i32 = get_filter_offset(filter_x, filters_x) as i32;
    let filters_y: *const InterpKernel = get_filter_base(filter_y) as *const InterpKernel;
    let y0_q4: i32 = get_filter_offset(filter_y, filters_y) as i32;
    let mut temp: [u16; 33664] = [0; 33664];
    let intermediate_height: i32 = ((h - 1) * y_step_q4 + y0_q4 >> SUBPEL_BITS) + SUBPEL_TAPS - 1;
    memset(
        temp.as_mut_ptr()
            .offset((intermediate_height * MAX_SB_SIZE) as isize) as *mut core::ffi::c_void,
        0,
        MAX_SB_SIZE as usize,
    );
    c_assert!(
        w <= 1 << 7,
        c"w <= MAX_SB_SIZE",
        c"upstream/aom/av1/common/convolve.c",
        1418,
        c"av1_wiener_convolve_add_src_c"
    );
    c_assert!(
        h <= 1 << 7,
        c"h <= MAX_SB_SIZE",
        c"upstream/aom/av1/common/convolve.c",
        1419,
        c"av1_wiener_convolve_add_src_c"
    );
    c_assert!(
        y_step_q4 <= 32,
        c"y_step_q4 <= 32",
        c"upstream/aom/av1/common/convolve.c",
        1420,
        c"av1_wiener_convolve_add_src_c"
    );
    c_assert!(
        x_step_q4 <= 32,
        c"x_step_q4 <= 32",
        c"upstream/aom/av1/common/convolve.c",
        1421,
        c"av1_wiener_convolve_add_src_c"
    );
    convolve_add_src_horiz_hip(
        src.offset(-((src_stride * (SUBPEL_TAPS / 2 - 1) as isize) as isize)),
        src_stride,
        temp.as_mut_ptr(),
        MAX_SB_SIZE as isize,
        filters_x,
        x0_q4,
        x_step_q4,
        w,
        intermediate_height,
        (*conv_params).round_0,
    );
    convolve_add_src_vert_hip(
        temp.as_mut_ptr()
            .offset((MAX_SB_SIZE * (SUBPEL_TAPS / 2 - 1)) as isize),
        MAX_SB_SIZE as isize,
        dst,
        dst_stride,
        filters_y,
        y0_q4,
        y_step_q4,
        w,
        h,
        (*conv_params).round_1,
    );
}
unsafe extern "C-unwind" fn highbd_convolve_add_src_horiz_hip(
    src8: *const u8,
    src_stride: isize,
    mut dst: *mut u16,
    dst_stride: isize,
    x_filters: *const InterpKernel,
    x0_q4: i32,
    x_step_q4: i32,
    w: i32,
    h: i32,
    round0_bits: i32,
    bd: i32,
) {
    let extraprec_clamp_limit: i32 = 1 << bd + 1 + FILTER_BITS - round0_bits;
    let mut src: *mut u16 = ((src8 as usize) << 1) as *mut u16;
    src = src.offset(-((SUBPEL_TAPS / 2 - 1) as isize));
    let mut y: i32 = 0;
    while y < h {
        let mut x_q4: i32 = x0_q4;
        let mut x: i32 = 0;
        while x < w {
            let src_x: *const u16 =
                &raw mut *src.offset((x_q4 >> SUBPEL_BITS) as isize) as *mut u16;
            let x_filter: *const i16 = (*x_filters.offset((x_q4 & SUBPEL_MASK) as isize)).as_ptr();
            let rounding: i32 = ((*src_x.offset((SUBPEL_TAPS / 2 - 1) as isize) as i32)
                << FILTER_BITS)
                + (1 << bd + FILTER_BITS - 1);
            let sum: i32 = highbd_horz_scalar_product(src_x, x_filter) as i32 + rounding;
            *dst.offset(x as isize) = clamp(
                sum + (1 << round0_bits >> 1) >> round0_bits,
                0,
                extraprec_clamp_limit - 1,
            ) as u16;
            x_q4 += x_step_q4;
            x += 1;
        }
        src = src.offset(src_stride as isize);
        dst = dst.offset(dst_stride as isize);
        y += 1;
    }
}
unsafe extern "C-unwind" fn highbd_convolve_add_src_vert_hip(
    mut src: *const u16,
    src_stride: isize,
    dst8: *mut u8,
    dst_stride: isize,
    y_filters: *const InterpKernel,
    y0_q4: i32,
    y_step_q4: i32,
    w: i32,
    h: i32,
    round1_bits: i32,
    bd: i32,
) {
    let mut dst: *mut u16 = ((dst8 as usize) << 1) as *mut u16;
    src = src.offset(-((src_stride * (SUBPEL_TAPS / 2 - 1) as isize) as isize));
    let mut x: i32 = 0;
    while x < w {
        let mut y_q4: i32 = y0_q4;
        let mut y: i32 = 0;
        while y < h {
            let src_y: *const u16 =
                &*src.offset(((y_q4 >> SUBPEL_BITS) as isize * src_stride) as isize) as *const u16;
            let y_filter: *const i16 = (*y_filters.offset((y_q4 & SUBPEL_MASK) as isize)).as_ptr();
            let rounding: i32 =
                ((*src_y.offset(((SUBPEL_TAPS / 2 - 1) as isize * src_stride) as isize) as i32)
                    << FILTER_BITS)
                    - (1 << bd + round1_bits - 1);
            let sum: i32 =
                highbd_vert_scalar_product(src_y, src_stride, y_filter) as i32 + rounding;
            *dst.offset((y as isize * dst_stride) as isize) =
                clip_pixel_highbd(sum + (1 << round1_bits >> 1) >> round1_bits, bd);
            y_q4 += y_step_q4;
            y += 1;
        }
        src = src.offset(1);
        dst = dst.offset(1);
        x += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_highbd_wiener_convolve_add_src_c"
)]
pub unsafe extern "C-unwind" fn av1_highbd_wiener_convolve_add_src_c(
    src: *const u8,
    src_stride: isize,
    dst: *mut u8,
    dst_stride: isize,
    filter_x: *const i16,
    x_step_q4: i32,
    filter_y: *const i16,
    y_step_q4: i32,
    w: i32,
    h: i32,
    conv_params: *const WienerConvolveParams,
    bd: i32,
) {
    let filters_x: *const InterpKernel = get_filter_base(filter_x) as *const InterpKernel;
    let x0_q4: i32 = get_filter_offset(filter_x, filters_x) as i32;
    let filters_y: *const InterpKernel = get_filter_base(filter_y) as *const InterpKernel;
    let y0_q4: i32 = get_filter_offset(filter_y, filters_y) as i32;
    let mut temp: [u16; 33664] = [0; 33664];
    let intermediate_height: i32 = ((h - 1) * y_step_q4 + y0_q4 >> SUBPEL_BITS) + SUBPEL_TAPS;
    c_assert!(
        w <= 1 << 7,
        c"w <= MAX_SB_SIZE",
        c"upstream/aom/av1/common/convolve.c",
        1499,
        c"av1_highbd_wiener_convolve_add_src_c"
    );
    c_assert!(
        h <= 1 << 7,
        c"h <= MAX_SB_SIZE",
        c"upstream/aom/av1/common/convolve.c",
        1500,
        c"av1_highbd_wiener_convolve_add_src_c"
    );
    c_assert!(
        y_step_q4 <= 32,
        c"y_step_q4 <= 32",
        c"upstream/aom/av1/common/convolve.c",
        1501,
        c"av1_highbd_wiener_convolve_add_src_c"
    );
    c_assert!(
        x_step_q4 <= 32,
        c"x_step_q4 <= 32",
        c"upstream/aom/av1/common/convolve.c",
        1502,
        c"av1_highbd_wiener_convolve_add_src_c"
    );
    c_assert!(
        bd + 7 - (*conv_params).round_0 + 2 <= 16,
        c"bd + FILTER_BITS - conv_params->round_0 + 2 <= 16",
        c"upstream/aom/av1/common/convolve.c",
        1503,
        c"av1_highbd_wiener_convolve_add_src_c"
    );
    highbd_convolve_add_src_horiz_hip(
        src.offset(-((src_stride * (SUBPEL_TAPS / 2 - 1) as isize) as isize)),
        src_stride,
        temp.as_mut_ptr(),
        MAX_SB_SIZE as isize,
        filters_x,
        x0_q4,
        x_step_q4,
        w,
        intermediate_height,
        (*conv_params).round_0,
        bd,
    );
    highbd_convolve_add_src_vert_hip(
        temp.as_mut_ptr()
            .offset((MAX_SB_SIZE * (SUBPEL_TAPS / 2 - 1)) as isize),
        MAX_SB_SIZE as isize,
        dst,
        dst_stride,
        filters_y,
        y0_q4,
        y_step_q4,
        w,
        h,
        (*conv_params).round_1,
        bd,
    );
}

#[inline]
pub(crate) extern "C-unwind" fn get_conv_params(
    do_average: i32,
    plane: i32,
    bd: i32,
) -> ConvolveParams {
    return get_conv_params_no_round(do_average, plane, 0 as *mut CONV_BUF_TYPE, 0, 0, bd);
}

#[inline]
pub(crate) extern "C-unwind" fn get_conv_params_no_round(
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
    c_assert!(
        cmp_index == 0 || is_compound != 0,
        c"IMPLIES(cmp_index, is_compound)",
        c"upstream/aom/av1/common/convolve.h",
        73,
        c"get_conv_params_no_round"
    );
    conv_params.is_compound = is_compound;
    conv_params.use_dist_wtd_comp_avg = 0;
    conv_params.round_0 = ROUND0_BITS;
    conv_params.round_1 = if is_compound != 0 {
        COMPOUND_ROUND1_BITS
    } else {
        2 * FILTER_BITS - conv_params.round_0
    };
    let intbufrange: i32 = bd + FILTER_BITS - conv_params.round_0 + 2;
    c_assert!(
        !(bd < 12) || intbufrange <= 16,
        c"IMPLIES(bd < 12, intbufrange <= 16)",
        c"upstream/aom/av1/common/convolve.h",
        82,
        c"get_conv_params_no_round"
    );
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
