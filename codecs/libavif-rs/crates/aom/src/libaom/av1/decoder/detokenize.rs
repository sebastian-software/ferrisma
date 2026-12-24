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

use crate::aom_dsp::bitreader::{aom_read_literal_, aom_read_symbol_};
use crate::av1::common::blockd::av1_get_block_dimensions;
use crate::av1::common::common::get_unsigned_bits;
use crate::av1::common::entropymode::av1_get_palette_color_index_context;
use crate::types::*;
use libc::{memcpy, memset};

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
