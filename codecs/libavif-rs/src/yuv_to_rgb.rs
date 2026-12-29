// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/reformat.c.

//! Converts an image to RGB or gray.

#![forbid(unsafe_code)]
#![warn(nonstandard_style, unused, clippy::all)]

use std::panic::resume_unwind;
use std::thread;

use crate::alpha::{change_depth, AlphaChange};
use crate::avif::ErrorCode;
use crate::colr::YuvRange;
use crate::image::{Image, PixelFormat};
use crate::plane::{Channel, Plane, SampleType, SamplesMut};
use crate::reformat::{Matrix, Scale, YuvModel};
use crate::rgb::{ChromaUpsampling, RgbHeader, RgbMut};
use crate::utils::{round_half_up, vec_with_capacity};

/// More threads do not make a conversion faster.
const MAX_JOBS: u32 = 8;
const FAILED: ErrorCode = ErrorCode::ReformatFailed;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Failure {
    Result(ErrorCode),
    /// A thread did not start.
    NoThread,
}

impl From<ErrorCode> for Failure {
    fn from(result: ErrorCode) -> Self {
        Self::Result(result)
    }
}

/// Converts `image` to `rgb`, which must have the same size.
pub(crate) fn convert(image: &Image, rgb: RgbMut) -> Result<(), Failure> {
    let converter = Converter::new(image, rgb.header)?;
    match (image.sample_bytes(), rgb.samples) {
        (1, SamplesMut::U8(samples)) => converter.run::<u8, _>(samples, rgb.stride),
        (1, SamplesMut::U16(samples)) => converter.run::<u8, _>(samples, rgb.stride),
        (_, SamplesMut::U8(samples)) => converter.run::<u16, _>(samples, rgb.stride),
        (_, SamplesMut::U16(samples)) => converter.run::<u16, _>(samples, rgb.stride),
    }
}

/// How the colors of a pixel are computed. The results are not always the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Method {
    /// The samples are the colors already.
    Copy,
    /// With the coefficients and the nearest chroma. Alpha changes the rounded colors.
    Simple,
    /// With all matrices and filters. Alpha changes the colors before they are rounded.
    Exact,
}

struct Converter<'a> {
    luma: Plane<'a>,
    /// U and V
    chroma: Option<[Plane<'a>; 2]>,
    chroma_shift: (u32, u32),
    alpha: Option<Plane<'a>>,
    model: YuvModel,
    /// The floating-point numbers for all samples
    luma_table: Vec<f32>,
    chroma_table: Vec<f32>,
    rgb: RgbHeader,
    method: Method,
    is_bilinear: bool,
    alpha_change: Option<AlphaChange>,
}

impl<'a> Converter<'a> {
    fn new(image: &'a Image, rgb: RgbHeader) -> Result<Self, ErrorCode> {
        let luma = image.plane(Channel::Y).ok_or(FAILED)?;
        let model = YuvModel::new(image, &rgb).ok_or(FAILED)?;
        let chroma = image.plane(Channel::U).zip(image.plane(Channel::V));
        let chroma = chroma.map(<[_; 2]>::from);
        let alpha = image.plane(Channel::A);

        let has_result_alpha = rgb.used_alpha_position().is_some();
        let alpha_change = match (image.is_premultiplied, rgb.is_premultiplied) {
            _ if alpha.is_none() => None,
            (false, _) if !has_result_alpha => Some(AlphaChange::Multiply),
            _ if !has_result_alpha => None,
            (false, true) => Some(AlphaChange::Multiply),
            (true, false) => Some(AlphaChange::Unmultiply),
            _ => None,
        };
        let is_nearest = matches!(
            rgb.upsampling,
            ChromaUpsampling::Fastest | ChromaUpsampling::Nearest
        );
        let is_bilinear = image.chroma_shift() != (0, 0) && !is_nearest;
        let is_exact = rgb.format.is_gray()
            || chroma.is_some() && is_bilinear
            || alpha_change.is_some() && !rgb.format.has_alpha();
        let method = match model.matrix {
            _ if is_exact => Method::Exact,
            Matrix::Coefficients => Method::Simple,
            Matrix::Identity
                if (image.depth, rgb.depth) == (8, 8)
                    && image.format == PixelFormat::Yuv444
                    && image.color.range == YuvRange::Full
                    && chroma.is_some() =>
            {
                Method::Copy
            }
            _ => Method::Exact,
        };

        let table = |scale: Scale| {
            let mut table = vec_with_capacity(model.max as usize + 1)?;
            table.extend((0..=model.max).map(|sample| scale.to_float(sample)));
            Ok::<_, ErrorCode>(table)
        };
        Ok(Self {
            luma_table: table(model.luma)?,
            chroma_table: match chroma {
                Some(_) => table(model.chroma)?,
                None => Vec::new(),
            },
            luma,
            chroma,
            chroma_shift: image.chroma_shift(),
            alpha,
            model,
            rgb,
            method,
            is_bilinear,
            alpha_change,
        })
    }

    /// Converts all rows, with several threads if this is allowed and possible.
    fn run<S: SampleType, D: SampleType>(
        &self,
        samples: &mut [D],
        stride: usize,
    ) -> Result<(), Failure> {
        let height = self.rgb.height;
        // As in C, a bilinear filter of 4:2:0 has only one job.
        let has_vertical_filter =
            self.chroma.is_some() && self.is_bilinear && self.chroma_shift.1 != 0;
        let jobs = match self.rgb.max_threads.clamp(1, MAX_JOBS) {
            _ if has_vertical_filter => 1,
            jobs if height / 2 < jobs => 1,
            jobs => jobs,
        };
        if jobs == 1 {
            return Ok(self.convert_rows::<S, D>(0..height, samples, stride)?);
        }
        // Jobs do not share a row of chroma.
        let job_rows = (height / jobs).next_multiple_of(2);
        let jobs = jobs.min(height.div_ceil(job_rows));
        let (first, mut rest) = samples.split_at_mut(job_rows as usize * stride);
        thread::scope(|scope| {
            let mut threads = vec_with_capacity(jobs as usize)?;
            for job in 1..jobs {
                let start = job * job_rows;
                let (rows, samples) = if job == jobs - 1 {
                    (start..height, std::mem::take(&mut rest))
                } else {
                    let samples = rest
                        .split_off_mut(..job_rows as usize * stride)
                        .ok_or(FAILED)?;
                    (start..start + job_rows, samples)
                };
                let run = move || self.convert_rows::<S, D>(rows, samples, stride);
                let thread = thread::Builder::new().spawn_scoped(scope, run);
                threads.push(thread.map_err(|_| Failure::NoThread)?);
            }
            let mut result = self.convert_rows::<S, D>(0..job_rows, first, stride);
            for thread in threads {
                let other = thread.join().unwrap_or_else(|panic| resume_unwind(panic));
                result = result.and(other);
            }
            Ok(result?)
        })
    }

    /// Converts some rows. `samples` starts with the first one.
    fn convert_rows<S: SampleType, D: SampleType>(
        &self,
        rows: std::ops::Range<u32>,
        samples: &mut [D],
        stride: usize,
    ) -> Result<(), ErrorCode> {
        let header = RgbHeader {
            height: rows.end - rows.start,
            ..self.rgb
        };
        // Only the exact method for colors needs the chroma of each pixel.
        let mut chroma = [Vec::new(), Vec::new()];
        if self.method == Method::Exact && self.chroma.is_some() && !header.format.is_gray() {
            for values in &mut chroma {
                *values = vec_with_capacity(header.width as usize)?;
            }
        }
        for (y, row) in rows.zip(header.rows_mut(samples, stride)) {
            self.convert_colors::<S, D>(y, row, &mut chroma)?;
            self.convert_alpha::<S, D>(y, row)?;
            if self.rgb.is_float {
                make_float(row);
            }
        }
        Ok(())
    }

    fn convert_colors<S: SampleType, D: SampleType>(
        &self,
        y: u32,
        row: &mut [D],
        chroma: &mut [Vec<f32>; 2],
    ) -> Result<(), ErrorCode> {
        let format = self.rgb.format;
        if let Some(position) = format.gray_position() {
            return self.convert_to_gray::<S, D>(y, row, position);
        }
        let Some([red, green, blue]) = format.color_positions() else {
            return self.convert_to_rgb::<S, D, 1>(y, row, chroma, |pixel, colors| {
                let [red, green, blue] = colors.map(Into::into);
                pixel[0] = D::from_level(red >> 3 << 11 | green >> 2 << 5 | blue >> 3);
            });
        };
        if format.has_alpha() {
            self.convert_to_rgb::<S, D, 4>(y, row, chroma, |pixel, colors| {
                [pixel[red], pixel[green], pixel[blue]] = colors;
            })
        } else {
            self.convert_to_rgb::<S, D, 3>(y, row, chroma, |pixel, colors| {
                [pixel[red], pixel[green], pixel[blue]] = colors;
            })
        }
    }

    /// Converts a row of pixels that have `N` samples.
    fn convert_to_rgb<S: SampleType, D: SampleType, const N: usize>(
        &self,
        y: u32,
        row: &mut [D],
        chroma: &mut [Vec<f32>; 2],
        write: impl Fn(&mut [D; N], [D; 3]),
    ) -> Result<(), ErrorCode> {
        let max = self.rgb.max_value() as f32;
        let round = |color: f32| D::from_float(0.5 + color * max);
        let luma = S::row(&self.luma, y).ok_or(FAILED)?;
        let pixels = row.as_chunks_mut().0.iter_mut().zip(luma);
        match (self.method, self.chroma_rows::<S>(y)?) {
            (Method::Copy, Some([u, v])) => {
                for ((pixel, y), (u, v)) in pixels.zip(u.near.iter().zip(v.near)) {
                    write(
                        pixel,
                        [*v, *y, *u].map(|sample| D::from_level(sample.into())),
                    );
                }
            }
            (Method::Simple, Some([u, v])) => {
                for (x, (pixel, y)) in pixels.enumerate() {
                    let x = x >> self.chroma_shift.0;
                    let y = to_float(&self.luma_table, *y);
                    let u = to_float(&self.chroma_table, u.near[x]);
                    let v = to_float(&self.chroma_table, v.near[x]);
                    write(pixel, self.with_coefficients(y, u, v).map(round));
                }
            }
            (Method::Simple | Method::Copy, None) => {
                for (pixel, y) in pixels {
                    let y = to_float(&self.luma_table, *y);
                    write(pixel, self.with_coefficients(y, 0.0, 0.0).map(round));
                }
            }
            (Method::Exact, rows) => {
                let alpha = self.alpha_change_of_row::<S>(y)?;
                let convert = |x: usize, pixel: &mut [D; N], colors: [f32; 3]| {
                    let mut colors = colors.map(|color| color.clamp(0.0, 1.0));
                    if let Some((change, alpha)) = alpha {
                        change.apply(self.alpha_at(alpha[x]), &mut colors);
                    }
                    write(pixel, colors.map(round));
                };
                let Some(rows) = rows else {
                    for (x, (pixel, y)) in pixels.enumerate() {
                        convert(x, pixel, [to_float(&self.luma_table, *y); 3]);
                    }
                    return Ok(());
                };
                for (rows, values) in rows.iter().zip(&mut *chroma) {
                    self.upsample(rows, values);
                }
                let [u, v] = chroma;
                for (x, ((pixel, y), (u, v))) in pixels.zip(u.iter().zip(v)).enumerate() {
                    convert(x, pixel, self.with_any_matrix(*y, *u, *v));
                }
            }
        }
        Ok(())
    }

    fn convert_to_gray<S: SampleType, D: SampleType>(
        &self,
        y: u32,
        row: &mut [D],
        position: usize,
    ) -> Result<(), ErrorCode> {
        let max = self.rgb.max_value() as f32;
        let luma = S::row(&self.luma, y).ok_or(FAILED)?;
        let alpha = self.alpha_change_of_row::<S>(y)?;
        let pixels = row.chunks_exact_mut(self.rgb.format.pixel_samples());
        for (x, (pixel, y)) in pixels.zip(luma).enumerate() {
            let mut gray = [to_float(&self.luma_table, *y).clamp(0.0, 1.0)];
            if let Some((change, alpha)) = alpha {
                change.apply(self.alpha_at(alpha[x]), &mut gray);
            }
            pixel[position] = D::from_float(0.5 + gray[0] * max);
        }
        Ok(())
    }

    /// Red, green and blue
    #[inline]
    fn with_coefficients(&self, y: f32, u: f32, v: f32) -> [f32; 3] {
        let [kr, kg, kb] = self.model.coefficients;
        let red = y + 2.0 * (1.0 - kr) * v;
        let blue = y + 2.0 * (1.0 - kb) * u;
        let green = y - 2.0 * (kr * (1.0 - kr) * v + kb * (1.0 - kb) * u) / kg;
        [red, green, blue].map(|color| color.clamp(0.0, 1.0))
    }

    /// Red, green and blue. They can be less than 0 and more than 1.
    #[inline]
    fn with_any_matrix<S: SampleType>(&self, luma: S, u: f32, v: f32) -> [f32; 3] {
        let y = to_float(&self.luma_table, luma);
        match self.model.matrix {
            Matrix::Coefficients => self.with_coefficients(y, u, v),
            Matrix::Identity => [v, y, u],
            Matrix::Ycgco => {
                let t = y - u;
                [t + v, y + u, t - v]
            }
            Matrix::YcgcoInteger => {
                let max = self.rgb.max_value() as i32;
                let to_integer = |value| round_half_up(value * self.model.max as f32) as i32;
                let (cg, co) = (to_integer(u), to_integer(v));
                let y = luma.into().min(self.model.max) as i32;
                let t = y - (cg >> 1);
                let green = (t + cg).clamp(0, max);
                let blue = (t - (co >> 1)).clamp(0, max);
                let red = (blue + co).clamp(0, max);
                [red, green, blue].map(|color| color as f32 / max as f32)
            }
        }
    }

    fn chroma_rows<S: SampleType>(
        &self,
        y: u32,
    ) -> Result<Option<[ChromaRows<'a, S>; 2]>, ErrorCode> {
        let Some([u, v]) = &self.chroma else {
            return Ok(None);
        };
        let near = y >> self.chroma_shift.1;
        let far = match self.is_bilinear && self.chroma_shift.1 != 0 {
            true => neighbor(y, self.rgb.height),
            false => near,
        };
        let rows = |plane| {
            Some(ChromaRows {
                near: S::row(plane, near)?,
                far: S::row(plane, far)?,
            })
        };
        let rows = rows(u).zip(rows(v)).ok_or(FAILED)?;
        Ok(Some(rows.into()))
    }

    /// Computes the chroma of each pixel of a row.
    fn upsample<S: SampleType>(&self, rows: &ChromaRows<S>, values: &mut Vec<f32>) {
        let width = self.rgb.width as usize;
        let value = |sample: &S| to_float(&self.chroma_table, *sample);
        values.clear();
        if self.chroma_shift.0 == 0 {
            values.extend(rows.near.iter().map(value));
            return;
        }
        if !self.is_bilinear {
            values.extend(
                rows.near
                    .iter()
                    .flat_map(|sample| [value(sample); 2])
                    .take(width),
            );
            return;
        }
        // A pixel is between a near and a far column, which both have a sample in the near row
        // and one in the far row. At the edges, the far column is the near one.
        let mix = |near: (f32, f32), far: (f32, f32)| {
            near.0 * (9.0 / 16.0)
                + far.0 * (3.0 / 16.0)
                + near.1 * (3.0 / 16.0)
                + far.1 * (1.0 / 16.0)
        };
        let samples = rows.near.iter().zip(rows.far);
        let mut samples = samples.map(|(near, far)| (value(near), value(far)));
        let Some(mut left) = samples.next() else {
            return;
        };
        values.push(mix(left, left));
        for right in samples {
            values.extend([mix(left, right), mix(right, left)]);
            left = right;
        }
        if width.is_multiple_of(2) {
            values.push(mix(left, left));
        }
    }

    /// The alpha samples of a row and what to do with them, if they change the colors.
    fn alpha_change_of_row<S: SampleType>(
        &self,
        y: u32,
    ) -> Result<Option<(AlphaChange, &'a [S])>, ErrorCode> {
        let Some((change, plane)) = self.alpha_change.zip(self.alpha.as_ref()) else {
            return Ok(None);
        };
        Ok(Some((change, S::row(plane, y).ok_or(FAILED)?)))
    }

    fn alpha_at<S: SampleType>(&self, sample: S) -> f32 {
        sample.into().min(self.model.max) as f32 / self.model.max as f32
    }

    /// Writes the alpha of a row, and changes the colors unless this is done.
    fn convert_alpha<S: SampleType, D: SampleType>(
        &self,
        y: u32,
        row: &mut [D],
    ) -> Result<(), ErrorCode> {
        let format = self.rgb.format;
        let Some(position) = format.alpha_position() else {
            return Ok(());
        };
        if self.rgb.ignore_alpha && self.alpha_change.is_none() {
            return Ok(());
        }
        let max = self.rgb.max_value();
        let pixels = row.chunks_exact_mut(format.pixel_samples());
        if let Some(plane) = &self.alpha {
            let alpha = S::row(plane, y).ok_or(FAILED)?;
            for (pixel, alpha) in pixels.zip(alpha) {
                let alpha = change_depth((*alpha).into(), self.model.max, max);
                pixel[position] = D::from_level(alpha);
            }
        } else {
            for pixel in pixels {
                pixel[position] = D::from_level(max);
            }
        }
        if let (Some(change), true) = (self.alpha_change, self.method != Method::Exact) {
            change.apply_to_row(row, format, max);
        }
        Ok(())
    }
}

/// The row of a chroma plane with the sample of a pixel, and the one next to it.
struct ChromaRows<'a, S> {
    near: &'a [S],
    far: &'a [S],
}

/// The position of the second nearest chroma sample, if two of `len` pixels share one. At the
/// edges, this is the nearest one again.
fn neighbor(position: u32, len: u32) -> u32 {
    let nearest = position / 2;
    if position.is_multiple_of(2) {
        nearest.saturating_sub(1)
    } else if position == len - 1 {
        nearest
    } else {
        nearest + 1
    }
}

#[inline]
fn to_float<S: SampleType>(table: &[f32], sample: S) -> f32 {
    table[(sample.into() as usize).min(table.len() - 1)]
}

/// Converts 16-bit samples to floating-point numbers from 0 to 1 with 16 bits.
fn make_float<T: SampleType>(row: &mut [T]) {
    /// 2^-112. It moves the exponent of a 32-bit number to that of a 16-bit one.
    const EXPONENT_CHANGE: f32 = f32::from_bits((127 - 112) << 23);
    let multiplier = EXPONENT_CHANGE * (1.0 / 65535.0);
    for sample in row {
        let value = (*sample).into() as f32 * multiplier;
        *sample = T::from_level(value.to_bits() >> 13);
    }
}
