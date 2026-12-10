// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! Optional debug image dumps from `lib/jxl/enc_debug_image.{h,cc}`:
//! `WantDebugOutput`, `DumpImage` (`f32` and `u8`), `DumpXybImage`, and
//! `DumpPlaneNormalized` (`f32` and `u8`).
//!
//! Each dump converts the planes into 16-bit big-endian interleaved RGB via
//! [`super::dec_external_image::convert_uint_channels_to_buffer`] and invokes
//! `cparams.debug_image` with a NUL-terminated label and `JxlColorEncoding`.

use super::base::status::{Status, StatusCode, StatusOr};
use super::color_encoding_internal::ColorEncoding;
use super::dec_cache::PixelCallback;
use super::dec_external_image::convert_channels_to_external;
use super::dec_xyb::OpsinParams;
use super::dec_xyb_scalar::xyb_to_rgb;
use super::enc_params::CompressParams;
use super::hwy::{Kernel, SimdF32, dispatch, encoder_target};
use super::image::{Image3, Image3B, Image3F, Plane};
use super::image_metadata::Orientation;
use super::image_ops::image_min_max_f32;
use super::luminance::DEFAULT_INTENSITY_TARGET;
use super::render_pipeline::stage_xyb_simd;
use super::types::JxlEndianness;
use std::ffi::CString;

/// Source `WantDebugOutput(const CompressParams& cparams)`.
pub fn want_debug_output(cparams: &CompressParams<'_>) -> bool {
    cparams.debug_image.is_some()
}

fn convert_f32_image3_to_float(from: &Image3<f32>) -> StatusOr<Image3F> {
    let mut to = Image3F::create_in(from.xsize(), from.ysize(), from.memory_manager())?;
    for c in 0..3 {
        for y in 0..from.ysize() {
            let row_from = from.plane_row(c, y);
            let row_to = to.plane_row_mut(c, y);
            row_to[..from.xsize()].copy_from_slice(&row_from[..from.xsize()]);
        }
    }
    Ok(to)
}

fn convert_u8_image3_to_float(from: &Image3<u8>) -> StatusOr<Image3F> {
    let factor = 1.0f32 / f32::from(u8::MAX);
    let mut to = Image3F::create_in(from.xsize(), from.ysize(), from.memory_manager())?;
    for c in 0..3 {
        for y in 0..from.ysize() {
            let row_from = from.plane_row(c, y);
            let row_to = to.plane_row_mut(c, y);
            for x in 0..from.xsize() {
                row_to[x] = f32::from(row_from[x]) * factor;
            }
        }
    }
    Ok(to)
}

struct OpsinToLinearRow<'a> {
    in_rows: [&'a [f32]; 3],
    out_rows: [&'a mut [f32]; 3],
    xsize: usize,
    opsin_params: &'a OpsinParams,
}

impl Kernel for OpsinToLinearRow<'_> {
    type Output = ();
    #[inline(always)]
    fn run<D: SimdF32>(self, d: D) {
        let [in_x, in_y, in_b] = self.in_rows;
        let [out_r, out_g, out_b] = self.out_rows;
        let mut x = 0usize;
        while x < self.xsize {
            let vx = d.load(&in_x[x..]);
            let vy = d.load(&in_y[x..]);
            let vb = d.load(&in_b[x..]);
            let [r, g, b] = stage_xyb_simd::xyb_to_rgb(d, vx, vy, vb, self.opsin_params);
            d.store(r, &mut out_r[x..]);
            d.store(g, &mut out_g[x..]);
            d.store(b, &mut out_b[x..]);
            x += D::LANES;
        }
    }
}

unsafe fn dump_float_image_with_encoding(
    cparams: &CompressParams<'_>,
    label: &str,
    color_encoding: &ColorEncoding,
    float_image: &Image3F,
) -> Status {
    let Some(debug_image) = cparams.debug_image else {
        return Ok(());
    };
    let label_cstr = CString::new(label).map_err(|_| StatusCode::GenericError)?;
    let color = color_encoding.to_external();
    let xsize = float_image.xsize();
    let ysize = float_image.ysize();
    let num_samples = 3usize
        .checked_mul(xsize)
        .and_then(|v| v.checked_mul(ysize))
        .ok_or(StatusCode::GenericError)?;
    let byte_len = num_samples.checked_mul(2).ok_or(StatusCode::GenericError)?;
    let mut bytes = vec![0u8; byte_len];
    let channels = [
        Some(float_image.plane(0)),
        Some(float_image.plane(1)),
        Some(float_image.plane(2)),
    ];
    let stride = 6usize.checked_mul(xsize).ok_or(StatusCode::GenericError)?;
    // SAFETY: `PixelCallback::default()` is absent, `pool` is `None`, and
    // `bytes` holds `byte_len` writable bytes matching upstream `DumpImageT`.
    unsafe {
        convert_channels_to_external(
            &channels,
            16,
            false,
            JxlEndianness::BIG,
            stride,
            None,
            Some(&mut bytes),
            byte_len,
            PixelCallback::default(),
            Orientation::IDENTITY,
        )?;
    }
    // Reinterpret the big-endian byte stream as native-aligned `u16` words,
    // matching upstream's `std::vector<uint16_t> pixels` passed to the callback
    // after `ConvertChannelsToExternal(..., JXL_BIG_ENDIAN, ..., pixels.data())`.
    let mut pixels = vec![0u16; num_samples];
    let (chunks, _) = bytes.as_chunks::<2>();
    for (dst, &chunk) in pixels.iter_mut().zip(chunks) {
        *dst = u16::from_ne_bytes(chunk);
    }
    // SAFETY: Caller upholds the `JxlDebugImageCallback` contract for
    // `cparams.debug_image` and `cparams.debug_image_opaque`.
    unsafe {
        debug_image(
            cparams.debug_image_opaque,
            label_cstr.as_ptr(),
            xsize,
            ysize,
            &raw const color,
            pixels.as_ptr(),
        );
    }
    Ok(())
}

/// Source `DumpImage(cparams, label, const Image3<float>& image)`.
///
/// # Safety
/// If `cparams.debug_image` is `Some`, its function pointer and
/// `cparams.debug_image_opaque` must satisfy the `JxlDebugImageCallback`
/// contract in `jxl/encode.h` and must not unwind.
pub unsafe fn dump_image_f32(
    cparams: &CompressParams<'_>,
    label: &str,
    image: &Image3<f32>,
) -> Status {
    if !want_debug_output(cparams) {
        return Ok(());
    }
    // Match upstream `DumpImageT<float>` -> `ConvertToFloat(image)` allocation.
    let float_image = convert_f32_image3_to_float(image)?;
    // SAFETY: Forwarded from caller.
    unsafe {
        dump_float_image_with_encoding(cparams, label, ColorEncoding::srgb(false), &float_image)
    }
}

/// Source `DumpImage(cparams, label, const Image3<uint8_t>& image)`.
///
/// # Safety
/// Same callback contract as [`dump_image_f32`].
pub unsafe fn dump_image_u8(
    cparams: &CompressParams<'_>,
    label: &str,
    image: &Image3<u8>,
) -> Status {
    if !want_debug_output(cparams) {
        return Ok(());
    }
    let float_image = convert_u8_image3_to_float(image)?;
    // SAFETY: Forwarded from caller.
    unsafe {
        dump_float_image_with_encoding(cparams, label, ColorEncoding::srgb(false), &float_image)
    }
}

/// Source `DumpXybImage(cparams, label, const Image3F& image)`.
///
/// # Safety
/// Same callback contract as [`dump_image_f32`].
pub unsafe fn dump_xyb_image(cparams: &CompressParams<'_>, label: &str, image: &Image3F) -> Status {
    if !want_debug_output(cparams) {
        return Ok(());
    }
    let xsize = image.xsize();
    let ysize = image.ysize();
    let mut linear = Image3F::create_in(xsize, ysize, image.memory_manager())?;
    let mut opsin_params = OpsinParams::default();
    opsin_params.init(DEFAULT_INTENSITY_TARGET);
    if let Some(target) = encoder_target() {
        for y in 0..ysize {
            let row_x = image.plane_row(0, y);
            let row_y = image.plane_row(1, y);
            let row_b = image.plane_row(2, y);
            let [out_r, out_g, out_b] = linear.planes_mut();
            let row_r = out_r.row_mut(y);
            let row_g = out_g.row_mut(y);
            let row_ob = out_b.row_mut(y);
            dispatch(
                target,
                OpsinToLinearRow {
                    in_rows: [row_x, row_y, row_b],
                    out_rows: [row_r, row_g, row_ob],
                    xsize,
                    opsin_params: &opsin_params,
                },
            );
        }
    } else {
        for y in 0..ysize {
            let row_x = image.plane_row(0, y);
            let row_y = image.plane_row(1, y);
            let row_b = image.plane_row(2, y);
            let [out_r, out_g, out_b] = linear.planes_mut();
            let row_r = out_r.row_mut(y);
            let row_g = out_g.row_mut(y);
            let row_ob = out_b.row_mut(y);
            for x in 0..xsize {
                let [r, g, b] = xyb_to_rgb(row_x[x], row_y[x], row_b[x], &opsin_params);
                row_r[x] = r;
                row_g[x] = g;
                row_ob[x] = b;
            }
        }
    }
    // Match upstream `DumpImageT<float>` -> `ConvertToFloat(linear)` allocation.
    let float_image = convert_f32_image3_to_float(&linear)?;
    // SAFETY: Forwarded from caller.
    unsafe {
        dump_float_image_with_encoding(
            cparams,
            label,
            ColorEncoding::linear_srgb(false),
            &float_image,
        )
    }
}

/// Source `DumpPlaneNormalized(cparams, label, const Plane<float>& image)`.
///
/// # Safety
/// Same callback contract as [`dump_image_f32`].
pub unsafe fn dump_plane_normalized_f32(
    cparams: &CompressParams<'_>,
    label: &str,
    image: &Plane<f32>,
) -> Status {
    if !want_debug_output(cparams) {
        return Ok(());
    }
    let (min, max) = image_min_max_f32(image);
    let mut normalized = Image3B::create_in(image.xsize(), image.ysize(), image.memory_manager())?;
    let mul = if min == max { 0.0 } else { 255.0 / (max - min) };
    for c in 0..3 {
        for y in 0..image.ysize() {
            let row_in = image.row(y);
            let row_out = normalized.plane_row_mut(c, y);
            for x in 0..image.xsize() {
                row_out[x] = ((row_in[x] - min) * mul) as u8;
            }
        }
    }
    // SAFETY: Forwarded from caller.
    unsafe { dump_image_u8(cparams, label, &normalized) }
}

/// Source `DumpPlaneNormalized(cparams, label, const Plane<uint8_t>& image)`.
///
/// # Safety
/// Same callback contract as [`dump_image_f32`].
pub unsafe fn dump_plane_normalized_u8(
    cparams: &CompressParams<'_>,
    label: &str,
    image: &Plane<u8>,
) -> Status {
    if !want_debug_output(cparams) {
        return Ok(());
    }
    let mut min = u8::MAX;
    let mut max = u8::MIN;
    for y in 0..image.ysize() {
        for &v in &image.row(y)[..image.xsize()] {
            min = min.min(v);
            max = max.max(v);
        }
    }
    let mut normalized = Image3B::create_in(image.xsize(), image.ysize(), image.memory_manager())?;
    let mul = if min == max {
        0.0
    } else {
        255.0f32 / f32::from(max - min)
    };
    for c in 0..3 {
        for y in 0..image.ysize() {
            let row_in = image.row(y);
            let row_out = normalized.plane_row_mut(c, y);
            for x in 0..image.xsize() {
                row_out[x] = (f32::from(row_in[x] - min) * mul) as u8;
            }
        }
    }
    // SAFETY: Forwarded from caller.
    unsafe { dump_image_u8(cparams, label, &normalized) }
}
