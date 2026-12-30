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

// Ported from upstream/aom/av1/common/cdef.c.

use core::mem::MaybeUninit;

use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::av1::common::av1_common_int::av1_num_planes;
use crate::av1::common::av1_rtcd::{cdef_copy_rect8_16bit_to_16bit, cdef_copy_rect8_8bit_to_16bit};
use crate::av1::common::blockd::get_plane_type;
use crate::av1::common::cdef_block::{av1_cdef_filter_fb, fill_rect};
use crate::av1::common::common_data::{mi_size_high, mi_size_wide};
use crate::av1::common::reconinter::av1_setup_dst_planes;
use crate::types::*;

#[inline]
fn cdef_sb_list_bounds(
    mi_rows: i32,
    mi_cols: i32,
    mi_row: i32,
    mi_col: i32,
    bs: BLOCK_SIZE,
) -> (i32, i32) {
    let maxc_cap = if bs == BLOCK_128X128 || bs == BLOCK_128X64 {
        128 >> 2
    } else {
        64 >> 2
    };
    let maxr_cap = if bs == BLOCK_128X128 || bs == BLOCK_64X128 {
        128 >> 2
    } else {
        64 >> 2
    };
    (
        (mi_rows - mi_row).min(maxr_cap),
        (mi_cols - mi_col).min(maxc_cap),
    )
}

#[inline]
fn copy_u8_to_u16_row(src: &[u8], dst: &mut [MaybeUninit<u16>]) {
    for (d, &s) in dst.iter_mut().zip(src) {
        d.write(u16::from(s));
    }
}

#[inline]
fn copy_u16_to_u16_row(src: &[u16], dst: &mut [MaybeUninit<u16>]) {
    for (d, &s) in dst.iter_mut().zip(src) {
        d.write(s);
    }
}

struct CdefPrepLayout {
    nvfb: i32,
    nhfb: i32,
    cstart: i32,
    cend: i32,
    rend: i32,
    hsize: i32,
    vsize: i32,
    bot_offset: i32,
    stride: i32,
}

#[inline]
fn compute_cdef_prep_layout(
    mi_rows: i32,
    mi_cols: i32,
    subsampling_x: i32,
    mi_wide_l2: i32,
    mi_high_l2: i32,
    cdef_left: i32,
    fbc: i32,
    fbr: i32,
    plane: i32,
) -> CdefPrepLayout {
    let luma_stride = ((mi_cols << 2) + ((1 << 4) - 1)) & !((1 << 4) - 1);
    let nvfb = (mi_rows + MI_SIZE_64X64 - 1) / MI_SIZE_64X64;
    let nhfb = (mi_cols + MI_SIZE_64X64 - 1) / MI_SIZE_64X64;
    let cstart = if cdef_left == 0 { -CDEF_HBORDER } else { 0 };
    let nhb = (64 >> 2).min(mi_cols - (64 >> 2) * fbc);
    let nvb = (64 >> 2).min(mi_rows - (64 >> 2) * fbr);
    let hsize = nhb << mi_wide_l2;
    let vsize = nvb << mi_high_l2;
    let bot_offset = (vsize + CDEF_VBORDER) * CDEF_BSTRIDE;
    let stride = luma_stride
        >> if plane == AOM_PLANE_Y {
            0
        } else {
            subsampling_x
        };
    let cend = if fbc == nhfb - 1 {
        hsize
    } else {
        hsize + CDEF_HBORDER
    };
    let rend = if fbr == nvfb - 1 {
        vsize
    } else {
        vsize + CDEF_VBORDER
    };
    CdefPrepLayout {
        nvfb,
        nhfb,
        cstart,
        cend,
        rend,
        hsize,
        vsize,
        bot_offset,
        stride,
    }
}

#[inline]
fn decode_cdef_strengths(
    cdef_info: &CdefInfo,
    mbmi_cdef_strength: usize,
    num_planes: i32,
) -> ([i32; 2], [i32; 2], [bool; 2]) {
    let mut level = [0i32; 2];
    let mut sec_strength = [0i32; 2];
    let mut is_zero = [true; 2];

    let y = PLANE_TYPE_Y as usize;
    level[y] = cdef_info.cdef_strengths[mbmi_cdef_strength] / CDEF_SEC_STRENGTHS;
    sec_strength[y] = cdef_info.cdef_strengths[mbmi_cdef_strength] % CDEF_SEC_STRENGTHS;
    sec_strength[y] += i32::from(sec_strength[y] == 3);
    is_zero[y] = level[y] == 0 && sec_strength[y] == 0;

    if num_planes > 1 {
        let uv = PLANE_TYPE_UV as usize;
        level[uv] = cdef_info.cdef_uv_strengths[mbmi_cdef_strength] / CDEF_SEC_STRENGTHS;
        sec_strength[uv] = cdef_info.cdef_uv_strengths[mbmi_cdef_strength] % CDEF_SEC_STRENGTHS;
        sec_strength[uv] += i32::from(sec_strength[uv] == 3);
        is_zero[uv] = level[uv] == 0 && sec_strength[uv] == 0;
    }

    (level, sec_strength, is_zero)
}

#[inline]
fn init_fb_row_metadata(
    fb_info: &mut CdefBlockInfo,
    mi_rows: i32,
    cdef_damping: i32,
    bit_depth: u32,
    src: *mut u16,
    fbr: i32,
) -> i32 {
    let nvfb = (mi_rows + MI_SIZE_64X64 - 1) / MI_SIZE_64X64;
    fb_info.frame_boundary[TOP as usize] = i32::from(MI_SIZE_64X64 * fbr == 0);
    fb_info.frame_boundary[BOTTOM as usize] = if fbr != nvfb - 1 {
        i32::from(MI_SIZE_64X64 * (fbr + 1) == mi_rows)
    } else {
        1
    };
    fb_info.src = src;
    fb_info.damping = cdef_damping;
    fb_info.coeff_shift = bit_depth.saturating_sub(8) as i32;
    fb_info.dir = [[0; 16]; 16];
    fb_info.var = [[0; 16]; 16];
    nvfb
}

#[inline]
fn set_fb_col_boundaries(fb_info: &mut CdefBlockInfo, mi_cols: i32, nhfb: i32, fbc: i32) {
    fb_info.frame_boundary[LEFT as usize] = i32::from(MI_SIZE_64X64 * fbc == 0);
    fb_info.frame_boundary[RIGHT as usize] = if fbc != nhfb - 1 {
        i32::from(MI_SIZE_64X64 * (fbc + 1) == mi_cols)
    } else {
        1
    };
}

// SAFETY: caller guarantees `mi_params` points to a valid
// `CommonModeInfoParams` whose `mi_grid_base` covers `(mi_row..mi_row+maxr,
// mi_col..mi_col+maxc)` with non-null `MB_MODE_INFO` pointers at stride
// `mi_stride`, and `dlist` has enough writable (possibly uninitialized) entries
// for the superblock (up to 256).
pub unsafe extern "C-unwind" fn av1_cdef_compute_sb_list(
    mi_params: *const CommonModeInfoParams,
    mi_row: i32,
    mi_col: i32,
    dlist: *mut cdef_list,
    bs: BLOCK_SIZE,
) -> i32 {
    let grid = (*mi_params).mi_grid_base;
    let mi_stride = (*mi_params).mi_stride as isize;
    let (maxr, maxc) = cdef_sb_list_bounds(
        (*mi_params).mi_rows,
        (*mi_params).mi_cols,
        mi_row,
        mi_col,
        bs,
    );
    let bh = i32::from(mi_size_high[BLOCK_8X8 as usize]);
    let bw = i32::from(mi_size_wide[BLOCK_8X8 as usize]);
    let mut count = 0i32;
    let mut r = 0;
    while r < maxr {
        let mut c = 0;
        while c < maxc {
            let mut all_skip = true;
            'check: for dr in 0..bh {
                let row_ptr = grid.offset((mi_row + r + dr) as isize * mi_stride);
                for dc in 0..bw {
                    let mbmi = *row_ptr.offset((mi_col + c + dc) as isize);
                    if (*mbmi).skip_txfm == 0 {
                        all_skip = false;
                        break 'check;
                    }
                }
            }
            if !all_skip {
                dlist.offset(count as isize).write(cdef_list {
                    by: (r >> 1) as u8,
                    bx: (c >> 1) as u8,
                });
                count += 1;
            }
            c += 2;
        }
        r += 2;
    }
    count
}

// SAFETY: caller guarantees `dst` is aligned for `u16` and, when `width > 0 &&
// height > 0`, points to `height` writable (possibly uninitialized) rows of
// `width` `u16` at element stride `dstride`, and `src` points to `height`
// readable initialized rows of `width` `u8` at stride `sstride` not aliasing
// `dst`.
pub unsafe extern "C-unwind" fn cdef_copy_rect8_8bit_to_16bit_c(
    dst: *mut u16,
    dstride: i32,
    src: *const u8,
    sstride: i32,
    width: i32,
    height: i32,
) {
    if width <= 0 || height <= 0 {
        return;
    }
    let w = width as usize;
    let dstride = dstride as isize;
    let sstride = sstride as isize;
    for i in 0..height as usize {
        let src_row = core::slice::from_raw_parts(src.offset(i as isize * sstride), w);
        let dst_row = core::slice::from_raw_parts_mut(
            dst.offset(i as isize * dstride).cast::<MaybeUninit<u16>>(),
            w,
        );
        copy_u8_to_u16_row(src_row, dst_row);
    }
}

// SAFETY: caller guarantees `dst` and `src` are aligned for `u16` and, when
// `width > 0 && height > 0`, `dst` points to `height` writable (possibly
// uninitialized) rows of `width` `u16` at `dstride`, and `src` points to
// `height` readable initialized rows of `width` `u16` at `sstride` not aliasing
// `dst`.
pub unsafe extern "C-unwind" fn cdef_copy_rect8_16bit_to_16bit_c(
    dst: *mut u16,
    dstride: i32,
    src: *const u16,
    sstride: i32,
    width: i32,
    height: i32,
) {
    if width <= 0 || height <= 0 {
        return;
    }
    let w = width as usize;
    let dstride = dstride as isize;
    let sstride = sstride as isize;
    for i in 0..height as usize {
        let src_row = core::slice::from_raw_parts(src.offset(i as isize * sstride), w);
        let dst_row = core::slice::from_raw_parts_mut(
            dst.offset(i as isize * dstride).cast::<MaybeUninit<u16>>(),
            w,
        );
        copy_u16_to_u16_row(src_row, dst_row);
    }
}

// SAFETY: caller guarantees `dst` covers `vsize x hsize` writable `u16` at
// `dstride`, `src` shifted by `(src_voffset, src_hoffset)` covers `vsize x
// hsize` readable `u8` at `sstride`, and `cdef_copy_rect8_8bit_to_16bit` RTCD
// pointer is initialized.
pub unsafe extern "C-unwind" fn av1_cdef_copy_sb8_16_lowbd(
    dst: *mut u16,
    dstride: i32,
    src: *const u8,
    src_voffset: i32,
    src_hoffset: i32,
    sstride: i32,
    vsize: i32,
    hsize: i32,
) {
    let base = src.offset(src_voffset as isize * sstride as isize + src_hoffset as isize);
    cdef_copy_rect8_8bit_to_16bit.expect("non-null function pointer")(
        dst, dstride, base, sstride, hsize, vsize,
    );
}

// SAFETY: caller guarantees `dst` covers `vsize x hsize` writable `u16` at
// `dstride`, `src` is a `CONVERT_TO_BYTEPTR`-encoded `u16` buffer whose region
// at `(src_voffset, src_hoffset)` covers `vsize x hsize` readable `u16` at
// `sstride`, and `cdef_copy_rect8_16bit_to_16bit` RTCD pointer is initialized.
pub unsafe extern "C-unwind" fn av1_cdef_copy_sb8_16_highbd(
    dst: *mut u16,
    dstride: i32,
    src: *const u8,
    src_voffset: i32,
    src_hoffset: i32,
    sstride: i32,
    vsize: i32,
    hsize: i32,
) {
    let base = CONVERT_TO_SHORTPTR(src)
        .offset(src_voffset as isize * sstride as isize + src_hoffset as isize);
    cdef_copy_rect8_16bit_to_16bit.expect("non-null function pointer")(
        dst, dstride, base, sstride, hsize, vsize,
    );
}

// SAFETY: caller guarantees `cm` and `(*cm).seq_params` are valid for reading,
// and `dst`/`src` satisfy the lowbd or highbd contract matching
// `(*(*cm).seq_params).use_highbitdepth`.
pub unsafe extern "C-unwind" fn av1_cdef_copy_sb8_16(
    cm: *const AV1_COMMON,
    dst: *mut u16,
    dstride: i32,
    src: *const u8,
    src_voffset: i32,
    src_hoffset: i32,
    sstride: i32,
    vsize: i32,
    hsize: i32,
) {
    let seq_params = (*cm).seq_params;
    if (*seq_params).use_highbitdepth != 0 {
        av1_cdef_copy_sb8_16_highbd(
            dst,
            dstride,
            src,
            src_voffset,
            src_hoffset,
            sstride,
            vsize,
            hsize,
        );
    } else {
        av1_cdef_copy_sb8_16_lowbd(
            dst,
            dstride,
            src,
            src_voffset,
            src_hoffset,
            sstride,
            vsize,
            hsize,
        );
    }
}

// SAFETY: caller guarantees `dst` and `src` are aligned for `u16` and, when
// `v > 0 && h > 0`, `dst` covers `v` writable rows of `h` `u16` at `dstride`
// and `src` covers `v` readable initialized rows of `h` `u16` at `sstride` not
// aliasing `dst`.
#[inline]
unsafe fn copy_rect(dst: *mut u16, dstride: i32, src: *const u16, sstride: i32, v: i32, h: i32) {
    if h <= 0 || v <= 0 {
        return;
    }
    let w = h as usize;
    let dstride = dstride as isize;
    let sstride = sstride as isize;
    for i in 0..v as usize {
        let src_row = core::slice::from_raw_parts(src.offset(i as isize * sstride), w);
        let dst_row = core::slice::from_raw_parts_mut(
            dst.offset(i as isize * dstride).cast::<MaybeUninit<u16>>(),
            w,
        );
        copy_u16_to_u16_row(src_row, dst_row);
    }
}

// SAFETY: caller guarantees `cm` points to an initialized `AV1_COMMON` (read
// concurrently across CDEF worker threads without mutation of `mi_params` or
// `seq_params`), `fb_info` is thread-local and points to valid `src`, `dst`,
// `top_linebuf`, and `bot_linebuf` buffers, and `colbuf[plane]` points to a
// thread-local column buffer of `(rend + CDEF_VBORDER) * CDEF_HBORDER` `u16`
// entries.
unsafe fn cdef_prepare_fb(
    cm: *const AV1_COMMON,
    fb_info: &mut CdefBlockInfo,
    colbuf: *mut *mut u16,
    cdef_left: i32,
    fbc: i32,
    fbr: i32,
    plane: i32,
) {
    let mi_rows = (*(&raw const (*cm).mi_params)).mi_rows;
    let mi_cols = (*(&raw const (*cm).mi_params)).mi_cols;
    let subsampling_x = (*(*cm).seq_params).subsampling_x;
    let layout = compute_cdef_prep_layout(
        mi_rows,
        mi_cols,
        subsampling_x,
        fb_info.mi_wide_l2,
        fb_info.mi_high_l2,
        cdef_left,
        fbc,
        fbr,
        plane,
    );
    let src = fb_info.src;
    let top_linebuf = fb_info.top_linebuf[plane as usize];
    let bot_linebuf = fb_info.bot_linebuf[plane as usize];
    let bot_offset = layout.bot_offset as isize;
    let hsize = layout.hsize;
    let vsize = layout.vsize;
    let stride = layout.stride;

    av1_cdef_copy_sb8_16(
        cm,
        src.offset((CDEF_VBORDER * CDEF_BSTRIDE + CDEF_HBORDER + layout.cstart) as isize),
        CDEF_BSTRIDE,
        fb_info.dst,
        fb_info.roffset,
        fb_info.coffset + layout.cstart,
        fb_info.dst_stride,
        vsize,
        layout.cend - layout.cstart,
    );

    if fbr < layout.nvfb - 1 {
        copy_rect(
            src.offset(bot_offset + CDEF_HBORDER as isize),
            CDEF_BSTRIDE,
            bot_linebuf.offset(fb_info.coffset as isize),
            stride,
            CDEF_VBORDER,
            hsize,
        );
    } else {
        fill_rect(
            src.offset(bot_offset + CDEF_HBORDER as isize),
            CDEF_BSTRIDE,
            CDEF_VBORDER,
            hsize,
            CDEF_VERY_LARGE as u16,
        );
    }

    if fbr < layout.nvfb - 1 && fbc > 0 {
        copy_rect(
            src.offset(bot_offset),
            CDEF_BSTRIDE,
            bot_linebuf.offset((fb_info.coffset - CDEF_HBORDER) as isize),
            stride,
            CDEF_VBORDER,
            CDEF_HBORDER,
        );
    } else {
        fill_rect(
            src.offset(bot_offset),
            CDEF_BSTRIDE,
            CDEF_VBORDER,
            CDEF_HBORDER,
            CDEF_VERY_LARGE as u16,
        );
    }

    if fbr < layout.nvfb - 1 && fbc < layout.nhfb - 1 {
        copy_rect(
            src.offset(bot_offset + hsize as isize + CDEF_HBORDER as isize),
            CDEF_BSTRIDE,
            bot_linebuf.offset((fb_info.coffset + hsize) as isize),
            stride,
            CDEF_VBORDER,
            CDEF_HBORDER,
        );
    } else {
        fill_rect(
            src.offset(bot_offset + hsize as isize + CDEF_HBORDER as isize),
            CDEF_BSTRIDE,
            CDEF_VBORDER,
            CDEF_HBORDER,
            CDEF_VERY_LARGE as u16,
        );
    }

    if fbr > 0 {
        copy_rect(
            src.offset(CDEF_HBORDER as isize),
            CDEF_BSTRIDE,
            top_linebuf.offset(fb_info.coffset as isize),
            stride,
            CDEF_VBORDER,
            hsize,
        );
    } else {
        fill_rect(
            src.offset(CDEF_HBORDER as isize),
            CDEF_BSTRIDE,
            CDEF_VBORDER,
            hsize,
            CDEF_VERY_LARGE as u16,
        );
    }

    if fbr > 0 && fbc > 0 {
        copy_rect(
            src,
            CDEF_BSTRIDE,
            top_linebuf.offset((fb_info.coffset - CDEF_HBORDER) as isize),
            stride,
            CDEF_VBORDER,
            CDEF_HBORDER,
        );
    } else {
        fill_rect(
            src,
            CDEF_BSTRIDE,
            CDEF_VBORDER,
            CDEF_HBORDER,
            CDEF_VERY_LARGE as u16,
        );
    }

    if fbr > 0 && fbc < layout.nhfb - 1 {
        copy_rect(
            src.offset((hsize + CDEF_HBORDER) as isize),
            CDEF_BSTRIDE,
            top_linebuf.offset((fb_info.coffset + hsize) as isize),
            stride,
            CDEF_VBORDER,
            CDEF_HBORDER,
        );
    } else {
        fill_rect(
            src.offset((hsize + CDEF_HBORDER) as isize),
            CDEF_BSTRIDE,
            CDEF_VBORDER,
            CDEF_HBORDER,
            CDEF_VERY_LARGE as u16,
        );
    }

    let colbuf_plane = *colbuf.offset(plane as isize);
    if cdef_left != 0 {
        copy_rect(
            src,
            CDEF_BSTRIDE,
            colbuf_plane,
            CDEF_HBORDER,
            layout.rend + CDEF_VBORDER,
            CDEF_HBORDER,
        );
    }
    copy_rect(
        colbuf_plane,
        CDEF_HBORDER,
        src.offset(hsize as isize),
        CDEF_BSTRIDE,
        layout.rend + CDEF_VBORDER,
        CDEF_HBORDER,
    );

    if fb_info.frame_boundary[LEFT as usize] != 0 {
        fill_rect(
            src,
            CDEF_BSTRIDE,
            vsize + 2 * CDEF_VBORDER,
            CDEF_HBORDER,
            CDEF_VERY_LARGE as u16,
        );
    }
    if fb_info.frame_boundary[RIGHT as usize] != 0 {
        fill_rect(
            src.offset((hsize + CDEF_HBORDER) as isize),
            CDEF_BSTRIDE,
            vsize + 2 * CDEF_VBORDER,
            CDEF_HBORDER,
            CDEF_VERY_LARGE as u16,
        );
    }
}

// SAFETY: caller guarantees `cm` and `xd` are valid for concurrent read-only
// access to their immutable frame/plane geometry and mode-info grid, `fb_info`
// is thread-local, `colbuf` has `num_planes` thread-local column buffers, and
// destination rows for `(fbr, fbc)` are disjoint from other workers.
unsafe fn cdef_fb_col(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    fb_info: &mut CdefBlockInfo,
    colbuf: *mut *mut u16,
    cdef_left: &mut [i32; 3],
    fbc: i32,
    fbr: i32,
) {
    let mi_params = &raw const (*cm).mi_params;
    let mi_stride = (*mi_params).mi_stride as isize;
    let mbmi_ptr = *(*mi_params)
        .mi_grid_base
        .offset((MI_SIZE_64X64 * fbr) as isize * mi_stride + (MI_SIZE_64X64 * fbc) as isize);
    let num_planes = av1_num_planes(cm);
    if mbmi_ptr.is_null() {
        cdef_left[..num_planes as usize].fill(0);
        return;
    }
    let mbmi_cdef_strength = i32::from((*mbmi_ptr).cdef_strength());
    if mbmi_cdef_strength == -1 {
        cdef_left[..num_planes as usize].fill(0);
        return;
    }

    let (level, sec_strength, is_zero_level) = decode_cdef_strengths(
        &*(&raw const (*cm).cdef_info),
        mbmi_cdef_strength as usize,
        num_planes,
    );

    if is_zero_level[PLANE_TYPE_Y as usize] && is_zero_level[PLANE_TYPE_UV as usize] {
        cdef_left[..num_planes as usize].fill(0);
        return;
    }

    fb_info.cdef_count = av1_cdef_compute_sb_list(
        mi_params,
        fbr * MI_SIZE_64X64,
        fbc * MI_SIZE_64X64,
        fb_info.dlist.as_mut_ptr(),
        BLOCK_64X64,
    );
    if fb_info.cdef_count == 0 {
        cdef_left[..num_planes as usize].fill(0);
        return;
    }

    let use_highbitdepth = (*(*cm).seq_params).use_highbitdepth;
    for plane in 0..num_planes {
        let ptype = get_plane_type(plane) as usize;
        if plane != 0 && is_zero_level[ptype] {
            cdef_left[plane as usize] = 0;
        } else {
            let pd_ptr = &raw const (*xd).plane[plane as usize];
            fb_info.level = level[ptype];
            fb_info.sec_strength = sec_strength[ptype];
            fb_info.dst = (*pd_ptr).dst.buf;
            fb_info.dst_stride = (*pd_ptr).dst.stride;
            fb_info.xdec = (*pd_ptr).subsampling_x;
            fb_info.ydec = (*pd_ptr).subsampling_y;
            fb_info.mi_wide_l2 = MI_SIZE_LOG2 - (*pd_ptr).subsampling_x;
            fb_info.mi_high_l2 = MI_SIZE_LOG2 - (*pd_ptr).subsampling_y;
            fb_info.roffset = (MI_SIZE_64X64 * fbr) << fb_info.mi_high_l2;
            fb_info.coffset = (MI_SIZE_64X64 * fbc) << fb_info.mi_wide_l2;

            cdef_prepare_fb(
                cm,
                fb_info,
                colbuf,
                cdef_left[plane as usize],
                fbc,
                fbr,
                plane,
            );

            let offset =
                fb_info.dst_stride as isize * fb_info.roffset as isize + fb_info.coffset as isize;
            let in_ptr = fb_info
                .src
                .offset((CDEF_VBORDER * CDEF_BSTRIDE + CDEF_HBORDER) as isize);
            if use_highbitdepth != 0 {
                av1_cdef_filter_fb(
                    core::ptr::null_mut(),
                    CONVERT_TO_SHORTPTR(fb_info.dst).offset(offset),
                    fb_info.dst_stride,
                    in_ptr,
                    fb_info.xdec,
                    fb_info.ydec,
                    fb_info.dir.as_mut_ptr(),
                    core::ptr::null_mut(),
                    fb_info.var.as_mut_ptr(),
                    plane,
                    fb_info.dlist.as_mut_ptr(),
                    fb_info.cdef_count,
                    fb_info.level,
                    fb_info.sec_strength,
                    fb_info.damping,
                    fb_info.coeff_shift,
                );
            } else {
                av1_cdef_filter_fb(
                    fb_info.dst.offset(offset),
                    core::ptr::null_mut(),
                    fb_info.dst_stride,
                    in_ptr,
                    fb_info.xdec,
                    fb_info.ydec,
                    fb_info.dir.as_mut_ptr(),
                    core::ptr::null_mut(),
                    fb_info.var.as_mut_ptr(),
                    plane,
                    fb_info.dlist.as_mut_ptr(),
                    fb_info.cdef_count,
                    fb_info.level,
                    fb_info.sec_strength,
                    fb_info.damping,
                    fb_info.coeff_shift,
                );
            }
            cdef_left[plane as usize] = 1;
        }
    }
}

// SAFETY: caller guarantees `cm`, `xd`, and `fb_info` are valid (`fb_info`
// uniquely owned for this row), `linebuf` holds `num_planes` ping-pong row
// buffers of `(3 * CDEF_VBORDER) * plane_stride` `u16` elements, and `src`
// points to the row's CDEF input scratch buffer.
pub unsafe extern "C-unwind" fn av1_cdef_init_fb_row(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    fb_info: *mut CdefBlockInfo,
    linebuf: *mut *mut u16,
    src: *mut u16,
    _cdef_sync: *mut AV1CdefSyncData,
    fbr: i32,
) {
    let num_planes = av1_num_planes(cm);
    let mi_rows = (*(&raw const (*cm).mi_params)).mi_rows;
    let mi_cols = (*(&raw const (*cm).mi_params)).mi_cols;
    let luma_stride = ((mi_cols << 2) + ((1 << 4) - 1)) & !((1 << 4) - 1);
    let ping_pong = (fbr & 1) != 0;
    let fb = &mut *fb_info;
    let nvfb = init_fb_row_metadata(
        fb,
        mi_rows,
        (*(&raw const (*cm).cdef_info)).cdef_damping,
        (*(*cm).seq_params).bit_depth as u32,
        src,
        fbr,
    );

    for plane in 0..num_planes {
        let pd_ptr = &raw const (*xd).plane[plane as usize];
        let subsampling_x = (*pd_ptr).subsampling_x;
        let subsampling_y = (*pd_ptr).subsampling_y;
        let dst_buf = (*pd_ptr).dst.buf;
        let dst_stride = (*pd_ptr).dst.stride;
        let mi_high_l2 = MI_SIZE_LOG2 - subsampling_y;
        let offset = (MI_SIZE_64X64 * (fbr + 1)) << mi_high_l2;
        let stride = luma_stride >> subsampling_x;
        let plane_linebuf = *linebuf.offset(plane as isize);
        let top_linebuf =
            plane_linebuf.offset(isize::from(ping_pong) * CDEF_VBORDER as isize * stride as isize);
        fb.bot_linebuf[plane as usize] =
            plane_linebuf.offset(((CDEF_VBORDER << 1) as isize) * stride as isize);
        if fbr != nvfb - 1 {
            av1_cdef_copy_sb8_16(
                cm,
                top_linebuf,
                stride,
                dst_buf,
                offset - CDEF_VBORDER,
                0,
                dst_stride,
                CDEF_VBORDER,
                stride,
            );
        }
        fb.top_linebuf[plane as usize] =
            plane_linebuf.offset(isize::from(!ping_pong) * CDEF_VBORDER as isize * stride as isize);
        if fbr != nvfb - 1 {
            av1_cdef_copy_sb8_16(
                cm,
                fb.bot_linebuf[plane as usize],
                stride,
                dst_buf,
                offset,
                0,
                dst_stride,
                CDEF_VBORDER,
                stride,
            );
        }
    }
}

// SAFETY: caller guarantees `cm` and `xd` are valid for concurrent read-only
// access to frame/plane metadata, `linebuf`, `colbuf`, and `src` are valid
// per-row/per-worker CDEF buffers, `cdef_init_fb_row_fn` is non-null, and
// `cdef_sync` (when non-null with `allocated_num_workers > 1`) has an
// initialized `mutex_`.
pub unsafe extern "C-unwind" fn av1_cdef_fb_row(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    linebuf: *mut *mut u16,
    colbuf: *mut *mut u16,
    src: *mut u16,
    fbr: i32,
    cdef_init_fb_row_fn: cdef_init_fb_row_t,
    cdef_sync: *mut AV1CdefSyncData,
    _error_info: *mut aom_internal_error_info,
) {
    let mut fb_info = CdefBlockInfo {
        src: core::ptr::null_mut(),
        top_linebuf: [core::ptr::null_mut(); 3],
        bot_linebuf: [core::ptr::null_mut(); 3],
        dst: core::ptr::null_mut(),
        dlist: [cdef_list { by: 0, bx: 0 }; 256],
        xdec: 0,
        ydec: 0,
        mi_wide_l2: 0,
        mi_high_l2: 0,
        frame_boundary: [0; 4],
        damping: 0,
        coeff_shift: 0,
        level: 0,
        sec_strength: 0,
        cdef_count: 0,
        dir: [[0; 16]; 16],
        var: [[0; 16]; 16],
        dst_stride: 0,
        coffset: 0,
        roffset: 0,
    };
    let mut cdef_left = [1i32; 3];
    let mi_cols = (*(&raw const (*cm).mi_params)).mi_cols;
    let nhfb = (mi_cols + MI_SIZE_64X64 - 1) / MI_SIZE_64X64;

    cdef_init_fb_row_fn.expect("non-null function pointer")(
        cm,
        xd,
        &raw mut fb_info,
        linebuf,
        src,
        cdef_sync,
        fbr,
    );
    if !cdef_sync.is_null() && (*(&raw const (*cm).cdef_info)).allocated_num_workers > 1 {
        let mutex = (*cdef_sync).mutex_;
        crate::platform::sync_op(crate::platform::SyncOp::MutexLock(mutex));
        let cdef_mt_exit = (*cdef_sync).cdef_mt_exit;
        crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(mutex));
        if cdef_mt_exit {
            return;
        }
    }

    for fbc in 0..nhfb {
        set_fb_col_boundaries(&mut fb_info, mi_cols, nhfb, fbc);
        cdef_fb_col(cm, xd, &mut fb_info, colbuf, &mut cdef_left, fbc, fbr);
    }
}

// SAFETY: caller guarantees `frame`, `cm`, and `xd` are valid, `cm.cdef_info`'s
// `linebuf`, `colbuf`, and `srcbuf` are allocated for the frame dimensions, and
// `cdef_init_fb_row_fn` is non-null.
pub unsafe extern "C-unwind" fn av1_cdef_frame(
    frame: *mut YV12_BUFFER_CONFIG,
    cm: *mut AV1_COMMON,
    xd: *mut MACROBLOCKD,
    cdef_init_fb_row_fn: cdef_init_fb_row_t,
) {
    let num_planes = av1_num_planes(cm);
    let nvfb = ((*(&raw const (*cm).mi_params)).mi_rows + MI_SIZE_64X64 - 1) / MI_SIZE_64X64;
    av1_setup_dst_planes(
        (&raw mut (*xd).plane).cast::<macroblockd_plane>(),
        (*(*cm).seq_params).sb_size,
        frame,
        0,
        0,
        0,
        num_planes,
    );
    let linebuf = (&raw mut (*cm).cdef_info.linebuf).cast::<*mut u16>();
    let colbuf = (&raw mut (*cm).cdef_info.colbuf).cast::<*mut u16>();
    let srcbuf = (*(&raw const (*cm).cdef_info)).srcbuf;
    let error_info = (*xd).error_info as *mut aom_internal_error_info;
    for fbr in 0..nvfb {
        av1_cdef_fb_row(
            cm,
            xd,
            linebuf,
            colbuf,
            srcbuf,
            fbr,
            cdef_init_fb_row_fn,
            core::ptr::null_mut(),
            error_info,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(not(miri))]
    use crate::av1::common::av1_rtcd::av1_rtcd;

    #[test]
    fn cdef_copy_rect_and_row_helpers_handle_uninit_and_negative_stride() {
        const SSTRIDE: usize = 12;
        const DSTRIDE: usize = 16;
        let mut src8 = [0u8; 4 * SSTRIDE];
        let mut src16 = [0u16; 4 * SSTRIDE];
        for r in 0..4 {
            for c in 0..8 {
                src8[r * SSTRIDE + c] = (r * 23 + c * 7 + 5) as u8;
                src16[r * SSTRIDE + c] = (r * 300 + c * 41 + 17) as u16;
            }
        }
        let mut row8 = [MaybeUninit::<u16>::uninit(); 8];
        let mut row16 = [MaybeUninit::<u16>::uninit(); 8];
        copy_u8_to_u16_row(&src8[..8], &mut row8);
        copy_u16_to_u16_row(&src16[..8], &mut row16);
        for c in 0..8 {
            // SAFETY: initialized by `copy_u8_to_u16_row` and `copy_u16_to_u16_row`.
            unsafe {
                assert_eq!(row8[c].assume_init(), u16::from(src8[c]));
                assert_eq!(row16[c].assume_init(), src16[c]);
            }
        }

        let mut rect_pos = [MaybeUninit::<u16>::uninit(); 4 * DSTRIDE];
        let mut rect_neg = [MaybeUninit::<u16>::uninit(); 4 * DSTRIDE];
        // SAFETY: source and destination buffers each hold 4 rows of 6 elements at their
        // respective strides; negative-stride calls start at row 3.
        unsafe {
            copy_rect(
                rect_pos.as_mut_ptr().cast(),
                DSTRIDE as i32,
                src16.as_ptr(),
                SSTRIDE as i32,
                4,
                6,
            );
            copy_rect(
                rect_neg.as_mut_ptr().add(3 * DSTRIDE).cast(),
                -(DSTRIDE as i32),
                src16.as_ptr().add(3 * SSTRIDE),
                -(SSTRIDE as i32),
                4,
                6,
            );
            // Zero-dimension calls must be no-ops.
            copy_rect(core::ptr::null_mut(), 0, core::ptr::null(), 0, 0, 4);
            copy_rect(core::ptr::null_mut(), 0, core::ptr::null(), 0, 4, 0);
        }
        for r in 0..4 {
            for c in 0..6 {
                // SAFETY: initialized by `copy_rect`.
                let rp = unsafe { rect_pos[r * DSTRIDE + c].assume_init() };
                let rn = unsafe { rect_neg[r * DSTRIDE + c].assume_init() };
                assert_eq!(rp, src16[r * SSTRIDE + c]);
                assert_eq!(rn, rp);
            }
        }
    }

    #[cfg(not(miri))]
    #[test]
    fn cdef_copy_rect8_8bit_and_16bit_handle_uninit_and_negative_stride() {
        // SAFETY: idempotent RTCD table initialization.
        unsafe {
            av1_rtcd();
        }
        const SSTRIDE: usize = 12;
        const DSTRIDE: usize = 16;
        let mut src8 = [0u8; 4 * SSTRIDE];
        let mut src16 = [0u16; 4 * SSTRIDE];
        for r in 0..4 {
            for c in 0..8 {
                src8[r * SSTRIDE + c] = (r * 23 + c * 7 + 5) as u8;
                src16[r * SSTRIDE + c] = (r * 300 + c * 41 + 17) as u16;
            }
        }
        let mut dst_pos8 = [MaybeUninit::<u16>::uninit(); 4 * DSTRIDE];
        let mut dst_neg8 = [MaybeUninit::<u16>::uninit(); 4 * DSTRIDE];
        let mut dst_pos16 = [MaybeUninit::<u16>::uninit(); 4 * DSTRIDE];
        let mut dst_neg16 = [MaybeUninit::<u16>::uninit(); 4 * DSTRIDE];
        // SAFETY: source and destination buffers each hold 4 rows of 8 elements at their
        // respective strides; negative-stride calls start at row 3.
        unsafe {
            let copy8 = cdef_copy_rect8_8bit_to_16bit.expect("rtcd initialized");
            let copy16 = cdef_copy_rect8_16bit_to_16bit.expect("rtcd initialized");
            copy8(
                dst_pos8.as_mut_ptr().cast(),
                DSTRIDE as i32,
                src8.as_ptr(),
                SSTRIDE as i32,
                8,
                4,
            );
            copy8(
                dst_neg8.as_mut_ptr().add(3 * DSTRIDE).cast(),
                -(DSTRIDE as i32),
                src8.as_ptr().add(3 * SSTRIDE),
                -(SSTRIDE as i32),
                8,
                4,
            );
            copy16(
                dst_pos16.as_mut_ptr().cast(),
                DSTRIDE as i32,
                src16.as_ptr(),
                SSTRIDE as i32,
                8,
                4,
            );
            copy16(
                dst_neg16.as_mut_ptr().add(3 * DSTRIDE).cast(),
                -(DSTRIDE as i32),
                src16.as_ptr().add(3 * SSTRIDE),
                -(SSTRIDE as i32),
                8,
                4,
            );
        }
        for r in 0..4 {
            for c in 0..8 {
                // SAFETY: initialized by the copy calls above.
                let p8 = unsafe { dst_pos8[r * DSTRIDE + c].assume_init() };
                let n8 = unsafe { dst_neg8[r * DSTRIDE + c].assume_init() };
                assert_eq!(p8, u16::from(src8[r * SSTRIDE + c]));
                assert_eq!(n8, p8);

                let p16 = unsafe { dst_pos16[r * DSTRIDE + c].assume_init() };
                let n16 = unsafe { dst_neg16[r * DSTRIDE + c].assume_init() };
                assert_eq!(p16, src16[r * SSTRIDE + c]);
                assert_eq!(n16, p16);
            }
        }
    }

    #[test]
    fn cdef_strengths_and_sb_list_skip_filtering() {
        assert_eq!(
            cdef_sb_list_bounds(20, 24, 0, 0, BLOCK_64X64 as BLOCK_SIZE),
            (16, 16)
        );
        assert_eq!(
            cdef_sb_list_bounds(20, 24, 0, 0, BLOCK_128X128 as BLOCK_SIZE),
            (20, 24)
        );

        // SAFETY: zero-initialized POD `CdefInfo`.
        let mut info: CdefInfo = unsafe { core::mem::zeroed() };
        info.cdef_strengths[0] = 5 * CDEF_SEC_STRENGTHS + 3; // sec_strength 3 maps to 4
        info.cdef_uv_strengths[0] = 0;
        let (lvl, sec, is_zero) = decode_cdef_strengths(&info, 0, 3);
        assert_eq!(lvl[PLANE_TYPE_Y as usize], 5);
        assert_eq!(sec[PLANE_TYPE_Y as usize], 4);
        assert!(!is_zero[PLANE_TYPE_Y as usize]);
        assert_eq!(lvl[PLANE_TYPE_UV as usize], 0);
        assert_eq!(sec[PLANE_TYPE_UV as usize], 0);
        assert!(is_zero[PLANE_TYPE_UV as usize]);

        // Build a 4x4 MI (16x16 luma = 2x2 8x8 blocks) grid where only (r=0,c=2) is non-skip.
        // SAFETY: zero-initialized POD structs.
        let mut skip_mi: MB_MODE_INFO = unsafe { core::mem::zeroed() };
        skip_mi.skip_txfm = 1;
        let mut active_mi: MB_MODE_INFO = unsafe { core::mem::zeroed() };
        active_mi.skip_txfm = 0;
        let mut grid = [&raw mut skip_mi; 16];
        grid[2] = &raw mut active_mi;
        let mut mi_params: CommonModeInfoParams = unsafe { core::mem::zeroed() };
        mi_params.mi_rows = 4;
        mi_params.mi_cols = 4;
        mi_params.mi_stride = 4;
        mi_params.mi_grid_base = grid.as_mut_ptr();
        let mut dlist = [MaybeUninit::<cdef_list>::uninit(); 4];
        // SAFETY: `mi_params` references a valid 4x4 `MB_MODE_INFO` pointer grid and `dlist` has
        // space for 4 entries.
        let count = unsafe {
            av1_cdef_compute_sb_list(
                &raw const mi_params,
                0,
                0,
                dlist.as_mut_ptr().cast(),
                BLOCK_64X64 as BLOCK_SIZE,
            )
        };
        assert_eq!(count, 1);
        // SAFETY: `count == 1` guarantees `dlist[0]` was initialized.
        let entry = unsafe { dlist[0].assume_init() };
        assert_eq!((entry.by, entry.bx), (0, 1));
    }
}
