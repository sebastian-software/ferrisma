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

// Mechanically translated from upstream/dav1d/src/lf_apply_tmpl.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use super::types::*;
use crate::types::*;
use libc::memcpy;

#[inline]
unsafe extern "C" fn imin(a: i32, b: i32) -> i32 {
    return if a < b { a } else { b };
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
unsafe extern "C" fn backup_lpf(
    f: *const Dav1dFrameContext,
    mut dst: *mut pixel,
    dst_stride: isize,
    mut src: *const pixel,
    src_stride: isize,
    ss_ver: i32,
    sb128: i32,
    mut row: i32,
    row_h: i32,
    src_w: i32,
    h: i32,
    ss_hor: i32,
    lr_backup: i32,
) {
    let cdef_backup: i32 = (lr_backup == 0) as i32;
    let dst_w: i32 = if (*(*f).frame_hdr).super_res.enabled as i32 != 0 {
        (*(*f).frame_hdr).width[1] + ss_hor >> ss_hor
    } else {
        src_w
    };
    let mut stripe_h: i32 = (64 << (cdef_backup & sb128)) - 8 * (row == 0) as i32 >> ss_ver;
    src = src.offset(((stripe_h - 2) as isize * PXSTRIDE(src_stride)) as isize);
    if (*(*f).c).n_tc == 1 as u32 {
        if row != 0 {
            let top: i32 = 4 << sb128;
            memcpy(
                &raw mut *dst.offset(
                    ((PXSTRIDE as unsafe extern "C" fn(isize) -> isize)(dst_stride) * 0 as isize)
                        as isize,
                ) as *mut pixel as *mut core::ffi::c_void,
                &raw mut *dst.offset(
                    ((PXSTRIDE as unsafe extern "C" fn(isize) -> isize)(dst_stride) * top as isize)
                        as isize,
                ) as *mut pixel as *const core::ffi::c_void,
                (dst_w << 1) as usize,
            );
            memcpy(
                &raw mut *dst.offset(
                    ((PXSTRIDE as unsafe extern "C" fn(isize) -> isize)(dst_stride) * 1 as isize)
                        as isize,
                ) as *mut pixel as *mut core::ffi::c_void,
                &raw mut *dst.offset(
                    ((PXSTRIDE as unsafe extern "C" fn(isize) -> isize)(dst_stride)
                        * (top + 1) as isize) as isize,
                ) as *mut pixel as *const core::ffi::c_void,
                (dst_w << 1) as usize,
            );
            memcpy(
                &raw mut *dst.offset(
                    ((PXSTRIDE as unsafe extern "C" fn(isize) -> isize)(dst_stride) * 2 as isize)
                        as isize,
                ) as *mut pixel as *mut core::ffi::c_void,
                &raw mut *dst.offset(
                    ((PXSTRIDE as unsafe extern "C" fn(isize) -> isize)(dst_stride)
                        * (top + 2) as isize) as isize,
                ) as *mut pixel as *const core::ffi::c_void,
                (dst_w << 1) as usize,
            );
            memcpy(
                &raw mut *dst.offset(
                    ((PXSTRIDE as unsafe extern "C" fn(isize) -> isize)(dst_stride) * 3 as isize)
                        as isize,
                ) as *mut pixel as *mut core::ffi::c_void,
                &raw mut *dst.offset(
                    ((PXSTRIDE as unsafe extern "C" fn(isize) -> isize)(dst_stride)
                        * (top + 3) as isize) as isize,
                ) as *mut pixel as *const core::ffi::c_void,
                (dst_w << 1) as usize,
            );
        }
        dst = dst.offset((4 as isize * PXSTRIDE(dst_stride)) as isize);
    }
    if lr_backup != 0 && (*(*f).frame_hdr).width[0] != (*(*f).frame_hdr).width[1] {
        while row + stripe_h <= row_h {
            let n_lines: i32 = 4 - (row + stripe_h + 1 == h) as i32;
            ((*(*f).dsp).b16.mc.resize).expect("non-null function pointer")(
                dst,
                dst_stride,
                src,
                src_stride,
                dst_w,
                n_lines,
                src_w,
                (*f).resize_step[ss_hor as usize],
                (*f).resize_start[ss_hor as usize],
                (*f).bitdepth_max,
            );
            row += stripe_h;
            stripe_h = 64 >> ss_ver;
            src = src.offset((stripe_h as isize * PXSTRIDE(src_stride)) as isize);
            dst = dst.offset((n_lines as isize * PXSTRIDE(dst_stride)) as isize);
            if n_lines == 3 {
                memcpy(
                    dst as *mut core::ffi::c_void,
                    &raw mut *dst.offset(-(PXSTRIDE as unsafe extern "C" fn(isize) -> isize)(
                        dst_stride,
                    ) as isize) as *mut pixel as *const core::ffi::c_void,
                    (dst_w << 1) as usize,
                );
                dst = dst.offset(PXSTRIDE(dst_stride) as isize);
            }
        }
    } else {
        while row + stripe_h <= row_h {
            let n_lines_0: i32 = 4 - (row + stripe_h + 1 == h) as i32;
            let mut i: i32 = 0;
            while i < 4 {
                memcpy(
                    dst as *mut core::ffi::c_void,
                    (if i == n_lines_0 {
                        &raw mut *dst.offset(-(PXSTRIDE as unsafe extern "C" fn(isize) -> isize)(
                            dst_stride,
                        ) as isize) as *mut pixel as *const pixel
                    } else {
                        src
                    }) as *const core::ffi::c_void,
                    (src_w << 1) as usize,
                );
                dst = dst.offset(PXSTRIDE(dst_stride) as isize);
                src = src.offset(PXSTRIDE(src_stride) as isize);
                i += 1;
            }
            row += stripe_h;
            stripe_h = 64 >> ss_ver;
            src = src.offset(((stripe_h - 4) as isize * PXSTRIDE(src_stride)) as isize);
        }
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_copy_lpf_16bpc")]
pub unsafe extern "C" fn dav1d_copy_lpf_16bpc(
    f: *mut Dav1dFrameContext,
    mut src: *const *mut pixel,
    sby: i32,
) {
    let have_tt: i32 = ((*(*f).c).n_tc > 1 as u32) as i32;
    let resize: i32 = ((*(*f).frame_hdr).width[0] != (*(*f).frame_hdr).width[1]) as i32;
    let offset: i32 = 8 * (sby != 0) as i32;
    let src_stride: *const isize = ((*f).cur.stride).as_mut_ptr();
    let lr_stride: *const isize = ((*f).sr_cur.p.stride).as_mut_ptr();
    let tt_off: i32 = have_tt * sby * (4 << (*(*f).seq_hdr).sb128 as i32);
    let dst: [*mut pixel; 3] = [
        ((*f).lf.lr_lpf_line[0].cast::<pixel>())
            .offset((tt_off as isize * PXSTRIDE(*lr_stride.offset(0))) as isize),
        ((*f).lf.lr_lpf_line[1].cast::<pixel>())
            .offset((tt_off as isize * PXSTRIDE(*lr_stride.offset(1))) as isize),
        ((*f).lf.lr_lpf_line[2].cast::<pixel>())
            .offset((tt_off as isize * PXSTRIDE(*lr_stride.offset(1))) as isize),
    ];
    let restore_planes: i32 = (*f).lf.restore_planes;
    if (*(*f).seq_hdr).cdef as i32 != 0 || restore_planes & LR_RESTORE_Y as i32 != 0 {
        let h: i32 = (*f).cur.p.h;
        let w: i32 = (*f).bw << 2;
        let row_h: i32 = imin((sby + 1) << 6 + (*(*f).seq_hdr).sb128 as i32, h - 1) as i32;
        let y_stripe: i32 = (sby << 6 + (*(*f).seq_hdr).sb128 as i32) - offset;
        if restore_planes & LR_RESTORE_Y as i32 != 0 || resize == 0 {
            backup_lpf(
                f,
                dst[0],
                *lr_stride.offset(0),
                (*src.offset(0))
                    .offset(-((offset as isize * PXSTRIDE(*src_stride.offset(0))) as isize)),
                *src_stride.offset(0),
                0,
                (*(*f).seq_hdr).sb128 as i32,
                y_stripe,
                row_h,
                w,
                h,
                0,
                1,
            );
        }
        if have_tt != 0 && resize != 0 {
            let cdef_off_y: isize = (sby * 4) as isize * PXSTRIDE(*src_stride.offset(0)) as isize;
            backup_lpf(
                f,
                ((*f).lf.cdef_lpf_line[0].cast::<pixel>()).offset(cdef_off_y as isize),
                *src_stride.offset(0),
                (*src.offset(0))
                    .offset(-((offset as isize * PXSTRIDE(*src_stride.offset(0))) as isize)),
                *src_stride.offset(0),
                0,
                (*(*f).seq_hdr).sb128 as i32,
                y_stripe,
                row_h,
                w,
                h,
                0,
                0,
            );
        }
    }
    if ((*(*f).seq_hdr).cdef as i32 != 0
        || restore_planes & (LR_RESTORE_U as i32 | LR_RESTORE_V as i32) != 0)
        && (*f).cur.p.layout as u32 != DAV1D_PIXEL_LAYOUT_I400 as i32 as u32
    {
        let ss_ver: i32 =
            ((*f).sr_cur.p.p.layout as u32 == DAV1D_PIXEL_LAYOUT_I420 as i32 as u32) as i32;
        let ss_hor: i32 =
            ((*f).sr_cur.p.p.layout as u32 != DAV1D_PIXEL_LAYOUT_I444 as i32 as u32) as i32;
        let h_0: i32 = (*f).cur.p.h + ss_ver >> ss_ver;
        let w_0: i32 = (*f).bw << 2 - ss_hor;
        let row_h_0: i32 = imin(
            (sby + 1) << 6 - ss_ver + (*(*f).seq_hdr).sb128 as i32,
            h_0 - 1,
        ) as i32;
        let offset_uv: i32 = offset >> ss_ver;
        let y_stripe_0: i32 = (sby << 6 - ss_ver + (*(*f).seq_hdr).sb128 as i32) - offset_uv;
        let cdef_off_uv: isize = (sby * 4) as isize * PXSTRIDE(*src_stride.offset(1)) as isize;
        if (*(*f).seq_hdr).cdef as i32 != 0 || restore_planes & LR_RESTORE_U as i32 != 0 {
            if restore_planes & LR_RESTORE_U as i32 != 0 || resize == 0 {
                backup_lpf(
                    f,
                    dst[1],
                    *lr_stride.offset(1),
                    (*src.offset(1))
                        .offset(-((offset_uv as isize * PXSTRIDE(*src_stride.offset(1))) as isize)),
                    *src_stride.offset(1),
                    ss_ver,
                    (*(*f).seq_hdr).sb128 as i32,
                    y_stripe_0,
                    row_h_0,
                    w_0,
                    h_0,
                    ss_hor,
                    1,
                );
            }
            if have_tt != 0 && resize != 0 {
                backup_lpf(
                    f,
                    ((*f).lf.cdef_lpf_line[1].cast::<pixel>()).offset(cdef_off_uv as isize),
                    *src_stride.offset(1),
                    (*src.offset(1))
                        .offset(-((offset_uv as isize * PXSTRIDE(*src_stride.offset(1))) as isize)),
                    *src_stride.offset(1),
                    ss_ver,
                    (*(*f).seq_hdr).sb128 as i32,
                    y_stripe_0,
                    row_h_0,
                    w_0,
                    h_0,
                    ss_hor,
                    0,
                );
            }
        }
        if (*(*f).seq_hdr).cdef as i32 != 0 || restore_planes & LR_RESTORE_V as i32 != 0 {
            if restore_planes & LR_RESTORE_V as i32 != 0 || resize == 0 {
                backup_lpf(
                    f,
                    dst[2],
                    *lr_stride.offset(1),
                    (*src.offset(2))
                        .offset(-((offset_uv as isize * PXSTRIDE(*src_stride.offset(1))) as isize)),
                    *src_stride.offset(1),
                    ss_ver,
                    (*(*f).seq_hdr).sb128 as i32,
                    y_stripe_0,
                    row_h_0,
                    w_0,
                    h_0,
                    ss_hor,
                    1,
                );
            }
            if have_tt != 0 && resize != 0 {
                backup_lpf(
                    f,
                    ((*f).lf.cdef_lpf_line[2].cast::<pixel>()).offset(cdef_off_uv as isize),
                    *src_stride.offset(1),
                    (*src.offset(2))
                        .offset(-((offset_uv as isize * PXSTRIDE(*src_stride.offset(1))) as isize)),
                    *src_stride.offset(1),
                    ss_ver,
                    (*(*f).seq_hdr).sb128 as i32,
                    y_stripe_0,
                    row_h_0,
                    w_0,
                    h_0,
                    ss_hor,
                    0,
                );
            }
        }
    }
}
#[inline]
unsafe extern "C" fn filter_plane_cols_y(
    f: *const Dav1dFrameContext,
    have_left: i32,
    mut lvl: *const [u8; 4],
    b4_stride: isize,
    mask: *const [[u16; 2]; 3],
    mut dst: *mut pixel,
    ls: isize,
    w: i32,
    starty4: i32,
    endy4: i32,
) {
    let dsp: *const Dav1dDSPContext = &raw const (*(*f).dsp).b16;
    let mut x: i32 = 0;
    while x < w {
        if !(have_left == 0 && x == 0) {
            let mut hmask: [u32; 4] = [0; 4];
            if starty4 == 0 {
                hmask[0] = (*mask.offset(x as isize))[0][0] as u32;
                hmask[1] = (*mask.offset(x as isize))[1][0] as u32;
                hmask[2] = (*mask.offset(x as isize))[2][0] as u32;
                if endy4 > 16 {
                    hmask[0] =
                        (hmask[0] as u32 | ((*mask.offset(x as isize))[0][1] as u32) << 16) as u32;
                    hmask[1] =
                        (hmask[1] as u32 | ((*mask.offset(x as isize))[1][1] as u32) << 16) as u32;
                    hmask[2] =
                        (hmask[2] as u32 | ((*mask.offset(x as isize))[2][1] as u32) << 16) as u32;
                }
            } else {
                hmask[0] = (*mask.offset(x as isize))[0][1] as u32;
                hmask[1] = (*mask.offset(x as isize))[1][1] as u32;
                hmask[2] = (*mask.offset(x as isize))[2][1] as u32;
            }
            hmask[3] = 0 as u32;
            ((*dsp).lf.loop_filter_sb[0][0]).expect("non-null function pointer")(
                &raw mut *dst.offset((x * 4) as isize),
                ls,
                hmask.as_mut_ptr(),
                &*(*lvl.offset(x as isize)).as_ptr().offset(0) as *const u8 as *const [u8; 4],
                b4_stride,
                &(*f).lf.lim_lut,
                endy4 - starty4,
                (*f).bitdepth_max,
            );
        }
        x += 1;
    }
}
#[inline]
unsafe extern "C" fn filter_plane_rows_y(
    f: *const Dav1dFrameContext,
    have_top: i32,
    mut lvl: *const [u8; 4],
    b4_stride: isize,
    mask: *const [[u16; 2]; 3],
    mut dst: *mut pixel,
    ls: isize,
    w: i32,
    starty4: i32,
    endy4: i32,
) {
    let dsp: *const Dav1dDSPContext = &raw const (*(*f).dsp).b16;
    let mut y: i32 = starty4;
    while y < endy4 {
        if !(have_top == 0 && y == 0) {
            let vmask: [u32; 4] = [
                (*mask.offset(y as isize))[0][0] as u32
                    | ((*mask.offset(y as isize))[0][1] as u32) << 16,
                (*mask.offset(y as isize))[1][0] as u32
                    | ((*mask.offset(y as isize))[1][1] as u32) << 16,
                (*mask.offset(y as isize))[2][0] as u32
                    | ((*mask.offset(y as isize))[2][1] as u32) << 16,
                0 as u32,
            ];
            ((*dsp).lf.loop_filter_sb[0][1]).expect("non-null function pointer")(
                dst,
                ls,
                vmask.as_ptr(),
                &*(*lvl.offset(0)).as_ptr().offset(1) as *const u8 as *const [u8; 4],
                b4_stride,
                &(*f).lf.lim_lut,
                w,
                (*f).bitdepth_max,
            );
        }
        y += 1;
        dst = dst.offset((4 as isize * PXSTRIDE(ls)) as isize);
        lvl = lvl.offset(b4_stride as isize);
    }
}
#[inline]
unsafe extern "C" fn filter_plane_cols_uv(
    f: *const Dav1dFrameContext,
    have_left: i32,
    mut lvl: *const [u8; 4],
    b4_stride: isize,
    mask: *const [[u16; 2]; 2],
    u: *mut pixel,
    v: *mut pixel,
    ls: isize,
    w: i32,
    starty4: i32,
    endy4: i32,
    ss_ver: i32,
) {
    let dsp: *const Dav1dDSPContext = &raw const (*(*f).dsp).b16;
    let mut x: i32 = 0;
    while x < w {
        if !(have_left == 0 && x == 0) {
            let mut hmask: [u32; 3] = [0; 3];
            if starty4 == 0 {
                hmask[0] = (*mask.offset(x as isize))[0][0] as u32;
                hmask[1] = (*mask.offset(x as isize))[1][0] as u32;
                if endy4 > 16 >> ss_ver {
                    hmask[0] = (hmask[0] as u32
                        | ((*mask.offset(x as isize))[0][1] as u32) << (16 >> ss_ver))
                        as u32;
                    hmask[1] = (hmask[1] as u32
                        | ((*mask.offset(x as isize))[1][1] as u32) << (16 >> ss_ver))
                        as u32;
                }
            } else {
                hmask[0] = (*mask.offset(x as isize))[0][1] as u32;
                hmask[1] = (*mask.offset(x as isize))[1][1] as u32;
            }
            hmask[2] = 0 as u32;
            ((*dsp).lf.loop_filter_sb[1][0]).expect("non-null function pointer")(
                &raw mut *u.offset((x * 4) as isize),
                ls,
                hmask.as_mut_ptr(),
                &*(*lvl.offset(x as isize)).as_ptr().offset(2) as *const u8 as *const [u8; 4],
                b4_stride,
                &(*f).lf.lim_lut,
                endy4 - starty4,
                (*f).bitdepth_max,
            );
            ((*dsp).lf.loop_filter_sb[1][0]).expect("non-null function pointer")(
                &raw mut *v.offset((x * 4) as isize),
                ls,
                hmask.as_mut_ptr(),
                &*(*lvl.offset(x as isize)).as_ptr().offset(3) as *const u8 as *const [u8; 4],
                b4_stride,
                &(*f).lf.lim_lut,
                endy4 - starty4,
                (*f).bitdepth_max,
            );
        }
        x += 1;
    }
}
#[inline]
unsafe extern "C" fn filter_plane_rows_uv(
    f: *const Dav1dFrameContext,
    have_top: i32,
    mut lvl: *const [u8; 4],
    b4_stride: isize,
    mask: *const [[u16; 2]; 2],
    u: *mut pixel,
    v: *mut pixel,
    ls: isize,
    w: i32,
    starty4: i32,
    endy4: i32,
    ss_hor: i32,
) {
    let dsp: *const Dav1dDSPContext = &raw const (*(*f).dsp).b16;
    let mut off_l: isize = 0 as isize;
    let mut y: i32 = starty4;
    while y < endy4 {
        if !(have_top == 0 && y == 0) {
            let vmask: [u32; 3] = [
                (*mask.offset(y as isize))[0][0] as u32
                    | ((*mask.offset(y as isize))[0][1] as u32) << (16 >> ss_hor),
                (*mask.offset(y as isize))[1][0] as u32
                    | ((*mask.offset(y as isize))[1][1] as u32) << (16 >> ss_hor),
                0 as u32,
            ];
            ((*dsp).lf.loop_filter_sb[1][1]).expect("non-null function pointer")(
                &raw mut *u.offset(off_l as isize),
                ls,
                vmask.as_ptr(),
                &*(*lvl.offset(0)).as_ptr().offset(2) as *const u8 as *const [u8; 4],
                b4_stride,
                &(*f).lf.lim_lut,
                w,
                (*f).bitdepth_max,
            );
            ((*dsp).lf.loop_filter_sb[1][1]).expect("non-null function pointer")(
                &raw mut *v.offset(off_l as isize),
                ls,
                vmask.as_ptr(),
                &*(*lvl.offset(0)).as_ptr().offset(3) as *const u8 as *const [u8; 4],
                b4_stride,
                &(*f).lf.lim_lut,
                w,
                (*f).bitdepth_max,
            );
        }
        y += 1;
        off_l += 4 as isize * PXSTRIDE(ls);
        lvl = lvl.offset(b4_stride as isize);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_loopfilter_sbrow_cols_16bpc"
)]
pub unsafe extern "C" fn dav1d_loopfilter_sbrow_cols_16bpc(
    f: *const Dav1dFrameContext,
    mut p: *const *mut pixel,
    lflvl: *mut Av1Filter,
    mut sby: i32,
    start_of_tile_row: i32,
) {
    let mut x: i32 = 0;
    let mut have_left: i32 = 0;
    let is_sb64: i32 = ((*(*f).seq_hdr).sb128 == 0) as i32;
    let starty4: i32 = (sby & is_sb64) << 4;
    let sbsz: i32 = 32 >> is_sb64;
    let sbl2: i32 = 5 - is_sb64;
    let halign: i32 = (*f).bh + 31 & !(31);
    let ss_ver: i32 = ((*f).cur.p.layout as u32 == DAV1D_PIXEL_LAYOUT_I420 as i32 as u32) as i32;
    let ss_hor: i32 = ((*f).cur.p.layout as u32 != DAV1D_PIXEL_LAYOUT_I444 as i32 as u32) as i32;
    let vmask: i32 = 16 >> ss_ver;
    let hmask: i32 = 16 >> ss_hor;
    let vmax: u32 = (1 as u32) << vmask;
    let hmax: u32 = (1 as u32) << hmask;
    let endy4: u32 = (starty4 + imin((*f).h4 - sby * sbsz, sbsz)) as u32;
    let uv_endy4: u32 = endy4.wrapping_add(ss_ver as u32) >> ss_ver;
    let mut lpf_y: *const u8 = &raw mut *(*((*f).lf.tx_lpf_right_edge).as_ptr().offset(0))
        .offset((sby << sbl2) as isize) as *mut u8;
    let mut lpf_uv: *const u8 = &raw mut *(*((*f).lf.tx_lpf_right_edge).as_ptr().offset(1))
        .offset((sby << sbl2 - ss_ver) as isize) as *mut u8;
    let mut tile_col: i32 = 1;
    loop {
        x = (*(*f).frame_hdr).tiling.col_start_sb[tile_col as usize] as i32;
        if x << sbl2 >= (*f).bw {
            break;
        }
        let bx4: i32 = if x & is_sb64 != 0 { 16 } else { 0 };
        let cbx4: i32 = bx4 >> ss_hor;
        x >>= is_sb64;
        let y_hmask: *mut [u16; 2] =
            ((*lflvl.offset(x as isize)).filter_y[0][bx4 as usize]).as_mut_ptr() as *mut [u16; 2];
        let mut y: u32 = starty4 as u32;
        let mut mask: u32 = (1 << y) as u32;
        while y < endy4 {
            let sidx: i32 = (mask >= 0x10000 as u32) as i32;
            let smask: u32 = mask >> (sidx << 4);
            let idx: i32 = 2 * ((*y_hmask.offset(2))[sidx as usize] as u32 & smask != 0) as i32
                + ((*y_hmask.offset(1))[sidx as usize] as u32 & smask != 0) as i32;
            let fresh0 = &raw mut (*y_hmask.offset(2))[sidx as usize];
            *fresh0 = (*fresh0 as u32 & !smask) as u16;
            let fresh1 = &raw mut (*y_hmask.offset(1))[sidx as usize];
            *fresh1 = (*fresh1 as u32 & !smask) as u16;
            let fresh2 = &raw mut (*y_hmask.offset(0))[sidx as usize];
            *fresh2 = (*fresh2 as u32 & !smask) as u16;
            let fresh3 = &raw mut (*y_hmask.offset(imin(
                idx,
                *lpf_y.offset(y.wrapping_sub(starty4 as u32) as isize) as i32,
            ) as isize))[sidx as usize];
            *fresh3 = (*fresh3 as u32 | smask) as u16;
            y = y.wrapping_add(1);
            mask <<= 1;
        }
        if (*f).cur.p.layout as u32 != DAV1D_PIXEL_LAYOUT_I400 as i32 as u32 {
            let uv_hmask: *mut [u16; 2] = ((*lflvl.offset(x as isize)).filter_uv[0][cbx4 as usize])
                .as_mut_ptr() as *mut [u16; 2];
            let mut y_0: u32 = (starty4 >> ss_ver) as u32;
            let mut uv_mask: u32 = (1 << y_0) as u32;
            while y_0 < uv_endy4 {
                let sidx_0: i32 = (uv_mask >= vmax) as i32;
                let smask_0: u32 = uv_mask >> (sidx_0 << 4 - ss_ver);
                let idx_0: i32 =
                    ((*uv_hmask.offset(1))[sidx_0 as usize] as u32 & smask_0 != 0) as i32;
                let fresh4 = &raw mut (*uv_hmask.offset(1))[sidx_0 as usize];
                *fresh4 = (*fresh4 as u32 & !smask_0) as u16;
                let fresh5 = &raw mut (*uv_hmask.offset(0))[sidx_0 as usize];
                *fresh5 = (*fresh5 as u32 & !smask_0) as u16;
                let fresh6 = &raw mut (*uv_hmask.offset(imin(
                    idx_0,
                    *lpf_uv.offset(y_0.wrapping_sub((starty4 >> ss_ver) as u32) as isize) as i32,
                ) as isize))[sidx_0 as usize];
                *fresh6 = (*fresh6 as u32 | smask_0) as u16;
                y_0 = y_0.wrapping_add(1);
                uv_mask <<= 1;
            }
        }
        lpf_y = lpf_y.offset(halign as isize);
        lpf_uv = lpf_uv.offset((halign >> ss_ver) as isize);
        tile_col += 1;
    }
    if start_of_tile_row != 0 {
        let mut a: *const BlockContext = 0 as *const BlockContext;
        x = 0;
        a = &raw mut *((*f).a).offset(((*f).sb128w * (start_of_tile_row - 1)) as isize)
            as *mut BlockContext;
        while x < (*f).sb128w {
            let y_vmask: *mut [u16; 2] = ((*lflvl.offset(x as isize)).filter_y[1][starty4 as usize])
                .as_mut_ptr() as *mut [u16; 2];
            let w: u32 = imin(32, (*f).w4 - (x << 5)) as u32;
            let mut mask_0: u32 = 1 as u32;
            let mut i: u32 = 0 as u32;
            while i < w {
                let sidx_1: i32 = (mask_0 >= 0x10000 as u32) as i32;
                let smask_1: u32 = mask_0 >> (sidx_1 << 4);
                let idx_1: i32 = 2
                    * ((*y_vmask.offset(2))[sidx_1 as usize] as u32 & smask_1 != 0) as i32
                    + ((*y_vmask.offset(1))[sidx_1 as usize] as u32 & smask_1 != 0) as i32;
                let fresh7 = &raw mut (*y_vmask.offset(2))[sidx_1 as usize];
                *fresh7 = (*fresh7 as u32 & !smask_1) as u16;
                let fresh8 = &raw mut (*y_vmask.offset(1))[sidx_1 as usize];
                *fresh8 = (*fresh8 as u32 & !smask_1) as u16;
                let fresh9 = &raw mut (*y_vmask.offset(0))[sidx_1 as usize];
                *fresh9 = (*fresh9 as u32 & !smask_1) as u16;
                let fresh10 = &raw mut (*y_vmask
                    .offset(imin(idx_1, (*a).tx_lpf_y[i as usize] as i32) as isize))
                    [sidx_1 as usize];
                *fresh10 = (*fresh10 as u32 | smask_1) as u16;
                mask_0 <<= 1;
                i = i.wrapping_add(1);
            }
            if (*f).cur.p.layout as u32 != DAV1D_PIXEL_LAYOUT_I400 as i32 as u32 {
                let cw: u32 = w.wrapping_add(ss_hor as u32) >> ss_hor;
                let uv_vmask: *mut [u16; 2] = ((*lflvl.offset(x as isize)).filter_uv[1]
                    [(starty4 >> ss_ver) as usize])
                    .as_mut_ptr() as *mut [u16; 2];
                let mut uv_mask_0: u32 = 1 as u32;
                let mut i_0: u32 = 0 as u32;
                while i_0 < cw {
                    let sidx_2: i32 = (uv_mask_0 >= hmax) as i32;
                    let smask_2: u32 = uv_mask_0 >> (sidx_2 << 4 - ss_hor);
                    let idx_2: i32 =
                        ((*uv_vmask.offset(1))[sidx_2 as usize] as u32 & smask_2 != 0) as i32;
                    let fresh11 = &raw mut (*uv_vmask.offset(1))[sidx_2 as usize];
                    *fresh11 = (*fresh11 as u32 & !smask_2) as u16;
                    let fresh12 = &raw mut (*uv_vmask.offset(0))[sidx_2 as usize];
                    *fresh12 = (*fresh12 as u32 & !smask_2) as u16;
                    let fresh13 = &raw mut (*uv_vmask
                        .offset(imin(idx_2, (*a).tx_lpf_uv[i_0 as usize] as i32) as isize))
                        [sidx_2 as usize];
                    *fresh13 = (*fresh13 as u32 | smask_2) as u16;
                    uv_mask_0 <<= 1;
                    i_0 = i_0.wrapping_add(1);
                }
            }
            x += 1;
            a = a.offset(1);
        }
    }
    let mut ptr: *mut pixel = 0 as *mut pixel;
    let mut level_ptr: *mut [u8; 4] =
        ((*f).lf.level).offset(((*f).b4_stride * sby as isize * sbsz as isize) as isize);
    ptr = *p.offset(0);
    have_left = 0;
    x = 0;
    while x < (*f).sb128w {
        filter_plane_cols_y(
            f,
            have_left,
            level_ptr as *const [u8; 4],
            (*f).b4_stride,
            ((*lflvl.offset(x as isize)).filter_y[0]).as_mut_ptr() as *const [[u16; 2]; 3],
            ptr,
            (*f).cur.stride[0],
            imin(32, (*f).w4 - x * 32),
            starty4,
            endy4 as i32,
        );
        x += 1;
        have_left = 1;
        ptr = ptr.offset(128);
        level_ptr = level_ptr.offset(32);
    }
    if (*(*f).frame_hdr).loopfilter.level_u == 0 && (*(*f).frame_hdr).loopfilter.level_v == 0 {
        return;
    }
    let mut uv_off: isize = 0;
    level_ptr = ((*f).lf.level).offset(((*f).b4_stride * (sby * sbsz >> ss_ver) as isize) as isize);
    uv_off = 0 as isize;
    have_left = 0;
    x = 0;
    while x < (*f).sb128w {
        filter_plane_cols_uv(
            f,
            have_left,
            level_ptr as *const [u8; 4],
            (*f).b4_stride,
            ((*lflvl.offset(x as isize)).filter_uv[0]).as_mut_ptr() as *const [[u16; 2]; 2],
            &raw mut *(*p.offset(1)).offset(uv_off as isize),
            &raw mut *(*p.offset(2)).offset(uv_off as isize),
            (*f).cur.stride[1],
            imin(32, (*f).w4 - x * 32) + ss_hor >> ss_hor,
            starty4 >> ss_ver,
            uv_endy4 as i32,
            ss_ver,
        );
        x += 1;
        have_left = 1;
        uv_off += (128 >> ss_hor) as isize;
        level_ptr = level_ptr.offset((32 >> ss_hor) as isize);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_loopfilter_sbrow_rows_16bpc"
)]
pub unsafe extern "C" fn dav1d_loopfilter_sbrow_rows_16bpc(
    f: *const Dav1dFrameContext,
    mut p: *const *mut pixel,
    lflvl: *mut Av1Filter,
    mut sby: i32,
) {
    let mut x: i32 = 0;
    let have_top: i32 = (sby > 0) as i32;
    let is_sb64: i32 = ((*(*f).seq_hdr).sb128 == 0) as i32;
    let starty4: i32 = (sby & is_sb64) << 4;
    let sbsz: i32 = 32 >> is_sb64;
    let ss_ver: i32 = ((*f).cur.p.layout as u32 == DAV1D_PIXEL_LAYOUT_I420 as i32 as u32) as i32;
    let ss_hor: i32 = ((*f).cur.p.layout as u32 != DAV1D_PIXEL_LAYOUT_I444 as i32 as u32) as i32;
    let endy4: u32 = (starty4 + imin((*f).h4 - sby * sbsz, sbsz)) as u32;
    let uv_endy4: u32 = endy4.wrapping_add(ss_ver as u32) >> ss_ver;
    let mut ptr: *mut pixel = 0 as *mut pixel;
    let mut level_ptr: *mut [u8; 4] =
        ((*f).lf.level).offset(((*f).b4_stride * sby as isize * sbsz as isize) as isize);
    ptr = *p.offset(0);
    x = 0;
    while x < (*f).sb128w {
        filter_plane_rows_y(
            f,
            have_top,
            level_ptr as *const [u8; 4],
            (*f).b4_stride,
            ((*lflvl.offset(x as isize)).filter_y[1]).as_mut_ptr() as *const [[u16; 2]; 3],
            ptr,
            (*f).cur.stride[0],
            imin(32, (*f).w4 - x * 32),
            starty4,
            endy4 as i32,
        );
        x += 1;
        ptr = ptr.offset(128);
        level_ptr = level_ptr.offset(32);
    }
    if (*(*f).frame_hdr).loopfilter.level_u == 0 && (*(*f).frame_hdr).loopfilter.level_v == 0 {
        return;
    }
    let mut uv_off: isize = 0;
    level_ptr = ((*f).lf.level).offset(((*f).b4_stride * (sby * sbsz >> ss_ver) as isize) as isize);
    uv_off = 0 as isize;
    x = 0;
    while x < (*f).sb128w {
        filter_plane_rows_uv(
            f,
            have_top,
            level_ptr as *const [u8; 4],
            (*f).b4_stride,
            ((*lflvl.offset(x as isize)).filter_uv[1]).as_mut_ptr() as *const [[u16; 2]; 2],
            &raw mut *(*p.offset(1)).offset(uv_off as isize),
            &raw mut *(*p.offset(2)).offset(uv_off as isize),
            (*f).cur.stride[1],
            imin(32, (*f).w4 - x * 32) + ss_hor >> ss_hor,
            starty4 >> ss_ver,
            uv_endy4 as i32,
            ss_hor,
        );
        x += 1;
        uv_off += (128 >> ss_hor) as isize;
        level_ptr = level_ptr.offset((32 >> ss_hor) as isize);
    }
}
