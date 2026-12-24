/*
 * Copyright © 2018-2021, VideoLAN and dav1d authors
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

// Mechanically translated from upstream/dav1d/src/recon_tmpl.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use super::types::*;
use crate::b16::cdef_apply_tmpl::dav1d_cdef_brow_16bpc;
use crate::b16::ipred_prepare_tmpl::dav1d_prepare_intra_edges_16bpc;
use crate::b16::lf_apply_tmpl::{
    dav1d_copy_lpf_16bpc, dav1d_loopfilter_sbrow_cols_16bpc, dav1d_loopfilter_sbrow_rows_16bpc,
};
use crate::b16::lr_apply_tmpl::dav1d_lr_sbrow_16bpc;
use crate::common::ctx::dav1d_memset_pow2;
use crate::common::scan::dav1d_scans;
use crate::common::tables::{
    dav1d_block_dimensions, dav1d_filter_2d, dav1d_filter_mode_to_y_mode, dav1d_lo_ctx_offsets,
    dav1d_skip_ctx, dav1d_tx_type_class, dav1d_tx_types_per_set, dav1d_txfm_dimensions,
    dav1d_txtp_from_uvmode,
};
use crate::common::wedge::dav1d_masks;
use crate::types::*;
use libc::{memcpy, memset, printf};

use crate::intra_neighbors::prefilter_row;
extern "C" {
    fn fprintf(_: *mut FILE, _: *const core::ffi::c_char, ...) -> i32;
    fn llabs(_: i64) -> i64;
}
#[inline]
unsafe extern "C" fn clz(mask: u32) -> i32 {
    return mask.leading_zeros() as i32;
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
#[inline]
unsafe extern "C" fn hex_fdump(
    mut out: *mut FILE,
    mut buf: *const pixel,
    mut stride: isize,
    mut w: i32,
    mut h: i32,
    mut what: *const core::ffi::c_char,
) {
    fprintf(
        out,
        b"%s\n\0" as *const u8 as *const core::ffi::c_char,
        what,
    );
    loop {
        let fresh0 = h;
        h = h - 1;
        if !(fresh0 != 0) {
            break;
        }
        let mut x: i32 = 0;
        x = 0;
        while x < w {
            fprintf(
                out,
                b" %03x\0" as *const u8 as *const core::ffi::c_char,
                *buf.offset(x as isize) as i32,
            );
            x += 1;
        }
        buf = buf.offset(PXSTRIDE(stride) as isize);
        fprintf(out, b"\n\0" as *const u8 as *const core::ffi::c_char);
    }
}
#[inline]
unsafe extern "C" fn hex_dump(
    mut buf: *const pixel,
    mut stride: isize,
    mut w: i32,
    mut h: i32,
    mut what: *const core::ffi::c_char,
) {
    hex_fdump(crate::platform::stdout(), buf, stride, w, h, what);
}
#[inline]
unsafe extern "C" fn coef_dump(
    mut buf: *const coef,
    w: i32,
    h: i32,
    len: i32,
    mut what: *const core::ffi::c_char,
) {
    let mut y: i32 = 0;
    printf(b"%s\n\0" as *const u8 as *const core::ffi::c_char, what);
    y = 0;
    while y < h {
        let mut x: i32 = 0;
        x = 0;
        while x < w {
            printf(
                b" %*d\0" as *const u8 as *const core::ffi::c_char,
                len,
                *buf.offset(x as isize),
            );
            x += 1;
        }
        buf = buf.offset(w as isize);
        printf(b"\n\0" as *const u8 as *const core::ffi::c_char);
        y += 1;
    }
}
#[inline]
unsafe extern "C" fn ac_dump(
    mut buf: *const i16,
    mut w: i32,
    mut h: i32,
    mut what: *const core::ffi::c_char,
) {
    printf(b"%s\n\0" as *const u8 as *const core::ffi::c_char, what);
    loop {
        let fresh1 = h;
        h = h - 1;
        if !(fresh1 != 0) {
            break;
        }
        let mut x: i32 = 0;
        while x < w {
            printf(
                b" %03d\0" as *const u8 as *const core::ffi::c_char,
                *buf.offset(x as isize) as i32,
            );
            x += 1;
        }
        buf = buf.offset(w as isize);
        printf(b"\n\0" as *const u8 as *const core::ffi::c_char);
    }
}
#[inline]
unsafe extern "C" fn imax(a: i32, b: i32) -> i32 {
    return if a > b { a } else { b };
}
#[inline]
unsafe extern "C" fn imin(a: i32, b: i32) -> i32 {
    return if a < b { a } else { b };
}
#[inline]
unsafe extern "C" fn umin(a: u32, b: u32) -> u32 {
    return if a < b { a } else { b };
}
#[inline]
unsafe extern "C" fn iclip(v: i32, min: i32, max: i32) -> i32 {
    return if v < min {
        min
    } else if v > max {
        max
    } else {
        v
    };
}
#[inline]
unsafe extern "C" fn apply_sign64(v: i32, s: i64) -> i32 {
    return if s < 0 as i64 { -v } else { v };
}
#[inline]
unsafe extern "C" fn ulog2(v: u32) -> i32 {
    return 31 ^ clz(v);
}
#[inline]
unsafe extern "C" fn get_uv_inter_txtp(uvt_dim: *const TxfmInfo, ytxtp: TxfmType) -> TxfmType {
    if (*uvt_dim).max as i32 == TX_32X32 as i32 {
        return (if ytxtp as u32 == IDTX as i32 as u32 {
            IDTX as i32
        } else {
            DCT_DCT as i32
        }) as TxfmType;
    }
    if (*uvt_dim).min as i32 == TX_16X16 as i32
        && 1 << ytxtp as u32
            & (1 << H_FLIPADST as i32
                | 1 << V_FLIPADST as i32
                | 1 << H_ADST as i32
                | 1 << V_ADST as i32)
            != 0
    {
        return DCT_DCT;
    }
    return ytxtp;
}
#[inline]
unsafe extern "C" fn dav1d_msac_decode_bools(s: *mut MsacContext, mut n: u32) -> u32 {
    let mut v: u32 = 0 as u32;
    loop {
        let fresh2 = n;
        n = n.wrapping_sub(1);
        if !(fresh2 != 0) {
            break;
        }
        v = v << 1 | crate::simd::msac::dav1d_msac_decode_bool_equi(s);
    }
    return v;
}
#[inline]
unsafe extern "C" fn dav1d_memset_likely_pow2(ptr: *mut core::ffi::c_void, value: i32, n: i32) {
    if !(n >= 1 && n <= 32) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"dav1d_memset_likely_pow2\0",
            ))
            .as_ptr(),
            b"ctx.h\0" as *const u8 as *const core::ffi::c_char,
            45,
            b"n >= 1 && n <= 32\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    if n & n - 1 == 0 {
        (dav1d_memset_pow2[ulog2(n as u32) as usize]).expect("non-null function pointer")(
            ptr, value,
        );
    } else {
        memset(ptr, value, n as usize);
    };
}
#[inline]
unsafe extern "C" fn sm_flag(b: *const BlockContext, idx: i32) -> i32 {
    if (*b).intra[idx as usize] == 0 {
        return 0;
    }
    let m: IntraPredMode = (*b).mode[idx as usize] as IntraPredMode;
    return if m as u32 == SMOOTH_PRED as i32 as u32
        || m as u32 == SMOOTH_H_PRED as i32 as u32
        || m as u32 == SMOOTH_V_PRED as i32 as u32
    {
        ANGLE_SMOOTH_EDGE_FLAG
    } else {
        0
    };
}
#[inline]
unsafe extern "C" fn sm_uv_flag(b: *const BlockContext, idx: i32) -> i32 {
    let m: IntraPredMode = (*b).uvmode[idx as usize] as IntraPredMode;
    return if m as u32 == SMOOTH_PRED as i32 as u32
        || m as u32 == SMOOTH_H_PRED as i32 as u32
        || m as u32 == SMOOTH_V_PRED as i32 as u32
    {
        ANGLE_SMOOTH_EDGE_FLAG
    } else {
        0
    };
}
#[inline]
unsafe extern "C" fn read_golomb(msac: *mut MsacContext) -> u32 {
    let mut len: i32 = 0;
    let mut val: u32 = 1 as u32;
    while crate::simd::msac::dav1d_msac_decode_bool_equi(msac) == 0 && len < 32 {
        len += 1;
    }
    loop {
        let fresh5 = len;
        len = len - 1;
        if !(fresh5 != 0) {
            break;
        }
        val = (val << 1 as i32).wrapping_add(crate::simd::msac::dav1d_msac_decode_bool_equi(msac));
    }
    return val.wrapping_sub(1 as u32);
}
#[inline]
unsafe extern "C" fn get_skip_ctx(
    t_dim: *const TxfmInfo,
    bs: BlockSize,
    a: *const u8,
    l: *const u8,
    chroma: i32,
    layout: Dav1dPixelLayout,
) -> u32 {
    let b_dim: *const u8 = (dav1d_block_dimensions[bs as usize]).as_ptr();
    if chroma != 0 {
        let ss_ver: i32 = (layout as u32 == DAV1D_PIXEL_LAYOUT_I420 as i32 as u32) as i32;
        let ss_hor: i32 = (layout as u32 != DAV1D_PIXEL_LAYOUT_I444 as i32 as u32) as i32;
        let not_one_blk: i32 = (*b_dim.offset(2) as i32
            - (*b_dim.offset(2) != 0 && ss_hor != 0) as i32
            > (*t_dim).lw as i32
            || *b_dim.offset(3) as i32 - (*b_dim.offset(3) != 0 && ss_ver != 0) as i32
                > (*t_dim).lh as i32) as i32;
        let mut ca: u32 = 0;
        let mut cl: u32 = 0;
        let mut current_block_4: u64;
        match (*t_dim).lw as i32 {
            0 => {
                current_block_4 = 0;
            }
            1 => {
                ca = (*(a as *const u16) as i32 != 0x4040) as i32 as u32;
                current_block_4 = 1;
            }
            2 => {
                ca = (*(a as *const u32) != 0x40404040 as u32) as i32 as u32;
                current_block_4 = 1;
            }
            3 => {
                ca = (*(a as *const u64) != 0x4040404040404040 as u64) as i32 as u32;
                current_block_4 = 1;
            }
            _ => {
                if (0 == 0) as i32 as core::ffi::c_long != 0 {
                    crate::platform::assertion(
                        (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(
                            *b"get_skip_ctx\0",
                        ))
                        .as_ptr(),
                        b"recon_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
                        85,
                        b"0\0" as *const u8 as *const core::ffi::c_char,
                    );
                } else {
                };
                current_block_4 = 0;
            }
        }
        match current_block_4 {
            0 => {
                ca = (*a as i32 != 0x40) as i32 as u32;
            }
            _ => {}
        }
        let mut current_block_10: u64;
        match (*t_dim).lh as i32 {
            0 => {
                current_block_10 = 2;
            }
            1 => {
                cl = (*(l as *const u16) as i32 != 0x4040) as i32 as u32;
                current_block_10 = 3;
            }
            2 => {
                cl = (*(l as *const u32) != 0x40404040 as u32) as i32 as u32;
                current_block_10 = 3;
            }
            3 => {
                cl = (*(l as *const u64) != 0x4040404040404040 as u64) as i32 as u32;
                current_block_10 = 3;
            }
            _ => {
                if (0 == 0) as i32 as core::ffi::c_long != 0 {
                    crate::platform::assertion(
                        (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(
                            *b"get_skip_ctx\0",
                        ))
                        .as_ptr(),
                        b"recon_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
                        92,
                        b"0\0" as *const u8 as *const core::ffi::c_char,
                    );
                } else {
                };
                current_block_10 = 2;
            }
        }
        match current_block_10 {
            2 => {
                cl = (*l as i32 != 0x40) as i32 as u32;
            }
            _ => {}
        }
        return ((7 + not_one_blk * 3) as u32)
            .wrapping_add(ca)
            .wrapping_add(cl);
    } else if *b_dim.offset(2) as i32 == (*t_dim).lw as i32
        && *b_dim.offset(3) as i32 == (*t_dim).lh as i32
    {
        return 0 as u32;
    } else {
        let mut la: u32 = 0;
        let mut ll: u32 = 0;
        let mut current_block_71: u64;
        match (*t_dim).lw as i32 {
            0 => {
                current_block_71 = 4;
            }
            1 => {
                if TX_8X8 as i32 == TX_64X64 as i32 {
                    let mut tmp_0: u64 = *(a as *const u64);
                    tmp_0 |= *(&*a.offset(8) as *const u8 as *const u64);
                    la = (tmp_0 >> 32) as u32 | tmp_0 as u32;
                } else {
                    la = *(a as *const u16) as u32;
                }
                if TX_8X8 as i32 == TX_32X32 as i32 {
                    la |= *(&*a.offset(::core::mem::size_of::<u16>() as isize) as *const u8
                        as *const u16) as u32;
                }
                if TX_8X8 as i32 >= TX_16X16 as i32 {
                    la |= la >> 16;
                }
                if TX_8X8 as i32 >= TX_8X8 as i32 {
                    la |= la >> 8;
                }
                current_block_71 = 5;
            }
            2 => {
                if TX_16X16 as i32 == TX_64X64 as i32 {
                    let mut tmp_1: u64 = *(a as *const u64);
                    tmp_1 |= *(&*a.offset(8) as *const u8 as *const u64);
                    la = (tmp_1 >> 32) as u32 | tmp_1 as u32;
                } else {
                    la = *(a as *const u32) as u32;
                }
                if TX_16X16 as i32 == TX_32X32 as i32 {
                    la |= *(&*a.offset(::core::mem::size_of::<u32>() as isize) as *const u8
                        as *const u32) as u32;
                }
                if TX_16X16 as i32 >= TX_16X16 as i32 {
                    la |= la >> 16;
                }
                if TX_16X16 as i32 >= TX_8X8 as i32 {
                    la |= la >> 8;
                }
                current_block_71 = 5;
            }
            3 => {
                if TX_32X32 as i32 == TX_64X64 as i32 {
                    let mut tmp_2: u64 = *(a as *const u64);
                    tmp_2 |= *(&*a.offset(8) as *const u8 as *const u64);
                    la = (tmp_2 >> 32) as u32 | tmp_2 as u32;
                } else {
                    la = *(a as *const u32) as u32;
                }
                if TX_32X32 as i32 == TX_32X32 as i32 {
                    la |= *(&*a.offset(::core::mem::size_of::<u32>() as isize) as *const u8
                        as *const u32) as u32;
                }
                if TX_32X32 as i32 >= TX_16X16 as i32 {
                    la |= la >> 16;
                }
                if TX_32X32 as i32 >= TX_8X8 as i32 {
                    la |= la >> 8;
                }
                current_block_71 = 5;
            }
            4 => {
                if TX_64X64 as i32 == TX_64X64 as i32 {
                    let mut tmp_3: u64 = *(a as *const u64);
                    tmp_3 |= *(&*a.offset(8) as *const u8 as *const u64);
                    la = (tmp_3 >> 32) as u32 | tmp_3 as u32;
                } else {
                    la = *(a as *const u32) as u32;
                }
                if TX_64X64 as i32 == TX_32X32 as i32 {
                    la |= *(&*a.offset(::core::mem::size_of::<u32>() as isize) as *const u8
                        as *const u32) as u32;
                }
                if TX_64X64 as i32 >= TX_16X16 as i32 {
                    la |= la >> 16;
                }
                if TX_64X64 as i32 >= TX_8X8 as i32 {
                    la |= la >> 8;
                }
                current_block_71 = 5;
            }
            _ => {
                if (0 == 0) as i32 as core::ffi::c_long != 0 {
                    crate::platform::assertion(
                        (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(
                            *b"get_skip_ctx\0",
                        ))
                        .as_ptr(),
                        b"recon_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
                        119,
                        b"0\0" as *const u8 as *const core::ffi::c_char,
                    );
                } else {
                };
                current_block_71 = 4;
            }
        }
        match current_block_71 {
            4 => {
                if TX_4X4 as i32 == TX_64X64 as i32 {
                    let mut tmp: u64 = *(a as *const u64);
                    tmp |= *(&*a.offset(8) as *const u8 as *const u64);
                    la = (tmp >> 32) as u32 | tmp as u32;
                } else {
                    la = *a as u32;
                }
                if TX_4X4 as i32 == TX_32X32 as i32 {
                    la |= *(&*a.offset(::core::mem::size_of::<u8>() as isize) as *const u8) as u32;
                }
                if TX_4X4 as i32 >= TX_16X16 as i32 {
                    la |= la >> 16;
                }
                if TX_4X4 as i32 >= TX_8X8 as i32 {
                    la |= la >> 8;
                }
            }
            _ => {}
        }
        let mut current_block_128: u64;
        match (*t_dim).lh as i32 {
            0 => {
                current_block_128 = 6;
            }
            1 => {
                if TX_8X8 as i32 == TX_64X64 as i32 {
                    let mut tmp_5: u64 = *(l as *const u64);
                    tmp_5 |= *(&*l.offset(8) as *const u8 as *const u64);
                    ll = (tmp_5 >> 32) as u32 | tmp_5 as u32;
                } else {
                    ll = *(l as *const u16) as u32;
                }
                if TX_8X8 as i32 == TX_32X32 as i32 {
                    ll |= *(&*l.offset(::core::mem::size_of::<u16>() as isize) as *const u8
                        as *const u16) as u32;
                }
                if TX_8X8 as i32 >= TX_16X16 as i32 {
                    ll |= ll >> 16;
                }
                if TX_8X8 as i32 >= TX_8X8 as i32 {
                    ll |= ll >> 8;
                }
                current_block_128 = 7;
            }
            2 => {
                if TX_16X16 as i32 == TX_64X64 as i32 {
                    let mut tmp_6: u64 = *(l as *const u64);
                    tmp_6 |= *(&*l.offset(8) as *const u8 as *const u64);
                    ll = (tmp_6 >> 32) as u32 | tmp_6 as u32;
                } else {
                    ll = *(l as *const u32) as u32;
                }
                if TX_16X16 as i32 == TX_32X32 as i32 {
                    ll |= *(&*l.offset(::core::mem::size_of::<u32>() as isize) as *const u8
                        as *const u32) as u32;
                }
                if TX_16X16 as i32 >= TX_16X16 as i32 {
                    ll |= ll >> 16;
                }
                if TX_16X16 as i32 >= TX_8X8 as i32 {
                    ll |= ll >> 8;
                }
                current_block_128 = 7;
            }
            3 => {
                if TX_32X32 as i32 == TX_64X64 as i32 {
                    let mut tmp_7: u64 = *(l as *const u64);
                    tmp_7 |= *(&*l.offset(8) as *const u8 as *const u64);
                    ll = (tmp_7 >> 32) as u32 | tmp_7 as u32;
                } else {
                    ll = *(l as *const u32) as u32;
                }
                if TX_32X32 as i32 == TX_32X32 as i32 {
                    ll |= *(&*l.offset(::core::mem::size_of::<u32>() as isize) as *const u8
                        as *const u32) as u32;
                }
                if TX_32X32 as i32 >= TX_16X16 as i32 {
                    ll |= ll >> 16;
                }
                if TX_32X32 as i32 >= TX_8X8 as i32 {
                    ll |= ll >> 8;
                }
                current_block_128 = 7;
            }
            4 => {
                if TX_64X64 as i32 == TX_64X64 as i32 {
                    let mut tmp_8: u64 = *(l as *const u64);
                    tmp_8 |= *(&*l.offset(8) as *const u8 as *const u64);
                    ll = (tmp_8 >> 32) as u32 | tmp_8 as u32;
                } else {
                    ll = *(l as *const u32) as u32;
                }
                if TX_64X64 as i32 == TX_32X32 as i32 {
                    ll |= *(&*l.offset(::core::mem::size_of::<u32>() as isize) as *const u8
                        as *const u32) as u32;
                }
                if TX_64X64 as i32 >= TX_16X16 as i32 {
                    ll |= ll >> 16;
                }
                if TX_64X64 as i32 >= TX_8X8 as i32 {
                    ll |= ll >> 8;
                }
                current_block_128 = 7;
            }
            _ => {
                if (0 == 0) as i32 as core::ffi::c_long != 0 {
                    crate::platform::assertion(
                        (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(
                            *b"get_skip_ctx\0",
                        ))
                        .as_ptr(),
                        b"recon_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
                        127,
                        b"0\0" as *const u8 as *const core::ffi::c_char,
                    );
                } else {
                };
                current_block_128 = 6;
            }
        }
        match current_block_128 {
            6 => {
                if TX_4X4 as i32 == TX_64X64 as i32 {
                    let mut tmp_4: u64 = *(l as *const u64);
                    tmp_4 |= *(&*l.offset(8) as *const u8 as *const u64);
                    ll = (tmp_4 >> 32) as u32 | tmp_4 as u32;
                } else {
                    ll = *l as u32;
                }
                if TX_4X4 as i32 == TX_32X32 as i32 {
                    ll |= *(&*l.offset(::core::mem::size_of::<u8>() as isize) as *const u8) as u32;
                }
                if TX_4X4 as i32 >= TX_16X16 as i32 {
                    ll |= ll >> 16;
                }
                if TX_4X4 as i32 >= TX_8X8 as i32 {
                    ll |= ll >> 8;
                }
            }
            _ => {}
        }
        return dav1d_skip_ctx[umin(la & 0x3f as u32, 4 as u32) as usize]
            [umin(ll & 0x3f as u32, 4 as u32) as usize] as u32;
    };
}
#[inline]
unsafe extern "C" fn get_dc_sign_ctx(tx: i32, a: *const u8, l: *const u8) -> u32 {
    let mut mask: u64 = 0xc0c0c0c0c0c0c0c0 as u64;
    let mut mul: u64 = 0x101010101010101 as u64;
    let mut s: i32 = 0;
    let mut current_block_62: u64;
    match tx {
        0 => {
            current_block_62 = 8;
        }
        1 => {
            let mut t_0: u32 = *(a as *const u16) as u32 & mask as u32;
            t_0 = t_0.wrapping_add(*(l as *const u16) as u32 & mask as u32);
            t_0 = (t_0 as u32).wrapping_mul(0x4040404 as u32) as u32 as u32;
            s = (t_0 >> 24) as i32 - 2 - 2;
            current_block_62 = 9;
        }
        2 => {
            let mut t_1: u32 = (*(a as *const u32) & mask as u32) >> 6;
            t_1 = t_1.wrapping_add((*(l as *const u32) & mask as u32) >> 6);
            t_1 = t_1.wrapping_mul(mul as u32);
            s = (t_1 >> 24) as i32 - 4 - 4;
            current_block_62 = 9;
        }
        3 => {
            let mut t_2: u64 = (*(a as *const u64) & mask) >> 6;
            t_2 = t_2.wrapping_add((*(l as *const u64) & mask) >> 6);
            t_2 = t_2.wrapping_mul(mul);
            s = (t_2 >> 56) as i32 - 8 - 8;
            current_block_62 = 9;
        }
        4 => {
            let mut t_3: u64 = (*(&*a.offset(0) as *const u8 as *const u64) & mask) >> 6;
            t_3 = t_3.wrapping_add((*(&*a.offset(8) as *const u8 as *const u64) & mask) >> 6);
            t_3 = t_3.wrapping_add((*(&*l.offset(0) as *const u8 as *const u64) & mask) >> 6);
            t_3 = t_3.wrapping_add((*(&*l.offset(8) as *const u8 as *const u64) & mask) >> 6);
            t_3 = t_3.wrapping_mul(mul);
            s = (t_3 >> 56) as i32 - 16 - 16;
            current_block_62 = 9;
        }
        5 => {
            let mut t_4: u32 = *a as u32 & mask as u32;
            t_4 = t_4.wrapping_add(*(l as *const u16) as u32 & mask as u32);
            t_4 = (t_4 as u32).wrapping_mul(0x4040404 as u32) as u32 as u32;
            s = (t_4 >> 24) as i32 - 1 - 2;
            current_block_62 = 9;
        }
        6 => {
            let mut t_5: u32 = *(a as *const u16) as u32 & mask as u32;
            t_5 = t_5.wrapping_add(*l as u32 & mask as u32);
            t_5 = (t_5 as u32).wrapping_mul(0x4040404 as u32) as u32 as u32;
            s = (t_5 >> 24) as i32 - 2 - 1;
            current_block_62 = 9;
        }
        7 => {
            let mut t_6: u32 = *(a as *const u16) as u32 & mask as u32;
            t_6 = t_6.wrapping_add(*(l as *const u32) & mask as u32);
            t_6 = (t_6 >> 6 as i32).wrapping_mul(mul as u32);
            s = (t_6 >> 24) as i32 - 2 - 4;
            current_block_62 = 9;
        }
        8 => {
            let mut t_7: u32 = *(a as *const u32) & mask as u32;
            t_7 = t_7.wrapping_add(*(l as *const u16) as u32 & mask as u32);
            t_7 = (t_7 >> 6 as i32).wrapping_mul(mul as u32);
            s = (t_7 >> 24) as i32 - 4 - 2;
            current_block_62 = 9;
        }
        9 => {
            let mut t_8: u64 = (*(a as *const u32) & mask as u32) as u64;
            t_8 = t_8.wrapping_add(*(l as *const u64) & mask);
            t_8 = (t_8 >> 6 as i32).wrapping_mul(mul);
            s = (t_8 >> 56) as i32 - 4 - 8;
            current_block_62 = 9;
        }
        10 => {
            let mut t_9: u64 = *(a as *const u64) & mask;
            t_9 = t_9.wrapping_add((*(l as *const u32) & mask as u32) as u64);
            t_9 = (t_9 >> 6 as i32).wrapping_mul(mul);
            s = (t_9 >> 56) as i32 - 8 - 4;
            current_block_62 = 9;
        }
        11 => {
            let mut t_10: u64 = (*(&*a.offset(0) as *const u8 as *const u64) & mask) >> 6;
            t_10 = t_10.wrapping_add((*(&*l.offset(0) as *const u8 as *const u64) & mask) >> 6);
            t_10 = t_10.wrapping_add((*(&*l.offset(8) as *const u8 as *const u64) & mask) >> 6);
            t_10 = t_10.wrapping_mul(mul);
            s = (t_10 >> 56) as i32 - 8 - 16;
            current_block_62 = 9;
        }
        12 => {
            let mut t_11: u64 = (*(&*a.offset(0) as *const u8 as *const u64) & mask) >> 6;
            t_11 = t_11.wrapping_add((*(&*a.offset(8) as *const u8 as *const u64) & mask) >> 6);
            t_11 = t_11.wrapping_add((*(&*l.offset(0) as *const u8 as *const u64) & mask) >> 6);
            t_11 = t_11.wrapping_mul(mul);
            s = (t_11 >> 56) as i32 - 16 - 8;
            current_block_62 = 9;
        }
        13 => {
            let mut t_12: u32 = *a as u32 & mask as u32;
            t_12 = t_12.wrapping_add(*(l as *const u32) & mask as u32);
            t_12 = (t_12 >> 6 as i32).wrapping_mul(mul as u32);
            s = (t_12 >> 24) as i32 - 1 - 4;
            current_block_62 = 9;
        }
        14 => {
            let mut t_13: u32 = *(a as *const u32) & mask as u32;
            t_13 = t_13.wrapping_add(*l as u32 & mask as u32);
            t_13 = (t_13 >> 6 as i32).wrapping_mul(mul as u32);
            s = (t_13 >> 24) as i32 - 4 - 1;
            current_block_62 = 9;
        }
        15 => {
            let mut t_14: u64 = (*(a as *const u16) as u32 & mask as u32) as u64;
            t_14 = t_14.wrapping_add(*(l as *const u64) & mask);
            t_14 = (t_14 >> 6 as i32).wrapping_mul(mul);
            s = (t_14 >> 56) as i32 - 2 - 8;
            current_block_62 = 9;
        }
        16 => {
            let mut t_15: u64 = *(a as *const u64) & mask;
            t_15 = t_15.wrapping_add((*(l as *const u16) as u32 & mask as u32) as u64);
            t_15 = (t_15 >> 6 as i32).wrapping_mul(mul);
            s = (t_15 >> 56) as i32 - 8 - 2;
            current_block_62 = 9;
        }
        17 => {
            let mut t_16: u64 = (*(a as *const u32) & mask as u32) as u64;
            t_16 = t_16.wrapping_add(*(&*l.offset(0) as *const u8 as *const u64) & mask);
            t_16 = (t_16 >> 6 as i32)
                .wrapping_add((*(&*l.offset(8) as *const u8 as *const u64) & mask) >> 6);
            t_16 = t_16.wrapping_mul(mul);
            s = (t_16 >> 56) as i32 - 4 - 16;
            current_block_62 = 9;
        }
        18 => {
            let mut t_17: u64 = *(&*a.offset(0) as *const u8 as *const u64) & mask;
            t_17 = t_17.wrapping_add((*(l as *const u32) & mask as u32) as u64);
            t_17 = (t_17 >> 6 as i32)
                .wrapping_add((*(&*a.offset(8) as *const u8 as *const u64) & mask) >> 6);
            t_17 = t_17.wrapping_mul(mul);
            s = (t_17 >> 56) as i32 - 16 - 4;
            current_block_62 = 9;
        }
        _ => {
            if (0 == 0) as i32 as core::ffi::c_long != 0 {
                crate::platform::assertion(
                    (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                        *b"get_dc_sign_ctx\0",
                    ))
                    .as_ptr(),
                    b"recon_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
                    154,
                    b"0\0" as *const u8 as *const core::ffi::c_char,
                );
            } else {
            };
            current_block_62 = 8;
        }
    }
    match current_block_62 {
        8 => {
            let mut t: i32 = *a as i32 >> 6;
            t += *l as i32 >> 6;
            s = t - 1 - 1;
        }
        _ => {}
    }
    return ((s != 0) as i32 + (s > 0) as i32) as u32;
}
#[inline]
unsafe extern "C" fn get_lo_ctx(
    levels: *const u8,
    tx_class: TxClass,
    hi_mag: *mut u32,
    ctx_offsets: *const [u8; 5],
    x: u32,
    y: u32,
    stride: isize,
) -> u32 {
    let mut mag: u32 = (*levels.offset((0 as isize * stride + 1 as isize) as isize) as i32
        + *levels.offset((1 as isize * stride + 0 as isize) as isize) as i32)
        as u32;
    let mut offset: u32 = 0;
    if tx_class as u32 == TX_CLASS_2D as i32 as u32 {
        mag = mag.wrapping_add(*levels.offset((1 as isize * stride + 1 as isize) as isize) as u32);
        *hi_mag = mag;
        mag = mag.wrapping_add(
            (*levels.offset((0 as isize * stride + 2 as isize) as isize) as i32
                + *levels.offset((2 as isize * stride + 0 as isize) as isize) as i32)
                as u32,
        );
        offset =
            (*ctx_offsets.offset(umin(y, 4 as u32) as isize))[umin(x, 4 as u32) as usize] as u32;
    } else {
        mag = mag.wrapping_add(*levels.offset((0 as isize * stride + 2 as isize) as isize) as u32);
        *hi_mag = mag;
        mag = mag.wrapping_add(
            (*levels.offset((0 as isize * stride + 3 as isize) as isize) as i32
                + *levels.offset((0 as isize * stride + 4 as isize) as isize) as i32)
                as u32,
        );
        offset = (26 as u32).wrapping_add(
            (if y > 1 as u32 {
                10 as u32
            } else {
                y.wrapping_mul(5 as u32)
            }),
        );
    }
    return offset.wrapping_add(
        (if mag > 512 as u32 {
            4 as u32
        } else {
            mag.wrapping_add(64 as u32) >> 7
        }),
    );
}
unsafe extern "C" fn decode_coefs(
    t: *mut Dav1dTaskContext,
    a: *mut u8,
    l: *mut u8,
    tx: RectTxfmSize,
    bs: BlockSize,
    b: *const Av1Block,
    intra: i32,
    plane: i32,
    mut cf: *mut coef,
    txtp: *mut TxfmType,
    mut res_ctx: *mut u8,
) -> i32 {
    let mut dc_sign_ctx: i32 = 0;
    let mut dc_sign_cdf: *mut u16 = 0 as *mut u16;
    let mut dc_sign: i32 = 0;
    let mut dc_dq: i32 = 0;
    let mut current_block: u64;
    let ts: *mut Dav1dTileState = (*t).ts;
    let chroma: i32 = (plane != 0) as i32;
    let f: *const Dav1dFrameContext = (*t).f;
    let lossless: i32 = (*(*f).frame_hdr).segmentation.lossless[(*b).seg_id as usize] as i32;
    let t_dim: *const TxfmInfo =
        &*dav1d_txfm_dimensions.as_ptr().offset(tx as isize) as *const TxfmInfo;
    let dbg: i32 = (0 != 0
        && (*(*f).frame_hdr).frame_offset as i32 == 2
        && (*t).by >= 0
        && (*t).by < 4
        && (*t).bx >= 8
        && (*t).bx < 12
        && plane != 0
        && 0 != 0) as i32;
    if dbg != 0 {
        printf(
            b"Start: r=%d\n\0" as *const u8 as *const core::ffi::c_char,
            (*ts).msac.rng,
        );
    }
    let sctx: i32 = get_skip_ctx(t_dim, bs, a, l, chroma, (*f).cur.p.layout) as i32;
    let all_skip: i32 = crate::simd::msac::dav1d_msac_decode_bool_adapt(
        &raw mut (*ts).msac,
        ((*ts).cdf.coef.skip[(*t_dim).ctx as usize][sctx as usize]).as_mut_ptr(),
    ) as i32;
    if dbg != 0 {
        printf(
            b"Post-non-zero[%d][%d][%d]: r=%d\n\0" as *const u8 as *const core::ffi::c_char,
            (*t_dim).ctx as i32,
            sctx,
            all_skip,
            (*ts).msac.rng,
        );
    }
    if all_skip != 0 {
        *res_ctx = 0x40 as u8;
        *txtp = (lossless * WHT_WHT as i32) as TxfmType;
        return -1;
    }
    if lossless != 0 {
        if !((*t_dim).max as i32 == TX_4X4 as i32) as i32 as core::ffi::c_long != 0 {
            crate::platform::assertion(
                (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(*b"decode_coefs\0"))
                    .as_ptr(),
                b"recon_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
                353,
                b"t_dim->max == TX_4X4\0" as *const u8 as *const core::ffi::c_char,
            );
        } else {
        };
        *txtp = WHT_WHT;
    } else if (*t_dim).max as i32 + intra >= TX_64X64 as i32 {
        *txtp = DCT_DCT;
    } else if chroma != 0 {
        *txtp = (if intra != 0 {
            dav1d_txtp_from_uvmode[(*b).c2rust_unnamed.c2rust_unnamed.uv_mode as usize] as u32
        } else {
            get_uv_inter_txtp(t_dim, *txtp) as u32
        }) as TxfmType;
    } else if (*(*f).frame_hdr).segmentation.qidx[(*b).seg_id as usize] == 0 {
        *txtp = DCT_DCT;
    } else {
        let mut idx: u32 = 0;
        if intra != 0 {
            let y_mode_nofilt: IntraPredMode =
                (if (*b).c2rust_unnamed.c2rust_unnamed.y_mode as i32 == FILTER_PRED as i32 {
                    dav1d_filter_mode_to_y_mode[(*b).c2rust_unnamed.c2rust_unnamed.y_angle as usize]
                        as i32
                } else {
                    (*b).c2rust_unnamed.c2rust_unnamed.y_mode as i32
                }) as IntraPredMode;
            if (*(*f).frame_hdr).reduced_txtp_set as i32 != 0
                || (*t_dim).min as i32 == TX_16X16 as i32
            {
                idx = crate::simd::msac::dav1d_msac_decode_symbol_adapt8(
                    &raw mut (*ts).msac,
                    ((*ts).cdf.m.txtp_intra2[(*t_dim).min as usize][y_mode_nofilt as usize])
                        .as_mut_ptr(),
                    4 as usize,
                );
                *txtp = dav1d_tx_types_per_set[idx.wrapping_add(0 as u32) as usize] as TxfmType;
            } else {
                idx = crate::simd::msac::dav1d_msac_decode_symbol_adapt8(
                    &raw mut (*ts).msac,
                    ((*ts).cdf.m.txtp_intra1[(*t_dim).min as usize][y_mode_nofilt as usize])
                        .as_mut_ptr(),
                    6 as usize,
                );
                *txtp = dav1d_tx_types_per_set[idx.wrapping_add(5 as u32) as usize] as TxfmType;
            }
            if dbg != 0 {
                printf(
                    b"Post-txtp-intra[%d->%d][%d][%d->%d]: r=%d\n\0" as *const u8
                        as *const core::ffi::c_char,
                    tx as u32,
                    (*t_dim).min as i32,
                    y_mode_nofilt as u32,
                    idx,
                    *txtp as u32,
                    (*ts).msac.rng,
                );
            }
        } else {
            if (*(*f).frame_hdr).reduced_txtp_set as i32 != 0
                || (*t_dim).max as i32 == TX_32X32 as i32
            {
                idx = crate::simd::msac::dav1d_msac_decode_bool_adapt(
                    &raw mut (*ts).msac,
                    ((*ts).cdf.m.txtp_inter3[(*t_dim).min as usize]).as_mut_ptr(),
                );
                *txtp = (idx.wrapping_sub(1 as u32) & IDTX as i32 as u32) as TxfmType;
            } else if (*t_dim).min as i32 == TX_16X16 as i32 {
                idx = crate::simd::msac::dav1d_msac_decode_symbol_adapt16(
                    &raw mut (*ts).msac,
                    ((*ts).cdf.m.txtp_inter2).as_mut_ptr(),
                    11 as usize,
                );
                *txtp = dav1d_tx_types_per_set[idx.wrapping_add(12 as u32) as usize] as TxfmType;
            } else {
                idx = crate::simd::msac::dav1d_msac_decode_symbol_adapt16(
                    &raw mut (*ts).msac,
                    ((*ts).cdf.m.txtp_inter1[(*t_dim).min as usize]).as_mut_ptr(),
                    15 as usize,
                );
                *txtp = dav1d_tx_types_per_set[idx.wrapping_add(24 as u32) as usize] as TxfmType;
            }
            if dbg != 0 {
                printf(
                    b"Post-txtp-inter[%d->%d][%d->%d]: r=%d\n\0" as *const u8
                        as *const core::ffi::c_char,
                    tx as u32,
                    (*t_dim).min as i32,
                    idx,
                    *txtp as u32,
                    (*ts).msac.rng,
                );
            }
        }
    }
    let mut eob: i32 = 0;
    let slw: i32 = imin((*t_dim).lw as i32, TX_32X32 as i32) as i32;
    let slh: i32 = imin((*t_dim).lh as i32, TX_32X32 as i32) as i32;
    let tx2dszctx: i32 = slw + slh;
    let tx_class: TxClass = dav1d_tx_type_class[*txtp as usize] as TxClass;
    let is_1d: i32 = (tx_class as u32 != TX_CLASS_2D as i32 as u32) as i32;
    match tx2dszctx {
        0 => {
            let eob_bin_cdf: *mut u16 =
                ((*ts).cdf.coef.eob_bin_16[chroma as usize][is_1d as usize]).as_mut_ptr();
            eob = crate::simd::msac::dav1d_msac_decode_symbol_adapt8(
                &raw mut (*ts).msac,
                eob_bin_cdf,
                (4 + 0) as usize,
            ) as i32;
        }
        1 => {
            let eob_bin_cdf_0: *mut u16 =
                ((*ts).cdf.coef.eob_bin_32[chroma as usize][is_1d as usize]).as_mut_ptr();
            eob = crate::simd::msac::dav1d_msac_decode_symbol_adapt8(
                &raw mut (*ts).msac,
                eob_bin_cdf_0,
                (4 + 1) as usize,
            ) as i32;
        }
        2 => {
            let eob_bin_cdf_1: *mut u16 =
                ((*ts).cdf.coef.eob_bin_64[chroma as usize][is_1d as usize]).as_mut_ptr();
            eob = crate::simd::msac::dav1d_msac_decode_symbol_adapt8(
                &raw mut (*ts).msac,
                eob_bin_cdf_1,
                (4 + 2) as usize,
            ) as i32;
        }
        3 => {
            let eob_bin_cdf_2: *mut u16 =
                ((*ts).cdf.coef.eob_bin_128[chroma as usize][is_1d as usize]).as_mut_ptr();
            eob = crate::simd::msac::dav1d_msac_decode_symbol_adapt8(
                &raw mut (*ts).msac,
                eob_bin_cdf_2,
                (4 + 3) as usize,
            ) as i32;
        }
        4 => {
            let eob_bin_cdf_3: *mut u16 =
                ((*ts).cdf.coef.eob_bin_256[chroma as usize][is_1d as usize]).as_mut_ptr();
            eob = crate::simd::msac::dav1d_msac_decode_symbol_adapt16(
                &raw mut (*ts).msac,
                eob_bin_cdf_3,
                (4 + 4) as usize,
            ) as i32;
        }
        5 => {
            let eob_bin_cdf_4: *mut u16 =
                ((*ts).cdf.coef.eob_bin_512[chroma as usize]).as_mut_ptr();
            eob = crate::simd::msac::dav1d_msac_decode_symbol_adapt16(
                &raw mut (*ts).msac,
                eob_bin_cdf_4,
                (4 + 5) as usize,
            ) as i32;
        }
        6 => {
            let eob_bin_cdf_5: *mut u16 =
                ((*ts).cdf.coef.eob_bin_1024[chroma as usize]).as_mut_ptr();
            eob = crate::simd::msac::dav1d_msac_decode_symbol_adapt16(
                &raw mut (*ts).msac,
                eob_bin_cdf_5,
                (4 + 6) as usize,
            ) as i32;
        }
        _ => {}
    }
    if dbg != 0 {
        printf(
            b"Post-eob_bin_%d[%d][%d][%d]: r=%d\n\0" as *const u8 as *const core::ffi::c_char,
            16 << tx2dszctx,
            chroma,
            is_1d,
            eob,
            (*ts).msac.rng,
        );
    }
    if eob > 1 {
        let eob_bin: i32 = eob - 2;
        let eob_hi_bit_cdf: *mut u16 = ((*ts).cdf.coef.eob_hi_bit[(*t_dim).ctx as usize]
            [chroma as usize][eob_bin as usize])
            .as_mut_ptr();
        let eob_hi_bit: i32 =
            crate::simd::msac::dav1d_msac_decode_bool_adapt(&raw mut (*ts).msac, eob_hi_bit_cdf)
                as i32;
        if dbg != 0 {
            printf(
                b"Post-eob_hi_bit[%d][%d][%d][%d]: r=%d\n\0" as *const u8
                    as *const core::ffi::c_char,
                (*t_dim).ctx as i32,
                chroma,
                eob_bin,
                eob_hi_bit,
                (*ts).msac.rng,
            );
        }
        eob = (((eob_hi_bit | 2) << eob_bin) as u32
            | dav1d_msac_decode_bools(&raw mut (*ts).msac, eob_bin as u32)) as i32;
        if dbg != 0 {
            printf(
                b"Post-eob[%d]: r=%d\n\0" as *const u8 as *const core::ffi::c_char,
                eob,
                (*ts).msac.rng,
            );
        }
    }
    if !(eob >= 0) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(*b"decode_coefs\0"))
                .as_ptr(),
            b"recon_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
            440,
            b"eob >= 0\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    let eob_cdf: *mut [u16; 4] = ((*ts).cdf.coef.eob_base_tok[(*t_dim).ctx as usize]
        [chroma as usize])
        .as_mut_ptr() as *mut [u16; 4];
    let hi_cdf: *mut [u16; 4] = ((*ts).cdf.coef.br_tok[imin((*t_dim).ctx as i32, 3) as usize]
        [chroma as usize])
        .as_mut_ptr() as *mut [u16; 4];
    let mut rc: u32 = 0;
    let mut dc_tok: u32 = 0;
    if eob != 0 {
        let lo_cdf: *mut [u16; 4] = ((*ts).cdf.coef.base_tok[(*t_dim).ctx as usize]
            [chroma as usize])
            .as_mut_ptr() as *mut [u16; 4];
        let levels: *mut u8 = ((*t).scratch.c2rust_unnamed_0.c2rust_unnamed.levels).as_mut_ptr();
        let mut ctx: u32 =
            (1 + (eob > 2 << tx2dszctx) as i32 + (eob > 4 << tx2dszctx) as i32) as u32;
        let mut eob_tok: i32 = crate::simd::msac::dav1d_msac_decode_symbol_adapt4(
            &raw mut (*ts).msac,
            (*eob_cdf.offset(ctx as isize)).as_mut_ptr(),
            2 as usize,
        ) as i32;
        let mut tok: i32 = eob_tok + 1;
        let mut level_tok: i32 = tok * 0x41;
        let mut mag: u32 = 0;
        let mut scan: *const u16 = 0 as *const u16;
        match tx_class as u32 {
            0 => {
                let nonsquare_tx: u32 = (tx as u32 >= RTX_4X8 as i32 as u32) as i32 as u32;
                let lo_ctx_offsets: *const [u8; 5] = (dav1d_lo_ctx_offsets
                    [nonsquare_tx.wrapping_add(tx as u32 & nonsquare_tx) as usize])
                    .as_ptr()
                    as *const [u8; 5];
                scan = dav1d_scans[tx as usize];
                let stride: isize = (4 << slh) as isize;
                let shift: u32 = (slh + 2) as u32;
                let shift2: u32 = 0 as u32;
                let mask: u32 = ((4 << slh) - 1) as u32;
                memset(
                    levels as *mut core::ffi::c_void,
                    0,
                    (stride * ((4 << slw) + 2) as isize) as usize,
                );
                let mut x: u32 = 0;
                let mut y: u32 = 0;
                let mut level: *mut u8 = 0 as *mut u8;
                if TX_CLASS_2D as i32 == TX_CLASS_2D as i32 {
                    rc = *scan.offset(eob as isize) as u32;
                    x = rc >> shift;
                    y = rc & mask;
                } else if TX_CLASS_2D as i32 == TX_CLASS_H as i32 {
                    x = eob as u32 & mask;
                    y = (eob >> shift) as u32;
                    rc = eob as u32;
                } else {
                    x = eob as u32 & mask;
                    y = (eob >> shift) as u32;
                    rc = x << shift2 | y;
                }
                if dbg != 0 {
                    printf(
                        b"Post-lo_tok[%d][%d][%d][%d=%d=%d]: r=%d\n\0" as *const u8
                            as *const core::ffi::c_char,
                        (*t_dim).ctx as i32,
                        chroma,
                        ctx,
                        eob,
                        rc,
                        tok,
                        (*ts).msac.rng,
                    );
                }
                if eob_tok == 2 {
                    ctx = (if if TX_CLASS_2D as i32 == TX_CLASS_2D as i32 {
                        (x | y > 1 as u32) as i32
                    } else {
                        (y != 0 as u32) as i32
                    } != 0
                    {
                        14
                    } else {
                        7
                    }) as u32;
                    tok = crate::simd::msac::dav1d_msac_decode_hi_tok(
                        &raw mut (*ts).msac,
                        (*hi_cdf.offset(ctx as isize)).as_mut_ptr(),
                    ) as i32;
                    level_tok = tok + (3 << 6);
                    if dbg != 0 {
                        printf(
                            b"Post-hi_tok[%d][%d][%d][%d=%d=%d]: r=%d\n\0" as *const u8
                                as *const core::ffi::c_char,
                            imin((*t_dim).ctx as i32, 3),
                            chroma,
                            ctx,
                            eob,
                            rc,
                            tok,
                            (*ts).msac.rng,
                        );
                    }
                }
                *cf.offset(rc as isize) = (tok << 11) as coef;
                if TX_CLASS_2D as i32 == TX_CLASS_2D as i32 {
                    level = levels.offset(rc as isize);
                } else {
                    level = levels
                        .offset((x as isize * stride) as isize)
                        .offset(y as isize);
                }
                *level = level_tok as u8;
                let mut i: i32 = eob - 1;
                while i > 0 {
                    let mut rc_i: u32 = 0;
                    if TX_CLASS_2D as i32 == TX_CLASS_2D as i32 {
                        rc_i = *scan.offset(i as isize) as u32;
                        x = rc_i >> shift;
                        y = rc_i & mask;
                    } else if TX_CLASS_2D as i32 == TX_CLASS_H as i32 {
                        x = i as u32 & mask;
                        y = (i >> shift) as u32;
                        rc_i = i as u32;
                    } else {
                        x = i as u32 & mask;
                        y = (i >> shift) as u32;
                        rc_i = x << shift2 | y;
                    }
                    if !(x < 32 as u32 && y < 32 as u32) as i32 as core::ffi::c_long != 0 {
                        crate::platform::assertion(
                            (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(
                                *b"decode_coefs\0",
                            ))
                            .as_ptr(),
                            b"recon_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
                            559,
                            b"x < 32 && y < 32\0" as *const u8 as *const core::ffi::c_char,
                        );
                    } else {
                    };
                    if TX_CLASS_2D as i32 == TX_CLASS_2D as i32 {
                        level = levels.offset(rc_i as isize);
                    } else {
                        level = levels
                            .offset((x as isize * stride) as isize)
                            .offset(y as isize);
                    }
                    ctx = get_lo_ctx(
                        level,
                        TX_CLASS_2D,
                        &raw mut mag,
                        lo_ctx_offsets,
                        x,
                        y,
                        stride,
                    );
                    if TX_CLASS_2D as i32 == TX_CLASS_2D as i32 {
                        y |= x;
                    }
                    tok = crate::simd::msac::dav1d_msac_decode_symbol_adapt4(
                        &raw mut (*ts).msac,
                        (*lo_cdf.offset(ctx as isize)).as_mut_ptr(),
                        3 as usize,
                    ) as i32;
                    if dbg != 0 {
                        printf(
                            b"Post-lo_tok[%d][%d][%d][%d=%d=%d]: r=%d\n\0" as *const u8
                                as *const core::ffi::c_char,
                            (*t_dim).ctx as i32,
                            chroma,
                            ctx,
                            i,
                            rc_i,
                            tok,
                            (*ts).msac.rng,
                        );
                    }
                    if tok == 3 {
                        mag &= 63 as u32;
                        ctx = ((if y > (TX_CLASS_2D as i32 == TX_CLASS_2D as i32) as i32 as u32 {
                            14
                        } else {
                            7
                        }) as u32)
                            .wrapping_add(
                                (if mag > 12 as u32 {
                                    6 as u32
                                } else {
                                    mag.wrapping_add(1 as u32) >> 1
                                }),
                            );
                        tok = crate::simd::msac::dav1d_msac_decode_hi_tok(
                            &raw mut (*ts).msac,
                            (*hi_cdf.offset(ctx as isize)).as_mut_ptr(),
                        ) as i32;
                        if dbg != 0 {
                            printf(
                                b"Post-hi_tok[%d][%d][%d][%d=%d=%d]: r=%d\n\0" as *const u8
                                    as *const core::ffi::c_char,
                                imin((*t_dim).ctx as i32, 3),
                                chroma,
                                ctx,
                                i,
                                rc_i,
                                tok,
                                (*ts).msac.rng,
                            );
                        }
                        *level = (tok + (3 << 6)) as u8;
                        *cf.offset(rc_i as isize) = ((tok << 11) as u32 | rc) as coef;
                        rc = rc_i;
                    } else {
                        tok *= 0x17ff41;
                        *level = tok as u8;
                        tok = ((tok >> 9) as u32 & rc.wrapping_add(!(0x7ff as u32))) as i32;
                        if tok != 0 {
                            rc = rc_i;
                        }
                        *cf.offset(rc_i as isize) = tok as coef;
                    }
                    i -= 1;
                }
                ctx = if TX_CLASS_2D as i32 == TX_CLASS_2D as i32 {
                    0 as u32
                } else {
                    get_lo_ctx(
                        levels,
                        TX_CLASS_2D,
                        &raw mut mag,
                        lo_ctx_offsets,
                        0 as u32,
                        0 as u32,
                        stride,
                    )
                };
                dc_tok = crate::simd::msac::dav1d_msac_decode_symbol_adapt4(
                    &raw mut (*ts).msac,
                    (*lo_cdf.offset(ctx as isize)).as_mut_ptr(),
                    3 as usize,
                );
                if dbg != 0 {
                    printf(
                        b"Post-dc_lo_tok[%d][%d][%d][%d]: r=%d\n\0" as *const u8
                            as *const core::ffi::c_char,
                        (*t_dim).ctx as i32,
                        chroma,
                        ctx,
                        dc_tok,
                        (*ts).msac.rng,
                    );
                }
                if dc_tok == 3 as u32 {
                    if TX_CLASS_2D as i32 == TX_CLASS_2D as i32 {
                        mag = (*levels.offset((0 as isize * stride + 1 as isize) as isize) as i32
                            + *levels.offset((1 as isize * stride + 0 as isize) as isize) as i32
                            + *levels.offset((1 as isize * stride + 1 as isize) as isize) as i32)
                            as u32;
                    }
                    mag &= 63 as u32;
                    ctx = if mag > 12 as u32 {
                        6 as u32
                    } else {
                        mag.wrapping_add(1 as u32) >> 1
                    };
                    dc_tok = crate::simd::msac::dav1d_msac_decode_hi_tok(
                        &raw mut (*ts).msac,
                        (*hi_cdf.offset(ctx as isize)).as_mut_ptr(),
                    );
                    if dbg != 0 {
                        printf(
                            b"Post-dc_hi_tok[%d][%d][0][%d]: r=%d\n\0" as *const u8
                                as *const core::ffi::c_char,
                            imin((*t_dim).ctx as i32, 3),
                            chroma,
                            dc_tok,
                            (*ts).msac.rng,
                        );
                    }
                }
            }
            1 => {
                let lo_ctx_offsets_0: *const [u8; 5] = 0 as *const [u8; 5];
                let stride_0: isize = 16 as isize;
                let shift_0: u32 = (slh + 2) as u32;
                let shift2_0: u32 = 0 as u32;
                let mask_0: u32 = ((4 << slh) - 1) as u32;
                memset(
                    levels as *mut core::ffi::c_void,
                    0,
                    (stride_0 * ((4 << slh) + 2) as isize) as usize,
                );
                let mut x_0: u32 = 0;
                let mut y_0: u32 = 0;
                let mut level_0: *mut u8 = 0 as *mut u8;
                if TX_CLASS_H as i32 == TX_CLASS_2D as i32 {
                    rc = *scan.offset(eob as isize) as u32;
                    x_0 = rc >> shift_0;
                    y_0 = rc & mask_0;
                } else if TX_CLASS_H as i32 == TX_CLASS_H as i32 {
                    x_0 = eob as u32 & mask_0;
                    y_0 = (eob >> shift_0) as u32;
                    rc = eob as u32;
                } else {
                    x_0 = eob as u32 & mask_0;
                    y_0 = (eob >> shift_0) as u32;
                    rc = x_0 << shift2_0 | y_0;
                }
                if dbg != 0 {
                    printf(
                        b"Post-lo_tok[%d][%d][%d][%d=%d=%d]: r=%d\n\0" as *const u8
                            as *const core::ffi::c_char,
                        (*t_dim).ctx as i32,
                        chroma,
                        ctx,
                        eob,
                        rc,
                        tok,
                        (*ts).msac.rng,
                    );
                }
                if eob_tok == 2 {
                    ctx = (if if TX_CLASS_H as i32 == TX_CLASS_2D as i32 {
                        (x_0 | y_0 > 1 as u32) as i32
                    } else {
                        (y_0 != 0 as u32) as i32
                    } != 0
                    {
                        14
                    } else {
                        7
                    }) as u32;
                    tok = crate::simd::msac::dav1d_msac_decode_hi_tok(
                        &raw mut (*ts).msac,
                        (*hi_cdf.offset(ctx as isize)).as_mut_ptr(),
                    ) as i32;
                    level_tok = tok + (3 << 6);
                    if dbg != 0 {
                        printf(
                            b"Post-hi_tok[%d][%d][%d][%d=%d=%d]: r=%d\n\0" as *const u8
                                as *const core::ffi::c_char,
                            imin((*t_dim).ctx as i32, 3),
                            chroma,
                            ctx,
                            eob,
                            rc,
                            tok,
                            (*ts).msac.rng,
                        );
                    }
                }
                *cf.offset(rc as isize) = (tok << 11) as coef;
                if TX_CLASS_H as i32 == TX_CLASS_2D as i32 {
                    level_0 = levels.offset(rc as isize);
                } else {
                    level_0 = levels
                        .offset((x_0 as isize * stride_0) as isize)
                        .offset(y_0 as isize);
                }
                *level_0 = level_tok as u8;
                let mut i_0: i32 = eob - 1;
                while i_0 > 0 {
                    let mut rc_i_0: u32 = 0;
                    if TX_CLASS_H as i32 == TX_CLASS_2D as i32 {
                        rc_i_0 = *scan.offset(i_0 as isize) as u32;
                        x_0 = rc_i_0 >> shift_0;
                        y_0 = rc_i_0 & mask_0;
                    } else if TX_CLASS_H as i32 == TX_CLASS_H as i32 {
                        x_0 = i_0 as u32 & mask_0;
                        y_0 = (i_0 >> shift_0) as u32;
                        rc_i_0 = i_0 as u32;
                    } else {
                        x_0 = i_0 as u32 & mask_0;
                        y_0 = (i_0 >> shift_0) as u32;
                        rc_i_0 = x_0 << shift2_0 | y_0;
                    }
                    if !(x_0 < 32 as u32 && y_0 < 32 as u32) as i32 as core::ffi::c_long != 0 {
                        crate::platform::assertion(
                            (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(
                                *b"decode_coefs\0",
                            ))
                            .as_ptr(),
                            b"recon_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
                            567,
                            b"x < 32 && y < 32\0" as *const u8 as *const core::ffi::c_char,
                        );
                    } else {
                    };
                    if TX_CLASS_H as i32 == TX_CLASS_2D as i32 {
                        level_0 = levels.offset(rc_i_0 as isize);
                    } else {
                        level_0 = levels
                            .offset((x_0 as isize * stride_0) as isize)
                            .offset(y_0 as isize);
                    }
                    ctx = get_lo_ctx(
                        level_0,
                        TX_CLASS_H,
                        &raw mut mag,
                        lo_ctx_offsets_0,
                        x_0,
                        y_0,
                        stride_0,
                    );
                    if TX_CLASS_H as i32 == TX_CLASS_2D as i32 {
                        y_0 |= x_0;
                    }
                    tok = crate::simd::msac::dav1d_msac_decode_symbol_adapt4(
                        &raw mut (*ts).msac,
                        (*lo_cdf.offset(ctx as isize)).as_mut_ptr(),
                        3 as usize,
                    ) as i32;
                    if dbg != 0 {
                        printf(
                            b"Post-lo_tok[%d][%d][%d][%d=%d=%d]: r=%d\n\0" as *const u8
                                as *const core::ffi::c_char,
                            (*t_dim).ctx as i32,
                            chroma,
                            ctx,
                            i_0,
                            rc_i_0,
                            tok,
                            (*ts).msac.rng,
                        );
                    }
                    if tok == 3 {
                        mag &= 63 as u32;
                        ctx = ((if y_0 > (TX_CLASS_H as i32 == TX_CLASS_2D as i32) as i32 as u32 {
                            14
                        } else {
                            7
                        }) as u32)
                            .wrapping_add(
                                (if mag > 12 as u32 {
                                    6 as u32
                                } else {
                                    mag.wrapping_add(1 as u32) >> 1
                                }),
                            );
                        tok = crate::simd::msac::dav1d_msac_decode_hi_tok(
                            &raw mut (*ts).msac,
                            (*hi_cdf.offset(ctx as isize)).as_mut_ptr(),
                        ) as i32;
                        if dbg != 0 {
                            printf(
                                b"Post-hi_tok[%d][%d][%d][%d=%d=%d]: r=%d\n\0" as *const u8
                                    as *const core::ffi::c_char,
                                imin((*t_dim).ctx as i32, 3),
                                chroma,
                                ctx,
                                i_0,
                                rc_i_0,
                                tok,
                                (*ts).msac.rng,
                            );
                        }
                        *level_0 = (tok + (3 << 6)) as u8;
                        *cf.offset(rc_i_0 as isize) = ((tok << 11) as u32 | rc) as coef;
                        rc = rc_i_0;
                    } else {
                        tok *= 0x17ff41;
                        *level_0 = tok as u8;
                        tok = ((tok >> 9) as u32 & rc.wrapping_add(!(0x7ff as u32))) as i32;
                        if tok != 0 {
                            rc = rc_i_0;
                        }
                        *cf.offset(rc_i_0 as isize) = tok as coef;
                    }
                    i_0 -= 1;
                }
                ctx = if TX_CLASS_H as i32 == TX_CLASS_2D as i32 {
                    0 as u32
                } else {
                    get_lo_ctx(
                        levels,
                        TX_CLASS_H,
                        &raw mut mag,
                        lo_ctx_offsets_0,
                        0 as u32,
                        0 as u32,
                        stride_0,
                    )
                };
                dc_tok = crate::simd::msac::dav1d_msac_decode_symbol_adapt4(
                    &raw mut (*ts).msac,
                    (*lo_cdf.offset(ctx as isize)).as_mut_ptr(),
                    3 as usize,
                );
                if dbg != 0 {
                    printf(
                        b"Post-dc_lo_tok[%d][%d][%d][%d]: r=%d\n\0" as *const u8
                            as *const core::ffi::c_char,
                        (*t_dim).ctx as i32,
                        chroma,
                        ctx,
                        dc_tok,
                        (*ts).msac.rng,
                    );
                }
                if dc_tok == 3 as u32 {
                    if TX_CLASS_H as i32 == TX_CLASS_2D as i32 {
                        mag = (*levels.offset((0 as isize * stride_0 + 1 as isize) as isize) as i32
                            + *levels.offset((1 as isize * stride_0 + 0 as isize) as isize) as i32
                            + *levels.offset((1 as isize * stride_0 + 1 as isize) as isize) as i32)
                            as u32;
                    }
                    mag &= 63 as u32;
                    ctx = if mag > 12 as u32 {
                        6 as u32
                    } else {
                        mag.wrapping_add(1 as u32) >> 1
                    };
                    dc_tok = crate::simd::msac::dav1d_msac_decode_hi_tok(
                        &raw mut (*ts).msac,
                        (*hi_cdf.offset(ctx as isize)).as_mut_ptr(),
                    );
                    if dbg != 0 {
                        printf(
                            b"Post-dc_hi_tok[%d][%d][0][%d]: r=%d\n\0" as *const u8
                                as *const core::ffi::c_char,
                            imin((*t_dim).ctx as i32, 3),
                            chroma,
                            dc_tok,
                            (*ts).msac.rng,
                        );
                    }
                }
            }
            2 => {
                let lo_ctx_offsets_1: *const [u8; 5] = 0 as *const [u8; 5];
                let stride_1: isize = 16 as isize;
                let shift_1: u32 = (slw + 2) as u32;
                let shift2_1: u32 = (slh + 2) as u32;
                let mask_1: u32 = ((4 << slw) - 1) as u32;
                memset(
                    levels as *mut core::ffi::c_void,
                    0,
                    (stride_1 * ((4 << slw) + 2) as isize) as usize,
                );
                let mut x_1: u32 = 0;
                let mut y_1: u32 = 0;
                let mut level_1: *mut u8 = 0 as *mut u8;
                if TX_CLASS_V as i32 == TX_CLASS_2D as i32 {
                    rc = *scan.offset(eob as isize) as u32;
                    x_1 = rc >> shift_1;
                    y_1 = rc & mask_1;
                } else if TX_CLASS_V as i32 == TX_CLASS_H as i32 {
                    x_1 = eob as u32 & mask_1;
                    y_1 = (eob >> shift_1) as u32;
                    rc = eob as u32;
                } else {
                    x_1 = eob as u32 & mask_1;
                    y_1 = (eob >> shift_1) as u32;
                    rc = x_1 << shift2_1 | y_1;
                }
                if dbg != 0 {
                    printf(
                        b"Post-lo_tok[%d][%d][%d][%d=%d=%d]: r=%d\n\0" as *const u8
                            as *const core::ffi::c_char,
                        (*t_dim).ctx as i32,
                        chroma,
                        ctx,
                        eob,
                        rc,
                        tok,
                        (*ts).msac.rng,
                    );
                }
                if eob_tok == 2 {
                    ctx = (if if TX_CLASS_V as i32 == TX_CLASS_2D as i32 {
                        (x_1 | y_1 > 1 as u32) as i32
                    } else {
                        (y_1 != 0 as u32) as i32
                    } != 0
                    {
                        14
                    } else {
                        7
                    }) as u32;
                    tok = crate::simd::msac::dav1d_msac_decode_hi_tok(
                        &raw mut (*ts).msac,
                        (*hi_cdf.offset(ctx as isize)).as_mut_ptr(),
                    ) as i32;
                    level_tok = tok + (3 << 6);
                    if dbg != 0 {
                        printf(
                            b"Post-hi_tok[%d][%d][%d][%d=%d=%d]: r=%d\n\0" as *const u8
                                as *const core::ffi::c_char,
                            imin((*t_dim).ctx as i32, 3),
                            chroma,
                            ctx,
                            eob,
                            rc,
                            tok,
                            (*ts).msac.rng,
                        );
                    }
                }
                *cf.offset(rc as isize) = (tok << 11) as coef;
                if TX_CLASS_V as i32 == TX_CLASS_2D as i32 {
                    level_1 = levels.offset(rc as isize);
                } else {
                    level_1 = levels
                        .offset((x_1 as isize * stride_1) as isize)
                        .offset(y_1 as isize);
                }
                *level_1 = level_tok as u8;
                let mut i_1: i32 = eob - 1;
                while i_1 > 0 {
                    let mut rc_i_1: u32 = 0;
                    if TX_CLASS_V as i32 == TX_CLASS_2D as i32 {
                        rc_i_1 = *scan.offset(i_1 as isize) as u32;
                        x_1 = rc_i_1 >> shift_1;
                        y_1 = rc_i_1 & mask_1;
                    } else if TX_CLASS_V as i32 == TX_CLASS_H as i32 {
                        x_1 = i_1 as u32 & mask_1;
                        y_1 = (i_1 >> shift_1) as u32;
                        rc_i_1 = i_1 as u32;
                    } else {
                        x_1 = i_1 as u32 & mask_1;
                        y_1 = (i_1 >> shift_1) as u32;
                        rc_i_1 = x_1 << shift2_1 | y_1;
                    }
                    if !(x_1 < 32 as u32 && y_1 < 32 as u32) as i32 as core::ffi::c_long != 0 {
                        crate::platform::assertion(
                            (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(
                                *b"decode_coefs\0",
                            ))
                            .as_ptr(),
                            b"recon_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
                            575,
                            b"x < 32 && y < 32\0" as *const u8 as *const core::ffi::c_char,
                        );
                    } else {
                    };
                    if TX_CLASS_V as i32 == TX_CLASS_2D as i32 {
                        level_1 = levels.offset(rc_i_1 as isize);
                    } else {
                        level_1 = levels
                            .offset((x_1 as isize * stride_1) as isize)
                            .offset(y_1 as isize);
                    }
                    ctx = get_lo_ctx(
                        level_1,
                        TX_CLASS_V,
                        &raw mut mag,
                        lo_ctx_offsets_1,
                        x_1,
                        y_1,
                        stride_1,
                    );
                    if TX_CLASS_V as i32 == TX_CLASS_2D as i32 {
                        y_1 |= x_1;
                    }
                    tok = crate::simd::msac::dav1d_msac_decode_symbol_adapt4(
                        &raw mut (*ts).msac,
                        (*lo_cdf.offset(ctx as isize)).as_mut_ptr(),
                        3 as usize,
                    ) as i32;
                    if dbg != 0 {
                        printf(
                            b"Post-lo_tok[%d][%d][%d][%d=%d=%d]: r=%d\n\0" as *const u8
                                as *const core::ffi::c_char,
                            (*t_dim).ctx as i32,
                            chroma,
                            ctx,
                            i_1,
                            rc_i_1,
                            tok,
                            (*ts).msac.rng,
                        );
                    }
                    if tok == 3 {
                        mag &= 63 as u32;
                        ctx = ((if y_1 > (TX_CLASS_V as i32 == TX_CLASS_2D as i32) as i32 as u32 {
                            14
                        } else {
                            7
                        }) as u32)
                            .wrapping_add(
                                (if mag > 12 as u32 {
                                    6 as u32
                                } else {
                                    mag.wrapping_add(1 as u32) >> 1
                                }),
                            );
                        tok = crate::simd::msac::dav1d_msac_decode_hi_tok(
                            &raw mut (*ts).msac,
                            (*hi_cdf.offset(ctx as isize)).as_mut_ptr(),
                        ) as i32;
                        if dbg != 0 {
                            printf(
                                b"Post-hi_tok[%d][%d][%d][%d=%d=%d]: r=%d\n\0" as *const u8
                                    as *const core::ffi::c_char,
                                imin((*t_dim).ctx as i32, 3),
                                chroma,
                                ctx,
                                i_1,
                                rc_i_1,
                                tok,
                                (*ts).msac.rng,
                            );
                        }
                        *level_1 = (tok + (3 << 6)) as u8;
                        *cf.offset(rc_i_1 as isize) = ((tok << 11) as u32 | rc) as coef;
                        rc = rc_i_1;
                    } else {
                        tok *= 0x17ff41;
                        *level_1 = tok as u8;
                        tok = ((tok >> 9) as u32 & rc.wrapping_add(!(0x7ff as u32))) as i32;
                        if tok != 0 {
                            rc = rc_i_1;
                        }
                        *cf.offset(rc_i_1 as isize) = tok as coef;
                    }
                    i_1 -= 1;
                }
                ctx = if TX_CLASS_V as i32 == TX_CLASS_2D as i32 {
                    0 as u32
                } else {
                    get_lo_ctx(
                        levels,
                        TX_CLASS_V,
                        &raw mut mag,
                        lo_ctx_offsets_1,
                        0 as u32,
                        0 as u32,
                        stride_1,
                    )
                };
                dc_tok = crate::simd::msac::dav1d_msac_decode_symbol_adapt4(
                    &raw mut (*ts).msac,
                    (*lo_cdf.offset(ctx as isize)).as_mut_ptr(),
                    3 as usize,
                );
                if dbg != 0 {
                    printf(
                        b"Post-dc_lo_tok[%d][%d][%d][%d]: r=%d\n\0" as *const u8
                            as *const core::ffi::c_char,
                        (*t_dim).ctx as i32,
                        chroma,
                        ctx,
                        dc_tok,
                        (*ts).msac.rng,
                    );
                }
                if dc_tok == 3 as u32 {
                    if TX_CLASS_V as i32 == TX_CLASS_2D as i32 {
                        mag = (*levels.offset((0 as isize * stride_1 + 1 as isize) as isize) as i32
                            + *levels.offset((1 as isize * stride_1 + 0 as isize) as isize) as i32
                            + *levels.offset((1 as isize * stride_1 + 1 as isize) as isize) as i32)
                            as u32;
                    }
                    mag &= 63 as u32;
                    ctx = if mag > 12 as u32 {
                        6 as u32
                    } else {
                        mag.wrapping_add(1 as u32) >> 1
                    };
                    dc_tok = crate::simd::msac::dav1d_msac_decode_hi_tok(
                        &raw mut (*ts).msac,
                        (*hi_cdf.offset(ctx as isize)).as_mut_ptr(),
                    );
                    if dbg != 0 {
                        printf(
                            b"Post-dc_hi_tok[%d][%d][0][%d]: r=%d\n\0" as *const u8
                                as *const core::ffi::c_char,
                            imin((*t_dim).ctx as i32, 3),
                            chroma,
                            dc_tok,
                            (*ts).msac.rng,
                        );
                    }
                }
            }
            _ => {
                if (0 == 0) as i32 as core::ffi::c_long != 0 {
                    crate::platform::assertion(
                        (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(
                            *b"decode_coefs\0",
                        ))
                        .as_ptr(),
                        b"recon_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
                        578,
                        b"0\0" as *const u8 as *const core::ffi::c_char,
                    );
                } else {
                };
            }
        }
    } else {
        let mut tok_br: i32 = crate::simd::msac::dav1d_msac_decode_symbol_adapt4(
            &raw mut (*ts).msac,
            (*eob_cdf.offset(0)).as_mut_ptr(),
            2 as usize,
        ) as i32;
        dc_tok = (1 + tok_br) as u32;
        if dbg != 0 {
            printf(
                b"Post-dc_lo_tok[%d][%d][%d][%d]: r=%d\n\0" as *const u8
                    as *const core::ffi::c_char,
                (*t_dim).ctx as i32,
                chroma,
                0,
                dc_tok,
                (*ts).msac.rng,
            );
        }
        if tok_br == 2 {
            dc_tok = crate::simd::msac::dav1d_msac_decode_hi_tok(
                &raw mut (*ts).msac,
                (*hi_cdf.offset(0)).as_mut_ptr(),
            );
            if dbg != 0 {
                printf(
                    b"Post-dc_hi_tok[%d][%d][0][%d]: r=%d\n\0" as *const u8
                        as *const core::ffi::c_char,
                    imin((*t_dim).ctx as i32, 3),
                    chroma,
                    dc_tok,
                    (*ts).msac.rng,
                );
            }
        }
        rc = 0 as u32;
    }
    let dq_tbl: *const u16 = ((*((*ts).dq).offset((*b).seg_id as isize))[plane as usize]).as_ptr();
    let qm_tbl: *const u8 = if (*txtp as u32) < IDTX as i32 as u32 {
        (*f).qm[tx as usize][plane as usize]
    } else {
        0 as *const u8
    };
    let dq_shift: i32 = imax(0, (*t_dim).ctx as i32 - 2) as i32;
    let cf_max: i32 = !(!(127 as u32) << (if BITDEPTH == 8 { 8 } else { (*f).cur.p.bpc })) as i32;
    let mut cul_level: u32 = 0;
    let mut dc_sign_level: u32 = 0;
    if dc_tok == 0 {
        cul_level = 0 as u32;
        dc_sign_level = (1 << 6) as u32;
        if !qm_tbl.is_null() {
            current_block = 10;
        } else {
            current_block = 11;
        }
    } else {
        dc_sign_ctx = get_dc_sign_ctx(tx as i32, a, l) as i32;
        dc_sign_cdf = ((*ts).cdf.coef.dc_sign[chroma as usize][dc_sign_ctx as usize]).as_mut_ptr();
        dc_sign = crate::simd::msac::dav1d_msac_decode_bool_adapt(&raw mut (*ts).msac, dc_sign_cdf)
            as i32;
        if dbg != 0 {
            printf(
                b"Post-dc_sign[%d][%d][%d]: r=%d\n\0" as *const u8 as *const core::ffi::c_char,
                chroma,
                dc_sign_ctx,
                dc_sign,
                (*ts).msac.rng,
            );
        }
        dc_dq = *dq_tbl.offset(0) as i32;
        dc_sign_level = (dc_sign - 1 & 2 << 6) as u32;
        if !qm_tbl.is_null() {
            dc_dq = dc_dq * *qm_tbl.offset(0) as i32 + 16 >> 5;
            if dc_tok == 15 as u32 {
                dc_tok = (read_golomb(&raw mut (*ts).msac)).wrapping_add(15 as u32);
                if dbg != 0 {
                    printf(
                        b"Post-dc_residual[%d->%d]: r=%d\n\0" as *const u8
                            as *const core::ffi::c_char,
                        dc_tok.wrapping_sub(15 as u32),
                        dc_tok,
                        (*ts).msac.rng,
                    );
                }
                dc_tok &= 0xfffff as u32;
                dc_dq = ((dc_dq as u32).wrapping_mul(dc_tok) & 0xffffff as u32) as i32;
            } else {
                dc_dq = (dc_dq as u32).wrapping_mul(dc_tok) as i32 as i32;
                if !(dc_dq <= 0xffffff) as i32 as core::ffi::c_long != 0 {
                    crate::platform::assertion(
                        (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(
                            *b"decode_coefs\0",
                        ))
                        .as_ptr(),
                        b"recon_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
                        632,
                        b"dc_dq <= 0xffffff\0" as *const u8 as *const core::ffi::c_char,
                    );
                } else {
                };
            }
            cul_level = dc_tok;
            dc_dq >>= dq_shift;
            dc_dq = umin(dc_dq as u32, (cf_max + dc_sign) as u32) as i32;
            *cf.offset(0) = (if dc_sign != 0 { -dc_dq } else { dc_dq }) as coef;
            if rc != 0 {
                current_block = 10;
            } else {
                current_block = 12;
            }
        } else {
            if dc_tok == 15 as u32 {
                dc_tok = (read_golomb(&raw mut (*ts).msac)).wrapping_add(15 as u32);
                if dbg != 0 {
                    printf(
                        b"Post-dc_residual[%d->%d]: r=%d\n\0" as *const u8
                            as *const core::ffi::c_char,
                        dc_tok.wrapping_sub(15 as u32),
                        dc_tok,
                        (*ts).msac.rng,
                    );
                }
                dc_tok &= 0xfffff as u32;
                dc_dq =
                    (((dc_dq as u32).wrapping_mul(dc_tok) & 0xffffff as u32) >> dq_shift) as i32;
                dc_dq = umin(dc_dq as u32, (cf_max + dc_sign) as u32) as i32;
            } else {
                dc_dq = ((dc_dq as u32).wrapping_mul(dc_tok) >> dq_shift) as i32;
                if !(dc_dq <= cf_max) as i32 as core::ffi::c_long != 0 {
                    crate::platform::assertion(
                        (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(
                            *b"decode_coefs\0",
                        ))
                        .as_ptr(),
                        b"recon_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
                        683,
                        b"dc_dq <= cf_max\0" as *const u8 as *const core::ffi::c_char,
                    );
                } else {
                };
            }
            cul_level = dc_tok;
            *cf.offset(0) = (if dc_sign != 0 { -dc_dq } else { dc_dq }) as coef;
            if rc != 0 {
                current_block = 11;
            } else {
                current_block = 12;
            }
        }
    }
    match current_block {
        10 => {
            let ac_dq: u32 = *dq_tbl.offset(1) as u32;
            loop {
                let sign: i32 =
                    crate::simd::msac::dav1d_msac_decode_bool_equi(&raw mut (*ts).msac) as i32;
                if dbg != 0 {
                    printf(
                        b"Post-sign[%d=%d]: r=%d\n\0" as *const u8 as *const core::ffi::c_char,
                        rc,
                        sign,
                        (*ts).msac.rng,
                    );
                }
                let rc_tok: u32 = *cf.offset(rc as isize) as u32;
                let mut tok_0: u32 = 0;
                let mut dq: u32 = ac_dq
                    .wrapping_mul(*qm_tbl.offset(rc as isize) as u32)
                    .wrapping_add(16 as u32)
                    >> 5;
                let mut dq_sat: i32 = 0;
                if rc_tok >= (15 << 11) as u32 {
                    tok_0 = (read_golomb(&raw mut (*ts).msac)).wrapping_add(15 as u32);
                    if dbg != 0 {
                        printf(
                            b"Post-residual[%d=%d->%d]: r=%d\n\0" as *const u8
                                as *const core::ffi::c_char,
                            rc,
                            tok_0.wrapping_sub(15 as u32),
                            tok_0,
                            (*ts).msac.rng,
                        );
                    }
                    tok_0 &= 0xfffff as u32;
                    dq = dq.wrapping_mul(tok_0) & 0xffffff as u32;
                } else {
                    tok_0 = rc_tok >> 11;
                    dq = dq.wrapping_mul(tok_0);
                    if !(dq <= 0xffffff as u32) as i32 as core::ffi::c_long != 0 {
                        crate::platform::assertion(
                            (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(
                                *b"decode_coefs\0",
                            ))
                            .as_ptr(),
                            b"recon_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
                            660,
                            b"dq <= 0xffffff\0" as *const u8 as *const core::ffi::c_char,
                        );
                    } else {
                    };
                }
                cul_level = cul_level.wrapping_add(tok_0);
                dq >>= dq_shift;
                dq_sat = umin(dq, (cf_max + sign) as u32) as i32;
                *cf.offset(rc as isize) = (if sign != 0 { -dq_sat } else { dq_sat }) as coef;
                rc = rc_tok & 0x3ff as u32;
                if !(rc != 0) {
                    break;
                }
            }
        }
        11 => {
            let ac_dq_0: u32 = *dq_tbl.offset(1) as u32;
            loop {
                let sign_0: i32 =
                    crate::simd::msac::dav1d_msac_decode_bool_equi(&raw mut (*ts).msac) as i32;
                if dbg != 0 {
                    printf(
                        b"Post-sign[%d=%d]: r=%d\n\0" as *const u8 as *const core::ffi::c_char,
                        rc,
                        sign_0,
                        (*ts).msac.rng,
                    );
                }
                let rc_tok_0: u32 = *cf.offset(rc as isize) as u32;
                let mut tok_1: u32 = 0;
                let mut dq_0: i32 = 0;
                if rc_tok_0 >= (15 << 11) as u32 {
                    tok_1 = (read_golomb(&raw mut (*ts).msac)).wrapping_add(15 as u32);
                    if dbg != 0 {
                        printf(
                            b"Post-residual[%d=%d->%d]: r=%d\n\0" as *const u8
                                as *const core::ffi::c_char,
                            rc,
                            tok_1.wrapping_sub(15 as u32),
                            tok_1,
                            (*ts).msac.rng,
                        );
                    }
                    tok_1 &= 0xfffff as u32;
                    dq_0 = ((ac_dq_0.wrapping_mul(tok_1) & 0xffffff as u32) >> dq_shift) as i32;
                    dq_0 = umin(dq_0 as u32, (cf_max + sign_0) as u32) as i32;
                } else {
                    tok_1 = rc_tok_0 >> 11;
                    dq_0 = (ac_dq_0.wrapping_mul(tok_1) >> dq_shift) as i32;
                    if !(dq_0 <= cf_max) as i32 as core::ffi::c_long != 0 {
                        crate::platform::assertion(
                            (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(
                                *b"decode_coefs\0",
                            ))
                            .as_ptr(),
                            b"recon_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
                            715,
                            b"dq <= cf_max\0" as *const u8 as *const core::ffi::c_char,
                        );
                    } else {
                    };
                }
                cul_level = cul_level.wrapping_add(tok_1);
                *cf.offset(rc as isize) = (if sign_0 != 0 { -dq_0 } else { dq_0 }) as coef;
                rc = rc_tok_0 & 0x3ff as u32;
                if !(rc != 0) {
                    break;
                }
            }
        }
        _ => {}
    }
    *res_ctx = (umin(cul_level, 63 as u32) | dc_sign_level) as u8;
    return eob;
}
unsafe extern "C" fn read_coef_tree(
    t: *mut Dav1dTaskContext,
    bs: BlockSize,
    b: *const Av1Block,
    ytx: RectTxfmSize,
    depth: i32,
    tx_split: *const u16,
    x_off: i32,
    y_off: i32,
    mut dst: *mut pixel,
) {
    let f: *const Dav1dFrameContext = (*t).f;
    let ts: *mut Dav1dTileState = (*t).ts;
    let dsp: *const Dav1dDSPContext = &raw const (*(*f).dsp).b16;
    let t_dim: *const TxfmInfo =
        &*dav1d_txfm_dimensions.as_ptr().offset(ytx as isize) as *const TxfmInfo;
    let txw: i32 = (*t_dim).w as i32;
    let txh: i32 = (*t_dim).h as i32;
    if depth < 2
        && *tx_split.offset(depth as isize) as i32 != 0
        && *tx_split.offset(depth as isize) as i32 & 1 << y_off * 4 + x_off != 0
    {
        let sub: RectTxfmSize = (*t_dim).sub as RectTxfmSize;
        let sub_t_dim: *const TxfmInfo =
            &*dav1d_txfm_dimensions.as_ptr().offset(sub as isize) as *const TxfmInfo;
        let txsw: i32 = (*sub_t_dim).w as i32;
        let txsh: i32 = (*sub_t_dim).h as i32;
        read_coef_tree(
            t,
            bs,
            b,
            sub,
            depth + 1,
            tx_split,
            x_off * 2 + 0,
            y_off * 2 + 0,
            dst,
        );
        (*t).bx += txsw;
        if txw >= txh && (*t).bx < (*f).bw {
            read_coef_tree(
                t,
                bs,
                b,
                sub,
                depth + 1,
                tx_split,
                x_off * 2 + 1,
                y_off * 2 + 0,
                if !dst.is_null() {
                    &raw mut *dst.offset((4 * txsw) as isize)
                } else {
                    0 as *mut pixel
                },
            );
        }
        (*t).bx -= txsw;
        (*t).by += txsh;
        if txh >= txw && (*t).by < (*f).bh {
            if !dst.is_null() {
                dst = dst.offset(((4 * txsh) as isize * PXSTRIDE((*f).cur.stride[0])) as isize);
            }
            read_coef_tree(
                t,
                bs,
                b,
                sub,
                depth + 1,
                tx_split,
                x_off * 2 + 0,
                y_off * 2 + 1,
                dst,
            );
            (*t).bx += txsw;
            if txw >= txh && (*t).bx < (*f).bw {
                read_coef_tree(
                    t,
                    bs,
                    b,
                    sub,
                    depth + 1,
                    tx_split,
                    x_off * 2 + 1,
                    y_off * 2 + 1,
                    if !dst.is_null() {
                        &raw mut *dst.offset((4 * txsw) as isize)
                    } else {
                        0 as *mut pixel
                    },
                );
            }
            (*t).bx -= txsw;
        }
        (*t).by -= txsh;
    } else {
        let bx4: i32 = (*t).bx & 31;
        let by4: i32 = (*t).by & 31;
        let mut txtp: TxfmType = DCT_DCT;
        let mut cf_ctx: u8 = 0;
        let mut eob: i32 = 0;
        let mut cf: *mut coef = 0 as *mut coef;
        if (*t).frame_thread.pass != 0 {
            let p: i32 = (*t).frame_thread.pass & 1;
            if ((*ts).frame_thread[p as usize].cf.cast::<coef>()).is_null() as i32
                as core::ffi::c_long
                != 0
            {
                crate::platform::assertion(
                    (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(
                        *b"read_coef_tree\0",
                    ))
                    .as_ptr(),
                    b"recon_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
                    781,
                    b"ts->frame_thread[p].cf\0" as *const u8 as *const core::ffi::c_char,
                );
            } else {
            };
            cf = (*ts).frame_thread[p as usize].cf.cast::<coef>();
            (*ts).frame_thread[p as usize].cf =
                BitDepthPtr::new(((*ts).frame_thread[p as usize].cf.cast::<coef>()).offset(
                    (imin((*t_dim).w as i32, 8) * imin((*t_dim).h as i32, 8) * 16) as isize,
                ));
        } else {
            cf = ((*t).c2rust_unnamed.cf_16bpc).as_mut_ptr() as *mut coef;
        }
        if (*t).frame_thread.pass != 2 {
            eob = decode_coefs(
                t,
                &raw mut *((*(*t).a).lcoef).as_mut_ptr().offset(bx4 as isize),
                &raw mut *((*t).l.lcoef).as_mut_ptr().offset(by4 as isize),
                ytx,
                bs,
                b,
                0,
                0,
                cf,
                &raw mut txtp,
                &raw mut cf_ctx,
            );
            if 0 != 0
                && (*(*f).frame_hdr).frame_offset as i32 == 2
                && (*t).by >= 0
                && (*t).by < 4
                && (*t).bx >= 8
                && (*t).bx < 12
            {
                printf(
                    b"Post-y-cf-blk[tx=%d,txtp=%d,eob=%d]: r=%d\n\0" as *const u8
                        as *const core::ffi::c_char,
                    ytx as u32,
                    txtp as u32,
                    eob,
                    (*ts).msac.rng,
                );
            }
            dav1d_memset_likely_pow2(
                &raw mut *((*(*t).a).lcoef).as_mut_ptr().offset(bx4 as isize) as *mut u8
                    as *mut core::ffi::c_void,
                cf_ctx as i32,
                imin(txw, (*f).bw - (*t).bx),
            );
            dav1d_memset_likely_pow2(
                &raw mut *((*t).l.lcoef).as_mut_ptr().offset(by4 as isize) as *mut u8
                    as *mut core::ffi::c_void,
                cf_ctx as i32,
                imin(txh, (*f).bh - (*t).by),
            );
            let mut txtp_map: *mut u8 =
                &raw mut *((*t).scratch.c2rust_unnamed_0.c2rust_unnamed_0.txtp_map)
                    .as_mut_ptr()
                    .offset((by4 * 32 + bx4) as isize) as *mut u8;
            match (*t_dim).lw as i32 {
                0 => {
                    let mut y: i32 = 0;
                    while y < txh {
                        (*(&raw mut *txtp_map.offset(0) as *mut u8 as *mut alias8)).u8_0 =
                            (txtp as u32).wrapping_mul(0x1 as u32) as u8;
                        txtp_map = txtp_map.offset(32);
                        y += 1;
                    }
                }
                1 => {
                    let mut y_0: i32 = 0;
                    while y_0 < txh {
                        (*(&raw mut *txtp_map.offset(0) as *mut u8 as *mut alias16)).u16_0 =
                            (txtp as u32).wrapping_mul(0x101 as u32) as u16;
                        txtp_map = txtp_map.offset(32);
                        y_0 += 1;
                    }
                }
                2 => {
                    let mut y_1: i32 = 0;
                    while y_1 < txh {
                        (*(&raw mut *txtp_map.offset(0) as *mut u8 as *mut alias32)).u32_0 =
                            (txtp as u32).wrapping_mul(0x1010101 as u32) as u32;
                        txtp_map = txtp_map.offset(32);
                        y_1 += 1;
                    }
                }
                3 => {
                    let mut y_2: i32 = 0;
                    while y_2 < txh {
                        (*(&raw mut *txtp_map.offset(0) as *mut u8 as *mut alias64)).u64_0 =
                            (txtp as u64).wrapping_mul(0x101010101010101 as u64) as u64;
                        txtp_map = txtp_map.offset(32);
                        y_2 += 1;
                    }
                }
                4 => {
                    let mut y_3: i32 = 0;
                    while y_3 < txh {
                        memset(
                            &raw mut *txtp_map.offset(0) as *mut u8 as *mut core::ffi::c_void,
                            txtp as i32,
                            16 as usize,
                        );
                        txtp_map = txtp_map.offset(32);
                        y_3 += 1;
                    }
                }
                _ => {
                    if (0 == 0) as i32 as core::ffi::c_long != 0 {
                        crate::platform::assertion(
                            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(
                                *b"read_coef_tree\0",
                            ))
                            .as_ptr(),
                            b"recon_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
                            801,
                            b"0\0" as *const u8 as *const core::ffi::c_char,
                        );
                    } else {
                    };
                }
            }
            if (*t).frame_thread.pass == 1 {
                let fresh7 = (*ts).frame_thread[1].cbi;
                (*ts).frame_thread[1].cbi = ((*ts).frame_thread[1].cbi).offset(1);
                *fresh7 = ((eob * (1 << 5)) as u32).wrapping_add(txtp as u32) as i16;
            }
        } else {
            let fresh8 = (*ts).frame_thread[0].cbi;
            (*ts).frame_thread[0].cbi = ((*ts).frame_thread[0].cbi).offset(1);
            let cbi: i32 = *fresh8 as i32;
            eob = cbi >> 5;
            txtp = (cbi & 0x1f) as TxfmType;
        }
        if (*t).frame_thread.pass & 1 == 0 {
            if dst.is_null() as i32 as core::ffi::c_long != 0 {
                crate::platform::assertion(
                    (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(
                        *b"read_coef_tree\0",
                    ))
                    .as_ptr(),
                    b"recon_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
                    811,
                    b"dst\0" as *const u8 as *const core::ffi::c_char,
                );
            } else {
            };
            if eob >= 0 {
                if 0 != 0
                    && (*(*f).frame_hdr).frame_offset as i32 == 2
                    && (*t).by >= 0
                    && (*t).by < 4
                    && (*t).bx >= 8
                    && (*t).bx < 12
                    && DEBUG_B_PIXELS != 0
                {
                    coef_dump(
                        cf,
                        imin((*t_dim).h as i32, 8) * 4,
                        imin((*t_dim).w as i32, 8) * 4,
                        3,
                        b"dq\0" as *const u8 as *const core::ffi::c_char,
                    );
                }
                ((*dsp).itx.itxfm_add[ytx as usize][txtp as usize])
                    .expect("non-null function pointer")(
                    dst,
                    (*f).cur.stride[0],
                    cf,
                    eob,
                    (*f).bitdepth_max,
                );
                if 0 != 0
                    && (*(*f).frame_hdr).frame_offset as i32 == 2
                    && (*t).by >= 0
                    && (*t).by < 4
                    && (*t).bx >= 8
                    && (*t).bx < 12
                    && DEBUG_B_PIXELS != 0
                {
                    hex_dump(
                        dst,
                        (*f).cur.stride[0],
                        (*t_dim).w as i32 * 4,
                        (*t_dim).h as i32 * 4,
                        b"recon\0" as *const u8 as *const core::ffi::c_char,
                    );
                }
            }
        }
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_read_coef_blocks_16bpc"
)]
pub unsafe extern "C" fn dav1d_read_coef_blocks_16bpc(
    t: *mut Dav1dTaskContext,
    bs: BlockSize,
    b: *const Av1Block,
) {
    let f: *const Dav1dFrameContext = (*t).f;
    let ss_ver: i32 = ((*f).cur.p.layout as u32 == DAV1D_PIXEL_LAYOUT_I420 as i32 as u32) as i32;
    let ss_hor: i32 = ((*f).cur.p.layout as u32 != DAV1D_PIXEL_LAYOUT_I444 as i32 as u32) as i32;
    let bx4: i32 = (*t).bx & 31;
    let by4: i32 = (*t).by & 31;
    let cbx4: i32 = bx4 >> ss_hor;
    let cby4: i32 = by4 >> ss_ver;
    let b_dim: *const u8 = (dav1d_block_dimensions[bs as usize]).as_ptr();
    let bw4: i32 = *b_dim.offset(0) as i32;
    let bh4: i32 = *b_dim.offset(1) as i32;
    let cbw4: i32 = bw4 + ss_hor >> ss_hor;
    let cbh4: i32 = bh4 + ss_ver >> ss_ver;
    let has_chroma: i32 = ((*f).cur.p.layout as u32 != DAV1D_PIXEL_LAYOUT_I400 as i32 as u32
        && (bw4 > ss_hor || (*t).bx & 1 != 0)
        && (bh4 > ss_ver || (*t).by & 1 != 0)) as i32;
    if (*b).skip != 0 {
        let a: *mut BlockContext = (*t).a;
        (dav1d_memset_pow2[*b_dim.offset(2) as usize]).expect("non-null function pointer")(
            &raw mut *((*a).lcoef).as_mut_ptr().offset(bx4 as isize) as *mut u8
                as *mut core::ffi::c_void,
            0x40,
        );
        (dav1d_memset_pow2[*b_dim.offset(3) as usize]).expect("non-null function pointer")(
            &raw mut *((*t).l.lcoef).as_mut_ptr().offset(by4 as isize) as *mut u8
                as *mut core::ffi::c_void,
            0x40,
        );
        if has_chroma != 0 {
            let mut memset_cw: dav1d_memset_pow2_fn =
                dav1d_memset_pow2[ulog2(cbw4 as u32) as usize];
            let mut memset_ch: dav1d_memset_pow2_fn =
                dav1d_memset_pow2[ulog2(cbh4 as u32) as usize];
            memset_cw.expect("non-null function pointer")(
                &raw mut *(*((*a).ccoef).as_mut_ptr().offset(0))
                    .as_mut_ptr()
                    .offset(cbx4 as isize) as *mut u8 as *mut core::ffi::c_void,
                0x40,
            );
            memset_cw.expect("non-null function pointer")(
                &raw mut *(*((*a).ccoef).as_mut_ptr().offset(1))
                    .as_mut_ptr()
                    .offset(cbx4 as isize) as *mut u8 as *mut core::ffi::c_void,
                0x40,
            );
            memset_ch.expect("non-null function pointer")(
                &raw mut *(*((*t).l.ccoef).as_mut_ptr().offset(0))
                    .as_mut_ptr()
                    .offset(cby4 as isize) as *mut u8 as *mut core::ffi::c_void,
                0x40,
            );
            memset_ch.expect("non-null function pointer")(
                &raw mut *(*((*t).l.ccoef).as_mut_ptr().offset(1))
                    .as_mut_ptr()
                    .offset(cby4 as isize) as *mut u8 as *mut core::ffi::c_void,
                0x40,
            );
        }
        return;
    }
    let ts: *mut Dav1dTileState = (*t).ts;
    let w4: i32 = imin(bw4, (*f).bw - (*t).bx) as i32;
    let h4: i32 = imin(bh4, (*f).bh - (*t).by) as i32;
    let cw4: i32 = w4 + ss_hor >> ss_hor;
    let ch4: i32 = h4 + ss_ver >> ss_ver;
    if !((*t).frame_thread.pass == 1) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                *b"dav1d_read_coef_blocks_16bpc\0",
            ))
            .as_ptr(),
            b"recon_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
            857,
            b"t->frame_thread.pass == 1\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    if ((*b).skip != 0) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                *b"dav1d_read_coef_blocks_16bpc\0",
            ))
            .as_ptr(),
            b"recon_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
            858,
            b"!b->skip\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    let uv_t_dim: *const TxfmInfo =
        &*dav1d_txfm_dimensions.as_ptr().offset((*b).uvtx as isize) as *const TxfmInfo;
    let t_dim: *const TxfmInfo = &*dav1d_txfm_dimensions.as_ptr().offset(
        (if (*b).intra as i32 != 0 {
            (*b).c2rust_unnamed.c2rust_unnamed.tx as i32
        } else {
            (*b).c2rust_unnamed.c2rust_unnamed_0.max_ytx as i32
        }) as isize,
    ) as *const TxfmInfo;
    let tx_split: [u16; 2] = [
        (*b).c2rust_unnamed.c2rust_unnamed_0.tx_split0 as u16,
        (*b).c2rust_unnamed.c2rust_unnamed_0.tx_split1,
    ];
    let mut init_y: i32 = 0;
    while init_y < h4 {
        let sub_h4: i32 = imin(h4, 16 + init_y) as i32;
        let mut init_x: i32 = 0;
        while init_x < w4 {
            let sub_w4: i32 = imin(w4, init_x + 16) as i32;
            let mut y_off: i32 = (init_y != 0) as i32;
            let mut y: i32 = 0;
            let mut x: i32 = 0;
            y = init_y;
            (*t).by += init_y;
            while y < sub_h4 {
                let mut x_off: i32 = (init_x != 0) as i32;
                x = init_x;
                (*t).bx += init_x;
                while x < sub_w4 {
                    if (*b).intra == 0 {
                        read_coef_tree(
                            t,
                            bs,
                            b,
                            (*b).c2rust_unnamed.c2rust_unnamed_0.max_ytx as RectTxfmSize,
                            0,
                            tx_split.as_ptr(),
                            x_off,
                            y_off,
                            0 as *mut pixel,
                        );
                    } else {
                        let mut cf_ctx: u8 = 0x40 as u8;
                        let mut txtp: TxfmType = DCT_DCT;
                        let eob: i32 = decode_coefs(
                            t,
                            &raw mut *((*(*t).a).lcoef).as_mut_ptr().offset((bx4 + x) as isize),
                            &raw mut *((*t).l.lcoef).as_mut_ptr().offset((by4 + y) as isize),
                            (*b).c2rust_unnamed.c2rust_unnamed.tx as RectTxfmSize,
                            bs,
                            b,
                            1,
                            0,
                            (*ts).frame_thread[1].cf.cast::<coef>(),
                            &raw mut txtp,
                            &raw mut cf_ctx,
                        ) as i32;
                        if 0 != 0
                            && (*(*f).frame_hdr).frame_offset as i32 == 2
                            && (*t).by >= 0
                            && (*t).by < 4
                            && (*t).bx >= 8
                            && (*t).bx < 12
                        {
                            printf(
                                b"Post-y-cf-blk[tx=%d,txtp=%d,eob=%d]: r=%d\n\0" as *const u8
                                    as *const core::ffi::c_char,
                                (*b).c2rust_unnamed.c2rust_unnamed.tx as i32,
                                txtp as u32,
                                eob,
                                (*ts).msac.rng,
                            );
                        }
                        let fresh9 = (*ts).frame_thread[1].cbi;
                        (*ts).frame_thread[1].cbi = ((*ts).frame_thread[1].cbi).offset(1);
                        *fresh9 = ((eob * (1 << 5)) as u32).wrapping_add(txtp as u32) as i16;
                        (*ts).frame_thread[1].cf =
                            BitDepthPtr::new(((*ts).frame_thread[1].cf.cast::<coef>()).offset(
                                (imin((*t_dim).w as i32, 8) * imin((*t_dim).h as i32, 8) * 16)
                                    as isize,
                            ));
                        dav1d_memset_likely_pow2(
                            &raw mut *((*(*t).a).lcoef).as_mut_ptr().offset((bx4 + x) as isize)
                                as *mut u8 as *mut core::ffi::c_void,
                            cf_ctx as i32,
                            imin((*t_dim).w as i32, (*f).bw - (*t).bx),
                        );
                        dav1d_memset_likely_pow2(
                            &raw mut *((*t).l.lcoef).as_mut_ptr().offset((by4 + y) as isize)
                                as *mut u8 as *mut core::ffi::c_void,
                            cf_ctx as i32,
                            imin((*t_dim).h as i32, (*f).bh - (*t).by),
                        );
                    }
                    x += (*t_dim).w as i32;
                    (*t).bx += (*t_dim).w as i32;
                    x_off += 1;
                }
                (*t).bx -= x;
                y += (*t_dim).h as i32;
                (*t).by += (*t_dim).h as i32;
                y_off += 1;
            }
            (*t).by -= y;
            if !(has_chroma == 0) {
                let sub_ch4: i32 = imin(ch4, init_y + 16 >> ss_ver) as i32;
                let sub_cw4: i32 = imin(cw4, init_x + 16 >> ss_hor) as i32;
                let mut pl: i32 = 0;
                while pl < 2 {
                    y = init_y >> ss_ver;
                    (*t).by += init_y;
                    while y < sub_ch4 {
                        x = init_x >> ss_hor;
                        (*t).bx += init_x;
                        while x < sub_cw4 {
                            let mut cf_ctx_0: u8 = 0x40 as u8;
                            let mut txtp_0: TxfmType = DCT_DCT;
                            if (*b).intra == 0 {
                                txtp_0 = (*t).scratch.c2rust_unnamed_0.c2rust_unnamed_0.txtp_map
                                    [((by4 + (y << ss_ver)) * 32 + bx4 + (x << ss_hor)) as usize]
                                    as TxfmType;
                            }
                            let eob_0: i32 = decode_coefs(
                                t,
                                &raw mut *(*((*(*t).a).ccoef).as_mut_ptr().offset(pl as isize))
                                    .as_mut_ptr()
                                    .offset((cbx4 + x) as isize),
                                &raw mut *(*((*t).l.ccoef).as_mut_ptr().offset(pl as isize))
                                    .as_mut_ptr()
                                    .offset((cby4 + y) as isize),
                                (*b).uvtx as RectTxfmSize,
                                bs,
                                b,
                                (*b).intra as i32,
                                1 + pl,
                                (*ts).frame_thread[1].cf.cast::<coef>(),
                                &raw mut txtp_0,
                                &raw mut cf_ctx_0,
                            ) as i32;
                            if 0 != 0
                                && (*(*f).frame_hdr).frame_offset as i32 == 2
                                && (*t).by >= 0
                                && (*t).by < 4
                                && (*t).bx >= 8
                                && (*t).bx < 12
                            {
                                printf(
                                    b"Post-uv-cf-blk[pl=%d,tx=%d,txtp=%d,eob=%d]: r=%d\n\0"
                                        as *const u8
                                        as *const core::ffi::c_char,
                                    pl,
                                    (*b).uvtx as i32,
                                    txtp_0 as u32,
                                    eob_0,
                                    (*ts).msac.rng,
                                );
                            }
                            let fresh10 = (*ts).frame_thread[1].cbi;
                            (*ts).frame_thread[1].cbi = ((*ts).frame_thread[1].cbi).offset(1);
                            *fresh10 =
                                ((eob_0 * (1 << 5)) as u32).wrapping_add(txtp_0 as u32) as i16;
                            (*ts).frame_thread[1].cf =
                                BitDepthPtr::new(((*ts).frame_thread[1].cf.cast::<coef>()).offset(
                                    ((*uv_t_dim).w as i32 * (*uv_t_dim).h as i32 * 16) as isize,
                                ));
                            let mut ctw: i32 =
                                imin((*uv_t_dim).w as i32, (*f).bw - (*t).bx + ss_hor >> ss_hor);
                            let mut cth: i32 =
                                imin((*uv_t_dim).h as i32, (*f).bh - (*t).by + ss_ver >> ss_ver);
                            dav1d_memset_likely_pow2(
                                &raw mut *(*((*(*t).a).ccoef).as_mut_ptr().offset(pl as isize))
                                    .as_mut_ptr()
                                    .offset((cbx4 + x) as isize)
                                    as *mut u8
                                    as *mut core::ffi::c_void,
                                cf_ctx_0 as i32,
                                ctw,
                            );
                            dav1d_memset_likely_pow2(
                                &raw mut *(*((*t).l.ccoef).as_mut_ptr().offset(pl as isize))
                                    .as_mut_ptr()
                                    .offset((cby4 + y) as isize)
                                    as *mut u8
                                    as *mut core::ffi::c_void,
                                cf_ctx_0 as i32,
                                cth,
                            );
                            x += (*uv_t_dim).w as i32;
                            (*t).bx += ((*uv_t_dim).w as i32) << ss_hor;
                        }
                        (*t).bx -= x << ss_hor;
                        y += (*uv_t_dim).h as i32;
                        (*t).by += ((*uv_t_dim).h as i32) << ss_ver;
                    }
                    (*t).by -= y << ss_ver;
                    pl += 1;
                }
            }
            init_x += 16;
        }
        init_y += 16;
    }
}
unsafe extern "C" fn mc(
    t: *mut Dav1dTaskContext,
    dst8: *mut pixel,
    dst16: *mut i16,
    dst_stride: isize,
    bw4: i32,
    bh4: i32,
    bx: i32,
    by: i32,
    pl: i32,
    mv: mv,
    refp: *const Dav1dThreadPicture,
    refidx: i32,
    filter_2d: Filter2d,
) -> i32 {
    if ((dst8 != 0 as *mut core::ffi::c_void as *mut pixel) as i32
        ^ (dst16 != 0 as *mut core::ffi::c_void as *mut i16) as i32
        == 0) as i32 as core::ffi::c_long
        != 0
    {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 3], [core::ffi::c_char; 3]>(*b"mc\0")).as_ptr(),
            b"recon_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
            945,
            b"(dst8 != NULL) ^ (dst16 != NULL)\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    let f: *const Dav1dFrameContext = (*t).f;
    let ss_ver: i32 =
        (pl != 0 && (*f).cur.p.layout as u32 == DAV1D_PIXEL_LAYOUT_I420 as i32 as u32) as i32;
    let ss_hor: i32 =
        (pl != 0 && (*f).cur.p.layout as u32 != DAV1D_PIXEL_LAYOUT_I444 as i32 as u32) as i32;
    let h_mul: i32 = 4 >> ss_hor;
    let v_mul: i32 = 4 >> ss_ver;
    let mvx: i32 = mv.c2rust_unnamed.x as i32;
    let mvy: i32 = mv.c2rust_unnamed.y as i32;
    let mx: i32 = mvx & 15 >> (ss_hor == 0) as i32;
    let my: i32 = mvy & 15 >> (ss_ver == 0) as i32;
    let mut ref_stride: isize = (*refp).p.stride[(pl != 0) as i32 as usize];
    let mut ref_0: *const pixel = 0 as *const pixel;
    if (*refp).p.p.w == (*f).cur.p.w && (*refp).p.p.h == (*f).cur.p.h {
        let dx: i32 = bx * h_mul + (mvx >> 3 + ss_hor);
        let dy: i32 = by * v_mul + (mvy >> 3 + ss_ver);
        let mut w: i32 = 0;
        let mut h: i32 = 0;
        if (*refp).p.data[0] != (*f).cur.data[0] {
            w = (*f).cur.p.w + ss_hor >> ss_hor;
            h = (*f).cur.p.h + ss_ver >> ss_ver;
        } else {
            w = (*f).bw * 4 >> ss_hor;
            h = (*f).bh * 4 >> ss_ver;
        }
        if dx < (mx != 0) as i32 * 3
            || dy < (my != 0) as i32 * 3
            || dx + bw4 * h_mul + (mx != 0) as i32 * 4 > w
            || dy + bh4 * v_mul + (my != 0) as i32 * 4 > h
        {
            let emu_edge_buf: *mut pixel =
                ((*t).scratch.c2rust_unnamed.c2rust_unnamed_0.emu_edge_16bpc).as_mut_ptr()
                    as *mut pixel;
            ((*(*f).dsp).b16.mc.emu_edge).expect("non-null function pointer")(
                (bw4 * h_mul + (mx != 0) as i32 * 7) as isize,
                (bh4 * v_mul + (my != 0) as i32 * 7) as isize,
                w as isize,
                h as isize,
                (dx - (mx != 0) as i32 * 3) as isize,
                (dy - (my != 0) as i32 * 3) as isize,
                emu_edge_buf,
                (192 as usize).wrapping_mul(::core::mem::size_of::<pixel>() as usize) as isize,
                (*refp).p.data[pl as usize] as *const pixel,
                ref_stride,
            );
            ref_0 = &raw mut *emu_edge_buf
                .offset((192 * (my != 0) as i32 * 3 + (mx != 0) as i32 * 3) as isize)
                as *mut pixel;
            ref_stride =
                (192 as usize).wrapping_mul(::core::mem::size_of::<pixel>() as usize) as isize;
        } else {
            ref_0 = ((*refp).p.data[pl as usize] as *mut pixel)
                .offset((PXSTRIDE(ref_stride) * dy as isize) as isize)
                .offset(dx as isize);
        }
        if !dst8.is_null() {
            ((*(*f).dsp).b16.mc.mc[filter_2d as usize]).expect("non-null function pointer")(
                dst8,
                dst_stride,
                ref_0,
                ref_stride,
                bw4 * h_mul,
                bh4 * v_mul,
                mx << (ss_hor == 0) as i32,
                my << (ss_ver == 0) as i32,
                (*f).bitdepth_max,
            );
        } else {
            ((*(*f).dsp).b16.mc.mct[filter_2d as usize]).expect("non-null function pointer")(
                dst16,
                ref_0,
                ref_stride,
                bw4 * h_mul,
                bh4 * v_mul,
                mx << (ss_hor == 0) as i32,
                my << (ss_ver == 0) as i32,
                (*f).bitdepth_max,
            );
        }
    } else {
        if !(refp != &(*f).sr_cur as *const Dav1dThreadPicture) as i32 as core::ffi::c_long != 0 {
            crate::platform::assertion(
                (::core::mem::transmute::<[u8; 3], [core::ffi::c_char; 3]>(*b"mc\0")).as_ptr(),
                b"recon_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
                992,
                b"refp != &f->sr_cur\0" as *const u8 as *const core::ffi::c_char,
            );
        } else {
        };
        let orig_pos_y: i32 = (by * v_mul << 4) + mvy * (1 << (ss_ver == 0) as i32);
        let orig_pos_x: i32 = (bx * h_mul << 4) + mvx * (1 << (ss_hor == 0) as i32);
        let mut pos_y: i32 = 0;
        let mut pos_x: i32 = 0;
        let tmp: i64 = orig_pos_x as i64 * (*f).svc[refidx as usize][0].scale as i64
            + (((*f).svc[refidx as usize][0].scale - 0x4000) * 8) as i64;
        pos_x = apply_sign64((llabs(tmp as i64) + 128 as i64 >> 8) as i32, tmp) + 32;
        let tmp_0: i64 = orig_pos_y as i64 * (*f).svc[refidx as usize][1].scale as i64
            + (((*f).svc[refidx as usize][1].scale - 0x4000) * 8) as i64;
        pos_y = apply_sign64((llabs(tmp_0 as i64) + 128 as i64 >> 8) as i32, tmp_0) + 32;
        let left: i32 = pos_x >> 10;
        let top: i32 = pos_y >> 10;
        let right: i32 = (pos_x + (bw4 * h_mul - 1) * (*f).svc[refidx as usize][0].step >> 10) + 1;
        let bottom: i32 = (pos_y + (bh4 * v_mul - 1) * (*f).svc[refidx as usize][1].step >> 10) + 1;
        if 0 != 0
            && (*(*f).frame_hdr).frame_offset as i32 == 2
            && (*t).by >= 0
            && (*t).by < 4
            && (*t).bx >= 8
            && (*t).bx < 12
        {
            printf(
                b"Off %dx%d [%d,%d,%d], size %dx%d [%d,%d]\n\0" as *const u8
                    as *const core::ffi::c_char,
                left,
                top,
                orig_pos_x,
                (*f).svc[refidx as usize][0].scale,
                refidx,
                right - left,
                bottom - top,
                (*f).svc[refidx as usize][0].step,
                (*f).svc[refidx as usize][1].step,
            );
        }
        let w_0: i32 = (*refp).p.p.w + ss_hor >> ss_hor;
        let h_0: i32 = (*refp).p.p.h + ss_ver >> ss_ver;
        if left < 3 || top < 3 || right + 4 > w_0 || bottom + 4 > h_0 {
            let emu_edge_buf_0: *mut pixel =
                ((*t).scratch.c2rust_unnamed.c2rust_unnamed_0.emu_edge_16bpc).as_mut_ptr()
                    as *mut pixel;
            ((*(*f).dsp).b16.mc.emu_edge).expect("non-null function pointer")(
                (right - left + 7) as isize,
                (bottom - top + 7) as isize,
                w_0 as isize,
                h_0 as isize,
                (left - 3) as isize,
                (top - 3) as isize,
                emu_edge_buf_0,
                (320 as usize).wrapping_mul(::core::mem::size_of::<pixel>() as usize) as isize,
                (*refp).p.data[pl as usize] as *const pixel,
                ref_stride,
            );
            ref_0 = &raw mut *emu_edge_buf_0.offset((320 * 3 + 3) as isize) as *mut pixel;
            ref_stride =
                (320 as usize).wrapping_mul(::core::mem::size_of::<pixel>() as usize) as isize;
            if 0 != 0
                && (*(*f).frame_hdr).frame_offset as i32 == 2
                && (*t).by >= 0
                && (*t).by < 4
                && (*t).bx >= 8
                && (*t).bx < 12
            {
                printf(b"Emu\n\0" as *const u8 as *const core::ffi::c_char);
            }
        } else {
            ref_0 = ((*refp).p.data[pl as usize] as *mut pixel)
                .offset((PXSTRIDE(ref_stride) * top as isize) as isize)
                .offset(left as isize);
        }
        if !dst8.is_null() {
            ((*(*f).dsp).b16.mc.mc_scaled[filter_2d as usize]).expect("non-null function pointer")(
                dst8,
                dst_stride,
                ref_0,
                ref_stride,
                bw4 * h_mul,
                bh4 * v_mul,
                pos_x & 0x3ff,
                pos_y & 0x3ff,
                (*f).svc[refidx as usize][0].step,
                (*f).svc[refidx as usize][1].step,
                (*f).bitdepth_max,
            );
        } else {
            ((*(*f).dsp).b16.mc.mct_scaled[filter_2d as usize]).expect("non-null function pointer")(
                dst16,
                ref_0,
                ref_stride,
                bw4 * h_mul,
                bh4 * v_mul,
                pos_x & 0x3ff,
                pos_y & 0x3ff,
                (*f).svc[refidx as usize][0].step,
                (*f).svc[refidx as usize][1].step,
                (*f).bitdepth_max,
            );
        }
    }
    return 0;
}
unsafe extern "C" fn obmc(
    t: *mut Dav1dTaskContext,
    dst: *mut pixel,
    dst_stride: isize,
    b_dim: *const u8,
    pl: i32,
    bx4: i32,
    by4: i32,
    w4: i32,
    h4: i32,
) -> i32 {
    if !((*t).bx & 1 == 0 && (*t).by & 1 == 0) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 5], [core::ffi::c_char; 5]>(*b"obmc\0")).as_ptr(),
            b"recon_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
            1057,
            b"!(t->bx & 1) && !(t->by & 1)\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    let f: *const Dav1dFrameContext = (*t).f;
    let mut r: *mut *mut refmvs_block = &raw mut *((*t).rt.r)
        .as_mut_ptr()
        .offset((((*t).by & 31) + 5) as isize)
        as *mut *mut refmvs_block;
    let lap: *mut pixel =
        ((*t).scratch.c2rust_unnamed.c2rust_unnamed.lap_16bpc).as_mut_ptr() as *mut pixel;
    let ss_ver: i32 =
        (pl != 0 && (*f).cur.p.layout as u32 == DAV1D_PIXEL_LAYOUT_I420 as i32 as u32) as i32;
    let ss_hor: i32 =
        (pl != 0 && (*f).cur.p.layout as u32 != DAV1D_PIXEL_LAYOUT_I444 as i32 as u32) as i32;
    let h_mul: i32 = 4 >> ss_hor;
    let v_mul: i32 = 4 >> ss_ver;
    let mut res: i32 = 0;
    if (*t).by > (*(*t).ts).tiling.row_start
        && (pl == 0 || *b_dim.offset(0) as i32 * h_mul + *b_dim.offset(1) as i32 * v_mul >= 16)
    {
        let mut i: i32 = 0;
        let mut x: i32 = 0;
        while x < w4 && i < imin(*b_dim.offset(2) as i32, 4) {
            let a_r: *const refmvs_block = &raw mut *(*r.offset(-1 as isize))
                .offset(((*t).bx + x + 1) as isize)
                as *mut refmvs_block;
            let a_b_dim: *const u8 = (dav1d_block_dimensions[(*a_r).bs as usize]).as_ptr();
            let step4: i32 = iclip(*a_b_dim.offset(0) as i32, 2, 16) as i32;
            if (*a_r).ref_0.ref_0[0] as i32 > 0 {
                let ow4: i32 = imin(step4, *b_dim.offset(0) as i32) as i32;
                let oh4: i32 = imin(*b_dim.offset(1) as i32, 16) as i32 >> 1;
                res = mc(
                    t,
                    lap,
                    0 as *mut i16,
                    ((ow4 * h_mul) as usize).wrapping_mul(::core::mem::size_of::<pixel>() as usize)
                        as isize,
                    ow4,
                    oh4 * 3 + 3 >> 2,
                    (*t).bx + x,
                    (*t).by,
                    pl,
                    (*a_r).mv.mv[0],
                    &*((*f).refp)
                        .as_ptr()
                        .offset((*((*a_r).ref_0.ref_0).as_ptr().offset(0) as i32 - 1) as isize),
                    (*a_r).ref_0.ref_0[0] as i32 - 1,
                    dav1d_filter_2d[(*(*t).a).filter[1][(bx4 + x + 1) as usize] as usize]
                        [(*(*t).a).filter[0][(bx4 + x + 1) as usize] as usize]
                        as Filter2d,
                );
                if res != 0 {
                    return res;
                }
                ((*(*f).dsp).b16.mc.blend_h).expect("non-null function pointer")(
                    &raw mut *dst.offset((x * h_mul) as isize),
                    dst_stride,
                    lap,
                    h_mul * ow4,
                    v_mul * oh4,
                );
                i += 1;
            }
            x += step4;
        }
    }
    if (*t).bx > (*(*t).ts).tiling.col_start {
        let mut i_0: i32 = 0;
        let mut y: i32 = 0;
        while y < h4 && i_0 < imin(*b_dim.offset(3) as i32, 4) {
            let l_r: *const refmvs_block = &raw mut *(*r.offset((y + 1) as isize))
                .offset(((*t).bx - 1) as isize)
                as *mut refmvs_block;
            let l_b_dim: *const u8 = (dav1d_block_dimensions[(*l_r).bs as usize]).as_ptr();
            let step4_0: i32 = iclip(*l_b_dim.offset(1) as i32, 2, 16) as i32;
            if (*l_r).ref_0.ref_0[0] as i32 > 0 {
                let ow4_0: i32 = imin(*b_dim.offset(0) as i32, 16) as i32 >> 1;
                let oh4_0: i32 = imin(step4_0, *b_dim.offset(1) as i32) as i32;
                res = mc(
                    t,
                    lap,
                    0 as *mut i16,
                    ((h_mul * ow4_0) as usize)
                        .wrapping_mul(::core::mem::size_of::<pixel>() as usize)
                        as isize,
                    ow4_0,
                    oh4_0,
                    (*t).bx,
                    (*t).by + y,
                    pl,
                    (*l_r).mv.mv[0],
                    &*((*f).refp)
                        .as_ptr()
                        .offset((*((*l_r).ref_0.ref_0).as_ptr().offset(0) as i32 - 1) as isize),
                    (*l_r).ref_0.ref_0[0] as i32 - 1,
                    dav1d_filter_2d[(*t).l.filter[1][(by4 + y + 1) as usize] as usize]
                        [(*t).l.filter[0][(by4 + y + 1) as usize] as usize]
                        as Filter2d,
                );
                if res != 0 {
                    return res;
                }
                ((*(*f).dsp).b16.mc.blend_v).expect("non-null function pointer")(
                    &raw mut *dst.offset(
                        ((y * v_mul) as isize
                            * (PXSTRIDE as unsafe extern "C" fn(isize) -> isize)(dst_stride))
                            as isize,
                    ),
                    dst_stride,
                    lap,
                    h_mul * ow4_0,
                    v_mul * oh4_0,
                );
                i_0 += 1;
            }
            y += step4_0;
        }
    }
    return 0;
}
unsafe extern "C" fn warp_affine(
    t: *mut Dav1dTaskContext,
    mut dst8: *mut pixel,
    mut dst16: *mut i16,
    dstride: isize,
    b_dim: *const u8,
    pl: i32,
    refp: *const Dav1dThreadPicture,
    wmp: *const Dav1dWarpedMotionParams,
) -> i32 {
    if ((dst8 != 0 as *mut core::ffi::c_void as *mut pixel) as i32
        ^ (dst16 != 0 as *mut core::ffi::c_void as *mut i16) as i32
        == 0) as i32 as core::ffi::c_long
        != 0
    {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"warp_affine\0"))
                .as_ptr(),
            b"recon_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
            1121,
            b"(dst8 != NULL) ^ (dst16 != NULL)\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    let f: *const Dav1dFrameContext = (*t).f;
    let dsp: *const Dav1dDSPContext = &raw const (*(*f).dsp).b16;
    let ss_ver: i32 =
        (pl != 0 && (*f).cur.p.layout as u32 == DAV1D_PIXEL_LAYOUT_I420 as i32 as u32) as i32;
    let ss_hor: i32 =
        (pl != 0 && (*f).cur.p.layout as u32 != DAV1D_PIXEL_LAYOUT_I444 as i32 as u32) as i32;
    let h_mul: i32 = 4 >> ss_hor;
    let v_mul: i32 = 4 >> ss_ver;
    if !(*b_dim.offset(0) as i32 * h_mul & 7 == 0 && *b_dim.offset(1) as i32 * v_mul & 7 == 0)
        as i32 as core::ffi::c_long
        != 0
    {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"warp_affine\0"))
                .as_ptr(),
            b"recon_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
            1127,
            b"!((b_dim[0] * h_mul) & 7) && !((b_dim[1] * v_mul) & 7)\0" as *const u8
                as *const core::ffi::c_char,
        );
    } else {
    };
    let mat: *const i32 = ((*wmp).matrix).as_ptr();
    let width: i32 = (*refp).p.p.w + ss_hor >> ss_hor;
    let height: i32 = (*refp).p.p.h + ss_ver >> ss_ver;
    let mut y: i32 = 0;
    while y < *b_dim.offset(1) as i32 * v_mul {
        let src_y: i32 = (*t).by * 4 + ((y + 4) << ss_ver);
        let mat3_y: i64 = *mat.offset(3) as i64 * src_y as i64 + *mat.offset(0) as i64;
        let mat5_y: i64 = *mat.offset(5) as i64 * src_y as i64 + *mat.offset(1) as i64;
        let mut x: i32 = 0;
        while x < *b_dim.offset(0) as i32 * h_mul {
            let src_x: i32 = (*t).bx * 4 + ((x + 4) << ss_hor);
            let mvx: i64 = *mat.offset(2) as i64 * src_x as i64 + mat3_y >> ss_hor;
            let mvy: i64 = *mat.offset(4) as i64 * src_x as i64 + mat5_y >> ss_ver;
            let dx: i32 = (mvx >> 16) as i32 - 4;
            let mx: i32 =
                (mvx as i32 & 0xffff) - (*wmp).u.p.alpha as i32 * 4 - (*wmp).u.p.beta as i32 * 7
                    & !(0x3f);
            let dy: i32 = (mvy >> 16) as i32 - 4;
            let my: i32 =
                (mvy as i32 & 0xffff) - (*wmp).u.p.gamma as i32 * 4 - (*wmp).u.p.delta as i32 * 4
                    & !(0x3f);
            let mut ref_ptr: *const pixel = 0 as *const pixel;
            let mut ref_stride: isize = (*refp).p.stride[(pl != 0) as i32 as usize];
            if dx < 3 || dx + 8 + 4 > width || dy < 3 || dy + 8 + 4 > height {
                let emu_edge_buf: *mut pixel =
                    ((*t).scratch.c2rust_unnamed.c2rust_unnamed_0.emu_edge_16bpc).as_mut_ptr()
                        as *mut pixel;
                ((*(*f).dsp).b16.mc.emu_edge).expect("non-null function pointer")(
                    15 as isize,
                    15 as isize,
                    width as isize,
                    height as isize,
                    (dx - 3) as isize,
                    (dy - 3) as isize,
                    emu_edge_buf,
                    (32 as usize).wrapping_mul(::core::mem::size_of::<pixel>() as usize) as isize,
                    (*refp).p.data[pl as usize] as *const pixel,
                    ref_stride,
                );
                ref_ptr = &raw mut *emu_edge_buf.offset((32 * 3 + 3) as isize) as *mut pixel;
                ref_stride =
                    (32 as usize).wrapping_mul(::core::mem::size_of::<pixel>() as usize) as isize;
            } else {
                ref_ptr = ((*refp).p.data[pl as usize] as *mut pixel)
                    .offset((PXSTRIDE(ref_stride) * dy as isize) as isize)
                    .offset(dx as isize);
            }
            if !dst16.is_null() {
                ((*dsp).mc.warp8x8t).expect("non-null function pointer")(
                    &raw mut *dst16.offset(x as isize),
                    dstride,
                    ref_ptr,
                    ref_stride,
                    ((*wmp).u.abcd).as_ptr(),
                    mx,
                    my,
                    (*f).bitdepth_max,
                );
            } else {
                ((*dsp).mc.warp8x8).expect("non-null function pointer")(
                    &raw mut *dst8.offset(x as isize),
                    dstride,
                    ref_ptr,
                    ref_stride,
                    ((*wmp).u.abcd).as_ptr(),
                    mx,
                    my,
                    (*f).bitdepth_max,
                );
            }
            x += 8;
        }
        if !dst8.is_null() {
            dst8 = dst8.offset((8 as isize * PXSTRIDE(dstride)) as isize);
        } else {
            dst16 = dst16.offset((8 as isize * dstride) as isize);
        }
        y += 8;
    }
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_recon_b_intra_16bpc"
)]
pub unsafe extern "C" fn dav1d_recon_b_intra_16bpc(
    t: *mut Dav1dTaskContext,
    bs: BlockSize,
    intra_edge_flags: EdgeFlags,
    b: *const Av1Block,
) {
    let ts: *mut Dav1dTileState = (*t).ts;
    let f: *const Dav1dFrameContext = (*t).f;
    let dsp: *const Dav1dDSPContext = &raw const (*(*f).dsp).b16;
    let bx4: i32 = (*t).bx & 31;
    let by4: i32 = (*t).by & 31;
    let ss_ver: i32 = ((*f).cur.p.layout as u32 == DAV1D_PIXEL_LAYOUT_I420 as i32 as u32) as i32;
    let ss_hor: i32 = ((*f).cur.p.layout as u32 != DAV1D_PIXEL_LAYOUT_I444 as i32 as u32) as i32;
    let cbx4: i32 = bx4 >> ss_hor;
    let cby4: i32 = by4 >> ss_ver;
    let b_dim: *const u8 = (dav1d_block_dimensions[bs as usize]).as_ptr();
    let bw4: i32 = *b_dim.offset(0) as i32;
    let bh4: i32 = *b_dim.offset(1) as i32;
    let w4: i32 = imin(bw4, (*f).bw - (*t).bx) as i32;
    let h4: i32 = imin(bh4, (*f).bh - (*t).by) as i32;
    let cw4: i32 = w4 + ss_hor >> ss_hor;
    let ch4: i32 = h4 + ss_ver >> ss_ver;
    let has_chroma: i32 = ((*f).cur.p.layout as u32 != DAV1D_PIXEL_LAYOUT_I400 as i32 as u32
        && (bw4 > ss_hor || (*t).bx & 1 != 0)
        && (bh4 > ss_ver || (*t).by & 1 != 0)) as i32;
    let t_dim: *const TxfmInfo = &*dav1d_txfm_dimensions
        .as_ptr()
        .offset((*b).c2rust_unnamed.c2rust_unnamed.tx as isize)
        as *const TxfmInfo;
    let uv_t_dim: *const TxfmInfo =
        &*dav1d_txfm_dimensions.as_ptr().offset((*b).uvtx as isize) as *const TxfmInfo;
    let edge: *mut pixel = ((*t)
        .scratch
        .c2rust_unnamed_0
        .c2rust_unnamed_1
        .c2rust_unnamed_0
        .edge_16bpc)
        .as_mut_ptr()
        .offset(128);
    let cbw4: i32 = bw4 + ss_hor >> ss_hor;
    let cbh4: i32 = bh4 + ss_ver >> ss_ver;
    let intra_edge_filter_flag: i32 = ((*(*f).seq_hdr).intra_edge_filter as i32) << 10;
    let mut init_y: i32 = 0;
    while init_y < h4 {
        let sub_h4: i32 = imin(h4, 16 + init_y) as i32;
        let sub_ch4: i32 = imin(ch4, init_y + 16 >> ss_ver) as i32;
        let mut init_x: i32 = 0;
        while init_x < w4 {
            if (*b).c2rust_unnamed.c2rust_unnamed.pal_sz[0] != 0 {
                let mut dst: *mut pixel = ((*f).cur.data[0] as *mut pixel).offset(
                    (4 as isize
                        * ((*t).by as isize * PXSTRIDE((*f).cur.stride[0]) + (*t).bx as isize))
                        as isize,
                );
                let mut pal_idx: *const u8 = 0 as *const u8;
                if (*t).frame_thread.pass != 0 {
                    let p: i32 = (*t).frame_thread.pass & 1;
                    if ((*ts).frame_thread[p as usize].pal_idx).is_null() as i32
                        as core::ffi::c_long
                        != 0
                    {
                        crate::platform::assertion(
                            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                                *b"dav1d_recon_b_intra_16bpc\0",
                            ))
                            .as_ptr(),
                            b"recon_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
                            1213,
                            b"ts->frame_thread[p].pal_idx\0" as *const u8
                                as *const core::ffi::c_char,
                        );
                    } else {
                    };
                    pal_idx = (*ts).frame_thread[p as usize].pal_idx;
                    (*ts).frame_thread[p as usize].pal_idx =
                        ((*ts).frame_thread[p as usize].pal_idx).offset((bw4 * bh4 * 8) as isize);
                } else {
                    pal_idx = ((*t).scratch.c2rust_unnamed_0.pal_idx_y).as_mut_ptr();
                }
                let pal: *const pixel = if (*t).frame_thread.pass != 0 {
                    ((*((*f).frame_thread.pal.cast::<[[pixel; 8]; 3]>()).offset(
                        ((((*t).by >> 1) + ((*t).bx & 1)) as isize * ((*f).b4_stride >> 1)
                            + (((*t).bx >> 1) + ((*t).by & 1)) as isize)
                            as isize,
                    ))[0])
                        .as_mut_ptr() as *mut u16
                } else {
                    ((*t)
                        .scratch
                        .c2rust_unnamed_0
                        .c2rust_unnamed_1
                        .c2rust_unnamed_0
                        .pal_16bpc[0])
                        .as_mut_ptr()
                };
                ((*(*f).dsp).b16.ipred.pal_pred).expect("non-null function pointer")(
                    dst,
                    (*f).cur.stride[0],
                    pal,
                    pal_idx,
                    bw4 * 4,
                    bh4 * 4,
                );
                if 0 != 0
                    && (*(*f).frame_hdr).frame_offset as i32 == 2
                    && (*t).by >= 0
                    && (*t).by < 4
                    && (*t).bx >= 8
                    && (*t).bx < 12
                    && DEBUG_B_PIXELS != 0
                {
                    hex_dump(
                        dst,
                        PXSTRIDE((*f).cur.stride[0]),
                        bw4 * 4,
                        bh4 * 4,
                        b"y-pal-pred\0" as *const u8 as *const core::ffi::c_char,
                    );
                }
            }
            let intra_flags: i32 = sm_flag((*t).a, bx4) as i32
                | sm_flag(&raw mut (*t).l, by4) as i32
                | intra_edge_filter_flag;
            let sb_has_tr: i32 = (if (init_x + 16) < w4 {
                1 as u32
            } else if init_y != 0 {
                0 as u32
            } else {
                intra_edge_flags as u32 & EDGE_I444_TOP_HAS_RIGHT as i32 as u32
            }) as i32;
            let sb_has_bl: i32 = (if init_x != 0 {
                0 as u32
            } else if (init_y + 16) < h4 {
                1 as u32
            } else {
                intra_edge_flags as u32 & EDGE_I444_LEFT_HAS_BOTTOM as i32 as u32
            }) as i32;
            let mut y: i32 = 0;
            let mut x: i32 = 0;
            let sub_w4: i32 = imin(w4, init_x + 16) as i32;
            y = init_y;
            (*t).by += init_y;
            while y < sub_h4 {
                let mut dst_0: *mut pixel = ((*f).cur.data[0] as *mut pixel).offset(
                    (4 as isize
                        * ((*t).by as isize * PXSTRIDE((*f).cur.stride[0])
                            + (*t).bx as isize
                            + init_x as isize)) as isize,
                );
                x = init_x;
                (*t).bx += init_x;
                while x < sub_w4 {
                    let mut angle: i32 = 0;
                    let mut edge_flags: EdgeFlags = 0 as EdgeFlags;
                    let mut top_sb_edge: *const pixel = 0 as *const pixel;
                    let mut m: IntraPredMode = DC_PRED;
                    if !((*b).c2rust_unnamed.c2rust_unnamed.pal_sz[0] != 0) {
                        angle = (*b).c2rust_unnamed.c2rust_unnamed.y_angle as i32;
                        edge_flags = ((if (y > init_y || sb_has_tr == 0)
                            && x + (*t_dim).w as i32 >= sub_w4
                        {
                            0
                        } else {
                            EDGE_I444_TOP_HAS_RIGHT as i32
                        }) | (if x > init_x
                            || sb_has_bl == 0 && y + (*t_dim).h as i32 >= sub_h4
                        {
                            0
                        } else {
                            EDGE_I444_LEFT_HAS_BOTTOM as i32
                        })) as EdgeFlags;
                        top_sb_edge = prefilter_row(
                            (*f).ipred_edge[0].cast::<pixel>(),
                            (*t).by,
                            0,
                            (*f).sb_step,
                            (*f).sb_shift,
                            (*f).sb128w,
                        );
                        m = dav1d_prepare_intra_edges_16bpc(
                            (*t).bx,
                            ((*t).bx > (*ts).tiling.col_start) as i32,
                            (*t).by,
                            ((*t).by > (*ts).tiling.row_start) as i32,
                            (*ts).tiling.col_end,
                            (*ts).tiling.row_end,
                            edge_flags,
                            dst_0,
                            (*f).cur.stride[0],
                            top_sb_edge,
                            (*b).c2rust_unnamed.c2rust_unnamed.y_mode as IntraPredMode,
                            &raw mut angle,
                            (*t_dim).w as i32,
                            (*t_dim).h as i32,
                            (*(*f).seq_hdr).intra_edge_filter as i32,
                            edge,
                            (*f).bitdepth_max,
                        ) as IntraPredMode;
                        ((*dsp).ipred.intra_pred[m as usize]).expect("non-null function pointer")(
                            dst_0,
                            (*f).cur.stride[0],
                            edge,
                            (*t_dim).w as i32 * 4,
                            (*t_dim).h as i32 * 4,
                            angle | intra_flags,
                            4 * (*f).bw - 4 * (*t).bx,
                            4 * (*f).bh - 4 * (*t).by,
                            (*f).bitdepth_max,
                        );
                        if 0 != 0
                            && (*(*f).frame_hdr).frame_offset as i32 == 2
                            && (*t).by >= 0
                            && (*t).by < 4
                            && (*t).bx >= 8
                            && (*t).bx < 12
                            && DEBUG_B_PIXELS != 0
                        {
                            hex_dump(
                                edge.offset(-(((*t_dim).h as i32 * 4) as isize)),
                                ((*t_dim).h as i32 * 4) as isize,
                                (*t_dim).h as i32 * 4,
                                2,
                                b"l\0" as *const u8 as *const core::ffi::c_char,
                            );
                            hex_dump(
                                edge,
                                0 as isize,
                                1,
                                1,
                                b"tl\0" as *const u8 as *const core::ffi::c_char,
                            );
                            hex_dump(
                                edge.offset(1),
                                ((*t_dim).w as i32 * 4) as isize,
                                (*t_dim).w as i32 * 4,
                                2,
                                b"t\0" as *const u8 as *const core::ffi::c_char,
                            );
                            hex_dump(
                                dst_0,
                                (*f).cur.stride[0],
                                (*t_dim).w as i32 * 4,
                                (*t_dim).h as i32 * 4,
                                b"y-intra-pred\0" as *const u8 as *const core::ffi::c_char,
                            );
                        }
                    }
                    if (*b).skip == 0 {
                        let mut cf: *mut coef = 0 as *mut coef;
                        let mut eob: i32 = 0;
                        let mut txtp: TxfmType = DCT_DCT;
                        if (*t).frame_thread.pass != 0 {
                            let p_0: i32 = (*t).frame_thread.pass & 1;
                            let fresh3 = (*ts).frame_thread[p_0 as usize].cbi;
                            (*ts).frame_thread[p_0 as usize].cbi =
                                ((*ts).frame_thread[p_0 as usize].cbi).offset(1);
                            let cbi: i32 = *fresh3 as i32;
                            cf = (*ts).frame_thread[p_0 as usize].cf.cast::<coef>();
                            (*ts).frame_thread[p_0 as usize].cf = BitDepthPtr::new(
                                ((*ts).frame_thread[p_0 as usize].cf.cast::<coef>()).offset(
                                    (imin((*t_dim).w as i32, 8) * imin((*t_dim).h as i32, 8) * 16)
                                        as isize,
                                ),
                            );
                            eob = cbi >> 5;
                            txtp = (cbi & 0x1f) as TxfmType;
                        } else {
                            let mut cf_ctx: u8 = 0;
                            cf = ((*t).c2rust_unnamed.cf_16bpc).as_mut_ptr() as *mut coef;
                            eob = decode_coefs(
                                t,
                                &raw mut *((*(*t).a).lcoef).as_mut_ptr().offset((bx4 + x) as isize),
                                &raw mut *((*t).l.lcoef).as_mut_ptr().offset((by4 + y) as isize),
                                (*b).c2rust_unnamed.c2rust_unnamed.tx as RectTxfmSize,
                                bs,
                                b,
                                1,
                                0,
                                cf,
                                &raw mut txtp,
                                &raw mut cf_ctx,
                            );
                            if 0 != 0
                                && (*(*f).frame_hdr).frame_offset as i32 == 2
                                && (*t).by >= 0
                                && (*t).by < 4
                                && (*t).bx >= 8
                                && (*t).bx < 12
                            {
                                printf(
                                    b"Post-y-cf-blk[tx=%d,txtp=%d,eob=%d]: r=%d\n\0" as *const u8
                                        as *const core::ffi::c_char,
                                    (*b).c2rust_unnamed.c2rust_unnamed.tx as i32,
                                    txtp as u32,
                                    eob,
                                    (*ts).msac.rng,
                                );
                            }
                            dav1d_memset_likely_pow2(
                                &raw mut *((*(*t).a).lcoef).as_mut_ptr().offset((bx4 + x) as isize)
                                    as *mut u8
                                    as *mut core::ffi::c_void,
                                cf_ctx as i32,
                                imin((*t_dim).w as i32, (*f).bw - (*t).bx),
                            );
                            dav1d_memset_likely_pow2(
                                &raw mut *((*t).l.lcoef).as_mut_ptr().offset((by4 + y) as isize)
                                    as *mut u8
                                    as *mut core::ffi::c_void,
                                cf_ctx as i32,
                                imin((*t_dim).h as i32, (*f).bh - (*t).by),
                            );
                        }
                        if eob >= 0 {
                            if 0 != 0
                                && (*(*f).frame_hdr).frame_offset as i32 == 2
                                && (*t).by >= 0
                                && (*t).by < 4
                                && (*t).bx >= 8
                                && (*t).bx < 12
                                && DEBUG_B_PIXELS != 0
                            {
                                coef_dump(
                                    cf,
                                    imin((*t_dim).h as i32, 8) * 4,
                                    imin((*t_dim).w as i32, 8) * 4,
                                    3,
                                    b"dq\0" as *const u8 as *const core::ffi::c_char,
                                );
                            }
                            ((*dsp).itx.itxfm_add[(*b).c2rust_unnamed.c2rust_unnamed.tx as usize]
                                [txtp as usize])
                                .expect("non-null function pointer")(
                                dst_0,
                                (*f).cur.stride[0],
                                cf,
                                eob,
                                (*f).bitdepth_max,
                            );
                            if 0 != 0
                                && (*(*f).frame_hdr).frame_offset as i32 == 2
                                && (*t).by >= 0
                                && (*t).by < 4
                                && (*t).bx >= 8
                                && (*t).bx < 12
                                && DEBUG_B_PIXELS != 0
                            {
                                hex_dump(
                                    dst_0,
                                    (*f).cur.stride[0],
                                    (*t_dim).w as i32 * 4,
                                    (*t_dim).h as i32 * 4,
                                    b"recon\0" as *const u8 as *const core::ffi::c_char,
                                );
                            }
                        }
                    } else if (*t).frame_thread.pass == 0 {
                        (dav1d_memset_pow2[(*t_dim).lw as usize])
                            .expect("non-null function pointer")(
                            &raw mut *((*(*t).a).lcoef).as_mut_ptr().offset((bx4 + x) as isize)
                                as *mut u8 as *mut core::ffi::c_void,
                            0x40,
                        );
                        (dav1d_memset_pow2[(*t_dim).lh as usize])
                            .expect("non-null function pointer")(
                            &raw mut *((*t).l.lcoef).as_mut_ptr().offset((by4 + y) as isize)
                                as *mut u8 as *mut core::ffi::c_void,
                            0x40,
                        );
                    }
                    dst_0 = dst_0.offset((4 * (*t_dim).w as i32) as isize);
                    x += (*t_dim).w as i32;
                    (*t).bx += (*t_dim).w as i32;
                }
                (*t).bx -= x;
                y += (*t_dim).h as i32;
                (*t).by += (*t_dim).h as i32;
            }
            (*t).by -= y;
            if !(has_chroma == 0) {
                let stride: isize = (*f).cur.stride[1];
                if (*b).c2rust_unnamed.c2rust_unnamed.uv_mode as i32 == CFL_PRED as i32 {
                    if !(init_x == 0 && init_y == 0) as i32 as core::ffi::c_long != 0 {
                        crate::platform::assertion(
                            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                                *b"dav1d_recon_b_intra_16bpc\0",
                            ))
                            .as_ptr(),
                            b"recon_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
                            1343,
                            b"!init_x && !init_y\0" as *const u8 as *const core::ffi::c_char,
                        );
                    } else {
                    };
                    let ac: *mut i16 =
                        ((*t).scratch.c2rust_unnamed_0.c2rust_unnamed_0.ac).as_mut_ptr();
                    let mut y_src: *mut pixel = ((*f).cur.data[0] as *mut pixel)
                        .offset((4 * ((*t).bx & !ss_hor)) as isize)
                        .offset(
                            ((4 * ((*t).by & !ss_ver)) as isize * PXSTRIDE((*f).cur.stride[0]))
                                as isize,
                        );
                    let uv_off: isize = 4 as isize
                        * (((*t).bx >> ss_hor) as isize
                            + ((*t).by >> ss_ver) as isize * PXSTRIDE(stride) as isize);
                    let uv_dst: [*mut pixel; 2] = [
                        ((*f).cur.data[1] as *mut pixel).offset(uv_off as isize),
                        ((*f).cur.data[2] as *mut pixel).offset(uv_off as isize),
                    ];
                    let furthest_r: i32 =
                        (cw4 << ss_hor) + (*t_dim).w as i32 - 1 & !((*t_dim).w as i32 - 1);
                    let furthest_b: i32 =
                        (ch4 << ss_ver) + (*t_dim).h as i32 - 1 & !((*t_dim).h as i32 - 1);
                    ((*dsp).ipred.cfl_ac
                        [((*f).cur.p.layout as u32).wrapping_sub(1 as u32) as usize])
                        .expect("non-null function pointer")(
                        ac,
                        y_src,
                        (*f).cur.stride[0],
                        cbw4 - (furthest_r >> ss_hor),
                        cbh4 - (furthest_b >> ss_ver),
                        cbw4 * 4,
                        cbh4 * 4,
                    );
                    let mut pl: i32 = 0;
                    while pl < 2 {
                        if !((*b).c2rust_unnamed.c2rust_unnamed.cfl_alpha[pl as usize] == 0) {
                            let mut angle_0: i32 = 0;
                            let top_sb_edge_0: *const pixel = prefilter_row(
                                (*f).ipred_edge[(pl + 1) as usize].cast::<pixel>(),
                                (*t).by,
                                ss_ver,
                                (*f).sb_step,
                                (*f).sb_shift,
                                (*f).sb128w,
                            );
                            let xpos: i32 = (*t).bx >> ss_hor;
                            let ypos: i32 = (*t).by >> ss_ver;
                            let xstart: i32 = (*ts).tiling.col_start >> ss_hor;
                            let ystart: i32 = (*ts).tiling.row_start >> ss_ver;
                            let m_0: IntraPredMode = dav1d_prepare_intra_edges_16bpc(
                                xpos,
                                (xpos > xstart) as i32,
                                ypos,
                                (ypos > ystart) as i32,
                                (*ts).tiling.col_end >> ss_hor,
                                (*ts).tiling.row_end >> ss_ver,
                                0 as EdgeFlags,
                                uv_dst[pl as usize],
                                stride,
                                top_sb_edge_0,
                                DC_PRED,
                                &raw mut angle_0,
                                (*uv_t_dim).w as i32,
                                (*uv_t_dim).h as i32,
                                0,
                                edge,
                                (*f).bitdepth_max,
                            ) as IntraPredMode;
                            ((*dsp).ipred.cfl_pred[m_0 as usize])
                                .expect("non-null function pointer")(
                                uv_dst[pl as usize],
                                stride,
                                edge,
                                (*uv_t_dim).w as i32 * 4,
                                (*uv_t_dim).h as i32 * 4,
                                ac,
                                (*b).c2rust_unnamed.c2rust_unnamed.cfl_alpha[pl as usize] as i32,
                                (*f).bitdepth_max,
                            );
                        }
                        pl += 1;
                    }
                    if 0 != 0
                        && (*(*f).frame_hdr).frame_offset as i32 == 2
                        && (*t).by >= 0
                        && (*t).by < 4
                        && (*t).bx >= 8
                        && (*t).bx < 12
                        && DEBUG_B_PIXELS != 0
                    {
                        ac_dump(
                            ac,
                            4 * cbw4,
                            4 * cbh4,
                            b"ac\0" as *const u8 as *const core::ffi::c_char,
                        );
                        hex_dump(
                            uv_dst[0],
                            stride,
                            cbw4 * 4,
                            cbh4 * 4,
                            b"u-cfl-pred\0" as *const u8 as *const core::ffi::c_char,
                        );
                        hex_dump(
                            uv_dst[1],
                            stride,
                            cbw4 * 4,
                            cbh4 * 4,
                            b"v-cfl-pred\0" as *const u8 as *const core::ffi::c_char,
                        );
                    }
                } else if (*b).c2rust_unnamed.c2rust_unnamed.pal_sz[1] != 0 {
                    let uv_dstoff: isize = 4 as isize
                        * (((*t).bx >> ss_hor) as isize
                            + ((*t).by >> ss_ver) as isize * PXSTRIDE((*f).cur.stride[1]) as isize);
                    let mut pal_0: *const [pixel; 8] = 0 as *const [pixel; 8];
                    let mut pal_idx_0: *const u8 = 0 as *const u8;
                    if (*t).frame_thread.pass != 0 {
                        let p_1: i32 = (*t).frame_thread.pass & 1;
                        if ((*ts).frame_thread[p_1 as usize].pal_idx).is_null() as i32
                            as core::ffi::c_long
                            != 0
                        {
                            crate::platform::assertion(
                                (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                                    *b"dav1d_recon_b_intra_16bpc\0",
                                ))
                                .as_ptr(),
                                b"recon_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
                                1400,
                                b"ts->frame_thread[p].pal_idx\0" as *const u8
                                    as *const core::ffi::c_char,
                            );
                        } else {
                        };
                        pal_0 = (*((*f).frame_thread.pal.cast::<[[pixel; 8]; 3]>()).offset(
                            ((((*t).by >> 1) + ((*t).bx & 1)) as isize * ((*f).b4_stride >> 1)
                                + (((*t).bx >> 1) + ((*t).by & 1)) as isize)
                                as isize,
                        ))
                        .as_mut_ptr() as *const [pixel; 8];
                        pal_idx_0 = (*ts).frame_thread[p_1 as usize].pal_idx;
                        (*ts).frame_thread[p_1 as usize].pal_idx =
                            ((*ts).frame_thread[p_1 as usize].pal_idx)
                                .offset((cbw4 * cbh4 * 8) as isize);
                    } else {
                        pal_0 = ((*t)
                            .scratch
                            .c2rust_unnamed_0
                            .c2rust_unnamed_1
                            .c2rust_unnamed_0
                            .pal_16bpc)
                            .as_mut_ptr() as *const [pixel; 8];
                        pal_idx_0 = ((*t).scratch.c2rust_unnamed_0.pal_idx_uv).as_mut_ptr();
                    }
                    ((*(*f).dsp).b16.ipred.pal_pred).expect("non-null function pointer")(
                        ((*f).cur.data[1] as *mut pixel).offset(uv_dstoff as isize),
                        (*f).cur.stride[1],
                        (*pal_0.offset(1)).as_ptr(),
                        pal_idx_0,
                        cbw4 * 4,
                        cbh4 * 4,
                    );
                    ((*(*f).dsp).b16.ipred.pal_pred).expect("non-null function pointer")(
                        ((*f).cur.data[2] as *mut pixel).offset(uv_dstoff as isize),
                        (*f).cur.stride[1],
                        (*pal_0.offset(2)).as_ptr(),
                        pal_idx_0,
                        cbw4 * 4,
                        cbh4 * 4,
                    );
                    if 0 != 0
                        && (*(*f).frame_hdr).frame_offset as i32 == 2
                        && (*t).by >= 0
                        && (*t).by < 4
                        && (*t).bx >= 8
                        && (*t).bx < 12
                        && DEBUG_B_PIXELS != 0
                    {
                        hex_dump(
                            ((*f).cur.data[1] as *mut pixel).offset(uv_dstoff as isize),
                            PXSTRIDE((*f).cur.stride[1]),
                            cbw4 * 4,
                            cbh4 * 4,
                            b"u-pal-pred\0" as *const u8 as *const core::ffi::c_char,
                        );
                        hex_dump(
                            ((*f).cur.data[2] as *mut pixel).offset(uv_dstoff as isize),
                            PXSTRIDE((*f).cur.stride[1]),
                            cbw4 * 4,
                            cbh4 * 4,
                            b"v-pal-pred\0" as *const u8 as *const core::ffi::c_char,
                        );
                    }
                }
                let sm_uv_fl: i32 =
                    sm_uv_flag((*t).a, cbx4) as i32 | sm_uv_flag(&raw mut (*t).l, cby4) as i32;
                let uv_sb_has_tr: i32 = (if init_x + 16 >> ss_hor < cw4 {
                    1 as u32
                } else if init_y != 0 {
                    0 as u32
                } else {
                    intra_edge_flags as u32
                        & (EDGE_I420_TOP_HAS_RIGHT as i32
                            >> ((*f).cur.p.layout as u32).wrapping_sub(1 as u32))
                            as u32
                }) as i32;
                let uv_sb_has_bl: i32 = (if init_x != 0 {
                    0 as u32
                } else if init_y + 16 >> ss_ver < ch4 {
                    1 as u32
                } else {
                    intra_edge_flags as u32
                        & (EDGE_I420_LEFT_HAS_BOTTOM as i32
                            >> ((*f).cur.p.layout as u32).wrapping_sub(1 as u32))
                            as u32
                }) as i32;
                let sub_cw4: i32 = imin(cw4, init_x + 16 >> ss_hor) as i32;
                let mut pl_0: i32 = 0;
                while pl_0 < 2 {
                    y = init_y >> ss_ver;
                    (*t).by += init_y;
                    while y < sub_ch4 {
                        let mut dst_1: *mut pixel =
                            ((*f).cur.data[(1 + pl_0) as usize] as *mut pixel).offset(
                                (4 as isize
                                    * (((*t).by >> ss_ver) as isize * PXSTRIDE(stride)
                                        + ((*t).bx + init_x >> ss_hor) as isize))
                                    as isize,
                            );
                        x = init_x >> ss_hor;
                        (*t).bx += init_x;
                        while x < sub_cw4 {
                            let mut angle_1: i32 = 0;
                            let mut edge_flags_0: EdgeFlags = 0 as EdgeFlags;
                            let mut top_sb_edge_1: *const pixel = 0 as *const pixel;
                            let mut uv_mode: IntraPredMode = DC_PRED;
                            let mut xpos_0: i32 = 0;
                            let mut ypos_0: i32 = 0;
                            let mut xstart_0: i32 = 0;
                            let mut ystart_0: i32 = 0;
                            let mut m_1: IntraPredMode = DC_PRED;
                            if !((*b).c2rust_unnamed.c2rust_unnamed.uv_mode as i32
                                == CFL_PRED as i32
                                && (*b).c2rust_unnamed.c2rust_unnamed.cfl_alpha[pl_0 as usize]
                                    as i32
                                    != 0
                                || (*b).c2rust_unnamed.c2rust_unnamed.pal_sz[1] as i32 != 0)
                            {
                                angle_1 = (*b).c2rust_unnamed.c2rust_unnamed.uv_angle as i32;
                                edge_flags_0 = ((if (y > init_y >> ss_ver || uv_sb_has_tr == 0)
                                    && x + (*uv_t_dim).w as i32 >= sub_cw4
                                {
                                    0
                                } else {
                                    EDGE_I444_TOP_HAS_RIGHT as i32
                                }) | (if x > init_x >> ss_hor
                                    || uv_sb_has_bl == 0 && y + (*uv_t_dim).h as i32 >= sub_ch4
                                {
                                    0
                                } else {
                                    EDGE_I444_LEFT_HAS_BOTTOM as i32
                                })) as EdgeFlags;
                                top_sb_edge_1 = prefilter_row(
                                    (*f).ipred_edge[(pl_0 + 1) as usize].cast::<pixel>(),
                                    (*t).by,
                                    ss_ver,
                                    (*f).sb_step,
                                    (*f).sb_shift,
                                    (*f).sb128w,
                                );
                                uv_mode = (if (*b).c2rust_unnamed.c2rust_unnamed.uv_mode as i32
                                    == CFL_PRED as i32
                                {
                                    DC_PRED as i32
                                } else {
                                    (*b).c2rust_unnamed.c2rust_unnamed.uv_mode as i32
                                }) as IntraPredMode;
                                xpos_0 = (*t).bx >> ss_hor;
                                ypos_0 = (*t).by >> ss_ver;
                                xstart_0 = (*ts).tiling.col_start >> ss_hor;
                                ystart_0 = (*ts).tiling.row_start >> ss_ver;
                                m_1 = dav1d_prepare_intra_edges_16bpc(
                                    xpos_0,
                                    (xpos_0 > xstart_0) as i32,
                                    ypos_0,
                                    (ypos_0 > ystart_0) as i32,
                                    (*ts).tiling.col_end >> ss_hor,
                                    (*ts).tiling.row_end >> ss_ver,
                                    edge_flags_0,
                                    dst_1,
                                    stride,
                                    top_sb_edge_1,
                                    uv_mode,
                                    &raw mut angle_1,
                                    (*uv_t_dim).w as i32,
                                    (*uv_t_dim).h as i32,
                                    (*(*f).seq_hdr).intra_edge_filter as i32,
                                    edge,
                                    (*f).bitdepth_max,
                                ) as IntraPredMode;
                                angle_1 |= intra_edge_filter_flag;
                                ((*dsp).ipred.intra_pred[m_1 as usize])
                                    .expect("non-null function pointer")(
                                    dst_1,
                                    stride,
                                    edge,
                                    (*uv_t_dim).w as i32 * 4,
                                    (*uv_t_dim).h as i32 * 4,
                                    angle_1 | sm_uv_fl,
                                    4 * (*f).bw + ss_hor - 4 * ((*t).bx & !ss_hor) >> ss_hor,
                                    4 * (*f).bh + ss_ver - 4 * ((*t).by & !ss_ver) >> ss_ver,
                                    (*f).bitdepth_max,
                                );
                                if 0 != 0
                                    && (*(*f).frame_hdr).frame_offset as i32 == 2
                                    && (*t).by >= 0
                                    && (*t).by < 4
                                    && (*t).bx >= 8
                                    && (*t).bx < 12
                                    && DEBUG_B_PIXELS != 0
                                {
                                    hex_dump(
                                        edge.offset(-(((*uv_t_dim).h as i32 * 4) as isize)),
                                        ((*uv_t_dim).h as i32 * 4) as isize,
                                        (*uv_t_dim).h as i32 * 4,
                                        2,
                                        b"l\0" as *const u8 as *const core::ffi::c_char,
                                    );
                                    hex_dump(
                                        edge,
                                        0 as isize,
                                        1,
                                        1,
                                        b"tl\0" as *const u8 as *const core::ffi::c_char,
                                    );
                                    hex_dump(
                                        edge.offset(1),
                                        ((*uv_t_dim).w as i32 * 4) as isize,
                                        (*uv_t_dim).w as i32 * 4,
                                        2,
                                        b"t\0" as *const u8 as *const core::ffi::c_char,
                                    );
                                    hex_dump(
                                        dst_1,
                                        stride,
                                        (*uv_t_dim).w as i32 * 4,
                                        (*uv_t_dim).h as i32 * 4,
                                        if pl_0 != 0 {
                                            b"v-intra-pred\0" as *const u8
                                                as *const core::ffi::c_char
                                        } else {
                                            b"u-intra-pred\0" as *const u8
                                                as *const core::ffi::c_char
                                        },
                                    );
                                }
                            }
                            if (*b).skip == 0 {
                                let mut txtp_0: TxfmType = DCT_DCT;
                                let mut eob_0: i32 = 0;
                                let mut cf_0: *mut coef = 0 as *mut coef;
                                if (*t).frame_thread.pass != 0 {
                                    let p_2: i32 = (*t).frame_thread.pass & 1;
                                    let fresh4 = (*ts).frame_thread[p_2 as usize].cbi;
                                    (*ts).frame_thread[p_2 as usize].cbi =
                                        ((*ts).frame_thread[p_2 as usize].cbi).offset(1);
                                    let cbi_0: i32 = *fresh4 as i32;
                                    cf_0 = (*ts).frame_thread[p_2 as usize].cf.cast::<coef>();
                                    (*ts).frame_thread[p_2 as usize].cf = BitDepthPtr::new(
                                        ((*ts).frame_thread[p_2 as usize].cf.cast::<coef>())
                                            .offset(
                                                ((*uv_t_dim).w as i32 * (*uv_t_dim).h as i32 * 16)
                                                    as isize,
                                            ),
                                    );
                                    eob_0 = cbi_0 >> 5;
                                    txtp_0 = (cbi_0 & 0x1f) as TxfmType;
                                } else {
                                    let mut cf_ctx_0: u8 = 0;
                                    cf_0 = ((*t).c2rust_unnamed.cf_16bpc).as_mut_ptr() as *mut coef;
                                    eob_0 = decode_coefs(
                                        t,
                                        &raw mut *(*((*(*t).a).ccoef)
                                            .as_mut_ptr()
                                            .offset(pl_0 as isize))
                                        .as_mut_ptr()
                                        .offset((cbx4 + x) as isize),
                                        &raw mut *(*((*t).l.ccoef)
                                            .as_mut_ptr()
                                            .offset(pl_0 as isize))
                                        .as_mut_ptr()
                                        .offset((cby4 + y) as isize),
                                        (*b).uvtx as RectTxfmSize,
                                        bs,
                                        b,
                                        1,
                                        1 + pl_0,
                                        cf_0,
                                        &raw mut txtp_0,
                                        &raw mut cf_ctx_0,
                                    );
                                    if 0 != 0
                                        && (*(*f).frame_hdr).frame_offset as i32 == 2
                                        && (*t).by >= 0
                                        && (*t).by < 4
                                        && (*t).bx >= 8
                                        && (*t).bx < 12
                                    {
                                        printf(
                                            b"Post-uv-cf-blk[pl=%d,tx=%d,txtp=%d,eob=%d]: r=%d [x=%d,cbx4=%d]\n\0"
                                                as *const u8 as *const core::ffi::c_char,
                                            pl_0,
                                            (*b).uvtx as i32,
                                            txtp_0 as u32,
                                            eob_0,
                                            (*ts).msac.rng,
                                            x,
                                            cbx4,
                                        );
                                    }
                                    let mut ctw: i32 = imin(
                                        (*uv_t_dim).w as i32,
                                        (*f).bw - (*t).bx + ss_hor >> ss_hor,
                                    );
                                    let mut cth: i32 = imin(
                                        (*uv_t_dim).h as i32,
                                        (*f).bh - (*t).by + ss_ver >> ss_ver,
                                    );
                                    dav1d_memset_likely_pow2(
                                        &raw mut *(*((*(*t).a).ccoef)
                                            .as_mut_ptr()
                                            .offset(pl_0 as isize))
                                        .as_mut_ptr()
                                        .offset((cbx4 + x) as isize)
                                            as *mut u8
                                            as *mut core::ffi::c_void,
                                        cf_ctx_0 as i32,
                                        ctw,
                                    );
                                    dav1d_memset_likely_pow2(
                                        &raw mut *(*((*t).l.ccoef)
                                            .as_mut_ptr()
                                            .offset(pl_0 as isize))
                                        .as_mut_ptr()
                                        .offset((cby4 + y) as isize)
                                            as *mut u8
                                            as *mut core::ffi::c_void,
                                        cf_ctx_0 as i32,
                                        cth,
                                    );
                                }
                                if eob_0 >= 0 {
                                    if 0 != 0
                                        && (*(*f).frame_hdr).frame_offset as i32 == 2
                                        && (*t).by >= 0
                                        && (*t).by < 4
                                        && (*t).bx >= 8
                                        && (*t).bx < 12
                                        && DEBUG_B_PIXELS != 0
                                    {
                                        coef_dump(
                                            cf_0,
                                            (*uv_t_dim).h as i32 * 4,
                                            (*uv_t_dim).w as i32 * 4,
                                            3,
                                            b"dq\0" as *const u8 as *const core::ffi::c_char,
                                        );
                                    }
                                    ((*dsp).itx.itxfm_add[(*b).uvtx as usize][txtp_0 as usize])
                                        .expect("non-null function pointer")(
                                        dst_1,
                                        stride,
                                        cf_0,
                                        eob_0,
                                        (*f).bitdepth_max,
                                    );
                                    if 0 != 0
                                        && (*(*f).frame_hdr).frame_offset as i32 == 2
                                        && (*t).by >= 0
                                        && (*t).by < 4
                                        && (*t).bx >= 8
                                        && (*t).bx < 12
                                        && DEBUG_B_PIXELS != 0
                                    {
                                        hex_dump(
                                            dst_1,
                                            stride,
                                            (*uv_t_dim).w as i32 * 4,
                                            (*uv_t_dim).h as i32 * 4,
                                            b"recon\0" as *const u8 as *const core::ffi::c_char,
                                        );
                                    }
                                }
                            } else if (*t).frame_thread.pass == 0 {
                                (dav1d_memset_pow2[(*uv_t_dim).lw as usize])
                                    .expect("non-null function pointer")(
                                    &raw mut *(*((*(*t).a).ccoef)
                                        .as_mut_ptr()
                                        .offset(pl_0 as isize))
                                    .as_mut_ptr()
                                    .offset((cbx4 + x) as isize)
                                        as *mut u8
                                        as *mut core::ffi::c_void,
                                    0x40,
                                );
                                (dav1d_memset_pow2[(*uv_t_dim).lh as usize])
                                    .expect("non-null function pointer")(
                                    &raw mut *(*((*t).l.ccoef).as_mut_ptr().offset(pl_0 as isize))
                                        .as_mut_ptr()
                                        .offset((cby4 + y) as isize)
                                        as *mut u8
                                        as *mut core::ffi::c_void,
                                    0x40,
                                );
                            }
                            dst_1 = dst_1.offset(((*uv_t_dim).w as i32 * 4) as isize);
                            x += (*uv_t_dim).w as i32;
                            (*t).bx += ((*uv_t_dim).w as i32) << ss_hor;
                        }
                        (*t).bx -= x << ss_hor;
                        y += (*uv_t_dim).h as i32;
                        (*t).by += ((*uv_t_dim).h as i32) << ss_ver;
                    }
                    (*t).by -= y << ss_ver;
                    pl_0 += 1;
                }
            }
            init_x += 16;
        }
        init_y += 16;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_recon_b_inter_16bpc"
)]
pub unsafe extern "C" fn dav1d_recon_b_inter_16bpc(
    t: *mut Dav1dTaskContext,
    bs: BlockSize,
    b: *const Av1Block,
) -> i32 {
    let ts: *mut Dav1dTileState = (*t).ts;
    let f: *const Dav1dFrameContext = (*t).f;
    let dsp: *const Dav1dDSPContext = &raw const (*(*f).dsp).b16;
    let bx4: i32 = (*t).bx & 31;
    let by4: i32 = (*t).by & 31;
    let ss_ver: i32 = ((*f).cur.p.layout as u32 == DAV1D_PIXEL_LAYOUT_I420 as i32 as u32) as i32;
    let ss_hor: i32 = ((*f).cur.p.layout as u32 != DAV1D_PIXEL_LAYOUT_I444 as i32 as u32) as i32;
    let cbx4: i32 = bx4 >> ss_hor;
    let cby4: i32 = by4 >> ss_ver;
    let b_dim: *const u8 = (dav1d_block_dimensions[bs as usize]).as_ptr();
    let bw4: i32 = *b_dim.offset(0) as i32;
    let bh4: i32 = *b_dim.offset(1) as i32;
    let w4: i32 = imin(bw4, (*f).bw - (*t).bx) as i32;
    let h4: i32 = imin(bh4, (*f).bh - (*t).by) as i32;
    let has_chroma: i32 = ((*f).cur.p.layout as u32 != DAV1D_PIXEL_LAYOUT_I400 as i32 as u32
        && (bw4 > ss_hor || (*t).bx & 1 != 0)
        && (bh4 > ss_ver || (*t).by & 1 != 0)) as i32;
    let chr_layout_idx: i32 = (if (*f).cur.p.layout as u32 == DAV1D_PIXEL_LAYOUT_I400 as i32 as u32
    {
        0 as u32
    } else {
        (DAV1D_PIXEL_LAYOUT_I444 as i32 as u32).wrapping_sub((*f).cur.p.layout as u32)
    }) as i32;
    let mut res: i32 = 0;
    let cbh4: i32 = bh4 + ss_ver >> ss_ver;
    let cbw4: i32 = bw4 + ss_hor >> ss_hor;
    let mut dst: *mut pixel = ((*f).cur.data[0] as *mut pixel).offset(
        (4 as isize * ((*t).by as isize * PXSTRIDE((*f).cur.stride[0]) + (*t).bx as isize))
            as isize,
    );
    let uvdstoff: isize = 4 as isize
        * (((*t).bx >> ss_hor) as isize
            + ((*t).by >> ss_ver) as isize * PXSTRIDE((*f).cur.stride[1]) as isize);
    if (*(*f).frame_hdr).frame_type as u32 & 1 as u32 == 0 {
        if ((*(*f).frame_hdr).super_res.enabled != 0) as i32 as core::ffi::c_long != 0 {
            crate::platform::assertion(
                (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                    *b"dav1d_recon_b_inter_16bpc\0",
                ))
                .as_ptr(),
                b"recon_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
                1585,
                b"!f->frame_hdr->super_res.enabled\0" as *const u8 as *const core::ffi::c_char,
            );
        } else {
        };
        res = mc(
            t,
            dst,
            0 as *mut i16,
            (*f).cur.stride[0],
            bw4,
            bh4,
            (*t).bx,
            (*t).by,
            0,
            (*b).c2rust_unnamed
                .c2rust_unnamed_0
                .c2rust_unnamed
                .c2rust_unnamed
                .mv[0],
            &(*f).sr_cur,
            0,
            FILTER_2D_BILINEAR,
        );
        if res != 0 {
            return res;
        }
        if has_chroma != 0 {
            let mut pl: i32 = 1;
            while pl < 3 {
                res = mc(
                    t,
                    ((*f).cur.data[pl as usize] as *mut pixel).offset(uvdstoff as isize),
                    0 as *mut i16,
                    (*f).cur.stride[1],
                    bw4 << (bw4 == ss_hor) as i32,
                    bh4 << (bh4 == ss_ver) as i32,
                    (*t).bx & !ss_hor,
                    (*t).by & !ss_ver,
                    pl,
                    (*b).c2rust_unnamed
                        .c2rust_unnamed_0
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .mv[0],
                    &(*f).sr_cur,
                    0,
                    FILTER_2D_BILINEAR,
                );
                if res != 0 {
                    return res;
                }
                pl += 1;
            }
        }
    } else if (*b).c2rust_unnamed.c2rust_unnamed_0.comp_type as i32 == COMP_INTER_NONE as i32 {
        let mut is_sub8x8: i32 = 0;
        let mut r: *const *mut refmvs_block = 0 as *const *mut refmvs_block;
        let refp: *const Dav1dThreadPicture = &*((*f).refp).as_ptr().offset(
            *((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0)
                .as_ptr()
                .offset(0) as isize,
        ) as *const Dav1dThreadPicture;
        let filter_2d: Filter2d = (*b).c2rust_unnamed.c2rust_unnamed_0.filter2d as Filter2d;
        if imin(bw4, bh4) > 1
            && ((*b).c2rust_unnamed.c2rust_unnamed_0.inter_mode as i32 == GLOBALMV as i32
                && (*f).gmv_warp_allowed[(*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[0] as usize]
                    as i32
                    != 0
                || (*b).c2rust_unnamed.c2rust_unnamed_0.motion_mode as i32 == MM_WARP as i32
                    && (*t).warpmv.type_0 as u32 > DAV1D_WM_TYPE_TRANSLATION as i32 as u32)
        {
            res = warp_affine(
                t,
                dst,
                0 as *mut i16,
                (*f).cur.stride[0],
                b_dim,
                0,
                refp,
                if (*b).c2rust_unnamed.c2rust_unnamed_0.motion_mode as i32 == MM_WARP as i32 {
                    &raw mut (*t).warpmv
                } else {
                    &raw mut *((*(*f).frame_hdr).gmv).as_mut_ptr().offset(
                        *((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0)
                            .as_ptr()
                            .offset(0) as isize,
                    )
                },
            );
            if res != 0 {
                return res;
            }
        } else {
            res = mc(
                t,
                dst,
                0 as *mut i16,
                (*f).cur.stride[0],
                bw4,
                bh4,
                (*t).bx,
                (*t).by,
                0,
                (*b).c2rust_unnamed
                    .c2rust_unnamed_0
                    .c2rust_unnamed
                    .c2rust_unnamed
                    .mv[0],
                refp,
                (*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[0] as i32,
                filter_2d,
            );
            if res != 0 {
                return res;
            }
            if (*b).c2rust_unnamed.c2rust_unnamed_0.motion_mode as i32 == MM_OBMC as i32 {
                res = obmc(t, dst, (*f).cur.stride[0], b_dim, 0, bx4, by4, w4, h4);
                if res != 0 {
                    return res;
                }
            }
        }
        if (*b).c2rust_unnamed.c2rust_unnamed_0.interintra_type != 0 {
            let tl_edge: *mut pixel = ((*t)
                .scratch
                .c2rust_unnamed_0
                .c2rust_unnamed_1
                .c2rust_unnamed_0
                .edge_16bpc)
                .as_mut_ptr()
                .offset(32);
            let mut m: IntraPredMode = (if (*b)
                .c2rust_unnamed
                .c2rust_unnamed_0
                .c2rust_unnamed
                .c2rust_unnamed
                .interintra_mode as i32
                == II_SMOOTH_PRED as i32
            {
                SMOOTH_PRED as i32
            } else {
                (*b).c2rust_unnamed
                    .c2rust_unnamed_0
                    .c2rust_unnamed
                    .c2rust_unnamed
                    .interintra_mode as i32
            }) as IntraPredMode;
            let tmp: *mut pixel = ((*t)
                .scratch
                .c2rust_unnamed_0
                .c2rust_unnamed_1
                .c2rust_unnamed_0
                .interintra_16bpc)
                .as_mut_ptr() as *mut pixel;
            let mut angle: i32 = 0;
            let top_sb_edge: *const pixel = prefilter_row(
                (*f).ipred_edge[0].cast::<pixel>(),
                (*t).by,
                0,
                (*f).sb_step,
                (*f).sb_shift,
                (*f).sb128w,
            );
            m = dav1d_prepare_intra_edges_16bpc(
                (*t).bx,
                ((*t).bx > (*ts).tiling.col_start) as i32,
                (*t).by,
                ((*t).by > (*ts).tiling.row_start) as i32,
                (*ts).tiling.col_end,
                (*ts).tiling.row_end,
                0 as EdgeFlags,
                dst,
                (*f).cur.stride[0],
                top_sb_edge,
                m,
                &raw mut angle,
                bw4,
                bh4,
                0,
                tl_edge,
                (*f).bitdepth_max,
            );
            ((*dsp).ipred.intra_pred[m as usize]).expect("non-null function pointer")(
                tmp,
                ((4 * bw4) as usize).wrapping_mul(::core::mem::size_of::<pixel>() as usize)
                    as isize,
                tl_edge,
                bw4 * 4,
                bh4 * 4,
                0,
                0,
                0,
                (*f).bitdepth_max,
            );
            ((*dsp).mc.blend).expect("non-null function pointer")(
                dst,
                (*f).cur.stride[0],
                tmp,
                bw4 * 4,
                bh4 * 4,
                (&raw mut dav1d_masks as *mut Dav1dMasks as usize).wrapping_add(
                    ((if (*b).c2rust_unnamed.c2rust_unnamed_0.interintra_type as i32
                        == INTER_INTRA_BLEND as i32
                    {
                        dav1d_masks.offsets[0]
                            [(bs as u32).wrapping_sub(BS_32x32 as i32 as u32) as usize]
                            .ii[(*b)
                            .c2rust_unnamed
                            .c2rust_unnamed_0
                            .c2rust_unnamed
                            .c2rust_unnamed
                            .interintra_mode as usize] as i32
                    } else {
                        dav1d_masks.offsets[0]
                            [(bs as u32).wrapping_sub(BS_32x32 as i32 as u32) as usize]
                            .wedge[0][(*b)
                            .c2rust_unnamed
                            .c2rust_unnamed_0
                            .c2rust_unnamed
                            .c2rust_unnamed
                            .wedge_idx as usize] as i32
                    }) as usize)
                        .wrapping_mul(8 as usize),
                ) as *const u8,
            );
        }
        if !(has_chroma == 0) {
            is_sub8x8 = (bw4 == ss_hor || bh4 == ss_ver) as i32;
            r = 0 as *const *mut refmvs_block;
            if is_sub8x8 != 0 {
                if !(ss_hor == 1) as i32 as core::ffi::c_long != 0 {
                    crate::platform::assertion(
                        (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                            *b"dav1d_recon_b_inter_16bpc\0",
                        ))
                        .as_ptr(),
                        b"recon_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
                        1648,
                        b"ss_hor == 1\0" as *const u8 as *const core::ffi::c_char,
                    );
                } else {
                };
                r = &raw mut *((*t).rt.r)
                    .as_mut_ptr()
                    .offset((((*t).by & 31) + 5) as isize)
                    as *mut *mut refmvs_block;
                if bw4 == 1 {
                    is_sub8x8 &= ((*(*r.offset(0)).offset(((*t).bx - 1) as isize)).ref_0.ref_0[0]
                        as i32
                        > 0) as i32;
                }
                if bh4 == ss_ver {
                    is_sub8x8 &= ((*(*r.offset(-1 as isize)).offset((*t).bx as isize))
                        .ref_0
                        .ref_0[0] as i32
                        > 0) as i32;
                }
                if bw4 == 1 && bh4 == ss_ver {
                    is_sub8x8 &= ((*(*r.offset(-1 as isize)).offset(((*t).bx - 1) as isize))
                        .ref_0
                        .ref_0[0] as i32
                        > 0) as i32;
                }
            }
            if is_sub8x8 != 0 {
                if !(ss_hor == 1) as i32 as core::ffi::c_long != 0 {
                    crate::platform::assertion(
                        (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                            *b"dav1d_recon_b_inter_16bpc\0",
                        ))
                        .as_ptr(),
                        b"recon_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
                        1658,
                        b"ss_hor == 1\0" as *const u8 as *const core::ffi::c_char,
                    );
                } else {
                };
                let mut h_off: isize = 0 as isize;
                let mut v_off: isize = 0 as isize;
                if bw4 == 1 && bh4 == ss_ver {
                    let mut pl_0: i32 = 0;
                    while pl_0 < 2 {
                        res = mc(
                            t,
                            ((*f).cur.data[(1 + pl_0) as usize] as *mut pixel)
                                .offset(uvdstoff as isize),
                            0 as *mut i16,
                            (*f).cur.stride[1],
                            bw4,
                            bh4,
                            (*t).bx - 1,
                            (*t).by - 1,
                            1 + pl_0,
                            (*(*r.offset(-1 as isize)).offset(((*t).bx - 1) as isize))
                                .mv
                                .mv[0],
                            &*((*f).refp).as_ptr().offset(
                                (*((*(*r.offset(-1 as isize)).offset(((*t).bx - 1) as isize))
                                    .ref_0
                                    .ref_0)
                                    .as_mut_ptr()
                                    .offset(0) as i32
                                    - 1) as isize,
                            ),
                            (*(*r.offset(-1 as isize)).offset(((*t).bx - 1) as isize))
                                .ref_0
                                .ref_0[0] as i32
                                - 1,
                            (if (*t).frame_thread.pass != 2 {
                                (*t).tl_4x4_filter as u32
                            } else {
                                (*((*f).frame_thread.b).offset(
                                    (((*t).by - 1) as isize * (*f).b4_stride + (*t).bx as isize
                                        - 1 as isize) as isize,
                                ))
                                .c2rust_unnamed
                                .c2rust_unnamed_0
                                .filter2d as u32
                            }) as Filter2d,
                        );
                        if res != 0 {
                            return res;
                        }
                        pl_0 += 1;
                    }
                    v_off = 2 as isize * PXSTRIDE((*f).cur.stride[1]);
                    h_off = 2 as isize;
                }
                if bw4 == 1 {
                    let left_filter_2d: Filter2d = dav1d_filter_2d
                        [(*t).l.filter[1][by4 as usize] as usize]
                        [(*t).l.filter[0][by4 as usize] as usize]
                        as Filter2d;
                    let mut pl_1: i32 = 0;
                    while pl_1 < 2 {
                        res = mc(
                            t,
                            ((*f).cur.data[(1 + pl_1) as usize] as *mut pixel)
                                .offset(uvdstoff as isize)
                                .offset(v_off as isize),
                            0 as *mut i16,
                            (*f).cur.stride[1],
                            bw4,
                            bh4,
                            (*t).bx - 1,
                            (*t).by,
                            1 + pl_1,
                            (*(*r.offset(0)).offset(((*t).bx - 1) as isize)).mv.mv[0],
                            &*((*f).refp).as_ptr().offset(
                                (*((*(*r.offset(0)).offset(((*t).bx - 1) as isize)).ref_0.ref_0)
                                    .as_mut_ptr()
                                    .offset(0) as i32
                                    - 1) as isize,
                            ),
                            (*(*r.offset(0)).offset(((*t).bx - 1) as isize)).ref_0.ref_0[0] as i32
                                - 1,
                            (if (*t).frame_thread.pass != 2 {
                                left_filter_2d as u32
                            } else {
                                (*((*f).frame_thread.b).offset(
                                    ((*t).by as isize * (*f).b4_stride + (*t).bx as isize
                                        - 1 as isize) as isize,
                                ))
                                .c2rust_unnamed
                                .c2rust_unnamed_0
                                .filter2d as u32
                            }) as Filter2d,
                        );
                        if res != 0 {
                            return res;
                        }
                        pl_1 += 1;
                    }
                    h_off = 2 as isize;
                }
                if bh4 == ss_ver {
                    let top_filter_2d: Filter2d = dav1d_filter_2d
                        [(*(*t).a).filter[1][bx4 as usize] as usize]
                        [(*(*t).a).filter[0][bx4 as usize] as usize]
                        as Filter2d;
                    let mut pl_2: i32 = 0;
                    while pl_2 < 2 {
                        res = mc(
                            t,
                            ((*f).cur.data[(1 + pl_2) as usize] as *mut pixel)
                                .offset(uvdstoff as isize)
                                .offset(h_off as isize),
                            0 as *mut i16,
                            (*f).cur.stride[1],
                            bw4,
                            bh4,
                            (*t).bx,
                            (*t).by - 1,
                            1 + pl_2,
                            (*(*r.offset(-1 as isize)).offset((*t).bx as isize)).mv.mv[0],
                            &*((*f).refp).as_ptr().offset(
                                (*((*(*r.offset(-1 as isize)).offset((*t).bx as isize))
                                    .ref_0
                                    .ref_0)
                                    .as_mut_ptr()
                                    .offset(0) as i32
                                    - 1) as isize,
                            ),
                            (*(*r.offset(-1 as isize)).offset((*t).bx as isize))
                                .ref_0
                                .ref_0[0] as i32
                                - 1,
                            (if (*t).frame_thread.pass != 2 {
                                top_filter_2d as u32
                            } else {
                                (*((*f).frame_thread.b).offset(
                                    (((*t).by - 1) as isize * (*f).b4_stride + (*t).bx as isize)
                                        as isize,
                                ))
                                .c2rust_unnamed
                                .c2rust_unnamed_0
                                .filter2d as u32
                            }) as Filter2d,
                        );
                        if res != 0 {
                            return res;
                        }
                        pl_2 += 1;
                    }
                    v_off = 2 as isize * PXSTRIDE((*f).cur.stride[1]);
                }
                let mut pl_3: i32 = 0;
                while pl_3 < 2 {
                    res = mc(
                        t,
                        ((*f).cur.data[(1 + pl_3) as usize] as *mut pixel)
                            .offset(uvdstoff as isize)
                            .offset(h_off as isize)
                            .offset(v_off as isize),
                        0 as *mut i16,
                        (*f).cur.stride[1],
                        bw4,
                        bh4,
                        (*t).bx,
                        (*t).by,
                        1 + pl_3,
                        (*b).c2rust_unnamed
                            .c2rust_unnamed_0
                            .c2rust_unnamed
                            .c2rust_unnamed
                            .mv[0],
                        refp,
                        (*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[0] as i32,
                        filter_2d,
                    );
                    if res != 0 {
                        return res;
                    }
                    pl_3 += 1;
                }
            } else {
                if imin(cbw4, cbh4) > 1
                    && ((*b).c2rust_unnamed.c2rust_unnamed_0.inter_mode as i32 == GLOBALMV as i32
                        && (*f).gmv_warp_allowed
                            [(*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[0] as usize]
                            as i32
                            != 0
                        || (*b).c2rust_unnamed.c2rust_unnamed_0.motion_mode as i32
                            == MM_WARP as i32
                            && (*t).warpmv.type_0 as u32 > DAV1D_WM_TYPE_TRANSLATION as i32 as u32)
                {
                    let mut pl_4: i32 = 0;
                    while pl_4 < 2 {
                        res = warp_affine(
                            t,
                            ((*f).cur.data[(1 + pl_4) as usize] as *mut pixel)
                                .offset(uvdstoff as isize),
                            0 as *mut i16,
                            (*f).cur.stride[1],
                            b_dim,
                            1 + pl_4,
                            refp,
                            if (*b).c2rust_unnamed.c2rust_unnamed_0.motion_mode as i32
                                == MM_WARP as i32
                            {
                                &raw mut (*t).warpmv
                            } else {
                                &raw mut *((*(*f).frame_hdr).gmv).as_mut_ptr().offset(
                                    *((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0)
                                        .as_ptr()
                                        .offset(0) as isize,
                                )
                            },
                        );
                        if res != 0 {
                            return res;
                        }
                        pl_4 += 1;
                    }
                } else {
                    let mut pl_5: i32 = 0;
                    while pl_5 < 2 {
                        res = mc(
                            t,
                            ((*f).cur.data[(1 + pl_5) as usize] as *mut pixel)
                                .offset(uvdstoff as isize),
                            0 as *mut i16,
                            (*f).cur.stride[1],
                            bw4 << (bw4 == ss_hor) as i32,
                            bh4 << (bh4 == ss_ver) as i32,
                            (*t).bx & !ss_hor,
                            (*t).by & !ss_ver,
                            1 + pl_5,
                            (*b).c2rust_unnamed
                                .c2rust_unnamed_0
                                .c2rust_unnamed
                                .c2rust_unnamed
                                .mv[0],
                            refp,
                            (*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[0] as i32,
                            filter_2d,
                        );
                        if res != 0 {
                            return res;
                        }
                        if (*b).c2rust_unnamed.c2rust_unnamed_0.motion_mode as i32 == MM_OBMC as i32
                        {
                            res = obmc(
                                t,
                                ((*f).cur.data[(1 + pl_5) as usize] as *mut pixel)
                                    .offset(uvdstoff as isize),
                                (*f).cur.stride[1],
                                b_dim,
                                1 + pl_5,
                                bx4,
                                by4,
                                w4,
                                h4,
                            );
                            if res != 0 {
                                return res;
                            }
                        }
                        pl_5 += 1;
                    }
                }
                if (*b).c2rust_unnamed.c2rust_unnamed_0.interintra_type != 0 {
                    let ii_mask: *const u8 = (&raw mut dav1d_masks as *mut Dav1dMasks as usize)
                        .wrapping_add(
                            ((if (*b).c2rust_unnamed.c2rust_unnamed_0.interintra_type as i32
                                == INTER_INTRA_BLEND as i32
                            {
                                dav1d_masks.offsets[chr_layout_idx as usize]
                                    [(bs as u32).wrapping_sub(BS_32x32 as i32 as u32) as usize]
                                    .ii[(*b)
                                    .c2rust_unnamed
                                    .c2rust_unnamed_0
                                    .c2rust_unnamed
                                    .c2rust_unnamed
                                    .interintra_mode
                                    as usize] as i32
                            } else {
                                dav1d_masks.offsets[chr_layout_idx as usize]
                                    [(bs as u32).wrapping_sub(BS_32x32 as i32 as u32) as usize]
                                    .wedge[0][(*b)
                                    .c2rust_unnamed
                                    .c2rust_unnamed_0
                                    .c2rust_unnamed
                                    .c2rust_unnamed
                                    .wedge_idx
                                    as usize] as i32
                            }) as usize)
                                .wrapping_mul(8 as usize),
                        ) as *const u8;
                    let mut pl_6: i32 = 0;
                    while pl_6 < 2 {
                        let tmp_0: *mut pixel = ((*t)
                            .scratch
                            .c2rust_unnamed_0
                            .c2rust_unnamed_1
                            .c2rust_unnamed_0
                            .interintra_16bpc)
                            .as_mut_ptr()
                            as *mut pixel;
                        let tl_edge_0: *mut pixel = ((*t)
                            .scratch
                            .c2rust_unnamed_0
                            .c2rust_unnamed_1
                            .c2rust_unnamed_0
                            .edge_16bpc)
                            .as_mut_ptr()
                            .offset(32);
                        let mut m_0: IntraPredMode = (if (*b)
                            .c2rust_unnamed
                            .c2rust_unnamed_0
                            .c2rust_unnamed
                            .c2rust_unnamed
                            .interintra_mode
                            as i32
                            == II_SMOOTH_PRED as i32
                        {
                            SMOOTH_PRED as i32
                        } else {
                            (*b).c2rust_unnamed
                                .c2rust_unnamed_0
                                .c2rust_unnamed
                                .c2rust_unnamed
                                .interintra_mode as i32
                        }) as IntraPredMode;
                        let mut angle_0: i32 = 0;
                        let uvdst: *mut pixel = ((*f).cur.data[(1 + pl_6) as usize] as *mut pixel)
                            .offset(uvdstoff as isize);
                        let top_sb_edge_0: *const pixel = prefilter_row(
                            (*f).ipred_edge[(pl_6 + 1) as usize].cast::<pixel>(),
                            (*t).by,
                            0,
                            (*f).sb_step,
                            (*f).sb_shift,
                            (*f).sb128w,
                        );
                        m_0 = dav1d_prepare_intra_edges_16bpc(
                            (*t).bx >> ss_hor,
                            ((*t).bx >> ss_hor > (*ts).tiling.col_start >> ss_hor) as i32,
                            (*t).by >> ss_ver,
                            ((*t).by >> ss_ver > (*ts).tiling.row_start >> ss_ver) as i32,
                            (*ts).tiling.col_end >> ss_hor,
                            (*ts).tiling.row_end >> ss_ver,
                            0 as EdgeFlags,
                            uvdst,
                            (*f).cur.stride[1],
                            top_sb_edge_0,
                            m_0,
                            &raw mut angle_0,
                            cbw4,
                            cbh4,
                            0,
                            tl_edge_0,
                            (*f).bitdepth_max,
                        );
                        ((*dsp).ipred.intra_pred[m_0 as usize]).expect("non-null function pointer")(
                            tmp_0,
                            ((cbw4 * 4) as usize)
                                .wrapping_mul(::core::mem::size_of::<pixel>() as usize)
                                as isize,
                            tl_edge_0,
                            cbw4 * 4,
                            cbh4 * 4,
                            0,
                            0,
                            0,
                            (*f).bitdepth_max,
                        );
                        ((*dsp).mc.blend).expect("non-null function pointer")(
                            uvdst,
                            (*f).cur.stride[1],
                            tmp_0,
                            cbw4 * 4,
                            cbh4 * 4,
                            ii_mask,
                        );
                        pl_6 += 1;
                    }
                }
            }
        }
        (*t).tl_4x4_filter = filter_2d;
    } else {
        let filter_2d_0: Filter2d = (*b).c2rust_unnamed.c2rust_unnamed_0.filter2d as Filter2d;
        let mut tmp_1: *mut [i16; 16384] = ((*t)
            .scratch
            .c2rust_unnamed
            .c2rust_unnamed
            .c2rust_unnamed
            .compinter)
            .as_mut_ptr() as *mut [i16; 16384];
        let mut jnt_weight: i32 = 0;
        let seg_mask: *mut u8 = ((*t)
            .scratch
            .c2rust_unnamed
            .c2rust_unnamed
            .c2rust_unnamed
            .seg_mask)
            .as_mut_ptr();
        let mut mask: *const u8 = 0 as *const u8;
        let mut i: i32 = 0;
        while i < 2 {
            let refp_0: *const Dav1dThreadPicture = &*((*f).refp).as_ptr().offset(
                *((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0)
                    .as_ptr()
                    .offset(i as isize) as isize,
            ) as *const Dav1dThreadPicture;
            if (*b).c2rust_unnamed.c2rust_unnamed_0.inter_mode as i32 == GLOBALMV_GLOBALMV as i32
                && (*f).gmv_warp_allowed
                    [(*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[i as usize] as usize]
                    as i32
                    != 0
            {
                res = warp_affine(
                    t,
                    0 as *mut pixel,
                    (*tmp_1.offset(i as isize)).as_mut_ptr(),
                    (bw4 * 4) as isize,
                    b_dim,
                    0,
                    refp_0,
                    &raw mut *((*(*f).frame_hdr).gmv).as_mut_ptr().offset(
                        *((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0)
                            .as_ptr()
                            .offset(i as isize) as isize,
                    ),
                );
                if res != 0 {
                    return res;
                }
            } else {
                res = mc(
                    t,
                    0 as *mut pixel,
                    (*tmp_1.offset(i as isize)).as_mut_ptr(),
                    0 as isize,
                    bw4,
                    bh4,
                    (*t).bx,
                    (*t).by,
                    0,
                    (*b).c2rust_unnamed
                        .c2rust_unnamed_0
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .mv[i as usize],
                    refp_0,
                    (*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[i as usize] as i32,
                    filter_2d_0,
                );
                if res != 0 {
                    return res;
                }
            }
            i += 1;
        }
        match (*b).c2rust_unnamed.c2rust_unnamed_0.comp_type as i32 {
            2 => {
                ((*dsp).mc.avg).expect("non-null function pointer")(
                    dst,
                    (*f).cur.stride[0],
                    (*tmp_1.offset(0)).as_mut_ptr(),
                    (*tmp_1.offset(1)).as_mut_ptr(),
                    bw4 * 4,
                    bh4 * 4,
                    (*f).bitdepth_max,
                );
            }
            1 => {
                jnt_weight = (*f).jnt_weights
                    [(*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[0] as usize]
                    [(*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[1] as usize]
                    as i32;
                ((*dsp).mc.w_avg).expect("non-null function pointer")(
                    dst,
                    (*f).cur.stride[0],
                    (*tmp_1.offset(0)).as_mut_ptr(),
                    (*tmp_1.offset(1)).as_mut_ptr(),
                    bw4 * 4,
                    bh4 * 4,
                    jnt_weight,
                    (*f).bitdepth_max,
                );
            }
            3 => {
                ((*dsp).mc.w_mask[chr_layout_idx as usize]).expect("non-null function pointer")(
                    dst,
                    (*f).cur.stride[0],
                    (*tmp_1.offset(
                        (*b).c2rust_unnamed
                            .c2rust_unnamed_0
                            .c2rust_unnamed
                            .c2rust_unnamed
                            .mask_sign as isize,
                    ))
                    .as_mut_ptr(),
                    (*tmp_1.offset(
                        ((*b)
                            .c2rust_unnamed
                            .c2rust_unnamed_0
                            .c2rust_unnamed
                            .c2rust_unnamed
                            .mask_sign
                            == 0) as i32 as isize,
                    ))
                    .as_mut_ptr(),
                    bw4 * 4,
                    bh4 * 4,
                    seg_mask,
                    (*b).c2rust_unnamed
                        .c2rust_unnamed_0
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .mask_sign as i32,
                    (*f).bitdepth_max,
                );
                mask = seg_mask;
            }
            4 => {
                mask = (&raw mut dav1d_masks as *mut Dav1dMasks as usize).wrapping_add(
                    (dav1d_masks.offsets[0]
                        [(bs as u32).wrapping_sub(BS_32x32 as i32 as u32) as usize]
                        .wedge[0][(*b)
                        .c2rust_unnamed
                        .c2rust_unnamed_0
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .wedge_idx as usize] as usize)
                        .wrapping_mul(8 as usize),
                ) as *const u8;
                ((*dsp).mc.mask).expect("non-null function pointer")(
                    dst,
                    (*f).cur.stride[0],
                    (*tmp_1.offset(
                        (*b).c2rust_unnamed
                            .c2rust_unnamed_0
                            .c2rust_unnamed
                            .c2rust_unnamed
                            .mask_sign as isize,
                    ))
                    .as_mut_ptr(),
                    (*tmp_1.offset(
                        ((*b)
                            .c2rust_unnamed
                            .c2rust_unnamed_0
                            .c2rust_unnamed
                            .c2rust_unnamed
                            .mask_sign
                            == 0) as i32 as isize,
                    ))
                    .as_mut_ptr(),
                    bw4 * 4,
                    bh4 * 4,
                    mask,
                    (*f).bitdepth_max,
                );
                if has_chroma != 0 {
                    mask = (&raw mut dav1d_masks as *mut Dav1dMasks as usize).wrapping_add(
                        (dav1d_masks.offsets[chr_layout_idx as usize]
                            [(bs as u32).wrapping_sub(BS_32x32 as i32 as u32) as usize]
                            .wedge[(*b)
                            .c2rust_unnamed
                            .c2rust_unnamed_0
                            .c2rust_unnamed
                            .c2rust_unnamed
                            .mask_sign as usize][(*b)
                            .c2rust_unnamed
                            .c2rust_unnamed_0
                            .c2rust_unnamed
                            .c2rust_unnamed
                            .wedge_idx as usize] as usize)
                            .wrapping_mul(8 as usize),
                    ) as *const u8;
                }
            }
            _ => {}
        }
        if has_chroma != 0 {
            let mut pl_7: i32 = 0;
            while pl_7 < 2 {
                let mut i_0: i32 = 0;
                while i_0 < 2 {
                    let refp_1: *const Dav1dThreadPicture = &*((*f).refp).as_ptr().offset(
                        *((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0)
                            .as_ptr()
                            .offset(i_0 as isize) as isize,
                    )
                        as *const Dav1dThreadPicture;
                    if (*b).c2rust_unnamed.c2rust_unnamed_0.inter_mode as i32
                        == GLOBALMV_GLOBALMV as i32
                        && imin(cbw4, cbh4) > 1
                        && (*f).gmv_warp_allowed
                            [(*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[i_0 as usize] as usize]
                            as i32
                            != 0
                    {
                        res = warp_affine(
                            t,
                            0 as *mut pixel,
                            (*tmp_1.offset(i_0 as isize)).as_mut_ptr(),
                            (bw4 * 4 >> ss_hor) as isize,
                            b_dim,
                            1 + pl_7,
                            refp_1,
                            &raw mut *((*(*f).frame_hdr).gmv).as_mut_ptr().offset(
                                *((*b).c2rust_unnamed.c2rust_unnamed_0.ref_0)
                                    .as_ptr()
                                    .offset(i_0 as isize) as isize,
                            ),
                        );
                        if res != 0 {
                            return res;
                        }
                    } else {
                        res = mc(
                            t,
                            0 as *mut pixel,
                            (*tmp_1.offset(i_0 as isize)).as_mut_ptr(),
                            0 as isize,
                            bw4,
                            bh4,
                            (*t).bx,
                            (*t).by,
                            1 + pl_7,
                            (*b).c2rust_unnamed
                                .c2rust_unnamed_0
                                .c2rust_unnamed
                                .c2rust_unnamed
                                .mv[i_0 as usize],
                            refp_1,
                            (*b).c2rust_unnamed.c2rust_unnamed_0.ref_0[i_0 as usize] as i32,
                            filter_2d_0,
                        );
                        if res != 0 {
                            return res;
                        }
                    }
                    i_0 += 1;
                }
                let uvdst_0: *mut pixel =
                    ((*f).cur.data[(1 + pl_7) as usize] as *mut pixel).offset(uvdstoff as isize);
                match (*b).c2rust_unnamed.c2rust_unnamed_0.comp_type as i32 {
                    2 => {
                        ((*dsp).mc.avg).expect("non-null function pointer")(
                            uvdst_0,
                            (*f).cur.stride[1],
                            (*tmp_1.offset(0)).as_mut_ptr(),
                            (*tmp_1.offset(1)).as_mut_ptr(),
                            bw4 * 4 >> ss_hor,
                            bh4 * 4 >> ss_ver,
                            (*f).bitdepth_max,
                        );
                    }
                    1 => {
                        ((*dsp).mc.w_avg).expect("non-null function pointer")(
                            uvdst_0,
                            (*f).cur.stride[1],
                            (*tmp_1.offset(0)).as_mut_ptr(),
                            (*tmp_1.offset(1)).as_mut_ptr(),
                            bw4 * 4 >> ss_hor,
                            bh4 * 4 >> ss_ver,
                            jnt_weight,
                            (*f).bitdepth_max,
                        );
                    }
                    4 | 3 => {
                        ((*dsp).mc.mask).expect("non-null function pointer")(
                            uvdst_0,
                            (*f).cur.stride[1],
                            (*tmp_1.offset(
                                (*b).c2rust_unnamed
                                    .c2rust_unnamed_0
                                    .c2rust_unnamed
                                    .c2rust_unnamed
                                    .mask_sign as isize,
                            ))
                            .as_mut_ptr(),
                            (*tmp_1.offset(
                                ((*b)
                                    .c2rust_unnamed
                                    .c2rust_unnamed_0
                                    .c2rust_unnamed
                                    .c2rust_unnamed
                                    .mask_sign
                                    == 0) as i32 as isize,
                            ))
                            .as_mut_ptr(),
                            bw4 * 4 >> ss_hor,
                            bh4 * 4 >> ss_ver,
                            mask,
                            (*f).bitdepth_max,
                        );
                    }
                    _ => {}
                }
                pl_7 += 1;
            }
        }
    }
    if 0 != 0
        && (*(*f).frame_hdr).frame_offset as i32 == 2
        && (*t).by >= 0
        && (*t).by < 4
        && (*t).bx >= 8
        && (*t).bx < 12
        && DEBUG_B_PIXELS != 0
    {
        hex_dump(
            dst,
            (*f).cur.stride[0],
            *b_dim.offset(0) as i32 * 4,
            *b_dim.offset(1) as i32 * 4,
            b"y-pred\0" as *const u8 as *const core::ffi::c_char,
        );
        if has_chroma != 0 {
            hex_dump(
                &raw mut *(*((*f).cur.data).as_ptr().offset(1) as *mut pixel)
                    .offset(uvdstoff as isize),
                (*f).cur.stride[1],
                cbw4 * 4,
                cbh4 * 4,
                b"u-pred\0" as *const u8 as *const core::ffi::c_char,
            );
            hex_dump(
                &raw mut *(*((*f).cur.data).as_ptr().offset(2) as *mut pixel)
                    .offset(uvdstoff as isize),
                (*f).cur.stride[1],
                cbw4 * 4,
                cbh4 * 4,
                b"v-pred\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    let cw4: i32 = w4 + ss_hor >> ss_hor;
    let ch4: i32 = h4 + ss_ver >> ss_ver;
    if (*b).skip != 0 {
        let a: *mut BlockContext = (*t).a;
        (dav1d_memset_pow2[*b_dim.offset(2) as usize]).expect("non-null function pointer")(
            &raw mut *((*a).lcoef).as_mut_ptr().offset(bx4 as isize) as *mut u8
                as *mut core::ffi::c_void,
            0x40,
        );
        (dav1d_memset_pow2[*b_dim.offset(3) as usize]).expect("non-null function pointer")(
            &raw mut *((*t).l.lcoef).as_mut_ptr().offset(by4 as isize) as *mut u8
                as *mut core::ffi::c_void,
            0x40,
        );
        if has_chroma != 0 {
            let mut memset_cw: dav1d_memset_pow2_fn =
                dav1d_memset_pow2[ulog2(cbw4 as u32) as usize];
            let mut memset_ch: dav1d_memset_pow2_fn =
                dav1d_memset_pow2[ulog2(cbh4 as u32) as usize];
            memset_cw.expect("non-null function pointer")(
                &raw mut *(*((*a).ccoef).as_mut_ptr().offset(0))
                    .as_mut_ptr()
                    .offset(cbx4 as isize) as *mut u8 as *mut core::ffi::c_void,
                0x40,
            );
            memset_cw.expect("non-null function pointer")(
                &raw mut *(*((*a).ccoef).as_mut_ptr().offset(1))
                    .as_mut_ptr()
                    .offset(cbx4 as isize) as *mut u8 as *mut core::ffi::c_void,
                0x40,
            );
            memset_ch.expect("non-null function pointer")(
                &raw mut *(*((*t).l.ccoef).as_mut_ptr().offset(0))
                    .as_mut_ptr()
                    .offset(cby4 as isize) as *mut u8 as *mut core::ffi::c_void,
                0x40,
            );
            memset_ch.expect("non-null function pointer")(
                &raw mut *(*((*t).l.ccoef).as_mut_ptr().offset(1))
                    .as_mut_ptr()
                    .offset(cby4 as isize) as *mut u8 as *mut core::ffi::c_void,
                0x40,
            );
        }
        return 0;
    }
    let uvtx: *const TxfmInfo =
        &*dav1d_txfm_dimensions.as_ptr().offset((*b).uvtx as isize) as *const TxfmInfo;
    let ytx: *const TxfmInfo = &*dav1d_txfm_dimensions
        .as_ptr()
        .offset((*b).c2rust_unnamed.c2rust_unnamed_0.max_ytx as isize)
        as *const TxfmInfo;
    let tx_split: [u16; 2] = [
        (*b).c2rust_unnamed.c2rust_unnamed_0.tx_split0 as u16,
        (*b).c2rust_unnamed.c2rust_unnamed_0.tx_split1,
    ];
    let mut init_y: i32 = 0;
    while init_y < bh4 {
        let mut init_x: i32 = 0;
        while init_x < bw4 {
            let mut y_off: i32 = (init_y != 0) as i32;
            let mut y: i32 = 0;
            dst =
                dst.offset((PXSTRIDE((*f).cur.stride[0]) * 4 as isize * init_y as isize) as isize);
            y = init_y;
            (*t).by += init_y;
            while y < imin(h4, init_y + 16) {
                let mut x: i32 = 0;
                let mut x_off: i32 = (init_x != 0) as i32;
                x = init_x;
                (*t).bx += init_x;
                while x < imin(w4, init_x + 16) {
                    read_coef_tree(
                        t,
                        bs,
                        b,
                        (*b).c2rust_unnamed.c2rust_unnamed_0.max_ytx as RectTxfmSize,
                        0,
                        tx_split.as_ptr(),
                        x_off,
                        y_off,
                        &raw mut *dst.offset((x * 4) as isize),
                    );
                    (*t).bx += (*ytx).w as i32;
                    x += (*ytx).w as i32;
                    x_off += 1;
                }
                dst = dst.offset(
                    (PXSTRIDE((*f).cur.stride[0]) * 4 as isize * (*ytx).h as isize) as isize,
                );
                (*t).bx -= x;
                (*t).by += (*ytx).h as i32;
                y += (*ytx).h as i32;
                y_off += 1;
            }
            dst = dst.offset(-((PXSTRIDE((*f).cur.stride[0]) * 4 as isize * y as isize) as isize));
            (*t).by -= y;
            if has_chroma != 0 {
                let mut pl_8: i32 = 0;
                while pl_8 < 2 {
                    let mut uvdst_1: *mut pixel = ((*f).cur.data[(1 + pl_8) as usize]
                        as *mut pixel)
                        .offset(uvdstoff as isize)
                        .offset(
                            (PXSTRIDE((*f).cur.stride[1]) * init_y as isize * 4 as isize >> ss_ver)
                                as isize,
                        );
                    y = init_y >> ss_ver;
                    (*t).by += init_y;
                    while y < imin(ch4, init_y + 16 >> ss_ver) {
                        let mut x_0: i32 = 0;
                        x_0 = init_x >> ss_hor;
                        (*t).bx += init_x;
                        while x_0 < imin(cw4, init_x + 16 >> ss_hor) {
                            let mut cf: *mut coef = 0 as *mut coef;
                            let mut eob: i32 = 0;
                            let mut txtp: TxfmType = DCT_DCT;
                            if (*t).frame_thread.pass != 0 {
                                let p: i32 = (*t).frame_thread.pass & 1;
                                let fresh6 = (*ts).frame_thread[p as usize].cbi;
                                (*ts).frame_thread[p as usize].cbi =
                                    ((*ts).frame_thread[p as usize].cbi).offset(1);
                                let cbi: i32 = *fresh6 as i32;
                                cf = (*ts).frame_thread[p as usize].cf.cast::<coef>();
                                (*ts).frame_thread[p as usize].cf = BitDepthPtr::new(
                                    ((*ts).frame_thread[p as usize].cf.cast::<coef>()).offset(
                                        ((*uvtx).w as i32 * (*uvtx).h as i32 * 16) as isize,
                                    ),
                                );
                                eob = cbi >> 5;
                                txtp = (cbi & 0x1f) as TxfmType;
                            } else {
                                let mut cf_ctx: u8 = 0;
                                cf = ((*t).c2rust_unnamed.cf_16bpc).as_mut_ptr() as *mut coef;
                                txtp = (*t).scratch.c2rust_unnamed_0.c2rust_unnamed_0.txtp_map
                                    [((by4 + (y << ss_ver)) * 32 + bx4 + (x_0 << ss_hor)) as usize]
                                    as TxfmType;
                                eob = decode_coefs(
                                    t,
                                    &raw mut *(*((*(*t).a).ccoef)
                                        .as_mut_ptr()
                                        .offset(pl_8 as isize))
                                    .as_mut_ptr()
                                    .offset((cbx4 + x_0) as isize),
                                    &raw mut *(*((*t).l.ccoef).as_mut_ptr().offset(pl_8 as isize))
                                        .as_mut_ptr()
                                        .offset((cby4 + y) as isize),
                                    (*b).uvtx as RectTxfmSize,
                                    bs,
                                    b,
                                    0,
                                    1 + pl_8,
                                    cf,
                                    &raw mut txtp,
                                    &raw mut cf_ctx,
                                );
                                if 0 != 0
                                    && (*(*f).frame_hdr).frame_offset as i32 == 2
                                    && (*t).by >= 0
                                    && (*t).by < 4
                                    && (*t).bx >= 8
                                    && (*t).bx < 12
                                {
                                    printf(
                                        b"Post-uv-cf-blk[pl=%d,tx=%d,txtp=%d,eob=%d]: r=%d\n\0"
                                            as *const u8
                                            as *const core::ffi::c_char,
                                        pl_8,
                                        (*b).uvtx as i32,
                                        txtp as u32,
                                        eob,
                                        (*ts).msac.rng,
                                    );
                                }
                                let mut ctw: i32 =
                                    imin((*uvtx).w as i32, (*f).bw - (*t).bx + ss_hor >> ss_hor);
                                let mut cth: i32 =
                                    imin((*uvtx).h as i32, (*f).bh - (*t).by + ss_ver >> ss_ver);
                                dav1d_memset_likely_pow2(
                                    &raw mut *(*((*(*t).a).ccoef)
                                        .as_mut_ptr()
                                        .offset(pl_8 as isize))
                                    .as_mut_ptr()
                                    .offset((cbx4 + x_0) as isize)
                                        as *mut u8
                                        as *mut core::ffi::c_void,
                                    cf_ctx as i32,
                                    ctw,
                                );
                                dav1d_memset_likely_pow2(
                                    &raw mut *(*((*t).l.ccoef).as_mut_ptr().offset(pl_8 as isize))
                                        .as_mut_ptr()
                                        .offset((cby4 + y) as isize)
                                        as *mut u8
                                        as *mut core::ffi::c_void,
                                    cf_ctx as i32,
                                    cth,
                                );
                            }
                            if eob >= 0 {
                                if 0 != 0
                                    && (*(*f).frame_hdr).frame_offset as i32 == 2
                                    && (*t).by >= 0
                                    && (*t).by < 4
                                    && (*t).bx >= 8
                                    && (*t).bx < 12
                                    && DEBUG_B_PIXELS != 0
                                {
                                    coef_dump(
                                        cf,
                                        (*uvtx).h as i32 * 4,
                                        (*uvtx).w as i32 * 4,
                                        3,
                                        b"dq\0" as *const u8 as *const core::ffi::c_char,
                                    );
                                }
                                ((*dsp).itx.itxfm_add[(*b).uvtx as usize][txtp as usize])
                                    .expect("non-null function pointer")(
                                    &raw mut *uvdst_1.offset((4 * x_0) as isize),
                                    (*f).cur.stride[1],
                                    cf,
                                    eob,
                                    (*f).bitdepth_max,
                                );
                                if 0 != 0
                                    && (*(*f).frame_hdr).frame_offset as i32 == 2
                                    && (*t).by >= 0
                                    && (*t).by < 4
                                    && (*t).bx >= 8
                                    && (*t).bx < 12
                                    && DEBUG_B_PIXELS != 0
                                {
                                    hex_dump(
                                        &raw mut *uvdst_1.offset((4 * x_0) as isize),
                                        (*f).cur.stride[1],
                                        (*uvtx).w as i32 * 4,
                                        (*uvtx).h as i32 * 4,
                                        b"recon\0" as *const u8 as *const core::ffi::c_char,
                                    );
                                }
                            }
                            (*t).bx += ((*uvtx).w as i32) << ss_hor;
                            x_0 += (*uvtx).w as i32;
                        }
                        uvdst_1 = uvdst_1.offset(
                            (PXSTRIDE((*f).cur.stride[1]) * 4 as isize * (*uvtx).h as isize)
                                as isize,
                        );
                        (*t).bx -= x_0 << ss_hor;
                        (*t).by += ((*uvtx).h as i32) << ss_ver;
                        y += (*uvtx).h as i32;
                    }
                    (*t).by -= y << ss_ver;
                    pl_8 += 1;
                }
            }
            init_x += 16;
        }
        init_y += 16;
    }
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_filter_sbrow_deblock_cols_16bpc"
)]
pub unsafe extern "C" fn dav1d_filter_sbrow_deblock_cols_16bpc(
    f: *mut Dav1dFrameContext,
    sby: i32,
) {
    if (*(*f).c).inloop_filters as u32 & DAV1D_INLOOPFILTER_DEBLOCK as i32 as u32 == 0
        || (*(*f).frame_hdr).loopfilter.level_y[0] == 0
            && (*(*f).frame_hdr).loopfilter.level_y[1] == 0
    {
        return;
    }
    let y: i32 = sby * (*f).sb_step * 4;
    let ss_ver: i32 = ((*f).cur.p.layout as u32 == DAV1D_PIXEL_LAYOUT_I420 as i32 as u32) as i32;
    let p: [*mut pixel; 3] = [
        ((*f).lf.p[0].cast::<pixel>()).offset((y as isize * PXSTRIDE((*f).cur.stride[0])) as isize),
        ((*f).lf.p[1].cast::<pixel>())
            .offset((y as isize * PXSTRIDE((*f).cur.stride[1]) >> ss_ver) as isize),
        ((*f).lf.p[2].cast::<pixel>())
            .offset((y as isize * PXSTRIDE((*f).cur.stride[1]) >> ss_ver) as isize),
    ];
    let mut mask: *mut Av1Filter = ((*f).lf.mask)
        .offset(((sby >> ((*(*f).seq_hdr).sb128 == 0) as i32) * (*f).sb128w) as isize);
    dav1d_loopfilter_sbrow_cols_16bpc(
        f,
        p.as_ptr(),
        mask,
        sby,
        *((*f).lf.start_of_tile_row).offset(sby as isize) as i32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_filter_sbrow_deblock_rows_16bpc"
)]
pub unsafe extern "C" fn dav1d_filter_sbrow_deblock_rows_16bpc(
    f: *mut Dav1dFrameContext,
    sby: i32,
) {
    let y: i32 = sby * (*f).sb_step * 4;
    let ss_ver: i32 = ((*f).cur.p.layout as u32 == DAV1D_PIXEL_LAYOUT_I420 as i32 as u32) as i32;
    let p: [*mut pixel; 3] = [
        ((*f).lf.p[0].cast::<pixel>()).offset((y as isize * PXSTRIDE((*f).cur.stride[0])) as isize),
        ((*f).lf.p[1].cast::<pixel>())
            .offset((y as isize * PXSTRIDE((*f).cur.stride[1]) >> ss_ver) as isize),
        ((*f).lf.p[2].cast::<pixel>())
            .offset((y as isize * PXSTRIDE((*f).cur.stride[1]) >> ss_ver) as isize),
    ];
    let mut mask: *mut Av1Filter = ((*f).lf.mask)
        .offset(((sby >> ((*(*f).seq_hdr).sb128 == 0) as i32) * (*f).sb128w) as isize);
    if (*(*f).c).inloop_filters as u32 & DAV1D_INLOOPFILTER_DEBLOCK as i32 as u32 != 0
        && ((*(*f).frame_hdr).loopfilter.level_y[0] as i32 != 0
            || (*(*f).frame_hdr).loopfilter.level_y[1] as i32 != 0)
    {
        dav1d_loopfilter_sbrow_rows_16bpc(f, p.as_ptr(), mask, sby);
    }
    if (*(*f).seq_hdr).cdef as i32 != 0 || (*f).lf.restore_planes != 0 {
        dav1d_copy_lpf_16bpc(f, p.as_ptr(), sby);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_filter_sbrow_cdef_16bpc"
)]
pub unsafe extern "C" fn dav1d_filter_sbrow_cdef_16bpc(tc: *mut Dav1dTaskContext, sby: i32) {
    let f: *const Dav1dFrameContext = (*tc).f;
    if (*(*f).c).inloop_filters as u32 & DAV1D_INLOOPFILTER_CDEF as i32 as u32 == 0 {
        return;
    }
    let sbsz: i32 = (*f).sb_step;
    let y: i32 = sby * sbsz * 4;
    let ss_ver: i32 = ((*f).cur.p.layout as u32 == DAV1D_PIXEL_LAYOUT_I420 as i32 as u32) as i32;
    let p: [*mut pixel; 3] = [
        ((*f).lf.p[0].cast::<pixel>()).offset((y as isize * PXSTRIDE((*f).cur.stride[0])) as isize),
        ((*f).lf.p[1].cast::<pixel>())
            .offset((y as isize * PXSTRIDE((*f).cur.stride[1]) >> ss_ver) as isize),
        ((*f).lf.p[2].cast::<pixel>())
            .offset((y as isize * PXSTRIDE((*f).cur.stride[1]) >> ss_ver) as isize),
    ];
    let mut prev_mask: *mut Av1Filter = ((*f).lf.mask)
        .offset(((sby - 1 >> ((*(*f).seq_hdr).sb128 == 0) as i32) * (*f).sb128w) as isize);
    let mut mask: *mut Av1Filter = ((*f).lf.mask)
        .offset(((sby >> ((*(*f).seq_hdr).sb128 == 0) as i32) * (*f).sb128w) as isize);
    let start: i32 = sby * sbsz;
    if sby != 0 {
        let ss_ver_0: i32 =
            ((*f).cur.p.layout as u32 == DAV1D_PIXEL_LAYOUT_I420 as i32 as u32) as i32;
        let mut p_up: [*mut pixel; 3] = [
            (p[0]).offset(-((8 as isize * PXSTRIDE((*f).cur.stride[0])) as isize)),
            (p[1]).offset(-((8 as isize * PXSTRIDE((*f).cur.stride[1]) >> ss_ver_0) as isize)),
            (p[2]).offset(-((8 as isize * PXSTRIDE((*f).cur.stride[1]) >> ss_ver_0) as isize)),
        ];
        dav1d_cdef_brow_16bpc(
            tc,
            p_up.as_mut_ptr() as *const *mut pixel,
            prev_mask,
            start - 2,
            start,
            1,
            sby,
        );
    }
    let n_blks: i32 = sbsz - 2 * ((sby + 1) < (*f).sbh) as i32;
    let end: i32 = imin(start + n_blks, (*f).bh) as i32;
    dav1d_cdef_brow_16bpc(tc, p.as_ptr(), mask, start, end, 0, sby);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_filter_sbrow_resize_16bpc"
)]
pub unsafe extern "C" fn dav1d_filter_sbrow_resize_16bpc(f: *mut Dav1dFrameContext, sby: i32) {
    let sbsz: i32 = (*f).sb_step;
    let y: i32 = sby * sbsz * 4;
    let ss_ver: i32 = ((*f).cur.p.layout as u32 == DAV1D_PIXEL_LAYOUT_I420 as i32 as u32) as i32;
    let p: [*const pixel; 3] = [
        ((*f).lf.p[0].cast::<pixel>()).offset((y as isize * PXSTRIDE((*f).cur.stride[0])) as isize)
            as *const pixel,
        ((*f).lf.p[1].cast::<pixel>())
            .offset((y as isize * PXSTRIDE((*f).cur.stride[1]) >> ss_ver) as isize)
            as *const pixel,
        ((*f).lf.p[2].cast::<pixel>())
            .offset((y as isize * PXSTRIDE((*f).cur.stride[1]) >> ss_ver) as isize)
            as *const pixel,
    ];
    let sr_p: [*mut pixel; 3] = [
        ((*f).lf.sr_p[0].cast::<pixel>())
            .offset((y as isize * PXSTRIDE((*f).sr_cur.p.stride[0])) as isize),
        ((*f).lf.sr_p[1].cast::<pixel>())
            .offset((y as isize * PXSTRIDE((*f).sr_cur.p.stride[1]) >> ss_ver) as isize),
        ((*f).lf.sr_p[2].cast::<pixel>())
            .offset((y as isize * PXSTRIDE((*f).sr_cur.p.stride[1]) >> ss_ver) as isize),
    ];
    let has_chroma: i32 =
        ((*f).cur.p.layout as u32 != DAV1D_PIXEL_LAYOUT_I400 as i32 as u32) as i32;
    let mut pl: i32 = 0;
    while pl < 1 + 2 * has_chroma {
        let ss_ver_0: i32 =
            (pl != 0 && (*f).cur.p.layout as u32 == DAV1D_PIXEL_LAYOUT_I420 as i32 as u32) as i32;
        let h_start: i32 = 8 * (sby != 0) as i32 >> ss_ver_0;
        let dst_stride: isize = (*f).sr_cur.p.stride[(pl != 0) as i32 as usize];
        let mut dst: *mut pixel =
            (sr_p[pl as usize]).offset(-((h_start as isize * PXSTRIDE(dst_stride)) as isize));
        let src_stride: isize = (*f).cur.stride[(pl != 0) as i32 as usize];
        let mut src: *const pixel =
            (p[pl as usize]).offset(-((h_start as isize * PXSTRIDE(src_stride)) as isize));
        let h_end: i32 = 4 * (sbsz - 2 * ((sby + 1) < (*f).sbh) as i32) >> ss_ver_0;
        let ss_hor: i32 =
            (pl != 0 && (*f).cur.p.layout as u32 != DAV1D_PIXEL_LAYOUT_I444 as i32 as u32) as i32;
        let dst_w: i32 = (*f).sr_cur.p.p.w + ss_hor >> ss_hor;
        let src_w: i32 = 4 * (*f).bw + ss_hor >> ss_hor;
        let img_h: i32 = (*f).cur.p.h - sbsz * 4 * sby + ss_ver_0 >> ss_ver_0;
        ((*(*f).dsp).b16.mc.resize).expect("non-null function pointer")(
            dst,
            dst_stride,
            src,
            src_stride,
            dst_w,
            imin(img_h, h_end) + h_start,
            src_w,
            (*f).resize_step[(pl != 0) as i32 as usize],
            (*f).resize_start[(pl != 0) as i32 as usize],
            (*f).bitdepth_max,
        );
        pl += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_filter_sbrow_lr_16bpc"
)]
pub unsafe extern "C" fn dav1d_filter_sbrow_lr_16bpc(f: *mut Dav1dFrameContext, sby: i32) {
    if (*(*f).c).inloop_filters as u32 & DAV1D_INLOOPFILTER_RESTORATION as i32 as u32 == 0 {
        return;
    }
    let y: i32 = sby * (*f).sb_step * 4;
    let ss_ver: i32 = ((*f).cur.p.layout as u32 == DAV1D_PIXEL_LAYOUT_I420 as i32 as u32) as i32;
    let sr_p: [*mut pixel; 3] = [
        ((*f).lf.sr_p[0].cast::<pixel>())
            .offset((y as isize * PXSTRIDE((*f).sr_cur.p.stride[0])) as isize),
        ((*f).lf.sr_p[1].cast::<pixel>())
            .offset((y as isize * PXSTRIDE((*f).sr_cur.p.stride[1]) >> ss_ver) as isize),
        ((*f).lf.sr_p[2].cast::<pixel>())
            .offset((y as isize * PXSTRIDE((*f).sr_cur.p.stride[1]) >> ss_ver) as isize),
    ];
    dav1d_lr_sbrow_16bpc(f, sr_p.as_ptr(), sby);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_filter_sbrow_16bpc"
)]
pub unsafe extern "C" fn dav1d_filter_sbrow_16bpc(f: *mut Dav1dFrameContext, sby: i32) {
    dav1d_filter_sbrow_deblock_cols_16bpc(f, sby);
    dav1d_filter_sbrow_deblock_rows_16bpc(f, sby);
    if (*(*f).seq_hdr).cdef != 0 {
        dav1d_filter_sbrow_cdef_16bpc((*(*f).c).tc, sby);
    }
    if (*(*f).frame_hdr).width[0] != (*(*f).frame_hdr).width[1] {
        dav1d_filter_sbrow_resize_16bpc(f, sby);
    }
    if (*f).lf.restore_planes != 0 {
        dav1d_filter_sbrow_lr_16bpc(f, sby);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_backup_ipred_edge_16bpc"
)]
pub unsafe extern "C" fn dav1d_backup_ipred_edge_16bpc(t: *mut Dav1dTaskContext) {
    let f: *const Dav1dFrameContext = (*t).f;
    let ts: *mut Dav1dTileState = (*t).ts;
    let sby: i32 = (*t).by >> (*f).sb_shift;
    let sby_off: i32 = (*f).sb128w * 128 * sby;
    let x_off: i32 = (*ts).tiling.col_start;
    let y: *const pixel = ((*f).cur.data[0] as *const pixel)
        .offset((x_off * 4) as isize)
        .offset(
            ((((*t).by + (*f).sb_step) * 4 - 1) as isize * PXSTRIDE((*f).cur.stride[0])) as isize,
        );
    memcpy(
        &raw mut *(*((*f).ipred_edge).as_ptr().cast::<*mut pixel>().offset(0))
            .offset((sby_off + x_off * 4) as isize) as *mut pixel as *mut core::ffi::c_void,
        y as *const core::ffi::c_void,
        (4 * ((*ts).tiling.col_end - x_off) << 1) as usize,
    );
    if (*f).cur.p.layout as u32 != DAV1D_PIXEL_LAYOUT_I400 as i32 as u32 {
        let ss_ver: i32 =
            ((*f).cur.p.layout as u32 == DAV1D_PIXEL_LAYOUT_I420 as i32 as u32) as i32;
        let ss_hor: i32 =
            ((*f).cur.p.layout as u32 != DAV1D_PIXEL_LAYOUT_I444 as i32 as u32) as i32;
        let uv_off: isize = (x_off * 4 >> ss_hor) as isize
            + ((((*t).by + (*f).sb_step) * 4 >> ss_ver) - 1) as isize
                * PXSTRIDE((*f).cur.stride[1]) as isize;
        let mut pl: i32 = 1;
        while pl <= 2 {
            memcpy(
                &raw mut *(*((*f).ipred_edge)
                    .as_ptr()
                    .cast::<*mut pixel>()
                    .offset(pl as isize))
                .offset((sby_off + (x_off * 4 >> ss_hor)) as isize) as *mut pixel
                    as *mut core::ffi::c_void,
                &*(*((*f).cur.data).as_ptr().offset(pl as isize) as *const pixel)
                    .offset(uv_off as isize) as *const pixel
                    as *const core::ffi::c_void,
                (4 * ((*ts).tiling.col_end - x_off) >> ss_hor << 1) as usize,
            );
            pl += 1;
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_copy_pal_block_y_16bpc"
)]
pub unsafe extern "C" fn dav1d_copy_pal_block_y_16bpc(
    t: *mut Dav1dTaskContext,
    bx4: i32,
    by4: i32,
    bw4: i32,
    bh4: i32,
) {
    let f: *const Dav1dFrameContext = (*t).f;
    let pal: *mut pixel = if (*t).frame_thread.pass != 0 {
        ((*((*f).frame_thread.pal.cast::<[[pixel; 8]; 3]>()).offset(
            ((((*t).by >> 1) + ((*t).bx & 1)) as isize * ((*f).b4_stride >> 1)
                + (((*t).bx >> 1) + ((*t).by & 1)) as isize) as isize,
        ))[0])
            .as_mut_ptr()
    } else {
        ((*t)
            .scratch
            .c2rust_unnamed_0
            .c2rust_unnamed_1
            .c2rust_unnamed_0
            .pal_16bpc[0])
            .as_mut_ptr() as *mut pixel
    };
    let mut x: i32 = 0;
    while x < bw4 {
        memcpy(
            ((*t).c2rust_unnamed_0.al_pal_16bpc[0][(bx4 + x) as usize][0]).as_mut_ptr()
                as *mut core::ffi::c_void,
            pal as *const core::ffi::c_void,
            (8 as usize).wrapping_mul(::core::mem::size_of::<pixel>() as usize),
        );
        x += 1;
    }
    let mut y: i32 = 0;
    while y < bh4 {
        memcpy(
            ((*t).c2rust_unnamed_0.al_pal_16bpc[1][(by4 + y) as usize][0]).as_mut_ptr()
                as *mut core::ffi::c_void,
            pal as *const core::ffi::c_void,
            (8 as usize).wrapping_mul(::core::mem::size_of::<pixel>() as usize),
        );
        y += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_copy_pal_block_uv_16bpc"
)]
pub unsafe extern "C" fn dav1d_copy_pal_block_uv_16bpc(
    t: *mut Dav1dTaskContext,
    bx4: i32,
    by4: i32,
    bw4: i32,
    bh4: i32,
) {
    let f: *const Dav1dFrameContext = (*t).f;
    let pal: *const [pixel; 8] = (if (*t).frame_thread.pass != 0 {
        (*((*f).frame_thread.pal.cast::<[[pixel; 8]; 3]>()).offset(
            ((((*t).by >> 1) + ((*t).bx & 1)) as isize * ((*f).b4_stride >> 1)
                + (((*t).bx >> 1) + ((*t).by & 1)) as isize) as isize,
        ))
        .as_mut_ptr() as *mut [u16; 8]
    } else {
        ((*t)
            .scratch
            .c2rust_unnamed_0
            .c2rust_unnamed_1
            .c2rust_unnamed_0
            .pal_16bpc)
            .as_mut_ptr()
    }) as *const [pixel; 8];
    let mut pl: i32 = 1;
    while pl <= 2 {
        let mut x: i32 = 0;
        while x < bw4 {
            memcpy(
                ((*t).c2rust_unnamed_0.al_pal_16bpc[0][(bx4 + x) as usize][pl as usize])
                    .as_mut_ptr() as *mut core::ffi::c_void,
                (*pal.offset(pl as isize)).as_ptr() as *const core::ffi::c_void,
                (8 as usize).wrapping_mul(::core::mem::size_of::<pixel>() as usize),
            );
            x += 1;
        }
        let mut y: i32 = 0;
        while y < bh4 {
            memcpy(
                ((*t).c2rust_unnamed_0.al_pal_16bpc[1][(by4 + y) as usize][pl as usize])
                    .as_mut_ptr() as *mut core::ffi::c_void,
                (*pal.offset(pl as isize)).as_ptr() as *const core::ffi::c_void,
                (8 as usize).wrapping_mul(::core::mem::size_of::<pixel>() as usize),
            );
            y += 1;
        }
        pl += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_read_pal_plane_16bpc"
)]
pub unsafe extern "C" fn dav1d_read_pal_plane_16bpc(
    t: *mut Dav1dTaskContext,
    b: *mut Av1Block,
    pl: i32,
    sz_ctx: i32,
    bx4: i32,
    by4: i32,
) {
    let ts: *mut Dav1dTileState = (*t).ts;
    let f: *const Dav1dFrameContext = (*t).f;
    (*b).c2rust_unnamed.c2rust_unnamed.pal_sz[pl as usize] =
        (crate::simd::msac::dav1d_msac_decode_symbol_adapt8(
            &raw mut (*ts).msac,
            ((*ts).cdf.m.pal_sz[pl as usize][sz_ctx as usize]).as_mut_ptr(),
            6 as usize,
        ))
        .wrapping_add(2 as u32) as u8;
    let pal_sz: i32 = (*b).c2rust_unnamed.c2rust_unnamed.pal_sz[pl as usize] as i32;
    let mut cache: [pixel; 16] = [0; 16];
    let mut used_cache: [pixel; 8] = [0; 8];
    let mut l_cache: i32 = if pl != 0 {
        (*t).pal_sz_uv[1][by4 as usize] as i32
    } else {
        (*t).l.pal_sz[by4 as usize] as i32
    };
    let mut n_cache: i32 = 0;
    let mut a_cache: i32 = if by4 & 15 != 0 {
        if pl != 0 {
            (*t).pal_sz_uv[0][bx4 as usize] as i32
        } else {
            (*(*t).a).pal_sz[bx4 as usize] as i32
        }
    } else {
        0
    };
    let mut l: *const pixel =
        ((*t).c2rust_unnamed_0.al_pal_16bpc[1][by4 as usize][pl as usize]).as_mut_ptr();
    let mut a: *const pixel =
        ((*t).c2rust_unnamed_0.al_pal_16bpc[0][bx4 as usize][pl as usize]).as_mut_ptr();
    while l_cache != 0 && a_cache != 0 {
        if (*l as i32) < *a as i32 {
            if n_cache == 0 || cache[(n_cache - 1) as usize] as i32 != *l as i32 {
                let fresh11 = n_cache;
                n_cache = n_cache + 1;
                cache[fresh11 as usize] = *l;
            }
            l = l.offset(1);
            l_cache -= 1;
        } else {
            if *a as i32 == *l as i32 {
                l = l.offset(1);
                l_cache -= 1;
            }
            if n_cache == 0 || cache[(n_cache - 1) as usize] as i32 != *a as i32 {
                let fresh12 = n_cache;
                n_cache = n_cache + 1;
                cache[fresh12 as usize] = *a;
            }
            a = a.offset(1);
            a_cache -= 1;
        }
    }
    if l_cache != 0 {
        loop {
            if n_cache == 0 || cache[(n_cache - 1) as usize] as i32 != *l as i32 {
                let fresh13 = n_cache;
                n_cache = n_cache + 1;
                cache[fresh13 as usize] = *l;
            }
            l = l.offset(1);
            l_cache -= 1;
            if !(l_cache > 0) {
                break;
            }
        }
    } else if a_cache != 0 {
        loop {
            if n_cache == 0 || cache[(n_cache - 1) as usize] as i32 != *a as i32 {
                let fresh14 = n_cache;
                n_cache = n_cache + 1;
                cache[fresh14 as usize] = *a;
            }
            a = a.offset(1);
            a_cache -= 1;
            if !(a_cache > 0) {
                break;
            }
        }
    }
    let mut i: i32 = 0;
    let mut n: i32 = 0;
    while n < n_cache && i < pal_sz {
        if crate::simd::msac::dav1d_msac_decode_bool_equi(&raw mut (*ts).msac) != 0 {
            let fresh15 = i;
            i = i + 1;
            used_cache[fresh15 as usize] = cache[n as usize];
        }
        n += 1;
    }
    let n_used_cache: i32 = i;
    let pal: *mut pixel = if (*t).frame_thread.pass != 0 {
        ((*((*f).frame_thread.pal.cast::<[[pixel; 8]; 3]>()).offset(
            ((((*t).by >> 1) + ((*t).bx & 1)) as isize * ((*f).b4_stride >> 1)
                + (((*t).bx >> 1) + ((*t).by & 1)) as isize) as isize,
        ))[pl as usize])
            .as_mut_ptr()
    } else {
        ((*t)
            .scratch
            .c2rust_unnamed_0
            .c2rust_unnamed_1
            .c2rust_unnamed_0
            .pal_16bpc[pl as usize])
            .as_mut_ptr() as *mut pixel
    };
    if i < pal_sz {
        let bpc: i32 = if BITDEPTH == 8 { 8 } else { (*f).cur.p.bpc };
        let fresh16 = i;
        i = i + 1;
        let fresh17 = &raw mut *pal.offset(fresh16 as isize);
        *fresh17 = dav1d_msac_decode_bools(&raw mut (*ts).msac, bpc as u32) as pixel;
        let mut prev: i32 = *fresh17 as i32;
        if i < pal_sz {
            let mut bits: i32 = ((bpc - 3) as u32)
                .wrapping_add(dav1d_msac_decode_bools(&raw mut (*ts).msac, 2 as u32))
                as i32;
            let max: i32 = (1 << bpc) - 1;
            loop {
                let delta: i32 = dav1d_msac_decode_bools(&raw mut (*ts).msac, bits as u32) as i32;
                let fresh18 = i;
                i = i + 1;
                let fresh19 = &raw mut *pal.offset(fresh18 as isize);
                *fresh19 = imin(prev + delta + (pl == 0) as i32, max) as pixel;
                prev = *fresh19 as i32;
                if prev + (pl == 0) as i32 >= max {
                    while i < pal_sz {
                        *pal.offset(i as isize) = max as pixel;
                        i += 1;
                    }
                    break;
                } else {
                    bits = imin(bits, 1 + ulog2((max - prev - (pl == 0) as i32) as u32));
                    if !(i < pal_sz) {
                        break;
                    }
                }
            }
        }
        let mut n_0: i32 = 0;
        let mut m: i32 = n_used_cache;
        i = 0;
        while i < pal_sz {
            if n_0 < n_used_cache
                && (m >= pal_sz
                    || used_cache[n_0 as usize] as i32 <= *pal.offset(m as isize) as i32)
            {
                let fresh20 = n_0;
                n_0 = n_0 + 1;
                *pal.offset(i as isize) = used_cache[fresh20 as usize];
            } else {
                if !(m < pal_sz) as i32 as core::ffi::c_long != 0 {
                    crate::platform::assertion(
                        (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                            *b"dav1d_read_pal_plane_16bpc\0",
                        ))
                        .as_ptr(),
                        b"recon_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
                        2258,
                        b"m < pal_sz\0" as *const u8 as *const core::ffi::c_char,
                    );
                } else {
                };
                let fresh21 = m;
                m = m + 1;
                *pal.offset(i as isize) = *pal.offset(fresh21 as isize);
            }
            i += 1;
        }
    } else {
        memcpy(
            pal as *mut core::ffi::c_void,
            used_cache.as_mut_ptr() as *const core::ffi::c_void,
            (n_used_cache as usize).wrapping_mul(::core::mem::size_of::<pixel>() as usize),
        );
    }
    if 0 != 0
        && (*(*f).frame_hdr).frame_offset as i32 == 2
        && (*t).by >= 0
        && (*t).by < 4
        && (*t).bx >= 8
        && (*t).bx < 12
    {
        printf(
            b"Post-pal[pl=%d,sz=%d,cache_size=%d,used_cache=%d]: r=%d, cache=\0" as *const u8
                as *const core::ffi::c_char,
            pl,
            pal_sz,
            n_cache,
            n_used_cache,
            (*ts).msac.rng,
        );
        let mut n_1: i32 = 0;
        while n_1 < n_cache {
            printf(
                b"%c%02x\0" as *const u8 as *const core::ffi::c_char,
                if n_1 != 0 { ' ' as i32 } else { '[' as i32 },
                cache[n_1 as usize] as i32,
            );
            n_1 += 1;
        }
        printf(
            b"%s, pal=\0" as *const u8 as *const core::ffi::c_char,
            if n_cache != 0 {
                b"]\0" as *const u8 as *const core::ffi::c_char
            } else {
                b"[]\0" as *const u8 as *const core::ffi::c_char
            },
        );
        let mut n_2: i32 = 0;
        while n_2 < pal_sz {
            printf(
                b"%c%02x\0" as *const u8 as *const core::ffi::c_char,
                if n_2 != 0 { ' ' as i32 } else { '[' as i32 },
                *pal.offset(n_2 as isize) as i32,
            );
            n_2 += 1;
        }
        printf(b"]\n\0" as *const u8 as *const core::ffi::c_char);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_read_pal_uv_16bpc"
)]
pub unsafe extern "C" fn dav1d_read_pal_uv_16bpc(
    t: *mut Dav1dTaskContext,
    b: *mut Av1Block,
    sz_ctx: i32,
    bx4: i32,
    by4: i32,
) {
    dav1d_read_pal_plane_16bpc(t, b, 1, sz_ctx, bx4, by4);
    let ts: *mut Dav1dTileState = (*t).ts;
    let f: *const Dav1dFrameContext = (*t).f;
    let pal: *mut pixel = if (*t).frame_thread.pass != 0 {
        ((*((*f).frame_thread.pal.cast::<[[pixel; 8]; 3]>()).offset(
            ((((*t).by >> 1) + ((*t).bx & 1)) as isize * ((*f).b4_stride >> 1)
                + (((*t).bx >> 1) + ((*t).by & 1)) as isize) as isize,
        ))[2])
            .as_mut_ptr()
    } else {
        ((*t)
            .scratch
            .c2rust_unnamed_0
            .c2rust_unnamed_1
            .c2rust_unnamed_0
            .pal_16bpc[2])
            .as_mut_ptr() as *mut pixel
    };
    let bpc: i32 = if BITDEPTH == 8 { 8 } else { (*f).cur.p.bpc };
    if crate::simd::msac::dav1d_msac_decode_bool_equi(&raw mut (*ts).msac) != 0 {
        let bits: i32 = ((bpc - 4) as u32)
            .wrapping_add(dav1d_msac_decode_bools(&raw mut (*ts).msac, 2 as u32))
            as i32;
        let fresh22 = &raw mut *pal.offset(0);
        *fresh22 = dav1d_msac_decode_bools(&raw mut (*ts).msac, bpc as u32) as pixel;
        let mut prev: i32 = *fresh22 as i32;
        let max: i32 = (1 << bpc) - 1;
        let mut i: i32 = 1;
        while i < (*b).c2rust_unnamed.c2rust_unnamed.pal_sz[1] as i32 {
            let mut delta: i32 = dav1d_msac_decode_bools(&raw mut (*ts).msac, bits as u32) as i32;
            if delta != 0
                && crate::simd::msac::dav1d_msac_decode_bool_equi(&raw mut (*ts).msac) != 0
            {
                delta = -delta;
            }
            let fresh23 = &raw mut *pal.offset(i as isize);
            *fresh23 = (prev + delta & max) as pixel;
            prev = *fresh23 as i32;
            i += 1;
        }
    } else {
        let mut i_0: i32 = 0;
        while i_0 < (*b).c2rust_unnamed.c2rust_unnamed.pal_sz[1] as i32 {
            *pal.offset(i_0 as isize) =
                dav1d_msac_decode_bools(&raw mut (*ts).msac, bpc as u32) as pixel;
            i_0 += 1;
        }
    }
    if 0 != 0
        && (*(*f).frame_hdr).frame_offset as i32 == 2
        && (*t).by >= 0
        && (*t).by < 4
        && (*t).bx >= 8
        && (*t).bx < 12
    {
        printf(
            b"Post-pal[pl=2]: r=%d \0" as *const u8 as *const core::ffi::c_char,
            (*ts).msac.rng,
        );
        let mut n: i32 = 0;
        while n < (*b).c2rust_unnamed.c2rust_unnamed.pal_sz[1] as i32 {
            printf(
                b"%c%02x\0" as *const u8 as *const core::ffi::c_char,
                if n != 0 { ' ' as i32 } else { '[' as i32 },
                *pal.offset(n as isize) as i32,
            );
            n += 1;
        }
        printf(b"]\n\0" as *const u8 as *const core::ffi::c_char);
    }
}
