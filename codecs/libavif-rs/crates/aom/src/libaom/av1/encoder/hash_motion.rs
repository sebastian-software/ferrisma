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

use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_malloc};
use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::av1::encoder::hash::av1_crc32c_calculator_init;
use crate::av1::encoder::types::*;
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

    fn hash_pyramid_step_slice(
        table: &[[u32; 256]; 8],
        src: &[u32],
        dst: &mut [u32],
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
                dst[dst_pos] = crc32c_u32x4(table, p);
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
    pub(super) fn assert_bucket_nonempty(nonempty: bool) {
        crate::platform::c_assert!(
            nonempty,
            c"av1_hash_table_count(p_hash_table, hash_value) > 0",
            c"upstream/aom/av1/encoder/hash_motion.c",
            165,
            c"av1_hash_get_first_iterator"
        );
    }

    pub(super) fn hash_2x2_dims(pic_w: i32, pic_h: i32) -> Option<(usize, usize, usize)> {
        if pic_w <= 1 || pic_h <= 1 {
            return None;
        }
        Some((pic_w as usize, (pic_w - 1) as usize, (pic_h - 1) as usize))
    }

    pub(super) fn block_hash_dims(
        pic_w: i32,
        pic_h: i32,
        block_size: i32,
    ) -> Option<(usize, usize, usize, usize)> {
        let x_end = pic_w - block_size + 1;
        let y_end = pic_h - block_size + 1;
        if x_end <= 0 || y_end <= 0 {
            return None;
        }
        Some((
            pic_w as usize,
            (block_size >> 1) as usize,
            x_end as usize,
            y_end as usize,
        ))
    }

    pub(super) fn run_hash_pyramid(
        table: &[[u32; 256]; 8],
        b0: &mut [u32],
        bs: usize,
        add_val: u32,
    ) -> (u32, u32) {
        let mut b1 = [0u32; 1024];
        let (mut src_w, mut sub_w, mut sw, mut src_is_b0) = (bs >> 1, bs >> 2, 4usize, true);
        let mut last = b0[0];
        while sw <= bs {
            if src_is_b0 {
                hash_pyramid_step_slice(
                    table,
                    &b0[..src_w * src_w],
                    &mut b1[..sub_w * sub_w],
                    src_w,
                    sub_w,
                );
                last = b1[0];
            } else {
                hash_pyramid_step_slice(
                    table,
                    &b1[..src_w * src_w],
                    &mut b0[..sub_w * sub_w],
                    src_w,
                    sub_w,
                );
                last = b0[0];
            }
            (src_w, sub_w, sw, src_is_b0) = (sub_w, sub_w >> 1, sw * 2, !src_is_b0);
        }
        (
            (last & ((1 << kSrcBits) - 1) as u32).wrapping_add(add_val),
            last,
        )
    }

    pub(super) fn check_perfect_rows<'a, T: PartialEq + Copy + 'a>(
        bs: usize,
        horiz: bool,
        mut row: impl FnMut(usize) -> &'a [T],
    ) -> i32 {
        let f = row(0);
        if horiz && !is_row_constant(f) {
            return 0;
        }
        for i in 1..bs {
            let r = row(i);
            if if horiz { !is_row_constant(r) } else { r != f } {
                return 0;
            }
        }
        1
    }

    pub(super) fn hash_2x2_plane<'a, T: 'a>(
        yl: usize,
        xl: usize,
        pw: usize,
        dst: &mut [MaybeUninit<u32>],
        mut row: impl FnMut(usize) -> &'a [T],
        mut hash_row: impl FnMut(&'a [T], &'a [T], &mut [MaybeUninit<u32>]),
    ) {
        for y in 0..yl {
            hash_row(row(y), row(y + 1), &mut dst[y * pw..y * pw + xl]);
        }
    }

    pub(super) fn combine_block_hash_plane<'a>(
        table: &[[u32; 256]; 8],
        yl: usize,
        ss: usize,
        mut src_row: impl FnMut(usize) -> &'a [u32],
        mut dst_row: impl FnMut(usize) -> &'a mut [MaybeUninit<u32>],
    ) {
        for y in 0..yl {
            combine_block_hash_row(table, src_row(y), src_row(y + ss), ss, dst_row(y));
        }
    }

    pub(super) fn hash_block_2x2<'a, T: 'a>(
        sub_w: usize,
        line: u32,
        b0: &mut [MaybeUninit<u32>],
        mut row: impl FnMut(usize) -> &'a [T],
        mut hash_row: impl FnMut(&'a [T], &'a [T], &mut [MaybeUninit<u32>]),
    ) {
        for hy in 0..sub_w {
            assert_hash_buf_pos(hy * sub_w + sub_w - 1, line);
            let dst = &mut b0[hy * sub_w..hy * sub_w + sub_w];
            hash_row(row(hy * 2), row(hy * 2 + 1), dst);
        }
    }

    pub(super) fn assert_hash_buf_pos(pos: usize, line: u32) {
        crate::platform::c_assert!(
            pos < 4096,
            c"pos < AOM_BUFFER_SIZE_FOR_BLOCK_HASH",
            c"upstream/aom/av1/encoder/hash_motion.c",
            line,
            c"av1_get_block_hash_value"
        );
    }
}

// SAFETY: caller guarantees `intrabc_hash_info` points to a valid, exclusively
// accessible `IntraBCHashInfo` struct.
pub unsafe extern "C-unwind" fn av1_hash_table_init(intrabc_hash_info: *mut IntraBCHashInfo) {
    if *(&raw const (*intrabc_hash_info).crc_initialized) == 0 {
        av1_crc32c_calculator_init(&raw mut (*intrabc_hash_info).crc_calculator);
        *(&raw mut (*intrabc_hash_info).crc_initialized) = 1;
    }
    *(&raw mut (*intrabc_hash_info).intrabc_hash_table.p_lookup_table) = core::ptr::null_mut();
}

// SAFETY: caller guarantees `p_hash_table` is valid and, when `p_lookup_table`
// is non-null, it points to `kMaxAddr` initialized `*mut Vector` slots whose
// non-null entries were allocated via `aom_malloc` + `aom_vector_setup`.
unsafe fn clear_all(p_hash_table: *mut hash_table) {
    let t = *(&raw const (*p_hash_table).p_lookup_table);
    if t.is_null() {
        return;
    }
    for s in core::slice::from_raw_parts_mut(t, kMaxAddr as usize) {
        if !s.is_null() {
            (aom_vector_destroy(*s), aom_free((*s).cast()));
            *s = core::ptr::null_mut();
        }
    }
}

// SAFETY: caller guarantees `p_hash_table` points to a valid `hash_table`
// created by `av1_hash_table_init` / `av1_hash_table_create`.
pub unsafe extern "C-unwind" fn av1_hash_table_destroy(p_hash_table: *mut hash_table) {
    clear_all(p_hash_table);
    aom_free((*(&raw const (*p_hash_table).p_lookup_table)).cast());
    *(&raw mut (*p_hash_table).p_lookup_table) = core::ptr::null_mut();
}

// SAFETY: caller guarantees `p_hash_table` points to a valid `hash_table`.
pub unsafe extern "C-unwind" fn av1_hash_table_create(p_hash_table: *mut hash_table) -> bool {
    if !(*(&raw const (*p_hash_table).p_lookup_table)).is_null() {
        clear_all(p_hash_table);
        return true;
    }
    let p = aom_calloc(kMaxAddr as usize, core::mem::size_of::<*mut Vector>()) as *mut *mut Vector;
    *(&raw mut (*p_hash_table).p_lookup_table) = p;
    !p.is_null()
}

// SAFETY: caller guarantees `picture` covers `[ys..ys+bs) x [xs..xs+bs)` at `y_stride`.
unsafe fn check_perfect_pic(
    picture: *const YV12_BUFFER_CONFIG,
    block_size: i32,
    xs: i32,
    ys: i32,
    horiz: bool,
) -> i32 {
    if block_size <= 1 {
        return 1;
    }
    let p = &*picture;
    let st = p.c2rust_unnamed_3.c2rust_unnamed.y_stride as isize;
    let yb = p.c2rust_unnamed_4.c2rust_unnamed.y_buffer;
    let bs = block_size as usize;
    let off = ys as isize * st + xs as isize;
    if p.flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        let b = (CONVERT_TO_SHORTPTR(yb) as *const u16).offset(off);
        let row = |i| core::slice::from_raw_parts(b.offset(i as isize * st), bs);
        safe::check_perfect_rows(bs, horiz, row)
    } else {
        let b = yb.offset(off);
        let row = |i| core::slice::from_raw_parts(b.offset(i as isize * st), bs);
        safe::check_perfect_rows(bs, horiz, row)
    }
}

// SAFETY: caller guarantees `p_hash_table` has an allocated `p_lookup_table`
// and `hash_value < kMaxAddr as u32`.
pub unsafe extern "C-unwind" fn av1_hash_table_count(
    p_hash_table: *const hash_table,
    hash_value: u32,
) -> i32 {
    let v = *(*(&raw const (*p_hash_table).p_lookup_table)).add(hash_value as usize);
    if v.is_null() {
        0
    } else {
        *(&raw const (*v).size) as i32
    }
}

// SAFETY: caller guarantees `p_hash_table` has an allocated `p_lookup_table`,
// `hash_value < kMaxAddr as u32`, and the bucket is non-empty.
pub unsafe extern "C-unwind" fn av1_hash_get_first_iterator(
    p_hash_table: *mut hash_table,
    hash_value: u32,
) -> VectorIterator {
    safe::assert_bucket_nonempty(av1_hash_table_count(p_hash_table, hash_value) > 0);
    aom_vector_begin(*(*(&raw const (*p_hash_table).p_lookup_table)).add(hash_value as usize))
}

// SAFETY: caller guarantees `picture` points to a valid `YV12_BUFFER_CONFIG`
// whose luma buffer covers `y_crop_height` rows of `y_crop_width` samples at
// `y_stride`, and `pic_block_hash` points to at least
// `y_crop_width * y_crop_height` writable (possibly uninitialized) `u32` slots.
pub unsafe extern "C-unwind" fn av1_generate_block_2x2_hash_value(
    picture: *const YV12_BUFFER_CONFIG,
    pic_block_hash: *mut u32,
) {
    let p = &*picture;
    let cw = p.c2rust_unnamed_1.c2rust_unnamed.y_crop_width;
    let ch = p.c2rust_unnamed_2.c2rust_unnamed.y_crop_height;
    let Some((pw, xl, yl)) = safe::hash_2x2_dims(cw, ch) else {
        return;
    };
    let st = p.c2rust_unnamed_3.c2rust_unnamed.y_stride as isize;
    let yb = p.c2rust_unnamed_4.c2rust_unnamed.y_buffer;
    let dst = core::slice::from_raw_parts_mut(pic_block_hash.cast(), (yl - 1) * pw + xl);
    if p.flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        let y16 = CONVERT_TO_SHORTPTR(yb) as *const u16;
        let row = |y| core::slice::from_raw_parts(y16.offset(y as isize * st), xl + 1);
        safe::hash_2x2_plane(yl, xl, pw, dst, row, safe::hash_2x2_row_u16);
    } else {
        let row = |y| core::slice::from_raw_parts(yb.offset(y as isize * st), xl + 1);
        safe::hash_2x2_plane(yl, xl, pw, dst, row, safe::hash_2x2_row_u8);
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
    let p = &*picture;
    let cw = p.c2rust_unnamed_1.c2rust_unnamed.y_crop_width;
    let ch = p.c2rust_unnamed_2.c2rust_unnamed.y_crop_height;
    let Some((pw, ss, xl, yl)) = safe::block_hash_dims(cw, ch, block_size) else {
        return;
    };
    let tbl = &*(&raw const (*intrabc_hash_info).crc_calculator.table);
    let sr = |y| core::slice::from_raw_parts(src_pic_block_hash.add(y * pw), xl + ss);
    let dr = |y| core::slice::from_raw_parts_mut(dst_pic_block_hash.add(y * pw).cast(), xl);
    safe::combine_block_hash_plane(tbl, yl, ss, sr, dr);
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
    let lt = *(&raw const (*p_hash_table).p_lookup_table);
    let bsz = core::mem::size_of::<block_hash>();
    let max_b = (kMaxCandidatesPerHashBucket as usize).wrapping_mul(bsz);
    let read_h = |x, y| pic_hash.offset((y * pic_width + x) as isize).read();
    safe::for_each_precal_hash_entry(pic_width, pic_height, block_size, read_h, |h1, e| {
        let s = lt.add(h1 as usize);
        if (*s).is_null() {
            let v = aom_malloc(core::mem::size_of::<Vector>()) as *mut Vector;
            if v.is_null() {
                return false;
            }
            if aom_vector_setup(v, 10, bsz) == VECTOR_ERROR {
                aom_free(v.cast());
                return false;
            }
            *s = v;
        }
        aom_vector_byte_size(*s) >= max_b
            || aom_vector_push_back(*s, (&raw const e).cast_mut().cast()) != VECTOR_ERROR
    })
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
    check_perfect_pic(picture, block_size, x_start, y_start, true)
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
    check_perfect_pic(picture, block_size, x_start, y_start, false)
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
    let add_val = safe::block_hash_add_value(block_size);
    let (bs, st) = (block_size as usize, stride as isize);
    let tbl = &*(&raw const (*intra_bc_hash_info).crc_calculator.table);
    let b0_ptr = *(&raw const (*intra_bc_hash_info).hash_value_buffer[0]);
    let sub_w = bs >> 1;
    let b0 = core::slice::from_raw_parts_mut(b0_ptr.cast(), sub_w * sub_w);
    if use_highbitdepth != 0 {
        let y16 = CONVERT_TO_SHORTPTR(y_src) as *const u16;
        let row = |r| core::slice::from_raw_parts(y16.offset(r as isize * st), bs);
        safe::hash_block_2x2(sub_w, 420, b0, row, safe::hash_2x2_strided_u16);
    } else {
        let row = |r| core::slice::from_raw_parts(y_src.offset(r as isize * st), bs);
        safe::hash_block_2x2(sub_w, 436, b0, row, safe::hash_2x2_strided_u8);
    }
    let init0 = core::slice::from_raw_parts_mut(b0_ptr, sub_w * sub_w);
    let (h1, h2) = safe::run_hash_pyramid(tbl, init0, bs, add_val);
    (hash_value1.write(h1), hash_value2.write(h2));
}

#[cfg(test)]
mod tests {
    use core::mem::MaybeUninit;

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
        // so entries outside `[0..y_end) x [0..x_end)` remain uninitialized across
        // every pyramid level (2x2 -> 4x4 -> 8x8).
        let pic_w = 16i32;
        let pic_h = 16i32;
        let mut img = [0u8; 256];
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
            let hash_8x8 = aom_malloc(bytes) as *mut u32;
            assert!(!hash_2x2.is_null() && !hash_4x4.is_null() && !hash_8x8.is_null());

            av1_generate_block_2x2_hash_value(&raw const pic, hash_2x2);
            av1_generate_block_hash_value(&raw mut info, &raw const pic, 4, hash_2x2, hash_4x4);
            av1_generate_block_hash_value(&raw mut info, &raw const pic, 8, hash_4x4, hash_8x8);
            assert!(av1_add_to_hash_map_by_row_with_precal_data(
                &raw mut info.intrabc_hash_table,
                hash_4x4,
                pic_w,
                pic_h,
                4,
            ));
            assert!(av1_add_to_hash_map_by_row_with_precal_data(
                &raw mut info.intrabc_hash_table,
                hash_8x8,
                pic_w,
                pic_h,
                8,
            ));

            let h0 = hash_4x4.read();
            let h1 = h0 & ((1 << kSrcBits) - 1);
            assert!(av1_hash_table_count(&raw const info.intrabc_hash_table, h1) >= 1);

            aom_free(hash_8x8.cast());
            aom_free(hash_4x4.cast());
            aom_free(hash_2x2.cast());
            av1_hash_table_destroy(&raw mut info.intrabc_hash_table);
        }
    }
}
