// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! External interleaved image import from `lib/jxl/enc_external_image.{h,cc}`:
//! `ConvertFromExternalPlaneNoSizeCheck`, `ConvertFromExternal` (single-plane
//! and `ImageBundle` overloads), `BufferToImageF`, and `BufferToImageBundle`.
//! Rows run through `RunOnPool`: in index order without a runner, and
//! serialized by `run_on_pool_exclusive` under one (port ADR 0003, "Encoder
//! schedules under a runner"). Byte slices retain the source buffer validity
//! precondition; the explicit `size` argument on the plane overload preserves
//! the original `size == 0` validation behavior.

use super::base::byte_order::is_little_endian;
use super::base::data_parallel::{ThreadPool, run_on_pool_exclusive_no_init};
use super::base::float::load_float_row;
use super::base::status::{Status, StatusCode};
use super::color_encoding_internal::ColorEncoding;
use super::image::{Image3, Plane};
use super::image_bundle::ImageBundle;
use super::image_ops::{copy_image_to, fill_image};
use super::types::{JxlDataType, JxlEndianness, JxlPixelFormat};

fn jxl_data_type_bytes(data_type: JxlDataType) -> usize {
    match data_type {
        JxlDataType::UINT8 => 1,
        JxlDataType::UINT16 | JxlDataType::FLOAT16 => 2,
        JxlDataType::FLOAT => 4,
        _ => 0,
    }
}

// Retain the original conversion boundary's separate dimensions/stride/format.
#[allow(clippy::too_many_arguments)]
pub fn convert_from_external_plane_no_size_check(
    data: &[u8],
    xsize: usize,
    ysize: usize,
    stride: usize,
    bits_per_sample: usize,
    format: JxlPixelFormat,
    c: usize,
    pool: Option<&ThreadPool>,
    channel: &mut Plane<f32>,
) -> Status {
    if format.data_type == JxlDataType::UINT8 {
        if bits_per_sample == 0 || bits_per_sample > 8 {
            return Err(StatusCode::GenericError);
        }
    } else if format.data_type == JxlDataType::UINT16 {
        if bits_per_sample <= 8 || bits_per_sample > 16 {
            return Err(StatusCode::GenericError);
        }
    } else if format.data_type != JxlDataType::FLOAT16 && format.data_type != JxlDataType::FLOAT {
        return Err(StatusCode::GenericError);
    }
    if channel.xsize() != xsize || channel.ysize() != ysize {
        return Err(StatusCode::GenericError);
    }
    let bytes_per_channel = jxl_data_type_bytes(format.data_type);
    let bytes_per_pixel = (format.num_channels as usize).wrapping_mul(bytes_per_channel);
    let bytes_per_row = xsize
        .checked_mul(bytes_per_pixel)
        .ok_or(StatusCode::GenericError)?;
    if bytes_per_row > stride {
        return Err(StatusCode::GenericError);
    }
    let pixel_offset = c.wrapping_mul(bytes_per_channel);
    assert!(bits_per_sample < 64, "source scale shift must be below 64");
    let scale = 1.0f32 / ((1u64 << bits_per_sample) - 1) as f32;
    let little_endian = format.endianness == JxlEndianness::LITTLE
        || (format.endianness == JxlEndianness::NATIVE && is_little_endian());
    let convert_row = |channel: &mut Plane<f32>, task: u32, _thread: usize| -> Status {
        let y = task as usize;
        let offset = y.wrapping_mul(stride).wrapping_add(pixel_offset);
        let row_out = channel.row_mut(y);
        load_float_row(
            &data[offset..],
            xsize,
            bytes_per_pixel,
            format.data_type,
            little_endian,
            scale,
            |index, value| row_out[index] = value,
        )
        .map_err(|_| StatusCode::GenericError)
    };
    // SAFETY: The rows write only the exclusively borrowed plane and read the
    // caller's bytes through a shared borrow; neither holds a thread-affine
    // value, and nothing else uses the plane until the call returns.
    unsafe { run_on_pool_exclusive_no_init(pool, 0, ysize as u32, channel, convert_row) }?;
    Ok(())
}

// The source size argument is independent of the borrowed allocation extent.
#[allow(clippy::too_many_arguments)]
pub fn convert_from_external(
    data: &[u8],
    size: usize,
    xsize: usize,
    ysize: usize,
    bits_per_sample: usize,
    format: JxlPixelFormat,
    c: usize,
    pool: Option<&ThreadPool>,
    channel: &mut Plane<f32>,
) -> Status {
    let bytes_per_channel = jxl_data_type_bytes(format.data_type);
    let bytes_per_pixel = (format.num_channels as usize)
        .checked_mul(bytes_per_channel)
        .ok_or(StatusCode::GenericError)?;
    let last_row_size = xsize
        .checked_mul(bytes_per_pixel)
        .ok_or(StatusCode::GenericError)?;
    let mut row_size = last_row_size;
    // SafeRoundUpTo accepts arbitrary alignments, with 0/1 requiring no padding.
    if format.align >= 2 {
        let reminder = row_size % format.align;
        if reminder != 0 {
            row_size = row_size
                .checked_add(format.align - reminder)
                .ok_or(StatusCode::GenericError)?;
        }
    }
    if xsize == 0 || ysize == 0 {
        return Err(StatusCode::GenericError);
    }
    let bytes_to_read = row_size
        .checked_mul(ysize - 1)
        .and_then(|v| v.checked_add(last_row_size))
        .ok_or(StatusCode::GenericError)?;
    if size > 0 && size < bytes_to_read {
        return Err(StatusCode::GenericError);
    }
    if size > row_size.wrapping_mul(ysize) {
        return Err(StatusCode::GenericError);
    }
    convert_from_external_plane_no_size_check(
        data,
        xsize,
        ysize,
        row_size,
        bits_per_sample,
        format,
        c,
        pool,
        channel,
    )
}

/// Source `ConvertFromExternal(Span<const uint8_t> bytes, ..., ImageBundle* ib,
/// bool set_alpha)` from `lib/jxl/enc_external_image.cc`.
#[allow(clippy::too_many_arguments)]
pub fn convert_from_external_bundle(
    bytes: &[u8],
    xsize: usize,
    ysize: usize,
    c_current: &ColorEncoding,
    bits_per_sample: usize,
    format: JxlPixelFormat,
    pool: Option<&ThreadPool>,
    ib: &mut ImageBundle<'_>,
    set_alpha: bool,
) -> Status {
    let memory_manager = ib.memory_manager();
    let color_channels = c_current.channels();
    let has_alpha = format.num_channels == 2 || format.num_channels == 4;
    if (format.num_channels as usize) < color_channels {
        return Err(StatusCode::GenericError);
    }

    let mut color = Image3::create_in(xsize, ysize, memory_manager)?;
    for c in 0..color_channels {
        convert_from_external(
            bytes,
            bytes.len(),
            xsize,
            ysize,
            bits_per_sample,
            format,
            c,
            pool,
            color.plane_mut(c),
        )?;
    }
    if color_channels == 1 {
        let [p0, p1, p2] = color.planes_mut();
        copy_image_to(p0, p1)?;
        copy_image_to(p0, p2)?;
    }
    let mut color_opt = Some(color);
    ib.set_from_image(&mut color_opt, c_current)?;

    if set_alpha {
        let mut alpha = Plane::create_in(xsize, ysize, 0, memory_manager)?;
        if has_alpha {
            convert_from_external(
                bytes,
                bytes.len(),
                xsize,
                ysize,
                bits_per_sample,
                format,
                (format.num_channels as usize) - 1,
                pool,
                &mut alpha,
            )?;
        } else {
            fill_image(1.0f32, &mut alpha);
        }
        ib.set_alpha(alpha)?;
    }
    Ok(())
}

/// Source `BufferToImageF` from `lib/jxl/enc_external_image.cc`.
pub fn buffer_to_image_f(
    pixel_format: &JxlPixelFormat,
    xsize: usize,
    ysize: usize,
    buffer: &[u8],
    pool: Option<&ThreadPool>,
    channel: &mut Plane<f32>,
) -> Status {
    let bitdepth = jxl_data_type_bytes(pixel_format.data_type) * 8;
    convert_from_external(
        buffer,
        buffer.len(),
        xsize,
        ysize,
        bitdepth,
        *pixel_format,
        0,
        pool,
        channel,
    )
}

/// Source `BufferToImageBundle` from `lib/jxl/enc_external_image.cc`.
#[allow(clippy::too_many_arguments)]
pub fn buffer_to_image_bundle(
    pixel_format: &JxlPixelFormat,
    xsize: u32,
    ysize: u32,
    buffer: &[u8],
    pool: Option<&ThreadPool>,
    c_current: &ColorEncoding,
    ib: &mut ImageBundle<'_>,
    set_alpha: bool,
) -> Status {
    let bitdepth = jxl_data_type_bytes(pixel_format.data_type) * 8;
    convert_from_external_bundle(
        buffer,
        xsize as usize,
        ysize as usize,
        c_current,
        bitdepth,
        *pixel_format,
        pool,
        ib,
        set_alpha,
    )?;
    ib.verify_metadata()
}
