// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! One-lane Highway `ToXYB`, `LinearRGBRowToXYB`, `ComputePremulAbsorb`,
//! `ScaleXYB`, `ScaleXYBRow`, and `RgbToYcbcr` from `lib/jxl/enc_xyb.{h,cc}`,
//! with `OpsinAbsorbance`, `StoreXYB`, `LinearRGBToXYB`, `LinearSRGBToXYB`,
//! `SRGBToXYB`, `SRGBToXYBAndLinear`, and the CMS `ApplyColorTransform` branch
//! of `ToXYB`. Highway's scalar Mul is `scalar_mul`; MulAdd adds its product in
//! a separate binary32 operation. The pinned AArch64 and x86-64 objects contain
//! no fused operation in this unit.
use super::base::data_parallel::{ThreadPool, run_on_pool_exclusive_no_init};
use super::base::fast_math::cube_root_and_add;
use super::base::hwy_scalar::zero_if_negative;
use super::base::rect::Rect;
use super::base::status::{Status, StatusCode};
use super::cms::opsin_params::{
    OPSIN_ABSORBANCE_BIAS, OPSIN_ABSORBANCE_MATRIX, SCALED_XYB_OFFSET, SCALED_XYB_SCALE,
};
use super::cms::transfer_functions_scalar::srgb_display_from_encoded;
use super::cms_interface::JxlCmsInterface;
use super::color_encoding_internal::ColorEncoding;
use super::dct::scalar_mul;
use super::enc_image_bundle::{apply_color_transform, apply_color_transform_in_place};
use super::frame_dimensions::GROUP_DIM;
use super::image::{Image3F, ImageF};
use super::image_ops::copy_image3_to;
use super::memory_manager_internal::AlignedMemory;

/// Lanes(HWY_FULL(float)) of the scalar target.
const N: usize = 1;

/// The direct (no-CMS) ToXYB branch that a color encoding selects, decided in
/// source order: first SameColorEncoding with LinearSRGB of the same grayness,
/// then IsSRGB. Other encodings take `ApplyColorTransform` via
/// [`to_xyb_with_cms`] and have no value of this type.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum XybInputEncoding {
    LinearSrgb,
    Srgb,
}
impl XybInputEncoding {
    pub fn new(c_current: &ColorEncoding) -> Option<Self> {
        let c_linear_srgb = ColorEncoding::linear_srgb(c_current.is_gray());
        if c_linear_srgb.same_color_encoding(c_current) {
            Some(Self::LinearSrgb)
        } else if c_current.is_srgb() {
            Some(Self::Srgb)
        } else {
            None
        }
    }
}

fn mul_add(mul: f32, x: f32, add: f32) -> f32 {
    scalar_mul(mul, x) + add
}

// 4x3 matrix * 3x1 SIMD vectors
fn opsin_absorbance(r: f32, g: f32, b: f32, premul_absorb: &[f32]) -> [f32; 3] {
    let bias = &OPSIN_ABSORBANCE_BIAS;
    let m0 = premul_absorb[0];
    let m1 = premul_absorb[N];
    let m2 = premul_absorb[2 * N];
    let m3 = premul_absorb[3 * N];
    let m4 = premul_absorb[4 * N];
    let m5 = premul_absorb[5 * N];
    let m6 = premul_absorb[6 * N];
    let m7 = premul_absorb[7 * N];
    let m8 = premul_absorb[8 * N];
    let mixed0 = mul_add(m0, r, mul_add(m1, g, mul_add(m2, b, bias[0])));
    let mixed1 = mul_add(m3, r, mul_add(m4, g, mul_add(m5, b, bias[1])));
    let mixed2 = mul_add(m6, r, mul_add(m7, g, mul_add(m8, b, bias[2])));
    [mixed0, mixed1, mixed2]
}

fn store_xyb(r: f32, g: f32, b: f32) -> [f32; 3] {
    let half = 0.5f32;
    [scalar_mul(half, r - g), scalar_mul(half, r + g), b]
}

// Converts one RGB vector to XYB.
fn linear_rgb_to_xyb(r: f32, g: f32, b: f32, premul_absorb: &[f32]) -> [f32; 3] {
    let [mut mixed0, mut mixed1, mut mixed2] = opsin_absorbance(r, g, b, premul_absorb);

    // mixed* should be non-negative even for wide-gamut, so clamp to zero.
    mixed0 = zero_if_negative(mixed0);
    mixed1 = zero_if_negative(mixed1);
    mixed2 = zero_if_negative(mixed2);

    mixed0 = cube_root_and_add(mixed0, premul_absorb[9 * N]);
    mixed1 = cube_root_and_add(mixed1, premul_absorb[10 * N]);
    mixed2 = cube_root_and_add(mixed2, premul_absorb[11 * N]);
    store_xyb(mixed0, mixed1, mixed2)

    // For wide-gamut inputs, r/g/b and valx (but not y/z) are often negative.
}

/// Original LinearRGBRowToXYB, in place over the first `xsize` samples of the
/// three rows.
pub fn linear_rgb_row_to_xyb(
    row0: &mut [f32],
    row1: &mut [f32],
    row2: &mut [f32],
    premul_absorb: &[f32],
    xsize: usize,
) {
    let mut x = 0;
    while x < xsize {
        let r = row0[x];
        let g = row1[x];
        let b = row2[x];
        [row0[x], row1[x], row2[x]] = linear_rgb_to_xyb(r, g, b, premul_absorb);
        x += N;
    }
}

// Input/output uses the codec.h scaling: nominally 0-1 if in-gamut.
fn linear_from_srgb(encoded: f32) -> f32 {
    srgb_display_from_encoded(encoded)
}

fn linear_srgb_to_xyb(
    premul_absorb: &[f32],
    pool: Option<&ThreadPool>,
    image: &mut Image3F,
) -> Status {
    let xsize = image.xsize();
    let ysize = image.ysize();

    let process_row = |image: &mut Image3F, task: u32, _thread: usize| -> Status {
        let y = task as usize;
        let [row0, row1, row2] = image.plane_rows_mut(y);

        let mut x = 0;
        while x < xsize {
            let in_r = row0[x];
            let in_g = row1[x];
            let in_b = row2[x];
            [row0[x], row1[x], row2[x]] = linear_rgb_to_xyb(in_r, in_g, in_b, premul_absorb);
            x += N;
        }
        Ok(())
    };
    // SAFETY: The rows write only the exclusively borrowed image and read the
    // constants through a shared borrow; neither holds a thread-affine value.
    unsafe { run_on_pool_exclusive_no_init(pool, 0, ysize as u32, image, process_row) }?;
    Ok(())
}

fn srgb_to_xyb(premul_absorb: &[f32], pool: Option<&ThreadPool>, image: &mut Image3F) -> Status {
    let xsize = image.xsize();
    let ysize = image.ysize();

    let process_row = |image: &mut Image3F, task: u32, _thread: usize| -> Status {
        let y = task as usize;
        let [row0, row1, row2] = image.plane_rows_mut(y);

        let mut x = 0;
        while x < xsize {
            let in_r = linear_from_srgb(row0[x]);
            let in_g = linear_from_srgb(row1[x]);
            let in_b = linear_from_srgb(row2[x]);
            [row0[x], row1[x], row2[x]] = linear_rgb_to_xyb(in_r, in_g, in_b, premul_absorb);
            x += N;
        }
        Ok(())
    };
    // SAFETY: As in linear_srgb_to_xyb.
    unsafe { run_on_pool_exclusive_no_init(pool, 0, ysize as u32, image, process_row) }?;
    Ok(())
}

fn srgb_to_xyb_and_linear(
    premul_absorb: &[f32],
    pool: Option<&ThreadPool>,
    image: &mut Image3F,
    linear: &mut Image3F,
) -> Status {
    let xsize = image.xsize();
    let ysize = image.ysize();

    let mut images = (image, linear);
    let process_row =
        |(image, linear): &mut (&mut Image3F, &mut Image3F), task: u32, _thread: usize| -> Status {
            let y = task as usize;
            let [row_image0, row_image1, row_image2] = image.plane_rows_mut(y);
            let [row_linear0, row_linear1, row_linear2] = linear.plane_rows_mut(y);

            let mut x = 0;
            while x < xsize {
                let in_r = linear_from_srgb(row_image0[x]);
                let in_g = linear_from_srgb(row_image1[x]);
                let in_b = linear_from_srgb(row_image2[x]);

                row_linear0[x] = in_r;
                row_linear1[x] = in_g;
                row_linear2[x] = in_b;

                [row_image0[x], row_image1[x], row_image2[x]] =
                    linear_rgb_to_xyb(in_r, in_g, in_b, premul_absorb);
                x += N;
            }
            Ok(())
        };
    // SAFETY: The rows write only the two exclusively borrowed, distinct
    // images and read the constants through a shared borrow; none of them
    // holds a thread-affine value.
    unsafe { run_on_pool_exclusive_no_init(pool, 0, ysize as u32, &mut images, process_row) }?;
    Ok(())
}

/// Original ComputePremulAbsorb: nine scaled absorbance entries followed by
/// three negated bias cube roots, each broadcast to one lane.
pub fn compute_premul_absorb(intensity_target: f32, premul_absorb: &mut [f32]) {
    let mul = intensity_target / 255.0;
    for j in 0..3 {
        for i in 0..3 {
            let absorb = OPSIN_ABSORBANCE_MATRIX[j][i] * mul;
            premul_absorb[(j * 3 + i) * N] = absorb;
        }
    }
    for i in 0..3 {
        let neg_bias_cbrt = -OPSIN_ABSORBANCE_BIAS[i].cbrt();
        premul_absorb[(9 + i) * N] = neg_bias_cbrt;
    }
}

fn same_size(a: (usize, usize), b: (usize, usize)) -> bool {
    a == b
}

/// Original ToXYB for an admitted input encoding. This is different from
/// Butteraugli's OpsinDynamicsImage() in the sense that it does not contain a
/// sensitivity multiplier based on the blurred image.
pub fn to_xyb(
    c_current: XybInputEncoding,
    intensity_target: f32,
    black: Option<&ImageF>,
    pool: Option<&ThreadPool>,
    image: &mut Image3F,
    linear: Option<&mut Image3F>,
) -> Status {
    // HWY_DYNAMIC_DISPATCH(ToXYB): the encoder's own selection, off by
    // default (port ADR 0004, "Encoder path").
    if let Some(target) = super::hwy::encoder_target() {
        return super::enc_xyb_simd::to_xyb_simd(
            target,
            c_current,
            intensity_target,
            black,
            pool,
            image,
            linear,
        );
    }
    let image_size = (image.xsize(), image.ysize());
    if let Some(black) = black
        && !same_size(image_size, (black.xsize(), black.ysize()))
    {
        return Err(StatusCode::GenericError);
    }
    if let Some(linear) = &linear
        && !same_size(image_size, (linear.xsize(), linear.ysize()))
    {
        return Err(StatusCode::GenericError);
    }

    let memory_manager = image.memory_manager();
    if !memory_manager.is_some() {
        return Err(StatusCode::GenericError);
    }

    // Pre-broadcasted constants
    let mut mem = AlignedMemory::create(memory_manager, N * 12 * size_of::<f32>(), 0)?;
    let premul_absorb = mem.f32s_mut();
    compute_premul_absorb(intensity_target, premul_absorb);

    // Linear sRGB inputs are rare but can be useful for the fastest encoders, for
    // which undoing the sRGB transfer function would be a large part of the cost.
    match c_current {
        XybInputEncoding::LinearSrgb => {
            // This only happens if kitten or slower, moving ImageBundle might be
            // possible but the encoder is much slower than this copy.
            if let Some(linear) = linear {
                copy_image3_to(image, linear)?;
            }
            linear_srgb_to_xyb(premul_absorb, pool, image)?;
        }
        // Common case: already sRGB, can avoid the color transform
        XybInputEncoding::Srgb => {
            // Common case: can avoid allocating/copying
            if let Some(linear) = linear {
                // Slow encoder also wants linear sRGB.
                srgb_to_xyb_and_linear(premul_absorb, pool, image, linear)?;
            } else {
                srgb_to_xyb(premul_absorb, pool, image)?;
            }
        }
    }
    Ok(())
}

/// Complete `ToXYB` from `enc_xyb.cc`, including the CMS `ApplyColorTransform`
/// branch for non-sRGB enum encodings, ICC profiles, and CMYK (`black` plane).
///
/// # Safety
/// When `c_current` is neither linear sRGB nor sRGB, `cms` must satisfy the
/// `apply_color_transform` callback contract for the duration of this call.
pub unsafe fn to_xyb_with_cms(
    c_current: &ColorEncoding,
    intensity_target: f32,
    black: Option<&ImageF>,
    pool: Option<&ThreadPool>,
    image: &mut Image3F,
    cms: &JxlCmsInterface,
    linear: Option<&mut Image3F>,
) -> Status {
    if let Some(target) = super::hwy::encoder_target() {
        // SAFETY: Caller upholds the CMS contract.
        return unsafe {
            super::enc_xyb_simd::to_xyb_with_cms_simd(
                target,
                c_current,
                intensity_target,
                black,
                pool,
                image,
                cms,
                linear,
            )
        };
    }
    let image_size = (image.xsize(), image.ysize());
    if let Some(black) = black
        && !same_size(image_size, (black.xsize(), black.ysize()))
    {
        return Err(StatusCode::GenericError);
    }
    if let Some(linear) = &linear
        && !same_size(image_size, (linear.xsize(), linear.ysize()))
    {
        return Err(StatusCode::GenericError);
    }

    let memory_manager = image.memory_manager();
    if !memory_manager.is_some() {
        return Err(StatusCode::GenericError);
    }

    // Pre-broadcasted constants
    let mut mem = AlignedMemory::create(memory_manager, N * 12 * size_of::<f32>(), 0)?;
    let premul_absorb = mem.f32s_mut();
    compute_premul_absorb(intensity_target, premul_absorb);

    let c_linear_srgb = ColorEncoding::linear_srgb(c_current.is_gray());
    if c_linear_srgb.same_color_encoding(c_current) {
        if let Some(linear) = linear {
            copy_image3_to(image, linear)?;
        }
        linear_srgb_to_xyb(premul_absorb, pool, image)?;
        return Ok(());
    }

    if c_current.is_srgb() {
        if let Some(linear) = linear {
            srgb_to_xyb_and_linear(premul_absorb, pool, image, linear)?;
        } else {
            srgb_to_xyb(premul_absorb, pool, image)?;
        }
        return Ok(());
    }

    let rect = Rect::new(0, 0, image.xsize(), image.ysize());
    if let Some(linear) = linear {
        // SAFETY: Caller upholds the CMS contract.
        unsafe {
            apply_color_transform(
                c_current,
                intensity_target,
                image,
                black,
                rect,
                c_linear_srgb,
                cms,
                pool,
                linear,
            )
        }?;
        copy_image3_to(linear, image)?;
    } else {
        // SAFETY: Caller upholds the CMS contract.
        unsafe {
            apply_color_transform_in_place(
                c_current,
                intensity_target,
                image,
                black,
                rect,
                c_linear_srgb,
                cms,
                pool,
            )
        }?;
    }
    linear_srgb_to_xyb(premul_absorb, pool, image)
}

/// `ScaleXYBRow` from `enc_xyb.cc`.
pub fn scale_xyb_row(row0: &mut [f32], row1: &mut [f32], row2: &mut [f32], xsize: usize) {
    for x in 0..xsize {
        row2[x] = (row2[x] - row1[x] + SCALED_XYB_OFFSET[2]) * SCALED_XYB_SCALE[2];
        row0[x] = (row0[x] + SCALED_XYB_OFFSET[0]) * SCALED_XYB_SCALE[0];
        row1[x] = (row1[x] + SCALED_XYB_OFFSET[1]) * SCALED_XYB_SCALE[1];
    }
}

/// `ScaleXYB` from `enc_xyb.cc`.
pub fn scale_xyb(opsin: &mut Image3F) {
    let xsize = opsin.xsize();
    for y in 0..opsin.ysize() {
        let [row0, row1, row2] = opsin.plane_rows_mut(y);
        scale_xyb_row(row0, row1, row2, xsize);
    }
}

/// `RgbToYcbcr` from `enc_xyb.cc` for distinct input and output planes.
pub fn rgb_to_ycbcr(
    r_plane: &ImageF,
    g_plane: &ImageF,
    b_plane: &ImageF,
    y_plane: &mut ImageF,
    cb_plane: &mut ImageF,
    cr_plane: &mut ImageF,
    pool: Option<&ThreadPool>,
) -> Status {
    if let Some(target) = super::hwy::encoder_target() {
        return super::enc_xyb_simd::rgb_to_ycbcr_simd(
            target, r_plane, g_plane, b_plane, y_plane, cb_plane, cr_plane, pool,
        );
    }
    let xsize = r_plane.xsize();
    let ysize = r_plane.ysize();
    if xsize == 0 || ysize == 0 {
        return Ok(());
    }

    // Full-range BT.601 as defined by JFIF Clause 7:
    // https://www.itu.int/rec/T-REC-T.871-201105-I/en
    let k128 = 128.0f32 / 255.0;
    let kr = 0.299f32;
    let kg = 0.587f32;
    let kb = 0.114f32;
    let k_amp_r = 0.701f32;
    let k_amp_b = 0.886f32;
    let k_diff_r = k_amp_r + kr;
    let k_diff_b = k_amp_b + kb;
    let k_norm_r = 1.0f32 / (k_amp_r + (kg + kb));
    let k_norm_b = 1.0f32 / (kr + (kg + k_amp_b));

    const GROUP_AREA: usize = GROUP_DIM * GROUP_DIM;
    let lines_per_group = GROUP_AREA.div_ceil(xsize);
    let num_stripes = ysize.div_ceil(lines_per_group);
    let mut outputs = (y_plane, cb_plane, cr_plane);
    let transform =
        |(y_plane, cb_plane, cr_plane): &mut (&mut ImageF, &mut ImageF, &mut ImageF),
         idx: u32,
         _thread: usize|
         -> Status {
            let y0 = (idx as usize) * lines_per_group;
            let y1 = (y0 + lines_per_group).min(ysize);
            for y in y0..y1 {
                let r_row = r_plane.row(y);
                let g_row = g_plane.row(y);
                let b_row = b_plane.row(y);
                let y_row = y_plane.row_mut(y);
                let cb_row = cb_plane.row_mut(y);
                let cr_row = cr_plane.row_mut(y);
                for x in 0..xsize {
                    let r = r_row[x];
                    let g = g_row[x];
                    let b = b_row[x];
                    let r_base = scalar_mul(r, kr);
                    let r_diff = scalar_mul(r, k_diff_r);
                    let g_base = scalar_mul(g, kg);
                    let b_base = scalar_mul(b, kb);
                    let b_diff = scalar_mul(b, k_diff_b);
                    let y_base = r_base + (g_base + b_base);
                    let y_vec = y_base - k128;
                    let cb_vec = scalar_mul(b_diff - y_base, k_norm_b);
                    let cr_vec = scalar_mul(r_diff - y_base, k_norm_r);
                    y_row[x] = y_vec;
                    cb_row[x] = cb_vec;
                    cr_row[x] = cr_vec;
                }
            }
            Ok(())
        };
    // SAFETY: The stripes write only the three exclusively borrowed output
    // planes and read the three shared input planes; none holds thread-affine values.
    unsafe { run_on_pool_exclusive_no_init(pool, 0, num_stripes as u32, &mut outputs, transform) }
}

/// In-place `RgbToYcbcr` on an `Image3F` (`Y` -> plane 0, `Cb` -> plane 1,
/// `Cr` -> plane 2).
pub fn rgb_to_ycbcr_in_place(image: &mut Image3F, pool: Option<&ThreadPool>) -> Status {
    if let Some(target) = super::hwy::encoder_target() {
        return super::enc_xyb_simd::rgb_to_ycbcr_in_place_simd(target, image, pool);
    }
    let xsize = image.xsize();
    let ysize = image.ysize();
    if xsize == 0 || ysize == 0 {
        return Ok(());
    }

    let k128 = 128.0f32 / 255.0;
    let kr = 0.299f32;
    let kg = 0.587f32;
    let kb = 0.114f32;
    let k_amp_r = 0.701f32;
    let k_amp_b = 0.886f32;
    let k_diff_r = k_amp_r + kr;
    let k_diff_b = k_amp_b + kb;
    let k_norm_r = 1.0f32 / (k_amp_r + (kg + kb));
    let k_norm_b = 1.0f32 / (kr + (kg + k_amp_b));

    const GROUP_AREA: usize = GROUP_DIM * GROUP_DIM;
    let lines_per_group = GROUP_AREA.div_ceil(xsize);
    let num_stripes = ysize.div_ceil(lines_per_group);
    let transform = |image: &mut Image3F, idx: u32, _thread: usize| -> Status {
        let y0 = (idx as usize) * lines_per_group;
        let y1 = (y0 + lines_per_group).min(ysize);
        for y in y0..y1 {
            let [row0, row1, row2] = image.plane_rows_mut(y);
            for x in 0..xsize {
                let r = row0[x];
                let g = row1[x];
                let b = row2[x];
                let r_base = scalar_mul(r, kr);
                let r_diff = scalar_mul(r, k_diff_r);
                let g_base = scalar_mul(g, kg);
                let b_base = scalar_mul(b, kb);
                let b_diff = scalar_mul(b, k_diff_b);
                let y_base = r_base + (g_base + b_base);
                row0[x] = y_base - k128;
                row1[x] = scalar_mul(b_diff - y_base, k_norm_b);
                row2[x] = scalar_mul(r_diff - y_base, k_norm_r);
            }
        }
        Ok(())
    };
    // SAFETY: The stripes write only the exclusively borrowed image; it holds no
    // thread-affine values.
    unsafe { run_on_pool_exclusive_no_init(pool, 0, num_stripes as u32, image, transform) }
}
