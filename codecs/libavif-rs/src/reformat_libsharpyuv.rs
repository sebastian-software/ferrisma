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

/// Writes the planes Y, U and V of a 4:2:0 image with this header. They have no padding.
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
    let has_len = |len: usize, stride: usize, height: u32| {
        let needed = stride.checked_mul(height as usize);
        needed.is_some_and(|needed| len >= needed)
    };
    let is_plane = |(plane, (width, height)): (&SamplesMut, (u32, u32))| {
        matches!(plane, SamplesMut::U16(_)) == (header.depth > 8)
            && has_len(plane.len(), width as usize, height)
    };
    let is_valid = header.format == AVIF_PIXEL_FORMAT_YUV420
        && matches!(header.depth, 8 | 10 | 12)
        && [&*y, &*u, &*v].into_iter().zip(sizes).all(is_plane)
        && rgb.header.size() == header.size()
        && width != 0
        && height != 0
        && (sample_bytes == 2) == (rgb.header.depth > 8)
        && rgb.stride >= rgb.header.row_samples()
        && has_len(len, rgb.stride, height);
    if !is_valid {
        return Err(INTERNAL_ERROR);
    }
    let to_int = |value: usize| c_int::try_from(value).map_err(|_| AVIF_RESULT_NOT_IMPLEMENTED);
    let rgb_stride = to_int(rgb.stride.saturating_mul(sample_bytes))?;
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
    // SAFETY: the pointers and strides are those of the samples. The checks above make sure that
    // no size is zero, that all rows are there, and that the type of the samples has the depth.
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::Image;
    use crate::rgb::{ChromaDownsampling, ChromaUpsampling, RgbFormat, RgbHeader};

    #[test]
    fn samples_have_to_match_the_header() {
        const REFUSED: Result<(), avifResult> = Err(AVIF_RESULT_INTERNAL_ERROR);

        // Converts gray pixels with 8 bits. All planes have the space for a 4:2:0 image.
        let convert = |size: (u32, u32), depth, format, rgb_depth, stride| {
            let image = Image::new(size.0, size.1, depth, format);
            let gray = Image::new(1, 1, 8, AVIF_PIXEL_FORMAT_YUV400);
            let rgb = RgbRef {
                header: RgbHeader {
                    width: size.0,
                    height: size.1,
                    depth: rgb_depth,
                    format: RgbFormat::Rgb,
                    upsampling: ChromaUpsampling::Automatic,
                    downsampling: ChromaDownsampling::SharpYuv,
                    ignore_alpha: false,
                    is_premultiplied: false,
                    is_float: false,
                    max_threads: 1,
                },
                samples: Samples::U8(&[100; 12]),
                stride,
            };
            let (y, u, v) = (&mut [0; 4], &mut [0; 1], &mut [0; 1]);
            convert(
                &rgb,
                &image,
                &YuvModel::of_image(&gray).unwrap(),
                [
                    &mut SamplesMut::U8(y),
                    &mut SamplesMut::U8(u),
                    &mut SamplesMut::U8(v),
                ],
            )
        };
        const YUV420: avifPixelFormat = AVIF_PIXEL_FORMAT_YUV420;
        assert_eq!(convert((2, 2), 8, YUV420, 8, 6), Ok(()));
        assert_eq!(convert((2, 2), 10, YUV420, 8, 6), REFUSED);
        assert_eq!(convert((2, 2), 8, YUV420, 10, 6), REFUSED);
        assert_eq!(convert((0, 2), 8, YUV420, 8, 6), REFUSED);
        assert_eq!(convert((2, 0), 8, YUV420, 8, 6), REFUSED);
        assert_eq!(convert((2, 2), 8, YUV420, 8, 5), REFUSED);
        assert_eq!(convert((2, 2), 8, YUV420, 8, 1 << 63), REFUSED);
        assert_eq!(convert((4, 2), 8, YUV420, 8, 12), REFUSED);
        for format in [AVIF_PIXEL_FORMAT_YUV400, AVIF_PIXEL_FORMAT_YUV444] {
            assert_eq!(convert((2, 2), 8, format, 8, 6), REFUSED);
        }
    }
}
