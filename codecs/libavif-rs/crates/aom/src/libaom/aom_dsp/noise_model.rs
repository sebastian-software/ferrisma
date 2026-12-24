/*
 * Copyright (c) 2017, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/aom_dsp/noise_model.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom_dsp::mathutils::TINY_NEAR_ZERO;
use crate::aom_dsp::noise_util::{
    aom_noise_psd_get_default_value, aom_noise_tx_filter, aom_noise_tx_forward, aom_noise_tx_free,
    aom_noise_tx_inverse, aom_noise_tx_malloc, aom_normalized_cross_correlation,
};
use crate::aom_mem::aom_mem::{aom_free, aom_malloc, aom_memalign};
use crate::platform::libm::{ceil, cos, exp, fabs, floor, log2, pow, qsort, round, sqrt};
use crate::types::*;
use libc::{abs, fprintf, memcpy, memmove, memset};

#[derive(Copy, Clone)]
#[repr(C)]
pub struct index_and_score_t {
    pub index: i32,
    pub score: f32,
}
#[inline]
extern "C-unwind" fn clamp(value: i32, low: i32, high: i32) -> i32 {
    return if value < low {
        low
    } else if value > high {
        high
    } else {
        value
    };
}
#[inline]
extern "C-unwind" fn fclamp(value: f64, low: f64, high: f64) -> f64 {
    return if value < low {
        low
    } else if value > high {
        high
    } else {
        value
    };
}
#[inline]
unsafe extern "C-unwind" fn linsolve(
    n: i32,
    A: *mut f64,
    stride: i32,
    b: *mut f64,
    x: *mut f64,
) -> i32 {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let mut k: i32 = 0;
    let mut c: f64 = 0.;
    k = 0;
    while k < n - 1 {
        i = n - 1;
        while i > k {
            if fabs(*A.offset(((i - 1) * stride + k) as isize))
                < fabs(*A.offset((i * stride + k) as isize))
            {
                j = 0;
                while j < n {
                    c = *A.offset((i * stride + j) as isize);
                    *A.offset((i * stride + j) as isize) =
                        *A.offset(((i - 1) * stride + j) as isize);
                    *A.offset(((i - 1) * stride + j) as isize) = c;
                    j += 1;
                }
                c = *b.offset(i as isize);
                *b.offset(i as isize) = *b.offset((i - 1) as isize);
                *b.offset((i - 1) as isize) = c;
            }
            i -= 1;
        }
        i = k;
        while i < n - 1 {
            if fabs(*A.offset((k * stride + k) as isize)) < TINY_NEAR_ZERO {
                return 0;
            }
            c = *A.offset(((i + 1) * stride + k) as isize) / *A.offset((k * stride + k) as isize);
            j = 0;
            while j < n {
                *A.offset(((i + 1) * stride + j) as isize) -=
                    c * *A.offset((k * stride + j) as isize);
                j += 1;
            }
            *b.offset((i + 1) as isize) -= c * *b.offset(k as isize);
            i += 1;
        }
        k += 1;
    }
    i = n - 1;
    while i >= 0 {
        if fabs(*A.offset((i * stride + i) as isize)) < TINY_NEAR_ZERO {
            return 0;
        }
        c = 0 as f64;
        j = i + 1;
        while j <= n - 1 {
            c += *A.offset((i * stride + j) as isize) * *x.offset(j as isize);
            j += 1;
        }
        *x.offset(i as isize) = (*b.offset(i as isize) - c) / *A.offset((i * stride + i) as isize);
        i -= 1;
    }
    return 1;
}
#[inline]
unsafe extern "C-unwind" fn multiply_mat(
    m1: *const f64,
    m2: *const f64,
    mut res: *mut f64,
    m1_rows: i32,
    inner_dim: i32,
    m2_cols: i32,
) {
    let mut sum: f64 = 0.;
    let mut row: i32 = 0;
    let mut col: i32 = 0;
    let mut inner: i32 = 0;
    row = 0;
    while row < m1_rows {
        col = 0;
        while col < m2_cols {
            sum = 0 as f64;
            inner = 0;
            while inner < inner_dim {
                sum += *m1.offset((row * inner_dim + inner) as isize)
                    * *m2.offset((inner * m2_cols + col) as isize);
                inner += 1;
            }
            let fresh0 = res;
            res = res.offset(1);
            *fresh0 = sum;
            col += 1;
        }
        row += 1;
    }
}
pub const kLowPolyNumParams: i32 = 3;
static kMaxLag: i32 = 4;
unsafe extern "C-unwind" fn get_block_mean_lowbd(
    data: *const u8,
    w: i32,
    h: i32,
    stride: i32,
    x_o: i32,
    y_o: i32,
    block_size: i32,
) -> f64 {
    let max_h: i32 = if h - y_o < block_size {
        h - y_o
    } else {
        block_size
    };
    let max_w: i32 = if w - x_o < block_size {
        w - x_o
    } else {
        block_size
    };
    let mut block_mean: f64 = 0 as f64;
    let mut y: i32 = 0;
    while y < max_h {
        let mut x: i32 = 0;
        while x < max_w {
            block_mean += *data.offset(((y_o + y) * stride + x_o + x) as isize) as i32 as f64;
            x += 1;
        }
        y += 1;
    }
    return block_mean / (max_w * max_h) as f64;
}
unsafe extern "C-unwind" fn get_block_mean_highbd(
    data: *const u16,
    w: i32,
    h: i32,
    stride: i32,
    x_o: i32,
    y_o: i32,
    block_size: i32,
) -> f64 {
    let max_h: i32 = if h - y_o < block_size {
        h - y_o
    } else {
        block_size
    };
    let max_w: i32 = if w - x_o < block_size {
        w - x_o
    } else {
        block_size
    };
    let mut block_mean: f64 = 0 as f64;
    let mut y: i32 = 0;
    while y < max_h {
        let mut x: i32 = 0;
        while x < max_w {
            block_mean += *data.offset(((y_o + y) * stride + x_o + x) as isize) as i32 as f64;
            x += 1;
        }
        y += 1;
    }
    return block_mean / (max_w * max_h) as f64;
}
#[inline]
unsafe extern "C-unwind" fn get_block_mean(
    data: *const u8,
    w: i32,
    h: i32,
    stride: i32,
    x_o: i32,
    y_o: i32,
    block_size: i32,
    use_highbd: i32,
) -> f64 {
    if use_highbd != 0 {
        return get_block_mean_highbd(data as *const u16, w, h, stride, x_o, y_o, block_size);
    }
    return get_block_mean_lowbd(data, w, h, stride, x_o, y_o, block_size);
}
unsafe extern "C-unwind" fn get_noise_var_lowbd(
    data: *const u8,
    denoised: *const u8,
    stride: i32,
    w: i32,
    h: i32,
    x_o: i32,
    y_o: i32,
    block_size_x: i32,
    block_size_y: i32,
) -> f64 {
    let max_h: i32 = if h - y_o < block_size_y {
        h - y_o
    } else {
        block_size_y
    };
    let max_w: i32 = if w - x_o < block_size_x {
        w - x_o
    } else {
        block_size_x
    };
    let mut noise_var: f64 = 0 as f64;
    let mut noise_mean: f64 = 0 as f64;
    let mut y: i32 = 0;
    while y < max_h {
        let mut x: i32 = 0;
        while x < max_w {
            let noise: f64 = *data.offset(((y_o + y) * stride + x_o + x) as isize) as f64
                - *denoised.offset(((y_o + y) * stride + x_o + x) as isize) as i32 as f64;
            noise_mean += noise;
            noise_var += noise * noise;
            x += 1;
        }
        y += 1;
    }
    noise_mean /= (max_w * max_h) as f64;
    return noise_var / (max_w * max_h) as f64 - noise_mean * noise_mean;
}
unsafe extern "C-unwind" fn get_noise_var_highbd(
    data: *const u16,
    denoised: *const u16,
    stride: i32,
    w: i32,
    h: i32,
    x_o: i32,
    y_o: i32,
    block_size_x: i32,
    block_size_y: i32,
) -> f64 {
    let max_h: i32 = if h - y_o < block_size_y {
        h - y_o
    } else {
        block_size_y
    };
    let max_w: i32 = if w - x_o < block_size_x {
        w - x_o
    } else {
        block_size_x
    };
    let mut noise_var: f64 = 0 as f64;
    let mut noise_mean: f64 = 0 as f64;
    let mut y: i32 = 0;
    while y < max_h {
        let mut x: i32 = 0;
        while x < max_w {
            let noise: f64 = *data.offset(((y_o + y) * stride + x_o + x) as isize) as f64
                - *denoised.offset(((y_o + y) * stride + x_o + x) as isize) as i32 as f64;
            noise_mean += noise;
            noise_var += noise * noise;
            x += 1;
        }
        y += 1;
    }
    noise_mean /= (max_w * max_h) as f64;
    return noise_var / (max_w * max_h) as f64 - noise_mean * noise_mean;
}
#[inline]
unsafe extern "C-unwind" fn get_noise_var(
    data: *const u8,
    denoised: *const u8,
    w: i32,
    h: i32,
    stride: i32,
    x_o: i32,
    y_o: i32,
    block_size_x: i32,
    block_size_y: i32,
    use_highbd: i32,
) -> f64 {
    if use_highbd != 0 {
        return get_noise_var_highbd(
            data as *const u16,
            denoised as *const u16,
            w,
            h,
            stride,
            x_o,
            y_o,
            block_size_x,
            block_size_y,
        );
    }
    return get_noise_var_lowbd(
        data,
        denoised,
        w,
        h,
        stride,
        x_o,
        y_o,
        block_size_x,
        block_size_y,
    );
}
unsafe extern "C-unwind" fn equation_system_clear(eqns: *mut aom_equation_system_t) {
    let n: i32 = (*eqns).n;
    memset(
        (*eqns).A as *mut core::ffi::c_void,
        0,
        (::core::mem::size_of::<f64>() as usize)
            .wrapping_mul(n as usize)
            .wrapping_mul(n as usize),
    );
    memset(
        (*eqns).x as *mut core::ffi::c_void,
        0,
        (::core::mem::size_of::<f64>() as usize).wrapping_mul(n as usize),
    );
    memset(
        (*eqns).b as *mut core::ffi::c_void,
        0,
        (::core::mem::size_of::<f64>() as usize).wrapping_mul(n as usize),
    );
}
unsafe extern "C-unwind" fn equation_system_copy(
    dst: *mut aom_equation_system_t,
    src: *const aom_equation_system_t,
) {
    let n: i32 = (*dst).n;
    memcpy(
        (*dst).A as *mut core::ffi::c_void,
        (*src).A as *const core::ffi::c_void,
        (::core::mem::size_of::<f64>() as usize)
            .wrapping_mul(n as usize)
            .wrapping_mul(n as usize),
    );
    memcpy(
        (*dst).x as *mut core::ffi::c_void,
        (*src).x as *const core::ffi::c_void,
        (::core::mem::size_of::<f64>() as usize).wrapping_mul(n as usize),
    );
    memcpy(
        (*dst).b as *mut core::ffi::c_void,
        (*src).b as *const core::ffi::c_void,
        (::core::mem::size_of::<f64>() as usize).wrapping_mul(n as usize),
    );
}
unsafe extern "C-unwind" fn equation_system_init(eqns: *mut aom_equation_system_t, n: i32) -> i32 {
    (*eqns).A = aom_malloc(
        (::core::mem::size_of::<f64>() as usize)
            .wrapping_mul(n as usize)
            .wrapping_mul(n as usize),
    ) as *mut f64;
    (*eqns).b =
        aom_malloc((::core::mem::size_of::<f64>() as usize).wrapping_mul(n as usize)) as *mut f64;
    (*eqns).x =
        aom_malloc((::core::mem::size_of::<f64>() as usize).wrapping_mul(n as usize)) as *mut f64;
    (*eqns).n = n;
    if ((*eqns).A).is_null() || ((*eqns).b).is_null() || ((*eqns).x).is_null() {
        fprintf(
            crate::platform::ferrisma_stderr(),
            b"Failed to allocate system of equations of size %d\n\0" as *const u8
                as *const core::ffi::c_char,
            n,
        );
        aom_free((*eqns).A as *mut core::ffi::c_void);
        aom_free((*eqns).b as *mut core::ffi::c_void);
        aom_free((*eqns).x as *mut core::ffi::c_void);
        memset(
            eqns as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<aom_equation_system_t>() as usize,
        );
        return 0;
    }
    equation_system_clear(eqns);
    return 1;
}
unsafe extern "C-unwind" fn equation_system_solve(eqns: *mut aom_equation_system_t) -> i32 {
    let n: i32 = (*eqns).n;
    let b: *mut f64 =
        aom_malloc((::core::mem::size_of::<f64>() as usize).wrapping_mul(n as usize)) as *mut f64;
    let A: *mut f64 = aom_malloc(
        (::core::mem::size_of::<f64>() as usize)
            .wrapping_mul(n as usize)
            .wrapping_mul(n as usize),
    ) as *mut f64;
    let mut ret: i32 = 0;
    if A.is_null() || b.is_null() {
        fprintf(
            crate::platform::ferrisma_stderr(),
            b"Unable to allocate temp values of size %dx%d\n\0" as *const u8
                as *const core::ffi::c_char,
            n,
            n,
        );
        aom_free(b as *mut core::ffi::c_void);
        aom_free(A as *mut core::ffi::c_void);
        return 0;
    }
    memcpy(
        A as *mut core::ffi::c_void,
        (*eqns).A as *const core::ffi::c_void,
        (::core::mem::size_of::<f64>() as usize)
            .wrapping_mul(n as usize)
            .wrapping_mul(n as usize),
    );
    memcpy(
        b as *mut core::ffi::c_void,
        (*eqns).b as *const core::ffi::c_void,
        (::core::mem::size_of::<f64>() as usize).wrapping_mul(n as usize),
    );
    ret = linsolve(n, A, (*eqns).n, b, (*eqns).x);
    aom_free(b as *mut core::ffi::c_void);
    aom_free(A as *mut core::ffi::c_void);
    if ret == 0 {
        return 0;
    }
    let mut i: i32 = 0;
    while i < n {
        if (*((*eqns).x).offset(i as isize) as f32).is_nan() as i32 != 0 {
            return 0;
        }
        i += 1;
    }
    return 1;
}
unsafe extern "C-unwind" fn equation_system_add(
    dest: *mut aom_equation_system_t,
    src: *mut aom_equation_system_t,
) {
    let n: i32 = (*dest).n;
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    i = 0;
    while i < n {
        j = 0;
        while j < n {
            *((*dest).A).offset((i * n + j) as isize) += *((*src).A).offset((i * n + j) as isize);
            j += 1;
        }
        *((*dest).b).offset(i as isize) += *((*src).b).offset(i as isize);
        i += 1;
    }
}
unsafe extern "C-unwind" fn equation_system_free(eqns: *mut aom_equation_system_t) {
    if eqns.is_null() {
        return;
    }
    aom_free((*eqns).A as *mut core::ffi::c_void);
    aom_free((*eqns).b as *mut core::ffi::c_void);
    aom_free((*eqns).x as *mut core::ffi::c_void);
    memset(
        eqns as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<aom_equation_system_t>() as usize,
    );
}
unsafe extern "C-unwind" fn noise_strength_solver_clear(solver: *mut aom_noise_strength_solver_t) {
    equation_system_clear(&raw mut (*solver).eqns);
    (*solver).num_equations = 0;
    (*solver).total = 0 as f64;
}
unsafe extern "C-unwind" fn noise_strength_solver_add(
    dest: *mut aom_noise_strength_solver_t,
    src: *mut aom_noise_strength_solver_t,
) {
    equation_system_add(&raw mut (*dest).eqns, &raw mut (*src).eqns);
    (*dest).num_equations += (*src).num_equations;
    (*dest).total += (*src).total;
}
extern "C-unwind" fn num_coeffs(params: aom_noise_model_params_t) -> i32 {
    let n: i32 = 2 * params.lag + 1;
    match params.shape as i32 {
        0 => return params.lag * (params.lag + 1),
        1 => return n * n / 2,
        _ => {}
    }
    return 0;
}
unsafe extern "C-unwind" fn noise_state_init(
    state: *mut aom_noise_state_t,
    n: i32,
    bit_depth: i32,
) -> i32 {
    let kNumBins: i32 = 20;
    if equation_system_init(&raw mut (*state).eqns, n) == 0 {
        fprintf(
            crate::platform::ferrisma_stderr(),
            b"Failed initialization noise state with size %d\n\0" as *const u8
                as *const core::ffi::c_char,
            n,
        );
        return 0;
    }
    (*state).ar_gain = 1.0f64;
    (*state).num_observations = 0;
    return aom_noise_strength_solver_init(&raw mut (*state).strength_solver, kNumBins, bit_depth);
}
unsafe extern "C-unwind" fn set_chroma_coefficient_fallback_soln(eqns: *mut aom_equation_system_t) {
    let kTolerance: f64 = 1e-6f64;
    let last: i32 = (*eqns).n - 1;
    memset(
        (*eqns).x as *mut core::ffi::c_void,
        0,
        (::core::mem::size_of::<f64>() as usize).wrapping_mul((*eqns).n as usize),
    );
    if fabs(*((*eqns).A).offset((last * (*eqns).n + last) as isize)) > kTolerance {
        *((*eqns).x).offset(last as isize) = *((*eqns).b).offset(last as isize)
            / *((*eqns).A).offset((last * (*eqns).n + last) as isize);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_noise_strength_lut_init"
)]
pub unsafe extern "C-unwind" fn aom_noise_strength_lut_init(
    lut: *mut aom_noise_strength_lut_t,
    num_points: i32,
) -> i32 {
    if lut.is_null() {
        return 0;
    }
    if num_points <= 0 {
        return 0;
    }
    (*lut).num_points = 0;
    (*lut).points =
        aom_malloc((num_points as usize).wrapping_mul(::core::mem::size_of::<[f64; 2]>() as usize))
            as *mut [f64; 2];
    if ((*lut).points).is_null() {
        return 0;
    }
    (*lut).num_points = num_points;
    memset(
        (*lut).points as *mut core::ffi::c_void,
        0,
        (::core::mem::size_of::<[f64; 2]>() as usize).wrapping_mul(num_points as usize),
    );
    return 1;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_noise_strength_lut_free"
)]
pub unsafe extern "C-unwind" fn aom_noise_strength_lut_free(lut: *mut aom_noise_strength_lut_t) {
    if lut.is_null() {
        return;
    }
    aom_free((*lut).points as *mut core::ffi::c_void);
    memset(
        lut as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<aom_noise_strength_lut_t>() as usize,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_noise_strength_lut_eval"
)]
pub unsafe extern "C-unwind" fn aom_noise_strength_lut_eval(
    lut: *const aom_noise_strength_lut_t,
    x: f64,
) -> f64 {
    let mut i: i32 = 0;
    if x < (*((*lut).points).offset(0))[0] {
        return (*((*lut).points).offset(0))[1];
    }
    i = 0;
    while i < (*lut).num_points - 1 {
        if x >= (*((*lut).points).offset(i as isize))[0]
            && x <= (*((*lut).points).offset((i + 1) as isize))[0]
        {
            let a: f64 = (x - (*((*lut).points).offset(i as isize))[0])
                / ((*((*lut).points).offset((i + 1) as isize))[0]
                    - (*((*lut).points).offset(i as isize))[0]);
            return (*((*lut).points).offset((i + 1) as isize))[1] * a
                + (*((*lut).points).offset(i as isize))[1] * (1.0f64 - a);
        }
        i += 1;
    }
    return (*((*lut).points).offset(((*lut).num_points - 1) as isize))[1];
}
unsafe extern "C-unwind" fn noise_strength_solver_get_bin_index(
    solver: *const aom_noise_strength_solver_t,
    value: f64,
) -> f64 {
    let val: f64 = fclamp(value, (*solver).min_intensity, (*solver).max_intensity) as f64;
    let range: f64 = (*solver).max_intensity - (*solver).min_intensity;
    return ((*solver).num_bins - 1) as f64 * (val - (*solver).min_intensity) / range;
}
unsafe extern "C-unwind" fn noise_strength_solver_get_value(
    solver: *const aom_noise_strength_solver_t,
    x: f64,
) -> f64 {
    let bin: f64 = noise_strength_solver_get_bin_index(solver, x) as f64;
    let bin_i0: i32 = floor(bin) as i32;
    let bin_i1: i32 = if ((*solver).num_bins - 1) < bin_i0 + 1 {
        (*solver).num_bins - 1
    } else {
        bin_i0 + 1
    };
    let a: f64 = bin - bin_i0 as f64;
    return (1.0f64 - a) * *((*solver).eqns.x).offset(bin_i0 as isize)
        + a * *((*solver).eqns.x).offset(bin_i1 as isize);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_noise_strength_solver_add_measurement"
)]
pub unsafe extern "C-unwind" fn aom_noise_strength_solver_add_measurement(
    solver: *mut aom_noise_strength_solver_t,
    block_mean: f64,
    noise_std: f64,
) {
    let bin: f64 = noise_strength_solver_get_bin_index(solver, block_mean) as f64;
    let bin_i0: i32 = floor(bin) as i32;
    let bin_i1: i32 = if ((*solver).num_bins - 1) < bin_i0 + 1 {
        (*solver).num_bins - 1
    } else {
        bin_i0 + 1
    };
    let a: f64 = bin - bin_i0 as f64;
    let n: i32 = (*solver).num_bins;
    *((*solver).eqns.A).offset((bin_i0 * n + bin_i0) as isize) += (1.0f64 - a) * (1.0f64 - a);
    *((*solver).eqns.A).offset((bin_i1 * n + bin_i0) as isize) += a * (1.0f64 - a);
    *((*solver).eqns.A).offset((bin_i1 * n + bin_i1) as isize) += a * a;
    *((*solver).eqns.A).offset((bin_i0 * n + bin_i1) as isize) += a * (1.0f64 - a);
    *((*solver).eqns.b).offset(bin_i0 as isize) += (1.0f64 - a) * noise_std;
    *((*solver).eqns.b).offset(bin_i1 as isize) += a * noise_std;
    (*solver).total += noise_std;
    (*solver).num_equations += 1;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_noise_strength_solver_solve"
)]
pub unsafe extern "C-unwind" fn aom_noise_strength_solver_solve(
    solver: *mut aom_noise_strength_solver_t,
) -> i32 {
    let n: i32 = (*solver).num_bins;
    let kAlpha: f64 = 2.0f64 * (*solver).num_equations as f64 / n as f64;
    let mut result: i32 = 0;
    let mut mean: f64 = 0 as f64;
    let old_A: *mut f64 = (*solver).eqns.A;
    let A: *mut f64 = aom_malloc(
        (::core::mem::size_of::<f64>() as usize)
            .wrapping_mul(n as usize)
            .wrapping_mul(n as usize),
    ) as *mut f64;
    if A.is_null() {
        fprintf(
            crate::platform::ferrisma_stderr(),
            b"Unable to allocate copy of A\n\0" as *const u8 as *const core::ffi::c_char,
        );
        return 0;
    }
    memcpy(
        A as *mut core::ffi::c_void,
        old_A as *const core::ffi::c_void,
        (::core::mem::size_of::<f64>() as usize)
            .wrapping_mul(n as usize)
            .wrapping_mul(n as usize),
    );
    let mut i: i32 = 0;
    while i < n {
        let i_lo: i32 = if 0 > i - 1 { 0 } else { i - 1 };
        let i_hi: i32 = if (n - 1) < i + 1 { n - 1 } else { i + 1 };
        *A.offset((i * n + i_lo) as isize) -= kAlpha;
        *A.offset((i * n + i) as isize) += 2 as f64 * kAlpha;
        *A.offset((i * n + i_hi) as isize) -= kAlpha;
        i += 1;
    }
    mean = (*solver).total / (*solver).num_equations as f64;
    let mut i_0: i32 = 0;
    while i_0 < n {
        *A.offset((i_0 * n + i_0) as isize) += 1.0f64 / 8192.0f64;
        *((*solver).eqns.b).offset(i_0 as isize) += mean / 8192.0f64;
        i_0 += 1;
    }
    (*solver).eqns.A = A;
    result = equation_system_solve(&raw mut (*solver).eqns);
    (*solver).eqns.A = old_A;
    aom_free(A as *mut core::ffi::c_void);
    return result;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_noise_strength_solver_init"
)]
pub unsafe extern "C-unwind" fn aom_noise_strength_solver_init(
    solver: *mut aom_noise_strength_solver_t,
    num_bins: i32,
    bit_depth: i32,
) -> i32 {
    if solver.is_null() {
        return 0;
    }
    memset(
        solver as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<aom_noise_strength_solver_t>() as usize,
    );
    (*solver).num_bins = num_bins;
    (*solver).min_intensity = 0 as f64;
    (*solver).max_intensity = ((1 << bit_depth) - 1) as f64;
    (*solver).total = 0 as f64;
    (*solver).num_equations = 0;
    return equation_system_init(&raw mut (*solver).eqns, num_bins);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_noise_strength_solver_free"
)]
pub unsafe extern "C-unwind" fn aom_noise_strength_solver_free(
    solver: *mut aom_noise_strength_solver_t,
) {
    if solver.is_null() {
        return;
    }
    equation_system_free(&raw mut (*solver).eqns);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_noise_strength_solver_get_center"
)]
pub unsafe extern "C-unwind" fn aom_noise_strength_solver_get_center(
    solver: *const aom_noise_strength_solver_t,
    i: i32,
) -> f64 {
    let range: f64 = (*solver).max_intensity - (*solver).min_intensity;
    let n: i32 = (*solver).num_bins;
    return i as f64 / (n - 1) as f64 * range + (*solver).min_intensity;
}
unsafe extern "C-unwind" fn update_piecewise_linear_residual(
    solver: *const aom_noise_strength_solver_t,
    lut: *const aom_noise_strength_lut_t,
    residual: *mut f64,
    start: i32,
    end: i32,
) {
    let dx: f64 = 255.0f64 / (*solver).num_bins as f64;
    let mut i: i32 = if start > 1 { start } else { 1 };
    while i
        < (if end < (*lut).num_points - 1 {
            end
        } else {
            (*lut).num_points - 1
        })
    {
        let lower: i32 = if 0 > floor(noise_strength_solver_get_bin_index(
            solver,
            (*((*lut).points).offset((i - 1) as isize))[0],
        )) as i32
        {
            0
        } else {
            floor(noise_strength_solver_get_bin_index(
                solver,
                (*((*lut).points).offset((i - 1) as isize))[0],
            )) as i32
        };
        let upper: i32 = if ((*solver).num_bins - 1)
            < ceil(noise_strength_solver_get_bin_index(
                solver,
                (*((*lut).points).offset((i + 1) as isize))[0],
            )) as i32
        {
            (*solver).num_bins - 1
        } else {
            ceil(noise_strength_solver_get_bin_index(
                solver,
                (*((*lut).points).offset((i + 1) as isize))[0],
            )) as i32
        };
        let mut r: f64 = 0 as f64;
        let mut j: i32 = lower;
        while j <= upper {
            let x: f64 = aom_noise_strength_solver_get_center(solver, j) as f64;
            if !(x < (*((*lut).points).offset((i - 1) as isize))[0]) {
                if !(x >= (*((*lut).points).offset((i + 1) as isize))[0]) {
                    let y: f64 = *((*solver).eqns.x).offset(j as isize);
                    let a: f64 = (x - (*((*lut).points).offset((i - 1) as isize))[0])
                        / ((*((*lut).points).offset((i + 1) as isize))[0]
                            - (*((*lut).points).offset((i - 1) as isize))[0]);
                    let estimate_y: f64 = (*((*lut).points).offset((i - 1) as isize))[1]
                        * (1.0f64 - a)
                        + (*((*lut).points).offset((i + 1) as isize))[1] * a;
                    r += fabs(y - estimate_y);
                }
            }
            j += 1;
        }
        *residual.offset(i as isize) = r * dx;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_noise_strength_solver_fit_piecewise"
)]
pub unsafe extern "C-unwind" fn aom_noise_strength_solver_fit_piecewise(
    solver: *const aom_noise_strength_solver_t,
    mut max_output_points: i32,
    lut: *mut aom_noise_strength_lut_t,
) -> i32 {
    let kTolerance: f64 = (*solver).max_intensity * 0.00625f64 / 255.0f64;
    if aom_noise_strength_lut_init(lut, (*solver).num_bins) == 0 {
        fprintf(
            crate::platform::ferrisma_stderr(),
            b"Failed to init lut\n\0" as *const u8 as *const core::ffi::c_char,
        );
        return 0;
    }
    let mut i: i32 = 0;
    while i < (*solver).num_bins {
        (*((*lut).points).offset(i as isize))[0] = aom_noise_strength_solver_get_center(solver, i);
        (*((*lut).points).offset(i as isize))[1] = *((*solver).eqns.x).offset(i as isize);
        i += 1;
    }
    if max_output_points < 0 {
        max_output_points = (*solver).num_bins;
    }
    let residual: *mut f64 = aom_malloc(
        ((*solver).num_bins as usize).wrapping_mul(::core::mem::size_of::<f64>() as usize),
    ) as *mut f64;
    if residual.is_null() {
        aom_noise_strength_lut_free(lut);
        return 0;
    }
    memset(
        residual as *mut core::ffi::c_void,
        0,
        (::core::mem::size_of::<f64>() as usize).wrapping_mul((*solver).num_bins as usize),
    );
    update_piecewise_linear_residual(solver, lut, residual, 0, (*solver).num_bins);
    while (*lut).num_points > 2 {
        let mut min_index: i32 = 1;
        let mut j: i32 = 1;
        while j < (*lut).num_points - 1 {
            if *residual.offset(j as isize) < *residual.offset(min_index as isize) {
                min_index = j;
            }
            j += 1;
        }
        let dx: f64 = (*((*lut).points).offset((min_index + 1) as isize))[0]
            - (*((*lut).points).offset((min_index - 1) as isize))[0];
        let avg_residual: f64 = *residual.offset(min_index as isize) / dx;
        if (*lut).num_points <= max_output_points && avg_residual > kTolerance {
            break;
        }
        let num_remaining: i32 = (*lut).num_points - min_index - 1;
        memmove(
            ((*lut).points).offset(min_index as isize) as *mut core::ffi::c_void,
            ((*lut).points).offset(min_index as isize).offset(1) as *const core::ffi::c_void,
            (::core::mem::size_of::<[f64; 2]>() as usize).wrapping_mul(num_remaining as usize),
        );
        (*lut).num_points -= 1;
        update_piecewise_linear_residual(solver, lut, residual, min_index - 1, min_index + 1);
    }
    aom_free(residual as *mut core::ffi::c_void);
    return 1;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_flat_block_finder_init"
)]
pub unsafe extern "C-unwind" fn aom_flat_block_finder_init(
    block_finder: *mut aom_flat_block_finder_t,
    block_size: i32,
    bit_depth: i32,
    use_highbd: i32,
) -> i32 {
    let n: i32 = block_size * block_size;
    let mut eqns: aom_equation_system_t = aom_equation_system_t {
        A: 0 as *mut f64,
        b: 0 as *mut f64,
        x: 0 as *mut f64,
        n: 0,
    };
    let mut AtA_inv: *mut f64 = 0 as *mut f64;
    let mut A: *mut f64 = 0 as *mut f64;
    let mut x: i32 = 0;
    let mut y: i32 = 0;
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    (*block_finder).A = 0 as *mut f64;
    (*block_finder).AtA_inv = 0 as *mut f64;
    if equation_system_init(&raw mut eqns, kLowPolyNumParams) == 0 {
        fprintf(
            crate::platform::ferrisma_stderr(),
            b"Failed to init equation system for block_size=%d\n\0" as *const u8
                as *const core::ffi::c_char,
            block_size,
        );
        return 0;
    }
    AtA_inv = aom_malloc(
        ((kLowPolyNumParams * kLowPolyNumParams) as usize)
            .wrapping_mul(::core::mem::size_of::<f64>() as usize),
    ) as *mut f64;
    A = aom_malloc(
        ((kLowPolyNumParams * n) as usize).wrapping_mul(::core::mem::size_of::<f64>() as usize),
    ) as *mut f64;
    if AtA_inv.is_null() || A.is_null() {
        fprintf(
            crate::platform::ferrisma_stderr(),
            b"Failed to alloc A or AtA_inv for block_size=%d\n\0" as *const u8
                as *const core::ffi::c_char,
            block_size,
        );
        aom_free(AtA_inv as *mut core::ffi::c_void);
        aom_free(A as *mut core::ffi::c_void);
        equation_system_free(&raw mut eqns);
        return 0;
    }
    (*block_finder).A = A;
    (*block_finder).AtA_inv = AtA_inv;
    (*block_finder).block_size = block_size;
    (*block_finder).normalization = ((1 << bit_depth) - 1) as f64;
    (*block_finder).use_highbd = use_highbd;
    y = 0;
    while y < block_size {
        let yd: f64 = (y as f64 - block_size as f64 / 2.0f64) / (block_size as f64 / 2.0f64);
        x = 0;
        while x < block_size {
            let xd: f64 = (x as f64 - block_size as f64 / 2.0f64) / (block_size as f64 / 2.0f64);
            let coords: [f64; 3] = [yd, xd, 1 as f64];
            let row: i32 = y * block_size + x;
            *A.offset((kLowPolyNumParams * row + 0) as isize) = yd;
            *A.offset((kLowPolyNumParams * row + 1) as isize) = xd;
            *A.offset((kLowPolyNumParams * row + 2) as isize) = 1 as f64;
            i = 0;
            while i < kLowPolyNumParams {
                j = 0;
                while j < kLowPolyNumParams {
                    *(eqns.A).offset((kLowPolyNumParams * i + j) as isize) +=
                        coords[i as usize] * coords[j as usize];
                    j += 1;
                }
                i += 1;
            }
            x += 1;
        }
        y += 1;
    }
    i = 0;
    while i < kLowPolyNumParams {
        memset(
            eqns.b as *mut core::ffi::c_void,
            0,
            (::core::mem::size_of::<f64>() as usize).wrapping_mul(kLowPolyNumParams as usize),
        );
        *(eqns.b).offset(i as isize) = 1 as f64;
        let ret: i32 = equation_system_solve(&raw mut eqns) as i32;
        if ret == 0 {
            return ret;
        }
        j = 0;
        while j < kLowPolyNumParams {
            *AtA_inv.offset((j * kLowPolyNumParams + i) as isize) = *(eqns.x).offset(j as isize);
            j += 1;
        }
        i += 1;
    }
    equation_system_free(&raw mut eqns);
    return 1;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_flat_block_finder_free"
)]
pub unsafe extern "C-unwind" fn aom_flat_block_finder_free(
    block_finder: *mut aom_flat_block_finder_t,
) {
    if block_finder.is_null() {
        return;
    }
    aom_free((*block_finder).A as *mut core::ffi::c_void);
    aom_free((*block_finder).AtA_inv as *mut core::ffi::c_void);
    memset(
        block_finder as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<aom_flat_block_finder_t>() as usize,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_flat_block_finder_extract_block"
)]
pub unsafe extern "C-unwind" fn aom_flat_block_finder_extract_block(
    block_finder: *const aom_flat_block_finder_t,
    data: *const u8,
    w: i32,
    h: i32,
    stride: i32,
    offsx: i32,
    offsy: i32,
    plane: *mut f64,
    block: *mut f64,
) {
    let block_size: i32 = (*block_finder).block_size;
    let n: i32 = block_size * block_size;
    let A: *const f64 = (*block_finder).A;
    let AtA_inv: *const f64 = (*block_finder).AtA_inv;
    let mut plane_coords: [f64; 3] = [0.; 3];
    let mut AtA_inv_b: [f64; 3] = [0.; 3];
    let mut xi: i32 = 0;
    let mut yi: i32 = 0;
    let mut i: i32 = 0;
    if (*block_finder).use_highbd != 0 {
        let data16: *const u16 = data as *const u16;
        yi = 0;
        while yi < block_size {
            let y: i32 = clamp(offsy + yi, 0, h - 1) as i32;
            xi = 0;
            while xi < block_size {
                let x: i32 = clamp(offsx + xi, 0, w - 1) as i32;
                *block.offset((yi * block_size + xi) as isize) =
                    *data16.offset((y * stride + x) as isize) as f64
                        / (*block_finder).normalization;
                xi += 1;
            }
            yi += 1;
        }
    } else {
        yi = 0;
        while yi < block_size {
            let y_0: i32 = clamp(offsy + yi, 0, h - 1) as i32;
            xi = 0;
            while xi < block_size {
                let x_0: i32 = clamp(offsx + xi, 0, w - 1) as i32;
                *block.offset((yi * block_size + xi) as isize) =
                    *data.offset((y_0 * stride + x_0) as isize) as f64
                        / (*block_finder).normalization;
                xi += 1;
            }
            yi += 1;
        }
    }
    multiply_mat(block, A, AtA_inv_b.as_mut_ptr(), 1, n, kLowPolyNumParams);
    multiply_mat(
        AtA_inv,
        AtA_inv_b.as_mut_ptr(),
        plane_coords.as_mut_ptr(),
        kLowPolyNumParams,
        kLowPolyNumParams,
        1,
    );
    multiply_mat(A, plane_coords.as_mut_ptr(), plane, n, kLowPolyNumParams, 1);
    i = 0;
    while i < n {
        *block.offset(i as isize) -= *plane.offset(i as isize);
        i += 1;
    }
}
unsafe extern "C-unwind" fn compare_scores(
    a: *const core::ffi::c_void,
    b: *const core::ffi::c_void,
) -> i32 {
    let diff: f32 = (*(a as *mut index_and_score_t)).score - (*(b as *mut index_and_score_t)).score;
    if diff < 0 as f32 {
        return -1;
    } else if diff > 0 as f32 {
        return 1;
    }
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_flat_block_finder_run"
)]
pub unsafe extern "C-unwind" fn aom_flat_block_finder_run(
    block_finder: *const aom_flat_block_finder_t,
    data: *const u8,
    w: i32,
    h: i32,
    stride: i32,
    flat_blocks: *mut u8,
) -> i32 {
    let block_size: i32 = (*block_finder).block_size;
    let n: i32 = block_size * block_size;
    let kTraceThreshold: f64 = 0.15f64 / (32 * 32) as f64;
    let kRatioThreshold: f64 = 1.25f64;
    let kNormThreshold: f64 = 0.08f64 / (32 * 32) as f64;
    let kVarThreshold: f64 = 0.005f64 / n as f64;
    let num_blocks_w: i32 = (w + block_size - 1) / block_size;
    let num_blocks_h: i32 = (h + block_size - 1) / block_size;
    let mut num_flat: i32 = 0;
    let plane: *mut f64 =
        aom_malloc((n as usize).wrapping_mul(::core::mem::size_of::<f64>() as usize)) as *mut f64;
    let block: *mut f64 =
        aom_malloc((n as usize).wrapping_mul(::core::mem::size_of::<f64>() as usize)) as *mut f64;
    let scores: *mut index_and_score_t = aom_malloc(
        ((num_blocks_w * num_blocks_h) as usize)
            .wrapping_mul(::core::mem::size_of::<index_and_score_t>() as usize),
    ) as *mut index_and_score_t;
    if plane.is_null() || block.is_null() || scores.is_null() {
        fprintf(
            crate::platform::ferrisma_stderr(),
            b"Failed to allocate memory for block of size %d\n\0" as *const u8
                as *const core::ffi::c_char,
            n,
        );
        aom_free(plane as *mut core::ffi::c_void);
        aom_free(block as *mut core::ffi::c_void);
        aom_free(scores as *mut core::ffi::c_void);
        return -1;
    }
    let mut by: i32 = 0;
    while by < num_blocks_h {
        let mut bx: i32 = 0;
        while bx < num_blocks_w {
            aom_flat_block_finder_extract_block(
                block_finder,
                data,
                w,
                h,
                stride,
                bx * block_size,
                by * block_size,
                plane,
                block,
            );
            let mut Gxx: f64 = 0 as f64;
            let mut Gxy: f64 = 0 as f64;
            let mut Gyy: f64 = 0 as f64;
            let mut mean: f64 = 0 as f64;
            let mut var: f64 = 0 as f64;
            let mut yi: i32 = 1;
            while yi < block_size - 1 {
                let mut xi: i32 = 1;
                while xi < block_size - 1 {
                    let gx: f64 = (*block.offset((yi * block_size + xi + 1) as isize)
                        - *block.offset((yi * block_size + xi - 1) as isize))
                        / 2 as f64;
                    let gy: f64 = (*block.offset((yi * block_size + xi + block_size) as isize)
                        - *block.offset((yi * block_size + xi - block_size) as isize))
                        / 2 as f64;
                    Gxx += gx * gx;
                    Gxy += gx * gy;
                    Gyy += gy * gy;
                    let value: f64 = *block.offset((yi * block_size + xi) as isize);
                    mean += value;
                    var += value * value;
                    xi += 1;
                }
                yi += 1;
            }
            mean /= ((block_size - 2) * (block_size - 2)) as f64;
            Gxx /= ((block_size - 2) * (block_size - 2)) as f64;
            Gxy /= ((block_size - 2) * (block_size - 2)) as f64;
            Gyy /= ((block_size - 2) * (block_size - 2)) as f64;
            var = var / ((block_size - 2) * (block_size - 2)) as f64 - mean * mean;
            let trace: f64 = Gxx + Gyy;
            let det: f64 = Gxx * Gyy - Gxy * Gxy;
            let e1: f64 = (trace + sqrt(trace * trace - 4 as f64 * det) as f64) / 2.0f64;
            let e2: f64 = (trace - sqrt(trace * trace - 4 as f64 * det) as f64) / 2.0f64;
            let norm: f64 = e1;
            let ratio: f64 = e1 / (if e2 > 1e-6f64 { e2 } else { 1e-6f64 });
            let is_flat: i32 = (trace < kTraceThreshold
                && ratio < kRatioThreshold
                && norm < kNormThreshold
                && var > kVarThreshold) as i32;
            let weights: [f64; 5] = [
                -6682 as f64,
                -0.2056f64,
                13087 as f64,
                -12434 as f64,
                2.5694f64,
            ];
            let mut sum_weights: f64 = weights[0] * var
                + weights[1] * ratio
                + weights[2] * trace
                + weights[3] * norm
                + weights[4];
            sum_weights = fclamp(sum_weights, -25.0f64, 100.0f64);
            let score: f32 = (1.0f64 / (1 as f64 + exp(-sum_weights))) as f32;
            *flat_blocks.offset((by * num_blocks_w + bx) as isize) =
                (if is_flat != 0 { 255 } else { 0 }) as u8;
            (*scores.offset((by * num_blocks_w + bx) as isize)).score =
                if var > kVarThreshold { score } else { 0 as f32 };
            (*scores.offset((by * num_blocks_w + bx) as isize)).index = by * num_blocks_w + bx;
            num_flat += is_flat;
            bx += 1;
        }
        by += 1;
    }
    qsort(
        scores as *mut core::ffi::c_void,
        (num_blocks_w * num_blocks_h) as usize,
        ::core::mem::size_of::<index_and_score_t>() as usize,
        Some(compare_scores),
    );
    let top_nth_percentile: i32 = num_blocks_w * num_blocks_h * 90 / 100;
    let score_threshold: f32 = (*scores.offset(top_nth_percentile as isize)).score;
    let mut i: i32 = 0;
    while i < num_blocks_w * num_blocks_h {
        if (*scores.offset(i as isize)).score >= score_threshold {
            num_flat += (*flat_blocks.offset((*scores.offset(i as isize)).index as isize) as i32
                == 0) as i32;
            let fresh1 = &raw mut *flat_blocks.offset((*scores.offset(i as isize)).index as isize);
            *fresh1 = (*fresh1 as i32 | 1) as u8;
        }
        i += 1;
    }
    aom_free(block as *mut core::ffi::c_void);
    aom_free(plane as *mut core::ffi::c_void);
    aom_free(scores as *mut core::ffi::c_void);
    return num_flat;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_noise_model_init")]
pub unsafe extern "C-unwind" fn aom_noise_model_init(
    model: *mut aom_noise_model_t,
    params: aom_noise_model_params_t,
) -> i32 {
    let n: i32 = num_coeffs(params) as i32;
    let lag: i32 = params.lag;
    let bit_depth: i32 = params.bit_depth;
    let mut x: i32 = 0;
    let mut y: i32 = 0;
    let mut i: i32 = 0;
    let mut c: i32 = 0;
    memset(
        model as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<aom_noise_model_t>() as usize,
    );
    if params.lag < 1 {
        fprintf(
            crate::platform::ferrisma_stderr(),
            b"Invalid noise param: lag = %d must be >= 1\n\0" as *const u8
                as *const core::ffi::c_char,
            params.lag,
        );
        return 0;
    }
    if params.lag > kMaxLag {
        fprintf(
            crate::platform::ferrisma_stderr(),
            b"Invalid noise param: lag = %d must be <= %d\n\0" as *const u8
                as *const core::ffi::c_char,
            params.lag,
            kMaxLag,
        );
        return 0;
    }
    if !(params.bit_depth == 8 || params.bit_depth == 10 || params.bit_depth == 12) {
        return 0;
    }
    (*model).params = params;
    c = 0;
    while c < 3 {
        if noise_state_init(
            &raw mut *((*model).combined_state).as_mut_ptr().offset(c as isize),
            n + (c > 0) as i32,
            bit_depth,
        ) == 0
        {
            fprintf(
                crate::platform::ferrisma_stderr(),
                b"Failed to allocate noise state for channel %d\n\0" as *const u8
                    as *const core::ffi::c_char,
                c,
            );
            aom_noise_model_free(model);
            return 0;
        }
        if noise_state_init(
            &raw mut *((*model).latest_state).as_mut_ptr().offset(c as isize),
            n + (c > 0) as i32,
            bit_depth,
        ) == 0
        {
            fprintf(
                crate::platform::ferrisma_stderr(),
                b"Failed to allocate noise state for channel %d\n\0" as *const u8
                    as *const core::ffi::c_char,
                c,
            );
            aom_noise_model_free(model);
            return 0;
        }
        c += 1;
    }
    (*model).n = n;
    (*model).coords =
        aom_malloc((::core::mem::size_of::<[i32; 2]>() as usize).wrapping_mul(n as usize))
            as *mut [i32; 2];
    if ((*model).coords).is_null() {
        aom_noise_model_free(model);
        return 0;
    }
    y = -lag;
    while y <= 0 {
        let max_x: i32 = if y == 0 { -1 } else { lag };
        x = -lag;
        while x <= max_x {
            match params.shape as i32 {
                0 => {
                    if abs(x) <= y + lag {
                        (*((*model).coords).offset(i as isize))[0] = x;
                        (*((*model).coords).offset(i as isize))[1] = y;
                        i += 1;
                    }
                }
                1 => {
                    (*((*model).coords).offset(i as isize))[0] = x;
                    (*((*model).coords).offset(i as isize))[1] = y;
                    i += 1;
                }
                _ => {
                    fprintf(
                        crate::platform::ferrisma_stderr(),
                        b"Invalid shape\n\0" as *const u8 as *const core::ffi::c_char,
                    );
                    aom_noise_model_free(model);
                    return 0;
                }
            }
            x += 1;
        }
        y += 1;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(i == n) {
        crate::platform::ferrisma_assert_fail(
            b"i == n\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/noise_model.c\0" as *const u8 as *const core::ffi::c_char,
            756 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"aom_noise_model_init\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return 1;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_noise_model_free")]
pub unsafe extern "C-unwind" fn aom_noise_model_free(model: *mut aom_noise_model_t) {
    let mut c: i32 = 0;
    if model.is_null() {
        return;
    }
    aom_free((*model).coords as *mut core::ffi::c_void);
    c = 0;
    while c < 3 {
        equation_system_free(
            &raw mut (*((*model).latest_state).as_mut_ptr().offset(c as isize)).eqns,
        );
        equation_system_free(
            &raw mut (*((*model).combined_state).as_mut_ptr().offset(c as isize)).eqns,
        );
        equation_system_free(
            &raw mut (*((*model).latest_state).as_mut_ptr().offset(c as isize))
                .strength_solver
                .eqns,
        );
        equation_system_free(
            &raw mut (*((*model).combined_state).as_mut_ptr().offset(c as isize))
                .strength_solver
                .eqns,
        );
        c += 1;
    }
    memset(
        model as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<aom_noise_model_t>() as usize,
    );
}
unsafe extern "C-unwind" fn extract_ar_row_lowbd(
    coords: *mut [i32; 2],
    num_coords: i32,
    data: *const u8,
    denoised: *const u8,
    stride: i32,
    sub_log2: *mut i32,
    alt_data: *const u8,
    alt_denoised: *const u8,
    alt_stride: i32,
    x: i32,
    y: i32,
    buffer: *mut f64,
) -> f64 {
    let mut i: i32 = 0;
    while i < num_coords {
        let x_i: i32 = x + (*coords.offset(i as isize))[0];
        let y_i: i32 = y + (*coords.offset(i as isize))[1];
        *buffer.offset(i as isize) = *data.offset((y_i * stride + x_i) as isize) as f64
            - *denoised.offset((y_i * stride + x_i) as isize) as i32 as f64;
        i += 1;
    }
    let val: f64 = *data.offset((y * stride + x) as isize) as f64
        - *denoised.offset((y * stride + x) as isize) as i32 as f64;
    if !alt_data.is_null() && !alt_denoised.is_null() {
        let mut avg_data: f64 = 0 as f64;
        let mut avg_denoised: f64 = 0 as f64;
        let mut num_samples: i32 = 0;
        let mut dy_i: i32 = 0;
        while dy_i < 1 << *sub_log2.offset(1) {
            let y_up: i32 = (y << *sub_log2.offset(1)) + dy_i;
            let mut dx_i: i32 = 0;
            while dx_i < 1 << *sub_log2.offset(0) {
                let x_up: i32 = (x << *sub_log2.offset(0)) + dx_i;
                avg_data += *alt_data.offset((y_up * alt_stride + x_up) as isize) as i32 as f64;
                avg_denoised +=
                    *alt_denoised.offset((y_up * alt_stride + x_up) as isize) as i32 as f64;
                num_samples += 1;
                dx_i += 1;
            }
            dy_i += 1;
        }
        *buffer.offset(num_coords as isize) = (avg_data - avg_denoised) / num_samples as f64;
    }
    return val;
}
unsafe extern "C-unwind" fn extract_ar_row_highbd(
    coords: *mut [i32; 2],
    num_coords: i32,
    data: *const u16,
    denoised: *const u16,
    stride: i32,
    sub_log2: *mut i32,
    alt_data: *const u16,
    alt_denoised: *const u16,
    alt_stride: i32,
    x: i32,
    y: i32,
    buffer: *mut f64,
) -> f64 {
    let mut i: i32 = 0;
    while i < num_coords {
        let x_i: i32 = x + (*coords.offset(i as isize))[0];
        let y_i: i32 = y + (*coords.offset(i as isize))[1];
        *buffer.offset(i as isize) = *data.offset((y_i * stride + x_i) as isize) as f64
            - *denoised.offset((y_i * stride + x_i) as isize) as i32 as f64;
        i += 1;
    }
    let val: f64 = *data.offset((y * stride + x) as isize) as f64
        - *denoised.offset((y * stride + x) as isize) as i32 as f64;
    if !alt_data.is_null() && !alt_denoised.is_null() {
        let mut avg_data: f64 = 0 as f64;
        let mut avg_denoised: f64 = 0 as f64;
        let mut num_samples: i32 = 0;
        let mut dy_i: i32 = 0;
        while dy_i < 1 << *sub_log2.offset(1) {
            let y_up: i32 = (y << *sub_log2.offset(1)) + dy_i;
            let mut dx_i: i32 = 0;
            while dx_i < 1 << *sub_log2.offset(0) {
                let x_up: i32 = (x << *sub_log2.offset(0)) + dx_i;
                avg_data += *alt_data.offset((y_up * alt_stride + x_up) as isize) as i32 as f64;
                avg_denoised +=
                    *alt_denoised.offset((y_up * alt_stride + x_up) as isize) as i32 as f64;
                num_samples += 1;
                dx_i += 1;
            }
            dy_i += 1;
        }
        *buffer.offset(num_coords as isize) = (avg_data - avg_denoised) / num_samples as f64;
    }
    return val;
}
unsafe extern "C-unwind" fn add_block_observations(
    noise_model: *mut aom_noise_model_t,
    c: i32,
    data: *const u8,
    denoised: *const u8,
    w: i32,
    h: i32,
    stride: i32,
    sub_log2: *mut i32,
    alt_data: *const u8,
    alt_denoised: *const u8,
    alt_stride: i32,
    flat_blocks: *const u8,
    block_size: i32,
    num_blocks_w: i32,
    num_blocks_h: i32,
) -> i32 {
    let lag: i32 = (*noise_model).params.lag;
    let num_coords: i32 = (*noise_model).n;
    let normalization: f64 = ((1 << (*noise_model).params.bit_depth) - 1) as f64;
    let A: *mut f64 = (*noise_model).latest_state[c as usize].eqns.A;
    let b: *mut f64 = (*noise_model).latest_state[c as usize].eqns.b;
    let buffer: *mut f64 = aom_malloc(
        (::core::mem::size_of::<f64>() as usize).wrapping_mul((num_coords + 1) as usize),
    ) as *mut f64;
    let n: i32 = (*noise_model).latest_state[c as usize].eqns.n;
    if buffer.is_null() {
        fprintf(
            crate::platform::ferrisma_stderr(),
            b"Unable to allocate buffer of size %d\n\0" as *const u8 as *const core::ffi::c_char,
            num_coords + 1,
        );
        return 0;
    }
    let mut by: i32 = 0;
    while by < num_blocks_h {
        let y_o: i32 = by * (block_size >> *sub_log2.offset(1));
        let mut bx: i32 = 0;
        while bx < num_blocks_w {
            let x_o: i32 = bx * (block_size >> *sub_log2.offset(0));
            if !(*flat_blocks.offset((by * num_blocks_w + bx) as isize) == 0) {
                let y_start: i32 = if by > 0
                    && *flat_blocks.offset(((by - 1) * num_blocks_w + bx) as isize) as i32 != 0
                {
                    0
                } else {
                    lag
                };
                let x_start: i32 = if bx > 0
                    && *flat_blocks.offset((by * num_blocks_w + bx - 1) as isize) as i32 != 0
                {
                    0
                } else {
                    lag
                };
                let y_end: i32 = if (h >> *sub_log2.offset(1))
                    - by * (block_size >> *sub_log2.offset(1))
                    < block_size >> *sub_log2.offset(1)
                {
                    (h >> *sub_log2.offset(1)) - by * (block_size >> *sub_log2.offset(1))
                } else {
                    block_size >> *sub_log2.offset(1)
                };
                let x_end: i32 = if (w >> *sub_log2.offset(0))
                    - bx * (block_size >> *sub_log2.offset(0))
                    - lag
                    < (if (bx + 1) < num_blocks_w
                        && *flat_blocks.offset((by * num_blocks_w + bx + 1) as isize) as i32 != 0
                    {
                        block_size >> *sub_log2.offset(0)
                    } else {
                        (block_size >> *sub_log2.offset(0)) - lag
                    }) {
                    (w >> *sub_log2.offset(0)) - bx * (block_size >> *sub_log2.offset(0)) - lag
                } else if (bx + 1) < num_blocks_w
                    && *flat_blocks.offset((by * num_blocks_w + bx + 1) as isize) as i32 != 0
                {
                    block_size >> *sub_log2.offset(0)
                } else {
                    (block_size >> *sub_log2.offset(0)) - lag
                };
                let mut y: i32 = y_start;
                while y < y_end {
                    let mut x: i32 = x_start;
                    while x < x_end {
                        let val: f64 = if (*noise_model).params.use_highbd != 0 {
                            extract_ar_row_highbd(
                                (*noise_model).coords,
                                num_coords,
                                data as *const u16,
                                denoised as *const u16,
                                stride,
                                sub_log2,
                                alt_data as *const u16,
                                alt_denoised as *const u16,
                                alt_stride,
                                x + x_o,
                                y + y_o,
                                buffer,
                            ) as f64
                        } else {
                            extract_ar_row_lowbd(
                                (*noise_model).coords,
                                num_coords,
                                data,
                                denoised,
                                stride,
                                sub_log2,
                                alt_data,
                                alt_denoised,
                                alt_stride,
                                x + x_o,
                                y + y_o,
                                buffer,
                            ) as f64
                        };
                        let mut i: i32 = 0;
                        while i < n {
                            let mut j: i32 = 0;
                            while j < n {
                                *A.offset((i * n + j) as isize) += *buffer.offset(i as isize)
                                    * *buffer.offset(j as isize)
                                    / (normalization * normalization);
                                j += 1;
                            }
                            *b.offset(i as isize) +=
                                *buffer.offset(i as isize) * val / (normalization * normalization);
                            i += 1;
                        }
                        (*noise_model).latest_state[c as usize].num_observations += 1;
                        x += 1;
                    }
                    y += 1;
                }
            }
            bx += 1;
        }
        by += 1;
    }
    aom_free(buffer as *mut core::ffi::c_void);
    return 1;
}
unsafe extern "C-unwind" fn add_noise_std_observations(
    noise_model: *mut aom_noise_model_t,
    c: i32,
    coeffs: *const f64,
    data: *const u8,
    denoised: *const u8,
    w: i32,
    h: i32,
    stride: i32,
    sub_log2: *mut i32,
    alt_data: *const u8,
    alt_stride: i32,
    flat_blocks: *const u8,
    block_size: i32,
    num_blocks_w: i32,
    num_blocks_h: i32,
) {
    let num_coords: i32 = (*noise_model).n;
    let noise_strength_solver: *mut aom_noise_strength_solver_t = &raw mut (*((*noise_model)
        .latest_state)
        .as_mut_ptr()
        .offset(c as isize))
    .strength_solver;
    let noise_strength_luma: *const aom_noise_strength_solver_t =
        &raw mut (*((*noise_model).latest_state).as_mut_ptr().offset(0)).strength_solver;
    let luma_gain: f64 = (*noise_model).latest_state[0].ar_gain;
    let noise_gain: f64 = (*noise_model).latest_state[c as usize].ar_gain;
    let mut by: i32 = 0;
    while by < num_blocks_h {
        let y_o: i32 = by * (block_size >> *sub_log2.offset(1));
        let mut bx: i32 = 0;
        while bx < num_blocks_w {
            let x_o: i32 = bx * (block_size >> *sub_log2.offset(0));
            if !(*flat_blocks.offset((by * num_blocks_w + bx) as isize) == 0) {
                let num_samples_h: i32 = if (h >> *sub_log2.offset(1))
                    - by * (block_size >> *sub_log2.offset(1))
                    < block_size >> *sub_log2.offset(1)
                {
                    (h >> *sub_log2.offset(1)) - by * (block_size >> *sub_log2.offset(1))
                } else {
                    block_size >> *sub_log2.offset(1)
                };
                let num_samples_w: i32 = if (w >> *sub_log2.offset(0))
                    - bx * (block_size >> *sub_log2.offset(0))
                    < block_size >> *sub_log2.offset(0)
                {
                    (w >> *sub_log2.offset(0)) - bx * (block_size >> *sub_log2.offset(0))
                } else {
                    block_size >> *sub_log2.offset(0)
                };
                if num_samples_w * num_samples_h > block_size {
                    let block_mean: f64 = get_block_mean(
                        if !alt_data.is_null() { alt_data } else { data },
                        w,
                        h,
                        if !alt_data.is_null() {
                            alt_stride
                        } else {
                            stride
                        },
                        x_o << *sub_log2.offset(0),
                        y_o << *sub_log2.offset(1),
                        block_size,
                        (*noise_model).params.use_highbd,
                    ) as f64;
                    let noise_var: f64 = get_noise_var(
                        data,
                        denoised,
                        stride,
                        w >> *sub_log2.offset(0),
                        h >> *sub_log2.offset(1),
                        x_o,
                        y_o,
                        block_size >> *sub_log2.offset(0),
                        block_size >> *sub_log2.offset(1),
                        (*noise_model).params.use_highbd,
                    ) as f64;
                    let luma_strength: f64 = if c > 0 {
                        luma_gain
                            * noise_strength_solver_get_value(noise_strength_luma, block_mean)
                                as f64
                    } else {
                        0 as f64
                    };
                    let corr: f64 = if c > 0 {
                        *coeffs.offset(num_coords as isize)
                    } else {
                        0 as f64
                    };
                    let uncorr_std: f64 = sqrt(
                        if noise_var / 16 as f64 > noise_var - pow(corr * luma_strength, 2 as f64) {
                            noise_var / 16 as f64
                        } else {
                            noise_var - pow(corr * luma_strength, 2 as f64)
                        },
                    ) as f64;
                    let adjusted_strength: f64 = uncorr_std / noise_gain;
                    aom_noise_strength_solver_add_measurement(
                        noise_strength_solver,
                        block_mean,
                        adjusted_strength,
                    );
                }
            }
            bx += 1;
        }
        by += 1;
    }
}
unsafe extern "C-unwind" fn is_noise_model_different(noise_model: *mut aom_noise_model_t) -> i32 {
    let kCoeffThreshold: f64 = 0.9f64;
    let kStrengthThreshold: f64 = 0.005f64 * (1 << (*noise_model).params.bit_depth - 8) as f64;
    let mut c: i32 = 0;
    while c < 1 {
        let corr: f64 = aom_normalized_cross_correlation(
            (*noise_model).latest_state[c as usize].eqns.x,
            (*noise_model).combined_state[c as usize].eqns.x,
            (*noise_model).combined_state[c as usize].eqns.n,
        ) as f64;
        if corr < kCoeffThreshold {
            return 1;
        }
        let dx: f64 = 1.0f64
            / (*noise_model).latest_state[c as usize]
                .strength_solver
                .num_bins as f64;
        let latest_eqns: *const aom_equation_system_t = &raw mut (*((*noise_model).latest_state)
            .as_mut_ptr()
            .offset(c as isize))
        .strength_solver
        .eqns;
        let combined_eqns: *const aom_equation_system_t = &raw mut (*((*noise_model)
            .combined_state)
            .as_mut_ptr()
            .offset(c as isize))
        .strength_solver
        .eqns;
        let mut diff: f64 = 0 as f64;
        let mut total_weight: f64 = 0 as f64;
        let mut j: i32 = 0;
        while j < (*latest_eqns).n {
            let mut weight: f64 = 0 as f64;
            let mut i: i32 = 0;
            while i < (*latest_eqns).n {
                weight += *((*latest_eqns).A).offset((i * (*latest_eqns).n + j) as isize);
                i += 1;
            }
            weight = sqrt(weight);
            diff += weight
                * fabs(
                    *((*latest_eqns).x).offset(j as isize)
                        - *((*combined_eqns).x).offset(j as isize),
                );
            total_weight += weight;
            j += 1;
        }
        if diff * dx / total_weight > kStrengthThreshold {
            return 1;
        }
        c += 1;
    }
    return 0;
}
unsafe extern "C-unwind" fn ar_equation_system_solve(
    state: *mut aom_noise_state_t,
    is_chroma: i32,
) -> i32 {
    let ret: i32 = equation_system_solve(&raw mut (*state).eqns) as i32;
    (*state).ar_gain = 1.0f64;
    if ret == 0 {
        return ret;
    }
    let mut var: f64 = 0 as f64;
    let n: i32 = (*state).eqns.n;
    let mut i: i32 = 0;
    while i < (*state).eqns.n - is_chroma {
        var += *((*state).eqns.A).offset((i * n + i) as isize) / (*state).num_observations as f64;
        i += 1;
    }
    var /= (n - is_chroma) as f64;
    let mut sum_covar: f64 = 0 as f64;
    let mut i_0: i32 = 0;
    while i_0 < (*state).eqns.n - is_chroma {
        let mut bi: f64 = *((*state).eqns.b).offset(i_0 as isize);
        if is_chroma != 0 {
            bi -= *((*state).eqns.A).offset((i_0 * n + (n - 1)) as isize)
                * *((*state).eqns.x).offset((n - 1) as isize);
        }
        sum_covar +=
            bi * *((*state).eqns.x).offset(i_0 as isize) / (*state).num_observations as f64;
        i_0 += 1;
    }
    let noise_var: f64 = if var - sum_covar > 1e-6f64 {
        var - sum_covar
    } else {
        1e-6f64
    };
    (*state).ar_gain = if 1 as f64
        > sqrt(if var / noise_var > 1e-6f64 {
            var / noise_var
        } else {
            1e-6f64
        }) {
        1 as f64
    } else {
        sqrt(if var / noise_var > 1e-6f64 {
            var / noise_var
        } else {
            1e-6f64
        })
    };
    return ret;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_noise_model_update"
)]
pub unsafe extern "C-unwind" fn aom_noise_model_update(
    noise_model: *mut aom_noise_model_t,
    data: *const *const u8,
    denoised: *const *const u8,
    w: i32,
    h: i32,
    stride: *mut i32,
    chroma_sub_log2: *mut i32,
    flat_blocks: *const u8,
    block_size: i32,
) -> aom_noise_status_t {
    let num_blocks_w: i32 = (w + block_size - 1) / block_size;
    let num_blocks_h: i32 = (h + block_size - 1) / block_size;
    let mut y_model_different: i32 = 0;
    let mut num_blocks: i32 = 0;
    let mut i: i32 = 0;
    let mut channel: i32 = 0;
    if block_size <= 1 {
        fprintf(
            crate::platform::ferrisma_stderr(),
            b"block_size = %d must be > 1\n\0" as *const u8 as *const core::ffi::c_char,
            block_size,
        );
        return AOM_NOISE_STATUS_INVALID_ARGUMENT as i32 as aom_noise_status_t;
    }
    if block_size < (*noise_model).params.lag * 2 + 1 {
        fprintf(
            crate::platform::ferrisma_stderr(),
            b"block_size = %d must be >= %d\n\0" as *const u8 as *const core::ffi::c_char,
            block_size,
            (*noise_model).params.lag * 2 + 1,
        );
        return AOM_NOISE_STATUS_INVALID_ARGUMENT as i32 as aom_noise_status_t;
    }
    i = 0;
    while i < 3 {
        equation_system_clear(
            &raw mut (*((*noise_model).latest_state)
                .as_mut_ptr()
                .offset(i as isize))
            .eqns,
        );
        (*noise_model).latest_state[i as usize].num_observations = 0;
        noise_strength_solver_clear(
            &raw mut (*((*noise_model).latest_state)
                .as_mut_ptr()
                .offset(i as isize))
            .strength_solver,
        );
        i += 1;
    }
    i = 0;
    while i < num_blocks_h * num_blocks_w {
        if *flat_blocks.offset(i as isize) != 0 {
            num_blocks += 1;
        }
        i += 1;
    }
    if num_blocks <= 1 {
        fprintf(
            crate::platform::ferrisma_stderr(),
            b"Not enough flat blocks to update noise estimate\n\0" as *const u8
                as *const core::ffi::c_char,
        );
        return AOM_NOISE_STATUS_INSUFFICIENT_FLAT_BLOCKS as i32 as aom_noise_status_t;
    }
    channel = 0;
    while channel < 3 {
        let mut no_subsampling: [i32; 2] = [0, 0];
        let alt_data: *const u8 = if channel > 0 {
            *data.offset(0)
        } else {
            0 as *const u8
        };
        let alt_denoised: *const u8 = if channel > 0 {
            *denoised.offset(0)
        } else {
            0 as *const u8
        };
        let sub: *mut i32 = if channel > 0 {
            chroma_sub_log2 as *mut i32
        } else {
            no_subsampling.as_mut_ptr()
        };
        let is_chroma: i32 = (channel != 0) as i32;
        if (*data.offset(channel as isize)).is_null()
            || (*denoised.offset(channel as isize)).is_null()
        {
            break;
        }
        if add_block_observations(
            noise_model,
            channel,
            *data.offset(channel as isize),
            *denoised.offset(channel as isize),
            w,
            h,
            *stride.offset(channel as isize),
            sub as *mut i32,
            alt_data,
            alt_denoised,
            *stride.offset(0),
            flat_blocks,
            block_size,
            num_blocks_w,
            num_blocks_h,
        ) == 0
        {
            fprintf(
                crate::platform::ferrisma_stderr(),
                b"Adding block observation failed\n\0" as *const u8 as *const core::ffi::c_char,
            );
            return AOM_NOISE_STATUS_INTERNAL_ERROR as i32 as aom_noise_status_t;
        }
        if ar_equation_system_solve(
            &raw mut *((*noise_model).latest_state)
                .as_mut_ptr()
                .offset(channel as isize),
            is_chroma,
        ) == 0
        {
            if is_chroma != 0 {
                set_chroma_coefficient_fallback_soln(
                    &raw mut (*((*noise_model).latest_state)
                        .as_mut_ptr()
                        .offset(channel as isize))
                    .eqns,
                );
            } else {
                fprintf(
                    crate::platform::ferrisma_stderr(),
                    b"Solving latest noise equation system failed %d!\n\0" as *const u8
                        as *const core::ffi::c_char,
                    channel,
                );
                return AOM_NOISE_STATUS_INTERNAL_ERROR as i32 as aom_noise_status_t;
            }
        }
        add_noise_std_observations(
            noise_model,
            channel,
            (*noise_model).latest_state[channel as usize].eqns.x,
            *data.offset(channel as isize),
            *denoised.offset(channel as isize),
            w,
            h,
            *stride.offset(channel as isize),
            sub as *mut i32,
            alt_data,
            *stride.offset(0),
            flat_blocks,
            block_size,
            num_blocks_w,
            num_blocks_h,
        );
        if aom_noise_strength_solver_solve(
            &raw mut (*((*noise_model).latest_state)
                .as_mut_ptr()
                .offset(channel as isize))
            .strength_solver,
        ) == 0
        {
            fprintf(
                crate::platform::ferrisma_stderr(),
                b"Solving latest noise strength failed!\n\0" as *const u8
                    as *const core::ffi::c_char,
            );
            return AOM_NOISE_STATUS_INTERNAL_ERROR as i32 as aom_noise_status_t;
        }
        if channel == 0
            && (*noise_model).combined_state[channel as usize]
                .strength_solver
                .num_equations
                > 0
            && is_noise_model_different(noise_model) != 0
        {
            y_model_different = 1;
        }
        if !(y_model_different != 0) {
            (*noise_model).combined_state[channel as usize].num_observations +=
                (*noise_model).latest_state[channel as usize].num_observations;
            equation_system_add(
                &raw mut (*((*noise_model).combined_state)
                    .as_mut_ptr()
                    .offset(channel as isize))
                .eqns,
                &raw mut (*((*noise_model).latest_state)
                    .as_mut_ptr()
                    .offset(channel as isize))
                .eqns,
            );
            if ar_equation_system_solve(
                &raw mut *((*noise_model).combined_state)
                    .as_mut_ptr()
                    .offset(channel as isize),
                is_chroma,
            ) == 0
            {
                if is_chroma != 0 {
                    set_chroma_coefficient_fallback_soln(
                        &raw mut (*((*noise_model).combined_state)
                            .as_mut_ptr()
                            .offset(channel as isize))
                        .eqns,
                    );
                } else {
                    fprintf(
                        crate::platform::ferrisma_stderr(),
                        b"Solving combined noise equation system failed %d!\n\0" as *const u8
                            as *const core::ffi::c_char,
                        channel,
                    );
                    return AOM_NOISE_STATUS_INTERNAL_ERROR as i32 as aom_noise_status_t;
                }
            }
            noise_strength_solver_add(
                &raw mut (*((*noise_model).combined_state)
                    .as_mut_ptr()
                    .offset(channel as isize))
                .strength_solver,
                &raw mut (*((*noise_model).latest_state)
                    .as_mut_ptr()
                    .offset(channel as isize))
                .strength_solver,
            );
            if aom_noise_strength_solver_solve(
                &raw mut (*((*noise_model).combined_state)
                    .as_mut_ptr()
                    .offset(channel as isize))
                .strength_solver,
            ) == 0
            {
                fprintf(
                    crate::platform::ferrisma_stderr(),
                    b"Solving combined noise strength failed!\n\0" as *const u8
                        as *const core::ffi::c_char,
                );
                return AOM_NOISE_STATUS_INTERNAL_ERROR as i32 as aom_noise_status_t;
            }
        }
        channel += 1;
    }
    return (if y_model_different != 0 {
        AOM_NOISE_STATUS_DIFFERENT_NOISE_TYPE as i32
    } else {
        AOM_NOISE_STATUS_OK as i32
    }) as aom_noise_status_t;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_noise_model_save_latest"
)]
pub unsafe extern "C-unwind" fn aom_noise_model_save_latest(noise_model: *mut aom_noise_model_t) {
    let mut c: i32 = 0;
    while c < 3 {
        equation_system_copy(
            &raw mut (*((*noise_model).combined_state)
                .as_mut_ptr()
                .offset(c as isize))
            .eqns,
            &raw mut (*((*noise_model).latest_state)
                .as_mut_ptr()
                .offset(c as isize))
            .eqns,
        );
        equation_system_copy(
            &raw mut (*((*noise_model).combined_state)
                .as_mut_ptr()
                .offset(c as isize))
            .strength_solver
            .eqns,
            &raw mut (*((*noise_model).latest_state)
                .as_mut_ptr()
                .offset(c as isize))
            .strength_solver
            .eqns,
        );
        (*noise_model).combined_state[c as usize]
            .strength_solver
            .num_equations = (*noise_model).latest_state[c as usize]
            .strength_solver
            .num_equations;
        (*noise_model).combined_state[c as usize].num_observations =
            (*noise_model).latest_state[c as usize].num_observations;
        (*noise_model).combined_state[c as usize].ar_gain =
            (*noise_model).latest_state[c as usize].ar_gain;
        c += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_noise_model_get_grain_parameters"
)]
pub unsafe extern "C-unwind" fn aom_noise_model_get_grain_parameters(
    noise_model: *mut aom_noise_model_t,
    film_grain: *mut aom_film_grain_t,
) -> i32 {
    if (*noise_model).params.lag > 3 {
        fprintf(
            crate::platform::ferrisma_stderr(),
            b"params.lag = %d > 3\n\0" as *const u8 as *const core::ffi::c_char,
            (*noise_model).params.lag,
        );
        return 0;
    }
    let random_seed: u16 = (*film_grain).random_seed;
    memset(
        film_grain as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<aom_film_grain_t>() as usize,
    );
    (*film_grain).random_seed = random_seed;
    (*film_grain).apply_grain = 1;
    (*film_grain).update_parameters = 1;
    (*film_grain).ar_coeff_lag = (*noise_model).params.lag;
    let mut scaling_points: [aom_noise_strength_lut_t; 3] = [aom_noise_strength_lut_t {
        points: 0 as *mut [f64; 2],
        num_points: 0,
    }; 3];
    if aom_noise_strength_solver_fit_piecewise(
        &raw mut (*((*noise_model).combined_state).as_mut_ptr().offset(0)).strength_solver,
        14,
        scaling_points.as_mut_ptr().offset(0),
    ) == 0
    {
        return 0;
    }
    if aom_noise_strength_solver_fit_piecewise(
        &raw mut (*((*noise_model).combined_state).as_mut_ptr().offset(1)).strength_solver,
        10,
        scaling_points.as_mut_ptr().offset(1),
    ) == 0
    {
        aom_noise_strength_lut_free(scaling_points.as_mut_ptr().offset(0));
        return 0;
    }
    if aom_noise_strength_solver_fit_piecewise(
        &raw mut (*((*noise_model).combined_state).as_mut_ptr().offset(2)).strength_solver,
        10,
        scaling_points.as_mut_ptr().offset(2),
    ) == 0
    {
        aom_noise_strength_lut_free(scaling_points.as_mut_ptr().offset(0));
        aom_noise_strength_lut_free(scaling_points.as_mut_ptr().offset(1));
        return 0;
    }
    let strength_divisor: f64 = (1 << (*noise_model).params.bit_depth - 8) as f64;
    let mut max_scaling_value: f64 = 1e-4f64;
    let mut c: i32 = 0;
    while c < 3 {
        let mut i: i32 = 0;
        while i < scaling_points[c as usize].num_points {
            (*(scaling_points[c as usize].points).offset(i as isize))[0] = if (255 as f64)
                < (*(scaling_points[c as usize].points).offset(i as isize))[0] / strength_divisor
            {
                255 as f64
            } else {
                (*(scaling_points[c as usize].points).offset(i as isize))[0] / strength_divisor
            };
            (*(scaling_points[c as usize].points).offset(i as isize))[1] = if (255 as f64)
                < (*(scaling_points[c as usize].points).offset(i as isize))[1] / strength_divisor
            {
                255 as f64
            } else {
                (*(scaling_points[c as usize].points).offset(i as isize))[1] / strength_divisor
            };
            max_scaling_value = if (*(scaling_points[c as usize].points).offset(i as isize))[1]
                > max_scaling_value
            {
                (*(scaling_points[c as usize].points).offset(i as isize))[1]
            } else {
                max_scaling_value
            };
            i += 1;
        }
        c += 1;
    }
    let max_scaling_value_log2: i32 =
        clamp(floor(log2(max_scaling_value) + 1 as f64) as i32, 2, 5) as i32;
    (*film_grain).scaling_shift = 5 + (8 - max_scaling_value_log2);
    let scale_factor: f64 = (1 << 8 - max_scaling_value_log2) as f64;
    (*film_grain).num_y_points = scaling_points[0].num_points;
    (*film_grain).num_cb_points = scaling_points[1].num_points;
    (*film_grain).num_cr_points = scaling_points[2].num_points;
    let film_grain_scaling: [*mut [i32; 2]; 3] = [
        ((*film_grain).scaling_points_y).as_mut_ptr(),
        ((*film_grain).scaling_points_cb).as_mut_ptr(),
        ((*film_grain).scaling_points_cr).as_mut_ptr(),
    ];
    let mut c_0: i32 = 0;
    while c_0 < 3 {
        let mut i_0: i32 = 0;
        while i_0 < scaling_points[c_0 as usize].num_points {
            (*(film_grain_scaling[c_0 as usize]).offset(i_0 as isize))[0] =
                ((*(scaling_points[c_0 as usize].points).offset(i_0 as isize))[0] + 0.5f64) as i32;
            (*(film_grain_scaling[c_0 as usize]).offset(i_0 as isize))[1] = clamp(
                (scale_factor * (*(scaling_points[c_0 as usize].points).offset(i_0 as isize))[1]
                    + 0.5f64) as i32,
                0,
                255,
            );
            i_0 += 1;
        }
        c_0 += 1;
    }
    aom_noise_strength_lut_free(scaling_points.as_mut_ptr().offset(0));
    aom_noise_strength_lut_free(scaling_points.as_mut_ptr().offset(1));
    aom_noise_strength_lut_free(scaling_points.as_mut_ptr().offset(2));
    let n_coeff: i32 = (*noise_model).combined_state[0].eqns.n;
    let mut max_coeff: f64 = 1e-4f64;
    let mut min_coeff: f64 = -1e-4f64;
    let mut y_corr: [f64; 2] = [0 as f64, 0 as f64];
    let mut avg_luma_strength: f64 = 0 as f64;
    let mut c_1: i32 = 0;
    while c_1 < 3 {
        let eqns: *mut aom_equation_system_t = &raw mut (*((*noise_model).combined_state)
            .as_mut_ptr()
            .offset(c_1 as isize))
        .eqns;
        let mut i_1: i32 = 0;
        while i_1 < n_coeff {
            max_coeff = if max_coeff > *((*eqns).x).offset(i_1 as isize) {
                max_coeff
            } else {
                *((*eqns).x).offset(i_1 as isize)
            };
            min_coeff = if min_coeff < *((*eqns).x).offset(i_1 as isize) {
                min_coeff
            } else {
                *((*eqns).x).offset(i_1 as isize)
            };
            i_1 += 1;
        }
        let solver: *mut aom_noise_strength_solver_t = &raw mut (*((*noise_model).combined_state)
            .as_mut_ptr()
            .offset(c_1 as isize))
        .strength_solver;
        let mut average_strength: f64 = 0 as f64;
        let mut total_weight: f64 = 0 as f64;
        let mut i_2: i32 = 0;
        while i_2 < (*solver).eqns.n {
            let mut w: f64 = 0 as f64;
            let mut j: i32 = 0;
            while j < (*solver).eqns.n {
                w += *((*solver).eqns.A).offset((i_2 * (*solver).eqns.n + j) as isize);
                j += 1;
            }
            w = sqrt(w);
            average_strength += *((*solver).eqns.x).offset(i_2 as isize) * w;
            total_weight += w;
            i_2 += 1;
        }
        if total_weight == 0 as f64 {
            average_strength = 1 as f64;
        } else {
            average_strength /= total_weight;
        }
        if c_1 == 0 {
            avg_luma_strength = average_strength;
        } else {
            y_corr[(c_1 - 1) as usize] = if average_strength > 1e-6f64 {
                avg_luma_strength * *((*eqns).x).offset(n_coeff as isize) / average_strength
            } else {
                0 as f64
            };
            max_coeff = if max_coeff > y_corr[(c_1 - 1) as usize] {
                max_coeff
            } else {
                y_corr[(c_1 - 1) as usize]
            };
            min_coeff = if min_coeff < y_corr[(c_1 - 1) as usize] {
                min_coeff
            } else {
                y_corr[(c_1 - 1) as usize]
            };
        }
        c_1 += 1;
    }
    (*film_grain).ar_coeff_shift = clamp(
        7 - (if 1 as f64 + floor(log2(max_coeff)) > ceil(log2(-min_coeff)) {
            1 as f64 + floor(log2(max_coeff))
        } else {
            ceil(log2(-min_coeff))
        }) as i32,
        6,
        9,
    );
    let scale_ar_coeff: f64 = (1 << (*film_grain).ar_coeff_shift) as f64;
    let ar_coeffs: [*mut i32; 3] = [
        ((*film_grain).ar_coeffs_y).as_mut_ptr(),
        ((*film_grain).ar_coeffs_cb).as_mut_ptr(),
        ((*film_grain).ar_coeffs_cr).as_mut_ptr(),
    ];
    let mut c_2: i32 = 0;
    while c_2 < 3 {
        let eqns_0: *mut aom_equation_system_t = &raw mut (*((*noise_model).combined_state)
            .as_mut_ptr()
            .offset(c_2 as isize))
        .eqns;
        let mut i_3: i32 = 0;
        while i_3 < n_coeff {
            *(ar_coeffs[c_2 as usize]).offset(i_3 as isize) = clamp(
                round(scale_ar_coeff * *((*eqns_0).x).offset(i_3 as isize)) as i32,
                -128,
                127,
            );
            i_3 += 1;
        }
        if c_2 > 0 {
            *(ar_coeffs[c_2 as usize]).offset(n_coeff as isize) = clamp(
                round(scale_ar_coeff * y_corr[(c_2 - 1) as usize]) as i32,
                -128,
                127,
            );
        }
        c_2 += 1;
    }
    (*film_grain).cb_mult = 128;
    (*film_grain).cb_luma_mult = 192;
    (*film_grain).cb_offset = 256;
    (*film_grain).cr_mult = 128;
    (*film_grain).cr_luma_mult = 192;
    (*film_grain).cr_offset = 256;
    (*film_grain).chroma_scaling_from_luma = 0;
    (*film_grain).grain_scale_shift = 0;
    (*film_grain).overlap_flag = 1;
    return 1;
}
unsafe extern "C-unwind" fn pointwise_multiply(a: *const f32, b: *mut f32, n: i32) {
    let mut i: i32 = 0;
    while i < n {
        *b.offset(i as isize) *= *a.offset(i as isize);
        i += 1;
    }
}
unsafe extern "C-unwind" fn get_half_cos_window(block_size: i32) -> *mut f32 {
    let window_function: *mut f32 = aom_malloc(
        ((block_size * block_size) as usize).wrapping_mul(::core::mem::size_of::<f32>() as usize),
    ) as *mut f32;
    if window_function.is_null() {
        return 0 as *mut f32;
    }
    let mut y: i32 = 0;
    while y < block_size {
        let cos_yd: f64 = cos((0.5f64 + y as f64) * PI / block_size as f64 - PI / 2 as f64) as f64;
        let mut x: i32 = 0;
        while x < block_size {
            let cos_xd: f64 =
                cos((0.5f64 + x as f64) * PI / block_size as f64 - PI / 2 as f64) as f64;
            *window_function.offset((y * block_size + x) as isize) = (cos_yd * cos_xd) as f32;
            x += 1;
        }
        y += 1;
    }
    return window_function;
}
unsafe extern "C-unwind" fn dither_and_quantize_lowbd(
    result: *mut f32,
    result_stride: i32,
    denoised: *mut u8,
    w: i32,
    h: i32,
    stride: i32,
    chroma_sub_w: i32,
    chroma_sub_h: i32,
    block_size: i32,
    block_normalization: f32,
) {
    let mut y: i32 = 0;
    while y < h >> chroma_sub_h {
        let mut x: i32 = 0;
        while x < w >> chroma_sub_w {
            let result_idx: i32 = (y + (block_size >> chroma_sub_h)) * result_stride
                + x
                + (block_size >> chroma_sub_w);
            let new_val: u8 = (if (if *result.offset(result_idx as isize) * block_normalization
                + 0.5f32
                > 0 as f32
            {
                *result.offset(result_idx as isize) * block_normalization + 0.5f32
            } else {
                0 as f32
            }) < block_normalization
            {
                if *result.offset(result_idx as isize) * block_normalization + 0.5f32 > 0 as f32 {
                    *result.offset(result_idx as isize) * block_normalization + 0.5f32
                } else {
                    0 as f32
                }
            } else {
                block_normalization
            }) as u8;
            let mut err: f32 =
                -(new_val as f32 / block_normalization - *result.offset(result_idx as isize));
            if fabsf(err) < 1e-6f32 {
                err = 0.0f32;
            }
            *denoised.offset((y * stride + x) as isize) = new_val;
            if (x + 1) < w >> chroma_sub_w {
                *result.offset((result_idx + 1) as isize) += err * 7.0f32 / 16.0f32;
            }
            if (y + 1) < h >> chroma_sub_h {
                if x > 0 {
                    *result.offset((result_idx + result_stride - 1) as isize) +=
                        err * 3.0f32 / 16.0f32;
                }
                *result.offset((result_idx + result_stride) as isize) += err * 5.0f32 / 16.0f32;
                if (x + 1) < w >> chroma_sub_w {
                    *result.offset((result_idx + result_stride + 1) as isize) +=
                        err * 1.0f32 / 16.0f32;
                }
            }
            x += 1;
        }
        y += 1;
    }
}
unsafe extern "C-unwind" fn dither_and_quantize_highbd(
    result: *mut f32,
    result_stride: i32,
    denoised: *mut u16,
    w: i32,
    h: i32,
    stride: i32,
    chroma_sub_w: i32,
    chroma_sub_h: i32,
    block_size: i32,
    block_normalization: f32,
) {
    let mut y: i32 = 0;
    while y < h >> chroma_sub_h {
        let mut x: i32 = 0;
        while x < w >> chroma_sub_w {
            let result_idx: i32 = (y + (block_size >> chroma_sub_h)) * result_stride
                + x
                + (block_size >> chroma_sub_w);
            let new_val: u16 = (if (if *result.offset(result_idx as isize) * block_normalization
                + 0.5f32
                > 0 as f32
            {
                *result.offset(result_idx as isize) * block_normalization + 0.5f32
            } else {
                0 as f32
            }) < block_normalization
            {
                if *result.offset(result_idx as isize) * block_normalization + 0.5f32 > 0 as f32 {
                    *result.offset(result_idx as isize) * block_normalization + 0.5f32
                } else {
                    0 as f32
                }
            } else {
                block_normalization
            }) as u16;
            let mut err: f32 =
                -(new_val as f32 / block_normalization - *result.offset(result_idx as isize));
            if fabsf(err) < 1e-6f32 {
                err = 0.0f32;
            }
            *denoised.offset((y * stride + x) as isize) = new_val;
            if (x + 1) < w >> chroma_sub_w {
                *result.offset((result_idx + 1) as isize) += err * 7.0f32 / 16.0f32;
            }
            if (y + 1) < h >> chroma_sub_h {
                if x > 0 {
                    *result.offset((result_idx + result_stride - 1) as isize) +=
                        err * 3.0f32 / 16.0f32;
                }
                *result.offset((result_idx + result_stride) as isize) += err * 5.0f32 / 16.0f32;
                if (x + 1) < w >> chroma_sub_w {
                    *result.offset((result_idx + result_stride + 1) as isize) +=
                        err * 1.0f32 / 16.0f32;
                }
            }
            x += 1;
        }
        y += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_wiener_denoise_2d")]
pub unsafe extern "C-unwind" fn aom_wiener_denoise_2d(
    data: *const *const u8,
    denoised: *mut *mut u8,
    w: i32,
    h: i32,
    stride: *mut i32,
    chroma_sub: *mut i32,
    noise_psd: *mut *mut f32,
    block_size: i32,
    bit_depth: i32,
    use_highbd: i32,
) -> i32 {
    let mut plane: *mut f32 = 0 as *mut f32;
    let mut block: *mut f32 = 0 as *mut f32;
    let mut window_full: *mut f32 = 0 as *mut f32;
    let mut window_chroma: *mut f32 = 0 as *mut f32;
    let mut block_d: *mut f64 = 0 as *mut f64;
    let mut plane_d: *mut f64 = 0 as *mut f64;
    let mut tx_full: *mut aom_noise_tx_t = 0 as *mut aom_noise_tx_t;
    let mut tx_chroma: *mut aom_noise_tx_t = 0 as *mut aom_noise_tx_t;
    let num_blocks_w: i32 = (w + block_size - 1) / block_size;
    let num_blocks_h: i32 = (h + block_size - 1) / block_size;
    let result_stride: i32 = (num_blocks_w + 2) * block_size;
    let result_height: i32 = (num_blocks_h + 2) * block_size;
    let mut result: *mut f32 = 0 as *mut f32;
    let mut init_success: i32 = 1;
    let mut block_finder_full: aom_flat_block_finder_t = aom_flat_block_finder_t {
        AtA_inv: 0 as *mut f64,
        A: 0 as *mut f64,
        num_params: 0,
        block_size: 0,
        normalization: 0.,
        use_highbd: 0,
    };
    let mut block_finder_chroma: aom_flat_block_finder_t = aom_flat_block_finder_t {
        AtA_inv: 0 as *mut f64,
        A: 0 as *mut f64,
        num_params: 0,
        block_size: 0,
        normalization: 0.,
        use_highbd: 0,
    };
    let kBlockNormalization: f32 = ((1 << bit_depth) - 1) as f32;
    if *chroma_sub.offset(0) != *chroma_sub.offset(1) {
        fprintf(
            crate::platform::ferrisma_stderr(),
            b"aom_wiener_denoise_2d doesn't handle different chroma subsampling\n\0" as *const u8
                as *const core::ffi::c_char,
        );
        return 0;
    }
    init_success &= aom_flat_block_finder_init(
        &raw mut block_finder_full,
        block_size,
        bit_depth,
        use_highbd,
    );
    result = aom_malloc(
        (((num_blocks_h + 2) * block_size * result_stride) as usize)
            .wrapping_mul(::core::mem::size_of::<f32>() as usize),
    ) as *mut f32;
    plane = aom_malloc(
        ((block_size * block_size) as usize).wrapping_mul(::core::mem::size_of::<f32>() as usize),
    ) as *mut f32;
    block = aom_memalign(
        32 as usize,
        ((2 * block_size * block_size) as usize)
            .wrapping_mul(::core::mem::size_of::<f32>() as usize),
    ) as *mut f32;
    block_d = aom_malloc(
        ((block_size * block_size) as usize).wrapping_mul(::core::mem::size_of::<f64>() as usize),
    ) as *mut f64;
    plane_d = aom_malloc(
        ((block_size * block_size) as usize).wrapping_mul(::core::mem::size_of::<f64>() as usize),
    ) as *mut f64;
    window_full = get_half_cos_window(block_size);
    tx_full = aom_noise_tx_malloc(block_size);
    if *chroma_sub.offset(0) != 0 {
        init_success &= aom_flat_block_finder_init(
            &raw mut block_finder_chroma,
            block_size >> *chroma_sub.offset(0),
            bit_depth,
            use_highbd,
        );
        window_chroma = get_half_cos_window(block_size >> *chroma_sub.offset(0));
        tx_chroma = aom_noise_tx_malloc(block_size >> *chroma_sub.offset(0));
    } else {
        window_chroma = window_full;
        tx_chroma = tx_full;
    }
    init_success &= (!tx_full.is_null()
        && !tx_chroma.is_null()
        && !plane.is_null()
        && !plane_d.is_null()
        && !block.is_null()
        && !block_d.is_null()
        && !window_full.is_null()
        && !window_chroma.is_null()
        && !result.is_null()) as i32;
    let mut c: i32 = if init_success != 0 { 0 } else { 3 };
    while c < 3 {
        let window_function: *mut f32 = if c == 0 { window_full } else { window_chroma };
        let mut block_finder: *mut aom_flat_block_finder_t = &raw mut block_finder_full;
        let chroma_sub_h: i32 = if c > 0 { *chroma_sub.offset(1) } else { 0 };
        let chroma_sub_w: i32 = if c > 0 { *chroma_sub.offset(0) } else { 0 };
        let tx: *mut aom_noise_tx_t = if c > 0 && *chroma_sub.offset(0) > 0 {
            tx_chroma
        } else {
            tx_full
        };
        if !((*data.offset(c as isize)).is_null() || (*denoised.offset(c as isize)).is_null()) {
            if c > 0 && *chroma_sub.offset(0) != 0 {
                block_finder = &raw mut block_finder_chroma;
            }
            memset(
                result as *mut core::ffi::c_void,
                0,
                (::core::mem::size_of::<f32>() as usize)
                    .wrapping_mul(result_stride as usize)
                    .wrapping_mul(result_height as usize),
            );
            let mut offsy: i32 = 0;
            while offsy < block_size >> chroma_sub_h {
                let mut offsx: i32 = 0;
                while offsx < block_size >> chroma_sub_w {
                    let mut by: i32 = -1;
                    while by < num_blocks_h {
                        let mut bx: i32 = -1;
                        while bx < num_blocks_w {
                            let pixels_per_block: i32 =
                                (block_size >> chroma_sub_w) * (block_size >> chroma_sub_h);
                            aom_flat_block_finder_extract_block(
                                block_finder,
                                *data.offset(c as isize),
                                w >> chroma_sub_w,
                                h >> chroma_sub_h,
                                *stride.offset(c as isize),
                                bx * (block_size >> chroma_sub_w) + offsx,
                                by * (block_size >> chroma_sub_h) + offsy,
                                plane_d,
                                block_d,
                            );
                            let mut j: i32 = 0;
                            while j < pixels_per_block {
                                *block.offset(j as isize) = *block_d.offset(j as isize) as f32;
                                *plane.offset(j as isize) = *plane_d.offset(j as isize) as f32;
                                j += 1;
                            }
                            pointwise_multiply(window_function, block, pixels_per_block);
                            aom_noise_tx_forward(tx, block);
                            aom_noise_tx_filter(tx, *noise_psd.offset(c as isize));
                            aom_noise_tx_inverse(tx, block);
                            pointwise_multiply(window_function, plane, pixels_per_block);
                            let mut y: i32 = 0;
                            while y < block_size >> chroma_sub_h {
                                let y_result: i32 =
                                    y + (by + 1) * (block_size >> chroma_sub_h) + offsy;
                                let mut x: i32 = 0;
                                while x < block_size >> chroma_sub_w {
                                    let x_result: i32 =
                                        x + (bx + 1) * (block_size >> chroma_sub_w) + offsx;
                                    *result
                                        .offset((y_result * result_stride + x_result) as isize) +=
                                        (*block.offset(
                                            (y * (block_size >> chroma_sub_w) + x) as isize,
                                        ) + *plane.offset(
                                            (y * (block_size >> chroma_sub_w) + x) as isize,
                                        )) * *window_function.offset(
                                            (y * (block_size >> chroma_sub_w) + x) as isize,
                                        );
                                    x += 1;
                                }
                                y += 1;
                            }
                            bx += 1;
                        }
                        by += 1;
                    }
                    offsx += (block_size >> chroma_sub_w) / 2;
                }
                offsy += (block_size >> chroma_sub_h) / 2;
            }
            if use_highbd != 0 {
                dither_and_quantize_highbd(
                    result,
                    result_stride,
                    *denoised.offset(c as isize) as *mut u16,
                    w,
                    h,
                    *stride.offset(c as isize),
                    chroma_sub_w,
                    chroma_sub_h,
                    block_size,
                    kBlockNormalization,
                );
            } else {
                dither_and_quantize_lowbd(
                    result,
                    result_stride,
                    *denoised.offset(c as isize),
                    w,
                    h,
                    *stride.offset(c as isize),
                    chroma_sub_w,
                    chroma_sub_h,
                    block_size,
                    kBlockNormalization,
                );
            }
        }
        c += 1;
    }
    aom_free(result as *mut core::ffi::c_void);
    aom_free(plane as *mut core::ffi::c_void);
    aom_free(block as *mut core::ffi::c_void);
    aom_free(plane_d as *mut core::ffi::c_void);
    aom_free(block_d as *mut core::ffi::c_void);
    aom_free(window_full as *mut core::ffi::c_void);
    aom_noise_tx_free(tx_full);
    aom_flat_block_finder_free(&raw mut block_finder_full);
    if *chroma_sub.offset(0) != 0 {
        aom_flat_block_finder_free(&raw mut block_finder_chroma);
        aom_free(window_chroma as *mut core::ffi::c_void);
        aom_noise_tx_free(tx_chroma);
    }
    return init_success;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_denoise_and_model_alloc"
)]
pub unsafe extern "C-unwind" fn aom_denoise_and_model_alloc(
    bit_depth: i32,
    block_size: i32,
    noise_level: f32,
) -> *mut aom_denoise_and_model_t {
    let ctx: *mut aom_denoise_and_model_t =
        aom_malloc(::core::mem::size_of::<aom_denoise_and_model_t>() as usize)
            as *mut aom_denoise_and_model_t;
    if ctx.is_null() {
        fprintf(
            crate::platform::ferrisma_stderr(),
            b"Unable to allocate denoise_and_model struct\n\0" as *const u8
                as *const core::ffi::c_char,
        );
        return 0 as *mut aom_denoise_and_model_t;
    }
    memset(
        ctx as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<aom_denoise_and_model_t>() as usize,
    );
    (*ctx).block_size = block_size;
    (*ctx).noise_level = noise_level;
    (*ctx).bit_depth = bit_depth;
    (*ctx).noise_psd[0] = aom_malloc(
        (::core::mem::size_of::<f32>() as usize)
            .wrapping_mul(block_size as usize)
            .wrapping_mul(block_size as usize),
    ) as *mut f32;
    (*ctx).noise_psd[1] = aom_malloc(
        (::core::mem::size_of::<f32>() as usize)
            .wrapping_mul(block_size as usize)
            .wrapping_mul(block_size as usize),
    ) as *mut f32;
    (*ctx).noise_psd[2] = aom_malloc(
        (::core::mem::size_of::<f32>() as usize)
            .wrapping_mul(block_size as usize)
            .wrapping_mul(block_size as usize),
    ) as *mut f32;
    if ((*ctx).noise_psd[0]).is_null()
        || ((*ctx).noise_psd[1]).is_null()
        || ((*ctx).noise_psd[2]).is_null()
    {
        fprintf(
            crate::platform::ferrisma_stderr(),
            b"Unable to allocate noise PSD buffers\n\0" as *const u8 as *const core::ffi::c_char,
        );
        aom_denoise_and_model_free(ctx);
        return 0 as *mut aom_denoise_and_model_t;
    }
    return ctx;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_denoise_and_model_free"
)]
pub unsafe extern "C-unwind" fn aom_denoise_and_model_free(ctx: *mut aom_denoise_and_model_t) {
    aom_free((*ctx).flat_blocks as *mut core::ffi::c_void);
    let mut i: i32 = 0;
    while i < 3 {
        aom_free((*ctx).denoised[i as usize] as *mut core::ffi::c_void);
        aom_free((*ctx).noise_psd[i as usize] as *mut core::ffi::c_void);
        i += 1;
    }
    aom_noise_model_free(&raw mut (*ctx).noise_model);
    aom_flat_block_finder_free(&raw mut (*ctx).flat_block_finder);
    aom_free(ctx as *mut core::ffi::c_void);
}
unsafe extern "C-unwind" fn denoise_and_model_realloc_if_necessary(
    ctx: *mut aom_denoise_and_model_t,
    sd: *const YV12_BUFFER_CONFIG,
) -> i32 {
    if (*ctx).width == (*sd).c2rust_unnamed.c2rust_unnamed.y_width
        && (*ctx).height == (*sd).c2rust_unnamed_0.c2rust_unnamed.y_height
        && (*ctx).y_stride == (*sd).c2rust_unnamed_3.c2rust_unnamed.y_stride
        && (*ctx).uv_stride == (*sd).c2rust_unnamed_3.c2rust_unnamed.uv_stride
    {
        return 1;
    }
    let use_highbd: i32 = ((*sd).flags & YV12_FLAG_HIGHBITDEPTH != 0) as i32;
    let block_size: i32 = (*ctx).block_size;
    (*ctx).width = (*sd).c2rust_unnamed.c2rust_unnamed.y_width;
    (*ctx).height = (*sd).c2rust_unnamed_0.c2rust_unnamed.y_height;
    (*ctx).y_stride = (*sd).c2rust_unnamed_3.c2rust_unnamed.y_stride;
    (*ctx).uv_stride = (*sd).c2rust_unnamed_3.c2rust_unnamed.uv_stride;
    let mut i: i32 = 0;
    while i < 3 {
        aom_free((*ctx).denoised[i as usize] as *mut core::ffi::c_void);
        (*ctx).denoised[i as usize] = 0 as *mut u8;
        i += 1;
    }
    aom_free((*ctx).flat_blocks as *mut core::ffi::c_void);
    (*ctx).flat_blocks = 0 as *mut u8;
    (*ctx).denoised[0] = aom_malloc(
        ((*sd).c2rust_unnamed_3.c2rust_unnamed.y_stride
            * (*sd).c2rust_unnamed_0.c2rust_unnamed.y_height
            << use_highbd) as usize,
    ) as *mut u8;
    (*ctx).denoised[1] = aom_malloc(
        ((*sd).c2rust_unnamed_3.c2rust_unnamed.uv_stride
            * (*sd).c2rust_unnamed_0.c2rust_unnamed.uv_height
            << use_highbd) as usize,
    ) as *mut u8;
    (*ctx).denoised[2] = aom_malloc(
        ((*sd).c2rust_unnamed_3.c2rust_unnamed.uv_stride
            * (*sd).c2rust_unnamed_0.c2rust_unnamed.uv_height
            << use_highbd) as usize,
    ) as *mut u8;
    if ((*ctx).denoised[0]).is_null()
        || ((*ctx).denoised[1]).is_null()
        || ((*ctx).denoised[2]).is_null()
    {
        fprintf(
            crate::platform::ferrisma_stderr(),
            b"Unable to allocate denoise buffers\n\0" as *const u8 as *const core::ffi::c_char,
        );
        return 0;
    }
    (*ctx).num_blocks_w =
        ((*sd).c2rust_unnamed.c2rust_unnamed.y_width + (*ctx).block_size - 1) / (*ctx).block_size;
    (*ctx).num_blocks_h = ((*sd).c2rust_unnamed_0.c2rust_unnamed.y_height + (*ctx).block_size - 1)
        / (*ctx).block_size;
    (*ctx).flat_blocks =
        aom_malloc(((*ctx).num_blocks_w * (*ctx).num_blocks_h) as usize) as *mut u8;
    if ((*ctx).flat_blocks).is_null() {
        fprintf(
            crate::platform::ferrisma_stderr(),
            b"Unable to allocate flat_blocks buffer\n\0" as *const u8 as *const core::ffi::c_char,
        );
        return 0;
    }
    aom_flat_block_finder_free(&raw mut (*ctx).flat_block_finder);
    if aom_flat_block_finder_init(
        &raw mut (*ctx).flat_block_finder,
        (*ctx).block_size,
        (*ctx).bit_depth,
        use_highbd,
    ) == 0
    {
        fprintf(
            crate::platform::ferrisma_stderr(),
            b"Unable to init flat block finder\n\0" as *const u8 as *const core::ffi::c_char,
        );
        return 0;
    }
    let params: aom_noise_model_params_t = {
        let init = aom_noise_model_params_t {
            shape: AOM_NOISE_SHAPE_SQUARE as i32 as aom_noise_shape,
            lag: 3,
            bit_depth: (*ctx).bit_depth,
            use_highbd: use_highbd,
        };
        init
    };
    aom_noise_model_free(&raw mut (*ctx).noise_model);
    if aom_noise_model_init(&raw mut (*ctx).noise_model, params) == 0 {
        fprintf(
            crate::platform::ferrisma_stderr(),
            b"Unable to init noise model\n\0" as *const u8 as *const core::ffi::c_char,
        );
        return 0;
    }
    let y_noise_level: f32 =
        aom_noise_psd_get_default_value((*ctx).block_size, (*ctx).noise_level) as f32;
    let uv_noise_level: f32 = aom_noise_psd_get_default_value(
        (*ctx).block_size >> (*sd).subsampling_x,
        (*ctx).noise_level,
    ) as f32;
    let mut i_0: i32 = 0;
    while i_0 < block_size * block_size {
        *((*ctx).noise_psd[0]).offset(i_0 as isize) = y_noise_level;
        let fresh2 = &raw mut *((*ctx).noise_psd[2]).offset(i_0 as isize);
        *fresh2 = uv_noise_level;
        *((*ctx).noise_psd[1]).offset(i_0 as isize) = *fresh2;
        i_0 += 1;
    }
    return 1;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_denoise_and_model_run"
)]
pub unsafe extern "C-unwind" fn aom_denoise_and_model_run(
    ctx: *mut aom_denoise_and_model_t,
    sd: *const YV12_BUFFER_CONFIG,
    film_grain: *mut aom_film_grain_t,
    apply_denoise: i32,
) -> i32 {
    let block_size: i32 = (*ctx).block_size;
    let use_highbd: i32 = ((*sd).flags & YV12_FLAG_HIGHBITDEPTH != 0) as i32;
    let raw_data: [*mut u8; 3] = [
        if use_highbd != 0 {
            (((*sd).c2rust_unnamed_4.c2rust_unnamed.y_buffer as usize) << 1) as *mut u16 as *mut u8
        } else {
            (*sd).c2rust_unnamed_4.c2rust_unnamed.y_buffer
        },
        if use_highbd != 0 {
            (((*sd).c2rust_unnamed_4.c2rust_unnamed.u_buffer as usize) << 1) as *mut u16 as *mut u8
        } else {
            (*sd).c2rust_unnamed_4.c2rust_unnamed.u_buffer
        },
        if use_highbd != 0 {
            (((*sd).c2rust_unnamed_4.c2rust_unnamed.v_buffer as usize) << 1) as *mut u16 as *mut u8
        } else {
            (*sd).c2rust_unnamed_4.c2rust_unnamed.v_buffer
        },
    ];
    let data: [*const u8; 3] = [
        raw_data[0] as *const u8,
        raw_data[1] as *const u8,
        raw_data[2] as *const u8,
    ];
    let mut strides: [i32; 3] = [
        (*sd).c2rust_unnamed_3.c2rust_unnamed.y_stride,
        (*sd).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
        (*sd).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
    ];
    let mut chroma_sub_log2: [i32; 2] = [(*sd).subsampling_x, (*sd).subsampling_y];
    if denoise_and_model_realloc_if_necessary(ctx, sd) == 0 {
        fprintf(
            crate::platform::ferrisma_stderr(),
            b"Unable to realloc buffers\n\0" as *const u8 as *const core::ffi::c_char,
        );
        return 0;
    }
    aom_flat_block_finder_run(
        &raw mut (*ctx).flat_block_finder,
        data[0],
        (*sd).c2rust_unnamed.c2rust_unnamed.y_width,
        (*sd).c2rust_unnamed_0.c2rust_unnamed.y_height,
        strides[0],
        (*ctx).flat_blocks,
    );
    if aom_wiener_denoise_2d(
        data.as_ptr(),
        ((*ctx).denoised).as_mut_ptr(),
        (*sd).c2rust_unnamed.c2rust_unnamed.y_width,
        (*sd).c2rust_unnamed_0.c2rust_unnamed.y_height,
        strides.as_mut_ptr(),
        chroma_sub_log2.as_mut_ptr(),
        ((*ctx).noise_psd).as_mut_ptr(),
        block_size,
        (*ctx).bit_depth,
        use_highbd,
    ) == 0
    {
        fprintf(
            crate::platform::ferrisma_stderr(),
            b"Unable to denoise image\n\0" as *const u8 as *const core::ffi::c_char,
        );
        return 0;
    }
    let status: aom_noise_status_t = aom_noise_model_update(
        &raw mut (*ctx).noise_model,
        data.as_ptr(),
        ((*ctx).denoised).as_mut_ptr() as *const *const u8,
        (*sd).c2rust_unnamed.c2rust_unnamed.y_width,
        (*sd).c2rust_unnamed_0.c2rust_unnamed.y_height,
        strides.as_mut_ptr(),
        chroma_sub_log2.as_mut_ptr(),
        (*ctx).flat_blocks,
        block_size,
    ) as aom_noise_status_t;
    let mut have_noise_estimate: i32 = 0;
    if status as i32 == AOM_NOISE_STATUS_OK as i32 {
        have_noise_estimate = 1;
    } else if status as i32 == AOM_NOISE_STATUS_DIFFERENT_NOISE_TYPE as i32 {
        aom_noise_model_save_latest(&raw mut (*ctx).noise_model);
        have_noise_estimate = 1;
    } else {
        have_noise_estimate = ((*ctx).noise_model.combined_state[0]
            .strength_solver
            .num_equations
            > 0) as i32;
    }
    (*film_grain).apply_grain = 0;
    if have_noise_estimate != 0 {
        if aom_noise_model_get_grain_parameters(&raw mut (*ctx).noise_model, film_grain) == 0 {
            fprintf(
                crate::platform::ferrisma_stderr(),
                b"Unable to get grain parameters.\n\0" as *const u8 as *const core::ffi::c_char,
            );
            return 0;
        }
        if (*film_grain).random_seed == 0 {
            (*film_grain).random_seed = 7391 as u16;
        }
        if apply_denoise != 0 {
            memcpy(
                raw_data[0] as *mut core::ffi::c_void,
                (*ctx).denoised[0] as *const core::ffi::c_void,
                (strides[0] * (*sd).c2rust_unnamed_0.c2rust_unnamed.y_height << use_highbd)
                    as usize,
            );
            if (*sd).monochrome == 0 {
                memcpy(
                    raw_data[1] as *mut core::ffi::c_void,
                    (*ctx).denoised[1] as *const core::ffi::c_void,
                    (strides[1] * (*sd).c2rust_unnamed_0.c2rust_unnamed.uv_height << use_highbd)
                        as usize,
                );
                memcpy(
                    raw_data[2] as *mut core::ffi::c_void,
                    (*ctx).denoised[2] as *const core::ffi::c_void,
                    (strides[2] * (*sd).c2rust_unnamed_0.c2rust_unnamed.uv_height << use_highbd)
                        as usize,
                );
            }
        }
    }
    return 1;
}

use crate::platform::fabsf;
