// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! 2x downsampling (`DownsampleImage2_Sharper`, `DownsampleImage2_Iterative`)
//! from `lib/jxl/enc_heuristics.cc`.

use super::base::float::{max_f32, min_f32, mul_add_f32, mul_add_f64};
use super::base::status::{Status, StatusCode};
use super::frame_dimensions::BLOCK_DIM;
use super::image::{Image3F, ImageF, Plane};
use super::image_ops::{copy_image_to, downsample_image, lin_comb_f32};

#[inline]
fn div_ceil(a: usize, b: usize) -> usize {
    a.div_ceil(b)
}

#[inline]
fn store_min2(v: f32, min1: &mut f32, min2: &mut f32) {
    if v < *min2 {
        if v < *min1 {
            *min2 = *min1;
            *min1 = v;
        } else {
            *min2 = v;
        }
    }
}

fn create_mask(image: &ImageF, mask: &mut ImageF) {
    let xsize = image.xsize();
    let ysize = image.ysize();
    for y in 0..ysize {
        let row_n = if y > 0 {
            image.row(y - 1)
        } else {
            image.row(y)
        };
        let row_in = image.row(y);
        let row_s = if y + 1 < ysize {
            image.row(y + 1)
        } else {
            image.row(y)
        };
        let row_out = mask.row_mut(y);
        for x in 0..xsize {
            let c = row_in[x];
            let w = if x > 0 { row_in[x - 1] } else { row_in[x] };
            let e = if x + 1 < xsize {
                row_in[x + 1]
            } else {
                row_in[x]
            };
            let n = row_n[x];
            let s = row_s[x];
            let dw = (c - w).abs();
            let de = (c - e).abs();
            let dn = (c - n).abs();
            let ds = (c - s).abs();
            let mut min = f32::MAX;
            let mut min2 = f32::MAX;
            store_min2(dw, &mut min, &mut min2);
            store_min2(de, &mut min, &mut min2);
            store_min2(dn, &mut min, &mut min2);
            store_min2(ds, &mut min, &mut min2);
            row_out[x] = min2;
        }
    }
}

#[allow(
    clippy::excessive_precision,
    reason = "Match upstream constants verbatim."
)]
const SHARPER_KERNEL: [f32; 144] = [
    -0.000314256996835,
    -0.000314256996835,
    -0.000897597057705,
    -0.000562751488849,
    -0.000176807273646,
    0.001864627368902,
    0.001864627368902,
    -0.000176807273646,
    -0.000562751488849,
    -0.000897597057705,
    -0.000314256996835,
    -0.000314256996835,
    -0.000314256996835,
    -0.001527942804748,
    -0.000121760530512,
    0.000191123989093,
    0.010193185932466,
    0.058637519197110,
    0.058637519197110,
    0.010193185932466,
    0.000191123989093,
    -0.000121760530512,
    -0.001527942804748,
    -0.000314256996835,
    -0.000897597057705,
    -0.000121760530512,
    0.000946363683751,
    0.007113577630288,
    0.000437956841058,
    -0.000372823835211,
    -0.000372823835211,
    0.000437956841058,
    0.007113577630288,
    0.000946363683751,
    -0.000121760530512,
    -0.000897597057705,
    -0.000562751488849,
    0.000191123989093,
    0.007113577630288,
    0.044592622228814,
    0.000222278879007,
    -0.162864473015945,
    -0.162864473015945,
    0.000222278879007,
    0.044592622228814,
    0.007113577630288,
    0.000191123989093,
    -0.000562751488849,
    -0.000176807273646,
    0.010193185932466,
    0.000437956841058,
    0.000222278879007,
    -0.000913092543974,
    -0.017071696107902,
    -0.017071696107902,
    -0.000913092543974,
    0.000222278879007,
    0.000437956841058,
    0.010193185932466,
    -0.000176807273646,
    0.001864627368902,
    0.058637519197110,
    -0.000372823835211,
    -0.162864473015945,
    -0.017071696107902,
    0.414660099370354,
    0.414660099370354,
    -0.017071696107902,
    -0.162864473015945,
    -0.000372823835211,
    0.058637519197110,
    0.001864627368902,
    0.001864627368902,
    0.058637519197110,
    -0.000372823835211,
    -0.162864473015945,
    -0.017071696107902,
    0.414660099370354,
    0.414660099370354,
    -0.017071696107902,
    -0.162864473015945,
    -0.000372823835211,
    0.058637519197110,
    0.001864627368902,
    -0.000176807273646,
    0.010193185932466,
    0.000437956841058,
    0.000222278879007,
    -0.000913092543974,
    -0.017071696107902,
    -0.017071696107902,
    -0.000913092543974,
    0.000222278879007,
    0.000437956841058,
    0.010193185932466,
    -0.000176807273646,
    -0.000562751488849,
    0.000191123989093,
    0.007113577630288,
    0.044592622228814,
    0.000222278879007,
    -0.162864473015945,
    -0.162864473015945,
    0.000222278879007,
    0.044592622228814,
    0.007113577630288,
    0.000191123989093,
    -0.000562751488849,
    -0.000897597057705,
    -0.000121760530512,
    0.000946363683751,
    0.007113577630288,
    0.000437956841058,
    -0.000372823835211,
    -0.000372823835211,
    0.000437956841058,
    0.007113577630288,
    0.000946363683751,
    -0.000121760530512,
    -0.000897597057705,
    -0.000314256996835,
    -0.001527942804748,
    -0.000121760530512,
    0.000191123989093,
    0.010193185932466,
    0.058637519197110,
    0.058637519197110,
    0.010193185932466,
    0.000191123989093,
    -0.000121760530512,
    -0.001527942804748,
    -0.000314256996835,
    -0.000314256996835,
    -0.000314256996835,
    -0.000897597057705,
    -0.000562751488849,
    -0.000176807273646,
    0.001864627368902,
    0.001864627368902,
    -0.000176807273646,
    -0.000562751488849,
    -0.000897597057705,
    -0.000314256996835,
    -0.000314256996835,
];

fn downsample_image2_sharper_plane(input: &ImageF, output: &mut ImageF) -> Status {
    const KERNELX: i64 = 12;
    const KERNELY: i64 = 12;
    let xsize = input.xsize() as i64;
    let ysize = input.ysize() as i64;
    let mm = input.memory_manager();

    let mut box_downsample = ImageF::create_in(input.xsize(), input.ysize(), 0, mm)?;
    copy_image_to(input, &mut box_downsample)?;
    let box_downsample = downsample_image(&box_downsample, 2)?;

    let mut mask = ImageF::create_in(box_downsample.xsize(), box_downsample.ysize(), 0, mm)?;
    create_mask(&box_downsample, &mut mask);

    let out_xsize = output.xsize();
    let out_ysize = output.ysize();
    for y in 0..out_ysize {
        let row_out = output.row_mut(y);
        let row_mask = mask.row(y);
        let mut row_in: [&[f32]; 12] = [&[]; 12];
        for (ky, slot) in row_in.iter_mut().enumerate() {
            let mut iy = (y as i64) * 2 + (ky as i64) - (KERNELY - 1) / 2;
            if iy < 0 {
                iy = 0;
            }
            if iy >= ysize {
                iy = ysize - 1;
            }
            *slot = input.row(iy as usize);
        }

        for x in 0..out_xsize {
            // Note: upstream uses std::numeric_limits<float>::min() == f32::MIN_POSITIVE.
            let mut min = f32::MAX;
            let mut max = f32::MIN_POSITIVE;
            const R: i64 = 5;
            for ky in R..(KERNELY - R) {
                let r = row_in[ky as usize];
                for kx in R..(KERNELX - R) {
                    let mut ix = (x as i64) * 2 + kx - (KERNELX - 1) / 2;
                    if ix < 0 {
                        ix = 0;
                    }
                    if ix >= xsize {
                        ix = xsize - 1;
                    }
                    let v = r[ix as usize];
                    min = min_f32(min, v);
                    max = max_f32(max, v);
                }
            }

            let mut sum = 0.0f32;
            for ky in 0..KERNELY {
                let r = row_in[ky as usize];
                let kbase = (ky * KERNELX) as usize;
                for kx in 0..KERNELX {
                    let mut ix = (x as i64) * 2 + kx - (KERNELX - 1) / 2;
                    if ix < 0 {
                        ix = 0;
                    }
                    if ix >= xsize {
                        ix = xsize - 1;
                    }
                    sum = mul_add_f32(r[ix as usize], SHARPER_KERNEL[kbase + kx as usize], sum);
                }
            }

            row_out[x] = sum;
            const MASK_MULTIPLIER: f32 = 1.0;
            let a = row_mask[x] * MASK_MULTIPLIER;
            let clip_min = min - a;
            let clip_max = max + a;
            if row_out[x] < clip_min {
                row_out[x] = clip_min;
            } else if row_out[x] > clip_max {
                row_out[x] = clip_max;
            }
        }
    }
    Ok(())
}

pub fn downsample_image2_sharper(opsin: &mut Image3F) -> Status {
    let mm = opsin.memory_manager();
    let mut downsampled = Image3F::create_in(
        div_ceil(opsin.xsize(), 2) + BLOCK_DIM,
        div_ceil(opsin.ysize(), 2) + BLOCK_DIM,
        mm,
    )?;
    let dx = downsampled.xsize() - BLOCK_DIM;
    let dy = downsampled.ysize() - BLOCK_DIM;
    downsampled.shrink_to(dx, dy)?;
    for c in 0..3 {
        downsample_image2_sharper_plane(opsin.plane(c), downsampled.plane_mut(c))?;
    }
    *opsin = downsampled;
    Ok(())
}

const K_SIZE: i64 = 5;

#[expect(clippy::excessive_precision, reason = "the source's decimal literals")]
const KERNEL00: [f32; 25] = [
    -0.01716200,
    -0.03452303,
    -0.04022174,
    -0.02921014,
    -0.00624645,
    -0.03452303,
    0.14111091,
    0.28896755,
    0.00278718,
    -0.01610267,
    -0.04022174,
    0.28896755,
    0.56661550,
    0.03777607,
    -0.01986694,
    -0.02921014,
    0.00278718,
    0.03777607,
    -0.03144731,
    -0.01185068,
    -0.00624645,
    -0.01610267,
    -0.01986694,
    -0.01185068,
    -0.00213539,
];
#[expect(clippy::excessive_precision, reason = "the source's decimal literals")]
const KERNEL01: [f32; 25] = [
    -0.00624645,
    -0.01610267,
    -0.01986694,
    -0.01185068,
    -0.00213539,
    -0.02921014,
    0.00278718,
    0.03777607,
    -0.03144731,
    -0.01185068,
    -0.04022174,
    0.28896755,
    0.56661550,
    0.03777607,
    -0.01986694,
    -0.03452303,
    0.14111091,
    0.28896755,
    0.00278718,
    -0.01610267,
    -0.01716200,
    -0.03452303,
    -0.04022174,
    -0.02921014,
    -0.00624645,
];
#[expect(clippy::excessive_precision, reason = "the source's decimal literals")]
const KERNEL10: [f32; 25] = [
    -0.00624645,
    -0.02921014,
    -0.04022174,
    -0.03452303,
    -0.01716200,
    -0.01610267,
    0.00278718,
    0.28896755,
    0.14111091,
    -0.03452303,
    -0.01986694,
    0.03777607,
    0.56661550,
    0.28896755,
    -0.04022174,
    -0.01185068,
    -0.03144731,
    0.03777607,
    0.00278718,
    -0.02921014,
    -0.00213539,
    -0.01185068,
    -0.01986694,
    -0.01610267,
    -0.00624645,
];
#[expect(clippy::excessive_precision, reason = "the source's decimal literals")]
const KERNEL11: [f32; 25] = [
    -0.00213539,
    -0.01185068,
    -0.01986694,
    -0.01610267,
    -0.00624645,
    -0.01185068,
    -0.03144731,
    0.03777607,
    0.00278718,
    -0.02921014,
    -0.01986694,
    0.03777607,
    0.56661550,
    0.28896755,
    -0.04022174,
    -0.01610267,
    0.00278718,
    0.28896755,
    0.14111091,
    -0.03452303,
    -0.00624645,
    -0.02921014,
    -0.04022174,
    -0.03452303,
    -0.01716200,
];

fn upsample_image(input: &ImageF, output: &mut ImageF) {
    let xsize = input.xsize() as i64;
    let ysize = input.ysize() as i64;
    let xsize2 = output.xsize() as i64;
    let ysize2 = output.ysize() as i64;
    for y in 0..ysize2 {
        let row_out = output.row_mut(y as usize);
        for x in 0..xsize2 {
            let kernel = if (x & 1) != 0 && (y & 1) != 0 {
                &KERNEL11
            } else if (x & 1) != 0 {
                &KERNEL10
            } else if (y & 1) != 0 {
                &KERNEL01
            } else {
                &KERNEL00
            };
            let x2 = x / 2;
            let y2 = y / 2;

            // Note: upstream uses std::numeric_limits<float>::min() == f32::MIN_POSITIVE.
            let mut min = f32::MAX;
            let mut max = f32::MIN_POSITIVE;
            for ky in 0..K_SIZE {
                let mut yi = y2 - K_SIZE / 2 + ky;
                if yi < 0 {
                    yi = 0;
                }
                if yi >= ysize {
                    yi = ysize - 1;
                }
                let r = input.row(yi as usize);
                for kx in 0..K_SIZE {
                    let mut xi = x2 - K_SIZE / 2 + kx;
                    if xi < 0 {
                        xi = 0;
                    }
                    if xi >= xsize {
                        xi = xsize - 1;
                    }
                    let v = r[xi as usize];
                    min = min_f32(min, v);
                    max = max_f32(max, v);
                }
            }

            let mut sum = 0.0f32;
            for ky in 0..K_SIZE {
                let mut yi = y2 - K_SIZE / 2 + ky;
                if yi < 0 {
                    yi = 0;
                }
                if yi >= ysize {
                    yi = ysize - 1;
                }
                let r = input.row(yi as usize);
                for kx in 0..K_SIZE {
                    let mut xi = x2 - K_SIZE / 2 + kx;
                    if xi < 0 {
                        xi = 0;
                    }
                    if xi >= xsize {
                        xi = xsize - 1;
                    }
                    sum = mul_add_f32(r[xi as usize], kernel[(ky * K_SIZE + kx) as usize], sum);
                }
            }
            let mut v = sum;
            if v < min {
                v = min;
            }
            if v > max {
                v = max;
            }
            row_out[x as usize] = v;
        }
    }
}

#[inline]
fn upsampler_deriv(x2: i64, y2: i64, x: i64, y: i64) -> f32 {
    let kernel = if (x & 1) != 0 && (y & 1) != 0 {
        &KERNEL11
    } else if (x & 1) != 0 {
        &KERNEL10
    } else if (y & 1) != 0 {
        &KERNEL01
    } else {
        &KERNEL00
    };
    let ix = x / 2;
    let iy = y / 2;
    let kx = x2 - ix + K_SIZE / 2;
    let ky = y2 - iy + K_SIZE / 2;
    if !(0..K_SIZE).contains(&kx) || !(0..K_SIZE).contains(&ky) {
        return 0.0;
    }
    kernel[(ky * K_SIZE + kx) as usize]
}

fn anti_upsample(input: &ImageF, d: &mut ImageF) {
    let xsize = input.xsize() as i64;
    let ysize = input.ysize() as i64;
    let xsize2 = d.xsize() as i64;
    let ysize2 = d.ysize() as i64;
    let k0 = K_SIZE - 1;
    let k1 = K_SIZE;
    for y2 in 0..ysize2 {
        let row = d.row_mut(y2 as usize);
        for x2 in 0..xsize2 {
            let x0 = (x2 * 2 - k0).max(0);
            let x1 = (x2 * 2 + k1 + 1).min(xsize);
            let y0 = (y2 * 2 - k0).max(0);
            let y1 = (y2 * 2 + k1 + 1).min(ysize);
            let mut sum = 0.0f32;
            for y in y0..y1 {
                let row_in = input.row(y as usize);
                for x in x0..x1 {
                    let deriv = f64::from(upsampler_deriv(x2, y2, x, y));
                    sum = mul_add_f64(deriv, f64::from(row_in[x as usize]), f64::from(sum)) as f32;
                }
            }
            row[x2 as usize] = sum;
        }
    }
}

fn elwise_mul_in_place(image1: &mut Plane<f32>, image2: &Plane<f32>) -> Status {
    let xsize = image1.xsize();
    let ysize = image1.ysize();
    if xsize != image2.xsize() || ysize != image2.ysize() {
        return Err(StatusCode::GenericError);
    }
    for y in 0..ysize {
        let row1 = image1.row_mut(y);
        let row2 = image2.row(y);
        for x in 0..xsize {
            row1[x] *= row2[x];
        }
    }
    Ok(())
}

fn elwise_div_in_place(image1: &mut Plane<f32>, image2: &Plane<f32>) -> Status {
    let xsize = image1.xsize();
    let ysize = image1.ysize();
    if xsize != image2.xsize() || ysize != image2.ysize() {
        return Err(StatusCode::GenericError);
    }
    for y in 0..ysize {
        let row1 = image1.row_mut(y);
        let row2 = image2.row(y);
        for x in 0..xsize {
            row1[x] /= row2[x];
        }
    }
    Ok(())
}

fn reduce_ringing(initial: &ImageF, mask: &ImageF, down: &mut ImageF) {
    let xsize2_u = down.xsize();
    let ysize2_u = down.ysize();
    let xsize2 = xsize2_u as i64;
    let ysize2 = ysize2_u as i64;
    for y in 0..ysize2_u {
        let row_mask = mask.row(y);
        let row_out = down.row_mut(y);
        for x in 0..xsize2_u {
            let v = row_out[x];
            let mut min = initial.row(y)[x];
            let mut max = initial.row(y)[x];
            for yi in -1..2 {
                let y2 = y as i64 + yi;
                if y2 < 0 || y2 >= ysize2 {
                    continue;
                }
                let r = initial.row(y2 as usize);
                for xi in -1..2 {
                    let x2 = x as i64 + xi;
                    if x2 < 0 || x2 >= xsize2 {
                        continue;
                    }
                    min = min_f32(min, r[x2 as usize]);
                    max = max_f32(max, r[x2 as usize]);
                }
            }
            let mut out_v = v;
            const MASK_MULTIPLIER: f32 = 2.0;
            let a = row_mask[x] * MASK_MULTIPLIER;
            let clip_min = min - a;
            let clip_max = max + a;
            if out_v < clip_min {
                out_v = clip_min;
            }
            if out_v > clip_max {
                out_v = clip_max;
            }
            row_out[x] = out_v;
        }
    }
}

fn downsample_image2_iterative_plane(orig: &ImageF, output: &mut ImageF) -> Status {
    let xsize = orig.xsize();
    let ysize = orig.ysize();
    let xsize2 = div_ceil(xsize, 2);
    let ysize2 = div_ceil(ysize, 2);
    let mm = orig.memory_manager();

    let mut box_downsample = ImageF::create_in(xsize, ysize, 0, mm)?;
    copy_image_to(orig, &mut box_downsample)?;
    let box_downsample = downsample_image(&box_downsample, 2)?;
    let mut mask = ImageF::create_in(box_downsample.xsize(), box_downsample.ysize(), 0, mm)?;
    create_mask(&box_downsample, &mut mask);

    output.shrink_to(xsize2, ysize2)?;

    let mut initial = ImageF::create_in(xsize2 + BLOCK_DIM, ysize2 + BLOCK_DIM, 0, mm)?;
    let ix = initial.xsize() - BLOCK_DIM;
    let iy = initial.ysize() - BLOCK_DIM;
    initial.shrink_to(ix, iy)?;
    downsample_image2_sharper_plane(orig, &mut initial)?;

    let mut down = ImageF::create_in(initial.xsize(), initial.ysize(), 0, mm)?;
    copy_image_to(&initial, &mut down)?;
    let mut up = ImageF::create_in(xsize, ysize, 0, mm)?;
    let mut corr2 = ImageF::create_in(xsize2, ysize2, 0, mm)?;

    let mut weights = ImageF::create_in(xsize, ysize, 0, mm)?;
    for y in 0..weights.ysize() {
        weights.row_mut(y)[..xsize].fill(1.0);
    }
    let mut weights2 = ImageF::create_in(xsize2, ysize2, 0, mm)?;
    anti_upsample(&weights, &mut weights2);

    const NUM_IT: usize = 3;
    for _ in 0..NUM_IT {
        upsample_image(&down, &mut up);
        let mut corr = lin_comb_f32(1.0, orig, -1.0, &up)?;
        elwise_mul_in_place(&mut corr, &weights)?;
        anti_upsample(&corr, &mut corr2);
        elwise_div_in_place(&mut corr2, &weights2)?;
        down = lin_comb_f32(1.0, &down, 1.0, &corr2)?;
    }

    reduce_ringing(&initial, &mask, &mut down);

    for y in 0..down.ysize() {
        let src = down.row(y);
        let dst = output.row_mut(y);
        dst[..down.xsize()].copy_from_slice(&src[..down.xsize()]);
    }
    Ok(())
}

pub fn downsample_image2_iterative(opsin: &mut Image3F) -> Status {
    let mm = opsin.memory_manager();
    let mut downsampled = Image3F::create_in(
        div_ceil(opsin.xsize(), 2) + BLOCK_DIM,
        div_ceil(opsin.ysize(), 2) + BLOCK_DIM,
        mm,
    )?;
    let dx = downsampled.xsize() - BLOCK_DIM;
    let dy = downsampled.ysize() - BLOCK_DIM;
    downsampled.shrink_to(dx, dy)?;

    // Upstream constructs ButteraugliComparator::Make(rgb, butter_params) and
    // calls butter->Mask(&mask) without using mask or mask_fuzzy. Its only
    // observable effect is rejecting inputs smaller than 8x8.
    if opsin.xsize() < 8 || opsin.ysize() < 8 {
        return Err(StatusCode::GenericError);
    }

    for c in 0..3 {
        downsample_image2_iterative_plane(opsin.plane(c), downsampled.plane_mut(c))?;
    }
    *opsin = downsampled;
    Ok(())
}
