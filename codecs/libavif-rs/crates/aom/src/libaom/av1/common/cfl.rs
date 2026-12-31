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

// Ported from upstream/aom/av1/common/cfl.c and cfl.h.

use ::core::slice::{from_raw_parts, from_raw_parts_mut};

use crate::aom_dsp::variance::Plane2D;
use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::av1::common::av1_common_int::{max_block_high, max_block_wide};
use crate::av1::common::av1_rtcd::{
    cfl_get_luma_subsampling_420_hbd, cfl_get_luma_subsampling_420_lbd,
    cfl_get_luma_subsampling_422_hbd, cfl_get_luma_subsampling_422_lbd,
    cfl_get_luma_subsampling_444_hbd, cfl_get_luma_subsampling_444_lbd, cfl_get_predict_hbd_fn,
    cfl_get_predict_lbd_fn, cfl_get_subtract_average_fn,
};
use crate::av1::common::blockd::is_cur_buf_hbd;
use crate::types::*;

#[forbid(unsafe_code)]
mod core {
    use ::core::mem::MaybeUninit;

    use crate::aom_dsp::aom_dsp_common::{clip_pixel, clip_pixel_highbd};
    use crate::av1::common::av1_common_int::get_sqr_tx_size;
    use crate::av1::common::blockd::get_plane_block_size;
    use crate::av1::common::common_data::{
        block_size_high, block_size_wide, tx_size_high, tx_size_high_log2, tx_size_wide,
        tx_size_wide_log2,
    };
    use crate::platform::c_assert;
    use crate::types::*;

    pub(super) const CFL_LINE: usize = CFL_BUF_LINE as usize;

    pub(super) trait CflPixel: Copy {
        fn to_i32(self) -> i32;
        fn clip(v: i32, bd: i32) -> Self;
    }

    impl CflPixel for u8 {
        #[inline]
        fn to_i32(self) -> i32 {
            i32::from(self)
        }

        #[inline]
        fn clip(v: i32, _bd: i32) -> Self {
            clip_pixel(v)
        }
    }

    impl CflPixel for u16 {
        #[inline]
        fn to_i32(self) -> i32 {
            i32::from(self)
        }

        #[inline]
        fn clip(v: i32, bd: i32) -> Self {
            clip_pixel_highbd(v, bd)
        }
    }

    #[inline]
    pub(super) fn get_tx_size(width: i32, height: i32) -> TX_SIZE {
        if width == height {
            return get_sqr_tx_size(width);
        }
        if width < height {
            if width + width == height {
                match width {
                    4 => return TX_4X8 as TX_SIZE,
                    8 => return TX_8X16 as TX_SIZE,
                    16 => return TX_16X32 as TX_SIZE,
                    32 => return TX_32X64 as TX_SIZE,
                    _ => {}
                }
            } else {
                match width {
                    4 => return TX_4X16 as TX_SIZE,
                    8 => return TX_8X32 as TX_SIZE,
                    16 => return TX_16X64 as TX_SIZE,
                    _ => {}
                }
            }
        } else if height + height == width {
            match height {
                4 => return TX_8X4 as TX_SIZE,
                8 => return TX_16X8 as TX_SIZE,
                16 => return TX_32X16 as TX_SIZE,
                32 => return TX_64X32 as TX_SIZE,
                _ => {}
            }
        } else {
            match height {
                4 => return TX_16X4 as TX_SIZE,
                8 => return TX_32X8 as TX_SIZE,
                16 => return TX_64X16 as TX_SIZE,
                _ => {}
            }
        }
        c_assert!(
            false,
            c"0",
            c"upstream/aom/av1/common/av1_common_int.h",
            1745,
            c"get_tx_size"
        );
        TX_4X4 as TX_SIZE
    }

    #[inline]
    pub(super) fn is_cfl_allowed(
        bsize: BLOCK_SIZE,
        lossless: bool,
        ssx: i32,
        ssy: i32,
    ) -> CFL_ALLOWED_TYPE {
        c_assert!(
            (bsize as i32) < BLOCK_SIZES_ALL as i32,
            c"bsize < BLOCK_SIZES_ALL",
            c"upstream/aom/av1/common/cfl.h",
            22,
            c"is_cfl_allowed"
        );
        if lossless {
            let plane_bsize = get_plane_block_size(bsize, ssx, ssy);
            return CFL_ALLOWED_TYPE::from(plane_bsize == BLOCK_4X4);
        }
        CFL_ALLOWED_TYPE::from(
            i32::from(block_size_wide[bsize as usize]) <= 32
                && i32::from(block_size_high[bsize as usize]) <= 32,
        )
    }

    #[inline]
    pub(super) fn get_scaled_luma_q0(alpha_q3: i32, pred_buf_q3: i16) -> i32 {
        let scaled_luma_q6 = alpha_q3 * i32::from(pred_buf_q3);
        if scaled_luma_q6 < 0 {
            -((-scaled_luma_q6 + (1 << 6 >> 1)) >> 6)
        } else {
            (scaled_luma_q6 + (1 << 6 >> 1)) >> 6
        }
    }

    #[inline]
    pub(super) fn clear_dc_pred_cache_flags(cfl: &mut CFL_CTX) {
        cfl.use_dc_pred_cache = false;
        cfl.dc_pred_is_cached[CFL_PRED_U as usize] = false;
        cfl.dc_pred_is_cached[CFL_PRED_V as usize] = false;
    }

    pub(super) fn init(cfl: &mut CFL_CTX, subsampling_x: i32, subsampling_y: i32) {
        c_assert!(
            i32::from(block_size_wide[BLOCK_32X32 as usize]) == 32,
            c"block_size_wide[CFL_MAX_BLOCK_SIZE] == CFL_BUF_LINE",
            c"upstream/aom/av1/common/cfl.c",
            19,
            c"cfl_init"
        );
        c_assert!(
            i32::from(block_size_high[BLOCK_32X32 as usize]) == 32,
            c"block_size_high[CFL_MAX_BLOCK_SIZE] == CFL_BUF_LINE",
            c"upstream/aom/av1/common/cfl.c",
            20,
            c"cfl_init"
        );
        cfl.recon_buf_q3.fill(0);
        cfl.ac_buf_q3.fill(0);
        cfl.subsampling_x = subsampling_x;
        cfl.subsampling_y = subsampling_y;
        cfl.are_parameters_computed = 0;
        cfl.store_y = 0;
        clear_dc_pred_cache_flags(cfl);
    }

    pub(super) fn store_dc_pred_lbd(cache: &mut [i16; 32], input: &[u8]) {
        for (slot, chunk) in cache.iter_mut().zip(input.chunks(2)) {
            match chunk {
                &[b0, b1] => *slot = i16::from_ne_bytes([b0, b1]),
                &[b0] => {
                    let mut bytes = slot.to_ne_bytes();
                    bytes[0] = b0;
                    *slot = i16::from_ne_bytes(bytes);
                }
                _ => {}
            }
        }
    }

    pub(super) fn store_dc_pred_hbd(cache: &mut [i16; 32], input: &[u16]) {
        for (slot, &px) in cache.iter_mut().zip(input) {
            *slot = px as i16;
        }
    }

    pub(super) fn load_dc_pred_lbd_row(cache: &[i16; 32], dst_row: &mut [MaybeUninit<u8>]) {
        for (dst_chunk, &slot) in dst_row.chunks_mut(2).zip(cache) {
            let bytes = slot.to_ne_bytes();
            dst_chunk[0].write(bytes[0]);
            if dst_chunk.len() > 1 {
                dst_chunk[1].write(bytes[1]);
            }
        }
    }

    pub(super) fn load_dc_pred_hbd_row(cache: &[i16; 32], dst_row: &mut [MaybeUninit<u16>]) {
        for (d, &slot) in dst_row.iter_mut().zip(cache) {
            d.write(slot as u16);
        }
    }

    #[inline]
    pub(super) fn pad(cfl: &mut CFL_CTX, width: i32, height: i32) {
        let diff_width = width - cfl.buf_width;
        let diff_height = height - cfl.buf_height;
        if diff_width > 0 {
            let min_height = (height - diff_height) as usize;
            let old_w = cfl.buf_width as usize;
            let new_w = width as usize;
            for j in 0..min_height {
                let row_start = j * CFL_LINE;
                let last_pixel = cfl.recon_buf_q3[row_start + old_w - 1];
                cfl.recon_buf_q3[row_start + old_w..row_start + new_w].fill(last_pixel);
            }
            cfl.buf_width = width;
        }
        if diff_height > 0 {
            let old_h = cfl.buf_height as usize;
            let new_h = height as usize;
            let w = width as usize;
            let src_start = (old_h - 1) * CFL_LINE;
            for j in old_h..new_h {
                let dst_start = j * CFL_LINE;
                cfl.recon_buf_q3
                    .copy_within(src_start..src_start + w, dst_start);
            }
            cfl.buf_height = height;
        }
    }

    #[inline]
    pub(super) fn subtract_average<const W: usize, const H: usize>(
        src: &[u16],
        dst: &mut [MaybeUninit<i16>],
    ) {
        let num_pels = W * H;
        let round_offset = (num_pels >> 1) as i32;
        let num_pel_log2 = num_pels.trailing_zeros();
        let mut sum = round_offset;
        for j in 0..H {
            let row = &src[j * CFL_LINE..j * CFL_LINE + W];
            for &v in row {
                sum += i32::from(v);
            }
        }
        let avg = sum >> num_pel_log2;
        for j in 0..H {
            let src_row = &src[j * CFL_LINE..j * CFL_LINE + W];
            let dst_row = &mut dst[j * CFL_LINE..j * CFL_LINE + W];
            for (d, &s) in dst_row.iter_mut().zip(src_row) {
                d.write((i32::from(s) - avg) as i16);
            }
        }
    }

    #[inline]
    pub(super) fn idx_to_alpha(alpha_idx: u8, joint_sign: i8, pred_type: CFL_PRED_TYPE) -> i32 {
        let alpha_sign = if pred_type == CFL_PRED_U as CFL_PRED_TYPE {
            (i32::from(joint_sign) + 1) * 11 >> 5
        } else {
            i32::from(joint_sign) + 1 - CFL_SIGNS as i32 * ((i32::from(joint_sign) + 1) * 11 >> 5)
        };
        if alpha_sign == CFL_SIGN_ZERO as i32 {
            return 0;
        }
        let abs_alpha_q3 = if pred_type == CFL_PRED_U as CFL_PRED_TYPE {
            i32::from(alpha_idx) >> CFL_ALPHABET_SIZE_LOG2
        } else {
            i32::from(alpha_idx) & (CFL_ALPHABET_SIZE - 1)
        };
        if alpha_sign == CFL_SIGN_POS as i32 {
            abs_alpha_q3 + 1
        } else {
            -abs_alpha_q3 - 1
        }
    }

    #[inline]
    pub(super) fn predict_row<T: CflPixel>(
        ac_row: &[i16],
        dst_row: &mut [T],
        alpha_q3: i32,
        bd: i32,
    ) {
        for (d, &ac) in dst_row.iter_mut().zip(ac_row) {
            *d = T::clip(get_scaled_luma_q0(alpha_q3, ac) + d.to_i32(), bd);
        }
    }

    #[inline]
    pub(super) fn subsample_420_row<T: CflPixel>(
        top: &[T],
        bot: &[T],
        out: &mut [MaybeUninit<u16>],
    ) {
        for ((d, t), b) in out
            .iter_mut()
            .zip(top.chunks_exact(2))
            .zip(bot.chunks_exact(2))
        {
            let sum = t[0].to_i32() + t[1].to_i32() + b[0].to_i32() + b[1].to_i32();
            d.write((sum << 1) as u16);
        }
    }

    #[inline]
    pub(super) fn subsample_422_row<T: CflPixel>(row: &[T], out: &mut [MaybeUninit<u16>]) {
        for (d, pair) in out.iter_mut().zip(row.chunks_exact(2)) {
            let sum = pair[0].to_i32() + pair[1].to_i32();
            d.write((sum << 2) as u16);
        }
    }

    #[inline]
    pub(super) fn subsample_444_row<T: CflPixel>(row: &[T], out: &mut [MaybeUninit<u16>]) {
        for (d, &px) in out.iter_mut().zip(row) {
            d.write((px.to_i32() << 3) as u16);
        }
    }

    #[inline]
    pub(super) fn subsample_420<T: CflPixel, const W: usize, const H: usize>(
        src: crate::aom_dsp::variance::Plane2D<'_, T>,
        out: &mut [MaybeUninit<u16>],
    ) {
        for r in 0..(H / 2) {
            subsample_420_row(
                src.row(2 * r),
                src.row(2 * r + 1),
                &mut out[r * CFL_LINE..r * CFL_LINE + W / 2],
            );
        }
    }

    #[inline]
    pub(super) fn subsample_422<T: CflPixel, const W: usize, const H: usize>(
        src: crate::aom_dsp::variance::Plane2D<'_, T>,
        out: &mut [MaybeUninit<u16>],
    ) {
        c_assert!(
            (H as i32 - 1) * 32 + W as i32 <= 32 * 32,
            c"(height - 1) * CFL_BUF_LINE + width <= CFL_BUF_SQUARE",
            c"upstream/aom/av1/common/cfl.c",
            230,
            c"cfl_luma_subsampling_422_c"
        );
        for r in 0..H {
            subsample_422_row(src.row(r), &mut out[r * CFL_LINE..r * CFL_LINE + W / 2]);
        }
    }

    #[inline]
    pub(super) fn subsample_444<T: CflPixel, const W: usize, const H: usize>(
        src: crate::aom_dsp::variance::Plane2D<'_, T>,
        out: &mut [MaybeUninit<u16>],
    ) {
        c_assert!(
            (H as i32 - 1) * 32 + W as i32 <= 32 * 32,
            c"(height - 1) * CFL_BUF_LINE + width <= CFL_BUF_SQUARE",
            c"upstream/aom/av1/common/cfl.c",
            244,
            c"cfl_luma_subsampling_444_c"
        );
        for r in 0..H {
            subsample_444_row(src.row(r), &mut out[r * CFL_LINE..r * CFL_LINE + W]);
        }
    }

    #[inline]
    pub(super) fn validate_store_dc_pred(pred_plane: CFL_PRED_TYPE, width: i32) {
        c_assert!(
            (pred_plane as i32) < CFL_PRED_PLANES as i32,
            c"pred_plane < CFL_PRED_PLANES",
            c"upstream/aom/av1/common/cfl.c",
            35,
            c"cfl_store_dc_pred"
        );
        c_assert!(
            width <= 32,
            c"width <= CFL_BUF_LINE",
            c"upstream/aom/av1/common/cfl.c",
            36,
            c"cfl_store_dc_pred"
        );
    }

    #[inline]
    pub(super) fn validate_load_dc_pred(
        pred_plane: CFL_PRED_TYPE,
        tx_size: TX_SIZE,
    ) -> (usize, usize) {
        let (w, h) = (
            tx_size_wide[tx_size as usize],
            tx_size_high[tx_size as usize],
        );
        c_assert!(
            (pred_plane as i32) < CFL_PRED_PLANES as i32,
            c"pred_plane < CFL_PRED_PLANES",
            c"upstream/aom/av1/common/cfl.c",
            67,
            c"cfl_load_dc_pred"
        );
        c_assert!(
            w <= 32,
            c"width <= CFL_BUF_LINE",
            c"upstream/aom/av1/common/cfl.c",
            68,
            c"cfl_load_dc_pred"
        );
        c_assert!(
            h <= 32,
            c"height <= CFL_BUF_LINE",
            c"upstream/aom/av1/common/cfl.c",
            69,
            c"cfl_load_dc_pred"
        );
        (w as usize, h as usize)
    }

    #[inline]
    pub(super) fn validate_predict_block(
        allowed: CFL_ALLOWED_TYPE,
        tx_size: TX_SIZE,
    ) -> (i32, i32) {
        c_assert!(
            allowed != 0,
            c"is_cfl_allowed(xd)",
            c"upstream/aom/av1/common/cfl.c",
            192,
            c"av1_cfl_predict_block"
        );
        let (w, h) = (
            tx_size_wide[tx_size as usize],
            tx_size_high[tx_size as usize],
        );
        c_assert!(
            (h - 1) * 32 + w <= 32 * 32,
            c"(tx_size_high[tx_size] - 1) * CFL_BUF_LINE + tx_size_wide[tx_size] <= CFL_BUF_SQUARE",
            c"upstream/aom/av1/common/cfl.c",
            199,
            c"av1_cfl_predict_block"
        );
        (w, h)
    }

    #[inline]
    pub(super) fn prepare_store_tx(
        cfl: &CFL_CTX,
        mi_row: i32,
        mi_col: i32,
        stride: i32,
        mut row: i32,
        mut col: i32,
        tx_size: TX_SIZE,
        bsize: BLOCK_SIZE,
    ) -> (isize, i32, i32) {
        let offset = (row as isize * stride as isize + col as isize) << MI_SIZE_LOG2;
        if i32::from(block_size_high[bsize as usize]) == 4
            || i32::from(block_size_wide[bsize as usize]) == 4
        {
            c_assert!(
                !(col & 1 != 0 && tx_size_wide[tx_size as usize] != 4),
                c"!((col & 1) && tx_size_wide[tx_size] != 4)",
                c"upstream/aom/av1/common/cfl.c",
                398,
                c"cfl_store_tx"
            );
            c_assert!(
                !(row & 1 != 0 && tx_size_high[tx_size as usize] != 4),
                c"!((row & 1) && tx_size_high[tx_size] != 4)",
                c"upstream/aom/av1/common/cfl.c",
                399,
                c"cfl_store_tx"
            );
            sub8x8_adjust_offset(cfl, mi_row, mi_col, &mut row, &mut col);
        }
        (offset, row, col)
    }

    #[inline]
    pub(super) fn prepare_store_block(
        cfl: &CFL_CTX,
        mi_row: i32,
        mi_col: i32,
        bsize: BLOCK_SIZE,
    ) -> (i32, i32) {
        let (mut row, mut col) = (0, 0);
        if i32::from(block_size_high[bsize as usize]) == 4
            || i32::from(block_size_wide[bsize as usize]) == 4
        {
            sub8x8_adjust_offset(cfl, mi_row, mi_col, &mut row, &mut col);
        }
        (row, col)
    }

    #[inline]
    pub(super) fn store_required_fields(
        monochrome: bool,
        is_chroma_ref: bool,
        use_intrabc: u8,
        ref_frame0: MV_REFERENCE_FRAME,
        uv_mode: UV_PREDICTION_MODE,
    ) -> CFL_ALLOWED_TYPE {
        if monochrome {
            return CFL_DISALLOWED as CFL_ALLOWED_TYPE;
        }
        if !is_chroma_ref {
            return CFL_ALLOWED as CFL_ALLOWED_TYPE;
        }
        let is_inter = use_intrabc != 0 || i32::from(ref_frame0) > INTRA_FRAME;
        CFL_ALLOWED_TYPE::from(!is_inter && u32::from(uv_mode) == UV_CFL_PRED)
    }

    #[inline]
    pub(super) fn store_prepare(cfl: &mut CFL_CTX, row: i32, col: i32, tx_size: TX_SIZE) -> usize {
        let width = tx_size_wide[tx_size as usize];
        let height = tx_size_high[tx_size as usize];
        let sub_x = cfl.subsampling_x;
        let sub_y = cfl.subsampling_y;
        let store_row = row << (MI_SIZE_LOG2 - sub_y);
        let store_col = col << (MI_SIZE_LOG2 - sub_x);
        let store_height = height >> sub_y;
        let store_width = width >> sub_x;
        cfl.are_parameters_computed = 0;
        if col == 0 && row == 0 {
            cfl.buf_width = store_width;
            cfl.buf_height = store_height;
        } else {
            cfl.buf_width = cfl.buf_width.max(store_col + store_width);
            cfl.buf_height = cfl.buf_height.max(store_row + store_height);
        }
        c_assert!(
            store_row + store_height <= 32,
            c"store_row + store_height <= CFL_BUF_LINE",
            c"upstream/aom/av1/common/cfl.c",
            352,
            c"cfl_store"
        );
        c_assert!(
            store_col + store_width <= 32,
            c"store_col + store_width <= CFL_BUF_LINE",
            c"upstream/aom/av1/common/cfl.c",
            353,
            c"cfl_store"
        );
        (store_row as usize) * CFL_LINE + (store_col as usize)
    }

    #[inline]
    pub(super) fn sub8x8_adjust_offset(
        cfl: &CFL_CTX,
        mi_row: i32,
        mi_col: i32,
        row: &mut i32,
        col: &mut i32,
    ) {
        if mi_row & 0x1 != 0 && cfl.subsampling_y != 0 {
            c_assert!(
                *row == 0,
                c"*row_out == 0",
                c"upstream/aom/av1/common/cfl.c",
                379,
                c"sub8x8_adjust_offset"
            );
            *row += 1;
        }
        if mi_col & 0x1 != 0 && cfl.subsampling_x != 0 {
            c_assert!(
                *col == 0,
                c"*col_out == 0",
                c"upstream/aom/av1/common/cfl.c",
                385,
                c"sub8x8_adjust_offset"
            );
            *col += 1;
        }
    }

    #[inline]
    pub(super) fn round_up_tx_dim(max_blocks_mi: i32, tx_log2: i32) -> i32 {
        let max_px = max_blocks_mi << MI_SIZE_LOG2;
        let mask = (1 << tx_log2) - 1;
        (max_px + mask) & !mask
    }

    #[inline]
    pub(super) fn max_intra_block_tx_size(
        max_w_mi: i32,
        max_h_mi: i32,
        tx_size: TX_SIZE,
    ) -> TX_SIZE {
        let width = round_up_tx_dim(max_w_mi, tx_size_wide_log2[tx_size as usize]);
        let height = round_up_tx_dim(max_h_mi, tx_size_high_log2[tx_size as usize]);
        get_tx_size(width, height)
    }

    #[inline]
    pub(super) fn get_pred_type(plane: i32) -> CFL_PRED_TYPE {
        c_assert!(
            plane > 0,
            c"plane > 0",
            c"upstream/aom/av1/common/cfl.h",
            65,
            c"get_cfl_pred_type"
        );
        (plane - 1) as CFL_PRED_TYPE
    }

    #[inline]
    pub(super) fn run_predict_block(
        cfl: &mut CFL_CTX,
        allowed: CFL_ALLOWED_TYPE,
        tx_size: TX_SIZE,
        alpha_idx: u8,
        alpha_signs: i8,
        plane: i32,
        mut sub_avg: impl FnMut(&[u16; 1024], &mut [i16; 1024]),
        mut predict: impl FnMut(&[i16; 1024], i32),
    ) {
        let (w, h) = validate_predict_block(allowed, tx_size);
        if cfl.are_parameters_computed == 0 {
            pad(cfl, w, h);
            sub_avg(&cfl.recon_buf_q3, &mut cfl.ac_buf_q3);
            cfl.are_parameters_computed = 1;
        }
        let alpha = idx_to_alpha(alpha_idx, alpha_signs, (plane - 1) as CFL_PRED_TYPE);
        predict(&cfl.ac_buf_q3, alpha);
    }

    #[inline]
    pub(super) fn subsampling_mode(sx: i32, sy: i32) -> usize {
        match (sx, sy) {
            (1, 1) => 0,
            (1, _) => 1,
            _ => 2,
        }
    }
}

// SAFETY: caller guarantees `src` is aligned for `u16` and initialized for `(H - 1) * 32 + W`
// elements, `dst` is aligned for `i16` and writable for `(H - 1) * 32 + W`, disjoint from `src`.
unsafe extern "C-unwind" fn cfl_subtract_average_c<const W: usize, const H: usize>(
    s: *const u16,
    d: *mut i16,
) {
    let n = (H - 1) * core::CFL_LINE + W;
    core::subtract_average::<W, H>(from_raw_parts(s, n), from_raw_parts_mut(d.cast(), n));
}

// SAFETY: caller guarantees `p` covers `(H - 1) * 32 + W` `i16`s, `d` has `H`
// initialized writable rows of `W` `u8` at `ds`, disjoint from `p`.
unsafe extern "C-unwind" fn cfl_predict_lbd_c<const W: usize, const H: usize>(
    p: *const i16,
    d: *mut u8,
    ds: i32,
    a: i32,
) {
    for j in 0..H {
        core::predict_row(
            from_raw_parts(p.add(j * 32), W),
            from_raw_parts_mut(d.offset(j as isize * ds as isize), W),
            a,
            8,
        );
    }
}

// SAFETY: caller guarantees `p` covers `(H - 1) * 32 + W` `i16`s, `d` has `H`
// initialized writable rows of `W` `u16` at `ds`, disjoint from `p`.
unsafe extern "C-unwind" fn cfl_predict_hbd_c<const W: usize, const H: usize>(
    p: *const i16,
    d: *mut u16,
    ds: i32,
    a: i32,
    bd: i32,
) {
    for j in 0..H {
        core::predict_row(
            from_raw_parts(p.add(j * 32), W),
            from_raw_parts_mut(d.offset(j as isize * ds as isize), W),
            a,
            bd,
        );
    }
}

// SAFETY: caller guarantees `s` has `H` readable rows of `W` `T` at `ss`, `o`
// has `H / 2` writable rows of `W / 2` `u16` at stride 32, disjoint from `s`.
unsafe extern "C-unwind" fn cfl_subsample_420_c<
    T: core::CflPixel,
    const W: usize,
    const H: usize,
>(
    s: *const T,
    ss: i32,
    o: *mut u16,
) {
    let n = (H / 2 - 1) * 32 + W / 2;
    core::subsample_420::<T, W, H>(
        Plane2D::from_raw(s, ss as isize, W, H),
        from_raw_parts_mut(o.cast(), n),
    );
}

// SAFETY: caller guarantees `s` has `H` readable rows of `W` `T` at `ss`, `o`
// has `H` writable rows of `W / 2` `u16` at stride 32, disjoint from `s`.
unsafe extern "C-unwind" fn cfl_subsample_422_c<
    T: core::CflPixel,
    const W: usize,
    const H: usize,
>(
    s: *const T,
    ss: i32,
    o: *mut u16,
) {
    let n = (H - 1) * 32 + W / 2;
    core::subsample_422::<T, W, H>(
        Plane2D::from_raw(s, ss as isize, W, H),
        from_raw_parts_mut(o.cast(), n),
    );
}

// SAFETY: caller guarantees `s` has `H` readable rows of `W` `T` at `ss`, `o`
// has `H` writable rows of `W` `u16` at stride 32, disjoint from `s`.
unsafe extern "C-unwind" fn cfl_subsample_444_c<
    T: core::CflPixel,
    const W: usize,
    const H: usize,
>(
    s: *const T,
    ss: i32,
    o: *mut u16,
) {
    let n = (H - 1) * 32 + W;
    core::subsample_444::<T, W, H>(
        Plane2D::from_raw(s, ss as isize, W, H),
        from_raw_parts_mut(o.cast(), n),
    );
}

pub extern "C-unwind" fn cfl_get_subtract_average_fn_c(
    tx_size: TX_SIZE,
) -> cfl_subtract_average_fn {
    static SUB_AVG: [cfl_subtract_average_fn; 19] = [
        Some(cfl_subtract_average_c::<4, 4>),
        Some(cfl_subtract_average_c::<8, 8>),
        Some(cfl_subtract_average_c::<16, 16>),
        Some(cfl_subtract_average_c::<32, 32>),
        None,
        Some(cfl_subtract_average_c::<4, 8>),
        Some(cfl_subtract_average_c::<8, 4>),
        Some(cfl_subtract_average_c::<8, 16>),
        Some(cfl_subtract_average_c::<16, 8>),
        Some(cfl_subtract_average_c::<16, 32>),
        Some(cfl_subtract_average_c::<32, 16>),
        None,
        None,
        Some(cfl_subtract_average_c::<4, 16>),
        Some(cfl_subtract_average_c::<16, 4>),
        Some(cfl_subtract_average_c::<8, 32>),
        Some(cfl_subtract_average_c::<32, 8>),
        None,
        None,
    ];
    SUB_AVG[(tx_size as i32 % TX_SIZES_ALL as i32) as usize]
}

pub extern "C-unwind" fn cfl_get_predict_lbd_fn_c(tx_size: TX_SIZE) -> cfl_predict_lbd_fn {
    static PRED: [cfl_predict_lbd_fn; 19] = [
        Some(cfl_predict_lbd_c::<4, 4>),
        Some(cfl_predict_lbd_c::<8, 8>),
        Some(cfl_predict_lbd_c::<16, 16>),
        Some(cfl_predict_lbd_c::<32, 32>),
        None,
        Some(cfl_predict_lbd_c::<4, 8>),
        Some(cfl_predict_lbd_c::<8, 4>),
        Some(cfl_predict_lbd_c::<8, 16>),
        Some(cfl_predict_lbd_c::<16, 8>),
        Some(cfl_predict_lbd_c::<16, 32>),
        Some(cfl_predict_lbd_c::<32, 16>),
        None,
        None,
        Some(cfl_predict_lbd_c::<4, 16>),
        Some(cfl_predict_lbd_c::<16, 4>),
        Some(cfl_predict_lbd_c::<8, 32>),
        Some(cfl_predict_lbd_c::<32, 8>),
        None,
        None,
    ];
    PRED[(tx_size as i32 % TX_SIZES_ALL as i32) as usize]
}

pub extern "C-unwind" fn cfl_get_predict_hbd_fn_c(tx_size: TX_SIZE) -> cfl_predict_hbd_fn {
    static PRED: [cfl_predict_hbd_fn; 19] = [
        Some(cfl_predict_hbd_c::<4, 4>),
        Some(cfl_predict_hbd_c::<8, 8>),
        Some(cfl_predict_hbd_c::<16, 16>),
        Some(cfl_predict_hbd_c::<32, 32>),
        None,
        Some(cfl_predict_hbd_c::<4, 8>),
        Some(cfl_predict_hbd_c::<8, 4>),
        Some(cfl_predict_hbd_c::<8, 16>),
        Some(cfl_predict_hbd_c::<16, 8>),
        Some(cfl_predict_hbd_c::<16, 32>),
        Some(cfl_predict_hbd_c::<32, 16>),
        None,
        None,
        Some(cfl_predict_hbd_c::<4, 16>),
        Some(cfl_predict_hbd_c::<16, 4>),
        Some(cfl_predict_hbd_c::<8, 32>),
        Some(cfl_predict_hbd_c::<32, 8>),
        None,
        None,
    ];
    PRED[(tx_size as i32 % TX_SIZES_ALL as i32) as usize]
}

pub extern "C-unwind" fn cfl_get_luma_subsampling_420_lbd_c(
    tx_size: TX_SIZE,
) -> cfl_subsample_lbd_fn {
    static SUBFN_420: [cfl_subsample_lbd_fn; 19] = [
        Some(cfl_subsample_420_c::<u8, 4, 4>),
        Some(cfl_subsample_420_c::<u8, 8, 8>),
        Some(cfl_subsample_420_c::<u8, 16, 16>),
        Some(cfl_subsample_420_c::<u8, 32, 32>),
        None,
        Some(cfl_subsample_420_c::<u8, 4, 8>),
        Some(cfl_subsample_420_c::<u8, 8, 4>),
        Some(cfl_subsample_420_c::<u8, 8, 16>),
        Some(cfl_subsample_420_c::<u8, 16, 8>),
        Some(cfl_subsample_420_c::<u8, 16, 32>),
        Some(cfl_subsample_420_c::<u8, 32, 16>),
        None,
        None,
        Some(cfl_subsample_420_c::<u8, 4, 16>),
        Some(cfl_subsample_420_c::<u8, 16, 4>),
        Some(cfl_subsample_420_c::<u8, 8, 32>),
        Some(cfl_subsample_420_c::<u8, 32, 8>),
        None,
        None,
    ];
    SUBFN_420[tx_size as usize]
}

pub extern "C-unwind" fn cfl_get_luma_subsampling_422_lbd_c(
    tx_size: TX_SIZE,
) -> cfl_subsample_lbd_fn {
    static SUBFN_422: [cfl_subsample_lbd_fn; 19] = [
        Some(cfl_subsample_422_c::<u8, 4, 4>),
        Some(cfl_subsample_422_c::<u8, 8, 8>),
        Some(cfl_subsample_422_c::<u8, 16, 16>),
        Some(cfl_subsample_422_c::<u8, 32, 32>),
        None,
        Some(cfl_subsample_422_c::<u8, 4, 8>),
        Some(cfl_subsample_422_c::<u8, 8, 4>),
        Some(cfl_subsample_422_c::<u8, 8, 16>),
        Some(cfl_subsample_422_c::<u8, 16, 8>),
        Some(cfl_subsample_422_c::<u8, 16, 32>),
        Some(cfl_subsample_422_c::<u8, 32, 16>),
        None,
        None,
        Some(cfl_subsample_422_c::<u8, 4, 16>),
        Some(cfl_subsample_422_c::<u8, 16, 4>),
        Some(cfl_subsample_422_c::<u8, 8, 32>),
        Some(cfl_subsample_422_c::<u8, 32, 8>),
        None,
        None,
    ];
    SUBFN_422[tx_size as usize]
}

pub extern "C-unwind" fn cfl_get_luma_subsampling_444_lbd_c(
    tx_size: TX_SIZE,
) -> cfl_subsample_lbd_fn {
    static SUBFN_444: [cfl_subsample_lbd_fn; 19] = [
        Some(cfl_subsample_444_c::<u8, 4, 4>),
        Some(cfl_subsample_444_c::<u8, 8, 8>),
        Some(cfl_subsample_444_c::<u8, 16, 16>),
        Some(cfl_subsample_444_c::<u8, 32, 32>),
        None,
        Some(cfl_subsample_444_c::<u8, 4, 8>),
        Some(cfl_subsample_444_c::<u8, 8, 4>),
        Some(cfl_subsample_444_c::<u8, 8, 16>),
        Some(cfl_subsample_444_c::<u8, 16, 8>),
        Some(cfl_subsample_444_c::<u8, 16, 32>),
        Some(cfl_subsample_444_c::<u8, 32, 16>),
        None,
        None,
        Some(cfl_subsample_444_c::<u8, 4, 16>),
        Some(cfl_subsample_444_c::<u8, 16, 4>),
        Some(cfl_subsample_444_c::<u8, 8, 32>),
        Some(cfl_subsample_444_c::<u8, 32, 8>),
        None,
        None,
    ];
    SUBFN_444[tx_size as usize]
}

pub extern "C-unwind" fn cfl_get_luma_subsampling_420_hbd_c(
    tx_size: TX_SIZE,
) -> cfl_subsample_hbd_fn {
    static SUBFN_420: [cfl_subsample_hbd_fn; 19] = [
        Some(cfl_subsample_420_c::<u16, 4, 4>),
        Some(cfl_subsample_420_c::<u16, 8, 8>),
        Some(cfl_subsample_420_c::<u16, 16, 16>),
        Some(cfl_subsample_420_c::<u16, 32, 32>),
        None,
        Some(cfl_subsample_420_c::<u16, 4, 8>),
        Some(cfl_subsample_420_c::<u16, 8, 4>),
        Some(cfl_subsample_420_c::<u16, 8, 16>),
        Some(cfl_subsample_420_c::<u16, 16, 8>),
        Some(cfl_subsample_420_c::<u16, 16, 32>),
        Some(cfl_subsample_420_c::<u16, 32, 16>),
        None,
        None,
        Some(cfl_subsample_420_c::<u16, 4, 16>),
        Some(cfl_subsample_420_c::<u16, 16, 4>),
        Some(cfl_subsample_420_c::<u16, 8, 32>),
        Some(cfl_subsample_420_c::<u16, 32, 8>),
        None,
        None,
    ];
    SUBFN_420[tx_size as usize]
}

pub extern "C-unwind" fn cfl_get_luma_subsampling_422_hbd_c(
    tx_size: TX_SIZE,
) -> cfl_subsample_hbd_fn {
    static SUBFN_422: [cfl_subsample_hbd_fn; 19] = [
        Some(cfl_subsample_422_c::<u16, 4, 4>),
        Some(cfl_subsample_422_c::<u16, 8, 8>),
        Some(cfl_subsample_422_c::<u16, 16, 16>),
        Some(cfl_subsample_422_c::<u16, 32, 32>),
        None,
        Some(cfl_subsample_422_c::<u16, 4, 8>),
        Some(cfl_subsample_422_c::<u16, 8, 4>),
        Some(cfl_subsample_422_c::<u16, 8, 16>),
        Some(cfl_subsample_422_c::<u16, 16, 8>),
        Some(cfl_subsample_422_c::<u16, 16, 32>),
        Some(cfl_subsample_422_c::<u16, 32, 16>),
        None,
        None,
        Some(cfl_subsample_422_c::<u16, 4, 16>),
        Some(cfl_subsample_422_c::<u16, 16, 4>),
        Some(cfl_subsample_422_c::<u16, 8, 32>),
        Some(cfl_subsample_422_c::<u16, 32, 8>),
        None,
        None,
    ];
    SUBFN_422[tx_size as usize]
}

pub extern "C-unwind" fn cfl_get_luma_subsampling_444_hbd_c(
    tx_size: TX_SIZE,
) -> cfl_subsample_hbd_fn {
    static SUBFN_444: [cfl_subsample_hbd_fn; 19] = [
        Some(cfl_subsample_444_c::<u16, 4, 4>),
        Some(cfl_subsample_444_c::<u16, 8, 8>),
        Some(cfl_subsample_444_c::<u16, 16, 16>),
        Some(cfl_subsample_444_c::<u16, 32, 32>),
        None,
        Some(cfl_subsample_444_c::<u16, 4, 8>),
        Some(cfl_subsample_444_c::<u16, 8, 4>),
        Some(cfl_subsample_444_c::<u16, 8, 16>),
        Some(cfl_subsample_444_c::<u16, 16, 8>),
        Some(cfl_subsample_444_c::<u16, 16, 32>),
        Some(cfl_subsample_444_c::<u16, 32, 16>),
        None,
        None,
        Some(cfl_subsample_444_c::<u16, 4, 16>),
        Some(cfl_subsample_444_c::<u16, 16, 4>),
        Some(cfl_subsample_444_c::<u16, 8, 32>),
        Some(cfl_subsample_444_c::<u16, 32, 8>),
        None,
        None,
    ];
    SUBFN_444[tx_size as usize]
}

// SAFETY: caller guarantees `xd` and `*xd.mi` point to valid initialized structs.
// Uses per-field raw reads so concurrent readers never form whole-struct borrows.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_cfl_allowed(xd: *const MACROBLOCKD) -> CFL_ALLOWED_TYPE {
    let (m, pu) = (*(*xd).mi, &raw const (*xd).plane[AOM_PLANE_U as usize]);
    let ll = (*xd).lossless[(*m).segment_id() as usize] != 0;
    core::is_cfl_allowed((*m).bsize, ll, (*pu).subsampling_x, (*pu).subsampling_y)
}

// SAFETY: caller guarantees `cfl` points to a valid, exclusively accessible `CFL_CTX`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn clear_cfl_dc_pred_cache_flags(cfl: *mut CFL_CTX) {
    core::clear_dc_pred_cache_flags(&mut *cfl);
}

// SAFETY: caller guarantees `cfl` is valid and exclusively accessible, and `seq` is valid.
pub unsafe extern "C-unwind" fn cfl_init(cfl: *mut CFL_CTX, seq: *const SequenceHeader) {
    core::init(&mut *cfl, (*seq).subsampling_x, (*seq).subsampling_y);
}

// SAFETY: caller guarantees `xd` is valid and exclusively accessible for `cfl`,
// `pp < 2`, `0 <= w <= 32`, and `inp` covers `w` readable `u8` (or shortptr `u16` when HBD).
pub unsafe extern "C-unwind" fn cfl_store_dc_pred(
    xd: *mut MACROBLOCKD,
    inp: *const u8,
    pp: CFL_PRED_TYPE,
    w: i32,
) {
    core::validate_store_dc_pred(pp, w);
    let c = &mut *(&raw mut (*xd).cfl.dc_pred_cache[pp as usize]);
    if is_cur_buf_hbd(xd) != 0 {
        core::store_dc_pred_hbd(c, from_raw_parts(CONVERT_TO_SHORTPTR(inp), w as usize));
    } else {
        core::store_dc_pred_lbd(c, from_raw_parts(inp, w as usize));
    }
}

// SAFETY: caller guarantees `xd` is valid, `pp < 2`, `ts` dims `<= 32`, and
// `dst` covers `h` writable rows of `w` elements at `ds` (shortptr `u16` when HBD).
pub unsafe extern "C-unwind" fn cfl_load_dc_pred(
    xd: *mut MACROBLOCKD,
    dst: *mut u8,
    ds: i32,
    ts: TX_SIZE,
    pp: CFL_PRED_TYPE,
) {
    let ((w, h), st, hbd) = (
        core::validate_load_dc_pred(pp, ts),
        ds as isize,
        is_cur_buf_hbd(xd) != 0,
    );
    let c = &*(&raw const (*xd).cfl.dc_pred_cache[pp as usize]);
    for j in 0..h as isize {
        if hbd {
            core::load_dc_pred_hbd_row(
                c,
                from_raw_parts_mut(CONVERT_TO_SHORTPTR(dst).offset(j * st).cast(), w),
            );
        } else {
            core::load_dc_pred_lbd_row(c, from_raw_parts_mut(dst.offset(j * st).cast(), w));
        }
    }
}

// SAFETY: caller guarantees `xd` and `*xd.mi` are valid, CfL is allowed, `dst`
// holds initialized DC predictions for `ts` at `ds`, and CfL RTCD is initialized.
pub unsafe extern "C-unwind" fn av1_cfl_predict_block(
    xd: *mut MACROBLOCKD,
    dst: *mut u8,
    ds: i32,
    ts: TX_SIZE,
    pl: i32,
) {
    let (al, hbd, bd, m) = (
        is_cfl_allowed(xd),
        is_cur_buf_hbd(xd) != 0,
        (*xd).bd,
        *(*xd).mi,
    );
    core::run_predict_block(
        &mut *(&raw mut (*xd).cfl),
        al,
        ts,
        (*m).cfl_alpha_idx,
        (*m).cfl_alpha_signs,
        pl,
        |rec, ac| {
            cfl_get_subtract_average_fn.expect("non-null")(ts).expect("non-null")(
                rec.as_ptr(),
                ac.as_mut_ptr(),
            )
        },
        |ac, a| {
            if hbd {
                cfl_get_predict_hbd_fn.expect("non-null")(ts).expect("non-null")(
                    ac.as_ptr(),
                    CONVERT_TO_SHORTPTR(dst),
                    ds,
                    a,
                    bd,
                );
            } else {
                cfl_get_predict_lbd_fn.expect("non-null")(ts).expect("non-null")(
                    ac.as_ptr(),
                    dst,
                    ds,
                    a,
                );
            }
        },
    );
}

// SAFETY: caller guarantees `cfl` is valid and exclusively accessible, `inp`
// covers `ts` initialized luma pixels at `is_` (shortptr when `hbd`), and RTCD is init.
unsafe fn cfl_store(
    cfl: &mut CFL_CTX,
    inp: *const u8,
    is_: i32,
    r: i32,
    c: i32,
    ts: TX_SIZE,
    hbd: bool,
) {
    let m = core::subsampling_mode(cfl.subsampling_x, cfl.subsampling_y);
    let out = cfl
        .recon_buf_q3
        .as_mut_ptr()
        .add(core::store_prepare(cfl, r, c, ts));
    if hbd {
        let f = [
            *cfl_get_luma_subsampling_420_hbd,
            *cfl_get_luma_subsampling_422_hbd,
            *cfl_get_luma_subsampling_444_hbd,
        ][m];
        f.expect("non-null")(ts).expect("non-null")(CONVERT_TO_SHORTPTR(inp), is_, out);
    } else {
        let f = [
            *cfl_get_luma_subsampling_420_lbd,
            *cfl_get_luma_subsampling_422_lbd,
            *cfl_get_luma_subsampling_444_lbd,
        ][m];
        f.expect("non-null")(ts).expect("non-null")(inp, is_, out);
    }
}

// SAFETY: caller guarantees `xd` is valid, `xd.plane[0].dst.buf` has initialized
// luma pixels covering `(r, c)` for `ts`, and CfL RTCD is initialized.
pub unsafe extern "C-unwind" fn cfl_store_tx(
    xd: *mut MACROBLOCKD,
    r: i32,
    c: i32,
    ts: TX_SIZE,
    bs: BLOCK_SIZE,
) {
    let (hbd, py, cfl) = (
        is_cur_buf_hbd(xd) != 0,
        &raw const (*xd).plane[0],
        &mut *(&raw mut (*xd).cfl),
    );
    let (off, r, c) = core::prepare_store_tx(
        cfl,
        (*xd).mi_row,
        (*xd).mi_col,
        (*py).dst.stride,
        r,
        c,
        ts,
        bs,
    );
    cfl_store(
        cfl,
        (*py).dst.buf.wrapping_offset(off),
        (*py).dst.stride,
        r,
        c,
        ts,
        hbd,
    );
}

// SAFETY: caller guarantees `xd` is valid, `xd.plane[0].dst.buf` has initialized
// luma pixels for the block, and CfL RTCD is initialized.
pub unsafe extern "C-unwind" fn cfl_store_block(xd: *mut MACROBLOCKD, bs: BLOCK_SIZE, ts: TX_SIZE) {
    let (hbd, py, cfl) = (
        is_cur_buf_hbd(xd) != 0,
        &raw const (*xd).plane[0],
        &mut *(&raw mut (*xd).cfl),
    );
    let ts =
        core::max_intra_block_tx_size(max_block_wide(xd, bs, 0), max_block_high(xd, bs, 0), ts);
    let (r, c) = core::prepare_store_block(cfl, (*xd).mi_row, (*xd).mi_col, bs);
    cfl_store(cfl, (*py).dst.buf, (*py).dst.stride, r, c, ts, hbd);
}

#[inline]
pub(crate) extern "C-unwind" fn get_cfl_pred_type(plane: i32) -> CFL_PRED_TYPE {
    core::get_pred_type(plane)
}

// SAFETY: caller guarantees `cm`, `cm.seq_params`, `xd`, and `*xd.mi` are valid.
#[inline]
pub(crate) unsafe extern "C-unwind" fn store_cfl_required(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
) -> CFL_ALLOWED_TYPE {
    let m = *(*xd).mi;
    core::store_required_fields(
        (*(*cm).seq_params).monochrome != 0,
        (*xd).is_chroma_ref,
        (*m).use_intrabc(),
        (*m).ref_frame[0],
        (*m).uv_mode,
    )
}

#[cfg(test)]
mod tests {
    use ::core::mem::MaybeUninit;

    use super::*;

    #[test]
    fn cfl_subsampling_420_422_444_lbd_and_hbd() {
        // 4x4 LBD luma input with stride 8
        let mut luma8 = [0u8; 4 * 8];
        for r in 0..4 {
            for c in 0..4 {
                luma8[r * 8 + c] = (r * 10 + c * 3 + 5) as u8;
            }
        }
        // 420: 2x2 averages * 8 == sum of 2x2 block * 2
        let mut out420 = [MaybeUninit::<u16>::uninit(); 32 * 2];
        unsafe {
            cfl_subsample_420_c::<u8, 4, 4>(luma8.as_ptr(), 8, out420.as_mut_ptr().cast());
            // (0,0): (5 + 8 + 15 + 18) * 2 = 92
            // (0,1): (11 + 14 + 21 + 24) * 2 = 140
            // (1,0): (25 + 28 + 35 + 38) * 2 = 252
            // (1,1): (31 + 34 + 41 + 44) * 2 = 300
            assert_eq!(out420[0].assume_init(), 92);
            assert_eq!(out420[1].assume_init(), 140);
            assert_eq!(out420[32].assume_init(), 252);
            assert_eq!(out420[33].assume_init(), 300);
        }

        // 422: 2x4 -> (a + b) * 4
        let mut out422 = [MaybeUninit::<u16>::uninit(); 32 * 4];
        unsafe {
            cfl_subsample_422_c::<u8, 4, 4>(luma8.as_ptr(), 8, out422.as_mut_ptr().cast());
            // row 0: (5 + 8) * 4 = 52, (11 + 14) * 4 = 100
            // row 3: (35 + 38) * 4 = 292, (41 + 44) * 4 = 340
            assert_eq!(out422[0].assume_init(), 52);
            assert_eq!(out422[1].assume_init(), 100);
            assert_eq!(out422[3 * 32].assume_init(), 292);
            assert_eq!(out422[3 * 32 + 1].assume_init(), 340);
        }

        // 444: 4x4 -> x * 8
        let mut out444 = [MaybeUninit::<u16>::uninit(); 32 * 4];
        unsafe {
            cfl_subsample_444_c::<u8, 4, 4>(luma8.as_ptr(), 8, out444.as_mut_ptr().cast());
            assert_eq!(out444[0].assume_init(), 40);
            assert_eq!(out444[3].assume_init(), 112);
            assert_eq!(out444[3 * 32 + 3].assume_init(), 352);
        }

        // 12-bit HBD max values (4095): 420 -> 4*4095*2 = 32760, 422 -> 2*4095*4 = 32760, 444 -> 4095*8 = 32760
        let luma16 = [4095u16; 4 * 4];
        let mut out_hbd = [MaybeUninit::<u16>::uninit(); 32 * 4];
        unsafe {
            cfl_subsample_420_c::<u16, 4, 4>(luma16.as_ptr(), 4, out_hbd.as_mut_ptr().cast());
            assert_eq!(out_hbd[0].assume_init(), 32760);
            cfl_subsample_422_c::<u16, 4, 4>(luma16.as_ptr(), 4, out_hbd.as_mut_ptr().cast());
            assert_eq!(out_hbd[0].assume_init(), 32760);
            cfl_subsample_444_c::<u16, 4, 4>(luma16.as_ptr(), 4, out_hbd.as_mut_ptr().cast());
            assert_eq!(out_hbd[0].assume_init(), 32760);
        }
    }

    #[test]
    fn cfl_subtract_average_and_predict_positive_negative_alpha_8_10_12bit() {
        // 4x4 recon_buf_q3 with values 0..16 * 8 => avg = ((0+8+...+120) + 8) >> 4 = (960 + 8) >> 4 = 60
        let mut recon = [0u16; 32 * 4];
        for r in 0..4 {
            for c in 0..4 {
                recon[r * 32 + c] = ((r * 4 + c) * 8) as u16;
            }
        }
        let mut ac = [MaybeUninit::<i16>::uninit(); 32 * 4];
        unsafe {
            cfl_subtract_average_c::<4, 4>(recon.as_ptr(), ac.as_mut_ptr().cast());
            assert_eq!(ac[0].assume_init(), -60);
            assert_eq!(ac[1].assume_init(), -52);
            assert_eq!(ac[3 * 32 + 3].assume_init(), 60);
        }
        let mut ac_init = [0i16; 32 * 4];
        for r in 0..4 {
            for c in 0..4 {
                ac_init[r * 32 + c] = unsafe { ac[r * 32 + c].assume_init() };
            }
        }

        // 8-bit positive alpha (+16): scaled = (-60 * 16 + 32) / 64 = -15 -> 128 - 15 = 113;
        // at (3,3): (+60 * 16 + 32) >> 6 = +15 -> 128 + 15 = 143
        let mut dst8 = [128u8; 4 * 4];
        unsafe {
            cfl_predict_lbd_c::<4, 4>(ac_init.as_ptr(), dst8.as_mut_ptr(), 4, 16);
        }
        assert_eq!(dst8[0], 113);
        assert_eq!(dst8[15], 143);

        // 8-bit negative alpha (-16) with saturation to 0 and 255
        let mut dst8_neg = [10u8; 4 * 4];
        unsafe {
            cfl_predict_lbd_c::<4, 4>(ac_init.as_ptr(), dst8_neg.as_mut_ptr(), 4, -16);
        }
        // (0,0): -60 * -16 = +960 -> +15 -> 10 + 15 = 25
        // (3,3): +60 * -16 = -960 -> -15 -> clip(10 - 15) = 0
        assert_eq!(dst8_neg[0], 25);
        assert_eq!(dst8_neg[15], 0);

        // 10-bit HBD (max 1023) and 12-bit HBD (max 4095)
        let mut dst10 = [1020u16; 4 * 4];
        unsafe {
            cfl_predict_hbd_c::<4, 4>(ac_init.as_ptr(), dst10.as_mut_ptr(), 4, 16, 10);
        }
        assert_eq!(dst10[0], 1005);
        assert_eq!(dst10[15], 1023);

        let mut dst12 = [4090u16; 4 * 4];
        unsafe {
            cfl_predict_hbd_c::<4, 4>(ac_init.as_ptr(), dst12.as_mut_ptr(), 4, -16, 12);
        }
        assert_eq!(dst12[0], 4095);
        assert_eq!(dst12[15], 4075);
    }

    #[test]
    fn cfl_dc_pred_cache_roundtrip_and_padding() {
        let mut cache = [0i16; 32];
        let src8 = [11u8, 22, 33, 44, 55, 66, 77, 88];
        core::store_dc_pred_lbd(&mut cache, &src8);
        let mut dst8 = [MaybeUninit::<u8>::uninit(); 8];
        core::load_dc_pred_lbd_row(&cache, &mut dst8);
        for i in 0..8 {
            assert_eq!(unsafe { dst8[i].assume_init() }, src8[i]);
        }

        let src16 = [1000u16, 2048, 3072, 4095];
        core::store_dc_pred_hbd(&mut cache, &src16);
        let mut dst16 = [MaybeUninit::<u16>::uninit(); 4];
        core::load_dc_pred_hbd_row(&cache, &mut dst16);
        for i in 0..4 {
            assert_eq!(unsafe { dst16[i].assume_init() }, src16[i]);
        }

        // Padding a 2x2 stored region out to 4x4 replicates right edge then bottom row
        let mut cfl: CFL_CTX = unsafe { ::core::mem::zeroed() };
        core::init(&mut cfl, 1, 1);
        cfl.recon_buf_q3[0] = 10;
        cfl.recon_buf_q3[1] = 20;
        cfl.recon_buf_q3[32] = 30;
        cfl.recon_buf_q3[33] = 40;
        cfl.buf_width = 2;
        cfl.buf_height = 2;
        core::pad(&mut cfl, 4, 4);
        assert_eq!(cfl.buf_width, 4);
        assert_eq!(cfl.buf_height, 4);
        assert_eq!(&cfl.recon_buf_q3[0..4], &[10, 20, 20, 20]);
        assert_eq!(&cfl.recon_buf_q3[32..36], &[30, 40, 40, 40]);
        assert_eq!(&cfl.recon_buf_q3[64..68], &[30, 40, 40, 40]);
        assert_eq!(&cfl.recon_buf_q3[96..100], &[30, 40, 40, 40]);
    }
}
