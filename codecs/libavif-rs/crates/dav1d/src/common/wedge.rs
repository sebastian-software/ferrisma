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

// Byte offsets inside a single 64-byte-aligned heap allocation. Every section
// starts on a 64-byte boundary so every mask preserves upstream alignment
// (64-byte for 444 / large II masks, 32-byte for 422 / 4x8 II, 16-byte for
// 420 / 4x4 II).
const OFF_444_32X32: usize = 0;
const OFF_444_32X16: usize = OFF_444_32X32 + 16384;
const OFF_444_32X8: usize = OFF_444_32X16 + 8192;
const OFF_444_16X32: usize = OFF_444_32X8 + 4096;
const OFF_444_16X16: usize = OFF_444_16X32 + 8192;
const OFF_444_16X8: usize = OFF_444_16X16 + 4096;
const OFF_444_8X32: usize = OFF_444_16X8 + 2048;
const OFF_444_8X16: usize = OFF_444_8X32 + 4096;
const OFF_444_8X8: usize = OFF_444_8X16 + 2048;
const LEN_444: usize = OFF_444_8X8 + 1024;

const OFF_422_16X32: usize = 0;
const OFF_422_16X16: usize = OFF_422_16X32 + 16384;
const OFF_422_16X8: usize = OFF_422_16X16 + 8192;
const OFF_422_8X32: usize = OFF_422_16X8 + 4096;
const OFF_422_8X16: usize = OFF_422_8X32 + 8192;
const OFF_422_8X8: usize = OFF_422_8X16 + 4096;
const OFF_422_4X32: usize = OFF_422_8X8 + 2048;
const OFF_422_4X16: usize = OFF_422_4X32 + 4096;
const OFF_422_4X8: usize = OFF_422_4X16 + 2048;
const LEN_422: usize = OFF_422_4X8 + 1024;

const OFF_420_16X16: usize = 0;
const OFF_420_16X8: usize = OFF_420_16X16 + 8192;
const OFF_420_16X4: usize = OFF_420_16X8 + 4096;
const OFF_420_8X16: usize = OFF_420_16X4 + 2048;
const OFF_420_8X8: usize = OFF_420_8X16 + 4096;
const OFF_420_8X4: usize = OFF_420_8X8 + 2048;
const OFF_420_4X16: usize = OFF_420_8X4 + 1024;
const OFF_420_4X8: usize = OFF_420_4X16 + 2048;
const OFF_420_4X4: usize = OFF_420_4X8 + 1024;
const LEN_420: usize = OFF_420_4X4 + 512;

const OFF_II_DC: usize = 0;
const OFF_II_NONDC_32X32: usize = OFF_II_DC + 1024;
const OFF_II_NONDC_16X32: usize = OFF_II_NONDC_32X32 + 3072;
const OFF_II_NONDC_16X16: usize = OFF_II_NONDC_16X32 + 1536;
const OFF_II_NONDC_8X32: usize = OFF_II_NONDC_16X16 + 768;
const OFF_II_NONDC_8X16: usize = OFF_II_NONDC_8X32 + 768;
const OFF_II_NONDC_8X8: usize = OFF_II_NONDC_8X16 + 384;
const OFF_II_NONDC_4X16: usize = OFF_II_NONDC_8X8 + 192;
const OFF_II_NONDC_4X8: usize = OFF_II_NONDC_4X16 + 192;
// Pad `ii_nondc_4x8` (96 bytes) up to a 64-byte boundary (128 bytes) before `ii_nondc_4x4`.
const OFF_II_NONDC_4X4: usize = OFF_II_NONDC_4X8 + 128;
const LEN_II: usize = OFF_II_NONDC_4X4 + 48;

const BASE_444: usize = 0;
const BASE_422: usize = BASE_444 + LEN_444;
const BASE_420: usize = BASE_422 + LEN_422;
const BASE_II: usize = BASE_420 + LEN_420;
const TOTAL_MASK_BYTES: usize = BASE_II + LEN_II;

const MASK_ALIGN: usize = 64;

/// Heap-allocated, 64-byte-aligned mask table built with negligible stack
/// usage so initialization succeeds even on small thread stacks.
struct WedgeMasks {
    data: Vec<u8>,
    offset: usize,
}

impl WedgeMasks {
    #[cold]
    fn try_new_zeroed() -> Option<Self> {
        let len = TOTAL_MASK_BYTES + (MASK_ALIGN - 1);
        let mut data = Vec::new();
        data.try_reserve_exact(len).ok()?;
        data.resize(len, 0);
        let offset = data.as_ptr().align_offset(MASK_ALIGN);
        debug_assert!(offset < MASK_ALIGN);
        Some(Self { data, offset })
    }

    #[inline]
    fn buf(&self) -> &[u8] {
        &self.data[self.offset..self.offset + TOTAL_MASK_BYTES]
    }

    #[inline]
    fn buf_mut(&mut self) -> &mut [u8] {
        &mut self.data[self.offset..self.offset + TOTAL_MASK_BYTES]
    }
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

fn transpose(dst: &mut [u8], src: &[u8]) {
    debug_assert!(dst.len() >= 4096 && src.len() >= 4096);
    for y in 0..64 {
        let y_off = y * 64;
        for x in 0..64 {
            dst[x * 64 + y] = src[y_off + x];
        }
    }
}

fn hflip(dst: &mut [u8], src: &[u8]) {
    debug_assert!(dst.len() >= 4096 && src.len() >= 4096);
    for y in 0..64 {
        let y_off = y * 64;
        for x in 0..64 {
            dst[y_off + 63 - x] = src[y_off + x];
        }
    }
}

fn copy2d(dst: &mut [u8], src: &[u8], sign: bool, w: usize, h: usize, x_off: usize, y_off: usize) {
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
    master: &[u8],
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
            &master[code.direction * 4096..][..4096],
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
fn try_build_masks() -> Option<WedgeMasks> {
    const WEDGE_MASTER_BORDER: [[u8; 8]; 3] = [
        [1, 2, 6, 18, 37, 53, 60, 63],
        [1, 4, 11, 27, 46, 58, 62, 63],
        [0, 2, 7, 21, 43, 57, 62, 64],
    ];

    // Allocate the 24 KiB master scratchpad fallibly on the heap to keep stack
    // usage tiny without aborting on OOM.
    let mut master = Vec::new();
    master.try_reserve_exact(6 * 4096).ok()?;
    master.resize(6 * 4096, 0);

    {
        let vertical = &mut master[WEDGE_VERTICAL * 4096..][..4096];
        for y in 0..64 {
            insert_border(
                &mut vertical[y * 64..][..64],
                &WEDGE_MASTER_BORDER[WEDGE_MASTER_LINE_VERT],
                32,
            );
        }
    }

    {
        let oblique63 = &mut master[WEDGE_OBLIQUE63 * 4096..][..4096];
        let mut ctr = 48usize;
        for y in (0..64).step_by(2) {
            insert_border(
                &mut oblique63[y * 64..][..64],
                &WEDGE_MASTER_BORDER[WEDGE_MASTER_LINE_EVEN],
                ctr,
            );
            insert_border(
                &mut oblique63[(y + 1) * 64..][..64],
                &WEDGE_MASTER_BORDER[WEDGE_MASTER_LINE_ODD],
                ctr - 1,
            );
            ctr -= 1;
        }
    }

    {
        let (left, right) = master.split_at_mut(WEDGE_OBLIQUE63 * 4096);
        transpose(&mut left[WEDGE_OBLIQUE27 * 4096..][..4096], &right[..4096]);
    }
    {
        let (left, right) = master.split_at_mut(WEDGE_VERTICAL * 4096);
        transpose(&mut left[WEDGE_HORIZONTAL * 4096..][..4096], &right[..4096]);
    }
    {
        let (left, right) = master.split_at_mut(WEDGE_OBLIQUE117 * 4096);
        hflip(&mut right[..4096], &left[WEDGE_OBLIQUE63 * 4096..][..4096]);
    }
    {
        let (left, right) = master.split_at_mut(WEDGE_OBLIQUE153 * 4096);
        hflip(&mut right[..4096], &left[WEDGE_OBLIQUE27 * 4096..][..4096]);
    }

    let mut masks = WedgeMasks::try_new_zeroed()?;
    let (buf_444, rest) = masks.buf_mut().split_at_mut(LEN_444);
    let (buf_422, rest) = rest.split_at_mut(LEN_422);
    let (buf_420, buf_ii) = rest.split_at_mut(LEN_420);

    fill2d_16x2(
        32,
        32,
        &master,
        &WEDGE_CODEBOOK_16_HEQW,
        &mut buf_444[OFF_444_32X32..][..16384],
        &mut buf_422[OFF_422_16X32..][..16384],
        &mut buf_420[OFF_420_16X16..][..8192],
        0x7bfb,
    );
    fill2d_16x2(
        32,
        16,
        &master,
        &WEDGE_CODEBOOK_16_HLTW,
        &mut buf_444[OFF_444_32X16..][..8192],
        &mut buf_422[OFF_422_16X16..][..8192],
        &mut buf_420[OFF_420_16X8..][..4096],
        0x7beb,
    );
    fill2d_16x2(
        32,
        8,
        &master,
        &WEDGE_CODEBOOK_16_HLTW,
        &mut buf_444[OFF_444_32X8..][..4096],
        &mut buf_422[OFF_422_16X8..][..4096],
        &mut buf_420[OFF_420_16X4..][..2048],
        0x6beb,
    );
    fill2d_16x2(
        16,
        32,
        &master,
        &WEDGE_CODEBOOK_16_HGTW,
        &mut buf_444[OFF_444_16X32..][..8192],
        &mut buf_422[OFF_422_8X32..][..8192],
        &mut buf_420[OFF_420_8X16..][..4096],
        0x7beb,
    );
    fill2d_16x2(
        16,
        16,
        &master,
        &WEDGE_CODEBOOK_16_HEQW,
        &mut buf_444[OFF_444_16X16..][..4096],
        &mut buf_422[OFF_422_8X16..][..4096],
        &mut buf_420[OFF_420_8X8..][..2048],
        0x7bfb,
    );
    fill2d_16x2(
        16,
        8,
        &master,
        &WEDGE_CODEBOOK_16_HLTW,
        &mut buf_444[OFF_444_16X8..][..2048],
        &mut buf_422[OFF_422_8X8..][..2048],
        &mut buf_420[OFF_420_8X4..][..1024],
        0x7beb,
    );
    fill2d_16x2(
        8,
        32,
        &master,
        &WEDGE_CODEBOOK_16_HGTW,
        &mut buf_444[OFF_444_8X32..][..4096],
        &mut buf_422[OFF_422_4X32..][..4096],
        &mut buf_420[OFF_420_4X16..][..2048],
        0x7aeb,
    );
    fill2d_16x2(
        8,
        16,
        &master,
        &WEDGE_CODEBOOK_16_HGTW,
        &mut buf_444[OFF_444_8X16..][..2048],
        &mut buf_422[OFF_422_4X16..][..2048],
        &mut buf_420[OFF_420_4X8..][..1024],
        0x7beb,
    );
    fill2d_16x2(
        8,
        8,
        &master,
        &WEDGE_CODEBOOK_16_HEQW,
        &mut buf_444[OFF_444_8X8..][..1024],
        &mut buf_422[OFF_422_4X8..][..1024],
        &mut buf_420[OFF_420_4X4..][..512],
        0x7bfb,
    );

    buf_ii[OFF_II_DC..][..1024].fill(32);
    build_nondc_ii_masks(&mut buf_ii[OFF_II_NONDC_32X32..][..3072], 32, 32, 1);
    build_nondc_ii_masks(&mut buf_ii[OFF_II_NONDC_16X32..][..1536], 16, 32, 1);
    build_nondc_ii_masks(&mut buf_ii[OFF_II_NONDC_16X16..][..768], 16, 16, 2);
    build_nondc_ii_masks(&mut buf_ii[OFF_II_NONDC_8X32..][..768], 8, 32, 1);
    build_nondc_ii_masks(&mut buf_ii[OFF_II_NONDC_8X16..][..384], 8, 16, 2);
    build_nondc_ii_masks(&mut buf_ii[OFF_II_NONDC_8X8..][..192], 8, 8, 4);
    build_nondc_ii_masks(&mut buf_ii[OFF_II_NONDC_4X16..][..192], 4, 16, 2);
    build_nondc_ii_masks(&mut buf_ii[OFF_II_NONDC_4X8..][..96], 4, 8, 4);
    build_nondc_ii_masks(&mut buf_ii[OFF_II_NONDC_4X4..][..48], 4, 4, 8);

    Some(masks)
}

#[cold]
fn build_masks() -> WedgeMasks {
    try_build_masks().expect("wedge masks allocation failed")
}

impl WedgeMasks {
    fn wedge(&self, layout: usize, bs: BlockSize, sign: usize, idx: usize) -> &[u8] {
        debug_assert!(layout < 3 && sign < 2 && idx < 16);
        let (base, stride): (usize, usize) = match (layout, bs) {
            (0, BS_32x32) => (BASE_444 + OFF_444_32X32, 1024),
            (0, BS_32x16) => (BASE_444 + OFF_444_32X16, 512),
            (0, BS_32x8) => (BASE_444 + OFF_444_32X8, 256),
            (0, BS_16x32) => (BASE_444 + OFF_444_16X32, 512),
            (0, BS_16x16) => (BASE_444 + OFF_444_16X16, 256),
            (0, BS_16x8) => (BASE_444 + OFF_444_16X8, 128),
            (0, BS_8x32) => (BASE_444 + OFF_444_8X32, 256),
            (0, BS_8x16) => (BASE_444 + OFF_444_8X16, 128),
            (0, BS_8x8) => (BASE_444 + OFF_444_8X8, 64),
            (1, BS_32x32) => (BASE_422 + OFF_422_16X32, 512),
            (1, BS_32x16) => (BASE_422 + OFF_422_16X16, 256),
            (1, BS_32x8) => (BASE_422 + OFF_422_16X8, 128),
            (1, BS_16x32) => (BASE_422 + OFF_422_8X32, 256),
            (1, BS_16x16) => (BASE_422 + OFF_422_8X16, 128),
            (1, BS_16x8) => (BASE_422 + OFF_422_8X8, 64),
            (1, BS_8x32) => (BASE_422 + OFF_422_4X32, 128),
            (1, BS_8x16) => (BASE_422 + OFF_422_4X16, 64),
            (1, BS_8x8) => (BASE_422 + OFF_422_4X8, 32),
            (2, BS_32x32) => (BASE_420 + OFF_420_16X16, 256),
            (2, BS_32x16) => (BASE_420 + OFF_420_16X8, 128),
            (2, BS_32x8) => (BASE_420 + OFF_420_16X4, 64),
            (2, BS_16x32) => (BASE_420 + OFF_420_8X16, 128),
            (2, BS_16x16) => (BASE_420 + OFF_420_8X8, 64),
            (2, BS_16x8) => (BASE_420 + OFF_420_8X4, 32),
            (2, BS_8x32) => (BASE_420 + OFF_420_4X16, 64),
            (2, BS_8x16) => (BASE_420 + OFF_420_4X8, 32),
            (2, BS_8x8) => (BASE_420 + OFF_420_4X4, 16),
            _ => unreachable!("invalid wedge mask lookup: layout={layout}, bs={bs}"),
        };
        let slot = if layout == 0 { idx } else { sign * 16 + idx };
        &self.buf()[base + slot * stride..][..stride]
    }

    fn ii(&self, layout: usize, bs: BlockSize, mode: usize) -> &[u8] {
        debug_assert!(layout < 3 && mode < 4);
        if mode == II_DC_PRED as usize {
            return &self.buf()[BASE_II + OFF_II_DC..][..1024];
        }
        let p = mode - 1;
        let (off, stride): (usize, usize) = match (layout, bs) {
            (0, BS_32x32 | BS_32x16) => (OFF_II_NONDC_32X32, 1024),
            (1, BS_32x32) | (0, BS_16x32) => (OFF_II_NONDC_16X32, 512),
            (2, BS_32x32 | BS_32x16) | (1, BS_32x16) | (0, BS_16x16 | BS_16x8) => {
                (OFF_II_NONDC_16X16, 256)
            }
            (1, BS_16x32) => (OFF_II_NONDC_8X32, 256),
            (2, BS_16x32) | (1, BS_16x16) | (0, BS_8x16) => (OFF_II_NONDC_8X16, 128),
            (2, BS_16x16 | BS_16x8) | (1, BS_16x8) | (0, BS_8x8) => (OFF_II_NONDC_8X8, 64),
            (1, BS_8x16) => (OFF_II_NONDC_4X16, 64),
            (2, BS_8x16) | (1, BS_8x8) => (OFF_II_NONDC_4X8, 32),
            (2, BS_8x8) => (OFF_II_NONDC_4X4, 16),
            _ => unreachable!("invalid interintra mask lookup: layout={layout}, bs={bs}"),
        };
        &self.buf()[BASE_II + off + p * stride..][..stride]
    }
}

#[cold]
pub(crate) fn dav1d_init_ii_wedge_masks() -> bool {
    if MASKS.get().is_some() {
        return true;
    }
    let Some(built) = try_build_masks() else {
        return false;
    };
    let _ = MASKS.set(built);
    true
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
                    let min_align = match layout {
                        0 => 64,
                        1 => 32,
                        _ => 16,
                    };
                    for sign in 0..2 {
                        let mask = wedge_mask(layout, bs, sign, idx);
                        assert!(!mask.is_empty());
                        assert_eq!((mask.as_ptr() as usize) % min_align, 0);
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
                let dc = ii_mask(layout, bs, II_DC_PRED as usize);
                assert_eq!((dc.as_ptr() as usize) % 64, 0);
                assert!(dc.iter().all(|&w| w == 32));
                for mode in 1..=3 {
                    let mask = ii_mask(layout, bs, mode);
                    let min_align = mask.len().min(64);
                    assert_eq!((mask.as_ptr() as usize) % min_align, 0);
                    assert!(mask.iter().all(|&w| (1..=60).contains(&w)));
                }
            }
        }
    }

    #[test]
    fn wedge_masks_build_on_small_thread_stack() {
        // Build a fresh `WedgeMasks` table on a 128 KiB thread stack to ensure
        // neither `WedgeMasks` nor the 24 KiB master scratchpad lives on the stack.
        let handle = std::thread::Builder::new()
            .name("wedge-small-stack".into())
            .stack_size(128 * 1024)
            .spawn(|| {
                let masks = build_masks();
                assert_eq!((masks.buf().as_ptr() as usize) % MASK_ALIGN, 0);
                assert_eq!(masks.wedge(0, BS_8x8, 0, 0).len(), 64);
                assert!(masks
                    .ii(0, BS_8x8, II_DC_PRED as usize)
                    .iter()
                    .all(|&w| w == 32));
            })
            .expect("spawn small-stack thread");
        handle.join().expect("wedge init overflowed small stack");
    }
}
