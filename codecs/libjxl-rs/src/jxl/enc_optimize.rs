// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! Scaled Conjugate Gradient nonlinear optimizer from lib/jxl/enc_optimize.h.

use super::base::float::mul_add_f64;

/// Fixed-size array of `f64` matching `jxl::optimize::Array<double, N>`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OptArray<const N: usize> {
    pub v: [f64; N],
}

impl<const N: usize> Default for OptArray<N> {
    fn default() -> Self {
        Self { v: [0.0; N] }
    }
}

impl<const N: usize> OptArray<N> {
    pub fn splat(val: f64) -> Self {
        Self { v: [val; N] }
    }

    pub fn add(&self, other: &Self) -> Self {
        let mut z = [0.0; N];
        for i in 0..N {
            z[i] = self.v[i] + other.v[i];
        }
        Self { v: z }
    }

    pub fn sub(&self, other: &Self) -> Self {
        let mut z = [0.0; N];
        for i in 0..N {
            z[i] = self.v[i] - other.v[i];
        }
        Self { v: z }
    }

    pub fn scale(&self, s: f64) -> Self {
        let mut y = [0.0; N];
        for i in 0..N {
            y[i] = s * self.v[i];
        }
        Self { v: y }
    }

    pub fn dot(&self, other: &Self) -> f64 {
        let mut r = 0.0f64;
        for i in 0..N {
            r = mul_add_f64(self.v[i], other.v[i], r);
        }
        r
    }
}

/// Objective function for [`optimize_with_scaled_conjugate_gradient_method`].
/// `compute(w, df)` returns `f(w)` and writes the negative gradient `-grad f(w)` into `df`.
pub trait ObjectiveFunction<const N: usize> {
    fn compute(&self, w: &OptArray<N>, df: &mut OptArray<N>) -> f64;
}

/// `OptimizeWithScaledConjugateGradientMethod` from `lib/jxl/enc_optimize.h`.
pub fn optimize_with_scaled_conjugate_gradient_method<const N: usize, F: ObjectiveFunction<N>>(
    f: &F,
    w0: OptArray<N>,
    grad_norm_threshold: f64,
    max_iters: usize,
) -> OptArray<N> {
    let rsq_threshold = grad_norm_threshold * grad_norm_threshold;
    let sigma0 = 0.0001f64;
    let l_min = 1.0e-15f64;
    let l_max = 1.0e15f64;

    let mut w = w0;
    let mut r = OptArray::<N>::default();
    let mut rt = OptArray::<N>::default();
    let mut fw = f.compute(&w, &mut r);
    let mut _rsq = r.dot(&r);
    let mut e = r;
    let mut p = r;
    let mut psq = 0.0f64;
    let mut m = 0.0f64;
    let mut t = 0.0f64;
    let mut l = 1.0f64;
    let mut success = true;
    let mut n_success = 0usize;
    let mut k = 0usize;

    while k < max_iters {
        k += 1;
        if success {
            m = -p.dot(&r);
            if m >= 0.0 {
                p = r;
                m = -p.dot(&r);
            }
            psq = p.dot(&p);
            let s = sigma0 / psq.sqrt();
            let wp_probe = w.add(&p.scale(s));
            f.compute(&wp_probe, &mut rt);
            t = p.dot(&r.sub(&rt)) / s;
        }

        let mut d = mul_add_f64(l, psq, t);
        if d <= 0.0 {
            d = l * psq;
            l -= t / psq;
        }

        let a = -m / d;
        let wp = w.add(&p.scale(a));
        let fp = f.compute(&wp, &mut rt);

        let big_d = 2.0 * (fp - fw) / (a * m);
        if big_d >= 0.0 {
            success = true;
            n_success += 1;
            w = wp;
        } else {
            success = false;
        }

        if success {
            e = r;
            r = rt;
            _rsq = r.dot(&r);
            fw = fp;
            if _rsq <= rsq_threshold {
                break;
            }
        }

        if big_d < 0.25 {
            l = if (4.0 * l) < l_max { 4.0 * l } else { l_max };
        } else if big_d > 0.75 {
            l = if (0.25 * l) > l_min { 0.25 * l } else { l_min };
        }

        if n_success.is_multiple_of(N) {
            p = r;
            l = 1.0;
        } else if success {
            let b = e.sub(&r).dot(&r) / m;
            p = p.scale(b).add(&r);
        }
    }

    w
}
