/*
 * Copyright © 2018, Niklas Haas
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

// Mechanically translated from upstream/dav1d/src/fg_apply_tmpl.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use super::types::*;
use crate::types::*;
use libc::{memcpy, memset};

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
unsafe extern "C" fn generate_scaling(
    bitdepth: i32,
    mut points: *const [u8; 2],
    num: i32,
    mut scaling: *mut u8,
) {
    if !(bitdepth > 8) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"generate_scaling\0"))
                .as_ptr(),
            b"fg_apply_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
            49,
            b"bitdepth > 8\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    let shift_x: i32 = bitdepth - 8;
    let scaling_size: i32 = 1 << bitdepth;
    if num == 0 {
        memset(scaling as *mut core::ffi::c_void, 0, scaling_size as usize);
        return;
    }
    memset(
        scaling as *mut core::ffi::c_void,
        (*points.offset(0))[1] as i32,
        (((*points.offset(0))[0] as i32) << shift_x) as usize,
    );
    let mut i: i32 = 0;
    while i < num - 1 {
        let bx: i32 = (*points.offset(i as isize))[0] as i32;
        let by: i32 = (*points.offset(i as isize))[1] as i32;
        let ex: i32 = (*points.offset((i + 1) as isize))[0] as i32;
        let ey: i32 = (*points.offset((i + 1) as isize))[1] as i32;
        let dx: i32 = ex - bx;
        let dy: i32 = ey - by;
        if !(dx > 0) as i32 as core::ffi::c_long != 0 {
            crate::platform::assertion(
                (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                    *b"generate_scaling\0",
                ))
                .as_ptr(),
                b"fg_apply_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
                70,
                b"dx > 0\0" as *const u8 as *const core::ffi::c_char,
            );
        } else {
        };
        let delta: i32 = dy * ((0x10000 + (dx >> 1)) / dx);
        let mut x: i32 = 0;
        let mut d: i32 = 0x8000;
        while x < dx {
            *scaling.offset((bx + x << shift_x) as isize) = (by + (d >> 16)) as u8;
            d += delta;
            x += 1;
        }
        i += 1;
    }
    let n: i32 = ((*points.offset((num - 1) as isize))[0] as i32) << shift_x;
    memset(
        &raw mut *scaling.offset(n as isize) as *mut u8 as *mut core::ffi::c_void,
        (*points.offset((num - 1) as isize))[1] as i32,
        (scaling_size - n) as usize,
    );
    let pad: i32 = 1 << shift_x;
    let rnd: i32 = pad >> 1;
    let mut i_0: i32 = 0;
    while i_0 < num - 1 {
        let bx_0: i32 = ((*points.offset(i_0 as isize))[0] as i32) << shift_x;
        let ex_0: i32 = ((*points.offset((i_0 + 1) as isize))[0] as i32) << shift_x;
        let dx_0: i32 = ex_0 - bx_0;
        let mut x_0: i32 = 0;
        while x_0 < dx_0 {
            let range: i32 = *scaling.offset((bx_0 + x_0 + pad) as isize) as i32
                - *scaling.offset((bx_0 + x_0) as isize) as i32;
            let mut n_0: i32 = 1;
            let mut r: i32 = rnd;
            while n_0 < pad {
                r += range;
                *scaling.offset((bx_0 + x_0 + n_0) as isize) =
                    (*scaling.offset((bx_0 + x_0) as isize) as i32 + (r >> shift_x)) as u8;
                n_0 += 1;
            }
            x_0 += pad;
        }
        i_0 += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_prep_grain_16bpc"
)]
pub unsafe extern "C" fn dav1d_prep_grain_16bpc(
    dsp: *const Dav1dFilmGrainDSPContext,
    out: *mut Dav1dPicture,
    in_0: *const Dav1dPicture,
    mut scaling: *mut [u8; 4096],
    mut grain_lut: *mut [[entry; 82]; 74],
) {
    let data: *const Dav1dFilmGrainData = &raw mut (*(*out).frame_hdr).film_grain.data;
    let bitdepth_max: i32 = (1 << (*out).p.bpc) - 1;
    ((*dsp).generate_grain_y).expect("non-null function pointer")(
        (*grain_lut.offset(0)).as_mut_ptr(),
        data,
        bitdepth_max,
    );
    if (*data).num_uv_points[0] != 0 || (*data).chroma_scaling_from_luma != 0 {
        ((*dsp).generate_grain_uv[((*in_0).p.layout as u32).wrapping_sub(1 as u32) as usize])
            .expect("non-null function pointer")(
            (*grain_lut.offset(1)).as_mut_ptr(),
            (*grain_lut.offset(0)).as_mut_ptr() as *const [entry; 82],
            data,
            0 as isize,
            bitdepth_max,
        );
    }
    if (*data).num_uv_points[1] != 0 || (*data).chroma_scaling_from_luma != 0 {
        ((*dsp).generate_grain_uv[((*in_0).p.layout as u32).wrapping_sub(1 as u32) as usize])
            .expect("non-null function pointer")(
            (*grain_lut.offset(2)).as_mut_ptr(),
            (*grain_lut.offset(0)).as_mut_ptr() as *const [entry; 82],
            data,
            1 as isize,
            bitdepth_max,
        );
    }
    if (*data).num_y_points != 0 || (*data).chroma_scaling_from_luma != 0 {
        generate_scaling(
            (*in_0).p.bpc,
            ((*data).y_points).as_ptr() as *const [u8; 2],
            (*data).num_y_points,
            (*scaling.offset(0)).as_mut_ptr(),
        );
    }
    if (*data).num_uv_points[0] != 0 {
        generate_scaling(
            (*in_0).p.bpc,
            ((*data).uv_points[0]).as_ptr() as *const [u8; 2],
            (*data).num_uv_points[0],
            (*scaling.offset(1)).as_mut_ptr(),
        );
    }
    if (*data).num_uv_points[1] != 0 {
        generate_scaling(
            (*in_0).p.bpc,
            ((*data).uv_points[1]).as_ptr() as *const [u8; 2],
            (*data).num_uv_points[1],
            (*scaling.offset(2)).as_mut_ptr(),
        );
    }
    if !((*out).stride[0] == (*in_0).stride[0]) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"dav1d_prep_grain_16bpc\0",
            ))
            .as_ptr(),
            b"fg_apply_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
            129,
            b"out->stride[0] == in->stride[0]\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    if (*data).num_y_points == 0 {
        let stride: isize = (*out).stride[0];
        let sz: isize = (*out).p.h as isize * stride;
        if sz < 0 as isize {
            memcpy(
                ((*out).data[0] as *mut u8)
                    .offset(sz as isize)
                    .offset(-(stride as isize)) as *mut core::ffi::c_void,
                ((*in_0).data[0] as *mut u8)
                    .offset(sz as isize)
                    .offset(-(stride as isize)) as *const core::ffi::c_void,
                -sz as usize,
            );
        } else {
            memcpy((*out).data[0], (*in_0).data[0], sz as usize);
        }
    }
    if (*in_0).p.layout as u32 != DAV1D_PIXEL_LAYOUT_I400 as i32 as u32
        && (*data).chroma_scaling_from_luma == 0
    {
        if !((*out).stride[1] == (*in_0).stride[1]) as i32 as core::ffi::c_long != 0 {
            crate::platform::assertion(
                (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                    *b"dav1d_prep_grain_16bpc\0",
                ))
                .as_ptr(),
                b"fg_apply_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
                141,
                b"out->stride[1] == in->stride[1]\0" as *const u8 as *const core::ffi::c_char,
            );
        } else {
        };
        let ss_ver: i32 = ((*in_0).p.layout as u32 == DAV1D_PIXEL_LAYOUT_I420 as i32 as u32) as i32;
        let stride_0: isize = (*out).stride[1];
        let sz_0: isize = ((*out).p.h + ss_ver >> ss_ver) as isize * stride_0;
        if sz_0 < 0 as isize {
            if (*data).num_uv_points[0] == 0 {
                memcpy(
                    ((*out).data[1] as *mut u8)
                        .offset(sz_0 as isize)
                        .offset(-(stride_0 as isize)) as *mut core::ffi::c_void,
                    ((*in_0).data[1] as *mut u8)
                        .offset(sz_0 as isize)
                        .offset(-(stride_0 as isize))
                        as *const core::ffi::c_void,
                    -sz_0 as usize,
                );
            }
            if (*data).num_uv_points[1] == 0 {
                memcpy(
                    ((*out).data[2] as *mut u8)
                        .offset(sz_0 as isize)
                        .offset(-(stride_0 as isize)) as *mut core::ffi::c_void,
                    ((*in_0).data[2] as *mut u8)
                        .offset(sz_0 as isize)
                        .offset(-(stride_0 as isize))
                        as *const core::ffi::c_void,
                    -sz_0 as usize,
                );
            }
        } else {
            if (*data).num_uv_points[0] == 0 {
                memcpy((*out).data[1], (*in_0).data[1], sz_0 as usize);
            }
            if (*data).num_uv_points[1] == 0 {
                memcpy((*out).data[2], (*in_0).data[2], sz_0 as usize);
            }
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_apply_grain_row_16bpc"
)]
pub unsafe extern "C" fn dav1d_apply_grain_row_16bpc(
    dsp: *const Dav1dFilmGrainDSPContext,
    out: *mut Dav1dPicture,
    in_0: *const Dav1dPicture,
    mut scaling: *const [u8; 4096],
    mut grain_lut: *const [[entry; 82]; 74],
    row: i32,
) {
    let data: *const Dav1dFilmGrainData = &raw mut (*(*out).frame_hdr).film_grain.data;
    let ss_y: i32 = ((*in_0).p.layout as u32 == DAV1D_PIXEL_LAYOUT_I420 as i32 as u32) as i32;
    let ss_x: i32 = ((*in_0).p.layout as u32 != DAV1D_PIXEL_LAYOUT_I444 as i32 as u32) as i32;
    let cpw: i32 = (*out).p.w + ss_x >> ss_x;
    let is_id: i32 = ((*(*out).seq_hdr).mtrx as u32 == DAV1D_MC_IDENTITY as i32 as u32) as i32;
    let luma_src: *mut pixel = ((*in_0).data[0] as *mut pixel)
        .offset(((row * FG_BLOCK_SIZE) as isize * PXSTRIDE((*in_0).stride[0])) as isize);
    let bitdepth_max: i32 = (1 << (*out).p.bpc) - 1;
    if (*data).num_y_points != 0 {
        let bh: i32 = imin((*out).p.h - row * FG_BLOCK_SIZE, FG_BLOCK_SIZE) as i32;
        ((*dsp).fgy_32x32xn).expect("non-null function pointer")(
            ((*out).data[0] as *mut pixel)
                .offset(((row * FG_BLOCK_SIZE) as isize * PXSTRIDE((*out).stride[0])) as isize),
            luma_src,
            (*out).stride[0],
            data,
            (*out).p.w as usize,
            (*scaling.offset(0)).as_ptr(),
            (*grain_lut.offset(0)).as_ptr(),
            bh,
            row,
            bitdepth_max,
        );
    }
    if (*data).num_uv_points[0] == 0
        && (*data).num_uv_points[1] == 0
        && (*data).chroma_scaling_from_luma == 0
    {
        return;
    }
    let bh_0: i32 = imin((*out).p.h - row * FG_BLOCK_SIZE, FG_BLOCK_SIZE) as i32 + ss_y >> ss_y;
    if (*out).p.w & ss_x != 0 {
        let mut ptr: *mut pixel = luma_src;
        let mut y: i32 = 0;
        while y < bh_0 {
            *ptr.offset((*out).p.w as isize) = *ptr.offset(((*out).p.w - 1) as isize);
            ptr = ptr.offset((PXSTRIDE((*in_0).stride[0]) << ss_y) as isize);
            y += 1;
        }
    }
    let uv_off: isize =
        (row * FG_BLOCK_SIZE) as isize * PXSTRIDE((*out).stride[1]) as isize >> ss_y;
    if (*data).chroma_scaling_from_luma != 0 {
        let mut pl: i32 = 0;
        while pl < 2 {
            ((*dsp).fguv_32x32xn[((*in_0).p.layout as u32).wrapping_sub(1 as u32) as usize])
                .expect("non-null function pointer")(
                ((*out).data[(1 + pl) as usize] as *mut pixel).offset(uv_off as isize),
                ((*in_0).data[(1 + pl) as usize] as *const pixel).offset(uv_off as isize),
                (*in_0).stride[1],
                data,
                cpw as usize,
                (*scaling.offset(0)).as_ptr(),
                (*grain_lut.offset((1 + pl) as isize)).as_ptr(),
                bh_0,
                row,
                luma_src,
                (*in_0).stride[0],
                pl,
                is_id,
                bitdepth_max,
            );
            pl += 1;
        }
    } else {
        let mut pl_0: i32 = 0;
        while pl_0 < 2 {
            if (*data).num_uv_points[pl_0 as usize] != 0 {
                ((*dsp).fguv_32x32xn[((*in_0).p.layout as u32).wrapping_sub(1 as u32) as usize])
                    .expect("non-null function pointer")(
                    ((*out).data[(1 + pl_0) as usize] as *mut pixel).offset(uv_off as isize),
                    ((*in_0).data[(1 + pl_0) as usize] as *const pixel).offset(uv_off as isize),
                    (*in_0).stride[1],
                    data,
                    cpw as usize,
                    (*scaling.offset((1 + pl_0) as isize)).as_ptr(),
                    (*grain_lut.offset((1 + pl_0) as isize)).as_ptr(),
                    bh_0,
                    row,
                    luma_src,
                    (*in_0).stride[0],
                    pl_0,
                    is_id,
                    bitdepth_max,
                );
            }
            pl_0 += 1;
        }
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_apply_grain_16bpc"
)]
pub unsafe extern "C" fn dav1d_apply_grain_16bpc(
    dsp: *const Dav1dFilmGrainDSPContext,
    out: *mut Dav1dPicture,
    in_0: *const Dav1dPicture,
) {
    let mut grain_lut: crate::platform::Aligned16<[[[entry; 82]; 74]; 3]> =
        crate::platform::Aligned16([[[0; 82]; 74]; 3]);
    let mut scaling: [[u8; 4096]; 3] = [[0; 4096]; 3];
    let rows: i32 = ((*out).p.h + FG_BLOCK_SIZE - 1) / FG_BLOCK_SIZE;
    dav1d_prep_grain_16bpc(
        dsp,
        out,
        in_0,
        scaling.as_mut_ptr(),
        grain_lut.0.as_mut_ptr(),
    );
    let mut row: i32 = 0;
    while row < rows {
        dav1d_apply_grain_row_16bpc(
            dsp,
            out,
            in_0,
            scaling.as_mut_ptr() as *const [u8; 4096],
            grain_lut.0.as_mut_ptr() as *const [[entry; 82]; 74],
            row,
        );
        row += 1;
    }
}
