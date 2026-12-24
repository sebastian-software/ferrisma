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

// Ported from upstream/aom/av1/common/cfl.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::av1::common::av1_rtcd::{
    cfl_get_luma_subsampling_420_hbd, cfl_get_luma_subsampling_420_lbd,
    cfl_get_luma_subsampling_422_hbd, cfl_get_luma_subsampling_422_lbd,
    cfl_get_luma_subsampling_444_hbd, cfl_get_luma_subsampling_444_lbd, cfl_get_predict_hbd_fn,
    cfl_get_predict_lbd_fn, cfl_get_subtract_average_fn,
};
use crate::av1::common::common_data::av1_ss_size_lookup;
use crate::types::*;
use libc::{memcpy, memset};

#[inline]
extern "C-unwind" fn clip_pixel(val: i32) -> u8 {
    return (if val > 255 {
        255
    } else if val < 0 {
        0
    } else {
        val
    }) as u8;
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
extern "C-unwind" fn clip_pixel_highbd(val: i32, bd: i32) -> u16 {
    match bd {
        10 => {
            return clamp(val, 0, 1023) as u16;
        }
        12 => {
            return clamp(val, 0, 4095) as u16;
        }
        8 | _ => {
            return clamp(val, 0, 255) as u16;
        }
    };
}
static block_size_wide: [u8; 22] = [
    4, 4, 8, 8, 8, 16, 16, 16, 32, 32, 32, 64, 64, 64, 128, 128, 4, 16, 8, 32, 16, 64,
];
static block_size_high: [u8; 22] = [
    4, 8, 4, 8, 16, 8, 16, 32, 16, 32, 64, 32, 64, 128, 64, 128, 16, 4, 32, 8, 64, 16,
];
static tx_size_wide: [i32; 19] = [
    4, 8, 16, 32, 64, 4, 8, 8, 16, 16, 32, 32, 64, 4, 16, 8, 32, 16, 64,
];
static tx_size_high: [i32; 19] = [
    4, 8, 16, 32, 64, 8, 4, 16, 8, 32, 16, 64, 32, 16, 4, 32, 8, 64, 16,
];
static tx_size_wide_log2: [i32; 19] = [2, 3, 4, 5, 6, 2, 3, 3, 4, 4, 5, 5, 6, 2, 4, 3, 5, 4, 6];
static tx_size_high_log2: [i32; 19] = [2, 3, 4, 5, 6, 3, 2, 4, 3, 5, 4, 6, 5, 4, 2, 5, 3, 6, 4];
#[inline]
unsafe extern "C-unwind" fn is_cur_buf_hbd(xd: *const MACROBLOCKD) -> i32 {
    return if (*(*xd).cur_buf).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        1
    } else {
        0
    };
}
#[inline]
unsafe extern "C-unwind" fn get_plane_block_size(
    bsize: BLOCK_SIZE,
    subsampling_x: i32,
    subsampling_y: i32,
) -> BLOCK_SIZE {
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1194 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"get_plane_block_size\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(subsampling_x >= 0 && subsampling_x < 2) {
        crate::platform::ferrisma_assert_fail(
            b"subsampling_x >= 0 && subsampling_x < 2\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1195 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"get_plane_block_size\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(subsampling_y >= 0 && subsampling_y < 2) {
        crate::platform::ferrisma_assert_fail(
            b"subsampling_y >= 0 && subsampling_y < 2\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1196 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"get_plane_block_size\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return av1_ss_size_lookup[bsize as usize][subsampling_x as usize][subsampling_y as usize];
}
#[inline]
unsafe extern "C-unwind" fn max_block_wide(
    xd: *const MACROBLOCKD,
    bsize: BLOCK_SIZE,
    plane: i32,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8 as *const core::ffi::c_char,
            1569 as u32,
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"max_block_wide\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut max_blocks_wide: i32 = block_size_wide[bsize as usize] as i32;
    if (*xd).mb_to_right_edge < 0 {
        let pd: *const macroblockd_plane =
            &*((*xd).plane).as_ptr().offset(plane as isize) as *const macroblockd_plane;
        max_blocks_wide += (*xd).mb_to_right_edge >> 3 + (*pd).subsampling_x;
    }
    return max_blocks_wide >> MI_SIZE_LOG2;
}
#[inline]
unsafe extern "C-unwind" fn max_block_high(
    xd: *const MACROBLOCKD,
    bsize: BLOCK_SIZE,
    plane: i32,
) -> i32 {
    let mut max_blocks_high: i32 = block_size_high[bsize as usize] as i32;
    if (*xd).mb_to_bottom_edge < 0 {
        let pd: *const macroblockd_plane =
            &*((*xd).plane).as_ptr().offset(plane as isize) as *const macroblockd_plane;
        max_blocks_high += (*xd).mb_to_bottom_edge >> 3 + (*pd).subsampling_y;
    }
    return max_blocks_high >> MI_SIZE_LOG2;
}
#[inline]
extern "C-unwind" fn get_sqr_tx_size(tx_dim: i32) -> TX_SIZE {
    match tx_dim {
        128 | 64 => return TX_64X64 as i32 as TX_SIZE,
        32 => return TX_32X32 as i32 as TX_SIZE,
        16 => return TX_16X16 as i32 as TX_SIZE,
        8 => return TX_8X8 as i32 as TX_SIZE,
        _ => return TX_4X4 as i32 as TX_SIZE,
    };
}
#[inline]
unsafe extern "C-unwind" fn get_tx_size(width: i32, height: i32) -> TX_SIZE {
    if width == height {
        return get_sqr_tx_size(width);
    }
    if width < height {
        if width + width == height {
            match width {
                4 => return TX_4X8 as i32 as TX_SIZE,
                8 => return TX_8X16 as i32 as TX_SIZE,
                16 => return TX_16X32 as i32 as TX_SIZE,
                32 => return TX_32X64 as i32 as TX_SIZE,
                _ => {}
            }
        } else {
            match width {
                4 => return TX_4X16 as i32 as TX_SIZE,
                8 => return TX_8X32 as i32 as TX_SIZE,
                16 => return TX_16X64 as i32 as TX_SIZE,
                _ => {}
            }
        }
    } else if height + height == width {
        match height {
            4 => return TX_8X4 as i32 as TX_SIZE,
            8 => return TX_16X8 as i32 as TX_SIZE,
            16 => return TX_32X16 as i32 as TX_SIZE,
            32 => return TX_64X32 as i32 as TX_SIZE,
            _ => {}
        }
    } else {
        match height {
            4 => return TX_16X4 as i32 as TX_SIZE,
            8 => return TX_32X8 as i32 as TX_SIZE,
            16 => return TX_64X16 as i32 as TX_SIZE,
            _ => {}
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
        crate::platform::ferrisma_assert_fail(
            b"0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8 as *const core::ffi::c_char,
            1745 as u32,
            (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"get_tx_size\0"))
                .as_ptr(),
        );
    } else {
    };
    return TX_4X4 as i32 as TX_SIZE;
}
#[inline]
unsafe extern "C-unwind" fn is_cfl_allowed(xd: *const MACROBLOCKD) -> CFL_ALLOWED_TYPE {
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    let bsize: BLOCK_SIZE = (*mbmi).bsize;
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/cfl.h\0" as *const u8 as *const core::ffi::c_char,
            22 as u32,
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"is_cfl_allowed\0"))
                .as_ptr(),
        );
    } else {
    };
    if (*xd).lossless[(*mbmi).segment_id() as usize] != 0 {
        let ssx: i32 = (*xd).plane[AOM_PLANE_U as usize].subsampling_x;
        let ssy: i32 = (*xd).plane[AOM_PLANE_U as usize].subsampling_y;
        let plane_bsize: i32 = get_plane_block_size(bsize, ssx, ssy) as i32;
        return (plane_bsize == BLOCK_4X4 as i32) as i32 as CFL_ALLOWED_TYPE;
    }
    return (block_size_wide[bsize as usize] as i32 <= 32
        && block_size_high[bsize as usize] as i32 <= 32) as i32 as CFL_ALLOWED_TYPE;
}
#[inline]
extern "C-unwind" fn get_scaled_luma_q0(alpha_q3: i32, pred_buf_q3: i16) -> i32 {
    let scaled_luma_q6: i32 = alpha_q3 * pred_buf_q3 as i32;
    return if scaled_luma_q6 < 0 {
        -(-scaled_luma_q6 + (1 << 6 >> 1) >> 6)
    } else {
        scaled_luma_q6 + (1 << 6 >> 1) >> 6
    };
}
#[inline]
unsafe extern "C-unwind" fn clear_cfl_dc_pred_cache_flags(cfl: *mut CFL_CTX) {
    (*cfl).use_dc_pred_cache = 0 != 0;
    (*cfl).dc_pred_is_cached[CFL_PRED_U as i32 as usize] = 0 != 0;
    (*cfl).dc_pred_is_cached[CFL_PRED_V as i32 as usize] = 0 != 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cfl_init")]
pub unsafe extern "C-unwind" fn cfl_init(cfl: *mut CFL_CTX, seq_params: *const SequenceHeader) {
    if cfg!(debug_assertions) as i32 != 0
        && !(block_size_wide[BLOCK_32X32 as i32 as usize] as i32 == 32)
    {
        crate::platform::ferrisma_assert_fail(
            b"block_size_wide[CFL_MAX_BLOCK_SIZE] == CFL_BUF_LINE\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/cfl.c\0" as *const u8 as *const core::ffi::c_char,
            19 as u32,
            (::core::mem::transmute::<[u8; 9], [core::ffi::c_char; 9]>(*b"cfl_init\0")).as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(block_size_high[BLOCK_32X32 as i32 as usize] as i32 == 32)
    {
        crate::platform::ferrisma_assert_fail(
            b"block_size_high[CFL_MAX_BLOCK_SIZE] == CFL_BUF_LINE\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/cfl.c\0" as *const u8 as *const core::ffi::c_char,
            20 as u32,
            (::core::mem::transmute::<[u8; 9], [core::ffi::c_char; 9]>(*b"cfl_init\0")).as_ptr(),
        );
    } else {
    };
    memset(
        &raw mut (*cfl).recon_buf_q3 as *mut [u16; 1024] as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[u16; 1024]>() as usize,
    );
    memset(
        &raw mut (*cfl).ac_buf_q3 as *mut [i16; 1024] as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[i16; 1024]>() as usize,
    );
    (*cfl).subsampling_x = (*seq_params).subsampling_x;
    (*cfl).subsampling_y = (*seq_params).subsampling_y;
    (*cfl).are_parameters_computed = 0;
    (*cfl).store_y = 0;
    clear_cfl_dc_pred_cache_flags(cfl);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cfl_store_dc_pred")]
pub unsafe extern "C-unwind" fn cfl_store_dc_pred(
    xd: *mut MACROBLOCKD,
    input: *const u8,
    pred_plane: CFL_PRED_TYPE,
    width: i32,
) {
    if cfg!(debug_assertions) as i32 != 0 && !((pred_plane as i32) < CFL_PRED_PLANES as i32) {
        crate::platform::ferrisma_assert_fail(
            b"pred_plane < CFL_PRED_PLANES\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/cfl.c\0" as *const u8 as *const core::ffi::c_char,
            35 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"cfl_store_dc_pred\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(width <= 32) {
        crate::platform::ferrisma_assert_fail(
            b"width <= CFL_BUF_LINE\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/cfl.c\0" as *const u8 as *const core::ffi::c_char,
            36 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"cfl_store_dc_pred\0"))
                .as_ptr(),
        );
    } else {
    };
    if is_cur_buf_hbd(xd) != 0 {
        let input_16: *mut u16 = ((input as usize) << 1) as *mut u16;
        memcpy(
            ((*xd).cfl.dc_pred_cache[pred_plane as usize]).as_mut_ptr() as *mut core::ffi::c_void,
            input_16 as *const core::ffi::c_void,
            (width << 1) as usize,
        );
        return;
    }
    memcpy(
        ((*xd).cfl.dc_pred_cache[pred_plane as usize]).as_mut_ptr() as *mut core::ffi::c_void,
        input as *const core::ffi::c_void,
        width as usize,
    );
}
unsafe extern "C-unwind" fn cfl_load_dc_pred_lbd(
    dc_pred_cache: *const i16,
    mut dst: *mut u8,
    dst_stride: i32,
    width: i32,
    height: i32,
) {
    let mut j: i32 = 0;
    while j < height {
        memcpy(
            dst as *mut core::ffi::c_void,
            dc_pred_cache as *const core::ffi::c_void,
            width as usize,
        );
        dst = dst.offset(dst_stride as isize);
        j += 1;
    }
}
unsafe extern "C-unwind" fn cfl_load_dc_pred_hbd(
    dc_pred_cache: *const i16,
    mut dst: *mut u16,
    dst_stride: i32,
    width: i32,
    height: i32,
) {
    let num_bytes: usize = (width << 1) as usize;
    let mut j: i32 = 0;
    while j < height {
        memcpy(
            dst as *mut core::ffi::c_void,
            dc_pred_cache as *const core::ffi::c_void,
            num_bytes,
        );
        dst = dst.offset(dst_stride as isize);
        j += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cfl_load_dc_pred")]
pub unsafe extern "C-unwind" fn cfl_load_dc_pred(
    xd: *mut MACROBLOCKD,
    dst: *mut u8,
    dst_stride: i32,
    tx_size: TX_SIZE,
    pred_plane: CFL_PRED_TYPE,
) {
    let width: i32 = tx_size_wide[tx_size as usize];
    let height: i32 = tx_size_high[tx_size as usize];
    if cfg!(debug_assertions) as i32 != 0 && !((pred_plane as i32) < CFL_PRED_PLANES as i32) {
        crate::platform::ferrisma_assert_fail(
            b"pred_plane < CFL_PRED_PLANES\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/cfl.c\0" as *const u8 as *const core::ffi::c_char,
            67 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"cfl_load_dc_pred\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(width <= 32) {
        crate::platform::ferrisma_assert_fail(
            b"width <= CFL_BUF_LINE\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/cfl.c\0" as *const u8 as *const core::ffi::c_char,
            68 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"cfl_load_dc_pred\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(height <= 32) {
        crate::platform::ferrisma_assert_fail(
            b"height <= CFL_BUF_LINE\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/cfl.c\0" as *const u8 as *const core::ffi::c_char,
            69 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"cfl_load_dc_pred\0"))
                .as_ptr(),
        );
    } else {
    };
    if is_cur_buf_hbd(xd) != 0 {
        let dst_16: *mut u16 = ((dst as usize) << 1) as *mut u16;
        cfl_load_dc_pred_hbd(
            ((*xd).cfl.dc_pred_cache[pred_plane as usize]).as_mut_ptr(),
            dst_16,
            dst_stride,
            width,
            height,
        );
        return;
    }
    cfl_load_dc_pred_lbd(
        ((*xd).cfl.dc_pred_cache[pred_plane as usize]).as_mut_ptr(),
        dst,
        dst_stride,
        width,
        height,
    );
}
#[inline]
unsafe extern "C-unwind" fn cfl_pad(cfl: *mut CFL_CTX, width: i32, height: i32) {
    let diff_width: i32 = width - (*cfl).buf_width;
    let diff_height: i32 = height - (*cfl).buf_height;
    if diff_width > 0 {
        let min_height: i32 = height - diff_height;
        let mut recon_buf_q3: *mut u16 = ((*cfl).recon_buf_q3)
            .as_mut_ptr()
            .offset((width - diff_width) as isize);
        let mut j: i32 = 0;
        while j < min_height {
            let last_pixel: u16 = *recon_buf_q3.offset(-1 as isize);
            if cfg!(debug_assertions) as i32 != 0
                && !(recon_buf_q3.offset(diff_width as isize)
                    <= ((*cfl).recon_buf_q3)
                        .as_mut_ptr()
                        .offset((32 * 32) as isize))
            {
                crate::platform::ferrisma_assert_fail(
                    b"recon_buf_q3 + diff_width <= cfl->recon_buf_q3 + CFL_BUF_SQUARE\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/cfl.c\0" as *const u8 as *const core::ffi::c_char,
                    92 as u32,
                    (::core::mem::transmute::<[u8; 8], [core::ffi::c_char; 8]>(*b"cfl_pad\0"))
                        .as_ptr(),
                );
            } else {
            };
            let mut i: i32 = 0;
            while i < diff_width {
                *recon_buf_q3.offset(i as isize) = last_pixel;
                i += 1;
            }
            recon_buf_q3 = recon_buf_q3.offset(CFL_BUF_LINE as isize);
            j += 1;
        }
        (*cfl).buf_width = width;
    }
    if diff_height > 0 {
        let mut recon_buf_q3_0: *mut u16 = ((*cfl).recon_buf_q3)
            .as_mut_ptr()
            .offset(((height - diff_height) * CFL_BUF_LINE) as isize);
        let mut j_0: i32 = 0;
        while j_0 < diff_height {
            let last_row_q3: *const u16 = recon_buf_q3_0.offset(-(CFL_BUF_LINE as isize));
            if cfg!(debug_assertions) as i32 != 0
                && !(recon_buf_q3_0.offset(width as isize)
                    <= ((*cfl).recon_buf_q3)
                        .as_mut_ptr()
                        .offset((32 * 32) as isize))
            {
                crate::platform::ferrisma_assert_fail(
                    b"recon_buf_q3 + width <= cfl->recon_buf_q3 + CFL_BUF_SQUARE\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/cfl.c\0" as *const u8 as *const core::ffi::c_char,
                    105 as u32,
                    (::core::mem::transmute::<[u8; 8], [core::ffi::c_char; 8]>(*b"cfl_pad\0"))
                        .as_ptr(),
                );
            } else {
            };
            let mut i_0: i32 = 0;
            while i_0 < width {
                *recon_buf_q3_0.offset(i_0 as isize) = *last_row_q3.offset(i_0 as isize);
                i_0 += 1;
            }
            recon_buf_q3_0 = recon_buf_q3_0.offset(CFL_BUF_LINE as isize);
            j_0 += 1;
        }
        (*cfl).buf_height = height;
    }
}
unsafe extern "C-unwind" fn subtract_average_c(
    mut src: *const u16,
    mut dst: *mut i16,
    width: i32,
    height: i32,
    round_offset: i32,
    num_pel_log2: i32,
) {
    let mut sum: i32 = round_offset;
    let mut recon: *const u16 = src;
    let mut j: i32 = 0;
    while j < height {
        let mut i: i32 = 0;
        while i < width {
            sum += *recon.offset(i as isize) as i32;
            i += 1;
        }
        recon = recon.offset(CFL_BUF_LINE as isize);
        j += 1;
    }
    let avg: i32 = sum >> num_pel_log2;
    let mut j_0: i32 = 0;
    while j_0 < height {
        let mut i_0: i32 = 0;
        while i_0 < width {
            *dst.offset(i_0 as isize) = (*src.offset(i_0 as isize) as i32 - avg) as i16;
            i_0 += 1;
        }
        src = src.offset(CFL_BUF_LINE as isize);
        dst = dst.offset(CFL_BUF_LINE as isize);
        j_0 += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subtract_average_32x32_c"
)]
pub unsafe extern "C-unwind" fn cfl_subtract_average_32x32_c(src: *const u16, dst: *mut i16) {
    subtract_average_c(src, dst, 32, 32, 512, 10);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subtract_average_8x4_c"
)]
pub unsafe extern "C-unwind" fn cfl_subtract_average_8x4_c(src: *const u16, dst: *mut i16) {
    subtract_average_c(src, dst, 8, 4, 16, 5);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subtract_average_8x16_c"
)]
pub unsafe extern "C-unwind" fn cfl_subtract_average_8x16_c(src: *const u16, dst: *mut i16) {
    subtract_average_c(src, dst, 8, 16, 64, 7);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subtract_average_16x8_c"
)]
pub unsafe extern "C-unwind" fn cfl_subtract_average_16x8_c(src: *const u16, dst: *mut i16) {
    subtract_average_c(src, dst, 16, 8, 64, 7);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subtract_average_16x32_c"
)]
pub unsafe extern "C-unwind" fn cfl_subtract_average_16x32_c(src: *const u16, dst: *mut i16) {
    subtract_average_c(src, dst, 16, 32, 256, 9);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subtract_average_32x16_c"
)]
pub unsafe extern "C-unwind" fn cfl_subtract_average_32x16_c(src: *const u16, dst: *mut i16) {
    subtract_average_c(src, dst, 32, 16, 256, 9);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subtract_average_4x16_c"
)]
pub unsafe extern "C-unwind" fn cfl_subtract_average_4x16_c(src: *const u16, dst: *mut i16) {
    subtract_average_c(src, dst, 4, 16, 32, 6);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subtract_average_16x4_c"
)]
pub unsafe extern "C-unwind" fn cfl_subtract_average_16x4_c(src: *const u16, dst: *mut i16) {
    subtract_average_c(src, dst, 16, 4, 32, 6);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subtract_average_8x32_c"
)]
pub unsafe extern "C-unwind" fn cfl_subtract_average_8x32_c(src: *const u16, dst: *mut i16) {
    subtract_average_c(src, dst, 8, 32, 128, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subtract_average_32x8_c"
)]
pub unsafe extern "C-unwind" fn cfl_subtract_average_32x8_c(src: *const u16, dst: *mut i16) {
    subtract_average_c(src, dst, 32, 8, 128, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_get_subtract_average_fn_c"
)]
pub extern "C-unwind" fn cfl_get_subtract_average_fn_c(
    tx_size: TX_SIZE,
) -> cfl_subtract_average_fn {
    static sub_avg: [cfl_subtract_average_fn; 19] = [
        Some(cfl_subtract_average_4x4_c),
        Some(cfl_subtract_average_8x8_c),
        Some(cfl_subtract_average_16x16_c),
        Some(cfl_subtract_average_32x32_c),
        None,
        Some(cfl_subtract_average_4x8_c),
        Some(cfl_subtract_average_8x4_c),
        Some(cfl_subtract_average_8x16_c),
        Some(cfl_subtract_average_16x8_c),
        Some(cfl_subtract_average_16x32_c),
        Some(cfl_subtract_average_32x16_c),
        None,
        None,
        Some(cfl_subtract_average_4x16_c),
        Some(cfl_subtract_average_16x4_c),
        Some(cfl_subtract_average_8x32_c),
        Some(cfl_subtract_average_32x8_c),
        None,
        None,
    ];
    return sub_avg[(tx_size as i32 % TX_SIZES_ALL as i32) as usize];
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subtract_average_4x4_c"
)]
pub unsafe extern "C-unwind" fn cfl_subtract_average_4x4_c(src: *const u16, dst: *mut i16) {
    subtract_average_c(src, dst, 4, 4, 8, 4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subtract_average_8x8_c"
)]
pub unsafe extern "C-unwind" fn cfl_subtract_average_8x8_c(src: *const u16, dst: *mut i16) {
    subtract_average_c(src, dst, 8, 8, 32, 6);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subtract_average_16x16_c"
)]
pub unsafe extern "C-unwind" fn cfl_subtract_average_16x16_c(src: *const u16, dst: *mut i16) {
    subtract_average_c(src, dst, 16, 16, 128, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subtract_average_4x8_c"
)]
pub unsafe extern "C-unwind" fn cfl_subtract_average_4x8_c(src: *const u16, dst: *mut i16) {
    subtract_average_c(src, dst, 4, 8, 16, 5);
}
#[inline]
extern "C-unwind" fn cfl_idx_to_alpha(
    alpha_idx: u8,
    joint_sign: i8,
    pred_type: CFL_PRED_TYPE,
) -> i32 {
    let alpha_sign: i32 = if pred_type as i32 == CFL_PRED_U as i32 {
        (joint_sign as i32 + 1) * 11 >> 5
    } else {
        joint_sign as i32 + 1 - CFL_SIGNS as i32 as i32 * ((joint_sign as i32 + 1) * 11 >> 5)
    };
    if alpha_sign == CFL_SIGN_ZERO as i32 {
        return 0;
    }
    let abs_alpha_q3: i32 = if pred_type as i32 == CFL_PRED_U as i32 {
        alpha_idx as i32 >> CFL_ALPHABET_SIZE_LOG2
    } else {
        alpha_idx as i32 & CFL_ALPHABET_SIZE - 1
    };
    return if alpha_sign == CFL_SIGN_POS as i32 {
        abs_alpha_q3 + 1
    } else {
        -abs_alpha_q3 - 1
    };
}
#[inline]
unsafe extern "C-unwind" fn cfl_predict_lbd_c(
    mut ac_buf_q3: *const i16,
    mut dst: *mut u8,
    dst_stride: i32,
    alpha_q3: i32,
    width: i32,
    height: i32,
) {
    let mut j: i32 = 0;
    while j < height {
        let mut i: i32 = 0;
        while i < width {
            *dst.offset(i as isize) = clip_pixel(
                get_scaled_luma_q0(alpha_q3, *ac_buf_q3.offset(i as isize))
                    + *dst.offset(i as isize) as i32,
            );
            i += 1;
        }
        dst = dst.offset(dst_stride as isize);
        ac_buf_q3 = ac_buf_q3.offset(CFL_BUF_LINE as isize);
        j += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_predict_lbd_8x16_c"
)]
pub unsafe extern "C-unwind" fn cfl_predict_lbd_8x16_c(
    pred_buf_q3: *const i16,
    dst: *mut u8,
    dst_stride: i32,
    alpha_q3: i32,
) {
    cfl_predict_lbd_c(pred_buf_q3, dst, dst_stride, alpha_q3, 8, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_predict_lbd_16x8_c"
)]
pub unsafe extern "C-unwind" fn cfl_predict_lbd_16x8_c(
    pred_buf_q3: *const i16,
    dst: *mut u8,
    dst_stride: i32,
    alpha_q3: i32,
) {
    cfl_predict_lbd_c(pred_buf_q3, dst, dst_stride, alpha_q3, 16, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_predict_lbd_16x32_c"
)]
pub unsafe extern "C-unwind" fn cfl_predict_lbd_16x32_c(
    pred_buf_q3: *const i16,
    dst: *mut u8,
    dst_stride: i32,
    alpha_q3: i32,
) {
    cfl_predict_lbd_c(pred_buf_q3, dst, dst_stride, alpha_q3, 16, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_predict_lbd_32x16_c"
)]
pub unsafe extern "C-unwind" fn cfl_predict_lbd_32x16_c(
    pred_buf_q3: *const i16,
    dst: *mut u8,
    dst_stride: i32,
    alpha_q3: i32,
) {
    cfl_predict_lbd_c(pred_buf_q3, dst, dst_stride, alpha_q3, 32, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_predict_lbd_4x16_c"
)]
pub unsafe extern "C-unwind" fn cfl_predict_lbd_4x16_c(
    pred_buf_q3: *const i16,
    dst: *mut u8,
    dst_stride: i32,
    alpha_q3: i32,
) {
    cfl_predict_lbd_c(pred_buf_q3, dst, dst_stride, alpha_q3, 4, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_predict_lbd_16x4_c"
)]
pub unsafe extern "C-unwind" fn cfl_predict_lbd_16x4_c(
    pred_buf_q3: *const i16,
    dst: *mut u8,
    dst_stride: i32,
    alpha_q3: i32,
) {
    cfl_predict_lbd_c(pred_buf_q3, dst, dst_stride, alpha_q3, 16, 4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_predict_lbd_8x32_c"
)]
pub unsafe extern "C-unwind" fn cfl_predict_lbd_8x32_c(
    pred_buf_q3: *const i16,
    dst: *mut u8,
    dst_stride: i32,
    alpha_q3: i32,
) {
    cfl_predict_lbd_c(pred_buf_q3, dst, dst_stride, alpha_q3, 8, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cfl_predict_lbd_4x4_c")]
pub unsafe extern "C-unwind" fn cfl_predict_lbd_4x4_c(
    pred_buf_q3: *const i16,
    dst: *mut u8,
    dst_stride: i32,
    alpha_q3: i32,
) {
    cfl_predict_lbd_c(pred_buf_q3, dst, dst_stride, alpha_q3, 4, 4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_predict_lbd_32x8_c"
)]
pub unsafe extern "C-unwind" fn cfl_predict_lbd_32x8_c(
    pred_buf_q3: *const i16,
    dst: *mut u8,
    dst_stride: i32,
    alpha_q3: i32,
) {
    cfl_predict_lbd_c(pred_buf_q3, dst, dst_stride, alpha_q3, 32, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_get_predict_lbd_fn_c"
)]
pub unsafe extern "C-unwind" fn cfl_get_predict_lbd_fn_c(tx_size: TX_SIZE) -> cfl_predict_lbd_fn {
    static mut pred: [cfl_predict_lbd_fn; 19] = [
        Some(cfl_predict_lbd_4x4_c),
        Some(cfl_predict_lbd_8x8_c),
        Some(cfl_predict_lbd_16x16_c),
        Some(cfl_predict_lbd_32x32_c),
        None,
        Some(cfl_predict_lbd_4x8_c),
        Some(cfl_predict_lbd_8x4_c),
        Some(cfl_predict_lbd_8x16_c),
        Some(cfl_predict_lbd_16x8_c),
        Some(cfl_predict_lbd_16x32_c),
        Some(cfl_predict_lbd_32x16_c),
        None,
        None,
        Some(cfl_predict_lbd_4x16_c),
        Some(cfl_predict_lbd_16x4_c),
        Some(cfl_predict_lbd_8x32_c),
        Some(cfl_predict_lbd_32x8_c),
        None,
        None,
    ];
    return pred[(tx_size as i32 % TX_SIZES_ALL as i32) as usize];
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cfl_predict_lbd_8x4_c")]
pub unsafe extern "C-unwind" fn cfl_predict_lbd_8x4_c(
    pred_buf_q3: *const i16,
    dst: *mut u8,
    dst_stride: i32,
    alpha_q3: i32,
) {
    cfl_predict_lbd_c(pred_buf_q3, dst, dst_stride, alpha_q3, 8, 4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cfl_predict_lbd_4x8_c")]
pub unsafe extern "C-unwind" fn cfl_predict_lbd_4x8_c(
    pred_buf_q3: *const i16,
    dst: *mut u8,
    dst_stride: i32,
    alpha_q3: i32,
) {
    cfl_predict_lbd_c(pred_buf_q3, dst, dst_stride, alpha_q3, 4, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_predict_lbd_32x32_c"
)]
pub unsafe extern "C-unwind" fn cfl_predict_lbd_32x32_c(
    pred_buf_q3: *const i16,
    dst: *mut u8,
    dst_stride: i32,
    alpha_q3: i32,
) {
    cfl_predict_lbd_c(pred_buf_q3, dst, dst_stride, alpha_q3, 32, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_predict_lbd_16x16_c"
)]
pub unsafe extern "C-unwind" fn cfl_predict_lbd_16x16_c(
    pred_buf_q3: *const i16,
    dst: *mut u8,
    dst_stride: i32,
    alpha_q3: i32,
) {
    cfl_predict_lbd_c(pred_buf_q3, dst, dst_stride, alpha_q3, 16, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cfl_predict_lbd_8x8_c")]
pub unsafe extern "C-unwind" fn cfl_predict_lbd_8x8_c(
    pred_buf_q3: *const i16,
    dst: *mut u8,
    dst_stride: i32,
    alpha_q3: i32,
) {
    cfl_predict_lbd_c(pred_buf_q3, dst, dst_stride, alpha_q3, 8, 8);
}
#[inline]
unsafe extern "C-unwind" fn cfl_predict_hbd_c(
    mut ac_buf_q3: *const i16,
    mut dst: *mut u16,
    dst_stride: i32,
    alpha_q3: i32,
    bit_depth: i32,
    width: i32,
    height: i32,
) {
    let mut j: i32 = 0;
    while j < height {
        let mut i: i32 = 0;
        while i < width {
            *dst.offset(i as isize) = clip_pixel_highbd(
                get_scaled_luma_q0(alpha_q3, *ac_buf_q3.offset(i as isize))
                    + *dst.offset(i as isize) as i32,
                bit_depth,
            );
            i += 1;
        }
        dst = dst.offset(dst_stride as isize);
        ac_buf_q3 = ac_buf_q3.offset(CFL_BUF_LINE as isize);
        j += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_get_predict_hbd_fn_c"
)]
pub unsafe extern "C-unwind" fn cfl_get_predict_hbd_fn_c(tx_size: TX_SIZE) -> cfl_predict_hbd_fn {
    static mut pred: [cfl_predict_hbd_fn; 19] = [
        Some(cfl_predict_hbd_4x4_c),
        Some(cfl_predict_hbd_8x8_c),
        Some(cfl_predict_hbd_16x16_c),
        Some(cfl_predict_hbd_32x32_c),
        None,
        Some(cfl_predict_hbd_4x8_c),
        Some(cfl_predict_hbd_8x4_c),
        Some(cfl_predict_hbd_8x16_c),
        Some(cfl_predict_hbd_16x8_c),
        Some(cfl_predict_hbd_16x32_c),
        Some(cfl_predict_hbd_32x16_c),
        None,
        None,
        Some(cfl_predict_hbd_4x16_c),
        Some(cfl_predict_hbd_16x4_c),
        Some(cfl_predict_hbd_8x32_c),
        Some(cfl_predict_hbd_32x8_c),
        None,
        None,
    ];
    return pred[(tx_size as i32 % TX_SIZES_ALL as i32) as usize];
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_predict_hbd_8x16_c"
)]
pub unsafe extern "C-unwind" fn cfl_predict_hbd_8x16_c(
    pred_buf_q3: *const i16,
    dst: *mut u16,
    dst_stride: i32,
    alpha_q3: i32,
    bd: i32,
) {
    cfl_predict_hbd_c(pred_buf_q3, dst, dst_stride, alpha_q3, bd, 8, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_predict_hbd_32x8_c"
)]
pub unsafe extern "C-unwind" fn cfl_predict_hbd_32x8_c(
    pred_buf_q3: *const i16,
    dst: *mut u16,
    dst_stride: i32,
    alpha_q3: i32,
    bd: i32,
) {
    cfl_predict_hbd_c(pred_buf_q3, dst, dst_stride, alpha_q3, bd, 32, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_predict_hbd_16x16_c"
)]
pub unsafe extern "C-unwind" fn cfl_predict_hbd_16x16_c(
    pred_buf_q3: *const i16,
    dst: *mut u16,
    dst_stride: i32,
    alpha_q3: i32,
    bd: i32,
) {
    cfl_predict_hbd_c(pred_buf_q3, dst, dst_stride, alpha_q3, bd, 16, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_predict_hbd_32x32_c"
)]
pub unsafe extern "C-unwind" fn cfl_predict_hbd_32x32_c(
    pred_buf_q3: *const i16,
    dst: *mut u16,
    dst_stride: i32,
    alpha_q3: i32,
    bd: i32,
) {
    cfl_predict_hbd_c(pred_buf_q3, dst, dst_stride, alpha_q3, bd, 32, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cfl_predict_hbd_4x8_c")]
pub unsafe extern "C-unwind" fn cfl_predict_hbd_4x8_c(
    pred_buf_q3: *const i16,
    dst: *mut u16,
    dst_stride: i32,
    alpha_q3: i32,
    bd: i32,
) {
    cfl_predict_hbd_c(pred_buf_q3, dst, dst_stride, alpha_q3, bd, 4, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cfl_predict_hbd_8x4_c")]
pub unsafe extern "C-unwind" fn cfl_predict_hbd_8x4_c(
    pred_buf_q3: *const i16,
    dst: *mut u16,
    dst_stride: i32,
    alpha_q3: i32,
    bd: i32,
) {
    cfl_predict_hbd_c(pred_buf_q3, dst, dst_stride, alpha_q3, bd, 8, 4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cfl_predict_hbd_8x8_c")]
pub unsafe extern "C-unwind" fn cfl_predict_hbd_8x8_c(
    pred_buf_q3: *const i16,
    dst: *mut u16,
    dst_stride: i32,
    alpha_q3: i32,
    bd: i32,
) {
    cfl_predict_hbd_c(pred_buf_q3, dst, dst_stride, alpha_q3, bd, 8, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_predict_hbd_16x8_c"
)]
pub unsafe extern "C-unwind" fn cfl_predict_hbd_16x8_c(
    pred_buf_q3: *const i16,
    dst: *mut u16,
    dst_stride: i32,
    alpha_q3: i32,
    bd: i32,
) {
    cfl_predict_hbd_c(pred_buf_q3, dst, dst_stride, alpha_q3, bd, 16, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cfl_predict_hbd_4x4_c")]
pub unsafe extern "C-unwind" fn cfl_predict_hbd_4x4_c(
    pred_buf_q3: *const i16,
    dst: *mut u16,
    dst_stride: i32,
    alpha_q3: i32,
    bd: i32,
) {
    cfl_predict_hbd_c(pred_buf_q3, dst, dst_stride, alpha_q3, bd, 4, 4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_predict_hbd_8x32_c"
)]
pub unsafe extern "C-unwind" fn cfl_predict_hbd_8x32_c(
    pred_buf_q3: *const i16,
    dst: *mut u16,
    dst_stride: i32,
    alpha_q3: i32,
    bd: i32,
) {
    cfl_predict_hbd_c(pred_buf_q3, dst, dst_stride, alpha_q3, bd, 8, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_predict_hbd_16x4_c"
)]
pub unsafe extern "C-unwind" fn cfl_predict_hbd_16x4_c(
    pred_buf_q3: *const i16,
    dst: *mut u16,
    dst_stride: i32,
    alpha_q3: i32,
    bd: i32,
) {
    cfl_predict_hbd_c(pred_buf_q3, dst, dst_stride, alpha_q3, bd, 16, 4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_predict_hbd_4x16_c"
)]
pub unsafe extern "C-unwind" fn cfl_predict_hbd_4x16_c(
    pred_buf_q3: *const i16,
    dst: *mut u16,
    dst_stride: i32,
    alpha_q3: i32,
    bd: i32,
) {
    cfl_predict_hbd_c(pred_buf_q3, dst, dst_stride, alpha_q3, bd, 4, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_predict_hbd_32x16_c"
)]
pub unsafe extern "C-unwind" fn cfl_predict_hbd_32x16_c(
    pred_buf_q3: *const i16,
    dst: *mut u16,
    dst_stride: i32,
    alpha_q3: i32,
    bd: i32,
) {
    cfl_predict_hbd_c(pred_buf_q3, dst, dst_stride, alpha_q3, bd, 32, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_predict_hbd_16x32_c"
)]
pub unsafe extern "C-unwind" fn cfl_predict_hbd_16x32_c(
    pred_buf_q3: *const i16,
    dst: *mut u16,
    dst_stride: i32,
    alpha_q3: i32,
    bd: i32,
) {
    cfl_predict_hbd_c(pred_buf_q3, dst, dst_stride, alpha_q3, bd, 16, 32);
}
unsafe extern "C-unwind" fn cfl_compute_parameters(xd: *mut MACROBLOCKD, tx_size: TX_SIZE) {
    let cfl: *mut CFL_CTX = &raw mut (*xd).cfl;
    if cfg!(debug_assertions) as i32 != 0 && !((*cfl).are_parameters_computed == 0) {
        crate::platform::ferrisma_assert_fail(
            b"cfl->are_parameters_computed == 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/cfl.c\0" as *const u8 as *const core::ffi::c_char,
            181 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"cfl_compute_parameters\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    cfl_pad(
        cfl,
        tx_size_wide[tx_size as usize],
        tx_size_high[tx_size as usize],
    );
    (cfl_get_subtract_average_fn.expect("non-null function pointer")(tx_size))
        .expect("non-null function pointer")(
        ((*cfl).recon_buf_q3).as_mut_ptr(),
        ((*cfl).ac_buf_q3).as_mut_ptr(),
    );
    (*cfl).are_parameters_computed = 1;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_cfl_predict_block")]
pub unsafe extern "C-unwind" fn av1_cfl_predict_block(
    xd: *mut MACROBLOCKD,
    dst: *mut u8,
    dst_stride: i32,
    tx_size: TX_SIZE,
    plane: i32,
) {
    let cfl: *mut CFL_CTX = &raw mut (*xd).cfl;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    if cfg!(debug_assertions) as i32 != 0 && is_cfl_allowed(xd) == 0 {
        crate::platform::ferrisma_assert_fail(
            b"is_cfl_allowed(xd)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/cfl.c\0" as *const u8 as *const core::ffi::c_char,
            192 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"av1_cfl_predict_block\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if (*cfl).are_parameters_computed == 0 {
        cfl_compute_parameters(xd, tx_size);
    }
    let alpha_q3: i32 = cfl_idx_to_alpha(
        (*mbmi).cfl_alpha_idx,
        (*mbmi).cfl_alpha_signs,
        (plane - 1) as CFL_PRED_TYPE,
    ) as i32;
    if cfg!(debug_assertions) as i32 != 0
        && !((tx_size_high[tx_size as usize] - 1) * 32 + tx_size_wide[tx_size as usize] <= 32 * 32)
    {
        crate::platform::ferrisma_assert_fail(
            b"(tx_size_high[tx_size] - 1) * CFL_BUF_LINE + tx_size_wide[tx_size] <= CFL_BUF_SQUARE\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/cfl.c\0" as *const u8 as *const core::ffi::c_char,
            199 as u32,
            (::core::mem::transmute::<
                [u8; 22],
                [core::ffi::c_char; 22],
            >(*b"av1_cfl_predict_block\0"))
                .as_ptr(),
        );
    } else {
    };
    if is_cur_buf_hbd(xd) != 0 {
        let dst_16: *mut u16 = ((dst as usize) << 1) as *mut u16;
        (cfl_get_predict_hbd_fn.expect("non-null function pointer")(tx_size))
            .expect("non-null function pointer")(
            ((*cfl).ac_buf_q3).as_mut_ptr(),
            dst_16,
            dst_stride,
            alpha_q3,
            (*xd).bd,
        );
        return;
    }
    (cfl_get_predict_lbd_fn.expect("non-null function pointer")(tx_size))
        .expect("non-null function pointer")(
        ((*cfl).ac_buf_q3).as_mut_ptr(),
        dst,
        dst_stride,
        alpha_q3,
    );
}
unsafe extern "C-unwind" fn cfl_luma_subsampling_420_lbd_c(
    mut input: *const u8,
    input_stride: i32,
    mut output_q3: *mut u16,
    width: i32,
    height: i32,
) {
    let mut j: i32 = 0;
    while j < height {
        let mut i: i32 = 0;
        while i < width {
            let bot: i32 = i + input_stride;
            *output_q3.offset((i >> 1) as isize) = ((*input.offset(i as isize) as i32
                + *input.offset((i + 1) as isize) as i32
                + *input.offset(bot as isize) as i32
                + *input.offset((bot + 1) as isize) as i32)
                << 1) as u16;
            i += 2;
        }
        input = input.offset((input_stride << 1) as isize);
        output_q3 = output_q3.offset(CFL_BUF_LINE as isize);
        j += 2;
    }
}
unsafe extern "C-unwind" fn cfl_luma_subsampling_422_lbd_c(
    mut input: *const u8,
    input_stride: i32,
    mut output_q3: *mut u16,
    width: i32,
    height: i32,
) {
    if cfg!(debug_assertions) as i32 != 0 && !((height - 1) * 32 + width <= 32 * 32) {
        crate::platform::ferrisma_assert_fail(
            b"(height - 1) * CFL_BUF_LINE + width <= CFL_BUF_SQUARE\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/cfl.c\0" as *const u8 as *const core::ffi::c_char,
            230 as u32,
            (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                *b"cfl_luma_subsampling_422_lbd_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut j: i32 = 0;
    while j < height {
        let mut i: i32 = 0;
        while i < width {
            *output_q3.offset((i >> 1) as isize) = ((*input.offset(i as isize) as i32
                + *input.offset((i + 1) as isize) as i32)
                << 2) as u16;
            i += 2;
        }
        input = input.offset(input_stride as isize);
        output_q3 = output_q3.offset(CFL_BUF_LINE as isize);
        j += 1;
    }
}
unsafe extern "C-unwind" fn cfl_luma_subsampling_444_lbd_c(
    mut input: *const u8,
    input_stride: i32,
    mut output_q3: *mut u16,
    width: i32,
    height: i32,
) {
    if cfg!(debug_assertions) as i32 != 0 && !((height - 1) * 32 + width <= 32 * 32) {
        crate::platform::ferrisma_assert_fail(
            b"(height - 1) * CFL_BUF_LINE + width <= CFL_BUF_SQUARE\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/cfl.c\0" as *const u8 as *const core::ffi::c_char,
            244 as u32,
            (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                *b"cfl_luma_subsampling_444_lbd_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut j: i32 = 0;
    while j < height {
        let mut i: i32 = 0;
        while i < width {
            *output_q3.offset(i as isize) = ((*input.offset(i as isize) as i32) << 3) as u16;
            i += 1;
        }
        input = input.offset(input_stride as isize);
        output_q3 = output_q3.offset(CFL_BUF_LINE as isize);
        j += 1;
    }
}
unsafe extern "C-unwind" fn cfl_luma_subsampling_420_hbd_c(
    mut input: *const u16,
    input_stride: i32,
    mut output_q3: *mut u16,
    width: i32,
    height: i32,
) {
    let mut j: i32 = 0;
    while j < height {
        let mut i: i32 = 0;
        while i < width {
            let bot: i32 = i + input_stride;
            *output_q3.offset((i >> 1) as isize) = ((*input.offset(i as isize) as i32
                + *input.offset((i + 1) as isize) as i32
                + *input.offset(bot as isize) as i32
                + *input.offset((bot + 1) as isize) as i32)
                << 1) as u16;
            i += 2;
        }
        input = input.offset((input_stride << 1) as isize);
        output_q3 = output_q3.offset(CFL_BUF_LINE as isize);
        j += 2;
    }
}
unsafe extern "C-unwind" fn cfl_luma_subsampling_422_hbd_c(
    mut input: *const u16,
    input_stride: i32,
    mut output_q3: *mut u16,
    width: i32,
    height: i32,
) {
    if cfg!(debug_assertions) as i32 != 0 && !((height - 1) * 32 + width <= 32 * 32) {
        crate::platform::ferrisma_assert_fail(
            b"(height - 1) * CFL_BUF_LINE + width <= CFL_BUF_SQUARE\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/cfl.c\0" as *const u8 as *const core::ffi::c_char,
            274 as u32,
            (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                *b"cfl_luma_subsampling_422_hbd_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut j: i32 = 0;
    while j < height {
        let mut i: i32 = 0;
        while i < width {
            *output_q3.offset((i >> 1) as isize) = ((*input.offset(i as isize) as i32
                + *input.offset((i + 1) as isize) as i32)
                << 2) as u16;
            i += 2;
        }
        input = input.offset(input_stride as isize);
        output_q3 = output_q3.offset(CFL_BUF_LINE as isize);
        j += 1;
    }
}
unsafe extern "C-unwind" fn cfl_luma_subsampling_444_hbd_c(
    mut input: *const u16,
    input_stride: i32,
    mut output_q3: *mut u16,
    width: i32,
    height: i32,
) {
    if cfg!(debug_assertions) as i32 != 0 && !((height - 1) * 32 + width <= 32 * 32) {
        crate::platform::ferrisma_assert_fail(
            b"(height - 1) * CFL_BUF_LINE + width <= CFL_BUF_SQUARE\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/cfl.c\0" as *const u8 as *const core::ffi::c_char,
            288 as u32,
            (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                *b"cfl_luma_subsampling_444_hbd_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut j: i32 = 0;
    while j < height {
        let mut i: i32 = 0;
        while i < width {
            *output_q3.offset(i as isize) = ((*input.offset(i as isize) as i32) << 3) as u16;
            i += 1;
        }
        input = input.offset(input_stride as isize);
        output_q3 = output_q3.offset(CFL_BUF_LINE as isize);
        j += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_lbd_422_8x32_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_422_8x32_c(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_422_lbd_c(cfl_type, input_stride, output_q3, 8, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_hbd_422_16x32_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_422_16x32_c(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_422_hbd_c(cfl_type, input_stride, output_q3, 16, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_hbd_444_16x8_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_444_16x8_c(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_444_hbd_c(cfl_type, input_stride, output_q3, 16, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_hbd_444_8x16_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_444_8x16_c(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_444_hbd_c(cfl_type, input_stride, output_q3, 8, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_hbd_444_8x4_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_444_8x4_c(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_444_hbd_c(cfl_type, input_stride, output_q3, 8, 4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_hbd_444_4x8_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_444_4x8_c(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_444_hbd_c(cfl_type, input_stride, output_q3, 4, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_hbd_444_32x32_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_444_32x32_c(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_444_hbd_c(cfl_type, input_stride, output_q3, 32, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_hbd_444_16x16_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_444_16x16_c(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_444_hbd_c(cfl_type, input_stride, output_q3, 16, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_hbd_444_8x8_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_444_8x8_c(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_444_hbd_c(cfl_type, input_stride, output_q3, 8, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_hbd_444_4x4_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_444_4x4_c(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_444_hbd_c(cfl_type, input_stride, output_q3, 4, 4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_get_luma_subsampling_444_lbd_c"
)]
pub extern "C-unwind" fn cfl_get_luma_subsampling_444_lbd_c(
    tx_size: TX_SIZE,
) -> cfl_subsample_lbd_fn {
    static subfn_444: [cfl_subsample_lbd_fn; 19] = [
        Some(cfl_subsample_lbd_444_4x4_c),
        Some(cfl_subsample_lbd_444_8x8_c),
        Some(cfl_subsample_lbd_444_16x16_c),
        Some(cfl_subsample_lbd_444_32x32_c),
        None,
        Some(cfl_subsample_lbd_444_4x8_c),
        Some(cfl_subsample_lbd_444_8x4_c),
        Some(cfl_subsample_lbd_444_8x16_c),
        Some(cfl_subsample_lbd_444_16x8_c),
        Some(cfl_subsample_lbd_444_16x32_c),
        Some(cfl_subsample_lbd_444_32x16_c),
        None,
        None,
        Some(cfl_subsample_lbd_444_4x16_c),
        Some(cfl_subsample_lbd_444_16x4_c),
        Some(cfl_subsample_lbd_444_8x32_c),
        Some(cfl_subsample_lbd_444_32x8_c),
        None,
        None,
    ];
    return subfn_444[tx_size as usize];
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_lbd_444_32x8_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_444_32x8_c(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_444_lbd_c(cfl_type, input_stride, output_q3, 32, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_lbd_444_8x32_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_444_8x32_c(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_444_lbd_c(cfl_type, input_stride, output_q3, 8, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_lbd_444_16x4_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_444_16x4_c(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_444_lbd_c(cfl_type, input_stride, output_q3, 16, 4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_lbd_444_4x16_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_444_4x16_c(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_444_lbd_c(cfl_type, input_stride, output_q3, 4, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_lbd_444_32x16_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_444_32x16_c(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_444_lbd_c(cfl_type, input_stride, output_q3, 32, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_lbd_444_16x32_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_444_16x32_c(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_444_lbd_c(cfl_type, input_stride, output_q3, 16, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_lbd_444_16x8_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_444_16x8_c(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_444_lbd_c(cfl_type, input_stride, output_q3, 16, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_lbd_444_8x16_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_444_8x16_c(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_444_lbd_c(cfl_type, input_stride, output_q3, 8, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_lbd_444_8x4_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_444_8x4_c(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_444_lbd_c(cfl_type, input_stride, output_q3, 8, 4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_lbd_444_4x8_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_444_4x8_c(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_444_lbd_c(cfl_type, input_stride, output_q3, 4, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_lbd_444_32x32_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_444_32x32_c(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_444_lbd_c(cfl_type, input_stride, output_q3, 32, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_lbd_444_16x16_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_444_16x16_c(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_444_lbd_c(cfl_type, input_stride, output_q3, 16, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_lbd_444_8x8_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_444_8x8_c(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_444_lbd_c(cfl_type, input_stride, output_q3, 8, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_lbd_444_4x4_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_444_4x4_c(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_444_lbd_c(cfl_type, input_stride, output_q3, 4, 4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_get_luma_subsampling_420_hbd_c"
)]
pub extern "C-unwind" fn cfl_get_luma_subsampling_420_hbd_c(
    tx_size: TX_SIZE,
) -> cfl_subsample_hbd_fn {
    static subfn_420: [cfl_subsample_hbd_fn; 19] = [
        Some(cfl_subsample_hbd_420_4x4_c),
        Some(cfl_subsample_hbd_420_8x8_c),
        Some(cfl_subsample_hbd_420_16x16_c),
        Some(cfl_subsample_hbd_420_32x32_c),
        None,
        Some(cfl_subsample_hbd_420_4x8_c),
        Some(cfl_subsample_hbd_420_8x4_c),
        Some(cfl_subsample_hbd_420_8x16_c),
        Some(cfl_subsample_hbd_420_16x8_c),
        Some(cfl_subsample_hbd_420_16x32_c),
        Some(cfl_subsample_hbd_420_32x16_c),
        None,
        None,
        Some(cfl_subsample_hbd_420_4x16_c),
        Some(cfl_subsample_hbd_420_16x4_c),
        Some(cfl_subsample_hbd_420_8x32_c),
        Some(cfl_subsample_hbd_420_32x8_c),
        None,
        None,
    ];
    return subfn_420[tx_size as usize];
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_lbd_422_8x8_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_422_8x8_c(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_422_lbd_c(cfl_type, input_stride, output_q3, 8, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_lbd_422_16x16_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_422_16x16_c(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_422_lbd_c(cfl_type, input_stride, output_q3, 16, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_lbd_422_32x32_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_422_32x32_c(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_422_lbd_c(cfl_type, input_stride, output_q3, 32, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_lbd_422_4x8_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_422_4x8_c(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_422_lbd_c(cfl_type, input_stride, output_q3, 4, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_lbd_422_8x4_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_422_8x4_c(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_422_lbd_c(cfl_type, input_stride, output_q3, 8, 4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_lbd_422_8x16_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_422_8x16_c(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_422_lbd_c(cfl_type, input_stride, output_q3, 8, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_lbd_422_16x8_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_422_16x8_c(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_422_lbd_c(cfl_type, input_stride, output_q3, 16, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_lbd_422_16x32_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_422_16x32_c(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_422_lbd_c(cfl_type, input_stride, output_q3, 16, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_lbd_422_32x16_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_422_32x16_c(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_422_lbd_c(cfl_type, input_stride, output_q3, 32, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_lbd_422_4x16_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_422_4x16_c(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_422_lbd_c(cfl_type, input_stride, output_q3, 4, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_lbd_422_16x4_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_422_16x4_c(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_422_lbd_c(cfl_type, input_stride, output_q3, 16, 4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_lbd_422_4x4_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_422_4x4_c(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_422_lbd_c(cfl_type, input_stride, output_q3, 4, 4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_get_luma_subsampling_444_hbd_c"
)]
pub extern "C-unwind" fn cfl_get_luma_subsampling_444_hbd_c(
    tx_size: TX_SIZE,
) -> cfl_subsample_hbd_fn {
    static subfn_444: [cfl_subsample_hbd_fn; 19] = [
        Some(cfl_subsample_hbd_444_4x4_c),
        Some(cfl_subsample_hbd_444_8x8_c),
        Some(cfl_subsample_hbd_444_16x16_c),
        Some(cfl_subsample_hbd_444_32x32_c),
        None,
        Some(cfl_subsample_hbd_444_4x8_c),
        Some(cfl_subsample_hbd_444_8x4_c),
        Some(cfl_subsample_hbd_444_8x16_c),
        Some(cfl_subsample_hbd_444_16x8_c),
        Some(cfl_subsample_hbd_444_16x32_c),
        Some(cfl_subsample_hbd_444_32x16_c),
        None,
        None,
        Some(cfl_subsample_hbd_444_4x16_c),
        Some(cfl_subsample_hbd_444_16x4_c),
        Some(cfl_subsample_hbd_444_8x32_c),
        Some(cfl_subsample_hbd_444_32x8_c),
        None,
        None,
    ];
    return subfn_444[tx_size as usize];
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_lbd_422_32x8_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_422_32x8_c(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_422_lbd_c(cfl_type, input_stride, output_q3, 32, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_get_luma_subsampling_422_lbd_c"
)]
pub extern "C-unwind" fn cfl_get_luma_subsampling_422_lbd_c(
    tx_size: TX_SIZE,
) -> cfl_subsample_lbd_fn {
    static subfn_422: [cfl_subsample_lbd_fn; 19] = [
        Some(cfl_subsample_lbd_422_4x4_c),
        Some(cfl_subsample_lbd_422_8x8_c),
        Some(cfl_subsample_lbd_422_16x16_c),
        Some(cfl_subsample_lbd_422_32x32_c),
        None,
        Some(cfl_subsample_lbd_422_4x8_c),
        Some(cfl_subsample_lbd_422_8x4_c),
        Some(cfl_subsample_lbd_422_8x16_c),
        Some(cfl_subsample_lbd_422_16x8_c),
        Some(cfl_subsample_lbd_422_16x32_c),
        Some(cfl_subsample_lbd_422_32x16_c),
        None,
        None,
        Some(cfl_subsample_lbd_422_4x16_c),
        Some(cfl_subsample_lbd_422_16x4_c),
        Some(cfl_subsample_lbd_422_8x32_c),
        Some(cfl_subsample_lbd_422_32x8_c),
        None,
        None,
    ];
    return subfn_422[tx_size as usize];
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_hbd_422_4x4_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_422_4x4_c(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_422_hbd_c(cfl_type, input_stride, output_q3, 4, 4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_hbd_422_8x8_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_422_8x8_c(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_422_hbd_c(cfl_type, input_stride, output_q3, 8, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_hbd_422_16x16_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_422_16x16_c(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_422_hbd_c(cfl_type, input_stride, output_q3, 16, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_hbd_422_32x32_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_422_32x32_c(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_422_hbd_c(cfl_type, input_stride, output_q3, 32, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_hbd_422_4x8_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_422_4x8_c(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_422_hbd_c(cfl_type, input_stride, output_q3, 4, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_hbd_422_8x4_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_422_8x4_c(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_422_hbd_c(cfl_type, input_stride, output_q3, 8, 4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_hbd_422_8x16_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_422_8x16_c(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_422_hbd_c(cfl_type, input_stride, output_q3, 8, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_hbd_422_16x8_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_422_16x8_c(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_422_hbd_c(cfl_type, input_stride, output_q3, 16, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_hbd_444_16x32_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_444_16x32_c(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_444_hbd_c(cfl_type, input_stride, output_q3, 16, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_hbd_422_32x16_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_422_32x16_c(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_422_hbd_c(cfl_type, input_stride, output_q3, 32, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_hbd_422_4x16_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_422_4x16_c(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_422_hbd_c(cfl_type, input_stride, output_q3, 4, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_hbd_422_16x4_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_422_16x4_c(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_422_hbd_c(cfl_type, input_stride, output_q3, 16, 4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_hbd_422_8x32_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_422_8x32_c(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_422_hbd_c(cfl_type, input_stride, output_q3, 8, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_hbd_444_32x16_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_444_32x16_c(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_444_hbd_c(cfl_type, input_stride, output_q3, 32, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_hbd_422_32x8_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_422_32x8_c(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_422_hbd_c(cfl_type, input_stride, output_q3, 32, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_get_luma_subsampling_422_hbd_c"
)]
pub extern "C-unwind" fn cfl_get_luma_subsampling_422_hbd_c(
    tx_size: TX_SIZE,
) -> cfl_subsample_hbd_fn {
    static subfn_422: [cfl_subsample_hbd_fn; 19] = [
        Some(cfl_subsample_hbd_422_4x4_c),
        Some(cfl_subsample_hbd_422_8x8_c),
        Some(cfl_subsample_hbd_422_16x16_c),
        Some(cfl_subsample_hbd_422_32x32_c),
        None,
        Some(cfl_subsample_hbd_422_4x8_c),
        Some(cfl_subsample_hbd_422_8x4_c),
        Some(cfl_subsample_hbd_422_8x16_c),
        Some(cfl_subsample_hbd_422_16x8_c),
        Some(cfl_subsample_hbd_422_16x32_c),
        Some(cfl_subsample_hbd_422_32x16_c),
        None,
        None,
        Some(cfl_subsample_hbd_422_4x16_c),
        Some(cfl_subsample_hbd_422_16x4_c),
        Some(cfl_subsample_hbd_422_8x32_c),
        Some(cfl_subsample_hbd_422_32x8_c),
        None,
        None,
    ];
    return subfn_422[tx_size as usize];
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_lbd_420_4x4_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_420_4x4_c(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_420_lbd_c(cfl_type, input_stride, output_q3, 4, 4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_lbd_420_8x8_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_420_8x8_c(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_420_lbd_c(cfl_type, input_stride, output_q3, 8, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_lbd_420_16x16_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_420_16x16_c(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_420_lbd_c(cfl_type, input_stride, output_q3, 16, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_lbd_420_32x32_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_420_32x32_c(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_420_lbd_c(cfl_type, input_stride, output_q3, 32, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_lbd_420_4x8_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_420_4x8_c(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_420_lbd_c(cfl_type, input_stride, output_q3, 4, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_lbd_420_8x4_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_420_8x4_c(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_420_lbd_c(cfl_type, input_stride, output_q3, 8, 4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_lbd_420_8x16_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_420_8x16_c(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_420_lbd_c(cfl_type, input_stride, output_q3, 8, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_lbd_420_16x8_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_420_16x8_c(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_420_lbd_c(cfl_type, input_stride, output_q3, 16, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_lbd_420_16x32_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_420_16x32_c(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_420_lbd_c(cfl_type, input_stride, output_q3, 16, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_hbd_420_32x8_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_420_32x8_c(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_420_hbd_c(cfl_type, input_stride, output_q3, 32, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_lbd_420_32x16_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_420_32x16_c(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_420_lbd_c(cfl_type, input_stride, output_q3, 32, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_lbd_420_4x16_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_420_4x16_c(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_420_lbd_c(cfl_type, input_stride, output_q3, 4, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_lbd_420_16x4_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_420_16x4_c(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_420_lbd_c(cfl_type, input_stride, output_q3, 16, 4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_lbd_420_8x32_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_420_8x32_c(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_420_lbd_c(cfl_type, input_stride, output_q3, 8, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_hbd_444_4x16_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_444_4x16_c(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_444_hbd_c(cfl_type, input_stride, output_q3, 4, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_lbd_420_32x8_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_420_32x8_c(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_420_lbd_c(cfl_type, input_stride, output_q3, 32, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_get_luma_subsampling_420_lbd_c"
)]
pub extern "C-unwind" fn cfl_get_luma_subsampling_420_lbd_c(
    tx_size: TX_SIZE,
) -> cfl_subsample_lbd_fn {
    static subfn_420: [cfl_subsample_lbd_fn; 19] = [
        Some(cfl_subsample_lbd_420_4x4_c),
        Some(cfl_subsample_lbd_420_8x8_c),
        Some(cfl_subsample_lbd_420_16x16_c),
        Some(cfl_subsample_lbd_420_32x32_c),
        None,
        Some(cfl_subsample_lbd_420_4x8_c),
        Some(cfl_subsample_lbd_420_8x4_c),
        Some(cfl_subsample_lbd_420_8x16_c),
        Some(cfl_subsample_lbd_420_16x8_c),
        Some(cfl_subsample_lbd_420_16x32_c),
        Some(cfl_subsample_lbd_420_32x16_c),
        None,
        None,
        Some(cfl_subsample_lbd_420_4x16_c),
        Some(cfl_subsample_lbd_420_16x4_c),
        Some(cfl_subsample_lbd_420_8x32_c),
        Some(cfl_subsample_lbd_420_32x8_c),
        None,
        None,
    ];
    return subfn_420[tx_size as usize];
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_hbd_420_4x4_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_420_4x4_c(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_420_hbd_c(cfl_type, input_stride, output_q3, 4, 4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_hbd_444_16x4_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_444_16x4_c(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_444_hbd_c(cfl_type, input_stride, output_q3, 16, 4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_hbd_420_8x8_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_420_8x8_c(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_420_hbd_c(cfl_type, input_stride, output_q3, 8, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_hbd_420_16x16_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_420_16x16_c(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_420_hbd_c(cfl_type, input_stride, output_q3, 16, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_hbd_420_32x32_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_420_32x32_c(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_420_hbd_c(cfl_type, input_stride, output_q3, 32, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_hbd_420_4x8_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_420_4x8_c(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_420_hbd_c(cfl_type, input_stride, output_q3, 4, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_hbd_420_8x4_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_420_8x4_c(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_420_hbd_c(cfl_type, input_stride, output_q3, 8, 4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_hbd_420_8x16_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_420_8x16_c(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_420_hbd_c(cfl_type, input_stride, output_q3, 8, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_hbd_420_16x8_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_420_16x8_c(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_420_hbd_c(cfl_type, input_stride, output_q3, 16, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_hbd_420_16x32_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_420_16x32_c(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_420_hbd_c(cfl_type, input_stride, output_q3, 16, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_hbd_444_8x32_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_444_8x32_c(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_444_hbd_c(cfl_type, input_stride, output_q3, 8, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_hbd_420_32x16_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_420_32x16_c(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_420_hbd_c(cfl_type, input_stride, output_q3, 32, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_hbd_444_32x8_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_444_32x8_c(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_444_hbd_c(cfl_type, input_stride, output_q3, 32, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_hbd_420_4x16_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_420_4x16_c(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_420_hbd_c(cfl_type, input_stride, output_q3, 4, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_hbd_420_8x32_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_420_8x32_c(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_420_hbd_c(cfl_type, input_stride, output_q3, 8, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cfl_subsample_hbd_420_16x4_c"
)]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_420_16x4_c(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    cfl_luma_subsampling_420_hbd_c(cfl_type, input_stride, output_q3, 16, 4);
}
#[inline]
unsafe extern "C-unwind" fn cfl_subsampling_hbd(
    tx_size: TX_SIZE,
    sub_x: i32,
    sub_y: i32,
) -> cfl_subsample_hbd_fn {
    if sub_x == 1 {
        if sub_y == 1 {
            return cfl_get_luma_subsampling_420_hbd.expect("non-null function pointer")(tx_size);
        }
        return cfl_get_luma_subsampling_422_hbd.expect("non-null function pointer")(tx_size);
    }
    return cfl_get_luma_subsampling_444_hbd.expect("non-null function pointer")(tx_size);
}
#[inline]
unsafe extern "C-unwind" fn cfl_subsampling_lbd(
    tx_size: TX_SIZE,
    sub_x: i32,
    sub_y: i32,
) -> cfl_subsample_lbd_fn {
    if sub_x == 1 {
        if sub_y == 1 {
            return cfl_get_luma_subsampling_420_lbd.expect("non-null function pointer")(tx_size);
        }
        return cfl_get_luma_subsampling_422_lbd.expect("non-null function pointer")(tx_size);
    }
    return cfl_get_luma_subsampling_444_lbd.expect("non-null function pointer")(tx_size);
}
unsafe extern "C-unwind" fn cfl_store(
    cfl: *mut CFL_CTX,
    input: *const u8,
    input_stride: i32,
    row: i32,
    col: i32,
    tx_size: TX_SIZE,
    use_hbd: i32,
) {
    let width: i32 = tx_size_wide[tx_size as usize];
    let height: i32 = tx_size_high[tx_size as usize];
    let tx_off_log2: i32 = MI_SIZE_LOG2;
    let sub_x: i32 = (*cfl).subsampling_x;
    let sub_y: i32 = (*cfl).subsampling_y;
    let store_row: i32 = row << tx_off_log2 - sub_y;
    let store_col: i32 = col << tx_off_log2 - sub_x;
    let store_height: i32 = height >> sub_y;
    let store_width: i32 = width >> sub_x;
    (*cfl).are_parameters_computed = 0;
    if col == 0 && row == 0 {
        (*cfl).buf_width = store_width;
        (*cfl).buf_height = store_height;
    } else {
        (*cfl).buf_width = if store_col + store_width > (*cfl).buf_width {
            store_col + store_width
        } else {
            (*cfl).buf_width
        };
        (*cfl).buf_height = if store_row + store_height > (*cfl).buf_height {
            store_row + store_height
        } else {
            (*cfl).buf_height
        };
    }
    if cfg!(debug_assertions) as i32 != 0 && !(store_row + store_height <= 32) {
        crate::platform::ferrisma_assert_fail(
            b"store_row + store_height <= CFL_BUF_LINE\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/cfl.c\0" as *const u8 as *const core::ffi::c_char,
            352 as u32,
            (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(*b"cfl_store\0")).as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(store_col + store_width <= 32) {
        crate::platform::ferrisma_assert_fail(
            b"store_col + store_width <= CFL_BUF_LINE\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/cfl.c\0" as *const u8 as *const core::ffi::c_char,
            353 as u32,
            (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(*b"cfl_store\0")).as_ptr(),
        );
    } else {
    };
    let recon_buf_q3: *mut u16 = ((*cfl).recon_buf_q3)
        .as_mut_ptr()
        .offset((store_row * CFL_BUF_LINE + store_col) as isize);
    if use_hbd != 0 {
        (cfl_subsampling_hbd(tx_size, sub_x, sub_y)).expect("non-null function pointer")(
            ((input as usize) << 1) as *mut u16,
            input_stride,
            recon_buf_q3,
        );
    } else {
        (cfl_subsampling_lbd(tx_size, sub_x, sub_y)).expect("non-null function pointer")(
            input,
            input_stride,
            recon_buf_q3,
        );
    };
}
#[inline]
unsafe extern "C-unwind" fn sub8x8_adjust_offset(
    cfl: *const CFL_CTX,
    mi_row: i32,
    mi_col: i32,
    row_out: *mut i32,
    col_out: *mut i32,
) {
    if mi_row & 0x1 != 0 && (*cfl).subsampling_y != 0 {
        if cfg!(debug_assertions) as i32 != 0 && !(*row_out == 0) {
            crate::platform::ferrisma_assert_fail(
                b"*row_out == 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/cfl.c\0" as *const u8 as *const core::ffi::c_char,
                379 as u32,
                (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                    *b"sub8x8_adjust_offset\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        *row_out += 1;
    }
    if mi_col & 0x1 != 0 && (*cfl).subsampling_x != 0 {
        if cfg!(debug_assertions) as i32 != 0 && !(*col_out == 0) {
            crate::platform::ferrisma_assert_fail(
                b"*col_out == 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/cfl.c\0" as *const u8 as *const core::ffi::c_char,
                385 as u32,
                (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                    *b"sub8x8_adjust_offset\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        *col_out += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cfl_store_tx")]
pub unsafe extern "C-unwind" fn cfl_store_tx(
    xd: *mut MACROBLOCKD,
    mut row: i32,
    mut col: i32,
    tx_size: TX_SIZE,
    bsize: BLOCK_SIZE,
) {
    let cfl: *mut CFL_CTX = &raw mut (*xd).cfl;
    let pd: *mut macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(AOM_PLANE_Y as isize) as *mut macroblockd_plane;
    let dst: *mut u8 = &raw mut *((*pd).dst.buf)
        .offset((row * (*pd).dst.stride + col << MI_SIZE_LOG2) as isize)
        as *mut u8;
    if block_size_high[bsize as usize] as i32 == 4 || block_size_wide[bsize as usize] as i32 == 4 {
        if cfg!(debug_assertions) as i32 != 0
            && (col & 1 != 0 && tx_size_wide[tx_size as usize] != 4)
        {
            crate::platform::ferrisma_assert_fail(
                b"!((col & 1) && tx_size_wide[tx_size] != 4)\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/common/cfl.c\0" as *const u8 as *const core::ffi::c_char,
                398 as u32,
                (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(*b"cfl_store_tx\0"))
                    .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0
            && (row & 1 != 0 && tx_size_high[tx_size as usize] != 4)
        {
            crate::platform::ferrisma_assert_fail(
                b"!((row & 1) && tx_size_high[tx_size] != 4)\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/common/cfl.c\0" as *const u8 as *const core::ffi::c_char,
                399 as u32,
                (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(*b"cfl_store_tx\0"))
                    .as_ptr(),
            );
        } else {
        };
        sub8x8_adjust_offset(cfl, (*xd).mi_row, (*xd).mi_col, &raw mut row, &raw mut col);
    }
    cfl_store(
        cfl,
        dst,
        (*pd).dst.stride,
        row,
        col,
        tx_size,
        is_cur_buf_hbd(xd),
    );
}
#[inline]
unsafe extern "C-unwind" fn max_intra_block_width(
    xd: *const MACROBLOCKD,
    plane_bsize: BLOCK_SIZE,
    plane: i32,
    tx_size: TX_SIZE,
) -> i32 {
    let max_blocks_wide: i32 = (max_block_wide(xd, plane_bsize, plane) as i32) << MI_SIZE_LOG2;
    return max_blocks_wide + ((1 << tx_size_wide_log2[tx_size as usize]) - 1)
        & !((1 << tx_size_wide_log2[tx_size as usize]) - 1);
}
#[inline]
unsafe extern "C-unwind" fn max_intra_block_height(
    xd: *const MACROBLOCKD,
    plane_bsize: BLOCK_SIZE,
    plane: i32,
    tx_size: TX_SIZE,
) -> i32 {
    let max_blocks_high: i32 = (max_block_high(xd, plane_bsize, plane) as i32) << MI_SIZE_LOG2;
    return max_blocks_high + ((1 << tx_size_high_log2[tx_size as usize]) - 1)
        & !((1 << tx_size_high_log2[tx_size as usize]) - 1);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cfl_store_block")]
pub unsafe extern "C-unwind" fn cfl_store_block(
    xd: *mut MACROBLOCKD,
    bsize: BLOCK_SIZE,
    mut tx_size: TX_SIZE,
) {
    let cfl: *mut CFL_CTX = &raw mut (*xd).cfl;
    let pd: *mut macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(AOM_PLANE_Y as isize) as *mut macroblockd_plane;
    let mut row: i32 = 0;
    let mut col: i32 = 0;
    if block_size_high[bsize as usize] as i32 == 4 || block_size_wide[bsize as usize] as i32 == 4 {
        sub8x8_adjust_offset(cfl, (*xd).mi_row, (*xd).mi_col, &raw mut row, &raw mut col);
    }
    let width: i32 = max_intra_block_width(xd, bsize, AOM_PLANE_Y, tx_size) as i32;
    let height: i32 = max_intra_block_height(xd, bsize, AOM_PLANE_Y, tx_size) as i32;
    tx_size = get_tx_size(width, height);
    cfl_store(
        cfl,
        (*pd).dst.buf,
        (*pd).dst.stride,
        row,
        col,
        tx_size,
        is_cur_buf_hbd(xd),
    );
}

#[cfg(feature = "port-test-bridges")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_port_aom_inline_get_tx_size"
)]
pub unsafe extern "C-unwind" fn port_aom_inline_get_tx_size(width: i32, height: i32) -> TX_SIZE {
    get_tx_size(width, height)
}
