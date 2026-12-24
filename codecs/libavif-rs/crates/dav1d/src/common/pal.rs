/*
 * Copyright © 2023, VideoLAN and dav1d authors
 * Copyright © 2023, Two Orioles, LLC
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

// Mechanically translated from upstream/dav1d/src/pal.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::types::*;
use libc::{memcpy, memset};

unsafe extern "C" fn pal_idx_finish_c(
    mut dst: *mut u8,
    mut src: *const u8,
    bw: i32,
    bh: i32,
    w: i32,
    h: i32,
) {
    if !(bw >= 4 && bw <= 64 && bw & bw - 1 == 0) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"pal_idx_finish_c\0"))
                .as_ptr(),
            b"pal.c\0" as *const u8 as *const core::ffi::c_char,
            41,
            b"bw >= 4 && bw <= 64 && !(bw & (bw - 1))\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    if !(bh >= 4 && bh <= 64 && bh & bh - 1 == 0) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"pal_idx_finish_c\0"))
                .as_ptr(),
            b"pal.c\0" as *const u8 as *const core::ffi::c_char,
            42,
            b"bh >= 4 && bh <= 64 && !(bh & (bh - 1))\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    if !(w >= 4 && w <= bw && w & 3 == 0) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"pal_idx_finish_c\0"))
                .as_ptr(),
            b"pal.c\0" as *const u8 as *const core::ffi::c_char,
            43,
            b"w >= 4 && w <= bw && !(w & 3)\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    if !(h >= 4 && h <= bh && h & 3 == 0) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"pal_idx_finish_c\0"))
                .as_ptr(),
            b"pal.c\0" as *const u8 as *const core::ffi::c_char,
            44,
            b"h >= 4 && h <= bh && !(h & 3)\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    let dst_w: i32 = w / 2;
    let dst_bw: i32 = bw / 2;
    let mut y: i32 = 0;
    while y < h {
        let mut x: i32 = 0;
        while x < dst_w {
            *dst.offset(x as isize) = (*src.offset((x * 2 + 0) as isize) as i32
                | (*src.offset((x * 2 + 1) as isize) as i32) << 4)
                as u8;
            x += 1;
        }
        if dst_w < dst_bw {
            memset(
                dst.offset(dst_w as isize) as *mut core::ffi::c_void,
                *src.offset((w - 1) as isize) as i32 * 0x11,
                (dst_bw - dst_w) as usize,
            );
        }
        y += 1;
        src = src.offset(bw as isize);
        dst = dst.offset(dst_bw as isize);
    }
    if h < bh {
        let last_row: *const u8 = &raw mut *dst.offset(-dst_bw as isize) as *mut u8;
        let mut y_0: i32 = h;
        while y_0 < bh {
            memcpy(
                dst as *mut core::ffi::c_void,
                last_row as *const core::ffi::c_void,
                dst_bw as usize,
            );
            y_0 += 1;
            dst = dst.offset(dst_bw as isize);
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_pal_dsp_init")]
#[cold]
pub unsafe extern "C" fn dav1d_pal_dsp_init(c: *mut Dav1dPalDSPContext) {
    (*c).pal_idx_finish = Some(pal_idx_finish_c);
}
