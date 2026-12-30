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
use crate::platform::c_assert;
use crate::types::*;

#[forbid(unsafe_code)]
pub(crate) mod core_impl {
    use super::*;

    #[inline]
    pub(crate) fn scale_sse_to_8bit(sse: i64, bd: i32) -> i64 {
        let shift = bd - 8;
        (sse + ((1i32 << (shift * 2)) >> 1) as i64) >> (shift * 2)
    }

    #[inline]
    pub(crate) fn scale_highbd_visible_sse(sse64: u64, bd: i32) -> u32 {
        let shift = (bd - 8) * 2;
        (sse64.wrapping_add(((1i32 << shift) >> 1) as u64) >> shift) as u32
    }

    #[inline]
    pub(crate) fn clamp_pred_sse(sse: i64) -> u32 {
        if sse < u32::MAX as i64 {
            sse as u32
        } else {
            u32::MAX
        }
    }

    #[inline]
    pub(crate) fn dequant_shift(is_hbd: bool, bd: i32) -> i32 {
        if is_hbd {
            bd - 5
        } else {
            3
        }
    }

    #[inline]
    pub(crate) fn model_rd_from_sse(
        simple_model_rd_from_var: bool,
        plane_bsize: BLOCK_SIZE,
        sse: i64,
        dequant_ac: i16,
        is_hbd: bool,
        bd: i32,
        mut lapndz: impl FnMut(i64, u32, u32) -> (i32, i64),
    ) -> (i32, i64) {
        let shift = dequant_shift(is_hbd, bd);
        let quantizer = i32::from(dequant_ac) >> shift;
        let (rate, mut dist) = if simple_model_rd_from_var {
            let rate = if quantizer < 120 {
                let raw = (sse * i64::from(280 - quantizer)) >> (16 - 9);
                raw.min(i32::MAX as i64) as i32
            } else {
                0
            };
            c_assert!(
                rate >= 0,
                c"*rate >= 0",
                c"upstream/aom/av1/encoder/model_rd.h",
                150,
                c"model_rd_from_sse"
            );
            let dist = (sse * i64::from(quantizer)) >> 8;
            (rate, dist)
        } else {
            lapndz(
                sse,
                num_pels_log2_lookup[plane_bsize as usize] as u32,
                quantizer as u32,
            )
        };
        dist <<= 4;
        (rate, dist)
    }

    #[inline]
    pub(crate) fn model_rd_with_curvfit(
        plane_bsize: BLOCK_SIZE,
        sse: i64,
        num_samples: i32,
        dequant_ac: i16,
        is_hbd: bool,
        bd: i32,
        rdmult: i32,
        mut curvfit: impl FnMut(BLOCK_SIZE, f64, f64) -> [f64; 2],
    ) -> (i32, i64) {
        let shift = dequant_shift(is_hbd, bd);
        let qstep = (i32::from(dequant_ac) >> shift).max(1);
        if sse == 0 {
            return (0, 0);
        }
        let sse_norm = sse as f64 / num_samples as f64;
        let qstepsqr = qstep as f64 * qstep as f64;
        let xqr = (sse_norm / qstepsqr).log2();
        let rate_dist_f = curvfit(plane_bsize, sse_norm, xqr);
        let dist_f = rate_dist_f[1] * sse_norm;
        let rate_prod = rate_dist_f[0] * num_samples as f64;
        let mut rate_i = ((if 0.0f64 > rate_prod {
            0.0f64
        } else {
            rate_prod
        }) + 0.5f64) as i32;
        let dist_prod = dist_f * num_samples as f64;
        let mut dist_i = ((if 0.0f64 > dist_prod {
            0.0f64
        } else {
            dist_prod
        }) + 0.5f64) as i64;
        if rate_i == 0 {
            dist_i = sse << 4;
        } else if (((i64::from(rate_i) * i64::from(rdmult) + ((1 << 9) >> 1) as i64) >> 9)
            + dist_i * (1 << RDDIV_BITS) as i64)
            >= (((0i64 * i64::from(rdmult) + ((1 << 9) >> 1) as i64) >> 9)
                + (sse << 4) * (1 << RDDIV_BITS) as i64)
        {
            rate_i = 0;
            dist_i = sse << 4;
        }
        (rate_i, dist_i)
    }

    pub(crate) struct ModelRdSbSummary {
        pub rate_sum: i32,
        pub dist_sum: i64,
        pub skip_txfm_sb: u8,
        pub skip_sse_sb: i64,
        pub luma_pred_sse: Option<u32>,
    }

    #[inline]
    pub(crate) fn model_rd_for_sb(
        bsize: BLOCK_SIZE,
        is_chroma_ref: bool,
        plane_from: i32,
        plane_to: i32,
        mut eval_plane: impl FnMut(i32) -> (i64, i32, i64),
        mut on_plane_result: impl FnMut(i32, i32, i64, i64),
    ) -> ModelRdSbSummary {
        let mut rate_sum: i64 = 0;
        let mut dist_sum: i64 = 0;
        let mut total_sse: i64 = 0;
        let mut luma_pred_sse = None;
        c_assert!(
            (bsize as i32) < BLOCK_SIZES_ALL as i32,
            c"bsize < BLOCK_SIZES_ALL",
            c"upstream/aom/av1/encoder/model_rd.h",
            219,
            c"model_rd_for_sb"
        );
        for plane in plane_from..=plane_to {
            if plane != 0 && !is_chroma_ref {
                break;
            }
            let (sse, rate, dist) = eval_plane(plane);
            if plane == 0 {
                luma_pred_sse = Some(clamp_pred_sse(sse));
            }
            total_sse += sse;
            rate_sum += i64::from(rate);
            dist_sum += dist;
            on_plane_result(plane, rate, sse, dist);
            c_assert!(
                rate_sum >= 0,
                c"rate_sum >= 0",
                c"upstream/aom/av1/encoder/model_rd.h",
                246,
                c"model_rd_for_sb"
            );
        }
        ModelRdSbSummary {
            rate_sum: rate_sum.min(i32::MAX as i64) as i32,
            dist_sum,
            skip_txfm_sb: u8::from(total_sse == 0),
            skip_sse_sb: total_sse << 4,
            luma_pred_sse,
        }
    }

    #[inline]
    pub(crate) fn model_rd_for_sb_with_curvfit(
        is_chroma_ref: bool,
        plane_from: i32,
        plane_to: i32,
        mut eval_plane: impl FnMut(i32) -> (i64, i32, i64),
        mut on_plane_result: impl FnMut(i32, i32, i64, i64),
    ) -> ModelRdSbSummary {
        let mut rate_sum: i64 = 0;
        let mut dist_sum: i64 = 0;
        let mut total_sse: i64 = 0;
        let mut luma_pred_sse = None;
        for plane in plane_from..=plane_to {
            if plane != 0 && !is_chroma_ref {
                break;
            }
            let (sse, rate, dist) = eval_plane(plane);
            if plane == 0 {
                luma_pred_sse = Some(clamp_pred_sse(sse));
            }
            total_sse += sse;
            rate_sum += i64::from(rate);
            dist_sum += dist;
            on_plane_result(plane, rate, sse, dist);
        }
        ModelRdSbSummary {
            rate_sum: rate_sum as i32,
            dist_sum,
            skip_txfm_sb: u8::from(rate_sum == 0),
            skip_sse_sb: total_sse << 4,
            luma_pred_sse,
        }
    }

    #[inline]
    pub(crate) fn pixel_dist_visible_only(
        txb_rows: i32,
        txb_cols: i32,
        visible_rows: i32,
        visible_cols: i32,
        is_hbd: bool,
        bd: i32,
        mut eval_full_vf: impl FnMut() -> u32,
        mut eval_highbd_even: impl FnMut(i32, i32) -> u64,
        mut eval_highbd_odd: impl FnMut(i32, i32) -> u64,
        mut eval_lowbd_even: impl FnMut(i32, i32) -> u32,
        mut eval_lowbd_odd: impl FnMut(i32, i32) -> u32,
    ) -> u32 {
        if visible_rows == 0 || visible_cols == 0 {
            return 0;
        }
        if txb_rows == visible_rows && txb_cols == visible_cols {
            return eval_full_vf();
        }
        let even_4x4 = visible_rows % 4 == 0 && visible_cols % 4 == 0;
        if is_hbd {
            let sse64 = if even_4x4 {
                eval_highbd_even(visible_cols, visible_rows)
            } else {
                eval_highbd_odd(visible_cols, visible_rows)
            };
            return scale_highbd_visible_sse(sse64, bd);
        }
        if even_4x4 {
            eval_lowbd_even(visible_cols, visible_rows)
        } else {
            eval_lowbd_odd(visible_cols, visible_rows)
        }
    }
}

// SAFETY: caller guarantees `xd`, `p`, and `pd` point to valid structs and
// `(*p).src.buf` / `(*pd).dst.buf` cover `bh` rows of `bw` samples at their
// respective strides with the alignment and padding required by the RTCD
// `aom_sse` / `aom_highbd_sse` kernels (and `CONVERT_TO_BYTEPTR` encoding when
// high bit depth is active).
pub(crate) unsafe extern "C-unwind" fn calculate_sse(
    xd: *mut MACROBLOCKD,
    p: *const macroblock_plane,
    pd: *mut macroblockd_plane,
    bw: i32,
    bh: i32,
) -> i64 {
    let sse = if is_cur_buf_hbd(xd) != 0 {
        aom_highbd_sse.expect("non-null function pointer")(
            (*p).src.buf,
            (*p).src.stride,
            (*pd).dst.buf,
            (*pd).dst.stride,
            bw,
            bh,
        )
    } else {
        aom_sse.expect("non-null function pointer")(
            (*p).src.buf,
            (*p).src.stride,
            (*pd).dst.buf,
            (*pd).dst.stride,
            bw,
            bh,
        )
    };
    core_impl::scale_sse_to_8bit(sse, (*xd).bd)
}

// SAFETY: caller guarantees `cpi`, `x`, `xd`, `out_rate_sum`, and `out_dist_sum`
// are valid pointers, `(*xd).mi` has a valid entry 0, plane buffers for
// `plane_from..=plane_to` meet `calculate_sse` preconditions, and each non-null
// optional output pointer (`skip_txfm_sb`, `skip_sse_sb`, `plane_rate`,
// `plane_sse`, `plane_dist`) is writable for the active plane indices.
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
    let ref_0 = (**(*xd).mi).ref_frame[0] as usize;
    let summary = core_impl::model_rd_for_sb(
        bsize,
        (*xd).is_chroma_ref,
        plane_from,
        plane_to,
        |plane| {
            let p = (*x).plane.as_mut_ptr().offset(plane as isize);
            let pd = (*xd).plane.as_mut_ptr().offset(plane as isize);
            let plane_bsize = get_plane_block_size(bsize, (*pd).subsampling_x, (*pd).subsampling_y);
            c_assert!(
                (plane_bsize as i32) < BLOCK_SIZES_ALL as i32,
                c"plane_bsize < BLOCK_SIZES_ALL",
                c"upstream/aom/av1/encoder/model_rd.h",
                227,
                c"model_rd_for_sb"
            );
            let bw = block_size_wide[plane_bsize as usize] as i32;
            let bh = block_size_high[plane_bsize as usize] as i32;
            let sse = calculate_sse(xd, p, pd, bw, bh);
            let mut rate = 0i32;
            let mut dist = 0i64;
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
            (sse, rate, dist)
        },
        |plane, rate, sse, dist| {
            if !plane_rate.is_null() {
                *plane_rate.offset(plane as isize) = rate;
            }
            if !plane_sse.is_null() {
                *plane_sse.offset(plane as isize) = sse;
            }
            if !plane_dist.is_null() {
                *plane_dist.offset(plane as isize) = dist;
            }
        },
    );
    if let Some(pred_sse) = summary.luma_pred_sse {
        (*x).pred_sse[ref_0] = pred_sse;
    }
    if !skip_txfm_sb.is_null() {
        *skip_txfm_sb = summary.skip_txfm_sb;
    }
    if !skip_sse_sb.is_null() {
        *skip_sse_sb = summary.skip_sse_sb;
    }
    *out_rate_sum = summary.rate_sum;
    *out_dist_sum = summary.dist_sum;
}

// SAFETY: caller guarantees `cpi`, `x`, `xd`, `out_rate_sum`, and `out_dist_sum`
// are valid pointers, `(*xd).mi` has a valid entry 0, plane buffers for
// `plane_from..=plane_to` meet `pixel_dist_visible_only` preconditions, and each
// non-null optional output pointer is writable for the active plane indices.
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
    let ref_0 = (**(*xd).mi).ref_frame[0] as usize;
    let summary = core_impl::model_rd_for_sb_with_curvfit(
        (*xd).is_chroma_ref,
        plane_from,
        plane_to,
        |plane| {
            let pd = (*xd).plane.as_mut_ptr().offset(plane as isize);
            let plane_bsize = get_plane_block_size(bsize, (*pd).subsampling_x, (*pd).subsampling_y);
            let p: *const macroblock_plane = (*x).plane.as_mut_ptr().offset(plane as isize);
            let block_width = block_size_wide[plane_bsize as usize] as i32;
            let block_height = block_size_high[plane_bsize as usize] as i32;
            let mut bw = 0i32;
            let mut bh = 0i32;
            get_visible_dimensions(
                x,
                plane,
                plane_bsize,
                0,
                0,
                block_width,
                block_height,
                true,
                &raw mut bw,
                &raw mut bh,
            );
            let sse = pixel_dist_visible_only(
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
            let mut rate = 0i32;
            let mut dist = 0i64;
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
            (sse, rate, dist)
        },
        |plane, rate, sse, dist| {
            if !plane_rate.is_null() {
                *plane_rate.offset(plane as isize) = rate;
            }
            if !plane_sse.is_null() {
                *plane_sse.offset(plane as isize) = sse;
            }
            if !plane_dist.is_null() {
                *plane_dist.offset(plane as isize) = dist;
            }
        },
    );
    if let Some(pred_sse) = summary.luma_pred_sse {
        (*x).pred_sse[ref_0] = pred_sse;
    }
    if !skip_txfm_sb.is_null() {
        *skip_txfm_sb = summary.skip_txfm_sb;
    }
    if !skip_sse_sb.is_null() {
        *skip_sse_sb = summary.skip_sse_sb;
    }
    *out_rate_sum = summary.rate_sum;
    *out_dist_sum = summary.dist_sum;
}

// SAFETY: caller guarantees `cpi`, `x`, `rate`, and `dist` are valid pointers,
// `plane` is in `0..MAX_MB_PLANE`, and `(*x).plane[plane].dequant_QTX` has at
// least 2 readable entries.
#[inline]
pub(crate) unsafe extern "C-unwind" fn model_rd_from_sse(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    plane_bsize: BLOCK_SIZE,
    plane: i32,
    sse: i64,
    _num_samples: i32,
    rate: *mut i32,
    dist: *mut i64,
) {
    let xd = &raw const (*x).e_mbd;
    let p = (*x).plane.as_ptr().offset(plane as isize);
    let (r, d) = core_impl::model_rd_from_sse(
        (*cpi).sf.rd_sf.simple_model_rd_from_var != 0,
        plane_bsize,
        sse,
        *(*p).dequant_QTX.offset(1),
        is_cur_buf_hbd(xd) != 0,
        (*xd).bd,
        |s, log2_pels, qstep| {
            let mut r = 0i32;
            let mut d = 0i64;
            av1_model_rd_from_var_lapndz(s, log2_pels, qstep, &raw mut r, &raw mut d);
            (r, d)
        },
    );
    *rate = r;
    *dist = d;
}

pub(crate) static model_rd_sb_fn: [model_rd_for_sb_type; 2] =
    [Some(model_rd_for_sb), Some(model_rd_for_sb_with_curvfit)];

pub(crate) static model_rd_sse_fn: [model_rd_from_sse_type; 2] =
    [Some(model_rd_from_sse), Some(model_rd_with_curvfit)];

// SAFETY: caller guarantees `x` is valid, `plane` is in `0..MAX_MB_PLANE`,
// `(*x).plane[plane].dequant_QTX` has at least 2 readable entries, and `rate`
// and `dist` are valid for writes when non-null.
#[inline]
pub(crate) unsafe extern "C-unwind" fn model_rd_with_curvfit(
    _cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    plane_bsize: BLOCK_SIZE,
    plane: i32,
    sse: i64,
    num_samples: i32,
    rate: *mut i32,
    dist: *mut i64,
) {
    let xd = &raw const (*x).e_mbd;
    let p = (*x).plane.as_ptr().offset(plane as isize);
    let (rate_i, dist_i) = core_impl::model_rd_with_curvfit(
        plane_bsize,
        sse,
        num_samples,
        *(*p).dequant_QTX.offset(1),
        is_cur_buf_hbd(xd) != 0,
        (*xd).bd,
        (*x).rdmult,
        |bsize, sse_norm, xqr| {
            let mut rate_dist_f = [0.0f64; 2];
            av1_model_rd_curvfit(bsize, sse_norm, xqr, rate_dist_f.as_mut_ptr());
            rate_dist_f
        },
    );
    if !rate.is_null() {
        *rate = rate_i;
    }
    if !dist.is_null() {
        *dist = dist_i;
    }
}

// SAFETY: caller guarantees `cpi` and `x` are valid, `(*cpi).ppi` is valid with
// an initialized `fn_ptr[tx_bsize].vf` function pointer when the full block is
// visible, and `src`/`dst` point to readable sample buffers covering
// `visible_rows` x `visible_cols` at `src_stride`/`dst_stride` meeting the
// alignment and padding preconditions of the selected RTCD SSE/variance kernel.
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
    let xd = &raw const (*x).e_mbd;
    core_impl::pixel_dist_visible_only(
        txb_rows,
        txb_cols,
        visible_rows,
        visible_cols,
        is_cur_buf_hbd(xd) != 0,
        (*xd).bd,
        || {
            let mut sse = 0u32;
            ((*(*cpi).ppi).fn_ptr[tx_bsize as usize].vf).expect("non-null function pointer")(
                src,
                src_stride,
                dst,
                dst_stride,
                &raw mut sse,
            );
            sse
        },
        |w, h| {
            aom_highbd_sse.expect("non-null function pointer")(
                src, src_stride, dst, dst_stride, w, h,
            ) as u64
        },
        |w, h| aom_highbd_sse_odd_size(src, src_stride, dst, dst_stride, w, h),
        |w, h| {
            aom_sse.expect("non-null function pointer")(src, src_stride, dst, dst_stride, w, h)
                as u32
        },
        |w, h| aom_sse_odd_size(src, src_stride, dst, dst_stride, w, h) as u32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sse_scaling_and_clamping() {
        assert_eq!(core_impl::scale_sse_to_8bit(1024, 8), 1024);
        assert_eq!(core_impl::scale_sse_to_8bit(1024, 10), 1024 >> 4);
        assert_eq!(core_impl::scale_sse_to_8bit(4096, 12), 4096 >> 8);
        assert_eq!(core_impl::scale_highbd_visible_sse(1 << 20, 10), 1 << 16);
        assert_eq!(core_impl::clamp_pred_sse(0), 0);
        assert_eq!(core_impl::clamp_pred_sse(12345), 12345);
        assert_eq!(
            core_impl::clamp_pred_sse(i64::from(u32::MAX) + 500),
            u32::MAX
        );
    }

    #[test]
    fn model_rd_from_sse_simple_and_lapndz_paths() {
        assert_eq!(
            core_impl::model_rd_from_sse(
                true,
                BLOCK_4X4 as BLOCK_SIZE,
                0,
                64,
                false,
                8,
                |_, _, _| (0, 0)
            ),
            (0, 0)
        );
        let (rate_s, dist_s) = core_impl::model_rd_from_sse(
            true,
            BLOCK_4X4 as BLOCK_SIZE,
            4096,
            64,
            false,
            8,
            |_, _, _| unreachable!(),
        );
        assert!(rate_s > 0);
        assert!(dist_s > 0);

        let (rate_l, dist_l) = core_impl::model_rd_from_sse(
            false,
            BLOCK_8X8 as BLOCK_SIZE,
            4096,
            64,
            false,
            8,
            |sse, n_log2, qstep| {
                assert_eq!(sse, 4096);
                assert_eq!(n_log2, 6);
                assert_eq!(qstep, 8);
                (120, 300)
            },
        );
        assert_eq!((rate_l, dist_l), (120, 300 << 4));
    }

    #[test]
    fn model_rd_with_curvfit_zero_and_positive_sse() {
        let (r0, d0) = core_impl::model_rd_with_curvfit(
            BLOCK_8X8 as BLOCK_SIZE,
            0,
            64,
            64,
            false,
            8,
            100,
            |_, _, _| unreachable!("should not evaluate curve on zero SSE"),
        );
        assert_eq!((r0, d0), (0, 0));

        // Curve returns worse RD than skipping -> falls back to rate=0, dist=sse<<4
        let (r_skip, d_skip) = core_impl::model_rd_with_curvfit(
            BLOCK_8X8 as BLOCK_SIZE,
            1000,
            64,
            64,
            false,
            8,
            100,
            |_, _, _| [1000.0, 20.0],
        );
        assert_eq!((r_skip, d_skip), (0, 1000 << 4));

        // Curve returns low rate and small distortion -> accepts modeled estimate
        let (r_est, d_est) = core_impl::model_rd_with_curvfit(
            BLOCK_8X8 as BLOCK_SIZE,
            10000,
            64,
            64,
            false,
            8,
            10,
            |_, _, _| [0.5, 0.1],
        );
        assert!(r_est > 0);
        assert!(d_est < (10000 << 4));
    }

    #[test]
    fn model_rd_for_sb_and_pixel_dist_visible_only_dispatch() {
        let mut reported = Vec::new();
        let sum = core_impl::model_rd_for_sb(
            BLOCK_16X16 as BLOCK_SIZE,
            true,
            0,
            2,
            |p| ((p as i64 + 1) * 100, (p + 1) * 50, (p as i64 + 1) * 1600),
            |p, r, s, d| reported.push((p, r, s, d)),
        );
        assert_eq!(reported.len(), 3);
        assert_eq!(sum.rate_sum, 50 + 100 + 150);
        assert_eq!(sum.dist_sum, 1600 + 3200 + 4800);
        assert_eq!(sum.skip_txfm_sb, 0);
        assert_eq!(sum.skip_sse_sb, (100 + 200 + 300) << 4);
        assert_eq!(sum.luma_pred_sse, Some(100));

        let d_full = core_impl::pixel_dist_visible_only(
            8,
            8,
            8,
            8,
            false,
            8,
            || 777,
            |_, _| unreachable!(),
            |_, _| unreachable!(),
            |_, _| unreachable!(),
            |_, _| unreachable!(),
        );
        assert_eq!(d_full, 777);

        let d_odd = core_impl::pixel_dist_visible_only(
            8,
            8,
            6,
            5,
            false,
            8,
            || unreachable!(),
            |_, _| unreachable!(),
            |_, _| unreachable!(),
            |_, _| unreachable!(),
            |w, h| (w * h) as u32,
        );
        assert_eq!(d_odd, 30);

        let d_hbd = core_impl::pixel_dist_visible_only(
            8,
            8,
            4,
            8,
            true,
            10,
            || unreachable!(),
            |w, h| ((w * h) as u64) << 4,
            |_, _| unreachable!(),
            |_, _| unreachable!(),
            |_, _| unreachable!(),
        );
        assert_eq!(d_hbd, 32);
    }
}
