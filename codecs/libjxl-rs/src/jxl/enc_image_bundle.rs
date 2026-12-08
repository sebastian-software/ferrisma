// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! Color transformation helpers for `Image3F` and `ImageBundle` from
//! `lib/jxl/enc_image_bundle.{h,cc}`: `ApplyColorTransform`,
//! `ImageBundle::TransformTo`, `ImageBundle::CopyTo`, and `TransformIfNeeded`.
//!
//! Language-required deviations:
//! - In C++, `ApplyColorTransform` permits `out` to alias `color` for in-place
//!   row-by-row transforms (`ToXYB` without `linear`, `ImageBundle::TransformTo`).
//!   Rust separates the disjoint out-of-place call ([`apply_color_transform`])
//!   from the in-place call ([`apply_color_transform_in_place`]) so neither
//!   creates aliasing mutable/shared references.
//! - The per-row CMS loop runs through `run_on_pool_exclusive`, which preserves
//!   the runner's thread count and thread indices (`thread` passed to
//!   `BufSrc`/`BufDst`/`Run`) while serializing access to `ColorSpaceTransform`
//!   and the output image.

use super::base::data_parallel::{ThreadPool, run_on_pool_exclusive};
use super::base::rect::Rect;
use super::base::status::{Status, StatusCode, StatusOr};
use super::cms_interface::JxlCmsInterface;
use super::color_encoding_internal::ColorEncoding;
use super::color_space_transform::ColorSpaceTransform;
use super::image::{Image3F, ImageF, Plane};
use super::image_bundle::ImageBundle;
use super::image_ops::{copy_image_to, copy_image3_to};

/// Transforms a single row `y` (relative to `rect`) through an initialized
/// `ColorSpaceTransform` and writes the de-interleaved output into `out_rows`.
///
/// # Safety
/// `c_transform` must be initialized for `rect.xsize()` pixels and `thread`
/// must be within the initialized thread count; its CMS callbacks must uphold
/// the `cms_interface.h` contract.
#[expect(
    clippy::too_many_arguments,
    reason = "Internal row helper matching ApplyColorTransform's row body"
)]
unsafe fn transform_row_into(
    c_transform: &mut ColorSpaceTransform,
    c_current: &ColorEncoding,
    is_gray: bool,
    xsize: usize,
    thread: usize,
    row_in0: &[f32],
    row_in1: &[f32],
    row_in2: &[f32],
    row_black: Option<&[f32]>,
) -> StatusOr<*const f32> {
    // SAFETY: Caller guarantees initialized transform and valid thread index.
    let mutable_src_buf = unsafe { c_transform.buf_src(thread) };
    let src_buf: *const f32 = if is_gray {
        row_in0.as_ptr()
    } else if c_current.is_cmyk() {
        let Some(row_in3) = row_black else {
            return Err(StatusCode::GenericError);
        };
        // SAFETY: CMS contract provides at least `4 * xsize` floats for CMYK.
        let src_slice = unsafe { std::slice::from_raw_parts_mut(mutable_src_buf, 4 * xsize) };
        for x in 0..xsize {
            // CMYK convention in JXL: 0 = max ink, 1 = white
            src_slice[4 * x] = row_in0[x];
            src_slice[4 * x + 1] = row_in1[x];
            src_slice[4 * x + 2] = row_in2[x];
            src_slice[4 * x + 3] = row_in3[x];
        }
        mutable_src_buf.cast_const()
    } else {
        // SAFETY: CMS contract provides at least `3 * xsize` floats for RGB.
        let src_slice = unsafe { std::slice::from_raw_parts_mut(mutable_src_buf, 3 * xsize) };
        for x in 0..xsize {
            src_slice[3 * x] = row_in0[x];
            src_slice[3 * x + 1] = row_in1[x];
            src_slice[3 * x + 2] = row_in2[x];
        }
        mutable_src_buf.cast_const()
    };
    // SAFETY: Caller guarantees initialized transform and valid thread index.
    let dst_buf = unsafe { c_transform.buf_dst(thread) };
    // SAFETY: `src_buf` holds `xsize` pixels of `c_current`, `dst_buf` holds
    // `xsize` pixels of `c_desired`, and `thread` is within bounds.
    unsafe { c_transform.run(thread, src_buf, dst_buf, xsize) }?;
    Ok(dst_buf.cast_const())
}

/// De-interleaves `dst_buf` into `out_rows` for `xsize` pixels.
///
/// # Safety
/// `dst_buf` must be readable for `xsize` floats when `is_gray`, or `3 * xsize`
/// floats otherwise.
unsafe fn deinterleave_row(
    is_gray: bool,
    xsize: usize,
    dst_buf: *const f32,
    out_rows: [&mut [f32]; 3],
) {
    let [row_out0, row_out1, row_out2] = out_rows;
    if is_gray {
        // SAFETY: Caller guarantees `xsize` readable floats.
        let dst = unsafe { std::slice::from_raw_parts(dst_buf, xsize) };
        row_out0[..xsize].copy_from_slice(dst);
        row_out1[..xsize].copy_from_slice(dst);
        row_out2[..xsize].copy_from_slice(dst);
    } else {
        // SAFETY: Caller guarantees `3 * xsize` readable floats.
        let dst = unsafe { std::slice::from_raw_parts(dst_buf, 3 * xsize) };
        for x in 0..xsize {
            row_out0[x] = dst[3 * x];
            row_out1[x] = dst[3 * x + 1];
            row_out2[x] = dst[3 * x + 2];
        }
    }
}

/// `ApplyColorTransform` from `enc_image_bundle.cc` for distinct source and
/// destination images.
///
/// # Safety
/// `cms` callbacks and opaque pointers must remain valid for the duration of
/// this call and obey `cms_interface.h`, including non-unwinding execution and
/// valid per-thread buffer lifetimes.
#[expect(
    clippy::too_many_arguments,
    reason = "Preserve the source's ApplyColorTransform parameters"
)]
pub unsafe fn apply_color_transform(
    c_current: &ColorEncoding,
    intensity_target: f32,
    color: &Image3F,
    black: Option<&ImageF>,
    rect: Rect,
    c_desired: &ColorEncoding,
    cms: &JxlCmsInterface,
    pool: Option<&ThreadPool>,
    out: &mut Image3F,
) -> Status {
    // Changing IsGray is probably a bug.
    if c_current.is_gray() != c_desired.is_gray() {
        return Err(StatusCode::GenericError);
    }
    let is_gray = c_current.is_gray();
    let memory_manager = color.memory_manager();
    if out.xsize() < rect.xsize() || out.ysize() < rect.ysize() {
        *out = Image3F::create_in(rect.xsize(), rect.ysize(), memory_manager)?;
    } else {
        out.shrink_to(rect.xsize(), rect.ysize())?;
    }

    let mut c_transform = ColorSpaceTransform::new(cms);
    let mut state = (&mut c_transform, &mut *out);
    let init =
        |state: &mut (&mut ColorSpaceTransform, &mut Image3F), num_threads: usize| -> Status {
            // SAFETY: Caller upholds the CMS contract through this call.
            unsafe {
                state.0.init(
                    c_current,
                    c_desired,
                    intensity_target,
                    rect.xsize(),
                    num_threads,
                )
            }
        };
    let transform_row =
        |state: &mut (&mut ColorSpaceTransform, &mut Image3F), y: u32, thread: usize| -> Status {
            let y = y as usize;
            let row_y = rect.y0() + y;
            let x0 = rect.x0();
            let xsize = rect.xsize();
            let row_in0 = &color.plane_row(0, row_y)[x0..x0 + xsize];
            let row_in1 = &color.plane_row(1, row_y)[x0..x0 + xsize];
            let row_in2 = &color.plane_row(2, row_y)[x0..x0 + xsize];
            let row_black = black.map(|b| &b.row(row_y)[x0..x0 + xsize]);
            // SAFETY: Transform initialized by `init`; `thread` comes from the runner.
            let dst_buf = unsafe {
                transform_row_into(
                    state.0, c_current, is_gray, xsize, thread, row_in0, row_in1, row_in2,
                    row_black,
                )?
            };
            let out_rows = state.1.plane_rows_mut(y);
            // SAFETY: `dst_buf` was populated for `xsize` pixels by `run`.
            unsafe { deinterleave_row(is_gray, xsize, dst_buf, out_rows) };
            Ok(())
        };
    // SAFETY: `state` holds no thread-affine values; exclusive locking ensures
    // serialized access to `ColorSpaceTransform` and `out`.
    unsafe {
        run_on_pool_exclusive(
            pool,
            0,
            rect.ysize() as u32,
            &mut state,
            init,
            transform_row,
        )
    }
}

/// `ApplyColorTransform` from `enc_image_bundle.cc` when `color` and `out` are
/// the same image (as in `ToXYB` without `linear` and `ImageBundle::TransformTo`).
/// `rect` must start at `(0, 0)` and fit inside `color`.
///
/// # Safety
/// Same CMS contract as [`apply_color_transform`].
#[expect(
    clippy::too_many_arguments,
    reason = "Preserve the source's ApplyColorTransform parameters"
)]
pub unsafe fn apply_color_transform_in_place(
    c_current: &ColorEncoding,
    intensity_target: f32,
    color: &mut Image3F,
    black: Option<&ImageF>,
    rect: Rect,
    c_desired: &ColorEncoding,
    cms: &JxlCmsInterface,
    pool: Option<&ThreadPool>,
) -> Status {
    if c_current.is_gray() != c_desired.is_gray() {
        return Err(StatusCode::GenericError);
    }
    if rect.x0() != 0
        || rect.y0() != 0
        || rect.xsize() > color.xsize()
        || rect.ysize() > color.ysize()
    {
        return Err(StatusCode::GenericError);
    }
    let is_gray = c_current.is_gray();
    color.shrink_to(rect.xsize(), rect.ysize())?;

    let mut c_transform = ColorSpaceTransform::new(cms);
    let mut state = (&mut c_transform, &mut *color);
    let init =
        |state: &mut (&mut ColorSpaceTransform, &mut Image3F), num_threads: usize| -> Status {
            // SAFETY: Caller upholds the CMS contract through this call.
            unsafe {
                state.0.init(
                    c_current,
                    c_desired,
                    intensity_target,
                    rect.xsize(),
                    num_threads,
                )
            }
        };
    let transform_row =
        |state: &mut (&mut ColorSpaceTransform, &mut Image3F), y: u32, thread: usize| -> Status {
            let y = y as usize;
            let xsize = rect.xsize();
            let dst_buf = {
                let row_in0 = &state.1.plane_row(0, y)[..xsize];
                let row_in1 = &state.1.plane_row(1, y)[..xsize];
                let row_in2 = &state.1.plane_row(2, y)[..xsize];
                let row_black = black.map(|b| &b.row(y)[..xsize]);
                // SAFETY: Transform initialized by `init`; `thread` comes from the runner.
                // `transform_row_into` finishes reading `row_in*` before returning `dst_buf`.
                unsafe {
                    transform_row_into(
                        state.0, c_current, is_gray, xsize, thread, row_in0, row_in1, row_in2,
                        row_black,
                    )?
                }
            };
            let out_rows = state.1.plane_rows_mut(y);
            // SAFETY: `dst_buf` was populated for `xsize` pixels by `run`, and
            // borrows of `row_in*` ended above.
            unsafe { deinterleave_row(is_gray, xsize, dst_buf, out_rows) };
            Ok(())
        };
    // SAFETY: `state` holds no thread-affine values; exclusive locking ensures
    // serialized access to `ColorSpaceTransform` and `color`.
    unsafe {
        run_on_pool_exclusive(
            pool,
            0,
            rect.ysize() as u32,
            &mut state,
            init,
            transform_row,
        )
    }
}

/// `TransformIfNeeded` from `enc_image_bundle.cc`: transforms `in_bundle` into
/// `store` when its color encoding differs from `c_desired` or it has a black
/// channel, otherwise returns `&in_bundle` leaving `store` untouched.
///
/// # Safety
/// Same CMS contract as [`apply_color_transform`].
pub unsafe fn transform_if_needed<'a, 'm>(
    in_bundle: &'a ImageBundle<'m>,
    c_desired: &ColorEncoding,
    cms: &JxlCmsInterface,
    pool: Option<&ThreadPool>,
    store: &'a mut ImageBundle<'m>,
) -> StatusOr<&'a ImageBundle<'m>> {
    if in_bundle.c_current().same_color_encoding(c_desired) && !in_bundle.has_black() {
        return Ok(in_bundle);
    }
    let memory_manager = in_bundle.memory_manager();
    let mut color = Image3F::create_in(
        in_bundle.color().xsize(),
        in_bundle.color().ysize(),
        memory_manager,
    )?;
    copy_image3_to(in_bundle.color(), &mut color)?;
    let mut color_opt = Some(color);
    store.set_from_image(&mut color_opt, in_bundle.c_current())?;

    if in_bundle.has_extra_channels() {
        let mut extra_channels = Vec::with_capacity(in_bundle.extra_channels().len());
        for extra_channel in in_bundle.extra_channels() {
            let mut ec = Plane::create_in(
                extra_channel.xsize(),
                extra_channel.ysize(),
                0,
                memory_manager,
            )?;
            copy_image_to(extra_channel, &mut ec)?;
            extra_channels.push(ec);
        }
        store.set_extra_channels(extra_channels)?;
    }

    // SAFETY: Caller upholds the CMS contract.
    unsafe { store.transform_to(c_desired, cms, pool) }?;
    Ok(&*store)
}
