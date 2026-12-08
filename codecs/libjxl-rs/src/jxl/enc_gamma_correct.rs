// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! sRGB transfer helpers from lib/jxl/enc_gamma_correct.h, used by
//! `enc_comparator.rs`.

use super::base::float::mul_add_f64;

/// `Srgb8ToLinearDirect`: values in `[0, 1]`.
#[inline]
pub fn srgb8_to_linear_direct(srgb: f64) -> f64 {
    if srgb <= 0.0 {
        return 0.0;
    }
    if srgb <= 0.04045 {
        return srgb / 12.92;
    }
    if srgb >= 1.0 {
        return 1.0;
    }
    ((srgb + 0.055) / 1.055).powf(2.4)
}

/// `LinearToSrgb8Direct`: values in `[0, 1]`.
#[inline]
pub fn linear_to_srgb8_direct(linear: f64) -> f64 {
    if linear <= 0.0 {
        return 0.0;
    }
    if linear >= 1.0 {
        return 1.0;
    }
    if linear <= 0.0031308 {
        return linear * 12.92;
    }
    mul_add_f64(linear.powf(1.0 / 2.4), 1.055, -0.055)
}
