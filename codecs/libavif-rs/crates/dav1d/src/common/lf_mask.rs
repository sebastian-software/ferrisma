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

// Mechanically translated from upstream/dav1d/src/lf_mask.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::common::ctx::dav1d_memset_pow2;
use crate::common::tables::{dav1d_block_dimensions, dav1d_txfm_dimensions};
use crate::types::*;
use libc::{memcpy, memset};

#[inline]
unsafe extern "C" fn clz(mask: u32) -> i32 {
    return mask.leading_zeros() as i32;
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
unsafe extern "C" fn ulog2(v: u32) -> i32 {
    return 31 ^ clz(v);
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
unsafe extern "C" fn decomp_tx(
    txa: *mut [[[u8; 32]; 32]; 2],
    from: RectTxfmSize,
    depth: i32,
    y_off: i32,
    x_off: i32,
    tx_masks: *const u16,
) {
    let t_dim: *const TxfmInfo =
        &*dav1d_txfm_dimensions.as_ptr().offset(from as isize) as *const TxfmInfo;
    let is_split: i32 = if from as u32 == TX_4X4 as i32 as u32 || depth > 1 {
        0
    } else {
        *tx_masks.offset(depth as isize) as i32 >> y_off * 4 + x_off & 1
    };
    if is_split != 0 {
        let sub: RectTxfmSize = (*t_dim).sub as RectTxfmSize;
        let htw4: i32 = (*t_dim).w as i32 >> 1;
        let hth4: i32 = (*t_dim).h as i32 >> 1;
        decomp_tx(txa, sub, depth + 1, y_off * 2 + 0, x_off * 2 + 0, tx_masks);
        if (*t_dim).w as i32 >= (*t_dim).h as i32 {
            decomp_tx(
                &raw mut *(*(*(*txa.offset(0)).as_mut_ptr().offset(0))
                    .as_mut_ptr()
                    .offset(0))
                .as_mut_ptr()
                .offset(htw4 as isize) as *mut u8 as *mut [[[u8; 32]; 32]; 2],
                sub,
                depth + 1,
                y_off * 2 + 0,
                x_off * 2 + 1,
                tx_masks,
            );
        }
        if (*t_dim).h as i32 >= (*t_dim).w as i32 {
            decomp_tx(
                &raw mut *(*(*(*txa.offset(0)).as_mut_ptr().offset(0))
                    .as_mut_ptr()
                    .offset(hth4 as isize))
                .as_mut_ptr()
                .offset(0) as *mut u8 as *mut [[[u8; 32]; 32]; 2],
                sub,
                depth + 1,
                y_off * 2 + 1,
                x_off * 2 + 0,
                tx_masks,
            );
            if (*t_dim).w as i32 >= (*t_dim).h as i32 {
                decomp_tx(
                    &raw mut *(*(*(*txa.offset(0)).as_mut_ptr().offset(0))
                        .as_mut_ptr()
                        .offset(hth4 as isize))
                    .as_mut_ptr()
                    .offset(htw4 as isize) as *mut u8
                        as *mut [[[u8; 32]; 32]; 2],
                    sub,
                    depth + 1,
                    y_off * 2 + 1,
                    x_off * 2 + 1,
                    tx_masks,
                );
            }
        }
    } else {
        let lw: i32 = imin(2, (*t_dim).lw as i32) as i32;
        let lh: i32 = imin(2, (*t_dim).lh as i32) as i32;
        match (*t_dim).lw as i32 {
            0 => {
                let mut y: i32 = 0;
                while y < (*t_dim).h as i32 {
                    (*(&raw mut *(*(*(*txa.offset(0)).as_mut_ptr().offset(0))
                        .as_mut_ptr()
                        .offset(y as isize))
                    .as_mut_ptr()
                    .offset(0) as *mut u8 as *mut alias8))
                        .u8_0 = (lw * 0x1) as u8;
                    (*(&raw mut *(*(*(*txa.offset(1)).as_mut_ptr().offset(0))
                        .as_mut_ptr()
                        .offset(y as isize))
                    .as_mut_ptr()
                    .offset(0) as *mut u8 as *mut alias8))
                        .u8_0 = (lh * 0x1) as u8;
                    (*txa.offset(0 as isize))[1][y as usize][0] = (*t_dim).w;
                    y += 1;
                }
            }
            1 => {
                let mut y_0: i32 = 0;
                while y_0 < (*t_dim).h as i32 {
                    (*(&raw mut *(*(*(*txa.offset(0)).as_mut_ptr().offset(0))
                        .as_mut_ptr()
                        .offset(y_0 as isize))
                    .as_mut_ptr()
                    .offset(0) as *mut u8 as *mut alias16))
                        .u16_0 = (lw * 0x101) as u16;
                    (*(&raw mut *(*(*(*txa.offset(1)).as_mut_ptr().offset(0))
                        .as_mut_ptr()
                        .offset(y_0 as isize))
                    .as_mut_ptr()
                    .offset(0) as *mut u8 as *mut alias16))
                        .u16_0 = (lh * 0x101) as u16;
                    (*txa.offset(0 as isize))[1][y_0 as usize][0] = (*t_dim).w;
                    y_0 += 1;
                }
            }
            2 => {
                let mut y_1: i32 = 0;
                while y_1 < (*t_dim).h as i32 {
                    (*(&raw mut *(*(*(*txa.offset(0)).as_mut_ptr().offset(0))
                        .as_mut_ptr()
                        .offset(y_1 as isize))
                    .as_mut_ptr()
                    .offset(0) as *mut u8 as *mut alias32))
                        .u32_0 = (lw as u32).wrapping_mul(0x1010101 as u32) as u32;
                    (*(&raw mut *(*(*(*txa.offset(1)).as_mut_ptr().offset(0))
                        .as_mut_ptr()
                        .offset(y_1 as isize))
                    .as_mut_ptr()
                    .offset(0) as *mut u8 as *mut alias32))
                        .u32_0 = (lh as u32).wrapping_mul(0x1010101 as u32) as u32;
                    (*txa.offset(0 as isize))[1][y_1 as usize][0] = (*t_dim).w;
                    y_1 += 1;
                }
            }
            3 => {
                let mut y_2: i32 = 0;
                while y_2 < (*t_dim).h as i32 {
                    (*(&raw mut *(*(*(*txa.offset(0)).as_mut_ptr().offset(0))
                        .as_mut_ptr()
                        .offset(y_2 as isize))
                    .as_mut_ptr()
                    .offset(0) as *mut u8 as *mut alias64))
                        .u64_0 = (lw as u64).wrapping_mul(0x101010101010101 as u64) as u64;
                    (*(&raw mut *(*(*(*txa.offset(1)).as_mut_ptr().offset(0))
                        .as_mut_ptr()
                        .offset(y_2 as isize))
                    .as_mut_ptr()
                    .offset(0) as *mut u8 as *mut alias64))
                        .u64_0 = (lh as u64).wrapping_mul(0x101010101010101 as u64) as u64;
                    (*txa.offset(0 as isize))[1][y_2 as usize][0] = (*t_dim).w;
                    y_2 += 1;
                }
            }
            4 => {
                let mut y_3: i32 = 0;
                while y_3 < (*t_dim).h as i32 {
                    memset(
                        &raw mut *(*(*(*txa.offset(0)).as_mut_ptr().offset(0))
                            .as_mut_ptr()
                            .offset(y_3 as isize))
                        .as_mut_ptr()
                        .offset(0) as *mut u8 as *mut core::ffi::c_void,
                        lw,
                        16 as usize,
                    );
                    memset(
                        &raw mut *(*(*(*txa.offset(1)).as_mut_ptr().offset(0))
                            .as_mut_ptr()
                            .offset(y_3 as isize))
                        .as_mut_ptr()
                        .offset(0) as *mut u8 as *mut core::ffi::c_void,
                        lh,
                        16 as usize,
                    );
                    (*txa.offset(0 as isize))[1][y_3 as usize][0] = (*t_dim).w;
                    y_3 += 1;
                }
            }
            _ => {
                if (0 == 0) as i32 as core::ffi::c_long != 0 {
                    crate::platform::assertion(
                        (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(
                            *b"decomp_tx\0",
                        ))
                        .as_ptr(),
                        b"lf_mask.c\0" as *const u8 as *const core::ffi::c_char,
                        73,
                        b"0\0" as *const u8 as *const core::ffi::c_char,
                    );
                } else {
                };
            }
        }
        (dav1d_memset_pow2[(*t_dim).lw as usize]).expect("non-null function pointer")(
            ((*txa.offset(1 as isize))[1][0]).as_mut_ptr() as *mut core::ffi::c_void,
            (*t_dim).h as i32,
        );
    };
}
#[inline]
unsafe extern "C" fn mask_edges_inter(
    masks: *mut [[[u16; 2]; 3]; 32],
    by4: i32,
    bx4: i32,
    w4: i32,
    h4: i32,
    skip: i32,
    max_tx: RectTxfmSize,
    tx_masks: *const u16,
    a: *mut u8,
    l: *mut u8,
) {
    let t_dim: *const TxfmInfo =
        &*dav1d_txfm_dimensions.as_ptr().offset(max_tx as isize) as *const TxfmInfo;
    let mut y: i32 = 0;
    let mut x: i32 = 0;
    let mut txa: crate::platform::Aligned16<[[[[u8; 32]; 32]; 2]; 2]> =
        crate::platform::Aligned16([[[[0; 32]; 32]; 2]; 2]);
    let mut y_off: i32 = 0;
    let mut y_0: i32 = 0;
    while y_0 < h4 {
        let mut x_off: i32 = 0;
        let mut x_0: i32 = 0;
        while x_0 < w4 {
            decomp_tx(
                &raw mut *(*(*(*txa.0.as_mut_ptr().offset(0)).as_mut_ptr().offset(0))
                    .as_mut_ptr()
                    .offset(y_0 as isize))
                .as_mut_ptr()
                .offset(x_0 as isize) as *mut u8 as *mut [[[u8; 32]; 32]; 2],
                max_tx,
                0,
                y_off,
                x_off,
                tx_masks,
            );
            x_0 += (*t_dim).w as i32;
            x_off += 1;
        }
        y_0 += (*t_dim).h as i32;
        y_off += 1;
    }
    let mut mask: u32 = (1 as u32) << by4;
    y = 0;
    while y < h4 {
        let sidx: i32 = (mask >= 0x10000 as u32) as i32;
        let smask: u32 = mask >> (sidx << 4);
        let fresh12 = &raw mut (*masks.offset(0 as isize))[bx4 as usize][imin(
            txa.0[0][0][y as usize][0] as i32,
            *l.offset(y as isize) as i32,
        ) as usize][sidx as usize];
        *fresh12 = (*fresh12 as u32 | smask) as u16;
        y += 1;
        mask <<= 1;
    }
    x = 0;
    mask = (1 as u32) << bx4;
    while x < w4 {
        let sidx_0: i32 = (mask >= 0x10000 as u32) as i32;
        let smask_0: u32 = mask >> (sidx_0 << 4);
        let fresh13 = &raw mut (*masks.offset(1 as isize))[by4 as usize][imin(
            txa.0[1][0][0][x as usize] as i32,
            *a.offset(x as isize) as i32,
        ) as usize][sidx_0 as usize];
        *fresh13 = (*fresh13 as u32 | smask_0) as u16;
        x += 1;
        mask <<= 1;
    }
    if skip == 0 {
        y = 0;
        mask = (1 as u32) << by4;
        while y < h4 {
            let sidx_1: i32 = (mask >= 0x10000 as u32) as i32;
            let smask_1: u32 = mask >> (sidx_1 << 4);
            let mut ltx: i32 = txa.0[0][0][y as usize][0] as i32;
            let mut step: i32 = txa.0[0][1][y as usize][0] as i32;
            x = step;
            while x < w4 {
                let rtx: i32 = txa.0[0][0][y as usize][x as usize] as i32;
                let fresh14 = &raw mut (*masks.offset(0 as isize))[(bx4 + x) as usize]
                    [imin(rtx, ltx) as usize][sidx_1 as usize];
                *fresh14 = (*fresh14 as u32 | smask_1) as u16;
                ltx = rtx;
                step = txa.0[0][1][y as usize][x as usize] as i32;
                x += step;
            }
            y += 1;
            mask <<= 1;
        }
        x = 0;
        mask = (1 as u32) << bx4;
        while x < w4 {
            let sidx_2: i32 = (mask >= 0x10000 as u32) as i32;
            let smask_2: u32 = mask >> (sidx_2 << 4);
            let mut ttx: i32 = txa.0[1][0][0][x as usize] as i32;
            let mut step_0: i32 = txa.0[1][1][0][x as usize] as i32;
            y = step_0;
            while y < h4 {
                let btx: i32 = txa.0[1][0][y as usize][x as usize] as i32;
                let fresh15 = &raw mut (*masks.offset(1 as isize))[(by4 + y) as usize]
                    [imin(ttx, btx) as usize][sidx_2 as usize];
                *fresh15 = (*fresh15 as u32 | smask_2) as u16;
                ttx = btx;
                step_0 = txa.0[1][1][y as usize][x as usize] as i32;
                y += step_0;
            }
            x += 1;
            mask <<= 1;
        }
    }
    y = 0;
    while y < h4 {
        *l.offset(y as isize) = txa.0[0][0][y as usize][(w4 - 1) as usize];
        y += 1;
    }
    memcpy(
        a as *mut core::ffi::c_void,
        (txa.0[1][0][(h4 - 1) as usize]).as_mut_ptr() as *const core::ffi::c_void,
        w4 as usize,
    );
}
#[inline]
unsafe extern "C" fn mask_edges_intra(
    masks: *mut [[[u16; 2]; 3]; 32],
    by4: i32,
    bx4: i32,
    w4: i32,
    h4: i32,
    tx: RectTxfmSize,
    a: *mut u8,
    l: *mut u8,
) {
    let t_dim: *const TxfmInfo =
        &*dav1d_txfm_dimensions.as_ptr().offset(tx as isize) as *const TxfmInfo;
    let twl4: i32 = (*t_dim).lw as i32;
    let thl4: i32 = (*t_dim).lh as i32;
    let twl4c: i32 = imin(2, twl4) as i32;
    let thl4c: i32 = imin(2, thl4) as i32;
    let mut y: i32 = 0;
    let mut x: i32 = 0;
    let mut mask: u32 = (1 as u32) << by4;
    y = 0;
    while y < h4 {
        let sidx: i32 = (mask >= 0x10000 as u32) as i32;
        let smask: u32 = mask >> (sidx << 4);
        let fresh6 = &raw mut (*masks.offset(0 as isize))[bx4 as usize]
            [imin(twl4c, *l.offset(y as isize) as i32) as usize][sidx as usize];
        *fresh6 = (*fresh6 as u32 | smask) as u16;
        y += 1;
        mask <<= 1;
    }
    x = 0;
    mask = (1 as u32) << bx4;
    while x < w4 {
        let sidx_0: i32 = (mask >= 0x10000 as u32) as i32;
        let smask_0: u32 = mask >> (sidx_0 << 4);
        let fresh7 = &raw mut (*masks.offset(1 as isize))[by4 as usize]
            [imin(thl4c, *a.offset(x as isize) as i32) as usize][sidx_0 as usize];
        *fresh7 = (*fresh7 as u32 | smask_0) as u16;
        x += 1;
        mask <<= 1;
    }
    let hstep: i32 = (*t_dim).w as i32;
    let mut t: u32 = (1 as u32) << by4;
    let mut inner: u32 = ((t as u64) << h4).wrapping_sub(t as u64) as u32;
    let mut inner1: u32 = inner & 0xffff as u32;
    let mut inner2: u32 = inner >> 16;
    x = hstep;
    while x < w4 {
        if inner1 != 0 {
            let fresh8 =
                &raw mut (*masks.offset(0 as isize))[(bx4 + x) as usize][twl4c as usize][0];
            *fresh8 = (*fresh8 as u32 | inner1) as u16;
        }
        if inner2 != 0 {
            let fresh9 =
                &raw mut (*masks.offset(0 as isize))[(bx4 + x) as usize][twl4c as usize][1];
            *fresh9 = (*fresh9 as u32 | inner2) as u16;
        }
        x += hstep;
    }
    let vstep: i32 = (*t_dim).h as i32;
    t = (1 as u32) << bx4;
    inner = ((t as u64) << w4).wrapping_sub(t as u64) as u32;
    inner1 = inner & 0xffff as u32;
    inner2 = inner >> 16;
    y = vstep;
    while y < h4 {
        if inner1 != 0 {
            let fresh10 =
                &raw mut (*masks.offset(1 as isize))[(by4 + y) as usize][thl4c as usize][0];
            *fresh10 = (*fresh10 as u32 | inner1) as u16;
        }
        if inner2 != 0 {
            let fresh11 =
                &raw mut (*masks.offset(1 as isize))[(by4 + y) as usize][thl4c as usize][1];
            *fresh11 = (*fresh11 as u32 | inner2) as u16;
        }
        y += vstep;
    }
    dav1d_memset_likely_pow2(a as *mut core::ffi::c_void, thl4c, w4);
    dav1d_memset_likely_pow2(l as *mut core::ffi::c_void, twl4c, h4);
}
unsafe extern "C" fn mask_edges_chroma(
    masks: *mut [[[u16; 2]; 2]; 32],
    cby4: i32,
    cbx4: i32,
    cw4: i32,
    ch4: i32,
    skip_inter: i32,
    tx: RectTxfmSize,
    a: *mut u8,
    l: *mut u8,
    ss_hor: i32,
    ss_ver: i32,
) {
    let t_dim: *const TxfmInfo =
        &*dav1d_txfm_dimensions.as_ptr().offset(tx as isize) as *const TxfmInfo;
    let twl4: i32 = (*t_dim).lw as i32;
    let thl4: i32 = (*t_dim).lh as i32;
    let twl4c: i32 = (twl4 != 0) as i32;
    let thl4c: i32 = (thl4 != 0) as i32;
    let mut y: i32 = 0;
    let mut x: i32 = 0;
    let vbits: i32 = 4 - ss_ver;
    let hbits: i32 = 4 - ss_hor;
    let vmask: i32 = 16 >> ss_ver;
    let hmask: i32 = 16 >> ss_hor;
    let vmax: u32 = (1 << vmask) as u32;
    let hmax: u32 = (1 << hmask) as u32;
    let mut mask: u32 = (1 as u32) << cby4;
    y = 0;
    while y < ch4 {
        let sidx: i32 = (mask >= vmax) as i32;
        let smask: u32 = mask >> (sidx << vbits);
        let fresh0 = &raw mut (*masks.offset(0 as isize))[cbx4 as usize]
            [imin(twl4c, *l.offset(y as isize) as i32) as usize][sidx as usize];
        *fresh0 = (*fresh0 as u32 | smask) as u16;
        y += 1;
        mask <<= 1;
    }
    x = 0;
    mask = (1 as u32) << cbx4;
    while x < cw4 {
        let sidx_0: i32 = (mask >= hmax) as i32;
        let smask_0: u32 = mask >> (sidx_0 << hbits);
        let fresh1 = &raw mut (*masks.offset(1 as isize))[cby4 as usize]
            [imin(thl4c, *a.offset(x as isize) as i32) as usize][sidx_0 as usize];
        *fresh1 = (*fresh1 as u32 | smask_0) as u16;
        x += 1;
        mask <<= 1;
    }
    if skip_inter == 0 {
        let hstep: i32 = (*t_dim).w as i32;
        let mut t: u32 = (1 as u32) << cby4;
        let mut inner: u32 = ((t as u64) << ch4).wrapping_sub(t as u64) as u32;
        let mut inner1: u32 = inner & ((1 << vmask) - 1) as u32;
        let mut inner2: u32 = inner >> vmask;
        x = hstep;
        while x < cw4 {
            if inner1 != 0 {
                let fresh2 =
                    &raw mut (*masks.offset(0 as isize))[(cbx4 + x) as usize][twl4c as usize][0];
                *fresh2 = (*fresh2 as u32 | inner1) as u16;
            }
            if inner2 != 0 {
                let fresh3 =
                    &raw mut (*masks.offset(0 as isize))[(cbx4 + x) as usize][twl4c as usize][1];
                *fresh3 = (*fresh3 as u32 | inner2) as u16;
            }
            x += hstep;
        }
        let vstep: i32 = (*t_dim).h as i32;
        t = (1 as u32) << cbx4;
        inner = ((t as u64) << cw4).wrapping_sub(t as u64) as u32;
        inner1 = inner & ((1 << hmask) - 1) as u32;
        inner2 = inner >> hmask;
        y = vstep;
        while y < ch4 {
            if inner1 != 0 {
                let fresh4 =
                    &raw mut (*masks.offset(1 as isize))[(cby4 + y) as usize][thl4c as usize][0];
                *fresh4 = (*fresh4 as u32 | inner1) as u16;
            }
            if inner2 != 0 {
                let fresh5 =
                    &raw mut (*masks.offset(1 as isize))[(cby4 + y) as usize][thl4c as usize][1];
                *fresh5 = (*fresh5 as u32 | inner2) as u16;
            }
            y += vstep;
        }
    }
    dav1d_memset_likely_pow2(a as *mut core::ffi::c_void, thl4c, cw4);
    dav1d_memset_likely_pow2(l as *mut core::ffi::c_void, twl4c, ch4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_create_lf_mask_intra"
)]
pub unsafe extern "C" fn dav1d_create_lf_mask_intra(
    lflvl: *mut Av1Filter,
    level_cache: *mut [u8; 4],
    b4_stride: isize,
    mut filter_level: *const [[u8; 2]; 8],
    bx: i32,
    by: i32,
    iw: i32,
    ih: i32,
    bs: BlockSize,
    ytx: RectTxfmSize,
    uvtx: RectTxfmSize,
    layout: Dav1dPixelLayout,
    ay: *mut u8,
    ly: *mut u8,
    auv: *mut u8,
    luv: *mut u8,
) {
    let b_dim: *const u8 = (dav1d_block_dimensions[bs as usize]).as_ptr();
    let bw4: i32 = imin(iw - bx, *b_dim.offset(0) as i32) as i32;
    let bh4: i32 = imin(ih - by, *b_dim.offset(1) as i32) as i32;
    let bx4: i32 = bx & 31;
    let by4: i32 = by & 31;
    if !(bw4 >= 0 && bh4 >= 0) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                *b"dav1d_create_lf_mask_intra\0",
            ))
            .as_ptr(),
            b"lf_mask.c\0" as *const u8 as *const core::ffi::c_char,
            277,
            b"bw4 >= 0 && bh4 >= 0\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    if bw4 != 0 && bh4 != 0 {
        let mut level_cache_ptr: *mut [u8; 4] = level_cache
            .offset((by as isize * b4_stride) as isize)
            .offset(bx as isize);
        let mut y: i32 = 0;
        while y < bh4 {
            let mut x: i32 = 0;
            while x < bw4 {
                (*level_cache_ptr.offset(x as isize))[0] = (*filter_level.offset(0 as isize))[0][0];
                (*level_cache_ptr.offset(x as isize))[1] = (*filter_level.offset(1 as isize))[0][0];
                x += 1;
            }
            level_cache_ptr = level_cache_ptr.offset(b4_stride as isize);
            y += 1;
        }
        mask_edges_intra(
            ((*lflvl).filter_y).as_mut_ptr() as *mut [[[u16; 2]; 3]; 32],
            by4,
            bx4,
            bw4,
            bh4,
            ytx,
            ay,
            ly,
        );
    }
    if auv.is_null() {
        return;
    }
    let ss_ver: i32 = (layout as u32 == DAV1D_PIXEL_LAYOUT_I420 as i32 as u32) as i32;
    let ss_hor: i32 = (layout as u32 != DAV1D_PIXEL_LAYOUT_I444 as i32 as u32) as i32;
    let cbw4: i32 = imin(
        (iw + ss_hor >> ss_hor) - (bx >> ss_hor),
        *b_dim.offset(0) as i32 + ss_hor >> ss_hor,
    ) as i32;
    let cbh4: i32 = imin(
        (ih + ss_ver >> ss_ver) - (by >> ss_ver),
        *b_dim.offset(1) as i32 + ss_ver >> ss_ver,
    ) as i32;
    if !(cbw4 >= 0 && cbh4 >= 0) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                *b"dav1d_create_lf_mask_intra\0",
            ))
            .as_ptr(),
            b"lf_mask.c\0" as *const u8 as *const core::ffi::c_char,
            300,
            b"cbw4 >= 0 && cbh4 >= 0\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    if cbw4 == 0 || cbh4 == 0 {
        return;
    }
    let cbx4: i32 = bx4 >> ss_hor;
    let cby4: i32 = by4 >> ss_ver;
    let mut level_cache_ptr_0: *mut [u8; 4] = level_cache
        .offset(((by >> ss_ver) as isize * b4_stride) as isize)
        .offset((bx >> ss_hor) as isize);
    let mut y_0: i32 = 0;
    while y_0 < cbh4 {
        let mut x_0: i32 = 0;
        while x_0 < cbw4 {
            (*level_cache_ptr_0.offset(x_0 as isize))[2] = (*filter_level.offset(2 as isize))[0][0];
            (*level_cache_ptr_0.offset(x_0 as isize))[3] = (*filter_level.offset(3 as isize))[0][0];
            x_0 += 1;
        }
        level_cache_ptr_0 = level_cache_ptr_0.offset(b4_stride as isize);
        y_0 += 1;
    }
    mask_edges_chroma(
        ((*lflvl).filter_uv).as_mut_ptr() as *mut [[[u16; 2]; 2]; 32],
        cby4,
        cbx4,
        cbw4,
        cbh4,
        0,
        uvtx,
        auv,
        luv,
        ss_hor,
        ss_ver,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_create_lf_mask_inter"
)]
pub unsafe extern "C" fn dav1d_create_lf_mask_inter(
    lflvl: *mut Av1Filter,
    level_cache: *mut [u8; 4],
    b4_stride: isize,
    mut filter_level: *const [[u8; 2]; 8],
    bx: i32,
    by: i32,
    iw: i32,
    ih: i32,
    skip: i32,
    bs: BlockSize,
    max_ytx: RectTxfmSize,
    tx_masks: *const u16,
    uvtx: RectTxfmSize,
    layout: Dav1dPixelLayout,
    ay: *mut u8,
    ly: *mut u8,
    auv: *mut u8,
    luv: *mut u8,
) {
    let b_dim: *const u8 = (dav1d_block_dimensions[bs as usize]).as_ptr();
    let bw4: i32 = imin(iw - bx, *b_dim.offset(0) as i32) as i32;
    let bh4: i32 = imin(ih - by, *b_dim.offset(1) as i32) as i32;
    let bx4: i32 = bx & 31;
    let by4: i32 = by & 31;
    if !(bw4 >= 0 && bh4 >= 0) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                *b"dav1d_create_lf_mask_inter\0",
            ))
            .as_ptr(),
            b"lf_mask.c\0" as *const u8 as *const core::ffi::c_char,
            340,
            b"bw4 >= 0 && bh4 >= 0\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    if bw4 != 0 && bh4 != 0 {
        let mut level_cache_ptr: *mut [u8; 4] = level_cache
            .offset((by as isize * b4_stride) as isize)
            .offset(bx as isize);
        let mut y: i32 = 0;
        while y < bh4 {
            let mut x: i32 = 0;
            while x < bw4 {
                (*level_cache_ptr.offset(x as isize))[0] = (*filter_level.offset(0 as isize))[0][0];
                (*level_cache_ptr.offset(x as isize))[1] = (*filter_level.offset(1 as isize))[0][0];
                x += 1;
            }
            level_cache_ptr = level_cache_ptr.offset(b4_stride as isize);
            y += 1;
        }
        mask_edges_inter(
            ((*lflvl).filter_y).as_mut_ptr() as *mut [[[u16; 2]; 3]; 32],
            by4,
            bx4,
            bw4,
            bh4,
            skip,
            max_ytx,
            tx_masks,
            ay,
            ly,
        );
    }
    if auv.is_null() {
        return;
    }
    let ss_ver: i32 = (layout as u32 == DAV1D_PIXEL_LAYOUT_I420 as i32 as u32) as i32;
    let ss_hor: i32 = (layout as u32 != DAV1D_PIXEL_LAYOUT_I444 as i32 as u32) as i32;
    let cbw4: i32 = imin(
        (iw + ss_hor >> ss_hor) - (bx >> ss_hor),
        *b_dim.offset(0) as i32 + ss_hor >> ss_hor,
    ) as i32;
    let cbh4: i32 = imin(
        (ih + ss_ver >> ss_ver) - (by >> ss_ver),
        *b_dim.offset(1) as i32 + ss_ver >> ss_ver,
    ) as i32;
    if !(cbw4 >= 0 && cbh4 >= 0) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                *b"dav1d_create_lf_mask_inter\0",
            ))
            .as_ptr(),
            b"lf_mask.c\0" as *const u8 as *const core::ffi::c_char,
            364,
            b"cbw4 >= 0 && cbh4 >= 0\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    if cbw4 == 0 || cbh4 == 0 {
        return;
    }
    let cbx4: i32 = bx4 >> ss_hor;
    let cby4: i32 = by4 >> ss_ver;
    let mut level_cache_ptr_0: *mut [u8; 4] = level_cache
        .offset(((by >> ss_ver) as isize * b4_stride) as isize)
        .offset((bx >> ss_hor) as isize);
    let mut y_0: i32 = 0;
    while y_0 < cbh4 {
        let mut x_0: i32 = 0;
        while x_0 < cbw4 {
            (*level_cache_ptr_0.offset(x_0 as isize))[2] = (*filter_level.offset(2 as isize))[0][0];
            (*level_cache_ptr_0.offset(x_0 as isize))[3] = (*filter_level.offset(3 as isize))[0][0];
            x_0 += 1;
        }
        level_cache_ptr_0 = level_cache_ptr_0.offset(b4_stride as isize);
        y_0 += 1;
    }
    mask_edges_chroma(
        ((*lflvl).filter_uv).as_mut_ptr() as *mut [[[u16; 2]; 2]; 32],
        cby4,
        cbx4,
        cbw4,
        cbh4,
        skip,
        uvtx,
        auv,
        luv,
        ss_hor,
        ss_ver,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_calc_eih")]
pub unsafe extern "C" fn dav1d_calc_eih(lim_lut: *mut Av1FilterLUT, filter_sharpness: i32) {
    let sharp: i32 = filter_sharpness;
    let mut level: i32 = 0;
    while level < 64 {
        let mut limit: i32 = level;
        if sharp > 0 {
            limit >>= sharp + 3 >> 2;
            limit = imin(limit, 9 - sharp);
        }
        limit = imax(limit, 1);
        (*lim_lut).i[level as usize] = limit as u8;
        (*lim_lut).e[level as usize] = (2 * (level + 2) + limit) as u8;
        level += 1;
    }
    (*lim_lut).sharp[0] = (sharp + 3 >> 2) as u64;
    (*lim_lut).sharp[1] = (if sharp != 0 { 9 - sharp } else { 0xff }) as u64;
}
unsafe extern "C" fn calc_lf_value(
    lflvl_values: *mut [u8; 2],
    base_lvl: i32,
    lf_delta: i32,
    seg_delta: i32,
    mr_delta: *const Dav1dLoopfilterModeRefDeltas,
) {
    let base: i32 = iclip(iclip(base_lvl + lf_delta, 0, 63) + seg_delta, 0, 63) as i32;
    if mr_delta.is_null() {
        memset(
            lflvl_values as *mut core::ffi::c_void,
            base,
            (::core::mem::size_of::<[u8; 2]>() as usize).wrapping_mul(8 as usize),
        );
    } else {
        let sh: i32 = (base >= 32) as i32;
        let fresh16 = &raw mut (*lflvl_values.offset(0))[1];
        *fresh16 = iclip(base + (*mr_delta).ref_delta[0] as i32 * (1 << sh), 0, 63) as u8;
        (*lflvl_values.offset(0))[0] = *fresh16;
        let mut r: i32 = 1;
        while r < 8 {
            let mut m: i32 = 0;
            while m < 2 {
                let delta: i32 = (*mr_delta).mode_delta[m as usize] as i32
                    + (*mr_delta).ref_delta[r as usize] as i32;
                (*lflvl_values.offset(r as isize))[m as usize] =
                    iclip(base + delta * (1 << sh), 0, 63) as u8;
                m += 1;
            }
            r += 1;
        }
    };
}
#[inline]
unsafe extern "C" fn calc_lf_value_chroma(
    lflvl_values: *mut [u8; 2],
    base_lvl: i32,
    lf_delta: i32,
    seg_delta: i32,
    mr_delta: *const Dav1dLoopfilterModeRefDeltas,
) {
    if base_lvl == 0 {
        memset(
            lflvl_values as *mut core::ffi::c_void,
            0,
            (::core::mem::size_of::<[u8; 2]>() as usize).wrapping_mul(8 as usize),
        );
    } else {
        calc_lf_value(lflvl_values, base_lvl, lf_delta, seg_delta, mr_delta);
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_calc_lf_values")]
pub unsafe extern "C" fn dav1d_calc_lf_values(
    lflvl_values: *mut [[[u8; 2]; 8]; 4],
    hdr: *const Dav1dFrameHeader,
    mut lf_delta: *const i8,
) {
    let n_seg: i32 = if (*hdr).segmentation.enabled as i32 != 0 {
        8
    } else {
        1
    };
    if (*hdr).loopfilter.level_y[0] == 0 && (*hdr).loopfilter.level_y[1] == 0 {
        memset(
            lflvl_values as *mut core::ffi::c_void,
            0,
            (::core::mem::size_of::<[[[u8; 2]; 8]; 4]>() as usize).wrapping_mul(n_seg as usize),
        );
        return;
    }
    let mr_deltas: *const Dav1dLoopfilterModeRefDeltas =
        if (*hdr).loopfilter.mode_ref_delta_enabled as i32 != 0 {
            &(*hdr).loopfilter.mode_ref_deltas
        } else {
            0 as *const Dav1dLoopfilterModeRefDeltas
        };
    let mut s: i32 = 0;
    while s < n_seg {
        let segd: *const Dav1dSegmentationData = if (*hdr).segmentation.enabled as i32 != 0 {
            &*((*hdr).segmentation.seg_data.d).as_ptr().offset(s as isize)
                as *const Dav1dSegmentationData
        } else {
            0 as *const Dav1dSegmentationData
        };
        calc_lf_value(
            ((*lflvl_values.offset(s as isize))[0]).as_mut_ptr() as *mut [u8; 2],
            (*hdr).loopfilter.level_y[0] as i32,
            *lf_delta.offset(0) as i32,
            if !segd.is_null() {
                (*segd).delta_lf_y_v as i32
            } else {
                0
            },
            mr_deltas,
        );
        calc_lf_value(
            ((*lflvl_values.offset(s as isize))[1]).as_mut_ptr() as *mut [u8; 2],
            (*hdr).loopfilter.level_y[1] as i32,
            *lf_delta.offset(
                (if (*hdr).delta.lf.multi as i32 != 0 {
                    1
                } else {
                    0
                }) as isize,
            ) as i32,
            if !segd.is_null() {
                (*segd).delta_lf_y_h as i32
            } else {
                0
            },
            mr_deltas,
        );
        calc_lf_value_chroma(
            ((*lflvl_values.offset(s as isize))[2]).as_mut_ptr() as *mut [u8; 2],
            (*hdr).loopfilter.level_u as i32,
            *lf_delta.offset(
                (if (*hdr).delta.lf.multi as i32 != 0 {
                    2
                } else {
                    0
                }) as isize,
            ) as i32,
            if !segd.is_null() {
                (*segd).delta_lf_u as i32
            } else {
                0
            },
            mr_deltas,
        );
        calc_lf_value_chroma(
            ((*lflvl_values.offset(s as isize))[3]).as_mut_ptr() as *mut [u8; 2],
            (*hdr).loopfilter.level_v as i32,
            *lf_delta.offset(
                (if (*hdr).delta.lf.multi as i32 != 0 {
                    3
                } else {
                    0
                }) as isize,
            ) as i32,
            if !segd.is_null() {
                (*segd).delta_lf_v as i32
            } else {
                0
            },
            mr_deltas,
        );
        s += 1;
    }
}
