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
use crate::aom_mem::aom_mem::{aom_free, aom_malloc, aom_memalign};
use crate::types::*;

#[forbid(unsafe_code)]
mod core {
    #[inline]
    pub(super) fn noise_psd_get_default_value(block_size: i32, factor: f32) -> f32 {
        factor * factor / 10000.0f32 * block_size as f32 * block_size as f32 / 8.0f32
    }

    pub(super) fn noise_tx_filter(tx_block: &mut [f32], psd: &[f32], block_size: usize) {
        const K_BETA: f32 = 1.1f32;
        const K_EPS: f32 = 1e-6f32;
        for y in 0..block_size {
            for x in 0..block_size {
                let i = y * block_size + x;
                let a0 = (tx_block[2 * i] as f64).abs() as f32;
                let c0 = if a0 > 1e-8f32 { a0 } else { 1e-8f32 };
                let a1 = (tx_block[2 * i + 1] as f64).abs() as f32;
                let c1 = if a1 > 1e-8f32 { a1 } else { 1e-8f32 };
                let p = c0 * c0 + c1 * c1;
                if p > K_BETA * psd[i] && (p as f64) > 1e-6f64 {
                    let denom = if p > K_EPS { p } else { K_EPS };
                    tx_block[2 * i] *= (p - psd[i]) / denom;
                    tx_block[2 * i + 1] *= (p - psd[i]) / denom;
                } else {
                    tx_block[2 * i] *= (K_BETA - 1.0f32) / K_BETA;
                    tx_block[2 * i + 1] *= (K_BETA - 1.0f32) / K_BETA;
                }
            }
        }
    }

    #[inline]
    pub(super) fn scale_inverse(data: &mut [f32], n: usize) {
        let nf = n as f32;
        for v in &mut data[..n] {
            *v /= nf;
        }
    }

    pub(super) fn noise_tx_add_energy(tx_block: &[f32], psd: &mut [f32], block_size: usize) {
        let half = block_size / 2;
        for yb in 0..block_size {
            for xb in 0..half + 1 {
                let idx = yb * block_size + xb;
                let c0 = tx_block[2 * idx];
                let c1 = tx_block[2 * idx + 1];
                psd[idx] += c0 * c0 + c1 * c1;
            }
        }
    }

    pub(super) fn normalized_cross_correlation(a: &[f64], b: &[f64]) -> f64 {
        let mut c = 0.0f64;
        let mut a_len = 0.0f64;
        let mut b_len = 0.0f64;
        for (&av, &bv) in a.iter().zip(b.iter()) {
            a_len += av * av;
            b_len += bv * bv;
            c += av * bv;
        }
        c / (a_len.sqrt() * b_len.sqrt())
    }

    pub(super) fn noise_data_validate(data: &[f64], w: usize, h: usize) -> i32 {
        const K_VARIANCE_THRESHOLD: f64 = 2.0f64;
        const K_MEAN_THRESHOLD: f64 = 2.0f64;
        if crate::platform::faults::fails() {
            return 0;
        }
        let mut mean_x = Vec::new();
        let mut var_x = Vec::new();
        let mut mean_y = Vec::new();
        let mut var_y = Vec::new();
        if mean_x.try_reserve_exact(w).is_err()
            || var_x.try_reserve_exact(w).is_err()
            || mean_y.try_reserve_exact(h).is_err()
            || var_y.try_reserve_exact(h).is_err()
        {
            return 0;
        }
        mean_x.resize(w, 0.0f64);
        var_x.resize(w, 0.0f64);
        mean_y.resize(h, 0.0f64);
        var_y.resize(h, 0.0f64);

        let mut var = 0.0f64;
        let mut mean = 0.0f64;
        for y in 0..h {
            for x in 0..w {
                let d = data[y * w + x];
                var_x[x] += d * d;
                var_y[y] += d * d;
                mean_x[x] += d;
                mean_y[y] += d;
                var += d * d;
                mean += d;
            }
        }
        let total = (w * h) as f64;
        mean /= total;
        var = var / total - mean * mean;

        let mut ret_value = 1i32;
        for y in 0..h {
            mean_y[y] /= h as f64;
            var_y[y] = var_y[y] / h as f64 - mean_y[y] * mean_y[y];
            if (var_y[y] - var).abs() >= K_VARIANCE_THRESHOLD {
                eprintln!("Variance distance too large {} {}", var_y[y], var);
                ret_value = 0;
                break;
            } else if (mean_y[y] - mean).abs() >= K_MEAN_THRESHOLD {
                eprintln!("Mean distance too large {} {}", mean_y[y], mean);
                ret_value = 0;
                break;
            }
        }
        for x in 0..w {
            mean_x[x] /= w as f64;
            var_x[x] = var_x[x] / w as f64 - mean_x[x] * mean_x[x];
            if (var_x[x] - var).abs() >= K_VARIANCE_THRESHOLD {
                eprintln!("Variance distance too large {} {}", var_x[x], var);
                ret_value = 0;
                break;
            } else if (mean_x[x] - mean).abs() >= K_MEAN_THRESHOLD {
                eprintln!("Mean distance too large {} {}", mean_x[x], mean);
                ret_value = 0;
                break;
            }
        }
        ret_value
    }
}

pub extern "C-unwind" fn aom_noise_psd_get_default_value(block_size: i32, factor: f32) -> f32 {
    core::noise_psd_get_default_value(block_size, factor)
}

// SAFETY: returned `aom_noise_tx_t` (when non-null) owns zero-initialized
// 32-byte-aligned `tx_block` and `temp` buffers and must be freed with
// `aom_noise_tx_free`.
pub unsafe extern "C-unwind" fn aom_noise_tx_malloc(block_size: i32) -> *mut aom_noise_tx_t {
    let noise_tx = aom_malloc(::core::mem::size_of::<aom_noise_tx_t>()) as *mut aom_noise_tx_t;
    if noise_tx.is_null() {
        return ::core::ptr::null_mut();
    }
    ::core::ptr::write_bytes(noise_tx, 0, 1);
    let (fft, ifft): (
        unsafe extern "C-unwind" fn(*const f32, *mut f32, *mut f32),
        unsafe extern "C-unwind" fn(*const f32, *mut f32, *mut f32),
    ) = match block_size {
        2 => (aom_fft2x2_float_c, aom_ifft2x2_float_c),
        4 => (aom_fft4x4_float_c, aom_ifft4x4_float_c),
        8 => (aom_fft8x8_float_c, aom_ifft8x8_float_c),
        16 => (aom_fft16x16_float_c, aom_ifft16x16_float_c),
        32 => (aom_fft32x32_float_c, aom_ifft32x32_float_c),
        _ => {
            aom_free(noise_tx.cast());
            eprintln!("Unsupported block size {block_size}");
            return ::core::ptr::null_mut();
        }
    };
    (*noise_tx).fft = Some(fft);
    (*noise_tx).ifft = Some(ifft);
    (*noise_tx).block_size = block_size;

    let bs = block_size as usize;
    let elems = 2usize.wrapping_mul(bs).wrapping_mul(bs);
    let bytes = elems.wrapping_mul(::core::mem::size_of::<f32>());
    (*noise_tx).tx_block = aom_memalign(32, bytes) as *mut f32;
    (*noise_tx).temp = aom_memalign(32, bytes) as *mut f32;
    if (*noise_tx).tx_block.is_null() || (*noise_tx).temp.is_null() {
        aom_noise_tx_free(noise_tx);
        return ::core::ptr::null_mut();
    }
    ::core::ptr::write_bytes((*noise_tx).tx_block, 0, elems);
    ::core::ptr::write_bytes((*noise_tx).temp, 0, elems);
    noise_tx
}

// SAFETY: caller guarantees `noise_tx` was allocated by `aom_noise_tx_malloc`
// and `data` points to `block_size * block_size` readable `f32` values.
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

// SAFETY: caller guarantees `noise_tx` was allocated by `aom_noise_tx_malloc`
// and `psd` points to `block_size * block_size` readable `f32` values disjoint
// from `(*noise_tx).tx_block`.
pub unsafe extern "C-unwind" fn aom_noise_tx_filter(
    noise_tx: *mut aom_noise_tx_t,
    psd: *const f32,
) {
    let bs = (*noise_tx).block_size as usize;
    let tx_block = ::core::slice::from_raw_parts_mut((*noise_tx).tx_block, 2 * bs * bs);
    let psd_slice = ::core::slice::from_raw_parts(psd, bs * bs);
    core::noise_tx_filter(tx_block, psd_slice, bs);
}

// SAFETY: caller guarantees `noise_tx` was allocated by `aom_noise_tx_malloc`
// and `data` points to `block_size * block_size` writable `f32` values disjoint
// from `(*noise_tx).tx_block` and `(*noise_tx).temp`.
pub unsafe extern "C-unwind" fn aom_noise_tx_inverse(
    noise_tx: *mut aom_noise_tx_t,
    data: *mut f32,
) {
    let bs = (*noise_tx).block_size as usize;
    let n = bs * bs;
    ((*noise_tx).ifft).expect("non-null function pointer")(
        (*noise_tx).tx_block,
        (*noise_tx).temp,
        data,
    );
    let data_slice = ::core::slice::from_raw_parts_mut(data, n);
    core::scale_inverse(data_slice, n);
}

// SAFETY: caller guarantees `noise_tx` was allocated by `aom_noise_tx_malloc`
// and `psd` points to `block_size * block_size` initialized writable `f32`
// values disjoint from `(*noise_tx).tx_block`.
pub unsafe extern "C-unwind" fn aom_noise_tx_add_energy(
    noise_tx: *const aom_noise_tx_t,
    psd: *mut f32,
) {
    let bs = (*noise_tx).block_size as usize;
    let tx_block = ::core::slice::from_raw_parts((*noise_tx).tx_block, 2 * bs * bs);
    let psd_slice = ::core::slice::from_raw_parts_mut(psd, bs * bs);
    core::noise_tx_add_energy(tx_block, psd_slice, bs);
}

// SAFETY: caller guarantees `noise_tx` is either null or an exclusively owned
// pointer returned by `aom_noise_tx_malloc`.
pub unsafe extern "C-unwind" fn aom_noise_tx_free(noise_tx: *mut aom_noise_tx_t) {
    if noise_tx.is_null() {
        return;
    }
    aom_free((*noise_tx).tx_block.cast());
    aom_free((*noise_tx).temp.cast());
    aom_free(noise_tx.cast());
}

// SAFETY: caller guarantees that when `n > 0`, `a` and `b` each point to `n`
// readable `f64` values.
pub unsafe extern "C-unwind" fn aom_normalized_cross_correlation(
    a: *const f64,
    b: *const f64,
    n: i32,
) -> f64 {
    let len = n.max(0) as usize;
    let a_slice = if len > 0 {
        ::core::slice::from_raw_parts(a, len)
    } else {
        &[]
    };
    let b_slice = if len > 0 {
        ::core::slice::from_raw_parts(b, len)
    } else {
        &[]
    };
    core::normalized_cross_correlation(a_slice, b_slice)
}

// SAFETY: caller guarantees `w > 0`, `h > 0`, and `data` points to `w * h`
// readable `f64` values.
pub unsafe extern "C-unwind" fn aom_noise_data_validate(data: *const f64, w: i32, h: i32) -> i32 {
    let wu = w as usize;
    let hu = h as usize;
    let slice = ::core::slice::from_raw_parts(data, wu * hu);
    core::noise_data_validate(slice, wu, hu)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_tx_forward_filter_energy_and_inverse_miri_clean() {
        // SAFETY: valid lifecycle for `aom_noise_tx_t`.
        unsafe {
            assert!(aom_noise_tx_malloc(3).is_null());
            let tx = aom_noise_tx_malloc(8);
            assert!(!tx.is_null());
            let mut block = [0.0f32; 64];
            for (i, v) in block.iter_mut().enumerate() {
                *v = ((i * 13) % 19) as f32 - 9.0;
            }
            let psd = [aom_noise_psd_get_default_value(8, 2.0); 64];
            let mut energy = [0.0f32; 64];
            aom_noise_tx_forward(tx, block.as_ptr());
            aom_noise_tx_add_energy(tx, energy.as_mut_ptr());
            assert!(energy.iter().any(|&e| e > 0.0));
            aom_noise_tx_filter(tx, psd.as_ptr());
            let mut out = [0.0f32; 64];
            aom_noise_tx_inverse(tx, out.as_mut_ptr());
            assert!(out.iter().all(|v| v.is_finite()));
            aom_noise_tx_free(tx);
            aom_noise_tx_free(::core::ptr::null_mut());
        }
    }

    #[test]
    fn normalized_cross_correlation_and_validate() {
        let a = [1.0f64, 2.0, 3.0, 4.0];
        let b = [2.0f64, 4.0, 6.0, 8.0];
        // SAFETY: valid 4-element slices.
        let corr = unsafe { aom_normalized_cross_correlation(a.as_ptr(), b.as_ptr(), 4) };
        assert!((corr - 1.0).abs() < 1e-12);

        let flat = [5.0f64; 16];
        // SAFETY: valid 4x4 buffer.
        assert_eq!(unsafe { aom_noise_data_validate(flat.as_ptr(), 4, 4) }, 1);
    }
}
