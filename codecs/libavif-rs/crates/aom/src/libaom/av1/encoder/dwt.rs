/*
 * Copyright (c) 2018, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/encoder/dwt.c.

use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::types::*;

#[forbid(unsafe_code)]
mod core {
    use crate::types::tran_low_t;

    #[inline(always)]
    fn analysis_53_row(
        length: usize,
        x: &[tran_low_t],
        lowpass: &mut [tran_low_t],
        highpass: &mut [tran_low_t],
    ) {
        let n = length >> 1;
        for i in 0..n - 1 {
            let r = x[2 * i];
            lowpass[i] = r * 2;
            highpass[i] = x[2 * i + 1] - ((r + x[2 * i + 2] + 1) >> 1);
        }
        let last = n - 1;
        let r_last = x[2 * last];
        lowpass[last] = r_last * 2;
        highpass[last] = x[2 * last + 1] - r_last;

        let mut r = highpass[0];
        for i in 0..n {
            let b = highpass[i];
            lowpass[i] += (r + b + 1) >> 1;
            r = b;
        }
    }

    #[inline(always)]
    fn analysis_53_col(
        length: usize,
        x: &[tran_low_t],
        lowpass: &mut [tran_low_t],
        highpass: &mut [tran_low_t],
    ) {
        let n = length >> 1;
        for i in 0..n - 1 {
            let r = x[2 * i];
            lowpass[i] = r;
            highpass[i] = (x[2 * i + 1] * 2 - (r + x[2 * i + 2]) + 2) >> 2;
        }
        let last = n - 1;
        let r_last = x[2 * last];
        lowpass[last] = r_last;
        highpass[last] = (x[2 * last + 1] - r_last + 1) >> 1;

        let mut r = highpass[0];
        for i in 0..n {
            let b = highpass[i];
            lowpass[i] += (r + b + 1) >> 1;
            r = b;
        }
    }

    #[inline]
    fn dyadic_analyze_53_8x8_in_place(c: &mut [tran_low_t; 64]) {
        let mut hh: usize = 8;
        let mut hw: usize = 8;
        let mut buffer = [0 as tran_low_t; 16];

        for _lv in 0..4 {
            let nh = hh;
            hh = (hh + 1) >> 1;
            let nw = hw;
            hw = (hw + 1) >> 1;
            if nh < 2 || nw < 2 {
                return;
            }
            for i in 0..nh {
                let row = &mut c[i * 8..i * 8 + nw];
                buffer[..nw].copy_from_slice(row);
                let (lowpass, highpass) = row.split_at_mut(hw);
                analysis_53_row(nw, &buffer[..nw], lowpass, highpass);
            }
            for j in 0..nw {
                for i in 0..nh {
                    buffer[i + nh] = c[i * 8 + j];
                }
                let (out, col_in) = buffer.split_at_mut(nh);
                let (lowpass, highpass) = out.split_at_mut(hh);
                analysis_53_col(nh, &col_in[..nh], lowpass, highpass);
                for i in 0..nh {
                    c[i * 8 + j] = buffer[i];
                }
            }
        }
    }

    #[inline]
    pub(super) fn fdwt8x8_u8(input: &[u8], stride: usize) -> [tran_low_t; 64] {
        let mut c = [0 as tran_low_t; 64];
        for i in 0..8 {
            let src_row = &input[i * stride..i * stride + 8];
            let dst_row = &mut c[i * 8..i * 8 + 8];
            for j in 0..8 {
                dst_row[j] = i32::from(src_row[j]) << 2;
            }
        }
        dyadic_analyze_53_8x8_in_place(&mut c);
        c
    }

    #[inline]
    pub(super) fn fdwt8x8_u16(input: &[u16], stride: usize) -> [tran_low_t; 64] {
        let mut c = [0 as tran_low_t; 64];
        for i in 0..8 {
            let src_row = &input[i * stride..i * stride + 8];
            let dst_row = &mut c[i * 8..i * 8 + 8];
            for j in 0..8 {
                dst_row[j] = i32::from(src_row[j]) << 2;
            }
        }
        dyadic_analyze_53_8x8_in_place(&mut c);
        c
    }

    #[inline]
    pub(super) fn haar_ac_sad_8x8(output: &[tran_low_t; 64]) -> i32 {
        let mut acsad = 0i32;
        for r in 0..8 {
            for c in 0..8 {
                if r >= 4 || c >= 4 {
                    acsad += output[r * 8 + c].abs();
                }
            }
        }
        acsad
    }

    #[inline]
    pub(super) fn haar_ac_sad_mxn_u8(
        input: &[u8],
        stride: usize,
        num_8x8_rows: usize,
        num_8x8_cols: usize,
    ) -> i64 {
        let mut wavelet_energy = 0i64;
        for r8 in 0..num_8x8_rows {
            let row_base = r8 * 8 * stride;
            for c8 in 0..num_8x8_cols {
                let block = fdwt8x8_u8(&input[row_base + c8 * 8..], stride);
                wavelet_energy += i64::from(haar_ac_sad_8x8(&block));
            }
        }
        wavelet_energy
    }

    #[inline]
    pub(super) fn haar_ac_sad_mxn_u16(
        input: &[u16],
        stride: usize,
        num_8x8_rows: usize,
        num_8x8_cols: usize,
    ) -> i64 {
        let mut wavelet_energy = 0i64;
        for r8 in 0..num_8x8_rows {
            let row_base = r8 * 8 * stride;
            for c8 in 0..num_8x8_cols {
                let block = fdwt8x8_u16(&input[row_base + c8 * 8..], stride);
                wavelet_energy += i64::from(haar_ac_sad_8x8(&block));
            }
        }
        wavelet_energy
    }
}

// SAFETY: caller guarantees `stride >= 0`, `output` points to 64 writable
// (possibly uninitialized) `tran_low_t` entries, and `input` points to 8
// initialized readable rows of 8 samples at `stride` (`u8` when `hbd == 0`,
// or a `CONVERT_TO_BYTEPTR`-encoded `u16` buffer when `hbd != 0`).
pub unsafe extern "C-unwind" fn av1_fdwt8x8_uint8_input_c(
    input: *const u8,
    output: *mut tran_low_t,
    stride: i32,
    hbd: i32,
) {
    let stride_u = stride as usize;
    let len = 7 * stride_u + 8;
    let coeffs = if hbd != 0 {
        let input16 = ::core::slice::from_raw_parts(CONVERT_TO_SHORTPTR(input) as *const u16, len);
        core::fdwt8x8_u16(input16, stride_u)
    } else {
        let input8 = ::core::slice::from_raw_parts(input, len);
        core::fdwt8x8_u8(input8, stride_u)
    };
    ::core::ptr::copy_nonoverlapping(coeffs.as_ptr(), output, 64);
}

// SAFETY: caller guarantees `stride >= 0`, and when `num_8x8_rows > 0` and
// `num_8x8_cols > 0`, `input` points to `8 * num_8x8_rows` initialized readable
// rows of `8 * num_8x8_cols` samples at `stride` (`u8` when `hbd == 0`, or a
// `CONVERT_TO_BYTEPTR`-encoded `u16` buffer when `hbd != 0`).
pub unsafe extern "C-unwind" fn av1_haar_ac_sad_mxn_uint8_input(
    input: *const u8,
    stride: i32,
    hbd: i32,
    num_8x8_rows: i32,
    num_8x8_cols: i32,
) -> i64 {
    if num_8x8_rows <= 0 || num_8x8_cols <= 0 {
        return 0;
    }
    let rows8 = num_8x8_rows as usize;
    let cols8 = num_8x8_cols as usize;
    let stride_u = stride as usize;
    let len = (rows8 * 8 - 1) * stride_u + cols8 * 8;
    if hbd != 0 {
        let input16 = ::core::slice::from_raw_parts(CONVERT_TO_SHORTPTR(input) as *const u16, len);
        core::haar_ac_sad_mxn_u16(input16, stride_u, rows8, cols8)
    } else {
        let input8 = ::core::slice::from_raw_parts(input, len);
        core::haar_ac_sad_mxn_u8(input8, stride_u, rows8, cols8)
    }
}

#[cfg(test)]
mod tests {
    use ::core::mem::MaybeUninit;

    use super::*;

    #[test]
    fn fdwt8x8_constant_block_has_zero_ac_sad_and_initializes_uninit_output() {
        let input = [42_u8; 8 * 16];
        let mut out = [MaybeUninit::<tran_low_t>::uninit(); 64];
        unsafe {
            av1_fdwt8x8_uint8_input_c(input.as_ptr(), out.as_mut_ptr().cast(), 16, 0);
        }
        let mut init = [0 as tran_low_t; 64];
        for (dst, src) in init.iter_mut().zip(out.iter()) {
            *dst = unsafe { src.assume_init() };
        }
        assert_eq!(core::haar_ac_sad_8x8(&init), 0);
        // Constant 42 << 2 = 168 scaled by 2 per row level (3 levels -> *8) = 1344 at DC.
        assert_eq!(init[0], 42 * 4 * 8);
    }

    #[test]
    fn haar_ac_sad_mxn_matches_8bit_and_hbd_gradient() {
        let stride = 20usize;
        let mut buf8 = vec![0_u8; 16 * stride];
        let mut buf16 = vec![0_u16; 16 * stride];
        for r in 0..16 {
            for c in 0..16 {
                let v = ((r * 13 + c * 7) & 0xff) as u8;
                buf8[r * stride + c] = v;
                buf16[r * stride + c] = u16::from(v);
            }
        }
        let e8 = unsafe { av1_haar_ac_sad_mxn_uint8_input(buf8.as_ptr(), stride as i32, 0, 2, 2) };
        let e16 = core::haar_ac_sad_mxn_u16(&buf16, stride, 2, 2);
        assert!(e8 > 0);
        assert_eq!(e8, e16);
        assert_eq!(
            unsafe { av1_haar_ac_sad_mxn_uint8_input(buf8.as_ptr(), stride as i32, 0, 0, 2) },
            0
        );
    }
}
