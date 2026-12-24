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

// Ported from upstream/aom/aom_dsp/sad_av1.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use libc::abs;

#[inline]
unsafe extern "C-unwind" fn masked_sad(
    mut src: *const u8,
    src_stride: i32,
    mut a: *const u8,
    a_stride: i32,
    mut b: *const u8,
    b_stride: i32,
    mut m: *const u8,
    m_stride: i32,
    width: i32,
    height: i32,
) -> u32 {
    let mut y: i32 = 0;
    let mut x: i32 = 0;
    let mut sad: u32 = 0 as u32;
    y = 0;
    while y < height {
        x = 0;
        while x < width {
            let pred: i16 = (*m.offset(x as isize) as i32 * *a.offset(x as isize) as i32
                + ((1 << 6) - *m.offset(x as isize) as i32) * *b.offset(x as isize) as i32
                + (1 << 6 >> 1)
                >> 6) as i16;
            sad = sad.wrapping_add(abs(pred as i32 - *src.offset(x as isize) as i32) as u32);
            x += 1;
        }
        src = src.offset(src_stride as isize);
        a = a.offset(a_stride as isize);
        b = b.offset(b_stride as isize);
        m = m.offset(m_stride as isize);
        y += 1;
    }
    return sad;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_masked_sad128x128_c"
)]
pub unsafe extern "C-unwind" fn aom_masked_sad128x128_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return masked_sad(
            src,
            src_stride,
            ref_0,
            ref_stride,
            second_pred,
            128,
            msk,
            msk_stride,
            128,
            128,
        );
    } else {
        return masked_sad(
            src,
            src_stride,
            second_pred,
            128,
            ref_0,
            ref_stride,
            msk,
            msk_stride,
            128,
            128,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_masked_sad128x64_c"
)]
pub unsafe extern "C-unwind" fn aom_masked_sad128x64_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return masked_sad(
            src,
            src_stride,
            ref_0,
            ref_stride,
            second_pred,
            128,
            msk,
            msk_stride,
            128,
            64,
        );
    } else {
        return masked_sad(
            src,
            src_stride,
            second_pred,
            128,
            ref_0,
            ref_stride,
            msk,
            msk_stride,
            128,
            64,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_masked_sad64x128_c"
)]
pub unsafe extern "C-unwind" fn aom_masked_sad64x128_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return masked_sad(
            src,
            src_stride,
            ref_0,
            ref_stride,
            second_pred,
            64,
            msk,
            msk_stride,
            64,
            128,
        );
    } else {
        return masked_sad(
            src,
            src_stride,
            second_pred,
            64,
            ref_0,
            ref_stride,
            msk,
            msk_stride,
            64,
            128,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_masked_sad64x64_c")]
pub unsafe extern "C-unwind" fn aom_masked_sad64x64_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return masked_sad(
            src,
            src_stride,
            ref_0,
            ref_stride,
            second_pred,
            64,
            msk,
            msk_stride,
            64,
            64,
        );
    } else {
        return masked_sad(
            src,
            src_stride,
            second_pred,
            64,
            ref_0,
            ref_stride,
            msk,
            msk_stride,
            64,
            64,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_masked_sad64x32_c")]
pub unsafe extern "C-unwind" fn aom_masked_sad64x32_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return masked_sad(
            src,
            src_stride,
            ref_0,
            ref_stride,
            second_pred,
            64,
            msk,
            msk_stride,
            64,
            32,
        );
    } else {
        return masked_sad(
            src,
            src_stride,
            second_pred,
            64,
            ref_0,
            ref_stride,
            msk,
            msk_stride,
            64,
            32,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_masked_sad32x64_c")]
pub unsafe extern "C-unwind" fn aom_masked_sad32x64_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return masked_sad(
            src,
            src_stride,
            ref_0,
            ref_stride,
            second_pred,
            32,
            msk,
            msk_stride,
            32,
            64,
        );
    } else {
        return masked_sad(
            src,
            src_stride,
            second_pred,
            32,
            ref_0,
            ref_stride,
            msk,
            msk_stride,
            32,
            64,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_masked_sad32x32_c")]
pub unsafe extern "C-unwind" fn aom_masked_sad32x32_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return masked_sad(
            src,
            src_stride,
            ref_0,
            ref_stride,
            second_pred,
            32,
            msk,
            msk_stride,
            32,
            32,
        );
    } else {
        return masked_sad(
            src,
            src_stride,
            second_pred,
            32,
            ref_0,
            ref_stride,
            msk,
            msk_stride,
            32,
            32,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_masked_sad32x16_c")]
pub unsafe extern "C-unwind" fn aom_masked_sad32x16_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return masked_sad(
            src,
            src_stride,
            ref_0,
            ref_stride,
            second_pred,
            32,
            msk,
            msk_stride,
            32,
            16,
        );
    } else {
        return masked_sad(
            src,
            src_stride,
            second_pred,
            32,
            ref_0,
            ref_stride,
            msk,
            msk_stride,
            32,
            16,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_masked_sad16x32_c")]
pub unsafe extern "C-unwind" fn aom_masked_sad16x32_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return masked_sad(
            src,
            src_stride,
            ref_0,
            ref_stride,
            second_pred,
            16,
            msk,
            msk_stride,
            16,
            32,
        );
    } else {
        return masked_sad(
            src,
            src_stride,
            second_pred,
            16,
            ref_0,
            ref_stride,
            msk,
            msk_stride,
            16,
            32,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_masked_sad16x16_c")]
pub unsafe extern "C-unwind" fn aom_masked_sad16x16_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return masked_sad(
            src,
            src_stride,
            ref_0,
            ref_stride,
            second_pred,
            16,
            msk,
            msk_stride,
            16,
            16,
        );
    } else {
        return masked_sad(
            src,
            src_stride,
            second_pred,
            16,
            ref_0,
            ref_stride,
            msk,
            msk_stride,
            16,
            16,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_masked_sad16x8_c")]
pub unsafe extern "C-unwind" fn aom_masked_sad16x8_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return masked_sad(
            src,
            src_stride,
            ref_0,
            ref_stride,
            second_pred,
            16,
            msk,
            msk_stride,
            16,
            8,
        );
    } else {
        return masked_sad(
            src,
            src_stride,
            second_pred,
            16,
            ref_0,
            ref_stride,
            msk,
            msk_stride,
            16,
            8,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_masked_sad8x16_c")]
pub unsafe extern "C-unwind" fn aom_masked_sad8x16_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return masked_sad(
            src,
            src_stride,
            ref_0,
            ref_stride,
            second_pred,
            8,
            msk,
            msk_stride,
            8,
            16,
        );
    } else {
        return masked_sad(
            src,
            src_stride,
            second_pred,
            8,
            ref_0,
            ref_stride,
            msk,
            msk_stride,
            8,
            16,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_masked_sad8x8_c")]
pub unsafe extern "C-unwind" fn aom_masked_sad8x8_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return masked_sad(
            src,
            src_stride,
            ref_0,
            ref_stride,
            second_pred,
            8,
            msk,
            msk_stride,
            8,
            8,
        );
    } else {
        return masked_sad(
            src,
            src_stride,
            second_pred,
            8,
            ref_0,
            ref_stride,
            msk,
            msk_stride,
            8,
            8,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_masked_sad8x4_c")]
pub unsafe extern "C-unwind" fn aom_masked_sad8x4_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return masked_sad(
            src,
            src_stride,
            ref_0,
            ref_stride,
            second_pred,
            8,
            msk,
            msk_stride,
            8,
            4,
        );
    } else {
        return masked_sad(
            src,
            src_stride,
            second_pred,
            8,
            ref_0,
            ref_stride,
            msk,
            msk_stride,
            8,
            4,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_masked_sad4x8_c")]
pub unsafe extern "C-unwind" fn aom_masked_sad4x8_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return masked_sad(
            src,
            src_stride,
            ref_0,
            ref_stride,
            second_pred,
            4,
            msk,
            msk_stride,
            4,
            8,
        );
    } else {
        return masked_sad(
            src,
            src_stride,
            second_pred,
            4,
            ref_0,
            ref_stride,
            msk,
            msk_stride,
            4,
            8,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_masked_sad4x4_c")]
pub unsafe extern "C-unwind" fn aom_masked_sad4x4_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return masked_sad(
            src,
            src_stride,
            ref_0,
            ref_stride,
            second_pred,
            4,
            msk,
            msk_stride,
            4,
            4,
        );
    } else {
        return masked_sad(
            src,
            src_stride,
            second_pred,
            4,
            ref_0,
            ref_stride,
            msk,
            msk_stride,
            4,
            4,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_masked_sad4x16_c")]
pub unsafe extern "C-unwind" fn aom_masked_sad4x16_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return masked_sad(
            src,
            src_stride,
            ref_0,
            ref_stride,
            second_pred,
            4,
            msk,
            msk_stride,
            4,
            16,
        );
    } else {
        return masked_sad(
            src,
            src_stride,
            second_pred,
            4,
            ref_0,
            ref_stride,
            msk,
            msk_stride,
            4,
            16,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_masked_sad16x4_c")]
pub unsafe extern "C-unwind" fn aom_masked_sad16x4_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return masked_sad(
            src,
            src_stride,
            ref_0,
            ref_stride,
            second_pred,
            16,
            msk,
            msk_stride,
            16,
            4,
        );
    } else {
        return masked_sad(
            src,
            src_stride,
            second_pred,
            16,
            ref_0,
            ref_stride,
            msk,
            msk_stride,
            16,
            4,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_masked_sad8x32_c")]
pub unsafe extern "C-unwind" fn aom_masked_sad8x32_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return masked_sad(
            src,
            src_stride,
            ref_0,
            ref_stride,
            second_pred,
            8,
            msk,
            msk_stride,
            8,
            32,
        );
    } else {
        return masked_sad(
            src,
            src_stride,
            second_pred,
            8,
            ref_0,
            ref_stride,
            msk,
            msk_stride,
            8,
            32,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_masked_sad32x8_c")]
pub unsafe extern "C-unwind" fn aom_masked_sad32x8_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return masked_sad(
            src,
            src_stride,
            ref_0,
            ref_stride,
            second_pred,
            32,
            msk,
            msk_stride,
            32,
            8,
        );
    } else {
        return masked_sad(
            src,
            src_stride,
            second_pred,
            32,
            ref_0,
            ref_stride,
            msk,
            msk_stride,
            32,
            8,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_masked_sad16x64_c")]
pub unsafe extern "C-unwind" fn aom_masked_sad16x64_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return masked_sad(
            src,
            src_stride,
            ref_0,
            ref_stride,
            second_pred,
            16,
            msk,
            msk_stride,
            16,
            64,
        );
    } else {
        return masked_sad(
            src,
            src_stride,
            second_pred,
            16,
            ref_0,
            ref_stride,
            msk,
            msk_stride,
            16,
            64,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_masked_sad64x16_c")]
pub unsafe extern "C-unwind" fn aom_masked_sad64x16_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return masked_sad(
            src,
            src_stride,
            ref_0,
            ref_stride,
            second_pred,
            64,
            msk,
            msk_stride,
            64,
            16,
        );
    } else {
        return masked_sad(
            src,
            src_stride,
            second_pred,
            64,
            ref_0,
            ref_stride,
            msk,
            msk_stride,
            64,
            16,
        );
    };
}
#[inline]
unsafe extern "C-unwind" fn highbd_masked_sad(
    src8: *const u8,
    src_stride: i32,
    a8: *const u8,
    a_stride: i32,
    b8: *const u8,
    b_stride: i32,
    mut m: *const u8,
    m_stride: i32,
    width: i32,
    height: i32,
) -> u32 {
    let mut y: i32 = 0;
    let mut x: i32 = 0;
    let mut sad: u32 = 0 as u32;
    let mut src: *const u16 = ((src8 as usize) << 1) as *mut u16;
    let mut a: *const u16 = ((a8 as usize) << 1) as *mut u16;
    let mut b: *const u16 = ((b8 as usize) << 1) as *mut u16;
    y = 0;
    while y < height {
        x = 0;
        while x < width {
            let pred: u16 = (*m.offset(x as isize) as i32 * *a.offset(x as isize) as i32
                + ((1 << 6) - *m.offset(x as isize) as i32) * *b.offset(x as isize) as i32
                + (1 << 6 >> 1)
                >> 6) as u16;
            sad = sad.wrapping_add(abs(pred as i32 - *src.offset(x as isize) as i32) as u32);
            x += 1;
        }
        src = src.offset(src_stride as isize);
        a = a.offset(a_stride as isize);
        b = b.offset(b_stride as isize);
        m = m.offset(m_stride as isize);
        y += 1;
    }
    return sad;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_masked_sad128x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_masked_sad128x128_c(
    src8: *const u8,
    src_stride: i32,
    ref8: *const u8,
    ref_stride: i32,
    second_pred8: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return highbd_masked_sad(
            src8,
            src_stride,
            ref8,
            ref_stride,
            second_pred8,
            128,
            msk,
            msk_stride,
            128,
            128,
        );
    } else {
        return highbd_masked_sad(
            src8,
            src_stride,
            second_pred8,
            128,
            ref8,
            ref_stride,
            msk,
            msk_stride,
            128,
            128,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_masked_sad128x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_masked_sad128x64_c(
    src8: *const u8,
    src_stride: i32,
    ref8: *const u8,
    ref_stride: i32,
    second_pred8: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return highbd_masked_sad(
            src8,
            src_stride,
            ref8,
            ref_stride,
            second_pred8,
            128,
            msk,
            msk_stride,
            128,
            64,
        );
    } else {
        return highbd_masked_sad(
            src8,
            src_stride,
            second_pred8,
            128,
            ref8,
            ref_stride,
            msk,
            msk_stride,
            128,
            64,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_masked_sad64x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_masked_sad64x128_c(
    src8: *const u8,
    src_stride: i32,
    ref8: *const u8,
    ref_stride: i32,
    second_pred8: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return highbd_masked_sad(
            src8,
            src_stride,
            ref8,
            ref_stride,
            second_pred8,
            64,
            msk,
            msk_stride,
            64,
            128,
        );
    } else {
        return highbd_masked_sad(
            src8,
            src_stride,
            second_pred8,
            64,
            ref8,
            ref_stride,
            msk,
            msk_stride,
            64,
            128,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_masked_sad64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_masked_sad64x64_c(
    src8: *const u8,
    src_stride: i32,
    ref8: *const u8,
    ref_stride: i32,
    second_pred8: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return highbd_masked_sad(
            src8,
            src_stride,
            ref8,
            ref_stride,
            second_pred8,
            64,
            msk,
            msk_stride,
            64,
            64,
        );
    } else {
        return highbd_masked_sad(
            src8,
            src_stride,
            second_pred8,
            64,
            ref8,
            ref_stride,
            msk,
            msk_stride,
            64,
            64,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_masked_sad64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_masked_sad64x32_c(
    src8: *const u8,
    src_stride: i32,
    ref8: *const u8,
    ref_stride: i32,
    second_pred8: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return highbd_masked_sad(
            src8,
            src_stride,
            ref8,
            ref_stride,
            second_pred8,
            64,
            msk,
            msk_stride,
            64,
            32,
        );
    } else {
        return highbd_masked_sad(
            src8,
            src_stride,
            second_pred8,
            64,
            ref8,
            ref_stride,
            msk,
            msk_stride,
            64,
            32,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_masked_sad32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_masked_sad32x64_c(
    src8: *const u8,
    src_stride: i32,
    ref8: *const u8,
    ref_stride: i32,
    second_pred8: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return highbd_masked_sad(
            src8,
            src_stride,
            ref8,
            ref_stride,
            second_pred8,
            32,
            msk,
            msk_stride,
            32,
            64,
        );
    } else {
        return highbd_masked_sad(
            src8,
            src_stride,
            second_pred8,
            32,
            ref8,
            ref_stride,
            msk,
            msk_stride,
            32,
            64,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_masked_sad32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_masked_sad32x32_c(
    src8: *const u8,
    src_stride: i32,
    ref8: *const u8,
    ref_stride: i32,
    second_pred8: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return highbd_masked_sad(
            src8,
            src_stride,
            ref8,
            ref_stride,
            second_pred8,
            32,
            msk,
            msk_stride,
            32,
            32,
        );
    } else {
        return highbd_masked_sad(
            src8,
            src_stride,
            second_pred8,
            32,
            ref8,
            ref_stride,
            msk,
            msk_stride,
            32,
            32,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_masked_sad32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_masked_sad32x16_c(
    src8: *const u8,
    src_stride: i32,
    ref8: *const u8,
    ref_stride: i32,
    second_pred8: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return highbd_masked_sad(
            src8,
            src_stride,
            ref8,
            ref_stride,
            second_pred8,
            32,
            msk,
            msk_stride,
            32,
            16,
        );
    } else {
        return highbd_masked_sad(
            src8,
            src_stride,
            second_pred8,
            32,
            ref8,
            ref_stride,
            msk,
            msk_stride,
            32,
            16,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_masked_sad16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_masked_sad16x32_c(
    src8: *const u8,
    src_stride: i32,
    ref8: *const u8,
    ref_stride: i32,
    second_pred8: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return highbd_masked_sad(
            src8,
            src_stride,
            ref8,
            ref_stride,
            second_pred8,
            16,
            msk,
            msk_stride,
            16,
            32,
        );
    } else {
        return highbd_masked_sad(
            src8,
            src_stride,
            second_pred8,
            16,
            ref8,
            ref_stride,
            msk,
            msk_stride,
            16,
            32,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_masked_sad16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_masked_sad16x16_c(
    src8: *const u8,
    src_stride: i32,
    ref8: *const u8,
    ref_stride: i32,
    second_pred8: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return highbd_masked_sad(
            src8,
            src_stride,
            ref8,
            ref_stride,
            second_pred8,
            16,
            msk,
            msk_stride,
            16,
            16,
        );
    } else {
        return highbd_masked_sad(
            src8,
            src_stride,
            second_pred8,
            16,
            ref8,
            ref_stride,
            msk,
            msk_stride,
            16,
            16,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_masked_sad16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_masked_sad16x8_c(
    src8: *const u8,
    src_stride: i32,
    ref8: *const u8,
    ref_stride: i32,
    second_pred8: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return highbd_masked_sad(
            src8,
            src_stride,
            ref8,
            ref_stride,
            second_pred8,
            16,
            msk,
            msk_stride,
            16,
            8,
        );
    } else {
        return highbd_masked_sad(
            src8,
            src_stride,
            second_pred8,
            16,
            ref8,
            ref_stride,
            msk,
            msk_stride,
            16,
            8,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_masked_sad8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_masked_sad8x16_c(
    src8: *const u8,
    src_stride: i32,
    ref8: *const u8,
    ref_stride: i32,
    second_pred8: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return highbd_masked_sad(
            src8,
            src_stride,
            ref8,
            ref_stride,
            second_pred8,
            8,
            msk,
            msk_stride,
            8,
            16,
        );
    } else {
        return highbd_masked_sad(
            src8,
            src_stride,
            second_pred8,
            8,
            ref8,
            ref_stride,
            msk,
            msk_stride,
            8,
            16,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_masked_sad8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_masked_sad8x8_c(
    src8: *const u8,
    src_stride: i32,
    ref8: *const u8,
    ref_stride: i32,
    second_pred8: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return highbd_masked_sad(
            src8,
            src_stride,
            ref8,
            ref_stride,
            second_pred8,
            8,
            msk,
            msk_stride,
            8,
            8,
        );
    } else {
        return highbd_masked_sad(
            src8,
            src_stride,
            second_pred8,
            8,
            ref8,
            ref_stride,
            msk,
            msk_stride,
            8,
            8,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_masked_sad8x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_masked_sad8x4_c(
    src8: *const u8,
    src_stride: i32,
    ref8: *const u8,
    ref_stride: i32,
    second_pred8: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return highbd_masked_sad(
            src8,
            src_stride,
            ref8,
            ref_stride,
            second_pred8,
            8,
            msk,
            msk_stride,
            8,
            4,
        );
    } else {
        return highbd_masked_sad(
            src8,
            src_stride,
            second_pred8,
            8,
            ref8,
            ref_stride,
            msk,
            msk_stride,
            8,
            4,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_masked_sad4x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_masked_sad4x8_c(
    src8: *const u8,
    src_stride: i32,
    ref8: *const u8,
    ref_stride: i32,
    second_pred8: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return highbd_masked_sad(
            src8,
            src_stride,
            ref8,
            ref_stride,
            second_pred8,
            4,
            msk,
            msk_stride,
            4,
            8,
        );
    } else {
        return highbd_masked_sad(
            src8,
            src_stride,
            second_pred8,
            4,
            ref8,
            ref_stride,
            msk,
            msk_stride,
            4,
            8,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_masked_sad4x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_masked_sad4x4_c(
    src8: *const u8,
    src_stride: i32,
    ref8: *const u8,
    ref_stride: i32,
    second_pred8: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return highbd_masked_sad(
            src8,
            src_stride,
            ref8,
            ref_stride,
            second_pred8,
            4,
            msk,
            msk_stride,
            4,
            4,
        );
    } else {
        return highbd_masked_sad(
            src8,
            src_stride,
            second_pred8,
            4,
            ref8,
            ref_stride,
            msk,
            msk_stride,
            4,
            4,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_masked_sad4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_masked_sad4x16_c(
    src8: *const u8,
    src_stride: i32,
    ref8: *const u8,
    ref_stride: i32,
    second_pred8: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return highbd_masked_sad(
            src8,
            src_stride,
            ref8,
            ref_stride,
            second_pred8,
            4,
            msk,
            msk_stride,
            4,
            16,
        );
    } else {
        return highbd_masked_sad(
            src8,
            src_stride,
            second_pred8,
            4,
            ref8,
            ref_stride,
            msk,
            msk_stride,
            4,
            16,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_masked_sad16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_masked_sad16x4_c(
    src8: *const u8,
    src_stride: i32,
    ref8: *const u8,
    ref_stride: i32,
    second_pred8: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return highbd_masked_sad(
            src8,
            src_stride,
            ref8,
            ref_stride,
            second_pred8,
            16,
            msk,
            msk_stride,
            16,
            4,
        );
    } else {
        return highbd_masked_sad(
            src8,
            src_stride,
            second_pred8,
            16,
            ref8,
            ref_stride,
            msk,
            msk_stride,
            16,
            4,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_masked_sad8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_masked_sad8x32_c(
    src8: *const u8,
    src_stride: i32,
    ref8: *const u8,
    ref_stride: i32,
    second_pred8: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return highbd_masked_sad(
            src8,
            src_stride,
            ref8,
            ref_stride,
            second_pred8,
            8,
            msk,
            msk_stride,
            8,
            32,
        );
    } else {
        return highbd_masked_sad(
            src8,
            src_stride,
            second_pred8,
            8,
            ref8,
            ref_stride,
            msk,
            msk_stride,
            8,
            32,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_masked_sad32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_masked_sad32x8_c(
    src8: *const u8,
    src_stride: i32,
    ref8: *const u8,
    ref_stride: i32,
    second_pred8: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return highbd_masked_sad(
            src8,
            src_stride,
            ref8,
            ref_stride,
            second_pred8,
            32,
            msk,
            msk_stride,
            32,
            8,
        );
    } else {
        return highbd_masked_sad(
            src8,
            src_stride,
            second_pred8,
            32,
            ref8,
            ref_stride,
            msk,
            msk_stride,
            32,
            8,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_masked_sad16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_masked_sad16x64_c(
    src8: *const u8,
    src_stride: i32,
    ref8: *const u8,
    ref_stride: i32,
    second_pred8: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return highbd_masked_sad(
            src8,
            src_stride,
            ref8,
            ref_stride,
            second_pred8,
            16,
            msk,
            msk_stride,
            16,
            64,
        );
    } else {
        return highbd_masked_sad(
            src8,
            src_stride,
            second_pred8,
            16,
            ref8,
            ref_stride,
            msk,
            msk_stride,
            16,
            64,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_masked_sad64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_masked_sad64x16_c(
    src8: *const u8,
    src_stride: i32,
    ref8: *const u8,
    ref_stride: i32,
    second_pred8: *const u8,
    msk: *const u8,
    msk_stride: i32,
    invert_mask: i32,
) -> u32 {
    if invert_mask == 0 {
        return highbd_masked_sad(
            src8,
            src_stride,
            ref8,
            ref_stride,
            second_pred8,
            64,
            msk,
            msk_stride,
            64,
            16,
        );
    } else {
        return highbd_masked_sad(
            src8,
            src_stride,
            second_pred8,
            64,
            ref8,
            ref_stride,
            msk,
            msk_stride,
            64,
            16,
        );
    };
}
#[inline]
unsafe extern "C-unwind" fn obmc_sad(
    mut pre: *const u8,
    pre_stride: i32,
    mut wsrc: *const i32,
    mut mask: *const i32,
    width: i32,
    height: i32,
) -> u32 {
    let mut y: i32 = 0;
    let mut x: i32 = 0;
    let mut sad: u32 = 0 as u32;
    y = 0;
    while y < height {
        x = 0;
        while x < width {
            sad = sad.wrapping_add(
                (abs(*wsrc.offset(x as isize)
                    - *pre.offset(x as isize) as i32 * *mask.offset(x as isize))
                    + (1 << 12 >> 1)
                    >> 12) as u32,
            );
            x += 1;
        }
        pre = pre.offset(pre_stride as isize);
        wsrc = wsrc.offset(width as isize);
        mask = mask.offset(width as isize);
        y += 1;
    }
    return sad;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_obmc_sad128x128_c")]
pub unsafe extern "C-unwind" fn aom_obmc_sad128x128_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return obmc_sad(ref_0, ref_stride, wsrc, mask, 128, 128);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_obmc_sad128x64_c")]
pub unsafe extern "C-unwind" fn aom_obmc_sad128x64_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return obmc_sad(ref_0, ref_stride, wsrc, mask, 128, 64);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_obmc_sad64x128_c")]
pub unsafe extern "C-unwind" fn aom_obmc_sad64x128_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return obmc_sad(ref_0, ref_stride, wsrc, mask, 64, 128);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_obmc_sad64x64_c")]
pub unsafe extern "C-unwind" fn aom_obmc_sad64x64_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return obmc_sad(ref_0, ref_stride, wsrc, mask, 64, 64);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_obmc_sad64x32_c")]
pub unsafe extern "C-unwind" fn aom_obmc_sad64x32_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return obmc_sad(ref_0, ref_stride, wsrc, mask, 64, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_obmc_sad32x64_c")]
pub unsafe extern "C-unwind" fn aom_obmc_sad32x64_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return obmc_sad(ref_0, ref_stride, wsrc, mask, 32, 64);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_obmc_sad32x32_c")]
pub unsafe extern "C-unwind" fn aom_obmc_sad32x32_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return obmc_sad(ref_0, ref_stride, wsrc, mask, 32, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_obmc_sad32x16_c")]
pub unsafe extern "C-unwind" fn aom_obmc_sad32x16_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return obmc_sad(ref_0, ref_stride, wsrc, mask, 32, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_obmc_sad16x32_c")]
pub unsafe extern "C-unwind" fn aom_obmc_sad16x32_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return obmc_sad(ref_0, ref_stride, wsrc, mask, 16, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_obmc_sad16x16_c")]
pub unsafe extern "C-unwind" fn aom_obmc_sad16x16_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return obmc_sad(ref_0, ref_stride, wsrc, mask, 16, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_obmc_sad16x8_c")]
pub unsafe extern "C-unwind" fn aom_obmc_sad16x8_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return obmc_sad(ref_0, ref_stride, wsrc, mask, 16, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_obmc_sad8x16_c")]
pub unsafe extern "C-unwind" fn aom_obmc_sad8x16_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return obmc_sad(ref_0, ref_stride, wsrc, mask, 8, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_obmc_sad8x8_c")]
pub unsafe extern "C-unwind" fn aom_obmc_sad8x8_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return obmc_sad(ref_0, ref_stride, wsrc, mask, 8, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_obmc_sad8x4_c")]
pub unsafe extern "C-unwind" fn aom_obmc_sad8x4_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return obmc_sad(ref_0, ref_stride, wsrc, mask, 8, 4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_obmc_sad4x8_c")]
pub unsafe extern "C-unwind" fn aom_obmc_sad4x8_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return obmc_sad(ref_0, ref_stride, wsrc, mask, 4, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_obmc_sad4x4_c")]
pub unsafe extern "C-unwind" fn aom_obmc_sad4x4_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return obmc_sad(ref_0, ref_stride, wsrc, mask, 4, 4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_obmc_sad4x16_c")]
pub unsafe extern "C-unwind" fn aom_obmc_sad4x16_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return obmc_sad(ref_0, ref_stride, wsrc, mask, 4, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_obmc_sad16x4_c")]
pub unsafe extern "C-unwind" fn aom_obmc_sad16x4_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return obmc_sad(ref_0, ref_stride, wsrc, mask, 16, 4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_obmc_sad8x32_c")]
pub unsafe extern "C-unwind" fn aom_obmc_sad8x32_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return obmc_sad(ref_0, ref_stride, wsrc, mask, 8, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_obmc_sad32x8_c")]
pub unsafe extern "C-unwind" fn aom_obmc_sad32x8_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return obmc_sad(ref_0, ref_stride, wsrc, mask, 32, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_obmc_sad16x64_c")]
pub unsafe extern "C-unwind" fn aom_obmc_sad16x64_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return obmc_sad(ref_0, ref_stride, wsrc, mask, 16, 64);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_obmc_sad64x16_c")]
pub unsafe extern "C-unwind" fn aom_obmc_sad64x16_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return obmc_sad(ref_0, ref_stride, wsrc, mask, 64, 16);
}
#[inline]
unsafe extern "C-unwind" fn highbd_obmc_sad(
    pre8: *const u8,
    pre_stride: i32,
    mut wsrc: *const i32,
    mut mask: *const i32,
    width: i32,
    height: i32,
) -> u32 {
    let mut y: i32 = 0;
    let mut x: i32 = 0;
    let mut sad: u32 = 0 as u32;
    let mut pre: *const u16 = ((pre8 as usize) << 1) as *mut u16;
    y = 0;
    while y < height {
        x = 0;
        while x < width {
            sad = sad.wrapping_add(
                (abs(*wsrc.offset(x as isize)
                    - *pre.offset(x as isize) as i32 * *mask.offset(x as isize))
                    + (1 << 12 >> 1)
                    >> 12) as u32,
            );
            x += 1;
        }
        pre = pre.offset(pre_stride as isize);
        wsrc = wsrc.offset(width as isize);
        mask = mask.offset(width as isize);
        y += 1;
    }
    return sad;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_obmc_sad128x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_obmc_sad128x128_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return highbd_obmc_sad(ref_0, ref_stride, wsrc, mask, 128, 128);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_obmc_sad128x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_obmc_sad128x64_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return highbd_obmc_sad(ref_0, ref_stride, wsrc, mask, 128, 64);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_obmc_sad64x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_obmc_sad64x128_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return highbd_obmc_sad(ref_0, ref_stride, wsrc, mask, 64, 128);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_obmc_sad64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_obmc_sad64x64_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return highbd_obmc_sad(ref_0, ref_stride, wsrc, mask, 64, 64);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_obmc_sad64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_obmc_sad64x32_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return highbd_obmc_sad(ref_0, ref_stride, wsrc, mask, 64, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_obmc_sad32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_obmc_sad32x64_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return highbd_obmc_sad(ref_0, ref_stride, wsrc, mask, 32, 64);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_obmc_sad32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_obmc_sad32x32_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return highbd_obmc_sad(ref_0, ref_stride, wsrc, mask, 32, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_obmc_sad32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_obmc_sad32x16_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return highbd_obmc_sad(ref_0, ref_stride, wsrc, mask, 32, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_obmc_sad16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_obmc_sad16x32_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return highbd_obmc_sad(ref_0, ref_stride, wsrc, mask, 16, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_obmc_sad16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_obmc_sad16x16_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return highbd_obmc_sad(ref_0, ref_stride, wsrc, mask, 16, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_obmc_sad16x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_obmc_sad16x8_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return highbd_obmc_sad(ref_0, ref_stride, wsrc, mask, 16, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_obmc_sad8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_obmc_sad8x16_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return highbd_obmc_sad(ref_0, ref_stride, wsrc, mask, 8, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_obmc_sad8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_obmc_sad8x8_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return highbd_obmc_sad(ref_0, ref_stride, wsrc, mask, 8, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_obmc_sad8x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_obmc_sad8x4_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return highbd_obmc_sad(ref_0, ref_stride, wsrc, mask, 8, 4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_obmc_sad4x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_obmc_sad4x8_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return highbd_obmc_sad(ref_0, ref_stride, wsrc, mask, 4, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_obmc_sad4x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_obmc_sad4x4_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return highbd_obmc_sad(ref_0, ref_stride, wsrc, mask, 4, 4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_obmc_sad4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_obmc_sad4x16_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return highbd_obmc_sad(ref_0, ref_stride, wsrc, mask, 4, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_obmc_sad16x4_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_obmc_sad16x4_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return highbd_obmc_sad(ref_0, ref_stride, wsrc, mask, 16, 4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_obmc_sad8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_obmc_sad8x32_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return highbd_obmc_sad(ref_0, ref_stride, wsrc, mask, 8, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_obmc_sad32x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_obmc_sad32x8_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return highbd_obmc_sad(ref_0, ref_stride, wsrc, mask, 32, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_obmc_sad16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_obmc_sad16x64_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return highbd_obmc_sad(ref_0, ref_stride, wsrc, mask, 16, 64);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_obmc_sad64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_obmc_sad64x16_c(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    mask: *const i32,
) -> u32 {
    return highbd_obmc_sad(ref_0, ref_stride, wsrc, mask, 64, 16);
}
