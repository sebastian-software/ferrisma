/*
 * Copyright (c) 2016, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/aom_dsp/ssim.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

#[forbid(unsafe_code)]
mod core {
    use crate::platform::c_assert;

    const CC1: i64 = 26634;
    const CC2: i64 = 239708;
    const CC1_10: i64 = 428658;
    const CC2_10: i64 = 3857925;
    const CC1_12: i64 = 6868593;
    const CC2_12: i64 = 61817334;

    #[inline]
    pub(super) fn ssim_parms_8x8_u8(s: &[u8], sp: usize, r: &[u8], rp: usize) -> [u32; 5] {
        let mut sum_s = 0u32;
        let mut sum_r = 0u32;
        let mut sum_sq_s = 0u32;
        let mut sum_sq_r = 0u32;
        let mut sum_sxr = 0u32;
        for i in 0..8usize {
            let s_row = &s[i * sp..i * sp + 8];
            let r_row = &r[i * rp..i * rp + 8];
            for j in 0..8usize {
                let sv = s_row[j] as u32;
                let rv = r_row[j] as u32;
                sum_s = sum_s.wrapping_add(sv);
                sum_r = sum_r.wrapping_add(rv);
                sum_sq_s = sum_sq_s.wrapping_add(sv.wrapping_mul(sv));
                sum_sq_r = sum_sq_r.wrapping_add(rv.wrapping_mul(rv));
                sum_sxr = sum_sxr.wrapping_add(sv.wrapping_mul(rv));
            }
        }
        [sum_s, sum_r, sum_sq_s, sum_sq_r, sum_sxr]
    }

    #[inline]
    pub(super) fn ssim_parms_8x8_u16(s: &[u16], sp: usize, r: &[u16], rp: usize) -> [u32; 5] {
        let mut sum_s = 0u32;
        let mut sum_r = 0u32;
        let mut sum_sq_s = 0u32;
        let mut sum_sq_r = 0u32;
        let mut sum_sxr = 0u32;
        for i in 0..8usize {
            let s_row = &s[i * sp..i * sp + 8];
            let r_row = &r[i * rp..i * rp + 8];
            for j in 0..8usize {
                let sv = s_row[j] as u32;
                let rv = r_row[j] as u32;
                sum_s = sum_s.wrapping_add(sv);
                sum_r = sum_r.wrapping_add(rv);
                sum_sq_s = sum_sq_s.wrapping_add(sv.wrapping_mul(sv));
                sum_sq_r = sum_sq_r.wrapping_add(rv.wrapping_mul(rv));
                sum_sxr = sum_sxr.wrapping_add(sv.wrapping_mul(rv));
            }
        }
        [sum_s, sum_r, sum_sq_s, sum_sq_r, sum_sxr]
    }

    pub(super) fn similarity(
        sum_s: u32,
        sum_r: u32,
        sum_sq_s: u32,
        sum_sq_r: u32,
        sum_sxr: u32,
        count: i32,
        bd: u32,
    ) -> f64 {
        let count64 = count as i64;
        let (c1, c2) = if bd == 8 {
            (
                (CC1 * count64 * count64) >> 12,
                (CC2 * count64 * count64) >> 12,
            )
        } else if bd == 10 {
            (
                (CC1_10 * count64 * count64) >> 12,
                (CC2_10 * count64 * count64) >> 12,
            )
        } else if bd == 12 {
            (
                (CC1_12 * count64 * count64) >> 12,
                (CC2_12 * count64 * count64) >> 12,
            )
        } else {
            c_assert!(
                false,
                c"0",
                c"upstream/aom/aom_dsp/ssim.c",
                58,
                c"similarity"
            );
            return 0.0f64;
        };
        let ssim_n = (2.0f64 * sum_s as f64 * sum_r as f64 + c1 as f64)
            * (2.0f64 * count as f64 * sum_sxr as f64 - 2.0f64 * sum_s as f64 * sum_r as f64
                + c2 as f64);
        let ssim_d = (sum_s as f64 * sum_s as f64 + sum_r as f64 * sum_r as f64 + c1 as f64)
            * (count as f64 * sum_sq_s as f64 - sum_s as f64 * sum_s as f64
                + count as f64 * sum_sq_r as f64
                - sum_r as f64 * sum_r as f64
                + c2 as f64);
        ssim_n / ssim_d
    }

    pub(super) fn ssim2_u8(
        img1: &[u8],
        img2: &[u8],
        stride1: usize,
        stride2: usize,
        width: usize,
        height: usize,
    ) -> f64 {
        let mut samples = 0i32;
        let mut ssim_total = 0.0f64;
        let mut i = 0usize;
        while i + 8 <= height {
            let mut j = 0usize;
            while j + 8 <= width {
                let [sum_s, sum_r, sum_sq_s, sum_sq_r, sum_sxr] = ssim_parms_8x8_u8(
                    &img1[i * stride1 + j..],
                    stride1,
                    &img2[i * stride2 + j..],
                    stride2,
                );
                ssim_total += similarity(sum_s, sum_r, sum_sq_s, sum_sq_r, sum_sxr, 64, 8);
                samples += 1;
                j += 4;
            }
            i += 4;
        }
        ssim_total / samples as f64
    }

    pub(super) fn highbd_ssim2_u16(
        img1: &[u16],
        img2: &[u16],
        stride1: usize,
        stride2: usize,
        width: usize,
        height: usize,
        bd: u32,
        shift: u32,
    ) -> f64 {
        let mut samples = 0i32;
        let mut ssim_total = 0.0f64;
        let mut i = 0usize;
        while i + 8 <= height {
            let mut j = 0usize;
            while j + 8 <= width {
                let [sum_s, sum_r, sum_sq_s, sum_sq_r, sum_sxr] = ssim_parms_8x8_u16(
                    &img1[i * stride1 + j..],
                    stride1,
                    &img2[i * stride2 + j..],
                    stride2,
                );
                let shift2 = 2u32.wrapping_mul(shift);
                ssim_total += similarity(
                    sum_s >> shift,
                    sum_r >> shift,
                    sum_sq_s >> shift2,
                    sum_sq_r >> shift2,
                    sum_sxr >> shift2,
                    64,
                    bd,
                );
                samples += 1;
                j += 4;
            }
            i += 4;
        }
        ssim_total / samples as f64
    }
}

// SAFETY: caller guarantees `s` and `r` point to 8 readable rows of 8 `u8`
// samples at non-negative strides `sp` and `rp`, and `sum_s`, `sum_r`,
// `sum_sq_s`, `sum_sq_r`, `sum_sxr` point to valid initialized `u32` slots.
pub unsafe extern "C-unwind" fn aom_ssim_parms_8x8_c(
    s: *const u8,
    sp: i32,
    r: *const u8,
    rp: i32,
    sum_s: *mut u32,
    sum_r: *mut u32,
    sum_sq_s: *mut u32,
    sum_sq_r: *mut u32,
    sum_sxr: *mut u32,
) {
    let sp_u = sp as usize;
    let rp_u = rp as usize;
    let s_slice = ::core::slice::from_raw_parts(s, 7 * sp_u + 8);
    let r_slice = ::core::slice::from_raw_parts(r, 7 * rp_u + 8);
    let [ds, dr, dss, drr, dsr] = core::ssim_parms_8x8_u8(s_slice, sp_u, r_slice, rp_u);
    *sum_s = (*sum_s).wrapping_add(ds);
    *sum_r = (*sum_r).wrapping_add(dr);
    *sum_sq_s = (*sum_sq_s).wrapping_add(dss);
    *sum_sq_r = (*sum_sq_r).wrapping_add(drr);
    *sum_sxr = (*sum_sxr).wrapping_add(dsr);
}

// SAFETY: caller guarantees that when `width >= 8 && height >= 8`, `img1` and
// `img2` point to `height` readable rows of `width` `u8` samples at strides
// `stride_img1` and `stride_img2`.
pub unsafe extern "C-unwind" fn aom_ssim2(
    img1: *const u8,
    img2: *const u8,
    stride_img1: i32,
    stride_img2: i32,
    width: i32,
    height: i32,
) -> f64 {
    if width < 8 || height < 8 {
        return 0.0f64 / 0.0f64;
    }
    let w = width as usize;
    let h = height as usize;
    let s1 = stride_img1 as usize;
    let s2 = stride_img2 as usize;
    let slice1 = ::core::slice::from_raw_parts(img1, (h - 1) * s1 + w);
    let slice2 = ::core::slice::from_raw_parts(img2, (h - 1) * s2 + w);
    core::ssim2_u8(slice1, slice2, s1, s2, w, h)
}

// SAFETY: caller guarantees `s` and `r` are properly aligned and point to 8
// readable rows of 8 `u16` samples at non-negative strides `sp` and `rp`, and
// `sum_s`, `sum_r`, `sum_sq_s`, `sum_sq_r`, `sum_sxr` point to valid
// initialized `u32` slots.
pub unsafe extern "C-unwind" fn aom_highbd_ssim_parms_8x8_c(
    s: *const u16,
    sp: i32,
    r: *const u16,
    rp: i32,
    sum_s: *mut u32,
    sum_r: *mut u32,
    sum_sq_s: *mut u32,
    sum_sq_r: *mut u32,
    sum_sxr: *mut u32,
) {
    let sp_u = sp as usize;
    let rp_u = rp as usize;
    let s_slice = ::core::slice::from_raw_parts(s, 7 * sp_u + 8);
    let r_slice = ::core::slice::from_raw_parts(r, 7 * rp_u + 8);
    let [ds, dr, dss, drr, dsr] = core::ssim_parms_8x8_u16(s_slice, sp_u, r_slice, rp_u);
    *sum_s = (*sum_s).wrapping_add(ds);
    *sum_r = (*sum_r).wrapping_add(dr);
    *sum_sq_s = (*sum_sq_s).wrapping_add(dss);
    *sum_sq_r = (*sum_sq_r).wrapping_add(drr);
    *sum_sxr = (*sum_sxr).wrapping_add(dsr);
}

// SAFETY: caller guarantees that when `width >= 8 && height >= 8`, `img1` and
// `img2` are `CONVERT_TO_BYTEPTR`-encoded pointers to `height` readable rows of
// `width` `u16` samples at strides `stride_img1` and `stride_img2`.
pub unsafe extern "C-unwind" fn aom_highbd_ssim2(
    img1: *const u8,
    img2: *const u8,
    stride_img1: i32,
    stride_img2: i32,
    width: i32,
    height: i32,
    bd: u32,
    shift: u32,
) -> f64 {
    if width < 8 || height < 8 {
        return 0.0f64 / 0.0f64;
    }
    let w = width as usize;
    let h = height as usize;
    let s1 = stride_img1 as usize;
    let s2 = stride_img2 as usize;
    let ptr1 = ::core::ptr::with_exposed_provenance::<u16>(img1.addr() << 1);
    let ptr2 = ::core::ptr::with_exposed_provenance::<u16>(img2.addr() << 1);
    let slice1 = ::core::slice::from_raw_parts(ptr1, (h - 1) * s1 + w);
    let slice2 = ::core::slice::from_raw_parts(ptr2, (h - 1) * s2 + w);
    core::highbd_ssim2_u16(slice1, slice2, s1, s2, w, h, bd, shift)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ssim_identical_and_perturbed_8bit_and_hbd() {
        let w = 16usize;
        let h = 16usize;
        let mut a = vec![0u8; w * h];
        let mut b = vec![0u8; w * h];
        for y in 0..h {
            for x in 0..w {
                let v = ((x * 13 + y * 7) & 0xff) as u8;
                a[y * w + x] = v;
                b[y * w + x] = v.saturating_add(5);
            }
        }
        // SAFETY: `a` and `b` are valid 16x16 buffers.
        unsafe {
            let self_ssim = aom_ssim2(
                a.as_ptr(),
                a.as_ptr(),
                w as i32,
                w as i32,
                w as i32,
                h as i32,
            );
            assert!((self_ssim - 1.0).abs() < 1e-12);
            let diff_ssim = aom_ssim2(
                a.as_ptr(),
                b.as_ptr(),
                w as i32,
                w as i32,
                w as i32,
                h as i32,
            );
            assert!(diff_ssim > 0.9 && diff_ssim < 1.0);
        }

        // High-bit-depth 10-bit test using `CONVERT_TO_BYTEPTR` encoding.
        let mut a16 = vec![0u16; w * h];
        let mut b16 = vec![0u16; w * h];
        for i in 0..w * h {
            a16[i] = (a[i] as u16) << 2;
            b16[i] = (b[i] as u16) << 2;
        }
        let a16_byteptr =
            ::core::ptr::without_provenance::<u8>(a16.as_ptr().expose_provenance() >> 1);
        let b16_byteptr =
            ::core::ptr::without_provenance::<u8>(b16.as_ptr().expose_provenance() >> 1);
        // SAFETY: `a16_byteptr` and `b16_byteptr` encode valid 16x16 `u16` buffers.
        unsafe {
            let self_hbd = aom_highbd_ssim2(
                a16_byteptr,
                a16_byteptr,
                w as i32,
                w as i32,
                w as i32,
                h as i32,
                10,
                0,
            );
            assert!((self_hbd - 1.0).abs() < 1e-12);
            let diff_hbd = aom_highbd_ssim2(
                a16_byteptr,
                b16_byteptr,
                w as i32,
                w as i32,
                w as i32,
                h as i32,
                10,
                0,
            );
            assert!(diff_hbd > 0.9 && diff_hbd < 1.0);
        }
    }
}
