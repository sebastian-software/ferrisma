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

// Ported from upstream/aom/av1/common/scale.c.

use crate::platform::c_assert;
use crate::types::*;

const SCALE_ROUND_SHIFT: i32 = REF_SCALE_SHIFT - SCALE_EXTRA_BITS;
const SCALE_ROUND_HALF: i64 = (1i64 << SCALE_ROUND_SHIFT) >> 1;

#[inline]
pub(crate) fn scaled_x(val: i32, sf: &scale_factors) -> i32 {
    let off = i64::from(sf.x_scale_fp - (1 << REF_SCALE_SHIFT)) * (1 << (SUBPEL_BITS - 1));
    let tval = i64::from(val) * i64::from(sf.x_scale_fp) + off;
    if tval < 0 {
        -((-tval + SCALE_ROUND_HALF) >> SCALE_ROUND_SHIFT) as i32
    } else {
        ((tval + SCALE_ROUND_HALF) >> SCALE_ROUND_SHIFT) as i32
    }
}

#[inline]
pub(crate) fn scaled_y(val: i32, sf: &scale_factors) -> i32 {
    let off = i64::from(sf.y_scale_fp - (1 << REF_SCALE_SHIFT)) * (1 << (SUBPEL_BITS - 1));
    let tval = i64::from(val) * i64::from(sf.y_scale_fp) + off;
    if tval < 0 {
        -((-tval + SCALE_ROUND_HALF) >> SCALE_ROUND_SHIFT) as i32
    } else {
        ((tval + SCALE_ROUND_HALF) >> SCALE_ROUND_SHIFT) as i32
    }
}

// SAFETY: caller guarantees `sf` points to an initialized `scale_factors`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_scaled_x(val: i32, sf: *const scale_factors) -> i32 {
    scaled_x(val, &*sf)
}

// SAFETY: caller guarantees `sf` points to an initialized `scale_factors`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_scaled_y(val: i32, sf: *const scale_factors) -> i32 {
    scaled_y(val, &*sf)
}

#[inline]
pub(crate) extern "C-unwind" fn valid_ref_frame_size(
    ref_width: i32,
    ref_height: i32,
    this_width: i32,
    this_height: i32,
) -> i32 {
    let rw = i64::from(ref_width);
    let rh = i64::from(ref_height);
    let tw = i64::from(this_width);
    let th = i64::from(this_height);
    i32::from(2 * tw >= rw && 2 * th >= rh && tw <= 16 * rw && th <= 16 * rh)
}

fn get_fixed_point_scale_factor(other_size: i32, this_size: i32) -> i32 {
    (((i64::from(other_size) << REF_SCALE_SHIFT) + i64::from(this_size / 2)) / i64::from(this_size))
        as i32
}

fn fixed_point_scale_to_coarse_point_scale(scale_fp: i32) -> i32 {
    (scale_fp + ((1 << (REF_SCALE_SHIFT - SCALE_SUBPEL_BITS)) >> 1))
        >> (REF_SCALE_SHIFT - SCALE_SUBPEL_BITS)
}

pub(crate) fn scale_mv(mvq4: MV, x: i32, y: i32, sf: &scale_factors) -> MV32 {
    let x_off_q4 = scaled_x(x << SUBPEL_BITS, sf);
    let y_off_q4 = scaled_y(y << SUBPEL_BITS, sf);
    MV32 {
        row: scaled_y((y << SUBPEL_BITS) + i32::from(mvq4.row), sf) - y_off_q4,
        col: scaled_x((x << SUBPEL_BITS) + i32::from(mvq4.col), sf) - x_off_q4,
    }
}

// SAFETY: caller guarantees `mvq4` and `sf` point to initialized `MV` and
// `scale_factors` structs.
pub unsafe extern "C-unwind" fn av1_scale_mv(
    mvq4: *const MV,
    x: i32,
    y: i32,
    sf: *const scale_factors,
) -> MV32 {
    scale_mv(*mvq4, x, y, &*sf)
}

pub(crate) fn setup_scale_factors_for_frame(
    sf: &mut scale_factors,
    other_w: i32,
    other_h: i32,
    this_w: i32,
    this_h: i32,
) {
    if valid_ref_frame_size(other_w, other_h, this_w, this_h) == 0 {
        sf.x_scale_fp = REF_INVALID_SCALE;
        sf.y_scale_fp = REF_INVALID_SCALE;
        return;
    }
    sf.x_scale_fp = get_fixed_point_scale_factor(other_w, this_w);
    sf.y_scale_fp = get_fixed_point_scale_factor(other_h, this_h);
    sf.x_step_q4 = fixed_point_scale_to_coarse_point_scale(sf.x_scale_fp);
    sf.y_step_q4 = fixed_point_scale_to_coarse_point_scale(sf.y_scale_fp);
}

// SAFETY: caller guarantees `sf` points to a valid writable `scale_factors`.
pub unsafe extern "C-unwind" fn av1_setup_scale_factors_for_frame(
    sf: *mut scale_factors,
    other_w: i32,
    other_h: i32,
    this_w: i32,
    this_h: i32,
) {
    setup_scale_factors_for_frame(&mut *sf, other_w, other_h, this_w, this_h);
}

#[inline]
pub(crate) fn is_valid_scale(sf: &scale_factors) -> bool {
    sf.x_scale_fp != REF_INVALID_SCALE && sf.y_scale_fp != REF_INVALID_SCALE
}

#[inline]
pub(crate) fn is_scaled(sf: &scale_factors) -> bool {
    is_valid_scale(sf) && (sf.x_scale_fp != REF_NO_SCALE || sf.y_scale_fp != REF_NO_SCALE)
}

// SAFETY: caller guarantees `sf` is non-null and points to an initialized
// `scale_factors`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_is_scaled(sf: *const scale_factors) -> i32 {
    c_assert!(
        !sf.is_null(),
        c"sf != NULL",
        c"upstream/aom/av1/common/scale.h",
        71,
        c"av1_is_scaled"
    );
    i32::from(is_scaled(&*sf))
}

// SAFETY: caller guarantees `sf` is non-null and points to an initialized
// `scale_factors`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_is_valid_scale(sf: *const scale_factors) -> i32 {
    c_assert!(
        !sf.is_null(),
        c"sf != NULL",
        c"upstream/aom/av1/common/scale.h",
        65,
        c"av1_is_valid_scale"
    );
    i32::from(is_valid_scale(&*sf))
}

#[inline]
pub(crate) extern "C-unwind" fn av1_unscaled_value(val: i32, _sf: *const scale_factors) -> i32 {
    val * (1 << SCALE_EXTRA_BITS)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zero_sf() -> scale_factors {
        scale_factors {
            x_scale_fp: 0,
            y_scale_fp: 0,
            x_step_q4: 0,
            y_step_q4: 0,
        }
    }

    #[test]
    fn valid_ref_frame_size_boundaries() {
        assert_eq!(valid_ref_frame_size(100, 100, 100, 100), 1);
        assert_eq!(valid_ref_frame_size(200, 200, 100, 100), 1); // exact 1/2x
        assert_eq!(valid_ref_frame_size(201, 200, 100, 100), 0); // < 1/2x
        assert_eq!(valid_ref_frame_size(100, 100, 1600, 1600), 1); // exact 16x
        assert_eq!(valid_ref_frame_size(100, 100, 1601, 1600), 0); // > 16x
    }

    #[test]
    fn scale_factors_and_mv_scaling() {
        let mut sf = zero_sf();
        setup_scale_factors_for_frame(&mut sf, 640, 480, 640, 480);
        assert_eq!(sf.x_scale_fp, REF_NO_SCALE);
        assert_eq!(sf.y_scale_fp, REF_NO_SCALE);
        assert_eq!(sf.x_step_q4, 1 << SCALE_SUBPEL_BITS);
        assert_eq!(sf.y_step_q4, 1 << SCALE_SUBPEL_BITS);
        assert!(is_valid_scale(&sf));
        assert!(!is_scaled(&sf));
        assert_eq!(scaled_x(16, &sf), 16 << SCALE_EXTRA_BITS);
        assert_eq!(scaled_y(-16, &sf), -(16 << SCALE_EXTRA_BITS));
        assert_eq!(av1_unscaled_value(7, &sf), 7 << SCALE_EXTRA_BITS);

        // 2:1 downscale (other=1280, this=640) -> scale_fp = 32768, step_q4 = 2048
        setup_scale_factors_for_frame(&mut sf, 1280, 960, 640, 480);
        assert_eq!(sf.x_scale_fp, 32768);
        assert_eq!(sf.y_scale_fp, 32768);
        assert_eq!(sf.x_step_q4, 2 << SCALE_SUBPEL_BITS);
        assert_eq!(sf.y_step_q4, 2 << SCALE_SUBPEL_BITS);
        assert!(is_valid_scale(&sf));
        assert!(is_scaled(&sf));

        let mv = MV { row: -8, col: 12 };
        let scaled = scale_mv(mv, 10, 20, &sf);
        assert_eq!(scaled.row, -16 << SCALE_EXTRA_BITS);
        assert_eq!(scaled.col, 24 << SCALE_EXTRA_BITS);

        // Invalid scale ratio
        setup_scale_factors_for_frame(&mut sf, 1000, 1000, 100, 100);
        assert_eq!(sf.x_scale_fp, REF_INVALID_SCALE);
        assert_eq!(sf.y_scale_fp, REF_INVALID_SCALE);
        assert!(!is_valid_scale(&sf));
        assert!(!is_scaled(&sf));
    }
}
