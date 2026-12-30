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

// Ported from upstream/aom/av1/encoder/aq_variance.c.

use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::av1::common::av1_common_int::frame_is_intra_only;
use crate::av1::common::blockd::is_cur_buf_hbd;
use crate::av1::common::common_data::{block_size_high, block_size_wide};
use crate::av1::common::seg_common::{
    av1_clearall_segfeatures, av1_enable_segfeature, av1_set_segdata,
};
use crate::av1::encoder::dwt::av1_haar_ac_sad_mxn_uint8_input;
use crate::av1::encoder::encoder::is_stat_consumption_stage_twopass;
use crate::av1::encoder::ratectrl::av1_compute_qdelta_by_rate;
use crate::av1::encoder::segmentation::{av1_disable_segmentation, av1_enable_segmentation};
use crate::av1::encoder::types::*;
use crate::types::*;

static rate_ratio: [f64; 8] = [
    2.2f64, 1.7f64, 1.3f64, 1.0f64, 0.9f64, 0.8f64, 0.7f64, 0.6f64,
];
static deltaq_rate_ratio: [f64; 8] = [
    2.5f64, 2.0f64, 1.5f64, 1.0f64, 0.75f64, 1.0f64, 1.0f64, 1.0f64,
];
pub const ENERGY_MIN: i32 = -4;
pub const ENERGY_MAX: i32 = 1;
pub const DEFAULT_E_MIDPOINT: f64 = 10.0;
pub const SUPERBLOCK_SIZE: i32 = 64;
pub const SUBBLOCK_SIZE: i32 = 8;
pub const SUBBLOCKS_IN_SB_DIM: i32 = SUPERBLOCK_SIZE / SUBBLOCK_SIZE;
pub const SUBBLOCKS_IN_SB: i32 = SUBBLOCKS_IN_SB_DIM * SUBBLOCKS_IN_SB_DIM;
pub const SUBBLOCKS_IN_OCTILE: i32 = SUBBLOCKS_IN_SB / 8;

static segment_id: [i32; 6] = [0, 1, 1, 2, 3, 4];

#[forbid(unsafe_code)]
mod safe {
    use super::{
        deltaq_rate_ratio, rate_ratio, segment_id, DEFAULT_E_MIDPOINT, ENERGY_MAX, ENERGY_MIN,
        SUBBLOCKS_IN_OCTILE, SUBBLOCKS_IN_SB,
    };
    use crate::aom_dsp::aom_dsp_common::clamp;
    use crate::av1::common::common_data::{mi_size_high, mi_size_wide, num_pels_log2_lookup};
    use crate::av1::encoder::types::DELTA_Q_PERCEPTUAL_MODULATION;
    use crate::platform::c_assert;
    use crate::types::*;

    #[inline]
    pub(super) fn vaq_avg_ratio(mb_av_energy: f64) -> f64 {
        let mut avg_energy = (mb_av_energy - 2.0f64) as i32;
        if avg_energy > 7 {
            avg_energy = 7;
        }
        if avg_energy < 0 {
            avg_energy = 0;
        }
        rate_ratio[avg_energy as usize]
    }

    #[inline]
    pub(super) fn vaq_segment_rate_ratio(segment: usize, avg_ratio: f64) -> f64 {
        rate_ratio[segment] / avg_ratio
    }

    #[inline]
    pub(super) fn clamp_nonzero_qindex_delta(base_qindex: i32, qindex_delta: i32) -> i32 {
        if base_qindex != 0 && base_qindex + qindex_delta == 0 {
            -base_qindex + 1
        } else {
            qindex_delta
        }
    }

    #[inline]
    pub(super) fn block_avg_bounds(
        pic_w: i32,
        pic_h: i32,
        bs: BLOCK_SIZE,
        mi_row: i32,
        mi_col: i32,
    ) -> (i32, i32, i32, i32) {
        let bw = MI_SIZE * mi_size_wide[bs as usize] as i32;
        let bh = MI_SIZE * mi_size_high[bs as usize] as i32;
        let row = mi_row << MI_SIZE_LOG2;
        let col = mi_col << MI_SIZE_LOG2;
        let row_end = (row + bh).min(pic_h);
        let col_end = (col + bw).min(pic_w);
        (row, row_end, col, col_end)
    }

    #[inline]
    pub(super) fn sum_u16_row(row: &[u16]) -> u32 {
        let mut s = 0u32;
        for &v in row {
            s = s.wrapping_add(u32::from(v));
        }
        s
    }

    #[inline]
    pub(super) fn haar_ac_energy_from_sad(var: i64, bs: BLOCK_SIZE) -> u32 {
        ((var as u64).wrapping_mul(256u64) as u32) >> num_pels_log2_lookup[bs as usize] as i32
    }

    #[inline]
    pub(super) fn block_wavelet_energy_level(
        haar_sad: u32,
        is_twopass_consume: bool,
        frame_avg_haar_energy: f64,
    ) -> i32 {
        let energy_midpoint = if is_twopass_consume {
            frame_avg_haar_energy
        } else {
            DEFAULT_E_MIDPOINT
        };
        let energy = (haar_sad as f64).ln_1p() - energy_midpoint;
        clamp(energy.round() as i32, ENERGY_MIN, ENERGY_MAX)
    }

    #[inline]
    pub(super) fn deltaq_rate_ratio_for_level(block_var_level: i32) -> f64 {
        let rate_level = if DELTA_Q_PERCEPTUAL_MODULATION == 1 {
            c_assert!(
                (-4..=1).contains(&block_var_level),
                c"(block_var_level) >= ENERGY_MIN && (block_var_level) <= ENERGY_MAX",
                c"upstream/aom/av1/encoder/aq_variance.c",
                159,
                c"av1_compute_q_from_energy_level_deltaq_mode"
            );
            segment_id[(block_var_level - ENERGY_MIN) as usize]
        } else {
            block_var_level
        };
        deltaq_rate_ratio[rate_level as usize]
    }

    pub(super) fn variance_boost_from_subblocks(mut variances: [u32; 64]) -> u32 {
        const OCTILE: i32 = 5;
        variances.sort_unstable();
        c_assert!(
            (1..=8).contains(&OCTILE),
            c"octile >= 1 && octile <= 8",
            c"upstream/aom/av1/encoder/aq_variance.c",
            232,
            c"av1_get_variance_boost_block_variance"
        );
        let middle_index = OCTILE * SUBBLOCKS_IN_OCTILE - 1;
        let lower_index = (SUBBLOCKS_IN_OCTILE - 1).max(middle_index - SUBBLOCKS_IN_OCTILE);
        let upper_index = (SUBBLOCKS_IN_SB - 1).min(middle_index + SUBBLOCKS_IN_OCTILE);
        variances[lower_index as usize]
            .wrapping_add(variances[middle_index as usize].wrapping_mul(2))
            .wrapping_add(variances[upper_index as usize])
            .wrapping_add(2)
            .wrapping_div(4)
    }

    #[inline]
    pub(super) fn clamped_block_dims(
        bs: BLOCK_SIZE,
        mb_to_right_edge: i32,
        mb_to_bottom_edge: i32,
    ) -> (i32, i32) {
        let right_overflow = if mb_to_right_edge < 0 {
            -mb_to_right_edge >> 3
        } else {
            0
        };
        let bottom_overflow = if mb_to_bottom_edge < 0 {
            -mb_to_bottom_edge >> 3
        } else {
            0
        };
        let bw = MI_SIZE * mi_size_wide[bs as usize] as i32 - right_overflow;
        let bh = MI_SIZE * mi_size_high[bs as usize] as i32 - bottom_overflow;
        (bw, bh)
    }

    #[inline]
    pub(super) fn finalize_log_block_var(mut var: f64, bw: i32, bh: i32) -> i32 {
        var /= (bw / 4 * bh / 4) as f64;
        if var > 7.0f64 {
            var = 7.0f64;
        }
        var as i32
    }
}

// SAFETY: caller guarantees `cpi` points to a valid, exclusively accessible
// `AV1_COMP` during single-threaded frame setup, with `enc_seg.map` covering
// `mi_rows * mi_cols` bytes when non-empty.
pub unsafe extern "C-unwind" fn av1_vaq_frame_setup(cpi: *mut AV1_COMP) {
    let cm = &raw mut (*cpi).common;
    let base_qindex = (&raw const (*cm).quant_params.base_qindex).read();
    let seg = &raw mut (*cm).seg;
    let prev_frame = (&raw const (*cm).prev_frame).read();
    let width = (&raw const (*cm).width).read();
    let height = (&raw const (*cm).height).read();
    let resolution_change =
        !prev_frame.is_null() && (width != (*prev_frame).width || height != (*prev_frame).height);
    let avg_ratio = safe::vaq_avg_ratio((&raw const (*cpi).twopass_frame.mb_av_energy).read());

    if resolution_change {
        let mi_rows = (&raw const (*cm).mi_params.mi_rows).read();
        let mi_cols = (&raw const (*cm).mi_params.mi_cols).read();
        let map_len = (mi_rows * mi_cols) as usize;
        let seg_map = (&raw const (*cpi).enc_seg.map).read();
        if map_len > 0 && !seg_map.is_null() {
            core::slice::from_raw_parts_mut(seg_map, map_len).fill(0);
        }
        av1_clearall_segfeatures(seg);
        av1_disable_segmentation(seg);
        return;
    }

    let is_intra_only = frame_is_intra_only(cm) != 0;
    let error_resilient = (&raw const (*cm).features.error_resilient_mode).read();
    let alt_ref = (&raw const (*cpi).refresh_frame.alt_ref_frame).read();
    let golden = (&raw const (*cpi).refresh_frame.golden_frame).read();
    let is_src_alt = (&raw const (*cpi).rc.is_src_frame_alt_ref).read() != 0;
    if is_intra_only || error_resilient || alt_ref || (golden && !is_src_alt) {
        (&raw mut (*cpi).vaq_refresh).write(1);
        av1_enable_segmentation(seg);
        av1_clearall_segfeatures(seg);
        let frame_type = (&raw const (*cm).current_frame.frame_type).read();
        for i in 0..MAX_SEGMENTS {
            let raw_delta = av1_compute_qdelta_by_rate(
                cpi,
                frame_type,
                base_qindex,
                safe::vaq_segment_rate_ratio(i as usize, avg_ratio),
            );
            let qindex_delta = safe::clamp_nonzero_qindex_delta(base_qindex, raw_delta);
            av1_set_segdata(seg, i, SEG_LVL_ALT_Q as SEG_LVL_FEATURES, qindex_delta);
            av1_enable_segfeature(seg, i, SEG_LVL_ALT_Q as SEG_LVL_FEATURES);
        }
    }
}

// SAFETY: caller guarantees `cpi` and `x` point to valid structures, and
// `(*x).plane[0].src.buf` is a `CONVERT_TO_BYTEPTR`-encoded pointer to readable
// `u16` samples covering `[row..min(row+bh, pic_h)] x [col..min(col+bw, pic_w)]`
// at stride `(*x).plane[0].src.stride`.
pub unsafe extern "C-unwind" fn av1_log_block_avg(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    bs: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
) -> i32 {
    let pic_w = (&raw const (*cpi).common.width).read();
    let pic_h = (&raw const (*cpi).common.height).read();
    let (row_start, row_end, col_start, col_end) =
        safe::block_avg_bounds(pic_w, pic_h, bs, mi_row, mi_col);
    if row_start >= row_end || col_start >= col_end {
        return 0;
    }
    let src_buf = (&raw const (*x).plane[0].src.buf).read();
    let stride = (&raw const (*x).plane[0].src.stride).read() as isize;
    let x16 = CONVERT_TO_SHORTPTR(src_buf) as *const u16;
    let width = (col_end - col_start) as usize;
    let mut sum = 0u32;
    let mut num_pix = 0u32;
    for r in row_start..row_end {
        let row_ptr = x16.offset(r as isize * stride + col_start as isize);
        let row = core::slice::from_raw_parts(row_ptr, width);
        sum = sum.wrapping_add(safe::sum_u16_row(row));
        num_pix = num_pix.wrapping_add(width as u32);
    }
    if num_pix != 0 {
        sum.wrapping_div(num_pix) as i32
    } else {
        0
    }
}

// SAFETY: caller guarantees `cpi` and `x` point to valid structures and
// `(*x).plane[0].src.buf` covers the `bs`-sized source block at `src.stride`.
pub unsafe extern "C-unwind" fn av1_block_wavelet_energy_level(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    bs: BLOCK_SIZE,
) -> i32 {
    let xd = &raw const (*x).e_mbd;
    let stride = (&raw const (*x).plane[0].src.stride).read();
    let buf = (&raw const (*x).plane[0].src.buf).read();
    let num_8x8_cols = block_size_wide[bs as usize] as i32 / 8;
    let num_8x8_rows = block_size_high[bs as usize] as i32 / 8;
    let hbd = is_cur_buf_hbd(xd);
    let var = av1_haar_ac_sad_mxn_uint8_input(buf, stride, hbd, num_8x8_rows, num_8x8_cols);
    let haar_sad = safe::haar_ac_energy_from_sad(var, bs);
    let is_twopass = is_stat_consumption_stage_twopass(cpi) != 0;
    let frame_avg = (&raw const (*cpi).twopass_frame.frame_avg_haar_energy).read();
    safe::block_wavelet_energy_level(haar_sad, is_twopass, frame_avg)
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with initialized
// `common.quant_params` and `common.current_frame`.
pub unsafe extern "C-unwind" fn av1_compute_q_from_energy_level_deltaq_mode(
    cpi: *const AV1_COMP,
    block_var_level: i32,
) -> i32 {
    let cm = &raw const (*cpi).common;
    let target_rate_ratio = safe::deltaq_rate_ratio_for_level(block_var_level);
    let base_qindex = (&raw const (*cm).quant_params.base_qindex).read();
    let frame_type = (&raw const (*cm).current_frame.frame_type).read();
    let raw_delta = av1_compute_qdelta_by_rate(cpi, frame_type, base_qindex, target_rate_ratio);
    base_qindex + safe::clamp_nonzero_qindex_delta(base_qindex, raw_delta)
}

// SAFETY: caller guarantees `cpi` and `x` point to valid structures,
// `(*(*cpi).ppi).fn_ptr[BLOCK_8X8].vf` is initialized, and `(*x).plane[0].src.buf`
// covers a 64x64 superblock at `src.stride` with the alignment/padding required
// by the dispatched 8x8 variance kernel (16-byte aligned zero reference provided).
pub unsafe extern "C-unwind" fn av1_get_variance_boost_block_variance(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
) -> u32 {
    static av1_highbd_all_zeros: crate::platform::Aligned32<[u16; 32]> =
        crate::platform::Aligned32([0u16; 32]);
    static av1_all_zeros: crate::platform::Aligned32<[u8; 32]> =
        crate::platform::Aligned32([0u8; 32]);
    let xd = &raw const (*x).e_mbd;
    let all_zeros: *const u8 = if is_cur_buf_hbd(xd) != 0 {
        ((&raw const av1_highbd_all_zeros.0).cast::<u16>() as usize >> 1) as *const u8
    } else {
        (&raw const av1_all_zeros.0).cast::<u8>()
    };
    let ppi = (&raw const (*cpi).ppi).read();
    let vf = (&raw const (*ppi).fn_ptr[BLOCK_8X8 as usize].vf)
        .read()
        .expect("non-null function pointer");
    let src_buf = (&raw const (*x).plane[0].src.buf).read();
    let stride = (&raw const (*x).plane[0].src.stride).read();
    let mut variances = [0u32; 64];
    let mut sse = 0u32;
    for subb_i in 0..SUBBLOCKS_IN_SB_DIM {
        let i = subb_i * SUBBLOCK_SIZE;
        for subb_j in 0..SUBBLOCKS_IN_SB_DIM {
            let j = subb_j * SUBBLOCK_SIZE;
            let offset = (i * stride + j) as isize;
            variances[(subb_i * SUBBLOCKS_IN_SB_DIM + subb_j) as usize] = vf(
                src_buf.wrapping_offset(offset),
                stride,
                all_zeros,
                0,
                &raw mut sse,
            )
            .wrapping_div(64);
        }
    }
    safe::variance_boost_from_subblocks(variances)
}

// SAFETY: caller guarantees `cpi` and `x` point to valid structures,
// `(*(*cpi).ppi).fn_ptr[BLOCK_4X4].vf` is initialized, and `(*x).plane[0].src.buf`
// covers the clamped `(bw x bh)` block at `src.stride` with the padding required
// by the dispatched 4x4 variance kernel.
pub unsafe extern "C-unwind" fn av1_log_block_var(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    bs: BLOCK_SIZE,
) -> i32 {
    static av1_highbd_all_zeros: crate::platform::Aligned32<[u16; 128]> =
        crate::platform::Aligned32([0u16; 128]);
    static av1_all_zeros: crate::platform::Aligned32<[u8; 128]> =
        crate::platform::Aligned32([0u8; 128]);
    let xd = &raw const (*x).e_mbd;
    let mb_to_right_edge = (&raw const (*xd).mb_to_right_edge).read();
    let mb_to_bottom_edge = (&raw const (*xd).mb_to_bottom_edge).read();
    let (bw, bh) = safe::clamped_block_dims(bs, mb_to_right_edge, mb_to_bottom_edge);
    let ppi = (&raw const (*cpi).ppi).read();
    let vf = (&raw const (*ppi).fn_ptr[BLOCK_4X4 as usize].vf)
        .read()
        .expect("non-null function pointer");
    let src_buf = (&raw const (*x).plane[0].src.buf).read();
    let stride = (&raw const (*x).plane[0].src.stride).read();
    let zeros: *const u8 = if is_cur_buf_hbd(xd) != 0 {
        ((&raw const av1_highbd_all_zeros.0).cast::<u16>() as usize >> 1) as *const u8
    } else {
        (&raw const av1_all_zeros.0).cast::<u8>()
    };
    let mut var = 0.0f64;
    let mut sse = 0u32;
    let mut i = 0;
    while i < bh {
        let mut j = 0;
        while j < bw {
            let offset = (i * stride + j) as isize;
            var += (vf(
                src_buf.wrapping_offset(offset),
                stride,
                zeros,
                0,
                &raw mut sse,
            ) as f64
                / 16.0f64)
                .ln_1p();
            j += 4;
        }
        i += 4;
    }
    safe::finalize_log_block_var(var, bw, bh)
}

#[cfg(test)]
mod tests {
    use super::safe;
    use crate::types::BLOCK_SIZE;

    #[test]
    fn variance_boost_octile_weighting() {
        let mut v = [0u32; 64];
        for (i, slot) in v.iter_mut().enumerate() {
            *slot = (63 - i) as u32 * 10;
        }
        // Sorted: 0, 10, ..., 630.
        // octile=5, SUBBLOCKS_IN_OCTILE=8 -> middle=39 (390), lower=31 (310), upper=47 (470).
        // (310 + 2*390 + 470 + 2) / 4 = 1562 / 4 = 390.
        assert_eq!(safe::variance_boost_from_subblocks(v), 390);
    }

    #[test]
    fn vaq_math_helpers() {
        assert_eq!(safe::vaq_avg_ratio(-5.0), 2.2);
        assert_eq!(safe::vaq_avg_ratio(20.0), 0.6);
        assert_eq!(safe::clamp_nonzero_qindex_delta(15, -15), -14);
        assert_eq!(safe::clamp_nonzero_qindex_delta(0, 0), 0);
        assert_eq!(safe::deltaq_rate_ratio_for_level(-4), 2.5);
        assert_eq!(safe::deltaq_rate_ratio_for_level(1), 0.75);
        assert_eq!(
            safe::clamped_block_dims(crate::types::BLOCK_16X16 as BLOCK_SIZE, -32, -64),
            (12, 8)
        );
        assert_eq!(safe::finalize_log_block_var(1000.0, 8, 8), 7);
    }
}
