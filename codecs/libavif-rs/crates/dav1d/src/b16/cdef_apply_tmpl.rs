/*
 * Copyright © 2018, VideoLAN and dav1d authors
 * Copyright © 2018, Two Orioles, LLC
 * All rights reserved.
 *
 * Redistribution and use in source and binary forms, with or without
 * modification, are permitted provided that the following conditions are met:
 *
 * 1. Redistributions of source code must retain the above copyright notice, this
 *    list of conditions and the following disclaimer.
 *
 * 2. Redistributions in binary form must reproduce the above copyright notice,
 *    this list of conditions and the following disclaimer in the documentation
 *    and/or other materials provided with the distribution.
 *
 * THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND
 * ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
 * WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
 * DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE LIABLE FOR
 * ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
 * (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
 * LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
 * ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
 * (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
 * SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
 */

// Mechanically translated from upstream/dav1d/src/cdef_apply_tmpl.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use super::types::*;
use crate::types::*;
use libc::memcpy;

pub type Backup2x8Flags = u32;
pub const BACKUP_2X8_UV: Backup2x8Flags = 2;
pub const BACKUP_2X8_Y: Backup2x8Flags = 1;
#[inline]
unsafe extern "C" fn clz(mask: u32) -> i32 {
    return mask.leading_zeros() as i32;
}
#[inline]
unsafe extern "C" fn imin(a: i32, b: i32) -> i32 {
    return if a < b { a } else { b };
}
#[inline]
unsafe extern "C" fn ulog2(v: u32) -> i32 {
    return 31 ^ clz(v);
}
#[inline]
unsafe extern "C" fn PXSTRIDE(x: isize) -> isize {
    if (x & 1 as isize != 0) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 9], [core::ffi::c_char; 9]>(*b"PXSTRIDE\0")).as_ptr(),
            b"bitdepth.h\0" as *const u8 as *const core::ffi::c_char,
            80,
            b"!(x & 1)\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    return x >> 1;
}
unsafe extern "C" fn backup2lines(
    mut dst: *const *mut pixel,
    mut src: *const *mut pixel,
    mut stride: *const isize,
    layout: Dav1dPixelLayout,
) {
    let y_stride: isize = PXSTRIDE(*stride.offset(0)) as isize;
    if y_stride < 0 as isize {
        memcpy(
            (*dst.offset(0)).offset(y_stride as isize) as *mut core::ffi::c_void,
            (*src.offset(0)).offset((7 as isize * y_stride) as isize) as *const core::ffi::c_void,
            (-2 as isize * y_stride << 1) as usize,
        );
    } else {
        memcpy(
            *dst.offset(0) as *mut core::ffi::c_void,
            (*src.offset(0)).offset((6 as isize * y_stride) as isize) as *const core::ffi::c_void,
            (2 as isize * y_stride << 1) as usize,
        );
    }
    if layout as u32 != DAV1D_PIXEL_LAYOUT_I400 as i32 as u32 {
        let uv_stride: isize = PXSTRIDE(*stride.offset(1)) as isize;
        if uv_stride < 0 as isize {
            let uv_off: i32 = if layout as u32 == DAV1D_PIXEL_LAYOUT_I420 as i32 as u32 {
                3
            } else {
                7
            };
            memcpy(
                (*dst.offset(1)).offset(uv_stride as isize) as *mut core::ffi::c_void,
                (*src.offset(1)).offset((uv_off as isize * uv_stride) as isize)
                    as *const core::ffi::c_void,
                (-2 as isize * uv_stride << 1) as usize,
            );
            memcpy(
                (*dst.offset(2)).offset(uv_stride as isize) as *mut core::ffi::c_void,
                (*src.offset(2)).offset((uv_off as isize * uv_stride) as isize)
                    as *const core::ffi::c_void,
                (-2 as isize * uv_stride << 1) as usize,
            );
        } else {
            let uv_off_0: i32 = if layout as u32 == DAV1D_PIXEL_LAYOUT_I420 as i32 as u32 {
                2
            } else {
                6
            };
            memcpy(
                *dst.offset(1) as *mut core::ffi::c_void,
                (*src.offset(1)).offset((uv_off_0 as isize * uv_stride) as isize)
                    as *const core::ffi::c_void,
                (2 as isize * uv_stride << 1) as usize,
            );
            memcpy(
                *dst.offset(2) as *mut core::ffi::c_void,
                (*src.offset(2)).offset((uv_off_0 as isize * uv_stride) as isize)
                    as *const core::ffi::c_void,
                (2 as isize * uv_stride << 1) as usize,
            );
        }
    }
}
unsafe extern "C" fn backup2x8(
    mut dst: *mut [[pixel; 2]; 8],
    mut src: *const *mut pixel,
    mut src_stride: *const isize,
    mut x_off: i32,
    layout: Dav1dPixelLayout,
    flag: Backup2x8Flags,
) {
    let mut y_off: isize = 0 as isize;
    if flag as u32 & BACKUP_2X8_Y as i32 as u32 != 0 {
        let mut y: i32 = 0;
        while y < 8 {
            memcpy(
                ((*dst.offset(0))[y as usize]).as_mut_ptr() as *mut core::ffi::c_void,
                &raw mut *(*src.offset(0)).offset((y_off + x_off as isize - 2 as isize) as isize)
                    as *mut pixel as *const core::ffi::c_void,
                (2 << 1) as usize,
            );
            y += 1;
            y_off += PXSTRIDE(*src_stride.offset(0));
        }
    }
    if layout as u32 == DAV1D_PIXEL_LAYOUT_I400 as i32 as u32
        || flag as u32 & BACKUP_2X8_UV as i32 as u32 == 0
    {
        return;
    }
    let ss_ver: i32 = (layout as u32 == DAV1D_PIXEL_LAYOUT_I420 as i32 as u32) as i32;
    let ss_hor: i32 = (layout as u32 != DAV1D_PIXEL_LAYOUT_I444 as i32 as u32) as i32;
    x_off >>= ss_hor;
    y_off = 0 as isize;
    let mut y_0: i32 = 0;
    while y_0 < 8 >> ss_ver {
        memcpy(
            ((*dst.offset(1))[y_0 as usize]).as_mut_ptr() as *mut core::ffi::c_void,
            &raw mut *(*src.offset(1)).offset((y_off + x_off as isize - 2 as isize) as isize)
                as *mut pixel as *const core::ffi::c_void,
            (2 << 1) as usize,
        );
        memcpy(
            ((*dst.offset(2))[y_0 as usize]).as_mut_ptr() as *mut core::ffi::c_void,
            &raw mut *(*src.offset(2)).offset((y_off + x_off as isize - 2 as isize) as isize)
                as *mut pixel as *const core::ffi::c_void,
            (2 << 1) as usize,
        );
        y_0 += 1;
        y_off += PXSTRIDE(*src_stride.offset(1));
    }
}
unsafe extern "C" fn adjust_strength(strength: i32, var: u32) -> i32 {
    if var == 0 {
        return 0;
    }
    let i: i32 = if var >> 6 != 0 {
        imin(ulog2(var >> 6), 12) as i32
    } else {
        0
    };
    return strength * (4 + i) + 8 >> 4;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_cdef_brow_16bpc")]
pub unsafe extern "C" fn dav1d_cdef_brow_16bpc(
    tc: *mut Dav1dTaskContext,
    mut p: *const *mut pixel,
    lflvl: *const Av1Filter,
    by_start: i32,
    by_end: i32,
    sbrow_start: i32,
    sby: i32,
) {
    let f: *mut Dav1dFrameContext = (*tc).f as *mut Dav1dFrameContext;
    let bitdepth_min_8: i32 = if BITDEPTH == 8 { 0 } else { (*f).cur.p.bpc - 8 };
    let dsp: *const Dav1dDSPContext = &raw const (*(*f).dsp).b16;
    let mut edges: CdefEdgeFlags = (CDEF_HAVE_BOTTOM as i32
        | (if by_start > 0 {
            CDEF_HAVE_TOP as i32
        } else {
            0
        })) as CdefEdgeFlags;
    let mut ptrs: [*mut pixel; 3] = [*p.offset(0), *p.offset(1), *p.offset(2)];
    let sbsz: i32 = 16;
    let sb64w: i32 = (*f).sb128w << 1;
    let damping: i32 = (*(*f).frame_hdr).cdef.damping as i32 + bitdepth_min_8;
    let layout: Dav1dPixelLayout = (*f).cur.p.layout;
    let uv_idx: i32 = (DAV1D_PIXEL_LAYOUT_I444 as i32 as u32).wrapping_sub(layout as u32) as i32;
    let ss_ver: i32 = (layout as u32 == DAV1D_PIXEL_LAYOUT_I420 as i32 as u32) as i32;
    let ss_hor: i32 = (layout as u32 != DAV1D_PIXEL_LAYOUT_I444 as i32 as u32) as i32;
    static uv_dirs: [[u8; 8]; 2] = [[0, 1, 2, 3, 4, 5, 6, 7], [7, 0, 2, 4, 5, 6, 6, 6]];
    let mut uv_dir: *const u8 = (uv_dirs
        [(layout as u32 == DAV1D_PIXEL_LAYOUT_I422 as i32 as u32) as i32 as usize])
        .as_ptr();
    let have_tt: i32 = ((*(*f).c).n_tc > 1 as u32) as i32;
    let sb128: i32 = (*(*f).seq_hdr).sb128 as i32;
    let resize: i32 = ((*(*f).frame_hdr).width[0] != (*(*f).frame_hdr).width[1]) as i32;
    let y_stride: isize = PXSTRIDE((*f).cur.stride[0]) as isize;
    let uv_stride: isize = PXSTRIDE((*f).cur.stride[1]) as isize;
    let mut bit: i32 = 0;
    let mut by: i32 = by_start;
    while by < by_end {
        let tf: i32 = (*tc).top_pre_cdef_toggle;
        let by_idx: i32 = (by & 30) >> 1;
        if by + 2 >= (*f).bh {
            edges = ::core::mem::transmute::<u32, CdefEdgeFlags>(
                edges as u32 & !(CDEF_HAVE_BOTTOM as i32) as u32,
            );
        }
        if (have_tt == 0 || sbrow_start != 0 || (by + 2) < by_end)
            && edges as u32 & CDEF_HAVE_BOTTOM as i32 as u32 != 0
        {
            let cdef_top_bak: [*mut pixel; 3] = [
                ((*f).lf.cdef_line[(tf == 0) as i32 as usize][0].cast::<pixel>())
                    .offset(((have_tt * sby * 4) as isize * y_stride) as isize),
                ((*f).lf.cdef_line[(tf == 0) as i32 as usize][1].cast::<pixel>())
                    .offset(((have_tt * sby * 8) as isize * uv_stride) as isize),
                ((*f).lf.cdef_line[(tf == 0) as i32 as usize][2].cast::<pixel>())
                    .offset(((have_tt * sby * 8) as isize * uv_stride) as isize),
            ];
            backup2lines(
                cdef_top_bak.as_ptr(),
                ptrs.as_mut_ptr() as *const *mut pixel,
                ((*f).cur.stride).as_mut_ptr() as *const isize,
                layout,
            );
        }
        let mut lr_bak: crate::platform::Aligned16<[[[[pixel; 2]; 8]; 3]; 2]> =
            crate::platform::Aligned16([[[[0; 2]; 8]; 3]; 2]);
        let mut iptrs: [*mut pixel; 3] = [ptrs[0], ptrs[1], ptrs[2]];
        edges = ::core::mem::transmute::<u32, CdefEdgeFlags>(
            edges as u32 & !(CDEF_HAVE_LEFT as i32) as u32,
        );
        edges = ::core::mem::transmute::<u32, CdefEdgeFlags>(
            edges as u32 | CDEF_HAVE_RIGHT as i32 as u32,
        );
        let mut prev_flag: Backup2x8Flags = 0 as Backup2x8Flags;
        let mut sbx: i32 = 0;
        while sbx < sb64w {
            let mut noskip_row: *const [u16; 2] = 0 as *const [u16; 2];
            let mut noskip_mask: u32 = 0;
            let mut y_lvl: i32 = 0;
            let mut uv_lvl: i32 = 0;
            let mut flag: Backup2x8Flags = 0 as Backup2x8Flags;
            let mut y_pri_lvl: i32 = 0;
            let mut y_sec_lvl: i32 = 0;
            let mut uv_pri_lvl: i32 = 0;
            let mut uv_sec_lvl: i32 = 0;
            let mut bptrs: [*mut pixel; 3] = [0 as *mut pixel; 3];
            let sb128x: i32 = sbx >> 1;
            let sb64_idx: i32 = ((by & sbsz) >> 3) + (sbx & 1);
            let cdef_idx: i32 = (*lflvl.offset(sb128x as isize)).cdef_idx[sb64_idx as usize] as i32;
            if cdef_idx == -1
                || (*(*f).frame_hdr).cdef.y_strength[cdef_idx as usize] == 0
                    && (*(*f).frame_hdr).cdef.uv_strength[cdef_idx as usize] == 0
            {
                prev_flag = 0 as Backup2x8Flags;
            } else {
                noskip_row = &*((*lflvl.offset(sb128x as isize)).noskip_mask)
                    .as_ptr()
                    .offset(by_idx as isize) as *const [u16; 2];
                noskip_mask = ((*noskip_row.offset(0 as isize))[1] as u32) << 16
                    | (*noskip_row.offset(0 as isize))[0] as u32;
                y_lvl = (*(*f).frame_hdr).cdef.y_strength[cdef_idx as usize] as i32;
                uv_lvl = (*(*f).frame_hdr).cdef.uv_strength[cdef_idx as usize] as i32;
                flag = ((y_lvl != 0) as i32 + (((uv_lvl != 0) as i32) << 1)) as Backup2x8Flags;
                y_pri_lvl = (y_lvl >> 2) << bitdepth_min_8;
                y_sec_lvl = y_lvl & 3;
                y_sec_lvl += (y_sec_lvl == 3) as i32;
                y_sec_lvl <<= bitdepth_min_8;
                uv_pri_lvl = (uv_lvl >> 2) << bitdepth_min_8;
                uv_sec_lvl = uv_lvl & 3;
                uv_sec_lvl += (uv_sec_lvl == 3) as i32;
                uv_sec_lvl <<= bitdepth_min_8;
                bptrs = [iptrs[0], iptrs[1], iptrs[2]];
                let mut bx: i32 = sbx * sbsz;
                while bx < imin((sbx + 1) * sbsz, (*f).bw) {
                    let mut uvdir: i32 = 0;
                    let mut do_left: Backup2x8Flags = 0 as Backup2x8Flags;
                    let mut dir: i32 = 0;
                    let mut variance: u32 = 0;
                    let mut top: *const pixel = 0 as *const pixel;
                    let mut bot: *const pixel = 0 as *const pixel;
                    let mut offset: isize = 0;
                    let mut current_block_80: u64;
                    if bx + 2 >= (*f).bw {
                        edges = ::core::mem::transmute::<u32, CdefEdgeFlags>(
                            edges as u32 & !(CDEF_HAVE_RIGHT as i32) as u32,
                        );
                    }
                    let bx_mask: u32 = (3 as u32) << (bx & 30);
                    if noskip_mask as u32 & bx_mask == 0 {
                        prev_flag = 0 as Backup2x8Flags;
                    } else {
                        do_left =
                            ((prev_flag as u32 ^ flag as u32) & flag as u32) as Backup2x8Flags;
                        prev_flag = flag;
                        if do_left as u32 != 0 && edges as u32 & CDEF_HAVE_LEFT as i32 as u32 != 0 {
                            backup2x8(
                                (lr_bak.0[bit as usize]).as_mut_ptr(),
                                bptrs.as_mut_ptr() as *const *mut pixel,
                                ((*f).cur.stride).as_mut_ptr() as *const isize,
                                0,
                                layout,
                                do_left,
                            );
                        }
                        if edges as u32 & CDEF_HAVE_RIGHT as i32 as u32 != 0 {
                            backup2x8(
                                (lr_bak.0[(bit == 0) as i32 as usize]).as_mut_ptr(),
                                bptrs.as_mut_ptr() as *const *mut pixel,
                                ((*f).cur.stride).as_mut_ptr() as *const isize,
                                8,
                                layout,
                                flag,
                            );
                        }
                        dir = 0;
                        variance = 0;
                        if y_pri_lvl != 0 || uv_pri_lvl != 0 {
                            dir = ((*dsp).cdef.dir).expect("non-null function pointer")(
                                bptrs[0],
                                (*f).cur.stride[0],
                                &raw mut variance,
                                (*f).bitdepth_max,
                            );
                        }
                        top = 0 as *const pixel;
                        bot = 0 as *const pixel;
                        offset = 0;
                        if have_tt == 0 {
                            current_block_80 = 0;
                        } else if sbrow_start != 0 && by == by_start {
                            if resize != 0 {
                                offset = ((sby - 1) * 4) as isize * y_stride + (bx * 4) as isize;
                                top = &raw mut *(*((*f).lf.cdef_lpf_line)
                                    .as_mut_ptr()
                                    .cast::<*mut pixel>()
                                    .offset(0))
                                .offset(offset as isize)
                                    as *mut pixel;
                            } else {
                                offset = (sby * (4 << sb128) - 4) as isize * y_stride
                                    + (bx * 4) as isize;
                                top = &raw mut *(*((*f).lf.lr_lpf_line)
                                    .as_mut_ptr()
                                    .cast::<*mut pixel>()
                                    .offset(0))
                                .offset(offset as isize)
                                    as *mut pixel;
                            }
                            bot = (bptrs[0]).offset((8 as isize * y_stride) as isize);
                            current_block_80 = 1;
                        } else if sbrow_start == 0 && by + 2 >= by_end {
                            top = &raw mut *(*(*((*f).lf.cdef_line)
                                .as_mut_ptr()
                                .cast::<[*mut pixel; 3]>()
                                .offset(tf as isize))
                            .as_mut_ptr()
                            .offset(0))
                            .offset(((sby * 4) as isize * y_stride + (bx * 4) as isize) as isize)
                                as *mut pixel;
                            if resize != 0 {
                                offset = (sby * 4 + 2) as isize * y_stride + (bx * 4) as isize;
                                bot = &raw mut *(*((*f).lf.cdef_lpf_line)
                                    .as_mut_ptr()
                                    .cast::<*mut pixel>()
                                    .offset(0))
                                .offset(offset as isize)
                                    as *mut pixel;
                            } else {
                                let line: i32 = sby * (4 << sb128) + 4 * sb128 + 2;
                                offset = line as isize * y_stride + (bx * 4) as isize;
                                bot = &raw mut *(*((*f).lf.lr_lpf_line)
                                    .as_mut_ptr()
                                    .cast::<*mut pixel>()
                                    .offset(0))
                                .offset(offset as isize)
                                    as *mut pixel;
                            }
                            current_block_80 = 1;
                        } else {
                            current_block_80 = 0;
                        }
                        match current_block_80 {
                            0 => {
                                offset = (sby * 4) as isize * y_stride;
                                top = &raw mut *(*(*((*f).lf.cdef_line)
                                    .as_mut_ptr()
                                    .cast::<[*mut pixel; 3]>()
                                    .offset(tf as isize))
                                .as_mut_ptr()
                                .offset(0))
                                .offset((have_tt as isize * offset + (bx * 4) as isize) as isize)
                                    as *mut pixel;
                                bot = (bptrs[0]).offset((8 as isize * y_stride) as isize);
                            }
                            _ => {}
                        }
                        if y_pri_lvl != 0 {
                            let adj_y_pri_lvl: i32 = adjust_strength(y_pri_lvl, variance) as i32;
                            if adj_y_pri_lvl != 0 || y_sec_lvl != 0 {
                                ((*dsp).cdef.fb[0]).expect("non-null function pointer")(
                                    bptrs[0],
                                    (*f).cur.stride[0],
                                    (lr_bak.0[bit as usize][0]).as_mut_ptr()
                                        as const_left_pixel_row_2px,
                                    top,
                                    bot,
                                    adj_y_pri_lvl,
                                    y_sec_lvl,
                                    dir,
                                    damping,
                                    edges,
                                    (*f).bitdepth_max,
                                );
                            }
                        } else if y_sec_lvl != 0 {
                            ((*dsp).cdef.fb[0]).expect("non-null function pointer")(
                                bptrs[0],
                                (*f).cur.stride[0],
                                (lr_bak.0[bit as usize][0]).as_mut_ptr()
                                    as const_left_pixel_row_2px,
                                top,
                                bot,
                                0,
                                y_sec_lvl,
                                0,
                                damping,
                                edges,
                                (*f).bitdepth_max,
                            );
                        }
                        if !(uv_lvl == 0) {
                            if !(layout as u32 != DAV1D_PIXEL_LAYOUT_I400 as i32 as u32) as i32
                                as core::ffi::c_long
                                != 0
                            {
                                crate::platform::assertion(
                                    (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                                        *b"dav1d_cdef_brow_16bpc\0",
                                    ))
                                    .as_ptr(),
                                    b"cdef_apply_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
                                    249,
                                    b"layout != DAV1D_PIXEL_LAYOUT_I400\0" as *const u8
                                        as *const core::ffi::c_char,
                                );
                            } else {
                            };
                            uvdir = if uv_pri_lvl != 0 {
                                *uv_dir.offset(dir as isize) as i32
                            } else {
                                0
                            };
                            let mut pl: i32 = 1;
                            while pl <= 2 {
                                let mut current_block_74: u64;
                                if have_tt == 0 {
                                    current_block_74 = 2;
                                } else if sbrow_start != 0 && by == by_start {
                                    if resize != 0 {
                                        offset = ((sby - 1) * 4) as isize * uv_stride
                                            + (bx * 4 >> ss_hor) as isize;
                                        top = &raw mut *(*((*f).lf.cdef_lpf_line)
                                            .as_mut_ptr()
                                            .cast::<*mut pixel>()
                                            .offset(pl as isize))
                                        .offset(offset as isize)
                                            as *mut pixel;
                                    } else {
                                        let line_0: i32 = sby * (4 << sb128) - 4;
                                        offset = line_0 as isize * uv_stride
                                            + (bx * 4 >> ss_hor) as isize;
                                        top = &raw mut *(*((*f).lf.lr_lpf_line)
                                            .as_mut_ptr()
                                            .cast::<*mut pixel>()
                                            .offset(pl as isize))
                                        .offset(offset as isize)
                                            as *mut pixel;
                                    }
                                    bot = (bptrs[pl as usize])
                                        .offset(((8 >> ss_ver) as isize * uv_stride) as isize);
                                    current_block_74 = 3;
                                } else if sbrow_start == 0 && by + 2 >= by_end {
                                    let top_offset: isize = (sby * 8) as isize * uv_stride
                                        + (bx * 4 >> ss_hor) as isize;
                                    top = &raw mut *(*(*((*f).lf.cdef_line)
                                        .as_mut_ptr()
                                        .cast::<[*mut pixel; 3]>()
                                        .offset(tf as isize))
                                    .as_mut_ptr()
                                    .offset(pl as isize))
                                    .offset(top_offset as isize)
                                        as *mut pixel;
                                    if resize != 0 {
                                        offset = (sby * 4 + 2) as isize * uv_stride
                                            + (bx * 4 >> ss_hor) as isize;
                                        bot = &raw mut *(*((*f).lf.cdef_lpf_line)
                                            .as_mut_ptr()
                                            .cast::<*mut pixel>()
                                            .offset(pl as isize))
                                        .offset(offset as isize)
                                            as *mut pixel;
                                    } else {
                                        let line_1: i32 = sby * (4 << sb128) + 4 * sb128 + 2;
                                        offset = line_1 as isize * uv_stride
                                            + (bx * 4 >> ss_hor) as isize;
                                        bot = &raw mut *(*((*f).lf.lr_lpf_line)
                                            .as_mut_ptr()
                                            .cast::<*mut pixel>()
                                            .offset(pl as isize))
                                        .offset(offset as isize)
                                            as *mut pixel;
                                    }
                                    current_block_74 = 3;
                                } else {
                                    current_block_74 = 2;
                                }
                                match current_block_74 {
                                    2 => {
                                        let offset_0: isize = (sby * 8) as isize * uv_stride;
                                        top = &raw mut *(*(*((*f).lf.cdef_line)
                                            .as_mut_ptr()
                                            .cast::<[*mut pixel; 3]>()
                                            .offset(tf as isize))
                                        .as_mut_ptr()
                                        .offset(pl as isize))
                                        .offset(
                                            (have_tt as isize * offset_0
                                                + (bx * 4 >> ss_hor) as isize)
                                                as isize,
                                        )
                                            as *mut pixel;
                                        bot = (bptrs[pl as usize])
                                            .offset(((8 >> ss_ver) as isize * uv_stride) as isize);
                                    }
                                    _ => {}
                                }
                                ((*dsp).cdef.fb[uv_idx as usize])
                                    .expect("non-null function pointer")(
                                    bptrs[pl as usize],
                                    (*f).cur.stride[1],
                                    (lr_bak.0[bit as usize][pl as usize]).as_mut_ptr()
                                        as const_left_pixel_row_2px,
                                    top,
                                    bot,
                                    uv_pri_lvl,
                                    uv_sec_lvl,
                                    uvdir,
                                    damping - 1,
                                    edges,
                                    (*f).bitdepth_max,
                                );
                                pl += 1;
                            }
                        }
                        bit ^= 1;
                    }
                    bptrs[0] = (bptrs[0]).offset(8);
                    bptrs[1] = (bptrs[1]).offset((8 >> ss_hor) as isize);
                    bptrs[2] = (bptrs[2]).offset((8 >> ss_hor) as isize);
                    bx += 2;
                    edges = ::core::mem::transmute::<u32, CdefEdgeFlags>(
                        edges as u32 | CDEF_HAVE_LEFT as i32 as u32,
                    );
                }
            }
            iptrs[0] = (iptrs[0]).offset((sbsz * 4) as isize);
            iptrs[1] = (iptrs[1]).offset((sbsz * 4 >> ss_hor) as isize);
            iptrs[2] = (iptrs[2]).offset((sbsz * 4 >> ss_hor) as isize);
            sbx += 1;
            edges = ::core::mem::transmute::<u32, CdefEdgeFlags>(
                edges as u32 | CDEF_HAVE_LEFT as i32 as u32,
            );
        }
        ptrs[0] = (ptrs[0]).offset((8 as isize * PXSTRIDE((*f).cur.stride[0])) as isize);
        ptrs[1] = (ptrs[1]).offset((8 as isize * PXSTRIDE((*f).cur.stride[1]) >> ss_ver) as isize);
        ptrs[2] = (ptrs[2]).offset((8 as isize * PXSTRIDE((*f).cur.stride[1]) >> ss_ver) as isize);
        (*tc).top_pre_cdef_toggle ^= 1;
        by += 2;
        edges = ::core::mem::transmute::<u32, CdefEdgeFlags>(
            edges as u32 | CDEF_HAVE_TOP as i32 as u32,
        );
    }
}
