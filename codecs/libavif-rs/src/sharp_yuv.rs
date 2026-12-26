// Copyright 2022 Google LLC
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/reformat_libsharpyuv.c.

//! Converts RGB to 4:2:0 with SharpYUV, which the WebP port shares.

#![forbid(unsafe_code)]
#![warn(nonstandard_style, unused, clippy::all)]

use libsharpyuv_core::sharpyuv::{
    convert_with_access, scratch_lengths, Dsp, SampleAccess, Scratch, SharpYuvTransferFunctionType,
};
use libsharpyuv_core::sharpyuv_csp::{
    sharp_yuv_compute_conversion_matrix, SharpYuvColorSpace, SharpYuvRange,
};

use crate::image::Header;
use crate::plane::{Channel, SampleType, SamplesMut};
use crate::reformat::YuvModel;
use crate::rgb::{RgbRef, Samples};
use crate::types::*;
use crate::utils::zeros;

/// Writes the planes Y, U and V of a 4:2:0 image with this header. They have no padding.
pub(crate) fn convert(
    rgb: &RgbRef,
    header: &Header,
    model: &YuvModel,
    planes: [&mut SamplesMut; 3],
) -> Result<(), avifResult> {
    use SamplesMut::{U16, U8};

    let [y, u, v] = planes;
    match (&rgb.samples, y, u, v) {
        (Samples::U8(rgb_samples), U8(y), U8(u), U8(v)) => {
            convert_samples(rgb, rgb_samples, header, model, [y, u, v])
        }
        (Samples::U8(rgb_samples), U16(y), U16(u), U16(v)) => {
            convert_samples(rgb, rgb_samples, header, model, [y, u, v])
        }
        (Samples::U16(rgb_samples), U8(y), U8(u), U8(v)) => {
            convert_samples(rgb, rgb_samples, header, model, [y, u, v])
        }
        (Samples::U16(rgb_samples), U16(y), U16(u), U16(v)) => {
            convert_samples(rgb, rgb_samples, header, model, [y, u, v])
        }
        _ => Err(AVIF_RESULT_INTERNAL_ERROR),
    }
}

fn convert_samples<S: SampleType, D: SampleType>(
    rgb: &RgbRef,
    samples: &[S],
    header: &Header,
    model: &YuvModel,
    planes: [&mut [D]; 3],
) -> Result<(), avifResult> {
    const INTERNAL_ERROR: avifResult = AVIF_RESULT_INTERNAL_ERROR;

    let format = rgb.header.format;
    let [red, green, blue] = format.color_positions().ok_or(INTERNAL_ERROR)?;
    let (width, height) = header.size();
    let sizes = [Channel::Y, Channel::U, Channel::V].map(|channel| header.plane_size(channel));
    let is_plane = |(plane, (width, height)): (&&mut [D], (u32, u32))| {
        plane.len() >= width as usize * height as usize
    };
    let rgb_len = rgb.stride.checked_mul(height as usize);
    let is_valid = header.format == AVIF_PIXEL_FORMAT_YUV420
        && matches!(header.depth, 8 | 10 | 12)
        && (size_of::<D>() == 2) == (header.depth > 8)
        && planes.iter().zip(sizes).all(is_plane)
        && rgb.header.size() == header.size()
        && width != 0
        && height != 0
        && matches!(rgb.header.depth, 8 | 10 | 12 | 16)
        && (size_of::<S>() == 2) == (rgb.header.depth > 8)
        && rgb.stride >= rgb.header.row_samples()
        && rgb_len.is_some_and(|len| samples.len() >= len);
    if !is_valid {
        return Err(INTERNAL_ERROR);
    }
    if width.max(height) >= i32::MAX as u32 {
        return Err(AVIF_RESULT_NOT_IMPLEMENTED);
    }

    let [kr, _, kb] = model.coefficients;
    let matrix = sharp_yuv_compute_conversion_matrix(&SharpYuvColorSpace {
        kr,
        kb,
        bit_depth: header.depth as i32,
        range: match header.color.range {
            AVIF_RANGE_LIMITED => SharpYuvRange::kSharpYuvRangeLimited,
            _ => SharpYuvRange::kSharpYuvRangeFull,
        },
    });
    let transfer = match header.color.transfer {
        AVIF_TRANSFER_CHARACTERISTICS_UNSPECIFIED => {
            SharpYuvTransferFunctionType::kSharpYuvTransferFunctionSrgb
        }
        transfer => SharpYuvTransferFunctionType(transfer.into()),
    };

    let (width, height) = (width as usize, height as usize);
    let lengths = scratch_lengths(width, height);
    let is_converted = convert_with_access(
        &mut Access {
            rgb: [red, green, blue].map(|position| &samples[position..]),
            rgb_stride: rgb.stride,
            pixel_samples: format.pixel_samples(),
            planes,
            widths: sizes.map(|(width, _)| width as usize),
        },
        Scratch {
            tmp_buffer: &mut zeros(lengths[0])?,
            best_y_base: &mut zeros(lengths[1])?,
            target_y_base: &mut zeros(lengths[2])?,
            best_rgb_y: &mut zeros(lengths[3])?,
            best_uv_base: &mut zeros(lengths[4])?,
            target_uv_base: &mut zeros(lengths[5])?,
            best_rgb_uv: &mut zeros(lengths[6])?,
        },
        Dsp::SCALAR,
        rgb.header.depth as i32,
        header.depth as i32,
        width,
        height,
        &matrix,
        transfer,
    );
    match is_converted {
        true => Ok(()),
        false => Err(AVIF_RESULT_REFORMAT_FAILED),
    }
}

/// How SharpYUV reads and writes samples
struct Access<'a, S, D> {
    /// Red, green and blue, each from its first sample on
    rgb: [&'a [S]; 3],
    rgb_stride: usize,
    pixel_samples: usize,
    planes: [&'a mut [D]; 3],
    widths: [usize; 3],
}

impl<S: SampleType, D: SampleType> SampleAccess for Access<'_, S, D> {
    #[inline]
    fn read(&self, channel: usize, row: usize, column: usize, _: i32) -> u16 {
        let sample = self.rgb[channel][row * self.rgb_stride + column * self.pixel_samples];
        sample.into() as u16
    }

    #[inline]
    fn write(&mut self, plane: usize, row: usize, column: usize, value: u16, _: i32) {
        self.planes[plane][row * self.widths[plane] + column] = D::from_level(value.into());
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
