// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! Gaussian dot detection from lib/jxl/enc_detect_dots.{h,cc}:
//! `DetectGaussianEllipses`, `ComputeEnergyImage`, `SumOfSquareDifferences`
//! (scalar + dispatch to `enc_detect_dots_simd`), `FindCC`, `FitGaussian`.
//!
//! Preserves upstream quirks verbatim, including `ExtractComponent`'s
//! neighbor list (`{1, 0}` listed twice, `{-1, 0}` omitted) and libc++
//! `std::sort` ordering of connected components by score.

use super::base::data_parallel::{ThreadPool, run_on_pool_exclusive_no_init};
use super::base::float::{mul_add_f32, mul_add_f64};
use super::base::libcpp_sort;
use super::base::rect::Rect;
use super::base::status::{StatusCode, StatusOr};
use super::convolve::WeightsSeparable5;
use super::enc_convolve_separable5::separable5;
use super::enc_linalg::{Matrix2x2, Vector2, convert_to_diagonal};
use super::enc_patch_dictionary::{PatchInfo, QuantizedPatch};
use super::image::{Image3F, ImageF};
use super::image_ops::copy_image_to;

const PI: f64 = std::f64::consts::PI;
const ELLIPSE_WINDOW_SIZE: i32 = 5;
const MAX_CC_SIZE: usize = 1000;

#[derive(Clone, Copy, Debug)]
pub struct GaussianDetectParams {
    pub t_high: f64,
    pub t_low: f64,
    pub max_win_size: u32,
    pub max_l2_loss: f64,
    pub max_custom_loss: f64,
    pub min_intensity: f64,
    pub max_dist_mean_mode: f64,
    pub max_neg_pixels: usize,
    pub min_score: usize,
    pub max_cc: usize,
    pub perc_cc: usize,
}

impl Default for GaussianDetectParams {
    fn default() -> Self {
        Self {
            t_high: 0.0,
            t_low: 0.0,
            max_win_size: 0,
            max_l2_loss: 0.0,
            max_custom_loss: 0.0,
            min_intensity: 0.0,
            max_dist_mean_mode: 0.0,
            max_neg_pixels: 0,
            min_score: 0,
            max_cc: 50,
            perc_cc: 15,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct EllipseQuantParams {
    pub xsize: usize,
    pub ysize: usize,
    pub q_position: usize,
    pub min_sigma: f64,
    pub max_sigma: f64,
    pub q_sigma: usize,
    pub q_angle: usize,
    pub min_intensity: [f64; 3],
    pub max_intensity: [f64; 3],
    pub q_intensity: [usize; 3],
    pub subtract_quantized: bool,
    pub ytox: f32,
    pub ytob: f32,
}

fn sum_of_square_differences_scalar(
    forig: &Image3F,
    smooth: &Image3F,
    pool: Option<&ThreadPool>,
) -> StatusOr<ImageF> {
    let color_coef0 = 0.0f32;
    let color_coef1 = 10.0f32;
    let color_coef2 = 0.0f32;
    let memory_manager = forig.memory_manager();
    let xsize = forig.xsize();
    let ysize = forig.ysize();
    let mut sum_of_squares = ImageF::create_in(xsize, ysize, 0, memory_manager)?;
    let process_row = |out: &mut ImageF, task: u32, _thread: usize| {
        let y = task as usize;
        let orig_row0 = forig.plane_row(0, y);
        let orig_row1 = forig.plane_row(1, y);
        let orig_row2 = forig.plane_row(2, y);
        let smooth_row0 = smooth.plane_row(0, y);
        let smooth_row1 = smooth.plane_row(1, y);
        let smooth_row2 = smooth.plane_row(2, y);
        let sos_row = out.row_mut(y);
        for x in 0..xsize {
            let mut v0 = orig_row0[x] - smooth_row0[x];
            let mut v1 = orig_row1[x] - smooth_row1[x];
            let mut v2 = orig_row2[x] - smooth_row2[x];
            v0 = (v0 * v0) * color_coef0;
            v1 = (v1 * v1) * color_coef1;
            v2 = (v2 * v2) * color_coef2;
            sos_row[x] = v0 + (v1 + v2);
        }
        Ok(())
    };
    // SAFETY: Each task writes only its own row of `sum_of_squares`.
    unsafe {
        run_on_pool_exclusive_no_init(pool, 0, ysize as u32, &mut sum_of_squares, process_row)
    }?;
    Ok(sum_of_squares)
}

fn weights_separable5_gaussian_0_65() -> WeightsSeparable5 {
    let w0 = 0.558311f32;
    let w1 = 0.210395f32;
    let w2 = 0.010449f32;
    WeightsSeparable5 {
        horz: [w0, w0, w0, w0, w1, w1, w1, w1, w2, w2, w2, w2],
        vert: [w0, w0, w0, w0, w1, w1, w1, w1, w2, w2, w2, w2],
    }
}

fn weights_separable5_gaussian_3() -> WeightsSeparable5 {
    let w0 = 0.222338f32;
    let w1 = 0.210431f32;
    let w2 = 0.1784f32;
    WeightsSeparable5 {
        horz: [w0, w0, w0, w0, w1, w1, w1, w1, w2, w2, w2, w2],
        vert: [w0, w0, w0, w0, w1, w1, w1, w1, w2, w2, w2, w2],
    }
}

fn compute_energy_image(
    orig: &Image3F,
    smooth: &mut Image3F,
    pool: Option<&ThreadPool>,
) -> StatusOr<ImageF> {
    let memory_manager = orig.memory_manager();
    let mut forig = Image3F::create_in(orig.xsize(), orig.ysize(), memory_manager)?;
    *smooth = Image3F::create_in(orig.xsize(), orig.ysize(), memory_manager)?;
    let rect = Rect::new(0, 0, orig.xsize(), orig.ysize());

    let weights1 = weights_separable5_gaussian_0_65();
    let weights3 = weights_separable5_gaussian_3();

    for c in 0..3 {
        separable5(orig.plane(c), rect, &weights3, pool, forig.plane_mut(c))?;
        separable5(forig.plane(c), rect, &weights3, pool, smooth.plane_mut(c))?;
        separable5(orig.plane(c), rect, &weights1, pool, forig.plane_mut(c))?;
    }

    if let Some(target) = super::hwy::encoder_target() {
        return super::enc_detect_dots_simd::sum_of_square_differences_simd(
            target, &forig, smooth, pool,
        );
    }
    sum_of_square_differences_scalar(&forig, smooth, pool)
}

#[derive(Clone, Copy, Default)]
struct Pixel {
    x: i32,
    y: i32,
}

fn extract_component(
    rect: Rect,
    img: &mut ImageF,
    pixels: &mut Vec<Pixel>,
    seed: Pixel,
    threshold: f64,
) -> bool {
    // Upstream literally lists {1, 0} twice and omits {-1, 0}.
    const NEIGHBORS: [Pixel; 8] = [
        Pixel { x: 1, y: -1 },
        Pixel { x: 1, y: 0 },
        Pixel { x: 1, y: 1 },
        Pixel { x: 0, y: -1 },
        Pixel { x: 0, y: 1 },
        Pixel { x: -1, y: -1 },
        Pixel { x: -1, y: 1 },
        Pixel { x: 1, y: 0 },
    ];
    let mut q = vec![seed];
    while let Some(current) = q.pop() {
        pixels.push(current);
        if pixels.len() > MAX_CC_SIZE {
            return false;
        }
        for delta in NEIGHBORS {
            let child = Pixel {
                x: current.x + delta.x,
                y: current.y + delta.y,
            };
            if child.x >= 0
                && (child.x as usize) < rect.xsize()
                && child.y >= 0
                && (child.y as usize) < rect.ysize()
            {
                let value =
                    &mut img.row_mut(rect.y0() + child.y as usize)[rect.x0() + child.x as usize];
                if f64::from(*value) > threshold {
                    *value = 0.0;
                    q.push(child);
                }
            }
        }
    }
    true
}

#[inline]
fn point_in_rect(r: Rect, p: Pixel) -> bool {
    (p.x as usize) >= r.x0()
        && (p.x as usize) < (r.x0() + r.xsize())
        && (p.y as usize) >= r.y0()
        && (p.y as usize) < (r.y0() + r.ysize())
}

#[derive(Default)]
struct ConnectedComponent {
    bounds: Rect,
    max_energy: f32,
    mean_energy: f32,
    var_energy: f32,
    mean_bg: f32,
    var_bg: f32,
    score: f32,
    mode: Pixel,
}

impl ConnectedComponent {
    fn new(bounds: Rect) -> Self {
        Self {
            bounds,
            max_energy: 0.0,
            mean_energy: 0.0,
            var_energy: 0.0,
            mean_bg: 0.0,
            var_bg: 0.0,
            score: 0.0,
            mode: Pixel::default(),
        }
    }

    fn comp_stats(&mut self, energy: &ImageF, rect: Rect, extra: i32) {
        self.max_energy = 0.0;
        self.mean_energy = 0.0;
        self.var_energy = 0.0;
        self.mean_bg = 0.0;
        self.var_bg = 0.0;
        let mut n_in = 0i32;
        let mut n_out = 0i32;
        self.mode = Pixel::default();
        for sy in -extra..(self.bounds.ysize() as i32 + extra) {
            let y = sy + self.bounds.y0() as i32;
            if y < 0 || (y as usize) >= rect.ysize() {
                continue;
            }
            let erow = &energy.row(rect.y0() + y as usize)[rect.x0()..];
            for sx in -extra..(self.bounds.xsize() as i32 + extra) {
                let x = sx + self.bounds.x0() as i32;
                if x < 0 || (x as usize) >= rect.xsize() {
                    continue;
                }
                let e = erow[x as usize];
                if e > self.max_energy {
                    self.max_energy = e;
                    self.mode.x = x;
                    self.mode.y = y;
                }
                if point_in_rect(self.bounds, Pixel { x, y }) {
                    self.mean_energy += e;
                    self.var_energy = mul_add_f32(e, e, self.var_energy);
                    n_in += 1;
                } else {
                    self.mean_bg += e;
                    self.var_bg = mul_add_f32(e, e, self.var_bg);
                    n_out += 1;
                }
            }
        }
        self.mean_energy /= n_in as f32;
        self.mean_bg /= n_out as f32;
        self.var_energy = mul_add_f32(
            -self.mean_energy,
            self.mean_energy,
            self.var_energy / n_in as f32,
        );
        self.var_bg = mul_add_f32(-self.mean_bg, self.mean_bg, self.var_bg / n_out as f32);
        self.score = (self.mean_energy - self.mean_bg) / self.var_bg.sqrt();
    }
}

fn bounding_rectangle(pixels: &[Pixel]) -> Rect {
    debug_assert!(!pixels.is_empty());
    let mut low_x = pixels[0].x;
    let mut high_x = pixels[0].x;
    let mut low_y = pixels[0].y;
    let mut high_y = pixels[0].y;
    for &p in pixels {
        low_x = low_x.min(p.x);
        high_x = high_x.max(p.x);
        low_y = low_y.min(p.y);
        high_y = high_y.max(p.y);
    }
    Rect::new(
        low_x as usize,
        low_y as usize,
        (high_x - low_x + 1) as usize,
        (high_y - low_y + 1) as usize,
    )
}

fn find_cc(
    energy: &ImageF,
    rect: Rect,
    t_low: f64,
    t_high: f64,
    max_window: u32,
    min_score: f64,
) -> StatusOr<Vec<ConnectedComponent>> {
    const EXTRA_RECT: i32 = 4;
    let memory_manager = energy.memory_manager();
    let mut img = ImageF::create_in(energy.xsize(), energy.ysize(), 0, memory_manager)?;
    copy_image_to(energy, &mut img)?;
    let mut ans = Vec::new();
    for y in 0..rect.ysize() {
        for x in 0..rect.xsize() {
            let val = img.row(rect.y0() + y)[rect.x0() + x];
            if f64::from(val) > t_high {
                let mut pixels = Vec::new();
                img.row_mut(rect.y0() + y)[rect.x0() + x] = 0.0;
                let seed = Pixel {
                    x: x as i32,
                    y: y as i32,
                };
                if !extract_component(rect, &mut img, &mut pixels, seed, t_low) {
                    continue;
                }
                let bounds = bounding_rectangle(&pixels);
                if bounds.xsize() < max_window as usize && bounds.ysize() < max_window as usize {
                    let mut cc = ConnectedComponent::new(bounds);
                    cc.comp_stats(energy, rect, EXTRA_RECT);
                    if f64::from(cc.score) < min_score {
                        continue;
                    }
                    ans.push(cc);
                }
            }
        }
    }
    Ok(ans)
}

#[derive(Default)]
struct GaussianEllipse {
    x: f64,
    y: f64,
    sigma_x: f64,
    sigma_y: f64,
    angle: f64,
    intensity: [f64; 3],
    l2_loss: f64,
    l1_loss: f64,
    ridge_loss: f64,
    custom_loss: f64,
    bg_color: [f64; 3],
    neg_pixels: usize,
    neg_value: [f64; 3],
}

fn dot_gaussian_model(
    dx: f64,
    dy: f64,
    ct: f64,
    st: f64,
    sigma_x: f64,
    sigma_y: f64,
    intensity: f64,
) -> f64 {
    let rx = mul_add_f64(ct, dx, st * dy);
    let ry = mul_add_f64(-st, dx, ct * dy);
    let md = (rx * rx / sigma_x) + (ry * ry / sigma_y);
    intensity * (-0.5 * md).exp()
}

fn compute_dot_losses(
    ellipse: &mut GaussianEllipse,
    cc: &ConnectedComponent,
    rect: Rect,
    img: &Image3F,
) {
    const RECT_BOUNDS: i32 = 2;
    const ZERO_EPSILON: f64 = 0.1;
    let ct = ellipse.angle.cos();
    let st = ellipse.angle.sin();
    let mut n = 0i32;
    ellipse.l1_loss = 0.0;
    ellipse.l2_loss = 0.0;
    ellipse.neg_pixels = 0;
    ellipse.neg_value = [0.0; 3];
    let dx_mm = f64::from(cc.mode.x) - ellipse.x;
    let dy_mm = f64::from(cc.mode.y) - ellipse.y;
    let dist_mean_mode_sq = mul_add_f64(dx_mm, dx_mm, dy_mm * dy_mm);
    ellipse.custom_loss = 0.0;
    for c in 0..3 {
        for sy in -RECT_BOUNDS..(cc.bounds.ysize() as i32 + RECT_BOUNDS) {
            let y = sy + cc.bounds.y0() as i32;
            if y < 0 || (y as usize) >= rect.ysize() {
                continue;
            }
            let row = &img.plane_row(c, rect.y0() + y as usize)[rect.x0()..];
            for sx in -RECT_BOUNDS..(cc.bounds.xsize() as i32 + RECT_BOUNDS) {
                let x = sx + cc.bounds.x0() as i32;
                if x < 0 || (x as usize) >= rect.xsize() {
                    continue;
                }
                let target = f64::from(row[x as usize]);
                let dot_delta = dot_gaussian_model(
                    f64::from(x) - ellipse.x,
                    f64::from(y) - ellipse.y,
                    ct,
                    st,
                    ellipse.sigma_x,
                    ellipse.sigma_y,
                    ellipse.intensity[c],
                );
                if dot_delta > target + ZERO_EPSILON {
                    ellipse.neg_pixels += 1;
                    ellipse.neg_value[c] += dot_delta - target;
                }
                let bkg = ellipse.bg_color[c];
                let pred = bkg + dot_delta;
                let diff = target - pred;
                let l2 = diff * diff;
                let l1 = diff.abs();
                ellipse.l2_loss += l2;
                ellipse.l1_loss += l1;
                let w = dot_gaussian_model(
                    f64::from(x - cc.mode.x),
                    f64::from(y - cc.mode.y),
                    1.0,
                    0.0,
                    1.0 + ellipse.sigma_x,
                    1.0 + ellipse.sigma_y,
                    1.0,
                );
                ellipse.custom_loss = mul_add_f64(w, l2, ellipse.custom_loss);
                n += 1;
            }
        }
    }
    ellipse.l2_loss /= f64::from(n);
    ellipse.custom_loss /= f64::from(n);
    ellipse.custom_loss += mul_add_f64(20.0, dist_mean_mode_sq, ellipse.neg_value[1]);
    ellipse.l1_loss /= f64::from(n);
    ellipse.ridge_loss = ellipse.l2_loss;
}

fn fit_gaussian_fast(
    cc: &ConnectedComponent,
    rect: Rect,
    img: &Image3F,
    background: &Image3F,
) -> StatusOr<GaussianEllipse> {
    const EPSILON: f64 = 1e-6;
    const RECT_BOUNDS: i32 = ELLIPSE_WINDOW_SIZE >> 1;
    let mut ans = GaussianEllipse::default();

    let mut sum = 0.0f64;
    let mut n = 0i32;
    let mut m1 = [0.0f64; 3];
    let mut m2 = [0.0f64; 3];
    let mut color = [0.0f64; 3];
    let mut bg_color = [0.0f64; 3];

    for (c, col) in color.iter_mut().enumerate() {
        let mode_y = rect.y0() + cc.mode.y as usize;
        let mode_x = rect.x0() + cc.mode.x as usize;
        *col =
            f64::from(img.plane_row(c, mode_y)[mode_x] - background.plane_row(c, mode_y)[mode_x]);
    }
    let sign = if color[1] > 0.0 { 1.0f64 } else { -1.0f64 };
    for sy in -RECT_BOUNDS..=RECT_BOUNDS {
        let y = sy + cc.mode.y;
        if y < 0 || (y as usize) >= rect.ysize() {
            continue;
        }
        let row = &img.plane_row(1, rect.y0() + y as usize)[rect.x0()..];
        let bgrow = &background.plane_row(1, rect.y0() + y as usize)[rect.x0()..];
        for sx in -RECT_BOUNDS..=RECT_BOUNDS {
            let x = sx + cc.mode.x;
            if x < 0 || (x as usize) >= rect.xsize() {
                continue;
            }
            let diff = f64::from(row[x as usize] - bgrow[x as usize]);
            let w_val = sign * diff;
            let w = if EPSILON < w_val { w_val } else { EPSILON };
            sum += w;

            let xf = f64::from(x);
            let yf = f64::from(y);
            m1[0] = mul_add_f64(w, xf, m1[0]);
            m1[1] = mul_add_f64(w, yf, m1[1]);
            m2[0] = mul_add_f64(w * xf, xf, m2[0]);
            m2[1] = mul_add_f64(w * xf, yf, m2[1]);
            m2[2] = mul_add_f64(w * yf, yf, m2[2]);
            for (c, bg) in bg_color.iter_mut().enumerate() {
                *bg += f64::from(
                    background.plane_row(c, rect.y0() + y as usize)[rect.x0() + x as usize],
                );
            }
            n += 1;
        }
    }
    if n <= 0 {
        return Err(StatusCode::GenericError);
    }

    for i in 0..3 {
        m1[i] /= sum;
        m2[i] /= sum;
        bg_color[i] /= f64::from(n);
    }

    ans.x = m1[0];
    ans.y = m1[1];
    for j in 0..3 {
        ans.intensity[j] = 1.1 * color[j];
    }

    let mut sigma: Matrix2x2 = [[0.0; 2]; 2];
    let mut d: Vector2 = [0.0; 2];
    let mut u: Matrix2x2 = [[0.0; 2]; 2];
    sigma[0][0] = mul_add_f64(-m1[0], m1[0], m2[0]);
    sigma[1][1] = mul_add_f64(-m1[1], m1[1], m2[2]);
    let s01 = mul_add_f64(-m1[0], m1[1], m2[1]);
    sigma[0][1] = s01;
    sigma[1][0] = s01;
    convert_to_diagonal(&sigma, &mut d, &mut u);
    let u_vec = u[1];
    let (p1, p2) = if d[0] < d[1] { (1, 0) } else { (0, 1) };
    ans.sigma_x = d[p1];
    ans.sigma_y = d[p2];
    ans.angle = u_vec[p1].atan2(u_vec[p2]);
    ans.l2_loss = 0.0;
    ans.bg_color = bg_color;

    let ct = ans.angle.cos();
    let st = ans.angle.sin();
    for c in 0..3 {
        let mut gg = 0.0f64;
        let mut gd = 0.0f64;
        let yc = cc.mode.y;
        let xc = cc.mode.x;
        for y in (yc - RECT_BOUNDS)..=(yc + RECT_BOUNDS) {
            if y < 0 || (y as usize) >= rect.ysize() {
                continue;
            }
            let row = &img.plane_row(c, rect.y0() + y as usize)[rect.x0()..];
            let bgrow = &background.plane_row(c, rect.y0() + y as usize)[rect.x0()..];
            for x in (xc - RECT_BOUNDS)..=(xc + RECT_BOUNDS) {
                if x < 0 || (x as usize) >= rect.xsize() {
                    continue;
                }
                let target = f64::from(row[x as usize] - bgrow[x as usize]);
                let gaussian = dot_gaussian_model(
                    f64::from(x) - ans.x,
                    f64::from(y) - ans.y,
                    ct,
                    st,
                    ans.sigma_x,
                    ans.sigma_y,
                    1.0,
                );
                gg = mul_add_f64(gaussian, gaussian, gg);
                gd = mul_add_f64(gaussian, target, gd);
            }
        }
        ans.intensity[c] = gd / (gg + 1e-6);
    }

    compute_dot_losses(&mut ans, cc, rect, img);
    Ok(ans)
}

fn fit_gaussian(
    cc: &ConnectedComponent,
    rect: Rect,
    img: &Image3F,
    background: &Image3F,
) -> StatusOr<GaussianEllipse> {
    let mut ellipse = fit_gaussian_fast(cc, rect, img, background)?;
    if ellipse.sigma_x < ellipse.sigma_y {
        std::mem::swap(&mut ellipse.sigma_x, &mut ellipse.sigma_y);
        ellipse.angle += PI / 2.0;
    }
    ellipse.angle = mul_add_f64(-PI, (ellipse.angle / PI).floor(), ellipse.angle);
    if (ellipse.angle - PI).abs() < 1e-6 || ellipse.angle.abs() < 1e-6 {
        ellipse.angle = 0.0;
    }
    if !(ellipse.angle >= 0.0 && ellipse.angle <= PI && ellipse.sigma_x >= ellipse.sigma_y) {
        return Err(StatusCode::GenericError);
    }
    Ok(ellipse)
}

/// `DetectGaussianEllipses` from `lib/jxl/enc_detect_dots.cc`.
pub fn detect_gaussian_ellipses(
    opsin: &Image3F,
    rect: Rect,
    params: &GaussianDetectParams,
    _q_params: &EllipseQuantParams,
    pool: Option<&ThreadPool>,
) -> StatusOr<Vec<PatchInfo>> {
    let memory_manager = opsin.memory_manager();
    let mut dots = Vec::new();
    let mut smooth = Image3F::create_in(opsin.xsize(), opsin.ysize(), memory_manager)?;
    let energy = compute_energy_image(opsin, &mut smooth, pool)?;
    let mut components = find_cc(
        &energy,
        rect,
        params.t_low,
        params.t_high,
        params.max_win_size,
        params.min_score as f64,
    )?;
    let num_cc = params.max_cc.min((components.len() * params.perc_cc) / 100);
    if components.len() > num_cc {
        libcpp_sort::sort_by(&mut components, |a, b| a.score > b.score);
        components.truncate(num_cc);
    }
    for cc in &components {
        let ellipse = fit_gaussian(cc, rect, opsin, &smooth)?;
        if ellipse.x < 0.0
            || ellipse.x.ceil() >= rect.xsize() as f64
            || ellipse.y < 0.0
            || ellipse.y.ceil() >= rect.ysize() as f64
        {
            continue;
        }
        if ellipse.neg_pixels > params.max_neg_pixels {
            continue;
        }
        let intensity = mul_add_f64(
            0.07,
            ellipse.intensity[2],
            mul_add_f64(0.72, ellipse.intensity[1], 0.21 * ellipse.intensity[0]),
        );
        let intensity_sq = intensity * intensity;
        let dx = ellipse.x - f64::from(cc.mode.x);
        let dy = ellipse.y - f64::from(cc.mode.y);
        let sq_dist_mean_mode = mul_add_f64(dx, dx, dy * dy);
        if ellipse.l2_loss < params.max_l2_loss
            && ellipse.custom_loss < params.max_custom_loss
            && intensity_sq > (params.min_intensity * params.min_intensity)
            && sq_dist_mean_mode < params.max_dist_mean_mode * params.max_dist_mean_mode
        {
            let x0 = cc.bounds.x0();
            let y0 = cc.bounds.y0();
            let pxsize = cc.bounds.xsize();
            let pysize = cc.bounds.ysize();
            let mut fpixels: [Vec<f32>; 3] = std::array::from_fn(|_| vec![0.0f32; pxsize * pysize]);
            for y in 0..pysize {
                for x in 0..pxsize {
                    for (c, plane) in fpixels.iter_mut().enumerate() {
                        plane[y * pxsize + x] = opsin.plane_row(c, rect.y0() + y0 + y)
                            [rect.x0() + x0 + x]
                            - smooth.plane_row(c, rect.y0() + y0 + y)[rect.x0() + x0 + x];
                    }
                }
            }
            dots.push(PatchInfo {
                patch: QuantizedPatch {
                    xsize: pxsize,
                    ysize: pysize,
                    pixels: Default::default(),
                    fpixels,
                },
                positions: vec![(x0 as u32, y0 as u32)],
            });
        }
    }
    Ok(dots)
}
