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

// Ported from upstream/aom/av1/encoder/hash_motion.c.

use core::mem::MaybeUninit;

use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_malloc};
use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::av1::encoder::hash::av1_crc32c_calculator_init;
use crate::av1::encoder::types::*;
use crate::platform::c_assert;
use crate::third_party::vector::vector::{
    aom_vector_begin, aom_vector_byte_size, aom_vector_destroy, aom_vector_push_back,
    aom_vector_setup,
};
use crate::types::*;

pub const kSrcBits: i32 = 16;
pub const kMaxAddr: i32 = 6 << kSrcBits;
pub const kMaxCandidatesPerHashBucket: i32 = 256;

#[forbid(unsafe_code)]
mod safe {
    use core::mem::MaybeUninit;

    use super::kSrcBits;
    use crate::av1::encoder::hash::safe::crc32c_value;
    use crate::av1::encoder::types::{_block_hash, block_hash};
    use crate::platform::c_assert;

    #[inline]
    pub(super) fn hash_block_size_to_index(block_size: i32) -> i32 {
        match block_size {
            4 => 0,
            8 => 1,
            16 => 2,
            32 => 3,
            64 => 4,
            128 => 5,
            _ => -1,
        }
    }

    #[inline]
    pub(super) fn get_identity_hash_value(a: u8, b: u8, c: u8, d: u8) -> u32 {
        ((a as u32) << 24)
            .wrapping_add((b as u32) << 16)
            .wrapping_add((c as u32) << 8)
            .wrapping_add(d as u32)
    }

    #[inline]
    pub(super) fn get_xor_hash_value_hbd(a: u16, b: u16, c: u16, d: u16) -> u32 {
        let mut result = (((a as i32 & 0xff) as u32) << 24)
            .wrapping_add(((b as i32 & 0xff) as u32) << 16)
            .wrapping_add(((c as i32 & 0xff) as u32) << 8)
            .wrapping_add((d as i32 & 0xff) as u32);
        result ^= (((a as i32 & 0xff00) as u32) << 16)
            .wrapping_add(((b as i32 & 0xff00) as u32) << 8)
            .wrapping_add((c as i32 & 0xff00) as u32)
            .wrapping_add(((d as i32 & 0xff00) as u32) >> 8);
        result
    }

    #[inline]
    pub(super) fn crc32c_u32x4(table: &[[u32; 256]; 8], words: [u32; 4]) -> u32 {
        let mut bytes = [0u8; 16];
        bytes[0..4].copy_from_slice(&words[0].to_ne_bytes());
        bytes[4..8].copy_from_slice(&words[1].to_ne_bytes());
        bytes[8..12].copy_from_slice(&words[2].to_ne_bytes());
        bytes[12..16].copy_from_slice(&words[3].to_ne_bytes());
        crc32c_value(table, &bytes)
    }

    pub(super) fn hash_2x2_row_u8(row0: &[u8], row1: &[u8], dst: &mut [MaybeUninit<u32>]) {
        for (x, out) in dst.iter_mut().enumerate() {
            out.write(get_identity_hash_value(
                row0[x],
                row0[x + 1],
                row1[x],
                row1[x + 1],
            ));
        }
    }

    pub(super) fn hash_2x2_row_u16(row0: &[u16], row1: &[u16], dst: &mut [MaybeUninit<u32>]) {
        for (x, out) in dst.iter_mut().enumerate() {
            out.write(get_xor_hash_value_hbd(
                row0[x],
                row0[x + 1],
                row1[x],
                row1[x + 1],
            ));
        }
    }

    pub(super) fn hash_2x2_strided_u8(row0: &[u8], row1: &[u8], dst: &mut [MaybeUninit<u32>]) {
        for (idx, out) in dst.iter_mut().enumerate() {
            let x = idx * 2;
            out.write(get_identity_hash_value(
                row0[x],
                row0[x + 1],
                row1[x],
                row1[x + 1],
            ));
        }
    }

    pub(super) fn hash_2x2_strided_u16(row0: &[u16], row1: &[u16], dst: &mut [MaybeUninit<u32>]) {
        for (idx, out) in dst.iter_mut().enumerate() {
            let x = idx * 2;
            out.write(get_xor_hash_value_hbd(
                row0[x],
                row0[x + 1],
                row1[x],
                row1[x + 1],
            ));
        }
    }

    pub(super) fn combine_block_hash_row(
        table: &[[u32; 256]; 8],
        src_row0: &[u32],
        src_row1: &[u32],
        src_size: usize,
        dst: &mut [MaybeUninit<u32>],
    ) {
        for (x, out) in dst.iter_mut().enumerate() {
            let p = [
                src_row0[x],
                src_row0[x + src_size],
                src_row1[x],
                src_row1[x + src_size],
            ];
            out.write(crc32c_u32x4(table, p));
        }
    }

    pub(super) fn hash_pyramid_step(
        table: &[[u32; 256]; 8],
        src: &[u32],
        dst: &mut [MaybeUninit<u32>],
        src_w: usize,
        dst_w: usize,
    ) {
        let mut dst_pos = 0usize;
        for y in 0..dst_w {
            let row0_base = (y << 1) * src_w;
            let row1_base = row0_base + src_w;
            for x in 0..dst_w {
                let src_pos = row0_base + (x << 1);
                c_assert!(
                    (src_pos + 1) < 4096,
                    c"srcPos + 1 < AOM_BUFFER_SIZE_FOR_BLOCK_HASH",
                    c"upstream/aom/av1/encoder/hash_motion.c",
                    465,
                    c"av1_get_block_hash_value"
                );
                c_assert!(
                    (src_pos + src_w + 1) < 4096,
                    c"srcPos + src_sub_block_in_width + 1 < AOM_BUFFER_SIZE_FOR_BLOCK_HASH",
                    c"upstream/aom/av1/encoder/hash_motion.c",
                    467,
                    c"av1_get_block_hash_value"
                );
                c_assert!(
                    dst_pos < 4096,
                    c"dst_pos < AOM_BUFFER_SIZE_FOR_BLOCK_HASH",
                    c"upstream/aom/av1/encoder/hash_motion.c",
                    468,
                    c"av1_get_block_hash_value"
                );
                let p = [
                    src[src_pos],
                    src[src_pos + 1],
                    src[row1_base + (x << 1)],
                    src[row1_base + (x << 1) + 1],
                ];
                dst[dst_pos].write(crc32c_u32x4(table, p));
                dst_pos += 1;
            }
        }
    }

    pub(super) fn for_each_precal_hash_entry(
        pic_width: i32,
        pic_height: i32,
        block_size: i32,
        mut read_hash: impl FnMut(i32, i32) -> u32,
        mut add: impl FnMut(u32, block_hash) -> bool,
    ) -> bool {
        let x_end = pic_width - block_size + 1;
        let y_end = pic_height - block_size + 1;
        let mut add_value = hash_block_size_to_index(block_size);
        c_assert!(
            add_value >= 0,
            c"add_value >= 0",
            c"upstream/aom/av1/encoder/hash_motion.c",
            257,
            c"av1_add_to_hash_map_by_row_with_precal_data"
        );
        add_value <<= kSrcBits;
        let crc_mask = ((1 << kSrcBits) - 1) as u32;
        let mut step = block_size;
        let mut x_offset = 0;
        let mut y_offset = 0;
        while step > 1 {
            let mut x_pos = x_offset;
            while x_pos < x_end {
                let mut y_pos = y_offset;
                while y_pos < y_end {
                    let h = read_hash(x_pos, y_pos);
                    let hash_value1 = (h & crc_mask).wrapping_add(add_value as u32);
                    let entry = _block_hash {
                        x: x_pos as i16,
                        y: y_pos as i16,
                        hash_value2: h,
                    };
                    if !add(hash_value1, entry) {
                        return false;
                    }
                    y_pos += step;
                }
                x_pos += step;
            }
            if x_offset == 0 && y_offset == 0 {
                x_offset = step / 2;
            } else if x_offset == step / 2 && y_offset == 0 {
                x_offset = 0;
                y_offset = step / 2;
            } else if x_offset == 0 && y_offset == step / 2 {
                x_offset = step / 2;
            } else {
                c_assert!(
                    x_offset == step / 2 && y_offset == step / 2,
                    c"x_offset == step / 2 && y_offset == step / 2",
                    c"upstream/aom/av1/encoder/hash_motion.c",
                    331,
                    c"av1_add_to_hash_map_by_row_with_precal_data"
                );
                step /= 2;
                x_offset = step / 2;
                y_offset = 0;
            }
        }
        true
    }

    #[inline]
    pub(super) fn is_row_constant<T: PartialEq + Copy>(row: &[T]) -> bool {
        if let Some((&first, rest)) = row.split_first() {
            rest.iter().all(|&v| v == first)
        } else {
            true
        }
    }

    #[inline]
    pub(super) fn block_hash_add_value(block_size: i32) -> u32 {
        let idx = hash_block_size_to_index(block_size);
        c_assert!(
            idx >= 0,
            c"add_value >= 0",
            c"upstream/aom/av1/encoder/hash_motion.c",
            403,
            c"av1_get_block_hash_value"
        );
        (idx << kSrcBits) as u32
    }
}

// SAFETY: caller guarantees `intrabc_hash_info` points to a valid, exclusively
// accessible `IntraBCHashInfo` struct.
pub unsafe extern "C-unwind" fn av1_hash_table_init(intrabc_hash_info: *mut IntraBCHashInfo) {
    if (*intrabc_hash_info).crc_initialized == 0 {
        av1_crc32c_calculator_init(&raw mut (*intrabc_hash_info).crc_calculator);
        (*intrabc_hash_info).crc_initialized = 1;
    }
    (*intrabc_hash_info).intrabc_hash_table.p_lookup_table = core::ptr::null_mut();
}

// SAFETY: caller guarantees `p_hash_table` is valid and, when `p_lookup_table`
// is non-null, it points to `kMaxAddr` initialized `*mut Vector` slots whose
// non-null entries were allocated via `aom_malloc` + `aom_vector_setup`.
unsafe fn clear_all(p_hash_table: *mut hash_table) {
    let table = (*p_hash_table).p_lookup_table;
    if table.is_null() {
        return;
    }
    let slots = core::slice::from_raw_parts_mut(table, kMaxAddr as usize);
    for slot in slots.iter_mut() {
        if !slot.is_null() {
            aom_vector_destroy(*slot);
            aom_free((*slot).cast::<core::ffi::c_void>());
            *slot = core::ptr::null_mut();
        }
    }
}

// SAFETY: caller guarantees `p_hash_table` points to a valid `hash_table`
// created by `av1_hash_table_init` / `av1_hash_table_create`.
pub unsafe extern "C-unwind" fn av1_hash_table_destroy(p_hash_table: *mut hash_table) {
    clear_all(p_hash_table);
    aom_free((*p_hash_table).p_lookup_table.cast::<core::ffi::c_void>());
    (*p_hash_table).p_lookup_table = core::ptr::null_mut();
}

// SAFETY: caller guarantees `p_hash_table` points to a valid `hash_table`.
pub unsafe extern "C-unwind" fn av1_hash_table_create(p_hash_table: *mut hash_table) -> bool {
    if !(*p_hash_table).p_lookup_table.is_null() {
        clear_all(p_hash_table);
        return true;
    }
    (*p_hash_table).p_lookup_table =
        aom_calloc(kMaxAddr as usize, core::mem::size_of::<*mut Vector>()) as *mut *mut Vector;
    !(*p_hash_table).p_lookup_table.is_null()
}

// SAFETY: caller guarantees `p_hash_table` has an allocated `p_lookup_table` of
// `kMaxAddr` entries, `hash_value < kMaxAddr as u32`, and `curr_block_hash`
// points to an initialized `block_hash`.
unsafe fn hash_table_add_to_table(
    p_hash_table: *mut hash_table,
    hash_value: u32,
    curr_block_hash: *const block_hash,
) -> bool {
    let slot = (*p_hash_table).p_lookup_table.add(hash_value as usize);
    if (*slot).is_null() {
        let vec = aom_malloc(core::mem::size_of::<Vector>()) as *mut Vector;
        if vec.is_null() {
            return false;
        }
        if aom_vector_setup(vec, 10, core::mem::size_of::<block_hash>()) == VECTOR_ERROR {
            aom_free(vec.cast::<core::ffi::c_void>());
            return false;
        }
        *slot = vec;
    }
    let vec = *slot;
    if aom_vector_byte_size(vec)
        < (kMaxCandidatesPerHashBucket as usize).wrapping_mul(core::mem::size_of::<block_hash>())
    {
        if aom_vector_push_back(vec, curr_block_hash as *mut core::ffi::c_void) == VECTOR_ERROR {
            return false;
        }
    }
    true
}

// SAFETY: caller guarantees `p_hash_table` has an allocated `p_lookup_table`
// and `hash_value < kMaxAddr as u32`.
pub unsafe extern "C-unwind" fn av1_hash_table_count(
    p_hash_table: *const hash_table,
    hash_value: u32,
) -> i32 {
    let vec = *(*p_hash_table).p_lookup_table.add(hash_value as usize);
    if vec.is_null() {
        0
    } else {
        (*vec).size as i32
    }
}

// SAFETY: caller guarantees `p_hash_table` has an allocated `p_lookup_table`,
// `hash_value < kMaxAddr as u32`, and the bucket is non-empty.
pub unsafe extern "C-unwind" fn av1_hash_get_first_iterator(
    p_hash_table: *mut hash_table,
    hash_value: u32,
) -> VectorIterator {
    c_assert!(
        av1_hash_table_count(p_hash_table, hash_value) > 0,
        c"av1_hash_table_count(p_hash_table, hash_value) > 0",
        c"upstream/aom/av1/encoder/hash_motion.c",
        165,
        c"av1_hash_get_first_iterator"
    );
    aom_vector_begin(*(*p_hash_table).p_lookup_table.add(hash_value as usize))
}

// SAFETY: caller guarantees `picture` points to a valid `YV12_BUFFER_CONFIG`
// whose luma buffer covers `y_crop_height` rows of `y_crop_width` samples at
// `y_stride`, and `pic_block_hash` points to at least
// `y_crop_width * y_crop_height` writable (possibly uninitialized) `u32` slots.
pub unsafe extern "C-unwind" fn av1_generate_block_2x2_hash_value(
    picture: *const YV12_BUFFER_CONFIG,
    pic_block_hash: *mut u32,
) {
    let pic_width = (*picture).c2rust_unnamed_1.c2rust_unnamed.y_crop_width;
    let pic_height = (*picture).c2rust_unnamed_2.c2rust_unnamed.y_crop_height;
    let x_end = pic_width - 1;
    let y_end = pic_height - 1;
    if x_end <= 0 || y_end <= 0 {
        return;
    }
    let stride = (*picture).c2rust_unnamed_3.c2rust_unnamed.y_stride as isize;
    let y_buf = (*picture).c2rust_unnamed_4.c2rust_unnamed.y_buffer;
    let dst_base = pic_block_hash.cast::<MaybeUninit<u32>>();
    let x_len = x_end as usize;
    let row_len = x_len + 1;
    let pic_w = pic_width as usize;

    if (*picture).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        let y16 = CONVERT_TO_SHORTPTR(y_buf) as *const u16;
        for y in 0..(y_end as usize) {
            let row0 = core::slice::from_raw_parts(y16.offset(y as isize * stride), row_len);
            let row1 = core::slice::from_raw_parts(y16.offset((y as isize + 1) * stride), row_len);
            let dst = core::slice::from_raw_parts_mut(dst_base.add(y * pic_w), x_len);
            safe::hash_2x2_row_u16(row0, row1, dst);
        }
    } else {
        for y in 0..(y_end as usize) {
            let row0 = core::slice::from_raw_parts(y_buf.offset(y as isize * stride), row_len);
            let row1 =
                core::slice::from_raw_parts(y_buf.offset((y as isize + 1) * stride), row_len);
            let dst = core::slice::from_raw_parts_mut(dst_base.add(y * pic_w), x_len);
            safe::hash_2x2_row_u8(row0, row1, dst);
        }
    }
}

// SAFETY: caller guarantees `intrabc_hash_info` has an initialized CRC32C table,
// `picture` is valid, `src_pic_block_hash` holds readable hashes for the previous
// pyramid level, and `dst_pic_block_hash` points to disjoint writable (possibly
// uninitialized) storage of `y_crop_width * y_crop_height` `u32` entries.
pub unsafe extern "C-unwind" fn av1_generate_block_hash_value(
    intrabc_hash_info: *mut IntraBCHashInfo,
    picture: *const YV12_BUFFER_CONFIG,
    block_size: i32,
    src_pic_block_hash: *const u32,
    dst_pic_block_hash: *mut u32,
) {
    let table = &(*intrabc_hash_info).crc_calculator.table;
    let pic_width = (*picture).c2rust_unnamed_1.c2rust_unnamed.y_crop_width;
    let pic_height = (*picture).c2rust_unnamed_2.c2rust_unnamed.y_crop_height;
    let x_end = pic_width - block_size + 1;
    let y_end = pic_height - block_size + 1;
    if x_end <= 0 || y_end <= 0 {
        return;
    }
    let src_size = (block_size >> 1) as usize;
    let pic_w = pic_width as usize;
    let x_len = x_end as usize;
    let src_row_len = x_len + src_size;
    let dst_base = dst_pic_block_hash.cast::<MaybeUninit<u32>>();

    for y in 0..(y_end as usize) {
        let src_row0 = core::slice::from_raw_parts(src_pic_block_hash.add(y * pic_w), src_row_len);
        let src_row1 = core::slice::from_raw_parts(
            src_pic_block_hash.add((y + src_size) * pic_w),
            src_row_len,
        );
        let dst_row = core::slice::from_raw_parts_mut(dst_base.add(y * pic_w), x_len);
        safe::combine_block_hash_row(table, src_row0, src_row1, src_size, dst_row);
    }
}

// SAFETY: caller guarantees `p_hash_table` has an allocated `p_lookup_table`,
// `pic_hash` points to an allocation of at least `pic_width * pic_height`
// `u32` slots where every entry in `[0..y_end) x [0..x_end)` is initialized
// (trailing columns/rows beyond `x_end`/`y_end` may remain uninitialized), and
// `block_size` is a valid power-of-two block size in `4..=128`.
pub unsafe extern "C-unwind" fn av1_add_to_hash_map_by_row_with_precal_data(
    p_hash_table: *mut hash_table,
    pic_hash: *const u32,
    pic_width: i32,
    pic_height: i32,
    block_size: i32,
) -> bool {
    safe::for_each_precal_hash_entry(
        pic_width,
        pic_height,
        block_size,
        |x_pos, y_pos| pic_hash.offset((y_pos * pic_width + x_pos) as isize).read(),
        |h1, entry| hash_table_add_to_table(p_hash_table, h1, &raw const entry),
    )
}

// SAFETY: caller guarantees `picture` points to a valid `YV12_BUFFER_CONFIG`
// whose luma buffer covers `[y_start..y_start+block_size) x [x_start..x_start+block_size)`
// at `y_stride`.
pub unsafe extern "C-unwind" fn av1_hash_is_horizontal_perfect(
    picture: *const YV12_BUFFER_CONFIG,
    block_size: i32,
    x_start: i32,
    y_start: i32,
) -> i32 {
    if block_size <= 1 {
        return 1;
    }
    let stride = (*picture).c2rust_unnamed_3.c2rust_unnamed.y_stride as isize;
    let y_buf = (*picture).c2rust_unnamed_4.c2rust_unnamed.y_buffer;
    let bs = block_size as usize;
    let start_off = y_start as isize * stride + x_start as isize;
    if (*picture).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        let base = (CONVERT_TO_SHORTPTR(y_buf) as *const u16).offset(start_off);
        for i in 0..bs {
            let row = core::slice::from_raw_parts(base.offset(i as isize * stride), bs);
            if !safe::is_row_constant(row) {
                return 0;
            }
        }
    } else {
        let base = y_buf.offset(start_off);
        for i in 0..bs {
            let row = core::slice::from_raw_parts(base.offset(i as isize * stride), bs);
            if !safe::is_row_constant(row) {
                return 0;
            }
        }
    }
    1
}

// SAFETY: caller guarantees `picture` points to a valid `YV12_BUFFER_CONFIG`
// whose luma buffer covers `[y_start..y_start+block_size) x [x_start..x_start+block_size)`
// at `y_stride`.
pub unsafe extern "C-unwind" fn av1_hash_is_vertical_perfect(
    picture: *const YV12_BUFFER_CONFIG,
    block_size: i32,
    x_start: i32,
    y_start: i32,
) -> i32 {
    if block_size <= 1 {
        return 1;
    }
    let stride = (*picture).c2rust_unnamed_3.c2rust_unnamed.y_stride as isize;
    let y_buf = (*picture).c2rust_unnamed_4.c2rust_unnamed.y_buffer;
    let bs = block_size as usize;
    let start_off = y_start as isize * stride + x_start as isize;
    if (*picture).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        let base = (CONVERT_TO_SHORTPTR(y_buf) as *const u16).offset(start_off);
        let first_row = core::slice::from_raw_parts(base, bs);
        for j in 1..bs {
            let row = core::slice::from_raw_parts(base.offset(j as isize * stride), bs);
            if row != first_row {
                return 0;
            }
        }
    } else {
        let base = y_buf.offset(start_off);
        let first_row = core::slice::from_raw_parts(base, bs);
        for j in 1..bs {
            let row = core::slice::from_raw_parts(base.offset(j as isize * stride), bs);
            if row != first_row {
                return 0;
            }
        }
    }
    1
}

// SAFETY: caller guarantees `intra_bc_hash_info` has an initialized CRC32C table
// and two disjoint 4096-element `hash_value_buffer` scratch buffers, `y_src`
// covers `block_size x block_size` readable samples at `stride` (encoded via
// `CONVERT_TO_BYTEPTR` when `use_highbitdepth != 0`), `block_size` is in
// `{4, 8, 16, 32, 64, 128}`, and `hash_value1`/`hash_value2` are valid for writes.
pub unsafe extern "C-unwind" fn av1_get_block_hash_value(
    intra_bc_hash_info: *mut IntraBCHashInfo,
    y_src: *const u8,
    stride: i32,
    block_size: i32,
    hash_value1: *mut u32,
    hash_value2: *mut u32,
    use_highbitdepth: i32,
) {
    let add_value = safe::block_hash_add_value(block_size);
    let crc_mask = ((1 << kSrcBits) - 1) as u32;
    let table = &(*intra_bc_hash_info).crc_calculator.table;
    let bufs = (*intra_bc_hash_info).hash_value_buffer;
    let bs = block_size as usize;
    let mut sub_w = bs >> 1;
    let stride_isize = stride as isize;

    // Pass 0: populate 2x2 hashes into `bufs[0][..sub_w * sub_w]`.
    let buf0_uninit = bufs[0].cast::<MaybeUninit<u32>>();
    if use_highbitdepth != 0 {
        let y16 = CONVERT_TO_SHORTPTR(y_src) as *const u16;
        for hy in 0..sub_w {
            let y_pos = (hy * 2) as isize;
            let row0 = core::slice::from_raw_parts(y16.offset(y_pos * stride_isize), bs);
            let row1 = core::slice::from_raw_parts(y16.offset((y_pos + 1) * stride_isize), bs);
            let dst_base = hy * sub_w;
            c_assert!(
                (dst_base + sub_w - 1) < 4096,
                c"pos < AOM_BUFFER_SIZE_FOR_BLOCK_HASH",
                c"upstream/aom/av1/encoder/hash_motion.c",
                420,
                c"av1_get_block_hash_value"
            );
            let dst = core::slice::from_raw_parts_mut(buf0_uninit.add(dst_base), sub_w);
            safe::hash_2x2_strided_u16(row0, row1, dst);
        }
    } else {
        for hy in 0..sub_w {
            let y_pos = (hy * 2) as isize;
            let row0 = core::slice::from_raw_parts(y_src.offset(y_pos * stride_isize), bs);
            let row1 = core::slice::from_raw_parts(y_src.offset((y_pos + 1) * stride_isize), bs);
            let dst_base = hy * sub_w;
            c_assert!(
                (dst_base + sub_w - 1) < 4096,
                c"pos < AOM_BUFFER_SIZE_FOR_BLOCK_HASH",
                c"upstream/aom/av1/encoder/hash_motion.c",
                436,
                c"av1_get_block_hash_value"
            );
            let dst = core::slice::from_raw_parts_mut(buf0_uninit.add(dst_base), sub_w);
            safe::hash_2x2_strided_u8(row0, row1, dst);
        }
    }

    let mut src_w = sub_w;
    sub_w >>= 1;
    let mut src_idx = 0usize;
    let mut dst_idx = 1usize;
    let mut sub_width = 4usize;
    while sub_width <= bs {
        dst_idx = 1 - src_idx;
        let src_slice = core::slice::from_raw_parts(bufs[src_idx], src_w * src_w);
        let dst_slice = core::slice::from_raw_parts_mut(
            bufs[dst_idx].cast::<MaybeUninit<u32>>(),
            sub_w * sub_w,
        );
        safe::hash_pyramid_step(table, src_slice, dst_slice, src_w, sub_w);
        src_w = sub_w;
        sub_w >>= 1;
        sub_width *= 2;
        src_idx = 1 - src_idx;
    }

    let final_hash = *bufs[dst_idx];
    hash_value1.write((final_hash & crc_mask).wrapping_add(add_value));
    hash_value2.write(final_hash);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_hash_matches_pyramid_and_table_lifecycle() {
        // SAFETY: zeroed `IntraBCHashInfo` is valid before init.
        let mut info: IntraBCHashInfo = unsafe { MaybeUninit::zeroed().assume_init() };
        let mut scratch0 = [MaybeUninit::<u32>::uninit(); 4096];
        let mut scratch1 = [MaybeUninit::<u32>::uninit(); 4096];
        info.hash_value_buffer[0] = scratch0.as_mut_ptr().cast();
        info.hash_value_buffer[1] = scratch1.as_mut_ptr().cast();

        // SAFETY: `info` is valid and exclusively owned.
        unsafe {
            av1_hash_table_init(&raw mut info);
            assert_eq!(info.crc_initialized, 1);
            assert!(av1_hash_table_create(&raw mut info.intrabc_hash_table));
        }

        let mut img = [0u8; 8 * 8];
        for (i, px) in img.iter_mut().enumerate() {
            *px = (i as u8).wrapping_mul(13).wrapping_add(7);
        }

        let mut h1 = 0u32;
        let mut h2 = 0u32;
        // SAFETY: `img` covers 8x8 pixels at stride 8 and `info` is initialized.
        unsafe {
            av1_get_block_hash_value(
                &raw mut info,
                img.as_ptr(),
                8,
                8,
                &raw mut h1,
                &raw mut h2,
                0,
            );
        }
        assert_eq!(h1, (h2 & ((1 << kSrcBits) - 1)).wrapping_add(1 << kSrcBits));

        // SAFETY: clean destroy after create.
        unsafe {
            av1_hash_table_destroy(&raw mut info.intrabc_hash_table);
            assert!(info.intrabc_hash_table.p_lookup_table.is_null());
        }
    }

    #[test]
    fn horizontal_and_vertical_perfect_checks() {
        let mut buf = [0u8; 16];
        for r in 0..4 {
            for c in 0..4 {
                buf[r * 4 + c] = (r as u8) * 10;
            }
        }
        // SAFETY: zeroed `YV12_BUFFER_CONFIG` with luma fields populated.
        let mut pic: YV12_BUFFER_CONFIG = unsafe { MaybeUninit::zeroed().assume_init() };
        pic.c2rust_unnamed_1.c2rust_unnamed.y_crop_width = 4;
        pic.c2rust_unnamed_2.c2rust_unnamed.y_crop_height = 4;
        pic.c2rust_unnamed_3.c2rust_unnamed.y_stride = 4;
        pic.c2rust_unnamed_4.c2rust_unnamed.y_buffer = buf.as_mut_ptr();

        // SAFETY: `pic` covers 4x4 pixels at stride 4.
        unsafe {
            assert_eq!(av1_hash_is_horizontal_perfect(&raw const pic, 4, 0, 0), 1);
            assert_eq!(av1_hash_is_vertical_perfect(&raw const pic, 4, 0, 0), 0);
        }

        for r in 0..4 {
            for c in 0..4 {
                buf[r * 4 + c] = (c as u8) * 10;
            }
        }
        pic.c2rust_unnamed_4.c2rust_unnamed.y_buffer = buf.as_mut_ptr();
        // SAFETY: `pic` covers 4x4 pixels at stride 4.
        unsafe {
            assert_eq!(av1_hash_is_horizontal_perfect(&raw const pic, 4, 0, 0), 0);
            assert_eq!(av1_hash_is_vertical_perfect(&raw const pic, 4, 0, 0), 1);
        }
    }

    #[test]
    fn add_to_hash_map_handles_uninit_aom_malloc_trailing_entries() {
        // Mirrors `encodeframe.rs`: `pic_block_hash` is allocated via `aom_malloc`
        // so entries outside `[0..y_end) x [0..x_end)` remain uninitialized.
        let pic_w = 8i32;
        let pic_h = 8i32;
        let mut img = [0u8; 64];
        for (i, px) in img.iter_mut().enumerate() {
            *px = (i as u8).wrapping_mul(17).wrapping_add(3);
        }
        // SAFETY: zeroed structs are valid before setting fields / init.
        let mut pic: YV12_BUFFER_CONFIG = unsafe { MaybeUninit::zeroed().assume_init() };
        pic.c2rust_unnamed_1.c2rust_unnamed.y_crop_width = pic_w;
        pic.c2rust_unnamed_2.c2rust_unnamed.y_crop_height = pic_h;
        pic.c2rust_unnamed_3.c2rust_unnamed.y_stride = pic_w;
        pic.c2rust_unnamed_4.c2rust_unnamed.y_buffer = img.as_mut_ptr();

        // SAFETY: zeroed `IntraBCHashInfo` is valid before `av1_hash_table_init`.
        let mut info: IntraBCHashInfo = unsafe { MaybeUninit::zeroed().assume_init() };
        // SAFETY: allocates uninitialized `u32` buffers, populates valid regions,
        // inserts into hash table, and frees all allocations.
        unsafe {
            av1_hash_table_init(&raw mut info);
            assert!(av1_hash_table_create(&raw mut info.intrabc_hash_table));

            let bytes = (pic_w * pic_h) as usize * core::mem::size_of::<u32>();
            let hash_2x2 = aom_malloc(bytes) as *mut u32;
            let hash_4x4 = aom_malloc(bytes) as *mut u32;
            assert!(!hash_2x2.is_null() && !hash_4x4.is_null());

            av1_generate_block_2x2_hash_value(&raw const pic, hash_2x2);
            av1_generate_block_hash_value(&raw mut info, &raw const pic, 4, hash_2x2, hash_4x4);
            assert!(av1_add_to_hash_map_by_row_with_precal_data(
                &raw mut info.intrabc_hash_table,
                hash_4x4,
                pic_w,
                pic_h,
                4,
            ));

            let h0 = hash_4x4.read();
            let h1 = h0 & ((1 << kSrcBits) - 1);
            assert!(av1_hash_table_count(&raw const info.intrabc_hash_table, h1) >= 1);

            aom_free(hash_4x4.cast());
            aom_free(hash_2x2.cast());
            av1_hash_table_destroy(&raw mut info.intrabc_hash_table);
        }
    }
}
