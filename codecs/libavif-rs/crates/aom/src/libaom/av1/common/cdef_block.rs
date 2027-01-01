/*
 * Copyright (c) 2016, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/common/cdef_block.c.

use core::ffi::c_void;
use core::ptr::copy_nonoverlapping as cpy;
use core::slice::{from_raw_parts as sr, from_raw_parts_mut as srm};

use crate::av1::common::av1_rtcd::{
    cdef_filter_16_0, cdef_filter_16_1, cdef_filter_16_2, cdef_filter_16_3, cdef_filter_8_0,
    cdef_filter_8_1, cdef_filter_8_2, cdef_filter_8_3, cdef_find_dir, cdef_find_dir_dual,
};
use crate::types::*;

#[cfg(any(target_arch = "aarch64", target_arch = "x86_64"))]
static CDEF_DIRECTIONS_PADDED: crate::platform::Aligned16<[[i32; 2]; 12]> =
    crate::platform::Aligned16([
        [1 * CDEF_BSTRIDE + 0, 2 * CDEF_BSTRIDE + 0],
        [1 * CDEF_BSTRIDE + 0, 2 * CDEF_BSTRIDE - 1],
        [-1 * CDEF_BSTRIDE + 1, -2 * CDEF_BSTRIDE + 2],
        [0 * CDEF_BSTRIDE + 1, -1 * CDEF_BSTRIDE + 2],
        [0 * CDEF_BSTRIDE + 1, 0 * CDEF_BSTRIDE + 2],
        [0 * CDEF_BSTRIDE + 1, 1 * CDEF_BSTRIDE + 2],
        [1 * CDEF_BSTRIDE + 1, 2 * CDEF_BSTRIDE + 2],
        [1 * CDEF_BSTRIDE + 0, 2 * CDEF_BSTRIDE + 1],
        [1 * CDEF_BSTRIDE + 0, 2 * CDEF_BSTRIDE + 0],
        [1 * CDEF_BSTRIDE + 0, 2 * CDEF_BSTRIDE - 1],
        [-1 * CDEF_BSTRIDE + 1, -2 * CDEF_BSTRIDE + 2],
        [0 * CDEF_BSTRIDE + 1, -1 * CDEF_BSTRIDE + 2],
    ]);

/// `cdef_directions[i][j]`, for the SIMD kernels: `i` ranges over `-2..=9`,
/// corresponding to indices `0..12` in `CDEF_DIRECTIONS_PADDED`.
#[cfg(any(target_arch = "aarch64", target_arch = "x86_64"))]
#[inline(always)]
pub(crate) fn cdef_dir(i: i32, j: usize) -> i32 {
    CDEF_DIRECTIONS_PADDED.0[(i + 2) as usize][j]
}

pub static cdef_pri_taps: [[i32; 2]; 2] = [[4, 2], [3, 3]];
pub static cdef_sec_taps: [i32; 2] = [2, 1];

#[forbid(unsafe_code)]
mod core_impl {
    use core::mem::MaybeUninit;

    use crate::aom_dsp::aom_dsp_common::clamp;
    use crate::aom_ports::bitops::get_msb;
    use crate::types::*;

    use super::{cdef_pri_taps, cdef_sec_taps};

    pub(super) const CDEF_DIR_OFFSETS: [[(isize, isize); 2]; 12] = [
        [(1, 0), (2, 0)],
        [(1, 0), (2, -1)],
        [(-1, 1), (-2, 2)],
        [(0, 1), (-1, 2)],
        [(0, 1), (0, 2)],
        [(0, 1), (1, 2)],
        [(1, 1), (2, 2)],
        [(1, 0), (2, 1)],
        [(1, 0), (2, 0)],
        [(1, 0), (2, -1)],
        [(-1, 1), (-2, 2)],
        [(0, 1), (-1, 2)],
    ];

    #[inline]
    fn sign(i: i32) -> i32 {
        if i < 0 {
            -1
        } else {
            1
        }
    }

    #[inline]
    fn constrain(diff: i32, threshold: i32, damping: i32) -> i32 {
        if threshold == 0 {
            return 0;
        }
        let shift = (damping - get_msb(threshold as u32)).max(0);
        let adiff = diff.abs();
        sign(diff) * clamp(threshold - (adiff >> shift), 0, adiff)
    }

    #[inline]
    pub(super) fn cdef_find_dir_rows(rows: [&[u16; 8]; 8], coeff_shift: i32) -> (i32, i32) {
        const DIV_TABLE: [i32; 9] = [0, 840, 420, 280, 210, 168, 140, 120, 105];
        let mut cost = [0i32; 8];
        let mut partial = [[0i32; 15]; 8];

        for (i, row) in rows.iter().enumerate() {
            for (j, &px) in row.iter().enumerate() {
                let x = (i32::from(px) >> coeff_shift) - 128;
                partial[0][i + j] += x;
                partial[1][i + j / 2] += x;
                partial[2][i] += x;
                partial[3][3 + i - j / 2] += x;
                partial[4][7 + i - j] += x;
                partial[5][3 - i / 2 + j] += x;
                partial[6][j] += x;
                partial[7][i / 2 + j] += x;
            }
        }

        for i in 0..8 {
            cost[2] += partial[2][i] * partial[2][i];
            cost[6] += partial[6][i] * partial[6][i];
        }
        cost[2] *= DIV_TABLE[8];
        cost[6] *= DIV_TABLE[8];

        for i in 0..7 {
            cost[0] += (partial[0][i] * partial[0][i] + partial[0][14 - i] * partial[0][14 - i])
                * DIV_TABLE[i + 1];
            cost[4] += (partial[4][i] * partial[4][i] + partial[4][14 - i] * partial[4][14 - i])
                * DIV_TABLE[i + 1];
        }
        cost[0] += partial[0][7] * partial[0][7] * DIV_TABLE[8];
        cost[4] += partial[4][7] * partial[4][7] * DIV_TABLE[8];

        for i in (1..8).step_by(2) {
            for j in 0..5 {
                cost[i] += partial[i][3 + j] * partial[i][3 + j];
            }
            cost[i] *= DIV_TABLE[8];
            for j in 0..3 {
                cost[i] += (partial[i][j] * partial[i][j]
                    + partial[i][10 - j] * partial[i][10 - j])
                    * DIV_TABLE[2 * j + 2];
            }
        }

        let mut best_cost = 0i32;
        let mut best_dir = 0i32;
        for (i, &c) in cost.iter().enumerate() {
            if c > best_cost {
                best_cost = c;
                best_dir = i as i32;
            }
        }
        let var = (best_cost - cost[((best_dir + 4) & 7) as usize]) >> 10;
        (best_dir, var)
    }

    pub(super) trait CdefPixel: Copy {
        fn from_i16(v: i16) -> Self;
    }

    impl CdefPixel for u8 {
        #[inline(always)]
        fn from_i16(v: i16) -> Self {
            v as u8
        }
    }

    impl CdefPixel for u16 {
        #[inline(always)]
        fn from_i16(v: i16) -> Self {
            v as u16
        }
    }

    #[inline]
    pub(super) fn block_dims(p: [i32; 8], ds: i32) -> (usize, isize, isize, isize) {
        (
            p[6].max(0) as usize,
            p[7].max(0) as isize,
            ds as isize,
            CDEF_BSTRIDE as isize,
        )
    }

    #[inline]
    pub(super) fn cdef_filter_row_p<T: CdefPixel, const PRI: bool, const SEC: bool>(
        dst_row: &mut [MaybeUninit<T>],
        src_rows: [&[u16]; 5],
        p: [i32; 8],
    ) {
        cdef_filter_row::<T, PRI, SEC>(dst_row, src_rows, p[0], p[1], p[2], p[3], p[4], p[5]);
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn cdef_filter_row<T: CdefPixel, const ENABLE_PRI: bool, const ENABLE_SEC: bool>(
        dst_row: &mut [MaybeUninit<T>],
        src_rows: [&[u16]; 5],
        pri_strength: i32,
        sec_strength: i32,
        dir: i32,
        pri_damping: i32,
        sec_damping: i32,
        coeff_shift: i32,
    ) {
        let clipping_required = ENABLE_PRI && ENABLE_SEC;
        let pri_taps = cdef_pri_taps[((pri_strength >> coeff_shift) & 1) as usize];
        let sec_taps = cdef_sec_taps;
        let pri_off = CDEF_DIR_OFFSETS[(dir + 2) as usize];
        let sec1_off = CDEF_DIR_OFFSETS[(dir + 4) as usize];
        let sec2_off = CDEF_DIR_OFFSETS[dir as usize];

        let center_row = src_rows[2];
        let bw = dst_row.len();

        let p_plus = [
            (src_rows[(2 + pri_off[0].0) as usize], pri_off[0].1),
            (src_rows[(2 + pri_off[1].0) as usize], pri_off[1].1),
        ];
        let p_minus = [
            (src_rows[(2 - pri_off[0].0) as usize], -pri_off[0].1),
            (src_rows[(2 - pri_off[1].0) as usize], -pri_off[1].1),
        ];
        let s1_plus = [
            (src_rows[(2 + sec1_off[0].0) as usize], sec1_off[0].1),
            (src_rows[(2 + sec1_off[1].0) as usize], sec1_off[1].1),
        ];
        let s1_minus = [
            (src_rows[(2 - sec1_off[0].0) as usize], -sec1_off[0].1),
            (src_rows[(2 - sec1_off[1].0) as usize], -sec1_off[1].1),
        ];
        let s2_plus = [
            (src_rows[(2 + sec2_off[0].0) as usize], sec2_off[0].1),
            (src_rows[(2 + sec2_off[1].0) as usize], sec2_off[1].1),
        ];
        let s2_minus = [
            (src_rows[(2 - sec2_off[0].0) as usize], -sec2_off[0].1),
            (src_rows[(2 - sec2_off[1].0) as usize], -sec2_off[1].1),
        ];

        for (j, dst_px) in dst_row.iter_mut().enumerate().take(bw) {
            let cx = j as isize + 2;
            let x = center_row[cx as usize] as i16;
            let xi = i32::from(x);
            let mut sum: i16 = 0;
            let mut max = xi;
            let mut min = xi;

            for k in 0..2 {
                if ENABLE_PRI {
                    let p0 = p_plus[k].0[(cx + p_plus[k].1) as usize] as i16;
                    let p1 = p_minus[k].0[(cx + p_minus[k].1) as usize] as i16;
                    let p0i = i32::from(p0);
                    let p1i = i32::from(p1);
                    sum = (i32::from(sum)
                        + pri_taps[k] * constrain(p0i - xi, pri_strength, pri_damping))
                        as i16;
                    sum = (i32::from(sum)
                        + pri_taps[k] * constrain(p1i - xi, pri_strength, pri_damping))
                        as i16;
                    if clipping_required {
                        if p0i != CDEF_VERY_LARGE {
                            max = max.max(p0i);
                        }
                        if p1i != CDEF_VERY_LARGE {
                            max = max.max(p1i);
                        }
                        min = min.min(p0i).min(p1i);
                    }
                }
                if ENABLE_SEC {
                    let s0 = s1_plus[k].0[(cx + s1_plus[k].1) as usize] as i16;
                    let s1 = s1_minus[k].0[(cx + s1_minus[k].1) as usize] as i16;
                    let s2 = s2_plus[k].0[(cx + s2_plus[k].1) as usize] as i16;
                    let s3 = s2_minus[k].0[(cx + s2_minus[k].1) as usize] as i16;
                    let s0i = i32::from(s0);
                    let s1i = i32::from(s1);
                    let s2i = i32::from(s2);
                    let s3i = i32::from(s3);
                    if clipping_required {
                        if s0i != CDEF_VERY_LARGE {
                            max = max.max(s0i);
                        }
                        if s1i != CDEF_VERY_LARGE {
                            max = max.max(s1i);
                        }
                        if s2i != CDEF_VERY_LARGE {
                            max = max.max(s2i);
                        }
                        if s3i != CDEF_VERY_LARGE {
                            max = max.max(s3i);
                        }
                        min = min.min(s0i).min(s1i).min(s2i).min(s3i);
                    }
                    sum = (i32::from(sum)
                        + sec_taps[k] * constrain(s0i - xi, sec_strength, sec_damping))
                        as i16;
                    sum = (i32::from(sum)
                        + sec_taps[k] * constrain(s1i - xi, sec_strength, sec_damping))
                        as i16;
                    sum = (i32::from(sum)
                        + sec_taps[k] * constrain(s2i - xi, sec_strength, sec_damping))
                        as i16;
                    sum = (i32::from(sum)
                        + sec_taps[k] * constrain(s3i - xi, sec_strength, sec_damping))
                        as i16;
                }
            }

            let mut y = (xi + ((8 + i32::from(sum) - i32::from(sum < 0)) >> 4)) as i16;
            if clipping_required {
                y = clamp(i32::from(y), min, max) as i16;
            }
            dst_px.write(T::from_i16(y));
        }
    }

    #[inline]
    pub(super) fn cdef_copy_row<T: CdefPixel>(dst_row: &mut [MaybeUninit<T>], src_row: &[u16]) {
        for (dst_px, &src_px) in dst_row.iter_mut().zip(src_row) {
            dst_px.write(T::from_i16(src_px as i16));
        }
    }

    #[inline]
    pub(super) fn adjust_strength(strength: i32, var: i32) -> i32 {
        let i = if var >> 6 != 0 {
            get_msb((var >> 6) as u32).min(12)
        } else {
            0
        };
        if var != 0 {
            (strength * (4 + i) + 8) >> 4
        } else {
            0
        }
    }

    #[inline]
    pub(super) fn convert_chroma_directions(dlist: &[cdef_list], dir: &mut [[i32; 16]], xdec: i32) {
        const CONV422: [i32; 8] = [7, 0, 2, 4, 5, 6, 6, 6];
        const CONV440: [i32; 8] = [1, 2, 2, 2, 3, 4, 6, 0];
        let table = if xdec != 0 { &CONV422 } else { &CONV440 };
        for entry in dlist {
            let by = usize::from(entry.by);
            let bx = usize::from(entry.bx);
            dir[by][bx] = table[dir[by][bx] as usize];
        }
    }

    #[inline]
    pub(super) fn cdef_strength_index(pri_strength: i32, sec_strength: i32) -> usize {
        usize::from(sec_strength == 0) | (usize::from(pri_strength == 0) << 1)
    }

    #[inline]
    pub(super) fn copy_u16_to_uninit(src: &[u16], dst: &mut [MaybeUninit<u16>]) {
        for (d, &s) in dst.iter_mut().zip(src) {
            d.write(s);
        }
    }

    #[inline]
    pub(super) fn fill_rect_row(dst: &mut [MaybeUninit<u16>], x: u16) {
        dst.fill(MaybeUninit::new(x));
    }

    #[derive(Clone, Copy)]
    pub(super) struct FbParams {
        pub pri: i32,
        pub sec: i32,
        pub damp: i32,
        pub bw_l2: i32,
        pub bh_l2: i32,
        pub bw: usize,
        pub bh: usize,
        pub block_w: i32,
        pub block_h: i32,
    }

    impl FbParams {
        #[inline]
        pub(super) fn new(
            xdec: i32,
            ydec: i32,
            pli: i32,
            level: i32,
            sec_strength: i32,
            damping: i32,
            coeff_shift: i32,
        ) -> Self {
            let (bw_l2, bh_l2) = (3 - xdec, 3 - ydec);
            Self {
                pri: level << coeff_shift,
                sec: sec_strength << coeff_shift,
                damp: damping + coeff_shift - i32::from(pli != AOM_PLANE_Y),
                bw_l2,
                bh_l2,
                bw: 1usize << bw_l2,
                bh: 1usize << bh_l2,
                block_w: 8 >> xdec,
                block_h: 8 >> ydec,
            }
        }

        #[inline]
        pub(super) fn dir_pos(e: cdef_list) -> (usize, usize, isize) {
            let (by, bx) = (usize::from(e.by), usize::from(e.bx));
            (
                by,
                bx,
                (8 * by as isize) * CDEF_BSTRIDE as isize + 8 * bx as isize,
            )
        }

        #[inline]
        pub(super) fn block_offsets(
            &self,
            bi: usize,
            e: cdef_list,
            dstride: isize,
            packed: bool,
        ) -> (isize, isize) {
            let (by, bx) = (usize::from(e.by), usize::from(e.bx));
            let in_off =
                ((by << self.bh_l2) as isize) * CDEF_BSTRIDE as isize + (bx << self.bw_l2) as isize;
            let dst_off = if packed {
                (bi << (self.bw_l2 + self.bh_l2)) as isize
            } else {
                ((by << self.bh_l2) as isize) * dstride + (bx << self.bw_l2) as isize
            };
            (dst_off, in_off)
        }
    }

    pub(super) enum FbStep {
        Cp(isize, isize, usize),
        D2(isize, isize),
        D1(isize),
        Flt(isize, isize, i32, i32, i32, usize),
    }

    #[inline(always)]
    pub(super) fn run_filter_fb(
        cfg: [i32; 8],
        dl: &[cdef_list],
        is8: bool,
        dirinit: Option<&mut i32>,
        dir: &mut [[i32; 16]],
        var: &mut [[i32; 16]],
        mut exec: impl FnMut(FbStep, FbParams, &mut [i32; 4]),
    ) {
        let [ds, xdec, ydec, pli, level, sec, damp, cs] = cfg;
        let fp = FbParams::new(xdec, ydec, pli, level, sec, damp, cs);
        let has_di = dirinit.is_some();
        let mut out = [0i32; 4];
        if has_di && fp.pri == 0 && fp.sec == 0 {
            for (bi, &e) in dl.iter().enumerate() {
                let (bd, bs) = fp.block_offsets(bi, e, ds as isize, true);
                for iy in 0..fp.bh {
                    exec(
                        FbStep::Cp(
                            bd + (iy << fp.bw_l2) as isize,
                            bs + iy as isize * CDEF_BSTRIDE as isize,
                            fp.bw,
                        ),
                        fp,
                        &mut out,
                    );
                }
            }
            return;
        }
        let di0 = dirinit.as_deref().is_none_or(|&v| v == 0);
        let ran_dir = pli == 0 && (!has_di || di0);
        if ran_dir {
            let mut bi = 0usize;
            while bi + 1 < dl.len() {
                let ((y1, x1, p1), (y2, x2, p2)) =
                    (FbParams::dir_pos(dl[bi]), FbParams::dir_pos(dl[bi + 1]));
                exec(FbStep::D2(p1, p2), fp, &mut out);
                let [v1, v2, d1, d2] = out;
                (var[y1][x1], var[y2][x2], dir[y1][x1], dir[y2][x2]) = (v1, v2, d1, d2);
                bi += 2;
            }
            if bi < dl.len() {
                let (y1, x1, p1) = FbParams::dir_pos(dl[bi]);
                exec(FbStep::D1(p1), fp, &mut out);
                (var[y1][x1], dir[y1][x1]) = (out[0], out[2]);
            }
            if let Some(di) = dirinit {
                *di = 1;
            }
        }
        if pli == 1 && xdec != ydec && !dl.is_empty() {
            convert_chroma_directions(dl, dir, xdec);
        }
        let packed = !is8 && has_di;
        let out_s = if packed { 1 << fp.bw_l2 } else { ds };
        for (bi, &e) in dl.iter().enumerate() {
            let (by, bx) = (usize::from(e.by), usize::from(e.bx));
            let t = if pli != 0 {
                fp.pri
            } else {
                adjust_strength(fp.pri, var[by][bx])
            };
            let (doff, ioff) = fp.block_offsets(bi, e, ds as isize, packed);
            let bdir = if fp.pri != 0 { dir[by][bx] } else { 0 };
            exec(
                FbStep::Flt(doff, ioff, out_s, t, bdir, cdef_strength_index(t, fp.sec)),
                fp,
                &mut out,
            );
        }
    }
}

type CdefFilterFn = unsafe extern "C-unwind" fn(
    *mut c_void,
    i32,
    *const u16,
    i32,
    i32,
    i32,
    i32,
    i32,
    i32,
    i32,
    i32,
);
type CdefFindDirFn = unsafe extern "C-unwind" fn(*const u16, i32, *mut i32, i32) -> i32;
type CdefFindDirDualFn = unsafe extern "C-unwind" fn(
    *const u16,
    *const u16,
    i32,
    *mut i32,
    *mut i32,
    i32,
    *mut i32,
    *mut i32,
);

#[inline]
fn select_cdef_rtcd(is8: bool) -> ([CdefFilterFn; 4], CdefFindDirFn, CdefFindDirDualFn) {
    let fns = if is8 {
        [
            cdef_filter_8_0.expect("non-null"),
            cdef_filter_8_1.expect("non-null"),
            cdef_filter_8_2.expect("non-null"),
            cdef_filter_8_3.expect("non-null"),
        ]
    } else {
        [
            cdef_filter_16_0.expect("non-null"),
            cdef_filter_16_1.expect("non-null"),
            cdef_filter_16_2.expect("non-null"),
            cdef_filter_16_3.expect("non-null"),
        ]
    };
    (
        fns,
        cdef_find_dir.expect("non-null"),
        cdef_find_dir_dual.expect("non-null"),
    )
}

// SAFETY: caller guarantees `img` is aligned for `u16` and points to 8 readable
// initialized rows of 8 `u16` samples at element stride `stride`, and `var` is
// valid and aligned for writing an `i32` (possibly uninitialized).
pub unsafe extern "C-unwind" fn cdef_find_dir_c(
    img: *const u16,
    st: i32,
    var: *mut i32,
    cs: i32,
) -> i32 {
    let rows = core::array::from_fn(|i| &*img.offset(i as isize * st as isize).cast());
    let (dir, v) = core_impl::cdef_find_dir_rows(rows, cs);
    var.write(v);
    dir
}

// SAFETY: caller guarantees `img1` and `img2` each point to 8 readable
// initialized rows of 8 `u16` samples at element stride `stride`, and `var1`,
// `var2`, `out1`, `out2` are valid aligned pointers for writing `i32`.
pub unsafe extern "C-unwind" fn cdef_find_dir_dual_c(
    img1: *const u16,
    img2: *const u16,
    stride: i32,
    var1: *mut i32,
    var2: *mut i32,
    cs: i32,
    out1: *mut i32,
    out2: *mut i32,
) {
    out1.write(cdef_find_dir_c(img1, stride, var1, cs));
    out2.write(cdef_find_dir_c(img2, stride, var2, cs));
}

// SAFETY: caller guarantees `dst` is aligned for `T` and points to `p[7]`
// writable rows of `p[6]` `T` elements at `dstride` (not aliasing `in_0`),
// `in_0` covers `p[7] x p[6]` `u16` at `CDEF_BSTRIDE` (plus 2-pixel border on
// all sides when `PRI || SEC`), and `p[2]` (`dir`) is in `0..8` when `PRI || SEC`.
#[inline(always)]
unsafe fn cdef_filter_block_raw<T: core_impl::CdefPixel, const PRI: bool, const SEC: bool>(
    dst: *mut T,
    ds: i32,
    in_0: *const u16,
    p: [i32; 8],
) {
    let (bw, bh, d, s) = core_impl::block_dims(p, ds);
    for i in 0..bh {
        let dr = srm(dst.offset(i * d).cast(), bw);
        if !PRI && !SEC {
            core_impl::cdef_copy_row::<T>(dr, sr(in_0.offset(i * s), bw));
        } else {
            let r = core::array::from_fn(|k| sr(in_0.offset((i + k as isize - 2) * s - 2), bw + 4));
            core_impl::cdef_filter_row_p::<T, PRI, SEC>(dr, r, p);
        }
    }
}

// SAFETY: caller guarantees `d` has `bh` writable rows of `bw` `u8` at `ds`,
// `s` has a 2-pixel padded `u16` neighborhood at `CDEF_BSTRIDE` not aliasing `d`, and `dir` in `0..8`.
pub unsafe extern "C-unwind" fn cdef_filter_8_0_c(
    d: *mut core::ffi::c_void,
    ds: i32,
    s: *const u16,
    ps: i32,
    ss: i32,
    dir: i32,
    pd: i32,
    sd: i32,
    cs: i32,
    bw: i32,
    bh: i32,
) {
    cdef_filter_block_raw::<u8, true, true>(d.cast(), ds, s, [ps, ss, dir, pd, sd, cs, bw, bh]);
}

// SAFETY: caller guarantees `d` has `bh` writable rows of `bw` `u8` at `ds`,
// `s` has a 2-pixel padded `u16` neighborhood at `CDEF_BSTRIDE` not aliasing `d`, and `dir` in `0..8`.
pub unsafe extern "C-unwind" fn cdef_filter_8_1_c(
    d: *mut core::ffi::c_void,
    ds: i32,
    s: *const u16,
    ps: i32,
    ss: i32,
    dir: i32,
    pd: i32,
    sd: i32,
    cs: i32,
    bw: i32,
    bh: i32,
) {
    cdef_filter_block_raw::<u8, true, false>(d.cast(), ds, s, [ps, ss, dir, pd, sd, cs, bw, bh]);
}

// SAFETY: caller guarantees `d` has `bh` writable rows of `bw` `u8` at `ds`,
// `s` has a 2-pixel padded `u16` neighborhood at `CDEF_BSTRIDE` not aliasing `d`, and `dir` in `0..8`.
pub unsafe extern "C-unwind" fn cdef_filter_8_2_c(
    d: *mut core::ffi::c_void,
    ds: i32,
    s: *const u16,
    ps: i32,
    ss: i32,
    dir: i32,
    pd: i32,
    sd: i32,
    cs: i32,
    bw: i32,
    bh: i32,
) {
    cdef_filter_block_raw::<u8, false, true>(d.cast(), ds, s, [ps, ss, dir, pd, sd, cs, bw, bh]);
}

// SAFETY: caller guarantees `d` has `bh` writable rows of `bw` `u8` at `ds`,
// and `s` has `bh` readable `u16` rows of `bw` at `CDEF_BSTRIDE` not aliasing `d`.
pub unsafe extern "C-unwind" fn cdef_filter_8_3_c(
    d: *mut core::ffi::c_void,
    ds: i32,
    s: *const u16,
    ps: i32,
    ss: i32,
    dir: i32,
    pd: i32,
    sd: i32,
    cs: i32,
    bw: i32,
    bh: i32,
) {
    cdef_filter_block_raw::<u8, false, false>(d.cast(), ds, s, [ps, ss, dir, pd, sd, cs, bw, bh]);
}

// SAFETY: caller guarantees `d` is aligned for `u16` with `bh x bw` writable at `ds`,
// `s` has a 2-pixel padded `u16` neighborhood at `CDEF_BSTRIDE` not aliasing `d`, and `dir` in `0..8`.
pub unsafe extern "C-unwind" fn cdef_filter_16_0_c(
    d: *mut core::ffi::c_void,
    ds: i32,
    s: *const u16,
    ps: i32,
    ss: i32,
    dir: i32,
    pd: i32,
    sd: i32,
    cs: i32,
    bw: i32,
    bh: i32,
) {
    cdef_filter_block_raw::<u16, true, true>(d.cast(), ds, s, [ps, ss, dir, pd, sd, cs, bw, bh]);
}

// SAFETY: caller guarantees `d` is aligned for `u16` with `bh x bw` writable at `ds`,
// `s` has a 2-pixel padded `u16` neighborhood at `CDEF_BSTRIDE` not aliasing `d`, and `dir` in `0..8`.
pub unsafe extern "C-unwind" fn cdef_filter_16_1_c(
    d: *mut core::ffi::c_void,
    ds: i32,
    s: *const u16,
    ps: i32,
    ss: i32,
    dir: i32,
    pd: i32,
    sd: i32,
    cs: i32,
    bw: i32,
    bh: i32,
) {
    cdef_filter_block_raw::<u16, true, false>(d.cast(), ds, s, [ps, ss, dir, pd, sd, cs, bw, bh]);
}

// SAFETY: caller guarantees `d` is aligned for `u16` with `bh x bw` writable at `ds`,
// `s` has a 2-pixel padded `u16` neighborhood at `CDEF_BSTRIDE` not aliasing `d`, and `dir` in `0..8`.
pub unsafe extern "C-unwind" fn cdef_filter_16_2_c(
    d: *mut core::ffi::c_void,
    ds: i32,
    s: *const u16,
    ps: i32,
    ss: i32,
    dir: i32,
    pd: i32,
    sd: i32,
    cs: i32,
    bw: i32,
    bh: i32,
) {
    cdef_filter_block_raw::<u16, false, true>(d.cast(), ds, s, [ps, ss, dir, pd, sd, cs, bw, bh]);
}

// SAFETY: caller guarantees `d` is aligned for `u16` with `bh x bw` writable at `ds`,
// and `s` has `bh` readable `u16` rows of `bw` at `CDEF_BSTRIDE` not aliasing `d`.
pub unsafe extern "C-unwind" fn cdef_filter_16_3_c(
    d: *mut core::ffi::c_void,
    ds: i32,
    s: *const u16,
    ps: i32,
    ss: i32,
    dir: i32,
    pd: i32,
    sd: i32,
    cs: i32,
    bw: i32,
    bh: i32,
) {
    cdef_filter_block_raw::<u16, false, false>(d.cast(), ds, s, [ps, ss, dir, pd, sd, cs, bw, bh]);
}

#[inline(always)]
fn fb_dst(is8: bool, d8: *mut u8, d16: *mut u16, o: isize) -> *mut c_void {
    if is8 {
        d8.wrapping_offset(o).cast()
    } else {
        d16.wrapping_offset(o).cast()
    }
}

// SAFETY: caller guarantees `dlist` points to `cnt` valid `cdef_list` entries
// with `by, bx < 16`, `dir` and `var` point to `[[i32; 16]; 16]` grids,
// `dirinit` is null or valid for read/write, `in_0` is 16-byte aligned for SIMD
// and covers the padded CDEF input at `CDEF_BSTRIDE`, exactly one of `dst8` or
// `dst16` is non-null and covers all listed blocks, and CDEF RTCD is initialized.
pub unsafe extern "C-unwind" fn av1_cdef_filter_fb(
    d8: *mut u8,
    d16: *mut u16,
    ds: i32,
    in0: *const u16,
    xdec: i32,
    ydec: i32,
    dir: *mut [i32; 16],
    di: *mut i32,
    var: *mut [i32; 16],
    pli: i32,
    dl: *mut cdef_list,
    cnt: i32,
    lv: i32,
    sec: i32,
    dm: i32,
    cs: i32,
) {
    use core_impl::FbStep as S;
    let (is8, (fns, fd, fdd)) = (!d8.is_null(), select_cdef_rtcd(!d8.is_null()));
    let dls = (cnt > 0).then(|| sr(dl, cnt as usize)).unwrap_or(&[]);
    let (dip, d, v) = (
        (!di.is_null()).then(|| &mut *di),
        srm(dir, 16),
        srm(var, 16),
    );
    let cfg = [ds, xdec, ydec, pli, lv, sec, dm, cs];
    core_impl::run_filter_fb(cfg, dls, is8, dip, d, v, |st, fp, o| match st {
        S::Cp(a, s, n) => cpy(in0.offset(s), d16.offset(a), n),
        S::D2(a, b) => {
            let ([p1, p2], [v1, v2, d1, d2]) = ([in0.offset(a), in0.offset(b)], o.each_mut());
            fdd(p1, p2, CDEF_BSTRIDE, v1, v2, cs, d1, d2);
        }
        S::D1(a) => o[2] = fd(in0.offset(a), CDEF_BSTRIDE, &raw mut o[0], cs),
        S::Flt(df, io, os, t, bd, fi) => {
            let (dp, ip) = (fb_dst(is8, d8, d16, df), in0.offset(io));
            let (s, m, w, h) = (fp.sec, fp.damp, fp.block_w, fp.block_h);
            fns[fi](dp, os, ip, t, s, bd, m, m, cs, w, h);
        }
    });
}

// SAFETY: caller guarantees `dst` is aligned for `u16` and, when `v > 0 && h >
// 0`, points to `v` writable (possibly uninitialized) rows of `h` `u16`
// elements at element stride `dstride`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn fill_rect(dst: *mut u16, ds: i32, v: i32, h: i32, x: u16) {
    for i in 0..if h > 0 { v.max(0) as isize } else { 0 } {
        core_impl::fill_rect_row(srm(dst.offset(i * ds as isize).cast(), h as usize), x);
    }
}

#[cfg(test)]
mod tests {
    use core::mem::MaybeUninit;

    use super::*;
    use crate::av1::common::av1_rtcd::av1_rtcd;

    fn init_cdef_rtcd_for_test() {
        av1_rtcd();
    }

    #[cfg(any(target_arch = "aarch64", target_arch = "x86_64"))]
    #[test]
    fn cdef_dir_matches_offsets_and_wraps() {
        for d in -2..=9 {
            for k in 0..2 {
                let (dy, dx) = core_impl::CDEF_DIR_OFFSETS[(d + 2) as usize][k];
                assert_eq!(cdef_dir(d, k), (dy * CDEF_BSTRIDE as isize + dx) as i32);
            }
        }
        for d in -2..0 {
            for k in 0..2 {
                assert_eq!(cdef_dir(d, k), cdef_dir(d + 8, k));
            }
        }
        for d in 8..10 {
            for k in 0..2 {
                assert_eq!(cdef_dir(d, k), cdef_dir(d - 8, k));
            }
        }
    }

    #[test]
    fn cdef_find_dir_and_dual_detect_orientations_and_negative_stride() {
        init_cdef_rtcd_for_test();
        const STRIDE: usize = 16;
        let mut horiz = [0u16; 8 * STRIDE];
        let mut vert = [0u16; 8 * STRIDE];
        for r in 0..8 {
            for c in 0..8 {
                horiz[r * STRIDE + c] = if r % 2 == 0 { 200 } else { 40 };
                vert[r * STRIDE + c] = if c % 2 == 0 { 200 } else { 40 };
            }
        }
        let mut horiz_rev = [0u16; 8 * STRIDE];
        for r in 0..8 {
            horiz_rev[(7 - r) * STRIDE..(7 - r) * STRIDE + 8]
                .copy_from_slice(&horiz[r * STRIDE..r * STRIDE + 8]);
        }

        let mut var_h = 0;
        let mut var_h_neg = 0;
        let mut var_v = 0;
        let mut dual_var1 = 0;
        let mut dual_var2 = 0;
        let mut dual_dir1 = 0;
        let mut dual_dir2 = 0;
        // SAFETY: `horiz`, `vert`, and `horiz_rev` each contain 8 rows of 8 initialized `u16`
        // samples at stride `STRIDE`; negative stride starts at row 7.
        let (dir_h, dir_h_neg, dir_v) = unsafe {
            let dh = cdef_find_dir_c(horiz.as_ptr(), STRIDE as i32, &raw mut var_h, 0);
            let dh_neg = cdef_find_dir_c(
                horiz_rev.as_ptr().add(7 * STRIDE),
                -(STRIDE as i32),
                &raw mut var_h_neg,
                0,
            );
            let dv = cdef_find_dir_c(vert.as_ptr(), STRIDE as i32, &raw mut var_v, 0);
            cdef_find_dir_dual.expect("rtcd initialized")(
                horiz.as_ptr(),
                vert.as_ptr(),
                STRIDE as i32,
                &raw mut dual_var1,
                &raw mut dual_var2,
                0,
                &raw mut dual_dir1,
                &raw mut dual_dir2,
            );
            (dh, dh_neg, dv)
        };
        assert_eq!(dir_h, 2);
        assert_eq!(dir_h_neg, dir_h);
        assert_eq!(var_h_neg, var_h);
        assert_eq!(dir_v, 6);
        assert_eq!((dual_dir1, dual_var1), (dir_h, var_h));
        assert_eq!((dual_dir2, dual_var2), (dir_v, var_v));
    }

    #[test]
    fn cdef_filter_8_and_16_variants_handle_uninit_and_negative_stride() {
        let mut padded = [CDEF_VERY_LARGE as u16; (8 + 4) * CDEF_BSTRIDE as usize];
        for r in 0..8usize {
            for c in 0..8usize {
                let idx = (r + 2) * CDEF_BSTRIDE as usize + (c + 2);
                padded[idx] = ((r * 19 + c * 11 + 50) & 0xff) as u16;
            }
        }
        // SAFETY: `padded` has a 2-pixel border on all sides at stride `CDEF_BSTRIDE`.
        let in_ptr = unsafe { padded.as_ptr().add(2 * CDEF_BSTRIDE as usize + 2) };

        const DSTRIDE: usize = 16;
        let strengths = [(12, 4), (12, 0), (0, 4), (0, 0)];
        for (idx, &(pri, sec)) in strengths.iter().enumerate() {
            let mut pos_out = [MaybeUninit::<u8>::uninit(); 8 * DSTRIDE];
            let mut neg_out = [MaybeUninit::<u8>::uninit(); 8 * DSTRIDE];
            // SAFETY: both output arrays have 8 rows of 8 writable `u8` at stride `DSTRIDE`;
            // negative stride starts at row 7.
            unsafe {
                let run = |dst: *mut u8, stride: i32| {
                    let p = [pri, sec, idx as i32, 5, 5, 0, 8, 8];
                    match idx {
                        0 => cdef_filter_block_raw::<u8, true, true>(dst, stride, in_ptr, p),
                        1 => cdef_filter_block_raw::<u8, true, false>(dst, stride, in_ptr, p),
                        2 => cdef_filter_block_raw::<u8, false, true>(dst, stride, in_ptr, p),
                        _ => cdef_filter_block_raw::<u8, false, false>(dst, stride, in_ptr, p),
                    }
                };
                run(pos_out.as_mut_ptr().cast(), DSTRIDE as i32);
                run(
                    neg_out.as_mut_ptr().add(7 * DSTRIDE).cast(),
                    -(DSTRIDE as i32),
                );
            }
            for r in 0..8 {
                for c in 0..8 {
                    // SAFETY: `cdef_filter_block_raw` initializes every `(r, c)` in `0..8 x 0..8`.
                    let p = unsafe { pos_out[r * DSTRIDE + c].assume_init() };
                    let n = unsafe { neg_out[(7 - r) * DSTRIDE + c].assume_init() };
                    assert_eq!(p, n, "variant={idx} r={r} c={c}");
                    if idx == 3 {
                        assert_eq!(p, ((r * 19 + c * 11 + 50) & 0xff) as u8);
                    }
                }
            }
        }

        // High-bitdepth 10-bit and 12-bit variants.
        for coeff_shift in [2, 4] {
            for r in 0..8usize {
                for c in 0..8usize {
                    let idx = (r + 2) * CDEF_BSTRIDE as usize + (c + 2);
                    padded[idx] = (((r * 19 + c * 11 + 50) & 0xff) as u16) << coeff_shift;
                }
            }
            // SAFETY: re-derive `in_ptr` after mutating `padded` to preserve pointer provenance.
            let in_ptr = unsafe { padded.as_ptr().add(2 * CDEF_BSTRIDE as usize + 2) };
            for (idx, &(pri, sec)) in strengths.iter().enumerate() {
                let mut pos_out = [MaybeUninit::<u16>::uninit(); 8 * DSTRIDE];
                let mut neg_out = [MaybeUninit::<u16>::uninit(); 8 * DSTRIDE];
                let ps = pri << coeff_shift;
                let ss = sec << coeff_shift;
                let damp = 5 + coeff_shift;
                // SAFETY: both output arrays have 8 rows of 8 writable `u16` at stride `DSTRIDE`.
                unsafe {
                    let run = |dst: *mut u16, stride: i32| {
                        let p = [ps, ss, idx as i32, damp, damp, coeff_shift, 8, 8];
                        match idx {
                            0 => cdef_filter_block_raw::<u16, true, true>(dst, stride, in_ptr, p),
                            1 => cdef_filter_block_raw::<u16, true, false>(dst, stride, in_ptr, p),
                            2 => cdef_filter_block_raw::<u16, false, true>(dst, stride, in_ptr, p),
                            _ => cdef_filter_block_raw::<u16, false, false>(dst, stride, in_ptr, p),
                        }
                    };
                    run(pos_out.as_mut_ptr().cast(), DSTRIDE as i32);
                    run(
                        neg_out.as_mut_ptr().add(7 * DSTRIDE).cast(),
                        -(DSTRIDE as i32),
                    );
                }
                for r in 0..8 {
                    for c in 0..8 {
                        // SAFETY: `cdef_filter_block_raw` initializes every `(r, c)` in `0..8 x 0..8`.
                        let p = unsafe { pos_out[r * DSTRIDE + c].assume_init() };
                        let n = unsafe { neg_out[(7 - r) * DSTRIDE + c].assume_init() };
                        assert_eq!(p, n, "shift={coeff_shift} variant={idx} r={r} c={c}");
                    }
                }
            }
        }
    }

    #[test]
    fn fill_rect_handles_positive_and_negative_stride() {
        let mut pos = [MaybeUninit::<u16>::uninit(); 4 * 8];
        let mut neg = [MaybeUninit::<u16>::uninit(); 4 * 8];
        // SAFETY: `pos` and `neg` cover 4 rows of 6 `u16` at stride +/-8.
        unsafe {
            fill_rect(pos.as_mut_ptr().cast(), 8, 4, 6, CDEF_VERY_LARGE as u16);
            fill_rect(
                neg.as_mut_ptr().add(3 * 8).cast(),
                -8,
                4,
                6,
                CDEF_VERY_LARGE as u16,
            );
        }
        for r in 0..4 {
            for c in 0..6 {
                // SAFETY: initialized by `fill_rect`.
                assert_eq!(
                    unsafe { pos[r * 8 + c].assume_init() },
                    CDEF_VERY_LARGE as u16
                );
                assert_eq!(
                    unsafe { neg[r * 8 + c].assume_init() },
                    CDEF_VERY_LARGE as u16
                );
            }
        }
    }

    #[test]
    fn cdef_filter_fb_same_row_dual_blocks_no_aliasing() {
        init_cdef_rtcd_for_test();
        let mut padded =
            crate::platform::Aligned32([CDEF_VERY_LARGE as u16; (8 + 4) * CDEF_BSTRIDE as usize]);
        let hborder = CDEF_HBORDER as usize;
        let vborder = CDEF_VBORDER as usize;
        for r in 0..8usize {
            for c in 0..16usize {
                let idx = (r + vborder) * CDEF_BSTRIDE as usize + (c + hborder);
                padded.0[idx] = if c < 8 {
                    if r % 2 == 0 {
                        200
                    } else {
                        40
                    }
                } else if c % 2 == 0 {
                    200
                } else {
                    40
                };
            }
        }
        let mut dir = [[0i32; 16]; 16];
        let mut var = [[0i32; 16]; 16];
        let mut dlist = [cdef_list { by: 0, bx: 0 }, cdef_list { by: 0, bx: 1 }];
        const DSTRIDE: usize = 32;
        let mut dst8 = crate::platform::Aligned32([MaybeUninit::<u8>::uninit(); 8 * DSTRIDE]);
        // SAFETY: `padded.0` is 32-byte aligned and offset by `CDEF_VBORDER * CDEF_BSTRIDE +
        // CDEF_HBORDER` (16-byte aligned for AVX2 `_mm_load_si128`) around the 8x16 region at
        // stride `CDEF_BSTRIDE`, `dst8.0` covers 8x16 writable `u8` at `DSTRIDE`, `dir`/`var` are
        // 16x16 grids, and CDEF RTCD pointers are initialized.
        unsafe {
            av1_cdef_filter_fb(
                dst8.0.as_mut_ptr().cast(),
                core::ptr::null_mut(),
                DSTRIDE as i32,
                padded
                    .0
                    .as_ptr()
                    .add(vborder * CDEF_BSTRIDE as usize + hborder),
                0,
                0,
                dir.as_mut_ptr(),
                core::ptr::null_mut(),
                var.as_mut_ptr(),
                AOM_PLANE_Y,
                dlist.as_mut_ptr(),
                2,
                8,
                2,
                5,
                0,
            );
        }
        assert_eq!(dir[0][0], 2);
        assert_eq!(dir[0][1], 6);
        assert!(var[0][0] > 0);
        assert!(var[0][1] > 0);
        for r in 0..8 {
            for c in 0..16 {
                // SAFETY: both `(0, 0)` and `(0, 1)` 8x8 blocks were written by `av1_cdef_filter_fb`.
                let _ = unsafe { dst8.0[r * DSTRIDE + c].assume_init() };
            }
        }
    }
}
