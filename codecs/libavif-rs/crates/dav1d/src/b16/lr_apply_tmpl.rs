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

// Mechanically translated from upstream/dav1d/src/lr_apply_tmpl.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use super::types::*;
use crate::common::tables::dav1d_sgr_params;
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
unsafe extern "C" fn lr_stripe(
    f: *const Dav1dFrameContext,
    mut p: *mut pixel,
    mut left: *const [pixel; 4],
    mut x: i32,
    mut y: i32,
    plane: i32,
    unit_w: i32,
    row_h: i32,
    lr: *const Av1RestorationUnit,
    mut edges: LrEdgeFlags,
) {
    let dsp: *const Dav1dDSPContext = &raw const (*(*f).dsp).b16;
    let chroma: i32 = (plane != 0) as i32;
    let ss_ver: i32 =
        chroma & ((*f).sr_cur.p.p.layout as u32 == DAV1D_PIXEL_LAYOUT_I420 as i32 as u32) as i32;
    let stride: isize = (*f).sr_cur.p.stride[chroma as usize];
    let sby: i32 =
        y + (if y != 0 { 8 << ss_ver } else { 0 }) >> 6 - ss_ver + (*(*f).seq_hdr).sb128 as i32;
    let have_tt: i32 = ((*(*f).c).n_tc > 1 as u32) as i32;
    let mut lpf: *const pixel = ((*f).lf.lr_lpf_line[plane as usize].cast::<pixel>())
        .offset(
            ((have_tt * (sby * (4 << (*(*f).seq_hdr).sb128 as i32) - 4)) as isize
                * PXSTRIDE(stride)) as isize,
        )
        .offset(x as isize);
    let mut stripe_h: i32 = imin(64 - 8 * (y == 0) as i32 >> ss_ver, row_h - y);
    let mut lr_fn: looprestorationfilter_fn = None;
    let mut params: LooprestorationParams = LooprestorationParams {
        filter: [[0; 8]; 2],
    };
    if (*lr).type_0 as i32 == DAV1D_RESTORATION_WIENER as i32 {
        let filter: *mut [i16; 8] = (params.filter).as_mut_ptr() as *mut [i16; 8];
        let fresh0 = &raw mut (*filter.offset(0))[6];
        *fresh0 = (*lr).filter_h[0] as i16;
        (*filter.offset(0))[0] = *fresh0;
        let fresh1 = &raw mut (*filter.offset(0))[5];
        *fresh1 = (*lr).filter_h[1] as i16;
        (*filter.offset(0))[1] = *fresh1;
        let fresh2 = &raw mut (*filter.offset(0))[4];
        *fresh2 = (*lr).filter_h[2] as i16;
        (*filter.offset(0))[2] = *fresh2;
        (*filter.offset(0))[3] = (-((*filter.offset(0))[0] as i32
            + (*filter.offset(0))[1] as i32
            + (*filter.offset(0))[2] as i32)
            * 2) as i16;
        let fresh3 = &raw mut (*filter.offset(0))[3];
        *fresh3 = (*fresh3 as i32 + 128) as i16;
        let fresh4 = &raw mut (*filter.offset(1))[6];
        *fresh4 = (*lr).filter_v[0] as i16;
        (*filter.offset(1))[0] = *fresh4;
        let fresh5 = &raw mut (*filter.offset(1))[5];
        *fresh5 = (*lr).filter_v[1] as i16;
        (*filter.offset(1))[1] = *fresh5;
        let fresh6 = &raw mut (*filter.offset(1))[4];
        *fresh6 = (*lr).filter_v[2] as i16;
        (*filter.offset(1))[2] = *fresh6;
        (*filter.offset(1))[3] = (128
            - ((*filter.offset(1))[0] as i32
                + (*filter.offset(1 as isize))[1] as i32
                + (*filter.offset(1 as isize))[2] as i32)
                * 2) as i16;
        lr_fn = (*dsp).lr.wiener
            [((*filter.offset(0))[0] as i32 | (*filter.offset(1))[0] as i32 == 0) as i32 as usize];
    } else {
        if !((*lr).type_0 as i32 >= DAV1D_RESTORATION_SGRPROJ as i32) as i32 as core::ffi::c_long
            != 0
        {
            crate::platform::assertion(
                (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(*b"lr_stripe\0"))
                    .as_ptr(),
                b"lr_apply_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
                74,
                b"lr->type >= DAV1D_RESTORATION_SGRPROJ\0" as *const u8 as *const core::ffi::c_char,
            );
        } else {
        };
        let sgr_idx: i32 = (*lr).type_0 as i32 - DAV1D_RESTORATION_SGRPROJ as i32 as i32;
        let sgr_params: *const u16 = (dav1d_sgr_params.0[sgr_idx as usize]).as_ptr();
        params.sgr.s0 = *sgr_params.offset(0) as u32;
        params.sgr.s1 = *sgr_params.offset(1) as u32;
        params.sgr.w0 = (*lr).sgr_weights[0] as i16;
        params.sgr.w1 = (128 - ((*lr).sgr_weights[0] as i32 + (*lr).sgr_weights[1] as i32)) as i16;
        lr_fn = (*dsp).lr.sgr[((*sgr_params.offset(0) != 0) as i32
            + (*sgr_params.offset(1) != 0) as i32 * 2
            - 1) as usize];
    }
    while y + stripe_h <= row_h {
        edges = ::core::mem::transmute::<u32, LrEdgeFlags>(
            edges as u32
                ^ (-((sby + 1 != (*f).sbh || y + stripe_h != row_h) as i32) as u32 ^ edges as u32)
                    & LR_HAVE_BOTTOM as i32 as u32,
        );
        lr_fn.expect("non-null function pointer")(
            p,
            stride,
            left as const_left_pixel_row,
            lpf,
            unit_w,
            stripe_h,
            &raw mut params,
            edges,
            (*f).bitdepth_max,
        );
        left = left.offset(stripe_h as isize);
        y += stripe_h;
        p = p.offset((stripe_h as isize * PXSTRIDE(stride)) as isize);
        edges =
            ::core::mem::transmute::<u32, LrEdgeFlags>(edges as u32 | LR_HAVE_TOP as i32 as u32);
        stripe_h = imin(64 >> ss_ver, row_h - y);
        if stripe_h == 0 {
            break;
        }
        lpf = lpf.offset((4 as isize * PXSTRIDE(stride)) as isize);
    }
}
unsafe extern "C" fn backup4xU(
    mut dst: *mut [pixel; 4],
    mut src: *const pixel,
    src_stride: isize,
    mut u: i32,
) {
    while u > 0 {
        memcpy(
            dst as *mut core::ffi::c_void,
            src as *const core::ffi::c_void,
            (4 << 1) as usize,
        );
        u -= 1;
        dst = dst.offset(1);
        src = src.offset(PXSTRIDE(src_stride) as isize);
    }
}
unsafe extern "C" fn lr_sbrow(
    f: *const Dav1dFrameContext,
    mut p: *mut pixel,
    y: i32,
    w: i32,
    h: i32,
    row_h: i32,
    plane: i32,
) {
    let chroma: i32 = (plane != 0) as i32;
    let ss_ver: i32 =
        chroma & ((*f).sr_cur.p.p.layout as u32 == DAV1D_PIXEL_LAYOUT_I420 as i32 as u32) as i32;
    let ss_hor: i32 =
        chroma & ((*f).sr_cur.p.p.layout as u32 != DAV1D_PIXEL_LAYOUT_I444 as i32 as u32) as i32;
    let p_stride: isize = (*f).sr_cur.p.stride[chroma as usize];
    let unit_size_log2: i32 =
        (*(*f).frame_hdr).restoration.unit_size[(plane != 0) as i32 as usize] as i32;
    let unit_size: i32 = 1 << unit_size_log2;
    let half_unit_size: i32 = unit_size >> 1;
    let max_unit_size: i32 = unit_size + half_unit_size;
    let row_y: i32 = y + (8 >> ss_ver) * (y != 0) as i32;
    let shift_hor: i32 = 7 - ss_hor;
    let mut pre_lr_border: crate::platform::Aligned16<[[[pixel; 4]; 136]; 2]> =
        crate::platform::Aligned16([[[0; 4]; 136]; 2]);
    let mut lr: [*const Av1RestorationUnit; 2] = [0 as *const Av1RestorationUnit; 2];
    let mut edges: LrEdgeFlags =
        ((if y > 0 { LR_HAVE_TOP as i32 } else { 0 }) | LR_HAVE_RIGHT as i32) as LrEdgeFlags;
    let mut aligned_unit_pos: i32 = row_y & !(unit_size - 1);
    if aligned_unit_pos != 0 && aligned_unit_pos + half_unit_size > h {
        aligned_unit_pos -= unit_size;
    }
    aligned_unit_pos <<= ss_ver;
    let sb_idx: i32 = (aligned_unit_pos >> 7) * (*f).sr_sb128w;
    let unit_idx: i32 = (aligned_unit_pos >> 6 & 1) << 1;
    lr[0] = &raw mut *(*((*((*f).lf.lr_mask).offset(sb_idx as isize)).lr)
        .as_mut_ptr()
        .offset(plane as isize))
    .as_mut_ptr()
    .offset(unit_idx as isize) as *mut Av1RestorationUnit;
    let mut restore: i32 = ((*lr[0]).type_0 as i32 != DAV1D_RESTORATION_NONE as i32) as i32;
    let mut x: i32 = 0;
    let mut bit: i32 = 0;
    let backup_h: i32 = row_h - y;
    while x + max_unit_size <= w {
        let next_x: i32 = x + unit_size;
        let next_u_idx: i32 = unit_idx + (next_x >> shift_hor - 1 & 1);
        lr[(bit == 0) as i32 as usize] =
            &raw mut *(*((*((*f).lf.lr_mask).offset((sb_idx + (next_x >> shift_hor)) as isize)).lr)
                .as_mut_ptr()
                .offset(plane as isize))
            .as_mut_ptr()
            .offset(next_u_idx as isize) as *mut Av1RestorationUnit;
        let restore_next: i32 = ((*lr[(bit == 0) as i32 as usize]).type_0 as i32
            != DAV1D_RESTORATION_NONE as i32) as i32;
        if restore_next != 0 {
            backup4xU(
                (pre_lr_border.0[bit as usize]).as_mut_ptr() as *mut [pixel; 4],
                p.offset(unit_size as isize).offset(-(4 as isize)),
                p_stride,
                backup_h,
            );
        }
        if restore != 0 {
            lr_stripe(
                f,
                p,
                (pre_lr_border.0[(bit == 0) as i32 as usize]).as_mut_ptr() as *const [pixel; 4],
                x,
                y,
                plane,
                unit_size,
                row_h,
                lr[bit as usize],
                edges,
            );
        }
        x = next_x;
        restore = restore_next;
        p = p.offset(unit_size as isize);
        edges =
            ::core::mem::transmute::<u32, LrEdgeFlags>(edges as u32 | LR_HAVE_LEFT as i32 as u32);
        bit ^= 1;
    }
    if restore != 0 {
        edges = ::core::mem::transmute::<u32, LrEdgeFlags>(
            edges as u32 & !(LR_HAVE_RIGHT as i32) as u32,
        );
        let unit_w: i32 = w - x;
        lr_stripe(
            f,
            p,
            (pre_lr_border.0[(bit == 0) as i32 as usize]).as_mut_ptr() as *const [pixel; 4],
            x,
            y,
            plane,
            unit_w,
            row_h,
            lr[bit as usize],
            edges,
        );
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_lr_sbrow_16bpc")]
pub unsafe extern "C" fn dav1d_lr_sbrow_16bpc(
    f: *mut Dav1dFrameContext,
    mut dst: *const *mut pixel,
    sby: i32,
) {
    let offset_y: i32 = 8 * (sby != 0) as i32;
    let dst_stride: *const isize = ((*f).sr_cur.p.stride).as_mut_ptr();
    let restore_planes: i32 = (*f).lf.restore_planes;
    let sb128: i32 = (*(*f).seq_hdr).sb128 as i32;
    let not_last: i32 = ((sby + 1) < (*f).sbh) as i32;
    if restore_planes & LR_RESTORE_Y as i32 != 0 {
        let h: i32 = (*f).sr_cur.p.p.h;
        let w: i32 = (*f).sr_cur.p.p.w;
        let next_row_y: i32 = (sby + 1) << 6 + sb128;
        let row_h: i32 = imin(next_row_y - 8 * not_last, h) as i32;
        let y_stripe: i32 = (sby << 6 + sb128) - offset_y;
        lr_sbrow(
            f,
            (*dst.offset(0))
                .offset(-((offset_y as isize * PXSTRIDE(*dst_stride.offset(0))) as isize)),
            y_stripe,
            w,
            h,
            row_h,
            0,
        );
    }
    if restore_planes & (LR_RESTORE_U as i32 | LR_RESTORE_V as i32) != 0 {
        let ss_ver: i32 =
            ((*f).sr_cur.p.p.layout as u32 == DAV1D_PIXEL_LAYOUT_I420 as i32 as u32) as i32;
        let ss_hor: i32 =
            ((*f).sr_cur.p.p.layout as u32 != DAV1D_PIXEL_LAYOUT_I444 as i32 as u32) as i32;
        let h_0: i32 = (*f).sr_cur.p.p.h + ss_ver >> ss_ver;
        let w_0: i32 = (*f).sr_cur.p.p.w + ss_hor >> ss_hor;
        let next_row_y_0: i32 = (sby + 1) << 6 - ss_ver + sb128;
        let row_h_0: i32 = imin(next_row_y_0 - (8 >> ss_ver) * not_last, h_0) as i32;
        let offset_uv: i32 = offset_y >> ss_ver;
        let y_stripe_0: i32 = (sby << 6 - ss_ver + sb128) - offset_uv;
        if restore_planes & LR_RESTORE_U as i32 != 0 {
            lr_sbrow(
                f,
                (*dst.offset(1))
                    .offset(-((offset_uv as isize * PXSTRIDE(*dst_stride.offset(1))) as isize)),
                y_stripe_0,
                w_0,
                h_0,
                row_h_0,
                1,
            );
        }
        if restore_planes & LR_RESTORE_V as i32 != 0 {
            lr_sbrow(
                f,
                (*dst.offset(2))
                    .offset(-((offset_uv as isize * PXSTRIDE(*dst_stride.offset(1))) as isize)),
                y_stripe_0,
                w_0,
                h_0,
                row_h_0,
                2,
            );
        }
    }
}
