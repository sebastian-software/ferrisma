/*
 * Copyright © 2018-2019, VideoLAN and dav1d authors
 * Copyright © 2018-2019, Two Orioles, LLC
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

// Mechanically translated from upstream/dav1d/src/itx_tmpl.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use super::types::*;
use crate::common::itx_1d::{dav1d_inv_wht4_1d_c, dav1d_tx1d_fns, dav1d_tx1d_types};
use crate::common::scan::{
    dav1d_init_last_nonzero_col_from_eob_tables, dav1d_last_nonzero_col_from_eob,
};
use crate::common::tables::dav1d_txfm_dimensions;
use crate::types::*;
use libc::memset;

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
#[inline(never)]
unsafe extern "C" fn inv_txfm_add_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    tx: i32,
    shift: i32,
    txtp: TxfmType,
    bitdepth_max: i32,
) {
    let t_dim: *const TxfmInfo =
        &*dav1d_txfm_dimensions.as_ptr().offset(tx as isize) as *const TxfmInfo;
    let w: i32 = 4 * (*t_dim).w as i32;
    let h: i32 = 4 * (*t_dim).h as i32;
    let has_dconly: i32 = (txtp as u32 == DCT_DCT as i32 as u32) as i32;
    if !(w >= 4 && w <= 64) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"inv_txfm_add_c\0"))
                .as_ptr(),
            b"itx_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
            51,
            b"w >= 4 && w <= 64\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    if !(h >= 4 && h <= 64) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"inv_txfm_add_c\0"))
                .as_ptr(),
            b"itx_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
            52,
            b"h >= 4 && h <= 64\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    if !(eob >= 0) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"inv_txfm_add_c\0"))
                .as_ptr(),
            b"itx_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
            53,
            b"eob >= 0\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    let is_rect2: i32 = (w * 2 == h || h * 2 == w) as i32;
    let rnd: i32 = 1 << shift >> 1;
    if eob < has_dconly {
        let mut dc: i32 = *coeff.offset(0);
        *coeff.offset(0) = 0 as coef;
        if is_rect2 != 0 {
            dc = dc * 181 + 128 >> 8;
        }
        dc = dc * 181 + 128 >> 8;
        dc = dc + rnd >> shift;
        dc = dc * 181 + 128 + 2048 >> 12;
        let mut y: i32 = 0;
        while y < h {
            let mut x: i32 = 0;
            while x < w {
                *dst.offset(x as isize) =
                    iclip(*dst.offset(x as isize) as i32 + dc, 0, bitdepth_max) as pixel;
                x += 1;
            }
            y += 1;
            dst = dst.offset(PXSTRIDE(stride) as isize);
        }
        return;
    }
    let txtps: *const u8 = (dav1d_tx1d_types[txtp as usize]).as_ptr();
    let first_1d_fn: itx_1d_fn = dav1d_tx1d_fns[(*t_dim).lw as usize][*txtps.offset(0) as usize];
    let second_1d_fn: itx_1d_fn = dav1d_tx1d_fns[(*t_dim).lh as usize][*txtps.offset(1) as usize];
    let sh: i32 = imin(h, 32) as i32;
    let sw: i32 = imin(w, 32) as i32;
    let row_clip_min: i32 = ((!bitdepth_max as u32) << 7) as i32;
    let col_clip_min: i32 = ((!bitdepth_max as u32) << 5) as i32;
    let row_clip_max: i32 = !row_clip_min;
    let col_clip_max: i32 = !col_clip_min;
    let mut tmp: [i32; 4096] = [0; 4096];
    let mut c: *mut i32 = tmp.as_mut_ptr();
    let mut last_nonzero_col: i32 = 0;
    if *txtps.offset(1) as i32 == IDENTITY as i32 && *txtps.offset(0) as i32 != IDENTITY as i32 {
        last_nonzero_col = imin(sh - 1, eob);
    } else if *txtps.offset(0) as i32 == IDENTITY as i32
        && *txtps.offset(1) as i32 != IDENTITY as i32
    {
        last_nonzero_col = eob >> (*t_dim).lw as i32 + 2;
    } else {
        last_nonzero_col =
            *(dav1d_last_nonzero_col_from_eob[tx as usize]).offset(eob as isize) as i32;
    }
    if !(last_nonzero_col < sh) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"inv_txfm_add_c\0"))
                .as_ptr(),
            b"itx_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
            95,
            b"last_nonzero_col < sh\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    let mut y_0: i32 = 0;
    while y_0 <= last_nonzero_col {
        if is_rect2 != 0 {
            let mut x_0: i32 = 0;
            while x_0 < sw {
                *c.offset(x_0 as isize) = (*coeff.offset((y_0 + x_0 * sh) as isize) * 181 as coef
                    + 128 as coef
                    >> 8) as i32;
                x_0 += 1;
            }
        } else {
            let mut x_1: i32 = 0;
            while x_1 < sw {
                *c.offset(x_1 as isize) = *coeff.offset((y_0 + x_1 * sh) as isize) as i32;
                x_1 += 1;
            }
        }
        first_1d_fn.expect("non-null function pointer")(c, 1 as isize, row_clip_min, row_clip_max);
        y_0 += 1;
        c = c.offset(w as isize);
    }
    if (last_nonzero_col + 1) < sh {
        memset(
            c as *mut core::ffi::c_void,
            0,
            (::core::mem::size_of::<i32>() as usize)
                .wrapping_mul((sh - last_nonzero_col - 1) as usize)
                .wrapping_mul(w as usize),
        );
    }
    memset(
        coeff as *mut core::ffi::c_void,
        0,
        (::core::mem::size_of::<coef>() as usize)
            .wrapping_mul(sw as usize)
            .wrapping_mul(sh as usize),
    );
    let mut i: i32 = 0;
    while i < w * sh {
        tmp[i as usize] = iclip(tmp[i as usize] + rnd >> shift, col_clip_min, col_clip_max) as i32;
        i += 1;
    }
    let mut x_2: i32 = 0;
    while x_2 < w {
        second_1d_fn.expect("non-null function pointer")(
            &raw mut *tmp.as_mut_ptr().offset(x_2 as isize),
            w as isize,
            col_clip_min,
            col_clip_max,
        );
        x_2 += 1;
    }
    c = tmp.as_mut_ptr();
    let mut y_1: i32 = 0;
    while y_1 < h {
        let mut x_3: i32 = 0;
        while x_3 < w {
            let fresh0 = c;
            c = c.offset(1);
            *dst.offset(x_3 as isize) = iclip(
                *dst.offset(x_3 as isize) as i32 + (*fresh0 + 8 >> 4),
                0,
                bitdepth_max,
            ) as pixel;
            x_3 += 1;
        }
        y_1 += 1;
        dst = dst.offset(PXSTRIDE(stride) as isize);
    }
}
unsafe extern "C" fn inv_txfm_add_identity_adst_4x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_4X4 as i32,
        0,
        H_ADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_identity_identity_4x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_4X4 as i32,
        0,
        IDTX,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_adst_identity_4x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_4X4 as i32,
        0,
        V_ADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_identity_flipadst_4x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_4X4 as i32,
        0,
        H_FLIPADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_flipadst_identity_4x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_4X4 as i32,
        0,
        V_FLIPADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_identity_dct_4x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_4X4 as i32,
        0,
        H_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_identity_4x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_4X4 as i32,
        0,
        V_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_flipadst_flipadst_4x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_4X4 as i32,
        0,
        FLIPADST_FLIPADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_flipadst_4x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_4X4 as i32,
        0,
        DCT_FLIPADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_flipadst_dct_4x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_4X4 as i32,
        0,
        FLIPADST_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_adst_flipadst_4x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_4X4 as i32,
        0,
        ADST_FLIPADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_flipadst_adst_4x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_4X4 as i32,
        0,
        FLIPADST_ADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_adst_adst_4x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_4X4 as i32,
        0,
        ADST_ADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_adst_4x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_4X4 as i32,
        0,
        DCT_ADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_adst_dct_4x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_4X4 as i32,
        0,
        ADST_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_dct_4x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_4X4 as i32,
        0,
        DCT_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_dct_4x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_4X8 as i32,
        0,
        DCT_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_adst_adst_4x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_4X8 as i32,
        0,
        ADST_ADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_identity_adst_4x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_4X8 as i32,
        0,
        H_ADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_adst_identity_4x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_4X8 as i32,
        0,
        V_ADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_identity_flipadst_4x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_4X8 as i32,
        0,
        H_FLIPADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_flipadst_identity_4x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_4X8 as i32,
        0,
        V_FLIPADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_identity_dct_4x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_4X8 as i32,
        0,
        H_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_identity_4x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_4X8 as i32,
        0,
        V_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_flipadst_flipadst_4x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_4X8 as i32,
        0,
        FLIPADST_FLIPADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_flipadst_4x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_4X8 as i32,
        0,
        DCT_FLIPADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_flipadst_dct_4x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_4X8 as i32,
        0,
        FLIPADST_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_adst_flipadst_4x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_4X8 as i32,
        0,
        ADST_FLIPADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_flipadst_adst_4x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_4X8 as i32,
        0,
        FLIPADST_ADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_adst_4x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_4X8 as i32,
        0,
        DCT_ADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_adst_dct_4x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_4X8 as i32,
        0,
        ADST_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_identity_identity_4x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_4X8 as i32,
        0,
        IDTX,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_identity_adst_4x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_4X16 as i32,
        1,
        H_ADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_adst_identity_4x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_4X16 as i32,
        1,
        V_ADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_identity_flipadst_4x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_4X16 as i32,
        1,
        H_FLIPADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_flipadst_identity_4x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_4X16 as i32,
        1,
        V_FLIPADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_identity_dct_4x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_4X16 as i32,
        1,
        H_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_identity_4x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_4X16 as i32,
        1,
        V_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_flipadst_flipadst_4x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_4X16 as i32,
        1,
        FLIPADST_FLIPADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_flipadst_4x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_4X16 as i32,
        1,
        DCT_FLIPADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_flipadst_dct_4x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_4X16 as i32,
        1,
        FLIPADST_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_adst_flipadst_4x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_4X16 as i32,
        1,
        ADST_FLIPADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_flipadst_adst_4x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_4X16 as i32,
        1,
        FLIPADST_ADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_adst_adst_4x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_4X16 as i32,
        1,
        ADST_ADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_adst_4x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_4X16 as i32,
        1,
        DCT_ADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_adst_dct_4x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_4X16 as i32,
        1,
        ADST_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_identity_identity_4x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_4X16 as i32,
        1,
        IDTX,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_dct_4x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_4X16 as i32,
        1,
        DCT_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_adst_flipadst_8x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_8X4 as i32,
        0,
        ADST_FLIPADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_dct_8x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_8X4 as i32,
        0,
        DCT_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_adst_identity_8x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_8X4 as i32,
        0,
        V_ADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_identity_flipadst_8x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_8X4 as i32,
        0,
        H_FLIPADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_flipadst_identity_8x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_8X4 as i32,
        0,
        V_FLIPADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_identity_dct_8x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_8X4 as i32,
        0,
        H_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_identity_8x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_8X4 as i32,
        0,
        V_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_flipadst_flipadst_8x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_8X4 as i32,
        0,
        FLIPADST_FLIPADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_flipadst_8x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_8X4 as i32,
        0,
        DCT_FLIPADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_flipadst_dct_8x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_8X4 as i32,
        0,
        FLIPADST_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_identity_adst_8x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_8X4 as i32,
        0,
        H_ADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_flipadst_adst_8x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_8X4 as i32,
        0,
        FLIPADST_ADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_adst_adst_8x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_8X4 as i32,
        0,
        ADST_ADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_adst_8x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_8X4 as i32,
        0,
        DCT_ADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_adst_dct_8x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_8X4 as i32,
        0,
        ADST_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_identity_identity_8x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_8X4 as i32,
        0,
        IDTX,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_adst_adst_8x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_8X8 as i32,
        1,
        ADST_ADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_dct_8x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_8X8 as i32,
        1,
        DCT_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_identity_adst_8x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_8X8 as i32,
        1,
        H_ADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_adst_identity_8x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_8X8 as i32,
        1,
        V_ADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_identity_flipadst_8x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_8X8 as i32,
        1,
        H_FLIPADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_flipadst_identity_8x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_8X8 as i32,
        1,
        V_FLIPADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_identity_dct_8x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_8X8 as i32,
        1,
        H_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_identity_8x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_8X8 as i32,
        1,
        V_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_flipadst_flipadst_8x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_8X8 as i32,
        1,
        FLIPADST_FLIPADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_flipadst_8x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_8X8 as i32,
        1,
        DCT_FLIPADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_flipadst_dct_8x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_8X8 as i32,
        1,
        FLIPADST_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_adst_flipadst_8x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_8X8 as i32,
        1,
        ADST_FLIPADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_flipadst_adst_8x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_8X8 as i32,
        1,
        FLIPADST_ADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_adst_8x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_8X8 as i32,
        1,
        DCT_ADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_adst_dct_8x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_8X8 as i32,
        1,
        ADST_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_identity_identity_8x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_8X8 as i32,
        1,
        IDTX,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_adst_adst_8x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_8X16 as i32,
        1,
        ADST_ADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_flipadst_adst_8x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_8X16 as i32,
        1,
        FLIPADST_ADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_adst_8x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_8X16 as i32,
        1,
        DCT_ADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_adst_dct_8x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_8X16 as i32,
        1,
        ADST_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_identity_identity_8x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_8X16 as i32,
        1,
        IDTX,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_dct_8x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_8X16 as i32,
        1,
        DCT_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_adst_flipadst_8x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_8X16 as i32,
        1,
        ADST_FLIPADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_identity_adst_8x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_8X16 as i32,
        1,
        H_ADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_adst_identity_8x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_8X16 as i32,
        1,
        V_ADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_identity_flipadst_8x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_8X16 as i32,
        1,
        H_FLIPADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_flipadst_identity_8x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_8X16 as i32,
        1,
        V_FLIPADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_identity_dct_8x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_8X16 as i32,
        1,
        H_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_identity_8x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_8X16 as i32,
        1,
        V_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_flipadst_flipadst_8x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_8X16 as i32,
        1,
        FLIPADST_FLIPADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_flipadst_8x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_8X16 as i32,
        1,
        DCT_FLIPADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_flipadst_dct_8x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_8X16 as i32,
        1,
        FLIPADST_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_dct_8x32_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_8X32 as i32,
        2,
        DCT_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_identity_identity_8x32_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_8X32 as i32,
        2,
        IDTX,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_identity_adst_16x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_16X4 as i32,
        1,
        H_ADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_adst_identity_16x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_16X4 as i32,
        1,
        V_ADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_identity_flipadst_16x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_16X4 as i32,
        1,
        H_FLIPADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_flipadst_identity_16x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_16X4 as i32,
        1,
        V_FLIPADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_identity_dct_16x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_16X4 as i32,
        1,
        H_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_identity_16x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_16X4 as i32,
        1,
        V_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_flipadst_flipadst_16x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_16X4 as i32,
        1,
        FLIPADST_FLIPADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_flipadst_16x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_16X4 as i32,
        1,
        DCT_FLIPADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_adst_flipadst_16x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_16X4 as i32,
        1,
        ADST_FLIPADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_flipadst_dct_16x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_16X4 as i32,
        1,
        FLIPADST_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_adst_adst_16x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_16X4 as i32,
        1,
        ADST_ADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_flipadst_adst_16x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_16X4 as i32,
        1,
        FLIPADST_ADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_adst_dct_16x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_16X4 as i32,
        1,
        ADST_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_identity_identity_16x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_16X4 as i32,
        1,
        IDTX,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_dct_16x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_16X4 as i32,
        1,
        DCT_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_adst_16x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_16X4 as i32,
        1,
        DCT_ADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_adst_dct_16x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_16X8 as i32,
        1,
        ADST_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_identity_16x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_16X8 as i32,
        1,
        V_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_flipadst_flipadst_16x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_16X8 as i32,
        1,
        FLIPADST_FLIPADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_flipadst_16x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_16X8 as i32,
        1,
        DCT_FLIPADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_flipadst_dct_16x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_16X8 as i32,
        1,
        FLIPADST_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_adst_flipadst_16x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_16X8 as i32,
        1,
        ADST_FLIPADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_flipadst_adst_16x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_16X8 as i32,
        1,
        FLIPADST_ADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_adst_adst_16x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_16X8 as i32,
        1,
        ADST_ADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_adst_16x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_16X8 as i32,
        1,
        DCT_ADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_identity_identity_16x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_16X8 as i32,
        1,
        IDTX,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_dct_16x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_16X8 as i32,
        1,
        DCT_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_flipadst_identity_16x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_16X8 as i32,
        1,
        V_FLIPADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_adst_identity_16x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_16X8 as i32,
        1,
        V_ADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_identity_adst_16x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_16X8 as i32,
        1,
        H_ADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_identity_flipadst_16x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_16X8 as i32,
        1,
        H_FLIPADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_identity_dct_16x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_16X8 as i32,
        1,
        H_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_identity_dct_16x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_16X16 as i32,
        2,
        H_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_identity_16x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_16X16 as i32,
        2,
        V_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_flipadst_flipadst_16x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_16X16 as i32,
        2,
        FLIPADST_FLIPADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_flipadst_adst_16x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_16X16 as i32,
        2,
        FLIPADST_ADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_adst_adst_16x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_16X16 as i32,
        2,
        ADST_ADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_adst_dct_16x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_16X16 as i32,
        2,
        ADST_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_identity_identity_16x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_16X16 as i32,
        2,
        IDTX,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_dct_16x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_16X16 as i32,
        2,
        DCT_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_adst_flipadst_16x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_16X16 as i32,
        2,
        ADST_FLIPADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_flipadst_dct_16x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_16X16 as i32,
        2,
        FLIPADST_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_adst_16x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_16X16 as i32,
        2,
        DCT_ADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_flipadst_16x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_16X16 as i32,
        2,
        DCT_FLIPADST,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_identity_identity_16x32_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_16X32 as i32,
        1,
        IDTX,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_dct_16x32_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_16X32 as i32,
        1,
        DCT_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_dct_16x64_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_16X64 as i32,
        2,
        DCT_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_dct_32x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_32X8 as i32,
        2,
        DCT_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_identity_identity_32x8_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_32X8 as i32,
        2,
        IDTX,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_identity_identity_32x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_32X16 as i32,
        1,
        IDTX,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_dct_32x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_32X16 as i32,
        1,
        DCT_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_dct_32x32_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_32X32 as i32,
        2,
        DCT_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_identity_identity_32x32_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_32X32 as i32,
        2,
        IDTX,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_dct_32x64_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_32X64 as i32,
        1,
        DCT_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_dct_64x16_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_64X16 as i32,
        2,
        DCT_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_dct_64x32_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        RTX_64X32 as i32,
        1,
        DCT_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_dct_dct_64x64_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    inv_txfm_add_c(
        dst,
        stride,
        coeff,
        eob,
        TX_64X64 as i32,
        2,
        DCT_DCT,
        bitdepth_max,
    );
}
unsafe extern "C" fn inv_txfm_add_wht_wht_4x4_c(
    mut dst: *mut pixel,
    stride: isize,
    coeff: *mut coef,
    eob: i32,
    bitdepth_max: i32,
) {
    let mut tmp: [i32; 16] = [0; 16];
    let mut c: *mut i32 = tmp.as_mut_ptr();
    let mut y: i32 = 0;
    while y < 4 {
        let mut x: i32 = 0;
        while x < 4 {
            *c.offset(x as isize) = (*coeff.offset((y + x * 4) as isize) >> 2) as i32;
            x += 1;
        }
        dav1d_inv_wht4_1d_c(c, 1 as isize);
        y += 1;
        c = c.offset(4);
    }
    memset(
        coeff as *mut core::ffi::c_void,
        0,
        (::core::mem::size_of::<coef>() as usize)
            .wrapping_mul(4 as usize)
            .wrapping_mul(4 as usize),
    );
    let mut x_0: i32 = 0;
    while x_0 < 4 {
        dav1d_inv_wht4_1d_c(&raw mut *tmp.as_mut_ptr().offset(x_0 as isize), 4 as isize);
        x_0 += 1;
    }
    c = tmp.as_mut_ptr();
    let mut y_0: i32 = 0;
    while y_0 < 4 {
        let mut x_1: i32 = 0;
        while x_1 < 4 {
            let fresh1 = c;
            c = c.offset(1);
            *dst.offset(x_1 as isize) =
                iclip(*dst.offset(x_1 as isize) as i32 + *fresh1, 0, bitdepth_max) as pixel;
            x_1 += 1;
        }
        y_0 += 1;
        dst = dst.offset(PXSTRIDE(stride) as isize);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_itx_dsp_init_16bpc"
)]
#[cold]
pub unsafe extern "C" fn dav1d_itx_dsp_init_16bpc(c: *mut Dav1dInvTxfmDSPContext, mut bpc: i32) {
    (*c).itxfm_add[TX_4X4 as i32 as usize][WHT_WHT as i32 as usize] =
        Some(inv_txfm_add_wht_wht_4x4_c);
    (*c).itxfm_add[TX_4X4 as i32 as usize][DCT_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_dct_4x4_c);
    (*c).itxfm_add[TX_4X4 as i32 as usize][IDTX as i32 as usize] =
        Some(inv_txfm_add_identity_identity_4x4_c);
    (*c).itxfm_add[TX_4X4 as i32 as usize][DCT_ADST as i32 as usize] =
        Some(inv_txfm_add_adst_dct_4x4_c);
    (*c).itxfm_add[TX_4X4 as i32 as usize][ADST_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_adst_4x4_c);
    (*c).itxfm_add[TX_4X4 as i32 as usize][ADST_ADST as i32 as usize] =
        Some(inv_txfm_add_adst_adst_4x4_c);
    (*c).itxfm_add[TX_4X4 as i32 as usize][ADST_FLIPADST as i32 as usize] =
        Some(inv_txfm_add_flipadst_adst_4x4_c);
    (*c).itxfm_add[TX_4X4 as i32 as usize][FLIPADST_ADST as i32 as usize] =
        Some(inv_txfm_add_adst_flipadst_4x4_c);
    (*c).itxfm_add[TX_4X4 as i32 as usize][DCT_FLIPADST as i32 as usize] =
        Some(inv_txfm_add_flipadst_dct_4x4_c);
    (*c).itxfm_add[TX_4X4 as i32 as usize][FLIPADST_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_flipadst_4x4_c);
    (*c).itxfm_add[TX_4X4 as i32 as usize][FLIPADST_FLIPADST as i32 as usize] =
        Some(inv_txfm_add_flipadst_flipadst_4x4_c);
    (*c).itxfm_add[TX_4X4 as i32 as usize][H_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_identity_4x4_c);
    (*c).itxfm_add[TX_4X4 as i32 as usize][V_DCT as i32 as usize] =
        Some(inv_txfm_add_identity_dct_4x4_c);
    (*c).itxfm_add[TX_4X4 as i32 as usize][H_FLIPADST as i32 as usize] =
        Some(inv_txfm_add_flipadst_identity_4x4_c);
    (*c).itxfm_add[TX_4X4 as i32 as usize][V_FLIPADST as i32 as usize] =
        Some(inv_txfm_add_identity_flipadst_4x4_c);
    (*c).itxfm_add[TX_4X4 as i32 as usize][H_ADST as i32 as usize] =
        Some(inv_txfm_add_adst_identity_4x4_c);
    (*c).itxfm_add[TX_4X4 as i32 as usize][V_ADST as i32 as usize] =
        Some(inv_txfm_add_identity_adst_4x4_c);
    (*c).itxfm_add[RTX_4X8 as i32 as usize][DCT_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_dct_4x8_c);
    (*c).itxfm_add[RTX_4X8 as i32 as usize][IDTX as i32 as usize] =
        Some(inv_txfm_add_identity_identity_4x8_c);
    (*c).itxfm_add[RTX_4X8 as i32 as usize][DCT_ADST as i32 as usize] =
        Some(inv_txfm_add_adst_dct_4x8_c);
    (*c).itxfm_add[RTX_4X8 as i32 as usize][ADST_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_adst_4x8_c);
    (*c).itxfm_add[RTX_4X8 as i32 as usize][ADST_ADST as i32 as usize] =
        Some(inv_txfm_add_adst_adst_4x8_c);
    (*c).itxfm_add[RTX_4X8 as i32 as usize][ADST_FLIPADST as i32 as usize] =
        Some(inv_txfm_add_flipadst_adst_4x8_c);
    (*c).itxfm_add[RTX_4X8 as i32 as usize][FLIPADST_ADST as i32 as usize] =
        Some(inv_txfm_add_adst_flipadst_4x8_c);
    (*c).itxfm_add[RTX_4X8 as i32 as usize][DCT_FLIPADST as i32 as usize] =
        Some(inv_txfm_add_flipadst_dct_4x8_c);
    (*c).itxfm_add[RTX_4X8 as i32 as usize][FLIPADST_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_flipadst_4x8_c);
    (*c).itxfm_add[RTX_4X8 as i32 as usize][FLIPADST_FLIPADST as i32 as usize] =
        Some(inv_txfm_add_flipadst_flipadst_4x8_c);
    (*c).itxfm_add[RTX_4X8 as i32 as usize][H_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_identity_4x8_c);
    (*c).itxfm_add[RTX_4X8 as i32 as usize][V_DCT as i32 as usize] =
        Some(inv_txfm_add_identity_dct_4x8_c);
    (*c).itxfm_add[RTX_4X8 as i32 as usize][H_FLIPADST as i32 as usize] =
        Some(inv_txfm_add_flipadst_identity_4x8_c);
    (*c).itxfm_add[RTX_4X8 as i32 as usize][V_FLIPADST as i32 as usize] =
        Some(inv_txfm_add_identity_flipadst_4x8_c);
    (*c).itxfm_add[RTX_4X8 as i32 as usize][H_ADST as i32 as usize] =
        Some(inv_txfm_add_adst_identity_4x8_c);
    (*c).itxfm_add[RTX_4X8 as i32 as usize][V_ADST as i32 as usize] =
        Some(inv_txfm_add_identity_adst_4x8_c);
    (*c).itxfm_add[RTX_4X16 as i32 as usize][DCT_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_dct_4x16_c);
    (*c).itxfm_add[RTX_4X16 as i32 as usize][IDTX as i32 as usize] =
        Some(inv_txfm_add_identity_identity_4x16_c);
    (*c).itxfm_add[RTX_4X16 as i32 as usize][DCT_ADST as i32 as usize] =
        Some(inv_txfm_add_adst_dct_4x16_c);
    (*c).itxfm_add[RTX_4X16 as i32 as usize][ADST_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_adst_4x16_c);
    (*c).itxfm_add[RTX_4X16 as i32 as usize][ADST_ADST as i32 as usize] =
        Some(inv_txfm_add_adst_adst_4x16_c);
    (*c).itxfm_add[RTX_4X16 as i32 as usize][ADST_FLIPADST as i32 as usize] =
        Some(inv_txfm_add_flipadst_adst_4x16_c);
    (*c).itxfm_add[RTX_4X16 as i32 as usize][FLIPADST_ADST as i32 as usize] =
        Some(inv_txfm_add_adst_flipadst_4x16_c);
    (*c).itxfm_add[RTX_4X16 as i32 as usize][DCT_FLIPADST as i32 as usize] =
        Some(inv_txfm_add_flipadst_dct_4x16_c);
    (*c).itxfm_add[RTX_4X16 as i32 as usize][FLIPADST_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_flipadst_4x16_c);
    (*c).itxfm_add[RTX_4X16 as i32 as usize][FLIPADST_FLIPADST as i32 as usize] =
        Some(inv_txfm_add_flipadst_flipadst_4x16_c);
    (*c).itxfm_add[RTX_4X16 as i32 as usize][H_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_identity_4x16_c);
    (*c).itxfm_add[RTX_4X16 as i32 as usize][V_DCT as i32 as usize] =
        Some(inv_txfm_add_identity_dct_4x16_c);
    (*c).itxfm_add[RTX_4X16 as i32 as usize][H_FLIPADST as i32 as usize] =
        Some(inv_txfm_add_flipadst_identity_4x16_c);
    (*c).itxfm_add[RTX_4X16 as i32 as usize][V_FLIPADST as i32 as usize] =
        Some(inv_txfm_add_identity_flipadst_4x16_c);
    (*c).itxfm_add[RTX_4X16 as i32 as usize][H_ADST as i32 as usize] =
        Some(inv_txfm_add_adst_identity_4x16_c);
    (*c).itxfm_add[RTX_4X16 as i32 as usize][V_ADST as i32 as usize] =
        Some(inv_txfm_add_identity_adst_4x16_c);
    (*c).itxfm_add[RTX_8X4 as i32 as usize][DCT_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_dct_8x4_c);
    (*c).itxfm_add[RTX_8X4 as i32 as usize][IDTX as i32 as usize] =
        Some(inv_txfm_add_identity_identity_8x4_c);
    (*c).itxfm_add[RTX_8X4 as i32 as usize][DCT_ADST as i32 as usize] =
        Some(inv_txfm_add_adst_dct_8x4_c);
    (*c).itxfm_add[RTX_8X4 as i32 as usize][ADST_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_adst_8x4_c);
    (*c).itxfm_add[RTX_8X4 as i32 as usize][ADST_ADST as i32 as usize] =
        Some(inv_txfm_add_adst_adst_8x4_c);
    (*c).itxfm_add[RTX_8X4 as i32 as usize][ADST_FLIPADST as i32 as usize] =
        Some(inv_txfm_add_flipadst_adst_8x4_c);
    (*c).itxfm_add[RTX_8X4 as i32 as usize][FLIPADST_ADST as i32 as usize] =
        Some(inv_txfm_add_adst_flipadst_8x4_c);
    (*c).itxfm_add[RTX_8X4 as i32 as usize][DCT_FLIPADST as i32 as usize] =
        Some(inv_txfm_add_flipadst_dct_8x4_c);
    (*c).itxfm_add[RTX_8X4 as i32 as usize][FLIPADST_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_flipadst_8x4_c);
    (*c).itxfm_add[RTX_8X4 as i32 as usize][FLIPADST_FLIPADST as i32 as usize] =
        Some(inv_txfm_add_flipadst_flipadst_8x4_c);
    (*c).itxfm_add[RTX_8X4 as i32 as usize][H_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_identity_8x4_c);
    (*c).itxfm_add[RTX_8X4 as i32 as usize][V_DCT as i32 as usize] =
        Some(inv_txfm_add_identity_dct_8x4_c);
    (*c).itxfm_add[RTX_8X4 as i32 as usize][H_FLIPADST as i32 as usize] =
        Some(inv_txfm_add_flipadst_identity_8x4_c);
    (*c).itxfm_add[RTX_8X4 as i32 as usize][V_FLIPADST as i32 as usize] =
        Some(inv_txfm_add_identity_flipadst_8x4_c);
    (*c).itxfm_add[RTX_8X4 as i32 as usize][H_ADST as i32 as usize] =
        Some(inv_txfm_add_adst_identity_8x4_c);
    (*c).itxfm_add[RTX_8X4 as i32 as usize][V_ADST as i32 as usize] =
        Some(inv_txfm_add_identity_adst_8x4_c);
    (*c).itxfm_add[TX_8X8 as i32 as usize][DCT_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_dct_8x8_c);
    (*c).itxfm_add[TX_8X8 as i32 as usize][IDTX as i32 as usize] =
        Some(inv_txfm_add_identity_identity_8x8_c);
    (*c).itxfm_add[TX_8X8 as i32 as usize][DCT_ADST as i32 as usize] =
        Some(inv_txfm_add_adst_dct_8x8_c);
    (*c).itxfm_add[TX_8X8 as i32 as usize][ADST_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_adst_8x8_c);
    (*c).itxfm_add[TX_8X8 as i32 as usize][ADST_ADST as i32 as usize] =
        Some(inv_txfm_add_adst_adst_8x8_c);
    (*c).itxfm_add[TX_8X8 as i32 as usize][ADST_FLIPADST as i32 as usize] =
        Some(inv_txfm_add_flipadst_adst_8x8_c);
    (*c).itxfm_add[TX_8X8 as i32 as usize][FLIPADST_ADST as i32 as usize] =
        Some(inv_txfm_add_adst_flipadst_8x8_c);
    (*c).itxfm_add[TX_8X8 as i32 as usize][DCT_FLIPADST as i32 as usize] =
        Some(inv_txfm_add_flipadst_dct_8x8_c);
    (*c).itxfm_add[TX_8X8 as i32 as usize][FLIPADST_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_flipadst_8x8_c);
    (*c).itxfm_add[TX_8X8 as i32 as usize][FLIPADST_FLIPADST as i32 as usize] =
        Some(inv_txfm_add_flipadst_flipadst_8x8_c);
    (*c).itxfm_add[TX_8X8 as i32 as usize][H_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_identity_8x8_c);
    (*c).itxfm_add[TX_8X8 as i32 as usize][V_DCT as i32 as usize] =
        Some(inv_txfm_add_identity_dct_8x8_c);
    (*c).itxfm_add[TX_8X8 as i32 as usize][H_FLIPADST as i32 as usize] =
        Some(inv_txfm_add_flipadst_identity_8x8_c);
    (*c).itxfm_add[TX_8X8 as i32 as usize][V_FLIPADST as i32 as usize] =
        Some(inv_txfm_add_identity_flipadst_8x8_c);
    (*c).itxfm_add[TX_8X8 as i32 as usize][H_ADST as i32 as usize] =
        Some(inv_txfm_add_adst_identity_8x8_c);
    (*c).itxfm_add[TX_8X8 as i32 as usize][V_ADST as i32 as usize] =
        Some(inv_txfm_add_identity_adst_8x8_c);
    (*c).itxfm_add[RTX_8X16 as i32 as usize][DCT_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_dct_8x16_c);
    (*c).itxfm_add[RTX_8X16 as i32 as usize][IDTX as i32 as usize] =
        Some(inv_txfm_add_identity_identity_8x16_c);
    (*c).itxfm_add[RTX_8X16 as i32 as usize][DCT_ADST as i32 as usize] =
        Some(inv_txfm_add_adst_dct_8x16_c);
    (*c).itxfm_add[RTX_8X16 as i32 as usize][ADST_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_adst_8x16_c);
    (*c).itxfm_add[RTX_8X16 as i32 as usize][ADST_ADST as i32 as usize] =
        Some(inv_txfm_add_adst_adst_8x16_c);
    (*c).itxfm_add[RTX_8X16 as i32 as usize][ADST_FLIPADST as i32 as usize] =
        Some(inv_txfm_add_flipadst_adst_8x16_c);
    (*c).itxfm_add[RTX_8X16 as i32 as usize][FLIPADST_ADST as i32 as usize] =
        Some(inv_txfm_add_adst_flipadst_8x16_c);
    (*c).itxfm_add[RTX_8X16 as i32 as usize][DCT_FLIPADST as i32 as usize] =
        Some(inv_txfm_add_flipadst_dct_8x16_c);
    (*c).itxfm_add[RTX_8X16 as i32 as usize][FLIPADST_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_flipadst_8x16_c);
    (*c).itxfm_add[RTX_8X16 as i32 as usize][FLIPADST_FLIPADST as i32 as usize] =
        Some(inv_txfm_add_flipadst_flipadst_8x16_c);
    (*c).itxfm_add[RTX_8X16 as i32 as usize][H_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_identity_8x16_c);
    (*c).itxfm_add[RTX_8X16 as i32 as usize][V_DCT as i32 as usize] =
        Some(inv_txfm_add_identity_dct_8x16_c);
    (*c).itxfm_add[RTX_8X16 as i32 as usize][H_FLIPADST as i32 as usize] =
        Some(inv_txfm_add_flipadst_identity_8x16_c);
    (*c).itxfm_add[RTX_8X16 as i32 as usize][V_FLIPADST as i32 as usize] =
        Some(inv_txfm_add_identity_flipadst_8x16_c);
    (*c).itxfm_add[RTX_8X16 as i32 as usize][H_ADST as i32 as usize] =
        Some(inv_txfm_add_adst_identity_8x16_c);
    (*c).itxfm_add[RTX_8X16 as i32 as usize][V_ADST as i32 as usize] =
        Some(inv_txfm_add_identity_adst_8x16_c);
    (*c).itxfm_add[RTX_8X32 as i32 as usize][DCT_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_dct_8x32_c);
    (*c).itxfm_add[RTX_8X32 as i32 as usize][IDTX as i32 as usize] =
        Some(inv_txfm_add_identity_identity_8x32_c);
    (*c).itxfm_add[RTX_16X4 as i32 as usize][DCT_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_dct_16x4_c);
    (*c).itxfm_add[RTX_16X4 as i32 as usize][IDTX as i32 as usize] =
        Some(inv_txfm_add_identity_identity_16x4_c);
    (*c).itxfm_add[RTX_16X4 as i32 as usize][DCT_ADST as i32 as usize] =
        Some(inv_txfm_add_adst_dct_16x4_c);
    (*c).itxfm_add[RTX_16X4 as i32 as usize][ADST_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_adst_16x4_c);
    (*c).itxfm_add[RTX_16X4 as i32 as usize][ADST_ADST as i32 as usize] =
        Some(inv_txfm_add_adst_adst_16x4_c);
    (*c).itxfm_add[RTX_16X4 as i32 as usize][ADST_FLIPADST as i32 as usize] =
        Some(inv_txfm_add_flipadst_adst_16x4_c);
    (*c).itxfm_add[RTX_16X4 as i32 as usize][FLIPADST_ADST as i32 as usize] =
        Some(inv_txfm_add_adst_flipadst_16x4_c);
    (*c).itxfm_add[RTX_16X4 as i32 as usize][DCT_FLIPADST as i32 as usize] =
        Some(inv_txfm_add_flipadst_dct_16x4_c);
    (*c).itxfm_add[RTX_16X4 as i32 as usize][FLIPADST_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_flipadst_16x4_c);
    (*c).itxfm_add[RTX_16X4 as i32 as usize][FLIPADST_FLIPADST as i32 as usize] =
        Some(inv_txfm_add_flipadst_flipadst_16x4_c);
    (*c).itxfm_add[RTX_16X4 as i32 as usize][H_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_identity_16x4_c);
    (*c).itxfm_add[RTX_16X4 as i32 as usize][V_DCT as i32 as usize] =
        Some(inv_txfm_add_identity_dct_16x4_c);
    (*c).itxfm_add[RTX_16X4 as i32 as usize][H_FLIPADST as i32 as usize] =
        Some(inv_txfm_add_flipadst_identity_16x4_c);
    (*c).itxfm_add[RTX_16X4 as i32 as usize][V_FLIPADST as i32 as usize] =
        Some(inv_txfm_add_identity_flipadst_16x4_c);
    (*c).itxfm_add[RTX_16X4 as i32 as usize][H_ADST as i32 as usize] =
        Some(inv_txfm_add_adst_identity_16x4_c);
    (*c).itxfm_add[RTX_16X4 as i32 as usize][V_ADST as i32 as usize] =
        Some(inv_txfm_add_identity_adst_16x4_c);
    (*c).itxfm_add[RTX_16X8 as i32 as usize][DCT_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_dct_16x8_c);
    (*c).itxfm_add[RTX_16X8 as i32 as usize][IDTX as i32 as usize] =
        Some(inv_txfm_add_identity_identity_16x8_c);
    (*c).itxfm_add[RTX_16X8 as i32 as usize][DCT_ADST as i32 as usize] =
        Some(inv_txfm_add_adst_dct_16x8_c);
    (*c).itxfm_add[RTX_16X8 as i32 as usize][ADST_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_adst_16x8_c);
    (*c).itxfm_add[RTX_16X8 as i32 as usize][ADST_ADST as i32 as usize] =
        Some(inv_txfm_add_adst_adst_16x8_c);
    (*c).itxfm_add[RTX_16X8 as i32 as usize][ADST_FLIPADST as i32 as usize] =
        Some(inv_txfm_add_flipadst_adst_16x8_c);
    (*c).itxfm_add[RTX_16X8 as i32 as usize][FLIPADST_ADST as i32 as usize] =
        Some(inv_txfm_add_adst_flipadst_16x8_c);
    (*c).itxfm_add[RTX_16X8 as i32 as usize][DCT_FLIPADST as i32 as usize] =
        Some(inv_txfm_add_flipadst_dct_16x8_c);
    (*c).itxfm_add[RTX_16X8 as i32 as usize][FLIPADST_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_flipadst_16x8_c);
    (*c).itxfm_add[RTX_16X8 as i32 as usize][FLIPADST_FLIPADST as i32 as usize] =
        Some(inv_txfm_add_flipadst_flipadst_16x8_c);
    (*c).itxfm_add[RTX_16X8 as i32 as usize][H_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_identity_16x8_c);
    (*c).itxfm_add[RTX_16X8 as i32 as usize][V_DCT as i32 as usize] =
        Some(inv_txfm_add_identity_dct_16x8_c);
    (*c).itxfm_add[RTX_16X8 as i32 as usize][H_FLIPADST as i32 as usize] =
        Some(inv_txfm_add_flipadst_identity_16x8_c);
    (*c).itxfm_add[RTX_16X8 as i32 as usize][V_FLIPADST as i32 as usize] =
        Some(inv_txfm_add_identity_flipadst_16x8_c);
    (*c).itxfm_add[RTX_16X8 as i32 as usize][H_ADST as i32 as usize] =
        Some(inv_txfm_add_adst_identity_16x8_c);
    (*c).itxfm_add[RTX_16X8 as i32 as usize][V_ADST as i32 as usize] =
        Some(inv_txfm_add_identity_adst_16x8_c);
    (*c).itxfm_add[TX_16X16 as i32 as usize][DCT_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_dct_16x16_c);
    (*c).itxfm_add[TX_16X16 as i32 as usize][IDTX as i32 as usize] =
        Some(inv_txfm_add_identity_identity_16x16_c);
    (*c).itxfm_add[TX_16X16 as i32 as usize][DCT_ADST as i32 as usize] =
        Some(inv_txfm_add_adst_dct_16x16_c);
    (*c).itxfm_add[TX_16X16 as i32 as usize][ADST_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_adst_16x16_c);
    (*c).itxfm_add[TX_16X16 as i32 as usize][ADST_ADST as i32 as usize] =
        Some(inv_txfm_add_adst_adst_16x16_c);
    (*c).itxfm_add[TX_16X16 as i32 as usize][ADST_FLIPADST as i32 as usize] =
        Some(inv_txfm_add_flipadst_adst_16x16_c);
    (*c).itxfm_add[TX_16X16 as i32 as usize][FLIPADST_ADST as i32 as usize] =
        Some(inv_txfm_add_adst_flipadst_16x16_c);
    (*c).itxfm_add[TX_16X16 as i32 as usize][DCT_FLIPADST as i32 as usize] =
        Some(inv_txfm_add_flipadst_dct_16x16_c);
    (*c).itxfm_add[TX_16X16 as i32 as usize][FLIPADST_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_flipadst_16x16_c);
    (*c).itxfm_add[TX_16X16 as i32 as usize][FLIPADST_FLIPADST as i32 as usize] =
        Some(inv_txfm_add_flipadst_flipadst_16x16_c);
    (*c).itxfm_add[TX_16X16 as i32 as usize][H_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_identity_16x16_c);
    (*c).itxfm_add[TX_16X16 as i32 as usize][V_DCT as i32 as usize] =
        Some(inv_txfm_add_identity_dct_16x16_c);
    (*c).itxfm_add[RTX_16X32 as i32 as usize][DCT_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_dct_16x32_c);
    (*c).itxfm_add[RTX_16X32 as i32 as usize][IDTX as i32 as usize] =
        Some(inv_txfm_add_identity_identity_16x32_c);
    (*c).itxfm_add[RTX_16X64 as i32 as usize][DCT_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_dct_16x64_c);
    (*c).itxfm_add[RTX_32X8 as i32 as usize][DCT_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_dct_32x8_c);
    (*c).itxfm_add[RTX_32X8 as i32 as usize][IDTX as i32 as usize] =
        Some(inv_txfm_add_identity_identity_32x8_c);
    (*c).itxfm_add[RTX_32X16 as i32 as usize][DCT_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_dct_32x16_c);
    (*c).itxfm_add[RTX_32X16 as i32 as usize][IDTX as i32 as usize] =
        Some(inv_txfm_add_identity_identity_32x16_c);
    (*c).itxfm_add[TX_32X32 as i32 as usize][DCT_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_dct_32x32_c);
    (*c).itxfm_add[TX_32X32 as i32 as usize][IDTX as i32 as usize] =
        Some(inv_txfm_add_identity_identity_32x32_c);
    (*c).itxfm_add[RTX_32X64 as i32 as usize][DCT_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_dct_32x64_c);
    (*c).itxfm_add[RTX_64X16 as i32 as usize][DCT_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_dct_64x16_c);
    (*c).itxfm_add[RTX_64X32 as i32 as usize][DCT_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_dct_64x32_c);
    (*c).itxfm_add[TX_64X64 as i32 as usize][DCT_DCT as i32 as usize] =
        Some(inv_txfm_add_dct_dct_64x64_c);
    let mut all_simd: i32 = 0;
    #[cfg(target_arch = "aarch64")]
    crate::simd::arm::itx::itx_dsp_init_arm_16bpc(c.cast(), bpc, &raw mut all_simd); // dav1d-dispatch
    #[cfg(target_arch = "x86_64")]
    crate::simd::x86::itx::itx_dsp_init_x86_16bpc(c.cast(), bpc, &raw mut all_simd); // dav1d-dispatch
    if all_simd == 0 {
        dav1d_init_last_nonzero_col_from_eob_tables();
    }
}
