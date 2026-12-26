// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/reformat.c.

//! The numbers that both conversions between YUV and RGB need.

#![forbid(unsafe_code)]
#![warn(nonstandard_style, unused, clippy::all)]

use crate::colr::yuv_coefficients;
use crate::image::Header;
use crate::rgb::RgbHeader;
use crate::types::*;
use crate::utils::round_half_up;

/// How YUV and RGB depend on each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Matrix {
    /// With the factors for red, green and blue
    Coefficients,
    /// Y is green, U is blue, and V is red.
    Identity,
    Ycgco,
    /// YCgCo-Re or YCgCo-Ro, which are lossless with integers
    YcgcoInteger,
}

/// Converts the samples of a plane from and to floating-point numbers.
#[derive(Clone, Copy)]
pub(crate) struct Scale {
    /// The sample for 0
    pub bias: f32,
    /// How many samples there are from 0 to 1
    pub range: f32,
}

#[derive(Clone, Copy)]
pub(crate) struct YuvModel {
    pub matrix: Matrix,
    /// The factors for red, green and blue, or zeros for the other matrices
    pub coefficients: [f32; 3],
    pub luma: Scale,
    /// For the identity, this is the scale of luma.
    pub chroma: Scale,
    /// The highest value of a sample
    pub max: u32,
}

impl Scale {
    pub fn to_float(self, sample: u32) -> f32 {
        (sample as f32 - self.bias) / self.range
    }

    pub fn to_sample(self, value: f32, max: u32) -> u32 {
        let sample = round_half_up(value * self.range + self.bias);
        // The conversion to an integer makes zero from negative numbers.
        (sample as u32).min(max)
    }
}

impl YuvModel {
    /// `None` if there is no conversion between these images.
    pub fn new(image: &Header, rgb: &RgbHeader) -> Option<Self> {
        // The integers of YCgCo-R need more bits than RGB.
        let has_enough_bits = match image.color.matrix {
            AVIF_MATRIX_COEFFICIENTS_YCGCO_RE => image.depth == rgb.depth + 2,
            AVIF_MATRIX_COEFFICIENTS_YCGCO_RO => image.depth == rgb.depth + 1,
            _ => true,
        };
        Self::of_image(image).filter(|_| has_enough_bits && image.size() == rgb.size())
    }

    /// `None` if there is no conversion for this image.
    pub fn of_image(image: &Header) -> Option<Self> {
        let is_limited = image.color.range == AVIF_RANGE_LIMITED;
        let has_all_chroma = matches!(
            image.format,
            AVIF_PIXEL_FORMAT_YUV444 | AVIF_PIXEL_FORMAT_YUV400
        );
        let matrix = match image.color.matrix {
            AVIF_MATRIX_COEFFICIENTS_IDENTITY if has_all_chroma => Matrix::Identity,
            AVIF_MATRIX_COEFFICIENTS_YCGCO if !is_limited => Matrix::Ycgco,
            AVIF_MATRIX_COEFFICIENTS_YCGCO_RE | AVIF_MATRIX_COEFFICIENTS_YCGCO_RO
                if !is_limited =>
            {
                Matrix::YcgcoInteger
            }
            // The matrix 3 is reserved.
            3
            | AVIF_MATRIX_COEFFICIENTS_IDENTITY
            | AVIF_MATRIX_COEFFICIENTS_YCGCO
            | AVIF_MATRIX_COEFFICIENTS_BT2020_CL
            | AVIF_MATRIX_COEFFICIENTS_SMPTE2085
            | AVIF_MATRIX_COEFFICIENTS_CHROMA_DERIVED_CL
            | AVIF_MATRIX_COEFFICIENTS_ICTCP
            | AVIF_MATRIX_COEFFICIENTS_YCGCO_RE.. => return None,
            _ => Matrix::Coefficients,
        };
        if !matches!(image.depth, 8 | 10 | 12) || image.format == AVIF_PIXEL_FORMAT_NONE {
            return None;
        }

        let max = (1 << image.depth) - 1;
        let limited = |value: u32| (value << (image.depth - 8)) as f32;
        let (luma_bias, luma_range, chroma_range) = match is_limited {
            true => (limited(16), limited(219), limited(224)),
            false => (0.0, max as f32, max as f32),
        };
        let luma = Scale {
            bias: luma_bias,
            range: luma_range,
        };
        let chroma = Scale {
            bias: (1 << (image.depth - 1)) as f32,
            range: chroma_range,
        };
        Some(Self {
            matrix,
            coefficients: match matrix {
                Matrix::Coefficients => yuv_coefficients(image.color.matrix, image.color.primaries),
                _ => [0.0; 3],
            },
            luma,
            chroma: match matrix {
                Matrix::Identity => luma,
                _ => chroma,
            },
            max,
        })
    }
}
