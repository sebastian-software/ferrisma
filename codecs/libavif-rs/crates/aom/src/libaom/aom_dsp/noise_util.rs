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

// Ported from upstream/aom/aom_dsp/noise_util.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom_dsp::fft::{
    aom_fft16x16_float_c, aom_fft2x2_float_c, aom_fft32x32_float_c, aom_fft4x4_float_c,
    aom_fft8x8_float_c, aom_ifft16x16_float_c, aom_ifft2x2_float_c, aom_ifft32x32_float_c,
    aom_ifft4x4_float_c, aom_ifft8x8_float_c,
};
use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_malloc, aom_memalign};
use crate::platform::libm::{fabs, sqrt};
use crate::types::*;
use libc::{fprintf, memset};

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_noise_psd_get_default_value"
)]
pub extern "C-unwind" fn aom_noise_psd_get_default_value(block_size: i32, factor: f32) -> f32 {
    return factor * factor / 10000 as f32 * block_size as f32 * block_size as f32 / 8 as f32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_noise_tx_malloc")]
pub unsafe extern "C-unwind" fn aom_noise_tx_malloc(block_size: i32) -> *mut aom_noise_tx_t {
    let noise_tx: *mut aom_noise_tx_t =
        aom_malloc(::core::mem::size_of::<aom_noise_tx_t>() as usize) as *mut aom_noise_tx_t;
    if noise_tx.is_null() {
        return 0 as *mut aom_noise_tx_t;
    }
    memset(
        noise_tx as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<aom_noise_tx_t>() as usize,
    );
    match block_size {
        2 => {
            (*noise_tx).fft = Some(aom_fft2x2_float_c);
            (*noise_tx).ifft = Some(aom_ifft2x2_float_c);
        }
        4 => {
            (*noise_tx).fft = Some(aom_fft4x4_float_c);
            (*noise_tx).ifft = Some(aom_ifft4x4_float_c);
        }
        8 => {
            (*noise_tx).fft = Some(aom_fft8x8_float_c);
            (*noise_tx).ifft = Some(aom_ifft8x8_float_c);
        }
        16 => {
            (*noise_tx).fft = Some(aom_fft16x16_float_c);
            (*noise_tx).ifft = Some(aom_ifft16x16_float_c);
        }
        32 => {
            (*noise_tx).fft = Some(aom_fft32x32_float_c);
            (*noise_tx).ifft = Some(aom_ifft32x32_float_c);
        }
        _ => {
            aom_free(noise_tx as *mut core::ffi::c_void);
            fprintf(
                crate::platform::ferrisma_stderr(),
                b"Unsupported block size %d\n\0" as *const u8 as *const core::ffi::c_char,
                block_size,
            );
            return 0 as *mut aom_noise_tx_t;
        }
    }
    (*noise_tx).block_size = block_size;
    (*noise_tx).tx_block = aom_memalign(
        32 as usize,
        (2 as usize)
            .wrapping_mul(::core::mem::size_of::<f32>() as usize)
            .wrapping_mul(block_size as usize)
            .wrapping_mul(block_size as usize),
    ) as *mut f32;
    (*noise_tx).temp = aom_memalign(
        32 as usize,
        (2 as usize)
            .wrapping_mul(::core::mem::size_of::<f32>() as usize)
            .wrapping_mul(block_size as usize)
            .wrapping_mul(block_size as usize),
    ) as *mut f32;
    if ((*noise_tx).tx_block).is_null() || ((*noise_tx).temp).is_null() {
        aom_noise_tx_free(noise_tx);
        return 0 as *mut aom_noise_tx_t;
    }
    memset(
        (*noise_tx).tx_block as *mut core::ffi::c_void,
        0,
        (2 as usize)
            .wrapping_mul(::core::mem::size_of::<f32>() as usize)
            .wrapping_mul(block_size as usize)
            .wrapping_mul(block_size as usize),
    );
    memset(
        (*noise_tx).temp as *mut core::ffi::c_void,
        0,
        (2 as usize)
            .wrapping_mul(::core::mem::size_of::<f32>() as usize)
            .wrapping_mul(block_size as usize)
            .wrapping_mul(block_size as usize),
    );
    return noise_tx;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_noise_tx_forward")]
pub unsafe extern "C-unwind" fn aom_noise_tx_forward(
    noise_tx: *mut aom_noise_tx_t,
    data: *const f32,
) {
    ((*noise_tx).fft).expect("non-null function pointer")(
        data,
        (*noise_tx).temp,
        (*noise_tx).tx_block,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_noise_tx_filter")]
pub unsafe extern "C-unwind" fn aom_noise_tx_filter(
    noise_tx: *mut aom_noise_tx_t,
    psd: *const f32,
) {
    let block_size: i32 = (*noise_tx).block_size;
    let kBeta: f32 = 1.1f32;
    let kEps: f32 = 1e-6f32;
    let mut y: i32 = 0;
    while y < block_size {
        let mut x: i32 = 0;
        while x < block_size {
            let i: i32 = y * block_size + x;
            let c: *mut f32 = ((*noise_tx).tx_block).offset((2 * i) as isize);
            let c0: f32 = if fabs(*c.offset(0) as f64) as f32 > 1e-8f32 {
                fabs(*c.offset(0) as f64) as f32
            } else {
                1e-8f32
            };
            let c1: f32 = if fabs(*c.offset(1) as f64) as f32 > 1e-8f32 {
                fabs(*c.offset(1) as f64) as f32
            } else {
                1e-8f32
            };
            let p: f32 = c0 * c0 + c1 * c1;
            if p > kBeta * *psd.offset(i as isize) && p as f64 > 1e-6f64 {
                *((*noise_tx).tx_block).offset((2 * i + 0) as isize) *=
                    (p - *psd.offset(i as isize)) / (if p > kEps { p } else { kEps });
                *((*noise_tx).tx_block).offset((2 * i + 1) as isize) *=
                    (p - *psd.offset(i as isize)) / (if p > kEps { p } else { kEps });
            } else {
                *((*noise_tx).tx_block).offset((2 * i + 0) as isize) *= (kBeta - 1.0f32) / kBeta;
                *((*noise_tx).tx_block).offset((2 * i + 1) as isize) *= (kBeta - 1.0f32) / kBeta;
            }
            x += 1;
        }
        y += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_noise_tx_inverse")]
pub unsafe extern "C-unwind" fn aom_noise_tx_inverse(
    noise_tx: *mut aom_noise_tx_t,
    data: *mut f32,
) {
    let n: i32 = (*noise_tx).block_size * (*noise_tx).block_size;
    ((*noise_tx).ifft).expect("non-null function pointer")(
        (*noise_tx).tx_block,
        (*noise_tx).temp,
        data,
    );
    let mut i: i32 = 0;
    while i < n {
        *data.offset(i as isize) /= n as f32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_noise_tx_add_energy"
)]
pub unsafe extern "C-unwind" fn aom_noise_tx_add_energy(
    noise_tx: *const aom_noise_tx_t,
    psd: *mut f32,
) {
    let block_size: i32 = (*noise_tx).block_size;
    let mut yb: i32 = 0;
    while yb < block_size {
        let mut xb: i32 = 0;
        while xb <= block_size / 2 {
            let c: *mut f32 = ((*noise_tx).tx_block).offset((2 * (yb * block_size + xb)) as isize);
            *psd.offset((yb * block_size + xb) as isize) +=
                *c.offset(0) * *c.offset(0) + *c.offset(1) * *c.offset(1);
            xb += 1;
        }
        yb += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_noise_tx_free")]
pub unsafe extern "C-unwind" fn aom_noise_tx_free(noise_tx: *mut aom_noise_tx_t) {
    if noise_tx.is_null() {
        return;
    }
    aom_free((*noise_tx).tx_block as *mut core::ffi::c_void);
    aom_free((*noise_tx).temp as *mut core::ffi::c_void);
    aom_free(noise_tx as *mut core::ffi::c_void);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_normalized_cross_correlation"
)]
pub unsafe extern "C-unwind" fn aom_normalized_cross_correlation(
    a: *const f64,
    b: *const f64,
    n: i32,
) -> f64 {
    let mut c: f64 = 0 as f64;
    let mut a_len: f64 = 0 as f64;
    let mut b_len: f64 = 0 as f64;
    let mut i: i32 = 0;
    while i < n {
        a_len += *a.offset(i as isize) * *a.offset(i as isize);
        b_len += *b.offset(i as isize) * *b.offset(i as isize);
        c += *a.offset(i as isize) * *b.offset(i as isize);
        i += 1;
    }
    return c / (sqrt(a_len) * sqrt(b_len));
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_noise_data_validate"
)]
pub unsafe extern "C-unwind" fn aom_noise_data_validate(data: *const f64, w: i32, h: i32) -> i32 {
    let kVarianceThreshold: f64 = 2 as f64;
    let kMeanThreshold: f64 = 2 as f64;
    let mut x: i32 = 0;
    let mut y: i32 = 0;
    let mut ret_value: i32 = 1;
    let mut var: f64 = 0 as f64;
    let mut mean: f64 = 0 as f64;
    let mut mean_x: *mut f64 = 0 as *mut f64;
    let mut mean_y: *mut f64 = 0 as *mut f64;
    let mut var_x: *mut f64 = 0 as *mut f64;
    let mut var_y: *mut f64 = 0 as *mut f64;
    mean_x = aom_calloc(w as usize, ::core::mem::size_of::<f64>() as usize) as *mut f64;
    var_x = aom_calloc(w as usize, ::core::mem::size_of::<f64>() as usize) as *mut f64;
    mean_y = aom_calloc(h as usize, ::core::mem::size_of::<f64>() as usize) as *mut f64;
    var_y = aom_calloc(h as usize, ::core::mem::size_of::<f64>() as usize) as *mut f64;
    if !(!mean_x.is_null() && !var_x.is_null() && !mean_y.is_null() && !var_y.is_null()) {
        aom_free(mean_x as *mut core::ffi::c_void);
        aom_free(mean_y as *mut core::ffi::c_void);
        aom_free(var_x as *mut core::ffi::c_void);
        aom_free(var_y as *mut core::ffi::c_void);
        return 0;
    }
    y = 0;
    while y < h {
        x = 0;
        while x < w {
            let d: f64 = *data.offset((y * w + x) as isize);
            *var_x.offset(x as isize) += d * d;
            *var_y.offset(y as isize) += d * d;
            *mean_x.offset(x as isize) += d;
            *mean_y.offset(y as isize) += d;
            var += d * d;
            mean += d;
            x += 1;
        }
        y += 1;
    }
    mean /= (w * h) as f64;
    var = var / (w * h) as f64 - mean * mean;
    y = 0;
    while y < h {
        *mean_y.offset(y as isize) /= h as f64;
        *var_y.offset(y as isize) = *var_y.offset(y as isize) / h as f64
            - *mean_y.offset(y as isize) * *mean_y.offset(y as isize);
        if fabs(*var_y.offset(y as isize) - var) >= kVarianceThreshold {
            fprintf(
                crate::platform::ferrisma_stderr(),
                b"Variance distance too large %f %f\n\0" as *const u8 as *const core::ffi::c_char,
                *var_y.offset(y as isize),
                var,
            );
            ret_value = 0;
            break;
        } else if fabs(*mean_y.offset(y as isize) - mean) >= kMeanThreshold {
            fprintf(
                crate::platform::ferrisma_stderr(),
                b"Mean distance too large %f %f\n\0" as *const u8 as *const core::ffi::c_char,
                *mean_y.offset(y as isize),
                mean,
            );
            ret_value = 0;
            break;
        } else {
            y += 1;
        }
    }
    x = 0;
    while x < w {
        *mean_x.offset(x as isize) /= w as f64;
        *var_x.offset(x as isize) = *var_x.offset(x as isize) / w as f64
            - *mean_x.offset(x as isize) * *mean_x.offset(x as isize);
        if fabs(*var_x.offset(x as isize) - var) >= kVarianceThreshold {
            fprintf(
                crate::platform::ferrisma_stderr(),
                b"Variance distance too large %f %f\n\0" as *const u8 as *const core::ffi::c_char,
                *var_x.offset(x as isize),
                var,
            );
            ret_value = 0;
            break;
        } else if fabs(*mean_x.offset(x as isize) - mean) >= kMeanThreshold {
            fprintf(
                crate::platform::ferrisma_stderr(),
                b"Mean distance too large %f %f\n\0" as *const u8 as *const core::ffi::c_char,
                *mean_x.offset(x as isize),
                mean,
            );
            ret_value = 0;
            break;
        } else {
            x += 1;
        }
    }
    aom_free(mean_x as *mut core::ffi::c_void);
    aom_free(mean_y as *mut core::ffi::c_void);
    aom_free(var_x as *mut core::ffi::c_void);
    aom_free(var_y as *mut core::ffi::c_void);
    return ret_value;
}
