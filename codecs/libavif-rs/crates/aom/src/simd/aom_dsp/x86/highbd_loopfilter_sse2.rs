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

// Translated from upstream/aom/aom_dsp/x86/highbd_loopfilter_sse2.c (ADR 0056, ADR 0058).
// Upstream compiles it with -msse2. The functions were
// transliterated with a typing-aware C-subset printer (not C2Rust) and
// reviewed against the C function by function: the same sequence of intrinsic
// and helper calls, constants and operators in order (ADR 0058).
//
// Translation notes:
// - Every function carries `sse2`, the flag upstream compiles the file with.
//   The RTCD specializations are exported under their upstream names.
// - Pointer and array parameters stay raw pointers; local arrays are Rust
//   arrays and start zeroed. DECLARE_ALIGNED arrays keep their alignment
//   through `Aligned16`/`Aligned32`.
// - C integer conversions are explicit (`as`); `assert` becomes
//   `debug_assert!`. Immediate operands become const generics; shift counts
//   that are run-time `int` values use the count-register intrinsics, which is
//   what GCC and Clang emit for a non-constant count.
// - Scalar accesses through cast pointers (`*(int *)p`) are unaligned reads
//   and writes, as x86 compilers emit them.
#![allow(
    non_snake_case,
    non_upper_case_globals,
    unused_assignments,
    unused_mut,
    unused_parens
)]
#![allow(unused_variables, dead_code, clippy::all)]

use crate::simd::aom_dsp__x86__intrapred_avx2::ptr_ops::*;
use crate::simd::aom_dsp__x86__lpf_common_sse2::*;
use crate::simd::aom_dsp__x86__synonyms::*;
use core::arch::x86_64::*;

#[repr(C, align(16))]
struct Aligned16<T>(T);
#[repr(C, align(32))]
struct Aligned32<T>(T);

// SSE2
#[inline]
#[target_feature(enable = "sse2")]
fn pixel_clamp_core(min: __m128i, max: __m128i, pixel: &mut __m128i) {
    *pixel = _mm_min_epi16(*pixel, max);
    *pixel = _mm_max_epi16(*pixel, min);
}

#[inline]
#[target_feature(enable = "sse2")]
fn abs_diff16(a: __m128i, b: __m128i) -> __m128i {
    return _mm_or_si128(_mm_subs_epu16(a, b), _mm_subs_epu16(b, a));
}

#[inline]
#[target_feature(enable = "sse2")]
fn get_limit_ref_body(
    (bd, blt, lt, thr, t80_out): (i32, &mut __m128i, &mut __m128i, &mut __m128i, &mut __m128i),
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize) -> __m128i,
    _op2: impl Fn(isize) -> __m128i,
) {
    let shift: i32 = bd - 8;
    let zero: __m128i = _mm_setzero_si128();
    let mut x: __m128i = _mm_unpacklo_epi8(_op0(0_isize), zero);
    *blt = _mm_sll_epi16(x, _mm_cvtsi32_si128(shift));
    x = _mm_unpacklo_epi8(_op1(0_isize), zero);
    *lt = _mm_sll_epi16(x, _mm_cvtsi32_si128(shift));
    x = _mm_unpacklo_epi8(_op2(0_isize), zero);
    *thr = _mm_sll_epi16(x, _mm_cvtsi32_si128(shift));
    *t80_out = _mm_set1_epi16((1 << (bd - 1)) as i16);
}

#[inline]
#[target_feature(enable = "sse2")]
fn get_limit_dual_ref_body(
    (bd, blt_out, lt_out, thr_out, t80_out): (
        i32,
        &mut __m128i,
        &mut __m128i,
        &mut __m128i,
        &mut __m128i,
    ),
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize) -> __m128i,
    _op2: impl Fn(isize) -> __m128i,
    _op3: impl Fn(isize) -> __m128i,
    _op4: impl Fn(isize) -> __m128i,
    _op5: impl Fn(isize) -> __m128i,
) {
    let shift: i32 = bd - 8;
    let zero: __m128i = _mm_setzero_si128();
    let mut x0: __m128i = _mm_unpacklo_epi8(_op0(0_isize), zero);
    let mut x1: __m128i = _mm_unpacklo_epi8(_op1(0_isize), zero);
    x0 = _mm_unpacklo_epi64(x0, x1);
    *blt_out = _mm_sll_epi16(x0, _mm_cvtsi32_si128(shift));
    x0 = _mm_unpacklo_epi8(_op2(0_isize), zero);
    x1 = _mm_unpacklo_epi8(_op3(0_isize), zero);
    x0 = _mm_unpacklo_epi64(x0, x1);
    *lt_out = _mm_sll_epi16(x0, _mm_cvtsi32_si128(shift));
    x0 = _mm_unpacklo_epi8(_op4(0_isize), zero);
    x1 = _mm_unpacklo_epi8(_op5(0_isize), zero);
    x0 = _mm_unpacklo_epi64(x0, x1);
    *thr_out = _mm_sll_epi16(x0, _mm_cvtsi32_si128(shift));
    *t80_out = _mm_set1_epi16((1 << (bd - 1)) as i16);
}

#[inline]
#[target_feature(enable = "sse2")]
fn load_highbd_pixel_ref_body(
    (size, pitch, p, q): (i32, i32, &mut [__m128i], &mut [__m128i]),
    _op0: impl Fn(isize) -> __m128i,
) {
    let mut i: i32 = 0;
    {
        i = 0;
        while i < size {
            p[i as usize] = _op0(-(((i + 1) * pitch) as isize) * 2_isize);
            q[i as usize] = _op0(((i * pitch) as isize) * 2_isize);
            i += 1;
        }
    }
}

#[inline]
#[target_feature(enable = "sse2")]
fn highbd_filter_mask_dual_core(
    p: &[__m128i; 4],
    q: &[__m128i; 4],
    l: __m128i,
    bl: __m128i,
    mask: &mut __m128i,
) {
    let mut abs_p0q0: __m128i = abs_diff16(p[0], q[0]);
    let mut abs_p1q1: __m128i = abs_diff16(p[1], q[1]);
    abs_p0q0 = _mm_adds_epu16(abs_p0q0, abs_p0q0);
    abs_p1q1 = _mm_srli_epi16::<{ 1 }>(abs_p1q1);
    let zero: __m128i = _mm_setzero_si128();
    let one: __m128i = _mm_set1_epi16(1);
    let ffff: __m128i = _mm_set1_epi16(0xFFFF_i32 as i16);
    let mut max: __m128i = _mm_subs_epu16(_mm_adds_epu16(abs_p0q0, abs_p1q1), bl);
    max = _mm_xor_si128(_mm_cmpeq_epi16(max, zero), ffff);
    max = _mm_and_si128(max, _mm_adds_epu16(l, one));
    let mut i: i32 = 0;
    {
        i = 1;
        while i < 4 {
            max = _mm_max_epi16(max, abs_diff16(p[i as usize], p[(i - 1) as usize]));
            max = _mm_max_epi16(max, abs_diff16(q[i as usize], q[(i - 1) as usize]));
            i += 1;
        }
    }
    max = _mm_subs_epu16(max, l);
    *mask = _mm_cmpeq_epi16(max, zero);
}

// return ~mask
#[inline]
#[target_feature(enable = "sse2")]
fn highbd_hev_filter_mask_x_sse2_core(
    pq: &[__m128i],
    x: i32,
    p1p0: &mut __m128i,
    q1q0: &mut __m128i,
    abs_p1p0: &mut __m128i,
    l: __m128i,
    bl: __m128i,
    t: __m128i,
    hev: &mut __m128i,
    mask: &mut __m128i,
) {
    let zero: __m128i = _mm_setzero_si128();
    let one: __m128i = _mm_set1_epi16(1);
    let ffff: __m128i = _mm_set1_epi16(0xFFFF_i32 as i16);
    let mut abs_p0q0_p1q1: __m128i;
    let mut abs_p0q0: __m128i;
    let mut abs_p1q1: __m128i;
    let mut abs_q1q0: __m128i;
    let mut max: __m128i;
    let mut max01: __m128i;
    let mut h: __m128i;
    *p1p0 = _mm_unpacklo_epi64(pq[0], pq[1]);
    *q1q0 = _mm_unpackhi_epi64(pq[0], pq[1]);
    abs_p0q0_p1q1 = abs_diff16(*p1p0, *q1q0);
    abs_p0q0 = _mm_adds_epu16(abs_p0q0_p1q1, abs_p0q0_p1q1);
    abs_p0q0 = _mm_unpacklo_epi64(abs_p0q0, zero);
    abs_p1q1 = _mm_srli_si128::<8>(abs_p0q0_p1q1);
    abs_p1q1 = _mm_srli_epi16::<{ 1 }>(abs_p1q1); // divide by 2
    max = _mm_subs_epu16(_mm_adds_epu16(abs_p0q0, abs_p1q1), bl);
    max = _mm_xor_si128(_mm_cmpeq_epi16(max, zero), ffff);
    // mask |= (abs(*p0 - *q0) * 2 + abs(*p1 - *q1) / 2  > blimit) * -1;
    // So taking maximums continues to work:
    max = _mm_and_si128(max, _mm_adds_epu16(l, one));
    *abs_p1p0 = abs_diff16(pq[0], pq[1]);
    abs_q1q0 = _mm_srli_si128::<8>(*abs_p1p0);
    max01 = _mm_max_epi16(*abs_p1p0, abs_q1q0);
    // mask |= (abs(*p1 - *p0) > limit) * -1;
    // mask |= (abs(*q1 - *q0) > limit) * -1;
    h = _mm_subs_epu16(max01, t);
    *hev = _mm_xor_si128(_mm_cmpeq_epi16(h, zero), ffff);
    // replicate for the further "merged variables" usage
    *hev = _mm_unpacklo_epi64(*hev, *hev);
    max = _mm_max_epi16(max, max01);
    let mut i: i32 = 0;
    {
        i = 2;
        while i < x {
            max = _mm_max_epi16(max, abs_diff16(pq[i as usize], pq[(i - 1) as usize]));
            i += 1;
        }
    }
    max = _mm_max_epi16(max, _mm_srli_si128::<8>(max));
    max = _mm_subs_epu16(max, l);
    *mask = _mm_cmpeq_epi16(max, zero);
}

//  ~mask
#[inline]
#[target_feature(enable = "sse2")]
fn flat_mask_internal_core(th: __m128i, pq: &[__m128i], start: i32, end: i32, flat: &mut __m128i) {
    let mut i: i32 = 0;
    let mut max: __m128i = _mm_max_epi16(
        abs_diff16(pq[start as usize], pq[0]),
        abs_diff16(pq[(start + 1) as usize], pq[0]),
    );
    {
        i = start + 2;
        while i < end {
            max = _mm_max_epi16(max, abs_diff16(pq[i as usize], pq[0]));
            i += 1;
        }
    }
    max = _mm_max_epi16(max, _mm_srli_si128::<8>(max));
    let mut ft: __m128i;
    ft = _mm_subs_epu16(max, th);
    let zero: __m128i = _mm_setzero_si128();
    *flat = _mm_cmpeq_epi16(ft, zero);
}

#[inline]
#[target_feature(enable = "sse2")]
fn flat_mask_internal_dual_core(
    th: __m128i,
    p: &[__m128i],
    q: &[__m128i],
    start: i32,
    end: i32,
    flat: &mut __m128i,
) {
    let mut i: i32 = 0;
    let mut max: __m128i = _mm_max_epi16(
        abs_diff16(q[start as usize], q[0]),
        abs_diff16(p[start as usize], p[0]),
    );
    {
        i = start + 1;
        while i < end {
            max = _mm_max_epi16(max, abs_diff16(p[i as usize], p[0]));
            max = _mm_max_epi16(max, abs_diff16(q[i as usize], q[0]));
            i += 1;
        }
    }
    let mut ft: __m128i;
    ft = _mm_subs_epu16(max, th);
    let zero: __m128i = _mm_setzero_si128();
    *flat = _mm_cmpeq_epi16(ft, zero);
}

#[inline]
#[target_feature(enable = "sse2")]
fn highbd_flat_mask4_sse2_core(
    pq: &[__m128i; 7],
    flat: &mut __m128i,
    flat2: &mut __m128i,
    bd: i32,
) {
    // check the distance 1,2,3 against 0
    let mut th: __m128i = _mm_set1_epi16(1);
    th = _mm_sll_epi16(th, _mm_cvtsi32_si128(bd - 8));
    flat_mask_internal_core(th, pq, 1, 4, flat);
    flat_mask_internal_core(th, pq, 4, 7, flat2);
}

#[inline]
#[target_feature(enable = "sse2")]
fn highbd_flat_mask4_dual_sse2_core(
    p: &[__m128i; 7],
    q: &[__m128i; 7],
    flat: &mut __m128i,
    flat2: &mut __m128i,
    bd: i32,
) {
    // check the distance 1,2,3 against 0
    let mut th: __m128i = _mm_set1_epi16(1);
    th = _mm_sll_epi16(th, _mm_cvtsi32_si128(bd - 8));
    flat_mask_internal_dual_core(th, p, q, 1, 4, flat);
    flat_mask_internal_dual_core(th, p, q, 4, 7, flat2);
}

#[inline]
#[target_feature(enable = "sse2")]
fn highbd_filter4_sse2_core(
    p1p0: __m128i,
    q1q0: __m128i,
    hev: __m128i,
    mask: __m128i,
    qs1qs0: &mut __m128i,
    ps1ps0: &mut __m128i,
    t80: __m128i,
    bd: i32,
) {
    let zero: __m128i = _mm_setzero_si128();
    let one: __m128i = _mm_set1_epi16(1);
    let pmax: __m128i = _mm_subs_epi16(
        _mm_subs_epi16(_mm_sll_epi16(one, _mm_cvtsi32_si128(bd)), one),
        t80,
    );
    let pmin: __m128i = _mm_subs_epi16(zero, t80);
    let t3t4: __m128i = _mm_set_epi16(3, 3, 3, 3, 4, 4, 4, 4);
    let mut ps1ps0_work: __m128i = _mm_setzero_si128();
    let mut qs1qs0_work: __m128i = _mm_setzero_si128();
    let mut work: __m128i = _mm_setzero_si128();
    let mut filt: __m128i = _mm_setzero_si128();
    let mut filter2filter1: __m128i = _mm_setzero_si128();
    let mut filter2filt: __m128i;
    let mut filter1filt: __m128i;
    ps1ps0_work = _mm_subs_epi16(p1p0, t80);
    qs1qs0_work = _mm_subs_epi16(q1q0, t80);
    work = _mm_subs_epi16(ps1ps0_work, qs1qs0_work);
    pixel_clamp_core(pmin, pmax, &mut work);
    filt = _mm_and_si128(_mm_srli_si128::<8>(work), hev);
    filt = _mm_subs_epi16(filt, work);
    filt = _mm_subs_epi16(filt, work);
    filt = _mm_subs_epi16(filt, work);
    // (aom_filter + 3 * (qs0 - ps0)) & mask
    pixel_clamp_core(pmin, pmax, &mut filt);
    filt = _mm_and_si128(filt, mask);
    filt = _mm_unpacklo_epi64(filt, filt);
    filter2filter1 = _mm_adds_epi16(filt, t3t4);
    // signed_short_clamp
    pixel_clamp_core(pmin, pmax, &mut filter2filter1);
    filter2filter1 = _mm_srai_epi16::<{ 3 }>(filter2filter1);
    // >> 3
    filt = _mm_unpacklo_epi64(filter2filter1, filter2filter1);
    // filt >> 1
    filt = _mm_adds_epi16(filt, one);
    filt = _mm_srai_epi16::<{ 1 }>(filt);
    filt = _mm_andnot_si128(hev, filt);
    filter2filt = _mm_unpackhi_epi64(filter2filter1, filt);
    filter1filt = _mm_unpacklo_epi64(filter2filter1, filt);
    qs1qs0_work = _mm_subs_epi16(qs1qs0_work, filter1filt);
    ps1ps0_work = _mm_adds_epi16(ps1ps0_work, filter2filt);
    pixel_clamp_core(pmin, pmax, &mut qs1qs0_work);
    pixel_clamp_core(pmin, pmax, &mut ps1ps0_work);
    *qs1qs0 = _mm_adds_epi16(qs1qs0_work, t80);
    *ps1ps0 = _mm_adds_epi16(ps1ps0_work, t80);
}

#[inline]
#[target_feature(enable = "sse2")]
fn highbd_filter4_dual_sse2_core(
    p: &[__m128i; 2],
    q: &[__m128i; 2],
    ps: &mut [__m128i; 2],
    qs: &mut [__m128i; 2],
    mask: __m128i,
    th: __m128i,
    bd: i32,
    t80: __m128i,
) {
    let mut ps0: __m128i = _mm_subs_epi16(p[0], t80);
    let mut ps1: __m128i = _mm_subs_epi16(p[1], t80);
    let mut qs0: __m128i = _mm_subs_epi16(q[0], t80);
    let mut qs1: __m128i = _mm_subs_epi16(q[1], t80);
    let one: __m128i = _mm_set1_epi16(1);
    let pmax: __m128i = _mm_subs_epi16(
        _mm_subs_epi16(_mm_sll_epi16(one, _mm_cvtsi32_si128(bd)), one),
        t80,
    );
    let zero: __m128i = _mm_setzero_si128();
    let pmin: __m128i = _mm_subs_epi16(zero, t80);
    let mut filter: __m128i = _mm_subs_epi16(ps1, qs1);
    pixel_clamp_core(pmin, pmax, &mut filter);
    // hev_filter
    let mut hev: __m128i;
    let abs_p1p0: __m128i = abs_diff16(p[1], p[0]);
    let abs_q1q0: __m128i = abs_diff16(q[1], q[0]);
    let mut h: __m128i = _mm_max_epi16(abs_p1p0, abs_q1q0);
    h = _mm_subs_epu16(h, th);
    let ffff: __m128i = _mm_cmpeq_epi16(h, h);
    hev = _mm_xor_si128(_mm_cmpeq_epi16(h, zero), ffff);
    filter = _mm_and_si128(filter, hev);
    let x: __m128i = _mm_subs_epi16(qs0, ps0);
    filter = _mm_adds_epi16(filter, x);
    filter = _mm_adds_epi16(filter, x);
    filter = _mm_adds_epi16(filter, x);
    pixel_clamp_core(pmin, pmax, &mut filter);
    filter = _mm_and_si128(filter, mask);
    let t3: __m128i = _mm_set1_epi16(3);
    let t4: __m128i = _mm_set1_epi16(4);
    let mut filter1: __m128i = _mm_adds_epi16(filter, t4);
    let mut filter2: __m128i = _mm_adds_epi16(filter, t3);
    pixel_clamp_core(pmin, pmax, &mut filter1);
    pixel_clamp_core(pmin, pmax, &mut filter2);
    filter1 = _mm_srai_epi16::<{ 3 }>(filter1);
    filter2 = _mm_srai_epi16::<{ 3 }>(filter2);
    qs0 = _mm_subs_epi16(qs0, filter1);
    pixel_clamp_core(pmin, pmax, &mut qs0);
    ps0 = _mm_adds_epi16(ps0, filter2);
    pixel_clamp_core(pmin, pmax, &mut ps0);
    qs[0] = _mm_adds_epi16(qs0, t80);
    ps[0] = _mm_adds_epi16(ps0, t80);
    filter = _mm_adds_epi16(filter1, one);
    filter = _mm_srai_epi16::<{ 1 }>(filter);
    filter = _mm_andnot_si128(hev, filter);
    qs1 = _mm_subs_epi16(qs1, filter);
    pixel_clamp_core(pmin, pmax, &mut qs1);
    ps1 = _mm_adds_epi16(ps1, filter);
    pixel_clamp_core(pmin, pmax, &mut ps1);
    qs[1] = _mm_adds_epi16(qs1, t80);
    ps[1] = _mm_adds_epi16(ps1, t80);
}

#[inline]
#[target_feature(enable = "sse2")]
fn highbd_lpf_internal_14_sse2_ref_body(
    (p, q, pq, bd): (&[__m128i; 7], &[__m128i; 7], &mut [__m128i; 7], i32),
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize) -> __m128i,
    _op2: impl Fn(isize) -> __m128i,
) {
    let mut i: i32 = 0;
    let zero: __m128i = _mm_setzero_si128();
    let mut blimit: __m128i = _mm_setzero_si128();
    let mut limit: __m128i = _mm_setzero_si128();
    let mut thresh: __m128i = _mm_setzero_si128();
    let mut t80: __m128i = _mm_setzero_si128();
    get_limit_ref_body(
        (bd, &mut blimit, &mut limit, &mut thresh, &mut t80),
        &_op0,
        &_op1,
        &_op2,
    );
    {
        i = 0;
        while i < 7 {
            pq[i as usize] = _mm_unpacklo_epi64(p[i as usize], q[i as usize]);
            i += 1;
        }
    }
    let mut mask: __m128i = _mm_setzero_si128();
    let mut hevhev: __m128i = _mm_setzero_si128();
    let mut p1p0: __m128i = _mm_setzero_si128();
    let mut q1q0: __m128i = _mm_setzero_si128();
    let mut abs_p1p0: __m128i = _mm_setzero_si128();
    highbd_hev_filter_mask_x_sse2_core(
        &*pq,
        4,
        &mut p1p0,
        &mut q1q0,
        &mut abs_p1p0,
        limit,
        blimit,
        thresh,
        &mut hevhev,
        &mut mask,
    );
    let mut ps0ps1: __m128i = _mm_setzero_si128();
    let mut qs0qs1: __m128i = _mm_setzero_si128();
    // filter4
    highbd_filter4_sse2_core(p1p0, q1q0, hevhev, mask, &mut qs0qs1, &mut ps0ps1, t80, bd);
    let mut flat: __m128i = _mm_setzero_si128();
    let mut flat2: __m128i = _mm_setzero_si128();
    highbd_flat_mask4_sse2_core(&*pq, &mut flat, &mut flat2, bd);
    flat = _mm_and_si128(flat, mask);
    flat2 = _mm_and_si128(flat2, flat);
    // replicate for the further "merged variables" usage
    flat = _mm_unpacklo_epi64(flat, flat);
    flat2 = _mm_unpacklo_epi64(flat2, flat2);
    // flat and wide flat calculations
    // if flat ==0 then flat2 is zero as well and we don't need any calc below
    // sse4.1 if (0==_mm_test_all_zeros(flat,ff))
    if 0xffff != _mm_movemask_epi8(_mm_cmpeq_epi16(flat, zero)) {
        let mut flat_p: [__m128i; 3] = [_mm_setzero_si128(); 3];
        let mut flat_q: [__m128i; 3] = [_mm_setzero_si128(); 3];
        let mut flat_pq: [__m128i; 3] = [_mm_setzero_si128(); 3];
        let mut flat2_p: [__m128i; 6] = [_mm_setzero_si128(); 6];
        let mut flat2_q: [__m128i; 6] = [_mm_setzero_si128(); 6];
        let mut flat2_pq: [__m128i; 6] = [_mm_setzero_si128(); 6];
        let mut sum_p6: __m128i;
        let mut sum_p3: __m128i;
        let eight: __m128i = _mm_set1_epi16(8);
        let four: __m128i = _mm_set1_epi16(4);
        let mut work0: __m128i;
        let mut work0_0: __m128i;
        let mut work0_1: __m128i;
        let mut sum_p_0: __m128i;
        let mut sum_p: __m128i = _mm_add_epi16(pq[5], _mm_add_epi16(pq[4], pq[3]));
        let mut sum_lp: __m128i = _mm_add_epi16(pq[0], _mm_add_epi16(pq[2], pq[1]));
        sum_p = _mm_add_epi16(sum_p, sum_lp);
        let mut sum_lq: __m128i = _mm_srli_si128::<8>(sum_lp);
        let mut sum_q: __m128i = _mm_srli_si128::<8>(sum_p);
        sum_p_0 = _mm_add_epi16(eight, _mm_add_epi16(sum_p, sum_q));
        sum_lp = _mm_add_epi16(four, _mm_add_epi16(sum_lp, sum_lq));
        flat_p[0] = _mm_add_epi16(sum_lp, _mm_add_epi16(pq[3], pq[0]));
        flat_q[0] = _mm_add_epi16(sum_lp, _mm_add_epi16(q[3], q[0]));
        sum_p6 = _mm_add_epi16(pq[6], pq[6]);
        sum_p3 = _mm_add_epi16(pq[3], pq[3]);
        sum_q = _mm_sub_epi16(sum_p_0, pq[5]);
        sum_p = _mm_sub_epi16(sum_p_0, q[5]);
        work0_0 = _mm_add_epi16(_mm_add_epi16(pq[6], pq[0]), pq[1]);
        work0_1 = _mm_add_epi16(sum_p6, _mm_add_epi16(pq[1], _mm_add_epi16(pq[2], pq[0])));
        sum_lq = _mm_sub_epi16(sum_lp, pq[2]);
        sum_lp = _mm_sub_epi16(sum_lp, q[2]);
        work0 = _mm_add_epi16(sum_p3, pq[1]);
        flat_p[1] = _mm_add_epi16(sum_lp, work0);
        flat_q[1] = _mm_add_epi16(sum_lq, _mm_srli_si128::<8>(work0));
        flat_pq[0] = _mm_srli_epi16::<{ 3 }>(_mm_unpacklo_epi64(flat_p[0], flat_q[0]));
        flat_pq[1] = _mm_srli_epi16::<{ 3 }>(_mm_unpacklo_epi64(flat_p[1], flat_q[1]));
        sum_lp = _mm_sub_epi16(sum_lp, q[1]);
        sum_lq = _mm_sub_epi16(sum_lq, pq[1]);
        sum_p3 = _mm_add_epi16(sum_p3, pq[3]);
        work0 = _mm_add_epi16(sum_p3, pq[2]);
        flat_p[2] = _mm_add_epi16(sum_lp, work0);
        flat_q[2] = _mm_add_epi16(sum_lq, _mm_srli_si128::<8>(work0));
        flat_pq[2] = _mm_srli_epi16::<{ 3 }>(_mm_unpacklo_epi64(flat_p[2], flat_q[2]));
        let mut flat2_mask: i32 =
            (0xffff != _mm_movemask_epi8(_mm_cmpeq_epi16(flat2, zero))) as i32;
        if flat2_mask != 0 {
            flat2_p[0] = _mm_add_epi16(sum_p_0, _mm_add_epi16(work0_0, q[0]));
            flat2_q[0] = _mm_add_epi16(sum_p_0, _mm_add_epi16(_mm_srli_si128::<8>(work0_0), pq[0]));
            flat2_p[1] = _mm_add_epi16(sum_p, work0_1);
            flat2_q[1] = _mm_add_epi16(sum_q, _mm_srli_si128::<8>(work0_1));
            flat2_pq[0] = _mm_srli_epi16::<{ 4 }>(_mm_unpacklo_epi64(flat2_p[0], flat2_q[0]));
            flat2_pq[1] = _mm_srli_epi16::<{ 4 }>(_mm_unpacklo_epi64(flat2_p[1], flat2_q[1]));
            sum_p = _mm_sub_epi16(sum_p, q[4]);
            sum_q = _mm_sub_epi16(sum_q, pq[4]);
            sum_p6 = _mm_add_epi16(sum_p6, pq[6]);
            work0 = _mm_add_epi16(sum_p6, _mm_add_epi16(pq[2], _mm_add_epi16(pq[3], pq[1])));
            flat2_p[2] = _mm_add_epi16(sum_p, work0);
            flat2_q[2] = _mm_add_epi16(sum_q, _mm_srli_si128::<8>(work0));
            flat2_pq[2] = _mm_srli_epi16::<{ 4 }>(_mm_unpacklo_epi64(flat2_p[2], flat2_q[2]));
            sum_p6 = _mm_add_epi16(sum_p6, pq[6]);
            sum_p = _mm_sub_epi16(sum_p, q[3]);
            sum_q = _mm_sub_epi16(sum_q, pq[3]);
            work0 = _mm_add_epi16(sum_p6, _mm_add_epi16(pq[3], _mm_add_epi16(pq[4], pq[2])));
            flat2_p[3] = _mm_add_epi16(sum_p, work0);
            flat2_q[3] = _mm_add_epi16(sum_q, _mm_srli_si128::<8>(work0));
            flat2_pq[3] = _mm_srli_epi16::<{ 4 }>(_mm_unpacklo_epi64(flat2_p[3], flat2_q[3]));
            sum_p6 = _mm_add_epi16(sum_p6, pq[6]);
            sum_p = _mm_sub_epi16(sum_p, q[2]);
            sum_q = _mm_sub_epi16(sum_q, pq[2]);
            work0 = _mm_add_epi16(sum_p6, _mm_add_epi16(pq[4], _mm_add_epi16(pq[5], pq[3])));
            flat2_p[4] = _mm_add_epi16(sum_p, work0);
            flat2_q[4] = _mm_add_epi16(sum_q, _mm_srli_si128::<8>(work0));
            flat2_pq[4] = _mm_srli_epi16::<{ 4 }>(_mm_unpacklo_epi64(flat2_p[4], flat2_q[4]));
            sum_p6 = _mm_add_epi16(sum_p6, pq[6]);
            sum_p = _mm_sub_epi16(sum_p, q[1]);
            sum_q = _mm_sub_epi16(sum_q, pq[1]);
            work0 = _mm_add_epi16(sum_p6, _mm_add_epi16(pq[5], _mm_add_epi16(pq[6], pq[4])));
            flat2_p[5] = _mm_add_epi16(sum_p, work0);
            flat2_q[5] = _mm_add_epi16(sum_q, _mm_srli_si128::<8>(work0));
            flat2_pq[5] = _mm_srli_epi16::<{ 4 }>(_mm_unpacklo_epi64(flat2_p[5], flat2_q[5]));
        } // flat2
          // ~~~~~~~~~~ apply flat ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
          // highbd_filter8
        pq[0] = _mm_unpacklo_epi64(ps0ps1, qs0qs1);
        pq[1] = _mm_unpackhi_epi64(ps0ps1, qs0qs1);
        {
            i = 0;
            while i < 3 {
                pq[i as usize] = _mm_andnot_si128(flat, pq[i as usize]);
                flat_pq[i as usize] = _mm_and_si128(flat, flat_pq[i as usize]);
                pq[i as usize] = _mm_or_si128(pq[i as usize], flat_pq[i as usize]);
                i += 1;
            }
        }
        // wide flat
        // ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
        if flat2_mask != 0 {
            {
                i = 0;
                while i < 6 {
                    pq[i as usize] = _mm_andnot_si128(flat2, pq[i as usize]);
                    flat2_pq[i as usize] = _mm_and_si128(flat2, flat2_pq[i as usize]);
                    pq[i as usize] = _mm_or_si128(pq[i as usize], flat2_pq[i as usize]);
                    i += 1;
                }
            }
        }
    } else {
        // full list of pq values
        pq[0] = _mm_unpacklo_epi64(ps0ps1, qs0qs1);
        pq[1] = _mm_unpackhi_epi64(ps0ps1, qs0qs1);
    }
}

#[inline]
#[target_feature(enable = "sse2")]
fn aom_highbd_lpf_horizontal_14_sse2_body<_F0: Fn(usize, isize) -> __m128i, _F1: Fn(isize, i64)>(
    (_op1, _op4, pitch, bd): (_F0, _F1, i32, i32),
    _op0: impl Fn(isize) -> i64,
) {
    let mut p: [__m128i; 7] = [_mm_setzero_si128(); 7];
    let mut q: [__m128i; 7] = [_mm_setzero_si128(); 7];
    let mut pq: [__m128i; 7] = [_mm_setzero_si128(); 7];
    let mut i: i32 = 0;
    {
        i = 0;
        while i < 7 {
            p[i as usize] = _mm_cvtsi64_si128(_op0(-(((i + 1) * pitch) as isize) * 2_isize));
            q[i as usize] = _mm_cvtsi64_si128(_op0(((i * pitch) as isize) * 2_isize));
            i += 1;
        }
    }
    highbd_lpf_internal_14_sse2_ref_body(
        (&p, &q, &mut pq, bd),
        |_r0| _op1(0, _r0),
        |_r0| _op1(1, _r0),
        |_r0| _op1(2, _r0),
    );
    {
        i = 0;
        while i < 6 {
            _op4(
                -(((i + 1) * pitch) as isize) * 2_isize,
                _mm_cvtsi128_si64(pq[i as usize]),
            );
            _op4(
                ((i * pitch) as isize) * 2_isize,
                _mm_cvtsi128_si64(_mm_srli_si128::<8>(pq[i as usize])),
            );
            i += 1;
        }
    }
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_lpf_horizontal_14_sse2(
    s: *mut u16,
    pitch: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
    bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`s`, `blimit`, `limit`, `thresh`) are valid for the region and alignment accessed by `aom_highbd_lpf_horizontal_14_sse2`.
    aom_highbd_lpf_horizontal_14_sse2_body(
        (_rda_n([blimit, limit, thresh]), _wru_b(s), pitch, bd),
        _rdu_b(s.cast_const()),
    );
}

#[inline]
#[target_feature(enable = "sse2")]
fn highbd_lpf_internal_14_dual_sse2_ref_body(
    (p, q, bd): (&mut [__m128i; 7], &mut [__m128i; 7], i32),
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize) -> __m128i,
    _op2: impl Fn(isize) -> __m128i,
    _op3: impl Fn(isize) -> __m128i,
    _op4: impl Fn(isize) -> __m128i,
    _op5: impl Fn(isize) -> __m128i,
) {
    let mut blimit: __m128i = _mm_setzero_si128();
    let mut limit: __m128i = _mm_setzero_si128();
    let mut thresh: __m128i = _mm_setzero_si128();
    let mut t80: __m128i = _mm_setzero_si128();
    let zero: __m128i = _mm_setzero_si128();
    get_limit_dual_ref_body(
        (bd, &mut blimit, &mut limit, &mut thresh, &mut t80),
        &_op0,
        &_op1,
        &_op2,
        &_op3,
        &_op4,
        &_op5,
    );
    let mut mask: __m128i = _mm_setzero_si128();
    highbd_filter_mask_dual_core(
        (&p[..4]).try_into().unwrap(),
        (&q[..4]).try_into().unwrap(),
        limit,
        blimit,
        &mut mask,
    );
    let mut flat: __m128i = _mm_setzero_si128();
    let mut flat2: __m128i = _mm_setzero_si128();
    highbd_flat_mask4_dual_sse2_core(&*p, &*q, &mut flat, &mut flat2, bd);
    flat = _mm_and_si128(flat, mask);
    flat2 = _mm_and_si128(flat2, flat);
    let mut ps: [__m128i; 2] = [_mm_setzero_si128(); 2];
    let mut qs: [__m128i; 2] = [_mm_setzero_si128(); 2];
    highbd_filter4_dual_sse2_core(
        (&p[..2]).try_into().unwrap(),
        (&q[..2]).try_into().unwrap(),
        &mut ps,
        &mut qs,
        mask,
        thresh,
        bd,
        t80,
    );
    // flat and wide flat calculations
    // if flat ==0 then flat2 is zero as well and we don't need any calc below
    // sse4.1 if (0==_mm_test_all_zeros(flat,ff))
    if 0xffff != _mm_movemask_epi8(_mm_cmpeq_epi16(flat, zero)) {
        let mut flat_p: [__m128i; 3] = [_mm_setzero_si128(); 3];
        let mut flat_q: [__m128i; 3] = [_mm_setzero_si128(); 3];
        let mut flat2_p: [__m128i; 6] = [_mm_setzero_si128(); 6];
        let mut flat2_q: [__m128i; 6] = [_mm_setzero_si128(); 6];
        let eight: __m128i = _mm_set1_epi16(8);
        let four: __m128i = _mm_set1_epi16(4);
        let mut sum_p_0: __m128i = _mm_add_epi16(p[5], _mm_add_epi16(p[4], p[3]));
        let mut sum_q: __m128i = _mm_add_epi16(q[5], _mm_add_epi16(q[4], q[3]));
        let mut sum_lp: __m128i = _mm_add_epi16(p[0], _mm_add_epi16(p[2], p[1]));
        sum_p_0 = _mm_add_epi16(sum_p_0, sum_lp);
        let mut sum_lq: __m128i = _mm_add_epi16(q[0], _mm_add_epi16(q[2], q[1]));
        sum_q = _mm_add_epi16(sum_q, sum_lq);
        sum_p_0 = _mm_add_epi16(eight, _mm_add_epi16(sum_p_0, sum_q));
        sum_lp = _mm_add_epi16(four, _mm_add_epi16(sum_lp, sum_lq));
        flat_p[0] = _mm_srli_epi16::<{ 3 }>(_mm_add_epi16(sum_lp, _mm_add_epi16(p[3], p[0])));
        flat_q[0] = _mm_srli_epi16::<{ 3 }>(_mm_add_epi16(sum_lp, _mm_add_epi16(q[3], q[0])));
        let mut sum_p6: __m128i = _mm_add_epi16(p[6], p[6]);
        let mut sum_q6: __m128i = _mm_add_epi16(q[6], q[6]);
        let mut sum_p3: __m128i = _mm_add_epi16(p[3], p[3]);
        let mut sum_q3: __m128i = _mm_add_epi16(q[3], q[3]);
        sum_q = _mm_sub_epi16(sum_p_0, p[5]);
        let mut sum_p: __m128i = _mm_sub_epi16(sum_p_0, q[5]);
        sum_lq = _mm_sub_epi16(sum_lp, p[2]);
        sum_lp = _mm_sub_epi16(sum_lp, q[2]);
        flat_p[1] = _mm_srli_epi16::<{ 3 }>(_mm_add_epi16(sum_lp, _mm_add_epi16(sum_p3, p[1])));
        flat_q[1] = _mm_srli_epi16::<{ 3 }>(_mm_add_epi16(sum_lq, _mm_add_epi16(sum_q3, q[1])));
        sum_lp = _mm_sub_epi16(sum_lp, q[1]);
        sum_lq = _mm_sub_epi16(sum_lq, p[1]);
        sum_p3 = _mm_add_epi16(sum_p3, p[3]);
        sum_q3 = _mm_add_epi16(sum_q3, q[3]);
        flat_p[2] = _mm_srli_epi16::<{ 3 }>(_mm_add_epi16(sum_lp, _mm_add_epi16(sum_p3, p[2])));
        flat_q[2] = _mm_srli_epi16::<{ 3 }>(_mm_add_epi16(sum_lq, _mm_add_epi16(sum_q3, q[2])));
        let mut flat2_mask: i32 =
            (0xffff != _mm_movemask_epi8(_mm_cmpeq_epi16(flat2, zero))) as i32;
        if flat2_mask != 0 {
            flat2_p[0] = _mm_srli_epi16::<{ 4 }>(_mm_add_epi16(
                sum_p_0,
                _mm_add_epi16(_mm_add_epi16(p[6], p[0]), _mm_add_epi16(p[1], q[0])),
            ));
            flat2_q[0] = _mm_srli_epi16::<{ 4 }>(_mm_add_epi16(
                sum_p_0,
                _mm_add_epi16(_mm_add_epi16(q[6], q[0]), _mm_add_epi16(p[0], q[1])),
            ));
            flat2_p[1] = _mm_srli_epi16::<{ 4 }>(_mm_add_epi16(
                sum_p,
                _mm_add_epi16(sum_p6, _mm_add_epi16(p[1], _mm_add_epi16(p[2], p[0]))),
            ));
            flat2_q[1] = _mm_srli_epi16::<{ 4 }>(_mm_add_epi16(
                sum_q,
                _mm_add_epi16(sum_q6, _mm_add_epi16(q[1], _mm_add_epi16(q[0], q[2]))),
            ));
            sum_p6 = _mm_add_epi16(sum_p6, p[6]);
            sum_q6 = _mm_add_epi16(sum_q6, q[6]);
            sum_p = _mm_sub_epi16(sum_p, q[4]);
            sum_q = _mm_sub_epi16(sum_q, p[4]);
            flat2_p[2] = _mm_srli_epi16::<{ 4 }>(_mm_add_epi16(
                sum_p,
                _mm_add_epi16(sum_p6, _mm_add_epi16(p[2], _mm_add_epi16(p[3], p[1]))),
            ));
            flat2_q[2] = _mm_srli_epi16::<{ 4 }>(_mm_add_epi16(
                sum_q,
                _mm_add_epi16(sum_q6, _mm_add_epi16(q[2], _mm_add_epi16(q[1], q[3]))),
            ));
            sum_p6 = _mm_add_epi16(sum_p6, p[6]);
            sum_q6 = _mm_add_epi16(sum_q6, q[6]);
            sum_p = _mm_sub_epi16(sum_p, q[3]);
            sum_q = _mm_sub_epi16(sum_q, p[3]);
            flat2_p[3] = _mm_srli_epi16::<{ 4 }>(_mm_add_epi16(
                sum_p,
                _mm_add_epi16(sum_p6, _mm_add_epi16(p[3], _mm_add_epi16(p[4], p[2]))),
            ));
            flat2_q[3] = _mm_srli_epi16::<{ 4 }>(_mm_add_epi16(
                sum_q,
                _mm_add_epi16(sum_q6, _mm_add_epi16(q[3], _mm_add_epi16(q[2], q[4]))),
            ));
            sum_p6 = _mm_add_epi16(sum_p6, p[6]);
            sum_q6 = _mm_add_epi16(sum_q6, q[6]);
            sum_p = _mm_sub_epi16(sum_p, q[2]);
            sum_q = _mm_sub_epi16(sum_q, p[2]);
            flat2_p[4] = _mm_srli_epi16::<{ 4 }>(_mm_add_epi16(
                sum_p,
                _mm_add_epi16(sum_p6, _mm_add_epi16(p[4], _mm_add_epi16(p[5], p[3]))),
            ));
            flat2_q[4] = _mm_srli_epi16::<{ 4 }>(_mm_add_epi16(
                sum_q,
                _mm_add_epi16(sum_q6, _mm_add_epi16(q[4], _mm_add_epi16(q[3], q[5]))),
            ));
            sum_p6 = _mm_add_epi16(sum_p6, p[6]);
            sum_q6 = _mm_add_epi16(sum_q6, q[6]);
            sum_p = _mm_sub_epi16(sum_p, q[1]);
            sum_q = _mm_sub_epi16(sum_q, p[1]);
            flat2_p[5] = _mm_srli_epi16::<{ 4 }>(_mm_add_epi16(
                sum_p,
                _mm_add_epi16(sum_p6, _mm_add_epi16(p[5], _mm_add_epi16(p[6], p[4]))),
            ));
            flat2_q[5] = _mm_srli_epi16::<{ 4 }>(_mm_add_epi16(
                sum_q,
                _mm_add_epi16(sum_q6, _mm_add_epi16(q[5], _mm_add_epi16(q[4], q[6]))),
            ));
        }
        // highbd_filter8
        let mut i: i32 = 0;
        {
            i = 0;
            while i < 2 {
                ps[i as usize] = _mm_andnot_si128(flat, ps[i as usize]);
                flat_p[i as usize] = _mm_and_si128(flat, flat_p[i as usize]);
                p[i as usize] = _mm_or_si128(ps[i as usize], flat_p[i as usize]);
                qs[i as usize] = _mm_andnot_si128(flat, qs[i as usize]);
                flat_q[i as usize] = _mm_and_si128(flat, flat_q[i as usize]);
                q[i as usize] = _mm_or_si128(qs[i as usize], flat_q[i as usize]);
                i += 1;
            }
        }
        p[2] = _mm_andnot_si128(flat, p[2]);
        //  p2 remains unchanged if !(flat && mask)
        flat_p[2] = _mm_and_si128(flat, flat_p[2]);
        //  when (flat && mask)
        p[2] = _mm_or_si128(p[2], flat_p[2]); // full list of p2 values
        q[2] = _mm_andnot_si128(flat, q[2]);
        flat_q[2] = _mm_and_si128(flat, flat_q[2]);
        q[2] = _mm_or_si128(q[2], flat_q[2]); // full list of q2 values
        {
            i = 0;
            while i < 2 {
                ps[i as usize] = _mm_andnot_si128(flat, ps[i as usize]);
                flat_p[i as usize] = _mm_and_si128(flat, flat_p[i as usize]);
                p[i as usize] = _mm_or_si128(ps[i as usize], flat_p[i as usize]);
                qs[i as usize] = _mm_andnot_si128(flat, qs[i as usize]);
                flat_q[i as usize] = _mm_and_si128(flat, flat_q[i as usize]);
                q[i as usize] = _mm_or_si128(qs[i as usize], flat_q[i as usize]);
                i += 1;
            }
        }
        // highbd_filter16
        if flat2_mask != 0 {
            {
                i = 0;
                while i < 6 {
                    //  p[i] remains unchanged if !(flat2 && flat && mask)
                    p[i as usize] = _mm_andnot_si128(flat2, p[i as usize]);
                    flat2_p[i as usize] = _mm_and_si128(flat2, flat2_p[i as usize]);
                    //  get values for when (flat2 && flat && mask)
                    p[i as usize] = _mm_or_si128(p[i as usize], flat2_p[i as usize]); // full list of p values
                    q[i as usize] = _mm_andnot_si128(flat2, q[i as usize]);
                    flat2_q[i as usize] = _mm_and_si128(flat2, flat2_q[i as usize]);
                    q[i as usize] = _mm_or_si128(q[i as usize], flat2_q[i as usize]);
                    i += 1;
                }
            }
        }
    } else {
        p[0] = ps[0];
        q[0] = qs[0];
        p[1] = ps[1];
        q[1] = qs[1];
    }
}

#[inline]
#[target_feature(enable = "sse2")]
fn highbd_lpf_internal_14_dual_sse2_simd_1(
    bd: i32,
    mask_out: &mut __m128i,
    p: &mut [__m128i; 7],
    q: &mut [__m128i; 7],
    _in128: [__m128i; 5],
) {
    let mut mask: __m128i = *mask_out;
    let [blimit, limit, t80, thresh, zero] = _in128;
    highbd_filter_mask_dual_core(
        (&p[..4]).try_into().unwrap(),
        (&q[..4]).try_into().unwrap(),
        limit,
        blimit,
        &mut mask,
    );
    let mut flat: __m128i = _mm_setzero_si128();
    let mut flat2: __m128i = _mm_setzero_si128();
    highbd_flat_mask4_dual_sse2_core(&*p, &*q, &mut flat, &mut flat2, bd);
    flat = _mm_and_si128(flat, mask);
    flat2 = _mm_and_si128(flat2, flat);
    let mut ps: [__m128i; 2] = [_mm_setzero_si128(); 2];
    let mut qs: [__m128i; 2] = [_mm_setzero_si128(); 2];
    highbd_filter4_dual_sse2_core(
        (&p[..2]).try_into().unwrap(),
        (&q[..2]).try_into().unwrap(),
        &mut ps,
        &mut qs,
        mask,
        thresh,
        bd,
        t80,
    );
    // flat and wide flat calculations
    // if flat ==0 then flat2 is zero as well and we don't need any calc below
    // sse4.1 if (0==_mm_test_all_zeros(flat,ff))
    if 0xffff != _mm_movemask_epi8(_mm_cmpeq_epi16(flat, zero)) {
        let mut flat_p: [__m128i; 3] = [_mm_setzero_si128(); 3];
        let mut flat_q: [__m128i; 3] = [_mm_setzero_si128(); 3];
        let mut flat2_p: [__m128i; 6] = [_mm_setzero_si128(); 6];
        let mut flat2_q: [__m128i; 6] = [_mm_setzero_si128(); 6];
        let eight: __m128i = _mm_set1_epi16(8);
        let four: __m128i = _mm_set1_epi16(4);
        let mut sum_p_0: __m128i = _mm_add_epi16(p[5], _mm_add_epi16(p[4], p[3]));
        let mut sum_q: __m128i = _mm_add_epi16(q[5], _mm_add_epi16(q[4], q[3]));
        let mut sum_lp: __m128i = _mm_add_epi16(p[0], _mm_add_epi16(p[2], p[1]));
        sum_p_0 = _mm_add_epi16(sum_p_0, sum_lp);
        let mut sum_lq: __m128i = _mm_add_epi16(q[0], _mm_add_epi16(q[2], q[1]));
        sum_q = _mm_add_epi16(sum_q, sum_lq);
        sum_p_0 = _mm_add_epi16(eight, _mm_add_epi16(sum_p_0, sum_q));
        sum_lp = _mm_add_epi16(four, _mm_add_epi16(sum_lp, sum_lq));
        flat_p[0] = _mm_srli_epi16::<{ 3 }>(_mm_add_epi16(sum_lp, _mm_add_epi16(p[3], p[0])));
        flat_q[0] = _mm_srli_epi16::<{ 3 }>(_mm_add_epi16(sum_lp, _mm_add_epi16(q[3], q[0])));
        let mut sum_p6: __m128i = _mm_add_epi16(p[6], p[6]);
        let mut sum_q6: __m128i = _mm_add_epi16(q[6], q[6]);
        let mut sum_p3: __m128i = _mm_add_epi16(p[3], p[3]);
        let mut sum_q3: __m128i = _mm_add_epi16(q[3], q[3]);
        sum_q = _mm_sub_epi16(sum_p_0, p[5]);
        let mut sum_p: __m128i = _mm_sub_epi16(sum_p_0, q[5]);
        sum_lq = _mm_sub_epi16(sum_lp, p[2]);
        sum_lp = _mm_sub_epi16(sum_lp, q[2]);
        flat_p[1] = _mm_srli_epi16::<{ 3 }>(_mm_add_epi16(sum_lp, _mm_add_epi16(sum_p3, p[1])));
        flat_q[1] = _mm_srli_epi16::<{ 3 }>(_mm_add_epi16(sum_lq, _mm_add_epi16(sum_q3, q[1])));
        sum_lp = _mm_sub_epi16(sum_lp, q[1]);
        sum_lq = _mm_sub_epi16(sum_lq, p[1]);
        sum_p3 = _mm_add_epi16(sum_p3, p[3]);
        sum_q3 = _mm_add_epi16(sum_q3, q[3]);
        flat_p[2] = _mm_srli_epi16::<{ 3 }>(_mm_add_epi16(sum_lp, _mm_add_epi16(sum_p3, p[2])));
        flat_q[2] = _mm_srli_epi16::<{ 3 }>(_mm_add_epi16(sum_lq, _mm_add_epi16(sum_q3, q[2])));
        let mut flat2_mask: i32 =
            (0xffff != _mm_movemask_epi8(_mm_cmpeq_epi16(flat2, zero))) as i32;
        if flat2_mask != 0 {
            flat2_p[0] = _mm_srli_epi16::<{ 4 }>(_mm_add_epi16(
                sum_p_0,
                _mm_add_epi16(_mm_add_epi16(p[6], p[0]), _mm_add_epi16(p[1], q[0])),
            ));
            flat2_q[0] = _mm_srli_epi16::<{ 4 }>(_mm_add_epi16(
                sum_p_0,
                _mm_add_epi16(_mm_add_epi16(q[6], q[0]), _mm_add_epi16(p[0], q[1])),
            ));
            flat2_p[1] = _mm_srli_epi16::<{ 4 }>(_mm_add_epi16(
                sum_p,
                _mm_add_epi16(sum_p6, _mm_add_epi16(p[1], _mm_add_epi16(p[2], p[0]))),
            ));
            flat2_q[1] = _mm_srli_epi16::<{ 4 }>(_mm_add_epi16(
                sum_q,
                _mm_add_epi16(sum_q6, _mm_add_epi16(q[1], _mm_add_epi16(q[0], q[2]))),
            ));
            sum_p6 = _mm_add_epi16(sum_p6, p[6]);
            sum_q6 = _mm_add_epi16(sum_q6, q[6]);
            sum_p = _mm_sub_epi16(sum_p, q[4]);
            sum_q = _mm_sub_epi16(sum_q, p[4]);
            flat2_p[2] = _mm_srli_epi16::<{ 4 }>(_mm_add_epi16(
                sum_p,
                _mm_add_epi16(sum_p6, _mm_add_epi16(p[2], _mm_add_epi16(p[3], p[1]))),
            ));
            flat2_q[2] = _mm_srli_epi16::<{ 4 }>(_mm_add_epi16(
                sum_q,
                _mm_add_epi16(sum_q6, _mm_add_epi16(q[2], _mm_add_epi16(q[1], q[3]))),
            ));
            sum_p6 = _mm_add_epi16(sum_p6, p[6]);
            sum_q6 = _mm_add_epi16(sum_q6, q[6]);
            sum_p = _mm_sub_epi16(sum_p, q[3]);
            sum_q = _mm_sub_epi16(sum_q, p[3]);
            flat2_p[3] = _mm_srli_epi16::<{ 4 }>(_mm_add_epi16(
                sum_p,
                _mm_add_epi16(sum_p6, _mm_add_epi16(p[3], _mm_add_epi16(p[4], p[2]))),
            ));
            flat2_q[3] = _mm_srli_epi16::<{ 4 }>(_mm_add_epi16(
                sum_q,
                _mm_add_epi16(sum_q6, _mm_add_epi16(q[3], _mm_add_epi16(q[2], q[4]))),
            ));
            sum_p6 = _mm_add_epi16(sum_p6, p[6]);
            sum_q6 = _mm_add_epi16(sum_q6, q[6]);
            sum_p = _mm_sub_epi16(sum_p, q[2]);
            sum_q = _mm_sub_epi16(sum_q, p[2]);
            flat2_p[4] = _mm_srli_epi16::<{ 4 }>(_mm_add_epi16(
                sum_p,
                _mm_add_epi16(sum_p6, _mm_add_epi16(p[4], _mm_add_epi16(p[5], p[3]))),
            ));
            flat2_q[4] = _mm_srli_epi16::<{ 4 }>(_mm_add_epi16(
                sum_q,
                _mm_add_epi16(sum_q6, _mm_add_epi16(q[4], _mm_add_epi16(q[3], q[5]))),
            ));
            sum_p6 = _mm_add_epi16(sum_p6, p[6]);
            sum_q6 = _mm_add_epi16(sum_q6, q[6]);
            sum_p = _mm_sub_epi16(sum_p, q[1]);
            sum_q = _mm_sub_epi16(sum_q, p[1]);
            flat2_p[5] = _mm_srli_epi16::<{ 4 }>(_mm_add_epi16(
                sum_p,
                _mm_add_epi16(sum_p6, _mm_add_epi16(p[5], _mm_add_epi16(p[6], p[4]))),
            ));
            flat2_q[5] = _mm_srli_epi16::<{ 4 }>(_mm_add_epi16(
                sum_q,
                _mm_add_epi16(sum_q6, _mm_add_epi16(q[5], _mm_add_epi16(q[4], q[6]))),
            ));
        }
        // highbd_filter8
        let mut i: i32 = 0;
        {
            i = 0;
            while i < 2 {
                ps[i as usize] = _mm_andnot_si128(flat, ps[i as usize]);
                flat_p[i as usize] = _mm_and_si128(flat, flat_p[i as usize]);
                p[i as usize] = _mm_or_si128(ps[i as usize], flat_p[i as usize]);
                qs[i as usize] = _mm_andnot_si128(flat, qs[i as usize]);
                flat_q[i as usize] = _mm_and_si128(flat, flat_q[i as usize]);
                q[i as usize] = _mm_or_si128(qs[i as usize], flat_q[i as usize]);
                i += 1;
            }
        }
        p[2] = _mm_andnot_si128(flat, p[2]);
        //  p2 remains unchanged if !(flat && mask)
        flat_p[2] = _mm_and_si128(flat, flat_p[2]);
        //  when (flat && mask)
        p[2] = _mm_or_si128(p[2], flat_p[2]); // full list of p2 values
        q[2] = _mm_andnot_si128(flat, q[2]);
        flat_q[2] = _mm_and_si128(flat, flat_q[2]);
        q[2] = _mm_or_si128(q[2], flat_q[2]); // full list of q2 values
        {
            i = 0;
            while i < 2 {
                ps[i as usize] = _mm_andnot_si128(flat, ps[i as usize]);
                flat_p[i as usize] = _mm_and_si128(flat, flat_p[i as usize]);
                p[i as usize] = _mm_or_si128(ps[i as usize], flat_p[i as usize]);
                qs[i as usize] = _mm_andnot_si128(flat, qs[i as usize]);
                flat_q[i as usize] = _mm_and_si128(flat, flat_q[i as usize]);
                q[i as usize] = _mm_or_si128(qs[i as usize], flat_q[i as usize]);
                i += 1;
            }
        }
        // highbd_filter16
        if flat2_mask != 0 {
            {
                i = 0;
                while i < 6 {
                    //  p[i] remains unchanged if !(flat2 && flat && mask)
                    p[i as usize] = _mm_andnot_si128(flat2, p[i as usize]);
                    flat2_p[i as usize] = _mm_and_si128(flat2, flat2_p[i as usize]);
                    //  get values for when (flat2 && flat && mask)
                    p[i as usize] = _mm_or_si128(p[i as usize], flat2_p[i as usize]); // full list of p values
                    q[i as usize] = _mm_andnot_si128(flat2, q[i as usize]);
                    flat2_q[i as usize] = _mm_and_si128(flat2, flat2_q[i as usize]);
                    q[i as usize] = _mm_or_si128(q[i as usize], flat2_q[i as usize]);
                    i += 1;
                }
            }
        }
    } else {
        p[0] = ps[0];
        q[0] = qs[0];
        p[1] = ps[1];
        q[1] = qs[1];
    }
    *mask_out = mask;
}

#[inline]
#[target_feature(enable = "sse2")]
fn aom_highbd_lpf_horizontal_14_dual_sse2_body<
    _F0: Fn(isize) -> __m128i,
    _F1: Fn(isize, __m128i),
>(
    (_op0, _op7, pitch, bd): (_F0, _F1, i32, i32),
    _op1: impl Fn(usize, isize) -> __m128i,
) {
    let mut p: [__m128i; 7] = [_mm_setzero_si128(); 7];
    let mut q: [__m128i; 7] = [_mm_setzero_si128(); 7];
    let mut i: i32 = 0;
    load_highbd_pixel_ref_body((7, pitch, &mut p, &mut q), &_op0);
    highbd_lpf_internal_14_dual_sse2_ref_body(
        (&mut p, &mut q, bd),
        |_r0| _op1(0, _r0),
        |_r0| _op1(1, _r0),
        |_r0| _op1(2, _r0),
        |_r0| _op1(3, _r0),
        |_r0| _op1(4, _r0),
        |_r0| _op1(5, _r0),
    );
    {
        i = 0;
        while i < 6 {
            _op7(-(((i + 1) * pitch) as isize) * 2_isize, p[i as usize]);
            _op7(((i * pitch) as isize) * 2_isize, q[i as usize]);
            i += 1;
        }
    }
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_lpf_horizontal_14_dual_sse2(
    s: *mut u16,
    pitch: i32,
    _blimit0: *const u8,
    _limit0: *const u8,
    _thresh0: *const u8,
    _blimit1: *const u8,
    _limit1: *const u8,
    _thresh1: *const u8,
    bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`s`, `_blimit0`, `_limit0`, `_thresh0`, `_blimit1`, `_limit1`, `_thresh1`) are valid for the region and alignment accessed by `aom_highbd_lpf_horizontal_14_dual_sse2`.
    aom_highbd_lpf_horizontal_14_dual_sse2_body(
        (_rdu_b(s.cast_const()), _wru_b(s), pitch, bd),
        _rda_n([_blimit0, _blimit1, _limit0, _limit1, _thresh0, _thresh1]),
    );
}

#[inline]
#[target_feature(enable = "sse2")]
fn highbd_lpf_internal_6_sse2_ref_body(
    (p2, p1, p0, q0, q1, q2, p1p0_out, q1q0_out, bd): (
        __m128i,
        __m128i,
        __m128i,
        __m128i,
        __m128i,
        __m128i,
        &mut __m128i,
        &mut __m128i,
        i32,
    ),
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize) -> __m128i,
    _op2: impl Fn(isize) -> __m128i,
) {
    let mut blimit: __m128i = _mm_setzero_si128();
    let mut limit: __m128i = _mm_setzero_si128();
    let mut thresh: __m128i = _mm_setzero_si128();
    let mut mask: __m128i = _mm_setzero_si128();
    let mut hev: __m128i = _mm_setzero_si128();
    let mut flat: __m128i;
    let mut pq: [__m128i; 3] = [_mm_setzero_si128(); 3];
    let mut p1p0: __m128i = _mm_setzero_si128();
    let mut q1q0: __m128i = _mm_setzero_si128();
    let mut abs_p1p0: __m128i = _mm_setzero_si128();
    let mut ps1ps0: __m128i;
    let mut qs1qs0: __m128i;
    let mut flat_p1p0: __m128i;
    let mut flat_q0q1: __m128i;
    pq[0] = _mm_unpacklo_epi64(p0, q0);
    pq[1] = _mm_unpacklo_epi64(p1, q1);
    pq[2] = _mm_unpacklo_epi64(p2, q2);
    let zero: __m128i = _mm_setzero_si128();
    let four: __m128i = _mm_set1_epi16(4);
    let mut t80: __m128i = _mm_setzero_si128();
    let one: __m128i = _mm_set1_epi16(0x1);
    get_limit_ref_body(
        (bd, &mut blimit, &mut limit, &mut thresh, &mut t80),
        &_op0,
        &_op1,
        &_op2,
    );
    highbd_hev_filter_mask_x_sse2_core(
        &pq,
        3,
        &mut p1p0,
        &mut q1q0,
        &mut abs_p1p0,
        limit,
        blimit,
        thresh,
        &mut hev,
        &mut mask,
    );
    // lp filter
    highbd_filter4_sse2_core(p1p0, q1q0, hev, mask, q1q0_out, p1p0_out, t80, bd);
    // flat_mask
    flat = _mm_max_epi16(abs_diff16(pq[2], pq[0]), abs_p1p0);
    flat = _mm_max_epi16(flat, _mm_srli_si128::<8>(flat));
    flat = _mm_subs_epu16(flat, _mm_sll_epi16(one, _mm_cvtsi32_si128(bd - 8)));
    flat = _mm_cmpeq_epi16(flat, zero);
    flat = _mm_and_si128(flat, mask);
    // replicate for the further "merged variables" usage
    flat = _mm_unpacklo_epi64(flat, flat);
    // 5 tap filter
    // need it only if flat !=0
    if 0xffff != _mm_movemask_epi8(_mm_cmpeq_epi16(flat, zero)) {
        let mut workp_a: __m128i;
        let mut workp_b: __m128i;
        let mut workp_c: __m128i;
        let mut pq0x2_pq1: __m128i;
        let mut pq1_pq2: __m128i;
        // op1
        pq0x2_pq1 = _mm_add_epi16(_mm_add_epi16(pq[0], pq[0]), pq[1]); // p0 *2 + p1
        pq1_pq2 = _mm_add_epi16(pq[1], pq[2]); // p1 + p2
        workp_a = _mm_add_epi16(_mm_add_epi16(pq0x2_pq1, four), pq1_pq2); // p2 + p0 * 2 + p1 * 2 + 4
        workp_b = _mm_add_epi16(_mm_add_epi16(pq[2], pq[2]), q0);
        workp_b = _mm_add_epi16(workp_a, workp_b); // p2 * 3 + p1 * 2 + p0 * 2 + q0 + 4
                                                   // op0
        workp_c = _mm_srli_si128::<8>(pq0x2_pq1); // q0 * 2 + q1
        workp_a = _mm_add_epi16(workp_a, workp_c); // p2 + p0 * 2 + p1 * 2 + q0 * 2 + q1 + 4
        workp_b = _mm_unpacklo_epi64(workp_a, workp_b);
        flat_p1p0 = _mm_srli_epi16::<{ 3 }>(workp_b);
        // oq0
        workp_a = _mm_sub_epi16(_mm_sub_epi16(workp_a, pq[2]), pq[1]); // p0 * 2 + p1  + q0 * 2 + q1 + 4
        workp_b = _mm_srli_si128::<8>(pq1_pq2);
        workp_a = _mm_add_epi16(workp_a, workp_b); // p0 * 2 + p1  + q0 * 2 + q1 * 2 + q2 + 4
                                                   // workp_shft0 = _mm_srli_epi16(workp_a, 3);
                                                   // oq1
        workp_c = _mm_sub_epi16(_mm_sub_epi16(workp_a, pq[1]), pq[0]); // p0   + q0 * 2 + q1 * 2 + q2 + 4
        workp_b = _mm_add_epi16(q2, q2);
        workp_b = _mm_add_epi16(workp_c, workp_b); // p0  + q0 * 2 + q1 * 2 + q2 * 3 + 4
        workp_a = _mm_unpacklo_epi64(workp_a, workp_b);
        flat_q0q1 = _mm_srli_epi16::<{ 3 }>(workp_a);
        qs1qs0 = _mm_andnot_si128(flat, *q1q0_out);
        q1q0 = _mm_and_si128(flat, flat_q0q1);
        *q1q0_out = _mm_or_si128(qs1qs0, q1q0);
        ps1ps0 = _mm_andnot_si128(flat, *p1p0_out);
        p1p0 = _mm_and_si128(flat, flat_p1p0);
        *p1p0_out = _mm_or_si128(ps1ps0, p1p0);
    }
}

#[inline]
#[target_feature(enable = "sse2")]
fn highbd_lpf_internal_6_dual_sse2_ref_body(
    (p2, p1, p0, q0, q1, q2, bd): (
        __m128i,
        &mut __m128i,
        &mut __m128i,
        &mut __m128i,
        &mut __m128i,
        __m128i,
        i32,
    ),
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize) -> __m128i,
    _op2: impl Fn(isize) -> __m128i,
    _op3: impl Fn(isize) -> __m128i,
    _op4: impl Fn(isize) -> __m128i,
    _op5: impl Fn(isize) -> __m128i,
) {
    let zero: __m128i = _mm_setzero_si128();
    let mut blimit0: __m128i = _mm_setzero_si128();
    let mut limit0: __m128i = _mm_setzero_si128();
    let mut thresh0: __m128i = _mm_setzero_si128();
    let mut t80: __m128i = _mm_setzero_si128();
    let mut mask: __m128i = _mm_setzero_si128();
    let mut flat: __m128i;
    let mut work: __m128i;
    let mut abs_p1q1: __m128i;
    let mut abs_p0q0: __m128i;
    let mut abs_p1p0: __m128i;
    let mut abs_p2p1: __m128i;
    let mut abs_q1q0: __m128i;
    let mut abs_q2q1: __m128i;
    let mut op1: __m128i;
    let mut op0: __m128i;
    let mut oq0: __m128i;
    let mut oq1: __m128i;
    let four: __m128i = _mm_set1_epi16(4);
    let one: __m128i = _mm_set1_epi16(0x1);
    let ffff: __m128i = _mm_cmpeq_epi16(one, one);
    get_limit_dual_ref_body(
        (bd, &mut blimit0, &mut limit0, &mut thresh0, &mut t80),
        &_op0,
        &_op1,
        &_op2,
        &_op3,
        &_op4,
        &_op5,
    );
    abs_p2p1 = abs_diff16(p2, *p1);
    abs_p1p0 = abs_diff16(*p1, *p0);
    abs_q1q0 = abs_diff16(*q1, *q0);
    abs_q2q1 = abs_diff16(q2, *q1);
    abs_p0q0 = abs_diff16(*p0, *q0);
    abs_p1q1 = abs_diff16(*p1, *q1);
    abs_p0q0 = _mm_adds_epu16(abs_p0q0, abs_p0q0);
    abs_p1q1 = _mm_srli_epi16::<{ 1 }>(abs_p1q1);
    mask = _mm_subs_epu16(_mm_adds_epu16(abs_p0q0, abs_p1q1), blimit0);
    mask = _mm_xor_si128(_mm_cmpeq_epi16(mask, zero), ffff);
    // mask |= (abs(*p0 - *q0) * 2 + abs(*p1 - *q1) / 2  > blimit) * -1;
    // So taking maximums continues to work:
    mask = _mm_and_si128(mask, _mm_adds_epu16(limit0, one));
    mask = _mm_max_epi16(abs_q2q1, mask);
    work = _mm_max_epi16(abs_p1p0, abs_q1q0);
    mask = _mm_max_epi16(work, mask);
    mask = _mm_max_epi16(mask, abs_p2p1);
    mask = _mm_subs_epu16(mask, limit0);
    mask = _mm_cmpeq_epi16(mask, zero);
    // lp filter
    let mut ps: [__m128i; 2] = [_mm_setzero_si128(); 2];
    let mut qs: [__m128i; 2] = [_mm_setzero_si128(); 2];
    let mut p: [__m128i; 2] = [_mm_setzero_si128(); 2];
    let mut q: [__m128i; 2] = [_mm_setzero_si128(); 2];
    {
        p[0] = *p0;
        p[1] = *p1;
        q[0] = *q0;
        q[1] = *q1;
        // filter_mask and hev_mask
        highbd_filter4_dual_sse2_core(&p, &q, &mut ps, &mut qs, mask, thresh0, bd, t80);
    }
    // flat_mask
    flat = _mm_max_epi16(abs_diff16(q2, *q0), abs_diff16(p2, *p0));
    flat = _mm_max_epi16(flat, work);
    flat = _mm_subs_epu16(flat, _mm_sll_epi16(one, _mm_cvtsi32_si128(bd - 8)));
    flat = _mm_cmpeq_epi16(flat, zero);
    flat = _mm_and_si128(flat, mask); // flat & mask
                                      // 5 tap filter
                                      // need it only if flat !=0
    if 0xffff != _mm_movemask_epi8(_mm_cmpeq_epi16(flat, zero)) {
        let mut workp_a: __m128i;
        let mut workp_b: __m128i;
        let mut workp_shft0: __m128i;
        let mut workp_shft1: __m128i;
        // op1
        workp_a = _mm_add_epi16(_mm_add_epi16(*p0, *p0), _mm_add_epi16(*p1, *p1)); // *p0 *2 + *p1 * 2
        workp_a = _mm_add_epi16(_mm_add_epi16(workp_a, four), p2); // *p2 + *p0 * 2 + *p1 * 2 + 4
        workp_b = _mm_add_epi16(_mm_add_epi16(p2, p2), *q0);
        workp_shft0 = _mm_add_epi16(workp_a, workp_b); // *p2 * 3 + *p1 * 2 + *p0 * 2 + *q0 + 4
        op1 = _mm_srli_epi16::<{ 3 }>(workp_shft0);
        // op0
        workp_b = _mm_add_epi16(_mm_add_epi16(*q0, *q0), *q1); // *q0 * 2 + *q1
        workp_a = _mm_add_epi16(workp_a, workp_b); // *p2 + *p0 * 2 + *p1 * 2 + *q0 * 2 + *q1 + 4
        op0 = _mm_srli_epi16::<{ 3 }>(workp_a);
        // oq0
        workp_a = _mm_sub_epi16(_mm_sub_epi16(workp_a, p2), *p1); // *p0 * 2 + *p1  + *q0 * 2 + *q1 + 4
        workp_b = _mm_add_epi16(*q1, q2);
        workp_shft0 = _mm_add_epi16(workp_a, workp_b); // *p0 * 2 + *p1  + *q0 * 2 + *q1 * 2 + *q2 + 4
        oq0 = _mm_srli_epi16::<{ 3 }>(workp_shft0);
        // oq1
        workp_a = _mm_sub_epi16(_mm_sub_epi16(workp_shft0, *p1), *p0); // *p0   + *q0 * 2 + *q1 * 2 + *q2 + 4
        workp_b = _mm_add_epi16(q2, q2);
        workp_shft1 = _mm_add_epi16(workp_a, workp_b); // *p0  + *q0 * 2 + *q1 * 2 + *q2 * 3 + 4
        oq1 = _mm_srli_epi16::<{ 3 }>(workp_shft1);
        qs[0] = _mm_andnot_si128(flat, qs[0]);
        oq0 = _mm_and_si128(flat, oq0);
        *q0 = _mm_or_si128(qs[0], oq0);
        qs[1] = _mm_andnot_si128(flat, qs[1]);
        oq1 = _mm_and_si128(flat, oq1);
        *q1 = _mm_or_si128(qs[1], oq1);
        ps[0] = _mm_andnot_si128(flat, ps[0]);
        op0 = _mm_and_si128(flat, op0);
        *p0 = _mm_or_si128(ps[0], op0);
        ps[1] = _mm_andnot_si128(flat, ps[1]);
        op1 = _mm_and_si128(flat, op1);
        *p1 = _mm_or_si128(ps[1], op1);
    } else {
        *q0 = qs[0];
        *q1 = qs[1];
        *p0 = ps[0];
        *p1 = ps[1];
    }
}

#[inline]
#[target_feature(enable = "sse2")]
fn aom_highbd_lpf_horizontal_6_sse2_body<_F0: Fn(usize, isize) -> __m128i, _F1: Fn(isize, i64)>(
    (_op1, _op4, bd, p): (_F0, _F1, i32, i32),
    _op0: impl Fn(isize) -> i64,
) {
    let mut p2: __m128i = _mm_setzero_si128();
    let mut p1: __m128i = _mm_setzero_si128();
    let mut p0: __m128i = _mm_setzero_si128();
    let mut q0: __m128i = _mm_setzero_si128();
    let mut q1: __m128i = _mm_setzero_si128();
    let mut q2: __m128i = _mm_setzero_si128();
    let mut p1p0_out: __m128i = _mm_setzero_si128();
    let mut q1q0_out: __m128i = _mm_setzero_si128();
    p2 = _mm_cvtsi64_si128(_op0(-((3 * p) as isize) * 2_isize));
    p1 = _mm_cvtsi64_si128(_op0(-((2 * p) as isize) * 2_isize));
    p0 = _mm_cvtsi64_si128(_op0(-((1 * p) as isize) * 2_isize));
    q0 = _mm_cvtsi64_si128(_op0(((0 * p) as isize) * 2_isize));
    q1 = _mm_cvtsi64_si128(_op0(((1 * p) as isize) * 2_isize));
    q2 = _mm_cvtsi64_si128(_op0(((2 * p) as isize) * 2_isize));
    highbd_lpf_internal_6_sse2_ref_body(
        (p2, p1, p0, q0, q1, q2, &mut p1p0_out, &mut q1q0_out, bd),
        |_r0| _op1(0, _r0),
        |_r0| _op1(1, _r0),
        |_r0| _op1(2, _r0),
    );
    _op4(
        -((2 * p) as isize) * 2_isize,
        _mm_cvtsi128_si64(_mm_srli_si128::<8>(p1p0_out)),
    );
    _op4(-((1 * p) as isize) * 2_isize, _mm_cvtsi128_si64(p1p0_out));
    _op4(((0 * p) as isize) * 2_isize, _mm_cvtsi128_si64(q1q0_out));
    _op4(
        ((1 * p) as isize) * 2_isize,
        _mm_cvtsi128_si64(_mm_srli_si128::<8>(q1q0_out)),
    );
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_lpf_horizontal_6_sse2(
    s: *mut u16,
    p: i32,
    _blimit: *const u8,
    _limit: *const u8,
    _thresh: *const u8,
    bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`s`, `_blimit`, `_limit`, `_thresh`) are valid for the region and alignment accessed by `aom_highbd_lpf_horizontal_6_sse2`.
    aom_highbd_lpf_horizontal_6_sse2_body(
        (_rda_n([_blimit, _limit, _thresh]), _wru_b(s), bd, p),
        _rdu_b(s.cast_const()),
    );
}

#[inline]
#[target_feature(enable = "sse2")]
fn aom_highbd_lpf_horizontal_6_dual_sse2_body<
    _F0: Fn(isize) -> __m128i,
    _F1: Fn(isize, __m128i),
>(
    (_op0, _op7, bd, p): (_F0, _F1, i32, i32),
    _op1: impl Fn(usize, isize) -> __m128i,
) {
    let mut p2: __m128i = _mm_setzero_si128();
    let mut p1: __m128i = _mm_setzero_si128();
    let mut p0: __m128i = _mm_setzero_si128();
    let mut q0: __m128i = _mm_setzero_si128();
    let mut q1: __m128i = _mm_setzero_si128();
    let mut q2: __m128i = _mm_setzero_si128();
    p2 = _op0(-((3 * p) as isize) * 2_isize);
    p1 = _op0(-((2 * p) as isize) * 2_isize);
    p0 = _op0(-((1 * p) as isize) * 2_isize);
    q0 = _op0(((0 * p) as isize) * 2_isize);
    q1 = _op0(((1 * p) as isize) * 2_isize);
    q2 = _op0(((2 * p) as isize) * 2_isize);
    highbd_lpf_internal_6_dual_sse2_ref_body(
        (p2, &mut p1, &mut p0, &mut q0, &mut q1, q2, bd),
        |_r0| _op1(0, _r0),
        |_r0| _op1(1, _r0),
        |_r0| _op1(2, _r0),
        |_r0| _op1(3, _r0),
        |_r0| _op1(4, _r0),
        |_r0| _op1(5, _r0),
    );
    _op7(-((2 * p) as isize) * 2_isize, p1);
    _op7(-((1 * p) as isize) * 2_isize, p0);
    _op7(((0 * p) as isize) * 2_isize, q0);
    _op7(((1 * p) as isize) * 2_isize, q1);
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_lpf_horizontal_6_dual_sse2(
    s: *mut u16,
    p: i32,
    _blimit0: *const u8,
    _limit0: *const u8,
    _thresh0: *const u8,
    _blimit1: *const u8,
    _limit1: *const u8,
    _thresh1: *const u8,
    bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`s`, `_blimit0`, `_limit0`, `_thresh0`, `_blimit1`, `_limit1`, `_thresh1`) are valid for the region and alignment accessed by `aom_highbd_lpf_horizontal_6_dual_sse2`.
    aom_highbd_lpf_horizontal_6_dual_sse2_body(
        (_rdu_b(s.cast_const()), _wru_b(s), bd, p),
        _rda_n([_blimit0, _blimit1, _limit0, _limit1, _thresh0, _thresh1]),
    );
}

#[inline]
#[target_feature(enable = "sse2")]
fn highbd_lpf_internal_8_sse2_ref_body(
    (p3, q3, p2, q2, p1, q1, p0, q0, q1q0_out, p1p0_out, bd): (
        __m128i,
        __m128i,
        &mut __m128i,
        &mut __m128i,
        __m128i,
        __m128i,
        __m128i,
        __m128i,
        &mut __m128i,
        &mut __m128i,
        i32,
    ),
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize) -> __m128i,
    _op2: impl Fn(isize) -> __m128i,
) {
    let zero: __m128i = _mm_setzero_si128();
    let mut blimit: __m128i = _mm_setzero_si128();
    let mut limit: __m128i = _mm_setzero_si128();
    let mut thresh: __m128i = _mm_setzero_si128();
    let mut mask: __m128i = _mm_setzero_si128();
    let mut hev: __m128i = _mm_setzero_si128();
    let mut flat: __m128i;
    let mut pq: [__m128i; 4] = [_mm_setzero_si128(); 4];
    let mut p1p0: __m128i = _mm_setzero_si128();
    let mut q1q0: __m128i = _mm_setzero_si128();
    let mut ps1ps0: __m128i;
    let mut qs1qs0: __m128i;
    let mut work_a: __m128i;
    let mut opq2: __m128i;
    let mut flat_p1p0: __m128i;
    let mut flat_q0q1: __m128i;
    pq[0] = _mm_unpacklo_epi64(p0, q0);
    pq[1] = _mm_unpacklo_epi64(p1, q1);
    pq[2] = _mm_unpacklo_epi64(*p2, *q2);
    pq[3] = _mm_unpacklo_epi64(p3, q3);
    let mut abs_p1p0: __m128i = _mm_setzero_si128();
    let four: __m128i = _mm_set1_epi16(4);
    let mut t80: __m128i = _mm_setzero_si128();
    let one: __m128i = _mm_set1_epi16(0x1);
    get_limit_ref_body(
        (bd, &mut blimit, &mut limit, &mut thresh, &mut t80),
        &_op0,
        &_op1,
        &_op2,
    );
    highbd_hev_filter_mask_x_sse2_core(
        &pq,
        4,
        &mut p1p0,
        &mut q1q0,
        &mut abs_p1p0,
        limit,
        blimit,
        thresh,
        &mut hev,
        &mut mask,
    );
    // lp filter
    highbd_filter4_sse2_core(p1p0, q1q0, hev, mask, q1q0_out, p1p0_out, t80, bd);
    // flat_mask4
    flat = _mm_max_epi16(abs_diff16(pq[2], pq[0]), abs_diff16(pq[3], pq[0]));
    flat = _mm_max_epi16(abs_p1p0, flat);
    flat = _mm_max_epi16(flat, _mm_srli_si128::<8>(flat));
    flat = _mm_subs_epu16(flat, _mm_sll_epi16(one, _mm_cvtsi32_si128(bd - 8)));
    flat = _mm_cmpeq_epi16(flat, zero);
    flat = _mm_and_si128(flat, mask);
    // replicate for the further "merged variables" usage
    flat = _mm_unpacklo_epi64(flat, flat);
    if 0xffff != _mm_movemask_epi8(_mm_cmpeq_epi16(flat, zero)) {
        let mut workp_a: __m128i;
        let mut workp_b: __m128i;
        let mut workp_c: __m128i;
        let mut workp_shft0: __m128i;
        let mut workp_shft1: __m128i;
        // Added before shift for rounding part of ROUND_POWER_OF_TWO
        // o*p2
        workp_a = _mm_add_epi16(_mm_add_epi16(p3, p3), _mm_add_epi16(*p2, p1));
        workp_a = _mm_add_epi16(_mm_add_epi16(workp_a, four), p0);
        workp_c = _mm_add_epi16(_mm_add_epi16(q0, *p2), p3);
        workp_c = _mm_add_epi16(workp_a, workp_c);
        // o*p1
        workp_b = _mm_add_epi16(_mm_add_epi16(q0, q1), p1);
        workp_shft0 = _mm_add_epi16(workp_a, workp_b);
        // o*p0
        workp_a = _mm_add_epi16(_mm_sub_epi16(workp_a, p3), *q2);
        workp_b = _mm_add_epi16(_mm_sub_epi16(workp_b, p1), p0);
        workp_shft1 = _mm_add_epi16(workp_a, workp_b);
        flat_p1p0 = _mm_srli_epi16::<{ 3 }>(_mm_unpacklo_epi64(workp_shft1, workp_shft0));
        // oq0
        workp_a = _mm_add_epi16(_mm_sub_epi16(workp_a, p3), q3);
        workp_b = _mm_add_epi16(_mm_sub_epi16(workp_b, p0), q0);
        workp_shft0 = _mm_add_epi16(workp_a, workp_b);
        // oq1
        workp_a = _mm_add_epi16(_mm_sub_epi16(workp_a, *p2), q3);
        workp_b = _mm_add_epi16(_mm_sub_epi16(workp_b, q0), q1);
        workp_shft1 = _mm_add_epi16(workp_a, workp_b);
        flat_q0q1 = _mm_srli_epi16::<{ 3 }>(_mm_unpacklo_epi64(workp_shft0, workp_shft1));
        // oq2
        workp_a = _mm_add_epi16(_mm_sub_epi16(workp_a, p1), q3);
        workp_b = _mm_add_epi16(_mm_sub_epi16(workp_b, q1), *q2);
        workp_a = _mm_add_epi16(workp_a, workp_b);
        opq2 = _mm_srli_epi16::<{ 3 }>(_mm_unpacklo_epi64(workp_c, workp_a));
        qs1qs0 = _mm_andnot_si128(flat, *q1q0_out);
        q1q0 = _mm_and_si128(flat, flat_q0q1);
        *q1q0_out = _mm_or_si128(qs1qs0, q1q0);
        ps1ps0 = _mm_andnot_si128(flat, *p1p0_out);
        p1p0 = _mm_and_si128(flat, flat_p1p0);
        *p1p0_out = _mm_or_si128(ps1ps0, p1p0);
        work_a = _mm_andnot_si128(flat, pq[2]);
        *p2 = _mm_and_si128(flat, opq2);
        *p2 = _mm_or_si128(work_a, *p2);
        *q2 = _mm_srli_si128::<8>(*p2);
    }
}

#[inline]
#[target_feature(enable = "sse2")]
fn highbd_lpf_internal_8_dual_sse2_ref_body(
    (p3, q3, p2, q2, p1, q1, p0, q0, bd): (
        __m128i,
        __m128i,
        &mut __m128i,
        &mut __m128i,
        &mut __m128i,
        &mut __m128i,
        &mut __m128i,
        &mut __m128i,
        i32,
    ),
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize) -> __m128i,
    _op2: impl Fn(isize) -> __m128i,
    _op3: impl Fn(isize) -> __m128i,
    _op4: impl Fn(isize) -> __m128i,
    _op5: impl Fn(isize) -> __m128i,
) {
    let mut blimit0: __m128i = _mm_setzero_si128();
    let mut limit0: __m128i = _mm_setzero_si128();
    let mut thresh0: __m128i = _mm_setzero_si128();
    let mut t80: __m128i = _mm_setzero_si128();
    let mut mask: __m128i = _mm_setzero_si128();
    let mut flat: __m128i;
    let mut work_a: __m128i;
    let mut op2: __m128i;
    let mut oq2: __m128i;
    let mut op1: __m128i;
    let mut op0: __m128i;
    let mut oq0: __m128i;
    let mut oq1: __m128i;
    let mut abs_p1q1: __m128i;
    let mut abs_p0q0: __m128i;
    let mut work0: __m128i;
    let mut work1: __m128i;
    let mut work2: __m128i;
    let zero: __m128i = _mm_setzero_si128();
    let four: __m128i = _mm_set1_epi16(4);
    let one: __m128i = _mm_set1_epi16(0x1);
    let ffff: __m128i = _mm_cmpeq_epi16(one, one);
    get_limit_dual_ref_body(
        (bd, &mut blimit0, &mut limit0, &mut thresh0, &mut t80),
        &_op0,
        &_op1,
        &_op2,
        &_op3,
        &_op4,
        &_op5,
    );
    abs_p0q0 = abs_diff16(*p0, *q0);
    abs_p1q1 = abs_diff16(*p1, *q1);
    abs_p0q0 = _mm_adds_epu16(abs_p0q0, abs_p0q0);
    abs_p1q1 = _mm_srli_epi16::<{ 1 }>(abs_p1q1);
    mask = _mm_subs_epu16(_mm_adds_epu16(abs_p0q0, abs_p1q1), blimit0);
    mask = _mm_xor_si128(_mm_cmpeq_epi16(mask, zero), ffff);
    // mask |= (abs(*p0 - q0) * 2 + abs(*p1 - q1) / 2  > blimit) * -1;
    // So taking maximums continues to work:
    mask = _mm_and_si128(mask, _mm_adds_epu16(limit0, one));
    work0 = _mm_max_epi16(abs_diff16(p3, *p2), abs_diff16(*p2, *p1));
    work1 = _mm_max_epi16(abs_diff16(*p1, *p0), abs_diff16(*q1, *q0)); // tbu 4 flat
    work0 = _mm_max_epi16(work0, work1);
    work2 = _mm_max_epi16(abs_diff16(*q2, *q1), abs_diff16(*q2, q3));
    work2 = _mm_max_epi16(work2, work0);
    mask = _mm_max_epi16(work2, mask);
    mask = _mm_subs_epu16(mask, limit0);
    mask = _mm_cmpeq_epi16(mask, zero);
    // lp filter
    let mut ps: [__m128i; 2] = [_mm_setzero_si128(); 2];
    let mut qs: [__m128i; 2] = [_mm_setzero_si128(); 2];
    let mut p: [__m128i; 2] = [_mm_setzero_si128(); 2];
    let mut q: [__m128i; 2] = [_mm_setzero_si128(); 2];
    {
        p[0] = *p0;
        p[1] = *p1;
        q[0] = *q0;
        q[1] = *q1;
        // filter_mask and hev_mask
        highbd_filter4_dual_sse2_core(&p, &q, &mut ps, &mut qs, mask, thresh0, bd, t80);
    }
    flat = _mm_max_epi16(abs_diff16(*p2, *p0), abs_diff16(*q2, *q0));
    flat = _mm_max_epi16(work1, flat);
    work0 = _mm_max_epi16(abs_diff16(p3, *p0), abs_diff16(q3, *q0));
    flat = _mm_max_epi16(work0, flat);
    flat = _mm_subs_epu16(flat, _mm_sll_epi16(one, _mm_cvtsi32_si128(bd - 8)));
    flat = _mm_cmpeq_epi16(flat, zero);
    flat = _mm_and_si128(flat, mask); // flat & mask
                                      // filter8 need it only if flat !=0
    if 0xffff != _mm_movemask_epi8(_mm_cmpeq_epi16(flat, zero)) {
        let mut workp_a: __m128i;
        let mut workp_b: __m128i;
        // Added before shift for rounding part of ROUND_POWER_OF_TWO
        // o*p2
        workp_a = _mm_add_epi16(_mm_add_epi16(p3, p3), _mm_add_epi16(*p2, *p1));
        workp_a = _mm_add_epi16(_mm_add_epi16(workp_a, four), *p0);
        workp_b = _mm_add_epi16(_mm_add_epi16(*q0, *p2), p3);
        op2 = _mm_srli_epi16::<{ 3 }>(_mm_add_epi16(workp_a, workp_b));
        // o*p1
        workp_b = _mm_add_epi16(_mm_add_epi16(*q0, *q1), *p1);
        op1 = _mm_srli_epi16::<{ 3 }>(_mm_add_epi16(workp_a, workp_b));
        // o*p0
        workp_a = _mm_add_epi16(_mm_sub_epi16(workp_a, p3), *q2);
        workp_b = _mm_add_epi16(_mm_sub_epi16(workp_b, *p1), *p0);
        op0 = _mm_srli_epi16::<{ 3 }>(_mm_add_epi16(workp_a, workp_b));
        // oq0
        workp_a = _mm_add_epi16(_mm_sub_epi16(workp_a, p3), q3);
        workp_b = _mm_add_epi16(_mm_sub_epi16(workp_b, *p0), *q0);
        oq0 = _mm_srli_epi16::<{ 3 }>(_mm_add_epi16(workp_a, workp_b));
        // oq1
        workp_a = _mm_add_epi16(_mm_sub_epi16(workp_a, *p2), q3);
        workp_b = _mm_add_epi16(_mm_sub_epi16(workp_b, *q0), *q1);
        oq1 = _mm_srli_epi16::<{ 3 }>(_mm_add_epi16(workp_a, workp_b));
        // oq2
        workp_a = _mm_add_epi16(_mm_sub_epi16(workp_a, *p1), q3);
        workp_b = _mm_add_epi16(_mm_sub_epi16(workp_b, *q1), *q2);
        oq2 = _mm_srli_epi16::<{ 3 }>(_mm_add_epi16(workp_a, workp_b));
        qs[0] = _mm_andnot_si128(flat, qs[0]);
        oq0 = _mm_and_si128(flat, oq0);
        *q0 = _mm_or_si128(qs[0], oq0);
        qs[1] = _mm_andnot_si128(flat, qs[1]);
        oq1 = _mm_and_si128(flat, oq1);
        *q1 = _mm_or_si128(qs[1], oq1);
        ps[0] = _mm_andnot_si128(flat, ps[0]);
        op0 = _mm_and_si128(flat, op0);
        *p0 = _mm_or_si128(ps[0], op0);
        ps[1] = _mm_andnot_si128(flat, ps[1]);
        op1 = _mm_and_si128(flat, op1);
        *p1 = _mm_or_si128(ps[1], op1);
        work_a = _mm_andnot_si128(flat, *q2);
        *q2 = _mm_and_si128(flat, oq2);
        *q2 = _mm_or_si128(work_a, *q2);
        work_a = _mm_andnot_si128(flat, *p2);
        *p2 = _mm_and_si128(flat, op2);
        *p2 = _mm_or_si128(work_a, *p2);
    } else {
        *q0 = qs[0];
        *q1 = qs[1];
        *p0 = ps[0];
        *p1 = ps[1];
    }
}

#[inline]
#[target_feature(enable = "sse2")]
fn aom_highbd_lpf_horizontal_8_sse2_body<_F0: Fn(usize, isize) -> __m128i, _F1: Fn(isize, i64)>(
    (_op1, _op4, bd, p): (_F0, _F1, i32, i32),
    _op0: impl Fn(isize) -> i64,
) {
    let mut p2: __m128i = _mm_setzero_si128();
    let mut p1: __m128i = _mm_setzero_si128();
    let mut p0: __m128i = _mm_setzero_si128();
    let mut q0: __m128i = _mm_setzero_si128();
    let mut q1: __m128i = _mm_setzero_si128();
    let mut q2: __m128i = _mm_setzero_si128();
    let mut p3: __m128i = _mm_setzero_si128();
    let mut q3: __m128i = _mm_setzero_si128();
    let mut q1q0: __m128i = _mm_setzero_si128();
    let mut p1p0: __m128i = _mm_setzero_si128();
    p3 = _mm_cvtsi64_si128(_op0(-((4 * p) as isize) * 2_isize));
    q3 = _mm_cvtsi64_si128(_op0(((3 * p) as isize) * 2_isize));
    p2 = _mm_cvtsi64_si128(_op0(-((3 * p) as isize) * 2_isize));
    q2 = _mm_cvtsi64_si128(_op0(((2 * p) as isize) * 2_isize));
    p1 = _mm_cvtsi64_si128(_op0(-((2 * p) as isize) * 2_isize));
    q1 = _mm_cvtsi64_si128(_op0(((1 * p) as isize) * 2_isize));
    p0 = _mm_cvtsi64_si128(_op0(-((1 * p) as isize) * 2_isize));
    q0 = _mm_cvtsi64_si128(_op0(((0 * p) as isize) * 2_isize));
    highbd_lpf_internal_8_sse2_ref_body(
        (
            p3, q3, &mut p2, &mut q2, p1, q1, p0, q0, &mut q1q0, &mut p1p0, bd,
        ),
        |_r0| _op1(0, _r0),
        |_r0| _op1(1, _r0),
        |_r0| _op1(2, _r0),
    );
    _op4(-((3 * p) as isize) * 2_isize, _mm_cvtsi128_si64(p2));
    _op4(
        -((2 * p) as isize) * 2_isize,
        _mm_cvtsi128_si64(_mm_srli_si128::<8>(p1p0)),
    );
    _op4(-((1 * p) as isize) * 2_isize, _mm_cvtsi128_si64(p1p0));
    _op4(((0 * p) as isize) * 2_isize, _mm_cvtsi128_si64(q1q0));
    _op4(
        ((1 * p) as isize) * 2_isize,
        _mm_cvtsi128_si64(_mm_srli_si128::<8>(q1q0)),
    );
    _op4(((2 * p) as isize) * 2_isize, _mm_cvtsi128_si64(q2));
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_lpf_horizontal_8_sse2(
    s: *mut u16,
    p: i32,
    _blimit: *const u8,
    _limit: *const u8,
    _thresh: *const u8,
    bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`s`, `_blimit`, `_limit`, `_thresh`) are valid for the region and alignment accessed by `aom_highbd_lpf_horizontal_8_sse2`.
    aom_highbd_lpf_horizontal_8_sse2_body(
        (_rda_n([_blimit, _limit, _thresh]), _wru_b(s), bd, p),
        _rdu_b(s.cast_const()),
    );
}

#[inline]
#[target_feature(enable = "sse2")]
fn aom_highbd_lpf_horizontal_8_dual_sse2_body<
    _F0: Fn(isize) -> __m128i,
    _F1: Fn(isize, __m128i),
>(
    (_op0, _op7, bd, p): (_F0, _F1, i32, i32),
    _op1: impl Fn(usize, isize) -> __m128i,
) {
    let mut p2: __m128i = _mm_setzero_si128();
    let mut p1: __m128i = _mm_setzero_si128();
    let mut p0: __m128i = _mm_setzero_si128();
    let mut q0: __m128i = _mm_setzero_si128();
    let mut q1: __m128i = _mm_setzero_si128();
    let mut q2: __m128i = _mm_setzero_si128();
    let mut p3: __m128i = _mm_setzero_si128();
    let mut q3: __m128i = _mm_setzero_si128();
    p3 = _op0(-((4 * p) as isize) * 2_isize);
    q3 = _op0(((3 * p) as isize) * 2_isize);
    p2 = _op0(-((3 * p) as isize) * 2_isize);
    q2 = _op0(((2 * p) as isize) * 2_isize);
    p1 = _op0(-((2 * p) as isize) * 2_isize);
    q1 = _op0(((1 * p) as isize) * 2_isize);
    p0 = _op0(-((1 * p) as isize) * 2_isize);
    q0 = _op0(((0 * p) as isize) * 2_isize);
    highbd_lpf_internal_8_dual_sse2_ref_body(
        (
            p3, q3, &mut p2, &mut q2, &mut p1, &mut q1, &mut p0, &mut q0, bd,
        ),
        |_r0| _op1(0, _r0),
        |_r0| _op1(1, _r0),
        |_r0| _op1(2, _r0),
        |_r0| _op1(3, _r0),
        |_r0| _op1(4, _r0),
        |_r0| _op1(5, _r0),
    );
    _op7(-((3 * p) as isize) * 2_isize, p2);
    _op7(-((2 * p) as isize) * 2_isize, p1);
    _op7(-((1 * p) as isize) * 2_isize, p0);
    _op7(((0 * p) as isize) * 2_isize, q0);
    _op7(((1 * p) as isize) * 2_isize, q1);
    _op7(((2 * p) as isize) * 2_isize, q2);
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_lpf_horizontal_8_dual_sse2(
    s: *mut u16,
    p: i32,
    _blimit0: *const u8,
    _limit0: *const u8,
    _thresh0: *const u8,
    _blimit1: *const u8,
    _limit1: *const u8,
    _thresh1: *const u8,
    bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`s`, `_blimit0`, `_limit0`, `_thresh0`, `_blimit1`, `_limit1`, `_thresh1`) are valid for the region and alignment accessed by `aom_highbd_lpf_horizontal_8_dual_sse2`.
    aom_highbd_lpf_horizontal_8_dual_sse2_body(
        (_rdu_b(s.cast_const()), _wru_b(s), bd, p),
        _rda_n([_blimit0, _blimit1, _limit0, _limit1, _thresh0, _thresh1]),
    );
}

#[inline]
#[target_feature(enable = "sse2")]
fn highbd_lpf_internal_4_sse2_ref_body(
    (p1, p0, q0, q1, q1q0_out, p1p0_out, bd): (
        __m128i,
        __m128i,
        __m128i,
        __m128i,
        &mut __m128i,
        &mut __m128i,
        i32,
    ),
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize) -> __m128i,
    _op2: impl Fn(isize) -> __m128i,
) {
    let mut blimit: __m128i = _mm_setzero_si128();
    let mut limit: __m128i = _mm_setzero_si128();
    let mut thresh: __m128i = _mm_setzero_si128();
    let mut mask: __m128i = _mm_setzero_si128();
    let mut hev: __m128i = _mm_setzero_si128();
    let mut p1p0: __m128i = _mm_setzero_si128();
    let mut q1q0: __m128i = _mm_setzero_si128();
    let mut pq: [__m128i; 2] = [_mm_setzero_si128(); 2];
    let mut abs_p1p0: __m128i = _mm_setzero_si128();
    let mut t80: __m128i = _mm_setzero_si128();
    get_limit_ref_body(
        (bd, &mut blimit, &mut limit, &mut thresh, &mut t80),
        &_op0,
        &_op1,
        &_op2,
    );
    pq[0] = _mm_unpacklo_epi64(p0, q0);
    pq[1] = _mm_unpacklo_epi64(p1, q1);
    highbd_hev_filter_mask_x_sse2_core(
        &pq,
        2,
        &mut p1p0,
        &mut q1q0,
        &mut abs_p1p0,
        limit,
        blimit,
        thresh,
        &mut hev,
        &mut mask,
    );
    highbd_filter4_sse2_core(p1p0, q1q0, hev, mask, q1q0_out, p1p0_out, t80, bd);
}

#[inline]
#[target_feature(enable = "sse2")]
fn highbd_lpf_internal_4_dual_sse2_ref_body(
    (p1, p0, q0, q1, ps, qs, bd): (
        __m128i,
        __m128i,
        __m128i,
        __m128i,
        &mut [__m128i; 2],
        &mut [__m128i; 2],
        i32,
    ),
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize) -> __m128i,
    _op2: impl Fn(isize) -> __m128i,
    _op3: impl Fn(isize) -> __m128i,
    _op4: impl Fn(isize) -> __m128i,
    _op5: impl Fn(isize) -> __m128i,
) {
    let mut blimit0: __m128i = _mm_setzero_si128();
    let mut limit0: __m128i = _mm_setzero_si128();
    let mut thresh0: __m128i = _mm_setzero_si128();
    let mut mask: __m128i = _mm_setzero_si128();
    let mut flat: __m128i;
    let mut p: [__m128i; 2] = [_mm_setzero_si128(); 2];
    let mut q: [__m128i; 2] = [_mm_setzero_si128(); 2];
    let zero: __m128i = _mm_setzero_si128();
    let mut abs_p0q0: __m128i = abs_diff16(q0, p0);
    let mut abs_p1q1: __m128i = abs_diff16(q1, p1);
    let mut abs_p1p0: __m128i = abs_diff16(p1, p0);
    let mut abs_q1q0: __m128i = abs_diff16(q1, q0);
    let ffff: __m128i = _mm_cmpeq_epi16(abs_p1p0, abs_p1p0);
    let one: __m128i = _mm_set1_epi16(1);
    let mut t80: __m128i = _mm_setzero_si128();
    get_limit_dual_ref_body(
        (bd, &mut blimit0, &mut limit0, &mut thresh0, &mut t80),
        &_op0,
        &_op1,
        &_op2,
        &_op3,
        &_op4,
        &_op5,
    );
    // filter_mask and hev_mask
    flat = _mm_max_epi16(abs_p1p0, abs_q1q0);
    abs_p0q0 = _mm_adds_epu16(abs_p0q0, abs_p0q0);
    abs_p1q1 = _mm_srli_epi16::<{ 1 }>(abs_p1q1);
    mask = _mm_subs_epu16(_mm_adds_epu16(abs_p0q0, abs_p1q1), blimit0);
    mask = _mm_xor_si128(_mm_cmpeq_epi16(mask, zero), ffff);
    // mask |= (abs(*p0 - *q0) * 2 + abs(*p1 - *q1) / 2  > blimit) * -1;
    // So taking maximums continues to work:
    mask = _mm_and_si128(mask, _mm_adds_epu16(limit0, one));
    mask = _mm_max_epi16(flat, mask);
    mask = _mm_subs_epu16(mask, limit0);
    mask = _mm_cmpeq_epi16(mask, zero);
    p[0] = p0;
    p[1] = p1;
    q[0] = q0;
    q[1] = q1;
    highbd_filter4_dual_sse2_core(&p, &q, ps, qs, mask, thresh0, bd, t80);
}

#[inline]
#[target_feature(enable = "sse2")]
fn aom_highbd_lpf_horizontal_4_sse2_body<_F0: Fn(usize, isize) -> __m128i, _F1: Fn(isize, i64)>(
    (_op1, _op4, bd, p): (_F0, _F1, i32, i32),
    _op0: impl Fn(isize) -> i64,
) {
    let mut p1p0: __m128i = _mm_setzero_si128();
    let mut q1q0: __m128i = _mm_setzero_si128();
    let mut p1: __m128i = _mm_cvtsi64_si128(_op0(-((2 * p) as isize) * 2_isize));
    let mut p0: __m128i = _mm_cvtsi64_si128(_op0(-((1 * p) as isize) * 2_isize));
    let mut q0: __m128i = _mm_cvtsi64_si128(_op0(-((0 * p) as isize) * 2_isize));
    let mut q1: __m128i = _mm_cvtsi64_si128(_op0(((1 * p) as isize) * 2_isize));
    highbd_lpf_internal_4_sse2_ref_body(
        (p1, p0, q0, q1, &mut q1q0, &mut p1p0, bd),
        |_r0| _op1(0, _r0),
        |_r0| _op1(1, _r0),
        |_r0| _op1(2, _r0),
    );
    _op4(
        -((2 * p) as isize) * 2_isize,
        _mm_cvtsi128_si64(_mm_srli_si128::<8>(p1p0)),
    );
    _op4(-((1 * p) as isize) * 2_isize, _mm_cvtsi128_si64(p1p0));
    _op4(((0 * p) as isize) * 2_isize, _mm_cvtsi128_si64(q1q0));
    _op4(
        ((1 * p) as isize) * 2_isize,
        _mm_cvtsi128_si64(_mm_srli_si128::<8>(q1q0)),
    );
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_lpf_horizontal_4_sse2(
    s: *mut u16,
    p: i32,
    _blimit: *const u8,
    _limit: *const u8,
    _thresh: *const u8,
    bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`s`, `_blimit`, `_limit`, `_thresh`) are valid for the region and alignment accessed by `aom_highbd_lpf_horizontal_4_sse2`.
    aom_highbd_lpf_horizontal_4_sse2_body(
        (_rda_n([_blimit, _limit, _thresh]), _wru_b(s), bd, p),
        _rdu_b(s.cast_const()),
    );
}

#[inline]
#[target_feature(enable = "sse2")]
fn aom_highbd_lpf_horizontal_4_dual_sse2_body<
    _F0: Fn(isize) -> __m128i,
    _F1: Fn(isize, __m128i),
>(
    (_op0, _op7, bd, p): (_F0, _F1, i32, i32),
    _op1: impl Fn(usize, isize) -> __m128i,
) {
    let mut p1: __m128i = _op0(-((2 * p) as isize) * 2_isize);
    let mut p0: __m128i = _op0(-((1 * p) as isize) * 2_isize);
    let mut q0: __m128i = _op0(-((0 * p) as isize) * 2_isize);
    let mut q1: __m128i = _op0(((1 * p) as isize) * 2_isize);
    let mut ps: [__m128i; 2] = [_mm_setzero_si128(); 2];
    let mut qs: [__m128i; 2] = [_mm_setzero_si128(); 2];
    highbd_lpf_internal_4_dual_sse2_ref_body(
        (p1, p0, q0, q1, &mut ps, &mut qs, bd),
        |_r0| _op1(0, _r0),
        |_r0| _op1(1, _r0),
        |_r0| _op1(2, _r0),
        |_r0| _op1(3, _r0),
        |_r0| _op1(4, _r0),
        |_r0| _op1(5, _r0),
    );
    _op7(-((2 * p) as isize) * 2_isize, ps[1]);
    _op7(-((1 * p) as isize) * 2_isize, ps[0]);
    _op7(((0 * p) as isize) * 2_isize, qs[0]);
    _op7(((1 * p) as isize) * 2_isize, qs[1]);
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_lpf_horizontal_4_dual_sse2(
    s: *mut u16,
    p: i32,
    _blimit0: *const u8,
    _limit0: *const u8,
    _thresh0: *const u8,
    _blimit1: *const u8,
    _limit1: *const u8,
    _thresh1: *const u8,
    bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`s`, `_blimit0`, `_limit0`, `_thresh0`, `_blimit1`, `_limit1`, `_thresh1`) are valid for the region and alignment accessed by `aom_highbd_lpf_horizontal_4_dual_sse2`.
    aom_highbd_lpf_horizontal_4_dual_sse2_body(
        (_rdu_b(s.cast_const()), _wru_b(s), bd, p),
        _rda_n([_blimit0, _blimit1, _limit0, _limit1, _thresh0, _thresh1]),
    );
}

#[inline]
#[target_feature(enable = "sse2")]
fn aom_highbd_lpf_vertical_4_sse2_body<_F0: Fn(usize, isize) -> __m128i, _F1: Fn(isize, i64)>(
    (_op1, _op4, bd, p): (_F0, _F1, i32, i32),
    _op0: impl Fn(isize) -> i64,
) {
    let mut x0: __m128i = _mm_setzero_si128();
    let mut x1: __m128i = _mm_setzero_si128();
    let mut x2: __m128i = _mm_setzero_si128();
    let mut x3: __m128i = _mm_setzero_si128();
    let mut d0: __m128i = _mm_setzero_si128();
    let mut d1: __m128i = _mm_setzero_si128();
    let mut d2: __m128i = _mm_setzero_si128();
    let mut d3: __m128i = _mm_setzero_si128();
    let mut p1p0: __m128i = _mm_setzero_si128();
    let mut q1q0: __m128i = _mm_setzero_si128();
    let mut p1: __m128i = _mm_setzero_si128();
    let mut q1: __m128i = _mm_setzero_si128();
    x0 = _mm_cvtsi64_si128(_op0((-2_isize + ((0 * p) as isize)) * 2_isize));
    x1 = _mm_cvtsi64_si128(_op0((-2_isize + ((1 * p) as isize)) * 2_isize));
    x2 = _mm_cvtsi64_si128(_op0((-2_isize + ((2 * p) as isize)) * 2_isize));
    x3 = _mm_cvtsi64_si128(_op0((-2_isize + ((3 * p) as isize)) * 2_isize));
    [d0, d1, d2, d3] = highbd_transpose4x8_8x4_low_sse2_val(x0, x1, x2, x3);
    highbd_lpf_internal_4_sse2_ref_body(
        (d0, d1, d2, d3, &mut q1q0, &mut p1p0, bd),
        |_r0| _op1(0, _r0),
        |_r0| _op1(1, _r0),
        |_r0| _op1(2, _r0),
    );
    p1 = _mm_srli_si128::<8>(p1p0);
    q1 = _mm_srli_si128::<8>(q1q0);
    // transpose from 8x4 to 4x8
    [d0, d1, d2, d3] = highbd_transpose4x8_8x4_low_sse2_val(p1, p1p0, q1q0, q1);
    _op4(
        (-2_isize + ((0 * p) as isize)) * 2_isize,
        _mm_cvtsi128_si64(d0),
    );
    _op4(
        (-2_isize + ((1 * p) as isize)) * 2_isize,
        _mm_cvtsi128_si64(d1),
    );
    _op4(
        (-2_isize + ((2 * p) as isize)) * 2_isize,
        _mm_cvtsi128_si64(d2),
    );
    _op4(
        (-2_isize + ((3 * p) as isize)) * 2_isize,
        _mm_cvtsi128_si64(d3),
    );
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_lpf_vertical_4_sse2(
    s: *mut u16,
    p: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
    bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`s`, `blimit`, `limit`, `thresh`) are valid for the region and alignment accessed by `aom_highbd_lpf_vertical_4_sse2`.
    aom_highbd_lpf_vertical_4_sse2_body(
        (_rda_n([blimit, limit, thresh]), _wru_b(s), bd, p),
        _rdu_b(s.cast_const()),
    );
}

#[inline]
#[target_feature(enable = "sse2")]
fn aom_highbd_lpf_vertical_4_dual_sse2_body<_F0: Fn(isize) -> i64, _F1: Fn(isize, i64)>(
    (_op0, _op7, bd, p): (_F0, _F1, i32, i32),
    _op1: impl Fn(usize, isize) -> __m128i,
) {
    let mut x0: __m128i = _mm_setzero_si128();
    let mut x1: __m128i = _mm_setzero_si128();
    let mut x2: __m128i = _mm_setzero_si128();
    let mut x3: __m128i = _mm_setzero_si128();
    let mut x4: __m128i = _mm_setzero_si128();
    let mut x5: __m128i = _mm_setzero_si128();
    let mut x6: __m128i = _mm_setzero_si128();
    let mut x7: __m128i = _mm_setzero_si128();
    let mut d0: __m128i = _mm_setzero_si128();
    let mut d1: __m128i = _mm_setzero_si128();
    let mut d2: __m128i = _mm_setzero_si128();
    let mut d3: __m128i = _mm_setzero_si128();
    let mut d4: __m128i = _mm_setzero_si128();
    let mut d5: __m128i = _mm_setzero_si128();
    let mut d6: __m128i = _mm_setzero_si128();
    let mut d7: __m128i = _mm_setzero_si128();
    let mut ps: [__m128i; 2] = [_mm_setzero_si128(); 2];
    let mut qs: [__m128i; 2] = [_mm_setzero_si128(); 2];
    x0 = _mm_cvtsi64_si128(_op0((-2_isize + ((0 * p) as isize)) * 2_isize));
    x1 = _mm_cvtsi64_si128(_op0((-2_isize + ((1 * p) as isize)) * 2_isize));
    x2 = _mm_cvtsi64_si128(_op0((-2_isize + ((2 * p) as isize)) * 2_isize));
    x3 = _mm_cvtsi64_si128(_op0((-2_isize + ((3 * p) as isize)) * 2_isize));
    x4 = _mm_cvtsi64_si128(_op0((-2_isize + ((4 * p) as isize)) * 2_isize));
    x5 = _mm_cvtsi64_si128(_op0((-2_isize + ((5 * p) as isize)) * 2_isize));
    x6 = _mm_cvtsi64_si128(_op0((-2_isize + ((6 * p) as isize)) * 2_isize));
    x7 = _mm_cvtsi64_si128(_op0((-2_isize + ((7 * p) as isize)) * 2_isize));
    [d0, d1, d2, d3] = highbd_transpose8x8_low_sse2_val([x0, x1, x2, x3, x4, x5, x6, x7]);
    highbd_lpf_internal_4_dual_sse2_ref_body(
        (d0, d1, d2, d3, &mut ps, &mut qs, bd),
        |_r0| _op1(0, _r0),
        |_r0| _op1(1, _r0),
        |_r0| _op1(2, _r0),
        |_r0| _op1(3, _r0),
        |_r0| _op1(4, _r0),
        |_r0| _op1(5, _r0),
    );
    [d0, d1, d2, d3, d4, d5, d6, d7] =
        highbd_transpose4x8_8x4_sse2_val([ps[1], ps[0], qs[0], qs[1]]);
    _op7(
        (-2_isize + ((0 * p) as isize)) * 2_isize,
        _mm_cvtsi128_si64(d0),
    );
    _op7(
        (-2_isize + ((1 * p) as isize)) * 2_isize,
        _mm_cvtsi128_si64(d1),
    );
    _op7(
        (-2_isize + ((2 * p) as isize)) * 2_isize,
        _mm_cvtsi128_si64(d2),
    );
    _op7(
        (-2_isize + ((3 * p) as isize)) * 2_isize,
        _mm_cvtsi128_si64(d3),
    );
    _op7(
        (-2_isize + ((4 * p) as isize)) * 2_isize,
        _mm_cvtsi128_si64(d4),
    );
    _op7(
        (-2_isize + ((5 * p) as isize)) * 2_isize,
        _mm_cvtsi128_si64(d5),
    );
    _op7(
        (-2_isize + ((6 * p) as isize)) * 2_isize,
        _mm_cvtsi128_si64(d6),
    );
    _op7(
        (-2_isize + ((7 * p) as isize)) * 2_isize,
        _mm_cvtsi128_si64(d7),
    );
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_lpf_vertical_4_dual_sse2(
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
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`s`, `blimit0`, `limit0`, `thresh0`, `blimit1`, `limit1`, `thresh1`) are valid for the region and alignment accessed by `aom_highbd_lpf_vertical_4_dual_sse2`.
    aom_highbd_lpf_vertical_4_dual_sse2_body(
        (_rdu_b(s.cast_const()), _wru_b(s), bd, p),
        _rda_n([blimit0, blimit1, limit0, limit1, thresh0, thresh1]),
    );
}

#[inline]
#[target_feature(enable = "sse2")]
fn aom_highbd_lpf_vertical_6_sse2_body<_F0: Fn(usize, isize) -> __m128i, _F1: Fn(isize, i64)>(
    (_op1, _op4, bd, p): (_F0, _F1, i32, i32),
    _op0: impl Fn(isize) -> __m128i,
) {
    let mut d0: __m128i = _mm_setzero_si128();
    let mut d1: __m128i = _mm_setzero_si128();
    let mut d2: __m128i = _mm_setzero_si128();
    let mut d3: __m128i = _mm_setzero_si128();
    let mut d4: __m128i = _mm_setzero_si128();
    let mut d5: __m128i = _mm_setzero_si128();
    let mut d6: __m128i = _mm_setzero_si128();
    let mut d7: __m128i = _mm_setzero_si128();
    let mut x3: __m128i = _mm_setzero_si128();
    let mut x2: __m128i = _mm_setzero_si128();
    let mut x1: __m128i = _mm_setzero_si128();
    let mut x0: __m128i = _mm_setzero_si128();
    let mut p0: __m128i = _mm_setzero_si128();
    let mut q0: __m128i = _mm_setzero_si128();
    let mut p1p0: __m128i = _mm_setzero_si128();
    let mut q1q0: __m128i = _mm_setzero_si128();
    x3 = _op0((-3_isize + ((0 * p) as isize)) * 2_isize);
    x2 = _op0((-3_isize + ((1 * p) as isize)) * 2_isize);
    x1 = _op0((-3_isize + ((2 * p) as isize)) * 2_isize);
    x0 = _op0((-3_isize + ((3 * p) as isize)) * 2_isize);
    [d0, d1, d2, d3, d4, d5, d6, d7] = highbd_transpose4x8_8x4_sse2_val([x3, x2, x1, x0]);
    highbd_lpf_internal_6_sse2_ref_body(
        (d0, d1, d2, d3, d4, d5, &mut p1p0, &mut q1q0, bd),
        |_r0| _op1(0, _r0),
        |_r0| _op1(1, _r0),
        |_r0| _op1(2, _r0),
    );
    p0 = _mm_srli_si128::<8>(p1p0);
    q0 = _mm_srli_si128::<8>(q1q0);
    [d0, d1, d2, d3] = highbd_transpose4x8_8x4_low_sse2_val(p0, p1p0, q1q0, q0);
    _op4(
        (-2_isize + ((0 * p) as isize)) * 2_isize,
        _mm_cvtsi128_si64(d0),
    );
    _op4(
        (-2_isize + ((1 * p) as isize)) * 2_isize,
        _mm_cvtsi128_si64(d1),
    );
    _op4(
        (-2_isize + ((2 * p) as isize)) * 2_isize,
        _mm_cvtsi128_si64(d2),
    );
    _op4(
        (-2_isize + ((3 * p) as isize)) * 2_isize,
        _mm_cvtsi128_si64(d3),
    );
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_lpf_vertical_6_sse2(
    s: *mut u16,
    p: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
    bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`s`, `blimit`, `limit`, `thresh`) are valid for the region and alignment accessed by `aom_highbd_lpf_vertical_6_sse2`.
    aom_highbd_lpf_vertical_6_sse2_body(
        (_rda_n([blimit, limit, thresh]), _wru_b(s), bd, p),
        _rdu_b(s.cast_const()),
    );
}

#[inline]
#[target_feature(enable = "sse2")]
fn aom_highbd_lpf_vertical_6_dual_sse2_body<_F0: Fn(isize) -> __m128i, _F1: Fn(isize, i64)>(
    (_op0, _op7, bd, p): (_F0, _F1, i32, i32),
    _op1: impl Fn(usize, isize) -> __m128i,
) {
    let mut d0: __m128i = _mm_setzero_si128();
    let mut d1: __m128i = _mm_setzero_si128();
    let mut d2: __m128i = _mm_setzero_si128();
    let mut d3: __m128i = _mm_setzero_si128();
    let mut d4: __m128i = _mm_setzero_si128();
    let mut d5: __m128i = _mm_setzero_si128();
    let mut d6: __m128i = _mm_setzero_si128();
    let mut d7: __m128i = _mm_setzero_si128();
    let mut x0: __m128i = _mm_setzero_si128();
    let mut x1: __m128i = _mm_setzero_si128();
    let mut x2: __m128i = _mm_setzero_si128();
    let mut x3: __m128i = _mm_setzero_si128();
    let mut x4: __m128i = _mm_setzero_si128();
    let mut x5: __m128i = _mm_setzero_si128();
    let mut x6: __m128i = _mm_setzero_si128();
    let mut x7: __m128i = _mm_setzero_si128();
    let mut p0: __m128i = _mm_setzero_si128();
    let mut q0: __m128i = _mm_setzero_si128();
    let mut p1: __m128i = _mm_setzero_si128();
    let mut q1: __m128i = _mm_setzero_si128();
    let mut p2: __m128i = _mm_setzero_si128();
    let mut q2: __m128i = _mm_setzero_si128();
    x0 = _op0((-3_isize + ((0 * p) as isize)) * 2_isize);
    x1 = _op0((-3_isize + ((1 * p) as isize)) * 2_isize);
    x2 = _op0((-3_isize + ((2 * p) as isize)) * 2_isize);
    x3 = _op0((-3_isize + ((3 * p) as isize)) * 2_isize);
    x4 = _op0((-3_isize + ((4 * p) as isize)) * 2_isize);
    x5 = _op0((-3_isize + ((5 * p) as isize)) * 2_isize);
    x6 = _op0((-3_isize + ((6 * p) as isize)) * 2_isize);
    x7 = _op0((-3_isize + ((7 * p) as isize)) * 2_isize);
    [p2, p1, p0, q0, q1, q2, d6, d7] =
        highbd_transpose8x8_sse2_val([x0, x1, x2, x3, x4, x5, x6, x7]);
    highbd_lpf_internal_6_dual_sse2_ref_body(
        (p2, &mut p1, &mut p0, &mut q0, &mut q1, q2, bd),
        |_r0| _op1(0, _r0),
        |_r0| _op1(1, _r0),
        |_r0| _op1(2, _r0),
        |_r0| _op1(3, _r0),
        |_r0| _op1(4, _r0),
        |_r0| _op1(5, _r0),
    );
    [d0, d1, d2, d3, d4, d5, d6, d7] = highbd_transpose4x8_8x4_sse2_val([p1, p0, q0, q1]);
    _op7(
        (-2_isize + ((0 * p) as isize)) * 2_isize,
        _mm_cvtsi128_si64(d0),
    );
    _op7(
        (-2_isize + ((1 * p) as isize)) * 2_isize,
        _mm_cvtsi128_si64(d1),
    );
    _op7(
        (-2_isize + ((2 * p) as isize)) * 2_isize,
        _mm_cvtsi128_si64(d2),
    );
    _op7(
        (-2_isize + ((3 * p) as isize)) * 2_isize,
        _mm_cvtsi128_si64(d3),
    );
    _op7(
        (-2_isize + ((4 * p) as isize)) * 2_isize,
        _mm_cvtsi128_si64(d4),
    );
    _op7(
        (-2_isize + ((5 * p) as isize)) * 2_isize,
        _mm_cvtsi128_si64(d5),
    );
    _op7(
        (-2_isize + ((6 * p) as isize)) * 2_isize,
        _mm_cvtsi128_si64(d6),
    );
    _op7(
        (-2_isize + ((7 * p) as isize)) * 2_isize,
        _mm_cvtsi128_si64(d7),
    );
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_lpf_vertical_6_dual_sse2(
    s: *mut u16,
    p: i32,
    _blimit0: *const u8,
    _limit0: *const u8,
    _thresh0: *const u8,
    _blimit1: *const u8,
    _limit1: *const u8,
    _thresh1: *const u8,
    bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`s`, `_blimit0`, `_limit0`, `_thresh0`, `_blimit1`, `_limit1`, `_thresh1`) are valid for the region and alignment accessed by `aom_highbd_lpf_vertical_6_dual_sse2`.
    aom_highbd_lpf_vertical_6_dual_sse2_body(
        (_rdu_b(s.cast_const()), _wru_b(s), bd, p),
        _rda_n([_blimit0, _blimit1, _limit0, _limit1, _thresh0, _thresh1]),
    );
}

#[inline]
#[target_feature(enable = "sse2")]
fn aom_highbd_lpf_vertical_8_sse2_body<
    _F0: Fn(usize, isize) -> __m128i,
    _F1: Fn(isize, __m128i),
>(
    (_op1, _op4, bd, p): (_F0, _F1, i32, i32),
    _op0: impl Fn(isize) -> __m128i,
) {
    let mut d0: __m128i = _mm_setzero_si128();
    let mut d1: __m128i = _mm_setzero_si128();
    let mut d2: __m128i = _mm_setzero_si128();
    let mut d3: __m128i = _mm_setzero_si128();
    let mut d4: __m128i = _mm_setzero_si128();
    let mut d5: __m128i = _mm_setzero_si128();
    let mut d6: __m128i = _mm_setzero_si128();
    let mut d7: __m128i = _mm_setzero_si128();
    let mut p2: __m128i = _mm_setzero_si128();
    let mut p1: __m128i = _mm_setzero_si128();
    let mut p0: __m128i = _mm_setzero_si128();
    let mut p3: __m128i = _mm_setzero_si128();
    let mut q0: __m128i = _mm_setzero_si128();
    let mut q1q0: __m128i = _mm_setzero_si128();
    let mut p1p0: __m128i = _mm_setzero_si128();
    p3 = _op0((-4_isize + ((0 * p) as isize)) * 2_isize);
    p2 = _op0((-4_isize + ((1 * p) as isize)) * 2_isize);
    p1 = _op0((-4_isize + ((2 * p) as isize)) * 2_isize);
    p0 = _op0((-4_isize + ((3 * p) as isize)) * 2_isize);
    [d0, d1, d2, d3, d4, d5, d6, d7] = highbd_transpose4x8_8x4_sse2_val([p3, p2, p1, p0]);
    // Loop filtering
    highbd_lpf_internal_8_sse2_ref_body(
        (
            d0, d7, &mut d1, &mut d6, d2, d5, d3, d4, &mut q1q0, &mut p1p0, bd,
        ),
        |_r0| _op1(0, _r0),
        |_r0| _op1(1, _r0),
        |_r0| _op1(2, _r0),
    );
    p0 = _mm_srli_si128::<8>(p1p0);
    q0 = _mm_srli_si128::<8>(q1q0);
    [d0, d1, d2, d3] = highbd_transpose8x8_low_sse2_val([d0, d1, p0, p1p0, q1q0, q0, d6, d7]);
    _op4((-4_isize + ((0 * p) as isize)) * 2_isize, d0);
    _op4((-4_isize + ((1 * p) as isize)) * 2_isize, d1);
    _op4((-4_isize + ((2 * p) as isize)) * 2_isize, d2);
    _op4((-4_isize + ((3 * p) as isize)) * 2_isize, d3);
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_lpf_vertical_8_sse2(
    s: *mut u16,
    p: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
    bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`s`, `blimit`, `limit`, `thresh`) are valid for the region and alignment accessed by `aom_highbd_lpf_vertical_8_sse2`.
    aom_highbd_lpf_vertical_8_sse2_body(
        (_rda_n([blimit, limit, thresh]), _wru_b(s), bd, p),
        _rdu_b(s.cast_const()),
    );
}

#[inline]
#[target_feature(enable = "sse2")]
fn aom_highbd_lpf_vertical_8_dual_sse2_body<_F0: Fn(isize) -> __m128i, _F1: Fn(isize, __m128i)>(
    (_op0, _op7, bd, p): (_F0, _F1, i32, i32),
    _op1: impl Fn(usize, isize) -> __m128i,
) {
    let mut x0: __m128i = _mm_setzero_si128();
    let mut x1: __m128i = _mm_setzero_si128();
    let mut x2: __m128i = _mm_setzero_si128();
    let mut x3: __m128i = _mm_setzero_si128();
    let mut x4: __m128i = _mm_setzero_si128();
    let mut x5: __m128i = _mm_setzero_si128();
    let mut x6: __m128i = _mm_setzero_si128();
    let mut x7: __m128i = _mm_setzero_si128();
    let mut d0: __m128i = _mm_setzero_si128();
    let mut d1: __m128i = _mm_setzero_si128();
    let mut d2: __m128i = _mm_setzero_si128();
    let mut d3: __m128i = _mm_setzero_si128();
    let mut d4: __m128i = _mm_setzero_si128();
    let mut d5: __m128i = _mm_setzero_si128();
    let mut d6: __m128i = _mm_setzero_si128();
    let mut d7: __m128i = _mm_setzero_si128();
    x0 = _op0((-4_isize + ((0 * p) as isize)) * 2_isize);
    x1 = _op0((-4_isize + ((1 * p) as isize)) * 2_isize);
    x2 = _op0((-4_isize + ((2 * p) as isize)) * 2_isize);
    x3 = _op0((-4_isize + ((3 * p) as isize)) * 2_isize);
    x4 = _op0((-4_isize + ((4 * p) as isize)) * 2_isize);
    x5 = _op0((-4_isize + ((5 * p) as isize)) * 2_isize);
    x6 = _op0((-4_isize + ((6 * p) as isize)) * 2_isize);
    x7 = _op0((-4_isize + ((7 * p) as isize)) * 2_isize);
    [d0, d1, d2, d3, d4, d5, d6, d7] =
        highbd_transpose8x8_sse2_val([x0, x1, x2, x3, x4, x5, x6, x7]);
    highbd_lpf_internal_8_dual_sse2_ref_body(
        (
            d0, d7, &mut d1, &mut d6, &mut d2, &mut d5, &mut d3, &mut d4, bd,
        ),
        |_r0| _op1(0, _r0),
        |_r0| _op1(1, _r0),
        |_r0| _op1(2, _r0),
        |_r0| _op1(3, _r0),
        |_r0| _op1(4, _r0),
        |_r0| _op1(5, _r0),
    );
    [x0, x1, x2, x3, x4, x5, x6, x7] =
        highbd_transpose8x8_sse2_val([d0, d1, d2, d3, d4, d5, d6, d7]);
    _op7((-4_isize + ((0 * p) as isize)) * 2_isize, x0);
    _op7((-4_isize + ((1 * p) as isize)) * 2_isize, x1);
    _op7((-4_isize + ((2 * p) as isize)) * 2_isize, x2);
    _op7((-4_isize + ((3 * p) as isize)) * 2_isize, x3);
    _op7((-4_isize + ((4 * p) as isize)) * 2_isize, x4);
    _op7((-4_isize + ((5 * p) as isize)) * 2_isize, x5);
    _op7((-4_isize + ((6 * p) as isize)) * 2_isize, x6);
    _op7((-4_isize + ((7 * p) as isize)) * 2_isize, x7);
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_lpf_vertical_8_dual_sse2(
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
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`s`, `blimit0`, `limit0`, `thresh0`, `blimit1`, `limit1`, `thresh1`) are valid for the region and alignment accessed by `aom_highbd_lpf_vertical_8_dual_sse2`.
    aom_highbd_lpf_vertical_8_dual_sse2_body(
        (_rdu_b(s.cast_const()), _wru_b(s), bd, p),
        _rda_n([blimit0, blimit1, limit0, limit1, thresh0, thresh1]),
    );
}

#[inline]
#[target_feature(enable = "sse2")]
fn aom_highbd_lpf_vertical_14_sse2_body<
    _F0: Fn(usize, isize) -> __m128i,
    _F1: Fn(isize, __m128i),
>(
    (_op1, _op4, pitch, bd): (_F0, _F1, i32, i32),
    _op0: impl Fn(isize) -> __m128i,
) {
    let mut q: [__m128i; 7] = [_mm_setzero_si128(); 7];
    let mut p: [__m128i; 7] = [_mm_setzero_si128(); 7];
    let mut pq: [__m128i; 7] = [_mm_setzero_si128(); 7];
    let mut p6: __m128i = _mm_setzero_si128();
    let mut p5: __m128i = _mm_setzero_si128();
    let mut p4: __m128i = _mm_setzero_si128();
    let mut p3: __m128i = _mm_setzero_si128();
    let mut p6_2: __m128i = _mm_setzero_si128();
    let mut p5_2: __m128i = _mm_setzero_si128();
    let mut p4_2: __m128i = _mm_setzero_si128();
    let mut p3_2: __m128i = _mm_setzero_si128();
    let mut d0: __m128i = _mm_setzero_si128();
    let mut d1: __m128i = _mm_setzero_si128();
    let mut d2: __m128i = _mm_setzero_si128();
    let mut d3: __m128i = _mm_setzero_si128();
    let mut d0_2: __m128i = _mm_setzero_si128();
    let mut d1_2: __m128i = _mm_setzero_si128();
    let mut d2_2: __m128i = _mm_setzero_si128();
    let mut d3_2: __m128i = _mm_setzero_si128();
    let mut d7_2: __m128i = _mm_setzero_si128();
    p6 = _op0((-8_isize + ((0 * pitch) as isize)) * 2_isize);
    p5 = _op0((-8_isize + ((1 * pitch) as isize)) * 2_isize);
    p4 = _op0((-8_isize + ((2 * pitch) as isize)) * 2_isize);
    p3 = _op0((-8_isize + ((3 * pitch) as isize)) * 2_isize);
    [d0, p[6], p[5], p[4], p[3], p[2], p[1], p[0]] =
        highbd_transpose4x8_8x4_sse2_val([p6, p5, p4, p3]);
    p6_2 = _op0(((0 * pitch) as isize) * 2_isize);
    p5_2 = _op0(((1 * pitch) as isize) * 2_isize);
    p4_2 = _op0(((2 * pitch) as isize) * 2_isize);
    p3_2 = _op0(((3 * pitch) as isize) * 2_isize);
    [q[0], q[1], q[2], q[3], q[4], q[5], q[6], d7_2] =
        highbd_transpose4x8_8x4_sse2_val([p6_2, p5_2, p4_2, p3_2]);
    highbd_lpf_internal_14_sse2_ref_body(
        (&p, &q, &mut pq, bd),
        |_r0| _op1(0, _r0),
        |_r0| _op1(1, _r0),
        |_r0| _op1(2, _r0),
    );
    [d0, d1, d2, d3] =
        highbd_transpose8x8_low_sse2_val([d0, p[6], pq[5], pq[4], pq[3], pq[2], pq[1], pq[0]]);
    q[0] = _mm_srli_si128::<8>(pq[0]);
    q[1] = _mm_srli_si128::<8>(pq[1]);
    q[2] = _mm_srli_si128::<8>(pq[2]);
    q[3] = _mm_srli_si128::<8>(pq[3]);
    q[4] = _mm_srli_si128::<8>(pq[4]);
    q[5] = _mm_srli_si128::<8>(pq[5]);
    [d0_2, d1_2, d2_2, d3_2] =
        highbd_transpose8x8_low_sse2_val([q[0], q[1], q[2], q[3], q[4], q[5], q[6], d7_2]);
    _op4((-8_isize + ((0 * pitch) as isize)) * 2_isize, d0);
    _op4(((0 * pitch) as isize) * 2_isize, d0_2);
    _op4((-8_isize + ((1 * pitch) as isize)) * 2_isize, d1);
    _op4(((1 * pitch) as isize) * 2_isize, d1_2);
    _op4((-8_isize + ((2 * pitch) as isize)) * 2_isize, d2);
    _op4(((2 * pitch) as isize) * 2_isize, d2_2);
    _op4((-8_isize + ((3 * pitch) as isize)) * 2_isize, d3);
    _op4(((3 * pitch) as isize) * 2_isize, d3_2);
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_lpf_vertical_14_sse2(
    s: *mut u16,
    pitch: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
    bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`s`, `blimit`, `limit`, `thresh`) are valid for the region and alignment accessed by `aom_highbd_lpf_vertical_14_sse2`.
    aom_highbd_lpf_vertical_14_sse2_body(
        (_rda_n([blimit, limit, thresh]), _wru_b(s), pitch, bd),
        _rdu_b(s.cast_const()),
    );
}

#[inline]
#[target_feature(enable = "sse2")]
fn aom_highbd_lpf_vertical_14_dual_sse2_body<_F0: Fn(isize) -> __m128i, _F1: Fn(isize, __m128i)>(
    (_op0, _op7, pitch, bd): (_F0, _F1, i32, i32),
    _op1: impl Fn(usize, isize) -> __m128i,
) {
    let mut q: [__m128i; 7] = [_mm_setzero_si128(); 7];
    let mut p: [__m128i; 7] = [_mm_setzero_si128(); 7];
    let mut p6: __m128i = _mm_setzero_si128();
    let mut p5: __m128i = _mm_setzero_si128();
    let mut p4: __m128i = _mm_setzero_si128();
    let mut p3: __m128i = _mm_setzero_si128();
    let mut p2: __m128i = _mm_setzero_si128();
    let mut p1: __m128i = _mm_setzero_si128();
    let mut p0: __m128i = _mm_setzero_si128();
    let mut q0: __m128i = _mm_setzero_si128();
    let mut p6_2: __m128i = _mm_setzero_si128();
    let mut p5_2: __m128i = _mm_setzero_si128();
    let mut p4_2: __m128i = _mm_setzero_si128();
    let mut p3_2: __m128i = _mm_setzero_si128();
    let mut p2_2: __m128i = _mm_setzero_si128();
    let mut p1_2: __m128i = _mm_setzero_si128();
    let mut q0_2: __m128i = _mm_setzero_si128();
    let mut p0_2: __m128i = _mm_setzero_si128();
    let mut d0: __m128i = _mm_setzero_si128();
    let mut d7: __m128i = _mm_setzero_si128();
    let mut d0_out: __m128i = _mm_setzero_si128();
    let mut d1_out: __m128i = _mm_setzero_si128();
    let mut d2_out: __m128i = _mm_setzero_si128();
    let mut d3_out: __m128i = _mm_setzero_si128();
    let mut d4_out: __m128i = _mm_setzero_si128();
    let mut d5_out: __m128i = _mm_setzero_si128();
    let mut d6_out: __m128i = _mm_setzero_si128();
    let mut d7_out: __m128i = _mm_setzero_si128();
    p6 = _op0((-8_isize + ((0 * pitch) as isize)) * 2_isize);
    p5 = _op0((-8_isize + ((1 * pitch) as isize)) * 2_isize);
    p4 = _op0((-8_isize + ((2 * pitch) as isize)) * 2_isize);
    p3 = _op0((-8_isize + ((3 * pitch) as isize)) * 2_isize);
    p2 = _op0((-8_isize + ((4 * pitch) as isize)) * 2_isize);
    p1 = _op0((-8_isize + ((5 * pitch) as isize)) * 2_isize);
    p0 = _op0((-8_isize + ((6 * pitch) as isize)) * 2_isize);
    q0 = _op0((-8_isize + ((7 * pitch) as isize)) * 2_isize);
    [d0, p[6], p[5], p[4], p[3], p[2], p[1], p[0]] =
        highbd_transpose8x8_sse2_val([p6, p5, p4, p3, p2, p1, p0, q0]);
    p6_2 = _op0(((0 * pitch) as isize) * 2_isize);
    p5_2 = _op0(((1 * pitch) as isize) * 2_isize);
    p4_2 = _op0(((2 * pitch) as isize) * 2_isize);
    p3_2 = _op0(((3 * pitch) as isize) * 2_isize);
    p2_2 = _op0(((4 * pitch) as isize) * 2_isize);
    p1_2 = _op0(((5 * pitch) as isize) * 2_isize);
    p0_2 = _op0(((6 * pitch) as isize) * 2_isize);
    q0_2 = _op0(((7 * pitch) as isize) * 2_isize);
    [q[0], q[1], q[2], q[3], q[4], q[5], q[6], d7] =
        highbd_transpose8x8_sse2_val([p6_2, p5_2, p4_2, p3_2, p2_2, p1_2, p0_2, q0_2]);
    highbd_lpf_internal_14_dual_sse2_ref_body(
        (&mut p, &mut q, bd),
        |_r0| _op1(0, _r0),
        |_r0| _op1(1, _r0),
        |_r0| _op1(2, _r0),
        |_r0| _op1(3, _r0),
        |_r0| _op1(4, _r0),
        |_r0| _op1(5, _r0),
    );
    [
        d0_out, d1_out, d2_out, d3_out, d4_out, d5_out, d6_out, d7_out,
    ] = highbd_transpose8x8_sse2_val([d0, p[6], p[5], p[4], p[3], p[2], p[1], p[0]]);
    _op7((-8_isize + ((0 * pitch) as isize)) * 2_isize, d0_out);
    _op7((-8_isize + ((1 * pitch) as isize)) * 2_isize, d1_out);
    _op7((-8_isize + ((2 * pitch) as isize)) * 2_isize, d2_out);
    _op7((-8_isize + ((3 * pitch) as isize)) * 2_isize, d3_out);
    _op7((-8_isize + ((4 * pitch) as isize)) * 2_isize, d4_out);
    _op7((-8_isize + ((5 * pitch) as isize)) * 2_isize, d5_out);
    _op7((-8_isize + ((6 * pitch) as isize)) * 2_isize, d6_out);
    _op7((-8_isize + ((7 * pitch) as isize)) * 2_isize, d7_out);
    [
        d0_out, d1_out, d2_out, d3_out, d4_out, d5_out, d6_out, d7_out,
    ] = highbd_transpose8x8_sse2_val([q[0], q[1], q[2], q[3], q[4], q[5], q[6], d7]);
    _op7(((0 * pitch) as isize) * 2_isize, d0_out);
    _op7(((1 * pitch) as isize) * 2_isize, d1_out);
    _op7(((2 * pitch) as isize) * 2_isize, d2_out);
    _op7(((3 * pitch) as isize) * 2_isize, d3_out);
    _op7(((4 * pitch) as isize) * 2_isize, d4_out);
    _op7(((5 * pitch) as isize) * 2_isize, d5_out);
    _op7(((6 * pitch) as isize) * 2_isize, d6_out);
    _op7(((7 * pitch) as isize) * 2_isize, d7_out);
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_lpf_vertical_14_dual_sse2(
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
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`s`, `blimit0`, `limit0`, `thresh0`, `blimit1`, `limit1`, `thresh1`) are valid for the region and alignment accessed by `aom_highbd_lpf_vertical_14_dual_sse2`.
    aom_highbd_lpf_vertical_14_dual_sse2_body(
        (_rdu_b(s.cast_const()), _wru_b(s), pitch, bd),
        _rda_n([blimit0, blimit1, limit0, limit1, thresh0, thresh1]),
    );
}
