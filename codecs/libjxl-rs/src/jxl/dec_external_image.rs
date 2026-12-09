// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.
//! External interleaved image export from `lib/jxl/dec_external_image.{h,cc}`:
//! `FloatToU32`/`FloatToF16` (scalar and NEON/AVX2 via `dec_external_image_simd`;
//! AVX-512/SVE tracked in #245), `UndoOrientation`, row stores,
//! `ConvertChannelsToExternal`, and `ConvertToExternal` with both caller-buffer
//! and `PixelCallback` output, custom `ThreadPool` execution, and
//! `JxlMemoryManager` propagation. The legacy buffer-only functions
//! (`convert_uint_*_to_buffer`, `convert_float_*_to_buffer`) remain available
//! alongside the full `convert_channels_to_external` / `convert_to_external`
//! entry points and safe callback adapters. Alternate Highway compile-time
//! half-conversion fallback branches remain outside scope (ADR 0003).
use super::base::data_parallel::{
    ThreadPool, run_on_pool_exclusive, run_on_pool_exclusive_no_init,
};
use super::base::float::max_f32;
use super::base::hwy_scalar::{clamp, nearest_int};
use super::base::status::{Status, StatusCode};
use super::dec_cache::PixelCallback;
use super::dec_external_image_simd::{float_to_f16_simd, float_to_u32_simd};
use super::hwy::decoder_target;
use super::image::{Image3, Plane, Sample};
use super::image_bundle::ImageBundle;
use super::image_metadata::Orientation;
use super::image_ops::{copy_image3_to, fill_image};
use super::types::JxlEndianness;
use std::any::Any;
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
pub const CONVERT_MAX_CHANNELS: usize = 4;

// Copyright 2019 Google LLC
// Copyright (c) The Highway Project Authors. All rights reserved.
// SPDX-License-Identifier: BSD-3-Clause
// Derived from hwy/base.h F16FromF32 and scalar-inl.h DemoteTo. Highway's
// native-F16-operator branch is selected by the reference Clang/GCC builds.
// Stable Rust has no binary16 type. The finite rounding below uses the source's
// explicit bit algorithm; native casts retain/quiet NaN payloads instead of the
// fallback algorithm's canonical NaN. The default IEEE nearest-even environment
// and the selected native-cast mapping are recorded in ADR 0003.
fn native_f16_from_f32(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = bits >> 31;
    let biased_exp = (bits >> 23) & 255;
    let mantissa = bits & 0x7fffff;
    if biased_exp == 255 && mantissa != 0 {
        return ((sign << 15) | 0x7c00 | (mantissa >> 13) | 0x200) as u16;
    }
    let ulp_bit = (126 - biased_exp as i32).clamp(13, 24) as u32;
    let odd = ((mantissa | 0x800000) >> ulp_bit) & 1;
    let rounded = mantissa + odd + (1 << (ulp_bit - 1)) - 1;
    let carry = u32::from(rounded >= (1 << 23));
    let exp = biased_exp as i32 - 127 + carry as i32;
    if exp < -24 {
        return (sign << 15) as u16;
    }
    let overflowed = exp >= 16;
    let biased_exp16 = (exp + 15).clamp(0, 31) as u32;
    let sub_exp = (-14 - exp).max(0) as u32;
    let shifted = (rounded & 0x7fffff) >> (13 + sub_exp);
    let leading = if sub_exp == 0 { 0 } else { 1024 >> sub_exp };
    let mantissa16 = if overflowed { 0 } else { leading + shifted };
    ((sign << 15) | (biased_exp16 << 10) | mantissa16) as u16
}

pub fn float_to_f16(input: &[f32], output: &mut [u16], num: usize) {
    // Scalar Lanes(d)=1 gives no MSan tail. Each source load/store must fit.
    assert!(
        num <= input.len() && num <= output.len(),
        "source row-span precondition"
    );
    for x in 0..num {
        output[x] = native_f16_from_f32(input[x]);
    }
}
pub fn float_to_u32(
    input: &[f32],
    output: &mut [u32],
    num: usize,
    mul: f32,
    _bits_per_sample: usize,
) {
    // Scalar Lanes(d)=1 gives no MSan tail. Each source load/store must fit.
    assert!(
        num <= input.len() && num <= output.len(),
        "source row-span precondition"
    );
    for x in 0..num {
        output[x] = nearest_int(clamp(input[x], 0.0, 1.0) * mul) as u32;
    }
}
pub fn undo_orientation<T: Sample>(
    orientation: Orientation,
    image: &Plane<T>,
    out: &mut Plane<T>,
) -> Status {
    let w = image.xsize();
    let h = image.ysize();
    if orientation == Orientation::FLIP_HORIZONTAL {
        *out = Plane::create(w, h)?;
        for y in 0..h as u32 {
            let y = y as usize;
            for x in 0..w {
                out.row_mut(y)[w - x - 1] = image.row(y)[x];
            }
        }
    } else if orientation == Orientation::ROTATE_180 {
        *out = Plane::create(w, h)?;
        for y in 0..h as u32 {
            let y = y as usize;
            for x in 0..w {
                out.row_mut(h - y - 1)[w - x - 1] = image.row(y)[x];
            }
        }
    } else if orientation == Orientation::FLIP_VERTICAL {
        *out = Plane::create(w, h)?;
        for y in 0..h as u32 {
            let y = y as usize;
            for x in 0..w {
                out.row_mut(h - y - 1)[x] = image.row(y)[x];
            }
        }
    } else if orientation == Orientation::TRANSPOSE {
        *out = Plane::create(h, w)?;
        for y in 0..h as u32 {
            let y = y as usize;
            for x in 0..w {
                out.row_mut(x)[y] = image.row(y)[x];
            }
        }
    } else if orientation == Orientation::ROTATE_90 {
        *out = Plane::create(h, w)?;
        for y in 0..h as u32 {
            let y = y as usize;
            for x in 0..w {
                out.row_mut(x)[h - y - 1] = image.row(y)[x];
            }
        }
    } else if orientation == Orientation::ANTI_TRANSPOSE {
        *out = Plane::create(h, w)?;
        for y in 0..h as u32 {
            let y = y as usize;
            for x in 0..w {
                out.row_mut(w - x - 1)[h - y - 1] = image.row(y)[x];
            }
        }
    } else if orientation == Orientation::ROTATE_270 {
        *out = Plane::create(h, w)?;
        for y in 0..h as u32 {
            let y = y as usize;
            for x in 0..w {
                out.row_mut(w - x - 1)[y] = image.row(y)[x];
            }
        }
    }
    Ok(())
}
pub fn convert_uint_channels_to_buffer(
    input: &[Option<&Plane<f32>>],
    bits: usize,
    endianness: JxlEndianness,
    stride: usize,
    out: &mut [u8],
    out_size: usize,
    orientation: Orientation,
) -> Status {
    let n = input.len();
    if n == 0 || n > CONVERT_MAX_CHANNELS {
        return Err(StatusCode::GenericError);
    }
    if input[0].is_none() {
        return Err(StatusCode::GenericError);
    }
    if bits == 0 || bits > 16 {
        return Err(StatusCode::GenericError);
    }
    // The non-null buffer borrow and absent callback satisfy the source's XOR
    // guard. out_size describes a real span within that borrowed allocation.
    assert!(
        out_size <= out.len(),
        "source output allocation precondition"
    );
    let mut channels = input.to_vec();
    let bytes = (bits.wrapping_add(7)) / 8;
    let pixel_bytes = n * bytes;
    // Callback row owners/context are empty in the selected source branch.
    let mut temp: [Plane<f32>; CONVERT_MAX_CHANNELS] = std::array::from_fn(|_| Plane::default());
    if orientation != Orientation::IDENTITY {
        for (channel, temp) in channels.iter_mut().zip(temp.iter_mut()) {
            if let Some(ch) = *channel {
                undo_orientation(orientation, ch, temp)?;
                *channel = Some(&*temp);
            }
        }
    }
    let w = channels[0].unwrap().xsize();
    let h = channels[0].unwrap().ysize();
    let row_size = pixel_bytes.checked_mul(w).ok_or(StatusCode::GenericError)?;
    if stride < row_size {
        return Err(StatusCode::GenericError);
    }
    let total = h
        .wrapping_sub(1)
        .checked_mul(stride)
        .and_then(|v| v.checked_add(row_size))
        .ok_or(StatusCode::GenericError)?;
    if out_size < total {
        return Err(StatusCode::GenericError);
    }
    let little = endianness == JxlEndianness::LITTLE
        || (endianness == JxlEndianness::NATIVE && cfg!(target_endian = "little"));
    let mut ones = Plane::default();
    for ch in &channels {
        if ch.is_none() {
            ones = Plane::create(w, 1)?;
            fill_image(1.0, &mut ones);
            break;
        }
    }
    let mul = ((1u64 << bits) - 1) as f32;
    let mut cache = Plane::<u32>::default();
    // RunOnPool does not invoke its initializer when uint32_t(ysize)==0.
    if h as u32 != 0 {
        cache = Plane::create(w, n)?;
        // InitOutCallback is reached and returns true without side effects.
    }
    for y in 0..h as u32 {
        let y = y as usize;
        let row = &mut out[stride * y..stride * y + row_size];
        let inputs: [&[f32]; CONVERT_MAX_CHANNELS] = std::array::from_fn(|c| {
            if c >= n {
                &[]
            } else {
                channels[c].map_or_else(|| ones.row(0), |ch| ch.row(y))
            }
        });
        for (c, input) in inputs.iter().enumerate().take(n) {
            // HWY_DYNAMIC_DISPATCH(FloatToU32) (port ADR 0004).
            match decoder_target() {
                Some(target) => float_to_u32_simd(target, input, cache.row_mut(c), w, mul, bits),
                None => float_to_u32(input, cache.row_mut(c), w, mul, bits),
            }
        }
        // StoreUintRow retains its original x-major/channel-minor order.
        for x in 0..w {
            for c in 0..n {
                let at = (n * x + c) * bytes;
                let value = cache.row(c)[x];
                if bits <= 8 {
                    row[at] = (value & 255) as u8;
                } else {
                    let value = value as u16;
                    let bytes = if little {
                        value.to_le_bytes()
                    } else {
                        value.to_be_bytes()
                    };
                    row[at..at + 2].copy_from_slice(&bytes);
                }
            }
        }
    }
    Ok(())
}
#[expect(
    clippy::too_many_arguments,
    reason = "Original ConvertToExternal boundary with fixed integer/buffer/null-pool branches"
)]
pub fn convert_uint_to_buffer(
    image: &ImageBundle<'_>,
    bits: usize,
    n: usize,
    endianness: JxlEndianness,
    stride: usize,
    out: &mut [u8],
    out_size: usize,
    orientation: Orientation,
    unpremul_alpha: bool,
) -> Status {
    let want_alpha = n == 2 || n == 4;
    let colors = if n <= 2 { 1 } else { 3 };
    let mut color = image.color();
    #[expect(
        unused_assignments,
        reason = "Preserve original empty owner construction before its conditional assignment"
    )]
    let mut unpremul = Image3::default();
    if image.alpha_is_premultiplied() && image.has_alpha() && unpremul_alpha {
        unpremul = Image3::create(color.xsize(), color.ysize())?;
        copy_image3_to(color, &mut unpremul)?;
        let alpha = image.alpha().expect("source requires alpha storage");
        for y in 0..unpremul.ysize() {
            // alpha.cc UnpremultiplyAlpha: std::max keeps its first operand on
            // unordered comparison, unlike Highway Min/Max in FloatToU32.
            for x in 0..unpremul.xsize() {
                let multiplier = 1.0 / max_f32(1.0f32 / (1u32 << 26) as f32, alpha.row(y)[x]);
                for c in 0..3 {
                    unpremul.plane_row_mut(c, y)[x] *= multiplier;
                }
            }
        }
        color = &unpremul;
    }
    let mut channels: [Option<&Plane<f32>>; CONVERT_MAX_CHANNELS] = [None; CONVERT_MAX_CHANNELS];
    let mut c = 0;
    while c < colors {
        channels[c] = Some(color.plane(c));
        c += 1;
    }
    if want_alpha {
        channels[c] = image.alpha();
        c += 1;
    }
    if n != c {
        return Err(StatusCode::GenericError);
    }
    convert_uint_channels_to_buffer(
        &channels[..n],
        bits,
        endianness,
        stride,
        out,
        out_size,
        orientation,
    )
}

pub fn convert_float_channels_to_buffer(
    input: &[Option<&Plane<f32>>],
    bits: usize,
    endianness: JxlEndianness,
    stride: usize,
    out: &mut [u8],
    out_size: usize,
    orientation: Orientation,
) -> Status {
    let n = input.len();
    if n == 0 || n > CONVERT_MAX_CHANNELS {
        return Err(StatusCode::GenericError);
    }
    if input[0].is_none() {
        return Err(StatusCode::GenericError);
    }
    if bits != 16 && bits != 32 {
        return Err(StatusCode::GenericError);
    }
    // The non-null buffer borrow and absent callback satisfy the source's XOR
    // guard. out_size describes a real span within that borrowed allocation.
    assert!(
        out_size <= out.len(),
        "source output allocation precondition"
    );
    let mut channels = input.to_vec();
    let bytes = (bits.wrapping_add(7)) / 8;
    let pixel_bytes = n * bytes;
    // Callback row owners/context are empty in the selected source branch.
    let mut temp: [Plane<f32>; CONVERT_MAX_CHANNELS] = std::array::from_fn(|_| Plane::default());
    if orientation != Orientation::IDENTITY {
        for (channel, temp) in channels.iter_mut().zip(temp.iter_mut()) {
            if let Some(ch) = *channel {
                undo_orientation(orientation, ch, temp)?;
                *channel = Some(&*temp);
            }
        }
    }
    let w = channels[0].unwrap().xsize();
    let h = channels[0].unwrap().ysize();
    let row_size = pixel_bytes.checked_mul(w).ok_or(StatusCode::GenericError)?;
    if stride < row_size {
        return Err(StatusCode::GenericError);
    }
    let total = h
        .wrapping_sub(1)
        .checked_mul(stride)
        .and_then(|v| v.checked_add(row_size))
        .ok_or(StatusCode::GenericError)?;
    if out_size < total {
        return Err(StatusCode::GenericError);
    }
    let little = endianness == JxlEndianness::LITTLE
        || (endianness == JxlEndianness::NATIVE && cfg!(target_endian = "little"));
    let mut ones = Plane::default();
    for ch in &channels {
        if ch.is_none() {
            ones = Plane::create(w, 1)?;
            fill_image(1.0, &mut ones);
            break;
        }
    }
    if bits == 16 {
        let swap_endianness = little != cfg!(target_endian = "little");
        let mut cache = Plane::<u16>::default();
        // RunOnPool skips initialization entirely when uint32_t(ysize)==0.
        if h as u32 != 0 {
            cache = Plane::create(w, n)?;
            // InitOutCallback is reached and returns true without side effects.
        }
        for y in 0..h as u32 {
            let y = y as usize;
            let inputs: [&[f32]; CONVERT_MAX_CHANNELS] = std::array::from_fn(|c| {
                if c >= n {
                    &[]
                } else {
                    channels[c].map_or_else(|| ones.row(0), |ch| ch.row(y))
                }
            });
            for (c, input) in inputs.iter().enumerate().take(n) {
                // HWY_DYNAMIC_DISPATCH(FloatToF16) (port ADR 0004).
                match decoder_target() {
                    Some(target) => float_to_f16_simd(target, input, cache.row_mut(c), w),
                    None => float_to_f16(input, cache.row_mut(c), w),
                }
            }
            let row = &mut out[stride * y..stride * y + row_size];
            // The original writes native half words first, then swaps every
            // pair in a second pass. Byte stores need no typed-pointer cast.
            for x in 0..w {
                for c in 0..n {
                    let at = (n * x + c) * 2;
                    row[at..at + 2].copy_from_slice(&cache.row(c)[x].to_ne_bytes());
                }
            }
            if swap_endianness {
                for i in (0..w * n * 2).step_by(2) {
                    row.swap(i, i + 1);
                }
            }
        }
    } else {
        // The float32 initializer only calls the absent callback initializer.
        for y in 0..h as u32 {
            let y = y as usize;
            let row = &mut out[stride * y..stride * y + row_size];
            let inputs: [&[f32]; CONVERT_MAX_CHANNELS] = std::array::from_fn(|c| {
                if c >= n {
                    &[]
                } else {
                    channels[c].map_or_else(|| ones.row(0), |ch| ch.row(y))
                }
            });
            // StoreFloatRow retains x-major/channel-minor raw-bit copies.
            for x in 0..w {
                for (c, input) in inputs.iter().enumerate().take(n) {
                    let at = (n * x + c) * 4;
                    let bits = input[x].to_bits();
                    let bytes = if little {
                        bits.to_le_bytes()
                    } else {
                        bits.to_be_bytes()
                    };
                    row[at..at + 4].copy_from_slice(&bytes);
                }
            }
        }
    }
    Ok(())
}

#[expect(
    clippy::too_many_arguments,
    reason = "Original ConvertToExternal boundary with fixed float/buffer/null-pool branches"
)]
pub fn convert_float_to_buffer(
    image: &ImageBundle<'_>,
    bits: usize,
    n: usize,
    endianness: JxlEndianness,
    stride: usize,
    out: &mut [u8],
    out_size: usize,
    orientation: Orientation,
    unpremul_alpha: bool,
) -> Status {
    let want_alpha = n == 2 || n == 4;
    let colors = if n <= 2 { 1 } else { 3 };
    let mut color = image.color();
    #[expect(
        unused_assignments,
        reason = "Preserve original empty owner construction before its conditional assignment"
    )]
    let mut unpremul = Image3::default();
    if image.alpha_is_premultiplied() && image.has_alpha() && unpremul_alpha {
        unpremul = Image3::create(color.xsize(), color.ysize())?;
        copy_image3_to(color, &mut unpremul)?;
        let alpha = image.alpha().expect("source requires alpha storage");
        for y in 0..unpremul.ysize() {
            // alpha.cc UnpremultiplyAlpha: std::max keeps its first operand on
            // unordered comparison, unlike Highway Min/Max in FloatToU32.
            for x in 0..unpremul.xsize() {
                let multiplier = 1.0 / max_f32(1.0f32 / (1u32 << 26) as f32, alpha.row(y)[x]);
                for c in 0..3 {
                    unpremul.plane_row_mut(c, y)[x] *= multiplier;
                }
            }
        }
        color = &unpremul;
    }
    let mut channels: [Option<&Plane<f32>>; CONVERT_MAX_CHANNELS] = [None; CONVERT_MAX_CHANNELS];
    let mut c = 0;
    while c < colors {
        channels[c] = Some(color.plane(c));
        c += 1;
    }
    if want_alpha {
        channels[c] = image.alpha();
        c += 1;
    }
    if n != c {
        return Err(StatusCode::GenericError);
    }
    convert_float_channels_to_buffer(
        &channels[..n],
        bits,
        endianness,
        stride,
        out,
        out_size,
        orientation,
    )
}

/// Source `UndoOrientation(undo_orientation, image, out, pool)` from
/// `dec_external_image.cc`: allocates through `image.memory_manager()` and
/// executes row tasks on `pool`.
pub fn undo_orientation_in<T: Sample>(
    orientation: Orientation,
    image: &Plane<T>,
    out: &mut Plane<T>,
    pool: Option<&ThreadPool>,
) -> Status {
    let w = image.xsize();
    let h = image.ysize();
    let memory_manager = image.memory_manager();
    if orientation == Orientation::FLIP_HORIZONTAL {
        *out = Plane::create_in(w, h, 0, memory_manager)?;
        // SAFETY: Exclusive borrow of `out` and shared borrow of `image` have
        // no thread affinity and stay exclusively owned/read for this call.
        unsafe {
            run_on_pool_exclusive_no_init(pool, 0, h as u32, out, |out, task, _| {
                let y = task as usize;
                let row_in = image.row(y);
                let row_out = out.row_mut(y);
                for x in 0..w {
                    row_out[w - x - 1] = row_in[x];
                }
                Ok(())
            })
        }?;
    } else if orientation == Orientation::ROTATE_180 {
        *out = Plane::create_in(w, h, 0, memory_manager)?;
        // SAFETY: As above.
        unsafe {
            run_on_pool_exclusive_no_init(pool, 0, h as u32, out, |out, task, _| {
                let y = task as usize;
                let row_in = image.row(y);
                let row_out = out.row_mut(h - y - 1);
                for x in 0..w {
                    row_out[w - x - 1] = row_in[x];
                }
                Ok(())
            })
        }?;
    } else if orientation == Orientation::FLIP_VERTICAL {
        *out = Plane::create_in(w, h, 0, memory_manager)?;
        // SAFETY: As above.
        unsafe {
            run_on_pool_exclusive_no_init(pool, 0, h as u32, out, |out, task, _| {
                let y = task as usize;
                let row_in = image.row(y);
                let row_out = out.row_mut(h - y - 1);
                row_out[..w].copy_from_slice(&row_in[..w]);
                Ok(())
            })
        }?;
    } else if orientation == Orientation::TRANSPOSE {
        *out = Plane::create_in(h, w, 0, memory_manager)?;
        // SAFETY: As above.
        unsafe {
            run_on_pool_exclusive_no_init(pool, 0, h as u32, out, |out, task, _| {
                let y = task as usize;
                let row_in = image.row(y);
                for (x, &sample) in row_in.iter().enumerate().take(w) {
                    out.row_mut(x)[y] = sample;
                }
                Ok(())
            })
        }?;
    } else if orientation == Orientation::ROTATE_90 {
        *out = Plane::create_in(h, w, 0, memory_manager)?;
        // SAFETY: As above.
        unsafe {
            run_on_pool_exclusive_no_init(pool, 0, h as u32, out, |out, task, _| {
                let y = task as usize;
                let row_in = image.row(y);
                for (x, &sample) in row_in.iter().enumerate().take(w) {
                    out.row_mut(x)[h - y - 1] = sample;
                }
                Ok(())
            })
        }?;
    } else if orientation == Orientation::ANTI_TRANSPOSE {
        *out = Plane::create_in(h, w, 0, memory_manager)?;
        // SAFETY: As above.
        unsafe {
            run_on_pool_exclusive_no_init(pool, 0, h as u32, out, |out, task, _| {
                let y = task as usize;
                let row_in = image.row(y);
                for (x, &sample) in row_in.iter().enumerate().take(w) {
                    out.row_mut(w - x - 1)[h - y - 1] = sample;
                }
                Ok(())
            })
        }?;
    } else if orientation == Orientation::ROTATE_270 {
        *out = Plane::create_in(h, w, 0, memory_manager)?;
        // SAFETY: As above.
        unsafe {
            run_on_pool_exclusive_no_init(pool, 0, h as u32, out, |out, task, _| {
                let y = task as usize;
                let row_in = image.row(y);
                for (x, &sample) in row_in.iter().enumerate().take(w) {
                    out.row_mut(w - x - 1)[y] = sample;
                }
                Ok(())
            })
        }?;
    }
    Ok(())
}

struct CallbackOpaqueGuard {
    callback: PixelCallback,
    run_opaque: *mut c_void,
}

impl CallbackOpaqueGuard {
    fn new(callback: PixelCallback) -> Self {
        Self {
            callback,
            run_opaque: std::ptr::null_mut(),
        }
    }

    fn reset(&mut self, next: *mut c_void) {
        if !self.run_opaque.is_null()
            && let Some(destroy) = self.callback.destroy
        {
            // SAFETY: `run_opaque` was returned by `callback.init` and the
            // caller of `convert_channels_to_external` guarantees `destroy`
            // stays valid for the duration of the call.
            unsafe { destroy(self.run_opaque) };
        }
        self.run_opaque = next;
    }
}

impl Drop for CallbackOpaqueGuard {
    fn drop(&mut self) {
        self.reset(std::ptr::null_mut());
    }
}

/// Complete upstream `ConvertChannelsToExternal` from
/// `lib/jxl/dec_external_image.cc`, supporting buffer or `PixelCallback`
/// output, custom `ThreadPool` execution, and `JxlMemoryManager` propagation.
///
/// # Safety
/// When `out_callback.is_present()` is true, its `init`, `run`, and `destroy`
/// function pointers and `init_opaque` must obey `jxl/decode.h` for the
/// duration of this call, must not unwind, and must be safe to call from any
/// thread of `pool`.
#[expect(
    clippy::too_many_arguments,
    reason = "Matches upstream ConvertChannelsToExternal signature"
)]
pub unsafe fn convert_channels_to_external(
    in_channels: &[Option<&Plane<f32>>],
    bits_per_sample: usize,
    float_out: bool,
    endianness: JxlEndianness,
    stride: usize,
    pool: Option<&ThreadPool>,
    out_image: Option<&mut [u8]>,
    out_size: usize,
    out_callback: PixelCallback,
    undo_orientation_mode: Orientation,
) -> Status {
    let n = in_channels.len();
    if n == 0 || n > CONVERT_MAX_CHANNELS {
        return Err(StatusCode::GenericError);
    }
    let Some(first_channel) = in_channels[0] else {
        return Err(StatusCode::GenericError);
    };
    let memory_manager = first_channel.memory_manager();
    if float_out {
        if bits_per_sample != 16 && bits_per_sample != 32 {
            return Err(StatusCode::GenericError);
        }
    } else if bits_per_sample == 0 || bits_per_sample > 16 {
        return Err(StatusCode::GenericError);
    }
    let has_out_image = out_image.is_some();
    if has_out_image == out_callback.is_present() {
        return Err(StatusCode::GenericError);
    }
    if let Some(ref out) = out_image {
        assert!(
            out_size <= out.len(),
            "source output allocation precondition"
        );
    }
    let mut channels = in_channels.to_vec();
    let bytes_per_channel = bits_per_sample.wrapping_add(7) / 8;
    let bytes_per_pixel = n * bytes_per_channel;

    let mut temp: [Plane<f32>; CONVERT_MAX_CHANNELS] = std::array::from_fn(|_| Plane::default());
    if undo_orientation_mode != Orientation::IDENTITY {
        for (channel, temp_plane) in channels.iter_mut().zip(temp.iter_mut()) {
            if let Some(ch) = *channel {
                undo_orientation_in(undo_orientation_mode, ch, temp_plane, pool)?;
                *channel = Some(&*temp_plane);
            }
        }
    }

    let w = channels[0].unwrap().xsize();
    let h = channels[0].unwrap().ysize();
    let row_size = bytes_per_pixel
        .checked_mul(w)
        .ok_or(StatusCode::GenericError)?;
    if stride < row_size {
        return Err(StatusCode::GenericError);
    }
    if !out_callback.is_present() {
        let total = h
            .wrapping_sub(1)
            .checked_mul(stride)
            .and_then(|v| v.checked_add(row_size))
            .ok_or(StatusCode::GenericError)?;
        if out_size < total {
            return Err(StatusCode::GenericError);
        }
    }

    let little = endianness == JxlEndianness::LITTLE
        || (endianness == JxlEndianness::NATIVE && cfg!(target_endian = "little"));
    let mut ones = Plane::default();
    for ch in &channels {
        if ch.is_none() {
            ones = Plane::create_in(w, 1, 0, memory_manager)?;
            fill_image(1.0, &mut ones);
            break;
        }
    }

    struct CallbackState<'a> {
        out_image: Option<&'a mut [u8]>,
        row_out_callback: Vec<Vec<u8>>,
        guard: CallbackOpaqueGuard,
        f16_cache: Plane<u16>,
        u32_cache: Plane<u32>,
    }

    let mut state = CallbackState {
        out_image,
        row_out_callback: Vec::new(),
        guard: CallbackOpaqueGuard::new(out_callback),
        f16_cache: Plane::default(),
        u32_cache: Plane::default(),
    };

    let init_out_callback = |state: &mut CallbackState<'_>, num_threads: usize| -> Status {
        if out_callback.is_present() {
            // SAFETY: Caller guarantees `out_callback` contract for this call.
            let opaque = unsafe { out_callback.init(num_threads, stride) };
            state.guard.reset(opaque);
            if state.guard.run_opaque.is_null() {
                return Err(StatusCode::GenericError);
            }
            state.row_out_callback.resize_with(num_threads, Vec::new);
            for row in &mut state.row_out_callback {
                row.resize(stride, 0);
            }
        }
        Ok(())
    };

    if float_out {
        if bits_per_sample == 16 {
            let swap_endianness = little != cfg!(target_endian = "little");
            // SAFETY: `state` is accessed exclusively under `run_on_pool_exclusive`,
            // holds no thread-affine values, and caller upholds the callback contract.
            unsafe {
                run_on_pool_exclusive(
                    pool,
                    0,
                    h as u32,
                    &mut state,
                    |state, num_threads| {
                        state.f16_cache = Plane::create_in(w, n * num_threads, 0, memory_manager)?;
                        init_out_callback(state, num_threads)
                    },
                    |state, task, thread| {
                        let y = task as usize;
                        for (c, ch) in channels.iter().enumerate().take(n) {
                            let row_in = ch.map_or_else(|| ones.row(0), |plane| plane.row(y));
                            let cache_row = state.f16_cache.row_mut(c + thread * n);
                            match decoder_target() {
                                Some(target) => float_to_f16_simd(target, row_in, cache_row, w),
                                None => float_to_f16(row_in, cache_row, w),
                            }
                        }
                        let row = if out_callback.is_present() {
                            &mut state.row_out_callback[thread][..row_size]
                        } else {
                            let out = state.out_image.as_deref_mut().expect("out_image present");
                            &mut out[stride * y..stride * y + row_size]
                        };
                        for x in 0..w {
                            for c in 0..n {
                                let at = (n * x + c) * 2;
                                row[at..at + 2].copy_from_slice(
                                    &state.f16_cache.row(c + thread * n)[x].to_ne_bytes(),
                                );
                            }
                        }
                        if swap_endianness {
                            for i in (0..w * n * 2).step_by(2) {
                                row.swap(i, i + 1);
                            }
                        }
                        if out_callback.is_present() {
                            let run = out_callback.run.expect("present callback has run");
                            run(
                                state.guard.run_opaque,
                                thread,
                                0,
                                y,
                                w,
                                state.row_out_callback[thread].as_ptr().cast(),
                            );
                        }
                        Ok(())
                    },
                )
            }?;
        } else {
            // SAFETY: As above.
            unsafe {
                run_on_pool_exclusive(
                    pool,
                    0,
                    h as u32,
                    &mut state,
                    |state, num_threads| init_out_callback(state, num_threads),
                    |state, task, thread| {
                        let y = task as usize;
                        let inputs: [&[f32]; CONVERT_MAX_CHANNELS] = std::array::from_fn(|c| {
                            if c >= n {
                                &[]
                            } else {
                                channels[c].map_or_else(|| ones.row(0), |ch| ch.row(y))
                            }
                        });
                        let row = if out_callback.is_present() {
                            &mut state.row_out_callback[thread][..row_size]
                        } else {
                            let out = state.out_image.as_deref_mut().expect("out_image present");
                            &mut out[stride * y..stride * y + row_size]
                        };
                        for x in 0..w {
                            for (c, input) in inputs.iter().enumerate().take(n) {
                                let at = (n * x + c) * 4;
                                let bits = input[x].to_bits();
                                let bytes = if little {
                                    bits.to_le_bytes()
                                } else {
                                    bits.to_be_bytes()
                                };
                                row[at..at + 4].copy_from_slice(&bytes);
                            }
                        }
                        if out_callback.is_present() {
                            let run = out_callback.run.expect("present callback has run");
                            run(
                                state.guard.run_opaque,
                                thread,
                                0,
                                y,
                                w,
                                state.row_out_callback[thread].as_ptr().cast(),
                            );
                        }
                        Ok(())
                    },
                )
            }?;
        }
    } else {
        let mul = ((1u64 << bits_per_sample) - 1) as f32;
        // SAFETY: As above.
        unsafe {
            run_on_pool_exclusive(
                pool,
                0,
                h as u32,
                &mut state,
                |state, num_threads| {
                    state.u32_cache = Plane::create_in(w, n * num_threads, 0, memory_manager)?;
                    init_out_callback(state, num_threads)
                },
                |state, task, thread| {
                    let y = task as usize;
                    for (c, ch) in channels.iter().enumerate().take(n) {
                        let row_in = ch.map_or_else(|| ones.row(0), |plane| plane.row(y));
                        let cache_row = state.u32_cache.row_mut(c + thread * n);
                        match decoder_target() {
                            Some(target) => float_to_u32_simd(
                                target,
                                row_in,
                                cache_row,
                                w,
                                mul,
                                bits_per_sample,
                            ),
                            None => float_to_u32(row_in, cache_row, w, mul, bits_per_sample),
                        }
                    }
                    let row = if out_callback.is_present() {
                        &mut state.row_out_callback[thread][..row_size]
                    } else {
                        let out = state.out_image.as_deref_mut().expect("out_image present");
                        &mut out[stride * y..stride * y + row_size]
                    };
                    for x in 0..w {
                        for c in 0..n {
                            let at = (n * x + c) * bytes_per_channel;
                            let value = state.u32_cache.row(c + thread * n)[x];
                            if bits_per_sample <= 8 {
                                row[at] = (value & 255) as u8;
                            } else {
                                let value = value as u16;
                                let bytes = if little {
                                    value.to_le_bytes()
                                } else {
                                    value.to_be_bytes()
                                };
                                row[at..at + 2].copy_from_slice(&bytes);
                            }
                        }
                    }
                    if out_callback.is_present() {
                        let run = out_callback.run.expect("present callback has run");
                        run(
                            state.guard.run_opaque,
                            thread,
                            0,
                            y,
                            w,
                            state.row_out_callback[thread].as_ptr().cast(),
                        );
                    }
                    Ok(())
                },
            )
        }?;
    }
    Ok(())
}

/// Complete upstream `ConvertToExternal` from `lib/jxl/dec_external_image.cc`,
/// supporting both caller-buffer and `PixelCallback` output, `ThreadPool`
/// execution, orientation undo, and alpha unpremultiplication.
///
/// # Safety
/// Same callback contract as [`convert_channels_to_external`].
#[expect(
    clippy::too_many_arguments,
    reason = "Matches upstream ConvertToExternal signature"
)]
pub unsafe fn convert_to_external(
    image: &ImageBundle<'_>,
    bits_per_sample: usize,
    float_out: bool,
    num_channels: usize,
    endianness: JxlEndianness,
    stride: usize,
    pool: Option<&ThreadPool>,
    out_image: Option<&mut [u8]>,
    out_size: usize,
    out_callback: PixelCallback,
    undo_orientation_mode: Orientation,
    unpremul_alpha: bool,
) -> Status {
    let want_alpha = num_channels == 2 || num_channels == 4;
    let colors = if num_channels <= 2 { 1 } else { 3 };
    let mut color = image.color();
    let memory_manager = color.memory_manager();
    #[expect(
        unused_assignments,
        reason = "Preserve original empty owner construction before its conditional assignment"
    )]
    let mut unpremul = Image3::default();
    if image.alpha_is_premultiplied() && image.has_alpha() && unpremul_alpha {
        unpremul = Image3::create_in(color.xsize(), color.ysize(), memory_manager)?;
        copy_image3_to(color, &mut unpremul)?;
        let alpha = image.alpha().expect("source requires alpha storage");
        for y in 0..unpremul.ysize() {
            for x in 0..unpremul.xsize() {
                let multiplier = 1.0 / max_f32(1.0f32 / (1u32 << 26) as f32, alpha.row(y)[x]);
                for c in 0..3 {
                    unpremul.plane_row_mut(c, y)[x] *= multiplier;
                }
            }
        }
        color = &unpremul;
    }
    let mut channels: [Option<&Plane<f32>>; CONVERT_MAX_CHANNELS] = [None; CONVERT_MAX_CHANNELS];
    let mut c = 0;
    while c < colors {
        channels[c] = Some(color.plane(c));
        c += 1;
    }
    if want_alpha {
        channels[c] = image.alpha();
        c += 1;
    }
    if num_channels != c {
        return Err(StatusCode::GenericError);
    }
    // SAFETY: Caller upholds the callback contract.
    unsafe {
        convert_channels_to_external(
            &channels[..num_channels],
            bits_per_sample,
            float_out,
            endianness,
            stride,
            pool,
            out_image,
            out_size,
            out_callback,
            undo_orientation_mode,
        )
    }
}

struct SafeCallbackCtx<'a, F> {
    stride: usize,
    on_row: &'a mut F,
    panic: Option<Box<dyn Any + Send>>,
}

unsafe extern "C" fn safe_cb_init(
    init_opaque: *mut c_void,
    _num_threads: usize,
    _num_pixels: usize,
) -> *mut c_void {
    init_opaque
}

unsafe extern "C" fn safe_cb_run<F: FnMut(usize, usize, usize, usize, &[u8])>(
    run_opaque: *mut c_void,
    thread_id: usize,
    x: usize,
    y: usize,
    num_pixels: usize,
    pixels: *const c_void,
) {
    // SAFETY: `run_opaque` points to our `SafeCallbackCtx` on the stack, and
    // `run_on_pool_exclusive` serializes all `safe_cb_run` invocations.
    let ctx = unsafe { &mut *run_opaque.cast::<SafeCallbackCtx<'_, F>>() };
    if ctx.panic.is_some() {
        return;
    }
    // SAFETY: `convert_channels_to_external` supplies a `stride`-byte buffer.
    let bytes = unsafe { std::slice::from_raw_parts(pixels.cast::<u8>(), ctx.stride) };
    if let Err(payload) = catch_unwind(AssertUnwindSafe(|| {
        (ctx.on_row)(thread_id, x, y, num_pixels, bytes);
    })) {
        ctx.panic = Some(payload);
    }
}

unsafe extern "C" fn safe_cb_destroy(_run_opaque: *mut c_void) {}

/// Safe Rust callback adapter over [`convert_channels_to_external`].
///
/// Invokes `on_row(thread_id, x, y, num_pixels, row_bytes)` once per scanline,
/// where `row_bytes` has length `stride` and holds the converted scanline in
/// its leading `num_pixels * num_channels * bytes_per_channel` bytes.
#[expect(
    clippy::too_many_arguments,
    reason = "Safe mirror of convert_channels_to_external"
)]
pub fn convert_channels_to_callback<F>(
    in_channels: &[Option<&Plane<f32>>],
    bits_per_sample: usize,
    float_out: bool,
    endianness: JxlEndianness,
    stride: usize,
    pool: Option<&ThreadPool>,
    undo_orientation_mode: Orientation,
    mut on_row: F,
) -> Status
where
    F: FnMut(usize, usize, usize, usize, &[u8]) + Send,
{
    let mut ctx = SafeCallbackCtx {
        stride,
        on_row: &mut on_row,
        panic: None,
    };
    let callback = PixelCallback::new(
        Some(safe_cb_init),
        Some(safe_cb_run::<F>),
        Some(safe_cb_destroy),
        (&raw mut ctx).cast::<c_void>(),
    );
    // SAFETY: `ctx` stays alive for the call, callbacks never unwind across
    // FFI, and `convert_channels_to_external` serializes invocations under
    // `run_on_pool_exclusive`.
    let status = unsafe {
        convert_channels_to_external(
            in_channels,
            bits_per_sample,
            float_out,
            endianness,
            stride,
            pool,
            None,
            0,
            callback,
            undo_orientation_mode,
        )
    };
    if let Some(payload) = ctx.panic {
        resume_unwind(payload);
    }
    status
}

/// Safe Rust callback adapter over [`convert_to_external`].
#[expect(
    clippy::too_many_arguments,
    reason = "Safe mirror of convert_to_external"
)]
pub fn convert_to_callback<F>(
    image: &ImageBundle<'_>,
    bits_per_sample: usize,
    float_out: bool,
    num_channels: usize,
    endianness: JxlEndianness,
    stride: usize,
    pool: Option<&ThreadPool>,
    undo_orientation_mode: Orientation,
    unpremul_alpha: bool,
    mut on_row: F,
) -> Status
where
    F: FnMut(usize, usize, usize, usize, &[u8]) + Send,
{
    let mut ctx = SafeCallbackCtx {
        stride,
        on_row: &mut on_row,
        panic: None,
    };
    let callback = PixelCallback::new(
        Some(safe_cb_init),
        Some(safe_cb_run::<F>),
        Some(safe_cb_destroy),
        (&raw mut ctx).cast::<c_void>(),
    );
    // SAFETY: Same as `convert_channels_to_callback`.
    let status = unsafe {
        convert_to_external(
            image,
            bits_per_sample,
            float_out,
            num_channels,
            endianness,
            stride,
            pool,
            None,
            0,
            callback,
            undo_orientation_mode,
            unpremul_alpha,
        )
    };
    if let Some(payload) = ctx.panic {
        resume_unwind(payload);
    }
    status
}
