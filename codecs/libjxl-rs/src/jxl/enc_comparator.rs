// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! Comparator trait and `ComputeScore` from lib/jxl/enc_comparator.{h,cc}.

use super::base::data_parallel::ThreadPool;
use super::base::float::max_f32;
use super::base::status::Status;
use super::cms_interface::JxlCmsInterface;
use super::color_encoding_internal::ColorEncoding;
use super::enc_gamma_correct::{linear_to_srgb8_direct, srgb8_to_linear_direct};
use super::enc_image_bundle::transform_if_needed;
use super::image::{Image3F, ImageF};
use super::image_bundle::ImageBundle;

/// Abstract image comparator (`Comparator` in `enc_comparator.h`).
pub trait Comparator {
    /// Sets the reference image; the first image to compare.
    /// # Safety
    /// Implementations that invoke a CMS must satisfy `cms_interface.h`.
    unsafe fn set_reference_image(&mut self, ref_image: &ImageBundle<'_>) -> Status;

    /// Compares `actual` with the reference image.
    /// # Safety
    /// Implementations that invoke a CMS must satisfy `cms_interface.h`.
    unsafe fn compare_with(
        &self,
        actual: &ImageBundle<'_>,
        diffmap: Option<&mut ImageF>,
        score: Option<&mut f32>,
    ) -> Status;

    fn good_quality_score(&self) -> f32;
    fn bad_quality_score(&self) -> f32;
}

fn alpha_blend_channel(
    input: &Image3F,
    c: usize,
    background_linear: f32,
    alpha: &ImageF,
    out: &mut Image3F,
) {
    let background = linear_to_srgb8_direct(f64::from(background_linear)) as f32;
    let xsize = out.xsize();
    let ysize = out.ysize();
    for y in 0..ysize {
        let row_a = alpha.row(y);
        let row_i = input.plane_row(c, y);
        let row_o = out.plane_row_mut(c, y);
        for x in 0..xsize {
            let a = row_a[x];
            if a <= 0.0f32 {
                row_o[x] = background_linear;
            } else if a >= 1.0f32 {
                row_o[x] = row_i[x];
            } else {
                let w_fg = a;
                let w_bg = 1.0f32 - w_fg;
                let fg = w_fg * (linear_to_srgb8_direct(f64::from(row_i[x])) as f32);
                let bg = w_bg * background;
                row_o[x] = srgb8_to_linear_direct(f64::from(fg + bg)) as f32;
            }
        }
    }
}

fn copy_image_bundle<'a>(
    src: &'a ImageBundle<'a>,
) -> super::base::status::StatusOr<ImageBundle<'a>> {
    use super::image::Image3F;
    use super::image_ops::{copy_image_to, copy_image3_to};
    let mm = src.memory_manager();
    let mut dst = ImageBundle::new_in(mm, src.metadata());
    dst.origin = src.origin;
    dst.blend = src.blend;
    dst.blendmode = src.blendmode;
    dst.duration = src.duration;
    dst.timecode = src.timecode;
    dst.name = src.name.clone();
    if src.has_color() {
        let mut color = Image3F::create_in(src.xsize(), src.ysize(), mm)?;
        copy_image3_to(src.color(), &mut color)?;
        let mut opt = Some(color);
        dst.set_from_image(&mut opt, src.c_current())?;
    }
    if !src.extra_channels().is_empty() {
        let mut ecs = Vec::with_capacity(src.extra_channels().len());
        for ec in src.extra_channels() {
            let mut copy = ImageF::create_in(ec.xsize(), ec.ysize(), 0, mm)?;
            copy_image_to(ec, &mut copy)?;
            ecs.push(copy);
        }
        dst.set_extra_channels(ecs)?;
    }
    Ok(dst)
}

fn alpha_blend_in_place(background_linear: f32, io_linear_srgb: &mut ImageBundle<'_>) {
    use super::image_ops::copy_image_to;
    if !io_linear_srgb.has_alpha() {
        return;
    }
    let background = linear_to_srgb8_direct(f64::from(background_linear)) as f32;
    let xsize = io_linear_srgb.xsize();
    let ysize = io_linear_srgb.ysize();
    let mm = io_linear_srgb.memory_manager();
    let mut alpha_copy = ImageF::create_in(xsize, ysize, 0, mm).expect("alpha copy alloc");
    copy_image_to(io_linear_srgb.alpha().expect("has_alpha"), &mut alpha_copy).expect("alpha copy");
    for c in 0..3 {
        let color = io_linear_srgb.color_mut();
        for y in 0..ysize {
            let row_a = alpha_copy.row(y);
            let row_o = color.plane_row_mut(c, y);
            for x in 0..xsize {
                let a = row_a[x];
                if a <= 0.0f32 {
                    row_o[x] = background_linear;
                } else if a >= 1.0f32 {
                    // unchanged
                } else {
                    let w_fg = a;
                    let w_bg = 1.0f32 - w_fg;
                    let fg = w_fg * (linear_to_srgb8_direct(f64::from(row_o[x])) as f32);
                    let bg = w_bg * background;
                    row_o[x] = srgb8_to_linear_direct(f64::from(fg + bg)) as f32;
                }
            }
        }
    }
    let _ = alpha_blend_channel;
}

unsafe fn compute_score_impl(
    rgb0: &ImageBundle<'_>,
    rgb1: &ImageBundle<'_>,
    comparator: &mut dyn Comparator,
    distmap: Option<&mut ImageF>,
    score: &mut f32,
) -> Status {
    // SAFETY: Caller upholds CMS contract.
    unsafe {
        comparator.set_reference_image(rgb0)?;
        comparator.compare_with(rgb1, distmap, Some(score))?;
    }
    Ok(())
}

/// `ComputeScore` from `enc_comparator.cc`.
///
/// # Safety
/// `cms` callbacks and opaque pointers must satisfy `cms_interface.h`.
#[expect(clippy::too_many_arguments, reason = "mirrors the source signature")]
pub unsafe fn compute_score(
    rgb0: &ImageBundle<'_>,
    rgb1: &ImageBundle<'_>,
    comparator: &mut dyn Comparator,
    cms: &JxlCmsInterface,
    score: &mut f32,
    diffmap: Option<&mut ImageF>,
    pool: Option<&ThreadPool>,
    ignore_alpha: bool,
) -> Status {
    let memory_manager = rgb0.memory_manager();
    let metadata0 = rgb0.metadata().expect("rgb0 metadata").clone();
    let mut store0 = ImageBundle::new_in(memory_manager, Some(&metadata0));
    let target0 = ColorEncoding::linear_srgb(rgb0.c_current().is_gray());
    // SAFETY: Caller upholds CMS contract.
    let linear_srgb0 = unsafe { transform_if_needed(rgb0, target0, cms, pool, &mut store0)? };

    let metadata1 = rgb1.metadata().expect("rgb1 metadata").clone();
    let mut store1 = ImageBundle::new_in(memory_manager, Some(&metadata1));
    let target1 = ColorEncoding::linear_srgb(rgb1.c_current().is_gray());
    // SAFETY: Caller upholds CMS contract.
    let linear_srgb1 = unsafe { transform_if_needed(rgb1, target1, cms, pool, &mut store1)? };

    if ignore_alpha || (!rgb0.has_alpha() && !rgb1.has_alpha()) {
        // SAFETY: Caller upholds CMS contract.
        return unsafe {
            compute_score_impl(linear_srgb0, linear_srgb1, comparator, diffmap, score)
        };
    }

    let mut diffmap_black = ImageF::default();
    let mut dist_black = 0.0f32;
    {
        let mut blended_black0 = copy_image_bundle(linear_srgb0)?;
        let mut blended_black1 = copy_image_bundle(linear_srgb1)?;
        alpha_blend_in_place(0.0f32, &mut blended_black0);
        alpha_blend_in_place(0.0f32, &mut blended_black1);
        // SAFETY: Caller upholds CMS contract.
        unsafe {
            compute_score_impl(
                &blended_black0,
                &blended_black1,
                comparator,
                Some(&mut diffmap_black),
                &mut dist_black,
            )?;
        }
    }

    let mut diffmap_white = ImageF::default();
    let mut dist_white = 0.0f32;
    {
        let mut blended_white0 = copy_image_bundle(linear_srgb0)?;
        let mut blended_white1 = copy_image_bundle(linear_srgb1)?;
        alpha_blend_in_place(1.0f32, &mut blended_white0);
        alpha_blend_in_place(1.0f32, &mut blended_white1);
        // SAFETY: Caller upholds CMS contract.
        unsafe {
            compute_score_impl(
                &blended_white0,
                &blended_white1,
                comparator,
                Some(&mut diffmap_white),
                &mut dist_white,
            )?;
        }
    }

    if let Some(diffmap) = diffmap {
        let xsize = rgb0.xsize();
        let ysize = rgb0.ysize();
        *diffmap = ImageF::create_in(xsize, ysize, 0, memory_manager)?;
        for y in 0..ysize {
            let row_black = diffmap_black.row(y);
            let row_white = diffmap_white.row(y);
            let row_out = diffmap.row_mut(y);
            for x in 0..xsize {
                row_out[x] = max_f32(row_black[x], row_white[x]);
            }
        }
    }
    *score = max_f32(dist_black, dist_white);
    Ok(())
}
