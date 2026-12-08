// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! Kernel weight owners from lib/jxl/convolve.h. Symmetric5 is translated in
//! `convolve_symmetric5`, SlowSymmetric3 and SlowSeparable5 in `convolve_slow`,
//! and Separable5 in `enc_convolve_separable5`.

/// The symmetric 3x3 kernel: d r d / r c r / d r d, each replicated 4x.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WeightsSymmetric3 {
    pub c: [f32; 4],
    pub r: [f32; 4],
    pub d: [f32; 4],
}

/// The lower-right quadrant of the symmetric 5x5 kernel, each replicated 4x:
/// c r R / r d L / R L D, in the source's field order.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[expect(
    non_snake_case,
    reason = "Retain the source's distinct R, D and L field names."
)]
pub struct WeightsSymmetric5 {
    pub c: [f32; 4],
    pub r: [f32; 4],
    pub R: [f32; 4],
    pub d: [f32; 4],
    pub D: [f32; 4],
    pub L: [f32; 4],
}

/// Symmetric 5x5 separable kernel weights: center, radius-1, radius-2, each
/// replicated 4x for LoadDup128 (`WeightsSeparable5` in `convolve.h`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WeightsSeparable5 {
    pub horz: [f32; 3 * 4],
    pub vert: [f32; 3 * 4],
}
