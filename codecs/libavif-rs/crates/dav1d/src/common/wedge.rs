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

// Mechanically translated from upstream/dav1d/src/wedge.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::types::*;
use libc::{memcpy, memset};

#[derive(Copy, Clone)]
#[repr(C)]
pub struct wedge_code_type {
    pub direction: u8,
    pub x_offset: u8,
    pub y_offset: u8,
}
pub const WEDGE_OBLIQUE117: WedgeDirectionType = 4;
pub const WEDGE_OBLIQUE63: WedgeDirectionType = 3;
pub const WEDGE_OBLIQUE153: WedgeDirectionType = 5;
pub const WEDGE_OBLIQUE27: WedgeDirectionType = 2;
pub const WEDGE_VERTICAL: WedgeDirectionType = 1;
pub const WEDGE_HORIZONTAL: WedgeDirectionType = 0;
pub const WEDGE_MASTER_LINE_ODD: WedgeMasterLineType = 0;
pub const WEDGE_MASTER_LINE_EVEN: WedgeMasterLineType = 1;
pub const WEDGE_MASTER_LINE_VERT: WedgeMasterLineType = 2;
pub type WedgeMasterLineType = u32;
pub type WedgeDirectionType = u32;
#[inline]
unsafe extern "C" fn imax(a: i32, b: i32) -> i32 {
    return if a > b { a } else { b };
}
#[inline]
unsafe extern "C" fn imin(a: i32, b: i32) -> i32 {
    return if a < b { a } else { b };
}
static wedge_codebook_16_hgtw: [wedge_code_type; 16] = [
    {
        let mut init = wedge_code_type {
            direction: WEDGE_OBLIQUE27 as i32 as u8,
            x_offset: 4,
            y_offset: 4,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_OBLIQUE63 as i32 as u8,
            x_offset: 4,
            y_offset: 4,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_OBLIQUE117 as i32 as u8,
            x_offset: 4,
            y_offset: 4,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_OBLIQUE153 as i32 as u8,
            x_offset: 4,
            y_offset: 4,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_HORIZONTAL as i32 as u8,
            x_offset: 4,
            y_offset: 2,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_HORIZONTAL as i32 as u8,
            x_offset: 4,
            y_offset: 4,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_HORIZONTAL as i32 as u8,
            x_offset: 4,
            y_offset: 6,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_VERTICAL as i32 as u8,
            x_offset: 4,
            y_offset: 4,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_OBLIQUE27 as i32 as u8,
            x_offset: 4,
            y_offset: 2,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_OBLIQUE27 as i32 as u8,
            x_offset: 4,
            y_offset: 6,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_OBLIQUE153 as i32 as u8,
            x_offset: 4,
            y_offset: 2,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_OBLIQUE153 as i32 as u8,
            x_offset: 4,
            y_offset: 6,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_OBLIQUE63 as i32 as u8,
            x_offset: 2,
            y_offset: 4,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_OBLIQUE63 as i32 as u8,
            x_offset: 6,
            y_offset: 4,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_OBLIQUE117 as i32 as u8,
            x_offset: 2,
            y_offset: 4,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_OBLIQUE117 as i32 as u8,
            x_offset: 6,
            y_offset: 4,
        };
        init
    },
];
static wedge_codebook_16_hltw: [wedge_code_type; 16] = [
    {
        let mut init = wedge_code_type {
            direction: WEDGE_OBLIQUE27 as i32 as u8,
            x_offset: 4,
            y_offset: 4,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_OBLIQUE63 as i32 as u8,
            x_offset: 4,
            y_offset: 4,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_OBLIQUE117 as i32 as u8,
            x_offset: 4,
            y_offset: 4,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_OBLIQUE153 as i32 as u8,
            x_offset: 4,
            y_offset: 4,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_VERTICAL as i32 as u8,
            x_offset: 2,
            y_offset: 4,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_VERTICAL as i32 as u8,
            x_offset: 4,
            y_offset: 4,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_VERTICAL as i32 as u8,
            x_offset: 6,
            y_offset: 4,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_HORIZONTAL as i32 as u8,
            x_offset: 4,
            y_offset: 4,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_OBLIQUE27 as i32 as u8,
            x_offset: 4,
            y_offset: 2,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_OBLIQUE27 as i32 as u8,
            x_offset: 4,
            y_offset: 6,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_OBLIQUE153 as i32 as u8,
            x_offset: 4,
            y_offset: 2,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_OBLIQUE153 as i32 as u8,
            x_offset: 4,
            y_offset: 6,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_OBLIQUE63 as i32 as u8,
            x_offset: 2,
            y_offset: 4,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_OBLIQUE63 as i32 as u8,
            x_offset: 6,
            y_offset: 4,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_OBLIQUE117 as i32 as u8,
            x_offset: 2,
            y_offset: 4,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_OBLIQUE117 as i32 as u8,
            x_offset: 6,
            y_offset: 4,
        };
        init
    },
];
static wedge_codebook_16_heqw: [wedge_code_type; 16] = [
    {
        let mut init = wedge_code_type {
            direction: WEDGE_OBLIQUE27 as i32 as u8,
            x_offset: 4,
            y_offset: 4,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_OBLIQUE63 as i32 as u8,
            x_offset: 4,
            y_offset: 4,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_OBLIQUE117 as i32 as u8,
            x_offset: 4,
            y_offset: 4,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_OBLIQUE153 as i32 as u8,
            x_offset: 4,
            y_offset: 4,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_HORIZONTAL as i32 as u8,
            x_offset: 4,
            y_offset: 2,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_HORIZONTAL as i32 as u8,
            x_offset: 4,
            y_offset: 6,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_VERTICAL as i32 as u8,
            x_offset: 2,
            y_offset: 4,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_VERTICAL as i32 as u8,
            x_offset: 6,
            y_offset: 4,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_OBLIQUE27 as i32 as u8,
            x_offset: 4,
            y_offset: 2,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_OBLIQUE27 as i32 as u8,
            x_offset: 4,
            y_offset: 6,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_OBLIQUE153 as i32 as u8,
            x_offset: 4,
            y_offset: 2,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_OBLIQUE153 as i32 as u8,
            x_offset: 4,
            y_offset: 6,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_OBLIQUE63 as i32 as u8,
            x_offset: 2,
            y_offset: 4,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_OBLIQUE63 as i32 as u8,
            x_offset: 6,
            y_offset: 4,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_OBLIQUE117 as i32 as u8,
            x_offset: 2,
            y_offset: 4,
        };
        init
    },
    {
        let mut init = wedge_code_type {
            direction: WEDGE_OBLIQUE117 as i32 as u8,
            x_offset: 6,
            y_offset: 4,
        };
        init
    },
];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_masks")]
pub static mut dav1d_masks: Dav1dMasks = Dav1dMasks {
    __dav1d_align_wedge_444_32x32: [],
    __dav1d_align_wedge_444_32x16: [],
    __dav1d_align_wedge_444_32x8: [],
    __dav1d_align_wedge_444_16x32: [],
    __dav1d_align_wedge_444_16x16: [],
    __dav1d_align_wedge_444_16x8: [],
    __dav1d_align_wedge_444_8x32: [],
    __dav1d_align_wedge_444_8x16: [],
    __dav1d_align_wedge_444_8x8: [],
    __dav1d_align_wedge_422_16x32: [],
    __dav1d_align_wedge_422_16x16: [],
    __dav1d_align_wedge_422_16x8: [],
    __dav1d_align_wedge_422_8x32: [],
    __dav1d_align_wedge_422_8x16: [],
    __dav1d_align_wedge_422_8x8: [],
    __dav1d_align_wedge_422_4x32: [],
    __dav1d_align_wedge_422_4x16: [],
    __dav1d_align_wedge_422_4x8: [],
    __dav1d_align_wedge_420_16x16: [],
    __dav1d_align_wedge_420_16x8: [],
    __dav1d_align_wedge_420_16x4: [],
    __dav1d_align_wedge_420_8x16: [],
    __dav1d_align_wedge_420_8x8: [],
    __dav1d_align_wedge_420_8x4: [],
    __dav1d_align_wedge_420_4x16: [],
    __dav1d_align_wedge_420_4x8: [],
    __dav1d_align_wedge_420_4x4: [],
    __dav1d_align_ii_dc: [],
    __dav1d_align_ii_nondc_32x32: [],
    __dav1d_align_ii_nondc_16x32: [],
    __dav1d_align_ii_nondc_16x16: [],
    __dav1d_align_ii_nondc_8x32: [],
    __dav1d_align_ii_nondc_8x16: [],
    __dav1d_align_ii_nondc_8x8: [],
    __dav1d_align_ii_nondc_4x16: [],
    __dav1d_align_ii_nondc_4x8: [],
    __dav1d_align_ii_nondc_4x4: [],
    offsets: [[Dav1dMasksOffsets {
        wedge: [[0; 16]; 2],
        ii: [0; 4],
    }; 11]; 3],
    wedge_444_32x32: [0; 16384],
    wedge_444_32x16: [0; 8192],
    wedge_444_32x8: [0; 4096],
    wedge_444_16x32: [0; 8192],
    wedge_444_16x16: [0; 4096],
    wedge_444_16x8: [0; 2048],
    wedge_444_8x32: [0; 4096],
    wedge_444_8x16: [0; 2048],
    wedge_444_8x8: [0; 1024],
    wedge_422_16x32: [0; 16384],
    wedge_422_16x16: [0; 8192],
    wedge_422_16x8: [0; 4096],
    wedge_422_8x32: [0; 8192],
    wedge_422_8x16: [0; 4096],
    wedge_422_8x8: [0; 2048],
    wedge_422_4x32: [0; 4096],
    wedge_422_4x16: [0; 2048],
    wedge_422_4x8: [0; 1024],
    wedge_420_16x16: [0; 8192],
    wedge_420_16x8: [0; 4096],
    wedge_420_16x4: [0; 2048],
    wedge_420_8x16: [0; 4096],
    wedge_420_8x8: [0; 2048],
    wedge_420_8x4: [0; 1024],
    wedge_420_4x16: [0; 2048],
    wedge_420_4x8: [0; 1024],
    wedge_420_4x4: [0; 512],
    ii_dc: [0; 1024],
    ii_nondc_32x32: [0; 3072],
    ii_nondc_16x32: [0; 1536],
    ii_nondc_16x16: [0; 768],
    ii_nondc_8x32: [0; 768],
    ii_nondc_8x16: [0; 384],
    ii_nondc_8x8: [0; 192],
    ii_nondc_4x16: [0; 192],
    ii_nondc_4x8: [0; 96],
    ii_nondc_4x4: [0; 48],
};
unsafe extern "C" fn insert_border(dst: *mut u8, src: *const u8, ctr: i32) {
    if ctr > 4 {
        memset(dst as *mut core::ffi::c_void, 0, (ctr - 4) as usize);
    }
    memcpy(
        dst.offset(imax(ctr, 4) as isize).offset(-(4 as isize)) as *mut core::ffi::c_void,
        src.offset(imax(4 - ctr, 0) as isize) as *const core::ffi::c_void,
        imin(64 - ctr, 8) as usize,
    );
    if ctr < 64 - 4 {
        memset(
            dst.offset(ctr as isize).offset(4) as *mut core::ffi::c_void,
            64,
            (64 - 4 - ctr) as usize,
        );
    }
}
unsafe extern "C" fn transpose(dst: *mut u8, src: *const u8) {
    let mut y: i32 = 0;
    let mut y_off: i32 = 0;
    while y < 64 {
        let mut x: i32 = 0;
        let mut x_off: i32 = 0;
        while x < 64 {
            *dst.offset((x_off + y) as isize) = *src.offset((y_off + x) as isize);
            x += 1;
            x_off += 64;
        }
        y += 1;
        y_off += 64;
    }
}
unsafe extern "C" fn hflip(dst: *mut u8, src: *const u8) {
    let mut y: i32 = 0;
    let mut y_off: i32 = 0;
    while y < 64 {
        let mut x: i32 = 0;
        while x < 64 {
            *dst.offset((y_off + 64 - 1 - x) as isize) = *src.offset((y_off + x) as isize);
            x += 1;
        }
        y += 1;
        y_off += 64;
    }
}
unsafe extern "C" fn copy2d(
    mut dst: *mut u8,
    mut src: *const u8,
    mut sign: i32,
    w: i32,
    h: i32,
    x_off: i32,
    y_off: i32,
) {
    src = src.offset((y_off * 64 + x_off) as isize);
    if sign != 0 {
        let mut y: i32 = 0;
        while y < h {
            let mut x: i32 = 0;
            while x < w {
                *dst.offset(x as isize) = (64 - *src.offset(x as isize) as i32) as u8;
                x += 1;
            }
            src = src.offset(64);
            dst = dst.offset(w as isize);
            y += 1;
        }
    } else {
        let mut y_0: i32 = 0;
        while y_0 < h {
            memcpy(
                dst as *mut core::ffi::c_void,
                src as *const core::ffi::c_void,
                w as usize,
            );
            src = src.offset(64);
            dst = dst.offset(w as isize);
            y_0 += 1;
        }
    };
}
#[cold]
unsafe extern "C" fn init_chroma(
    mut chroma: *mut u8,
    mut luma: *const u8,
    sign: i32,
    w: i32,
    h: i32,
    ss_ver: i32,
) -> u16 {
    let offset: u16 = ((chroma as usize)
        .wrapping_sub(&raw mut dav1d_masks as *mut Dav1dMasks as usize)
        >> 3) as u16;
    let mut y: i32 = 0;
    while y < h {
        let mut x: i32 = 0;
        while x < w {
            let mut sum: i32 =
                *luma.offset(x as isize) as i32 + *luma.offset((x + 1) as isize) as i32 + 1;
            if ss_ver != 0 {
                sum += *luma.offset((w + x) as isize) as i32
                    + *luma.offset((w + x + 1) as isize) as i32
                    + 1;
            }
            *chroma.offset((x >> 1) as isize) = (sum - sign >> 1 + ss_ver) as u8;
            x += 2;
        }
        luma = luma.offset((w << ss_ver) as isize);
        chroma = chroma.offset((w >> 1) as isize);
        y += 1 + ss_ver;
    }
    return offset;
}
#[cold]
unsafe extern "C" fn fill2d_16x2(
    w: i32,
    h: i32,
    bs: BlockSize,
    master: *const [u8; 4096],
    cb: *const wedge_code_type,
    mut masks_444: *mut u8,
    mut masks_422: *mut u8,
    mut masks_420: *mut u8,
    mut signs: u32,
) {
    let n_stride_444: i32 = w * h;
    let n_stride_422: i32 = n_stride_444 >> 1;
    let n_stride_420: i32 = n_stride_444 >> 2;
    let sign_stride_422: i32 = 16 * n_stride_422;
    let sign_stride_420: i32 = 16 * n_stride_420;
    let mut n: i32 = 0;
    while n < 16 {
        let sign: i32 = (signs & 1 as u32) as i32;
        copy2d(
            masks_444,
            (*master.offset((*cb.offset(n as isize)).direction as isize)).as_ptr(),
            sign,
            w,
            h,
            32 - (w * (*cb.offset(n as isize)).x_offset as i32 >> 3),
            32 - (h * (*cb.offset(n as isize)).y_offset as i32 >> 3),
        );
        dav1d_masks.offsets[0][bs as usize].wedge[1][n as usize] = ((masks_444 as usize)
            .wrapping_sub(&raw mut dav1d_masks as *mut Dav1dMasks as usize)
            >> 3) as u16;
        dav1d_masks.offsets[0][bs as usize].wedge[0][n as usize] =
            dav1d_masks.offsets[0][bs as usize].wedge[1][n as usize];
        dav1d_masks.offsets[1][bs as usize].wedge[0][n as usize] = init_chroma(
            &raw mut *masks_422.offset((sign * sign_stride_422) as isize),
            masks_444,
            0,
            w,
            h,
            0,
        );
        dav1d_masks.offsets[1][bs as usize].wedge[1][n as usize] = init_chroma(
            &raw mut *masks_422.offset(((sign == 0) as i32 * sign_stride_422) as isize),
            masks_444,
            1,
            w,
            h,
            0,
        );
        dav1d_masks.offsets[2][bs as usize].wedge[0][n as usize] = init_chroma(
            &raw mut *masks_420.offset((sign * sign_stride_420) as isize),
            masks_444,
            0,
            w,
            h,
            1,
        );
        dav1d_masks.offsets[2][bs as usize].wedge[1][n as usize] = init_chroma(
            &raw mut *masks_420.offset(((sign == 0) as i32 * sign_stride_420) as isize),
            masks_444,
            1,
            w,
            h,
            1,
        );
        signs >>= 1;
        masks_444 = masks_444.offset(n_stride_444 as isize);
        masks_422 = masks_422.offset(n_stride_422 as isize);
        masks_420 = masks_420.offset(n_stride_420 as isize);
        n += 1;
    }
}
#[cold]
unsafe extern "C" fn build_nondc_ii_masks(mask_v: *mut u8, w: i32, h: i32, step: i32) {
    static ii_weights_1d: [u8; 32] = [
        60, 52, 45, 39, 34, 30, 26, 22, 19, 17, 15, 13, 11, 10, 8, 7, 6, 6, 5, 4, 4, 3, 3, 2, 2, 2,
        2, 1, 1, 1, 1, 1,
    ];
    let mask_h: *mut u8 = &raw mut *mask_v.offset((w * h) as isize) as *mut u8;
    let mask_sm: *mut u8 = &raw mut *mask_h.offset((w * h) as isize) as *mut u8;
    let mut y: i32 = 0;
    let mut off: i32 = 0;
    while y < h {
        memset(
            &raw mut *mask_v.offset(off as isize) as *mut u8 as *mut core::ffi::c_void,
            ii_weights_1d[(y * step) as usize] as i32,
            w as usize,
        );
        let mut x: i32 = 0;
        while x < w {
            *mask_sm.offset((off + x) as isize) = ii_weights_1d[(imin(x, y) * step) as usize];
            *mask_h.offset((off + x) as isize) = ii_weights_1d[(x * step) as usize];
            x += 1;
        }
        y += 1;
        off += w;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_init_ii_wedge_masks"
)]
#[cold]
pub unsafe extern "C" fn dav1d_init_ii_wedge_masks() {
    static wedge_master_border: [[u8; 8]; 3] = [
        [1, 2, 6, 18, 37, 53, 60, 63],
        [1, 4, 11, 27, 46, 58, 62, 63],
        [0, 2, 7, 21, 43, 57, 62, 64],
    ];
    let mut master: [[u8; 4096]; 6] = [[0; 4096]; 6];
    let mut y: i32 = 0;
    let mut off: i32 = 0;
    while y < 64 {
        insert_border(
            &raw mut *(*master.as_mut_ptr().offset(WEDGE_VERTICAL as i32 as isize))
                .as_mut_ptr()
                .offset(off as isize),
            (wedge_master_border[WEDGE_MASTER_LINE_VERT as i32 as usize]).as_ptr(),
            32,
        );
        y += 1;
        off += 64;
    }
    let mut y_0: i32 = 0;
    let mut off_0: i32 = 0;
    let mut ctr: i32 = 48;
    while y_0 < 64 {
        insert_border(
            &raw mut *(*master.as_mut_ptr().offset(WEDGE_OBLIQUE63 as i32 as isize))
                .as_mut_ptr()
                .offset(off_0 as isize),
            (wedge_master_border[WEDGE_MASTER_LINE_EVEN as i32 as usize]).as_ptr(),
            ctr,
        );
        insert_border(
            &raw mut *(*master.as_mut_ptr().offset(WEDGE_OBLIQUE63 as i32 as isize))
                .as_mut_ptr()
                .offset((off_0 + 64) as isize),
            (wedge_master_border[WEDGE_MASTER_LINE_ODD as i32 as usize]).as_ptr(),
            ctr - 1,
        );
        y_0 += 2;
        off_0 += 128;
        ctr -= 1;
    }
    transpose(
        (master[WEDGE_OBLIQUE27 as i32 as usize]).as_mut_ptr(),
        (master[WEDGE_OBLIQUE63 as i32 as usize]).as_mut_ptr(),
    );
    transpose(
        (master[WEDGE_HORIZONTAL as i32 as usize]).as_mut_ptr(),
        (master[WEDGE_VERTICAL as i32 as usize]).as_mut_ptr(),
    );
    hflip(
        (master[WEDGE_OBLIQUE117 as i32 as usize]).as_mut_ptr(),
        (master[WEDGE_OBLIQUE63 as i32 as usize]).as_mut_ptr(),
    );
    hflip(
        (master[WEDGE_OBLIQUE153 as i32 as usize]).as_mut_ptr(),
        (master[WEDGE_OBLIQUE27 as i32 as usize]).as_mut_ptr(),
    );
    fill2d_16x2(
        32,
        32,
        (BS_32x32 as i32 - BS_32x32 as i32) as BlockSize,
        master.as_mut_ptr() as *const [u8; 4096],
        core::ptr::addr_of!(wedge_codebook_16_heqw).cast::<wedge_code_type>(),
        core::ptr::addr_of_mut!(dav1d_masks.wedge_444_32x32).cast::<u8>(),
        core::ptr::addr_of_mut!(dav1d_masks.wedge_422_16x32).cast::<u8>(),
        core::ptr::addr_of_mut!(dav1d_masks.wedge_420_16x16).cast::<u8>(),
        0x7bfb as u32,
    );
    fill2d_16x2(
        32,
        16,
        (BS_32x16 as i32 - BS_32x32 as i32) as BlockSize,
        master.as_mut_ptr() as *const [u8; 4096],
        core::ptr::addr_of!(wedge_codebook_16_hltw).cast::<wedge_code_type>(),
        core::ptr::addr_of_mut!(dav1d_masks.wedge_444_32x16).cast::<u8>(),
        core::ptr::addr_of_mut!(dav1d_masks.wedge_422_16x16).cast::<u8>(),
        core::ptr::addr_of_mut!(dav1d_masks.wedge_420_16x8).cast::<u8>(),
        0x7beb as u32,
    );
    fill2d_16x2(
        32,
        8,
        (BS_32x8 as i32 - BS_32x32 as i32) as BlockSize,
        master.as_mut_ptr() as *const [u8; 4096],
        core::ptr::addr_of!(wedge_codebook_16_hltw).cast::<wedge_code_type>(),
        core::ptr::addr_of_mut!(dav1d_masks.wedge_444_32x8).cast::<u8>(),
        core::ptr::addr_of_mut!(dav1d_masks.wedge_422_16x8).cast::<u8>(),
        core::ptr::addr_of_mut!(dav1d_masks.wedge_420_16x4).cast::<u8>(),
        0x6beb as u32,
    );
    fill2d_16x2(
        16,
        32,
        (BS_16x32 as i32 - BS_32x32 as i32) as BlockSize,
        master.as_mut_ptr() as *const [u8; 4096],
        core::ptr::addr_of!(wedge_codebook_16_hgtw).cast::<wedge_code_type>(),
        core::ptr::addr_of_mut!(dav1d_masks.wedge_444_16x32).cast::<u8>(),
        core::ptr::addr_of_mut!(dav1d_masks.wedge_422_8x32).cast::<u8>(),
        core::ptr::addr_of_mut!(dav1d_masks.wedge_420_8x16).cast::<u8>(),
        0x7beb as u32,
    );
    fill2d_16x2(
        16,
        16,
        (BS_16x16 as i32 - BS_32x32 as i32) as BlockSize,
        master.as_mut_ptr() as *const [u8; 4096],
        core::ptr::addr_of!(wedge_codebook_16_heqw).cast::<wedge_code_type>(),
        core::ptr::addr_of_mut!(dav1d_masks.wedge_444_16x16).cast::<u8>(),
        core::ptr::addr_of_mut!(dav1d_masks.wedge_422_8x16).cast::<u8>(),
        core::ptr::addr_of_mut!(dav1d_masks.wedge_420_8x8).cast::<u8>(),
        0x7bfb as u32,
    );
    fill2d_16x2(
        16,
        8,
        (BS_16x8 as i32 - BS_32x32 as i32) as BlockSize,
        master.as_mut_ptr() as *const [u8; 4096],
        core::ptr::addr_of!(wedge_codebook_16_hltw).cast::<wedge_code_type>(),
        core::ptr::addr_of_mut!(dav1d_masks.wedge_444_16x8).cast::<u8>(),
        core::ptr::addr_of_mut!(dav1d_masks.wedge_422_8x8).cast::<u8>(),
        core::ptr::addr_of_mut!(dav1d_masks.wedge_420_8x4).cast::<u8>(),
        0x7beb as u32,
    );
    fill2d_16x2(
        8,
        32,
        (BS_8x32 as i32 - BS_32x32 as i32) as BlockSize,
        master.as_mut_ptr() as *const [u8; 4096],
        core::ptr::addr_of!(wedge_codebook_16_hgtw).cast::<wedge_code_type>(),
        core::ptr::addr_of_mut!(dav1d_masks.wedge_444_8x32).cast::<u8>(),
        core::ptr::addr_of_mut!(dav1d_masks.wedge_422_4x32).cast::<u8>(),
        core::ptr::addr_of_mut!(dav1d_masks.wedge_420_4x16).cast::<u8>(),
        0x7aeb as u32,
    );
    fill2d_16x2(
        8,
        16,
        (BS_8x16 as i32 - BS_32x32 as i32) as BlockSize,
        master.as_mut_ptr() as *const [u8; 4096],
        core::ptr::addr_of!(wedge_codebook_16_hgtw).cast::<wedge_code_type>(),
        core::ptr::addr_of_mut!(dav1d_masks.wedge_444_8x16).cast::<u8>(),
        core::ptr::addr_of_mut!(dav1d_masks.wedge_422_4x16).cast::<u8>(),
        core::ptr::addr_of_mut!(dav1d_masks.wedge_420_4x8).cast::<u8>(),
        0x7beb as u32,
    );
    fill2d_16x2(
        8,
        8,
        (BS_8x8 as i32 - BS_32x32 as i32) as BlockSize,
        master.as_mut_ptr() as *const [u8; 4096],
        core::ptr::addr_of!(wedge_codebook_16_heqw).cast::<wedge_code_type>(),
        core::ptr::addr_of_mut!(dav1d_masks.wedge_444_8x8).cast::<u8>(),
        core::ptr::addr_of_mut!(dav1d_masks.wedge_422_4x8).cast::<u8>(),
        core::ptr::addr_of_mut!(dav1d_masks.wedge_420_4x4).cast::<u8>(),
        0x7bfb as u32,
    );
    memset(
        core::ptr::addr_of_mut!(dav1d_masks.ii_dc).cast::<u8>() as *mut core::ffi::c_void,
        32,
        (32 * 32) as usize,
    );
    let mut c: i32 = 0;
    while c < 3 {
        dav1d_masks.offsets[c as usize][(BS_8x8 as i32 - BS_32x32 as i32) as usize].ii
            [II_DC_PRED as i32 as usize] = ((core::ptr::addr_of_mut!(dav1d_masks.ii_dc).cast::<u8>()
            as usize)
            .wrapping_sub(&raw mut dav1d_masks as *mut Dav1dMasks as usize)
            >> 3) as u16;
        dav1d_masks.offsets[c as usize][(BS_8x16 as i32 - BS_32x32 as i32) as usize].ii
            [II_DC_PRED as i32 as usize] = dav1d_masks.offsets[c as usize]
            [(BS_8x8 as i32 - BS_32x32 as i32) as usize]
            .ii[II_DC_PRED as i32 as usize];
        dav1d_masks.offsets[c as usize][(BS_16x8 as i32 - BS_32x32 as i32) as usize].ii
            [II_DC_PRED as i32 as usize] = dav1d_masks.offsets[c as usize]
            [(BS_8x16 as i32 - BS_32x32 as i32) as usize]
            .ii[II_DC_PRED as i32 as usize];
        dav1d_masks.offsets[c as usize][(BS_16x16 as i32 - BS_32x32 as i32) as usize].ii
            [II_DC_PRED as i32 as usize] = dav1d_masks.offsets[c as usize]
            [(BS_16x8 as i32 - BS_32x32 as i32) as usize]
            .ii[II_DC_PRED as i32 as usize];
        dav1d_masks.offsets[c as usize][(BS_16x32 as i32 - BS_32x32 as i32) as usize].ii
            [II_DC_PRED as i32 as usize] = dav1d_masks.offsets[c as usize]
            [(BS_16x16 as i32 - BS_32x32 as i32) as usize]
            .ii[II_DC_PRED as i32 as usize];
        dav1d_masks.offsets[c as usize][(BS_32x16 as i32 - BS_32x32 as i32) as usize].ii
            [II_DC_PRED as i32 as usize] = dav1d_masks.offsets[c as usize]
            [(BS_16x32 as i32 - BS_32x32 as i32) as usize]
            .ii[II_DC_PRED as i32 as usize];
        dav1d_masks.offsets[c as usize][(BS_32x32 as i32 - BS_32x32 as i32) as usize].ii
            [II_DC_PRED as i32 as usize] = dav1d_masks.offsets[c as usize]
            [(BS_32x16 as i32 - BS_32x32 as i32) as usize]
            .ii[II_DC_PRED as i32 as usize];
        c += 1;
    }
    build_nondc_ii_masks(
        core::ptr::addr_of_mut!(dav1d_masks.ii_nondc_32x32).cast::<u8>(),
        32,
        32,
        1,
    );
    build_nondc_ii_masks(
        core::ptr::addr_of_mut!(dav1d_masks.ii_nondc_16x32).cast::<u8>(),
        16,
        32,
        1,
    );
    build_nondc_ii_masks(
        core::ptr::addr_of_mut!(dav1d_masks.ii_nondc_16x16).cast::<u8>(),
        16,
        16,
        2,
    );
    build_nondc_ii_masks(
        core::ptr::addr_of_mut!(dav1d_masks.ii_nondc_8x32).cast::<u8>(),
        8,
        32,
        1,
    );
    build_nondc_ii_masks(
        core::ptr::addr_of_mut!(dav1d_masks.ii_nondc_8x16).cast::<u8>(),
        8,
        16,
        2,
    );
    build_nondc_ii_masks(
        core::ptr::addr_of_mut!(dav1d_masks.ii_nondc_8x8).cast::<u8>(),
        8,
        8,
        4,
    );
    build_nondc_ii_masks(
        core::ptr::addr_of_mut!(dav1d_masks.ii_nondc_4x16).cast::<u8>(),
        4,
        16,
        2,
    );
    build_nondc_ii_masks(
        core::ptr::addr_of_mut!(dav1d_masks.ii_nondc_4x8).cast::<u8>(),
        4,
        8,
        4,
    );
    build_nondc_ii_masks(
        core::ptr::addr_of_mut!(dav1d_masks.ii_nondc_4x4).cast::<u8>(),
        4,
        4,
        8,
    );
    let mut p: i32 = 0;
    while p < 3 {
        dav1d_masks.offsets[0][(BS_32x32 as i32 - BS_32x32 as i32) as usize].ii[(p + 1) as usize] =
            ((&raw mut *(dav1d_masks.ii_nondc_32x32)
                .as_mut_ptr()
                .offset((p * 32 * 32) as isize) as *mut u8 as usize)
                .wrapping_sub(&raw mut dav1d_masks as *mut Dav1dMasks as usize)
                >> 3) as u16;
        dav1d_masks.offsets[1][(BS_32x32 as i32 - BS_32x32 as i32) as usize].ii[(p + 1) as usize] =
            ((&raw mut *(dav1d_masks.ii_nondc_16x32)
                .as_mut_ptr()
                .offset((p * 16 * 32) as isize) as *mut u8 as usize)
                .wrapping_sub(&raw mut dav1d_masks as *mut Dav1dMasks as usize)
                >> 3) as u16;
        dav1d_masks.offsets[2][(BS_32x32 as i32 - BS_32x32 as i32) as usize].ii[(p + 1) as usize] =
            ((&raw mut *(dav1d_masks.ii_nondc_16x16)
                .as_mut_ptr()
                .offset((p * 16 * 16) as isize) as *mut u8 as usize)
                .wrapping_sub(&raw mut dav1d_masks as *mut Dav1dMasks as usize)
                >> 3) as u16;
        dav1d_masks.offsets[0][(BS_32x16 as i32 - BS_32x32 as i32) as usize].ii[(p + 1) as usize] =
            ((&raw mut *(dav1d_masks.ii_nondc_32x32)
                .as_mut_ptr()
                .offset((p * 32 * 32) as isize) as *mut u8 as usize)
                .wrapping_sub(&raw mut dav1d_masks as *mut Dav1dMasks as usize)
                >> 3) as u16;
        dav1d_masks.offsets[1][(BS_32x16 as i32 - BS_32x32 as i32) as usize].ii[(p + 1) as usize] =
            ((&raw mut *(dav1d_masks.ii_nondc_16x16)
                .as_mut_ptr()
                .offset((p * 16 * 16) as isize) as *mut u8 as usize)
                .wrapping_sub(&raw mut dav1d_masks as *mut Dav1dMasks as usize)
                >> 3) as u16;
        dav1d_masks.offsets[2][(BS_32x16 as i32 - BS_32x32 as i32) as usize].ii[(p + 1) as usize] =
            ((&raw mut *(dav1d_masks.ii_nondc_16x16)
                .as_mut_ptr()
                .offset((p * 16 * 16) as isize) as *mut u8 as usize)
                .wrapping_sub(&raw mut dav1d_masks as *mut Dav1dMasks as usize)
                >> 3) as u16;
        dav1d_masks.offsets[0][(BS_16x32 as i32 - BS_32x32 as i32) as usize].ii[(p + 1) as usize] =
            ((&raw mut *(dav1d_masks.ii_nondc_16x32)
                .as_mut_ptr()
                .offset((p * 16 * 32) as isize) as *mut u8 as usize)
                .wrapping_sub(&raw mut dav1d_masks as *mut Dav1dMasks as usize)
                >> 3) as u16;
        dav1d_masks.offsets[1][(BS_16x32 as i32 - BS_32x32 as i32) as usize].ii[(p + 1) as usize] =
            ((&raw mut *(dav1d_masks.ii_nondc_8x32)
                .as_mut_ptr()
                .offset((p * 8 * 32) as isize) as *mut u8 as usize)
                .wrapping_sub(&raw mut dav1d_masks as *mut Dav1dMasks as usize)
                >> 3) as u16;
        dav1d_masks.offsets[2][(BS_16x32 as i32 - BS_32x32 as i32) as usize].ii[(p + 1) as usize] =
            ((&raw mut *(dav1d_masks.ii_nondc_8x16)
                .as_mut_ptr()
                .offset((p * 8 * 16) as isize) as *mut u8 as usize)
                .wrapping_sub(&raw mut dav1d_masks as *mut Dav1dMasks as usize)
                >> 3) as u16;
        dav1d_masks.offsets[0][(BS_16x16 as i32 - BS_32x32 as i32) as usize].ii[(p + 1) as usize] =
            ((&raw mut *(dav1d_masks.ii_nondc_16x16)
                .as_mut_ptr()
                .offset((p * 16 * 16) as isize) as *mut u8 as usize)
                .wrapping_sub(&raw mut dav1d_masks as *mut Dav1dMasks as usize)
                >> 3) as u16;
        dav1d_masks.offsets[1][(BS_16x16 as i32 - BS_32x32 as i32) as usize].ii[(p + 1) as usize] =
            ((&raw mut *(dav1d_masks.ii_nondc_8x16)
                .as_mut_ptr()
                .offset((p * 8 * 16) as isize) as *mut u8 as usize)
                .wrapping_sub(&raw mut dav1d_masks as *mut Dav1dMasks as usize)
                >> 3) as u16;
        dav1d_masks.offsets[2][(BS_16x16 as i32 - BS_32x32 as i32) as usize].ii[(p + 1) as usize] =
            ((&raw mut *(dav1d_masks.ii_nondc_8x8)
                .as_mut_ptr()
                .offset((p * 8 * 8) as isize) as *mut u8 as usize)
                .wrapping_sub(&raw mut dav1d_masks as *mut Dav1dMasks as usize)
                >> 3) as u16;
        dav1d_masks.offsets[0][(BS_16x8 as i32 - BS_32x32 as i32) as usize].ii[(p + 1) as usize] =
            ((&raw mut *(dav1d_masks.ii_nondc_16x16)
                .as_mut_ptr()
                .offset((p * 16 * 16) as isize) as *mut u8 as usize)
                .wrapping_sub(&raw mut dav1d_masks as *mut Dav1dMasks as usize)
                >> 3) as u16;
        dav1d_masks.offsets[1][(BS_16x8 as i32 - BS_32x32 as i32) as usize].ii[(p + 1) as usize] =
            ((&raw mut *(dav1d_masks.ii_nondc_8x8)
                .as_mut_ptr()
                .offset((p * 8 * 8) as isize) as *mut u8 as usize)
                .wrapping_sub(&raw mut dav1d_masks as *mut Dav1dMasks as usize)
                >> 3) as u16;
        dav1d_masks.offsets[2][(BS_16x8 as i32 - BS_32x32 as i32) as usize].ii[(p + 1) as usize] =
            ((&raw mut *(dav1d_masks.ii_nondc_8x8)
                .as_mut_ptr()
                .offset((p * 8 * 8) as isize) as *mut u8 as usize)
                .wrapping_sub(&raw mut dav1d_masks as *mut Dav1dMasks as usize)
                >> 3) as u16;
        dav1d_masks.offsets[0][(BS_8x16 as i32 - BS_32x32 as i32) as usize].ii[(p + 1) as usize] =
            ((&raw mut *(dav1d_masks.ii_nondc_8x16)
                .as_mut_ptr()
                .offset((p * 8 * 16) as isize) as *mut u8 as usize)
                .wrapping_sub(&raw mut dav1d_masks as *mut Dav1dMasks as usize)
                >> 3) as u16;
        dav1d_masks.offsets[1][(BS_8x16 as i32 - BS_32x32 as i32) as usize].ii[(p + 1) as usize] =
            ((&raw mut *(dav1d_masks.ii_nondc_4x16)
                .as_mut_ptr()
                .offset((p * 4 * 16) as isize) as *mut u8 as usize)
                .wrapping_sub(&raw mut dav1d_masks as *mut Dav1dMasks as usize)
                >> 3) as u16;
        dav1d_masks.offsets[2][(BS_8x16 as i32 - BS_32x32 as i32) as usize].ii[(p + 1) as usize] =
            ((&raw mut *(dav1d_masks.ii_nondc_4x8)
                .as_mut_ptr()
                .offset((p * 4 * 8) as isize) as *mut u8 as usize)
                .wrapping_sub(&raw mut dav1d_masks as *mut Dav1dMasks as usize)
                >> 3) as u16;
        dav1d_masks.offsets[0][(BS_8x8 as i32 - BS_32x32 as i32) as usize].ii[(p + 1) as usize] =
            ((&raw mut *(dav1d_masks.ii_nondc_8x8)
                .as_mut_ptr()
                .offset((p * 8 * 8) as isize) as *mut u8 as usize)
                .wrapping_sub(&raw mut dav1d_masks as *mut Dav1dMasks as usize)
                >> 3) as u16;
        dav1d_masks.offsets[1][(BS_8x8 as i32 - BS_32x32 as i32) as usize].ii[(p + 1) as usize] =
            ((&raw mut *(dav1d_masks.ii_nondc_4x8)
                .as_mut_ptr()
                .offset((p * 4 * 8) as isize) as *mut u8 as usize)
                .wrapping_sub(&raw mut dav1d_masks as *mut Dav1dMasks as usize)
                >> 3) as u16;
        dav1d_masks.offsets[2][(BS_8x8 as i32 - BS_32x32 as i32) as usize].ii[(p + 1) as usize] =
            ((&raw mut *(dav1d_masks.ii_nondc_4x4)
                .as_mut_ptr()
                .offset((p * 4 * 4) as isize) as *mut u8 as usize)
                .wrapping_sub(&raw mut dav1d_masks as *mut Dav1dMasks as usize)
                >> 3) as u16;
        p += 1;
    }
}
