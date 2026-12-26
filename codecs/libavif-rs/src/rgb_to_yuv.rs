// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/reformat.c.

//! Converts RGB or gray to the planes of an image.

#![forbid(unsafe_code)]
#![warn(nonstandard_style, unused, clippy::all)]

use crate::alpha::{change_depth, AlphaChange};
use crate::image::Header;
use crate::plane::{SampleType, SamplesMut};
use crate::reformat::{Matrix, YuvModel};
use crate::reformat_libsharpyuv;
use crate::rgb::{ChromaDownsampling, RgbFormat, RgbHeader, RgbRef, Samples};
use crate::types::*;
use crate::utils::{round_half_up, vec_with_capacity};

/// The planes that [`convert`] writes, if it supports the images.
pub(crate) fn needed_planes(
    image: &Header,
    rgb: &RgbHeader,
) -> Result<avifPlanesFlags, avifResult> {
    model(image, rgb)?;
    Ok(match rgb.used_alpha_position() {
        Some(_) => AVIF_PLANES_ALL,
        None => AVIF_PLANES_YUV,
    })
}

fn model(image: &Header, rgb: &RgbHeader) -> Result<YuvModel, avifResult> {
    let model = YuvModel::new(image, rgb).filter(|_| rgb.format != RgbFormat::Rgb565);
    let model = model.ok_or(AVIF_RESULT_REFORMAT_FAILED)?;
    match rgb.is_float {
        true => Err(AVIF_RESULT_NOT_IMPLEMENTED),
        false => Ok(model),
    }
}

/// Converts `rgb` to the planes of an image with this header. They have no padding.
///
/// The [needed planes](needed_planes) must be there. If there is a plane for alpha and `rgb`
/// has none, the plane becomes opaque.
pub(crate) fn convert(
    rgb: &RgbRef,
    header: &Header,
    planes: &mut [Option<SamplesMut>; 4],
) -> Result<(), avifResult> {
    let model = model(header, &rgb.header)?;
    let is_sharp = rgb.header.downsampling == ChromaDownsampling::SharpYuv
        && header.format == AVIF_PIXEL_FORMAT_YUV420
        && !rgb.header.format.is_gray();
    if is_sharp {
        let [Some(y), Some(u), Some(v), _] = planes else {
            return Err(AVIF_RESULT_INTERNAL_ERROR);
        };
        reformat_libsharpyuv::convert(rgb, header, &model, [y, u, v])?;
    }
    let converter = Converter {
        rgb: rgb.header,
        stride: rgb.stride,
        header,
        model,
        alpha_change: match (rgb.header.is_premultiplied, header.is_premultiplied) {
            _ if rgb.header.used_alpha_position().is_none() => None,
            (false, true) => Some(AlphaChange::Multiply),
            (true, false) => Some(AlphaChange::Unmultiply),
            _ => None,
        },
        has_colors: is_sharp,
    };
    match rgb.samples {
        Samples::U8(samples) => converter.run_with(samples, planes),
        Samples::U16(samples) => converter.run_with(samples, planes),
    }
}

struct Converter<'a> {
    rgb: RgbHeader,
    stride: usize,
    header: &'a Header,
    model: YuvModel,
    alpha_change: Option<AlphaChange>,
    /// Whether the planes with color are already written
    has_colors: bool,
}

/// The sum of the chroma of the pixels that share a sample
#[derive(Clone, Copy, Default)]
struct ChromaSum {
    u: f32,
    v: f32,
}

impl Converter<'_> {
    fn run_with<S: SampleType>(
        &self,
        samples: &[S],
        planes: &mut [Option<SamplesMut>; 4],
    ) -> Result<(), avifResult> {
        let is_wide = self.header.sample_bytes() == 2;
        if is_wide {
            let planes = planes.each_mut().map(|plane| match plane {
                Some(SamplesMut::U16(samples)) => Some(&mut **samples),
                _ => None,
            });
            self.run(samples, planes)
        } else {
            let planes = planes.each_mut().map(|plane| match plane {
                Some(SamplesMut::U8(samples)) => Some(&mut **samples),
                _ => None,
            });
            self.run(samples, planes)
        }
    }

    fn run<S: SampleType, D: SampleType>(
        &self,
        samples: &[S],
        [y, u, v, alpha]: [Option<&mut [D]>; 4],
    ) -> Result<(), avifResult> {
        const NO_PLANE: avifResult = AVIF_RESULT_INTERNAL_ERROR;

        if let Some(alpha) = alpha {
            self.convert_alpha(samples, alpha);
        }
        if self.has_colors {
            return Ok(());
        }
        let y = y.ok_or(NO_PLANE)?;
        if let Some(position) = self.rgb.format.gray_position() {
            self.convert_gray(samples, y, position);
            for plane in [u, v].into_iter().flatten() {
                plane.fill(D::from_level(1 << (self.header.depth - 1)));
            }
            return Ok(());
        }
        let positions = self.rgb.format.color_positions().ok_or(NO_PLANE)?;
        let chroma = match self.header.format {
            AVIF_PIXEL_FORMAT_YUV400 => None,
            _ => Some(u.zip(v).ok_or(NO_PLANE)?),
        };
        match self.rgb.format.pixel_samples() {
            3 => self.convert_colors::<S, D, 3>(samples, y, chroma, positions),
            _ => self.convert_colors::<S, D, 4>(samples, y, chroma, positions),
        }
    }

    fn convert_alpha<S: SampleType, D: SampleType>(&self, samples: &[S], alpha: &mut [D]) {
        let Some(position) = self.rgb.used_alpha_position() else {
            alpha.fill(D::from_level(self.model.max));
            return;
        };
        let max = self.rgb.max_value();
        let rows = self.rgb.rows(samples, self.stride);
        for (row, alpha) in rows.zip(alpha.chunks_exact_mut(self.header.width as usize)) {
            let pixels = row.chunks_exact(self.rgb.format.pixel_samples());
            for (pixel, alpha) in pixels.zip(alpha) {
                let value = change_depth(pixel[position].into(), max, self.model.max);
                *alpha = D::from_level(value);
            }
        }
    }

    fn convert_gray<S: SampleType, D: SampleType>(
        &self,
        samples: &[S],
        luma: &mut [D],
        position: usize,
    ) {
        let max = self.rgb.max_value() as f32;
        let alpha = self.change_with_position();
        let rows = self.rgb.rows(samples, self.stride);
        for (row, luma) in rows.zip(luma.chunks_exact_mut(self.header.width as usize)) {
            let pixels = row.chunks_exact(self.rgb.format.pixel_samples());
            for (pixel, luma) in pixels.zip(luma) {
                let mut gray = [pixel[position].into() as f32 / max];
                if let Some((change, position)) = alpha {
                    change.apply(pixel[position].into() as f32 / max, &mut gray);
                }
                *luma = D::from_level(self.model.luma.to_sample(gray[0], self.model.max));
            }
        }
    }

    /// Converts pixels with `N` samples.
    fn convert_colors<S: SampleType, D: SampleType, const N: usize>(
        &self,
        samples: &[S],
        luma: &mut [D],
        mut chroma: Option<(&mut [D], &mut [D])>,
        positions: [usize; 3],
    ) -> Result<(), avifResult> {
        let max = self.rgb.max_value() as f32;
        let alpha = self.change_with_position();
        let width = self.header.width as usize;
        let (shift_x, shift_y) = self.header.chroma_shift();
        let chroma_width = width.div_ceil(1 << shift_x);
        // One pixel for each sample needs no sums.
        let has_sums = chroma.is_some() && shift_x != 0;
        let mut sums = vec_with_capacity(if has_sums { chroma_width } else { 0 })?;
        sums.resize(
            if has_sums { chroma_width } else { 0 },
            ChromaSum::default(),
        );

        let last_row = self.header.height as usize - 1;
        let rows = self.rgb.rows(samples, self.stride);
        for (y, (row, luma)) in rows.zip(luma.chunks_exact_mut(width)).enumerate() {
            let pixels = row.as_chunks::<N>().0;
            let to_yuv = |pixel: &[S; N]| {
                let mut colors = positions.map(|position| pixel[position].into() as f32 / max);
                if let Some((change, position)) = alpha {
                    change.apply(pixel[position].into() as f32 / max, &mut colors);
                }
                self.to_yuv(colors)
            };
            let to_luma = |y| D::from_level(self.model.luma.to_sample(y, self.model.max));
            let to_chroma = |c| D::from_level(self.model.chroma.to_sample(c, self.model.max));

            let start = (y >> shift_y) * chroma_width;
            let Some((u_plane, v_plane)) = &mut chroma else {
                for (pixel, luma) in pixels.iter().zip(luma) {
                    *luma = to_luma(to_yuv(pixel)[0]);
                }
                continue;
            };
            let u_row = &mut u_plane[start..start + chroma_width];
            let v_row = &mut v_plane[start..start + chroma_width];
            if !has_sums {
                let chroma = u_row.iter_mut().zip(v_row);
                for ((pixel, luma), (u_sample, v_sample)) in pixels.iter().zip(luma).zip(chroma) {
                    let [y, u, v] = to_yuv(pixel);
                    *luma = to_luma(y);
                    *u_sample = to_chroma(u);
                    *v_sample = to_chroma(v);
                }
                continue;
            }

            let is_first_row = shift_y == 0 || y.is_multiple_of(2);
            if is_first_row {
                sums.fill(ChromaSum::default());
            }
            let blocks = pixels.chunks(2).zip(luma.chunks_mut(2));
            for ((pixels, luma), sum) in blocks.zip(&mut sums) {
                for (pixel, luma) in pixels.iter().zip(luma) {
                    let [y, u, v] = to_yuv(pixel);
                    *luma = to_luma(y);
                    sum.u += u;
                    sum.v += v;
                }
            }
            let is_last_row = shift_y == 0 || !is_first_row || y == last_row;
            if is_last_row {
                let rows = if is_first_row { 1 } else { 2 };
                let samples = u_row.iter_mut().zip(v_row);
                for (x, (sum, (u, v))) in sums.iter().zip(samples).enumerate() {
                    let columns = 2.min(width - 2 * x);
                    let count = (columns * rows) as f32;
                    *u = to_chroma(sum.u / count);
                    *v = to_chroma(sum.v / count);
                }
            }
        }
        Ok(())
    }

    /// What to do with the colors, and the position of alpha in a pixel.
    fn change_with_position(&self) -> Option<(AlphaChange, usize)> {
        self.alpha_change.zip(self.rgb.format.alpha_position())
    }

    /// Y from 0 to 1, and U and V from -0.5 to 0.5. For the identity, all are from 0 to 1.
    #[inline]
    fn to_yuv(&self, [red, green, blue]: [f32; 3]) -> [f32; 3] {
        match self.model.matrix {
            Matrix::Coefficients => {
                let [kr, kg, kb] = self.model.coefficients;
                let y = kr * red + kg * green + kb * blue;
                [
                    y,
                    (blue - y) / (2.0 * (1.0 - kb)),
                    (red - y) / (2.0 * (1.0 - kr)),
                ]
            }
            Matrix::Identity => [green, blue, red],
            Matrix::Ycgco => [
                0.5 * green + 0.25 * (red + blue),
                0.5 * green - 0.25 * (red + blue),
                0.5 * (red - blue),
            ],
            Matrix::YcgcoInteger => {
                let max = self.rgb.max_value() as f32;
                let to_integer = |color: f32| round_half_up((color * max).clamp(0.0, max)) as i32;
                let [red, green, blue] = [red, green, blue].map(to_integer);
                let co = red - blue;
                let t = blue + (co >> 1);
                let cg = green - t;
                let y = t + (cg >> 1);
                [
                    y as f32 / self.model.luma.range,
                    cg as f32 / self.model.chroma.range,
                    co as f32 / self.model.chroma.range,
                ]
            }
        }
    }
}
