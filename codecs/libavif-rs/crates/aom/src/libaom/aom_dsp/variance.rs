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

// Ported from upstream/aom/aom_dsp/variance.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

static bilinear_filters_2t: [[u8; 2]; 8] = [
    [128, 0],
    [112, 16],
    [96, 32],
    [80, 48],
    [64, 64],
    [48, 80],
    [32, 96],
    [16, 112],
];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_get_mb_ss_c")]
pub unsafe extern "C-unwind" fn aom_get_mb_ss_c(a: *const i16) -> u32 {
    let mut i: u32 = 0;
    let mut sum: u32 = 0 as u32;
    i = 0 as u32;
    while i < 256 as u32 {
        sum =
            sum.wrapping_add((*a.offset(i as isize) as i32 * *a.offset(i as isize) as i32) as u32);
        i = i.wrapping_add(1);
    }
    return sum;
}
unsafe extern "C-unwind" fn variance(
    mut a: *const u8,
    a_stride: i32,
    mut b: *const u8,
    b_stride: i32,
    w: i32,
    h: i32,
    sse: *mut u32,
    sum: *mut i32,
) {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let mut tsum: i32 = 0;
    let mut tsse: u32 = 0 as u32;
    i = 0;
    while i < h {
        j = 0;
        while j < w {
            let diff: i32 = *a.offset(j as isize) as i32 - *b.offset(j as isize) as i32;
            tsum += diff;
            tsse = tsse.wrapping_add((diff * diff) as u32);
            j += 1;
        }
        a = a.offset(a_stride as isize);
        b = b.offset(b_stride as isize);
        i += 1;
    }
    *sum = tsum;
    *sse = tsse;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sse_odd_size")]
pub unsafe extern "C-unwind" fn aom_sse_odd_size(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    w: i32,
    h: i32,
) -> u32 {
    let mut sse: u32 = 0;
    let mut sum: i32 = 0;
    variance(a, a_stride, b, b_stride, w, h, &raw mut sse, &raw mut sum);
    return sse;
}
unsafe extern "C-unwind" fn var_filter_block2d_bil_first_pass_c(
    mut a: *const u8,
    mut b: *mut u16,
    src_pixels_per_line: u32,
    pixel_step: u32,
    output_height: u32,
    output_width: u32,
    filter: *const u8,
) {
    let mut i: u32 = 0;
    let mut j: u32 = 0;
    i = 0 as u32;
    while i < output_height {
        j = 0 as u32;
        while j < output_width {
            *b.offset(j as isize) = (*a.offset(0) as i32 * *filter.offset(0) as i32
                + *a.offset(pixel_step as isize) as i32 * *filter.offset(1) as i32
                + (1 << 7 >> 1)
                >> 7) as u16;
            a = a.offset(1);
            j = j.wrapping_add(1);
        }
        a = a.offset(src_pixels_per_line.wrapping_sub(output_width) as isize);
        b = b.offset(output_width as isize);
        i = i.wrapping_add(1);
    }
}
unsafe extern "C-unwind" fn var_filter_block2d_bil_second_pass_c(
    mut a: *const u16,
    mut b: *mut u8,
    src_pixels_per_line: u32,
    pixel_step: u32,
    output_height: u32,
    output_width: u32,
    filter: *const u8,
) {
    let mut i: u32 = 0;
    let mut j: u32 = 0;
    i = 0 as u32;
    while i < output_height {
        j = 0 as u32;
        while j < output_width {
            *b.offset(j as isize) = (*a.offset(0) as i32 * *filter.offset(0) as i32
                + *a.offset(pixel_step as isize) as i32 * *filter.offset(1) as i32
                + (1 << 7 >> 1)
                >> 7) as u8;
            a = a.offset(1);
            j = j.wrapping_add(1);
        }
        a = a.offset(src_pixels_per_line.wrapping_sub(output_width) as isize);
        b = b.offset(output_width as isize);
        i = i.wrapping_add(1);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_get_var_sse_sum_8x8_quad_c"
)]
pub unsafe extern "C-unwind" fn aom_get_var_sse_sum_8x8_quad_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse8x8: *mut u32,
    sum8x8: *mut i32,
    tot_sse: *mut u32,
    tot_sum: *mut i32,
    var8x8: *mut u32,
) {
    let mut k: i32 = 0;
    while k < 4 {
        variance(
            a.offset((k * 8) as isize),
            a_stride,
            b.offset((k * 8) as isize),
            b_stride,
            8,
            8,
            &raw mut *sse8x8.offset(k as isize),
            &raw mut *sum8x8.offset(k as isize),
        );
        k += 1;
    }
    *tot_sse = (*tot_sse).wrapping_add(
        (*sse8x8.offset(0))
            .wrapping_add(*sse8x8.offset(1))
            .wrapping_add(*sse8x8.offset(2))
            .wrapping_add(*sse8x8.offset(3)) as u32,
    );
    *tot_sum += *sum8x8.offset(0) + *sum8x8.offset(1) + *sum8x8.offset(2) + *sum8x8.offset(3);
    let mut i: i32 = 0;
    while i < 4 {
        *var8x8.offset(i as isize) = (*sse8x8.offset(i as isize)).wrapping_sub(
            (*sum8x8.offset(i as isize) as i64 * *sum8x8.offset(i as isize) as i64 >> 6) as u32,
        );
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_get_var_sse_sum_16x16_dual_c"
)]
pub unsafe extern "C-unwind" fn aom_get_var_sse_sum_16x16_dual_c(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    sse16x16: *mut u32,
    tot_sse: *mut u32,
    tot_sum: *mut i32,
    var16x16: *mut u32,
) {
    let mut sum16x16: [i32; 2] = [0; 2];
    let mut k: i32 = 0;
    while k < 2 {
        variance(
            src_ptr.offset((k * 16) as isize),
            source_stride,
            ref_ptr.offset((k * 16) as isize),
            ref_stride,
            16,
            16,
            &raw mut *sse16x16.offset(k as isize),
            &raw mut *sum16x16.as_mut_ptr().offset(k as isize),
        );
        k += 1;
    }
    *tot_sse =
        (*tot_sse).wrapping_add((*sse16x16.offset(0)).wrapping_add(*sse16x16.offset(1)) as u32);
    *tot_sum += sum16x16[0] + sum16x16[1];
    let mut i: i32 = 0;
    while i < 2 {
        *var16x16.offset(i as isize) = (*sse16x16.offset(i as isize))
            .wrapping_sub((sum16x16[i as usize] as i64 * sum16x16[i as usize] as i64 >> 8) as u32);
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_variance128x128_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_variance128x128_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 16512] = [0; 16512];
    let mut temp2: [u8; 16384] = [0; 16384];
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (128 + 1) as u32,
        128 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        128 as u32,
        128 as u32,
        128 as u32,
        128 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_variance128x128_c(temp2.as_mut_ptr(), 128, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance128x128_c")]
pub unsafe extern "C-unwind" fn aom_variance128x128_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    variance(a, a_stride, b, b_stride, 128, 128, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (128 * 128) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_avg_variance128x128_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_avg_variance128x128_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 16512] = [0; 16512];
    let mut temp2: [u8; 16384] = [0; 16384];
    let mut temp3: crate::platform::Aligned16<[u8; 16384]> = crate::platform::Aligned16([0; 16384]);
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (128 + 1) as u32,
        128 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        128 as u32,
        128 as u32,
        128 as u32,
        128 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_avg_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        128,
        128,
        temp2.as_mut_ptr(),
        128,
    );
    return aom_variance128x128_c(temp3.0.as_mut_ptr(), 128, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_variance128x64_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_variance128x64_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 8320] = [0; 8320];
    let mut temp2: [u8; 8192] = [0; 8192];
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (64 + 1) as u32,
        128 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        128 as u32,
        128 as u32,
        64 as u32,
        128 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_variance128x64_c(temp2.as_mut_ptr(), 128, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance128x64_c")]
pub unsafe extern "C-unwind" fn aom_variance128x64_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    variance(a, a_stride, b, b_stride, 128, 64, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (128 * 64) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_avg_variance128x64_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_avg_variance128x64_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 8320] = [0; 8320];
    let mut temp2: [u8; 8192] = [0; 8192];
    let mut temp3: crate::platform::Aligned16<[u8; 8192]> = crate::platform::Aligned16([0; 8192]);
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (64 + 1) as u32,
        128 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        128 as u32,
        128 as u32,
        64 as u32,
        128 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_avg_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        128,
        64,
        temp2.as_mut_ptr(),
        128,
    );
    return aom_variance128x64_c(temp3.0.as_mut_ptr(), 128, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_variance64x128_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_variance64x128_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 8256] = [0; 8256];
    let mut temp2: [u8; 8192] = [0; 8192];
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (128 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        128 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_variance64x128_c(temp2.as_mut_ptr(), 64, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance64x128_c")]
pub unsafe extern "C-unwind" fn aom_variance64x128_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    variance(a, a_stride, b, b_stride, 64, 128, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (64 * 128) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_avg_variance64x128_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_avg_variance64x128_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 8256] = [0; 8256];
    let mut temp2: [u8; 8192] = [0; 8192];
    let mut temp3: crate::platform::Aligned16<[u8; 8192]> = crate::platform::Aligned16([0; 8192]);
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (128 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        128 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_avg_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        64,
        128,
        temp2.as_mut_ptr(),
        64,
    );
    return aom_variance64x128_c(temp3.0.as_mut_ptr(), 64, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_avg_variance64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_avg_variance64x64_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 4160] = [0; 4160];
    let mut temp2: [u8; 4096] = [0; 4096];
    let mut temp3: crate::platform::Aligned16<[u8; 4096]> = crate::platform::Aligned16([0; 4096]);
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (64 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        64 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_avg_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        64,
        64,
        temp2.as_mut_ptr(),
        64,
    );
    return aom_variance64x64_c(temp3.0.as_mut_ptr(), 64, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance64x64_c")]
pub unsafe extern "C-unwind" fn aom_variance64x64_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    variance(a, a_stride, b, b_stride, 64, 64, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (64 * 64) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_variance64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_variance64x64_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 4160] = [0; 4160];
    let mut temp2: [u8; 4096] = [0; 4096];
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (64 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        64 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_variance64x64_c(temp2.as_mut_ptr(), 64, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_avg_variance64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_avg_variance64x32_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 2112] = [0; 2112];
    let mut temp2: [u8; 2048] = [0; 2048];
    let mut temp3: crate::platform::Aligned16<[u8; 2048]> = crate::platform::Aligned16([0; 2048]);
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (32 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        32 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_avg_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        64,
        32,
        temp2.as_mut_ptr(),
        64,
    );
    return aom_variance64x32_c(temp3.0.as_mut_ptr(), 64, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_variance64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_variance64x32_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 2112] = [0; 2112];
    let mut temp2: [u8; 2048] = [0; 2048];
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (32 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        32 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_variance64x32_c(temp2.as_mut_ptr(), 64, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance64x32_c")]
pub unsafe extern "C-unwind" fn aom_variance64x32_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    variance(a, a_stride, b, b_stride, 64, 32, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (64 * 32) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance32x64_c")]
pub unsafe extern "C-unwind" fn aom_variance32x64_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    variance(a, a_stride, b, b_stride, 32, 64, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (32 * 64) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_avg_variance32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_avg_variance32x64_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 2080] = [0; 2080];
    let mut temp2: [u8; 2048] = [0; 2048];
    let mut temp3: crate::platform::Aligned16<[u8; 2048]> = crate::platform::Aligned16([0; 2048]);
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (64 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        64 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_avg_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        32,
        64,
        temp2.as_mut_ptr(),
        32,
    );
    return aom_variance32x64_c(temp3.0.as_mut_ptr(), 32, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_variance32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_variance32x64_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 2080] = [0; 2080];
    let mut temp2: [u8; 2048] = [0; 2048];
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (64 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        64 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_variance32x64_c(temp2.as_mut_ptr(), 32, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_avg_variance32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_avg_variance32x32_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 1056] = [0; 1056];
    let mut temp2: [u8; 1024] = [0; 1024];
    let mut temp3: crate::platform::Aligned16<[u8; 1024]> = crate::platform::Aligned16([0; 1024]);
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (32 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        32 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_avg_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        32,
        32,
        temp2.as_mut_ptr(),
        32,
    );
    return aom_variance32x32_c(temp3.0.as_mut_ptr(), 32, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance32x32_c")]
pub unsafe extern "C-unwind" fn aom_variance32x32_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    variance(a, a_stride, b, b_stride, 32, 32, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (32 * 32) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_variance32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_variance32x32_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 1056] = [0; 1056];
    let mut temp2: [u8; 1024] = [0; 1024];
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (32 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        32 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_variance32x32_c(temp2.as_mut_ptr(), 32, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_avg_variance32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_avg_variance32x16_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 544] = [0; 544];
    let mut temp2: [u8; 512] = [0; 512];
    let mut temp3: crate::platform::Aligned16<[u8; 512]> = crate::platform::Aligned16([0; 512]);
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (16 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        16 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_avg_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        32,
        16,
        temp2.as_mut_ptr(),
        32,
    );
    return aom_variance32x16_c(temp3.0.as_mut_ptr(), 32, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance32x16_c")]
pub unsafe extern "C-unwind" fn aom_variance32x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    variance(a, a_stride, b, b_stride, 32, 16, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (32 * 16) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_variance32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_variance32x16_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 544] = [0; 544];
    let mut temp2: [u8; 512] = [0; 512];
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (16 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        16 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_variance32x16_c(temp2.as_mut_ptr(), 32, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_avg_variance16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_avg_variance16x32_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 528] = [0; 528];
    let mut temp2: [u8; 512] = [0; 512];
    let mut temp3: crate::platform::Aligned16<[u8; 512]> = crate::platform::Aligned16([0; 512]);
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (32 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        32 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_avg_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        16,
        32,
        temp2.as_mut_ptr(),
        16,
    );
    return aom_variance16x32_c(temp3.0.as_mut_ptr(), 16, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_variance16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_variance16x32_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 528] = [0; 528];
    let mut temp2: [u8; 512] = [0; 512];
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (32 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        32 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_variance16x32_c(temp2.as_mut_ptr(), 16, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance16x32_c")]
pub unsafe extern "C-unwind" fn aom_variance16x32_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    variance(a, a_stride, b, b_stride, 16, 32, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (16 * 32) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_avg_variance16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_avg_variance16x16_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 272] = [0; 272];
    let mut temp2: [u8; 256] = [0; 256];
    let mut temp3: crate::platform::Aligned16<[u8; 256]> = crate::platform::Aligned16([0; 256]);
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (16 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        16 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_avg_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        16,
        16,
        temp2.as_mut_ptr(),
        16,
    );
    return aom_variance16x16_c(temp3.0.as_mut_ptr(), 16, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_variance16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_variance16x16_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 272] = [0; 272];
    let mut temp2: [u8; 256] = [0; 256];
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (16 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        16 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_variance16x16_c(temp2.as_mut_ptr(), 16, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance16x16_c")]
pub unsafe extern "C-unwind" fn aom_variance16x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    variance(a, a_stride, b, b_stride, 16, 16, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (16 * 16) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_avg_variance16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_avg_variance16x8_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 144] = [0; 144];
    let mut temp2: [u8; 128] = [0; 128];
    let mut temp3: crate::platform::Aligned16<[u8; 128]> = crate::platform::Aligned16([0; 128]);
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (8 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        8 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_avg_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        16,
        8,
        temp2.as_mut_ptr(),
        16,
    );
    return aom_variance16x8_c(temp3.0.as_mut_ptr(), 16, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_variance16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_variance16x8_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 144] = [0; 144];
    let mut temp2: [u8; 128] = [0; 128];
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (8 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        8 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_variance16x8_c(temp2.as_mut_ptr(), 16, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance16x8_c")]
pub unsafe extern "C-unwind" fn aom_variance16x8_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    variance(a, a_stride, b, b_stride, 16, 8, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (16 * 8) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance8x16_c")]
pub unsafe extern "C-unwind" fn aom_variance8x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    variance(a, a_stride, b, b_stride, 8, 16, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (8 * 16) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_variance8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_variance8x16_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 136] = [0; 136];
    let mut temp2: [u8; 128] = [0; 128];
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (16 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        16 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_variance8x16_c(temp2.as_mut_ptr(), 8, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_avg_variance8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_avg_variance8x16_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 136] = [0; 136];
    let mut temp2: [u8; 128] = [0; 128];
    let mut temp3: crate::platform::Aligned16<[u8; 128]> = crate::platform::Aligned16([0; 128]);
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (16 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        16 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_avg_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        8,
        16,
        temp2.as_mut_ptr(),
        8,
    );
    return aom_variance8x16_c(temp3.0.as_mut_ptr(), 8, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_avg_variance8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_avg_variance8x8_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 72] = [0; 72];
    let mut temp2: [u8; 64] = [0; 64];
    let mut temp3: crate::platform::Aligned16<[u8; 64]> = crate::platform::Aligned16([0; 64]);
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (8 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        8 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_avg_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        8,
        8,
        temp2.as_mut_ptr(),
        8,
    );
    return aom_variance8x8_c(temp3.0.as_mut_ptr(), 8, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance8x8_c")]
pub unsafe extern "C-unwind" fn aom_variance8x8_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    variance(a, a_stride, b, b_stride, 8, 8, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (8 * 8) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_variance8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_variance8x8_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 72] = [0; 72];
    let mut temp2: [u8; 64] = [0; 64];
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (8 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        8 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_variance8x8_c(temp2.as_mut_ptr(), 8, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_avg_variance8x4_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_avg_variance8x4_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 40] = [0; 40];
    let mut temp2: [u8; 32] = [0; 32];
    let mut temp3: crate::platform::Aligned16<[u8; 32]> = crate::platform::Aligned16([0; 32]);
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (4 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        4 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_avg_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        8,
        4,
        temp2.as_mut_ptr(),
        8,
    );
    return aom_variance8x4_c(temp3.0.as_mut_ptr(), 8, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance8x4_c")]
pub unsafe extern "C-unwind" fn aom_variance8x4_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    variance(a, a_stride, b, b_stride, 8, 4, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (8 * 4) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_variance8x4_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_variance8x4_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 40] = [0; 40];
    let mut temp2: [u8; 32] = [0; 32];
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (4 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        4 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_variance8x4_c(temp2.as_mut_ptr(), 8, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance4x8_c")]
pub unsafe extern "C-unwind" fn aom_variance4x8_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    variance(a, a_stride, b, b_stride, 4, 8, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (4 * 8) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_avg_variance4x8_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_avg_variance4x8_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 36] = [0; 36];
    let mut temp2: [u8; 32] = [0; 32];
    let mut temp3: crate::platform::Aligned16<[u8; 32]> = crate::platform::Aligned16([0; 32]);
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (8 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        8 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_avg_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        4,
        8,
        temp2.as_mut_ptr(),
        4,
    );
    return aom_variance4x8_c(temp3.0.as_mut_ptr(), 4, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_variance4x8_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_variance4x8_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 36] = [0; 36];
    let mut temp2: [u8; 32] = [0; 32];
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (8 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        8 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_variance4x8_c(temp2.as_mut_ptr(), 4, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_variance4x4_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_variance4x4_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 20] = [0; 20];
    let mut temp2: [u8; 16] = [0; 16];
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (4 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        4 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_variance4x4_c(temp2.as_mut_ptr(), 4, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_avg_variance4x4_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_avg_variance4x4_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 20] = [0; 20];
    let mut temp2: [u8; 16] = [0; 16];
    let mut temp3: crate::platform::Aligned16<[u8; 16]> = crate::platform::Aligned16([0; 16]);
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (4 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        4 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_avg_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        4,
        4,
        temp2.as_mut_ptr(),
        4,
    );
    return aom_variance4x4_c(temp3.0.as_mut_ptr(), 4, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance4x4_c")]
pub unsafe extern "C-unwind" fn aom_variance4x4_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    variance(a, a_stride, b, b_stride, 4, 4, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (4 * 4) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_variance4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_variance4x16_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 68] = [0; 68];
    let mut temp2: [u8; 64] = [0; 64];
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (16 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        16 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_variance4x16_c(temp2.as_mut_ptr(), 4, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance4x16_c")]
pub unsafe extern "C-unwind" fn aom_variance4x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    variance(a, a_stride, b, b_stride, 4, 16, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (4 * 16) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_avg_variance4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_avg_variance4x16_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 68] = [0; 68];
    let mut temp2: [u8; 64] = [0; 64];
    let mut temp3: crate::platform::Aligned16<[u8; 64]> = crate::platform::Aligned16([0; 64]);
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (16 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        16 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_avg_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        4,
        16,
        temp2.as_mut_ptr(),
        4,
    );
    return aom_variance4x16_c(temp3.0.as_mut_ptr(), 4, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance16x4_c")]
pub unsafe extern "C-unwind" fn aom_variance16x4_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    variance(a, a_stride, b, b_stride, 16, 4, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (16 * 4) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_variance16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_variance16x4_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 80] = [0; 80];
    let mut temp2: [u8; 64] = [0; 64];
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (4 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        4 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_variance16x4_c(temp2.as_mut_ptr(), 16, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_avg_variance16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_avg_variance16x4_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 80] = [0; 80];
    let mut temp2: [u8; 64] = [0; 64];
    let mut temp3: crate::platform::Aligned16<[u8; 64]> = crate::platform::Aligned16([0; 64]);
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (4 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        4 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_avg_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        16,
        4,
        temp2.as_mut_ptr(),
        16,
    );
    return aom_variance16x4_c(temp3.0.as_mut_ptr(), 16, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_avg_variance8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_avg_variance8x32_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 264] = [0; 264];
    let mut temp2: [u8; 256] = [0; 256];
    let mut temp3: crate::platform::Aligned16<[u8; 256]> = crate::platform::Aligned16([0; 256]);
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (32 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        32 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_avg_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        8,
        32,
        temp2.as_mut_ptr(),
        8,
    );
    return aom_variance8x32_c(temp3.0.as_mut_ptr(), 8, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_variance8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_variance8x32_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 264] = [0; 264];
    let mut temp2: [u8; 256] = [0; 256];
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (32 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        32 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_variance8x32_c(temp2.as_mut_ptr(), 8, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance8x32_c")]
pub unsafe extern "C-unwind" fn aom_variance8x32_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    variance(a, a_stride, b, b_stride, 8, 32, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (8 * 32) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_avg_variance32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_avg_variance32x8_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 288] = [0; 288];
    let mut temp2: [u8; 256] = [0; 256];
    let mut temp3: crate::platform::Aligned16<[u8; 256]> = crate::platform::Aligned16([0; 256]);
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (8 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        8 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_avg_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        32,
        8,
        temp2.as_mut_ptr(),
        32,
    );
    return aom_variance32x8_c(temp3.0.as_mut_ptr(), 32, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance32x8_c")]
pub unsafe extern "C-unwind" fn aom_variance32x8_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    variance(a, a_stride, b, b_stride, 32, 8, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (32 * 8) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_variance32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_variance32x8_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 288] = [0; 288];
    let mut temp2: [u8; 256] = [0; 256];
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (8 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        8 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_variance32x8_c(temp2.as_mut_ptr(), 32, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_variance16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_variance16x64_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 1040] = [0; 1040];
    let mut temp2: [u8; 1024] = [0; 1024];
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (64 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        64 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_variance16x64_c(temp2.as_mut_ptr(), 16, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance16x64_c")]
pub unsafe extern "C-unwind" fn aom_variance16x64_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    variance(a, a_stride, b, b_stride, 16, 64, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (16 * 64) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_avg_variance16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_avg_variance16x64_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 1040] = [0; 1040];
    let mut temp2: [u8; 1024] = [0; 1024];
    let mut temp3: crate::platform::Aligned16<[u8; 1024]> = crate::platform::Aligned16([0; 1024]);
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (64 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        64 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_avg_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        16,
        64,
        temp2.as_mut_ptr(),
        16,
    );
    return aom_variance16x64_c(temp3.0.as_mut_ptr(), 16, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_avg_variance64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_avg_variance64x16_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 1088] = [0; 1088];
    let mut temp2: [u8; 1024] = [0; 1024];
    let mut temp3: crate::platform::Aligned16<[u8; 1024]> = crate::platform::Aligned16([0; 1024]);
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (16 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        16 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_avg_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        64,
        16,
        temp2.as_mut_ptr(),
        64,
    );
    return aom_variance64x16_c(temp3.0.as_mut_ptr(), 64, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance64x16_c")]
pub unsafe extern "C-unwind" fn aom_variance64x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    variance(a, a_stride, b, b_stride, 64, 16, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (64 * 16) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sub_pixel_variance64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_sub_pixel_variance64x16_c(
    a: *const u8,
    a_stride: i32,
    xoffset: i32,
    yoffset: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 1088] = [0; 1088];
    let mut temp2: [u8; 1024] = [0; 1024];
    var_filter_block2d_bil_first_pass_c(
        a,
        fdata3.as_mut_ptr(),
        a_stride as u32,
        1 as u32,
        (16 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        16 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_variance64x16_c(temp2.as_mut_ptr(), 64, b, b_stride, sse) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_mse16x16_c")]
pub unsafe extern "C-unwind" fn aom_mse16x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    variance(a, a_stride, b, b_stride, 16, 16, sse, &raw mut sum);
    return *sse;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_mse16x8_c")]
pub unsafe extern "C-unwind" fn aom_mse16x8_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    variance(a, a_stride, b, b_stride, 16, 8, sse, &raw mut sum);
    return *sse;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_mse8x16_c")]
pub unsafe extern "C-unwind" fn aom_mse8x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    variance(a, a_stride, b, b_stride, 8, 16, sse, &raw mut sum);
    return *sse;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_mse8x8_c")]
pub unsafe extern "C-unwind" fn aom_mse8x8_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    variance(a, a_stride, b, b_stride, 8, 8, sse, &raw mut sum);
    return *sse;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_comp_avg_pred_c")]
pub unsafe extern "C-unwind" fn aom_comp_avg_pred_c(
    mut comp_pred: *mut u8,
    mut pred: *const u8,
    width: i32,
    height: i32,
    mut ref_0: *const u8,
    ref_stride: i32,
) {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    i = 0;
    while i < height {
        j = 0;
        while j < width {
            let tmp: i32 = *pred.offset(j as isize) as i32 + *ref_0.offset(j as isize) as i32;
            *comp_pred.offset(j as isize) = (tmp + (1 << 1 >> 1) >> 1) as u8;
            j += 1;
        }
        comp_pred = comp_pred.offset(width as isize);
        pred = pred.offset(width as isize);
        ref_0 = ref_0.offset(ref_stride as isize);
        i += 1;
    }
}
unsafe extern "C-unwind" fn highbd_variance64(
    a8: *const u8,
    a_stride: i32,
    b8: *const u8,
    b_stride: i32,
    w: i32,
    h: i32,
    sse: *mut u64,
    sum: *mut i64,
) {
    let mut a: *const u16 = ((a8 as usize) << 1) as *mut u16;
    let mut b: *const u16 = ((b8 as usize) << 1) as *mut u16;
    let mut tsum: i64 = 0 as i64;
    let mut tsse: u64 = 0 as u64;
    let mut i: i32 = 0;
    while i < h {
        let mut lsum: i32 = 0;
        let mut j: i32 = 0;
        while j < w {
            let diff: i32 = *a.offset(j as isize) as i32 - *b.offset(j as isize) as i32;
            lsum = (lsum as i32 + diff) as i32;
            tsse = tsse.wrapping_add((diff * diff) as u32 as u64);
            j += 1;
        }
        tsum += lsum as i64;
        a = a.offset(a_stride as isize);
        b = b.offset(b_stride as isize);
        i += 1;
    }
    *sum = tsum;
    *sse = tsse;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sse_odd_size"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sse_odd_size(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    w: i32,
    h: i32,
) -> u64 {
    let mut sse: u64 = 0;
    let mut sum: i64 = 0;
    highbd_variance64(a, a_stride, b, b_stride, w, h, &raw mut sse, &raw mut sum);
    return sse;
}
unsafe extern "C-unwind" fn highbd_8_variance(
    a8: *const u8,
    a_stride: i32,
    b8: *const u8,
    b_stride: i32,
    w: i32,
    h: i32,
    sse: *mut u32,
    sum: *mut i32,
) {
    let mut sse_long: u64 = 0 as u64;
    let mut sum_long: i64 = 0 as i64;
    highbd_variance64(
        a8,
        a_stride,
        b8,
        b_stride,
        w,
        h,
        &raw mut sse_long,
        &raw mut sum_long,
    );
    *sse = sse_long as u32;
    *sum = sum_long as i32;
}
unsafe extern "C-unwind" fn highbd_10_variance(
    a8: *const u8,
    a_stride: i32,
    b8: *const u8,
    b_stride: i32,
    w: i32,
    h: i32,
    sse: *mut u32,
    sum: *mut i32,
) {
    let mut sse_long: u64 = 0 as u64;
    let mut sum_long: i64 = 0 as i64;
    highbd_variance64(
        a8,
        a_stride,
        b8,
        b_stride,
        w,
        h,
        &raw mut sse_long,
        &raw mut sum_long,
    );
    *sse = (sse_long.wrapping_add((1 << 4 >> 1) as u64) >> 4) as u32;
    *sum = (sum_long + (1 << 2 >> 1) as i64 >> 2) as i32;
}
unsafe extern "C-unwind" fn highbd_12_variance(
    a8: *const u8,
    a_stride: i32,
    b8: *const u8,
    b_stride: i32,
    w: i32,
    h: i32,
    sse: *mut u32,
    sum: *mut i32,
) {
    let mut sse_long: u64 = 0 as u64;
    let mut sum_long: i64 = 0 as i64;
    highbd_variance64(
        a8,
        a_stride,
        b8,
        b_stride,
        w,
        h,
        &raw mut sse_long,
        &raw mut sum_long,
    );
    *sse = (sse_long.wrapping_add((1 << 8 >> 1) as u64) >> 8) as u32;
    *sum = (sum_long + (1 << 4 >> 1) as i64 >> 4) as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_var_filter_block2d_bil_first_pass"
)]
pub unsafe extern "C-unwind" fn aom_highbd_var_filter_block2d_bil_first_pass(
    src_ptr8: *const u8,
    mut output_ptr: *mut u16,
    src_pixels_per_line: u32,
    pixel_step: i32,
    output_height: u32,
    output_width: u32,
    filter: *const u8,
) {
    let mut i: u32 = 0;
    let mut j: u32 = 0;
    let mut src_ptr: *mut u16 = ((src_ptr8 as usize) << 1) as *mut u16;
    i = 0 as u32;
    while i < output_height {
        j = 0 as u32;
        while j < output_width {
            *output_ptr.offset(j as isize) = (*src_ptr.offset(0) as i32 * *filter.offset(0) as i32
                + *src_ptr.offset(pixel_step as isize) as i32 * *filter.offset(1) as i32
                + (1 << 7 >> 1)
                >> 7) as u16;
            src_ptr = src_ptr.offset(1);
            j = j.wrapping_add(1);
        }
        src_ptr = src_ptr.offset(src_pixels_per_line.wrapping_sub(output_width) as isize);
        output_ptr = output_ptr.offset(output_width as isize);
        i = i.wrapping_add(1);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_var_filter_block2d_bil_second_pass"
)]
pub unsafe extern "C-unwind" fn aom_highbd_var_filter_block2d_bil_second_pass(
    mut src_ptr: *const u16,
    mut output_ptr: *mut u16,
    src_pixels_per_line: u32,
    pixel_step: u32,
    output_height: u32,
    output_width: u32,
    filter: *const u8,
) {
    let mut i: u32 = 0;
    let mut j: u32 = 0;
    i = 0 as u32;
    while i < output_height {
        j = 0 as u32;
        while j < output_width {
            *output_ptr.offset(j as isize) = (*src_ptr.offset(0) as i32 * *filter.offset(0) as i32
                + *src_ptr.offset(pixel_step as isize) as i32 * *filter.offset(1) as i32
                + (1 << 7 >> 1)
                >> 7) as u16;
            src_ptr = src_ptr.offset(1);
            j = j.wrapping_add(1);
        }
        src_ptr = src_ptr.offset(src_pixels_per_line.wrapping_sub(output_width) as isize);
        output_ptr = output_ptr.offset(output_width as isize);
        i = i.wrapping_add(1);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance128x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_variance128x128_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_variance(a, a_stride, b, b_stride, 128, 128, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (128 * 128) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance128x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_variance128x128_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_variance(a, a_stride, b, b_stride, 128, 128, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (128 * 128) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance128x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_variance128x128_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_8_variance(a, a_stride, b, b_stride, 128, 128, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (128 * 128) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_avg_variance128x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_avg_variance128x128_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 16512] = [0; 16512];
    let mut temp2: [u16; 16384] = [0; 16384];
    let mut temp3: crate::platform::Aligned16<[u16; 16384]> =
        crate::platform::Aligned16([0; 16384]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (128 + 1) as u32,
        128 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        128 as u32,
        128 as u32,
        128 as u32,
        128 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        128,
        128,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        128,
    );
    return aom_highbd_12_variance128x128_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        128,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_variance128x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_variance128x128_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 16512] = [0; 16512];
    let mut temp2: [u16; 16384] = [0; 16384];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (128 + 1) as u32,
        128 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        128 as u32,
        128 as u32,
        128 as u32,
        128 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_variance128x128_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        128,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_avg_variance128x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_avg_variance128x128_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 16512] = [0; 16512];
    let mut temp2: [u16; 16384] = [0; 16384];
    let mut temp3: crate::platform::Aligned16<[u16; 16384]> =
        crate::platform::Aligned16([0; 16384]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (128 + 1) as u32,
        128 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        128 as u32,
        128 as u32,
        128 as u32,
        128 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        128,
        128,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        128,
    );
    return aom_highbd_10_variance128x128_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        128,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_variance128x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_variance128x128_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 16512] = [0; 16512];
    let mut temp2: [u16; 16384] = [0; 16384];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (128 + 1) as u32,
        128 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        128 as u32,
        128 as u32,
        128 as u32,
        128 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_variance128x128_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        128,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_avg_variance128x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_avg_variance128x128_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 16512] = [0; 16512];
    let mut temp2: [u16; 16384] = [0; 16384];
    let mut temp3: crate::platform::Aligned16<[u16; 16384]> =
        crate::platform::Aligned16([0; 16384]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (128 + 1) as u32,
        128 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        128 as u32,
        128 as u32,
        128 as u32,
        128 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        128,
        128,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        128,
    );
    return aom_highbd_8_variance128x128_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        128,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_variance128x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_variance128x128_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 16512] = [0; 16512];
    let mut temp2: [u16; 16384] = [0; 16384];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (128 + 1) as u32,
        128 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        128 as u32,
        128 as u32,
        128 as u32,
        128 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_variance128x128_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        128,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_variance128x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_variance128x64_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 8320] = [0; 8320];
    let mut temp2: [u16; 8192] = [0; 8192];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (64 + 1) as u32,
        128 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        128 as u32,
        128 as u32,
        64 as u32,
        128 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_variance128x64_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        128,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_avg_variance128x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_avg_variance128x64_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 8320] = [0; 8320];
    let mut temp2: [u16; 8192] = [0; 8192];
    let mut temp3: crate::platform::Aligned16<[u16; 8192]> = crate::platform::Aligned16([0; 8192]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (64 + 1) as u32,
        128 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        128 as u32,
        128 as u32,
        64 as u32,
        128 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        128,
        64,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        128,
    );
    return aom_highbd_8_variance128x64_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        128,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance128x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_variance128x64_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_variance(a, a_stride, b, b_stride, 128, 64, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (128 * 64) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance128x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_variance128x64_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_variance(a, a_stride, b, b_stride, 128, 64, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (128 * 64) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_avg_variance128x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_avg_variance128x64_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 8320] = [0; 8320];
    let mut temp2: [u16; 8192] = [0; 8192];
    let mut temp3: crate::platform::Aligned16<[u16; 8192]> = crate::platform::Aligned16([0; 8192]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (64 + 1) as u32,
        128 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        128 as u32,
        128 as u32,
        64 as u32,
        128 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        128,
        64,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        128,
    );
    return aom_highbd_10_variance128x64_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        128,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_variance128x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_variance128x64_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 8320] = [0; 8320];
    let mut temp2: [u16; 8192] = [0; 8192];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (64 + 1) as u32,
        128 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        128 as u32,
        128 as u32,
        64 as u32,
        128 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_variance128x64_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        128,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_avg_variance128x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_avg_variance128x64_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 8320] = [0; 8320];
    let mut temp2: [u16; 8192] = [0; 8192];
    let mut temp3: crate::platform::Aligned16<[u16; 8192]> = crate::platform::Aligned16([0; 8192]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (64 + 1) as u32,
        128 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        128 as u32,
        128 as u32,
        64 as u32,
        128 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        128,
        64,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        128,
    );
    return aom_highbd_12_variance128x64_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        128,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_variance128x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_variance128x64_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 8320] = [0; 8320];
    let mut temp2: [u16; 8192] = [0; 8192];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (64 + 1) as u32,
        128 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        128 as u32,
        128 as u32,
        64 as u32,
        128 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_variance128x64_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        128,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance128x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_variance128x64_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_8_variance(a, a_stride, b, b_stride, 128, 64, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (128 * 64) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_avg_variance64x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_avg_variance64x128_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 8256] = [0; 8256];
    let mut temp2: [u16; 8192] = [0; 8192];
    let mut temp3: crate::platform::Aligned16<[u16; 8192]> = crate::platform::Aligned16([0; 8192]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (128 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        128 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        64,
        128,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
    );
    return aom_highbd_8_variance64x128_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_variance64x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_variance64x128_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 8256] = [0; 8256];
    let mut temp2: [u16; 8192] = [0; 8192];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (128 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        128 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_variance64x128_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_avg_variance64x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_avg_variance64x128_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 8256] = [0; 8256];
    let mut temp2: [u16; 8192] = [0; 8192];
    let mut temp3: crate::platform::Aligned16<[u16; 8192]> = crate::platform::Aligned16([0; 8192]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (128 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        128 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        64,
        128,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
    );
    return aom_highbd_10_variance64x128_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance64x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_variance64x128_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_variance(a, a_stride, b, b_stride, 64, 128, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (64 * 128) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_variance64x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_variance64x128_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 8256] = [0; 8256];
    let mut temp2: [u16; 8192] = [0; 8192];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (128 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        128 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_variance64x128_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance64x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_variance64x128_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_variance(a, a_stride, b, b_stride, 64, 128, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (64 * 128) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_variance64x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_variance64x128_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 8256] = [0; 8256];
    let mut temp2: [u16; 8192] = [0; 8192];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (128 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        128 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_variance64x128_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_avg_variance64x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_avg_variance64x128_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 8256] = [0; 8256];
    let mut temp2: [u16; 8192] = [0; 8192];
    let mut temp3: crate::platform::Aligned16<[u16; 8192]> = crate::platform::Aligned16([0; 8192]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (128 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        128 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        64,
        128,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
    );
    return aom_highbd_12_variance64x128_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance64x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_variance64x128_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_8_variance(a, a_stride, b, b_stride, 64, 128, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (64 * 128) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_variance64x64_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_variance(a, a_stride, b, b_stride, 64, 64, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (64 * 64) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_variance64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_variance64x64_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 4160] = [0; 4160];
    let mut temp2: [u16; 4096] = [0; 4096];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (64 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        64 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_variance64x64_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_avg_variance64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_avg_variance64x64_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 4160] = [0; 4160];
    let mut temp2: [u16; 4096] = [0; 4096];
    let mut temp3: crate::platform::Aligned16<[u16; 4096]> = crate::platform::Aligned16([0; 4096]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (64 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        64 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        64,
        64,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
    );
    return aom_highbd_8_variance64x64_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_variance64x64_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_8_variance(a, a_stride, b, b_stride, 64, 64, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (64 * 64) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_variance64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_variance64x64_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 4160] = [0; 4160];
    let mut temp2: [u16; 4096] = [0; 4096];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (64 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        64 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_variance64x64_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_avg_variance64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_avg_variance64x64_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 4160] = [0; 4160];
    let mut temp2: [u16; 4096] = [0; 4096];
    let mut temp3: crate::platform::Aligned16<[u16; 4096]> = crate::platform::Aligned16([0; 4096]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (64 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        64 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        64,
        64,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
    );
    return aom_highbd_10_variance64x64_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_variance64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_variance64x64_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 4160] = [0; 4160];
    let mut temp2: [u16; 4096] = [0; 4096];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (64 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        64 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_variance64x64_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_avg_variance64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_avg_variance64x64_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 4160] = [0; 4160];
    let mut temp2: [u16; 4096] = [0; 4096];
    let mut temp3: crate::platform::Aligned16<[u16; 4096]> = crate::platform::Aligned16([0; 4096]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (64 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        64 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        64,
        64,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
    );
    return aom_highbd_12_variance64x64_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_variance64x64_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_variance(a, a_stride, b, b_stride, 64, 64, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (64 * 64) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_variance64x32_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_8_variance(a, a_stride, b, b_stride, 64, 32, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (64 * 32) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_variance64x32_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_variance(a, a_stride, b, b_stride, 64, 32, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (64 * 32) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_variance64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_variance64x32_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 2112] = [0; 2112];
    let mut temp2: [u16; 2048] = [0; 2048];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (32 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        32 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_variance64x32_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_variance64x32_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_variance(a, a_stride, b, b_stride, 64, 32, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (64 * 32) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_variance64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_variance64x32_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 2112] = [0; 2112];
    let mut temp2: [u16; 2048] = [0; 2048];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (32 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        32 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_variance64x32_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_avg_variance64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_avg_variance64x32_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 2112] = [0; 2112];
    let mut temp2: [u16; 2048] = [0; 2048];
    let mut temp3: crate::platform::Aligned16<[u16; 2048]> = crate::platform::Aligned16([0; 2048]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (32 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        32 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        64,
        32,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
    );
    return aom_highbd_10_variance64x32_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_variance64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_variance64x32_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 2112] = [0; 2112];
    let mut temp2: [u16; 2048] = [0; 2048];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (32 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        32 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_variance64x32_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_avg_variance64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_avg_variance64x32_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 2112] = [0; 2112];
    let mut temp2: [u16; 2048] = [0; 2048];
    let mut temp3: crate::platform::Aligned16<[u16; 2048]> = crate::platform::Aligned16([0; 2048]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (32 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        32 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        64,
        32,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
    );
    return aom_highbd_8_variance64x32_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_avg_variance64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_avg_variance64x32_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 2112] = [0; 2112];
    let mut temp2: [u16; 2048] = [0; 2048];
    let mut temp3: crate::platform::Aligned16<[u16; 2048]> = crate::platform::Aligned16([0; 2048]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (32 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        32 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        64,
        32,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
    );
    return aom_highbd_12_variance64x32_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_avg_variance32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_avg_variance32x64_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 2080] = [0; 2080];
    let mut temp2: [u16; 2048] = [0; 2048];
    let mut temp3: crate::platform::Aligned16<[u16; 2048]> = crate::platform::Aligned16([0; 2048]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (64 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        64 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        32,
        64,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
    );
    return aom_highbd_10_variance32x64_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_variance32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_variance32x64_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 2080] = [0; 2080];
    let mut temp2: [u16; 2048] = [0; 2048];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (64 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        64 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_variance32x64_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_variance32x64_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_variance(a, a_stride, b, b_stride, 32, 64, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (32 * 64) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_avg_variance32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_avg_variance32x64_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 2080] = [0; 2080];
    let mut temp2: [u16; 2048] = [0; 2048];
    let mut temp3: crate::platform::Aligned16<[u16; 2048]> = crate::platform::Aligned16([0; 2048]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (64 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        64 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        32,
        64,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
    );
    return aom_highbd_8_variance32x64_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_variance32x64_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_8_variance(a, a_stride, b, b_stride, 32, 64, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (32 * 64) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_variance32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_variance32x64_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 2080] = [0; 2080];
    let mut temp2: [u16; 2048] = [0; 2048];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (64 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        64 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_variance32x64_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_variance32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_variance32x64_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 2080] = [0; 2080];
    let mut temp2: [u16; 2048] = [0; 2048];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (64 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        64 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_variance32x64_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_avg_variance32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_avg_variance32x64_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 2080] = [0; 2080];
    let mut temp2: [u16; 2048] = [0; 2048];
    let mut temp3: crate::platform::Aligned16<[u16; 2048]> = crate::platform::Aligned16([0; 2048]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (64 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        64 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        32,
        64,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
    );
    return aom_highbd_12_variance32x64_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_variance32x64_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_variance(a, a_stride, b, b_stride, 32, 64, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (32 * 64) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_avg_variance32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_avg_variance32x32_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 1056] = [0; 1056];
    let mut temp2: [u16; 1024] = [0; 1024];
    let mut temp3: crate::platform::Aligned16<[u16; 1024]> = crate::platform::Aligned16([0; 1024]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (32 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        32 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        32,
        32,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
    );
    return aom_highbd_10_variance32x32_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_avg_variance32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_avg_variance32x32_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 1056] = [0; 1056];
    let mut temp2: [u16; 1024] = [0; 1024];
    let mut temp3: crate::platform::Aligned16<[u16; 1024]> = crate::platform::Aligned16([0; 1024]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (32 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        32 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        32,
        32,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
    );
    return aom_highbd_12_variance32x32_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_variance32x32_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_variance(a, a_stride, b, b_stride, 32, 32, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (32 * 32) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_avg_variance32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_avg_variance32x32_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 1056] = [0; 1056];
    let mut temp2: [u16; 1024] = [0; 1024];
    let mut temp3: crate::platform::Aligned16<[u16; 1024]> = crate::platform::Aligned16([0; 1024]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (32 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        32 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        32,
        32,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
    );
    return aom_highbd_8_variance32x32_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_variance32x32_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_variance(a, a_stride, b, b_stride, 32, 32, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (32 * 32) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_variance32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_variance32x32_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 1056] = [0; 1056];
    let mut temp2: [u16; 1024] = [0; 1024];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (32 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        32 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_variance32x32_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_variance32x32_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_8_variance(a, a_stride, b, b_stride, 32, 32, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (32 * 32) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_variance32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_variance32x32_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 1056] = [0; 1056];
    let mut temp2: [u16; 1024] = [0; 1024];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (32 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        32 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_variance32x32_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_variance32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_variance32x32_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 1056] = [0; 1056];
    let mut temp2: [u16; 1024] = [0; 1024];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (32 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        32 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_variance32x32_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_variance32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_variance32x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 544] = [0; 544];
    let mut temp2: [u16; 512] = [0; 512];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        16 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_variance32x16_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_avg_variance32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_avg_variance32x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 544] = [0; 544];
    let mut temp2: [u16; 512] = [0; 512];
    let mut temp3: crate::platform::Aligned16<[u16; 512]> = crate::platform::Aligned16([0; 512]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        16 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        32,
        16,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
    );
    return aom_highbd_8_variance32x16_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_avg_variance32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_avg_variance32x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 544] = [0; 544];
    let mut temp2: [u16; 512] = [0; 512];
    let mut temp3: crate::platform::Aligned16<[u16; 512]> = crate::platform::Aligned16([0; 512]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        16 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        32,
        16,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
    );
    return aom_highbd_12_variance32x16_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_variance32x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_variance(a, a_stride, b, b_stride, 32, 16, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (32 * 16) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_variance32x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_8_variance(a, a_stride, b, b_stride, 32, 16, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (32 * 16) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_variance32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_variance32x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 544] = [0; 544];
    let mut temp2: [u16; 512] = [0; 512];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        16 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_variance32x16_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_variance32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_variance32x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 544] = [0; 544];
    let mut temp2: [u16; 512] = [0; 512];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        16 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_variance32x16_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_variance32x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_variance(a, a_stride, b, b_stride, 32, 16, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (32 * 16) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_avg_variance32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_avg_variance32x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 544] = [0; 544];
    let mut temp2: [u16; 512] = [0; 512];
    let mut temp3: crate::platform::Aligned16<[u16; 512]> = crate::platform::Aligned16([0; 512]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        16 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        32,
        16,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
    );
    return aom_highbd_10_variance32x16_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_variance16x32_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_variance(a, a_stride, b, b_stride, 16, 32, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (16 * 32) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_variance16x32_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_variance(a, a_stride, b, b_stride, 16, 32, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (16 * 32) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_avg_variance16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_avg_variance16x32_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 528] = [0; 528];
    let mut temp2: [u16; 512] = [0; 512];
    let mut temp3: crate::platform::Aligned16<[u16; 512]> = crate::platform::Aligned16([0; 512]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (32 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        32 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        16,
        32,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
    );
    return aom_highbd_10_variance16x32_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_avg_variance16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_avg_variance16x32_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 528] = [0; 528];
    let mut temp2: [u16; 512] = [0; 512];
    let mut temp3: crate::platform::Aligned16<[u16; 512]> = crate::platform::Aligned16([0; 512]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (32 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        32 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        16,
        32,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
    );
    return aom_highbd_8_variance16x32_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_variance16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_variance16x32_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 528] = [0; 528];
    let mut temp2: [u16; 512] = [0; 512];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (32 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        32 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_variance16x32_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_variance16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_variance16x32_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 528] = [0; 528];
    let mut temp2: [u16; 512] = [0; 512];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (32 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        32 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_variance16x32_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_variance16x32_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_8_variance(a, a_stride, b, b_stride, 16, 32, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (16 * 32) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_variance16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_variance16x32_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 528] = [0; 528];
    let mut temp2: [u16; 512] = [0; 512];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (32 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        32 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_variance16x32_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_avg_variance16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_avg_variance16x32_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 528] = [0; 528];
    let mut temp2: [u16; 512] = [0; 512];
    let mut temp3: crate::platform::Aligned16<[u16; 512]> = crate::platform::Aligned16([0; 512]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (32 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        32 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        16,
        32,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
    );
    return aom_highbd_12_variance16x32_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_variance16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_variance16x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 272] = [0; 272];
    let mut temp2: [u16; 256] = [0; 256];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        16 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_variance16x16_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_variance16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_variance16x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 272] = [0; 272];
    let mut temp2: [u16; 256] = [0; 256];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        16 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_variance16x16_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_avg_variance16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_avg_variance16x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 272] = [0; 272];
    let mut temp2: [u16; 256] = [0; 256];
    let mut temp3: crate::platform::Aligned16<[u16; 256]> = crate::platform::Aligned16([0; 256]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        16 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        16,
        16,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
    );
    return aom_highbd_8_variance16x16_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_variance16x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_variance(a, a_stride, b, b_stride, 16, 16, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (16 * 16) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_variance16x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_8_variance(a, a_stride, b, b_stride, 16, 16, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (16 * 16) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_variance16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_variance16x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 272] = [0; 272];
    let mut temp2: [u16; 256] = [0; 256];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        16 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_variance16x16_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_avg_variance16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_avg_variance16x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 272] = [0; 272];
    let mut temp2: [u16; 256] = [0; 256];
    let mut temp3: crate::platform::Aligned16<[u16; 256]> = crate::platform::Aligned16([0; 256]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        16 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        16,
        16,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
    );
    return aom_highbd_12_variance16x16_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_avg_variance16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_avg_variance16x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 272] = [0; 272];
    let mut temp2: [u16; 256] = [0; 256];
    let mut temp3: crate::platform::Aligned16<[u16; 256]> = crate::platform::Aligned16([0; 256]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        16 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        16,
        16,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
    );
    return aom_highbd_10_variance16x16_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_variance16x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_variance(a, a_stride, b, b_stride, 16, 16, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (16 * 16) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_variance16x8_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_8_variance(a, a_stride, b, b_stride, 16, 8, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (16 * 8) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_variance16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_variance16x8_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 144] = [0; 144];
    let mut temp2: [u16; 128] = [0; 128];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (8 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        8 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_variance16x8_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_variance16x8_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_variance(a, a_stride, b, b_stride, 16, 8, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (16 * 8) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_avg_variance16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_avg_variance16x8_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 144] = [0; 144];
    let mut temp2: [u16; 128] = [0; 128];
    let mut temp3: crate::platform::Aligned16<[u16; 128]> = crate::platform::Aligned16([0; 128]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (8 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        8 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        16,
        8,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
    );
    return aom_highbd_10_variance16x8_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_avg_variance16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_avg_variance16x8_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 144] = [0; 144];
    let mut temp2: [u16; 128] = [0; 128];
    let mut temp3: crate::platform::Aligned16<[u16; 128]> = crate::platform::Aligned16([0; 128]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (8 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        8 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        16,
        8,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
    );
    return aom_highbd_12_variance16x8_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_avg_variance16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_avg_variance16x8_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 144] = [0; 144];
    let mut temp2: [u16; 128] = [0; 128];
    let mut temp3: crate::platform::Aligned16<[u16; 128]> = crate::platform::Aligned16([0; 128]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (8 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        8 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        16,
        8,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
    );
    return aom_highbd_8_variance16x8_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_variance16x8_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_variance(a, a_stride, b, b_stride, 16, 8, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (16 * 8) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_variance16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_variance16x8_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 144] = [0; 144];
    let mut temp2: [u16; 128] = [0; 128];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (8 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        8 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_variance16x8_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_variance16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_variance16x8_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 144] = [0; 144];
    let mut temp2: [u16; 128] = [0; 128];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (8 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        8 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_variance16x8_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_variance8x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_variance(a, a_stride, b, b_stride, 8, 16, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (8 * 16) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_variance8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_variance8x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 136] = [0; 136];
    let mut temp2: [u16; 128] = [0; 128];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        16 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_variance8x16_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_variance8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_variance8x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 136] = [0; 136];
    let mut temp2: [u16; 128] = [0; 128];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        16 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_variance8x16_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_avg_variance8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_avg_variance8x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 136] = [0; 136];
    let mut temp2: [u16; 128] = [0; 128];
    let mut temp3: crate::platform::Aligned16<[u16; 128]> = crate::platform::Aligned16([0; 128]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        16 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        8,
        16,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
    );
    return aom_highbd_12_variance8x16_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_variance8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_variance8x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 136] = [0; 136];
    let mut temp2: [u16; 128] = [0; 128];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        16 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_variance8x16_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_avg_variance8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_avg_variance8x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 136] = [0; 136];
    let mut temp2: [u16; 128] = [0; 128];
    let mut temp3: crate::platform::Aligned16<[u16; 128]> = crate::platform::Aligned16([0; 128]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        16 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        8,
        16,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
    );
    return aom_highbd_10_variance8x16_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_variance8x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_variance(a, a_stride, b, b_stride, 8, 16, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (8 * 16) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_variance8x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_8_variance(a, a_stride, b, b_stride, 8, 16, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (8 * 16) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_avg_variance8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_avg_variance8x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 136] = [0; 136];
    let mut temp2: [u16; 128] = [0; 128];
    let mut temp3: crate::platform::Aligned16<[u16; 128]> = crate::platform::Aligned16([0; 128]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        16 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        8,
        16,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
    );
    return aom_highbd_8_variance8x16_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_variance8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_variance8x8_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 72] = [0; 72];
    let mut temp2: [u16; 64] = [0; 64];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (8 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        8 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_variance8x8_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_variance8x8_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_8_variance(a, a_stride, b, b_stride, 8, 8, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (8 * 8) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_avg_variance8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_avg_variance8x8_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 72] = [0; 72];
    let mut temp2: [u16; 64] = [0; 64];
    let mut temp3: crate::platform::Aligned16<[u16; 64]> = crate::platform::Aligned16([0; 64]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (8 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        8 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        8,
        8,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
    );
    return aom_highbd_12_variance8x8_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_variance8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_variance8x8_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 72] = [0; 72];
    let mut temp2: [u16; 64] = [0; 64];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (8 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        8 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_variance8x8_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_variance8x8_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_variance(a, a_stride, b, b_stride, 8, 8, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (8 * 8) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_avg_variance8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_avg_variance8x8_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 72] = [0; 72];
    let mut temp2: [u16; 64] = [0; 64];
    let mut temp3: crate::platform::Aligned16<[u16; 64]> = crate::platform::Aligned16([0; 64]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (8 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        8 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        8,
        8,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
    );
    return aom_highbd_10_variance8x8_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_variance8x8_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_variance(a, a_stride, b, b_stride, 8, 8, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (8 * 8) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_avg_variance8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_avg_variance8x8_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 72] = [0; 72];
    let mut temp2: [u16; 64] = [0; 64];
    let mut temp3: crate::platform::Aligned16<[u16; 64]> = crate::platform::Aligned16([0; 64]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (8 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        8 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        8,
        8,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
    );
    return aom_highbd_8_variance8x8_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_variance8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_variance8x8_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 72] = [0; 72];
    let mut temp2: [u16; 64] = [0; 64];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (8 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        8 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_variance8x8_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_variance8x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_variance8x4_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 40] = [0; 40];
    let mut temp2: [u16; 32] = [0; 32];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (4 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        4 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_variance8x4_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_avg_variance8x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_avg_variance8x4_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 40] = [0; 40];
    let mut temp2: [u16; 32] = [0; 32];
    let mut temp3: crate::platform::Aligned16<[u16; 32]> = crate::platform::Aligned16([0; 32]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (4 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        4 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        8,
        4,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
    );
    return aom_highbd_12_variance8x4_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance8x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_variance8x4_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_variance(a, a_stride, b, b_stride, 8, 4, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (8 * 4) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_variance8x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_variance8x4_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 40] = [0; 40];
    let mut temp2: [u16; 32] = [0; 32];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (4 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        4 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_variance8x4_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance8x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_variance8x4_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_8_variance(a, a_stride, b, b_stride, 8, 4, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (8 * 4) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_variance8x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_variance8x4_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 40] = [0; 40];
    let mut temp2: [u16; 32] = [0; 32];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (4 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        4 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_variance8x4_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_avg_variance8x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_avg_variance8x4_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 40] = [0; 40];
    let mut temp2: [u16; 32] = [0; 32];
    let mut temp3: crate::platform::Aligned16<[u16; 32]> = crate::platform::Aligned16([0; 32]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (4 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        4 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        8,
        4,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
    );
    return aom_highbd_8_variance8x4_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance8x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_variance8x4_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_variance(a, a_stride, b, b_stride, 8, 4, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (8 * 4) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_avg_variance8x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_avg_variance8x4_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 40] = [0; 40];
    let mut temp2: [u16; 32] = [0; 32];
    let mut temp3: crate::platform::Aligned16<[u16; 32]> = crate::platform::Aligned16([0; 32]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (4 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        4 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        8,
        4,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
    );
    return aom_highbd_10_variance8x4_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance4x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_variance4x8_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_8_variance(a, a_stride, b, b_stride, 4, 8, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (4 * 8) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_variance4x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_variance4x8_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 36] = [0; 36];
    let mut temp2: [u16; 32] = [0; 32];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (8 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        8 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_variance4x8_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_variance4x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_variance4x8_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 36] = [0; 36];
    let mut temp2: [u16; 32] = [0; 32];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (8 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        8 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_variance4x8_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_avg_variance4x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_avg_variance4x8_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 36] = [0; 36];
    let mut temp2: [u16; 32] = [0; 32];
    let mut temp3: crate::platform::Aligned16<[u16; 32]> = crate::platform::Aligned16([0; 32]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (8 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        8 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        4,
        8,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
    );
    return aom_highbd_12_variance4x8_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance4x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_variance4x8_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_variance(a, a_stride, b, b_stride, 4, 8, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (4 * 8) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_variance4x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_variance4x8_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 36] = [0; 36];
    let mut temp2: [u16; 32] = [0; 32];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (8 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        8 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_variance4x8_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_avg_variance4x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_avg_variance4x8_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 36] = [0; 36];
    let mut temp2: [u16; 32] = [0; 32];
    let mut temp3: crate::platform::Aligned16<[u16; 32]> = crate::platform::Aligned16([0; 32]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (8 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        8 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        4,
        8,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
    );
    return aom_highbd_10_variance4x8_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_avg_variance4x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_avg_variance4x8_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 36] = [0; 36];
    let mut temp2: [u16; 32] = [0; 32];
    let mut temp3: crate::platform::Aligned16<[u16; 32]> = crate::platform::Aligned16([0; 32]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (8 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        8 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        4,
        8,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
    );
    return aom_highbd_8_variance4x8_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance4x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_variance4x8_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_variance(a, a_stride, b, b_stride, 4, 8, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (4 * 8) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance4x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_variance4x4_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_variance(a, a_stride, b, b_stride, 4, 4, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (4 * 4) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_avg_variance4x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_avg_variance4x4_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 20] = [0; 20];
    let mut temp2: [u16; 16] = [0; 16];
    let mut temp3: crate::platform::Aligned16<[u16; 16]> = crate::platform::Aligned16([0; 16]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (4 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        4 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        4,
        4,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
    );
    return aom_highbd_12_variance4x4_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_variance4x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_variance4x4_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 20] = [0; 20];
    let mut temp2: [u16; 16] = [0; 16];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (4 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        4 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_variance4x4_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_variance4x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_variance4x4_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 20] = [0; 20];
    let mut temp2: [u16; 16] = [0; 16];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (4 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        4 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_variance4x4_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance4x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_variance4x4_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_8_variance(a, a_stride, b, b_stride, 4, 4, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (4 * 4) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_avg_variance4x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_avg_variance4x4_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 20] = [0; 20];
    let mut temp2: [u16; 16] = [0; 16];
    let mut temp3: crate::platform::Aligned16<[u16; 16]> = crate::platform::Aligned16([0; 16]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (4 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        4 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        4,
        4,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
    );
    return aom_highbd_8_variance4x4_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance4x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_variance4x4_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_variance(a, a_stride, b, b_stride, 4, 4, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (4 * 4) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_avg_variance4x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_avg_variance4x4_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 20] = [0; 20];
    let mut temp2: [u16; 16] = [0; 16];
    let mut temp3: crate::platform::Aligned16<[u16; 16]> = crate::platform::Aligned16([0; 16]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (4 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        4 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        4,
        4,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
    );
    return aom_highbd_10_variance4x4_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_variance4x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_variance4x4_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 20] = [0; 20];
    let mut temp2: [u16; 16] = [0; 16];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (4 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        4 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_variance4x4_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_variance4x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_variance(a, a_stride, b, b_stride, 4, 16, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (4 * 16) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_avg_variance4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_avg_variance4x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 68] = [0; 68];
    let mut temp2: [u16; 64] = [0; 64];
    let mut temp3: crate::platform::Aligned16<[u16; 64]> = crate::platform::Aligned16([0; 64]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        16 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        4,
        16,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
    );
    return aom_highbd_10_variance4x16_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_variance4x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_variance(a, a_stride, b, b_stride, 4, 16, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (4 * 16) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_avg_variance4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_avg_variance4x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 68] = [0; 68];
    let mut temp2: [u16; 64] = [0; 64];
    let mut temp3: crate::platform::Aligned16<[u16; 64]> = crate::platform::Aligned16([0; 64]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        16 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        4,
        16,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
    );
    return aom_highbd_12_variance4x16_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_variance4x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_8_variance(a, a_stride, b, b_stride, 4, 16, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (4 * 16) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_variance4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_variance4x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 68] = [0; 68];
    let mut temp2: [u16; 64] = [0; 64];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        16 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_variance4x16_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_avg_variance4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_avg_variance4x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 68] = [0; 68];
    let mut temp2: [u16; 64] = [0; 64];
    let mut temp3: crate::platform::Aligned16<[u16; 64]> = crate::platform::Aligned16([0; 64]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        16 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        4,
        16,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
    );
    return aom_highbd_8_variance4x16_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_variance4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_variance4x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 68] = [0; 68];
    let mut temp2: [u16; 64] = [0; 64];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        16 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_variance4x16_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_variance4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_variance4x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 68] = [0; 68];
    let mut temp2: [u16; 64] = [0; 64];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        16 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_variance4x16_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_variance16x4_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_variance(a, a_stride, b, b_stride, 16, 4, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (16 * 4) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_variance16x4_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_8_variance(a, a_stride, b, b_stride, 16, 4, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (16 * 4) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_variance16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_variance16x4_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 80] = [0; 80];
    let mut temp2: [u16; 64] = [0; 64];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (4 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        4 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_variance16x4_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_avg_variance16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_avg_variance16x4_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 80] = [0; 80];
    let mut temp2: [u16; 64] = [0; 64];
    let mut temp3: crate::platform::Aligned16<[u16; 64]> = crate::platform::Aligned16([0; 64]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (4 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        4 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        16,
        4,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
    );
    return aom_highbd_10_variance16x4_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_avg_variance16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_avg_variance16x4_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 80] = [0; 80];
    let mut temp2: [u16; 64] = [0; 64];
    let mut temp3: crate::platform::Aligned16<[u16; 64]> = crate::platform::Aligned16([0; 64]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (4 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        4 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        16,
        4,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
    );
    return aom_highbd_8_variance16x4_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_variance16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_variance16x4_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 80] = [0; 80];
    let mut temp2: [u16; 64] = [0; 64];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (4 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        4 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_variance16x4_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_variance16x4_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_variance(a, a_stride, b, b_stride, 16, 4, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (16 * 4) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_avg_variance16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_avg_variance16x4_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 80] = [0; 80];
    let mut temp2: [u16; 64] = [0; 64];
    let mut temp3: crate::platform::Aligned16<[u16; 64]> = crate::platform::Aligned16([0; 64]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (4 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        4 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        16,
        4,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
    );
    return aom_highbd_12_variance16x4_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_variance16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_variance16x4_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 80] = [0; 80];
    let mut temp2: [u16; 64] = [0; 64];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (4 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        4 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_variance16x4_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_variance8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_variance8x32_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 264] = [0; 264];
    let mut temp2: [u16; 256] = [0; 256];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (32 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        32 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_variance8x32_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_variance8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_variance8x32_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 264] = [0; 264];
    let mut temp2: [u16; 256] = [0; 256];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (32 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        32 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_variance8x32_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_variance8x32_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_variance(a, a_stride, b, b_stride, 8, 32, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (8 * 32) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_avg_variance8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_avg_variance8x32_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 264] = [0; 264];
    let mut temp2: [u16; 256] = [0; 256];
    let mut temp3: crate::platform::Aligned16<[u16; 256]> = crate::platform::Aligned16([0; 256]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (32 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        32 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        8,
        32,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
    );
    return aom_highbd_12_variance8x32_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_avg_variance8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_avg_variance8x32_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 264] = [0; 264];
    let mut temp2: [u16; 256] = [0; 256];
    let mut temp3: crate::platform::Aligned16<[u16; 256]> = crate::platform::Aligned16([0; 256]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (32 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        32 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        8,
        32,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
    );
    return aom_highbd_8_variance8x32_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_variance8x32_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_8_variance(a, a_stride, b, b_stride, 8, 32, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (8 * 32) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_variance8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_variance8x32_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 264] = [0; 264];
    let mut temp2: [u16; 256] = [0; 256];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (32 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        32 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_variance8x32_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_variance8x32_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_variance(a, a_stride, b, b_stride, 8, 32, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (8 * 32) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_avg_variance8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_avg_variance8x32_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 264] = [0; 264];
    let mut temp2: [u16; 256] = [0; 256];
    let mut temp3: crate::platform::Aligned16<[u16; 256]> = crate::platform::Aligned16([0; 256]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (32 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        32 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        8,
        32,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
    );
    return aom_highbd_10_variance8x32_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_variance32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_variance32x8_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 288] = [0; 288];
    let mut temp2: [u16; 256] = [0; 256];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (8 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        8 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_variance32x8_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_avg_variance32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_avg_variance32x8_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 288] = [0; 288];
    let mut temp2: [u16; 256] = [0; 256];
    let mut temp3: crate::platform::Aligned16<[u16; 256]> = crate::platform::Aligned16([0; 256]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (8 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        8 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        32,
        8,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
    );
    return aom_highbd_12_variance32x8_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_variance32x8_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_8_variance(a, a_stride, b, b_stride, 32, 8, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (32 * 8) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_avg_variance32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_avg_variance32x8_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 288] = [0; 288];
    let mut temp2: [u16; 256] = [0; 256];
    let mut temp3: crate::platform::Aligned16<[u16; 256]> = crate::platform::Aligned16([0; 256]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (8 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        8 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        32,
        8,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
    );
    return aom_highbd_10_variance32x8_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_variance32x8_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_variance(a, a_stride, b, b_stride, 32, 8, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (32 * 8) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_variance32x8_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_variance(a, a_stride, b, b_stride, 32, 8, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (32 * 8) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_avg_variance32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_avg_variance32x8_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 288] = [0; 288];
    let mut temp2: [u16; 256] = [0; 256];
    let mut temp3: crate::platform::Aligned16<[u16; 256]> = crate::platform::Aligned16([0; 256]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (8 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        8 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        32,
        8,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
    );
    return aom_highbd_8_variance32x8_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_variance32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_variance32x8_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 288] = [0; 288];
    let mut temp2: [u16; 256] = [0; 256];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (8 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        8 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_variance32x8_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_variance32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_variance32x8_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 288] = [0; 288];
    let mut temp2: [u16; 256] = [0; 256];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (8 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        8 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_variance32x8_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_avg_variance16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_avg_variance16x64_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 1040] = [0; 1040];
    let mut temp2: [u16; 1024] = [0; 1024];
    let mut temp3: crate::platform::Aligned16<[u16; 1024]> = crate::platform::Aligned16([0; 1024]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (64 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        64 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        16,
        64,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
    );
    return aom_highbd_10_variance16x64_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_variance16x64_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_variance(a, a_stride, b, b_stride, 16, 64, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (16 * 64) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_variance16x64_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_8_variance(a, a_stride, b, b_stride, 16, 64, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (16 * 64) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_variance16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_variance16x64_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 1040] = [0; 1040];
    let mut temp2: [u16; 1024] = [0; 1024];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (64 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        64 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_variance16x64_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_avg_variance16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_avg_variance16x64_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 1040] = [0; 1040];
    let mut temp2: [u16; 1024] = [0; 1024];
    let mut temp3: crate::platform::Aligned16<[u16; 1024]> = crate::platform::Aligned16([0; 1024]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (64 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        64 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        16,
        64,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
    );
    return aom_highbd_8_variance16x64_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_avg_variance16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_avg_variance16x64_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 1040] = [0; 1040];
    let mut temp2: [u16; 1024] = [0; 1024];
    let mut temp3: crate::platform::Aligned16<[u16; 1024]> = crate::platform::Aligned16([0; 1024]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (64 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        64 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        16,
        64,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
    );
    return aom_highbd_12_variance16x64_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_variance16x64_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_variance(a, a_stride, b, b_stride, 16, 64, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (16 * 64) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_variance16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_variance16x64_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 1040] = [0; 1040];
    let mut temp2: [u16; 1024] = [0; 1024];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (64 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        64 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_variance16x64_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_variance16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_variance16x64_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 1040] = [0; 1040];
    let mut temp2: [u16; 1024] = [0; 1024];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (64 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        64 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_variance16x64_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_variance64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_variance64x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 1088] = [0; 1088];
    let mut temp2: [u16; 1024] = [0; 1024];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        16 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_variance64x16_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_avg_variance64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_avg_variance64x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 1088] = [0; 1088];
    let mut temp2: [u16; 1024] = [0; 1024];
    let mut temp3: crate::platform::Aligned16<[u16; 1024]> = crate::platform::Aligned16([0; 1024]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        16 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        64,
        16,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
    );
    return aom_highbd_12_variance64x16_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_sub_pixel_avg_variance64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_sub_pixel_avg_variance64x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 1088] = [0; 1088];
    let mut temp2: [u16; 1024] = [0; 1024];
    let mut temp3: crate::platform::Aligned16<[u16; 1024]> = crate::platform::Aligned16([0; 1024]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        16 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        64,
        16,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
    );
    return aom_highbd_10_variance64x16_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_variance64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_variance64x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 1088] = [0; 1088];
    let mut temp2: [u16; 1024] = [0; 1024];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        16 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_variance64x16_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_variance64x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_variance(a, a_stride, b, b_stride, 64, 16, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (64 * 16) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_sub_pixel_avg_variance64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_sub_pixel_avg_variance64x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
    second_pred: *const u8,
) -> u32 {
    let mut fdata3: [u16; 1088] = [0; 1088];
    let mut temp2: [u16; 1024] = [0; 1024];
    let mut temp3: crate::platform::Aligned16<[u16; 1024]> = crate::platform::Aligned16([0; 1024]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        16 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_avg_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        64,
        16,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
    );
    return aom_highbd_8_variance64x16_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_variance64x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_variance(a, a_stride, b, b_stride, 64, 16, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (64 * 16) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_sub_pixel_variance64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_sub_pixel_variance64x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    dst: *const u8,
    dst_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 1088] = [0; 1088];
    let mut temp2: [u16; 1024] = [0; 1024];
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        16 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_variance64x16_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        dst,
        dst_stride,
        sse,
    ) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_variance64x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_8_variance(a, a_stride, b, b_stride, 64, 16, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (64 * 16) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_mse16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_mse16x16_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_12_variance(
        src,
        src_stride,
        ref_0,
        ref_stride,
        16,
        16,
        sse,
        &raw mut sum,
    );
    return *sse;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_mse16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_mse16x16_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_10_variance(
        src,
        src_stride,
        ref_0,
        ref_stride,
        16,
        16,
        sse,
        &raw mut sum,
    );
    return *sse;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_mse16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_mse16x16_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_8_variance(
        src,
        src_stride,
        ref_0,
        ref_stride,
        16,
        16,
        sse,
        &raw mut sum,
    );
    return *sse;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_mse16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_mse16x8_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_12_variance(src, src_stride, ref_0, ref_stride, 16, 8, sse, &raw mut sum);
    return *sse;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_mse16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_mse16x8_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_10_variance(src, src_stride, ref_0, ref_stride, 16, 8, sse, &raw mut sum);
    return *sse;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_mse16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_mse16x8_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_8_variance(src, src_stride, ref_0, ref_stride, 16, 8, sse, &raw mut sum);
    return *sse;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_mse8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_mse8x16_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_12_variance(src, src_stride, ref_0, ref_stride, 8, 16, sse, &raw mut sum);
    return *sse;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_mse8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_mse8x16_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_8_variance(src, src_stride, ref_0, ref_stride, 8, 16, sse, &raw mut sum);
    return *sse;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_mse8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_mse8x16_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_10_variance(src, src_stride, ref_0, ref_stride, 8, 16, sse, &raw mut sum);
    return *sse;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_highbd_8_mse8x8_c")]
pub unsafe extern "C-unwind" fn aom_highbd_8_mse8x8_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_8_variance(src, src_stride, ref_0, ref_stride, 8, 8, sse, &raw mut sum);
    return *sse;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_mse8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_mse8x8_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_12_variance(src, src_stride, ref_0, ref_stride, 8, 8, sse, &raw mut sum);
    return *sse;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_mse8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_mse8x8_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_10_variance(src, src_stride, ref_0, ref_stride, 8, 8, sse, &raw mut sum);
    return *sse;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_comp_avg_pred_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_comp_avg_pred_c(
    comp_pred8: *mut u8,
    pred8: *const u8,
    width: i32,
    height: i32,
    ref8: *const u8,
    ref_stride: i32,
) {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let mut pred: *mut u16 = ((pred8 as usize) << 1) as *mut u16;
    let mut ref_0: *mut u16 = ((ref8 as usize) << 1) as *mut u16;
    let mut comp_pred: *mut u16 = ((comp_pred8 as usize) << 1) as *mut u16;
    i = 0;
    while i < height {
        j = 0;
        while j < width {
            let tmp: i32 = *pred.offset(j as isize) as i32 + *ref_0.offset(j as isize) as i32;
            *comp_pred.offset(j as isize) = (tmp + (1 << 1 >> 1) >> 1) as u16;
            j += 1;
        }
        comp_pred = comp_pred.offset(width as isize);
        pred = pred.offset(width as isize);
        ref_0 = ref_0.offset(ref_stride as isize);
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_comp_mask_pred_c")]
pub unsafe extern "C-unwind" fn aom_comp_mask_pred_c(
    mut comp_pred: *mut u8,
    pred: *const u8,
    width: i32,
    height: i32,
    ref_0: *const u8,
    ref_stride: i32,
    mut mask: *const u8,
    mask_stride: i32,
    invert_mask: i32,
) {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let mut src0: *const u8 = if invert_mask != 0 { pred } else { ref_0 };
    let mut src1: *const u8 = if invert_mask != 0 { ref_0 } else { pred };
    let stride0: i32 = if invert_mask != 0 { width } else { ref_stride };
    let stride1: i32 = if invert_mask != 0 { ref_stride } else { width };
    i = 0;
    while i < height {
        j = 0;
        while j < width {
            *comp_pred.offset(j as isize) = (*mask.offset(j as isize) as i32
                * *src0.offset(j as isize) as i32
                + ((1 << 6) - *mask.offset(j as isize) as i32) * *src1.offset(j as isize) as i32
                + (1 << 6 >> 1)
                >> 6) as u8;
            j += 1;
        }
        comp_pred = comp_pred.offset(width as isize);
        src0 = src0.offset(stride0 as isize);
        src1 = src1.offset(stride1 as isize);
        mask = mask.offset(mask_stride as isize);
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_masked_sub_pixel_variance4x4_c"
)]
pub unsafe extern "C-unwind" fn aom_masked_sub_pixel_variance4x4_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 20] = [0; 20];
    let mut temp2: [u8; 16] = [0; 16];
    let mut temp3: crate::platform::Aligned16<[u8; 16]> = crate::platform::Aligned16([0; 16]);
    var_filter_block2d_bil_first_pass_c(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1 as u32,
        (4 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        4 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_mask_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        4,
        4,
        temp2.as_mut_ptr(),
        4,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_variance4x4_c(temp3.0.as_mut_ptr(), 4, ref_0, ref_stride, sse as *mut u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_masked_sub_pixel_variance4x8_c"
)]
pub unsafe extern "C-unwind" fn aom_masked_sub_pixel_variance4x8_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 36] = [0; 36];
    let mut temp2: [u8; 32] = [0; 32];
    let mut temp3: crate::platform::Aligned16<[u8; 32]> = crate::platform::Aligned16([0; 32]);
    var_filter_block2d_bil_first_pass_c(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1 as u32,
        (8 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        8 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_mask_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        4,
        8,
        temp2.as_mut_ptr(),
        4,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_variance4x8_c(temp3.0.as_mut_ptr(), 4, ref_0, ref_stride, sse as *mut u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_masked_sub_pixel_variance8x4_c"
)]
pub unsafe extern "C-unwind" fn aom_masked_sub_pixel_variance8x4_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 40] = [0; 40];
    let mut temp2: [u8; 32] = [0; 32];
    let mut temp3: crate::platform::Aligned16<[u8; 32]> = crate::platform::Aligned16([0; 32]);
    var_filter_block2d_bil_first_pass_c(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1 as u32,
        (4 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        4 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_mask_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        8,
        4,
        temp2.as_mut_ptr(),
        8,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_variance8x4_c(temp3.0.as_mut_ptr(), 8, ref_0, ref_stride, sse as *mut u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_masked_sub_pixel_variance8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_masked_sub_pixel_variance8x8_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 72] = [0; 72];
    let mut temp2: [u8; 64] = [0; 64];
    let mut temp3: crate::platform::Aligned16<[u8; 64]> = crate::platform::Aligned16([0; 64]);
    var_filter_block2d_bil_first_pass_c(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1 as u32,
        (8 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        8 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_mask_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        8,
        8,
        temp2.as_mut_ptr(),
        8,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_variance8x8_c(temp3.0.as_mut_ptr(), 8, ref_0, ref_stride, sse as *mut u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_masked_sub_pixel_variance8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_masked_sub_pixel_variance8x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 136] = [0; 136];
    let mut temp2: [u8; 128] = [0; 128];
    let mut temp3: crate::platform::Aligned16<[u8; 128]> = crate::platform::Aligned16([0; 128]);
    var_filter_block2d_bil_first_pass_c(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1 as u32,
        (16 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        16 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_mask_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        8,
        16,
        temp2.as_mut_ptr(),
        8,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_variance8x16_c(temp3.0.as_mut_ptr(), 8, ref_0, ref_stride, sse as *mut u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_masked_sub_pixel_variance16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_masked_sub_pixel_variance16x8_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 144] = [0; 144];
    let mut temp2: [u8; 128] = [0; 128];
    let mut temp3: crate::platform::Aligned16<[u8; 128]> = crate::platform::Aligned16([0; 128]);
    var_filter_block2d_bil_first_pass_c(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1 as u32,
        (8 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        8 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_mask_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        16,
        8,
        temp2.as_mut_ptr(),
        16,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_variance16x8_c(temp3.0.as_mut_ptr(), 16, ref_0, ref_stride, sse as *mut u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_masked_sub_pixel_variance16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_masked_sub_pixel_variance16x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 272] = [0; 272];
    let mut temp2: [u8; 256] = [0; 256];
    let mut temp3: crate::platform::Aligned16<[u8; 256]> = crate::platform::Aligned16([0; 256]);
    var_filter_block2d_bil_first_pass_c(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1 as u32,
        (16 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        16 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_mask_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        16,
        16,
        temp2.as_mut_ptr(),
        16,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_variance16x16_c(temp3.0.as_mut_ptr(), 16, ref_0, ref_stride, sse as *mut u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_masked_sub_pixel_variance16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_masked_sub_pixel_variance16x32_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 528] = [0; 528];
    let mut temp2: [u8; 512] = [0; 512];
    let mut temp3: crate::platform::Aligned16<[u8; 512]> = crate::platform::Aligned16([0; 512]);
    var_filter_block2d_bil_first_pass_c(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1 as u32,
        (32 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        32 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_mask_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        16,
        32,
        temp2.as_mut_ptr(),
        16,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_variance16x32_c(temp3.0.as_mut_ptr(), 16, ref_0, ref_stride, sse as *mut u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_masked_sub_pixel_variance32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_masked_sub_pixel_variance32x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 544] = [0; 544];
    let mut temp2: [u8; 512] = [0; 512];
    let mut temp3: crate::platform::Aligned16<[u8; 512]> = crate::platform::Aligned16([0; 512]);
    var_filter_block2d_bil_first_pass_c(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1 as u32,
        (16 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        16 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_mask_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        32,
        16,
        temp2.as_mut_ptr(),
        32,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_variance32x16_c(temp3.0.as_mut_ptr(), 32, ref_0, ref_stride, sse as *mut u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_masked_sub_pixel_variance32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_masked_sub_pixel_variance32x32_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 1056] = [0; 1056];
    let mut temp2: [u8; 1024] = [0; 1024];
    let mut temp3: crate::platform::Aligned16<[u8; 1024]> = crate::platform::Aligned16([0; 1024]);
    var_filter_block2d_bil_first_pass_c(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1 as u32,
        (32 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        32 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_mask_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        32,
        32,
        temp2.as_mut_ptr(),
        32,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_variance32x32_c(temp3.0.as_mut_ptr(), 32, ref_0, ref_stride, sse as *mut u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_masked_sub_pixel_variance32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_masked_sub_pixel_variance32x64_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 2080] = [0; 2080];
    let mut temp2: [u8; 2048] = [0; 2048];
    let mut temp3: crate::platform::Aligned16<[u8; 2048]> = crate::platform::Aligned16([0; 2048]);
    var_filter_block2d_bil_first_pass_c(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1 as u32,
        (64 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        64 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_mask_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        32,
        64,
        temp2.as_mut_ptr(),
        32,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_variance32x64_c(temp3.0.as_mut_ptr(), 32, ref_0, ref_stride, sse as *mut u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_masked_sub_pixel_variance64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_masked_sub_pixel_variance64x32_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 2112] = [0; 2112];
    let mut temp2: [u8; 2048] = [0; 2048];
    let mut temp3: crate::platform::Aligned16<[u8; 2048]> = crate::platform::Aligned16([0; 2048]);
    var_filter_block2d_bil_first_pass_c(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1 as u32,
        (32 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        32 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_mask_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        64,
        32,
        temp2.as_mut_ptr(),
        64,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_variance64x32_c(temp3.0.as_mut_ptr(), 64, ref_0, ref_stride, sse as *mut u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_masked_sub_pixel_variance64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_masked_sub_pixel_variance64x64_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 4160] = [0; 4160];
    let mut temp2: [u8; 4096] = [0; 4096];
    let mut temp3: crate::platform::Aligned16<[u8; 4096]> = crate::platform::Aligned16([0; 4096]);
    var_filter_block2d_bil_first_pass_c(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1 as u32,
        (64 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        64 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_mask_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        64,
        64,
        temp2.as_mut_ptr(),
        64,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_variance64x64_c(temp3.0.as_mut_ptr(), 64, ref_0, ref_stride, sse as *mut u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_masked_sub_pixel_variance64x128_c"
)]
pub unsafe extern "C-unwind" fn aom_masked_sub_pixel_variance64x128_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 8256] = [0; 8256];
    let mut temp2: [u8; 8192] = [0; 8192];
    let mut temp3: crate::platform::Aligned16<[u8; 8192]> = crate::platform::Aligned16([0; 8192]);
    var_filter_block2d_bil_first_pass_c(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1 as u32,
        (128 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        128 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_mask_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        64,
        128,
        temp2.as_mut_ptr(),
        64,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_variance64x128_c(temp3.0.as_mut_ptr(), 64, ref_0, ref_stride, sse as *mut u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_masked_sub_pixel_variance128x64_c"
)]
pub unsafe extern "C-unwind" fn aom_masked_sub_pixel_variance128x64_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 8320] = [0; 8320];
    let mut temp2: [u8; 8192] = [0; 8192];
    let mut temp3: crate::platform::Aligned16<[u8; 8192]> = crate::platform::Aligned16([0; 8192]);
    var_filter_block2d_bil_first_pass_c(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1 as u32,
        (64 + 1) as u32,
        128 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        128 as u32,
        128 as u32,
        64 as u32,
        128 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_mask_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        128,
        64,
        temp2.as_mut_ptr(),
        128,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_variance128x64_c(
        temp3.0.as_mut_ptr(),
        128,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_masked_sub_pixel_variance128x128_c"
)]
pub unsafe extern "C-unwind" fn aom_masked_sub_pixel_variance128x128_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 16512] = [0; 16512];
    let mut temp2: [u8; 16384] = [0; 16384];
    let mut temp3: crate::platform::Aligned16<[u8; 16384]> = crate::platform::Aligned16([0; 16384]);
    var_filter_block2d_bil_first_pass_c(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1 as u32,
        (128 + 1) as u32,
        128 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        128 as u32,
        128 as u32,
        128 as u32,
        128 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_mask_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        128,
        128,
        temp2.as_mut_ptr(),
        128,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_variance128x128_c(
        temp3.0.as_mut_ptr(),
        128,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_masked_sub_pixel_variance4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_masked_sub_pixel_variance4x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 68] = [0; 68];
    let mut temp2: [u8; 64] = [0; 64];
    let mut temp3: crate::platform::Aligned16<[u8; 64]> = crate::platform::Aligned16([0; 64]);
    var_filter_block2d_bil_first_pass_c(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1 as u32,
        (16 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        16 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_mask_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        4,
        16,
        temp2.as_mut_ptr(),
        4,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_variance4x16_c(temp3.0.as_mut_ptr(), 4, ref_0, ref_stride, sse as *mut u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_masked_sub_pixel_variance16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_masked_sub_pixel_variance16x4_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 80] = [0; 80];
    let mut temp2: [u8; 64] = [0; 64];
    let mut temp3: crate::platform::Aligned16<[u8; 64]> = crate::platform::Aligned16([0; 64]);
    var_filter_block2d_bil_first_pass_c(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1 as u32,
        (4 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        4 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_mask_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        16,
        4,
        temp2.as_mut_ptr(),
        16,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_variance16x4_c(temp3.0.as_mut_ptr(), 16, ref_0, ref_stride, sse as *mut u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_masked_sub_pixel_variance8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_masked_sub_pixel_variance8x32_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 264] = [0; 264];
    let mut temp2: [u8; 256] = [0; 256];
    let mut temp3: crate::platform::Aligned16<[u8; 256]> = crate::platform::Aligned16([0; 256]);
    var_filter_block2d_bil_first_pass_c(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1 as u32,
        (32 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        32 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_mask_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        8,
        32,
        temp2.as_mut_ptr(),
        8,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_variance8x32_c(temp3.0.as_mut_ptr(), 8, ref_0, ref_stride, sse as *mut u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_masked_sub_pixel_variance32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_masked_sub_pixel_variance32x8_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 288] = [0; 288];
    let mut temp2: [u8; 256] = [0; 256];
    let mut temp3: crate::platform::Aligned16<[u8; 256]> = crate::platform::Aligned16([0; 256]);
    var_filter_block2d_bil_first_pass_c(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1 as u32,
        (8 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        8 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_mask_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        32,
        8,
        temp2.as_mut_ptr(),
        32,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_variance32x8_c(temp3.0.as_mut_ptr(), 32, ref_0, ref_stride, sse as *mut u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_masked_sub_pixel_variance16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_masked_sub_pixel_variance16x64_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 1040] = [0; 1040];
    let mut temp2: [u8; 1024] = [0; 1024];
    let mut temp3: crate::platform::Aligned16<[u8; 1024]> = crate::platform::Aligned16([0; 1024]);
    var_filter_block2d_bil_first_pass_c(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1 as u32,
        (64 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        64 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_mask_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        16,
        64,
        temp2.as_mut_ptr(),
        16,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_variance16x64_c(temp3.0.as_mut_ptr(), 16, ref_0, ref_stride, sse as *mut u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_masked_sub_pixel_variance64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_masked_sub_pixel_variance64x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 1088] = [0; 1088];
    let mut temp2: [u8; 1024] = [0; 1024];
    let mut temp3: crate::platform::Aligned16<[u8; 1024]> = crate::platform::Aligned16([0; 1024]);
    var_filter_block2d_bil_first_pass_c(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1 as u32,
        (16 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        16 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_comp_mask_pred_c(
        temp3.0.as_mut_ptr(),
        second_pred,
        64,
        16,
        temp2.as_mut_ptr(),
        64,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_variance64x16_c(temp3.0.as_mut_ptr(), 64, ref_0, ref_stride, sse as *mut u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_comp_mask_pred_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_comp_mask_pred_c(
    comp_pred8: *mut u8,
    pred8: *const u8,
    width: i32,
    height: i32,
    ref8: *const u8,
    ref_stride: i32,
    mut mask: *const u8,
    mask_stride: i32,
    invert_mask: i32,
) {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let mut pred: *mut u16 = ((pred8 as usize) << 1) as *mut u16;
    let mut ref_0: *mut u16 = ((ref8 as usize) << 1) as *mut u16;
    let mut comp_pred: *mut u16 = ((comp_pred8 as usize) << 1) as *mut u16;
    i = 0;
    while i < height {
        j = 0;
        while j < width {
            if invert_mask == 0 {
                *comp_pred.offset(j as isize) = (*mask.offset(j as isize) as i32
                    * *ref_0.offset(j as isize) as i32
                    + ((1 << 6) - *mask.offset(j as isize) as i32)
                        * *pred.offset(j as isize) as i32
                    + (1 << 6 >> 1)
                    >> 6) as u16;
            } else {
                *comp_pred.offset(j as isize) = (*mask.offset(j as isize) as i32
                    * *pred.offset(j as isize) as i32
                    + ((1 << 6) - *mask.offset(j as isize) as i32)
                        * *ref_0.offset(j as isize) as i32
                    + (1 << 6 >> 1)
                    >> 6) as u16;
            }
            j += 1;
        }
        comp_pred = comp_pred.offset(width as isize);
        pred = pred.offset(width as isize);
        ref_0 = ref_0.offset(ref_stride as isize);
        mask = mask.offset(mask_stride as isize);
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_masked_sub_pixel_variance4x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_masked_sub_pixel_variance4x4_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 20] = [0; 20];
    let mut temp2: [u16; 16] = [0; 16];
    let mut temp3: crate::platform::Aligned16<[u16; 16]> = crate::platform::Aligned16([0; 16]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (4 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        4 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        4,
        4,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_10_variance4x4_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_masked_sub_pixel_variance4x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_masked_sub_pixel_variance4x4_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 20] = [0; 20];
    let mut temp2: [u16; 16] = [0; 16];
    let mut temp3: crate::platform::Aligned16<[u16; 16]> = crate::platform::Aligned16([0; 16]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (4 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        4 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        4,
        4,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_8_variance4x4_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_masked_sub_pixel_variance4x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_masked_sub_pixel_variance4x4_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 20] = [0; 20];
    let mut temp2: [u16; 16] = [0; 16];
    let mut temp3: crate::platform::Aligned16<[u16; 16]> = crate::platform::Aligned16([0; 16]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (4 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        4 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        4,
        4,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_12_variance4x4_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_masked_sub_pixel_variance4x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_masked_sub_pixel_variance4x8_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 36] = [0; 36];
    let mut temp2: [u16; 32] = [0; 32];
    let mut temp3: crate::platform::Aligned16<[u16; 32]> = crate::platform::Aligned16([0; 32]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (8 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        8 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        4,
        8,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_12_variance4x8_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_masked_sub_pixel_variance4x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_masked_sub_pixel_variance4x8_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 36] = [0; 36];
    let mut temp2: [u16; 32] = [0; 32];
    let mut temp3: crate::platform::Aligned16<[u16; 32]> = crate::platform::Aligned16([0; 32]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (8 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        8 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        4,
        8,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_10_variance4x8_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_masked_sub_pixel_variance4x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_masked_sub_pixel_variance4x8_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 36] = [0; 36];
    let mut temp2: [u16; 32] = [0; 32];
    let mut temp3: crate::platform::Aligned16<[u16; 32]> = crate::platform::Aligned16([0; 32]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (8 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        8 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        4,
        8,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_8_variance4x8_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_masked_sub_pixel_variance8x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_masked_sub_pixel_variance8x4_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 40] = [0; 40];
    let mut temp2: [u16; 32] = [0; 32];
    let mut temp3: crate::platform::Aligned16<[u16; 32]> = crate::platform::Aligned16([0; 32]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (4 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        4 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        8,
        4,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_12_variance8x4_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_masked_sub_pixel_variance8x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_masked_sub_pixel_variance8x4_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 40] = [0; 40];
    let mut temp2: [u16; 32] = [0; 32];
    let mut temp3: crate::platform::Aligned16<[u16; 32]> = crate::platform::Aligned16([0; 32]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (4 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        4 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        8,
        4,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_10_variance8x4_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_masked_sub_pixel_variance8x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_masked_sub_pixel_variance8x4_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 40] = [0; 40];
    let mut temp2: [u16; 32] = [0; 32];
    let mut temp3: crate::platform::Aligned16<[u16; 32]> = crate::platform::Aligned16([0; 32]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (4 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        4 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        8,
        4,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_8_variance8x4_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_masked_sub_pixel_variance8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_masked_sub_pixel_variance8x8_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 72] = [0; 72];
    let mut temp2: [u16; 64] = [0; 64];
    let mut temp3: crate::platform::Aligned16<[u16; 64]> = crate::platform::Aligned16([0; 64]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (8 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        8 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        8,
        8,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_12_variance8x8_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_masked_sub_pixel_variance8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_masked_sub_pixel_variance8x8_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 72] = [0; 72];
    let mut temp2: [u16; 64] = [0; 64];
    let mut temp3: crate::platform::Aligned16<[u16; 64]> = crate::platform::Aligned16([0; 64]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (8 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        8 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        8,
        8,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_8_variance8x8_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_masked_sub_pixel_variance8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_masked_sub_pixel_variance8x8_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 72] = [0; 72];
    let mut temp2: [u16; 64] = [0; 64];
    let mut temp3: crate::platform::Aligned16<[u16; 64]> = crate::platform::Aligned16([0; 64]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (8 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        8 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        8,
        8,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_10_variance8x8_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_masked_sub_pixel_variance8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_masked_sub_pixel_variance8x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 136] = [0; 136];
    let mut temp2: [u16; 128] = [0; 128];
    let mut temp3: crate::platform::Aligned16<[u16; 128]> = crate::platform::Aligned16([0; 128]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        16 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        8,
        16,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_10_variance8x16_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_masked_sub_pixel_variance8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_masked_sub_pixel_variance8x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 136] = [0; 136];
    let mut temp2: [u16; 128] = [0; 128];
    let mut temp3: crate::platform::Aligned16<[u16; 128]> = crate::platform::Aligned16([0; 128]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        16 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        8,
        16,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_12_variance8x16_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_masked_sub_pixel_variance8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_masked_sub_pixel_variance8x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 136] = [0; 136];
    let mut temp2: [u16; 128] = [0; 128];
    let mut temp3: crate::platform::Aligned16<[u16; 128]> = crate::platform::Aligned16([0; 128]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        16 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        8,
        16,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_8_variance8x16_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_masked_sub_pixel_variance16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_masked_sub_pixel_variance16x8_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 144] = [0; 144];
    let mut temp2: [u16; 128] = [0; 128];
    let mut temp3: crate::platform::Aligned16<[u16; 128]> = crate::platform::Aligned16([0; 128]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (8 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        8 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        16,
        8,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_10_variance16x8_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_masked_sub_pixel_variance16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_masked_sub_pixel_variance16x8_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 144] = [0; 144];
    let mut temp2: [u16; 128] = [0; 128];
    let mut temp3: crate::platform::Aligned16<[u16; 128]> = crate::platform::Aligned16([0; 128]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (8 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        8 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        16,
        8,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_8_variance16x8_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_masked_sub_pixel_variance16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_masked_sub_pixel_variance16x8_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 144] = [0; 144];
    let mut temp2: [u16; 128] = [0; 128];
    let mut temp3: crate::platform::Aligned16<[u16; 128]> = crate::platform::Aligned16([0; 128]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (8 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        8 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        16,
        8,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_12_variance16x8_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_masked_sub_pixel_variance16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_masked_sub_pixel_variance16x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 272] = [0; 272];
    let mut temp2: [u16; 256] = [0; 256];
    let mut temp3: crate::platform::Aligned16<[u16; 256]> = crate::platform::Aligned16([0; 256]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        16 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        16,
        16,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_10_variance16x16_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_masked_sub_pixel_variance16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_masked_sub_pixel_variance16x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 272] = [0; 272];
    let mut temp2: [u16; 256] = [0; 256];
    let mut temp3: crate::platform::Aligned16<[u16; 256]> = crate::platform::Aligned16([0; 256]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        16 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        16,
        16,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_12_variance16x16_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_masked_sub_pixel_variance16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_masked_sub_pixel_variance16x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 272] = [0; 272];
    let mut temp2: [u16; 256] = [0; 256];
    let mut temp3: crate::platform::Aligned16<[u16; 256]> = crate::platform::Aligned16([0; 256]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        16 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        16,
        16,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_8_variance16x16_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_masked_sub_pixel_variance16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_masked_sub_pixel_variance16x32_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 528] = [0; 528];
    let mut temp2: [u16; 512] = [0; 512];
    let mut temp3: crate::platform::Aligned16<[u16; 512]> = crate::platform::Aligned16([0; 512]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (32 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        32 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        16,
        32,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_10_variance16x32_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_masked_sub_pixel_variance16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_masked_sub_pixel_variance16x32_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 528] = [0; 528];
    let mut temp2: [u16; 512] = [0; 512];
    let mut temp3: crate::platform::Aligned16<[u16; 512]> = crate::platform::Aligned16([0; 512]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (32 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        32 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        16,
        32,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_12_variance16x32_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_masked_sub_pixel_variance16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_masked_sub_pixel_variance16x32_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 528] = [0; 528];
    let mut temp2: [u16; 512] = [0; 512];
    let mut temp3: crate::platform::Aligned16<[u16; 512]> = crate::platform::Aligned16([0; 512]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (32 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        32 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        16,
        32,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_8_variance16x32_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_masked_sub_pixel_variance32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_masked_sub_pixel_variance32x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 544] = [0; 544];
    let mut temp2: [u16; 512] = [0; 512];
    let mut temp3: crate::platform::Aligned16<[u16; 512]> = crate::platform::Aligned16([0; 512]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        16 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        32,
        16,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_12_variance32x16_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_masked_sub_pixel_variance32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_masked_sub_pixel_variance32x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 544] = [0; 544];
    let mut temp2: [u16; 512] = [0; 512];
    let mut temp3: crate::platform::Aligned16<[u16; 512]> = crate::platform::Aligned16([0; 512]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        16 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        32,
        16,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_8_variance32x16_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_masked_sub_pixel_variance32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_masked_sub_pixel_variance32x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 544] = [0; 544];
    let mut temp2: [u16; 512] = [0; 512];
    let mut temp3: crate::platform::Aligned16<[u16; 512]> = crate::platform::Aligned16([0; 512]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        16 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        32,
        16,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_10_variance32x16_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_masked_sub_pixel_variance32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_masked_sub_pixel_variance32x32_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 1056] = [0; 1056];
    let mut temp2: [u16; 1024] = [0; 1024];
    let mut temp3: crate::platform::Aligned16<[u16; 1024]> = crate::platform::Aligned16([0; 1024]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (32 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        32 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        32,
        32,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_8_variance32x32_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_masked_sub_pixel_variance32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_masked_sub_pixel_variance32x32_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 1056] = [0; 1056];
    let mut temp2: [u16; 1024] = [0; 1024];
    let mut temp3: crate::platform::Aligned16<[u16; 1024]> = crate::platform::Aligned16([0; 1024]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (32 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        32 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        32,
        32,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_12_variance32x32_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_masked_sub_pixel_variance32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_masked_sub_pixel_variance32x32_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 1056] = [0; 1056];
    let mut temp2: [u16; 1024] = [0; 1024];
    let mut temp3: crate::platform::Aligned16<[u16; 1024]> = crate::platform::Aligned16([0; 1024]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (32 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        32 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        32,
        32,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_10_variance32x32_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_masked_sub_pixel_variance32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_masked_sub_pixel_variance32x64_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 2080] = [0; 2080];
    let mut temp2: [u16; 2048] = [0; 2048];
    let mut temp3: crate::platform::Aligned16<[u16; 2048]> = crate::platform::Aligned16([0; 2048]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (64 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        64 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        32,
        64,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_12_variance32x64_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_masked_sub_pixel_variance32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_masked_sub_pixel_variance32x64_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 2080] = [0; 2080];
    let mut temp2: [u16; 2048] = [0; 2048];
    let mut temp3: crate::platform::Aligned16<[u16; 2048]> = crate::platform::Aligned16([0; 2048]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (64 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        64 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        32,
        64,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_8_variance32x64_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_masked_sub_pixel_variance32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_masked_sub_pixel_variance32x64_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 2080] = [0; 2080];
    let mut temp2: [u16; 2048] = [0; 2048];
    let mut temp3: crate::platform::Aligned16<[u16; 2048]> = crate::platform::Aligned16([0; 2048]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (64 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        64 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        32,
        64,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_10_variance32x64_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_masked_sub_pixel_variance64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_masked_sub_pixel_variance64x32_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 2112] = [0; 2112];
    let mut temp2: [u16; 2048] = [0; 2048];
    let mut temp3: crate::platform::Aligned16<[u16; 2048]> = crate::platform::Aligned16([0; 2048]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (32 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        32 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        64,
        32,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_8_variance64x32_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_masked_sub_pixel_variance64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_masked_sub_pixel_variance64x32_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 2112] = [0; 2112];
    let mut temp2: [u16; 2048] = [0; 2048];
    let mut temp3: crate::platform::Aligned16<[u16; 2048]> = crate::platform::Aligned16([0; 2048]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (32 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        32 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        64,
        32,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_10_variance64x32_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_masked_sub_pixel_variance64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_masked_sub_pixel_variance64x32_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 2112] = [0; 2112];
    let mut temp2: [u16; 2048] = [0; 2048];
    let mut temp3: crate::platform::Aligned16<[u16; 2048]> = crate::platform::Aligned16([0; 2048]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (32 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        32 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        64,
        32,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_12_variance64x32_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_masked_sub_pixel_variance64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_masked_sub_pixel_variance64x64_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 4160] = [0; 4160];
    let mut temp2: [u16; 4096] = [0; 4096];
    let mut temp3: crate::platform::Aligned16<[u16; 4096]> = crate::platform::Aligned16([0; 4096]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (64 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        64 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        64,
        64,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_10_variance64x64_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_masked_sub_pixel_variance64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_masked_sub_pixel_variance64x64_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 4160] = [0; 4160];
    let mut temp2: [u16; 4096] = [0; 4096];
    let mut temp3: crate::platform::Aligned16<[u16; 4096]> = crate::platform::Aligned16([0; 4096]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (64 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        64 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        64,
        64,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_8_variance64x64_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_masked_sub_pixel_variance64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_masked_sub_pixel_variance64x64_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 4160] = [0; 4160];
    let mut temp2: [u16; 4096] = [0; 4096];
    let mut temp3: crate::platform::Aligned16<[u16; 4096]> = crate::platform::Aligned16([0; 4096]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (64 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        64 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        64,
        64,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_12_variance64x64_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_masked_sub_pixel_variance64x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_masked_sub_pixel_variance64x128_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 8256] = [0; 8256];
    let mut temp2: [u16; 8192] = [0; 8192];
    let mut temp3: crate::platform::Aligned16<[u16; 8192]> = crate::platform::Aligned16([0; 8192]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (128 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        128 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        64,
        128,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_10_variance64x128_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_masked_sub_pixel_variance64x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_masked_sub_pixel_variance64x128_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 8256] = [0; 8256];
    let mut temp2: [u16; 8192] = [0; 8192];
    let mut temp3: crate::platform::Aligned16<[u16; 8192]> = crate::platform::Aligned16([0; 8192]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (128 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        128 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        64,
        128,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_8_variance64x128_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_masked_sub_pixel_variance64x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_masked_sub_pixel_variance64x128_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 8256] = [0; 8256];
    let mut temp2: [u16; 8192] = [0; 8192];
    let mut temp3: crate::platform::Aligned16<[u16; 8192]> = crate::platform::Aligned16([0; 8192]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (128 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        128 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        64,
        128,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_12_variance64x128_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_masked_sub_pixel_variance128x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_masked_sub_pixel_variance128x64_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 8320] = [0; 8320];
    let mut temp2: [u16; 8192] = [0; 8192];
    let mut temp3: crate::platform::Aligned16<[u16; 8192]> = crate::platform::Aligned16([0; 8192]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (64 + 1) as u32,
        128 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        128 as u32,
        128 as u32,
        64 as u32,
        128 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        128,
        64,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        128,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_12_variance128x64_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        128,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_masked_sub_pixel_variance128x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_masked_sub_pixel_variance128x64_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 8320] = [0; 8320];
    let mut temp2: [u16; 8192] = [0; 8192];
    let mut temp3: crate::platform::Aligned16<[u16; 8192]> = crate::platform::Aligned16([0; 8192]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (64 + 1) as u32,
        128 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        128 as u32,
        128 as u32,
        64 as u32,
        128 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        128,
        64,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        128,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_8_variance128x64_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        128,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_masked_sub_pixel_variance128x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_masked_sub_pixel_variance128x64_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 8320] = [0; 8320];
    let mut temp2: [u16; 8192] = [0; 8192];
    let mut temp3: crate::platform::Aligned16<[u16; 8192]> = crate::platform::Aligned16([0; 8192]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (64 + 1) as u32,
        128 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        128 as u32,
        128 as u32,
        64 as u32,
        128 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        128,
        64,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        128,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_10_variance128x64_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        128,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_masked_sub_pixel_variance128x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_masked_sub_pixel_variance128x128_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 16512] = [0; 16512];
    let mut temp2: [u16; 16384] = [0; 16384];
    let mut temp3: crate::platform::Aligned16<[u16; 16384]> =
        crate::platform::Aligned16([0; 16384]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (128 + 1) as u32,
        128 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        128 as u32,
        128 as u32,
        128 as u32,
        128 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        128,
        128,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        128,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_12_variance128x128_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        128,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_masked_sub_pixel_variance128x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_masked_sub_pixel_variance128x128_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 16512] = [0; 16512];
    let mut temp2: [u16; 16384] = [0; 16384];
    let mut temp3: crate::platform::Aligned16<[u16; 16384]> =
        crate::platform::Aligned16([0; 16384]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (128 + 1) as u32,
        128 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        128 as u32,
        128 as u32,
        128 as u32,
        128 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        128,
        128,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        128,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_10_variance128x128_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        128,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_masked_sub_pixel_variance128x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_masked_sub_pixel_variance128x128_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 16512] = [0; 16512];
    let mut temp2: [u16; 16384] = [0; 16384];
    let mut temp3: crate::platform::Aligned16<[u16; 16384]> =
        crate::platform::Aligned16([0; 16384]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (128 + 1) as u32,
        128 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        128 as u32,
        128 as u32,
        128 as u32,
        128 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        128,
        128,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        128,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_8_variance128x128_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        128,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_masked_sub_pixel_variance4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_masked_sub_pixel_variance4x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 68] = [0; 68];
    let mut temp2: [u16; 64] = [0; 64];
    let mut temp3: crate::platform::Aligned16<[u16; 64]> = crate::platform::Aligned16([0; 64]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        16 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        4,
        16,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_10_variance4x16_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_masked_sub_pixel_variance4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_masked_sub_pixel_variance4x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 68] = [0; 68];
    let mut temp2: [u16; 64] = [0; 64];
    let mut temp3: crate::platform::Aligned16<[u16; 64]> = crate::platform::Aligned16([0; 64]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        16 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        4,
        16,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_8_variance4x16_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_masked_sub_pixel_variance4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_masked_sub_pixel_variance4x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 68] = [0; 68];
    let mut temp2: [u16; 64] = [0; 64];
    let mut temp3: crate::platform::Aligned16<[u16; 64]> = crate::platform::Aligned16([0; 64]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        16 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        4,
        16,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_12_variance4x16_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_masked_sub_pixel_variance16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_masked_sub_pixel_variance16x4_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 80] = [0; 80];
    let mut temp2: [u16; 64] = [0; 64];
    let mut temp3: crate::platform::Aligned16<[u16; 64]> = crate::platform::Aligned16([0; 64]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (4 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        4 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        16,
        4,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_8_variance16x4_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_masked_sub_pixel_variance16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_masked_sub_pixel_variance16x4_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 80] = [0; 80];
    let mut temp2: [u16; 64] = [0; 64];
    let mut temp3: crate::platform::Aligned16<[u16; 64]> = crate::platform::Aligned16([0; 64]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (4 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        4 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        16,
        4,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_12_variance16x4_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_masked_sub_pixel_variance16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_masked_sub_pixel_variance16x4_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 80] = [0; 80];
    let mut temp2: [u16; 64] = [0; 64];
    let mut temp3: crate::platform::Aligned16<[u16; 64]> = crate::platform::Aligned16([0; 64]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (4 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        4 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        16,
        4,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_10_variance16x4_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_masked_sub_pixel_variance8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_masked_sub_pixel_variance8x32_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 264] = [0; 264];
    let mut temp2: [u16; 256] = [0; 256];
    let mut temp3: crate::platform::Aligned16<[u16; 256]> = crate::platform::Aligned16([0; 256]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (32 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        32 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        8,
        32,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_8_variance8x32_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_masked_sub_pixel_variance8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_masked_sub_pixel_variance8x32_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 264] = [0; 264];
    let mut temp2: [u16; 256] = [0; 256];
    let mut temp3: crate::platform::Aligned16<[u16; 256]> = crate::platform::Aligned16([0; 256]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (32 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        32 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        8,
        32,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_12_variance8x32_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_masked_sub_pixel_variance8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_masked_sub_pixel_variance8x32_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 264] = [0; 264];
    let mut temp2: [u16; 256] = [0; 256];
    let mut temp3: crate::platform::Aligned16<[u16; 256]> = crate::platform::Aligned16([0; 256]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (32 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        32 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        8,
        32,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_10_variance8x32_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_masked_sub_pixel_variance32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_masked_sub_pixel_variance32x8_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 288] = [0; 288];
    let mut temp2: [u16; 256] = [0; 256];
    let mut temp3: crate::platform::Aligned16<[u16; 256]> = crate::platform::Aligned16([0; 256]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (8 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        8 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        32,
        8,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_8_variance32x8_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_masked_sub_pixel_variance32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_masked_sub_pixel_variance32x8_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 288] = [0; 288];
    let mut temp2: [u16; 256] = [0; 256];
    let mut temp3: crate::platform::Aligned16<[u16; 256]> = crate::platform::Aligned16([0; 256]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (8 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        8 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        32,
        8,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_10_variance32x8_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_masked_sub_pixel_variance32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_masked_sub_pixel_variance32x8_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 288] = [0; 288];
    let mut temp2: [u16; 256] = [0; 256];
    let mut temp3: crate::platform::Aligned16<[u16; 256]> = crate::platform::Aligned16([0; 256]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (8 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        8 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        32,
        8,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_12_variance32x8_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_masked_sub_pixel_variance16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_masked_sub_pixel_variance16x64_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 1040] = [0; 1040];
    let mut temp2: [u16; 1024] = [0; 1024];
    let mut temp3: crate::platform::Aligned16<[u16; 1024]> = crate::platform::Aligned16([0; 1024]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (64 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        64 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        16,
        64,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_10_variance16x64_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_masked_sub_pixel_variance16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_masked_sub_pixel_variance16x64_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 1040] = [0; 1040];
    let mut temp2: [u16; 1024] = [0; 1024];
    let mut temp3: crate::platform::Aligned16<[u16; 1024]> = crate::platform::Aligned16([0; 1024]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (64 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        64 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        16,
        64,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_12_variance16x64_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_masked_sub_pixel_variance16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_masked_sub_pixel_variance16x64_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 1040] = [0; 1040];
    let mut temp2: [u16; 1024] = [0; 1024];
    let mut temp3: crate::platform::Aligned16<[u16; 1024]> = crate::platform::Aligned16([0; 1024]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (64 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        64 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        16,
        64,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_8_variance16x64_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_masked_sub_pixel_variance64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_masked_sub_pixel_variance64x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 1088] = [0; 1088];
    let mut temp2: [u16; 1024] = [0; 1024];
    let mut temp3: crate::platform::Aligned16<[u16; 1024]> = crate::platform::Aligned16([0; 1024]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        16 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        64,
        16,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_8_variance64x16_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_masked_sub_pixel_variance64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_masked_sub_pixel_variance64x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 1088] = [0; 1088];
    let mut temp2: [u16; 1024] = [0; 1024];
    let mut temp3: crate::platform::Aligned16<[u16; 1024]> = crate::platform::Aligned16([0; 1024]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        16 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        64,
        16,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_10_variance64x16_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_masked_sub_pixel_variance64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_masked_sub_pixel_variance64x16_c(
    src: *const u8,
    src_stride: i32,
    xoffset: i32,
    yoffset: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 1088] = [0; 1088];
    let mut temp2: [u16; 1024] = [0; 1024];
    let mut temp3: crate::platform::Aligned16<[u16; 1024]> = crate::platform::Aligned16([0; 1024]);
    aom_highbd_var_filter_block2d_bil_first_pass(
        src,
        fdata3.as_mut_ptr(),
        src_stride as u32,
        1,
        (16 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        16 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    aom_highbd_comp_mask_pred_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        second_pred,
        64,
        16,
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        msk,
        msk_stride,
        invert_mask,
    );
    return aom_highbd_12_variance64x16_c(
        (temp3.0.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        ref_0,
        ref_stride,
        sse as *mut u32,
    );
}
#[inline]
unsafe extern "C-unwind" fn obmc_variance(
    mut pre: *const u8,
    pre_stride: i32,
    mut wsrc: *const i32,
    mut mask: *const i32,
    w: i32,
    h: i32,
    sse: *mut u32,
    sum: *mut i32,
) {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let mut tsse: u32 = 0 as u32;
    let mut tsum: i32 = 0;
    i = 0;
    while i < h {
        j = 0;
        while j < w {
            let diff: i32 = if *wsrc.offset(j as isize)
                - *pre.offset(j as isize) as i32 * *mask.offset(j as isize)
                < 0
            {
                -(-(*wsrc.offset(j as isize)
                    - *pre.offset(j as isize) as i32 * *mask.offset(j as isize))
                    + (1 << 12 >> 1)
                    >> 12)
            } else {
                *wsrc.offset(j as isize) - *pre.offset(j as isize) as i32 * *mask.offset(j as isize)
                    + (1 << 12 >> 1)
                    >> 12
            };
            tsum += diff;
            tsse = tsse.wrapping_add((diff * diff) as u32);
            j += 1;
        }
        pre = pre.offset(pre_stride as isize);
        wsrc = wsrc.offset(w as isize);
        mask = mask.offset(w as isize);
        i += 1;
    }
    *sse = tsse;
    *sum = tsum;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_variance4x4_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_variance4x4_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    obmc_variance(pre, pre_stride, wsrc, mask, 4, 4, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (4 * 4) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_sub_pixel_variance4x4_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_sub_pixel_variance4x4_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 20] = [0; 20];
    let mut temp2: [u8; 16] = [0; 16];
    var_filter_block2d_bil_first_pass_c(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1 as u32,
        (4 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        4 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_obmc_variance4x4_c(temp2.as_mut_ptr(), 4, wsrc, mask, sse);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_variance4x8_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_variance4x8_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    obmc_variance(pre, pre_stride, wsrc, mask, 4, 8, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (4 * 8) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_sub_pixel_variance4x8_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_sub_pixel_variance4x8_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 36] = [0; 36];
    let mut temp2: [u8; 32] = [0; 32];
    var_filter_block2d_bil_first_pass_c(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1 as u32,
        (8 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        8 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_obmc_variance4x8_c(temp2.as_mut_ptr(), 4, wsrc, mask, sse);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_variance8x4_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_variance8x4_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    obmc_variance(pre, pre_stride, wsrc, mask, 8, 4, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (8 * 4) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_sub_pixel_variance8x4_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_sub_pixel_variance8x4_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 40] = [0; 40];
    let mut temp2: [u8; 32] = [0; 32];
    var_filter_block2d_bil_first_pass_c(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1 as u32,
        (4 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        4 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_obmc_variance8x4_c(temp2.as_mut_ptr(), 8, wsrc, mask, sse);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_variance8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_variance8x8_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    obmc_variance(pre, pre_stride, wsrc, mask, 8, 8, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (8 * 8) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_sub_pixel_variance8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_sub_pixel_variance8x8_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 72] = [0; 72];
    let mut temp2: [u8; 64] = [0; 64];
    var_filter_block2d_bil_first_pass_c(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1 as u32,
        (8 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        8 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_obmc_variance8x8_c(temp2.as_mut_ptr(), 8, wsrc, mask, sse);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_variance8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_variance8x16_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    obmc_variance(pre, pre_stride, wsrc, mask, 8, 16, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (8 * 16) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_sub_pixel_variance8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_sub_pixel_variance8x16_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 136] = [0; 136];
    let mut temp2: [u8; 128] = [0; 128];
    var_filter_block2d_bil_first_pass_c(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1 as u32,
        (16 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        16 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_obmc_variance8x16_c(temp2.as_mut_ptr(), 8, wsrc, mask, sse);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_variance16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_variance16x8_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    obmc_variance(pre, pre_stride, wsrc, mask, 16, 8, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (16 * 8) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_sub_pixel_variance16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_sub_pixel_variance16x8_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 144] = [0; 144];
    let mut temp2: [u8; 128] = [0; 128];
    var_filter_block2d_bil_first_pass_c(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1 as u32,
        (8 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        8 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_obmc_variance16x8_c(temp2.as_mut_ptr(), 16, wsrc, mask, sse);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_variance16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_variance16x16_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    obmc_variance(pre, pre_stride, wsrc, mask, 16, 16, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (16 * 16) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_sub_pixel_variance16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_sub_pixel_variance16x16_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 272] = [0; 272];
    let mut temp2: [u8; 256] = [0; 256];
    var_filter_block2d_bil_first_pass_c(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1 as u32,
        (16 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        16 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_obmc_variance16x16_c(temp2.as_mut_ptr(), 16, wsrc, mask, sse);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_variance16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_variance16x32_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    obmc_variance(pre, pre_stride, wsrc, mask, 16, 32, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (16 * 32) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_sub_pixel_variance16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_sub_pixel_variance16x32_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 528] = [0; 528];
    let mut temp2: [u8; 512] = [0; 512];
    var_filter_block2d_bil_first_pass_c(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1 as u32,
        (32 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        32 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_obmc_variance16x32_c(temp2.as_mut_ptr(), 16, wsrc, mask, sse);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_variance32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_variance32x16_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    obmc_variance(pre, pre_stride, wsrc, mask, 32, 16, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (32 * 16) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_sub_pixel_variance32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_sub_pixel_variance32x16_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 544] = [0; 544];
    let mut temp2: [u8; 512] = [0; 512];
    var_filter_block2d_bil_first_pass_c(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1 as u32,
        (16 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        16 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_obmc_variance32x16_c(temp2.as_mut_ptr(), 32, wsrc, mask, sse);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_variance32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_variance32x32_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    obmc_variance(pre, pre_stride, wsrc, mask, 32, 32, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (32 * 32) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_sub_pixel_variance32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_sub_pixel_variance32x32_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 1056] = [0; 1056];
    let mut temp2: [u8; 1024] = [0; 1024];
    var_filter_block2d_bil_first_pass_c(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1 as u32,
        (32 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        32 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_obmc_variance32x32_c(temp2.as_mut_ptr(), 32, wsrc, mask, sse);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_variance32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_variance32x64_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    obmc_variance(pre, pre_stride, wsrc, mask, 32, 64, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (32 * 64) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_sub_pixel_variance32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_sub_pixel_variance32x64_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 2080] = [0; 2080];
    let mut temp2: [u8; 2048] = [0; 2048];
    var_filter_block2d_bil_first_pass_c(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1 as u32,
        (64 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        64 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_obmc_variance32x64_c(temp2.as_mut_ptr(), 32, wsrc, mask, sse);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_variance64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_variance64x32_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    obmc_variance(pre, pre_stride, wsrc, mask, 64, 32, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (64 * 32) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_sub_pixel_variance64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_sub_pixel_variance64x32_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 2112] = [0; 2112];
    let mut temp2: [u8; 2048] = [0; 2048];
    var_filter_block2d_bil_first_pass_c(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1 as u32,
        (32 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        32 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_obmc_variance64x32_c(temp2.as_mut_ptr(), 64, wsrc, mask, sse);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_variance64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_variance64x64_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    obmc_variance(pre, pre_stride, wsrc, mask, 64, 64, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (64 * 64) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_sub_pixel_variance64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_sub_pixel_variance64x64_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 4160] = [0; 4160];
    let mut temp2: [u8; 4096] = [0; 4096];
    var_filter_block2d_bil_first_pass_c(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1 as u32,
        (64 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        64 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_obmc_variance64x64_c(temp2.as_mut_ptr(), 64, wsrc, mask, sse);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_variance64x128_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_variance64x128_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    obmc_variance(pre, pre_stride, wsrc, mask, 64, 128, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (64 * 128) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_sub_pixel_variance64x128_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_sub_pixel_variance64x128_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 8256] = [0; 8256];
    let mut temp2: [u8; 8192] = [0; 8192];
    var_filter_block2d_bil_first_pass_c(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1 as u32,
        (128 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        128 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_obmc_variance64x128_c(temp2.as_mut_ptr(), 64, wsrc, mask, sse);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_variance128x64_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_variance128x64_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    obmc_variance(pre, pre_stride, wsrc, mask, 128, 64, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (128 * 64) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_sub_pixel_variance128x64_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_sub_pixel_variance128x64_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 8320] = [0; 8320];
    let mut temp2: [u8; 8192] = [0; 8192];
    var_filter_block2d_bil_first_pass_c(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1 as u32,
        (64 + 1) as u32,
        128 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        128 as u32,
        128 as u32,
        64 as u32,
        128 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_obmc_variance128x64_c(temp2.as_mut_ptr(), 128, wsrc, mask, sse);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_variance128x128_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_variance128x128_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    obmc_variance(pre, pre_stride, wsrc, mask, 128, 128, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (128 * 128) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_sub_pixel_variance128x128_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_sub_pixel_variance128x128_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 16512] = [0; 16512];
    let mut temp2: [u8; 16384] = [0; 16384];
    var_filter_block2d_bil_first_pass_c(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1 as u32,
        (128 + 1) as u32,
        128 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        128 as u32,
        128 as u32,
        128 as u32,
        128 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_obmc_variance128x128_c(temp2.as_mut_ptr(), 128, wsrc, mask, sse);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_variance4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_variance4x16_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    obmc_variance(pre, pre_stride, wsrc, mask, 4, 16, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (4 * 16) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_sub_pixel_variance4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_sub_pixel_variance4x16_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 68] = [0; 68];
    let mut temp2: [u8; 64] = [0; 64];
    var_filter_block2d_bil_first_pass_c(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1 as u32,
        (16 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        16 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_obmc_variance4x16_c(temp2.as_mut_ptr(), 4, wsrc, mask, sse);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_variance16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_variance16x4_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    obmc_variance(pre, pre_stride, wsrc, mask, 16, 4, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (16 * 4) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_sub_pixel_variance16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_sub_pixel_variance16x4_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 80] = [0; 80];
    let mut temp2: [u8; 64] = [0; 64];
    var_filter_block2d_bil_first_pass_c(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1 as u32,
        (4 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        4 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_obmc_variance16x4_c(temp2.as_mut_ptr(), 16, wsrc, mask, sse);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_variance8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_variance8x32_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    obmc_variance(pre, pre_stride, wsrc, mask, 8, 32, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (8 * 32) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_sub_pixel_variance8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_sub_pixel_variance8x32_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 264] = [0; 264];
    let mut temp2: [u8; 256] = [0; 256];
    var_filter_block2d_bil_first_pass_c(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1 as u32,
        (32 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        32 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_obmc_variance8x32_c(temp2.as_mut_ptr(), 8, wsrc, mask, sse);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_variance32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_variance32x8_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    obmc_variance(pre, pre_stride, wsrc, mask, 32, 8, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (32 * 8) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_sub_pixel_variance32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_sub_pixel_variance32x8_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 288] = [0; 288];
    let mut temp2: [u8; 256] = [0; 256];
    var_filter_block2d_bil_first_pass_c(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1 as u32,
        (8 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        8 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_obmc_variance32x8_c(temp2.as_mut_ptr(), 32, wsrc, mask, sse);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_variance16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_variance16x64_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    obmc_variance(pre, pre_stride, wsrc, mask, 16, 64, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (16 * 64) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_sub_pixel_variance16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_sub_pixel_variance16x64_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 1040] = [0; 1040];
    let mut temp2: [u8; 1024] = [0; 1024];
    var_filter_block2d_bil_first_pass_c(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1 as u32,
        (64 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        64 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_obmc_variance16x64_c(temp2.as_mut_ptr(), 16, wsrc, mask, sse);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_variance64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_variance64x16_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    obmc_variance(pre, pre_stride, wsrc, mask, 64, 16, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (64 * 16) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obmc_sub_pixel_variance64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_obmc_sub_pixel_variance64x16_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 1088] = [0; 1088];
    let mut temp2: [u8; 1024] = [0; 1024];
    var_filter_block2d_bil_first_pass_c(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1 as u32,
        (16 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    var_filter_block2d_bil_second_pass_c(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        16 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_obmc_variance64x16_c(temp2.as_mut_ptr(), 64, wsrc, mask, sse);
}
#[inline]
unsafe extern "C-unwind" fn highbd_obmc_variance64(
    pre8: *const u8,
    pre_stride: i32,
    mut wsrc: *const i32,
    mut mask: *const i32,
    w: i32,
    h: i32,
    sse: *mut u64,
    sum: *mut i64,
) {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let mut pre: *mut u16 = ((pre8 as usize) << 1) as *mut u16;
    let mut tsse: u64 = 0 as u64;
    let mut tsum: i64 = 0 as i64;
    i = 0;
    while i < h {
        j = 0;
        while j < w {
            let diff: i32 = if *wsrc.offset(j as isize)
                - *pre.offset(j as isize) as i32 * *mask.offset(j as isize)
                < 0
            {
                -(-(*wsrc.offset(j as isize)
                    - *pre.offset(j as isize) as i32 * *mask.offset(j as isize))
                    + (1 << 12 >> 1)
                    >> 12)
            } else {
                *wsrc.offset(j as isize) - *pre.offset(j as isize) as i32 * *mask.offset(j as isize)
                    + (1 << 12 >> 1)
                    >> 12
            };
            tsum += diff as i64;
            tsse = tsse.wrapping_add((diff * diff) as u64);
            j += 1;
        }
        pre = pre.offset(pre_stride as isize);
        wsrc = wsrc.offset(w as isize);
        mask = mask.offset(w as isize);
        i += 1;
    }
    *sse = tsse;
    *sum = tsum;
}
#[inline]
unsafe extern "C-unwind" fn highbd_obmc_variance(
    pre8: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    w: i32,
    h: i32,
    sse: *mut u32,
    sum: *mut i32,
) {
    let mut sum64: i64 = 0;
    let mut sse64: u64 = 0;
    highbd_obmc_variance64(
        pre8,
        pre_stride,
        wsrc,
        mask,
        w,
        h,
        &raw mut sse64,
        &raw mut sum64,
    );
    *sum = sum64 as i32;
    *sse = sse64 as u32;
}
#[inline]
unsafe extern "C-unwind" fn highbd_10_obmc_variance(
    pre8: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    w: i32,
    h: i32,
    sse: *mut u32,
    sum: *mut i32,
) {
    let mut sum64: i64 = 0;
    let mut sse64: u64 = 0;
    highbd_obmc_variance64(
        pre8,
        pre_stride,
        wsrc,
        mask,
        w,
        h,
        &raw mut sse64,
        &raw mut sum64,
    );
    *sum = (sum64 + (1 << 2 >> 1) as i64 >> 2) as i32;
    *sse = (sse64.wrapping_add((1 << 4 >> 1) as u64) >> 4) as u32;
}
#[inline]
unsafe extern "C-unwind" fn highbd_12_obmc_variance(
    pre8: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    w: i32,
    h: i32,
    sse: *mut u32,
    sum: *mut i32,
) {
    let mut sum64: i64 = 0;
    let mut sse64: u64 = 0;
    highbd_obmc_variance64(
        pre8,
        pre_stride,
        wsrc,
        mask,
        w,
        h,
        &raw mut sse64,
        &raw mut sum64,
    );
    *sum = (sum64 + (1 << 4 >> 1) as i64 >> 4) as i32;
    *sse = (sse64.wrapping_add((1 << 8 >> 1) as u64) >> 8) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_variance4x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_variance4x4_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_obmc_variance(pre, pre_stride, wsrc, mask, 4, 4, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (4 * 4) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_variance4x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_variance4x4_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_obmc_variance(pre, pre_stride, wsrc, mask, 4, 4, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (4 * 4) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_variance4x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_variance4x4_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_obmc_variance(pre, pre_stride, wsrc, mask, 4, 4, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (4 * 4) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_sub_pixel_variance4x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_sub_pixel_variance4x4_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 20] = [0; 20];
    let mut temp2: [u16; 16] = [0; 16];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (4 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        4 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_obmc_variance4x4_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_sub_pixel_variance4x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_sub_pixel_variance4x4_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 20] = [0; 20];
    let mut temp2: [u16; 16] = [0; 16];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (4 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        4 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_obmc_variance4x4_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_sub_pixel_variance4x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_sub_pixel_variance4x4_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 20] = [0; 20];
    let mut temp2: [u16; 16] = [0; 16];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (4 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        4 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_obmc_variance4x4_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_variance4x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_variance4x8_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_obmc_variance(pre, pre_stride, wsrc, mask, 4, 8, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (4 * 8) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_variance4x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_variance4x8_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_obmc_variance(pre, pre_stride, wsrc, mask, 4, 8, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (4 * 8) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_variance4x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_variance4x8_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_obmc_variance(pre, pre_stride, wsrc, mask, 4, 8, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (4 * 8) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_sub_pixel_variance4x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_sub_pixel_variance4x8_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 36] = [0; 36];
    let mut temp2: [u16; 32] = [0; 32];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (8 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        8 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_obmc_variance4x8_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_sub_pixel_variance4x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_sub_pixel_variance4x8_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 36] = [0; 36];
    let mut temp2: [u16; 32] = [0; 32];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (8 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        8 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_obmc_variance4x8_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_sub_pixel_variance4x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_sub_pixel_variance4x8_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 36] = [0; 36];
    let mut temp2: [u16; 32] = [0; 32];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (8 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        8 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_obmc_variance4x8_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_variance8x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_variance8x4_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_obmc_variance(pre, pre_stride, wsrc, mask, 8, 4, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (8 * 4) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_variance8x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_variance8x4_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_obmc_variance(pre, pre_stride, wsrc, mask, 8, 4, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (8 * 4) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_variance8x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_variance8x4_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_obmc_variance(pre, pre_stride, wsrc, mask, 8, 4, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (8 * 4) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_sub_pixel_variance8x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_sub_pixel_variance8x4_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 40] = [0; 40];
    let mut temp2: [u16; 32] = [0; 32];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (4 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        4 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_obmc_variance8x4_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_sub_pixel_variance8x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_sub_pixel_variance8x4_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 40] = [0; 40];
    let mut temp2: [u16; 32] = [0; 32];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (4 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        4 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_obmc_variance8x4_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_sub_pixel_variance8x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_sub_pixel_variance8x4_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 40] = [0; 40];
    let mut temp2: [u16; 32] = [0; 32];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (4 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        4 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_obmc_variance8x4_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_variance8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_variance8x8_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_obmc_variance(pre, pre_stride, wsrc, mask, 8, 8, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (8 * 8) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_variance8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_variance8x8_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_obmc_variance(pre, pre_stride, wsrc, mask, 8, 8, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (8 * 8) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_variance8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_variance8x8_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_obmc_variance(pre, pre_stride, wsrc, mask, 8, 8, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (8 * 8) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_sub_pixel_variance8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_sub_pixel_variance8x8_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 72] = [0; 72];
    let mut temp2: [u16; 64] = [0; 64];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (8 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        8 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_obmc_variance8x8_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_sub_pixel_variance8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_sub_pixel_variance8x8_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 72] = [0; 72];
    let mut temp2: [u16; 64] = [0; 64];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (8 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        8 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_obmc_variance8x8_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_sub_pixel_variance8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_sub_pixel_variance8x8_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 72] = [0; 72];
    let mut temp2: [u16; 64] = [0; 64];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (8 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        8 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_obmc_variance8x8_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_variance8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_variance8x16_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_obmc_variance(pre, pre_stride, wsrc, mask, 8, 16, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (8 * 16) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_variance8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_variance8x16_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_obmc_variance(pre, pre_stride, wsrc, mask, 8, 16, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (8 * 16) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_variance8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_variance8x16_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_obmc_variance(pre, pre_stride, wsrc, mask, 8, 16, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (8 * 16) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_sub_pixel_variance8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_sub_pixel_variance8x16_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 136] = [0; 136];
    let mut temp2: [u16; 128] = [0; 128];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (16 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        16 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_obmc_variance8x16_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_sub_pixel_variance8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_sub_pixel_variance8x16_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 136] = [0; 136];
    let mut temp2: [u16; 128] = [0; 128];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (16 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        16 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_obmc_variance8x16_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_sub_pixel_variance8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_sub_pixel_variance8x16_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 136] = [0; 136];
    let mut temp2: [u16; 128] = [0; 128];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (16 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        16 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_obmc_variance8x16_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_variance16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_variance16x8_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_obmc_variance(pre, pre_stride, wsrc, mask, 16, 8, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (16 * 8) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_variance16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_variance16x8_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_obmc_variance(pre, pre_stride, wsrc, mask, 16, 8, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (16 * 8) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_variance16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_variance16x8_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_obmc_variance(pre, pre_stride, wsrc, mask, 16, 8, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (16 * 8) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_sub_pixel_variance16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_sub_pixel_variance16x8_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 144] = [0; 144];
    let mut temp2: [u16; 128] = [0; 128];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (8 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        8 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_obmc_variance16x8_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_sub_pixel_variance16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_sub_pixel_variance16x8_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 144] = [0; 144];
    let mut temp2: [u16; 128] = [0; 128];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (8 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        8 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_obmc_variance16x8_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_sub_pixel_variance16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_sub_pixel_variance16x8_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 144] = [0; 144];
    let mut temp2: [u16; 128] = [0; 128];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (8 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        8 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_obmc_variance16x8_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_variance16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_variance16x16_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_obmc_variance(pre, pre_stride, wsrc, mask, 16, 16, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (16 * 16) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_variance16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_variance16x16_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_obmc_variance(pre, pre_stride, wsrc, mask, 16, 16, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (16 * 16) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_variance16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_variance16x16_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_obmc_variance(pre, pre_stride, wsrc, mask, 16, 16, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (16 * 16) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_sub_pixel_variance16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_sub_pixel_variance16x16_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 272] = [0; 272];
    let mut temp2: [u16; 256] = [0; 256];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (16 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        16 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_obmc_variance16x16_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_sub_pixel_variance16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_sub_pixel_variance16x16_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 272] = [0; 272];
    let mut temp2: [u16; 256] = [0; 256];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (16 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        16 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_obmc_variance16x16_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_sub_pixel_variance16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_sub_pixel_variance16x16_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 272] = [0; 272];
    let mut temp2: [u16; 256] = [0; 256];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (16 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        16 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_obmc_variance16x16_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_variance16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_variance16x32_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_obmc_variance(pre, pre_stride, wsrc, mask, 16, 32, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (16 * 32) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_variance16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_variance16x32_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_obmc_variance(pre, pre_stride, wsrc, mask, 16, 32, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (16 * 32) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_variance16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_variance16x32_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_obmc_variance(pre, pre_stride, wsrc, mask, 16, 32, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (16 * 32) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_sub_pixel_variance16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_sub_pixel_variance16x32_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 528] = [0; 528];
    let mut temp2: [u16; 512] = [0; 512];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (32 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        32 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_obmc_variance16x32_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_sub_pixel_variance16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_sub_pixel_variance16x32_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 528] = [0; 528];
    let mut temp2: [u16; 512] = [0; 512];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (32 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        32 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_obmc_variance16x32_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_sub_pixel_variance16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_sub_pixel_variance16x32_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 528] = [0; 528];
    let mut temp2: [u16; 512] = [0; 512];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (32 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        32 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_obmc_variance16x32_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_variance32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_variance32x16_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_obmc_variance(pre, pre_stride, wsrc, mask, 32, 16, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (32 * 16) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_variance32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_variance32x16_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_obmc_variance(pre, pre_stride, wsrc, mask, 32, 16, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (32 * 16) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_variance32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_variance32x16_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_obmc_variance(pre, pre_stride, wsrc, mask, 32, 16, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (32 * 16) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_sub_pixel_variance32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_sub_pixel_variance32x16_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 544] = [0; 544];
    let mut temp2: [u16; 512] = [0; 512];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (16 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        16 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_obmc_variance32x16_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_sub_pixel_variance32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_sub_pixel_variance32x16_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 544] = [0; 544];
    let mut temp2: [u16; 512] = [0; 512];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (16 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        16 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_obmc_variance32x16_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_sub_pixel_variance32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_sub_pixel_variance32x16_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 544] = [0; 544];
    let mut temp2: [u16; 512] = [0; 512];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (16 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        16 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_obmc_variance32x16_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_variance32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_variance32x32_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_obmc_variance(pre, pre_stride, wsrc, mask, 32, 32, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (32 * 32) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_variance32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_variance32x32_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_obmc_variance(pre, pre_stride, wsrc, mask, 32, 32, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (32 * 32) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_variance32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_variance32x32_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_obmc_variance(pre, pre_stride, wsrc, mask, 32, 32, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (32 * 32) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_sub_pixel_variance32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_sub_pixel_variance32x32_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 1056] = [0; 1056];
    let mut temp2: [u16; 1024] = [0; 1024];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (32 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        32 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_obmc_variance32x32_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_sub_pixel_variance32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_sub_pixel_variance32x32_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 1056] = [0; 1056];
    let mut temp2: [u16; 1024] = [0; 1024];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (32 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        32 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_obmc_variance32x32_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_sub_pixel_variance32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_sub_pixel_variance32x32_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 1056] = [0; 1056];
    let mut temp2: [u16; 1024] = [0; 1024];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (32 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        32 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_obmc_variance32x32_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_variance32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_variance32x64_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_obmc_variance(pre, pre_stride, wsrc, mask, 32, 64, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (32 * 64) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_variance32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_variance32x64_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_obmc_variance(pre, pre_stride, wsrc, mask, 32, 64, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (32 * 64) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_variance32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_variance32x64_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_obmc_variance(pre, pre_stride, wsrc, mask, 32, 64, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (32 * 64) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_sub_pixel_variance32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_sub_pixel_variance32x64_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 2080] = [0; 2080];
    let mut temp2: [u16; 2048] = [0; 2048];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (64 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        64 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_obmc_variance32x64_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_sub_pixel_variance32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_sub_pixel_variance32x64_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 2080] = [0; 2080];
    let mut temp2: [u16; 2048] = [0; 2048];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (64 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        64 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_obmc_variance32x64_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_sub_pixel_variance32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_sub_pixel_variance32x64_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 2080] = [0; 2080];
    let mut temp2: [u16; 2048] = [0; 2048];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (64 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        64 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_obmc_variance32x64_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_variance64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_variance64x32_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_obmc_variance(pre, pre_stride, wsrc, mask, 64, 32, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (64 * 32) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_variance64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_variance64x32_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_obmc_variance(pre, pre_stride, wsrc, mask, 64, 32, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (64 * 32) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_variance64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_variance64x32_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_obmc_variance(pre, pre_stride, wsrc, mask, 64, 32, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (64 * 32) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_sub_pixel_variance64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_sub_pixel_variance64x32_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 2112] = [0; 2112];
    let mut temp2: [u16; 2048] = [0; 2048];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (32 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        32 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_obmc_variance64x32_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_sub_pixel_variance64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_sub_pixel_variance64x32_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 2112] = [0; 2112];
    let mut temp2: [u16; 2048] = [0; 2048];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (32 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        32 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_obmc_variance64x32_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_sub_pixel_variance64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_sub_pixel_variance64x32_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 2112] = [0; 2112];
    let mut temp2: [u16; 2048] = [0; 2048];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (32 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        32 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_obmc_variance64x32_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_variance64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_variance64x64_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_obmc_variance(pre, pre_stride, wsrc, mask, 64, 64, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (64 * 64) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_variance64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_variance64x64_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_obmc_variance(pre, pre_stride, wsrc, mask, 64, 64, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (64 * 64) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_variance64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_variance64x64_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_obmc_variance(pre, pre_stride, wsrc, mask, 64, 64, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (64 * 64) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_sub_pixel_variance64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_sub_pixel_variance64x64_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 4160] = [0; 4160];
    let mut temp2: [u16; 4096] = [0; 4096];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (64 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        64 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_obmc_variance64x64_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_sub_pixel_variance64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_sub_pixel_variance64x64_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 4160] = [0; 4160];
    let mut temp2: [u16; 4096] = [0; 4096];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (64 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        64 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_obmc_variance64x64_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_sub_pixel_variance64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_sub_pixel_variance64x64_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 4160] = [0; 4160];
    let mut temp2: [u16; 4096] = [0; 4096];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (64 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        64 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_obmc_variance64x64_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_variance64x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_variance64x128_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_obmc_variance(pre, pre_stride, wsrc, mask, 64, 128, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (64 * 128) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_variance64x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_variance64x128_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_obmc_variance(pre, pre_stride, wsrc, mask, 64, 128, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (64 * 128) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_variance64x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_variance64x128_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_obmc_variance(pre, pre_stride, wsrc, mask, 64, 128, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (64 * 128) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_sub_pixel_variance64x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_sub_pixel_variance64x128_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 8256] = [0; 8256];
    let mut temp2: [u16; 8192] = [0; 8192];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (128 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        128 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_obmc_variance64x128_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_sub_pixel_variance64x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_sub_pixel_variance64x128_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 8256] = [0; 8256];
    let mut temp2: [u16; 8192] = [0; 8192];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (128 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        128 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_obmc_variance64x128_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_sub_pixel_variance64x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_sub_pixel_variance64x128_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 8256] = [0; 8256];
    let mut temp2: [u16; 8192] = [0; 8192];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (128 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        128 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_obmc_variance64x128_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_variance128x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_variance128x64_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_obmc_variance(pre, pre_stride, wsrc, mask, 128, 64, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (128 * 64) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_variance128x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_variance128x64_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_obmc_variance(pre, pre_stride, wsrc, mask, 128, 64, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (128 * 64) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_variance128x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_variance128x64_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_obmc_variance(pre, pre_stride, wsrc, mask, 128, 64, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (128 * 64) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_sub_pixel_variance128x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_sub_pixel_variance128x64_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 8320] = [0; 8320];
    let mut temp2: [u16; 8192] = [0; 8192];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (64 + 1) as u32,
        128 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        128 as u32,
        128 as u32,
        64 as u32,
        128 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_obmc_variance128x64_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        128,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_sub_pixel_variance128x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_sub_pixel_variance128x64_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 8320] = [0; 8320];
    let mut temp2: [u16; 8192] = [0; 8192];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (64 + 1) as u32,
        128 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        128 as u32,
        128 as u32,
        64 as u32,
        128 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_obmc_variance128x64_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        128,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_sub_pixel_variance128x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_sub_pixel_variance128x64_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 8320] = [0; 8320];
    let mut temp2: [u16; 8192] = [0; 8192];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (64 + 1) as u32,
        128 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        128 as u32,
        128 as u32,
        64 as u32,
        128 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_obmc_variance128x64_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        128,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_variance128x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_variance128x128_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_obmc_variance(pre, pre_stride, wsrc, mask, 128, 128, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (128 * 128) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_variance128x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_variance128x128_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_obmc_variance(pre, pre_stride, wsrc, mask, 128, 128, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (128 * 128) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_variance128x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_variance128x128_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_obmc_variance(pre, pre_stride, wsrc, mask, 128, 128, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (128 * 128) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_sub_pixel_variance128x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_sub_pixel_variance128x128_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 16512] = [0; 16512];
    let mut temp2: [u16; 16384] = [0; 16384];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (128 + 1) as u32,
        128 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        128 as u32,
        128 as u32,
        128 as u32,
        128 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_obmc_variance128x128_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        128,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_sub_pixel_variance128x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_sub_pixel_variance128x128_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 16512] = [0; 16512];
    let mut temp2: [u16; 16384] = [0; 16384];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (128 + 1) as u32,
        128 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        128 as u32,
        128 as u32,
        128 as u32,
        128 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_obmc_variance128x128_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        128,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_sub_pixel_variance128x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_sub_pixel_variance128x128_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 16512] = [0; 16512];
    let mut temp2: [u16; 16384] = [0; 16384];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (128 + 1) as u32,
        128 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        128 as u32,
        128 as u32,
        128 as u32,
        128 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_obmc_variance128x128_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        128,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_variance4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_variance4x16_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_obmc_variance(pre, pre_stride, wsrc, mask, 4, 16, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (4 * 16) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_variance4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_variance4x16_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_obmc_variance(pre, pre_stride, wsrc, mask, 4, 16, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (4 * 16) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_variance4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_variance4x16_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_obmc_variance(pre, pre_stride, wsrc, mask, 4, 16, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (4 * 16) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_sub_pixel_variance4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_sub_pixel_variance4x16_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 68] = [0; 68];
    let mut temp2: [u16; 64] = [0; 64];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (16 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        16 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_obmc_variance4x16_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_sub_pixel_variance4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_sub_pixel_variance4x16_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 68] = [0; 68];
    let mut temp2: [u16; 64] = [0; 64];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (16 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        16 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_obmc_variance4x16_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_sub_pixel_variance4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_sub_pixel_variance4x16_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 68] = [0; 68];
    let mut temp2: [u16; 64] = [0; 64];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (16 + 1) as u32,
        4 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        4 as u32,
        4 as u32,
        16 as u32,
        4 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_obmc_variance4x16_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        4,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_variance16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_variance16x4_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_obmc_variance(pre, pre_stride, wsrc, mask, 16, 4, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (16 * 4) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_variance16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_variance16x4_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_obmc_variance(pre, pre_stride, wsrc, mask, 16, 4, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (16 * 4) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_variance16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_variance16x4_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_obmc_variance(pre, pre_stride, wsrc, mask, 16, 4, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (16 * 4) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_sub_pixel_variance16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_sub_pixel_variance16x4_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 80] = [0; 80];
    let mut temp2: [u16; 64] = [0; 64];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (4 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        4 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_obmc_variance16x4_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_sub_pixel_variance16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_sub_pixel_variance16x4_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 80] = [0; 80];
    let mut temp2: [u16; 64] = [0; 64];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (4 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        4 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_obmc_variance16x4_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_sub_pixel_variance16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_sub_pixel_variance16x4_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 80] = [0; 80];
    let mut temp2: [u16; 64] = [0; 64];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (4 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        4 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_obmc_variance16x4_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_variance8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_variance8x32_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_obmc_variance(pre, pre_stride, wsrc, mask, 8, 32, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (8 * 32) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_variance8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_variance8x32_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_obmc_variance(pre, pre_stride, wsrc, mask, 8, 32, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (8 * 32) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_variance8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_variance8x32_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_obmc_variance(pre, pre_stride, wsrc, mask, 8, 32, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (8 * 32) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_sub_pixel_variance8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_sub_pixel_variance8x32_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 264] = [0; 264];
    let mut temp2: [u16; 256] = [0; 256];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (32 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        32 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_obmc_variance8x32_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_sub_pixel_variance8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_sub_pixel_variance8x32_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 264] = [0; 264];
    let mut temp2: [u16; 256] = [0; 256];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (32 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        32 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_obmc_variance8x32_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_sub_pixel_variance8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_sub_pixel_variance8x32_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 264] = [0; 264];
    let mut temp2: [u16; 256] = [0; 256];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (32 + 1) as u32,
        8 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        8 as u32,
        8 as u32,
        32 as u32,
        8 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_obmc_variance8x32_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        8,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_variance32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_variance32x8_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_obmc_variance(pre, pre_stride, wsrc, mask, 32, 8, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (32 * 8) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_variance32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_variance32x8_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_obmc_variance(pre, pre_stride, wsrc, mask, 32, 8, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (32 * 8) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_variance32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_variance32x8_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_obmc_variance(pre, pre_stride, wsrc, mask, 32, 8, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (32 * 8) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_sub_pixel_variance32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_sub_pixel_variance32x8_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 288] = [0; 288];
    let mut temp2: [u16; 256] = [0; 256];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (8 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        8 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_obmc_variance32x8_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_sub_pixel_variance32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_sub_pixel_variance32x8_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 288] = [0; 288];
    let mut temp2: [u16; 256] = [0; 256];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (8 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        8 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_obmc_variance32x8_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_sub_pixel_variance32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_sub_pixel_variance32x8_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 288] = [0; 288];
    let mut temp2: [u16; 256] = [0; 256];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (8 + 1) as u32,
        32 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        32 as u32,
        32 as u32,
        8 as u32,
        32 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_obmc_variance32x8_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        32,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_variance16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_variance16x64_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_obmc_variance(pre, pre_stride, wsrc, mask, 16, 64, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (16 * 64) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_variance16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_variance16x64_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_obmc_variance(pre, pre_stride, wsrc, mask, 16, 64, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (16 * 64) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_variance16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_variance16x64_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_obmc_variance(pre, pre_stride, wsrc, mask, 16, 64, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (16 * 64) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_sub_pixel_variance16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_sub_pixel_variance16x64_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 1040] = [0; 1040];
    let mut temp2: [u16; 1024] = [0; 1024];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (64 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        64 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_obmc_variance16x64_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_sub_pixel_variance16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_sub_pixel_variance16x64_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 1040] = [0; 1040];
    let mut temp2: [u16; 1024] = [0; 1024];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (64 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        64 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_obmc_variance16x64_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_sub_pixel_variance16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_sub_pixel_variance16x64_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 1040] = [0; 1040];
    let mut temp2: [u16; 1024] = [0; 1024];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (64 + 1) as u32,
        16 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        16 as u32,
        16 as u32,
        64 as u32,
        16 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_obmc_variance16x64_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        16,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_variance64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_variance64x16_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_10_obmc_variance(pre, pre_stride, wsrc, mask, 64, 16, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (64 * 16) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_variance64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_variance64x16_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    highbd_obmc_variance(pre, pre_stride, wsrc, mask, 64, 16, sse, &raw mut sum);
    return (*sse).wrapping_sub((sum as i64 * sum as i64 / (64 * 16) as i64) as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_variance64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_variance64x16_c(
    pre: *const u8,
    pre_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut sum: i32 = 0;
    let mut var: i64 = 0;
    highbd_12_obmc_variance(pre, pre_stride, wsrc, mask, 64, 16, sse, &raw mut sum);
    var = *sse as i64 - sum as i64 * sum as i64 / (64 * 16) as i64;
    return if var >= 0 as i64 {
        var as u32
    } else {
        0 as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_obmc_sub_pixel_variance64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_8_obmc_sub_pixel_variance64x16_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 1088] = [0; 1088];
    let mut temp2: [u16; 1024] = [0; 1024];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (16 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        16 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_8_obmc_variance64x16_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_obmc_sub_pixel_variance64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_10_obmc_sub_pixel_variance64x16_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 1088] = [0; 1088];
    let mut temp2: [u16; 1024] = [0; 1024];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (16 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        16 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_10_obmc_variance64x16_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_obmc_sub_pixel_variance64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_12_obmc_sub_pixel_variance64x16_c(
    pre: *const u8,
    pre_stride: i32,
    xoffset: i32,
    yoffset: i32,
    wsrc: *const i32,
    mask: *const i32,
    sse: *mut u32,
) -> u32 {
    let mut fdata3: [u16; 1088] = [0; 1088];
    let mut temp2: [u16; 1024] = [0; 1024];
    aom_highbd_var_filter_block2d_bil_first_pass(
        pre,
        fdata3.as_mut_ptr(),
        pre_stride as u32,
        1,
        (16 + 1) as u32,
        64 as u32,
        (bilinear_filters_2t[xoffset as usize]).as_ptr(),
    );
    aom_highbd_var_filter_block2d_bil_second_pass(
        fdata3.as_mut_ptr(),
        temp2.as_mut_ptr(),
        64 as u32,
        64 as u32,
        16 as u32,
        64 as u32,
        (bilinear_filters_2t[yoffset as usize]).as_ptr(),
    );
    return aom_highbd_12_obmc_variance64x16_c(
        (temp2.as_mut_ptr() as usize >> 1) as *mut u8,
        64,
        wsrc,
        mask,
        sse,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_mse_wxh_16bit_c")]
pub unsafe extern "C-unwind" fn aom_mse_wxh_16bit_c(
    dst: *mut u8,
    dstride: i32,
    src: *mut u16,
    sstride: i32,
    w: i32,
    h: i32,
) -> u64 {
    let mut sum: u64 = 0 as u64;
    let mut i: i32 = 0;
    while i < h {
        let mut j: i32 = 0;
        while j < w {
            let e: i32 = *dst.offset((i * dstride + j) as isize) as u16 as i32
                - *src.offset((i * sstride + j) as isize) as i32;
            sum = sum.wrapping_add((e * e) as u64);
            j += 1;
        }
        i += 1;
    }
    return sum;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_mse_16xh_16bit_c")]
pub unsafe extern "C-unwind" fn aom_mse_16xh_16bit_c(
    dst: *mut u8,
    dstride: i32,
    src: *mut u16,
    w: i32,
    h: i32,
) -> u64 {
    let mut src_temp: *mut u16 = src;
    let mut dst_temp: *mut u8 = dst;
    let num_blks: i32 = 16 / w;
    let mut sum: i64 = 0 as i64;
    let mut i: i32 = 0;
    while i < num_blks {
        sum = (sum as u64).wrapping_add(aom_mse_wxh_16bit_c(dst_temp, dstride, src_temp, w, w, h))
            as i64 as i64;
        dst_temp = dst_temp.offset(w as isize);
        src_temp = src_temp.offset((w * h) as isize);
        i += 1;
    }
    return sum as u64;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_calc_variance_stat_c"
)]
pub unsafe extern "C-unwind" fn aom_calc_variance_stat_c(
    src: *const u8,
    stride: i32,
    bw: i32,
    bh: i32,
) -> i64 {
    let mut dclevel: crate::platform::Aligned16<[u8; 16900]> =
        crate::platform::Aligned16([0; 16900]);
    let pstride: i32 = bw + 2;
    let pred_ptr: *mut u8 =
        &raw mut *dclevel.0.as_mut_ptr().offset((pstride + 1) as isize) as *mut u8;
    static gau_filter: [[i32; 3]; 3] = [[1, 2, 1], [2, 4, 2], [1, 2, 1]];
    let mut idy: i32 = -1;
    while idy < bh + 1 {
        let mut idx: i32 = -1;
        while idx < bw + 1 {
            let mut offset_idy: i32 = idy;
            let mut offset_idx: i32 = idx;
            if idy == -1 {
                offset_idy = 0;
            }
            if idy == bh {
                offset_idy = bh - 1;
            }
            if idx == -1 {
                offset_idx = 0;
            }
            if idx == bw {
                offset_idx = bw - 1;
            }
            let offset: i32 = offset_idy * stride + offset_idx;
            *pred_ptr.offset((idy * pstride + idx) as isize) = *src.offset(offset as isize);
            idx += 1;
        }
        idy += 1;
    }
    let mut var_stats: i64 = 0 as i64;
    let mut idy_0: i32 = 0;
    while idy_0 < bh {
        let mut idx_0: i32 = 0;
        while idx_0 < bw {
            let mut sum: i32 = 0;
            let mut iy: i32 = 0;
            while iy < 3 {
                let mut ix: i32 = 0;
                while ix < 3 {
                    sum += *pred_ptr
                        .offset(((idy_0 + iy - 1) * pstride + (idx_0 + ix - 1)) as isize)
                        as i32
                        * gau_filter[iy as usize][ix as usize];
                    ix += 1;
                }
                iy += 1;
            }
            sum = sum >> 4;
            let diff: i64 =
                (*pred_ptr.offset((idy_0 * pstride + idx_0) as isize) as i32 - sum) as i64;
            var_stats += diff * diff;
            idx_0 += 1;
        }
        idy_0 += 1;
    }
    var_stats <<= 4;
    return var_stats;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_calc_variance_stat_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_calc_variance_stat_c(
    src: *const u16,
    stride: i32,
    bw: i32,
    bh: i32,
) -> i64 {
    let mut dclevel: crate::platform::Aligned16<[u16; 16900]> =
        crate::platform::Aligned16([0; 16900]);
    let pstride: i32 = bw + 2;
    let pred_ptr: *mut u16 =
        &raw mut *dclevel.0.as_mut_ptr().offset((pstride + 1) as isize) as *mut u16;
    static gau_filter: [[i32; 3]; 3] = [[1, 2, 1], [2, 4, 2], [1, 2, 1]];
    let mut idy: i32 = -1;
    while idy < bh + 1 {
        let mut idx: i32 = -1;
        while idx < bw + 1 {
            let mut offset_idy: i32 = idy;
            let mut offset_idx: i32 = idx;
            if idy == -1 {
                offset_idy = 0;
            }
            if idy == bh {
                offset_idy = bh - 1;
            }
            if idx == -1 {
                offset_idx = 0;
            }
            if idx == bw {
                offset_idx = bw - 1;
            }
            let offset: i32 = offset_idy * stride + offset_idx;
            *pred_ptr.offset((idy * pstride + idx) as isize) = *src.offset(offset as isize);
            idx += 1;
        }
        idy += 1;
    }
    let mut var_stats: i64 = 0 as i64;
    let mut idy_0: i32 = 0;
    while idy_0 < bh {
        let mut idx_0: i32 = 0;
        while idx_0 < bw {
            let mut sum: i32 = 0;
            let mut iy: i32 = 0;
            while iy < 3 {
                let mut ix: i32 = 0;
                while ix < 3 {
                    sum += *pred_ptr
                        .offset(((idy_0 + iy - 1) * pstride + (idx_0 + ix - 1)) as isize)
                        as i32
                        * gau_filter[iy as usize][ix as usize];
                    ix += 1;
                }
                iy += 1;
            }
            sum = sum >> 4;
            let diff: i64 =
                (*pred_ptr.offset((idy_0 * pstride + idx_0) as isize) as i32 - sum) as i64;
            var_stats += diff * diff;
            idx_0 += 1;
        }
        idy_0 += 1;
    }
    var_stats <<= 4;
    return var_stats;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_mse_wxh_16bit_highbd_c"
)]
pub unsafe extern "C-unwind" fn aom_mse_wxh_16bit_highbd_c(
    dst: *mut u16,
    dstride: i32,
    src: *mut u16,
    sstride: i32,
    w: i32,
    h: i32,
) -> u64 {
    let mut sum: u64 = 0 as u64;
    let mut i: i32 = 0;
    while i < h {
        let mut j: i32 = 0;
        while j < w {
            let e: i32 = *dst.offset((i * dstride + j) as isize) as i32
                - *src.offset((i * sstride + j) as isize) as i32;
            sum = sum.wrapping_add((e * e) as u64);
            j += 1;
        }
        i += 1;
    }
    return sum;
}
