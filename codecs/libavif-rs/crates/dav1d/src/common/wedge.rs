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

// Ported from upstream/dav1d/src/wedge.c.

#![forbid(unsafe_code)]

use std::sync::OnceLock;

use crate::platform::{Aligned16, Aligned32, Aligned64};
use crate::types::{
    BS_16x16, BS_16x32, BS_16x8, BS_32x16, BS_32x32, BS_32x8, BS_8x16, BS_8x32, BS_8x8, BlockSize,
    II_DC_PRED,
};

#[derive(Copy, Clone)]
struct WedgeCode {
    direction: usize,
    x_offset: usize,
    y_offset: usize,
}

const WEDGE_HORIZONTAL: usize = 0;
const WEDGE_VERTICAL: usize = 1;
const WEDGE_OBLIQUE27: usize = 2;
const WEDGE_OBLIQUE63: usize = 3;
const WEDGE_OBLIQUE117: usize = 4;
const WEDGE_OBLIQUE153: usize = 5;

const WEDGE_MASTER_LINE_ODD: usize = 0;
const WEDGE_MASTER_LINE_EVEN: usize = 1;
const WEDGE_MASTER_LINE_VERT: usize = 2;

const fn code(direction: usize, x_offset: usize, y_offset: usize) -> WedgeCode {
    WedgeCode {
        direction,
        x_offset,
        y_offset,
    }
}

static WEDGE_CODEBOOK_16_HGTW: [WedgeCode; 16] = [
    code(WEDGE_OBLIQUE27, 4, 4),
    code(WEDGE_OBLIQUE63, 4, 4),
    code(WEDGE_OBLIQUE117, 4, 4),
    code(WEDGE_OBLIQUE153, 4, 4),
    code(WEDGE_HORIZONTAL, 4, 2),
    code(WEDGE_HORIZONTAL, 4, 4),
    code(WEDGE_HORIZONTAL, 4, 6),
    code(WEDGE_VERTICAL, 4, 4),
    code(WEDGE_OBLIQUE27, 4, 2),
    code(WEDGE_OBLIQUE27, 4, 6),
    code(WEDGE_OBLIQUE153, 4, 2),
    code(WEDGE_OBLIQUE153, 4, 6),
    code(WEDGE_OBLIQUE63, 2, 4),
    code(WEDGE_OBLIQUE63, 6, 4),
    code(WEDGE_OBLIQUE117, 2, 4),
    code(WEDGE_OBLIQUE117, 6, 4),
];

static WEDGE_CODEBOOK_16_HLTW: [WedgeCode; 16] = [
    code(WEDGE_OBLIQUE27, 4, 4),
    code(WEDGE_OBLIQUE63, 4, 4),
    code(WEDGE_OBLIQUE117, 4, 4),
    code(WEDGE_OBLIQUE153, 4, 4),
    code(WEDGE_VERTICAL, 2, 4),
    code(WEDGE_VERTICAL, 4, 4),
    code(WEDGE_VERTICAL, 6, 4),
    code(WEDGE_HORIZONTAL, 4, 4),
    code(WEDGE_OBLIQUE27, 4, 2),
    code(WEDGE_OBLIQUE27, 4, 6),
    code(WEDGE_OBLIQUE153, 4, 2),
    code(WEDGE_OBLIQUE153, 4, 6),
    code(WEDGE_OBLIQUE63, 2, 4),
    code(WEDGE_OBLIQUE63, 6, 4),
    code(WEDGE_OBLIQUE117, 2, 4),
    code(WEDGE_OBLIQUE117, 6, 4),
];

static WEDGE_CODEBOOK_16_HEQW: [WedgeCode; 16] = [
    code(WEDGE_OBLIQUE27, 4, 4),
    code(WEDGE_OBLIQUE63, 4, 4),
    code(WEDGE_OBLIQUE117, 4, 4),
    code(WEDGE_OBLIQUE153, 4, 4),
    code(WEDGE_HORIZONTAL, 4, 2),
    code(WEDGE_HORIZONTAL, 4, 6),
    code(WEDGE_VERTICAL, 2, 4),
    code(WEDGE_VERTICAL, 6, 4),
    code(WEDGE_OBLIQUE27, 4, 2),
    code(WEDGE_OBLIQUE27, 4, 6),
    code(WEDGE_OBLIQUE153, 4, 2),
    code(WEDGE_OBLIQUE153, 4, 6),
    code(WEDGE_OBLIQUE63, 2, 4),
    code(WEDGE_OBLIQUE63, 6, 4),
    code(WEDGE_OBLIQUE117, 2, 4),
    code(WEDGE_OBLIQUE117, 6, 4),
];

struct WedgeMasks {
    wedge_444_32x32: Aligned64<[u8; 16384]>,
    wedge_444_32x16: Aligned64<[u8; 8192]>,
    wedge_444_32x8: Aligned64<[u8; 4096]>,
    wedge_444_16x32: Aligned64<[u8; 8192]>,
    wedge_444_16x16: Aligned64<[u8; 4096]>,
    wedge_444_16x8: Aligned64<[u8; 2048]>,
    wedge_444_8x32: Aligned64<[u8; 4096]>,
    wedge_444_8x16: Aligned64<[u8; 2048]>,
    wedge_444_8x8: Aligned64<[u8; 1024]>,
    wedge_422_16x32: Aligned64<[u8; 16384]>,
    wedge_422_16x16: Aligned64<[u8; 8192]>,
    wedge_422_16x8: Aligned64<[u8; 4096]>,
    wedge_422_8x32: Aligned64<[u8; 8192]>,
    wedge_422_8x16: Aligned64<[u8; 4096]>,
    wedge_422_8x8: Aligned64<[u8; 2048]>,
    wedge_422_4x32: Aligned64<[u8; 4096]>,
    wedge_422_4x16: Aligned64<[u8; 2048]>,
    wedge_422_4x8: Aligned64<[u8; 1024]>,
    wedge_420_16x16: Aligned64<[u8; 8192]>,
    wedge_420_16x8: Aligned64<[u8; 4096]>,
    wedge_420_16x4: Aligned64<[u8; 2048]>,
    wedge_420_8x16: Aligned64<[u8; 4096]>,
    wedge_420_8x8: Aligned64<[u8; 2048]>,
    wedge_420_8x4: Aligned64<[u8; 1024]>,
    wedge_420_4x16: Aligned64<[u8; 2048]>,
    wedge_420_4x8: Aligned64<[u8; 1024]>,
    wedge_420_4x4: Aligned64<[u8; 512]>,
    ii_dc: Aligned64<[u8; 1024]>,
    ii_nondc_32x32: Aligned64<[u8; 3072]>,
    ii_nondc_16x32: Aligned64<[u8; 1536]>,
    ii_nondc_16x16: Aligned64<[u8; 768]>,
    ii_nondc_8x32: Aligned64<[u8; 768]>,
    ii_nondc_8x16: Aligned64<[u8; 384]>,
    ii_nondc_8x8: Aligned64<[u8; 192]>,
    ii_nondc_4x16: Aligned64<[u8; 192]>,
    ii_nondc_4x8: Aligned32<[u8; 96]>,
    ii_nondc_4x4: Aligned16<[u8; 48]>,
}

static MASKS: OnceLock<WedgeMasks> = OnceLock::new();

fn insert_border(dst: &mut [u8], src: &[u8; 8], ctr: usize) {
    debug_assert!(dst.len() >= 64);
    if ctr > 4 {
        dst[..ctr - 4].fill(0);
    }
    let dst_off = ctr.saturating_sub(4);
    let src_off = 4usize.saturating_sub(ctr);
    let len = (64 - ctr).min(8 - src_off);
    dst[dst_off..dst_off + len].copy_from_slice(&src[src_off..src_off + len]);
    if ctr < 60 {
        dst[ctr + 4..64].fill(64);
    }
}

fn transpose(dst: &mut [u8; 4096], src: &[u8; 4096]) {
    for y in 0..64 {
        let y_off = y * 64;
        for x in 0..64 {
            dst[x * 64 + y] = src[y_off + x];
        }
    }
}

fn hflip(dst: &mut [u8; 4096], src: &[u8; 4096]) {
    for y in 0..64 {
        let y_off = y * 64;
        for x in 0..64 {
            dst[y_off + 63 - x] = src[y_off + x];
        }
    }
}

fn copy2d(
    dst: &mut [u8],
    src: &[u8; 4096],
    sign: bool,
    w: usize,
    h: usize,
    x_off: usize,
    y_off: usize,
) {
    let base = y_off * 64 + x_off;
    if sign {
        for y in 0..h {
            let src_row = &src[base + y * 64..][..w];
            let dst_row = &mut dst[y * w..][..w];
            for x in 0..w {
                dst_row[x] = 64 - src_row[x];
            }
        }
    } else {
        for y in 0..h {
            let src_row = &src[base + y * 64..][..w];
            dst[y * w..][..w].copy_from_slice(src_row);
        }
    }
}

#[cold]
fn init_chroma(chroma: &mut [u8], luma: &[u8], sign: u32, w: usize, h: usize, ss_ver: bool) {
    let cw = w >> 1;
    if ss_ver {
        for (cy, y) in (0..h).step_by(2).enumerate() {
            let luma_row0 = &luma[y * w..][..w];
            let luma_row1 = &luma[(y + 1) * w..][..w];
            let chroma_row = &mut chroma[cy * cw..][..cw];
            for (cx, dst) in chroma_row.iter_mut().enumerate() {
                let x = cx * 2;
                let sum = u32::from(luma_row0[x])
                    + u32::from(luma_row0[x + 1])
                    + u32::from(luma_row1[x])
                    + u32::from(luma_row1[x + 1])
                    + 2;
                *dst = ((sum - sign) >> 2) as u8;
            }
        }
    } else {
        for y in 0..h {
            let luma_row = &luma[y * w..][..w];
            let chroma_row = &mut chroma[y * cw..][..cw];
            for (cx, dst) in chroma_row.iter_mut().enumerate() {
                let x = cx * 2;
                let sum = u32::from(luma_row[x]) + u32::from(luma_row[x + 1]) + 1;
                *dst = ((sum - sign) >> 1) as u8;
            }
        }
    }
}

#[cold]
#[allow(clippy::too_many_arguments)]
fn fill2d_16x2(
    w: usize,
    h: usize,
    master: &[[u8; 4096]; 6],
    cb: &[WedgeCode; 16],
    masks_444: &mut [u8],
    masks_422: &mut [u8],
    masks_420: &mut [u8],
    mut signs: u32,
) {
    let n_stride_444 = w * h;
    let n_stride_422 = n_stride_444 >> 1;
    let n_stride_420 = n_stride_444 >> 2;
    let sign_stride_422 = 16 * n_stride_422;
    let sign_stride_420 = 16 * n_stride_420;

    for (n, code) in cb.iter().enumerate() {
        let sign = (signs & 1) != 0;
        let luma = &mut masks_444[n * n_stride_444..][..n_stride_444];
        copy2d(
            luma,
            &master[code.direction],
            sign,
            w,
            h,
            32 - ((w * code.x_offset) >> 3),
            32 - ((h * code.y_offset) >> 3),
        );
        init_chroma(
            &mut masks_422[n * n_stride_422..][..n_stride_422],
            luma,
            0,
            w,
            h,
            false,
        );
        init_chroma(
            &mut masks_422[sign_stride_422 + n * n_stride_422..][..n_stride_422],
            luma,
            1,
            w,
            h,
            false,
        );
        init_chroma(
            &mut masks_420[n * n_stride_420..][..n_stride_420],
            luma,
            0,
            w,
            h,
            true,
        );
        init_chroma(
            &mut masks_420[sign_stride_420 + n * n_stride_420..][..n_stride_420],
            luma,
            1,
            w,
            h,
            true,
        );
        signs >>= 1;
    }
}

#[cold]
fn build_nondc_ii_masks(dst: &mut [u8], w: usize, h: usize, step: usize) {
    const II_WEIGHTS_1D: [u8; 32] = [
        60, 52, 45, 39, 34, 30, 26, 22, 19, 17, 15, 13, 11, 10, 8, 7, 6, 6, 5, 4, 4, 3, 3, 2, 2, 2,
        2, 1, 1, 1, 1, 1,
    ];
    let size = w * h;
    let (mask_v, rest) = dst.split_at_mut(size);
    let (mask_h, mask_sm) = rest.split_at_mut(size);
    for y in 0..h {
        let off = y * w;
        mask_v[off..off + w].fill(II_WEIGHTS_1D[y * step]);
        for x in 0..w {
            mask_sm[off + x] = II_WEIGHTS_1D[x.min(y) * step];
            mask_h[off + x] = II_WEIGHTS_1D[x * step];
        }
    }
}

#[cold]
fn build_masks() -> WedgeMasks {
    const WEDGE_MASTER_BORDER: [[u8; 8]; 3] = [
        [1, 2, 6, 18, 37, 53, 60, 63],
        [1, 4, 11, 27, 46, 58, 62, 63],
        [0, 2, 7, 21, 43, 57, 62, 64],
    ];

    let mut master = [[0u8; 4096]; 6];

    for y in 0..64 {
        insert_border(
            &mut master[WEDGE_VERTICAL][y * 64..][..64],
            &WEDGE_MASTER_BORDER[WEDGE_MASTER_LINE_VERT],
            32,
        );
    }

    let mut ctr = 48usize;
    for y in (0..64).step_by(2) {
        insert_border(
            &mut master[WEDGE_OBLIQUE63][y * 64..][..64],
            &WEDGE_MASTER_BORDER[WEDGE_MASTER_LINE_EVEN],
            ctr,
        );
        insert_border(
            &mut master[WEDGE_OBLIQUE63][(y + 1) * 64..][..64],
            &WEDGE_MASTER_BORDER[WEDGE_MASTER_LINE_ODD],
            ctr - 1,
        );
        ctr -= 1;
    }

    let oblique63 = master[WEDGE_OBLIQUE63];
    let vertical = master[WEDGE_VERTICAL];
    transpose(&mut master[WEDGE_OBLIQUE27], &oblique63);
    transpose(&mut master[WEDGE_HORIZONTAL], &vertical);
    let oblique27 = master[WEDGE_OBLIQUE27];
    hflip(&mut master[WEDGE_OBLIQUE117], &oblique63);
    hflip(&mut master[WEDGE_OBLIQUE153], &oblique27);

    let mut masks = WedgeMasks {
        wedge_444_32x32: Aligned64([0; 16384]),
        wedge_444_32x16: Aligned64([0; 8192]),
        wedge_444_32x8: Aligned64([0; 4096]),
        wedge_444_16x32: Aligned64([0; 8192]),
        wedge_444_16x16: Aligned64([0; 4096]),
        wedge_444_16x8: Aligned64([0; 2048]),
        wedge_444_8x32: Aligned64([0; 4096]),
        wedge_444_8x16: Aligned64([0; 2048]),
        wedge_444_8x8: Aligned64([0; 1024]),
        wedge_422_16x32: Aligned64([0; 16384]),
        wedge_422_16x16: Aligned64([0; 8192]),
        wedge_422_16x8: Aligned64([0; 4096]),
        wedge_422_8x32: Aligned64([0; 8192]),
        wedge_422_8x16: Aligned64([0; 4096]),
        wedge_422_8x8: Aligned64([0; 2048]),
        wedge_422_4x32: Aligned64([0; 4096]),
        wedge_422_4x16: Aligned64([0; 2048]),
        wedge_422_4x8: Aligned64([0; 1024]),
        wedge_420_16x16: Aligned64([0; 8192]),
        wedge_420_16x8: Aligned64([0; 4096]),
        wedge_420_16x4: Aligned64([0; 2048]),
        wedge_420_8x16: Aligned64([0; 4096]),
        wedge_420_8x8: Aligned64([0; 2048]),
        wedge_420_8x4: Aligned64([0; 1024]),
        wedge_420_4x16: Aligned64([0; 2048]),
        wedge_420_4x8: Aligned64([0; 1024]),
        wedge_420_4x4: Aligned64([0; 512]),
        ii_dc: Aligned64([32; 1024]),
        ii_nondc_32x32: Aligned64([0; 3072]),
        ii_nondc_16x32: Aligned64([0; 1536]),
        ii_nondc_16x16: Aligned64([0; 768]),
        ii_nondc_8x32: Aligned64([0; 768]),
        ii_nondc_8x16: Aligned64([0; 384]),
        ii_nondc_8x8: Aligned64([0; 192]),
        ii_nondc_4x16: Aligned64([0; 192]),
        ii_nondc_4x8: Aligned32([0; 96]),
        ii_nondc_4x4: Aligned16([0; 48]),
    };

    fill2d_16x2(
        32,
        32,
        &master,
        &WEDGE_CODEBOOK_16_HEQW,
        &mut masks.wedge_444_32x32.0,
        &mut masks.wedge_422_16x32.0,
        &mut masks.wedge_420_16x16.0,
        0x7bfb,
    );
    fill2d_16x2(
        32,
        16,
        &master,
        &WEDGE_CODEBOOK_16_HLTW,
        &mut masks.wedge_444_32x16.0,
        &mut masks.wedge_422_16x16.0,
        &mut masks.wedge_420_16x8.0,
        0x7beb,
    );
    fill2d_16x2(
        32,
        8,
        &master,
        &WEDGE_CODEBOOK_16_HLTW,
        &mut masks.wedge_444_32x8.0,
        &mut masks.wedge_422_16x8.0,
        &mut masks.wedge_420_16x4.0,
        0x6beb,
    );
    fill2d_16x2(
        16,
        32,
        &master,
        &WEDGE_CODEBOOK_16_HGTW,
        &mut masks.wedge_444_16x32.0,
        &mut masks.wedge_422_8x32.0,
        &mut masks.wedge_420_8x16.0,
        0x7beb,
    );
    fill2d_16x2(
        16,
        16,
        &master,
        &WEDGE_CODEBOOK_16_HEQW,
        &mut masks.wedge_444_16x16.0,
        &mut masks.wedge_422_8x16.0,
        &mut masks.wedge_420_8x8.0,
        0x7bfb,
    );
    fill2d_16x2(
        16,
        8,
        &master,
        &WEDGE_CODEBOOK_16_HLTW,
        &mut masks.wedge_444_16x8.0,
        &mut masks.wedge_422_8x8.0,
        &mut masks.wedge_420_8x4.0,
        0x7beb,
    );
    fill2d_16x2(
        8,
        32,
        &master,
        &WEDGE_CODEBOOK_16_HGTW,
        &mut masks.wedge_444_8x32.0,
        &mut masks.wedge_422_4x32.0,
        &mut masks.wedge_420_4x16.0,
        0x7aeb,
    );
    fill2d_16x2(
        8,
        16,
        &master,
        &WEDGE_CODEBOOK_16_HGTW,
        &mut masks.wedge_444_8x16.0,
        &mut masks.wedge_422_4x16.0,
        &mut masks.wedge_420_4x8.0,
        0x7beb,
    );
    fill2d_16x2(
        8,
        8,
        &master,
        &WEDGE_CODEBOOK_16_HEQW,
        &mut masks.wedge_444_8x8.0,
        &mut masks.wedge_422_4x8.0,
        &mut masks.wedge_420_4x4.0,
        0x7bfb,
    );

    build_nondc_ii_masks(&mut masks.ii_nondc_32x32.0, 32, 32, 1);
    build_nondc_ii_masks(&mut masks.ii_nondc_16x32.0, 16, 32, 1);
    build_nondc_ii_masks(&mut masks.ii_nondc_16x16.0, 16, 16, 2);
    build_nondc_ii_masks(&mut masks.ii_nondc_8x32.0, 8, 32, 1);
    build_nondc_ii_masks(&mut masks.ii_nondc_8x16.0, 8, 16, 2);
    build_nondc_ii_masks(&mut masks.ii_nondc_8x8.0, 8, 8, 4);
    build_nondc_ii_masks(&mut masks.ii_nondc_4x16.0, 4, 16, 2);
    build_nondc_ii_masks(&mut masks.ii_nondc_4x8.0, 4, 8, 4);
    build_nondc_ii_masks(&mut masks.ii_nondc_4x4.0, 4, 4, 8);

    masks
}

impl WedgeMasks {
    fn wedge(&self, layout: usize, bs: BlockSize, sign: usize, idx: usize) -> &[u8] {
        debug_assert!(layout < 3 && sign < 2 && idx < 16);
        let (table, stride): (&[u8], usize) = match (layout, bs) {
            (0, BS_32x32) => (&self.wedge_444_32x32.0, 1024),
            (0, BS_32x16) => (&self.wedge_444_32x16.0, 512),
            (0, BS_32x8) => (&self.wedge_444_32x8.0, 256),
            (0, BS_16x32) => (&self.wedge_444_16x32.0, 512),
            (0, BS_16x16) => (&self.wedge_444_16x16.0, 256),
            (0, BS_16x8) => (&self.wedge_444_16x8.0, 128),
            (0, BS_8x32) => (&self.wedge_444_8x32.0, 256),
            (0, BS_8x16) => (&self.wedge_444_8x16.0, 128),
            (0, BS_8x8) => (&self.wedge_444_8x8.0, 64),
            (1, BS_32x32) => (&self.wedge_422_16x32.0, 512),
            (1, BS_32x16) => (&self.wedge_422_16x16.0, 256),
            (1, BS_32x8) => (&self.wedge_422_16x8.0, 128),
            (1, BS_16x32) => (&self.wedge_422_8x32.0, 256),
            (1, BS_16x16) => (&self.wedge_422_8x16.0, 128),
            (1, BS_16x8) => (&self.wedge_422_8x8.0, 64),
            (1, BS_8x32) => (&self.wedge_422_4x32.0, 128),
            (1, BS_8x16) => (&self.wedge_422_4x16.0, 64),
            (1, BS_8x8) => (&self.wedge_422_4x8.0, 32),
            (2, BS_32x32) => (&self.wedge_420_16x16.0, 256),
            (2, BS_32x16) => (&self.wedge_420_16x8.0, 128),
            (2, BS_32x8) => (&self.wedge_420_16x4.0, 64),
            (2, BS_16x32) => (&self.wedge_420_8x16.0, 128),
            (2, BS_16x16) => (&self.wedge_420_8x8.0, 64),
            (2, BS_16x8) => (&self.wedge_420_8x4.0, 32),
            (2, BS_8x32) => (&self.wedge_420_4x16.0, 64),
            (2, BS_8x16) => (&self.wedge_420_4x8.0, 32),
            (2, BS_8x8) => (&self.wedge_420_4x4.0, 16),
            _ => unreachable!("invalid wedge mask lookup: layout={layout}, bs={bs}"),
        };
        let slot = if layout == 0 { idx } else { sign * 16 + idx };
        &table[slot * stride..][..stride]
    }

    fn ii(&self, layout: usize, bs: BlockSize, mode: usize) -> &[u8] {
        debug_assert!(layout < 3 && mode < 4);
        if mode == II_DC_PRED as usize {
            return &self.ii_dc.0;
        }
        let p = mode - 1;
        let (table, stride): (&[u8], usize) = match (layout, bs) {
            (0, BS_32x32 | BS_32x16) => (&self.ii_nondc_32x32.0, 1024),
            (1, BS_32x32) | (0, BS_16x32) => (&self.ii_nondc_16x32.0, 512),
            (2, BS_32x32 | BS_32x16) | (1, BS_32x16) | (0, BS_16x16 | BS_16x8) => {
                (&self.ii_nondc_16x16.0, 256)
            }
            (1, BS_16x32) => (&self.ii_nondc_8x32.0, 256),
            (2, BS_16x32) | (1, BS_16x16) | (0, BS_8x16) => (&self.ii_nondc_8x16.0, 128),
            (2, BS_16x16 | BS_16x8) | (1, BS_16x8) | (0, BS_8x8) => (&self.ii_nondc_8x8.0, 64),
            (1, BS_8x16) => (&self.ii_nondc_4x16.0, 64),
            (2, BS_8x16) | (1, BS_8x8) => (&self.ii_nondc_4x8.0, 32),
            (2, BS_8x8) => (&self.ii_nondc_4x4.0, 16),
            _ => unreachable!("invalid interintra mask lookup: layout={layout}, bs={bs}"),
        };
        &table[p * stride..][..stride]
    }
}

#[cold]
pub(crate) fn dav1d_init_ii_wedge_masks() {
    let _ = MASKS.get_or_init(build_masks);
}

#[inline]
pub(crate) fn wedge_mask(layout: usize, bs: BlockSize, sign: usize, idx: usize) -> &'static [u8] {
    MASKS.get_or_init(build_masks).wedge(layout, bs, sign, idx)
}

#[inline]
pub(crate) fn ii_mask(layout: usize, bs: BlockSize, mode: usize) -> &'static [u8] {
    MASKS.get_or_init(build_masks).ii(layout, bs, mode)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wedge_and_ii_masks_have_valid_weights_and_alignment() {
        dav1d_init_ii_wedge_masks();
        let all_bs = [
            BS_32x32, BS_32x16, BS_32x8, BS_16x32, BS_16x16, BS_16x8, BS_8x32, BS_8x16, BS_8x8,
        ];
        for bs in all_bs {
            for idx in 0..16 {
                assert_eq!(wedge_mask(0, bs, 0, idx), wedge_mask(0, bs, 1, idx));
                for layout in 0..3 {
                    for sign in 0..2 {
                        let mask = wedge_mask(layout, bs, sign, idx);
                        assert!(!mask.is_empty());
                        assert!(mask.iter().all(|&w| w <= 64));
                    }
                }
            }
        }

        let ii_bs = [
            BS_32x32, BS_32x16, BS_16x32, BS_16x16, BS_16x8, BS_8x16, BS_8x8,
        ];
        for bs in ii_bs {
            for layout in 0..3 {
                assert!(ii_mask(layout, bs, II_DC_PRED as usize)
                    .iter()
                    .all(|&w| w == 32));
                for mode in 1..=3 {
                    let mask = ii_mask(layout, bs, mode);
                    assert!(mask.iter().all(|&w| (1..=60).contains(&w)));
                }
            }
        }
    }
}
