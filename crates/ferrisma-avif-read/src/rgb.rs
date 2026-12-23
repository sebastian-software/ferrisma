//! SIMD YUV-to-RGB conversion of decoded images with `ferrisma-kernels`.
//!
//! The kernels are bit-identical to `avifImageYUVToRGB` for color images with a
//! coefficient matrix, nearest-neighbor chroma upsampling, and straight alpha.
//! [`ColorPlanes::new`] accepts exactly those; for every other image the caller
//! runs the port's own converter.

use crate::{ReadError, Samples, YuvPlane, build_yuv_plane};
use avif::{avif as api, reformat, reformat_libyuv};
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
    /// The samples of one row, or `None` if the bytes are not a whole number of
    /// aligned samples.
    fn samples(bytes: &[u8]) -> Option<&[Self]>;
    fn convert_row(
        params: &YuvToRgbParams,
        src: YuvRow<'_, Self>,
        out: &mut [Self],
    ) -> Result<(), KernelError>;
}

impl Sample for u8 {
    const RGB_DEPTH: u32 = 8;
    fn samples(bytes: &[u8]) -> Option<&[u8]> {
        Some(bytes)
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
    fn samples(bytes: &[u8]) -> Option<&[u16]> {
        // SAFETY: every bit pattern is a valid `u16`, and `align_to` returns
        // only the correctly aligned middle part as `u16`s.
        let (head, samples, tail) = unsafe { bytes.align_to::<u16>() };
        (head.is_empty() && tail.is_empty()).then_some(samples)
    }
    fn convert_row(
        params: &YuvToRgbParams,
        src: YuvRow<'_, u16>,
        out: &mut [u16],
    ) -> Result<(), KernelError> {
        Kernels::best().yuv_u16_to_rgb_u16_row(params, src, out)
    }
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
    /// `YCgCo` matrices, matrices libavif refuses, alpha that has to be
    /// multiplied or unmultiplied, and builds that link libyuv, which rounds
    /// differently.
    ///
    /// # Safety
    /// `image` must be a decoded image whose non-null plane pointers cover
    /// their rows of initialized samples and stay valid and unmodified for
    /// `'a`.
    pub(crate) unsafe fn new(image: &'a reformat::avifImage, samples: Samples) -> Option<Self> {
        let channels = match samples {
            Samples::Rgb => 3,
            Samples::Rgba => 4,
            Samples::Gray | Samples::GrayAlpha => return None,
        };
        let (depth_ok, sample_bytes) = match image.depth {
            8 => (T::RGB_DEPTH == 8, 1),
            10 | 12 => (T::RGB_DEPTH == 16, 2),
            _ => return None,
        };
        let has_alpha = !image.alphaPlane.is_null();
        // libavif composes alpha into three-channel output, and unmultiplies
        // premultiplied alpha.
        if !depth_ok || (has_alpha && (channels == 3 || image.alphaPremultiplied != 0)) {
            return None;
        }
        let chroma = match image.yuvFormat {
            api::AVIF_PIXEL_FORMAT_YUV444 => YuvChroma::Yuv444,
            api::AVIF_PIXEL_FORMAT_YUV422 => YuvChroma::Yuv422,
            api::AVIF_PIXEL_FORMAT_YUV420 => YuvChroma::Yuv420,
            _ => return None,
        };
        if matches!(
            u32::from(image.matrixCoefficients),
            reformat::AVIF_MATRIX_COEFFICIENTS_IDENTITY
                | reformat::AVIF_MATRIX_COEFFICIENTS_YCGCO
                | reformat::AVIF_MATRIX_COEFFICIENTS_YCGCO_RE
                | reformat::AVIF_MATRIX_COEFFICIENTS_YCGCO_RO
        ) {
            return None;
        }
        // SAFETY: the function reads no memory.
        if unsafe { reformat_libyuv::avifLibYUVVersion() } != 0 {
            return None;
        }
        // SAFETY: an all-zero `avifYUVColorSpaceInfo` is a valid value of the C
        // struct (numbers and C enums with a zero variant).
        let mut info: reformat::avifYUVColorSpaceInfo = unsafe { std::mem::zeroed() };
        // SAFETY: `image` is a live image and `info` a writable struct.
        if unsafe { reformat::avifGetYUVColorSpaceInfo(image, &raw mut info) } == 0 {
            return None;
        }
        let params = YuvToRgbParams {
            kr: info.kr,
            kg: info.kg,
            kb: info.kb,
            range_y: info.rangeY,
            bias_y: info.biasY,
            range_uv: info.rangeUV,
            bias_uv: info.biasUV,
            yuv_max: u16::try_from(info.maxChannel).ok()?,
            rgb_max: if T::RGB_DEPTH == 8 { 255 } else { u16::MAX },
            chroma,
            channels,
        };

        let (width, height) = (image.width, image.height);
        let chroma_width = if chroma == YuvChroma::Yuv444 {
            width
        } else {
            width.div_ceil(2)
        };
        let chroma_height = if chroma == YuvChroma::Yuv420 {
            height.div_ceil(2)
        } else {
            height
        };
        let plane = |pointer, row_bytes, width, height| {
            // SAFETY: the caller guarantees that non-null planes cover their
            // rows for `'a`; `build_yuv_plane` refuses null pointers.
            let plane = unsafe { build_yuv_plane(pointer, row_bytes, width, height, sample_bytes) };
            // Every row starts on a whole sample if the first one and the stride do.
            plane.ok().filter(|plane| {
                plane.row_bytes.is_multiple_of(sample_bytes) && row::<T>(plane, 0).is_some()
            })
        };
        let y = plane(image.yuvPlanes[0], image.yuvRowBytes[0], width, height)?;
        let u = plane(
            image.yuvPlanes[1],
            image.yuvRowBytes[1],
            chroma_width,
            chroma_height,
        )?;
        let v = plane(
            image.yuvPlanes[2],
            image.yuvRowBytes[2],
            chroma_width,
            chroma_height,
        )?;
        let alpha = if has_alpha {
            Some(plane(image.alphaPlane, image.alphaRowBytes, width, height)?)
        } else {
            None
        };
        Some(Self {
            y,
            u,
            v,
            alpha,
            params,
            sample: PhantomData,
        })
    }

    /// Convert into tightly packed `pixels` on up to `threads` threads.
    /// Returns `false` if the kernels refuse the parameters; the caller then
    /// converts with the port, which overwrites every sample.
    pub(crate) fn convert(&self, pixels: &mut [T], threads: u32) -> Result<bool, ReadError> {
        let width = usize::try_from(self.y.width).map_err(|_| ReadError::OutputSize)?;
        let height = usize::try_from(self.y.height).map_err(|_| ReadError::OutputSize)?;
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
                y: row(&self.y, y)?,
                u: row(&self.u, y >> shift_y)?,
                v: row(&self.v, y >> shift_y)?,
                alpha: match &self.alpha {
                    Some(alpha) => Some(row(alpha, y)?),
                    None => None,
                },
            };
            T::convert_row(&self.params, src, out).ok()?;
        }
        Some(())
    }
}

/// The active samples of row `y`, without the stride padding, which may be
/// uninitialized. `None` if the row does not start on a whole sample.
fn row<'a, T: Sample>(plane: &YuvPlane<'a>, y: u32) -> Option<&'a [T]> {
    T::samples(plane.row(y)?)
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
