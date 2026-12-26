//! SIMD YUV-to-RGB conversion of decoded images with `ferrisma-kernels`.
//!
//! The kernels are bit-identical to `avifImageYUVToRGB` for color images with a
//! coefficient matrix, nearest-neighbor chroma upsampling, and straight alpha.
//! [`ColorPlanes::new`] accepts exactly those; for every other image the caller
//! runs the port's own converter.

use crate::{ReadError, Samples, YuvPlane};
use avif::safe::{
    self, Channel, ChromaUpsampling, ImageRef, MatrixCoefficients, PixelFormat, Resource,
    RgbFormat, RgbImage,
};
use ferrisma_kernels::{KernelError, Kernels, YuvChroma, YuvRow, YuvToRgbParams};
use std::marker::PhantomData;

/// At most this many row bands, the cap of libavif's own row jobs.
const MAX_BANDS: usize = 8;
/// Fewer pixels per band, on average, do not repay starting a thread
/// (docs/benchmarks/libavif-yuv-rgb-2026-12-23.md).
const MIN_PIXELS_PER_BAND: usize = 524_288;

/// A sample type both the decoded planes and the RGB output use.
pub(crate) trait Sample: Copy + Send + Sync {
    /// Depth of the RGB output.
    const RGB_DEPTH: u32;
    /// The samples of row `y`, or `None` if the plane has another sample type.
    fn row<'a>(plane: &YuvPlane<'a>, y: u32) -> Option<&'a [Self]>;
    /// The output buffer as an image of libavif.
    fn image(
        size: (u32, u32),
        format: RgbFormat,
        pixels: &mut [Self],
        row_bytes: u32,
    ) -> safe::Result<RgbImage<'_>>;
    fn convert_row(
        params: &YuvToRgbParams,
        src: YuvRow<'_, Self>,
        out: &mut [Self],
    ) -> Result<(), KernelError>;
}

impl Sample for u8 {
    const RGB_DEPTH: u32 = 8;
    fn row<'a>(plane: &YuvPlane<'a>, y: u32) -> Option<&'a [u8]> {
        plane.row_u8(y)
    }
    fn image(
        size: (u32, u32),
        format: RgbFormat,
        pixels: &mut [u8],
        row_bytes: u32,
    ) -> safe::Result<RgbImage<'_>> {
        RgbImage::from_borrowed_u8_mut(size.0, size.1, format, pixels, row_bytes)
    }
    fn convert_row(
        params: &YuvToRgbParams,
        src: YuvRow<'_, u8>,
        out: &mut [u8],
    ) -> Result<(), KernelError> {
        Kernels::best().yuv_u8_to_rgb_u8_row(params, src, out)
    }
}

impl Sample for u16 {
    const RGB_DEPTH: u32 = 16;
    fn row<'a>(plane: &YuvPlane<'a>, y: u32) -> Option<&'a [u16]> {
        plane.row_u16(y)
    }
    fn image(
        size: (u32, u32),
        format: RgbFormat,
        pixels: &mut [u16],
        row_bytes: u32,
    ) -> safe::Result<RgbImage<'_>> {
        let depth = Self::RGB_DEPTH;
        RgbImage::from_borrowed_u16_mut(size.0, size.1, depth, format, pixels, row_bytes)
    }
    fn convert_row(
        params: &YuvToRgbParams,
        src: YuvRow<'_, u16>,
        out: &mut [u16],
    ) -> Result<(), KernelError> {
        Kernels::best().yuv_u16_to_rgb_u16_row(params, src, out)
    }
}

/// Convert `image` with libavif's own converter into straight alpha, with
/// nearest-neighbor chroma upsampling.
pub(crate) fn convert_with_port<T: Sample>(
    image: ImageRef<'_>,
    pixels: &mut [T],
    row_bytes: u32,
    samples: Samples,
    threads: u32,
) -> Result<(), ReadError> {
    let size = (image.width(), image.height());
    let mut rgb =
        T::image(size, samples.format(), pixels, row_bytes).map_err(|_| ReadError::OutputSize)?;
    rgb.set_chroma_upsampling(ChromaUpsampling::Nearest)
        .set_max_threads(threads);
    image
        .to_rgb(&mut rgb)
        .map_err(|error| match error.missing_resource() {
            Some(Resource::Memory) => ReadError::Allocation,
            Some(Resource::Threads) => ReadError::ThreadSpawn,
            None => ReadError::Unsupported,
        })
}

/// Decoded planes the kernels convert exactly as libavif does.
pub(crate) struct ColorPlanes<'a, T> {
    y: YuvPlane<'a>,
    u: YuvPlane<'a>,
    v: YuvPlane<'a>,
    alpha: Option<YuvPlane<'a>>,
    params: YuvToRgbParams,
    sample: PhantomData<T>,
}

impl<'a, T: Sample> ColorPlanes<'a, T> {
    /// The planes and conversion parameters of `image`, or `None` if the
    /// port's converter must handle it: monochrome, gray output, identity and
    /// `YCgCo` matrices, matrices libavif refuses, and alpha that has to be
    /// multiplied or unmultiplied.
    pub(crate) fn new(image: ImageRef<'a>, samples: Samples) -> Option<Self> {
        let channels = match samples {
            Samples::Rgb => 3,
            Samples::Rgba => 4,
            Samples::Gray | Samples::GrayAlpha => return None,
        };
        let depth_ok = match image.depth() {
            8 => T::RGB_DEPTH == 8,
            10 | 12 => T::RGB_DEPTH == 16,
            _ => false,
        };
        let has_alpha = image.has_alpha_plane();
        // libavif composes alpha into three-channel output, and unmultiplies
        // premultiplied alpha.
        if !depth_ok || (has_alpha && (channels == 3 || image.alpha_premultiplied())) {
            return None;
        }
        let chroma = match image.yuv_format() {
            PixelFormat::Yuv444 => YuvChroma::Yuv444,
            PixelFormat::Yuv422 => YuvChroma::Yuv422,
            PixelFormat::Yuv420 => YuvChroma::Yuv420,
            PixelFormat::Yuv400 | PixelFormat::None => return None,
        };
        if matches!(
            image.cicp().matrix_coefficients,
            MatrixCoefficients::IDENTITY
                | MatrixCoefficients::YCGCO
                | MatrixCoefficients::YCGCO_RE
                | MatrixCoefficients::YCGCO_RO
        ) {
            return None;
        }
        let space = image.yuv_color_space()?;
        let params = YuvToRgbParams {
            kr: space.kr,
            kg: space.kg,
            kb: space.kb,
            range_y: space.range_y,
            bias_y: space.bias_y,
            range_uv: space.range_uv,
            bias_uv: space.bias_uv,
            yuv_max: space.max_sample,
            rgb_max: if T::RGB_DEPTH == 8 { 255 } else { u16::MAX },
            chroma,
            channels,
        };

        let alpha = if has_alpha {
            Some(image.plane(Channel::A)?)
        } else {
            None
        };
        Some(Self {
            y: image.plane(Channel::Y)?,
            u: image.plane(Channel::U)?,
            v: image.plane(Channel::V)?,
            alpha,
            params,
            sample: PhantomData,
        })
    }

    /// Convert into tightly packed `pixels` on up to `threads` threads.
    /// Returns `false` if the kernels refuse the parameters; the caller then
    /// converts with the port, which overwrites every sample.
    pub(crate) fn convert(&self, pixels: &mut [T], threads: u32) -> Result<bool, ReadError> {
        let width = usize::try_from(self.y.width()).map_err(|_| ReadError::OutputSize)?;
        let height = usize::try_from(self.y.height()).map_err(|_| ReadError::OutputSize)?;
        let stride = width * usize::from(self.params.channels);
        let rows = band_rows(width, height, threads);
        std::thread::scope(|scope| {
            let mut bands = pixels.chunks_mut(rows * stride).enumerate();
            let own = bands.next();
            let mut workers = Vec::with_capacity(MAX_BANDS);
            for (index, band) in bands {
                let worker = std::thread::Builder::new()
                    .spawn_scoped(scope, move || self.convert_band(index * rows, stride, band))
                    .map_err(|_| ReadError::ThreadSpawn)?;
                workers.push(worker);
            }
            let mut converted =
                own.is_none_or(|(_, band)| self.convert_band(0, stride, band).is_some());
            for worker in workers {
                match worker.join() {
                    Ok(result) => converted &= result.is_some(),
                    Err(panic) => std::panic::resume_unwind(panic),
                }
            }
            Ok(converted)
        })
    }

    /// Convert the rows from `first` that fill `band`. `None` if a row is
    /// missing or the kernels refuse the parameters.
    fn convert_band(&self, first: usize, stride: usize, band: &mut [T]) -> Option<()> {
        let shift_y = u32::from(self.params.chroma == YuvChroma::Yuv420);
        for (y, out) in (u32::try_from(first).ok()?..).zip(band.chunks_exact_mut(stride)) {
            let src = YuvRow {
                y: T::row(&self.y, y)?,
                u: T::row(&self.u, y >> shift_y)?,
                v: T::row(&self.v, y >> shift_y)?,
                alpha: match &self.alpha {
                    Some(alpha) => Some(T::row(alpha, y)?),
                    None => None,
                },
            };
            T::convert_row(&self.params, src, out).ok()?;
        }
        Some(())
    }
}

/// Rows per band: an even number, so that no two 4:2:0 bands share a chroma row,
/// and enough of them for [`MIN_PIXELS_PER_BAND`] on average. The last band takes
/// the remaining rows and can be smaller.
fn band_rows(width: usize, height: usize, threads: u32) -> usize {
    let bands = usize::try_from(threads)
        .unwrap_or(MAX_BANDS)
        .min(MAX_BANDS)
        .min(width.saturating_mul(height) / MIN_PIXELS_PER_BAND)
        .max(1);
    height.div_ceil(bands).next_multiple_of(2).max(2)
}

#[cfg(test)]
#[path = "rgb_tests.rs"]
mod tests;
