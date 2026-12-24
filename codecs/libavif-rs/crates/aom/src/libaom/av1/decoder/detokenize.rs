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

// Ported from upstream/aom/av1/decoder/detokenize.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom_dsp::entdec::{od_ec_decode_bool_q15, od_ec_decode_cdf_q15};
use crate::av1::common::entropymode::av1_get_palette_color_index_context;
use crate::types::*;
use libc::{memcpy, memset};

static block_size_wide: [u8; 22] = [
    4, 4, 8, 8, 8, 16, 16, 16, 32, 32, 32, 64, 64, 64, 128, 128, 4, 16, 8, 32, 16, 64,
];
static block_size_high: [u8; 22] = [
    4, 8, 4, 8, 16, 8, 16, 32, 16, 32, 64, 32, 64, 128, 64, 128, 16, 4, 32, 8, 64, 16,
];
#[inline]
unsafe extern "C-unwind" fn get_msb(n: u32) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !(n != 0 as u32) {
        crate::platform::ferrisma_assert_fail(
            b"n != 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_ports/bitops.h\0" as *const u8 as *const core::ffi::c_char,
            43 as u32,
            (::core::mem::transmute::<[u8; 8], [core::ffi::c_char; 8]>(*b"get_msb\0")).as_ptr(),
        );
    } else {
    };
    return 31 ^ n.leading_zeros() as i32;
}
#[inline]
unsafe extern "C-unwind" fn update_cdf(cdf: *mut aom_cdf_prob, val: i8, nsymbs: i32) {
    if cfg!(debug_assertions) as i32 != 0 && !(nsymbs < 17) {
        crate::platform::ferrisma_assert_fail(
            b"nsymbs < 17\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/prob.h\0" as *const u8 as *const core::ffi::c_char,
            111 as u32,
            (::core::mem::transmute::<[u8; 11], [core::ffi::c_char; 11]>(*b"update_cdf\0"))
                .as_ptr(),
        );
    } else {
    };
    let count: i32 = *cdf.offset(nsymbs as isize) as i32;
    let rate: i32 = 4 + (count >> 4) + (nsymbs > 3) as i32;
    let mut i: i32 = 0;
    loop {
        if i < val as i32 {
            let fresh0 = &raw mut *cdf.offset(i as isize);
            *fresh0 = (*fresh0 as i32 + (CDF_PROB_TOP - *cdf.offset(i as isize) as i32 >> rate))
                as aom_cdf_prob;
        } else {
            let fresh1 = &raw mut *cdf.offset(i as isize);
            *fresh1 = (*fresh1 as i32 - (*cdf.offset(i as isize) as i32 >> rate)) as aom_cdf_prob;
        }
        i += 1;
        if !(i < nsymbs - 1) {
            break;
        }
    }
    let fresh2 = &raw mut *cdf.offset(nsymbs as isize);
    *fresh2 = (*fresh2 as i32 + (count < 32) as i32) as aom_cdf_prob;
}
#[inline]
unsafe extern "C-unwind" fn get_unsigned_bits(num_values: u32) -> i32 {
    return if num_values > 0 as u32 {
        get_msb(num_values) + 1
    } else {
        0
    };
}
#[inline]
unsafe extern "C-unwind" fn av1_get_block_dimensions(
    bsize: BLOCK_SIZE,
    plane: i32,
    xd: *const MACROBLOCKD,
    width: *mut i32,
    height: *mut i32,
    rows_within_bounds: *mut i32,
    cols_within_bounds: *mut i32,
) {
    let block_height: i32 = block_size_high[bsize as usize] as i32;
    let block_width: i32 = block_size_wide[bsize as usize] as i32;
    let block_rows: i32 = if (*xd).mb_to_bottom_edge >= 0 {
        block_height
    } else {
        ((*xd).mb_to_bottom_edge >> 3) + block_height
    };
    let block_cols: i32 = if (*xd).mb_to_right_edge >= 0 {
        block_width
    } else {
        ((*xd).mb_to_right_edge >> 3) + block_width
    };
    let pd: *const macroblockd_plane =
        &*((*xd).plane).as_ptr().offset(plane as isize) as *const macroblockd_plane;
    if cfg!(debug_assertions) as i32 != 0
        && !(!(plane == PLANE_TYPE_Y as i32) || (*pd).subsampling_x == 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(plane == PLANE_TYPE_Y, pd->subsampling_x == 0)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1531 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"av1_get_block_dimensions\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(!(plane == PLANE_TYPE_Y as i32) || (*pd).subsampling_y == 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(plane == PLANE_TYPE_Y, pd->subsampling_y == 0)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1532 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"av1_get_block_dimensions\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(block_width >= block_cols) {
        crate::platform::ferrisma_assert_fail(
            b"block_width >= block_cols\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1533 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"av1_get_block_dimensions\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(block_height >= block_rows) {
        crate::platform::ferrisma_assert_fail(
            b"block_height >= block_rows\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1534 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"av1_get_block_dimensions\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let plane_block_width: i32 = block_width >> (*pd).subsampling_x;
    let plane_block_height: i32 = block_height >> (*pd).subsampling_y;
    let is_chroma_sub8_x: i32 = (plane > 0 && plane_block_width < 4) as i32;
    let is_chroma_sub8_y: i32 = (plane > 0 && plane_block_height < 4) as i32;
    if !width.is_null() {
        *width = plane_block_width + 2 * is_chroma_sub8_x;
        if cfg!(debug_assertions) as i32 != 0 && !(*width >= 0) {
            crate::platform::ferrisma_assert_fail(
                b"*width >= 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
                1542 as u32,
                (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                    *b"av1_get_block_dimensions\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    if !height.is_null() {
        *height = plane_block_height + 2 * is_chroma_sub8_y;
        if cfg!(debug_assertions) as i32 != 0 && !(*height >= 0) {
            crate::platform::ferrisma_assert_fail(
                b"*height >= 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
                1546 as u32,
                (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                    *b"av1_get_block_dimensions\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    if !rows_within_bounds.is_null() {
        *rows_within_bounds = (block_rows >> (*pd).subsampling_y) + 2 * is_chroma_sub8_y;
        if cfg!(debug_assertions) as i32 != 0 && !(*rows_within_bounds >= 0) {
            crate::platform::ferrisma_assert_fail(
                b"*rows_within_bounds >= 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
                1551 as u32,
                (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                    *b"av1_get_block_dimensions\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    if !cols_within_bounds.is_null() {
        *cols_within_bounds = (block_cols >> (*pd).subsampling_x) + 2 * is_chroma_sub8_x;
        if cfg!(debug_assertions) as i32 != 0 && !(*cols_within_bounds >= 0) {
            crate::platform::ferrisma_assert_fail(
                b"*cols_within_bounds >= 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
                1556 as u32,
                (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                    *b"av1_get_block_dimensions\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
}
#[inline]
unsafe extern "C-unwind" fn aom_read_(r: *mut aom_reader, prob: i32) -> i32 {
    let p: i32 = 0x7fffff - (prob << 15) + prob >> 8;
    let bit: i32 = od_ec_decode_bool_q15(&raw mut (*r).ec, p as u32);
    return bit;
}
#[inline]
unsafe extern "C-unwind" fn aom_read_bit_(r: *mut aom_reader) -> i32 {
    let mut ret: i32 = 0;
    ret = aom_read_(r, 128);
    return ret;
}
#[inline]
unsafe extern "C-unwind" fn aom_read_literal_(r: *mut aom_reader, bits: i32) -> i32 {
    let mut literal: i32 = 0;
    let mut bit: i32 = 0;
    bit = bits - 1;
    while bit >= 0 {
        literal |= aom_read_bit_(r) << bit;
        bit -= 1;
    }
    return literal;
}
#[inline]
unsafe extern "C-unwind" fn aom_read_cdf_(
    r: *mut aom_reader,
    cdf: *const aom_cdf_prob,
    nsymbs: i32,
) -> i32 {
    let mut symb: i32 = 0;
    if cfg!(debug_assertions) as i32 != 0 && cdf.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"cdf != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/bitreader.h\0" as *const u8 as *const core::ffi::c_char,
            171 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"aom_read_cdf_\0"))
                .as_ptr(),
        );
    } else {
    };
    symb = od_ec_decode_cdf_q15(&raw mut (*r).ec, cdf as *const u16, nsymbs);
    return symb;
}
#[inline]
unsafe extern "C-unwind" fn aom_read_symbol_(
    r: *mut aom_reader,
    cdf: *mut aom_cdf_prob,
    nsymbs: i32,
) -> i32 {
    let mut ret: i32 = 0;
    ret = aom_read_cdf_(r, cdf, nsymbs);
    if (*r).allow_update_cdf != 0 {
        update_cdf(cdf, ret as i8, nsymbs);
    }
    return ret;
}
#[inline]
unsafe extern "C-unwind" fn av1_read_uniform(r: *mut aom_reader, n: i32) -> i32 {
    let l: i32 = get_unsigned_bits(n as u32) as i32;
    let m: i32 = (1 << l) - n;
    let v: i32 = aom_read_literal_(r, l - 1) as i32;
    if cfg!(debug_assertions) as i32 != 0 && !(l != 0) {
        crate::platform::ferrisma_assert_fail(
            b"l != 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decoder.h\0" as *const u8 as *const core::ffi::c_char,
            492 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"av1_read_uniform\0"))
                .as_ptr(),
        );
    } else {
    };
    if v < m {
        return v;
    } else {
        return (v << 1) - m + aom_read_literal_(r, 1);
    };
}
unsafe extern "C-unwind" fn decode_color_map_tokens(
    param: *mut Av1ColorMapParam,
    r: *mut aom_reader,
) {
    let mut color_order: [u8; 8] = [0; 8];
    let n: i32 = (*param).n_colors;
    let color_map: *mut u8 = (*param).color_map;
    let color_map_cdf: MapCdf = (*param).map_cdf;
    let plane_block_width: i32 = (*param).plane_width;
    let plane_block_height: i32 = (*param).plane_height;
    let rows: i32 = (*param).rows;
    let cols: i32 = (*param).cols;
    *color_map.offset(0) = av1_read_uniform(r, n) as u8;
    if cfg!(debug_assertions) as i32 != 0 && !((*color_map.offset(0) as i32) < n) {
        crate::platform::ferrisma_assert_fail(
            b"color_map[0] < n\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/detokenize.c\0" as *const u8 as *const core::ffi::c_char,
            37 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"decode_color_map_tokens\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut i: i32 = 1;
    while i < rows + cols - 1 {
        let mut j: i32 = if i < cols - 1 { i } else { cols - 1 };
        while j >= (if 0 > i - rows + 1 { 0 } else { i - rows + 1 }) {
            let color_ctx: i32 = av1_get_palette_color_index_context(
                color_map,
                plane_block_width,
                i - j,
                j,
                n,
                color_order.as_mut_ptr(),
                0 as *mut i32,
            ) as i32;
            let color_idx: i32 = aom_read_symbol_(
                r,
                ((*color_map_cdf.offset((n - 2) as isize))[color_ctx as usize]).as_mut_ptr(),
                n,
            ) as i32;
            if cfg!(debug_assertions) as i32 != 0 && !(color_idx >= 0 && color_idx < n) {
                crate::platform::ferrisma_assert_fail(
                    b"color_idx >= 0 && color_idx < n\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/decoder/detokenize.c\0" as *const u8
                        as *const core::ffi::c_char,
                    46 as u32,
                    (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                        *b"decode_color_map_tokens\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            *color_map.offset(((i - j) * plane_block_width + j) as isize) =
                color_order[color_idx as usize];
            j -= 1;
        }
        i += 1;
    }
    if cols < plane_block_width {
        let mut i_0: i32 = 0;
        while i_0 < rows {
            memset(
                color_map
                    .offset((i_0 * plane_block_width) as isize)
                    .offset(cols as isize) as *mut core::ffi::c_void,
                *color_map.offset((i_0 * plane_block_width + cols - 1) as isize) as i32,
                (plane_block_width - cols) as usize,
            );
            i_0 += 1;
        }
    }
    let mut i_1: i32 = rows;
    while i_1 < plane_block_height {
        memcpy(
            color_map.offset((i_1 * plane_block_width) as isize) as *mut core::ffi::c_void,
            color_map.offset(((rows - 1) * plane_block_width) as isize) as *const core::ffi::c_void,
            plane_block_width as usize,
        );
        i_1 += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_decode_palette_tokens"
)]
pub unsafe extern "C-unwind" fn av1_decode_palette_tokens(
    xd: *mut MACROBLOCKD,
    plane: i32,
    r: *mut aom_reader,
) {
    if cfg!(debug_assertions) as i32 != 0 && !(plane == 0 || plane == 1) {
        crate::platform::ferrisma_assert_fail(
            b"plane == 0 || plane == 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/detokenize.c\0" as *const u8 as *const core::ffi::c_char,
            67 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"av1_decode_palette_tokens\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut params: Av1ColorMapParam = Av1ColorMapParam {
        rows: 0,
        cols: 0,
        n_colors: 0,
        plane_width: 0,
        plane_height: 0,
        color_map: 0 as *mut u8,
        map_cdf: 0 as *mut [[aom_cdf_prob; 9]; 5],
        color_cost: 0 as *const [[i32; 8]; 5],
    };
    params.color_map = ((*xd).plane[plane as usize].color_index_map)
        .offset((*xd).color_index_map_offset[plane as usize] as i32 as isize);
    params.map_cdf = (if plane != 0 {
        ((*(*xd).tile_ctx).palette_uv_color_index_cdf).as_mut_ptr()
    } else {
        ((*(*xd).tile_ctx).palette_y_color_index_cdf).as_mut_ptr()
    }) as MapCdf;
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    params.n_colors = (*mbmi).palette_mode_info.palette_size[plane as usize] as i32;
    av1_get_block_dimensions(
        (*mbmi).bsize,
        plane,
        xd,
        &raw mut params.plane_width,
        &raw mut params.plane_height,
        &raw mut params.rows,
        &raw mut params.cols,
    );
    decode_color_map_tokens(&raw mut params, r);
}
