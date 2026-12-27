// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/utils.c.

//! Small functions that other modules share.

#![forbid(unsafe_code)]
#![warn(nonstandard_style, unused, clippy::all)]

use crate::types::*;

/// Rounds halves up, as the C source does everywhere.
#[inline]
pub(crate) fn round_half_up(value: f32) -> f32 {
    (value + 0.5).floor()
}

/// An empty vector for `capacity` elements. As in C, an allocation that fails is an
/// error of the caller and does not end the process.
pub(crate) fn vec_with_capacity<T>(capacity: usize) -> Result<Vec<T>, avifResult> {
    let mut vec = Vec::new();
    vec.try_reserve_exact(capacity)
        .map_err(|_| AVIF_RESULT_OUT_OF_MEMORY)?;
    Ok(vec)
}

/// A vector of zeros. As with [`vec_with_capacity`], an allocation can fail.
pub(crate) fn zeros<T: Copy + Default>(count: usize) -> Result<Vec<T>, avifResult> {
    let mut values = vec_with_capacity(count)?;
    values.resize(count, T::default());
    Ok(values)
}

/// Appends a value. As in `avifArrayPush`, an array has at most 2^31 elements, and an
/// allocation that fails is an error of the caller.
pub(crate) fn push<T>(vec: &mut Vec<T>, value: T) -> Result<&mut T, avifResult> {
    if vec.len() >= 1 << 31 || vec.try_reserve(1).is_err() {
        return Err(AVIF_RESULT_OUT_OF_MEMORY);
    }
    Ok(vec.push_mut(value))
}
