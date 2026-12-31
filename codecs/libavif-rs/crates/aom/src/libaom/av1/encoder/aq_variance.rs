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
use crate::av1::encoder::dwt::av1_haar_ac_sad_mxn_uint8_input;
use crate::av1::encoder::ratectrl::av1_compute_qdelta_by_rate;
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
    use crate::av1::common::seg_common::{clearall_segfeatures, enable_segfeature, set_segdata};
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

    #[inline]
    pub(super) fn should_refresh_vaq(
        is_intra_only: bool,
        error_resilient: bool,
        alt_ref: bool,
        golden: bool,
        is_src_alt: bool,
    ) -> bool {
        is_intra_only || error_resilient || alt_ref || (golden && !is_src_alt)
    }

    #[inline]
    pub(super) fn haar_grid_dims(bs: BLOCK_SIZE) -> (i32, i32) {
        (
            crate::av1::common::common_data::block_size_high[bs as usize] as i32 / 8,
            crate::av1::common::common_data::block_size_wide[bs as usize] as i32 / 8,
        )
    }

    pub(super) fn collect_variance_boost_64(mut eval_8x8: impl FnMut(i32, i32) -> u32) -> u32 {
        let mut variances = [0u32; 64];
        for subb_i in 0..super::SUBBLOCKS_IN_SB_DIM {
            let i = subb_i * super::SUBBLOCK_SIZE;
            for subb_j in 0..super::SUBBLOCKS_IN_SB_DIM {
                let j = subb_j * super::SUBBLOCK_SIZE;
                variances[(subb_i * super::SUBBLOCKS_IN_SB_DIM + subb_j) as usize] =
                    eval_8x8(i, j).wrapping_div(64);
            }
        }
        variance_boost_from_subblocks(variances)
    }

    pub(super) fn reset_vaq_on_resize(seg: &mut segmentation, map: Option<&mut [u8]>) {
        if let Some(m) = map {
            m.fill(0);
        }
        clearall_segfeatures(seg);
        seg.enabled = 0;
        seg.update_map = 0;
        seg.update_data = 0;
        seg.temporal_update = 0;
    }

    pub(super) fn apply_vaq_segments(
        seg: &mut segmentation,
        base_q: i32,
        raw_deltas: [i32; MAX_SEGMENTS as usize],
    ) {
        seg.enabled = 1;
        seg.update_map = 1;
        seg.update_data = 1;
        seg.temporal_update = 0;
        clearall_segfeatures(seg);
        let feat = SEG_LVL_ALT_Q as SEG_LVL_FEATURES;
        for (i, &raw) in raw_deltas.iter().enumerate() {
            set_segdata(seg, i as i32, feat, clamp_nonzero_qindex_delta(base_q, raw));
            enable_segfeature(seg, i as i32, feat);
        }
    }

    pub(super) fn collect_log_block_var(
        bs: BLOCK_SIZE,
        mb_to_right_edge: i32,
        mb_to_bottom_edge: i32,
        mut eval_4x4: impl FnMut(i32, i32) -> u32,
    ) -> i32 {
        let (bw, bh) = clamped_block_dims(bs, mb_to_right_edge, mb_to_bottom_edge);
        let mut var = 0.0f64;
        let mut i = 0;
        while i < bh {
            let mut j = 0;
            while j < bw {
                var += (eval_4x4(i, j) as f64 / 16.0f64).ln_1p();
                j += 4;
            }
            i += 4;
        }
        finalize_log_block_var(var, bw, bh)
    }

    pub(super) fn vaq_setup_mode(
        prev_wh: Option<(i32, i32)>,
        wh: (i32, i32),
        io: bool,
        er: bool,
        rf: &crate::av1::encoder::types::RefreshFrameInfo,
        alt: bool,
        energy: f64,
    ) -> Option<Option<f64>> {
        if let Some(p) = prev_wh {
            if wh != p {
                return Some(None);
            }
        }
        should_refresh_vaq(io, er, rf.alt_ref_frame, rf.golden_frame, alt)
            .then(|| Some(vaq_avg_ratio(energy)))
    }
}

static AV1_HIGHBD_ALL_ZEROS: crate::platform::Aligned32<[u16; 128]> =
    crate::platform::Aligned32([0u16; 128]);
static AV1_ALL_ZEROS: crate::platform::Aligned32<[u8; 128]> =
    crate::platform::Aligned32([0u8; 128]);

#[inline]
fn all_zeros_ptr(is_hbd: bool) -> *const u8 {
    if is_hbd {
        ((&raw const AV1_HIGHBD_ALL_ZEROS.0).cast::<u16>() as usize >> 1) as *const u8
    } else {
        (&raw const AV1_ALL_ZEROS.0).cast::<u8>()
    }
}

fn avg_u16_rows<'a>(r0: i32, r1: i32, mut row: impl FnMut(i32) -> &'a [u16]) -> i32 {
    let (mut sum, mut npix) = (0u32, 0u32);
    for r in r0..r1 {
        let s = row(r);
        sum = sum.wrapping_add(safe::sum_u16_row(s));
        npix = npix.wrapping_add(s.len() as u32);
    }
    if npix != 0 {
        sum.wrapping_div(npix) as i32
    } else {
        0
    }
}

// SAFETY: caller guarantees `cpi` points to a valid, exclusively accessible
// `AV1_COMP` during single-threaded frame setup, with `enc_seg.map` covering
// `mi_rows * mi_cols` bytes when non-empty.
pub unsafe extern "C-unwind" fn av1_vaq_frame_setup(cpi: *mut AV1_COMP) {
    let cm = &raw mut (*cpi).common;
    let prev = *(&raw const (*cm).prev_frame);
    let pwh =
        (!prev.is_null()).then(|| (*(&raw const (*prev).width), *(&raw const (*prev).height)));
    let wh = (*(&raw const (*cm).width), *(&raw const (*cm).height));
    let io = frame_is_intra_only(cm) != 0;
    let er = *(&raw const (*cm).features.error_resilient_mode);
    let rf = &*(&raw const (*cpi).refresh_frame);
    let alt = *(&raw const (*cpi).rc.is_src_frame_alt_ref) != 0;
    let e = *(&raw const (*cpi).twopass_frame.mb_av_energy);
    match safe::vaq_setup_mode(pwh, wh, io, er, rf, alt, e) {
        None => {}
        Some(None) => {
            let mr = *(&raw const (*cm).mi_params.mi_rows);
            let mc = *(&raw const (*cm).mi_params.mi_cols);
            let mp = *(&raw const (*cpi).enc_seg.map);
            let n = (mr * mc) as usize;
            let map = (n > 0 && !mp.is_null()).then(|| core::slice::from_raw_parts_mut(mp, n));
            safe::reset_vaq_on_resize(&mut *(&raw mut (*cm).seg), map);
        }
        Some(Some(avg)) => {
            *(&raw mut (*cpi).vaq_refresh) = 1;
            let bq = *(&raw const (*cm).quant_params.base_qindex);
            let ft = *(&raw const (*cm).current_frame.frame_type);
            let qd =
                |i| av1_compute_qdelta_by_rate(cpi, ft, bq, safe::vaq_segment_rate_ratio(i, avg));
            safe::apply_vaq_segments(&mut *(&raw mut (*cm).seg), bq, core::array::from_fn(qd));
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
    let cw = *(&raw const (*cpi).common.width);
    let ch = *(&raw const (*cpi).common.height);
    let (r0, r1, c0, c1) = safe::block_avg_bounds(cw, ch, bs, mi_row, mi_col);
    if r0 >= r1 || c0 >= c1 {
        return 0;
    }
    let st = *(&raw const (*x).plane[0].src.stride) as isize;
    let w = (c1 - c0) as usize;
    let x16 = CONVERT_TO_SHORTPTR(*(&raw const (*x).plane[0].src.buf)) as *const u16;
    avg_u16_rows(r0, r1, |r| {
        core::slice::from_raw_parts(x16.offset(r as isize * st + c0 as isize), w)
    })
}

// SAFETY: caller guarantees `cpi` and `x` point to valid structures and
// `(*x).plane[0].src.buf` covers the `bs`-sized source block at `src.stride`.
pub unsafe extern "C-unwind" fn av1_block_wavelet_energy_level(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    bs: BLOCK_SIZE,
) -> i32 {
    let (nr, nc) = safe::haar_grid_dims(bs);
    let buf = *(&raw const (*x).plane[0].src.buf);
    let st = *(&raw const (*x).plane[0].src.stride);
    let hbd = is_cur_buf_hbd(&raw const (*x).e_mbd);
    let s = av1_haar_ac_sad_mxn_uint8_input(buf, st, hbd, nr, nc);
    let tp = *(&raw const (*cpi).oxcf.pass) >= AOM_RC_SECOND_PASS;
    let avg = *(&raw const (*cpi).twopass_frame.frame_avg_haar_energy);
    safe::block_wavelet_energy_level(safe::haar_ac_energy_from_sad(s, bs), tp, avg)
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with initialized
// `common.quant_params` and `common.current_frame`.
pub unsafe extern "C-unwind" fn av1_compute_q_from_energy_level_deltaq_mode(
    cpi: *const AV1_COMP,
    block_var_level: i32,
) -> i32 {
    let cm = &raw const (*cpi).common;
    let bq = *(&raw const (*cm).quant_params.base_qindex);
    let ft = *(&raw const (*cm).current_frame.frame_type);
    let r = safe::deltaq_rate_ratio_for_level(block_var_level);
    bq + safe::clamp_nonzero_qindex_delta(bq, av1_compute_qdelta_by_rate(cpi, ft, bq, r))
}

// SAFETY: caller guarantees `cpi` and `x` point to valid structures,
// `(*(*cpi).ppi).fn_ptr[BLOCK_8X8].vf` is initialized, and `(*x).plane[0].src.buf`
// covers a 64x64 superblock at `src.stride` with the alignment/padding required
// by the dispatched 8x8 variance kernel (16-byte aligned zero reference provided).
pub unsafe extern "C-unwind" fn av1_get_variance_boost_block_variance(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
) -> u32 {
    let z = all_zeros_ptr(is_cur_buf_hbd(&raw const (*x).e_mbd) != 0);
    let ppi = *(&raw const (*cpi).ppi);
    let vf = (*(&raw const (*ppi).fn_ptr[BLOCK_8X8 as usize].vf)).expect("non-null");
    let sb = *(&raw const (*x).plane[0].src.buf);
    let st = *(&raw const (*x).plane[0].src.stride);
    let mut sse = 0u32;
    safe::collect_variance_boost_64(|i, j| {
        vf(
            sb.wrapping_offset((i * st + j) as isize),
            st,
            z,
            0,
            &raw mut sse,
        )
    })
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
    let xd = &raw const (*x).e_mbd;
    let z = all_zeros_ptr(is_cur_buf_hbd(xd) != 0);
    let ppi = *(&raw const (*cpi).ppi);
    let vf = (*(&raw const (*ppi).fn_ptr[BLOCK_4X4 as usize].vf)).expect("non-null");
    let sb = *(&raw const (*x).plane[0].src.buf);
    let st = *(&raw const (*x).plane[0].src.stride);
    let re = *(&raw const (*xd).mb_to_right_edge);
    let be = *(&raw const (*xd).mb_to_bottom_edge);
    let mut sse = 0u32;
    safe::collect_log_block_var(bs, re, be, |i, j| {
        vf(
            sb.wrapping_offset((i * st + j) as isize),
            st,
            z,
            0,
            &raw mut sse,
        )
    })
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
