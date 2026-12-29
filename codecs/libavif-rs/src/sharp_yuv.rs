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

use crate::avif::ErrorCode;
use crate::colr::{TransferCharacteristics, YuvRange};
use crate::image::{Header, PixelFormat};
use crate::plane::{Channel, SampleType, SamplesMut};
use crate::reformat::YuvModel;
use crate::rgb::{RgbRef, Samples};
use crate::utils::zeros;

/// Writes the planes Y, U and V of a 4:2:0 image with this header. They have no padding.
pub(crate) fn convert(
    rgb: &RgbRef,
    header: &Header,
    model: &YuvModel,
    planes: [&mut SamplesMut; 3],
) -> Result<(), ErrorCode> {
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
        _ => Err(ErrorCode::InternalError),
    }
}

fn convert_samples<S: SampleType, D: SampleType>(
    rgb: &RgbRef,
    samples: &[S],
    header: &Header,
    model: &YuvModel,
    planes: [&mut [D]; 3],
) -> Result<(), ErrorCode> {
    const INTERNAL_ERROR: ErrorCode = ErrorCode::InternalError;

    let format = rgb.header.format;
    let [red, green, blue] = format.color_positions().ok_or(INTERNAL_ERROR)?;
    let (width, height) = header.size();
    let sizes = [Channel::Y, Channel::U, Channel::V].map(|channel| header.plane_size(channel));
    let is_plane = |(plane, (width, height)): (&&mut [D], (u32, u32))| {
        plane.len() >= width as usize * height as usize
    };
    let rgb_len = rgb.stride.checked_mul(height as usize);
    let is_valid = header.format == PixelFormat::Yuv420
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
    // C also has a limit for the bytes of a row, because it is an `int` for SharpYUV.
    if width.max(height) >= i32::MAX as u32 {
        return Err(ErrorCode::NotImplemented);
    }

    let [kr, _, kb] = model.coefficients;
    let matrix = sharp_yuv_compute_conversion_matrix(&SharpYuvColorSpace {
        kr,
        kb,
        bit_depth: header.depth as i32,
        range: match header.color.range {
            YuvRange::Limited => SharpYuvRange::kSharpYuvRangeLimited,
            YuvRange::Full => SharpYuvRange::kSharpYuvRangeFull,
        },
    });
    let transfer = match header.color.transfer {
        TransferCharacteristics::UNSPECIFIED => {
            SharpYuvTransferFunctionType::kSharpYuvTransferFunctionSrgb
        }
        TransferCharacteristics(code @ (1 | 4..=18)) => SharpYuvTransferFunctionType(code.into()),
        // C stops with its asserts, and makes a wrong picture without them.
        _ => return Err(ErrorCode::NotImplemented),
    };

    let (width, height) = (width as usize, height as usize);
    let lengths = scratch_lengths(width, height);
    let is_converted = convert_with_access(
        &mut Access {
            rgb: [red, green, blue].map(|position| &samples[position..]),
            rgb_stride: rgb.stride,
            rgb_max: rgb.header.max_value() as u16,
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
        false => Err(ErrorCode::ReformatFailed),
    }
}

/// How SharpYUV reads and writes samples
struct Access<'a, S, D> {
    /// Red, green and blue, each from its first sample on
    rgb: [&'a [S]; 3],
    rgb_stride: usize,
    rgb_max: u16,
    pixel_samples: usize,
    planes: [&'a mut [D]; 3],
    widths: [usize; 3],
}

impl<S: SampleType, D: SampleType> SampleAccess for Access<'_, S, D> {
    #[inline]
    fn read(&self, channel: usize, row: usize, column: usize, _: i32) -> u16 {
        let sample = self.rgb[channel][row * self.rgb_stride + column * self.pixel_samples];
        // With larger samples, C reads behind its tables.
        (sample.into() as u16).min(self.rgb_max)
    }

    #[inline]
    fn write(&mut self, plane: usize, row: usize, column: usize, value: u16, _: i32) {
        self.planes[plane][row * self.widths[plane] + column] = D::from_level(value.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boxes::Nclx;
    use crate::image::Image;
    use crate::rgb::{ChromaDownsampling, ChromaUpsampling, RgbFormat, RgbHeader};

    /// Converts one color with 10 bits.
    fn convert_color(sample: u16, transfer: u16) -> Result<Vec<u16>, ErrorCode> {
        let image = Image::new(2, 2, 10, PixelFormat::Yuv420);
        let color = Nclx {
            transfer: TransferCharacteristics(transfer),
            ..image.color
        };
        let header = Header { color, ..*image };
        let gray = Image::new(1, 1, 10, PixelFormat::Yuv400);
        let rgb = RgbRef {
            header: RgbHeader {
                depth: 10,
                ..HEADER
            },
            samples: Samples::U16(&[sample; 12]),
            stride: 6,
        };
        let (mut y, mut u, mut v) = ([0; 4], [0; 1], [0; 1]);
        let planes = [
            &mut SamplesMut::U16(&mut y),
            &mut SamplesMut::U16(&mut u),
            &mut SamplesMut::U16(&mut v),
        ];
        convert(&rgb, &header, &YuvModel::of_image(&gray).unwrap(), planes)?;
        Ok([&y[..], &u, &v].concat())
    }

    #[test]
    fn samples_that_are_too_large_are_the_largest() {
        for transfer in [2, 8, 16] {
            let white = convert_color(1023, transfer).unwrap();
            for sample in [1024, 4099, 16383, u16::MAX] {
                assert_eq!(convert_color(sample, transfer).as_ref(), Ok(&white));
            }
        }
    }

    #[test]
    fn unknown_transfer_functions_are_not_supported() {
        for transfer in 0..=300 {
            let is_known = matches!(transfer, 1 | 2 | 4..=18);
            let expected = match is_known {
                true => None,
                false => Some(ErrorCode::NotImplemented),
            };
            assert_eq!(convert_color(500, transfer).err(), expected, "{transfer}");
        }
    }

    const HEADER: RgbHeader = RgbHeader {
        width: 2,
        height: 2,
        depth: 8,
        format: RgbFormat::Rgb,
        upsampling: ChromaUpsampling::Automatic,
        downsampling: ChromaDownsampling::SharpYuv,
        ignore_alpha: false,
        is_premultiplied: false,
        is_float: false,
        max_threads: 1,
    };

    #[test]
    fn samples_have_to_match_the_header() {
        const REFUSED: Result<(), ErrorCode> = Err(ErrorCode::InternalError);

        // Converts gray pixels with 8 bits. All planes have the space for a 4:2:0 image.
        let convert = |size: (u32, u32), depth, format, rgb_depth, stride| {
            let image = Image::new(size.0, size.1, depth, format);
            let gray = Image::new(1, 1, 8, PixelFormat::Yuv400);
            let rgb = RgbRef {
                header: RgbHeader {
                    width: size.0,
                    height: size.1,
                    depth: rgb_depth,
                    ..HEADER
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
        const YUV420: PixelFormat = PixelFormat::Yuv420;
        assert_eq!(convert((2, 2), 8, YUV420, 8, 6), Ok(()));
        assert_eq!(convert((2, 2), 10, YUV420, 8, 6), REFUSED);
        assert_eq!(convert((2, 2), 8, YUV420, 10, 6), REFUSED);
        assert_eq!(convert((0, 2), 8, YUV420, 8, 6), REFUSED);
        assert_eq!(convert((2, 0), 8, YUV420, 8, 6), REFUSED);
        assert_eq!(convert((2, 2), 8, YUV420, 8, 5), REFUSED);
        assert_eq!(convert((2, 2), 8, YUV420, 8, 1 << 63), REFUSED);
        assert_eq!(convert((4, 2), 8, YUV420, 8, 12), REFUSED);
        for format in [PixelFormat::Yuv400, PixelFormat::Yuv444] {
            assert_eq!(convert((2, 2), 8, format, 8, 6), REFUSED);
        }
    }
}
