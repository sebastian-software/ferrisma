// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! NoiseParams storage/Clear/HasAny and constants from lib/jxl/noise.h.
//! Decoding/generation and scalar rendering live in dec_noise and stage_noise.
//! Encoder noise estimation remains separate. Source LUT storage is
//! indeterminate before assignment; safe native initialization adds zeroes.
pub const NUM_NOISE_POINTS: usize = 8;
pub const NOISE_PRECISION: f32 = 1024.0;
pub const NOISE_LUT_MAX: f32 = 1023.4999 / NOISE_PRECISION;
#[derive(Default)]
pub struct NoiseParams {
    pub lut: [f32; NUM_NOISE_POINTS],
}
impl NoiseParams {
    pub fn clear(&mut self) {
        self.lut.fill(0.0);
    }
    pub fn has_any(&self) -> bool {
        for value in self.lut {
            if value.abs() > 1e-3f32 {
                return true;
            }
        }
        false
    }
}

/// `IndexAndFrac` from `lib/jxl/noise.h`.
#[inline]
pub fn index_and_frac(x: f32) -> (i32, f32) {
    const SCALE_NUMERATOR: usize = NUM_NOISE_POINTS - 2;
    const SCALE: f32 = SCALE_NUMERATOR as f32 / 1.0f32;
    let scaled_x = if 0.0f32 < x * SCALE {
        x * SCALE
    } else {
        0.0f32
    };
    let mut floor_x = scaled_x.trunc();
    let mut frac_x = scaled_x - floor_x;
    if scaled_x >= (SCALE_NUMERATOR + 1) as f32 {
        floor_x = SCALE_NUMERATOR as f32;
        frac_x = 1.0f32;
    }
    (floor_x as i32, frac_x)
}

#[derive(Clone, Copy, Debug, Default)]
pub struct NoiseLevel {
    pub noise_level: f32,
    pub intensity: f32,
}
