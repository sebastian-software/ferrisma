// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! Butteraugli SIMD kernels from lib/jxl/butteraugli/butteraugli.cc for the
//! NEON and AVX2 targets (port ADR 0004), written once against [`SimdF32`].
//!
//! Every function inside `HWY_NAMESPACE` of `butteraugli.cc` compiles under
//! `HWY_ATTR` (which enables FMA on both NEON and AVX2), so both Highway vector
//! ops (`MulAdd`, `MulSub`) and scalar loops inside `HWY_NAMESPACE` fuse
//! multiply-add instructions.

use super::base::status::{Status, StatusCode};
use super::butteraugli::{
    BlurTemp, ButteraugliParams, INV_LOG2E, NORM1_HF, NORM1_HF_X, NORM1_MF, NORM1_MF_X, NORM1_UHF,
    NORM1_UHF_X, PsychoImage, W_HF_MALTA, W_HF_MALTA_X, W_MF_MALTA, W_MF_MALTA_X, W_UHF_MALTA,
    W_UHF_MALTA_X, WMUL, blur, blur_in_place, combine_channels_for_masking_impl,
    combine_channels_to_diffmap_impl, mask_dc_y, mask_impl, mask_psycho_image_impl, mask_y,
    padded_malta_unit,
};
use super::hwy::{Kernel, SimdF32, Target, dispatch};
use super::image::{Image3F, ImageF};
use super::image_ops::zero_fill_image;
use super::render_pipeline::simd_transfer::fast_log2f;

#[inline(always)]
fn maximum_clamp_d<D: SimdF32>(d: D, v: D::V, max_val: f64) -> D::V {
    let mul = d.set(0.724216145665f64 as f32);
    let maxval = d.set(max_val as f32);
    let if_pos = d.mul_add(d.sub(v, maxval), mul, maxval);
    let if_neg = d.mul_sub(d.add(v, maxval), mul, maxval);
    let pos_or_v = d.if_then_else(d.ge(v, maxval), if_pos, v);
    d.if_then_else(d.lt(v, d.neg(maxval)), if_neg, pos_or_v)
}

#[inline(always)]
fn remove_range_around_zero_d<D: SimdF32>(d: D, kw: f64, x: D::V) -> D::V {
    let w = d.set(kw as f32);
    d.if_then_else(
        d.gt(x, w),
        d.sub(x, w),
        d.if_then_else_zero(d.lt(x, d.neg(w)), d.add(x, w)),
    )
}

#[inline(always)]
fn amplify_range_around_zero_d<D: SimdF32>(d: D, kw: f64, x: D::V) -> D::V {
    let w = d.set(kw as f32);
    d.if_then_else(
        d.gt(x, w),
        d.add(x, w),
        d.if_then_else(d.lt(x, d.neg(w)), d.sub(x, w), d.add(x, x)),
    )
}

#[inline(always)]
fn xyb_low_freq_to_vals_d<D: SimdF32>(d: D, xyb_lf: &mut Image3F) {
    let xmul = d.set(33.832837186260f64 as f32);
    let ymul = d.set(14.458268100570f64 as f32);
    let bmul = d.set(49.87984651440f64 as f32);
    let y_to_b_mul = d.set(-0.362267051518f64 as f32);
    let xsize = xyb_lf.xsize();
    let ysize = xyb_lf.ysize();
    let [px, py, pb] = xyb_lf.planes_mut();
    for y in 0..ysize {
        let row_x = px.row_mut(y);
        let row_y = py.row_mut(y);
        let row_b = pb.row_mut(y);
        let mut x = 0;
        while x < xsize {
            let vx = d.load(&row_x[x..]);
            let vy = d.load(&row_y[x..]);
            let vb = d.load(&row_b[x..]);
            let b = d.mul_add(y_to_b_mul, vy, vb);
            d.store(d.mul(vx, xmul), &mut row_x[x..]);
            d.store(d.mul(vy, ymul), &mut row_y[x..]);
            d.store(d.mul(b, bmul), &mut row_b[x..]);
            x += D::LANES;
        }
    }
}

#[inline(always)]
fn suppress_x_by_y_d<D: SimdF32>(d: D, in_y: &ImageF, inout_x: &mut ImageF) -> Status {
    if inout_x.xsize() != in_y.xsize() || inout_x.ysize() != in_y.ysize() {
        return Err(StatusCode::GenericError);
    }
    let xsize = in_y.xsize();
    let ysize = in_y.ysize();
    let s = 0.653020556257f64;
    let sv = d.set(s as f32);
    let one_minus_s = d.set((1.0 - s) as f32);
    let ywv = d.set(46.0f32);
    for y in 0..ysize {
        let row_y = in_y.row(y);
        let row_x = inout_x.row_mut(y);
        let mut x = 0;
        while x < xsize {
            let vx = d.load(&row_x[x..]);
            let vy = d.load(&row_y[x..]);
            let scaler = d.mul_add(d.div(ywv, d.mul_add(vy, vy, ywv)), one_minus_s, sv);
            d.store(d.mul(scaler, vx), &mut row_x[x..]);
            x += D::LANES;
        }
    }
    Ok(())
}

#[inline(always)]
fn subtract_d<D: SimdF32>(d: D, a: &ImageF, b: &ImageF, c: &mut ImageF) {
    let xsize = a.xsize();
    let ysize = a.ysize();
    for y in 0..ysize {
        let row_a = a.row(y);
        let row_b = b.row(y);
        let row_c = c.row_mut(y);
        let mut x = 0;
        while x < xsize {
            d.store(
                d.sub(d.load(&row_a[x..]), d.load(&row_b[x..])),
                &mut row_c[x..],
            );
            x += D::LANES;
        }
    }
}

#[inline(always)]
fn subtract_in_place_d<D: SimdF32>(d: D, a_and_c: &mut ImageF, b: &ImageF) {
    let xsize = a_and_c.xsize();
    let ysize = a_and_c.ysize();
    for y in 0..ysize {
        let row_b = b.row(y);
        let row_c = a_and_c.row_mut(y);
        let mut x = 0;
        while x < xsize {
            let v = d.sub(d.load(&row_c[x..]), d.load(&row_b[x..]));
            d.store(v, &mut row_c[x..]);
            x += D::LANES;
        }
    }
}

#[inline(always)]
fn separate_lf_and_mf_d<D: SimdF32>(
    d: D,
    params: &ButteraugliParams,
    xyb: &Image3F,
    lf: &mut Image3F,
    mf: &mut Image3F,
    blur_temp: &mut BlurTemp,
) -> Status {
    let sigma_lf = 7.15593339443f64 as f32;
    for i in 0..3 {
        blur(xyb.plane(i), sigma_lf, params, blur_temp, lf.plane_mut(i))?;
        subtract_d(d, xyb.plane(i), lf.plane(i), mf.plane_mut(i));
    }
    xyb_low_freq_to_vals_d(d, lf);
    Ok(())
}

#[inline(always)]
fn separate_lf_and_mf_in_place_d<D: SimdF32>(
    d: D,
    params: &ButteraugliParams,
    xyb_and_mf: &mut Image3F,
    lf: &mut Image3F,
    blur_temp: &mut BlurTemp,
) -> Status {
    let sigma_lf = 7.15593339443f64 as f32;
    for i in 0..3 {
        blur(
            xyb_and_mf.plane(i),
            sigma_lf,
            params,
            blur_temp,
            lf.plane_mut(i),
        )?;
        subtract_in_place_d(d, xyb_and_mf.plane_mut(i), lf.plane(i));
    }
    xyb_low_freq_to_vals_d(d, lf);
    Ok(())
}

#[inline(always)]
fn separate_mf_and_hf_d<D: SimdF32>(
    d: D,
    params: &ButteraugliParams,
    mf: &mut Image3F,
    hf: &mut [ImageF; 2],
    blur_temp: &mut BlurTemp,
) -> Status {
    let sigma_hf = 3.22489901262f64 as f32;
    let xsize = mf.xsize();
    let ysize = mf.ysize();
    let memory_manager = mf.plane(0).memory_manager();
    hf[0] = ImageF::create_in(xsize, ysize, 0, memory_manager)?;
    hf[1] = ImageF::create_in(xsize, ysize, 0, memory_manager)?;
    for i in 0..3 {
        if i == 2 {
            blur_in_place(mf.plane_mut(i), sigma_hf, params, blur_temp)?;
            break;
        }
        for y in 0..ysize {
            let row_mf = mf.plane_row(i, y);
            let row_hf = hf[i].row_mut(y);
            let mut x = 0;
            while x < xsize {
                d.store(d.load(&row_mf[x..]), &mut row_hf[x..]);
                x += D::LANES;
            }
        }
        blur_in_place(mf.plane_mut(i), sigma_hf, params, blur_temp)?;
        let remove_mf_range = 0.29f64;
        let add_mf_range = 0.1f64;
        if i == 0 {
            for y in 0..ysize {
                let row_mf = mf.plane_row_mut(0, y);
                let row_hf = hf[0].row_mut(y);
                let mut x = 0;
                while x < xsize {
                    let mut mfv = d.load(&row_mf[x..]);
                    let hfv = d.sub(d.load(&row_hf[x..]), mfv);
                    mfv = remove_range_around_zero_d(d, remove_mf_range, mfv);
                    d.store(mfv, &mut row_mf[x..]);
                    d.store(hfv, &mut row_hf[x..]);
                    x += D::LANES;
                }
            }
        } else {
            for y in 0..ysize {
                let row_mf = mf.plane_row_mut(1, y);
                let row_hf = hf[1].row_mut(y);
                let mut x = 0;
                while x < xsize {
                    let mut mfv = d.load(&row_mf[x..]);
                    let hfv = d.sub(d.load(&row_hf[x..]), mfv);
                    mfv = amplify_range_around_zero_d(d, add_mf_range, mfv);
                    d.store(mfv, &mut row_mf[x..]);
                    d.store(hfv, &mut row_hf[x..]);
                    x += D::LANES;
                }
            }
        }
    }
    let [hf0, hf1] = hf;
    suppress_x_by_y_d(d, hf1, hf0)?;
    Ok(())
}

#[inline(always)]
fn separate_hf_and_uhf_d<D: SimdF32>(
    d: D,
    params: &ButteraugliParams,
    hf: &mut [ImageF; 2],
    uhf: &mut [ImageF; 2],
    blur_temp: &mut BlurTemp,
) -> Status {
    let xsize = hf[0].xsize();
    let ysize = hf[0].ysize();
    let memory_manager = hf[0].memory_manager();
    let sigma_uhf = 1.56416327805f64 as f32;
    uhf[0] = ImageF::create_in(xsize, ysize, 0, memory_manager)?;
    uhf[1] = ImageF::create_in(xsize, ysize, 0, memory_manager)?;
    for i in 0..2 {
        for y in 0..ysize {
            let row_uhf = uhf[i].row_mut(y);
            let row_hf = hf[i].row(y);
            row_uhf[..xsize].copy_from_slice(&row_hf[..xsize]);
        }
        blur_in_place(&mut hf[i], sigma_uhf, params, blur_temp)?;
        let remove_hf_range = 1.5f64;
        let add_hf_range = 0.132f64;
        let remove_uhf_range = 0.04f64;
        let maxclamp_hf = 28.4691806922f64;
        let maxclamp_uhf = 5.19175294647f64;
        let mul_y_hf = d.set(2.155f64 as f32);
        let mul_y_uhf = d.set(2.69313763794f64 as f32);
        if i == 0 {
            for y in 0..ysize {
                let row_uhf = uhf[0].row_mut(y);
                let row_hf = hf[0].row_mut(y);
                let mut x = 0;
                while x < xsize {
                    let mut hfv = d.load(&row_hf[x..]);
                    let mut uhfv = d.sub(d.load(&row_uhf[x..]), hfv);
                    hfv = remove_range_around_zero_d(d, remove_hf_range, hfv);
                    uhfv = remove_range_around_zero_d(d, remove_uhf_range, uhfv);
                    d.store(hfv, &mut row_hf[x..]);
                    d.store(uhfv, &mut row_uhf[x..]);
                    x += D::LANES;
                }
            }
        } else {
            for y in 0..ysize {
                let row_uhf = uhf[1].row_mut(y);
                let row_hf = hf[1].row_mut(y);
                let mut x = 0;
                while x < xsize {
                    let mut hfv = d.load(&row_hf[x..]);
                    hfv = maximum_clamp_d(d, hfv, maxclamp_hf);
                    let mut uhfv = d.sub(d.load(&row_uhf[x..]), hfv);
                    uhfv = maximum_clamp_d(d, uhfv, maxclamp_uhf);
                    uhfv = d.mul(uhfv, mul_y_uhf);
                    d.store(uhfv, &mut row_uhf[x..]);

                    hfv = d.mul(hfv, mul_y_hf);
                    hfv = amplify_range_around_zero_d(d, add_hf_range, hfv);
                    d.store(hfv, &mut row_hf[x..]);
                    x += D::LANES;
                }
            }
        }
    }
    Ok(())
}

#[inline(always)]
fn sum4<D: SimdF32>(d: D, a: D::V, b: D::V, c: D::V, e: D::V) -> D::V {
    d.add(d.add(a, b), d.add(c, e))
}
#[inline(always)]
fn sum5<D: SimdF32>(d: D, a: D::V, b: D::V, c: D::V, e: D::V, f: D::V) -> D::V {
    sum4(d, a, b, c, d.add(e, f))
}
#[inline(always)]
#[expect(clippy::too_many_arguments, reason = "7-tap Malta kernel sum")]
fn sum7<D: SimdF32>(d: D, a: D::V, b: D::V, c: D::V, e: D::V, f: D::V, g: D::V, h: D::V) -> D::V {
    sum4(d, a, b, c, sum4(d, e, f, g, h))
}
#[inline(always)]
#[expect(clippy::too_many_arguments, reason = "9-tap Malta kernel sum")]
fn sum9<D: SimdF32>(
    d: D,
    a: D::V,
    b: D::V,
    c: D::V,
    e: D::V,
    f: D::V,
    g: D::V,
    h: D::V,
    i: D::V,
    j: D::V,
) -> D::V {
    d.add(d.add(sum4(d, a, b, c, e), sum4(d, f, g, h, i)), j)
}

#[inline(always)]
fn malta_unit_lf_d<D: SimdF32>(d: D, buf: &[f32], center_idx: usize, xs: isize) -> D::V {
    let xs3 = 3 * xs;
    let load = |off: isize| d.load(&buf[(center_idx as isize + off) as usize..]);
    let center = load(0);

    let sum_yconst = sum5(d, load(-4), load(-2), center, load(2), load(4));
    let mut retval = d.mul(sum_yconst, sum_yconst);

    let sum = sum5(
        d,
        load(-xs3 - xs),
        load(-xs - xs),
        center,
        load(xs + xs),
        load(xs3 + xs),
    );
    retval = d.mul_add(sum, sum, retval);

    let sum = sum5(
        d,
        load(-xs3 - 3),
        load(-xs - xs - 2),
        center,
        load(xs + xs + 2),
        load(xs3 + 3),
    );
    retval = d.mul_add(sum, sum, retval);

    let sum = sum5(
        d,
        load(-xs3 + 3),
        load(-xs - xs + 2),
        center,
        load(xs + xs - 2),
        load(xs3 - 3),
    );
    retval = d.mul_add(sum, sum, retval);

    let sum = sum5(
        d,
        load(-xs3 - xs + 1),
        load(-xs - xs + 1),
        center,
        load(xs + xs - 1),
        load(xs3 + xs - 1),
    );
    retval = d.mul_add(sum, sum, retval);

    let sum = sum5(
        d,
        load(-xs3 - xs - 1),
        load(-xs - xs - 1),
        center,
        load(xs + xs + 1),
        load(xs3 + xs + 1),
    );
    retval = d.mul_add(sum, sum, retval);

    let sum = sum5(
        d,
        load(-4 - xs),
        load(-2 - xs),
        center,
        load(2 + xs),
        load(4 + xs),
    );
    retval = d.mul_add(sum, sum, retval);

    let sum = sum5(
        d,
        load(-4 + xs),
        load(-2 + xs),
        center,
        load(2 - xs),
        load(4 - xs),
    );
    retval = d.mul_add(sum, sum, retval);

    let sum = sum5(
        d,
        load(-xs3 - 2),
        load(-xs - xs - 1),
        center,
        load(xs + xs + 1),
        load(xs3 + 2),
    );
    retval = d.mul_add(sum, sum, retval);

    let sum = sum5(
        d,
        load(-xs3 + 2),
        load(-xs - xs + 1),
        center,
        load(xs + xs - 1),
        load(xs3 - 2),
    );
    retval = d.mul_add(sum, sum, retval);

    let sum = sum5(
        d,
        load(-xs - xs - 3),
        load(-xs - 2),
        center,
        load(xs + 2),
        load(xs + xs + 3),
    );
    retval = d.mul_add(sum, sum, retval);

    let sum = sum5(
        d,
        load(-xs - xs + 3),
        load(-xs + 2),
        center,
        load(xs - 2),
        load(xs + xs - 3),
    );
    retval = d.mul_add(sum, sum, retval);

    let sum = sum5(
        d,
        load(xs + xs - 4),
        load(xs - 2),
        center,
        load(-xs + 2),
        load(-xs - xs + 4),
    );
    retval = d.mul_add(sum, sum, retval);

    let sum = sum5(
        d,
        load(-xs - xs - 4),
        load(-xs - 2),
        center,
        load(xs + 2),
        load(xs + xs + 4),
    );
    retval = d.mul_add(sum, sum, retval);

    let sum = sum5(
        d,
        load(-xs3 - xs - 2),
        load(-xs - xs - 1),
        center,
        load(xs + xs + 1),
        load(xs3 + xs + 2),
    );
    retval = d.mul_add(sum, sum, retval);

    let sum = sum5(
        d,
        load(-xs3 - xs + 2),
        load(-xs - xs + 1),
        center,
        load(xs + xs - 1),
        load(xs3 + xs - 2),
    );
    retval = d.mul_add(sum, sum, retval);

    retval
}

#[inline(always)]
fn malta_unit_hf_d<D: SimdF32>(d: D, buf: &[f32], center_idx: usize, xs: isize) -> D::V {
    let xs3 = 3 * xs;
    let load = |off: isize| d.load(&buf[(center_idx as isize + off) as usize..]);
    let center = load(0);

    let sum_yconst = sum9(
        d,
        load(-4),
        load(-3),
        load(-2),
        load(-1),
        center,
        load(1),
        load(2),
        load(3),
        load(4),
    );
    let mut retval = d.mul(sum_yconst, sum_yconst);

    let sum = sum9(
        d,
        load(-xs3 - xs),
        load(-xs3),
        load(-xs - xs),
        load(-xs),
        center,
        load(xs),
        load(xs + xs),
        load(xs3),
        load(xs3 + xs),
    );
    retval = d.mul_add(sum, sum, retval);

    let sum = sum7(
        d,
        load(-xs3 - 3),
        load(-xs - xs - 2),
        load(-xs - 1),
        center,
        load(xs + 1),
        load(xs + xs + 2),
        load(xs3 + 3),
    );
    retval = d.mul_add(sum, sum, retval);

    let sum = sum7(
        d,
        load(-xs3 + 3),
        load(-xs - xs + 2),
        load(-xs + 1),
        center,
        load(xs - 1),
        load(xs + xs - 2),
        load(xs3 - 3),
    );
    retval = d.mul_add(sum, sum, retval);

    let sum = sum9(
        d,
        load(-xs3 - xs + 1),
        load(-xs3 + 1),
        load(-xs - xs + 1),
        load(-xs),
        center,
        load(xs),
        load(xs + xs - 1),
        load(xs3 - 1),
        load(xs3 + xs - 1),
    );
    retval = d.mul_add(sum, sum, retval);

    let sum = sum9(
        d,
        load(-xs3 - xs - 1),
        load(-xs3 - 1),
        load(-xs - xs - 1),
        load(-xs),
        center,
        load(xs),
        load(xs + xs + 1),
        load(xs3 + 1),
        load(xs3 + xs + 1),
    );
    retval = d.mul_add(sum, sum, retval);

    let sum = sum9(
        d,
        load(-4 - xs),
        load(-3 - xs),
        load(-2 - xs),
        load(-1),
        center,
        load(1),
        load(2 + xs),
        load(3 + xs),
        load(4 + xs),
    );
    retval = d.mul_add(sum, sum, retval);

    let sum = sum9(
        d,
        load(-4 + xs),
        load(-3 + xs),
        load(-2 + xs),
        load(-1),
        center,
        load(1),
        load(2 - xs),
        load(3 - xs),
        load(4 - xs),
    );
    retval = d.mul_add(sum, sum, retval);

    let sum = sum7(
        d,
        load(-xs3 - 2),
        load(-xs - xs - 1),
        load(-xs - 1),
        center,
        load(xs + 1),
        load(xs + xs + 1),
        load(xs3 + 2),
    );
    retval = d.mul_add(sum, sum, retval);

    let sum = sum7(
        d,
        load(-xs3 + 2),
        load(-xs - xs + 1),
        load(-xs + 1),
        center,
        load(xs - 1),
        load(xs + xs - 1),
        load(xs3 - 2),
    );
    retval = d.mul_add(sum, sum, retval);

    let sum = sum7(
        d,
        load(-xs - xs - 3),
        load(-xs - 2),
        load(-xs - 1),
        center,
        load(xs + 1),
        load(xs + 2),
        load(xs + xs + 3),
    );
    retval = d.mul_add(sum, sum, retval);

    let sum = sum7(
        d,
        load(-xs - xs + 3),
        load(-xs + 2),
        load(-xs + 1),
        center,
        load(xs - 1),
        load(xs - 2),
        load(xs + xs - 3),
    );
    retval = d.mul_add(sum, sum, retval);

    let sum = sum9(
        d,
        load(xs - 4),
        load(xs - 3),
        load(xs - 2),
        load(-1),
        center,
        load(1),
        load(-xs + 2),
        load(-xs + 3),
        load(-xs + 4),
    );
    retval = d.mul_add(sum, sum, retval);

    let sum = sum9(
        d,
        load(-xs - 4),
        load(-xs - 3),
        load(-xs - 2),
        load(-1),
        center,
        load(1),
        load(xs + 2),
        load(xs + 3),
        load(xs + 4),
    );
    retval = d.mul_add(sum, sum, retval);

    let sum = sum9(
        d,
        load(-xs3 - xs - 1),
        load(-xs3 - 1),
        load(-xs - xs - 1),
        load(-xs),
        center,
        load(xs),
        load(xs + xs + 1),
        load(xs3 + 1),
        load(xs3 + xs + 1),
    );
    retval = d.mul_add(sum, sum, retval);

    let sum = sum9(
        d,
        load(-xs3 - xs + 1),
        load(-xs3 + 1),
        load(-xs - xs + 1),
        load(-xs),
        center,
        load(xs),
        load(xs + xs - 1),
        load(xs3 - 1),
        load(xs3 + xs - 1),
    );
    retval = d.mul_add(sum, sum, retval);

    retval
}

#[inline(always)]
#[expect(clippy::too_many_arguments, reason = "mirrors the source helper")]
fn malta_diff_map_t_d<D: SimdF32>(
    d: D,
    lf: bool,
    lum0: &ImageF,
    lum1: &ImageF,
    w_0gt1: f64,
    w_0lt1: f64,
    norm1: f64,
    len: f64,
    mulli: f64,
    diffs: &mut ImageF,
    block_diff_ac: &mut ImageF,
) -> Status {
    if lum0.xsize() != lum1.xsize()
        || lum0.ysize() != lum1.ysize()
        || lum0.xsize() != diffs.xsize()
        || lum0.ysize() != diffs.ysize()
    {
        return Err(StatusCode::GenericError);
    }
    let xsize = lum0.xsize();
    let ysize = lum0.ysize();

    let weight0 = 0.5f32;
    let weight1 = 0.33f32;

    let w_pre0gt1 = mulli * (f64::from(weight0) * w_0gt1).sqrt() / (len * 2.0 + 1.0);
    let w_pre0lt1 = mulli * (f64::from(weight1) * w_0lt1).sqrt() / (len * 2.0 + 1.0);
    let norm2_0gt1 = (w_pre0gt1 * norm1) as f32;
    let norm2_0lt1 = (w_pre0lt1 * norm1) as f32;

    for y in 0..ysize {
        let row0 = lum0.row(y);
        let row1 = lum1.row(y);
        let row_diffs = diffs.row_mut(y);
        for x in 0..xsize {
            let absval = 0.5f32 * (row0[x].abs() + row1[x].abs());
            let diff = row0[x] - row1[x];
            let scaler = norm2_0gt1 / (norm1 as f32 + absval);

            let mut v = scaler * diff;

            let scaler2 = norm2_0lt1 / (norm1 as f32 + absval);
            let fabs0 = f64::from(row0[x].abs());

            let too_small = 0.55 * fabs0;
            let too_big = 1.05 * fabs0;

            if row0[x] < 0.0 {
                if f64::from(row1[x]) > -too_small {
                    let impact = f64::from(scaler2) * (f64::from(row1[x]) + too_small);
                    v = (f64::from(v) - impact) as f32;
                } else if f64::from(row1[x]) < -too_big {
                    let impact = f64::from(scaler2) * (f64::from(-row1[x]) - too_big);
                    v = (f64::from(v) + impact) as f32;
                }
            } else if f64::from(row1[x]) < too_small {
                let impact = f64::from(scaler2) * (too_small - f64::from(row1[x]));
                v = (f64::from(v) + impact) as f32;
            } else if f64::from(row1[x]) > too_big {
                let impact = f64::from(scaler2) * (f64::from(row1[x]) - too_big);
                v = (f64::from(v) - impact) as f32;
            }
            row_diffs[x] = v;
        }
    }

    let mut y0 = 0usize;
    while y0 < 4 {
        let row_diff = block_diff_ac.row_mut(y0);
        for (x0, dst) in row_diff.iter_mut().enumerate().take(xsize) {
            *dst += padded_malta_unit(diffs, x0, y0, lf, true);
        }
        y0 += 1;
    }

    let aligned_x = 4usize.max(D::LANES);
    let stride = diffs.pixels_per_row() as usize;
    let pixels = diffs.pixels().expect("nonempty diffs plane");
    while y0 < ysize - 4 {
        let row_diff = block_diff_ac.row_mut(y0);
        let mut x0 = 0usize;
        while x0 < aligned_x {
            row_diff[x0] += padded_malta_unit(diffs, x0, y0, lf, true);
            x0 += 1;
        }
        while x0 + D::LANES + 4 <= xsize {
            let center_idx = y0 * stride + x0;
            let diff = d.load(&row_diff[x0..]);
            let u = if lf {
                malta_unit_lf_d(d, pixels, center_idx, stride as isize)
            } else {
                malta_unit_hf_d(d, pixels, center_idx, stride as isize)
            };
            d.store(d.add(diff, u), &mut row_diff[x0..]);
            x0 += D::LANES;
        }
        while x0 < xsize {
            row_diff[x0] += padded_malta_unit(diffs, x0, y0, lf, true);
            x0 += 1;
        }
        y0 += 1;
    }

    while y0 < ysize {
        let row_diff = block_diff_ac.row_mut(y0);
        for (x0, dst) in row_diff.iter_mut().enumerate().take(xsize) {
            *dst += padded_malta_unit(diffs, x0, y0, lf, true);
        }
        y0 += 1;
    }
    Ok(())
}

#[inline(always)]
fn l2_diff_d<D: SimdF32>(d: D, i0: &ImageF, i1: &ImageF, w: f32, diffmap: &mut ImageF) {
    if w == 0.0 {
        return;
    }
    let weight = d.set(w);
    let xsize = i0.xsize();
    let ysize = i0.ysize();
    for y in 0..ysize {
        let row0 = i0.row(y);
        let row1 = i1.row(y);
        let row_diff = diffmap.row_mut(y);
        let mut x = 0;
        while x < xsize {
            let diff = d.sub(d.load(&row0[x..]), d.load(&row1[x..]));
            let diff2 = d.mul(diff, diff);
            let prev = d.load(&row_diff[x..]);
            d.store(d.mul_add(diff2, weight, prev), &mut row_diff[x..]);
            x += D::LANES;
        }
    }
}

#[inline(always)]
fn set_l2_diff_d<D: SimdF32>(d: D, i0: &ImageF, i1: &ImageF, w: f32, diffmap: &mut ImageF) {
    if w == 0.0 {
        return;
    }
    let weight = d.set(w);
    let xsize = i0.xsize();
    let ysize = i0.ysize();
    for y in 0..ysize {
        let row0 = i0.row(y);
        let row1 = i1.row(y);
        let row_diff = diffmap.row_mut(y);
        let mut x = 0;
        while x < xsize {
            let diff = d.sub(d.load(&row0[x..]), d.load(&row1[x..]));
            let diff2 = d.mul(diff, diff);
            d.store(d.mul(diff2, weight), &mut row_diff[x..]);
            x += D::LANES;
        }
    }
}

#[inline(always)]
fn l2_diff_asymmetric_d<D: SimdF32>(
    d: D,
    i0: &ImageF,
    i1: &ImageF,
    w_0gt1: f32,
    w_0lt1: f32,
    diffmap: &mut ImageF,
) {
    if w_0gt1 == 0.0 && w_0lt1 == 0.0 {
        return;
    }
    let vw_0gt1 = d.set((f64::from(w_0gt1) * 0.8f64) as f32);
    let vw_0lt1 = d.set((f64::from(w_0lt1) * 0.8f64) as f32);
    let c04 = d.set(0.4f64 as f32);
    let zero = d.zero();
    let xsize = i0.xsize();
    let ysize = i0.ysize();
    for y in 0..ysize {
        let row0 = i0.row(y);
        let row1 = i1.row(y);
        let row_diff = diffmap.row_mut(y);
        let mut x = 0;
        while x < xsize {
            let val0 = d.load(&row0[x..]);
            let val1 = d.load(&row1[x..]);
            let diff = d.sub(val0, val1);
            let mut total = d.mul_add(d.mul(diff, diff), vw_0gt1, d.load(&row_diff[x..]));

            let fabs0 = d.abs(val0);
            let too_small = d.mul(c04, fabs0);
            let too_big = fabs0;

            let if_neg = d.if_then_else(
                d.gt(val1, d.neg(too_small)),
                d.add(val1, too_small),
                d.if_then_else_zero(d.lt(val1, d.neg(too_big)), d.sub(d.neg(val1), too_big)),
            );
            let if_pos = d.if_then_else(
                d.lt(val1, too_small),
                d.sub(too_small, val1),
                d.if_then_else_zero(d.gt(val1, too_big), d.sub(val1, too_big)),
            );
            let v = d.if_then_else(d.lt(val0, zero), if_neg, if_pos);
            total = d.mul_add(vw_0lt1, d.mul(v, v), total);
            d.store(total, &mut row_diff[x..]);
            x += D::LANES;
        }
    }
}

#[inline(always)]
#[expect(clippy::excessive_precision, reason = "the source's decimal literals")]
fn gamma_d<D: SimdF32>(d: D, v: D::V) -> D::V {
    let ret_mul = d.set(19.245013259874995f32 * INV_LOG2E);
    let ret_add = d.set(-23.16046239805755f64 as f32);
    let v = d.zero_if_negative(v);
    let biased = d.add(v, d.set(9.9710635769299145f64 as f32));
    let log = fast_log2f(d, biased);
    d.mul_add(ret_mul, log, ret_add)
}

#[inline(always)]
#[expect(clippy::excessive_precision, reason = "the source's decimal literals")]
fn opsin_absorbance_d<D: SimdF32, const CLAMP: bool>(
    d: D,
    in0: D::V,
    in1: D::V,
    in2: D::V,
) -> (D::V, D::V, D::V) {
    let mix0 = d.set(0.29956550340058319f64 as f32);
    let mix1 = d.set(0.63373087833825936f64 as f32);
    let mix2 = d.set(0.077705617820981968f64 as f32);
    let mix3 = d.set(1.7557483643287353f64 as f32);
    let mix4 = d.set(0.22158691104574774f64 as f32);
    let mix5 = d.set(0.69391388044116142f64 as f32);
    let mix6 = d.set(0.0987313588422f64 as f32);
    let mix7 = d.set(1.7557483643287353f64 as f32);
    let mix8 = d.set(0.02f64 as f32);
    let mix9 = d.set(0.02f64 as f32);
    let mix10 = d.set(0.20480129041026129f64 as f32);
    let mix11 = d.set(12.226454707163354f64 as f32);

    let mut out0 = d.mul_add(mix0, in0, d.mul_add(mix1, in1, d.mul_add(mix2, in2, mix3)));
    let mut out1 = d.mul_add(mix4, in0, d.mul_add(mix5, in1, d.mul_add(mix6, in2, mix7)));
    let mut out2 = d.mul_add(
        mix8,
        in0,
        d.mul_add(mix9, in1, d.mul_add(mix10, in2, mix11)),
    );

    if CLAMP {
        out0 = d.max(out0, mix3);
        out1 = d.max(out1, mix7);
        out2 = d.max(out2, mix11);
    }
    (out0, out1, out2)
}

#[inline(always)]
#[expect(clippy::excessive_precision, reason = "the source's decimal literals")]
fn opsin_dynamics_loop_d<D: SimdF32>(
    d: D,
    rgb: &Image3F,
    blurred: &Image3F,
    params: &ButteraugliParams,
    xyb: &mut Image3F,
) {
    let intensity_target_multiplier = d.set(params.intensity_target);
    let min = d.set(1e-4f32);
    let min01 = d.set(1.7557483643287353f32);
    let min2 = d.set(12.226454707163354f32);
    let xsize = rgb.xsize();
    let ysize = rgb.ysize();
    let [out_x, out_y, out_b] = xyb.planes_mut();
    for y in 0..ysize {
        let row_r = rgb.plane_row(0, y);
        let row_g = rgb.plane_row(1, y);
        let row_b = rgb.plane_row(2, y);
        let row_blurred_r = blurred.plane_row(0, y);
        let row_blurred_g = blurred.plane_row(1, y);
        let row_blurred_b = blurred.plane_row(2, y);
        let row_out_x = out_x.row_mut(y);
        let row_out_y = out_y.row_mut(y);
        let row_out_b = out_b.row_mut(y);
        let mut x = 0;
        while x < xsize {
            let (mut pre0, mut pre1, mut pre2) = opsin_absorbance_d::<D, true>(
                d,
                d.mul(d.load(&row_blurred_r[x..]), intensity_target_multiplier),
                d.mul(d.load(&row_blurred_g[x..]), intensity_target_multiplier),
                d.mul(d.load(&row_blurred_b[x..]), intensity_target_multiplier),
            );
            pre0 = d.max(pre0, min);
            pre1 = d.max(pre1, min);
            pre2 = d.max(pre2, min);
            let sens0 = d.max(d.div(gamma_d(d, pre0), pre0), min);
            let sens1 = d.max(d.div(gamma_d(d, pre1), pre1), min);
            let sens2 = d.max(d.div(gamma_d(d, pre2), pre2), min);

            let (mut cur0, mut cur1, mut cur2) = opsin_absorbance_d::<D, false>(
                d,
                d.mul(d.load(&row_r[x..]), intensity_target_multiplier),
                d.mul(d.load(&row_g[x..]), intensity_target_multiplier),
                d.mul(d.load(&row_b[x..]), intensity_target_multiplier),
            );
            cur0 = d.max(d.mul(cur0, sens0), min01);
            cur1 = d.max(d.mul(cur1, sens1), min01);
            cur2 = d.max(d.mul(cur2, sens2), min2);

            d.store(d.sub(cur0, cur1), &mut row_out_x[x..]);
            d.store(d.add(cur0, cur1), &mut row_out_y[x..]);
            d.store(cur2, &mut row_out_b[x..]);
            x += D::LANES;
        }
    }
}

#[inline(always)]
#[expect(clippy::excessive_precision, reason = "the source's decimal literals")]
fn opsin_dynamics_loop_in_place_d<D: SimdF32>(
    d: D,
    image: &mut Image3F,
    blurred: &Image3F,
    params: &ButteraugliParams,
) {
    let intensity_target_multiplier = d.set(params.intensity_target);
    let min = d.set(1e-4f32);
    let min01 = d.set(1.7557483643287353f32);
    let min2 = d.set(12.226454707163354f32);
    let xsize = image.xsize();
    let ysize = image.ysize();
    let [p0, p1, p2] = image.planes_mut();
    for y in 0..ysize {
        let row_r = p0.row_mut(y);
        let row_g = p1.row_mut(y);
        let row_b = p2.row_mut(y);
        let row_blurred_r = blurred.plane_row(0, y);
        let row_blurred_g = blurred.plane_row(1, y);
        let row_blurred_b = blurred.plane_row(2, y);
        let mut x = 0;
        while x < xsize {
            let (mut pre0, mut pre1, mut pre2) = opsin_absorbance_d::<D, true>(
                d,
                d.mul(d.load(&row_blurred_r[x..]), intensity_target_multiplier),
                d.mul(d.load(&row_blurred_g[x..]), intensity_target_multiplier),
                d.mul(d.load(&row_blurred_b[x..]), intensity_target_multiplier),
            );
            pre0 = d.max(pre0, min);
            pre1 = d.max(pre1, min);
            pre2 = d.max(pre2, min);
            let sens0 = d.max(d.div(gamma_d(d, pre0), pre0), min);
            let sens1 = d.max(d.div(gamma_d(d, pre1), pre1), min);
            let sens2 = d.max(d.div(gamma_d(d, pre2), pre2), min);

            let (mut cur0, mut cur1, mut cur2) = opsin_absorbance_d::<D, false>(
                d,
                d.mul(d.load(&row_r[x..]), intensity_target_multiplier),
                d.mul(d.load(&row_g[x..]), intensity_target_multiplier),
                d.mul(d.load(&row_b[x..]), intensity_target_multiplier),
            );
            cur0 = d.max(d.mul(cur0, sens0), min01);
            cur1 = d.max(d.mul(cur1, sens1), min01);
            cur2 = d.max(d.mul(cur2, sens2), min2);

            d.store(d.sub(cur0, cur1), &mut row_r[x..]);
            d.store(d.add(cur0, cur1), &mut row_g[x..]);
            d.store(cur2, &mut row_b[x..]);
            x += D::LANES;
        }
    }
}

// ---------------------------------------------------------------------------
// Kernel structs for dispatch

struct OpsinDynamicsKernel<'a> {
    rgb: &'a Image3F,
    blurred: &'a Image3F,
    params: &'a ButteraugliParams,
    xyb: &'a mut Image3F,
}
impl Kernel for OpsinDynamicsKernel<'_> {
    type Output = ();
    #[inline(always)]
    fn run<D: SimdF32>(self, d: D) {
        opsin_dynamics_loop_d(d, self.rgb, self.blurred, self.params, self.xyb);
    }
}

pub fn opsin_dynamics_image_simd(
    target: Target,
    rgb: &Image3F,
    params: &ButteraugliParams,
    blurred: &mut Image3F,
    blur_temp: &mut BlurTemp,
    xyb: &mut Image3F,
) -> Status {
    let sigma = 1.2f32;
    blur(rgb.plane(0), sigma, params, blur_temp, blurred.plane_mut(0))?;
    blur(rgb.plane(1), sigma, params, blur_temp, blurred.plane_mut(1))?;
    blur(rgb.plane(2), sigma, params, blur_temp, blurred.plane_mut(2))?;
    dispatch(
        target,
        OpsinDynamicsKernel {
            rgb,
            blurred,
            params,
            xyb,
        },
    );
    Ok(())
}

struct SeparateFrequenciesKernel<'a> {
    params: &'a ButteraugliParams,
    blur_temp: &'a mut BlurTemp,
    xyb: &'a Image3F,
    ps: &'a mut PsychoImage,
}
impl Kernel for SeparateFrequenciesKernel<'_> {
    type Output = Status;
    #[inline(always)]
    fn run<D: SimdF32>(self, d: D) -> Status {
        let memory_manager = self.xyb.memory_manager();
        self.ps.lf = Image3F::create_in(self.xyb.xsize(), self.xyb.ysize(), memory_manager)?;
        self.ps.mf = Image3F::create_in(self.xyb.xsize(), self.xyb.ysize(), memory_manager)?;
        separate_lf_and_mf_d(
            d,
            self.params,
            self.xyb,
            &mut self.ps.lf,
            &mut self.ps.mf,
            self.blur_temp,
        )?;
        separate_mf_and_hf_d(
            d,
            self.params,
            &mut self.ps.mf,
            &mut self.ps.hf,
            self.blur_temp,
        )?;
        separate_hf_and_uhf_d(
            d,
            self.params,
            &mut self.ps.hf,
            &mut self.ps.uhf,
            self.blur_temp,
        )?;
        Ok(())
    }
}

pub fn separate_frequencies_simd(
    target: Target,
    params: &ButteraugliParams,
    blur_temp: &mut BlurTemp,
    xyb: &Image3F,
    ps: &mut PsychoImage,
) -> Status {
    dispatch(
        target,
        SeparateFrequenciesKernel {
            params,
            blur_temp,
            xyb,
            ps,
        },
    )
}

struct MaltaKernel<'a> {
    lf: bool,
    lum0: &'a ImageF,
    lum1: &'a ImageF,
    w_0gt1: f64,
    w_0lt1: f64,
    norm1: f64,
    len: f64,
    mulli: f64,
    diffs: &'a mut ImageF,
    block_diff_ac: &'a mut ImageF,
}
impl Kernel for MaltaKernel<'_> {
    type Output = Status;
    #[inline(always)]
    fn run<D: SimdF32>(self, d: D) -> Status {
        malta_diff_map_t_d(
            d,
            self.lf,
            self.lum0,
            self.lum1,
            self.w_0gt1,
            self.w_0lt1,
            self.norm1,
            self.len,
            self.mulli,
            self.diffs,
            self.block_diff_ac,
        )
    }
}

#[expect(clippy::too_many_arguments, reason = "mirrors the source helper")]
pub fn malta_diff_map_simd(
    target: Target,
    lum0: &ImageF,
    lum1: &ImageF,
    w_0gt1: f64,
    w_0lt1: f64,
    norm1: f64,
    diffs: &mut ImageF,
    block_diff_ac: &mut ImageF,
) -> Status {
    dispatch(
        target,
        MaltaKernel {
            lf: false,
            lum0,
            lum1,
            w_0gt1,
            w_0lt1,
            norm1,
            len: 3.75,
            mulli: 0.39905817637,
            diffs,
            block_diff_ac,
        },
    )
}

#[expect(clippy::too_many_arguments, reason = "mirrors the source helper")]
pub fn malta_diff_map_lf_simd(
    target: Target,
    lum0: &ImageF,
    lum1: &ImageF,
    w_0gt1: f64,
    w_0lt1: f64,
    norm1: f64,
    diffs: &mut ImageF,
    block_diff_ac: &mut ImageF,
) -> Status {
    dispatch(
        target,
        MaltaKernel {
            lf: true,
            lum0,
            lum1,
            w_0gt1,
            w_0lt1,
            norm1,
            len: 3.75,
            mulli: 0.611612573796,
            diffs,
            block_diff_ac,
        },
    )
}

struct L2DiffKernel<'a> {
    i0: &'a ImageF,
    i1: &'a ImageF,
    w: f32,
    diffmap: &'a mut ImageF,
    set: bool,
}
impl Kernel for L2DiffKernel<'_> {
    type Output = ();
    #[inline(always)]
    fn run<D: SimdF32>(self, d: D) {
        if self.set {
            set_l2_diff_d(d, self.i0, self.i1, self.w, self.diffmap);
        } else {
            l2_diff_d(d, self.i0, self.i1, self.w, self.diffmap);
        }
    }
}

pub fn l2_diff_simd(target: Target, i0: &ImageF, i1: &ImageF, w: f32, diffmap: &mut ImageF) {
    dispatch(
        target,
        L2DiffKernel {
            i0,
            i1,
            w,
            diffmap,
            set: false,
        },
    );
}

pub fn set_l2_diff_simd(target: Target, i0: &ImageF, i1: &ImageF, w: f32, diffmap: &mut ImageF) {
    dispatch(
        target,
        L2DiffKernel {
            i0,
            i1,
            w,
            diffmap,
            set: true,
        },
    );
}

struct L2DiffAsymKernel<'a> {
    i0: &'a ImageF,
    i1: &'a ImageF,
    w_0gt1: f32,
    w_0lt1: f32,
    diffmap: &'a mut ImageF,
}
impl Kernel for L2DiffAsymKernel<'_> {
    type Output = ();
    #[inline(always)]
    fn run<D: SimdF32>(self, d: D) {
        l2_diff_asymmetric_d(d, self.i0, self.i1, self.w_0gt1, self.w_0lt1, self.diffmap);
    }
}

pub fn l2_diff_asymmetric_simd(
    target: Target,
    i0: &ImageF,
    i1: &ImageF,
    w_0gt1: f32,
    w_0lt1: f32,
    diffmap: &mut ImageF,
) {
    dispatch(
        target,
        L2DiffAsymKernel {
            i0,
            i1,
            w_0gt1,
            w_0lt1,
            diffmap,
        },
    );
}

struct MaskPsychoKernel<'a> {
    pi0: &'a PsychoImage,
    pi1: &'a PsychoImage,
    xsize: usize,
    ysize: usize,
    params: &'a ButteraugliParams,
    blur_temp: &'a mut BlurTemp,
    mask: &'a mut ImageF,
    diff_ac: Option<&'a mut ImageF>,
}
impl Kernel for MaskPsychoKernel<'_> {
    type Output = Status;
    #[inline(always)]
    fn run<D: SimdF32>(self, _d: D) -> Status {
        mask_psycho_image_impl::<true>(
            self.pi0,
            self.pi1,
            self.xsize,
            self.ysize,
            self.params,
            self.blur_temp,
            self.mask,
            self.diff_ac,
        )
    }
}

#[expect(clippy::too_many_arguments, reason = "mirrors the source helper")]
pub fn mask_psycho_image_simd(
    target: Target,
    pi0: &PsychoImage,
    pi1: &PsychoImage,
    xsize: usize,
    ysize: usize,
    params: &ButteraugliParams,
    blur_temp: &mut BlurTemp,
    mask: &mut ImageF,
    diff_ac: Option<&mut ImageF>,
) -> Status {
    dispatch(
        target,
        MaskPsychoKernel {
            pi0,
            pi1,
            xsize,
            ysize,
            params,
            blur_temp,
            mask,
            diff_ac,
        },
    )
}

struct CombineChannelsKernel<'a> {
    mask: &'a ImageF,
    block_diff_dc: &'a Image3F,
    block_diff_ac: &'a Image3F,
    xmul: f32,
    result: &'a mut ImageF,
}
impl Kernel for CombineChannelsKernel<'_> {
    type Output = Status;
    #[inline(always)]
    fn run<D: SimdF32>(self, _d: D) -> Status {
        combine_channels_to_diffmap_impl::<true>(
            self.mask,
            self.block_diff_dc,
            self.block_diff_ac,
            self.xmul,
            self.result,
        )
    }
}

pub fn combine_channels_to_diffmap_simd(
    target: Target,
    mask: &ImageF,
    block_diff_dc: &Image3F,
    block_diff_ac: &Image3F,
    xmul: f32,
    result: &mut ImageF,
) -> Status {
    dispatch(
        target,
        CombineChannelsKernel {
            mask,
            block_diff_dc,
            block_diff_ac,
            xmul,
            result,
        },
    )
}

struct DiffmapInPlaceKernel<'a> {
    image0: &'a mut Image3F,
    image1: &'a mut Image3F,
    params: &'a ButteraugliParams,
    diffmap: &'a mut ImageF,
}
impl Kernel for DiffmapInPlaceKernel<'_> {
    type Output = Status;
    #[inline(always)]
    fn run<D: SimdF32>(self, d: D) -> Status {
        let xsize = self.image0.xsize();
        let ysize = self.image0.ysize();
        let memory_manager = self.image0.memory_manager();
        let mut blur_temp = BlurTemp::default();
        {
            let mut temp = Image3F::create_in(xsize, ysize, memory_manager)?;
            let sigma = 1.2f32;
            for c in 0..3 {
                blur(
                    self.image0.plane(c),
                    sigma,
                    self.params,
                    &mut blur_temp,
                    temp.plane_mut(c),
                )?;
            }
            opsin_dynamics_loop_in_place_d(d, self.image0, &temp, self.params);
            for c in 0..3 {
                blur(
                    self.image1.plane(c),
                    sigma,
                    self.params,
                    &mut blur_temp,
                    temp.plane_mut(c),
                )?;
            }
            opsin_dynamics_loop_in_place_d(d, self.image1, &temp, self.params);
        }
        let mut block_diff_dc = ImageF::create_in(xsize, ysize, 0, memory_manager)?;
        zero_fill_image(&mut block_diff_dc);
        {
            let mut lf0 = Image3F::create_in(xsize, ysize, memory_manager)?;
            let mut lf1 = Image3F::create_in(xsize, ysize, memory_manager)?;
            separate_lf_and_mf_in_place_d(d, self.params, self.image0, &mut lf0, &mut blur_temp)?;
            separate_lf_and_mf_in_place_d(d, self.params, self.image1, &mut lf1, &mut blur_temp)?;
            for c in 0..3 {
                l2_diff_d(
                    d,
                    lf0.plane(c),
                    lf1.plane(c),
                    WMUL[6 + c] as f32,
                    &mut block_diff_dc,
                );
            }
        }
        let mut hf0: [ImageF; 2] = Default::default();
        let mut hf1: [ImageF; 2] = Default::default();
        separate_mf_and_hf_d(d, self.params, self.image0, &mut hf0, &mut blur_temp)?;
        separate_mf_and_hf_d(d, self.params, self.image1, &mut hf1, &mut blur_temp)?;

        let mut block_diff_ac = ImageF::create_in(xsize, ysize, 0, memory_manager)?;
        zero_fill_image(&mut block_diff_ac);
        {
            let mut diffs = ImageF::create_in(xsize, ysize, 0, memory_manager)?;
            malta_diff_map_t_d(
                d,
                true,
                self.image0.plane(1),
                self.image1.plane(1),
                W_MF_MALTA,
                W_MF_MALTA,
                NORM1_MF,
                3.75,
                0.611612573796,
                &mut diffs,
                &mut block_diff_ac,
            )?;
            malta_diff_map_t_d(
                d,
                true,
                self.image0.plane(0),
                self.image1.plane(0),
                W_MF_MALTA_X,
                W_MF_MALTA_X,
                NORM1_MF_X,
                3.75,
                0.611612573796,
                &mut diffs,
                &mut block_diff_ac,
            )?;
        }
        for c in 0..3 {
            l2_diff_d(
                d,
                self.image0.plane(c),
                self.image1.plane(c),
                WMUL[3 + c] as f32,
                &mut block_diff_ac,
            );
        }
        *self.image0 = Image3F::default();
        *self.image1 = Image3F::default();

        let mut uhf0: [ImageF; 2] = Default::default();
        let mut uhf1: [ImageF; 2] = Default::default();
        separate_hf_and_uhf_d(d, self.params, &mut hf0, &mut uhf0, &mut blur_temp)?;
        separate_hf_and_uhf_d(d, self.params, &mut hf1, &mut uhf1, &mut blur_temp)?;

        let hf_asymmetry = f64::from(self.params.hf_asymmetry);
        let sqrt_asym = f64::from(self.params.hf_asymmetry.sqrt());
        {
            let mut diffs = ImageF::create_in(xsize, ysize, 0, memory_manager)?;
            malta_diff_map_t_d(
                d,
                false,
                &uhf0[1],
                &uhf1[1],
                W_UHF_MALTA * hf_asymmetry,
                W_UHF_MALTA / hf_asymmetry,
                NORM1_UHF,
                3.75,
                0.39905817637,
                &mut diffs,
                &mut block_diff_ac,
            )?;
            malta_diff_map_t_d(
                d,
                false,
                &uhf0[0],
                &uhf1[0],
                W_UHF_MALTA_X * hf_asymmetry,
                W_UHF_MALTA_X / hf_asymmetry,
                NORM1_UHF_X,
                3.75,
                0.39905817637,
                &mut diffs,
                &mut block_diff_ac,
            )?;
            malta_diff_map_t_d(
                d,
                true,
                &hf0[1],
                &hf1[1],
                W_HF_MALTA * sqrt_asym,
                W_HF_MALTA / sqrt_asym,
                NORM1_HF,
                3.75,
                0.611612573796,
                &mut diffs,
                &mut block_diff_ac,
            )?;
            malta_diff_map_t_d(
                d,
                true,
                &hf0[0],
                &hf1[0],
                W_HF_MALTA_X * sqrt_asym,
                W_HF_MALTA_X / sqrt_asym,
                NORM1_HF_X,
                3.75,
                0.611612573796,
                &mut diffs,
                &mut block_diff_ac,
            )?;
        }
        for c in 0..2 {
            l2_diff_asymmetric_d(
                d,
                &hf0[c],
                &hf1[c],
                (WMUL[c] * hf_asymmetry) as f32,
                (WMUL[c] / hf_asymmetry) as f32,
                &mut block_diff_ac,
            );
        }

        let mut mask = ImageF::create_in(xsize, ysize, 0, memory_manager)?;
        {
            let mut mask0 = ImageF::create_in(xsize, ysize, 0, memory_manager)?;
            let mut mask1 = ImageF::create_in(xsize, ysize, 0, memory_manager)?;
            combine_channels_for_masking_impl::<true>(&hf0, &uhf0, &mut mask0);
            combine_channels_for_masking_impl::<true>(&hf1, &uhf1, &mut mask1);
            hf1 = Default::default();
            uhf1 = Default::default();
            hf0 = Default::default();
            uhf0 = Default::default();
            let _ = (&hf0, &hf1, &uhf0, &uhf1);
            mask_impl::<true>(
                &mask0,
                &mask1,
                self.params,
                &mut blur_temp,
                &mut mask,
                Some(&mut block_diff_ac),
            )?;
        }

        *self.diffmap = ImageF::create_in(xsize, ysize, 0, memory_manager)?;
        for y in 0..ysize {
            let row_dc = block_diff_dc.row(y);
            let row_ac = block_diff_ac.row(y);
            let row_out = self.diffmap.row_mut(y);
            for x in 0..xsize {
                let val = mask.row(y)[x];
                let sum = f64::from(row_dc[x]).mul_add(
                    mask_dc_y::<true>(f64::from(val)),
                    f64::from(row_ac[x]) * mask_y::<true>(f64::from(val)),
                );
                row_out[x] = sum.sqrt() as f32;
            }
        }
        Ok(())
    }
}

pub fn butteraugli_diffmap_in_place_simd(
    target: Target,
    image0: &mut Image3F,
    image1: &mut Image3F,
    params: &ButteraugliParams,
    diffmap: &mut ImageF,
) -> Status {
    dispatch(
        target,
        DiffmapInPlaceKernel {
            image0,
            image1,
            params,
            diffmap,
        },
    )
}
