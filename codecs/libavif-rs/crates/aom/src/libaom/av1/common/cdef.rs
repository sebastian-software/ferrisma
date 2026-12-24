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
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::av1::common::av1_rtcd::{cdef_copy_rect8_16bit_to_16bit, cdef_copy_rect8_8bit_to_16bit};
use crate::av1::common::cdef_block::av1_cdef_filter_fb;
use crate::av1::common::reconinter::av1_setup_dst_planes;
use crate::types::*;
use libc::memset;

static mi_size_wide: [u8; 22] = [
    1, 1, 2, 2, 2, 4, 4, 4, 8, 8, 8, 16, 16, 16, 32, 32, 1, 4, 2, 8, 4, 16,
];
static mi_size_high: [u8; 22] = [
    1, 2, 1, 2, 4, 2, 4, 8, 4, 8, 16, 8, 16, 32, 16, 32, 4, 1, 8, 2, 16, 4,
];
#[inline]
extern "C-unwind" fn get_plane_type(plane: i32) -> PLANE_TYPE {
    return (if plane == 0 {
        PLANE_TYPE_Y as i32
    } else {
        PLANE_TYPE_UV as i32
    }) as PLANE_TYPE;
}
#[inline]
unsafe extern "C-unwind" fn av1_num_planes(cm: *const AV1_COMMON) -> i32 {
    return if (*(*cm).seq_params).monochrome as i32 != 0 {
        1
    } else {
        MAX_MB_PLANE
    };
}
#[inline]
unsafe extern "C-unwind" fn fill_rect(dst: *mut u16, dstride: i32, v: i32, h: i32, x: u16) {
    let mut i: i32 = 0;
    while i < v {
        let mut j: i32 = 0;
        while j < h {
            *dst.offset((i * dstride + j) as isize) = x;
            j += 1;
        }
        i += 1;
    }
}
unsafe extern "C-unwind" fn is_8x8_block_skip(
    grid: *mut *mut MB_MODE_INFO,
    mi_row: i32,
    mi_col: i32,
    mi_stride: i32,
) -> i32 {
    let mut mbmi: *mut *mut MB_MODE_INFO = grid
        .offset((mi_row * mi_stride) as isize)
        .offset(mi_col as isize);
    let mut r: i32 = 0;
    while r < mi_size_high[BLOCK_8X8 as i32 as usize] as i32 {
        let mut c: i32 = 0;
        while c < mi_size_wide[BLOCK_8X8 as i32 as usize] as i32 {
            if (**mbmi.offset(c as isize)).skip_txfm == 0 {
                return 0;
            }
            c += 1;
        }
        r += 1;
        mbmi = mbmi.offset(mi_stride as isize);
    }
    return 1;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_cdef_compute_sb_list"
)]
pub unsafe extern "C-unwind" fn av1_cdef_compute_sb_list(
    mi_params: *const CommonModeInfoParams,
    mi_row: i32,
    mi_col: i32,
    dlist: *mut cdef_list,
    bs: BLOCK_SIZE,
) -> i32 {
    let grid: *mut *mut MB_MODE_INFO = (*mi_params).mi_grid_base;
    let mut maxc: i32 = (*mi_params).mi_cols - mi_col;
    let mut maxr: i32 = (*mi_params).mi_rows - mi_row;
    if bs as i32 == BLOCK_128X128 as i32 || bs as i32 == BLOCK_128X64 as i32 {
        maxc = if maxc < 128 >> 2 { maxc } else { 128 >> 2 };
    } else {
        maxc = if maxc < 64 >> 2 { maxc } else { 64 >> 2 };
    }
    if bs as i32 == BLOCK_128X128 as i32 || bs as i32 == BLOCK_64X128 as i32 {
        maxr = if maxr < 128 >> 2 { maxr } else { 128 >> 2 };
    } else {
        maxr = if maxr < 64 >> 2 { maxr } else { 64 >> 2 };
    }
    let r_step: i32 = 2;
    let c_step: i32 = 2;
    let r_shift: i32 = 1;
    let c_shift: i32 = 1;
    let mut count: i32 = 0;
    let mut r: i32 = 0;
    while r < maxr {
        let mut c: i32 = 0;
        while c < maxc {
            if is_8x8_block_skip(grid, mi_row + r, mi_col + c, (*mi_params).mi_stride) == 0 {
                (*dlist.offset(count as isize)).by = (r >> r_shift) as u8;
                (*dlist.offset(count as isize)).bx = (c >> c_shift) as u8;
                count += 1;
            }
            c += c_step;
        }
        r += r_step;
    }
    return count;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cdef_copy_rect8_8bit_to_16bit_c"
)]
pub unsafe extern "C-unwind" fn cdef_copy_rect8_8bit_to_16bit_c(
    dst: *mut u16,
    dstride: i32,
    src: *const u8,
    sstride: i32,
    width: i32,
    height: i32,
) {
    let mut i: i32 = 0;
    while i < height {
        let mut j: i32 = 0;
        while j < width {
            *dst.offset((i * dstride + j) as isize) =
                *src.offset((i * sstride + j) as isize) as u16;
            j += 1;
        }
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_cdef_copy_rect8_16bit_to_16bit_c"
)]
pub unsafe extern "C-unwind" fn cdef_copy_rect8_16bit_to_16bit_c(
    dst: *mut u16,
    dstride: i32,
    src: *const u16,
    sstride: i32,
    width: i32,
    height: i32,
) {
    let mut i: i32 = 0;
    while i < height {
        let mut j: i32 = 0;
        while j < width {
            *dst.offset((i * dstride + j) as isize) = *src.offset((i * sstride + j) as isize);
            j += 1;
        }
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_cdef_copy_sb8_16_lowbd"
)]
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
    let base: *const u8 = &*src
        .offset((src_voffset as isize * sstride as isize + src_hoffset as isize) as isize)
        as *const u8;
    cdef_copy_rect8_8bit_to_16bit.expect("non-null function pointer")(
        dst, dstride, base, sstride, hsize, vsize,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_cdef_copy_sb8_16_highbd"
)]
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
    let base: *const u16 = &raw mut *(((src as usize) << 1) as *mut u16)
        .offset((src_voffset as isize * sstride as isize + src_hoffset as isize) as isize)
        as *mut u16;
    cdef_copy_rect8_16bit_to_16bit.expect("non-null function pointer")(
        dst, dstride, base, sstride, hsize, vsize,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_cdef_copy_sb8_16")]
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
    if (*(*cm).seq_params).use_highbitdepth != 0 {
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
        return;
    }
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
#[inline]
unsafe extern "C-unwind" fn copy_rect(
    dst: *mut u16,
    dstride: i32,
    src: *const u16,
    sstride: i32,
    v: i32,
    h: i32,
) {
    let mut i: i32 = 0;
    while i < v {
        let mut j: i32 = 0;
        while j < h {
            *dst.offset((i * dstride + j) as isize) = *src.offset((i * sstride + j) as isize);
            j += 1;
        }
        i += 1;
    }
}
unsafe extern "C-unwind" fn cdef_prepare_fb(
    cm: *const AV1_COMMON,
    fb_info: *mut CdefBlockInfo,
    colbuf: *mut *mut u16,
    cdef_left: i32,
    fbc: i32,
    fbr: i32,
    plane: i32,
) {
    let mi_params: *const CommonModeInfoParams = &(*cm).mi_params;
    let src: *mut u16 = (*fb_info).src;
    let luma_stride: i32 = ((*mi_params).mi_cols << 2) + ((1 << 4) - 1) & !((1 << 4) - 1);
    let nvfb: i32 = ((*mi_params).mi_rows + MI_SIZE_64X64 - 1) / MI_SIZE_64X64;
    let nhfb: i32 = ((*mi_params).mi_cols + MI_SIZE_64X64 - 1) / MI_SIZE_64X64;
    let mut cstart: i32 = 0;
    if cdef_left == 0 {
        cstart = -CDEF_HBORDER;
    }
    let mut rend: i32 = 0;
    let mut cend: i32 = 0;
    let nhb: i32 = if (64 >> 2) < (*mi_params).mi_cols - (64 >> 2) * fbc {
        64 >> 2
    } else {
        (*mi_params).mi_cols - (64 >> 2) * fbc
    };
    let nvb: i32 = if (64 >> 2) < (*mi_params).mi_rows - (64 >> 2) * fbr {
        64 >> 2
    } else {
        (*mi_params).mi_rows - (64 >> 2) * fbr
    };
    let hsize: i32 = nhb << (*fb_info).mi_wide_l2;
    let vsize: i32 = nvb << (*fb_info).mi_high_l2;
    let top_linebuf: *const u16 = (*fb_info).top_linebuf[plane as usize];
    let bot_linebuf: *const u16 = (*fb_info).bot_linebuf[plane as usize];
    let bot_offset: i32 = (vsize + CDEF_VBORDER) * CDEF_BSTRIDE;
    let stride: i32 = luma_stride
        >> (if plane == AOM_PLANE_Y {
            0
        } else {
            (*(*cm).seq_params).subsampling_x
        });
    if fbc == nhfb - 1 {
        cend = hsize;
    } else {
        cend = hsize + CDEF_HBORDER;
    }
    if fbr == nvfb - 1 {
        rend = vsize;
    } else {
        rend = vsize + CDEF_VBORDER;
    }
    av1_cdef_copy_sb8_16(
        cm,
        &raw mut *src.offset((CDEF_VBORDER * CDEF_BSTRIDE + CDEF_HBORDER + cstart) as isize),
        CDEF_BSTRIDE,
        (*fb_info).dst,
        (*fb_info).roffset,
        (*fb_info).coffset + cstart,
        (*fb_info).dst_stride,
        vsize,
        cend - cstart,
    );
    if fbr < nvfb - 1 {
        copy_rect(
            &raw mut *src.offset((bot_offset + CDEF_HBORDER) as isize),
            CDEF_BSTRIDE,
            &*bot_linebuf.offset((*fb_info).coffset as isize),
            stride,
            CDEF_VBORDER,
            hsize,
        );
    } else {
        fill_rect(
            &raw mut *src.offset((bot_offset + CDEF_HBORDER) as isize),
            CDEF_BSTRIDE,
            CDEF_VBORDER,
            hsize,
            CDEF_VERY_LARGE as u16,
        );
    }
    if fbr < nvfb - 1 && fbc > 0 {
        copy_rect(
            &raw mut *src.offset(bot_offset as isize),
            CDEF_BSTRIDE,
            &*bot_linebuf.offset(((*fb_info).coffset - CDEF_HBORDER) as isize),
            stride,
            CDEF_VBORDER,
            CDEF_HBORDER,
        );
    } else {
        fill_rect(
            &raw mut *src.offset(bot_offset as isize),
            CDEF_BSTRIDE,
            CDEF_VBORDER,
            CDEF_HBORDER,
            CDEF_VERY_LARGE as u16,
        );
    }
    if fbr < nvfb - 1 && fbc < nhfb - 1 {
        copy_rect(
            &raw mut *src.offset((bot_offset + hsize + CDEF_HBORDER) as isize),
            CDEF_BSTRIDE,
            &*bot_linebuf.offset(((*fb_info).coffset + hsize) as isize),
            stride,
            CDEF_VBORDER,
            CDEF_HBORDER,
        );
    } else {
        fill_rect(
            &raw mut *src.offset((bot_offset + hsize + CDEF_HBORDER) as isize),
            CDEF_BSTRIDE,
            CDEF_VBORDER,
            CDEF_HBORDER,
            CDEF_VERY_LARGE as u16,
        );
    }
    if fbr > 0 {
        copy_rect(
            &raw mut *src.offset(CDEF_HBORDER as isize),
            CDEF_BSTRIDE,
            &*top_linebuf.offset((*fb_info).coffset as isize),
            stride,
            CDEF_VBORDER,
            hsize,
        );
    } else {
        fill_rect(
            &raw mut *src.offset(CDEF_HBORDER as isize),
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
            &*top_linebuf.offset(((*fb_info).coffset - CDEF_HBORDER) as isize),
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
    if fbr > 0 && fbc < nhfb - 1 {
        copy_rect(
            &raw mut *src.offset((hsize + CDEF_HBORDER) as isize),
            CDEF_BSTRIDE,
            &*top_linebuf.offset(((*fb_info).coffset + hsize) as isize),
            stride,
            CDEF_VBORDER,
            CDEF_HBORDER,
        );
    } else {
        fill_rect(
            &raw mut *src.offset((hsize + CDEF_HBORDER) as isize),
            CDEF_BSTRIDE,
            CDEF_VBORDER,
            CDEF_HBORDER,
            CDEF_VERY_LARGE as u16,
        );
    }
    if cdef_left != 0 {
        copy_rect(
            src,
            CDEF_BSTRIDE,
            *colbuf.offset(plane as isize),
            CDEF_HBORDER,
            rend + CDEF_VBORDER,
            CDEF_HBORDER,
        );
    }
    copy_rect(
        *colbuf.offset(plane as isize),
        CDEF_HBORDER,
        src.offset(hsize as isize),
        CDEF_BSTRIDE,
        rend + CDEF_VBORDER,
        CDEF_HBORDER,
    );
    if (*fb_info).frame_boundary[LEFT as i32 as usize] != 0 {
        fill_rect(
            src,
            CDEF_BSTRIDE,
            vsize + 2 * CDEF_VBORDER,
            CDEF_HBORDER,
            CDEF_VERY_LARGE as u16,
        );
    }
    if (*fb_info).frame_boundary[RIGHT as i32 as usize] != 0 {
        fill_rect(
            &raw mut *src.offset((hsize + CDEF_HBORDER) as isize),
            CDEF_BSTRIDE,
            vsize + 2 * CDEF_VBORDER,
            CDEF_HBORDER,
            CDEF_VERY_LARGE as u16,
        );
    }
}
#[inline]
unsafe extern "C-unwind" fn cdef_filter_fb(
    fb_info: *mut CdefBlockInfo,
    plane: i32,
    use_highbitdepth: u8,
) {
    let offset: isize =
        (*fb_info).dst_stride as isize * (*fb_info).roffset as isize + (*fb_info).coffset as isize;
    if use_highbitdepth != 0 {
        av1_cdef_filter_fb(
            0 as *mut u8,
            ((((*fb_info).dst).offset(offset as isize) as usize) << 1) as *mut u16,
            (*fb_info).dst_stride,
            &raw mut *((*fb_info).src)
                .offset((CDEF_VBORDER * CDEF_BSTRIDE + CDEF_HBORDER) as isize),
            (*fb_info).xdec,
            (*fb_info).ydec,
            ((*fb_info).dir).as_mut_ptr(),
            0 as *mut i32,
            ((*fb_info).var).as_mut_ptr(),
            plane,
            ((*fb_info).dlist).as_mut_ptr(),
            (*fb_info).cdef_count,
            (*fb_info).level,
            (*fb_info).sec_strength,
            (*fb_info).damping,
            (*fb_info).coeff_shift,
        );
    } else {
        av1_cdef_filter_fb(
            ((*fb_info).dst).offset(offset as isize),
            0 as *mut u16,
            (*fb_info).dst_stride,
            &raw mut *((*fb_info).src)
                .offset((CDEF_VBORDER * CDEF_BSTRIDE + CDEF_HBORDER) as isize),
            (*fb_info).xdec,
            (*fb_info).ydec,
            ((*fb_info).dir).as_mut_ptr(),
            0 as *mut i32,
            ((*fb_info).var).as_mut_ptr(),
            plane,
            ((*fb_info).dlist).as_mut_ptr(),
            (*fb_info).cdef_count,
            (*fb_info).level,
            (*fb_info).sec_strength,
            (*fb_info).damping,
            (*fb_info).coeff_shift,
        );
    };
}
#[inline]
unsafe extern "C-unwind" fn cdef_init_fb_col(
    xd: *const MACROBLOCKD,
    fb_info: *mut CdefBlockInfo,
    level: *mut i32,
    sec_strength: *mut i32,
    fbc: i32,
    fbr: i32,
    plane: i32,
) {
    let plane_type: PLANE_TYPE = get_plane_type(plane) as PLANE_TYPE;
    (*fb_info).level = *level.offset(plane_type as isize);
    (*fb_info).sec_strength = *sec_strength.offset(plane_type as isize);
    (*fb_info).dst = (*xd).plane[plane as usize].dst.buf;
    (*fb_info).dst_stride = (*xd).plane[plane as usize].dst.stride;
    (*fb_info).xdec = (*xd).plane[plane as usize].subsampling_x;
    (*fb_info).ydec = (*xd).plane[plane as usize].subsampling_y;
    (*fb_info).mi_wide_l2 = MI_SIZE_LOG2 - (*xd).plane[plane as usize].subsampling_x;
    (*fb_info).mi_high_l2 = MI_SIZE_LOG2 - (*xd).plane[plane as usize].subsampling_y;
    (*fb_info).roffset = MI_SIZE_64X64 * fbr << (*fb_info).mi_high_l2;
    (*fb_info).coffset = MI_SIZE_64X64 * fbc << (*fb_info).mi_wide_l2;
}
unsafe extern "C-unwind" fn cdef_fb_col(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    fb_info: *mut CdefBlockInfo,
    colbuf: *mut *mut u16,
    cdef_left: *mut i32,
    fbc: i32,
    fbr: i32,
) {
    let mi_params: *const CommonModeInfoParams = &(*cm).mi_params;
    let mbmi_cdef_strength: i32 = (**((*mi_params).mi_grid_base)
        .offset((MI_SIZE_64X64 * fbr * (*mi_params).mi_stride + MI_SIZE_64X64 * fbc) as isize))
    .cdef_strength() as i32;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let mut is_zero_level: [i32; 2] = [1, 1];
    let mut level: [i32; 2] = [0; 2];
    let mut sec_strength: [i32; 2] = [0; 2];
    let cdef_info: *const CdefInfo = &(*cm).cdef_info;
    if (*((*mi_params).mi_grid_base)
        .offset((MI_SIZE_64X64 * fbr * (*mi_params).mi_stride + MI_SIZE_64X64 * fbc) as isize))
    .is_null()
        || mbmi_cdef_strength == -1
    {
        memset(
            cdef_left as *mut core::ffi::c_void,
            0,
            (num_planes as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
        );
        return;
    }
    level[PLANE_TYPE_Y as i32 as usize] =
        (*cdef_info).cdef_strengths[mbmi_cdef_strength as usize] / CDEF_SEC_STRENGTHS;
    sec_strength[PLANE_TYPE_Y as i32 as usize] =
        (*cdef_info).cdef_strengths[mbmi_cdef_strength as usize] % CDEF_SEC_STRENGTHS;
    sec_strength[PLANE_TYPE_Y as i32 as usize] +=
        (sec_strength[PLANE_TYPE_Y as i32 as usize] == 3) as i32;
    is_zero_level[PLANE_TYPE_Y as i32 as usize] = (level[PLANE_TYPE_Y as i32 as usize] == 0
        && sec_strength[PLANE_TYPE_Y as i32 as usize] == 0)
        as i32;
    if num_planes > 1 {
        level[PLANE_TYPE_UV as i32 as usize] =
            (*cdef_info).cdef_uv_strengths[mbmi_cdef_strength as usize] / CDEF_SEC_STRENGTHS;
        sec_strength[PLANE_TYPE_UV as i32 as usize] =
            (*cdef_info).cdef_uv_strengths[mbmi_cdef_strength as usize] % CDEF_SEC_STRENGTHS;
        sec_strength[PLANE_TYPE_UV as i32 as usize] +=
            (sec_strength[PLANE_TYPE_UV as i32 as usize] == 3) as i32;
        is_zero_level[PLANE_TYPE_UV as i32 as usize] = (level[PLANE_TYPE_UV as i32 as usize] == 0
            && sec_strength[PLANE_TYPE_UV as i32 as usize] == 0)
            as i32;
    }
    if is_zero_level[PLANE_TYPE_Y as i32 as usize] != 0
        && is_zero_level[PLANE_TYPE_UV as i32 as usize] != 0
    {
        memset(
            cdef_left as *mut core::ffi::c_void,
            0,
            (num_planes as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
        );
        return;
    }
    (*fb_info).cdef_count = av1_cdef_compute_sb_list(
        mi_params,
        fbr * MI_SIZE_64X64,
        fbc * MI_SIZE_64X64,
        ((*fb_info).dlist).as_mut_ptr(),
        BLOCK_64X64,
    );
    if (*fb_info).cdef_count == 0 {
        memset(
            cdef_left as *mut core::ffi::c_void,
            0,
            (num_planes as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
        );
        return;
    }
    let mut plane: i32 = 0;
    while plane < num_planes {
        if plane != 0 && is_zero_level[get_plane_type(plane) as usize] != 0 {
            *cdef_left.offset(plane as isize) = 0;
        } else {
            cdef_init_fb_col(
                xd,
                fb_info,
                level.as_mut_ptr(),
                sec_strength.as_mut_ptr(),
                fbc,
                fbr,
                plane,
            );
            cdef_prepare_fb(
                cm,
                fb_info,
                colbuf,
                *cdef_left.offset(plane as isize),
                fbc,
                fbr,
                plane,
            );
            cdef_filter_fb(fb_info, plane, (*(*cm).seq_params).use_highbitdepth);
            *cdef_left.offset(plane as isize) = 1;
        }
        plane += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_cdef_init_fb_row")]
pub unsafe extern "C-unwind" fn av1_cdef_init_fb_row(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    fb_info: *mut CdefBlockInfo,
    linebuf: *mut *mut u16,
    src: *mut u16,
    cdef_sync: *mut AV1CdefSyncData,
    fbr: i32,
) {
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let nvfb: i32 = ((*cm).mi_params.mi_rows + MI_SIZE_64X64 - 1) / MI_SIZE_64X64;
    let luma_stride: i32 = ((*cm).mi_params.mi_cols << 2) + ((1 << 4) - 1) & !((1 << 4) - 1);
    let ping_pong: bool = fbr & 1 != 0;
    (*fb_info).frame_boundary[TOP as i32 as usize] = if MI_SIZE_64X64 * fbr == 0 { 1 } else { 0 };
    if fbr != nvfb - 1 {
        (*fb_info).frame_boundary[BOTTOM as i32 as usize] =
            if MI_SIZE_64X64 * (fbr + 1) == (*cm).mi_params.mi_rows {
                1
            } else {
                0
            };
    } else {
        (*fb_info).frame_boundary[BOTTOM as i32 as usize] = 1;
    }
    (*fb_info).src = src;
    (*fb_info).damping = (*cm).cdef_info.cdef_damping;
    (*fb_info).coeff_shift =
        (if ((*(*cm).seq_params).bit_depth as u32).wrapping_sub(8 as u32) > 0 as u32 {
            ((*(*cm).seq_params).bit_depth as u32).wrapping_sub(8 as u32)
        } else {
            0 as u32
        }) as i32;
    memset(
        &raw mut (*fb_info).dir as *mut [[i32; 16]; 16] as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[[i32; 16]; 16]>() as usize,
    );
    memset(
        &raw mut (*fb_info).var as *mut [[i32; 16]; 16] as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[[i32; 16]; 16]>() as usize,
    );
    let mut plane: i32 = 0;
    while plane < num_planes {
        let mi_high_l2: i32 = MI_SIZE_LOG2 - (*xd).plane[plane as usize].subsampling_y;
        let offset: i32 = MI_SIZE_64X64 * (fbr + 1) << mi_high_l2;
        let stride: i32 = luma_stride >> (*xd).plane[plane as usize].subsampling_x;
        let top_linebuf: *mut u16 = &raw mut *(*linebuf.offset(plane as isize))
            .offset((ping_pong as i32 * CDEF_VBORDER * stride) as isize)
            as *mut u16;
        (*fb_info).bot_linebuf[plane as usize] = &raw mut *(*linebuf.offset(plane as isize))
            .offset(((CDEF_VBORDER << 1) * stride) as isize)
            as *mut u16;
        if fbr != nvfb - 1 {
            av1_cdef_copy_sb8_16(
                cm,
                top_linebuf,
                stride,
                (*xd).plane[plane as usize].dst.buf,
                offset - CDEF_VBORDER,
                0,
                (*xd).plane[plane as usize].dst.stride,
                CDEF_VBORDER,
                stride,
            );
        }
        (*fb_info).top_linebuf[plane as usize] = &raw mut *(*linebuf.offset(plane as isize))
            .offset((!ping_pong as i32 * CDEF_VBORDER * stride) as isize)
            as *mut u16;
        if fbr != nvfb - 1 {
            av1_cdef_copy_sb8_16(
                cm,
                (*fb_info).bot_linebuf[plane as usize],
                stride,
                (*xd).plane[plane as usize].dst.buf,
                offset,
                0,
                (*xd).plane[plane as usize].dst.stride,
                CDEF_VBORDER,
                stride,
            );
        }
        plane += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_cdef_fb_row")]
pub unsafe extern "C-unwind" fn av1_cdef_fb_row(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    linebuf: *mut *mut u16,
    colbuf: *mut *mut u16,
    src: *mut u16,
    fbr: i32,
    cdef_init_fb_row_fn: cdef_init_fb_row_t,
    cdef_sync: *mut AV1CdefSyncData,
    error_info: *mut aom_internal_error_info,
) {
    let mut fb_info: CdefBlockInfo = CdefBlockInfo {
        src: 0 as *mut u16,
        top_linebuf: [0 as *mut u16; 3],
        bot_linebuf: [0 as *mut u16; 3],
        dst: 0 as *mut u8,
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
    let mut cdef_left: [i32; 3] = [1, 1, 1];
    let nhfb: i32 = ((*cm).mi_params.mi_cols + MI_SIZE_64X64 - 1) / MI_SIZE_64X64;
    cdef_init_fb_row_fn.expect("non-null function pointer")(
        cm,
        xd,
        &raw mut fb_info,
        linebuf,
        src,
        cdef_sync,
        fbr,
    );
    if !cdef_sync.is_null() && (*cm).cdef_info.allocated_num_workers > 1 {
        crate::platform::sync_op(crate::platform::SyncOp::MutexLock((*cdef_sync).mutex_));
        let cdef_mt_exit: bool = (*cdef_sync).cdef_mt_exit;
        crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock((*cdef_sync).mutex_));
        if cdef_mt_exit {
            return;
        }
    }
    let mut fbc: i32 = 0;
    while fbc < nhfb {
        fb_info.frame_boundary[LEFT as i32 as usize] = if MI_SIZE_64X64 * fbc == 0 { 1 } else { 0 };
        if fbc != nhfb - 1 {
            fb_info.frame_boundary[RIGHT as i32 as usize] =
                if MI_SIZE_64X64 * (fbc + 1) == (*cm).mi_params.mi_cols {
                    1
                } else {
                    0
                };
        } else {
            fb_info.frame_boundary[RIGHT as i32 as usize] = 1;
        }
        cdef_fb_col(
            cm,
            xd,
            &raw mut fb_info,
            colbuf,
            &raw mut *cdef_left.as_mut_ptr().offset(0),
            fbc,
            fbr,
        );
        fbc += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_cdef_frame")]
pub unsafe extern "C-unwind" fn av1_cdef_frame(
    frame: *mut YV12_BUFFER_CONFIG,
    cm: *mut AV1_COMMON,
    xd: *mut MACROBLOCKD,
    cdef_init_fb_row_fn: cdef_init_fb_row_t,
) {
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let nvfb: i32 = ((*cm).mi_params.mi_rows + MI_SIZE_64X64 - 1) / MI_SIZE_64X64;
    av1_setup_dst_planes(
        ((*xd).plane).as_mut_ptr(),
        (*(*cm).seq_params).sb_size,
        frame,
        0,
        0,
        0,
        num_planes,
    );
    let mut fbr: i32 = 0;
    while fbr < nvfb {
        av1_cdef_fb_row(
            cm,
            xd,
            ((*cm).cdef_info.linebuf).as_mut_ptr(),
            ((*cm).cdef_info.colbuf).as_mut_ptr(),
            (*cm).cdef_info.srcbuf,
            fbr,
            cdef_init_fb_row_fn,
            0 as *mut AV1CdefSyncData,
            (*xd).error_info as *mut aom_internal_error_info,
        );
        fbr += 1;
    }
}
