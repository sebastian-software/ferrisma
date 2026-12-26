// Copyright 2022 Google LLC
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/reformat_libsharpyuv.c.

//! Converts RGB to 4:2:0 with SharpYUV.

#![warn(nonstandard_style, unused, unsafe_op_in_unsafe_fn, clippy::all)]

use core::ffi::{c_int, c_void};
use core::ptr;

use sharpyuv::{
    kSharpYuvRangeFull, kSharpYuvRangeLimited, SharpYuvColorSpace, SharpYuvComputeConversionMatrix,
    SharpYuvConversionMatrix, SharpYuvConvertWithOptions, SharpYuvOptions, SharpYuvOptionsInit,
    SharpYuvTransferFunctionType,
};

use crate::image::Header;
use crate::plane::{Channel, SamplesMut};
use crate::reformat::YuvModel;
use crate::rgb::{RgbRef, Samples};
use crate::types::*;

/// Writes the planes Y, U and V of an image with this header. They have no padding.
pub(crate) fn convert(
    rgb: &RgbRef,
    header: &Header,
    model: &YuvModel,
    planes: [&mut SamplesMut; 3],
) -> Result<(), avifResult> {
    const INTERNAL_ERROR: avifResult = AVIF_RESULT_INTERNAL_ERROR;

    let format = rgb.header.format;
    let [red, green, blue] = format.color_positions().ok_or(INTERNAL_ERROR)?;
    let (samples, sample_bytes, len) = match rgb.samples {
        Samples::U8(samples) => (samples.as_ptr(), 1, samples.len()),
        Samples::U16(samples) => (samples.as_ptr().cast(), 2, samples.len()),
    };
    let (width, height) = header.size();
    let [y, u, v] = planes;
    let sizes = [Channel::Y, Channel::U, Channel::V].map(|channel| header.plane_size(channel));
    let has_all_samples = [&*y, &*u, &*v]
        .into_iter()
        .zip(sizes)
        .all(|(plane, (width, height))| plane.len() >= width as usize * height as usize)
        && len >= rgb.stride * height as usize
        && rgb.stride >= rgb.header.row_samples();
    if rgb.header.size() != header.size() || !has_all_samples {
        return Err(INTERNAL_ERROR);
    }
    let to_int = |value: usize| c_int::try_from(value).map_err(|_| AVIF_RESULT_NOT_IMPLEMENTED);
    let rgb_stride = to_int(rgb.stride * sample_bytes)?;
    let y_stride = to_int(width as usize * header.sample_bytes())?;
    let uv_stride = to_int(sizes[1].0 as usize * header.sample_bytes())?;
    let (width, height) = (to_int(width as usize)?, to_int(height as usize)?);

    let [kr, _, kb] = model.coefficients;
    let color_space = SharpYuvColorSpace {
        kr,
        kb,
        bit_depth: header.depth as c_int,
        range: match header.color.range {
            AVIF_RANGE_LIMITED => kSharpYuvRangeLimited,
            _ => kSharpYuvRangeFull,
        },
    };
    let mut matrix = SharpYuvConversionMatrix {
        rgb_to_y: [0; 4],
        rgb_to_u: [0; 4],
        rgb_to_v: [0; 4],
    };
    let mut options = SharpYuvOptions {
        yuv_matrix: ptr::null(),
        transfer_type: 0,
    };
    // SAFETY: the functions read and write these structures. The matrix is valid until the
    // end of the conversion.
    unsafe {
        SharpYuvComputeConversionMatrix(&color_space, &mut matrix);
        SharpYuvOptionsInit(&matrix, &mut options);
    }
    if header.color.transfer != AVIF_TRANSFER_CHARACTERISTICS_UNSPECIFIED {
        options.transfer_type = SharpYuvTransferFunctionType::from(header.color.transfer);
    }
    // SAFETY: the pointers and strides are those of the samples, and the checks above make sure
    // that all rows are there. Samples of more than 8 bits are aligned.
    let is_converted = unsafe {
        let color = |position: usize| samples.add(position * sample_bytes).cast::<c_void>();
        SharpYuvConvertWithOptions(
            color(red),
            color(green),
            color(blue),
            (format.pixel_samples() * sample_bytes) as c_int,
            rgb_stride,
            rgb.header.depth as c_int,
            y.as_mut_ptr().cast(),
            y_stride,
            u.as_mut_ptr().cast(),
            uv_stride,
            v.as_mut_ptr().cast(),
            uv_stride,
            header.depth as c_int,
            width,
            height,
            &options,
        )
    };
    match is_converted {
        0 => Err(AVIF_RESULT_REFORMAT_FAILED),
        _ => Ok(()),
    }
}
