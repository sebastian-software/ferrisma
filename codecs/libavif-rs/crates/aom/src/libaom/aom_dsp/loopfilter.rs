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

// Ported from upstream/aom/aom_dsp/loopfilter.c.

use crate::aom_dsp::aom_dsp_common::clamp;

trait LpfPixel: Copy + Default {
    fn to_i32(self) -> i32;
    fn to_signed_i32(self) -> i32;
    fn from_i32(v: i32) -> Self;
}

impl LpfPixel for u8 {
    #[inline]
    fn to_i32(self) -> i32 {
        i32::from(self)
    }
    #[inline]
    fn to_signed_i32(self) -> i32 {
        i32::from(self)
    }
    #[inline]
    fn from_i32(v: i32) -> Self {
        v as u8
    }
}

impl LpfPixel for u16 {
    #[inline]
    fn to_i32(self) -> i32 {
        i32::from(self)
    }
    #[inline]
    fn to_signed_i32(self) -> i32 {
        i32::from(self as i16)
    }
    #[inline]
    fn from_i32(v: i32) -> Self {
        v as u16
    }
}

#[inline]
fn signed_char_clamp(t: i32, bd: i32) -> i16 {
    match bd {
        10 => clamp(t, -128 * 4, 128 * 4 - 1) as i16,
        12 => clamp(t, -128 * 16, 128 * 16 - 1) as i16,
        _ => clamp(t, -128, 128 - 1) as i16,
    }
}

#[inline]
fn filter_mask2<T: LpfPixel>(limit: u8, blimit: u8, s: &[T; 4], bd: i32) -> bool {
    let shift = bd - 8;
    let lim = i32::from(limit) << shift;
    let blim = i32::from(blimit) << shift;
    let [p1, p0, q0, q1] = [s[0].to_i32(), s[1].to_i32(), s[2].to_i32(), s[3].to_i32()];
    (p1 - p0).abs() <= lim
        && (q1 - q0).abs() <= lim
        && (p0 - q0).abs() * 2 + (p1 - q1).abs() / 2 <= blim
}

#[inline]
fn filter_mask3_chroma<T: LpfPixel>(limit: u8, blimit: u8, s: &[T; 6], bd: i32) -> bool {
    let shift = bd - 8;
    let lim = i32::from(limit) << shift;
    let blim = i32::from(blimit) << shift;
    let [p2, p1, p0, q0, q1, q2] = [
        s[0].to_i32(),
        s[1].to_i32(),
        s[2].to_i32(),
        s[3].to_i32(),
        s[4].to_i32(),
        s[5].to_i32(),
    ];
    (p2 - p1).abs() <= lim
        && (p1 - p0).abs() <= lim
        && (q1 - q0).abs() <= lim
        && (q2 - q1).abs() <= lim
        && (p0 - q0).abs() * 2 + (p1 - q1).abs() / 2 <= blim
}

#[inline]
fn filter_mask<T: LpfPixel>(limit: u8, blimit: u8, s: &[T; 8], bd: i32) -> bool {
    let shift = bd - 8;
    let lim = i32::from(limit) << shift;
    let blim = i32::from(blimit) << shift;
    let [p3, p2, p1, p0, q0, q1, q2, q3] = [
        s[0].to_i32(),
        s[1].to_i32(),
        s[2].to_i32(),
        s[3].to_i32(),
        s[4].to_i32(),
        s[5].to_i32(),
        s[6].to_i32(),
        s[7].to_i32(),
    ];
    (p3 - p2).abs() <= lim
        && (p2 - p1).abs() <= lim
        && (p1 - p0).abs() <= lim
        && (q1 - q0).abs() <= lim
        && (q2 - q1).abs() <= lim
        && (q3 - q2).abs() <= lim
        && (p0 - q0).abs() * 2 + (p1 - q1).abs() / 2 <= blim
}

#[inline]
fn flat_mask3_chroma<T: LpfPixel>(thresh: u8, s: &[T; 6], bd: i32) -> bool {
    let thresh = i32::from(thresh) << (bd - 8);
    let [p2, p1, p0, q0, q1, q2] = [
        s[0].to_i32(),
        s[1].to_i32(),
        s[2].to_i32(),
        s[3].to_i32(),
        s[4].to_i32(),
        s[5].to_i32(),
    ];
    (p1 - p0).abs() <= thresh
        && (q1 - q0).abs() <= thresh
        && (p2 - p0).abs() <= thresh
        && (q2 - q0).abs() <= thresh
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn flat_mask4<T: LpfPixel>(
    thresh: u8,
    p3: T,
    p2: T,
    p1: T,
    p0: T,
    q0: T,
    q1: T,
    q2: T,
    q3: T,
    bd: i32,
) -> bool {
    let thresh = i32::from(thresh) << (bd - 8);
    let [p3, p2, p1, p0, q0, q1, q2, q3] = [
        p3.to_i32(),
        p2.to_i32(),
        p1.to_i32(),
        p0.to_i32(),
        q0.to_i32(),
        q1.to_i32(),
        q2.to_i32(),
        q3.to_i32(),
    ];
    (p1 - p0).abs() <= thresh
        && (q1 - q0).abs() <= thresh
        && (p2 - p0).abs() <= thresh
        && (q2 - q0).abs() <= thresh
        && (p3 - p0).abs() <= thresh
        && (q3 - q0).abs() <= thresh
}

#[inline]
fn hev_mask<T: LpfPixel>(thresh: u8, p1: T, p0: T, q0: T, q1: T, bd: i32) -> bool {
    let thresh = i32::from(thresh) << (bd - 8);
    (p1.to_i32() - p0.to_i32()).abs() > thresh || (q1.to_i32() - q0.to_i32()).abs() > thresh
}

#[inline]
fn filter4_inner<T: LpfPixel>(mask: bool, thresh: u8, s: &mut [T; 4], bd: i32) {
    let shift = bd - 8;
    let half = 0x80 << shift;
    let [op1, op0, oq0, oq1] = *s;
    let ps1 = (op1.to_signed_i32() - half) as i16;
    let ps0 = (op0.to_signed_i32() - half) as i16;
    let qs0 = (oq0.to_signed_i32() - half) as i16;
    let qs1 = (oq1.to_signed_i32() - half) as i16;
    let hev = hev_mask(thresh, op1, op0, oq0, oq1, bd);
    let mut filter = if hev {
        signed_char_clamp(i32::from(ps1) - i32::from(qs1), bd)
    } else {
        0
    };
    filter = if mask {
        signed_char_clamp(
            i32::from(filter) + 3 * (i32::from(qs0) - i32::from(ps0)),
            bd,
        )
    } else {
        0
    };
    let filter1 = signed_char_clamp(i32::from(filter) + 4, bd) >> 3;
    let filter2 = signed_char_clamp(i32::from(filter) + 3, bd) >> 3;
    s[2] =
        T::from_i32(i32::from(signed_char_clamp(i32::from(qs0) - i32::from(filter1), bd)) + half);
    s[1] =
        T::from_i32(i32::from(signed_char_clamp(i32::from(ps0) + i32::from(filter2), bd)) + half);
    let filter_outer = if hev {
        0
    } else {
        (i32::from(filter1) + 1) >> 1
    };
    s[3] = T::from_i32(i32::from(signed_char_clamp(i32::from(qs1) - filter_outer, bd)) + half);
    s[0] = T::from_i32(i32::from(signed_char_clamp(i32::from(ps1) + filter_outer, bd)) + half);
}

#[inline]
fn filter6_inner<T: LpfPixel>(mask: bool, thresh: u8, flat: bool, s: &mut [T; 6], bd: i32) {
    if flat && mask {
        let [p2, p1, p0, q0, q1, q2] = [
            s[0].to_i32(),
            s[1].to_i32(),
            s[2].to_i32(),
            s[3].to_i32(),
            s[4].to_i32(),
            s[5].to_i32(),
        ];
        s[1] = T::from_i32((p2 * 3 + p1 * 2 + p0 * 2 + q0 + 4) >> 3);
        s[2] = T::from_i32((p2 + p1 * 2 + p0 * 2 + q0 * 2 + q1 + 4) >> 3);
        s[3] = T::from_i32((p1 + p0 * 2 + q0 * 2 + q1 * 2 + q2 + 4) >> 3);
        s[4] = T::from_i32((p0 + q0 * 2 + q1 * 2 + q2 * 3 + 4) >> 3);
    } else {
        filter4_inner(mask, thresh, (&mut s[1..5]).try_into().unwrap(), bd);
    }
}

#[inline]
fn filter8_inner<T: LpfPixel>(mask: bool, thresh: u8, flat: bool, s: &mut [T; 8], bd: i32) {
    if flat && mask {
        let [p3, p2, p1, p0, q0, q1, q2, q3] = [
            s[0].to_i32(),
            s[1].to_i32(),
            s[2].to_i32(),
            s[3].to_i32(),
            s[4].to_i32(),
            s[5].to_i32(),
            s[6].to_i32(),
            s[7].to_i32(),
        ];
        s[1] = T::from_i32((p3 * 3 + p2 * 2 + p1 + p0 + q0 + 4) >> 3);
        s[2] = T::from_i32((p3 * 2 + p2 + p1 * 2 + p0 + q0 + q1 + 4) >> 3);
        s[3] = T::from_i32((p3 + p2 + p1 + p0 * 2 + q0 + q1 + q2 + 4) >> 3);
        s[4] = T::from_i32((p2 + p1 + p0 + q0 * 2 + q1 + q2 + q3 + 4) >> 3);
        s[5] = T::from_i32((p1 + p0 + q0 + q1 * 2 + q2 + q3 * 2 + 4) >> 3);
        s[6] = T::from_i32((p0 + q0 + q1 + q2 * 2 + q3 * 3 + 4) >> 3);
    } else {
        filter4_inner(mask, thresh, (&mut s[2..6]).try_into().unwrap(), bd);
    }
}

#[inline]
fn filter14_inner<T: LpfPixel>(
    mask: bool,
    thresh: u8,
    flat: bool,
    flat2: bool,
    s: &mut [T; 14],
    bd: i32,
) {
    if flat2 && flat && mask {
        let [p6, p5, p4, p3, p2, p1, p0, q0, q1, q2, q3, q4, q5, q6] = [
            s[0].to_i32(),
            s[1].to_i32(),
            s[2].to_i32(),
            s[3].to_i32(),
            s[4].to_i32(),
            s[5].to_i32(),
            s[6].to_i32(),
            s[7].to_i32(),
            s[8].to_i32(),
            s[9].to_i32(),
            s[10].to_i32(),
            s[11].to_i32(),
            s[12].to_i32(),
            s[13].to_i32(),
        ];
        s[1] = T::from_i32((p6 * 7 + p5 * 2 + p4 * 2 + p3 + p2 + p1 + p0 + q0 + 8) >> 4);
        s[2] = T::from_i32((p6 * 5 + p5 * 2 + p4 * 2 + p3 * 2 + p2 + p1 + p0 + q0 + q1 + 8) >> 4);
        s[3] =
            T::from_i32((p6 * 4 + p5 + p4 * 2 + p3 * 2 + p2 * 2 + p1 + p0 + q0 + q1 + q2 + 8) >> 4);
        s[4] = T::from_i32(
            (p6 * 3 + p5 + p4 + p3 * 2 + p2 * 2 + p1 * 2 + p0 + q0 + q1 + q2 + q3 + 8) >> 4,
        );
        s[5] = T::from_i32(
            (p6 * 2 + p5 + p4 + p3 + p2 * 2 + p1 * 2 + p0 * 2 + q0 + q1 + q2 + q3 + q4 + 8) >> 4,
        );
        s[6] = T::from_i32(
            (p6 + p5 + p4 + p3 + p2 + p1 * 2 + p0 * 2 + q0 * 2 + q1 + q2 + q3 + q4 + q5 + 8) >> 4,
        );
        s[7] = T::from_i32(
            (p5 + p4 + p3 + p2 + p1 + p0 * 2 + q0 * 2 + q1 * 2 + q2 + q3 + q4 + q5 + q6 + 8) >> 4,
        );
        s[8] = T::from_i32(
            (p4 + p3 + p2 + p1 + p0 + q0 * 2 + q1 * 2 + q2 * 2 + q3 + q4 + q5 + q6 * 2 + 8) >> 4,
        );
        s[9] = T::from_i32(
            (p3 + p2 + p1 + p0 + q0 + q1 * 2 + q2 * 2 + q3 * 2 + q4 + q5 + q6 * 3 + 8) >> 4,
        );
        s[10] =
            T::from_i32((p2 + p1 + p0 + q0 + q1 + q2 * 2 + q3 * 2 + q4 * 2 + q5 + q6 * 4 + 8) >> 4);
        s[11] = T::from_i32((p1 + p0 + q0 + q1 + q2 + q3 * 2 + q4 * 2 + q5 * 2 + q6 * 5 + 8) >> 4);
        s[12] = T::from_i32((p0 + q0 + q1 + q2 + q3 + q4 * 2 + q5 * 2 + q6 * 7 + 8) >> 4);
    } else {
        filter8_inner(mask, thresh, flat, (&mut s[3..11]).try_into().unwrap(), bd);
    }
}

#[inline]
fn filter4<T: LpfPixel>(s: &mut [T; 4], limit: u8, blimit: u8, thresh: u8, bd: i32) {
    let mask = filter_mask2(limit, blimit, s, bd);
    filter4_inner(mask, thresh, s, bd);
}

#[inline]
fn filter6<T: LpfPixel>(s: &mut [T; 6], limit: u8, blimit: u8, thresh: u8, bd: i32) {
    let mask = filter_mask3_chroma(limit, blimit, s, bd);
    let flat = flat_mask3_chroma(1, s, bd);
    filter6_inner(mask, thresh, flat, s, bd);
}

#[inline]
fn filter8<T: LpfPixel>(s: &mut [T; 8], limit: u8, blimit: u8, thresh: u8, bd: i32) {
    let mask = filter_mask(limit, blimit, s, bd);
    let flat = flat_mask4(1, s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7], bd);
    filter8_inner(mask, thresh, flat, s, bd);
}

#[inline]
fn filter14<T: LpfPixel>(s: &mut [T; 14], limit: u8, blimit: u8, thresh: u8, bd: i32) {
    let inner: &[T; 8] = s[3..11].try_into().unwrap();
    let mask = filter_mask(limit, blimit, inner, bd);
    let flat = flat_mask4(1, s[3], s[4], s[5], s[6], s[7], s[8], s[9], s[10], bd);
    let flat2 = flat_mask4(1, s[0], s[1], s[2], s[6], s[7], s[11], s[12], s[13], bd);
    filter14_inner(mask, thresh, flat, flat2, s, bd);
}

// SAFETY: caller guarantees `s` is properly aligned for `T` and points to
// initialized elements across `N` rows centered at `-HALF..HALF` by stride `p`
// for `COLS` columns (writable on the filtered inner rows), and `blimit`,
// `limit`, `thresh` each point to an initialized readable `u8`.
#[inline]
unsafe fn lpf_h<T: LpfPixel, const N: usize, const HALF: usize, const COLS: usize>(
    s: *mut T,
    p: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
    bd: i32,
    filter: fn(&mut [T; N], u8, u8, u8, i32),
) {
    let stride = p as isize;
    let (blimit, limit, thresh) = (*blimit, *limit, *thresh);
    let write_start = if N == 4 { 0 } else { 1 };
    let write_end = if N == 4 { 4 } else { N - 1 };
    for col in 0..COLS as isize {
        let mut samples = [T::default(); N];
        for (k, slot) in samples.iter_mut().enumerate() {
            *slot = *s.offset((k as isize - HALF as isize) * stride + col);
        }
        filter(&mut samples, limit, blimit, thresh, bd);
        for (k, &val) in samples.iter().enumerate().take(write_end).skip(write_start) {
            *s.offset((k as isize - HALF as isize) * stride + col) = val;
        }
    }
}

// SAFETY: caller guarantees `s` is properly aligned for `T` and points to
// initialized, writable elements on the `N` contiguous pixels at
// `row * pitch - HALF..row * pitch + HALF` for `row in 0..ROWS`, and `blimit`,
// `limit`, `thresh` each point to an initialized readable `u8`.
#[inline]
unsafe fn lpf_v<T: LpfPixel, const N: usize, const HALF: usize, const ROWS: usize>(
    s: *mut T,
    pitch: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
    bd: i32,
    filter: fn(&mut [T; N], u8, u8, u8, i32),
) {
    let stride = pitch as isize;
    let (blimit, limit, thresh) = (*blimit, *limit, *thresh);
    for row in 0..ROWS as isize {
        let base = s.offset(row * stride - HALF as isize);
        let slice = core::slice::from_raw_parts_mut(base, N);
        let samples: &mut [T; N] = slice.try_into().unwrap();
        filter(samples, limit, blimit, thresh, bd);
    }
}

// SAFETY: caller guarantees `s` has a valid initialized 4-tap horizontal edge window
// (rows `-2..2` at stride `p`, cols `0..4`) and readable threshold pointers.
pub unsafe extern "C-unwind" fn aom_lpf_horizontal_4_c(
    s: *mut u8,
    p: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
) {
    lpf_h::<u8, 4, 2, 4>(s, p, blimit, limit, thresh, 8, filter4);
}

// SAFETY: caller guarantees `s` has a valid initialized dual 4-tap horizontal edge window
// (rows `-2..2` at stride `p`, cols `0..8`) and readable threshold pointers.
pub unsafe extern "C-unwind" fn aom_lpf_horizontal_4_dual_c(
    s: *mut u8,
    p: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
) {
    lpf_h::<u8, 4, 2, 4>(s, p, blimit0, limit0, thresh0, 8, filter4);
    lpf_h::<u8, 4, 2, 4>(s.add(4), p, blimit1, limit1, thresh1, 8, filter4);
}

// SAFETY: caller guarantees `s` has a valid initialized quad 4-tap horizontal edge window
// (rows `-2..2` at stride `p`, cols `0..16`) and readable threshold pointers.
pub unsafe extern "C-unwind" fn aom_lpf_horizontal_4_quad_c(
    s: *mut u8,
    p: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
) {
    lpf_h::<u8, 4, 2, 16>(s, p, blimit0, limit0, thresh0, 8, filter4);
}

// SAFETY: caller guarantees `s` has a valid initialized 4-tap vertical edge window
// (cols `-2..2`, rows `0..4` at `pitch`) and readable threshold pointers.
pub unsafe extern "C-unwind" fn aom_lpf_vertical_4_c(
    s: *mut u8,
    pitch: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
) {
    lpf_v::<u8, 4, 2, 4>(s, pitch, blimit, limit, thresh, 8, filter4);
}

// SAFETY: caller guarantees `s` has a valid initialized dual 4-tap vertical edge window
// (cols `-2..2`, rows `0..8` at `pitch`) and readable threshold pointers.
pub unsafe extern "C-unwind" fn aom_lpf_vertical_4_dual_c(
    s: *mut u8,
    pitch: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
) {
    let s1 = s.offset(4 * pitch as isize);
    lpf_v::<u8, 4, 2, 4>(s, pitch, blimit0, limit0, thresh0, 8, filter4);
    lpf_v::<u8, 4, 2, 4>(s1, pitch, blimit1, limit1, thresh1, 8, filter4);
}

// SAFETY: caller guarantees `s` has a valid initialized quad 4-tap vertical edge window
// (cols `-2..2`, rows `0..16` at `pitch`) and readable threshold pointers.
pub unsafe extern "C-unwind" fn aom_lpf_vertical_4_quad_c(
    s: *mut u8,
    pitch: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
) {
    lpf_v::<u8, 4, 2, 16>(s, pitch, blimit0, limit0, thresh0, 8, filter4);
}

// SAFETY: caller guarantees `s` has a valid initialized 6-tap horizontal edge window
// (rows `-3..3` at stride `p`, cols `0..4`) and readable threshold pointers.
pub unsafe extern "C-unwind" fn aom_lpf_horizontal_6_c(
    s: *mut u8,
    p: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
) {
    lpf_h::<u8, 6, 3, 4>(s, p, blimit, limit, thresh, 8, filter6);
}

// SAFETY: caller guarantees `s` has a valid initialized dual 6-tap horizontal edge window
// (rows `-3..3` at stride `p`, cols `0..8`) and readable threshold pointers.
pub unsafe extern "C-unwind" fn aom_lpf_horizontal_6_dual_c(
    s: *mut u8,
    p: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
) {
    lpf_h::<u8, 6, 3, 4>(s, p, blimit0, limit0, thresh0, 8, filter6);
    lpf_h::<u8, 6, 3, 4>(s.add(4), p, blimit1, limit1, thresh1, 8, filter6);
}

// SAFETY: caller guarantees `s` has a valid initialized quad 6-tap horizontal edge window
// (rows `-3..3` at stride `p`, cols `0..16`) and readable threshold pointers.
pub unsafe extern "C-unwind" fn aom_lpf_horizontal_6_quad_c(
    s: *mut u8,
    p: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
) {
    lpf_h::<u8, 6, 3, 16>(s, p, blimit0, limit0, thresh0, 8, filter6);
}

// SAFETY: caller guarantees `s` has a valid initialized 8-tap horizontal edge window
// (rows `-4..4` at stride `p`, cols `0..4`) and readable threshold pointers.
pub unsafe extern "C-unwind" fn aom_lpf_horizontal_8_c(
    s: *mut u8,
    p: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
) {
    lpf_h::<u8, 8, 4, 4>(s, p, blimit, limit, thresh, 8, filter8);
}

// SAFETY: caller guarantees `s` has a valid initialized dual 8-tap horizontal edge window
// (rows `-4..4` at stride `p`, cols `0..8`) and readable threshold pointers.
pub unsafe extern "C-unwind" fn aom_lpf_horizontal_8_dual_c(
    s: *mut u8,
    p: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
) {
    lpf_h::<u8, 8, 4, 4>(s, p, blimit0, limit0, thresh0, 8, filter8);
    lpf_h::<u8, 8, 4, 4>(s.add(4), p, blimit1, limit1, thresh1, 8, filter8);
}

// SAFETY: caller guarantees `s` has a valid initialized quad 8-tap horizontal edge window
// (rows `-4..4` at stride `p`, cols `0..16`) and readable threshold pointers.
pub unsafe extern "C-unwind" fn aom_lpf_horizontal_8_quad_c(
    s: *mut u8,
    p: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
) {
    lpf_h::<u8, 8, 4, 16>(s, p, blimit0, limit0, thresh0, 8, filter8);
}

// SAFETY: caller guarantees `s` has a valid initialized 6-tap vertical edge window
// (cols `-3..3`, rows `0..4` at `pitch`) and readable threshold pointers.
pub unsafe extern "C-unwind" fn aom_lpf_vertical_6_c(
    s: *mut u8,
    pitch: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
) {
    lpf_v::<u8, 6, 3, 4>(s, pitch, blimit, limit, thresh, 8, filter6);
}

// SAFETY: caller guarantees `s` has a valid initialized dual 6-tap vertical edge window
// (cols `-3..3`, rows `0..8` at `pitch`) and readable threshold pointers.
pub unsafe extern "C-unwind" fn aom_lpf_vertical_6_dual_c(
    s: *mut u8,
    pitch: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
) {
    let s1 = s.offset(4 * pitch as isize);
    lpf_v::<u8, 6, 3, 4>(s, pitch, blimit0, limit0, thresh0, 8, filter6);
    lpf_v::<u8, 6, 3, 4>(s1, pitch, blimit1, limit1, thresh1, 8, filter6);
}

// SAFETY: caller guarantees `s` has a valid initialized quad 6-tap vertical edge window
// (cols `-3..3`, rows `0..16` at `pitch`) and readable threshold pointers.
pub unsafe extern "C-unwind" fn aom_lpf_vertical_6_quad_c(
    s: *mut u8,
    pitch: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
) {
    lpf_v::<u8, 6, 3, 16>(s, pitch, blimit0, limit0, thresh0, 8, filter6);
}

// SAFETY: caller guarantees `s` has a valid initialized 8-tap vertical edge window
// (cols `-4..4`, rows `0..4` at `pitch`) and readable threshold pointers.
pub unsafe extern "C-unwind" fn aom_lpf_vertical_8_c(
    s: *mut u8,
    pitch: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
) {
    lpf_v::<u8, 8, 4, 4>(s, pitch, blimit, limit, thresh, 8, filter8);
}

// SAFETY: caller guarantees `s` has a valid initialized dual 8-tap vertical edge window
// (cols `-4..4`, rows `0..8` at `pitch`) and readable threshold pointers.
pub unsafe extern "C-unwind" fn aom_lpf_vertical_8_dual_c(
    s: *mut u8,
    pitch: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
) {
    let s1 = s.offset(4 * pitch as isize);
    lpf_v::<u8, 8, 4, 4>(s, pitch, blimit0, limit0, thresh0, 8, filter8);
    lpf_v::<u8, 8, 4, 4>(s1, pitch, blimit1, limit1, thresh1, 8, filter8);
}

// SAFETY: caller guarantees `s` has a valid initialized quad 8-tap vertical edge window
// (cols `-4..4`, rows `0..16` at `pitch`) and readable threshold pointers.
pub unsafe extern "C-unwind" fn aom_lpf_vertical_8_quad_c(
    s: *mut u8,
    pitch: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
) {
    lpf_v::<u8, 8, 4, 16>(s, pitch, blimit0, limit0, thresh0, 8, filter8);
}

// SAFETY: caller guarantees `s` has a valid initialized 14-tap horizontal edge window
// (rows `-7..7` at stride `p`, cols `0..4`) and readable threshold pointers.
pub unsafe extern "C-unwind" fn aom_lpf_horizontal_14_c(
    s: *mut u8,
    p: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
) {
    lpf_h::<u8, 14, 7, 4>(s, p, blimit, limit, thresh, 8, filter14);
}

// SAFETY: caller guarantees `s` has a valid initialized dual 14-tap horizontal edge window
// (rows `-7..7` at stride `p`, cols `0..8`) and readable threshold pointers.
pub unsafe extern "C-unwind" fn aom_lpf_horizontal_14_dual_c(
    s: *mut u8,
    p: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
) {
    lpf_h::<u8, 14, 7, 4>(s, p, blimit0, limit0, thresh0, 8, filter14);
    lpf_h::<u8, 14, 7, 4>(s.add(4), p, blimit1, limit1, thresh1, 8, filter14);
}

// SAFETY: caller guarantees `s` has a valid initialized quad 14-tap horizontal edge window
// (rows `-7..7` at stride `p`, cols `0..16`) and readable threshold pointers.
pub unsafe extern "C-unwind" fn aom_lpf_horizontal_14_quad_c(
    s: *mut u8,
    p: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
) {
    lpf_h::<u8, 14, 7, 16>(s, p, blimit0, limit0, thresh0, 8, filter14);
}

// SAFETY: caller guarantees `s` has a valid initialized 14-tap vertical edge window
// (cols `-7..7`, rows `0..4` at `p`) and readable threshold pointers.
pub unsafe extern "C-unwind" fn aom_lpf_vertical_14_c(
    s: *mut u8,
    p: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
) {
    lpf_v::<u8, 14, 7, 4>(s, p, blimit, limit, thresh, 8, filter14);
}

// SAFETY: caller guarantees `s` has a valid initialized dual 14-tap vertical edge window
// (cols `-7..7`, rows `0..8` at `pitch`) and readable threshold pointers.
pub unsafe extern "C-unwind" fn aom_lpf_vertical_14_dual_c(
    s: *mut u8,
    pitch: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
) {
    let s1 = s.offset(4 * pitch as isize);
    lpf_v::<u8, 14, 7, 4>(s, pitch, blimit0, limit0, thresh0, 8, filter14);
    lpf_v::<u8, 14, 7, 4>(s1, pitch, blimit1, limit1, thresh1, 8, filter14);
}

// SAFETY: caller guarantees `s` has a valid initialized quad 14-tap vertical edge window
// (cols `-7..7`, rows `0..16` at `pitch`) and readable threshold pointers.
pub unsafe extern "C-unwind" fn aom_lpf_vertical_14_quad_c(
    s: *mut u8,
    pitch: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
) {
    lpf_v::<u8, 14, 7, 16>(s, pitch, blimit0, limit0, thresh0, 8, filter14);
}

// SAFETY: caller guarantees `s` has a properly aligned, initialized 4-tap highbd horizontal edge window
// (rows `-2..2` at stride `p`, cols `0..4`) and readable threshold pointers.
pub unsafe extern "C-unwind" fn aom_highbd_lpf_horizontal_4_c(
    s: *mut u16,
    p: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
    bd: i32,
) {
    lpf_h::<u16, 4, 2, 4>(s, p, blimit, limit, thresh, bd, filter4);
}

// SAFETY: caller guarantees `s` has a properly aligned, initialized dual 4-tap highbd horizontal edge
// window (rows `-2..2` at stride `p`, cols `0..8`) and readable thresholds.
pub unsafe extern "C-unwind" fn aom_highbd_lpf_horizontal_4_dual_c(
    s: *mut u16,
    p: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
    bd: i32,
) {
    lpf_h::<u16, 4, 2, 4>(s, p, blimit0, limit0, thresh0, bd, filter4);
    lpf_h::<u16, 4, 2, 4>(s.add(4), p, blimit1, limit1, thresh1, bd, filter4);
}

// SAFETY: caller guarantees `s` has a properly aligned, initialized 4-tap highbd vertical edge window
// (cols `-2..2`, rows `0..4` at `pitch`) and readable threshold pointers.
pub unsafe extern "C-unwind" fn aom_highbd_lpf_vertical_4_c(
    s: *mut u16,
    pitch: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
    bd: i32,
) {
    lpf_v::<u16, 4, 2, 4>(s, pitch, blimit, limit, thresh, bd, filter4);
}

// SAFETY: caller guarantees `s` has a properly aligned, initialized dual 4-tap highbd vertical edge
// window (cols `-2..2`, rows `0..8` at `pitch`) and readable thresholds.
pub unsafe extern "C-unwind" fn aom_highbd_lpf_vertical_4_dual_c(
    s: *mut u16,
    pitch: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
    bd: i32,
) {
    let s1 = s.offset(4 * pitch as isize);
    lpf_v::<u16, 4, 2, 4>(s, pitch, blimit0, limit0, thresh0, bd, filter4);
    lpf_v::<u16, 4, 2, 4>(s1, pitch, blimit1, limit1, thresh1, bd, filter4);
}

// SAFETY: caller guarantees `s` has a properly aligned, initialized 8-tap highbd horizontal edge window
// (rows `-4..4` at stride `p`, cols `0..4`) and readable threshold pointers.
pub unsafe extern "C-unwind" fn aom_highbd_lpf_horizontal_8_c(
    s: *mut u16,
    p: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
    bd: i32,
) {
    lpf_h::<u16, 8, 4, 4>(s, p, blimit, limit, thresh, bd, filter8);
}

// SAFETY: caller guarantees `s` has a properly aligned, initialized 6-tap highbd horizontal edge window
// (rows `-3..3` at stride `p`, cols `0..4`) and readable threshold pointers.
pub unsafe extern "C-unwind" fn aom_highbd_lpf_horizontal_6_c(
    s: *mut u16,
    p: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
    bd: i32,
) {
    lpf_h::<u16, 6, 3, 4>(s, p, blimit, limit, thresh, bd, filter6);
}

// SAFETY: caller guarantees `s` has a properly aligned, initialized dual 6-tap highbd horizontal edge
// window (rows `-3..3` at stride `p`, cols `0..8`) and readable thresholds.
pub unsafe extern "C-unwind" fn aom_highbd_lpf_horizontal_6_dual_c(
    s: *mut u16,
    p: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
    bd: i32,
) {
    lpf_h::<u16, 6, 3, 4>(s, p, blimit0, limit0, thresh0, bd, filter6);
    lpf_h::<u16, 6, 3, 4>(s.add(4), p, blimit1, limit1, thresh1, bd, filter6);
}

// SAFETY: caller guarantees `s` has a properly aligned, initialized dual 8-tap highbd horizontal edge
// window (rows `-4..4` at stride `p`, cols `0..8`) and readable thresholds.
pub unsafe extern "C-unwind" fn aom_highbd_lpf_horizontal_8_dual_c(
    s: *mut u16,
    p: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
    bd: i32,
) {
    lpf_h::<u16, 8, 4, 4>(s, p, blimit0, limit0, thresh0, bd, filter8);
    lpf_h::<u16, 8, 4, 4>(s.add(4), p, blimit1, limit1, thresh1, bd, filter8);
}

// SAFETY: caller guarantees `s` has a properly aligned, initialized 6-tap highbd vertical edge window
// (cols `-3..3`, rows `0..4` at `pitch`) and readable threshold pointers.
pub unsafe extern "C-unwind" fn aom_highbd_lpf_vertical_6_c(
    s: *mut u16,
    pitch: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
    bd: i32,
) {
    lpf_v::<u16, 6, 3, 4>(s, pitch, blimit, limit, thresh, bd, filter6);
}

// SAFETY: caller guarantees `s` has a properly aligned, initialized dual 6-tap highbd vertical edge
// window (cols `-3..3`, rows `0..8` at `pitch`) and readable thresholds.
pub unsafe extern "C-unwind" fn aom_highbd_lpf_vertical_6_dual_c(
    s: *mut u16,
    pitch: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
    bd: i32,
) {
    let s1 = s.offset(4 * pitch as isize);
    lpf_v::<u16, 6, 3, 4>(s, pitch, blimit0, limit0, thresh0, bd, filter6);
    lpf_v::<u16, 6, 3, 4>(s1, pitch, blimit1, limit1, thresh1, bd, filter6);
}

// SAFETY: caller guarantees `s` has a properly aligned, initialized 8-tap highbd vertical edge window
// (cols `-4..4`, rows `0..4` at `pitch`) and readable threshold pointers.
pub unsafe extern "C-unwind" fn aom_highbd_lpf_vertical_8_c(
    s: *mut u16,
    pitch: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
    bd: i32,
) {
    lpf_v::<u16, 8, 4, 4>(s, pitch, blimit, limit, thresh, bd, filter8);
}

// SAFETY: caller guarantees `s` has a properly aligned, initialized dual 8-tap highbd vertical edge
// window (cols `-4..4`, rows `0..8` at `pitch`) and readable thresholds.
pub unsafe extern "C-unwind" fn aom_highbd_lpf_vertical_8_dual_c(
    s: *mut u16,
    pitch: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
    bd: i32,
) {
    let s1 = s.offset(4 * pitch as isize);
    lpf_v::<u16, 8, 4, 4>(s, pitch, blimit0, limit0, thresh0, bd, filter8);
    lpf_v::<u16, 8, 4, 4>(s1, pitch, blimit1, limit1, thresh1, bd, filter8);
}

// SAFETY: caller guarantees `s` has a properly aligned, initialized 14-tap highbd horizontal edge
// window (rows `-7..7` at stride `pitch`, cols `0..4`) and readable thresholds.
pub unsafe extern "C-unwind" fn aom_highbd_lpf_horizontal_14_c(
    s: *mut u16,
    pitch: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
    bd: i32,
) {
    lpf_h::<u16, 14, 7, 4>(s, pitch, blimit, limit, thresh, bd, filter14);
}

// SAFETY: caller guarantees `s` has a properly aligned, initialized dual 14-tap highbd horizontal edge
// window (rows `-7..7` at stride `p`, cols `0..8`) and readable thresholds.
pub unsafe extern "C-unwind" fn aom_highbd_lpf_horizontal_14_dual_c(
    s: *mut u16,
    p: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
    bd: i32,
) {
    lpf_h::<u16, 14, 7, 4>(s, p, blimit0, limit0, thresh0, bd, filter14);
    lpf_h::<u16, 14, 7, 4>(s.add(4), p, blimit1, limit1, thresh1, bd, filter14);
}

// SAFETY: caller guarantees `s` has a properly aligned, initialized 14-tap highbd vertical edge window
// (cols `-7..7`, rows `0..4` at `p`) and readable threshold pointers.
pub unsafe extern "C-unwind" fn aom_highbd_lpf_vertical_14_c(
    s: *mut u16,
    p: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
    bd: i32,
) {
    lpf_v::<u16, 14, 7, 4>(s, p, blimit, limit, thresh, bd, filter14);
}

// SAFETY: caller guarantees `s` has a properly aligned, initialized dual 14-tap highbd vertical edge
// window (cols `-7..7`, rows `0..8` at `pitch`) and readable thresholds.
pub unsafe extern "C-unwind" fn aom_highbd_lpf_vertical_14_dual_c(
    s: *mut u16,
    pitch: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
    bd: i32,
) {
    let s1 = s.offset(4 * pitch as isize);
    lpf_v::<u16, 14, 7, 4>(s, pitch, blimit0, limit0, thresh0, bd, filter14);
    lpf_v::<u16, 14, 7, 4>(s1, pitch, blimit1, limit1, thresh1, bd, filter14);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopfilter_8bit_and_highbd_expected_outputs_and_extremes() {
        let blimit = 63u8;
        let limit = 63u8;
        let thresh = 2u8;

        // Flat 14-tap horizontal edge: step 100 -> 104 across row 16.
        let mut buf_h14 = [0u8; 32 * 32];
        for (idx, px) in buf_h14.iter_mut().enumerate() {
            *px = if (idx / 32) < 16 { 100 } else { 104 };
        }
        let expected_flat14: [u8; 14] = [
            100, 100, 101, 101, 101, 101, 102, 102, 103, 103, 103, 104, 104, 104,
        ];
        unsafe {
            let edge = buf_h14.as_mut_ptr().add(16 * 32 + 8);
            lpf_h::<u8, 14, 7, 16>(edge, 32, &blimit, &limit, &thresh, 8, filter14);
        }
        for col in 8..24 {
            for (k, &exp) in expected_flat14.iter().enumerate() {
                assert_eq!(buf_h14[(16 - 7 + k) * 32 + col], exp);
            }
        }
        // Columns outside [8..24) remain untouched.
        assert_eq!(buf_h14[15 * 32 + 7], 100);
        assert_eq!(buf_h14[16 * 32 + 24], 104);

        // Flat 14-tap vertical edge: step 100 -> 104 across col 16.
        let mut buf_v14 = [0u8; 32 * 32];
        for y in 0..32 {
            for x in 0..32 {
                buf_v14[y * 32 + x] = if x < 16 { 100 } else { 104 };
            }
        }
        unsafe {
            lpf_v::<u8, 14, 7, 16>(
                buf_v14.as_mut_ptr().add(8 * 32 + 16),
                32,
                &blimit,
                &limit,
                &thresh,
                8,
                filter14,
            );
        }
        for row in 8..24 {
            assert_eq!(&buf_v14[row * 32 + 9..row * 32 + 23], &expected_flat14);
        }

        // Flat 8-tap vertical edge: step 100 -> 104 across col 16.
        let mut buf_v8 = [0u8; 32 * 32];
        for y in 0..32 {
            for x in 0..32 {
                buf_v8[y * 32 + x] = if x < 16 { 100 } else { 104 };
            }
        }
        let expected_flat8: [u8; 8] = [100, 101, 101, 102, 103, 103, 104, 104];
        unsafe {
            lpf_v::<u8, 8, 4, 4>(
                buf_v8.as_mut_ptr().add(8 * 32 + 16),
                32,
                &blimit,
                &limit,
                &thresh,
                8,
                filter8,
            );
        }
        for row in 8..12 {
            assert_eq!(&buf_v8[row * 32 + 12..row * 32 + 20], &expected_flat8);
        }

        // Non-flat 4-tap filter4 active edge: step 100 -> 110, thresh = 0.
        let mut line4 = [100u8, 100, 110, 110];
        filter4(&mut line4, limit, blimit, 0, 8);
        assert_eq!(line4, [102, 104, 106, 108]);

        // Extreme 0 / 255 step exceeds blimit (637 > 255): mask is false, no overflow, unchanged.
        let mut ext8 = [0u8; 32 * 32];
        for y in 0..32 {
            for x in 0..32 {
                ext8[y * 32 + x] = if y < 16 { 0 } else { 255 };
            }
        }
        let max_lim = 255u8;
        unsafe {
            lpf_h::<u8, 14, 7, 8>(
                ext8.as_mut_ptr().add(16 * 32 + 8),
                32,
                &max_lim,
                &max_lim,
                &max_lim,
                8,
                filter14,
            );
        }
        for col in 8..16 {
            assert_eq!(ext8[15 * 32 + col], 0);
            assert_eq!(ext8[16 * 32 + col], 255);
        }

        // Highbd 12-bit flat 14-tap edge: step 2000 -> 2016 across col 16.
        let mut buf16 = [0u16; 32 * 32];
        for y in 0..32 {
            for x in 0..32 {
                buf16[y * 32 + x] = if x < 16 { 2000 } else { 2016 };
            }
        }
        let expected_hbd14: [u16; 14] = [
            2000, 2001, 2002, 2003, 2004, 2005, 2007, 2009, 2011, 2012, 2013, 2014, 2015, 2016,
        ];
        unsafe {
            lpf_v::<u16, 14, 7, 8>(
                buf16.as_mut_ptr().add(8 * 32 + 16),
                32,
                &blimit,
                &limit,
                &thresh,
                12,
                filter14,
            );
        }
        for row in 8..16 {
            assert_eq!(&buf16[row * 32 + 9..row * 32 + 23], &expected_hbd14);
        }

        // Highbd 12-bit 0 / 4095 extreme step must not overflow and remains unchanged.
        let mut ext16 = [0u16; 32 * 32];
        for y in 0..32 {
            for x in 0..32 {
                ext16[y * 32 + x] = if x < 16 { 0 } else { 4095 };
            }
        }
        unsafe {
            lpf_v::<u16, 14, 7, 8>(
                ext16.as_mut_ptr().add(8 * 32 + 16),
                32,
                &max_lim,
                &max_lim,
                &max_lim,
                12,
                filter14,
            );
        }
        for row in 8..16 {
            assert_eq!(ext16[row * 32 + 15], 0);
            assert_eq!(ext16[row * 32 + 16], 4095);
        }
    }
}
