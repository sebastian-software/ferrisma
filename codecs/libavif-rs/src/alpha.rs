// Copyright 2020 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/alpha.c.

//! Alpha values, and colors that are multiplied with them.

#![forbid(unsafe_code)]
#![warn(nonstandard_style, unused, clippy::all)]

use crate::avif::ErrorCode;
use crate::plane::{SampleType, SamplesMut};
use crate::rgb::{RgbFormat, RgbMut};
use crate::utils::round_half_up;

/// What happens to colors that have an alpha value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AlphaChange {
    Multiply,
    Unmultiply,
}

impl AlphaChange {
    /// Changes colors from 0 to 1.
    pub fn apply(self, alpha: f32, colors: &mut [f32]) {
        if alpha == 0.0 {
            colors.fill(0.0);
        } else if alpha < 1.0 {
            for color in colors {
                *color = match self {
                    Self::Multiply => *color * alpha,
                    Self::Unmultiply => (*color / alpha).min(1.0),
                };
            }
        }
    }

    /// Changes a row of pixels with alpha.
    pub fn apply_to_row<T: SampleType>(self, row: &mut [T], format: RgbFormat, max: u32) {
        match format.channel_count() {
            4 => self.apply_to_pixels(row.as_chunks_mut::<4>().0, format, max),
            _ => self.apply_to_pixels(row.as_chunks_mut::<2>().0, format, max),
        }
    }

    fn apply_to_pixels<T: SampleType, const N: usize>(
        self,
        pixels: &mut [[T; N]],
        format: RgbFormat,
        max: u32,
    ) {
        let is_alpha_first = format.alpha_position() == Some(0);
        let max_float = max as f32;
        for pixel in pixels {
            let parts = match is_alpha_first {
                true => pixel.split_first_mut(),
                false => pixel.split_last_mut(),
            };
            let Some((alpha, colors)) = parts else { return };
            let alpha: u32 = (*alpha).into();
            if alpha >= max {
                continue;
            }
            let alpha_float = alpha as f32;
            for color in colors {
                let value: u32 = (*color).into();
                let value = value as f32;
                *color = T::from_float(match self {
                    _ if alpha == 0 => 0.0,
                    Self::Multiply => round_half_up(value * alpha_float / max_float),
                    Self::Unmultiply => {
                        round_half_up(value * max_float / alpha_float).min(max_float)
                    }
                });
            }
        }
    }

    /// Changes all pixels. They must have alpha.
    pub fn apply_to_image(self, rgb: RgbMut) -> Result<(), ErrorCode> {
        let header = rgb.header;
        if !header.format.has_alpha() {
            return Err(match self {
                Self::Multiply => ErrorCode::InvalidArgument,
                Self::Unmultiply => ErrorCode::ReformatFailed,
            });
        }
        let (format, max) = (header.format, header.max_value());
        match rgb.samples {
            SamplesMut::U8(samples) => header
                .rows_mut(samples, rgb.stride)
                .for_each(|row| self.apply_to_row(row, format, max)),
            SamplesMut::U16(samples) => header
                .rows_mut(samples, rgb.stride)
                .for_each(|row| self.apply_to_row(row, format, max)),
        }
        Ok(())
    }
}

/// An alpha value for a depth with another highest value.
#[inline]
pub(crate) fn change_depth(alpha: u32, max: u32, new_max: u32) -> u32 {
    if max == new_max {
        return alpha;
    }
    let alpha = alpha as f32 / max as f32;
    ((0.5 + alpha * new_max as f32) as u32).min(new_max)
}
