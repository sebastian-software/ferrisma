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

use ::core::mem::MaybeUninit;

use crate::av1::common::av1_common_int::{max_block_high, max_block_wide};
use crate::av1::common::av1_rtcd::{
    cfl_get_luma_subsampling_420_hbd, cfl_get_luma_subsampling_420_lbd,
    cfl_get_luma_subsampling_422_hbd, cfl_get_luma_subsampling_422_lbd,
    cfl_get_luma_subsampling_444_hbd, cfl_get_luma_subsampling_444_lbd, cfl_get_predict_hbd_fn,
    cfl_get_predict_lbd_fn, cfl_get_subtract_average_fn,
};
use crate::av1::common::blockd::is_cur_buf_hbd;
use crate::av1::common::common_data::{
    block_size_high, block_size_wide, tx_size_high, tx_size_wide,
};
use crate::platform::c_assert;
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
    pub(super) fn store_required(
        monochrome: bool,
        is_chroma_ref: bool,
        mbmi: &MB_MODE_INFO,
    ) -> CFL_ALLOWED_TYPE {
        if monochrome {
            return CFL_DISALLOWED as CFL_ALLOWED_TYPE;
        }
        if !is_chroma_ref {
            return CFL_ALLOWED as CFL_ALLOWED_TYPE;
        }
        let is_inter = mbmi.use_intrabc() != 0 || i32::from(mbmi.ref_frame[0]) > INTRA_FRAME;
        CFL_ALLOWED_TYPE::from(!is_inter && u32::from(mbmi.uv_mode) == UV_CFL_PRED)
    }
}

// SAFETY: caller guarantees `src` is aligned for `u16` and initialized for `(H - 1) * 32 + W`
// elements, `dst` is aligned for `i16` and writable (possibly uninitialized) for
// `(H - 1) * 32 + W` elements, and `src` and `dst` do not overlap.
unsafe extern "C-unwind" fn cfl_subtract_average_c<const W: usize, const H: usize>(
    src: *const u16,
    dst: *mut i16,
) {
    let len = (H - 1) * core::CFL_LINE + W;
    let src_slice = ::core::slice::from_raw_parts(src, len);
    let dst_slice = ::core::slice::from_raw_parts_mut(dst.cast::<MaybeUninit<i16>>(), len);
    core::subtract_average::<W, H>(src_slice, dst_slice);
}

// SAFETY: caller guarantees `pred_buf_q3` is aligned for `i16` and initialized for
// `(H - 1) * 32 + W` elements, `dst` has `H` initialized writable rows of `W` `u8` elements
// separated by `dst_stride` elements, and `pred_buf_q3` does not overlap `dst`.
unsafe extern "C-unwind" fn cfl_predict_lbd_c<const W: usize, const H: usize>(
    pred_buf_q3: *const i16,
    dst: *mut u8,
    dst_stride: i32,
    alpha_q3: i32,
) {
    let stride = dst_stride as isize;
    for j in 0..H {
        let ac_row = ::core::slice::from_raw_parts(pred_buf_q3.add(j * core::CFL_LINE), W);
        let dst_row = ::core::slice::from_raw_parts_mut(dst.offset(j as isize * stride), W);
        core::predict_row(ac_row, dst_row, alpha_q3, 8);
    }
}

// SAFETY: caller guarantees `pred_buf_q3` is aligned for `i16` and initialized for
// `(H - 1) * 32 + W` elements, `dst` is aligned for `u16` and has `H` initialized writable
// rows of `W` `u16` elements separated by `dst_stride` elements, and `pred_buf_q3` does not
// overlap `dst`.
unsafe extern "C-unwind" fn cfl_predict_hbd_c<const W: usize, const H: usize>(
    pred_buf_q3: *const i16,
    dst: *mut u16,
    dst_stride: i32,
    alpha_q3: i32,
    bd: i32,
) {
    let stride = dst_stride as isize;
    for j in 0..H {
        let ac_row = ::core::slice::from_raw_parts(pred_buf_q3.add(j * core::CFL_LINE), W);
        let dst_row = ::core::slice::from_raw_parts_mut(dst.offset(j as isize * stride), W);
        core::predict_row(ac_row, dst_row, alpha_q3, bd);
    }
}

// SAFETY: caller guarantees `input` is aligned for `T` and has `H` initialized readable rows
// of `W` elements separated by `input_stride` elements, `output_q3` is aligned for `u16` and
// has `H / 2` writable (possibly uninitialized) rows of `W / 2` elements at stride 32, and
// `input` does not overlap `output_q3`.
unsafe extern "C-unwind" fn cfl_subsample_420_c<
    T: core::CflPixel,
    const W: usize,
    const H: usize,
>(
    input: *const T,
    input_stride: i32,
    output_q3: *mut u16,
) {
    let stride = input_stride as isize;
    for out_row in 0..(H / 2) {
        let top = ::core::slice::from_raw_parts(input.offset((2 * out_row) as isize * stride), W);
        let bot =
            ::core::slice::from_raw_parts(input.offset((2 * out_row + 1) as isize * stride), W);
        let out = ::core::slice::from_raw_parts_mut(
            output_q3
                .add(out_row * core::CFL_LINE)
                .cast::<MaybeUninit<u16>>(),
            W / 2,
        );
        core::subsample_420_row(top, bot, out);
    }
}

// SAFETY: caller guarantees `input` is aligned for `T` and has `H` initialized readable rows
// of `W` elements separated by `input_stride` elements, `output_q3` is aligned for `u16` and
// has `H` writable (possibly uninitialized) rows of `W / 2` elements at stride 32, and
// `input` does not overlap `output_q3`.
unsafe extern "C-unwind" fn cfl_subsample_422_c<
    T: core::CflPixel,
    const W: usize,
    const H: usize,
>(
    input: *const T,
    input_stride: i32,
    output_q3: *mut u16,
) {
    c_assert!(
        (H as i32 - 1) * 32 + W as i32 <= 32 * 32,
        c"(height - 1) * CFL_BUF_LINE + width <= CFL_BUF_SQUARE",
        c"upstream/aom/av1/common/cfl.c",
        230,
        c"cfl_luma_subsampling_422_c"
    );
    let stride = input_stride as isize;
    for row in 0..H {
        let src = ::core::slice::from_raw_parts(input.offset(row as isize * stride), W);
        let out = ::core::slice::from_raw_parts_mut(
            output_q3
                .add(row * core::CFL_LINE)
                .cast::<MaybeUninit<u16>>(),
            W / 2,
        );
        core::subsample_422_row(src, out);
    }
}

// SAFETY: caller guarantees `input` is aligned for `T` and has `H` initialized readable rows
// of `W` elements separated by `input_stride` elements, `output_q3` is aligned for `u16` and
// has `H` writable (possibly uninitialized) rows of `W` elements at stride 32, and
// `input` does not overlap `output_q3`.
unsafe extern "C-unwind" fn cfl_subsample_444_c<
    T: core::CflPixel,
    const W: usize,
    const H: usize,
>(
    input: *const T,
    input_stride: i32,
    output_q3: *mut u16,
) {
    c_assert!(
        (H as i32 - 1) * 32 + W as i32 <= 32 * 32,
        c"(height - 1) * CFL_BUF_LINE + width <= CFL_BUF_SQUARE",
        c"upstream/aom/av1/common/cfl.c",
        244,
        c"cfl_luma_subsampling_444_c"
    );
    let stride = input_stride as isize;
    for row in 0..H {
        let src = ::core::slice::from_raw_parts(input.offset(row as isize * stride), W);
        let out = ::core::slice::from_raw_parts_mut(
            output_q3
                .add(row * core::CFL_LINE)
                .cast::<MaybeUninit<u16>>(),
            W,
        );
        core::subsample_444_row(src, out);
    }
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
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_cfl_allowed(xd: *const MACROBLOCKD) -> CFL_ALLOWED_TYPE {
    let xd = &*xd;
    let mbmi = &**xd.mi;
    core::is_cfl_allowed(
        mbmi.bsize,
        xd.lossless[mbmi.segment_id() as usize] != 0,
        xd.plane[AOM_PLANE_U as usize].subsampling_x,
        xd.plane[AOM_PLANE_U as usize].subsampling_y,
    )
}

// SAFETY: caller guarantees `cfl` points to a valid, exclusively accessible `CFL_CTX`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn clear_cfl_dc_pred_cache_flags(cfl: *mut CFL_CTX) {
    core::clear_dc_pred_cache_flags(&mut *cfl);
}

// SAFETY: caller guarantees `cfl` is valid and exclusively accessible, and `seq_params` is valid.
pub unsafe extern "C-unwind" fn cfl_init(cfl: *mut CFL_CTX, seq_params: *const SequenceHeader) {
    let seq = &*seq_params;
    core::init(&mut *cfl, seq.subsampling_x, seq.subsampling_y);
}

// SAFETY: caller guarantees `xd` is valid and exclusively accessible, `pred_plane < 2`,
// `0 <= width <= 32`, and `input` points to `width` initialized `u8` (or packed short-pointer
// `u16` when HBD) elements.
pub unsafe extern "C-unwind" fn cfl_store_dc_pred(
    xd: *mut MACROBLOCKD,
    input: *const u8,
    pred_plane: CFL_PRED_TYPE,
    width: i32,
) {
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
    let use_hbd = is_cur_buf_hbd(xd) != 0;
    let cache = &mut (*xd).cfl.dc_pred_cache[pred_plane as usize];
    if use_hbd {
        let input_16 = ((input as usize) << 1) as *const u16;
        core::store_dc_pred_hbd(
            cache,
            ::core::slice::from_raw_parts(input_16, width as usize),
        );
    } else {
        core::store_dc_pred_lbd(cache, ::core::slice::from_raw_parts(input, width as usize));
    }
}

// SAFETY: caller guarantees `xd` is valid, `pred_plane < 2`, `tx_size` has width and height
// `<= 32`, and `dst` points to `height` writable (possibly uninitialized) rows of `width` `u8`
// (or aligned packed short-pointer `u16` when HBD) elements at stride `dst_stride`.
pub unsafe extern "C-unwind" fn cfl_load_dc_pred(
    xd: *mut MACROBLOCKD,
    dst: *mut u8,
    dst_stride: i32,
    tx_size: TX_SIZE,
    pred_plane: CFL_PRED_TYPE,
) {
    let width = tx_size_wide[tx_size as usize];
    let height = tx_size_high[tx_size as usize];
    c_assert!(
        (pred_plane as i32) < CFL_PRED_PLANES as i32,
        c"pred_plane < CFL_PRED_PLANES",
        c"upstream/aom/av1/common/cfl.c",
        67,
        c"cfl_load_dc_pred"
    );
    c_assert!(
        width <= 32,
        c"width <= CFL_BUF_LINE",
        c"upstream/aom/av1/common/cfl.c",
        68,
        c"cfl_load_dc_pred"
    );
    c_assert!(
        height <= 32,
        c"height <= CFL_BUF_LINE",
        c"upstream/aom/av1/common/cfl.c",
        69,
        c"cfl_load_dc_pred"
    );
    let stride = dst_stride as isize;
    let cache = &(*xd).cfl.dc_pred_cache[pred_plane as usize];
    if is_cur_buf_hbd(xd) != 0 {
        let dst_16 = ((dst as usize) << 1) as *mut u16;
        for j in 0..height as usize {
            let row = ::core::slice::from_raw_parts_mut(
                dst_16
                    .offset(j as isize * stride)
                    .cast::<MaybeUninit<u16>>(),
                width as usize,
            );
            core::load_dc_pred_hbd_row(cache, row);
        }
    } else {
        for j in 0..height as usize {
            let row = ::core::slice::from_raw_parts_mut(
                dst.offset(j as isize * stride).cast::<MaybeUninit<u8>>(),
                width as usize,
            );
            core::load_dc_pred_lbd_row(cache, row);
        }
    }
}

// SAFETY: caller guarantees `xd` and `*xd.mi` are valid, CfL is allowed for the block,
// `dst` holds initialized DC predictions for `tx_size` at `dst_stride` (packed short-pointer
// when HBD), and `av1_rtcd()` has initialized the CfL RTCD function pointers.
pub unsafe extern "C-unwind" fn av1_cfl_predict_block(
    xd: *mut MACROBLOCKD,
    dst: *mut u8,
    dst_stride: i32,
    tx_size: TX_SIZE,
    plane: i32,
) {
    c_assert!(
        is_cfl_allowed(xd) != 0,
        c"is_cfl_allowed(xd)",
        c"upstream/aom/av1/common/cfl.c",
        192,
        c"av1_cfl_predict_block"
    );
    let use_hbd = is_cur_buf_hbd(xd) != 0;
    let xd = &mut *xd;
    let mbmi = &**xd.mi;
    let cfl = &mut xd.cfl;
    if cfl.are_parameters_computed == 0 {
        core::pad(
            cfl,
            tx_size_wide[tx_size as usize],
            tx_size_high[tx_size as usize],
        );
        let sub_avg = cfl_get_subtract_average_fn.expect("non-null function pointer")(tx_size)
            .expect("non-null function pointer");
        sub_avg(cfl.recon_buf_q3.as_ptr(), cfl.ac_buf_q3.as_mut_ptr());
        cfl.are_parameters_computed = 1;
    }
    let alpha_q3 = core::idx_to_alpha(
        mbmi.cfl_alpha_idx,
        mbmi.cfl_alpha_signs,
        (plane - 1) as CFL_PRED_TYPE,
    );
    c_assert!(
        (tx_size_high[tx_size as usize] - 1) * 32 + tx_size_wide[tx_size as usize] <= 32 * 32,
        c"(tx_size_high[tx_size] - 1) * CFL_BUF_LINE + tx_size_wide[tx_size] <= CFL_BUF_SQUARE",
        c"upstream/aom/av1/common/cfl.c",
        199,
        c"av1_cfl_predict_block"
    );
    if use_hbd {
        let dst_16 = ((dst as usize) << 1) as *mut u16;
        let pred = cfl_get_predict_hbd_fn.expect("non-null function pointer")(tx_size)
            .expect("non-null function pointer");
        pred(cfl.ac_buf_q3.as_ptr(), dst_16, dst_stride, alpha_q3, xd.bd);
    } else {
        let pred = cfl_get_predict_lbd_fn.expect("non-null function pointer")(tx_size)
            .expect("non-null function pointer");
        pred(cfl.ac_buf_q3.as_ptr(), dst, dst_stride, alpha_q3);
    }
}

// SAFETY: caller guarantees `cfl` is valid and exclusively accessible, `input` points to
// `tx_size` initialized luma pixels at `input_stride` (packed short-pointer when `use_hbd`),
// and `av1_rtcd()` has initialized the CfL subsampling RTCD function pointers.
unsafe fn cfl_store(
    cfl: &mut CFL_CTX,
    input: *const u8,
    input_stride: i32,
    row: i32,
    col: i32,
    tx_size: TX_SIZE,
    use_hbd: bool,
) {
    let sub_x = cfl.subsampling_x;
    let sub_y = cfl.subsampling_y;
    let offset = core::store_prepare(cfl, row, col, tx_size);
    let recon_buf_q3 = cfl.recon_buf_q3.as_mut_ptr().add(offset);
    if use_hbd {
        let get_fn = if sub_x == 1 {
            if sub_y == 1 {
                *cfl_get_luma_subsampling_420_hbd
            } else {
                *cfl_get_luma_subsampling_422_hbd
            }
        } else {
            *cfl_get_luma_subsampling_444_hbd
        };
        let sub_fn =
            get_fn.expect("non-null function pointer")(tx_size).expect("non-null function pointer");
        sub_fn(
            ((input as usize) << 1) as *const u16,
            input_stride,
            recon_buf_q3,
        );
    } else {
        let get_fn = if sub_x == 1 {
            if sub_y == 1 {
                *cfl_get_luma_subsampling_420_lbd
            } else {
                *cfl_get_luma_subsampling_422_lbd
            }
        } else {
            *cfl_get_luma_subsampling_444_lbd
        };
        let sub_fn =
            get_fn.expect("non-null function pointer")(tx_size).expect("non-null function pointer");
        sub_fn(input, input_stride, recon_buf_q3);
    }
}

// SAFETY: caller guarantees `xd` is valid and exclusively accessible, `xd.plane[0].dst.buf`
// has initialized reconstructed luma pixels covering `(row, col)` for `tx_size`, and
// `av1_rtcd()` has initialized the CfL RTCD function pointers.
pub unsafe extern "C-unwind" fn cfl_store_tx(
    xd: *mut MACROBLOCKD,
    mut row: i32,
    mut col: i32,
    tx_size: TX_SIZE,
    bsize: BLOCK_SIZE,
) {
    let use_hbd = is_cur_buf_hbd(xd) != 0;
    let xd = &mut *xd;
    let stride = xd.plane[AOM_PLANE_Y as usize].dst.stride;
    let offset = (row as isize * stride as isize + col as isize) << MI_SIZE_LOG2;
    // Use `wrapping_offset` because HBD `dst.buf` carries a `CONVERT_TO_BYTEPTR`-halved address.
    let dst = xd.plane[AOM_PLANE_Y as usize]
        .dst
        .buf
        .wrapping_offset(offset);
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
        core::sub8x8_adjust_offset(&xd.cfl, xd.mi_row, xd.mi_col, &mut row, &mut col);
    }
    cfl_store(&mut xd.cfl, dst, stride, row, col, tx_size, use_hbd);
}

// SAFETY: caller guarantees `xd` is valid and exclusively accessible, `xd.plane[0].dst.buf`
// has initialized reconstructed luma pixels for the block, and `av1_rtcd()` has initialized
// the CfL RTCD function pointers.
pub unsafe extern "C-unwind" fn cfl_store_block(
    xd: *mut MACROBLOCKD,
    bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
) {
    let use_hbd = is_cur_buf_hbd(xd) != 0;
    let max_w_mi = max_block_wide(xd, bsize, AOM_PLANE_Y);
    let max_h_mi = max_block_high(xd, bsize, AOM_PLANE_Y);
    let tx_size = core::max_intra_block_tx_size(max_w_mi, max_h_mi, tx_size);
    let xd = &mut *xd;
    let mut row = 0;
    let mut col = 0;
    if i32::from(block_size_high[bsize as usize]) == 4
        || i32::from(block_size_wide[bsize as usize]) == 4
    {
        core::sub8x8_adjust_offset(&xd.cfl, xd.mi_row, xd.mi_col, &mut row, &mut col);
    }
    let buf = xd.plane[AOM_PLANE_Y as usize].dst.buf;
    let stride = xd.plane[AOM_PLANE_Y as usize].dst.stride;
    cfl_store(&mut xd.cfl, buf, stride, row, col, tx_size, use_hbd);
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
    let monochrome = (*(*cm).seq_params).monochrome != 0;
    let xd = &*xd;
    let mbmi = &**xd.mi;
    core::store_required(monochrome, xd.is_chroma_ref, mbmi)
}

#[cfg(test)]
mod tests {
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
