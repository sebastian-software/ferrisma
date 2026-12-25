/*
 * Copyright (c) 2022, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/encoder/model_rd.h: the functions and tables that more than one module uses.

use crate::aom_dsp::aom_dsp_rtcd::{aom_highbd_sse, aom_sse};
use crate::aom_dsp::variance::{aom_highbd_sse_odd_size, aom_sse_odd_size};
use crate::av1::common::blockd::{get_plane_block_size, is_cur_buf_hbd};
use crate::av1::common::common_data::{block_size_high, block_size_wide, num_pels_log2_lookup};
use crate::av1::encoder::rd::{av1_model_rd_curvfit, av1_model_rd_from_var_lapndz};
use crate::av1::encoder::rdopt_utils::get_visible_dimensions;
use crate::av1::encoder::types::*;
use crate::platform::libm::log2;
use crate::types::*;

pub(crate) unsafe extern "C-unwind" fn calculate_sse(
    xd: *mut MACROBLOCKD,
    p: *const macroblock_plane,
    pd: *mut macroblockd_plane,
    bw: i32,
    bh: i32,
) -> i64 {
    let mut sse: i64 = 0 as i64;
    let shift: i32 = (*xd).bd - 8;
    if is_cur_buf_hbd(xd) != 0 {
        sse = aom_highbd_sse.expect("non-null function pointer")(
            (*p).src.buf,
            (*p).src.stride,
            (*pd).dst.buf,
            (*pd).dst.stride,
            bw,
            bh,
        );
    } else {
        sse = aom_sse.expect("non-null function pointer")(
            (*p).src.buf,
            (*p).src.stride,
            (*pd).dst.buf,
            (*pd).dst.stride,
            bw,
            bh,
        );
    }
    sse = sse + (1 << shift * 2 >> 1) as i64 >> shift * 2;
    return sse;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn model_rd_for_sb(
    cpi: *const AV1_COMP,
    bsize: BLOCK_SIZE,
    x: *mut MACROBLOCK,
    xd: *mut MACROBLOCKD,
    plane_from: i32,
    plane_to: i32,
    out_rate_sum: *mut i32,
    out_dist_sum: *mut i64,
    skip_txfm_sb: *mut u8,
    skip_sse_sb: *mut i64,
    plane_rate: *mut i32,
    plane_sse: *mut i64,
    plane_dist: *mut i64,
) {
    let mut plane: i32 = 0;
    let ref_0: i32 = (**((*xd).mi).offset(0)).ref_frame[0] as i32;
    let mut rate_sum: i64 = 0 as i64;
    let mut dist_sum: i64 = 0 as i64;
    let mut total_sse: i64 = 0 as i64;
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/model_rd.h\0" as *const u8 as *const core::ffi::c_char,
            219 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"model_rd_for_sb\0"))
                .as_ptr(),
        );
    } else {
    };
    plane = plane_from;
    while plane <= plane_to {
        if plane != 0 && !(*xd).is_chroma_ref {
            break;
        }
        let p: *mut macroblock_plane =
            &raw mut *((*x).plane).as_mut_ptr().offset(plane as isize) as *mut macroblock_plane;
        let pd: *mut macroblockd_plane =
            &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
        let plane_bsize: BLOCK_SIZE =
            get_plane_block_size(bsize, (*pd).subsampling_x, (*pd).subsampling_y) as BLOCK_SIZE;
        if cfg!(debug_assertions) as i32 != 0 && !((plane_bsize as i32) < BLOCK_SIZES_ALL as i32) {
            crate::platform::ferrisma_assert_fail(
                b"plane_bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/model_rd.h\0" as *const u8 as *const core::ffi::c_char,
                227 as u32,
                (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                    *b"model_rd_for_sb\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let bw: i32 = block_size_wide[plane_bsize as usize] as i32;
        let bh: i32 = block_size_high[plane_bsize as usize] as i32;
        let mut sse: i64 = 0;
        let mut rate: i32 = 0;
        let mut dist: i64 = 0;
        sse = calculate_sse(xd, p, pd, bw, bh);
        model_rd_from_sse(
            cpi,
            x,
            plane_bsize,
            plane,
            sse,
            bw * bh,
            &raw mut rate,
            &raw mut dist,
        );
        if plane == 0 {
            (*x).pred_sse[ref_0 as usize] = (if sse
                < (2147483647 as u32)
                    .wrapping_mul(2 as u32)
                    .wrapping_add(1 as u32) as i64
            {
                sse
            } else {
                (2147483647 as u32)
                    .wrapping_mul(2 as u32)
                    .wrapping_add(1 as u32) as i64
            }) as u32;
        }
        total_sse += sse;
        rate_sum += rate as i64;
        dist_sum += dist;
        if !plane_rate.is_null() {
            *plane_rate.offset(plane as isize) = rate;
        }
        if !plane_sse.is_null() {
            *plane_sse.offset(plane as isize) = sse;
        }
        if !plane_dist.is_null() {
            *plane_dist.offset(plane as isize) = dist;
        }
        if cfg!(debug_assertions) as i32 != 0 && !(rate_sum >= 0 as i64) {
            crate::platform::ferrisma_assert_fail(
                b"rate_sum >= 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/model_rd.h\0" as *const u8 as *const core::ffi::c_char,
                246 as u32,
                (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                    *b"model_rd_for_sb\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        plane += 1;
    }
    if !skip_txfm_sb.is_null() {
        *skip_txfm_sb = (total_sse == 0 as i64) as i32 as u8;
    }
    if !skip_sse_sb.is_null() {
        *skip_sse_sb = total_sse << 4;
    }
    rate_sum = if rate_sum < 2147483647 as i64 {
        rate_sum
    } else {
        2147483647 as i64
    };
    *out_rate_sum = rate_sum as i32;
    *out_dist_sum = dist_sum;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn model_rd_for_sb_with_curvfit(
    cpi: *const AV1_COMP,
    bsize: BLOCK_SIZE,
    x: *mut MACROBLOCK,
    xd: *mut MACROBLOCKD,
    plane_from: i32,
    plane_to: i32,
    out_rate_sum: *mut i32,
    out_dist_sum: *mut i64,
    skip_txfm_sb: *mut u8,
    skip_sse_sb: *mut i64,
    plane_rate: *mut i32,
    plane_sse: *mut i64,
    plane_dist: *mut i64,
) {
    let ref_0: i32 = (**((*xd).mi).offset(0)).ref_frame[0] as i32;
    let mut rate_sum: i64 = 0 as i64;
    let mut dist_sum: i64 = 0 as i64;
    let mut total_sse: i64 = 0 as i64;
    let mut plane: i32 = plane_from;
    while plane <= plane_to {
        if plane != 0 && !(*xd).is_chroma_ref {
            break;
        }
        let pd: *mut macroblockd_plane =
            &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
        let plane_bsize: BLOCK_SIZE =
            get_plane_block_size(bsize, (*pd).subsampling_x, (*pd).subsampling_y) as BLOCK_SIZE;
        let mut dist: i64 = 0;
        let mut sse: i64 = 0;
        let mut rate: i32 = 0;
        let mut bw: i32 = 0;
        let mut bh: i32 = 0;
        let p: *const macroblock_plane =
            &raw mut *((*x).plane).as_mut_ptr().offset(plane as isize) as *mut macroblock_plane;
        let block_width: i32 = block_size_wide[plane_bsize as usize] as i32;
        let block_height: i32 = block_size_high[plane_bsize as usize] as i32;
        get_visible_dimensions(
            x,
            plane,
            plane_bsize,
            0,
            0,
            block_width,
            block_height,
            1 != 0,
            &raw mut bw,
            &raw mut bh,
        );
        sse = pixel_dist_visible_only(
            cpi,
            x,
            (*p).src.buf,
            (*p).src.stride,
            (*pd).dst.buf,
            (*pd).dst.stride,
            plane_bsize,
            block_height,
            block_width,
            bh,
            bw,
        ) as i64;
        model_rd_with_curvfit(
            cpi,
            x,
            plane_bsize,
            plane,
            sse,
            bw * bh,
            &raw mut rate,
            &raw mut dist,
        );
        if plane == 0 {
            (*x).pred_sse[ref_0 as usize] = (if sse
                < (2147483647 as u32)
                    .wrapping_mul(2 as u32)
                    .wrapping_add(1 as u32) as i64
            {
                sse
            } else {
                (2147483647 as u32)
                    .wrapping_mul(2 as u32)
                    .wrapping_add(1 as u32) as i64
            }) as u32;
        }
        total_sse += sse;
        rate_sum += rate as i64;
        dist_sum += dist;
        if !plane_rate.is_null() {
            *plane_rate.offset(plane as isize) = rate;
        }
        if !plane_sse.is_null() {
            *plane_sse.offset(plane as isize) = sse;
        }
        if !plane_dist.is_null() {
            *plane_dist.offset(plane as isize) = dist;
        }
        plane += 1;
    }
    if !skip_txfm_sb.is_null() {
        *skip_txfm_sb = (rate_sum == 0 as i64) as i32 as u8;
    }
    if !skip_sse_sb.is_null() {
        *skip_sse_sb = total_sse << 4;
    }
    *out_rate_sum = rate_sum as i32;
    *out_dist_sum = dist_sum;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn model_rd_from_sse(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    plane_bsize: BLOCK_SIZE,
    plane: i32,
    sse: i64,
    num_samples: i32,
    rate: *mut i32,
    dist: *mut i64,
) {
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let p: *const macroblock_plane =
        &*((*x).plane).as_ptr().offset(plane as isize) as *const macroblock_plane;
    let dequant_shift: i32 = if is_cur_buf_hbd(xd) != 0 {
        (*xd).bd - 5
    } else {
        3
    };
    if (*cpi).sf.rd_sf.simple_model_rd_from_var != 0 {
        let square_error: i64 = sse;
        let quantizer: i32 = *((*p).dequant_QTX).offset(1) as i32 >> dequant_shift;
        if quantizer < 120 {
            *rate = (if (square_error * (280 - quantizer) as i64 >> 16 - 9) < 2147483647 as i64 {
                square_error * (280 - quantizer) as i64 >> 16 - 9
            } else {
                2147483647 as i64
            }) as i32;
        } else {
            *rate = 0;
        }
        if cfg!(debug_assertions) as i32 != 0 && !(*rate >= 0) {
            crate::platform::ferrisma_assert_fail(
                b"*rate >= 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/model_rd.h\0" as *const u8 as *const core::ffi::c_char,
                150 as u32,
                (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                    *b"model_rd_from_sse\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        *dist = square_error * quantizer as i64 >> 8;
    } else {
        av1_model_rd_from_var_lapndz(
            sse,
            num_pels_log2_lookup[plane_bsize as usize] as u32,
            (*((*p).dequant_QTX).offset(1) as i32 >> dequant_shift) as u32,
            rate,
            dist,
        );
    }
    *dist <<= 4;
}

pub(crate) static model_rd_sb_fn: [model_rd_for_sb_type; 2] =
    [Some(model_rd_for_sb), Some(model_rd_for_sb_with_curvfit)];

pub(crate) static model_rd_sse_fn: [model_rd_from_sse_type; 2] =
    [Some(model_rd_from_sse), Some(model_rd_with_curvfit)];

#[inline]
pub(crate) unsafe extern "C-unwind" fn model_rd_with_curvfit(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    plane_bsize: BLOCK_SIZE,
    plane: i32,
    sse: i64,
    num_samples: i32,
    rate: *mut i32,
    dist: *mut i64,
) {
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let p: *const macroblock_plane =
        &*((*x).plane).as_ptr().offset(plane as isize) as *const macroblock_plane;
    let dequant_shift: i32 = if is_cur_buf_hbd(xd) != 0 {
        (*xd).bd - 5
    } else {
        3
    };
    let qstep: i32 = if *((*p).dequant_QTX).offset(1) as i32 >> dequant_shift > 1 {
        *((*p).dequant_QTX).offset(1) as i32 >> dequant_shift
    } else {
        1
    };
    if sse == 0 as i64 {
        if !rate.is_null() {
            *rate = 0;
        }
        if !dist.is_null() {
            *dist = 0 as i64;
        }
        return;
    }
    let sse_norm: f64 = sse as f64 / num_samples as f64;
    let qstepsqr: f64 = qstep as f64 * qstep as f64;
    let xqr: f64 = log2(sse_norm / qstepsqr) as f64;
    let mut rate_dist_f: [f64; 2] = [0.; 2];
    av1_model_rd_curvfit(plane_bsize, sse_norm, xqr, rate_dist_f.as_mut_ptr());
    let dist_f: f64 = rate_dist_f[1] * sse_norm;
    let mut rate_i: i32 = ((if 0.0f64 > rate_dist_f[0] * num_samples as f64 {
        0.0f64
    } else {
        rate_dist_f[0] * num_samples as f64
    }) + 0.5f64) as i32;
    let mut dist_i: i64 = ((if 0.0f64 > dist_f * num_samples as f64 {
        0.0f64
    } else {
        dist_f * num_samples as f64
    }) + 0.5f64) as i64;
    if rate_i == 0 {
        dist_i = sse << 4;
    } else if (rate_i as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
        + dist_i * (1 << RDDIV_BITS) as i64
        >= (0 as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
            + (sse << 4) * (1 << RDDIV_BITS) as i64
    {
        rate_i = 0;
        dist_i = sse << 4;
    }
    if !rate.is_null() {
        *rate = rate_i;
    }
    if !dist.is_null() {
        *dist = dist_i;
    }
}

pub(crate) unsafe extern "C-unwind" fn pixel_dist_visible_only(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    src: *const u8,
    src_stride: i32,
    dst: *const u8,
    dst_stride: i32,
    tx_bsize: BLOCK_SIZE,
    txb_rows: i32,
    txb_cols: i32,
    visible_rows: i32,
    visible_cols: i32,
) -> u32 {
    if visible_rows == 0 || visible_cols == 0 {
        return 0 as u32;
    }
    let mut sse: u32 = 0;
    if txb_rows == visible_rows && txb_cols == visible_cols {
        ((*(*cpi).ppi).fn_ptr[tx_bsize as usize].vf).expect("non-null function pointer")(
            src,
            src_stride,
            dst,
            dst_stride,
            &raw mut sse,
        );
        return sse;
    }
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    if is_cur_buf_hbd(xd) != 0 {
        let mut sse64: u64 = 0;
        if visible_rows % 4 == 0 && visible_cols % 4 == 0 {
            sse64 = aom_highbd_sse.expect("non-null function pointer")(
                src,
                src_stride,
                dst,
                dst_stride,
                visible_cols,
                visible_rows,
            ) as u64;
        } else {
            sse64 = aom_highbd_sse_odd_size(
                src,
                src_stride,
                dst,
                dst_stride,
                visible_cols,
                visible_rows,
            );
        }
        return (sse64.wrapping_add((1 << ((*xd).bd - 8) * 2 >> 1) as u64) >> ((*xd).bd - 8) * 2)
            as u32;
    }
    if visible_rows % 4 == 0 && visible_cols % 4 == 0 {
        sse = aom_sse.expect("non-null function pointer")(
            src,
            src_stride,
            dst,
            dst_stride,
            visible_cols,
            visible_rows,
        ) as u32;
    } else {
        sse = aom_sse_odd_size(src, src_stride, dst, dst_stride, visible_cols, visible_rows) as u32;
    }
    return sse;
}
