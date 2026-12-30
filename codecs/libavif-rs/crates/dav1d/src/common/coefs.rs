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

// Ported from decode_coefs and its helpers in upstream/dav1d/src/recon_tmpl.c.
// Pointer validity and bounds follow the original.

//! The transform coefficients of one block, shared by both pixel sizes: the
//! original instantiates `decode_coefs` per bit depth, but only the width of a
//! stored coefficient differs.
//!
//! The original calls an arithmetic decoder function per symbol. Here
//! [`SymbolReader`] inlines them and keeps the state of the decoder in locals
//! from the end-of-block position to the last sign.

use crate::common::scan::dav1d_scans;
use crate::common::symbol_reader::SymbolReader;
use crate::common::tables::{
    dav1d_block_dimensions, dav1d_filter_mode_to_y_mode, dav1d_lo_ctx_offsets, dav1d_skip_ctx,
    dav1d_tx_type_class, dav1d_tx_types_per_set, dav1d_txfm_dimensions, dav1d_txtp_from_uvmode,
};
use crate::types::*;

/// A coefficient as the inverse transforms take it: `i16` for 8-bit pixels,
/// `i32` for 16-bit pixels.
pub(crate) trait Coef: Copy {
    /// The bit depth of the pixels.
    unsafe fn bit_depth(f: *const Dav1dFrameContext) -> i32;
    fn new(value: i32) -> Self;
    fn get(self) -> i32;
}
impl Coef for i16 {
    #[inline(always)]
    unsafe fn bit_depth(_: *const Dav1dFrameContext) -> i32 {
        8
    }
    #[inline(always)]
    fn new(value: i32) -> Self {
        value as i16
    }
    #[inline(always)]
    fn get(self) -> i32 {
        self as i32
    }
}
impl Coef for i32 {
    #[inline(always)]
    unsafe fn bit_depth(f: *const Dav1dFrameContext) -> i32 {
        (*f).cur.p.bpc
    }
    #[inline(always)]
    fn new(value: i32) -> Self {
        value
    }
    #[inline(always)]
    fn get(self) -> i32 {
        self
    }
}

#[inline]
fn umin(a: u32, b: u32) -> u32 {
    a.min(b)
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
        let current_block_4: u64;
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
        let current_block_10: u64;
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
        let current_block_71: u64;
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
        let current_block_128: u64;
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
    let mask: u64 = 0xc0c0c0c0c0c0c0c0 as u64;
    let mul: u64 = 0x101010101010101 as u64;
    let mut s: i32 = 0;
    let current_block_62: u64;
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

/// The context of a base token from the already decoded `levels` to the right
/// and below, and the sum that selects the context of the high token.
#[inline(always)]
unsafe fn get_lo_ctx<const CLASS: TxClass>(
    levels: *const u8,
    ctx_offsets: *const [u8; 5],
    x: u32,
    y: u32,
    stride: usize,
) -> (u32, u32) {
    let level = |dx: usize, dy: usize| *levels.add(dx * stride + dy) as u32;
    let mut mag = level(0, 1) + level(1, 0);
    let hi_mag;
    let offset;
    if CLASS == TX_CLASS_2D {
        mag += level(1, 1);
        hi_mag = mag;
        mag += level(0, 2) + level(2, 0);
        offset = (*ctx_offsets.add(umin(y, 4) as usize))[umin(x, 4) as usize] as u32;
    } else {
        mag += level(0, 2);
        hi_mag = mag;
        mag += level(0, 3) + level(0, 4);
        offset = 26 + if y > 1 { 10 } else { y * 5 };
    }
    (offset + umin((mag + 64) >> 7, 4), hi_mag)
}

/// The context of a high token next to the first position, from the sum of
/// `get_lo_ctx`.
#[inline(always)]
fn hi_ctx(mag: u32) -> u32 {
    umin(((mag & 63) + 1) >> 1, 6)
}

/// Reads the tokens of a block with `eob` > 0. Leaves in `cf` a list of the
/// nonzero coefficients (`token << 11 | position of the next one`) and returns
/// the position of its first element (0: none) and the token of the DC
/// coefficient.
#[allow(clippy::too_many_arguments)]
#[inline(always)]
unsafe fn read_tokens<C: Coef, const CLASS: TxClass>(
    msac: &mut SymbolReader,
    cf: *mut C,
    levels: *mut u8,
    tx: RectTxfmSize,
    (slw, slh): (i32, i32),
    eob: i32,
    eob_cdf: *mut [u16; 4],
    lo_cdf: *mut [u16; 4],
    hi_cdf: *mut [u16; 4],
) -> (u32, u32) {
    let nonsquare_tx = (tx >= RTX_4X8) as u32;
    let lo_ctx_offsets =
        dav1d_lo_ctx_offsets[(nonsquare_tx + (tx & nonsquare_tx)) as usize].as_ptr();
    let scan: *const u16 = dav1d_scans[tx as usize].as_ptr();
    // The number of coefficients in the scan direction: the height, but the
    // width for TX_CLASS_V.
    let sl = if CLASS == TX_CLASS_V { slw } else { slh };
    let stride = if CLASS == TX_CLASS_2D { 4 << slh } else { 16 };
    let lines = if CLASS == TX_CLASS_2D {
        4 << slw
    } else {
        4 << sl
    };
    let shift = (sl + 2) as u32;
    let mask = ((4 << sl) - 1) as u32;
    core::ptr::write_bytes(levels, 0, stride * (lines + 2));

    // Position in `cf`, column and row, and index in `levels`.
    let position = |i: i32| {
        if CLASS == TX_CLASS_2D {
            let rc = *scan.add(i as usize) as u32;
            (rc, rc >> shift, rc & mask, rc as usize)
        } else {
            let (x, y) = (i as u32 & mask, i as u32 >> shift);
            let rc = if CLASS == TX_CLASS_H {
                i as u32
            } else {
                x << (slh + 2) | y
            };
            (rc, x, y, x as usize * stride + y as usize)
        }
    };
    let hi_base = |x: u32, y: u32| {
        let first = if CLASS == TX_CLASS_2D {
            (x | y) > 1
        } else {
            y > 0
        };
        if first {
            14
        } else {
            7
        }
    };

    let tx2dszctx = slw + slh;
    let ctx = 1 + (eob > 2 << tx2dszctx) as usize + (eob > 4 << tx2dszctx) as usize;
    let mut tok = msac.symbol3(eob_cdf.add(ctx)) + 1;
    let mut level_tok = tok * 0x41;
    let (mut rc, x, y, at) = position(eob);
    if tok == 3 {
        tok = msac.hi_tok(hi_cdf.add(hi_base(x, y)));
        level_tok = tok + (3 << 6);
    }
    *cf.add(rc as usize) = C::new((tok << 11) as i32);
    *levels.add(at) = level_tok as u8;

    for i in (1..eob).rev() {
        let (rc_i, x, y, at) = position(i);
        debug_assert!(x < 32 && y < 32);
        let level = levels.add(at);
        let (ctx, mag) = get_lo_ctx::<CLASS>(level, lo_ctx_offsets, x, y, stride);
        let mut tok = msac.symbol4(lo_cdf.add(ctx as usize));
        if tok == 3 {
            tok = msac.hi_tok(hi_cdf.add(hi_base(x, y) + hi_ctx(mag) as usize));
            *level = (tok + (3 << 6)) as u8;
            *cf.add(rc_i as usize) = C::new((tok << 11 | rc) as i32);
            rc = rc_i;
        } else {
            // 0x17ff41: `level` in the low byte, and `tok << 11 | 0x3ff` for a
            // nonzero token after the shift by 9.
            let bits = tok * 0x17ff41;
            *level = bits as u8;
            let coef = (bits >> 9) & rc.wrapping_sub(0x800);
            if coef != 0 {
                rc = rc_i;
            }
            *cf.add(rc_i as usize) = C::new(coef as i32);
        }
    }

    let (ctx, mag) = if CLASS == TX_CLASS_2D {
        let level = |at: usize| *levels.add(at) as u32;
        (0, level(1) + level(stride) + level(stride + 1))
    } else {
        get_lo_ctx::<CLASS>(levels, lo_ctx_offsets, 0, 0, stride)
    };
    let mut dc_tok = msac.symbol4(lo_cdf.add(ctx as usize));
    if dc_tok == 3 {
        dc_tok = msac.hi_tok(hi_cdf.add(hi_ctx(mag) as usize));
    }
    (rc, dc_tok)
}

/// Reads signs and Golomb remainders of the list `read_tokens` left in `cf`
/// from `rc` on, and replaces its elements by the dequantized coefficients.
/// Returns the sum of the levels.
#[inline(always)]
unsafe fn read_signs<C: Coef, const QM: bool>(
    msac: &mut SymbolReader,
    cf: *mut C,
    mut rc: u32,
    dq: u32,
    qm: *const u8,
    dq_shift: u32,
    cf_max: u32,
) -> u32 {
    let mut cul_level = 0u32;
    while rc != 0 {
        let sign = msac.bool_equi();
        let coef = cf.add(rc as usize);
        let rc_tok = (*coef).get() as u32;
        let dq = if QM {
            (dq * *qm.add(rc as usize) as u32 + 16) >> 5
        } else {
            dq
        };
        let mut tok = rc_tok >> 11;
        let value;
        if rc_tok >= 15 << 11 {
            tok = msac.golomb().wrapping_add(15) & 0xfffff;
            value = umin((dq.wrapping_mul(tok) & 0xffffff) >> dq_shift, cf_max + sign);
        } else {
            let product = dq * tok;
            debug_assert!(product <= 0xffffff);
            // Without a matrix the product of a token below 15 fits.
            value = if QM {
                umin(product >> dq_shift, cf_max + sign)
            } else {
                product >> dq_shift
            };
            debug_assert!(value <= cf_max + sign);
        }
        cul_level = cul_level.wrapping_add(tok);
        *coef = C::new(if sign != 0 {
            -(value as i32)
        } else {
            value as i32
        });
        rc = rc_tok & 0x3ff;
    }
    cul_level
}

/// `decode_coefs`: reads the coefficients of one transform block of `plane`
/// into `cf` and returns the position of the last one (-1: none).
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn decode_coefs<C: Coef>(
    t: *mut Dav1dTaskContext,
    a: *mut u8,
    l: *mut u8,
    tx: RectTxfmSize,
    bs: BlockSize,
    b: *const Av1Block,
    intra: i32,
    plane: i32,
    cf: *mut C,
    txtp: *mut TxfmType,
    res_ctx: *mut u8,
) -> i32 {
    let ts: *mut Dav1dTileState = (*t).ts;
    let msac: *mut MsacContext = &raw mut (*ts).msac;
    let chroma = (plane != 0) as usize;
    let f: *const Dav1dFrameContext = (*t).f;
    let seg_id = (*b).seg_id as usize;
    let lossless = (*(*f).frame_hdr).segmentation.lossless[seg_id] as i32;
    let t_dim: *const TxfmInfo = &raw const dav1d_txfm_dimensions[tx as usize];
    let tx_ctx = (*t_dim).ctx as usize;

    let sctx = get_skip_ctx(t_dim, bs, a, l, chroma as i32, (*f).cur.p.layout) as usize;
    let all_skip = crate::simd::msac::dav1d_msac_decode_bool_adapt(
        msac,
        (&raw mut (*ts).cdf.coef.skip[tx_ctx][sctx]).cast(),
    );
    if all_skip != 0 {
        *res_ctx = 0x40;
        *txtp = (lossless * WHT_WHT as i32) as TxfmType;
        return -1;
    }
    if lossless != 0 {
        debug_assert!((*t_dim).max as i32 == TX_4X4 as i32);
        *txtp = WHT_WHT;
    } else if (*t_dim).max as i32 + intra >= TX_64X64 as i32 {
        *txtp = DCT_DCT;
    } else if chroma != 0 {
        *txtp = if intra != 0 {
            dav1d_txtp_from_uvmode[(*b).c2rust_unnamed.c2rust_unnamed.uv_mode as usize] as TxfmType
        } else {
            get_uv_inter_txtp(t_dim, *txtp)
        };
    } else if (*(*f).frame_hdr).segmentation.qidx[seg_id] == 0 {
        *txtp = DCT_DCT;
    } else {
        let min = (*t_dim).min as usize;
        let reduced = (*(*f).frame_hdr).reduced_txtp_set != 0;
        let cdf = &raw mut (*ts).cdf.m;
        if intra != 0 {
            let y_mode = (*b).c2rust_unnamed.c2rust_unnamed.y_mode;
            let y_mode_nofilt = if y_mode as i32 == FILTER_PRED as i32 {
                dav1d_filter_mode_to_y_mode[(*b).c2rust_unnamed.c2rust_unnamed.y_angle as usize]
            } else {
                y_mode
            } as usize;
            let idx = if reduced || min == TX_16X16 as usize {
                crate::simd::msac::dav1d_msac_decode_symbol_adapt8(
                    msac,
                    (&raw mut (*cdf).txtp_intra2[min][y_mode_nofilt]).cast(),
                    4,
                )
            } else {
                5 + crate::simd::msac::dav1d_msac_decode_symbol_adapt8(
                    msac,
                    (&raw mut (*cdf).txtp_intra1[min][y_mode_nofilt]).cast(),
                    6,
                )
            };
            *txtp = dav1d_tx_types_per_set[idx as usize] as TxfmType;
        } else if reduced || (*t_dim).max as i32 == TX_32X32 as i32 {
            let idx = crate::simd::msac::dav1d_msac_decode_bool_adapt(
                msac,
                (&raw mut (*cdf).txtp_inter3[min]).cast(),
            );
            *txtp = (idx.wrapping_sub(1) & IDTX as u32) as TxfmType;
        } else {
            let idx = if min == TX_16X16 as usize {
                12 + crate::simd::msac::dav1d_msac_decode_symbol_adapt16(
                    msac,
                    (&raw mut (*cdf).txtp_inter2).cast(),
                    11,
                )
            } else {
                24 + crate::simd::msac::dav1d_msac_decode_symbol_adapt16(
                    msac,
                    (&raw mut (*cdf).txtp_inter1[min]).cast(),
                    15,
                )
            };
            *txtp = dav1d_tx_types_per_set[idx as usize] as TxfmType;
        }
    }

    // The end-of-block position.
    let slw = ((*t_dim).lw as i32).min(TX_32X32 as i32);
    let slh = ((*t_dim).lh as i32).min(TX_32X32 as i32);
    let tx2dszctx = slw + slh;
    let tx_class = dav1d_tx_type_class[*txtp as usize] as TxClass;
    let is_1d = (tx_class != TX_CLASS_2D) as usize;
    let coef_cdf = &raw mut (*ts).cdf.coef;
    let n_symbols = 4 + tx2dszctx as usize;
    let eob_bin_cdf: *mut u16 = match tx2dszctx {
        0 => (&raw mut (*coef_cdf).eob_bin_16[chroma][is_1d]).cast(),
        1 => (&raw mut (*coef_cdf).eob_bin_32[chroma][is_1d]).cast(),
        2 => (&raw mut (*coef_cdf).eob_bin_64[chroma][is_1d]).cast(),
        3 => (&raw mut (*coef_cdf).eob_bin_128[chroma][is_1d]).cast(),
        4 => (&raw mut (*coef_cdf).eob_bin_256[chroma][is_1d]).cast(),
        5 => (&raw mut (*coef_cdf).eob_bin_512[chroma]).cast(),
        _ => (&raw mut (*coef_cdf).eob_bin_1024[chroma]).cast(),
    };
    let mut eob = if tx2dszctx < 4 {
        crate::simd::msac::dav1d_msac_decode_symbol_adapt8(msac, eob_bin_cdf, n_symbols)
    } else {
        crate::simd::msac::dav1d_msac_decode_symbol_adapt16(msac, eob_bin_cdf, n_symbols)
    } as i32;

    // From here on every symbol goes through the state held in locals; it is
    // stored back at the end.
    let mut msac = SymbolReader::new(msac);
    if eob > 1 {
        let eob_bin = (eob - 2) as u32;
        let eob_hi_bit = msac
            .bool_adapt((&raw mut (*coef_cdf).eob_hi_bit[tx_ctx][chroma][eob_bin as usize]).cast());
        eob = (((eob_hi_bit | 2) << eob_bin) | msac.bools(eob_bin)) as i32;
    }
    debug_assert!(eob >= 0);

    let eob_cdf: *mut [u16; 4] = (&raw mut (*coef_cdf).eob_base_tok[tx_ctx][chroma]).cast();
    let hi_cdf: *mut [u16; 4] = (&raw mut (*coef_cdf).br_tok[tx_ctx.min(3)][chroma]).cast();
    let (rc, mut dc_tok);
    if eob != 0 {
        let lo_cdf: *mut [u16; 4] = (&raw mut (*coef_cdf).base_tok[tx_ctx][chroma]).cast();
        let levels: *mut u8 = (&raw mut (*t).scratch.c2rust_unnamed_0.c2rust_unnamed.levels).cast();
        let sl = (slw, slh);
        (rc, dc_tok) = match tx_class {
            TX_CLASS_2D => read_tokens::<C, TX_CLASS_2D>(
                &mut msac, cf, levels, tx, sl, eob, eob_cdf, lo_cdf, hi_cdf,
            ),
            TX_CLASS_H => read_tokens::<C, TX_CLASS_H>(
                &mut msac, cf, levels, tx, sl, eob, eob_cdf, lo_cdf, hi_cdf,
            ),
            _ => read_tokens::<C, TX_CLASS_V>(
                &mut msac, cf, levels, tx, sl, eob, eob_cdf, lo_cdf, hi_cdf,
            ),
        };
    } else {
        dc_tok = 1 + msac.symbol3(eob_cdf);
        if dc_tok == 3 {
            dc_tok = msac.hi_tok(hi_cdf);
        }
        rc = 0;
    }

    let dq_tbl: *const u16 = (&raw const (*(*ts).dq.add(seg_id))[plane as usize]).cast();
    let qm_tbl: *const u8 = if *txtp < IDTX {
        (*f).qm[tx as usize][plane as usize]
    } else {
        core::ptr::null()
    };
    let dq_shift = (tx_ctx as u32).saturating_sub(2);
    let cf_max = !(!127u32 << C::bit_depth(f));
    let mut cul_level = 0u32;
    let mut dc_sign_level = 1u32 << 6;
    if dc_tok != 0 {
        let dc_sign_ctx = get_dc_sign_ctx(tx as i32, a, l) as usize;
        let dc_sign = msac.bool_adapt((&raw mut (*coef_cdf).dc_sign[chroma][dc_sign_ctx]).cast());
        dc_sign_level = dc_sign.wrapping_sub(1) & (2 << 6);
        let mut dc_dq = *dq_tbl as u32;
        if !qm_tbl.is_null() {
            dc_dq = (dc_dq * *qm_tbl as u32 + 16) >> 5;
        }
        if dc_tok == 15 {
            dc_tok = msac.golomb().wrapping_add(15) & 0xfffff;
            dc_dq = dc_dq.wrapping_mul(dc_tok) & 0xffffff;
        } else {
            dc_dq *= dc_tok;
            debug_assert!(dc_dq <= 0xffffff);
        }
        cul_level = dc_tok;
        dc_dq = umin(dc_dq >> dq_shift, cf_max + dc_sign);
        *cf = C::new(if dc_sign != 0 {
            -(dc_dq as i32)
        } else {
            dc_dq as i32
        });
    }
    let ac_dq = *dq_tbl.add(1) as u32;
    cul_level = cul_level.wrapping_add(if qm_tbl.is_null() {
        read_signs::<C, false>(&mut msac, cf, rc, ac_dq, qm_tbl, dq_shift, cf_max)
    } else {
        read_signs::<C, true>(&mut msac, cf, rc, ac_dq, qm_tbl, dq_shift, cf_max)
    });
    msac.finish();
    *res_ctx = (umin(cul_level, 63) | dc_sign_level) as u8;
    eob
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The context formulas against the branches of the original, for every sum
    /// that the five neighbors can have (a level is at most `15 + (3 << 6)`).
    #[test]
    fn contexts_match_the_original() {
        const MAX: u32 = 15 + (3 << 6);
        let offsets = &dav1d_lo_ctx_offsets[1];
        for sum in 0..=5 * MAX {
            // Spread the sum over the five neighbors of a position.
            let mut levels = [0u8; 16 * 4];
            let mut rest = sum;
            for at in [1, 16, 17, 2, 32] {
                let level = rest.min(MAX);
                levels[at] = level as u8;
                rest -= level;
            }
            for (x, y) in [(0, 0), (1, 0), (0, 3), (3, 5), (31, 31)] {
                // SAFETY: the array covers all neighbors of its first entry.
                let (ctx, mag) = unsafe {
                    get_lo_ctx::<TX_CLASS_2D>(levels.as_ptr(), offsets.as_ptr(), x, y, 16)
                };
                let offset = offsets[y.min(4) as usize][x.min(4) as usize] as u32;
                assert_eq!(ctx, offset + if sum > 512 { 4 } else { (sum + 64) >> 7 });
                assert_eq!(mag, sum.min(3 * MAX));
                let low = mag & 63;
                assert_eq!(hi_ctx(mag), if low > 12 { 6 } else { (low + 1) >> 1 });
            }
        }
    }
}
