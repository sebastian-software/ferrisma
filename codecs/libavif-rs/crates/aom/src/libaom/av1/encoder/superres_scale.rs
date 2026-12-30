/*
 * Copyright (c) 2020, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/encoder/superres_scale.c.

use core::sync::atomic::{AtomicU32, Ordering};

use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::av1::common::av1_common_int::frame_is_intra_only;
use crate::av1::common::av1_rtcd::av1_fwd_txfm2d_16x4;
use crate::av1::common::resize::{
    av1_calculate_scaled_size, av1_calculate_scaled_superres_size, av1_superres_upscale,
};
use crate::av1::common::tile_common::av1_is_min_tile_width_satisfied;
use crate::av1::encoder::encoder::{
    av1_resize_scaled, av1_set_frame_size, has_no_stats_stage, is_lossless_requested,
    is_stat_generation_stage,
};
use crate::av1::encoder::encoder_alloc::realloc_and_scale_source;
use crate::av1::encoder::ratectrl::{
    av1_convert_qindex_to_q, av1_rc_pick_q_and_bounds, av1_set_target_rate,
};
use crate::av1::encoder::types::*;
use crate::platform::c_assert;
use crate::types::*;

pub const SUPERRES_ENERGY_BY_Q2_THRESH_KEYFRAME_SOLO: f64 = 0.012_f64;
pub const SUPERRES_ENERGY_BY_Q2_THRESH_KEYFRAME: f64 = 0.008_f64;
pub const SUPERRES_ENERGY_BY_Q2_THRESH_ARFFRAME: f64 = 0.008_f64;
pub const SUPERRES_ENERGY_BY_AC_THRESH: f64 = 0.2_f64;

static RESIZE_RANDOM_SEED: AtomicU32 = AtomicU32::new(56789);
static SUPERRES_RANDOM_SEED: AtomicU32 = AtomicU32::new(34567);

/// Advances an LCG matching `lcg_rand16` and maps it to `[8, 16]`.
#[inline]
fn next_random_scale_denom(seed: &AtomicU32) -> u8 {
    let mut next_val = 0_u32;
    let _ = seed.try_update(Ordering::Relaxed, Ordering::Relaxed, |state| {
        let updated = (state as u64)
            .wrapping_mul(1103515245_u64)
            .wrapping_add(12345_u64) as u32;
        next_val = updated;
        Some(updated)
    });
    let rand16 = (next_val / 65536) % 32768;
    ((rand16 % 9) + 8) as u8
}

/// Copies a 4x16 low-bitdepth block into a contiguous `i16` buffer for `H_DCT`.
#[inline]
fn copy_4x16_u8_to_i16(rows: [&[u8]; 4], dst: &mut [i16; 64]) {
    for (ii, row) in rows.iter().enumerate() {
        let out = &mut dst[ii * 16..(ii + 1) * 16];
        for (d, &s) in out.iter_mut().zip(&row[..16]) {
            *d = i16::from(s);
        }
    }
}

/// Accumulates horizontal AC frequency energy from one 16x4 `H_DCT` block.
#[inline]
pub(crate) fn accumulate_hor_freq_energy(coeff: &[i32; 64], bd: i32, freq_energy: &mut [u64; 16]) {
    let shift = 2 + 2 * (bd - 8);
    let round = (1_u64 << shift) >> 1;
    for k in 1..16 {
        let c0 = i64::from(coeff[k]);
        let c1 = i64::from(coeff[k + 16]);
        let c2 = i64::from(coeff[k + 32]);
        let c3 = i64::from(coeff[k + 48]);
        let this_energy = (c0 * c0 + c1 * c1 + c2 * c2 + c3 * c3) as u64;
        freq_energy[k] = freq_energy[k].wrapping_add(this_energy.wrapping_add(round) >> shift);
    }
}

/// Normalizes per-band horizontal energies and computes reverse cumulative sums.
#[inline]
pub(crate) fn finalize_hor_freq_energy(freq_energy: &[u64; 16], n: i32, energy: &mut [f64; 16]) {
    if n != 0 {
        for k in 1..16 {
            energy[k] = freq_energy[k] as f64 / n as f64;
        }
        for k in (1..=14).rev() {
            energy[k] += energy[k + 1];
        }
    } else {
        for e in &mut energy[1..16] {
            *e = 1e+20_f64;
        }
    }
}

#[inline]
pub(crate) fn calculate_next_resize_scale_core(
    is_stat_gen: bool,
    reduced_still_picture_hdr: bool,
    resize_mode: RESIZE_MODE,
    frame_type: FRAME_TYPE,
    resize_kf_scale_denominator: u8,
    resize_scale_denominator: u8,
    next_rand_denom: impl FnOnce() -> u8,
) -> u8 {
    if is_stat_gen || reduced_still_picture_hdr {
        return SCALE_NUMERATOR as u8;
    }
    match u32::from(resize_mode) {
        RESIZE_NONE => SCALE_NUMERATOR as u8,
        RESIZE_FIXED => {
            if u32::from(frame_type) == KEY_FRAME {
                resize_kf_scale_denominator
            } else {
                resize_scale_denominator
            }
        }
        RESIZE_RANDOM => next_rand_denom(),
        _ => {
            c_assert!(
                false,
                c"0",
                c"upstream/aom/av1/encoder/superres_scale.c",
                93,
                c"calculate_next_resize_scale"
            );
            SCALE_NUMERATOR as u8
        }
    }
}

#[inline]
pub(crate) fn superres_in_recode_allowed_core(
    superres_mode: aom_superres_mode,
    search_type: SUPERRES_AUTO_SEARCH_TYPE,
    frames_to_key: i32,
) -> bool {
    superres_mode == AOM_SUPERRES_AUTO
        && u32::from(search_type) != SUPERRES_AUTO_SOLO
        && frames_to_key > 1
}

#[inline]
pub(crate) fn get_energy_by_q2_thresh_core(
    update_type: FRAME_UPDATE_TYPE,
    frames_to_key: i32,
) -> f64 {
    if u32::from(update_type) == ARF_UPDATE {
        SUPERRES_ENERGY_BY_Q2_THRESH_ARFFRAME
    } else if u32::from(update_type) == KF_UPDATE {
        if frames_to_key <= 1 {
            SUPERRES_ENERGY_BY_Q2_THRESH_KEYFRAME_SOLO
        } else {
            SUPERRES_ENERGY_BY_Q2_THRESH_KEYFRAME
        }
    } else {
        c_assert!(
            false,
            c"0",
            c"upstream/aom/av1/encoder/superres_scale.c",
            124,
            c"get_energy_by_q2_thresh"
        );
        0.0
    }
}

#[inline]
pub(crate) fn select_superres_denom_from_q_energy(
    q: f64,
    energy: &[f64; 16],
    threshq: f64,
    threshp: f64,
) -> u8 {
    let tq = threshq * q * q;
    let tp = threshp * energy[1];
    let thresh = if tq < tp { tq } else { tp };
    let mut k = SCALE_NUMERATOR * 2;
    while k > SCALE_NUMERATOR {
        if energy[(k - 1) as usize] > thresh {
            break;
        }
        k -= 1;
    }
    (3 * SCALE_NUMERATOR - k) as u8
}

#[inline]
pub(crate) fn dimension_is_ok(orig_dim: i32, resized_dim: i32, denom: i32) -> bool {
    resized_dim * SCALE_NUMERATOR >= orig_dim * denom / 2
}

#[inline]
pub(crate) fn dimensions_are_ok(owidth: i32, rsz: &size_params_type) -> bool {
    dimension_is_ok(owidth, rsz.resize_width, i32::from(rsz.superres_denom))
}

/// Validates and adjusts random resize/superres scale combinations so total
/// horizontal downscaling stays within AV1's 2:1 limit.
pub(crate) fn validate_size_scales_core(
    resize_mode: RESIZE_MODE,
    superres_mode: aom_superres_mode,
    owidth: i32,
    oheight: i32,
    rsz: &mut size_params_type,
    mut calc_scaled_size: impl FnMut(&mut i32, &mut i32, i32),
) -> bool {
    if dimensions_are_ok(owidth, rsz) {
        return true;
    }
    let w_denom = (owidth * 8 + (rsz.resize_width >> 1)) / rsz.resize_width;
    let h_denom = (oheight * 8 + (rsz.resize_height >> 1)) / rsz.resize_height;
    let mut resize_denom = w_denom.max(h_denom);

    if u32::from(resize_mode) != RESIZE_RANDOM && superres_mode == AOM_SUPERRES_RANDOM {
        rsz.superres_denom = (2 * SCALE_NUMERATOR * SCALE_NUMERATOR / resize_denom) as u8;
        if !dimensions_are_ok(owidth, rsz) && i32::from(rsz.superres_denom) > SCALE_NUMERATOR {
            rsz.superres_denom = rsz.superres_denom.wrapping_sub(1);
        }
    } else if u32::from(resize_mode) == RESIZE_RANDOM && superres_mode != AOM_SUPERRES_RANDOM {
        resize_denom = 2 * SCALE_NUMERATOR * SCALE_NUMERATOR / i32::from(rsz.superres_denom);
        rsz.resize_width = owidth;
        rsz.resize_height = oheight;
        calc_scaled_size(&mut rsz.resize_width, &mut rsz.resize_height, resize_denom);
        if !dimensions_are_ok(owidth, rsz) && resize_denom > SCALE_NUMERATOR {
            resize_denom -= 1;
            rsz.resize_width = owidth;
            rsz.resize_height = oheight;
            calc_scaled_size(&mut rsz.resize_width, &mut rsz.resize_height, resize_denom);
        }
    } else if u32::from(resize_mode) == RESIZE_RANDOM && superres_mode == AOM_SUPERRES_RANDOM {
        loop {
            if resize_denom > i32::from(rsz.superres_denom) {
                resize_denom -= 1;
            } else {
                rsz.superres_denom = rsz.superres_denom.wrapping_sub(1);
            }
            rsz.resize_width = owidth;
            rsz.resize_height = oheight;
            calc_scaled_size(&mut rsz.resize_width, &mut rsz.resize_height, resize_denom);
            if !(!dimensions_are_ok(owidth, rsz)
                && (resize_denom > SCALE_NUMERATOR
                    || i32::from(rsz.superres_denom) > SCALE_NUMERATOR))
            {
                break;
            }
        }
    } else {
        return false;
    }

    dimensions_are_ok(owidth, rsz)
}

// SAFETY: `cpi` must point to a valid compressor whose `source` frame buffer
// has readable luma samples of dimensions `y_crop_width x y_crop_height` with
// `y_stride`, and `av1_fwd_txfm2d_16x4` must be initialized by RTCD.
// `av1_fwd_txfm2d_16x4` requires 16-byte alignment for its output `coeff`
// buffer (satisfied by `Aligned16`) and input `i16` buffer (`Aligned16` on the
// 8-bit path; `CONVERT_TO_SHORTPTR(y_buffer)` with 16-pixel horizontal stepping
// on the high-bitdepth path).
unsafe fn analyze_hor_freq(cpi: *const AV1_COMP, energy: &mut [f64; 16]) {
    let mut freq_energy = [0_u64; 16];
    let buf = &*(*cpi).source;
    let bd = (*cpi).td.mb.e_mbd.bd;
    let width = buf.c2rust_unnamed_1.c2rust_unnamed.y_crop_width;
    let height = buf.c2rust_unnamed_2.c2rust_unnamed.y_crop_height;
    let y_stride = buf.c2rust_unnamed_3.c2rust_unnamed.y_stride;
    let y_stride_isize = y_stride as isize;
    let y_buffer = buf.c2rust_unnamed_4.c2rust_unnamed.y_buffer;
    let mut coeff = crate::platform::Aligned16([0_i32; 64]);
    let mut n = 0_i32;
    let fwd_txfm = av1_fwd_txfm2d_16x4.expect("non-null function pointer");

    if buf.flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        let src16 = CONVERT_TO_SHORTPTR(y_buffer) as *const i16;
        let mut i = 0;
        while i < height - 4 {
            let mut j = 0;
            while j < width - 16 {
                let block_ptr = src16.offset(i as isize * y_stride_isize + j as isize);
                fwd_txfm(
                    block_ptr,
                    coeff.0.as_mut_ptr(),
                    y_stride,
                    H_DCT as TX_TYPE,
                    bd,
                );
                accumulate_hor_freq_energy(&coeff.0, bd, &mut freq_energy);
                n += 1;
                j += 16;
            }
            i += 4;
        }
    } else {
        c_assert!(
            bd == 8,
            c"bd == 8",
            c"upstream/aom/av1/encoder/superres_scale.c",
            46,
            c"analyze_hor_freq"
        );
        let mut src16 = crate::platform::Aligned16([0_i16; 64]);
        let mut i = 0;
        while i < height - 4 {
            let mut j = 0;
            while j < width - 16 {
                let r0 = core::slice::from_raw_parts(
                    y_buffer.offset(i as isize * y_stride_isize + j as isize),
                    16,
                );
                let r1 = core::slice::from_raw_parts(
                    y_buffer.offset((i + 1) as isize * y_stride_isize + j as isize),
                    16,
                );
                let r2 = core::slice::from_raw_parts(
                    y_buffer.offset((i + 2) as isize * y_stride_isize + j as isize),
                    16,
                );
                let r3 = core::slice::from_raw_parts(
                    y_buffer.offset((i + 3) as isize * y_stride_isize + j as isize),
                    16,
                );
                copy_4x16_u8_to_i16([r0, r1, r2, r3], &mut src16.0);
                fwd_txfm(
                    src16.0.as_ptr(),
                    coeff.0.as_mut_ptr(),
                    16,
                    H_DCT as TX_TYPE,
                    bd,
                );
                accumulate_hor_freq_energy(&coeff.0, 8, &mut freq_energy);
                n += 1;
                j += 16;
            }
            i += 4;
        }
    }

    finalize_hor_freq_energy(&freq_energy, n, energy);
}

// SAFETY: `cpi` must point to a valid `AV1_COMP` instance.
pub unsafe extern "C-unwind" fn av1_superres_in_recode_allowed(cpi: *const AV1_COMP) -> i32 {
    i32::from(superres_in_recode_allowed_core(
        (*cpi).oxcf.superres_cfg.superres_mode,
        (*cpi).sf.hl_sf.superres_auto_search_type,
        (*cpi).rc.frames_to_key,
    ))
}

// SAFETY: `cpi` must point to a valid `AV1_COMP` with initialized `ppi`,
// `source`, and `gf_frame_index` in bounds of `gf_group.update_type`.
unsafe fn get_superres_denom_for_qindex(
    cpi: *const AV1_COMP,
    qindex: i32,
    sr_kf: i32,
    sr_arf: i32,
) -> u8 {
    let update_type = (*(*cpi).ppi).gf_group.update_type[(*cpi).gf_frame_index as usize];
    if u32::from(update_type) != KF_UPDATE && u32::from(update_type) != ARF_UPDATE {
        return SCALE_NUMERATOR as u8;
    }
    if (u32::from(update_type) == KF_UPDATE && sr_kf == 0)
        || (u32::from(update_type) == ARF_UPDATE && sr_arf == 0)
    {
        return SCALE_NUMERATOR as u8;
    }

    let mut energy = [0.0_f64; 16];
    analyze_hor_freq(cpi, &mut energy);
    let energy_by_q2_thresh = get_energy_by_q2_thresh_core(update_type, (*cpi).rc.frames_to_key);
    let q = av1_convert_qindex_to_q(qindex, AOM_BITS_8);
    let mut denom = select_superres_denom_from_q_energy(
        q,
        &energy,
        energy_by_q2_thresh,
        SUPERRES_ENERGY_BY_AC_THRESH,
    ) as i32;

    if av1_superres_in_recode_allowed(cpi) != 0 {
        c_assert!(
            (*cpi).superres_mode != AOM_SUPERRES_NONE,
            c"cpi->superres_mode != AOM_SUPERRES_NONE",
            c"upstream/aom/av1/encoder/superres_scale.c",
            176,
            c"get_superres_denom_for_qindex"
        );
        denom = denom.max(SCALE_NUMERATOR + 1);
    }
    denom as u8
}

// SAFETY: `cpi` must point to a valid `AV1_COMP` with initialized `common.seq_params`,
// `ppi`, `source`, and rate-control state.
unsafe fn calculate_next_superres_scale(cpi: *mut AV1_COMP) -> u8 {
    if is_stat_generation_stage(cpi) != 0 {
        return SCALE_NUMERATOR as u8;
    }
    let superres_cfg_mode = (*cpi).oxcf.superres_cfg.superres_mode;
    let enable_superres = (*(*cpi).common.seq_params).enable_superres;
    let cpi_superres_mode = (*cpi).superres_mode;
    c_assert!(
        !(superres_cfg_mode != AOM_SUPERRES_NONE) || enable_superres != 0,
        c"IMPLIES(superres_cfg->superres_mode != AOM_SUPERRES_NONE, cpi->common.seq_params->enable_superres)",
        c"upstream/aom/av1/encoder/superres_scale.c",
        198,
        c"calculate_next_superres_scale"
    );
    c_assert!(
        enable_superres != 0 || superres_cfg_mode == AOM_SUPERRES_NONE,
        c"IMPLIES(!cpi->common.seq_params->enable_superres, superres_cfg->superres_mode == AOM_SUPERRES_NONE)",
        c"upstream/aom/av1/encoder/superres_scale.c",
        200,
        c"calculate_next_superres_scale"
    );
    c_assert!(
        !(superres_cfg_mode != AOM_SUPERRES_AUTO) || cpi_superres_mode == superres_cfg_mode,
        c"IMPLIES(superres_cfg->superres_mode != AOM_SUPERRES_AUTO, cpi->superres_mode == superres_cfg->superres_mode)",
        c"upstream/aom/av1/encoder/superres_scale.c",
        204,
        c"calculate_next_superres_scale"
    );

    let mut new_denom = SCALE_NUMERATOR as u8;
    let frm_w = (*cpi).oxcf.frm_dim_cfg.width;
    let frm_h = (*cpi).oxcf.frm_dim_cfg.height;
    let rc_mode = (*cpi).oxcf.rc_cfg.mode;

    match cpi_superres_mode {
        AOM_SUPERRES_NONE => {
            new_denom = SCALE_NUMERATOR as u8;
        }
        AOM_SUPERRES_FIXED => {
            new_denom = if u32::from((*cpi).common.current_frame.frame_type) == KEY_FRAME {
                (*cpi).oxcf.superres_cfg.superres_kf_scale_denominator
            } else {
                (*cpi).oxcf.superres_cfg.superres_scale_denominator
            };
        }
        AOM_SUPERRES_RANDOM => {
            new_denom = next_random_scale_denom(&SUPERRES_RANDOM_SEED);
        }
        AOM_SUPERRES_QTHRESH => {
            if !(*cpi).common.features.allow_screen_content_tools {
                if rc_mode == AOM_VBR || rc_mode == AOM_CQ {
                    av1_set_target_rate(cpi, frm_w, frm_h);
                }
                let mut bottom_index = 0;
                let mut top_index = 0;
                let q = av1_rc_pick_q_and_bounds(
                    cpi,
                    frm_w,
                    frm_h,
                    i32::from((*cpi).gf_frame_index),
                    &raw mut bottom_index,
                    &raw mut top_index,
                );
                let qthresh = if frame_is_intra_only(&raw mut (*cpi).common) != 0 {
                    (*cpi).oxcf.superres_cfg.superres_kf_qthresh
                } else {
                    (*cpi).oxcf.superres_cfg.superres_qthresh
                };
                new_denom = if q <= qthresh {
                    SCALE_NUMERATOR as u8
                } else {
                    get_superres_denom_for_qindex(cpi, q, 1, 1)
                };
            }
        }
        AOM_SUPERRES_AUTO => {
            if !(*cpi).common.features.allow_screen_content_tools {
                if rc_mode == AOM_VBR || rc_mode == AOM_CQ {
                    av1_set_target_rate(cpi, frm_w, frm_h);
                }
                let mut bottom_index = 0;
                let mut top_index = 0;
                let q = av1_rc_pick_q_and_bounds(
                    cpi,
                    frm_w,
                    frm_h,
                    i32::from((*cpi).gf_frame_index),
                    &raw mut bottom_index,
                    &raw mut top_index,
                );
                let sr_search_type = (*cpi).sf.hl_sf.superres_auto_search_type;
                let qthresh = if u32::from(sr_search_type) == SUPERRES_AUTO_SOLO {
                    128
                } else {
                    0
                };
                if q <= qthresh {
                    new_denom = SCALE_NUMERATOR as u8;
                } else if u32::from(sr_search_type) == SUPERRES_AUTO_ALL {
                    new_denom = if u32::from((*cpi).common.current_frame.frame_type) == KEY_FRAME {
                        (*cpi).oxcf.superres_cfg.superres_kf_scale_denominator
                    } else {
                        (*cpi).oxcf.superres_cfg.superres_scale_denominator
                    };
                } else {
                    new_denom = get_superres_denom_for_qindex(cpi, q, 1, 1);
                }
            }
        }
        _ => {
            c_assert!(
                false,
                c"0",
                c"upstream/aom/av1/encoder/superres_scale.c",
                267,
                c"calculate_next_superres_scale"
            );
        }
    }
    new_denom
}

// SAFETY: `cpi` must point to a valid `AV1_COMP` with initialized `ppi`,
// `common.seq_params`, and configuration fields.
unsafe fn calculate_next_size_params(cpi: *mut AV1_COMP) -> size_params_type {
    let frm_w = (*cpi).oxcf.frm_dim_cfg.width;
    let frm_h = (*cpi).oxcf.frm_dim_cfg.height;
    let mut rsz = size_params_type {
        resize_width: frm_w,
        resize_height: frm_h,
        superres_denom: SCALE_NUMERATOR as u8,
    };

    if has_no_stats_stage(cpi) != 0
        && (*(*cpi).ppi).use_svc != 0
        && ((*cpi).common.width != frm_w || (*cpi).common.height != frm_h)
    {
        rsz.resize_width = (*cpi).common.width;
        rsz.resize_height = (*cpi).common.height;
        return rsz;
    }
    if is_stat_generation_stage(cpi) != 0 {
        return rsz;
    }

    let pending_w = (*cpi).resize_pending_params.width;
    let pending_h = (*cpi).resize_pending_params.height;
    if pending_w != 0 && pending_h != 0 {
        rsz.resize_width = pending_w;
        rsz.resize_height = pending_h;
        (*cpi).resize_pending_params.width = 0;
        (*cpi).resize_pending_params.height = 0;
        if (*cpi).oxcf.superres_cfg.superres_mode == AOM_SUPERRES_NONE {
            return rsz;
        }
    } else {
        let resize_denom = calculate_next_resize_scale_core(
            is_stat_generation_stage(cpi) != 0,
            (*(*cpi).common.seq_params).reduced_still_picture_hdr != 0,
            (*cpi).oxcf.resize_cfg.resize_mode,
            (*cpi).common.current_frame.frame_type,
            (*cpi).oxcf.resize_cfg.resize_kf_scale_denominator,
            (*cpi).oxcf.resize_cfg.resize_scale_denominator,
            || next_random_scale_denom(&RESIZE_RANDOM_SEED),
        ) as i32;
        rsz.resize_width = frm_w;
        rsz.resize_height = frm_h;
        av1_calculate_scaled_size(
            &raw mut rsz.resize_width,
            &raw mut rsz.resize_height,
            resize_denom,
        );
    }

    rsz.superres_denom = calculate_next_superres_scale(cpi);
    let ok = validate_size_scales_core(
        (*cpi).oxcf.resize_cfg.resize_mode,
        (*cpi).superres_mode,
        frm_w,
        frm_h,
        &mut rsz,
        |w, h, denom| av1_calculate_scaled_size(w, h, denom),
    );
    if !ok {
        c_assert!(
            false,
            c"0 && \"Invalid scale parameters\"",
            c"upstream/aom/av1/encoder/superres_scale.c",
            372,
            c"calculate_next_size_params"
        );
    }
    rsz
}

// SAFETY: `cpi` must point to a valid `AV1_COMP` instance ready for frame-size setup.
pub unsafe extern "C-unwind" fn av1_setup_frame_size(cpi: *mut AV1_COMP) {
    let cm = &raw mut (*cpi).common;
    (*cm).superres_scale_denominator = SCALE_NUMERATOR as u8;
    let rsz = calculate_next_size_params(cpi);

    let mut encode_width = rsz.resize_width;
    let mut encode_height = rsz.resize_height;
    (*cm).superres_upscaled_width = encode_width;
    (*cm).superres_upscaled_height = encode_height;
    (*cm).superres_scale_denominator = rsz.superres_denom;
    av1_calculate_scaled_superres_size(
        &raw mut encode_width,
        &raw mut encode_height,
        i32::from(rsz.superres_denom),
    );
    av1_set_frame_size(cpi, encode_width, encode_height);

    c_assert!(
        av1_is_min_tile_width_satisfied(cm) != 0,
        c"av1_is_min_tile_width_satisfied(cm)",
        c"upstream/aom/av1/encoder/superres_scale.c",
        397,
        c"av1_setup_frame_size"
    );
}

// SAFETY: `cpi` must point to a valid `AV1_COMP` instance after encoding a
// superres-scaled frame, with `unscaled_source` (and `unscaled_last_source` if
// `last_source` is non-null) valid.
pub unsafe extern "C-unwind" fn av1_superres_post_encode(cpi: *mut AV1_COMP) {
    let cm = &raw mut (*cpi).common;
    c_assert!(
        (*cpi).oxcf.superres_cfg.enable_superres,
        c"cpi->oxcf.superres_cfg.enable_superres",
        c"upstream/aom/av1/encoder/superres_scale.c",
        403,
        c"av1_superres_post_encode"
    );
    c_assert!(
        is_lossless_requested(&raw mut (*cpi).oxcf.rc_cfg) == 0,
        c"!is_lossless_requested(&cpi->oxcf.rc_cfg)",
        c"upstream/aom/av1/encoder/superres_scale.c",
        404,
        c"av1_superres_post_encode"
    );
    c_assert!(
        !(*cm).features.all_lossless,
        c"!cm->features.all_lossless",
        c"upstream/aom/av1/encoder/superres_scale.c",
        405,
        c"av1_superres_post_encode"
    );

    av1_superres_upscale(cm, core::ptr::null_mut(), (*cpi).alloc_pyramid);
    if av1_resize_scaled(cm) == 0 {
        (*cpi).source = (*cpi).unscaled_source;
        if !(*cpi).last_source.is_null() {
            (*cpi).last_source = (*cpi).unscaled_last_source;
        }
    } else {
        c_assert!(
            (*(*cpi).unscaled_source)
                .c2rust_unnamed_1
                .c2rust_unnamed
                .y_crop_width
                != (*cm).superres_upscaled_width,
            c"cpi->unscaled_source->y_crop_width != cm->superres_upscaled_width",
            c"upstream/aom/av1/encoder/superres_scale.c",
            416,
            c"av1_superres_post_encode"
        );
        c_assert!(
            (*(*cpi).unscaled_source)
                .c2rust_unnamed_2
                .c2rust_unnamed
                .y_crop_height
                != (*cm).superres_upscaled_height,
            c"cpi->unscaled_source->y_crop_height != cm->superres_upscaled_height",
            c"upstream/aom/av1/encoder/superres_scale.c",
            417,
            c"av1_superres_post_encode"
        );
        (*cpi).source = realloc_and_scale_source(
            cpi,
            (*cm).superres_upscaled_width,
            (*cm).superres_upscaled_height,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hor_freq_energy_accumulates_and_computes_suffix_sums() {
        let mut coeff = [0_i32; 64];
        coeff[1] = 8;
        coeff[15] = 4;
        let mut freq_energy = [0_u64; 16];
        accumulate_hor_freq_energy(&coeff, 8, &mut freq_energy);
        // k=1: (64 + 2) >> 2 = 16; k=15: (16 + 2) >> 2 = 4
        assert_eq!(freq_energy[1], 16);
        assert_eq!(freq_energy[15], 4);

        let mut energy = [0.0_f64; 16];
        finalize_hor_freq_energy(&freq_energy, 2, &mut energy);
        assert_eq!(energy[15], 2.0);
        assert_eq!(energy[14], 2.0);
        assert_eq!(energy[1], 10.0);

        let mut empty_energy = [0.0_f64; 16];
        finalize_hor_freq_energy(&freq_energy, 0, &mut empty_energy);
        assert!(empty_energy[1..16].iter().all(|&e| e == 1e+20_f64));
    }

    #[test]
    fn superres_denom_selection_and_validation() {
        let mut energy = [0.0_f64; 16];
        // Reverse-cumulative energy descending with frequency k
        for k in 1..16 {
            energy[k] = (16 - k) as f64 * 10.0;
        }
        // High threshold -> max downscale denom (16)
        let d_high = select_superres_denom_from_q_energy(1000.0, &energy, 1.0, 1.0);
        assert_eq!(d_high, 16);
        // Zero threshold -> no superres downscale (denom 8)
        let d_zero = select_superres_denom_from_q_energy(0.0, &energy, 0.01, 0.2);
        assert_eq!(d_zero, 8);

        assert!(dimension_is_ok(1280, 640, 8));
        assert!(!dimension_is_ok(1280, 640, 16));

        // Adjust random superres_denom when resize is fixed
        let mut rsz = size_params_type {
            resize_width: 640,
            resize_height: 360,
            superres_denom: 16,
        };
        let ok = validate_size_scales_core(
            RESIZE_FIXED as RESIZE_MODE,
            AOM_SUPERRES_RANDOM,
            1280,
            720,
            &mut rsz,
            |w, h, denom| {
                *w = (*w * SCALE_NUMERATOR) / denom;
                *h = (*h * SCALE_NUMERATOR) / denom;
            },
        );
        assert!(ok);
        assert!(dimensions_are_ok(1280, &rsz));

        // Non-random invalid scale returns false
        let mut bad = size_params_type {
            resize_width: 640,
            resize_height: 360,
            superres_denom: 16,
        };
        assert!(!validate_size_scales_core(
            RESIZE_FIXED as RESIZE_MODE,
            AOM_SUPERRES_FIXED,
            1280,
            720,
            &mut bad,
            |_, _, _| {},
        ));
    }

    #[test]
    fn resize_scale_and_recode_helpers() {
        assert_eq!(
            calculate_next_resize_scale_core(
                false,
                false,
                RESIZE_FIXED as RESIZE_MODE,
                KEY_FRAME as FRAME_TYPE,
                12,
                10,
                || 9
            ),
            12
        );
        assert_eq!(
            calculate_next_resize_scale_core(
                false,
                true,
                RESIZE_FIXED as RESIZE_MODE,
                KEY_FRAME as FRAME_TYPE,
                12,
                10,
                || 9
            ),
            SCALE_NUMERATOR as u8
        );
        assert!(superres_in_recode_allowed_core(
            AOM_SUPERRES_AUTO,
            SUPERRES_AUTO_DUAL as SUPERRES_AUTO_SEARCH_TYPE,
            5
        ));
        assert!(!superres_in_recode_allowed_core(
            AOM_SUPERRES_AUTO,
            SUPERRES_AUTO_SOLO as SUPERRES_AUTO_SEARCH_TYPE,
            5
        ));
        assert_eq!(
            get_energy_by_q2_thresh_core(KF_UPDATE as FRAME_UPDATE_TYPE, 1),
            SUPERRES_ENERGY_BY_Q2_THRESH_KEYFRAME_SOLO
        );
        assert_eq!(
            get_energy_by_q2_thresh_core(ARF_UPDATE as FRAME_UPDATE_TYPE, 5),
            SUPERRES_ENERGY_BY_Q2_THRESH_ARFFRAME
        );
    }

    #[test]
    fn random_scale_denom_matches_lcg_rand16() {
        for &initial_seed in &[56789_u32, 34567_u32, 0_u32, 1_u32, u32::MAX] {
            let atomic_seed = AtomicU32::new(initial_seed);
            let mut ref_seed = initial_seed;
            for _ in 0..32 {
                let got = next_random_scale_denom(&atomic_seed);
                let expected = (unsafe { crate::av1::encoder::random::lcg_rand16(&mut ref_seed) }
                    .wrapping_rem(9)
                    .wrapping_add(8)) as u8;
                assert_eq!(got, expected);
                assert_eq!(atomic_seed.load(Ordering::Relaxed), ref_seed);
            }
        }
    }
}
