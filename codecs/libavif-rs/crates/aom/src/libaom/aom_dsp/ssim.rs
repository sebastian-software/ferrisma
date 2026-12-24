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

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_ssim_parms_8x8_c")]
pub unsafe extern "C-unwind" fn aom_ssim_parms_8x8_c(
    mut s: *const u8,
    sp: i32,
    mut r: *const u8,
    rp: i32,
    sum_s: *mut u32,
    sum_r: *mut u32,
    sum_sq_s: *mut u32,
    sum_sq_r: *mut u32,
    sum_sxr: *mut u32,
) {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    i = 0;
    while i < 8 {
        j = 0;
        while j < 8 {
            *sum_s = (*sum_s).wrapping_add(*s.offset(j as isize) as u32);
            *sum_r = (*sum_r).wrapping_add(*r.offset(j as isize) as u32);
            *sum_sq_s = (*sum_sq_s)
                .wrapping_add((*s.offset(j as isize) as i32 * *s.offset(j as isize) as i32) as u32);
            *sum_sq_r = (*sum_sq_r)
                .wrapping_add((*r.offset(j as isize) as i32 * *r.offset(j as isize) as i32) as u32);
            *sum_sxr = (*sum_sxr)
                .wrapping_add((*s.offset(j as isize) as i32 * *r.offset(j as isize) as i32) as u32);
            j += 1;
        }
        i += 1;
        s = s.offset(sp as isize);
        r = r.offset(rp as isize);
    }
}
static cc1: i64 = 26634 as i64;
static cc2: i64 = 239708 as i64;
static cc1_10: i64 = 428658 as i64;
static cc2_10: i64 = 3857925 as i64;
static cc1_12: i64 = 6868593 as i64;
static cc2_12: i64 = 61817334 as i64;
unsafe extern "C-unwind" fn similarity(
    sum_s: u32,
    sum_r: u32,
    sum_sq_s: u32,
    sum_sq_r: u32,
    sum_sxr: u32,
    count: i32,
    bd: u32,
) -> f64 {
    let mut ssim_n: f64 = 0.;
    let mut ssim_d: f64 = 0.;
    let mut c1: i64 = 0 as i64;
    let mut c2: i64 = 0 as i64;
    if bd == 8 as u32 {
        c1 = cc1 * count as i64 * count as i64 >> 12;
        c2 = cc2 * count as i64 * count as i64 >> 12;
    } else if bd == 10 as u32 {
        c1 = cc1_10 * count as i64 * count as i64 >> 12;
        c2 = cc2_10 * count as i64 * count as i64 >> 12;
    } else if bd == 12 as u32 {
        c1 = cc1_12 * count as i64 * count as i64 >> 12;
        c2 = cc2_12 * count as i64 * count as i64 >> 12;
    } else {
        if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
            crate::platform::ferrisma_assert_fail(
                b"0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/aom_dsp/ssim.c\0" as *const u8 as *const core::ffi::c_char,
                58 as u32,
                (::core::mem::transmute::<[u8; 11], [core::ffi::c_char; 11]>(*b"similarity\0"))
                    .as_ptr(),
            );
        } else {
        };
        return 0 as f64;
    }
    ssim_n = (2.0f64 * sum_s as f64 * sum_r as f64 + c1 as f64)
        * (2.0f64 * count as f64 * sum_sxr as f64 - 2.0f64 * sum_s as f64 * sum_r as f64
            + c2 as f64);
    ssim_d = (sum_s as f64 * sum_s as f64 + sum_r as f64 * sum_r as f64 + c1 as f64)
        * (count as f64 * sum_sq_s as f64 - sum_s as f64 * sum_s as f64
            + count as f64 * sum_sq_r as f64
            - sum_r as f64 * sum_r as f64
            + c2 as f64);
    return ssim_n / ssim_d;
}
unsafe extern "C-unwind" fn ssim_8x8(s: *const u8, sp: i32, r: *const u8, rp: i32) -> f64 {
    let mut sum_s: u32 = 0 as u32;
    let mut sum_r: u32 = 0 as u32;
    let mut sum_sq_s: u32 = 0 as u32;
    let mut sum_sq_r: u32 = 0 as u32;
    let mut sum_sxr: u32 = 0 as u32;
    aom_ssim_parms_8x8_c(
        s,
        sp,
        r,
        rp,
        &raw mut sum_s,
        &raw mut sum_r,
        &raw mut sum_sq_s,
        &raw mut sum_sq_r,
        &raw mut sum_sxr,
    );
    return similarity(sum_s, sum_r, sum_sq_s, sum_sq_r, sum_sxr, 64, 8 as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_ssim2")]
pub unsafe extern "C-unwind" fn aom_ssim2(
    mut img1: *const u8,
    mut img2: *const u8,
    stride_img1: i32,
    stride_img2: i32,
    width: i32,
    height: i32,
) -> f64 {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let mut samples: i32 = 0;
    let mut ssim_total: f64 = 0 as f64;
    i = 0;
    while i <= height - 8 {
        j = 0;
        while j <= width - 8 {
            let v: f64 = ssim_8x8(
                img1.offset(j as isize),
                stride_img1,
                img2.offset(j as isize),
                stride_img2,
            );
            ssim_total += v;
            samples += 1;
            j += 4;
        }
        i += 4;
        img1 = img1.offset((stride_img1 * 4) as isize);
        img2 = img2.offset((stride_img2 * 4) as isize);
    }
    ssim_total /= samples as f64;
    return ssim_total;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_ssim_parms_8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_ssim_parms_8x8_c(
    mut s: *const u16,
    sp: i32,
    mut r: *const u16,
    rp: i32,
    sum_s: *mut u32,
    sum_r: *mut u32,
    sum_sq_s: *mut u32,
    sum_sq_r: *mut u32,
    sum_sxr: *mut u32,
) {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    i = 0;
    while i < 8 {
        j = 0;
        while j < 8 {
            *sum_s = (*sum_s).wrapping_add(*s.offset(j as isize) as u32);
            *sum_r = (*sum_r).wrapping_add(*r.offset(j as isize) as u32);
            *sum_sq_s = (*sum_sq_s)
                .wrapping_add((*s.offset(j as isize) as i32 * *s.offset(j as isize) as i32) as u32);
            *sum_sq_r = (*sum_sq_r)
                .wrapping_add((*r.offset(j as isize) as i32 * *r.offset(j as isize) as i32) as u32);
            *sum_sxr = (*sum_sxr)
                .wrapping_add((*s.offset(j as isize) as i32 * *r.offset(j as isize) as i32) as u32);
            j += 1;
        }
        i += 1;
        s = s.offset(sp as isize);
        r = r.offset(rp as isize);
    }
}
unsafe extern "C-unwind" fn highbd_ssim_8x8(
    s: *const u16,
    sp: i32,
    r: *const u16,
    rp: i32,
    bd: u32,
    shift: u32,
) -> f64 {
    let mut sum_s: u32 = 0 as u32;
    let mut sum_r: u32 = 0 as u32;
    let mut sum_sq_s: u32 = 0 as u32;
    let mut sum_sq_r: u32 = 0 as u32;
    let mut sum_sxr: u32 = 0 as u32;
    aom_highbd_ssim_parms_8x8_c(
        s,
        sp,
        r,
        rp,
        &raw mut sum_s,
        &raw mut sum_r,
        &raw mut sum_sq_s,
        &raw mut sum_sq_r,
        &raw mut sum_sxr,
    );
    return similarity(
        sum_s >> shift,
        sum_r >> shift,
        sum_sq_s >> (2 as u32).wrapping_mul(shift),
        sum_sq_r >> (2 as u32).wrapping_mul(shift),
        sum_sxr >> (2 as u32).wrapping_mul(shift),
        64,
        bd,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_highbd_ssim2")]
pub unsafe extern "C-unwind" fn aom_highbd_ssim2(
    mut img1: *const u8,
    mut img2: *const u8,
    stride_img1: i32,
    stride_img2: i32,
    width: i32,
    height: i32,
    bd: u32,
    shift: u32,
) -> f64 {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let mut samples: i32 = 0;
    let mut ssim_total: f64 = 0 as f64;
    i = 0;
    while i <= height - 8 {
        j = 0;
        while j <= width - 8 {
            let v: f64 = highbd_ssim_8x8(
                ((img1.offset(j as isize) as usize) << 1) as *mut u16,
                stride_img1,
                ((img2.offset(j as isize) as usize) << 1) as *mut u16,
                stride_img2,
                bd,
                shift,
            );
            ssim_total += v;
            samples += 1;
            j += 4;
        }
        i += 4;
        img1 = img1.offset((stride_img1 * 4) as isize);
        img2 = img2.offset((stride_img2 * 4) as isize);
    }
    ssim_total /= samples as f64;
    return ssim_total;
}
