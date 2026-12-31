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

// Ported from upstream/aom/aom_dsp/variance.c.
// Safe Rust cores with minimal `extern "C-unwind"` RTCD shims.

use crate::aom_ports::mem::CONVERT_TO_SHORTPTR as sp;

mod env {
    use core::marker::PhantomData;
    use core::slice::{from_raw_parts as sl, from_raw_parts_mut as slm};

    use super::{core_impl as C, sp};

    /// A read-only 2D strided plane view of `height` rows, each `width` elements wide.
    ///
    /// Unlike a flat `&[T]`, `Plane2D` supports arbitrary signed strides (including
    /// zero, `< width`, or negative) without forming references over inter-row
    /// padding or trailing padding past the final row.
    #[derive(Clone, Copy)]
    pub(crate) struct Plane2D<'a, T>(*const T, isize, usize, usize, PhantomData<&'a T>);

    #[inline(always)]
    fn validate_plane<T>(base: *const T, stride: isize, width: usize, height: usize) {
        if height > 0 && width > 0 {
            assert!(!base.is_null() && base.is_aligned());
            assert!(isize::try_from(height - 1)
                .ok()
                .and_then(|m| m.checked_mul(stride))
                .is_some());
        }
    }

    impl<'a, T> Plane2D<'a, T> {
        // SAFETY: caller guarantees that for every `y in 0..height`,
        // `base.offset((y as isize) * stride)` is properly aligned and points to
        // `width` initialized, readable `T` elements valid for `'a`.
        #[inline(always)]
        pub(crate) unsafe fn from_raw(
            base: *const T,
            stride: isize,
            width: usize,
            height: usize,
        ) -> Self {
            validate_plane(base, stride, width, height);
            Self(base, stride, width, height, PhantomData)
        }

        #[inline(always)]
        pub(crate) fn width(&self) -> usize {
            self.2
        }

        #[inline(always)]
        pub(crate) fn height(&self) -> usize {
            self.3
        }

        /// Returns row `y` as a slice of `self.width` elements.
        #[inline(always)]
        pub(crate) fn row(&self, y: usize) -> &'a [T] {
            assert!(y < self.3);
            if self.2 == 0 {
                return &[];
            }
            let off = (y as isize) * self.1;
            // SAFETY: `y < self.height` is checked above; `Plane2D::from_raw`
            // guarantees that `base.offset(off)` points to `self.width`
            // initialized, aligned, readable elements for `'a`.
            unsafe { sl(self.0.offset(off), self.2) }
        }
    }

    pub(super) enum VarStep {
        P8,
        P16,
        Wr(u32),
    }
    pub(super) enum VarOut<'a> {
        U8(Plane2D<'a, u8>, Plane2D<'a, u8>),
        U16(Plane2D<'a, u16>, Plane2D<'a, u16>),
        None,
    }

    pub(super) struct VarMse<const W: usize, const H: usize, const BD: u32, const MSE: bool>(
        *const u8,
        isize,
        *const u8,
        isize,
        *mut u32,
    );

    impl<const W: usize, const H: usize, const BD: u32, const MSE: bool> VarMse<W, H, BD, MSE> {
        // SAFETY: caller guarantees `a`/`b` cover `W x H` at `as_`/`bs` (for `BD`) and `sse` is writable.
        #[inline(always)]
        pub(super) unsafe fn new(
            a: *const u8,
            as_: i32,
            b: *const u8,
            bs: i32,
            sse: *mut u32,
        ) -> Self {
            Self(a, as_ as isize, b, bs as isize, sse)
        }

        #[inline(always)]
        pub(super) fn step(&mut self, s: VarStep) -> VarOut<'_> {
            match s {
                VarStep::P8 => assert_eq!(BD, 0),
                VarStep::P16 => assert_ne!(BD, 0, "16-bit planes need a high bit depth"),
                VarStep::Wr(_) => assert!(!self.4.is_null() && self.4.is_aligned()),
            }
            // SAFETY: `VarMse::new` guarantees `a`/`b` cover `W x H` for `BD` and `sse` is writable;
            // `BD` and `sse` non-null/alignment were checked above and `&mut self` prevents aliasing.
            unsafe {
                match s {
                    VarStep::P8 => VarOut::U8(
                        Plane2D::from_raw(self.0, self.1, W, H),
                        Plane2D::from_raw(self.2, self.3, W, H),
                    ),
                    VarStep::P16 => VarOut::U16(
                        Plane2D::from_raw(sp(self.0), self.1, W, H),
                        Plane2D::from_raw(sp(self.2), self.3, W, H),
                    ),
                    VarStep::Wr(v) => {
                        self.4.write(v);
                        VarOut::None
                    }
                }
            }
        }

        #[inline(always)]
        pub(super) fn run(mut self) -> u32 {
            let (var, sv) = if BD == 0 {
                let VarOut::U8(pa, pb) = self.step(VarStep::P8) else {
                    unreachable!()
                };
                C::var_or_mse::<W, H, MSE>(pa, pb)
            } else {
                let VarOut::U16(pa, pb) = self.step(VarStep::P16) else {
                    unreachable!()
                };
                C::highbd_var_or_mse::<W, H, BD, MSE>(pa, pb)
            };
            self.step(VarStep::Wr(sv));
            var
        }
    }

    pub(super) enum SubOp {
        Sub(*const u8, i32, i32, i32, *const u8, i32, *mut u32),
        Avg(
            *const u8,
            i32,
            i32,
            i32,
            *const u8,
            i32,
            *mut u32,
            *const u8,
        ),
        Msk(
            *const u8,
            i32,
            i32,
            i32,
            *const u8,
            i32,
            *const u8,
            *const u8,
            i32,
            i32,
            *mut u32,
        ),
        Obmc(*const u8, i32, *const i32, *const i32, *mut u32),
        Osub(*const u8, i32, i32, i32, *const i32, *const i32, *mut u32),
    }

    pub(super) enum SubReq {
        Read,
        Wr(u32),
    }
    pub(super) enum SubGot<'a> {
        Sub8(Plane2D<'a, u8>, Plane2D<'a, u8>),
        Sub16(Plane2D<'a, u16>, Plane2D<'a, u16>),
        Avg8(Plane2D<'a, u8>, Plane2D<'a, u8>, &'a [u8]),
        Avg16(Plane2D<'a, u16>, Plane2D<'a, u16>, &'a [u16]),
        Msk8(Plane2D<'a, u8>, Plane2D<'a, u8>, &'a [u8], Plane2D<'a, u8>),
        Msk16(
            Plane2D<'a, u16>,
            Plane2D<'a, u16>,
            &'a [u16],
            Plane2D<'a, u8>,
        ),
        Obmc8(Plane2D<'a, u8>, &'a [i32], &'a [i32]),
        Obmc16(Plane2D<'a, u16>, &'a [i32], &'a [i32]),
        None,
    }

    pub(super) struct SubCall<const W: usize, const H: usize, const BD: u32>(SubOp);

    impl<const W: usize, const H: usize, const BD: u32> SubCall<W, H, BD> {
        // SAFETY: caller guarantees all pointers in `op` satisfy the selected subpel/OBMC preconditions.
        #[inline(always)]
        pub(super) unsafe fn new(op: SubOp) -> Self {
            Self(op)
        }

        #[inline(always)]
        pub(super) fn step(&mut self, req: SubReq) -> SubGot<'_> {
            let (w1, h1, wh) = (
                W + 1,
                H + 1,
                W.checked_mul(H).expect("subpel area overflow"),
            );
            enum R {
                Sub8(*const u8, isize, *const u8, isize),
                Sub16(*const u16, isize, *const u16, isize),
                Avg8(*const u8, isize, *const u8, isize, *const u8),
                Avg16(*const u16, isize, *const u16, isize, *const u16),
                Msk8(
                    *const u8,
                    isize,
                    *const u8,
                    isize,
                    *const u8,
                    *const u8,
                    isize,
                ),
                Msk16(
                    *const u16,
                    isize,
                    *const u16,
                    isize,
                    *const u16,
                    *const u8,
                    isize,
                ),
                Obmc8(*const u8, isize, usize, usize, *const i32, *const i32),
                Obmc16(*const u16, isize, usize, usize, *const i32, *const i32),
                Wr(*mut u32, u32),
            }
            let chk_sl = |p: *const u8| assert!(wh == 0 || !p.is_null());
            let chk_sl16 = |p: *const u16| assert!(wh == 0 || (!p.is_null() && p.is_aligned()));
            let chk_i32 = |p: *const i32| assert!(wh == 0 || (!p.is_null() && p.is_aligned()));
            let r = match (&self.0, req) {
                (SubOp::Sub(a, sa, _, _, b, sb, _), SubReq::Read) if BD == 0 => {
                    R::Sub8(*a, *sa as isize, *b, *sb as isize)
                }
                (SubOp::Sub(a, sa, _, _, b, sb, _), SubReq::Read) => {
                    R::Sub16(sp(*a), *sa as isize, sp(*b), *sb as isize)
                }
                (SubOp::Avg(a, sa, _, _, b, sb, _, sc), SubReq::Read) if BD == 0 => {
                    chk_sl(*sc);
                    R::Avg8(*a, *sa as isize, *b, *sb as isize, *sc)
                }
                (SubOp::Avg(a, sa, _, _, b, sb, _, sc), SubReq::Read) => {
                    let sc16 = sp(*sc).cast_const();
                    chk_sl16(sc16);
                    R::Avg16(sp(*a), *sa as isize, sp(*b), *sb as isize, sc16)
                }
                (SubOp::Msk(a, sa, _, _, b, sb, sc, m, ms, ..), SubReq::Read) if BD == 0 => {
                    chk_sl(*sc);
                    R::Msk8(*a, *sa as isize, *b, *sb as isize, *sc, *m, *ms as isize)
                }
                (SubOp::Msk(a, sa, _, _, b, sb, sc, m, ms, ..), SubReq::Read) => {
                    let sc16 = sp(*sc).cast_const();
                    chk_sl16(sc16);
                    R::Msk16(
                        sp(*a),
                        *sa as isize,
                        sp(*b),
                        *sb as isize,
                        sc16,
                        *m,
                        *ms as isize,
                    )
                }
                (SubOp::Obmc(p, s, w, m, _), SubReq::Read) if BD == 0 => {
                    (chk_i32(*w), chk_i32(*m));
                    R::Obmc8(*p, *s as isize, W, H, *w, *m)
                }
                (SubOp::Obmc(p, s, w, m, _), SubReq::Read) => {
                    (chk_i32(*w), chk_i32(*m));
                    R::Obmc16(sp(*p), *s as isize, W, H, *w, *m)
                }
                (SubOp::Osub(a, s, _, _, w, m, _), SubReq::Read) if BD == 0 => {
                    (chk_i32(*w), chk_i32(*m));
                    R::Obmc8(*a, *s as isize, w1, h1, *w, *m)
                }
                (SubOp::Osub(a, s, _, _, w, m, _), SubReq::Read) => {
                    (chk_i32(*w), chk_i32(*m));
                    R::Obmc16(sp(*a), *s as isize, w1, h1, *w, *m)
                }
                (
                    SubOp::Sub(.., sse)
                    | SubOp::Avg(_, _, _, _, _, _, sse, _)
                    | SubOp::Msk(.., sse)
                    | SubOp::Obmc(.., sse)
                    | SubOp::Osub(.., sse),
                    SubReq::Wr(v),
                ) => {
                    assert!(!sse.is_null() && sse.is_aligned());
                    R::Wr(*sse, v)
                }
            };
            // SAFETY: `SubCall::new` guarantees raw pointers in `self.0` cover their required extents for `BD`;
            // alignment/non-null checks ran above and `&mut self` prevents aliasing across calls.
            unsafe {
                let p8 = |p, s, w, h| Plane2D::<u8>::from_raw(p, s, w, h);
                let p16 = |p, s, w, h| Plane2D::<u16>::from_raw(p, s, w, h);
                match r {
                    R::Sub8(a, sa, b, sb) => SubGot::Sub8(p8(a, sa, w1, h1), p8(b, sb, W, H)),
                    R::Sub16(a, sa, b, sb) => SubGot::Sub16(p16(a, sa, w1, h1), p16(b, sb, W, H)),
                    R::Avg8(a, sa, b, sb, sc) => {
                        SubGot::Avg8(p8(a, sa, w1, h1), p8(b, sb, W, H), sl(sc, wh))
                    }
                    R::Avg16(a, sa, b, sb, sc) => {
                        SubGot::Avg16(p16(a, sa, w1, h1), p16(b, sb, W, H), sl(sc, wh))
                    }
                    R::Msk8(a, sa, b, sb, sc, m, ms) => SubGot::Msk8(
                        p8(a, sa, w1, h1),
                        p8(b, sb, W, H),
                        sl(sc, wh),
                        p8(m, ms, W, H),
                    ),
                    R::Msk16(a, sa, b, sb, sc, m, ms) => SubGot::Msk16(
                        p16(a, sa, w1, h1),
                        p16(b, sb, W, H),
                        sl(sc, wh),
                        p8(m, ms, W, H),
                    ),
                    R::Obmc8(a, sa, aw, ah, w, m) => {
                        SubGot::Obmc8(p8(a, sa, aw, ah), sl(w, wh), sl(m, wh))
                    }
                    R::Obmc16(a, sa, aw, ah, w, m) => {
                        SubGot::Obmc16(p16(a, sa, aw, ah), sl(w, wh), sl(m, wh))
                    }
                    R::Wr(p, v) => (p.write(v), SubGot::None).1,
                }
            }
        }

        #[inline(always)]
        pub(super) fn run(mut self) -> u32 {
            let (xo, yo, inv, is_obmc) = match self.0 {
                SubOp::Sub(_, _, xo, yo, ..) | SubOp::Avg(_, _, xo, yo, ..) => {
                    (xo as usize, yo as usize, false, false)
                }
                SubOp::Msk(_, _, xo, yo, _, _, _, _, _, inv, _) => {
                    (xo as usize, yo as usize, inv != 0, false)
                }
                SubOp::Obmc(..) => (0, 0, false, true),
                SubOp::Osub(_, _, xo, yo, ..) => (xo as usize, yo as usize, false, false),
            };
            let r = match self.step(SubReq::Read) {
                SubGot::Sub8(a, b) => C::sub_pixel_variance_block::<W, H>(a, xo, yo, b),
                SubGot::Sub16(a, b) => C::highbd_sub_pixel_variance_block::<W, H, BD>(a, xo, yo, b),
                SubGot::Avg8(a, b, sc) => C::sub_pixel_avg_variance_block::<W, H>(a, xo, yo, b, sc),
                SubGot::Avg16(a, b, sc) => {
                    C::highbd_sub_pixel_avg_variance_block::<W, H, BD>(a, xo, yo, b, sc)
                }
                SubGot::Msk8(a, b, sc, m) => {
                    C::masked_sub_pixel_variance_block::<W, H>(a, xo, yo, b, sc, m, inv)
                }
                SubGot::Msk16(a, b, sc, m) => {
                    C::highbd_masked_sub_pixel_variance_block::<W, H, BD>(a, xo, yo, b, sc, m, inv)
                }
                SubGot::Obmc8(a, w, m) if is_obmc => C::obmc_variance_block::<W, H>(a, w, m),
                SubGot::Obmc16(a, w, m) if is_obmc => {
                    C::highbd_obmc_variance_block::<W, H, BD>(a, w, m)
                }
                SubGot::Obmc8(a, w, m) => C::obmc_sub_pixel_variance_block::<W, H>(a, xo, yo, w, m),
                SubGot::Obmc16(a, w, m) => {
                    C::highbd_obmc_sub_pixel_variance_block::<W, H, BD>(a, xo, yo, w, m)
                }
                SubGot::None => unreachable!(),
            };
            self.step(SubReq::Wr(r.1));
            r.0
        }
    }

    pub(super) enum MiscOp {
        MbSs(*const i16),
        SseOdd8(*const u8, i32, *const u8, i32, i32, i32),
        SseOdd16(*const u8, i32, *const u8, i32, i32, i32),
        Quad8(
            *const u8,
            i32,
            *const u8,
            i32,
            *mut u32,
            *mut i32,
            *mut u32,
            *mut i32,
            *mut u32,
        ),
        Dual16(
            *const u8,
            i32,
            *const u8,
            i32,
            *mut u32,
            *mut u32,
            *mut i32,
            *mut u32,
        ),
        Comp8(
            *mut u8,
            *const u8,
            i32,
            i32,
            *const u8,
            i32,
            *const u8,
            i32,
            i32,
        ),
        Comp16(
            *mut u8,
            *const u8,
            i32,
            i32,
            *const u8,
            i32,
            *const u8,
            i32,
            i32,
        ),
        Bil(*const u16, *mut u16, u32, isize, u32, u32, *const u8),
        MseWxh(*mut u8, i32, *mut u16, i32, i32, i32),
        Mse16xh(*mut u8, i32, *mut u16, i32, i32),
        MseWxhHbd(*mut u16, i32, *mut u16, i32, i32, i32),
        Stat8(*const u8, i32, i32, i32),
        Stat16(*const u16, i32, i32, i32),
    }

    pub(super) enum MiscNeed {
        Read,
        WrQuad([u32; 4], [i32; 4], [u32; 4], u32, i32),
        WrDual([u32; 2], [u32; 2], u32, i32),
    }
    pub(super) enum MiscGot<'a> {
        None,
        MbSs(&'a [i16; 256]),
        P8(Plane2D<'a, u8>),
        P16(Plane2D<'a, u16>),
        Pair8(Plane2D<'a, u8>, Plane2D<'a, u8>),
        Pair16(Plane2D<'a, u16>, Plane2D<'a, u16>),
        Pair816(Plane2D<'a, u8>, Plane2D<'a, u16>),
        Mse16(Plane2D<'a, u8>, &'a [u16], usize, usize),
        Comp8In(&'a mut [u8], &'a [u8], Option<(Plane2D<'a, u8>, bool)>),
        Comp8Out(
            &'a mut [core::mem::MaybeUninit<u8>],
            &'a [u8],
            Plane2D<'a, u8>,
            Option<(Plane2D<'a, u8>, bool)>,
        ),
        Comp16In(&'a mut [u16], &'a [u16], Option<(Plane2D<'a, u8>, bool)>),
        Comp16Out(
            &'a mut [core::mem::MaybeUninit<u16>],
            &'a [u16],
            Plane2D<'a, u16>,
            Option<(Plane2D<'a, u8>, bool)>,
        ),
        Bil(
            Plane2D<'a, u16>,
            Plane2D<'a, u16>,
            &'a mut [core::mem::MaybeUninit<u16>],
            [u8; 2],
        ),
    }

    pub(super) struct MiscCall(MiscOp);

    impl MiscCall {
        // SAFETY: caller guarantees all raw pointers in `op` satisfy the operation's preconditions.
        #[inline(always)]
        pub(super) unsafe fn new(op: MiscOp) -> Self {
            Self(op)
        }

        #[inline(always)]
        pub(super) fn step(&mut self, n: MiscNeed) -> MiscGot<'_> {
            enum R {
                None,
                MbSs(*const i16),
                P8(*const u8, isize, usize, usize),
                P16(*const u16, isize, usize, usize),
                Pair8(*const u8, isize, *const u8, isize, usize, usize),
                Pair16(*const u16, isize, *const u16, isize, usize, usize),
                Pair816(*const u8, isize, *const u16, isize, usize, usize),
                Mse16(*const u8, isize, *const u16, usize, usize, usize, usize),
                Comp8In(
                    *mut u8,
                    *const u8,
                    usize,
                    *const u8,
                    isize,
                    usize,
                    usize,
                    bool,
                ),
                Comp8Out(
                    *mut u8,
                    *const u8,
                    *const u8,
                    isize,
                    usize,
                    *const u8,
                    isize,
                    usize,
                    usize,
                    bool,
                ),
                Comp16In(
                    *mut u16,
                    *const u16,
                    usize,
                    *const u8,
                    isize,
                    usize,
                    usize,
                    bool,
                ),
                Comp16Out(
                    *mut u16,
                    *const u16,
                    *const u16,
                    isize,
                    usize,
                    *const u8,
                    isize,
                    usize,
                    usize,
                    bool,
                ),
                Bil(
                    *const u16,
                    isize,
                    isize,
                    *mut u16,
                    usize,
                    usize,
                    usize,
                    *const u8,
                ),
                WrQ(
                    *mut u32,
                    *mut i32,
                    *mut u32,
                    *mut u32,
                    *mut i32,
                    [u32; 4],
                    [i32; 4],
                    [u32; 4],
                    u32,
                    i32,
                ),
                WrD(
                    *mut u32,
                    *mut u32,
                    *mut u32,
                    *mut i32,
                    [u32; 2],
                    [u32; 2],
                    u32,
                    i32,
                ),
            }
            let r = match (&self.0, n) {
                (MiscOp::MbSs(a), MiscNeed::Read) => {
                    assert!(!a.is_null() && a.is_aligned());
                    R::MbSs(*a)
                }
                (MiscOp::SseOdd8(a, sa, b, sb, w, h), MiscNeed::Read) => R::Pair8(
                    *a,
                    *sa as isize,
                    *b,
                    *sb as isize,
                    (*w).max(0) as usize,
                    (*h).max(0) as usize,
                ),
                (MiscOp::SseOdd16(a, sa, b, sb, w, h), MiscNeed::Read) => R::Pair16(
                    sp(*a),
                    *sa as isize,
                    sp(*b),
                    *sb as isize,
                    (*w).max(0) as usize,
                    (*h).max(0) as usize,
                ),
                (MiscOp::Quad8(a, sa, b, sb, ..), MiscNeed::Read) => {
                    R::Pair8(*a, *sa as isize, *b, *sb as isize, 32, 8)
                }
                (MiscOp::Dual16(a, sa, b, sb, ..), MiscNeed::Read) => {
                    R::Pair8(*a, *sa as isize, *b, *sb as isize, 32, 16)
                }
                (MiscOp::MseWxh(d, ds, b, bs, w, h), MiscNeed::Read) => R::Pair816(
                    *d,
                    *ds as isize,
                    *b,
                    *bs as isize,
                    (*w).max(0) as usize,
                    (*h).max(0) as usize,
                ),
                (MiscOp::Mse16xh(d, ds, s, w, h), MiscNeed::Read) => {
                    if *w > 0 && *h > 0 && (16 / *w as usize) > 0 {
                        let (wu, hu) = (*w as usize, *h as usize);
                        let cols = (16 / wu) * wu;
                        let len = cols.checked_mul(hu).expect("mse16xh area overflow");
                        assert!(!s.is_null() && s.is_aligned());
                        R::Mse16(*d, *ds as isize, *s, cols, hu, len, wu)
                    } else {
                        R::None
                    }
                }
                (MiscOp::MseWxhHbd(d, ds, b, bs, w, h), MiscNeed::Read) => R::Pair16(
                    *d,
                    *ds as isize,
                    *b,
                    *bs as isize,
                    (*w).max(0) as usize,
                    (*h).max(0) as usize,
                ),
                (MiscOp::Stat8(a, s, bw, bh), MiscNeed::Read) => R::P8(
                    *a,
                    *s as isize,
                    (*bw).max(0) as usize,
                    (*bh).max(0) as usize,
                ),
                (MiscOp::Stat16(a, s, bw, bh), MiscNeed::Read) => R::P16(
                    *a,
                    *s as isize,
                    (*bw).max(0) as usize,
                    (*bh).max(0) as usize,
                ),
                (MiscOp::Comp8(cp, p, w, h, rf, rs, m, ms, inv), MiscNeed::Read) => {
                    if *w > 0 && *h > 0 {
                        let (wu, hu) = (*w as usize, *h as usize);
                        let l = wu.checked_mul(hu).expect("comp8 area overflow");
                        assert!(!cp.is_null() && !p.is_null());
                        if core::ptr::eq(*cp, *rf) && *rs == *w {
                            R::Comp8In(*cp, *p, l, *m, *ms as isize, wu, hu, *inv != 0)
                        } else {
                            R::Comp8Out(
                                *cp,
                                *p,
                                *rf,
                                *rs as isize,
                                l,
                                *m,
                                *ms as isize,
                                wu,
                                hu,
                                *inv != 0,
                            )
                        }
                    } else {
                        R::None
                    }
                }
                (MiscOp::Comp16(cp, p, w, h, rf, rs, m, ms, inv), MiscNeed::Read) => {
                    if *w > 0 && *h > 0 {
                        let (wu, hu) = (*w as usize, *h as usize);
                        let l = wu.checked_mul(hu).expect("comp16 area overflow");
                        let (cp16, p16, r16) = (sp(*cp), sp(*p).cast_const(), sp(*rf));
                        assert!(
                            !cp16.is_null()
                                && cp16.is_aligned()
                                && !p16.is_null()
                                && p16.is_aligned()
                        );
                        if core::ptr::eq(cp16, r16) && *rs == *w {
                            R::Comp16In(cp16, p16, l, *m, *ms as isize, wu, hu, *inv != 0)
                        } else {
                            R::Comp16Out(
                                cp16,
                                p16,
                                r16,
                                *rs as isize,
                                l,
                                *m,
                                *ms as isize,
                                wu,
                                hu,
                                *inv != 0,
                            )
                        }
                    } else {
                        R::None
                    }
                }
                (MiscOp::Bil(s, o, sppl, st, oh, ow, f), MiscNeed::Read) => {
                    if *ow != 0 && *oh != 0 {
                        let (wu, hu) = (*ow as usize, *oh as usize);
                        let l = wu.checked_mul(hu).expect("bil area overflow");
                        assert!(!s.is_null() && !o.is_null() && o.is_aligned() && !f.is_null());
                        R::Bil(*s, *st, *sppl as isize, *o, wu, hu, l, *f)
                    } else {
                        R::None
                    }
                }
                (
                    MiscOp::Quad8(_, _, _, _, s8, m8, ts, tm, v8),
                    MiscNeed::WrQuad(s, m, v, ds, dm),
                ) => {
                    assert!(
                        !s8.is_null()
                            && !m8.is_null()
                            && !v8.is_null()
                            && !ts.is_null()
                            && !tm.is_null()
                    );
                    R::WrQ(*s8, *m8, *v8, *ts, *tm, s, m, v, ds, dm)
                }
                (MiscOp::Dual16(_, _, _, _, s16, ts, tm, v16), MiscNeed::WrDual(s, v, ds, dm)) => {
                    assert!(!s16.is_null() && !v16.is_null() && !ts.is_null() && !tm.is_null());
                    R::WrD(*s16, *v16, *ts, *tm, s, v, ds, dm)
                }
                _ => panic!("mismatched MiscNeed for MiscOp"),
            };
            // SAFETY: `MiscCall::new` guarantees raw pointers in `self.0` satisfy the operation's preconditions;
            // all dimensions, non-null/alignment, and in-place checks ran above and `&mut self` prevents aliasing.
            unsafe {
                let p8 = |p, s, w, h| Plane2D::<u8>::from_raw(p, s, w, h);
                let p16 = |p, s, w, h| Plane2D::<u16>::from_raw(p, s, w, h);
                let mk =
                    |m: *const u8, ms, w, h, inv| (!m.is_null()).then(|| (p8(m, ms, w, h), inv));
                match r {
                    R::None => MiscGot::None,
                    R::MbSs(a) => MiscGot::MbSs(&*(a as *const [i16; 256])),
                    R::P8(p, s, w, h) => MiscGot::P8(p8(p, s, w, h)),
                    R::P16(p, s, w, h) => MiscGot::P16(p16(p, s, w, h)),
                    R::Pair8(a, sa, b, sb, w, h) => {
                        MiscGot::Pair8(p8(a, sa, w, h), p8(b, sb, w, h))
                    }
                    R::Pair16(a, sa, b, sb, w, h) => {
                        MiscGot::Pair16(p16(a, sa, w, h), p16(b, sb, w, h))
                    }
                    R::Pair816(a, sa, b, sb, w, h) => {
                        MiscGot::Pair816(p8(a, sa, w, h), p16(b, sb, w, h))
                    }
                    R::Mse16(d, ds, s, cols, hu, len, wu) => {
                        MiscGot::Mse16(p8(d, ds, cols, hu), sl(s, len), wu, hu)
                    }
                    R::Comp8In(cp, p, l, m, ms, w, h, inv) => {
                        MiscGot::Comp8In(slm(cp, l), sl(p, l), mk(m, ms, w, h, inv))
                    }
                    R::Comp8Out(cp, p, rf, rs, l, m, ms, w, h, inv) => MiscGot::Comp8Out(
                        slm(cp.cast(), l),
                        sl(p, l),
                        p8(rf, rs, w, h),
                        mk(m, ms, w, h, inv),
                    ),
                    R::Comp16In(cp, p, l, m, ms, w, h, inv) => {
                        MiscGot::Comp16In(slm(cp, l), sl(p, l), mk(m, ms, w, h, inv))
                    }
                    R::Comp16Out(cp, p, rf, rs, l, m, ms, w, h, inv) => MiscGot::Comp16Out(
                        slm(cp.cast(), l),
                        sl(p, l),
                        p16(rf, rs, w, h),
                        mk(m, ms, w, h, inv),
                    ),
                    R::Bil(s, st, sppl, o, w, h, l, f) => MiscGot::Bil(
                        p16(s, sppl, w, h),
                        p16(s.offset(st), sppl, w, h),
                        slm(o.cast(), l),
                        [*f, *f.add(1)],
                    ),
                    R::WrQ(s8, m8, v8, ts, tm, s, m, v, ds, dm) => {
                        (
                            s8.cast::<[u32; 4]>().write(s),
                            m8.cast::<[i32; 4]>().write(m),
                            v8.cast::<[u32; 4]>().write(v),
                        );
                        (*ts = (*ts).wrapping_add(ds), *tm = (*tm).wrapping_add(dm));
                        MiscGot::None
                    }
                    R::WrD(s16, v16, ts, tm, s, v, ds, dm) => {
                        (
                            s16.cast::<[u32; 2]>().write(s),
                            v16.cast::<[u32; 2]>().write(v),
                        );
                        (*ts = (*ts).wrapping_add(ds), *tm = (*tm).wrapping_add(dm));
                        MiscGot::None
                    }
                }
            }
        }

        #[inline(always)]
        pub(super) fn exec(mut self) -> u64 {
            enum Post {
                Ret(u64),
                Quad([u32; 4], [i32; 4], [u32; 4], u32, i32),
                Dual([u32; 2], [u32; 2], u32, i32),
            }
            let kind = match self.0 {
                MiscOp::SseOdd8(..) => 0,
                MiscOp::SseOdd16(..) => 1,
                MiscOp::MseWxhHbd(..) => 2,
                MiscOp::Quad8(..) => 3,
                MiscOp::Dual16(..) => 4,
                _ => 5,
            };
            let post = match self.step(MiscNeed::Read) {
                MiscGot::None => Post::Ret(0),
                MiscGot::MbSs(arr) => Post::Ret(C::get_mb_ss(arr) as u64),
                MiscGot::P8(p) => Post::Ret(C::calc_variance_stat(p) as u64),
                MiscGot::P16(p) => Post::Ret(C::calc_variance_stat(p) as u64),
                MiscGot::Pair8(a, b) if kind == 0 => Post::Ret(C::variance_dyn(a, b).0 as u64),
                MiscGot::Pair8(a, b) if kind == 3 => {
                    let (s, m, v, ds, dm) = C::var_sse_sum_8x8_quad(a, b);
                    Post::Quad(s, m, v, ds, dm)
                }
                MiscGot::Pair8(a, b) => {
                    let (s, v, ds, dm) = C::var_sse_sum_16x16_dual(a, b);
                    Post::Dual(s, v, ds, dm)
                }
                MiscGot::Pair16(a, b) if kind == 1 => Post::Ret(C::highbd_variance64_dyn(a, b).0),
                MiscGot::Pair16(a, b) => Post::Ret(C::mse_wxh_16bit_highbd(a, b)),
                MiscGot::Pair816(a, b) => Post::Ret(C::mse_wxh_16bit(a, b)),
                MiscGot::Mse16(a, s, wu, hu) => Post::Ret(C::mse_16xh_16bit(a, s, wu, hu)),
                MiscGot::Comp8In(dst, pred, msk) => {
                    C::comp_pred_u8_in(dst, pred, msk);
                    Post::Ret(0)
                }
                MiscGot::Comp8Out(dst, pred, rf, msk) => {
                    C::comp_pred_u8_out(dst, pred, rf, msk);
                    Post::Ret(0)
                }
                MiscGot::Comp16In(dst, pred, msk) => {
                    C::comp_pred_u16_in(dst, pred, msk);
                    Post::Ret(0)
                }
                MiscGot::Comp16Out(dst, pred, rf, msk) => {
                    C::comp_pred_u16_out(dst, pred, rf, msk);
                    Post::Ret(0)
                }
                MiscGot::Bil(a, b, o, fl) => {
                    C::highbd_bil_pass_planes(a, b, o, fl);
                    Post::Ret(0)
                }
            };
            match post {
                Post::Ret(v) => v,
                Post::Quad(s, m, v, ds, dm) => {
                    self.step(MiscNeed::WrQuad(s, m, v, ds, dm));
                    0
                }
                Post::Dual(s, v, ds, dm) => {
                    self.step(MiscNeed::WrDual(s, v, ds, dm));
                    0
                }
            }
        }
    }
}

pub(crate) use env::Plane2D;

#[forbid(unsafe_code)]
mod core_impl {
    use core::mem::MaybeUninit;

    use super::Plane2D;

    pub(super) const BILINEAR_FILTERS_2T: [[u8; 2]; 8] = [
        [128, 0],
        [112, 16],
        [96, 32],
        [80, 48],
        [64, 64],
        [48, 80],
        [32, 96],
        [16, 112],
    ];

    const GAU_FILTER: [[i32; 3]; 3] = [[1, 2, 1], [2, 4, 2], [1, 2, 1]];

    #[inline]
    pub(super) fn get_mb_ss(a: &[i16; 256]) -> u32 {
        let mut sum = 0u32;
        for &v in a {
            let x = v as i32;
            sum = sum.wrapping_add((x * x) as u32);
        }
        sum
    }

    #[inline]
    pub(super) fn variance_dyn(a: Plane2D<'_, u8>, b: Plane2D<'_, u8>) -> (u32, i32) {
        let w = a.width();
        let h = a.height();
        let mut tsum = 0i32;
        let mut tsse = 0u32;
        for y in 0..h {
            let ar = a.row(y);
            let br = b.row(y);
            for j in 0..w {
                let diff = ar[j] as i32 - br[j] as i32;
                tsum = tsum.wrapping_add(diff);
                tsse = tsse.wrapping_add((diff * diff) as u32);
            }
        }
        (tsse, tsum)
    }

    #[inline]
    pub(super) fn variance_block_stats<const W: usize, const H: usize>(
        a: Plane2D<'_, u8>,
        b: Plane2D<'_, u8>,
    ) -> (u32, i32) {
        let mut tsum = 0i32;
        let mut tsse = 0u32;
        for y in 0..H {
            let ar = &a.row(y)[..W];
            let br = &b.row(y)[..W];
            for j in 0..W {
                let diff = ar[j] as i32 - br[j] as i32;
                tsum = tsum.wrapping_add(diff);
                tsse = tsse.wrapping_add((diff * diff) as u32);
            }
        }
        (tsse, tsum)
    }

    #[inline]
    pub(super) fn variance_block<const W: usize, const H: usize>(
        a: Plane2D<'_, u8>,
        b: Plane2D<'_, u8>,
    ) -> (u32, u32) {
        let (sse, sum) = variance_block_stats::<W, H>(a, b);
        let var = sse.wrapping_sub(((sum as i64 * sum as i64) / (W * H) as i64) as u32);
        (var, sse)
    }

    #[inline]
    pub(super) fn var_sse_sum_8x8_quad(
        a: Plane2D<'_, u8>,
        b: Plane2D<'_, u8>,
    ) -> ([u32; 4], [i32; 4], [u32; 4], u32, i32) {
        let mut sse = [0u32; 4];
        let mut sum = [0i32; 4];
        let mut var = [0u32; 4];
        for k in 0..4 {
            let col = k * 8;
            let mut tsum = 0i32;
            let mut tsse = 0u32;
            for y in 0..8 {
                let ar = &a.row(y)[col..col + 8];
                let br = &b.row(y)[col..col + 8];
                for j in 0..8 {
                    let diff = ar[j] as i32 - br[j] as i32;
                    tsum = tsum.wrapping_add(diff);
                    tsse = tsse.wrapping_add((diff * diff) as u32);
                }
            }
            sse[k] = tsse;
            sum[k] = tsum;
            var[k] = tsse.wrapping_sub(((tsum as i64 * tsum as i64) >> 6) as u32);
        }
        let delta_sse = sse[0]
            .wrapping_add(sse[1])
            .wrapping_add(sse[2])
            .wrapping_add(sse[3]);
        let delta_sum = sum[0]
            .wrapping_add(sum[1])
            .wrapping_add(sum[2])
            .wrapping_add(sum[3]);
        (sse, sum, var, delta_sse, delta_sum)
    }

    #[inline]
    pub(super) fn var_sse_sum_16x16_dual(
        a: Plane2D<'_, u8>,
        b: Plane2D<'_, u8>,
    ) -> ([u32; 2], [u32; 2], u32, i32) {
        let mut sse = [0u32; 2];
        let mut sum = [0i32; 2];
        let mut var = [0u32; 2];
        for k in 0..2 {
            let col = k * 16;
            let mut tsum = 0i32;
            let mut tsse = 0u32;
            for y in 0..16 {
                let ar = &a.row(y)[col..col + 16];
                let br = &b.row(y)[col..col + 16];
                for j in 0..16 {
                    let diff = ar[j] as i32 - br[j] as i32;
                    tsum = tsum.wrapping_add(diff);
                    tsse = tsse.wrapping_add((diff * diff) as u32);
                }
            }
            sse[k] = tsse;
            sum[k] = tsum;
            var[k] = tsse.wrapping_sub(((tsum as i64 * tsum as i64) >> 8) as u32);
        }
        let delta_sse = sse[0].wrapping_add(sse[1]);
        let delta_sum = sum[0].wrapping_add(sum[1]);
        (sse, var, delta_sse, delta_sum)
    }

    #[inline(always)]
    fn bil_horiz_row_u8<const W: usize>(src_row: &[u8], out: &mut [u16; W], f0: i32, f1: i32) {
        let s0 = &src_row[..W];
        let s1 = &src_row[1..W + 1];
        for j in 0..W {
            out[j] = ((s0[j] as i32 * f0 + s1[j] as i32 * f1 + 64) >> 7) as u16;
        }
    }

    #[inline(always)]
    fn bil_vert_row_u8<const W: usize>(
        top: &[u16; W],
        bot: &[u16; W],
        out: &mut [u8; W],
        f0: i32,
        f1: i32,
    ) {
        for j in 0..W {
            out[j] = ((top[j] as i32 * f0 + bot[j] as i32 * f1 + 64) >> 7) as u8;
        }
    }

    #[inline(always)]
    fn bil_horiz_row_u16<const W: usize>(src_row: &[u16], out: &mut [u16; W], f0: i32, f1: i32) {
        let s0 = &src_row[..W];
        let s1 = &src_row[1..W + 1];
        for j in 0..W {
            out[j] = ((s0[j] as i32 * f0 + s1[j] as i32 * f1 + 64) >> 7) as u16;
        }
    }

    #[inline(always)]
    fn bil_vert_row_u16<const W: usize>(
        top: &[u16; W],
        bot: &[u16; W],
        out: &mut [u16; W],
        f0: i32,
        f1: i32,
    ) {
        for j in 0..W {
            out[j] = ((top[j] as i32 * f0 + bot[j] as i32 * f1 + 64) >> 7) as u16;
        }
    }

    #[inline]
    pub(super) fn highbd_bil_pass_planes(
        a0: Plane2D<'_, u16>,
        a1: Plane2D<'_, u16>,
        out: &mut [MaybeUninit<u16>],
        filter: [u8; 2],
    ) {
        let w = a0.width();
        let h = a0.height();
        let f0 = filter[0] as i32;
        let f1 = filter[1] as i32;
        for y in 0..h {
            let r0 = a0.row(y);
            let r1 = a1.row(y);
            let dst = &mut out[y * w..(y + 1) * w];
            for j in 0..w {
                dst[j].write(((r0[j] as i32 * f0 + r1[j] as i32 * f1 + 64) >> 7) as u16);
            }
        }
    }

    #[inline]
    pub(super) fn sub_pixel_variance_block<const W: usize, const H: usize>(
        a: Plane2D<'_, u8>,
        xoffset: usize,
        yoffset: usize,
        b: Plane2D<'_, u8>,
    ) -> (u32, u32) {
        let [xf0, xf1] = BILINEAR_FILTERS_2T[xoffset];
        let [yf0, yf1] = BILINEAR_FILTERS_2T[yoffset];
        let (xf0, xf1, yf0, yf1) = (xf0 as i32, xf1 as i32, yf0 as i32, yf1 as i32);

        let (mut row0, mut row1) = ([0u16; W], [0u16; W]);
        let (mut prev, mut curr) = (&mut row0, &mut row1);
        let mut filt = [0u8; W];
        bil_horiz_row_u8::<W>(a.row(0), prev, xf0, xf1);

        let mut tsum = 0i32;
        let mut tsse = 0u32;
        for y in 0..H {
            bil_horiz_row_u8::<W>(a.row(y + 1), curr, xf0, xf1);
            bil_vert_row_u8::<W>(prev, curr, &mut filt, yf0, yf1);
            let br = &b.row(y)[..W];
            for j in 0..W {
                let diff = filt[j] as i32 - br[j] as i32;
                tsum = tsum.wrapping_add(diff);
                tsse = tsse.wrapping_add((diff * diff) as u32);
            }
            core::mem::swap(&mut prev, &mut curr);
        }
        let var = tsse.wrapping_sub(((tsum as i64 * tsum as i64) / (W * H) as i64) as u32);
        (var, tsse)
    }

    #[inline]
    pub(super) fn sub_pixel_avg_variance_block<const W: usize, const H: usize>(
        a: Plane2D<'_, u8>,
        xoffset: usize,
        yoffset: usize,
        b: Plane2D<'_, u8>,
        second_pred: &[u8],
    ) -> (u32, u32) {
        let [xf0, xf1] = BILINEAR_FILTERS_2T[xoffset];
        let [yf0, yf1] = BILINEAR_FILTERS_2T[yoffset];
        let (xf0, xf1, yf0, yf1) = (xf0 as i32, xf1 as i32, yf0 as i32, yf1 as i32);

        let (mut row0, mut row1) = ([0u16; W], [0u16; W]);
        let (mut prev, mut curr) = (&mut row0, &mut row1);
        let mut filt = [0u8; W];
        bil_horiz_row_u8::<W>(a.row(0), prev, xf0, xf1);

        let mut tsum = 0i32;
        let mut tsse = 0u32;
        for y in 0..H {
            bil_horiz_row_u8::<W>(a.row(y + 1), curr, xf0, xf1);
            bil_vert_row_u8::<W>(prev, curr, &mut filt, yf0, yf1);
            let sp = &second_pred[y * W..(y + 1) * W];
            let br = &b.row(y)[..W];
            for j in 0..W {
                let avg = ((sp[j] as i32 + filt[j] as i32 + 1) >> 1) as u8;
                let diff = avg as i32 - br[j] as i32;
                tsum = tsum.wrapping_add(diff);
                tsse = tsse.wrapping_add((diff * diff) as u32);
            }
            core::mem::swap(&mut prev, &mut curr);
        }
        let var = tsse.wrapping_sub(((tsum as i64 * tsum as i64) / (W * H) as i64) as u32);
        (var, tsse)
    }

    #[inline]
    pub(super) fn masked_sub_pixel_variance_block<const W: usize, const H: usize>(
        src: Plane2D<'_, u8>,
        xoffset: usize,
        yoffset: usize,
        ref_plane: Plane2D<'_, u8>,
        second_pred: &[u8],
        msk: Plane2D<'_, u8>,
        invert_mask: bool,
    ) -> (u32, u32) {
        let [xf0, xf1] = BILINEAR_FILTERS_2T[xoffset];
        let [yf0, yf1] = BILINEAR_FILTERS_2T[yoffset];
        let (xf0, xf1, yf0, yf1) = (xf0 as i32, xf1 as i32, yf0 as i32, yf1 as i32);

        let (mut row0, mut row1) = ([0u16; W], [0u16; W]);
        let (mut prev, mut curr) = (&mut row0, &mut row1);
        let mut filt = [0u8; W];
        bil_horiz_row_u8::<W>(src.row(0), prev, xf0, xf1);

        let mut tsum = 0i32;
        let mut tsse = 0u32;
        for y in 0..H {
            bil_horiz_row_u8::<W>(src.row(y + 1), curr, xf0, xf1);
            bil_vert_row_u8::<W>(prev, curr, &mut filt, yf0, yf1);
            let sp = &second_pred[y * W..(y + 1) * W];
            let mr = &msk.row(y)[..W];
            let rr = &ref_plane.row(y)[..W];
            for j in 0..W {
                let m = mr[j] as i32;
                let (s0, s1) = if invert_mask {
                    (sp[j] as i32, filt[j] as i32)
                } else {
                    (filt[j] as i32, sp[j] as i32)
                };
                let pred = ((m * s0 + (64 - m) * s1 + 32) >> 6) as u8;
                let diff = pred as i32 - rr[j] as i32;
                tsum = tsum.wrapping_add(diff);
                tsse = tsse.wrapping_add((diff * diff) as u32);
            }
            core::mem::swap(&mut prev, &mut curr);
        }
        let var = tsse.wrapping_sub(((tsum as i64 * tsum as i64) / (W * H) as i64) as u32);
        (var, tsse)
    }

    #[inline]
    pub(super) fn comp_avg_pred_out(
        comp_pred: &mut [MaybeUninit<u8>],
        pred: &[u8],
        ref_plane: Plane2D<'_, u8>,
    ) {
        let w = ref_plane.width();
        let h = ref_plane.height();
        for y in 0..h {
            let pr = &pred[y * w..(y + 1) * w];
            let rr = ref_plane.row(y);
            let dst = &mut comp_pred[y * w..(y + 1) * w];
            for j in 0..w {
                dst[j].write(((pr[j] as i32 + rr[j] as i32 + 1) >> 1) as u8);
            }
        }
    }

    #[inline]
    pub(super) fn comp_avg_pred_in_place(comp_pred: &mut [u8], pred: &[u8]) {
        for (dst, &p) in comp_pred.iter_mut().zip(pred.iter()) {
            *dst = ((p as i32 + *dst as i32 + 1) >> 1) as u8;
        }
    }

    #[inline]
    pub(super) fn highbd_comp_avg_pred_out(
        comp_pred: &mut [MaybeUninit<u16>],
        pred: &[u16],
        ref_plane: Plane2D<'_, u16>,
    ) {
        let w = ref_plane.width();
        let h = ref_plane.height();
        for y in 0..h {
            let pr = &pred[y * w..(y + 1) * w];
            let rr = ref_plane.row(y);
            let dst = &mut comp_pred[y * w..(y + 1) * w];
            for j in 0..w {
                dst[j].write(((pr[j] as i32 + rr[j] as i32 + 1) >> 1) as u16);
            }
        }
    }

    #[inline]
    pub(super) fn highbd_comp_avg_pred_in_place(comp_pred: &mut [u16], pred: &[u16]) {
        for (dst, &p) in comp_pred.iter_mut().zip(pred.iter()) {
            *dst = ((p as i32 + *dst as i32 + 1) >> 1) as u16;
        }
    }

    #[inline]
    pub(super) fn comp_mask_pred_out(
        comp_pred: &mut [MaybeUninit<u8>],
        pred: &[u8],
        ref_plane: Plane2D<'_, u8>,
        mask: Plane2D<'_, u8>,
        invert_mask: bool,
    ) {
        let w = ref_plane.width();
        let h = ref_plane.height();
        for y in 0..h {
            let pr = &pred[y * w..(y + 1) * w];
            let rr = ref_plane.row(y);
            let mr = mask.row(y);
            let dst = &mut comp_pred[y * w..(y + 1) * w];
            if invert_mask {
                for j in 0..w {
                    let m = mr[j] as i32;
                    dst[j].write(((m * pr[j] as i32 + (64 - m) * rr[j] as i32 + 32) >> 6) as u8);
                }
            } else {
                for j in 0..w {
                    let m = mr[j] as i32;
                    dst[j].write(((m * rr[j] as i32 + (64 - m) * pr[j] as i32 + 32) >> 6) as u8);
                }
            }
        }
    }

    #[inline]
    pub(super) fn comp_mask_pred_in_place(
        comp_pred: &mut [u8],
        pred: &[u8],
        mask: Plane2D<'_, u8>,
        invert_mask: bool,
    ) {
        let w = mask.width();
        let h = mask.height();
        for y in 0..h {
            let pr = &pred[y * w..(y + 1) * w];
            let mr = mask.row(y);
            let dst = &mut comp_pred[y * w..(y + 1) * w];
            if invert_mask {
                for j in 0..w {
                    let m = mr[j] as i32;
                    dst[j] = ((m * pr[j] as i32 + (64 - m) * dst[j] as i32 + 32) >> 6) as u8;
                }
            } else {
                for j in 0..w {
                    let m = mr[j] as i32;
                    dst[j] = ((m * dst[j] as i32 + (64 - m) * pr[j] as i32 + 32) >> 6) as u8;
                }
            }
        }
    }

    #[inline]
    pub(super) fn highbd_comp_mask_pred_out(
        comp_pred: &mut [MaybeUninit<u16>],
        pred: &[u16],
        ref_plane: Plane2D<'_, u16>,
        mask: Plane2D<'_, u8>,
        invert_mask: bool,
    ) {
        let w = ref_plane.width();
        let h = ref_plane.height();
        for y in 0..h {
            let pr = &pred[y * w..(y + 1) * w];
            let rr = ref_plane.row(y);
            let mr = mask.row(y);
            let dst = &mut comp_pred[y * w..(y + 1) * w];
            if invert_mask {
                for j in 0..w {
                    let m = mr[j] as i32;
                    dst[j].write(((m * pr[j] as i32 + (64 - m) * rr[j] as i32 + 32) >> 6) as u16);
                }
            } else {
                for j in 0..w {
                    let m = mr[j] as i32;
                    dst[j].write(((m * rr[j] as i32 + (64 - m) * pr[j] as i32 + 32) >> 6) as u16);
                }
            }
        }
    }

    #[inline]
    pub(super) fn highbd_comp_mask_pred_in_place(
        comp_pred: &mut [u16],
        pred: &[u16],
        mask: Plane2D<'_, u8>,
        invert_mask: bool,
    ) {
        let w = mask.width();
        let h = mask.height();
        for y in 0..h {
            let pr = &pred[y * w..(y + 1) * w];
            let mr = mask.row(y);
            let dst = &mut comp_pred[y * w..(y + 1) * w];
            if invert_mask {
                for j in 0..w {
                    let m = mr[j] as i32;
                    dst[j] = ((m * pr[j] as i32 + (64 - m) * dst[j] as i32 + 32) >> 6) as u16;
                }
            } else {
                for j in 0..w {
                    let m = mr[j] as i32;
                    dst[j] = ((m * dst[j] as i32 + (64 - m) * pr[j] as i32 + 32) >> 6) as u16;
                }
            }
        }
    }

    #[inline(always)]
    fn scale_highbd_stats<const BD: u32>(sse64: u64, sum64: i64) -> (u32, i32) {
        match BD {
            8 => (sse64 as u32, sum64 as i32),
            10 => (
                (sse64.wrapping_add(1 << 3) >> 4) as u32,
                (sum64.wrapping_add(1 << 1) >> 2) as i32,
            ),
            12 => (
                (sse64.wrapping_add(1 << 7) >> 8) as u32,
                (sum64.wrapping_add(1 << 3) >> 4) as i32,
            ),
            _ => unreachable!(),
        }
    }

    #[inline(always)]
    fn finalize_highbd_var<const BD: u32>(sse: u32, sum: i32, area: i64) -> u32 {
        let mean_sq = (sum as i64 * sum as i64) / area;
        if BD == 8 {
            sse.wrapping_sub(mean_sq as u32)
        } else {
            let var = sse as i64 - mean_sq;
            if var >= 0 {
                var as u32
            } else {
                0
            }
        }
    }

    #[inline]
    pub(super) fn highbd_variance64_dyn(a: Plane2D<'_, u16>, b: Plane2D<'_, u16>) -> (u64, i64) {
        let w = a.width();
        let h = a.height();
        let mut tsum = 0i64;
        let mut tsse = 0u64;
        for y in 0..h {
            let ar = a.row(y);
            let br = b.row(y);
            let mut lsum = 0i32;
            for j in 0..w {
                let diff = ar[j] as i32 - br[j] as i32;
                lsum = lsum.wrapping_add(diff);
                tsse = tsse.wrapping_add(diff.wrapping_mul(diff) as u32 as u64);
            }
            tsum = tsum.wrapping_add(lsum as i64);
        }
        (tsse, tsum)
    }

    #[inline]
    pub(super) fn highbd_variance_block_stats<const W: usize, const H: usize, const BD: u32>(
        a: Plane2D<'_, u16>,
        b: Plane2D<'_, u16>,
    ) -> (u32, i32) {
        let mut tsum = 0i64;
        let mut tsse = 0u64;
        for y in 0..H {
            let ar = &a.row(y)[..W];
            let br = &b.row(y)[..W];
            let mut lsum = 0i32;
            for j in 0..W {
                let diff = ar[j] as i32 - br[j] as i32;
                lsum = lsum.wrapping_add(diff);
                tsse = tsse.wrapping_add(diff.wrapping_mul(diff) as u32 as u64);
            }
            tsum = tsum.wrapping_add(lsum as i64);
        }
        scale_highbd_stats::<BD>(tsse, tsum)
    }

    #[inline]
    pub(super) fn highbd_variance_block<const W: usize, const H: usize, const BD: u32>(
        a: Plane2D<'_, u16>,
        b: Plane2D<'_, u16>,
    ) -> (u32, u32) {
        let (sse, sum) = highbd_variance_block_stats::<W, H, BD>(a, b);
        let var = finalize_highbd_var::<BD>(sse, sum, (W * H) as i64);
        (var, sse)
    }

    #[inline]
    pub(super) fn highbd_sub_pixel_variance_block<const W: usize, const H: usize, const BD: u32>(
        src: Plane2D<'_, u16>,
        xoffset: usize,
        yoffset: usize,
        dst: Plane2D<'_, u16>,
    ) -> (u32, u32) {
        let [xf0, xf1] = BILINEAR_FILTERS_2T[xoffset];
        let [yf0, yf1] = BILINEAR_FILTERS_2T[yoffset];
        let (xf0, xf1, yf0, yf1) = (xf0 as i32, xf1 as i32, yf0 as i32, yf1 as i32);

        let (mut row0, mut row1) = ([0u16; W], [0u16; W]);
        let (mut prev, mut curr) = (&mut row0, &mut row1);
        let mut filt = [0u16; W];
        bil_horiz_row_u16::<W>(src.row(0), prev, xf0, xf1);

        let mut tsum = 0i64;
        let mut tsse = 0u64;
        for y in 0..H {
            bil_horiz_row_u16::<W>(src.row(y + 1), curr, xf0, xf1);
            bil_vert_row_u16::<W>(prev, curr, &mut filt, yf0, yf1);
            let dr = &dst.row(y)[..W];
            let mut lsum = 0i32;
            for j in 0..W {
                let diff = filt[j] as i32 - dr[j] as i32;
                lsum = lsum.wrapping_add(diff);
                tsse = tsse.wrapping_add(diff.wrapping_mul(diff) as u32 as u64);
            }
            tsum = tsum.wrapping_add(lsum as i64);
            core::mem::swap(&mut prev, &mut curr);
        }
        let (sse, sum) = scale_highbd_stats::<BD>(tsse, tsum);
        let var = finalize_highbd_var::<BD>(sse, sum, (W * H) as i64);
        (var, sse)
    }

    #[inline]
    pub(super) fn highbd_sub_pixel_avg_variance_block<
        const W: usize,
        const H: usize,
        const BD: u32,
    >(
        src: Plane2D<'_, u16>,
        xoffset: usize,
        yoffset: usize,
        dst: Plane2D<'_, u16>,
        second_pred: &[u16],
    ) -> (u32, u32) {
        let [xf0, xf1] = BILINEAR_FILTERS_2T[xoffset];
        let [yf0, yf1] = BILINEAR_FILTERS_2T[yoffset];
        let (xf0, xf1, yf0, yf1) = (xf0 as i32, xf1 as i32, yf0 as i32, yf1 as i32);

        let (mut row0, mut row1) = ([0u16; W], [0u16; W]);
        let (mut prev, mut curr) = (&mut row0, &mut row1);
        let mut filt = [0u16; W];
        bil_horiz_row_u16::<W>(src.row(0), prev, xf0, xf1);

        let mut tsum = 0i64;
        let mut tsse = 0u64;
        for y in 0..H {
            bil_horiz_row_u16::<W>(src.row(y + 1), curr, xf0, xf1);
            bil_vert_row_u16::<W>(prev, curr, &mut filt, yf0, yf1);
            let sp = &second_pred[y * W..(y + 1) * W];
            let dr = &dst.row(y)[..W];
            let mut lsum = 0i32;
            for j in 0..W {
                let avg = ((sp[j] as i32 + filt[j] as i32 + 1) >> 1) as u16;
                let diff = avg as i32 - dr[j] as i32;
                lsum = lsum.wrapping_add(diff);
                tsse = tsse.wrapping_add(diff.wrapping_mul(diff) as u32 as u64);
            }
            tsum = tsum.wrapping_add(lsum as i64);
            core::mem::swap(&mut prev, &mut curr);
        }
        let (sse, sum) = scale_highbd_stats::<BD>(tsse, tsum);
        let var = finalize_highbd_var::<BD>(sse, sum, (W * H) as i64);
        (var, sse)
    }

    #[inline]
    pub(super) fn highbd_masked_sub_pixel_variance_block<
        const W: usize,
        const H: usize,
        const BD: u32,
    >(
        src: Plane2D<'_, u16>,
        xoffset: usize,
        yoffset: usize,
        ref_plane: Plane2D<'_, u16>,
        second_pred: &[u16],
        msk: Plane2D<'_, u8>,
        invert_mask: bool,
    ) -> (u32, u32) {
        let [xf0, xf1] = BILINEAR_FILTERS_2T[xoffset];
        let [yf0, yf1] = BILINEAR_FILTERS_2T[yoffset];
        let (xf0, xf1, yf0, yf1) = (xf0 as i32, xf1 as i32, yf0 as i32, yf1 as i32);

        let (mut row0, mut row1) = ([0u16; W], [0u16; W]);
        let (mut prev, mut curr) = (&mut row0, &mut row1);
        let mut filt = [0u16; W];
        bil_horiz_row_u16::<W>(src.row(0), prev, xf0, xf1);

        let mut tsum = 0i64;
        let mut tsse = 0u64;
        for y in 0..H {
            bil_horiz_row_u16::<W>(src.row(y + 1), curr, xf0, xf1);
            bil_vert_row_u16::<W>(prev, curr, &mut filt, yf0, yf1);
            let sp = &second_pred[y * W..(y + 1) * W];
            let mr = &msk.row(y)[..W];
            let rr = &ref_plane.row(y)[..W];
            let mut lsum = 0i32;
            for j in 0..W {
                let m = mr[j] as i32;
                let (s0, s1) = if invert_mask {
                    (sp[j] as i32, filt[j] as i32)
                } else {
                    (filt[j] as i32, sp[j] as i32)
                };
                let pred = ((m * s0 + (64 - m) * s1 + 32) >> 6) as u16;
                let diff = pred as i32 - rr[j] as i32;
                lsum = lsum.wrapping_add(diff);
                tsse = tsse.wrapping_add(diff.wrapping_mul(diff) as u32 as u64);
            }
            tsum = tsum.wrapping_add(lsum as i64);
            core::mem::swap(&mut prev, &mut curr);
        }
        let (sse, sum) = scale_highbd_stats::<BD>(tsse, tsum);
        let var = finalize_highbd_var::<BD>(sse, sum, (W * H) as i64);
        (var, sse)
    }

    #[inline(always)]
    fn round_shift_signed_12(val: i32) -> i32 {
        if val < 0 {
            -((val.wrapping_neg().wrapping_add(1 << 11)) >> 12)
        } else {
            val.wrapping_add(1 << 11) >> 12
        }
    }

    #[inline]
    pub(super) fn obmc_variance_block<const W: usize, const H: usize>(
        pre: Plane2D<'_, u8>,
        wsrc: &[i32],
        mask: &[i32],
    ) -> (u32, u32) {
        let mut tsum = 0i32;
        let mut tsse = 0u32;
        for y in 0..H {
            let pr = &pre.row(y)[..W];
            let wr = &wsrc[y * W..(y + 1) * W];
            let mr = &mask[y * W..(y + 1) * W];
            for j in 0..W {
                let raw = wr[j].wrapping_sub((pr[j] as i32).wrapping_mul(mr[j]));
                let diff = round_shift_signed_12(raw);
                tsum = tsum.wrapping_add(diff);
                tsse = tsse.wrapping_add(diff.wrapping_mul(diff) as u32);
            }
        }
        let var = tsse.wrapping_sub(((tsum as i64 * tsum as i64) / (W * H) as i64) as u32);
        (var, tsse)
    }

    #[inline]
    pub(super) fn obmc_sub_pixel_variance_block<const W: usize, const H: usize>(
        pre: Plane2D<'_, u8>,
        xoffset: usize,
        yoffset: usize,
        wsrc: &[i32],
        mask: &[i32],
    ) -> (u32, u32) {
        let [xf0, xf1] = BILINEAR_FILTERS_2T[xoffset];
        let [yf0, yf1] = BILINEAR_FILTERS_2T[yoffset];
        let (xf0, xf1, yf0, yf1) = (xf0 as i32, xf1 as i32, yf0 as i32, yf1 as i32);

        let (mut row0, mut row1) = ([0u16; W], [0u16; W]);
        let (mut prev, mut curr) = (&mut row0, &mut row1);
        let mut filt = [0u8; W];
        bil_horiz_row_u8::<W>(pre.row(0), prev, xf0, xf1);

        let mut tsum = 0i32;
        let mut tsse = 0u32;
        for y in 0..H {
            bil_horiz_row_u8::<W>(pre.row(y + 1), curr, xf0, xf1);
            bil_vert_row_u8::<W>(prev, curr, &mut filt, yf0, yf1);
            let wr = &wsrc[y * W..(y + 1) * W];
            let mr = &mask[y * W..(y + 1) * W];
            for j in 0..W {
                let raw = wr[j].wrapping_sub((filt[j] as i32).wrapping_mul(mr[j]));
                let diff = round_shift_signed_12(raw);
                tsum = tsum.wrapping_add(diff);
                tsse = tsse.wrapping_add(diff.wrapping_mul(diff) as u32);
            }
            core::mem::swap(&mut prev, &mut curr);
        }
        let var = tsse.wrapping_sub(((tsum as i64 * tsum as i64) / (W * H) as i64) as u32);
        (var, tsse)
    }

    #[inline]
    pub(super) fn highbd_obmc_variance_block<const W: usize, const H: usize, const BD: u32>(
        pre: Plane2D<'_, u16>,
        wsrc: &[i32],
        mask: &[i32],
    ) -> (u32, u32) {
        let mut tsum = 0i64;
        let mut tsse = 0u64;
        for y in 0..H {
            let pr = &pre.row(y)[..W];
            let wr = &wsrc[y * W..(y + 1) * W];
            let mr = &mask[y * W..(y + 1) * W];
            for j in 0..W {
                let raw = wr[j].wrapping_sub((pr[j] as i32).wrapping_mul(mr[j]));
                let diff = round_shift_signed_12(raw);
                tsum = tsum.wrapping_add(diff as i64);
                tsse = tsse.wrapping_add(diff.wrapping_mul(diff) as u64);
            }
        }
        let (sse, sum) = scale_highbd_stats::<BD>(tsse, tsum);
        let var = finalize_highbd_var::<BD>(sse, sum, (W * H) as i64);
        (var, sse)
    }

    #[inline]
    pub(super) fn highbd_obmc_sub_pixel_variance_block<
        const W: usize,
        const H: usize,
        const BD: u32,
    >(
        pre: Plane2D<'_, u16>,
        xoffset: usize,
        yoffset: usize,
        wsrc: &[i32],
        mask: &[i32],
    ) -> (u32, u32) {
        let [xf0, xf1] = BILINEAR_FILTERS_2T[xoffset];
        let [yf0, yf1] = BILINEAR_FILTERS_2T[yoffset];
        let (xf0, xf1, yf0, yf1) = (xf0 as i32, xf1 as i32, yf0 as i32, yf1 as i32);

        let (mut row0, mut row1) = ([0u16; W], [0u16; W]);
        let (mut prev, mut curr) = (&mut row0, &mut row1);
        let mut filt = [0u16; W];
        bil_horiz_row_u16::<W>(pre.row(0), prev, xf0, xf1);

        let mut tsum = 0i64;
        let mut tsse = 0u64;
        for y in 0..H {
            bil_horiz_row_u16::<W>(pre.row(y + 1), curr, xf0, xf1);
            bil_vert_row_u16::<W>(prev, curr, &mut filt, yf0, yf1);
            let wr = &wsrc[y * W..(y + 1) * W];
            let mr = &mask[y * W..(y + 1) * W];
            for j in 0..W {
                let raw = wr[j].wrapping_sub((filt[j] as i32).wrapping_mul(mr[j]));
                let diff = round_shift_signed_12(raw);
                tsum = tsum.wrapping_add(diff as i64);
                tsse = tsse.wrapping_add(diff.wrapping_mul(diff) as u64);
            }
            core::mem::swap(&mut prev, &mut curr);
        }
        let (sse, sum) = scale_highbd_stats::<BD>(tsse, tsum);
        let var = finalize_highbd_var::<BD>(sse, sum, (W * H) as i64);
        (var, sse)
    }

    #[inline]
    pub(super) fn mse_wxh_16bit(dst: Plane2D<'_, u8>, src: Plane2D<'_, u16>) -> u64 {
        let w = dst.width();
        let h = dst.height();
        let mut sum = 0u64;
        for y in 0..h {
            let dr = dst.row(y);
            let sr = src.row(y);
            for j in 0..w {
                let e = dr[j] as i32 - sr[j] as i32;
                sum = sum.wrapping_add(e.wrapping_mul(e) as u64);
            }
        }
        sum
    }

    #[inline]
    pub(super) fn mse_16xh_16bit(dst: Plane2D<'_, u8>, src: &[u16], w: usize, h: usize) -> u64 {
        let num_blks = 16 / w;
        let blk_size = w * h;
        let mut sum = 0u64;
        for blk in 0..num_blks {
            let col = blk * w;
            let sblk = &src[blk * blk_size..(blk + 1) * blk_size];
            for y in 0..h {
                let dr = &dst.row(y)[col..col + w];
                let sr = &sblk[y * w..(y + 1) * w];
                for j in 0..w {
                    let e = dr[j] as i32 - sr[j] as i32;
                    sum = sum.wrapping_add(e.wrapping_mul(e) as u64);
                }
            }
        }
        sum
    }

    #[inline]
    pub(super) fn mse_wxh_16bit_highbd(dst: Plane2D<'_, u16>, src: Plane2D<'_, u16>) -> u64 {
        let w = dst.width();
        let h = dst.height();
        let mut sum = 0u64;
        for y in 0..h {
            let dr = dst.row(y);
            let sr = src.row(y);
            for j in 0..w {
                let e = dr[j] as i32 - sr[j] as i32;
                sum = sum.wrapping_add(e.wrapping_mul(e) as u64);
            }
        }
        sum
    }

    #[inline]
    pub(super) fn calc_variance_stat<T: Copy + Default + Into<i32>>(src: Plane2D<'_, T>) -> i64 {
        let bw = src.width();
        let bh = src.height();
        if bw == 0 || bh == 0 {
            return 0;
        }
        let mut dclevel = [T::default(); 16900];
        let pstride = bw + 2;
        for row in 0..bh + 2 {
            let sy = if row == 0 {
                0
            } else if row == bh + 1 {
                bh - 1
            } else {
                row - 1
            };
            let srow = src.row(sy);
            let dst = &mut dclevel[row * pstride..(row + 1) * pstride];
            dst[0] = srow[0];
            dst[1..=bw].copy_from_slice(&srow[..bw]);
            dst[bw + 1] = srow[bw - 1];
        }
        let mut var_stats = 0i64;
        for y in 0..bh {
            let r0 = &dclevel[y * pstride..];
            let r1 = &dclevel[(y + 1) * pstride..];
            let r2 = &dclevel[(y + 2) * pstride..];
            for x in 0..bw {
                let sum = (r0[x].into() * GAU_FILTER[0][0]
                    + r0[x + 1].into() * GAU_FILTER[0][1]
                    + r0[x + 2].into() * GAU_FILTER[0][2]
                    + r1[x].into() * GAU_FILTER[1][0]
                    + r1[x + 1].into() * GAU_FILTER[1][1]
                    + r1[x + 2].into() * GAU_FILTER[1][2]
                    + r2[x].into() * GAU_FILTER[2][0]
                    + r2[x + 1].into() * GAU_FILTER[2][1]
                    + r2[x + 2].into() * GAU_FILTER[2][2])
                    >> 4;
                let diff = (r1[x + 1].into() - sum) as i64;
                var_stats += diff * diff;
            }
        }
        var_stats << 4
    }

    #[inline]
    pub(super) fn var_or_mse<const W: usize, const H: usize, const MSE: bool>(
        pa: Plane2D<'_, u8>,
        pb: Plane2D<'_, u8>,
    ) -> (u32, u32) {
        if MSE {
            let s = variance_block_stats::<W, H>(pa, pb).0;
            (s, s)
        } else {
            variance_block::<W, H>(pa, pb)
        }
    }

    #[inline]
    pub(super) fn highbd_var_or_mse<
        const W: usize,
        const H: usize,
        const BD: u32,
        const MSE: bool,
    >(
        pa: Plane2D<'_, u16>,
        pb: Plane2D<'_, u16>,
    ) -> (u32, u32) {
        if MSE {
            let s = highbd_variance_block_stats::<W, H, BD>(pa, pb).0;
            (s, s)
        } else {
            highbd_variance_block::<W, H, BD>(pa, pb)
        }
    }

    #[inline]
    pub(super) fn comp_pred_u8_in(d: &mut [u8], p: &[u8], m: Option<(Plane2D<'_, u8>, bool)>) {
        match m {
            Some((mp, inv)) => comp_mask_pred_in_place(d, p, mp, inv),
            None => comp_avg_pred_in_place(d, p),
        }
    }

    #[inline]
    pub(super) fn comp_pred_u8_out(
        d: &mut [MaybeUninit<u8>],
        p: &[u8],
        r: Plane2D<'_, u8>,
        m: Option<(Plane2D<'_, u8>, bool)>,
    ) {
        match m {
            Some((mp, inv)) => comp_mask_pred_out(d, p, r, mp, inv),
            None => comp_avg_pred_out(d, p, r),
        }
    }

    #[inline]
    pub(super) fn comp_pred_u16_in(d: &mut [u16], p: &[u16], m: Option<(Plane2D<'_, u8>, bool)>) {
        match m {
            Some((mp, inv)) => highbd_comp_mask_pred_in_place(d, p, mp, inv),
            None => highbd_comp_avg_pred_in_place(d, p),
        }
    }

    #[inline]
    pub(super) fn comp_pred_u16_out(
        d: &mut [MaybeUninit<u16>],
        p: &[u16],
        r: Plane2D<'_, u16>,
        m: Option<(Plane2D<'_, u8>, bool)>,
    ) {
        match m {
            Some((mp, inv)) => highbd_comp_mask_pred_out(d, p, r, mp, inv),
            None => highbd_comp_avg_pred_out(d, p, r),
        }
    }
}

use env::{MiscCall as M, MiscOp as MO, SubCall as S, SubOp as SO, VarMse as VM};

// SAFETY: caller guarantees `a` points to 256 initialized, readable, aligned `i16` values.
pub unsafe extern "C-unwind" fn aom_get_mb_ss_c(a: *const i16) -> u32 {
    M::new(MO::MbSs(a)).exec() as u32
}

// SAFETY: caller guarantees `a` and `b` point to valid strided 2D buffers of `w x h` bytes.
pub unsafe extern "C-unwind" fn aom_sse_odd_size(
    a: *const u8,
    as_: i32,
    b: *const u8,
    bs: i32,
    w: i32,
    h: i32,
) -> u32 {
    M::new(MO::SseOdd8(a, as_, b, bs, w, h)).exec() as u32
}

// SAFETY: caller guarantees `a` and `b` point to valid 32x8 strided byte buffers,
// `s8`, `m8`, and `v8` each point to 4 writable elements, and `ts`/`tm` are writable.
pub unsafe extern "C-unwind" fn aom_get_var_sse_sum_8x8_quad_c(
    a: *const u8,
    as_: i32,
    b: *const u8,
    bs: i32,
    s8: *mut u32,
    m8: *mut i32,
    ts: *mut u32,
    tm: *mut i32,
    v8: *mut u32,
) {
    M::new(MO::Quad8(a, as_, b, bs, s8, m8, ts, tm, v8)).exec();
}

// SAFETY: caller guarantees `a` and `b` point to valid 32x16 strided byte buffers,
// `s16` and `v16` each point to 2 writable elements, and `ts`/`tm` are writable.
pub unsafe extern "C-unwind" fn aom_get_var_sse_sum_16x16_dual_c(
    a: *const u8,
    as_: i32,
    b: *const u8,
    bs: i32,
    s16: *mut u32,
    ts: *mut u32,
    tm: *mut i32,
    v16: *mut u32,
) {
    M::new(MO::Dual16(a, as_, b, bs, s16, ts, tm, v16)).exec();
}

// SAFETY: caller guarantees `p`, `r`, and `cp` satisfy 8-bit average prediction preconditions.
pub unsafe extern "C-unwind" fn aom_comp_avg_pred_c(
    cp: *mut u8,
    p: *const u8,
    w: i32,
    h: i32,
    r: *const u8,
    rs: i32,
) {
    M::new(MO::Comp8(cp, p, w, h, r, rs, core::ptr::null(), 0, 0)).exec();
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` high-bitdepth
// handles covering `w x h` `u16` samples at strides `as_` and `bs`.
pub unsafe extern "C-unwind" fn aom_highbd_sse_odd_size(
    a: *const u8,
    as_: i32,
    b: *const u8,
    bs: i32,
    w: i32,
    h: i32,
) -> u64 {
    M::new(MO::SseOdd16(a, as_, b, bs, w, h)).exec()
}

// SAFETY: caller guarantees `s8` is a valid `CONVERT_TO_BYTEPTR` handle covering `ow x oh` `u16`s
// at `s8` and `s8 + step`, `out` is disjoint `ow * oh` `u16`s, and `f` points to 2 bytes.
pub unsafe extern "C-unwind" fn aom_highbd_var_filter_block2d_bil_first_pass(
    s8: *const u8,
    out: *mut u16,
    sppl: u32,
    step: i32,
    oh: u32,
    ow: u32,
    f: *const u8,
) {
    M::new(MO::Bil(sp(s8), out, sppl, step as isize, oh, ow, f)).exec();
}

// SAFETY: caller guarantees `s` covers `ow x oh` `u16`s at `s` and `s + step`,
// `out` is disjoint `ow * oh` `u16`s, and `f` points to 2 bytes.
pub unsafe extern "C-unwind" fn aom_highbd_var_filter_block2d_bil_second_pass(
    s: *const u16,
    out: *mut u16,
    sppl: u32,
    step: u32,
    oh: u32,
    ow: u32,
    f: *const u8,
) {
    M::new(MO::Bil(s, out, sppl, step as isize, oh, ow, f)).exec();
}

// SAFETY: caller guarantees `cp8`, `p8`, and `r8` are valid `CONVERT_TO_BYTEPTR` handles.
pub unsafe extern "C-unwind" fn aom_highbd_comp_avg_pred_c(
    cp8: *mut u8,
    p8: *const u8,
    w: i32,
    h: i32,
    r8: *const u8,
    rs: i32,
) {
    M::new(MO::Comp16(cp8, p8, w, h, r8, rs, core::ptr::null(), 0, 0)).exec();
}

// SAFETY: caller guarantees `cp`, `p`, `r`, and `m` satisfy 8-bit masked prediction preconditions.
pub unsafe extern "C-unwind" fn aom_comp_mask_pred_c(
    cp: *mut u8,
    p: *const u8,
    w: i32,
    h: i32,
    r: *const u8,
    rs: i32,
    m: *const u8,
    ms: i32,
    inv: i32,
) {
    M::new(MO::Comp8(cp, p, w, h, r, rs, m, ms, inv)).exec();
}

// SAFETY: caller guarantees `cp8`, `p8`, `r8`, and `m` satisfy highbd masked prediction preconditions.
pub unsafe extern "C-unwind" fn aom_highbd_comp_mask_pred_c(
    cp8: *mut u8,
    p8: *const u8,
    w: i32,
    h: i32,
    r8: *const u8,
    rs: i32,
    m: *const u8,
    ms: i32,
    inv: i32,
) {
    M::new(MO::Comp16(cp8, p8, w, h, r8, rs, m, ms, inv)).exec();
}

// SAFETY: caller guarantees `d` and `s` point to valid `w x h` strided buffers.
pub unsafe extern "C-unwind" fn aom_mse_wxh_16bit_c(
    d: *mut u8,
    ds: i32,
    s: *mut u16,
    ss: i32,
    w: i32,
    h: i32,
) -> u64 {
    M::new(MO::MseWxh(d, ds, s, ss, w, h)).exec()
}

// SAFETY: caller guarantees `d` covers `(16 / w) * w` columns by `h` rows at `ds`,
// and `s` points to `(16 / w) * w * h` readable `u16` elements.
pub unsafe extern "C-unwind" fn aom_mse_16xh_16bit_c(
    d: *mut u8,
    ds: i32,
    s: *mut u16,
    w: i32,
    h: i32,
) -> u64 {
    M::new(MO::Mse16xh(d, ds, s, w, h)).exec()
}

// SAFETY: caller guarantees `d` and `s` point to valid `w x h` strided `u16` buffers.
pub unsafe extern "C-unwind" fn aom_mse_wxh_16bit_highbd_c(
    d: *mut u16,
    ds: i32,
    s: *mut u16,
    ss: i32,
    w: i32,
    h: i32,
) -> u64 {
    M::new(MO::MseWxhHbd(d, ds, s, ss, w, h)).exec()
}

// SAFETY: caller guarantees `s` points to a valid `bw x bh` strided byte buffer (<= 128x128).
pub unsafe extern "C-unwind" fn aom_calc_variance_stat_c(
    s: *const u8,
    st: i32,
    bw: i32,
    bh: i32,
) -> i64 {
    M::new(MO::Stat8(s, st, bw, bh)).exec() as i64
}

// SAFETY: caller guarantees `s` points to a valid `bw x bh` strided `u16` buffer (<= 128x128).
pub unsafe extern "C-unwind" fn aom_highbd_calc_variance_stat_c(
    s: *const u16,
    st: i32,
    bw: i32,
    bh: i32,
) -> i64 {
    M::new(MO::Stat16(s, st, bw, bh)).exec() as i64
}

// SAFETY: caller guarantees `a` and `b` point to valid 128x128 strided buffers
// matching bit depth 0, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance128x128_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<128, 128, 0, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 128x64 strided buffers
// matching bit depth 0, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance128x64_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<128, 64, 0, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 64x128 strided buffers
// matching bit depth 0, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance64x128_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<64, 128, 0, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 64x64 strided buffers
// matching bit depth 0, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance64x64_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<64, 64, 0, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 64x32 strided buffers
// matching bit depth 0, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance64x32_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<64, 32, 0, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 32x64 strided buffers
// matching bit depth 0, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance32x64_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<32, 64, 0, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 32x32 strided buffers
// matching bit depth 0, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance32x32_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<32, 32, 0, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 32x16 strided buffers
// matching bit depth 0, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance32x16_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<32, 16, 0, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 16x32 strided buffers
// matching bit depth 0, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance16x32_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<16, 32, 0, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 16x16 strided buffers
// matching bit depth 0, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance16x16_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<16, 16, 0, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 16x8 strided buffers
// matching bit depth 0, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance16x8_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<16, 8, 0, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 8x16 strided buffers
// matching bit depth 0, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance8x16_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<8, 16, 0, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 8x8 strided buffers
// matching bit depth 0, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance8x8_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<8, 8, 0, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 8x4 strided buffers
// matching bit depth 0, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance8x4_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<8, 4, 0, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 4x8 strided buffers
// matching bit depth 0, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance4x8_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<4, 8, 0, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 4x4 strided buffers
// matching bit depth 0, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance4x4_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<4, 4, 0, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 4x16 strided buffers
// matching bit depth 0, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance4x16_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<4, 16, 0, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 16x4 strided buffers
// matching bit depth 0, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance16x4_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<16, 4, 0, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 8x32 strided buffers
// matching bit depth 0, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance8x32_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<8, 32, 0, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 32x8 strided buffers
// matching bit depth 0, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance32x8_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<32, 8, 0, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 16x64 strided buffers
// matching bit depth 0, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance16x64_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<16, 64, 0, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 64x16 strided buffers
// matching bit depth 0, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance64x16_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<64, 16, 0, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 128x128 strided buffers
// matching bit depth 8, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance128x128_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<128, 128, 8, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 128x64 strided buffers
// matching bit depth 8, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance128x64_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<128, 64, 8, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 64x128 strided buffers
// matching bit depth 8, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance64x128_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<64, 128, 8, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 64x64 strided buffers
// matching bit depth 8, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance64x64_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<64, 64, 8, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 64x32 strided buffers
// matching bit depth 8, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance64x32_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<64, 32, 8, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 32x64 strided buffers
// matching bit depth 8, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance32x64_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<32, 64, 8, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 32x32 strided buffers
// matching bit depth 8, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance32x32_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<32, 32, 8, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 32x16 strided buffers
// matching bit depth 8, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance32x16_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<32, 16, 8, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 16x32 strided buffers
// matching bit depth 8, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance16x32_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<16, 32, 8, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 16x16 strided buffers
// matching bit depth 8, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance16x16_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<16, 16, 8, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 16x8 strided buffers
// matching bit depth 8, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance16x8_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<16, 8, 8, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 8x16 strided buffers
// matching bit depth 8, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance8x16_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<8, 16, 8, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 8x8 strided buffers
// matching bit depth 8, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance8x8_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<8, 8, 8, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 8x4 strided buffers
// matching bit depth 8, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance8x4_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<8, 4, 8, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 4x8 strided buffers
// matching bit depth 8, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance4x8_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<4, 8, 8, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 4x4 strided buffers
// matching bit depth 8, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance4x4_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<4, 4, 8, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 4x16 strided buffers
// matching bit depth 8, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance4x16_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<4, 16, 8, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 16x4 strided buffers
// matching bit depth 8, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance16x4_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<16, 4, 8, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 8x32 strided buffers
// matching bit depth 8, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance8x32_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<8, 32, 8, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 32x8 strided buffers
// matching bit depth 8, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance32x8_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<32, 8, 8, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 16x64 strided buffers
// matching bit depth 8, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance16x64_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<16, 64, 8, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 64x16 strided buffers
// matching bit depth 8, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance64x16_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<64, 16, 8, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 128x128 strided buffers
// matching bit depth 10, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance128x128_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<128, 128, 10, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 128x64 strided buffers
// matching bit depth 10, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance128x64_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<128, 64, 10, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 64x128 strided buffers
// matching bit depth 10, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance64x128_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<64, 128, 10, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 64x64 strided buffers
// matching bit depth 10, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance64x64_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<64, 64, 10, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 64x32 strided buffers
// matching bit depth 10, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance64x32_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<64, 32, 10, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 32x64 strided buffers
// matching bit depth 10, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance32x64_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<32, 64, 10, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 32x32 strided buffers
// matching bit depth 10, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance32x32_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<32, 32, 10, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 32x16 strided buffers
// matching bit depth 10, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance32x16_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<32, 16, 10, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 16x32 strided buffers
// matching bit depth 10, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance16x32_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<16, 32, 10, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 16x16 strided buffers
// matching bit depth 10, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance16x16_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<16, 16, 10, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 16x8 strided buffers
// matching bit depth 10, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance16x8_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<16, 8, 10, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 8x16 strided buffers
// matching bit depth 10, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance8x16_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<8, 16, 10, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 8x8 strided buffers
// matching bit depth 10, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance8x8_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<8, 8, 10, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 8x4 strided buffers
// matching bit depth 10, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance8x4_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<8, 4, 10, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 4x8 strided buffers
// matching bit depth 10, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance4x8_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<4, 8, 10, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 4x4 strided buffers
// matching bit depth 10, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance4x4_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<4, 4, 10, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 4x16 strided buffers
// matching bit depth 10, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance4x16_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<4, 16, 10, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 16x4 strided buffers
// matching bit depth 10, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance16x4_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<16, 4, 10, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 8x32 strided buffers
// matching bit depth 10, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance8x32_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<8, 32, 10, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 32x8 strided buffers
// matching bit depth 10, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance32x8_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<32, 8, 10, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 16x64 strided buffers
// matching bit depth 10, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance16x64_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<16, 64, 10, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 64x16 strided buffers
// matching bit depth 10, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance64x16_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<64, 16, 10, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 128x128 strided buffers
// matching bit depth 12, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance128x128_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<128, 128, 12, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 128x64 strided buffers
// matching bit depth 12, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance128x64_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<128, 64, 12, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 64x128 strided buffers
// matching bit depth 12, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance64x128_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<64, 128, 12, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 64x64 strided buffers
// matching bit depth 12, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance64x64_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<64, 64, 12, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 64x32 strided buffers
// matching bit depth 12, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance64x32_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<64, 32, 12, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 32x64 strided buffers
// matching bit depth 12, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance32x64_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<32, 64, 12, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 32x32 strided buffers
// matching bit depth 12, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance32x32_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<32, 32, 12, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 32x16 strided buffers
// matching bit depth 12, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance32x16_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<32, 16, 12, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 16x32 strided buffers
// matching bit depth 12, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance16x32_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<16, 32, 12, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 16x16 strided buffers
// matching bit depth 12, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance16x16_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<16, 16, 12, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 16x8 strided buffers
// matching bit depth 12, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance16x8_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<16, 8, 12, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 8x16 strided buffers
// matching bit depth 12, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance8x16_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<8, 16, 12, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 8x8 strided buffers
// matching bit depth 12, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance8x8_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<8, 8, 12, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 8x4 strided buffers
// matching bit depth 12, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance8x4_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<8, 4, 12, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 4x8 strided buffers
// matching bit depth 12, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance4x8_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<4, 8, 12, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 4x4 strided buffers
// matching bit depth 12, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance4x4_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<4, 4, 12, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 4x16 strided buffers
// matching bit depth 12, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance4x16_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<4, 16, 12, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 16x4 strided buffers
// matching bit depth 12, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance16x4_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<16, 4, 12, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 8x32 strided buffers
// matching bit depth 12, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance8x32_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<8, 32, 12, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 32x8 strided buffers
// matching bit depth 12, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance32x8_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<32, 8, 12, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 16x64 strided buffers
// matching bit depth 12, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance16x64_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<16, 64, 12, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 64x16 strided buffers
// matching bit depth 12, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance64x16_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<64, 16, 12, false>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 16x16 strided buffers
// matching bit depth 0, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_mse16x16_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<16, 16, 0, true>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 16x8 strided buffers
// matching bit depth 0, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_mse16x8_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<16, 8, 0, true>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 8x16 strided buffers
// matching bit depth 0, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_mse8x16_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<8, 16, 0, true>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 8x8 strided buffers
// matching bit depth 0, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_mse8x8_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<8, 8, 0, true>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 16x16 strided buffers
// matching bit depth 8, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_mse16x16_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<16, 16, 8, true>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 16x8 strided buffers
// matching bit depth 8, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_mse16x8_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<16, 8, 8, true>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 8x16 strided buffers
// matching bit depth 8, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_mse8x16_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<8, 16, 8, true>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 8x8 strided buffers
// matching bit depth 8, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_mse8x8_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<8, 8, 8, true>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 16x16 strided buffers
// matching bit depth 10, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_mse16x16_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<16, 16, 10, true>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 16x8 strided buffers
// matching bit depth 10, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_mse16x8_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<16, 8, 10, true>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 8x16 strided buffers
// matching bit depth 10, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_mse8x16_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<8, 16, 10, true>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 8x8 strided buffers
// matching bit depth 10, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_mse8x8_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<8, 8, 10, true>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 16x16 strided buffers
// matching bit depth 12, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_mse16x16_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<16, 16, 12, true>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 16x8 strided buffers
// matching bit depth 12, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_mse16x8_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<16, 8, 12, true>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 8x16 strided buffers
// matching bit depth 12, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_mse8x16_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<8, 16, 12, true>::new(a, a_s, b, b_s, sse).run()
}

// SAFETY: caller guarantees `a` and `b` point to valid 8x8 strided buffers
// matching bit depth 12, and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_mse8x8_c(
    a: *const u8,
    a_s: i32,
    b: *const u8,
    b_s: i32,
    sse: *mut u32,
) -> u32 {
    VM::<8, 8, 12, true>::new(a, a_s, b, b_s, sse).run()
}

macro_rules! define_subpel_obmc {
    ($bd:expr; $(($sub_fn:ident, $sub_avg_fn:ident, $masked_fn:ident, $obmc_fn:ident, $obmc_sub_fn:ident, $w:expr, $h:expr)),* $(,)?) => {
        $(
            // SAFETY: caller guarantees `a`/`b` cover `($w+1)x($h+1)` and `$w x $h` for `$bd`,
            // `xo`/`yo` are in `0..8`, and `sse` is valid for a single `u32` write.
            pub unsafe extern "C-unwind" fn $sub_fn(a: *const u8, a_s: i32, xo: i32, yo: i32, b: *const u8, b_s: i32, sse: *mut u32) -> u32 {
                S::<$w, $h, $bd>::new(SO::Sub(a, a_s, xo, yo, b, b_s, sse)).run()
            }

            // SAFETY: caller guarantees `a`, `b`, and `sec` cover required extents for `$bd`,
            // `xo`/`yo` are in `0..8`, and `sse` is valid for a single `u32` write.
            pub unsafe extern "C-unwind" fn $sub_avg_fn(a: *const u8, a_s: i32, xo: i32, yo: i32, b: *const u8, b_s: i32, sse: *mut u32, sec: *const u8) -> u32 {
                S::<$w, $h, $bd>::new(SO::Avg(a, a_s, xo, yo, b, b_s, sse, sec)).run()
            }

            // SAFETY: caller guarantees `s`, `r`, `sec`, `m` cover required extents for `$bd`,
            // `xo`/`yo` are in `0..8`, and `sse` is valid for a single `u32` write.
            pub unsafe extern "C-unwind" fn $masked_fn(s: *const u8, ss: i32, xo: i32, yo: i32, r: *const u8, rs: i32, sec: *const u8, m: *const u8, ms: i32, inv: i32, sse: *mut u32) -> u32 {
                S::<$w, $h, $bd>::new(SO::Msk(s, ss, xo, yo, r, rs, sec, m, ms, inv, sse)).run()
            }

            // SAFETY: caller guarantees `p` covers `$w x $h` for `$bd`,
            // `w` and `m` each point to `$w * $h` readable `i32`s, and `sse` is writable.
            pub unsafe extern "C-unwind" fn $obmc_fn(p: *const u8, ps: i32, w: *const i32, m: *const i32, sse: *mut u32) -> u32 {
                S::<$w, $h, $bd>::new(SO::Obmc(p, ps, w, m, sse)).run()
            }

            // SAFETY: caller guarantees `p` covers `($w+1)x($h+1)` for `$bd`,
            // `w` and `m` each point to `$w * $h` readable `i32`s, `xo`/`yo` in `0..8`, and `sse` is writable.
            pub unsafe extern "C-unwind" fn $obmc_sub_fn(p: *const u8, ps: i32, xo: i32, yo: i32, w: *const i32, m: *const i32, sse: *mut u32) -> u32 {
                S::<$w, $h, $bd>::new(SO::Osub(p, ps, xo, yo, w, m, sse)).run()
            }
        )*
    };
}

define_subpel_obmc!(
    0;
    (
        aom_sub_pixel_variance128x128_c,
        aom_sub_pixel_avg_variance128x128_c,
        aom_masked_sub_pixel_variance128x128_c,
        aom_obmc_variance128x128_c,
        aom_obmc_sub_pixel_variance128x128_c,
        128,
        128
    ),
    (
        aom_sub_pixel_variance128x64_c,
        aom_sub_pixel_avg_variance128x64_c,
        aom_masked_sub_pixel_variance128x64_c,
        aom_obmc_variance128x64_c,
        aom_obmc_sub_pixel_variance128x64_c,
        128,
        64
    ),
    (
        aom_sub_pixel_variance64x128_c,
        aom_sub_pixel_avg_variance64x128_c,
        aom_masked_sub_pixel_variance64x128_c,
        aom_obmc_variance64x128_c,
        aom_obmc_sub_pixel_variance64x128_c,
        64,
        128
    ),
    (
        aom_sub_pixel_variance64x64_c,
        aom_sub_pixel_avg_variance64x64_c,
        aom_masked_sub_pixel_variance64x64_c,
        aom_obmc_variance64x64_c,
        aom_obmc_sub_pixel_variance64x64_c,
        64,
        64
    ),
    (
        aom_sub_pixel_variance64x32_c,
        aom_sub_pixel_avg_variance64x32_c,
        aom_masked_sub_pixel_variance64x32_c,
        aom_obmc_variance64x32_c,
        aom_obmc_sub_pixel_variance64x32_c,
        64,
        32
    ),
    (
        aom_sub_pixel_variance32x64_c,
        aom_sub_pixel_avg_variance32x64_c,
        aom_masked_sub_pixel_variance32x64_c,
        aom_obmc_variance32x64_c,
        aom_obmc_sub_pixel_variance32x64_c,
        32,
        64
    ),
    (
        aom_sub_pixel_variance32x32_c,
        aom_sub_pixel_avg_variance32x32_c,
        aom_masked_sub_pixel_variance32x32_c,
        aom_obmc_variance32x32_c,
        aom_obmc_sub_pixel_variance32x32_c,
        32,
        32
    ),
    (
        aom_sub_pixel_variance32x16_c,
        aom_sub_pixel_avg_variance32x16_c,
        aom_masked_sub_pixel_variance32x16_c,
        aom_obmc_variance32x16_c,
        aom_obmc_sub_pixel_variance32x16_c,
        32,
        16
    ),
    (
        aom_sub_pixel_variance16x32_c,
        aom_sub_pixel_avg_variance16x32_c,
        aom_masked_sub_pixel_variance16x32_c,
        aom_obmc_variance16x32_c,
        aom_obmc_sub_pixel_variance16x32_c,
        16,
        32
    ),
    (
        aom_sub_pixel_variance16x16_c,
        aom_sub_pixel_avg_variance16x16_c,
        aom_masked_sub_pixel_variance16x16_c,
        aom_obmc_variance16x16_c,
        aom_obmc_sub_pixel_variance16x16_c,
        16,
        16
    ),
    (
        aom_sub_pixel_variance16x8_c,
        aom_sub_pixel_avg_variance16x8_c,
        aom_masked_sub_pixel_variance16x8_c,
        aom_obmc_variance16x8_c,
        aom_obmc_sub_pixel_variance16x8_c,
        16,
        8
    ),
    (
        aom_sub_pixel_variance8x16_c,
        aom_sub_pixel_avg_variance8x16_c,
        aom_masked_sub_pixel_variance8x16_c,
        aom_obmc_variance8x16_c,
        aom_obmc_sub_pixel_variance8x16_c,
        8,
        16
    ),
    (
        aom_sub_pixel_variance8x8_c,
        aom_sub_pixel_avg_variance8x8_c,
        aom_masked_sub_pixel_variance8x8_c,
        aom_obmc_variance8x8_c,
        aom_obmc_sub_pixel_variance8x8_c,
        8,
        8
    ),
    (
        aom_sub_pixel_variance8x4_c,
        aom_sub_pixel_avg_variance8x4_c,
        aom_masked_sub_pixel_variance8x4_c,
        aom_obmc_variance8x4_c,
        aom_obmc_sub_pixel_variance8x4_c,
        8,
        4
    ),
    (
        aom_sub_pixel_variance4x8_c,
        aom_sub_pixel_avg_variance4x8_c,
        aom_masked_sub_pixel_variance4x8_c,
        aom_obmc_variance4x8_c,
        aom_obmc_sub_pixel_variance4x8_c,
        4,
        8
    ),
    (
        aom_sub_pixel_variance4x4_c,
        aom_sub_pixel_avg_variance4x4_c,
        aom_masked_sub_pixel_variance4x4_c,
        aom_obmc_variance4x4_c,
        aom_obmc_sub_pixel_variance4x4_c,
        4,
        4
    ),
    (
        aom_sub_pixel_variance4x16_c,
        aom_sub_pixel_avg_variance4x16_c,
        aom_masked_sub_pixel_variance4x16_c,
        aom_obmc_variance4x16_c,
        aom_obmc_sub_pixel_variance4x16_c,
        4,
        16
    ),
    (
        aom_sub_pixel_variance16x4_c,
        aom_sub_pixel_avg_variance16x4_c,
        aom_masked_sub_pixel_variance16x4_c,
        aom_obmc_variance16x4_c,
        aom_obmc_sub_pixel_variance16x4_c,
        16,
        4
    ),
    (
        aom_sub_pixel_variance8x32_c,
        aom_sub_pixel_avg_variance8x32_c,
        aom_masked_sub_pixel_variance8x32_c,
        aom_obmc_variance8x32_c,
        aom_obmc_sub_pixel_variance8x32_c,
        8,
        32
    ),
    (
        aom_sub_pixel_variance32x8_c,
        aom_sub_pixel_avg_variance32x8_c,
        aom_masked_sub_pixel_variance32x8_c,
        aom_obmc_variance32x8_c,
        aom_obmc_sub_pixel_variance32x8_c,
        32,
        8
    ),
    (
        aom_sub_pixel_variance16x64_c,
        aom_sub_pixel_avg_variance16x64_c,
        aom_masked_sub_pixel_variance16x64_c,
        aom_obmc_variance16x64_c,
        aom_obmc_sub_pixel_variance16x64_c,
        16,
        64
    ),
    (
        aom_sub_pixel_variance64x16_c,
        aom_sub_pixel_avg_variance64x16_c,
        aom_masked_sub_pixel_variance64x16_c,
        aom_obmc_variance64x16_c,
        aom_obmc_sub_pixel_variance64x16_c,
        64,
        16
    ),
);

define_subpel_obmc!(
    8;

    (aom_highbd_8_sub_pixel_variance128x128_c, aom_highbd_8_sub_pixel_avg_variance128x128_c, aom_highbd_8_masked_sub_pixel_variance128x128_c, aom_highbd_8_obmc_variance128x128_c, aom_highbd_8_obmc_sub_pixel_variance128x128_c, 128, 128),

    (aom_highbd_8_sub_pixel_variance128x64_c, aom_highbd_8_sub_pixel_avg_variance128x64_c, aom_highbd_8_masked_sub_pixel_variance128x64_c, aom_highbd_8_obmc_variance128x64_c, aom_highbd_8_obmc_sub_pixel_variance128x64_c, 128, 64),

    (aom_highbd_8_sub_pixel_variance64x128_c, aom_highbd_8_sub_pixel_avg_variance64x128_c, aom_highbd_8_masked_sub_pixel_variance64x128_c, aom_highbd_8_obmc_variance64x128_c, aom_highbd_8_obmc_sub_pixel_variance64x128_c, 64, 128),

    (aom_highbd_8_sub_pixel_variance64x64_c, aom_highbd_8_sub_pixel_avg_variance64x64_c, aom_highbd_8_masked_sub_pixel_variance64x64_c, aom_highbd_8_obmc_variance64x64_c, aom_highbd_8_obmc_sub_pixel_variance64x64_c, 64, 64),

    (aom_highbd_8_sub_pixel_variance64x32_c, aom_highbd_8_sub_pixel_avg_variance64x32_c, aom_highbd_8_masked_sub_pixel_variance64x32_c, aom_highbd_8_obmc_variance64x32_c, aom_highbd_8_obmc_sub_pixel_variance64x32_c, 64, 32),

    (aom_highbd_8_sub_pixel_variance32x64_c, aom_highbd_8_sub_pixel_avg_variance32x64_c, aom_highbd_8_masked_sub_pixel_variance32x64_c, aom_highbd_8_obmc_variance32x64_c, aom_highbd_8_obmc_sub_pixel_variance32x64_c, 32, 64),

    (aom_highbd_8_sub_pixel_variance32x32_c, aom_highbd_8_sub_pixel_avg_variance32x32_c, aom_highbd_8_masked_sub_pixel_variance32x32_c, aom_highbd_8_obmc_variance32x32_c, aom_highbd_8_obmc_sub_pixel_variance32x32_c, 32, 32),

    (aom_highbd_8_sub_pixel_variance32x16_c, aom_highbd_8_sub_pixel_avg_variance32x16_c, aom_highbd_8_masked_sub_pixel_variance32x16_c, aom_highbd_8_obmc_variance32x16_c, aom_highbd_8_obmc_sub_pixel_variance32x16_c, 32, 16),

    (aom_highbd_8_sub_pixel_variance16x32_c, aom_highbd_8_sub_pixel_avg_variance16x32_c, aom_highbd_8_masked_sub_pixel_variance16x32_c, aom_highbd_8_obmc_variance16x32_c, aom_highbd_8_obmc_sub_pixel_variance16x32_c, 16, 32),

    (aom_highbd_8_sub_pixel_variance16x16_c, aom_highbd_8_sub_pixel_avg_variance16x16_c, aom_highbd_8_masked_sub_pixel_variance16x16_c, aom_highbd_8_obmc_variance16x16_c, aom_highbd_8_obmc_sub_pixel_variance16x16_c, 16, 16),

    (aom_highbd_8_sub_pixel_variance16x8_c, aom_highbd_8_sub_pixel_avg_variance16x8_c, aom_highbd_8_masked_sub_pixel_variance16x8_c, aom_highbd_8_obmc_variance16x8_c, aom_highbd_8_obmc_sub_pixel_variance16x8_c, 16, 8),

    (aom_highbd_8_sub_pixel_variance8x16_c, aom_highbd_8_sub_pixel_avg_variance8x16_c, aom_highbd_8_masked_sub_pixel_variance8x16_c, aom_highbd_8_obmc_variance8x16_c, aom_highbd_8_obmc_sub_pixel_variance8x16_c, 8, 16),

    (aom_highbd_8_sub_pixel_variance8x8_c, aom_highbd_8_sub_pixel_avg_variance8x8_c, aom_highbd_8_masked_sub_pixel_variance8x8_c, aom_highbd_8_obmc_variance8x8_c, aom_highbd_8_obmc_sub_pixel_variance8x8_c, 8, 8),

    (aom_highbd_8_sub_pixel_variance8x4_c, aom_highbd_8_sub_pixel_avg_variance8x4_c, aom_highbd_8_masked_sub_pixel_variance8x4_c, aom_highbd_8_obmc_variance8x4_c, aom_highbd_8_obmc_sub_pixel_variance8x4_c, 8, 4),

    (aom_highbd_8_sub_pixel_variance4x8_c, aom_highbd_8_sub_pixel_avg_variance4x8_c, aom_highbd_8_masked_sub_pixel_variance4x8_c, aom_highbd_8_obmc_variance4x8_c, aom_highbd_8_obmc_sub_pixel_variance4x8_c, 4, 8),

    (aom_highbd_8_sub_pixel_variance4x4_c, aom_highbd_8_sub_pixel_avg_variance4x4_c, aom_highbd_8_masked_sub_pixel_variance4x4_c, aom_highbd_8_obmc_variance4x4_c, aom_highbd_8_obmc_sub_pixel_variance4x4_c, 4, 4),

    (aom_highbd_8_sub_pixel_variance4x16_c, aom_highbd_8_sub_pixel_avg_variance4x16_c, aom_highbd_8_masked_sub_pixel_variance4x16_c, aom_highbd_8_obmc_variance4x16_c, aom_highbd_8_obmc_sub_pixel_variance4x16_c, 4, 16),

    (aom_highbd_8_sub_pixel_variance16x4_c, aom_highbd_8_sub_pixel_avg_variance16x4_c, aom_highbd_8_masked_sub_pixel_variance16x4_c, aom_highbd_8_obmc_variance16x4_c, aom_highbd_8_obmc_sub_pixel_variance16x4_c, 16, 4),

    (aom_highbd_8_sub_pixel_variance8x32_c, aom_highbd_8_sub_pixel_avg_variance8x32_c, aom_highbd_8_masked_sub_pixel_variance8x32_c, aom_highbd_8_obmc_variance8x32_c, aom_highbd_8_obmc_sub_pixel_variance8x32_c, 8, 32),

    (aom_highbd_8_sub_pixel_variance32x8_c, aom_highbd_8_sub_pixel_avg_variance32x8_c, aom_highbd_8_masked_sub_pixel_variance32x8_c, aom_highbd_8_obmc_variance32x8_c, aom_highbd_8_obmc_sub_pixel_variance32x8_c, 32, 8),

    (aom_highbd_8_sub_pixel_variance16x64_c, aom_highbd_8_sub_pixel_avg_variance16x64_c, aom_highbd_8_masked_sub_pixel_variance16x64_c, aom_highbd_8_obmc_variance16x64_c, aom_highbd_8_obmc_sub_pixel_variance16x64_c, 16, 64),

    (aom_highbd_8_sub_pixel_variance64x16_c, aom_highbd_8_sub_pixel_avg_variance64x16_c, aom_highbd_8_masked_sub_pixel_variance64x16_c, aom_highbd_8_obmc_variance64x16_c, aom_highbd_8_obmc_sub_pixel_variance64x16_c, 64, 16),

);

define_subpel_obmc!(
    10;

    (aom_highbd_10_sub_pixel_variance128x128_c, aom_highbd_10_sub_pixel_avg_variance128x128_c, aom_highbd_10_masked_sub_pixel_variance128x128_c, aom_highbd_10_obmc_variance128x128_c, aom_highbd_10_obmc_sub_pixel_variance128x128_c, 128, 128),

    (aom_highbd_10_sub_pixel_variance128x64_c, aom_highbd_10_sub_pixel_avg_variance128x64_c, aom_highbd_10_masked_sub_pixel_variance128x64_c, aom_highbd_10_obmc_variance128x64_c, aom_highbd_10_obmc_sub_pixel_variance128x64_c, 128, 64),

    (aom_highbd_10_sub_pixel_variance64x128_c, aom_highbd_10_sub_pixel_avg_variance64x128_c, aom_highbd_10_masked_sub_pixel_variance64x128_c, aom_highbd_10_obmc_variance64x128_c, aom_highbd_10_obmc_sub_pixel_variance64x128_c, 64, 128),

    (aom_highbd_10_sub_pixel_variance64x64_c, aom_highbd_10_sub_pixel_avg_variance64x64_c, aom_highbd_10_masked_sub_pixel_variance64x64_c, aom_highbd_10_obmc_variance64x64_c, aom_highbd_10_obmc_sub_pixel_variance64x64_c, 64, 64),

    (aom_highbd_10_sub_pixel_variance64x32_c, aom_highbd_10_sub_pixel_avg_variance64x32_c, aom_highbd_10_masked_sub_pixel_variance64x32_c, aom_highbd_10_obmc_variance64x32_c, aom_highbd_10_obmc_sub_pixel_variance64x32_c, 64, 32),

    (aom_highbd_10_sub_pixel_variance32x64_c, aom_highbd_10_sub_pixel_avg_variance32x64_c, aom_highbd_10_masked_sub_pixel_variance32x64_c, aom_highbd_10_obmc_variance32x64_c, aom_highbd_10_obmc_sub_pixel_variance32x64_c, 32, 64),

    (aom_highbd_10_sub_pixel_variance32x32_c, aom_highbd_10_sub_pixel_avg_variance32x32_c, aom_highbd_10_masked_sub_pixel_variance32x32_c, aom_highbd_10_obmc_variance32x32_c, aom_highbd_10_obmc_sub_pixel_variance32x32_c, 32, 32),

    (aom_highbd_10_sub_pixel_variance32x16_c, aom_highbd_10_sub_pixel_avg_variance32x16_c, aom_highbd_10_masked_sub_pixel_variance32x16_c, aom_highbd_10_obmc_variance32x16_c, aom_highbd_10_obmc_sub_pixel_variance32x16_c, 32, 16),

    (aom_highbd_10_sub_pixel_variance16x32_c, aom_highbd_10_sub_pixel_avg_variance16x32_c, aom_highbd_10_masked_sub_pixel_variance16x32_c, aom_highbd_10_obmc_variance16x32_c, aom_highbd_10_obmc_sub_pixel_variance16x32_c, 16, 32),

    (aom_highbd_10_sub_pixel_variance16x16_c, aom_highbd_10_sub_pixel_avg_variance16x16_c, aom_highbd_10_masked_sub_pixel_variance16x16_c, aom_highbd_10_obmc_variance16x16_c, aom_highbd_10_obmc_sub_pixel_variance16x16_c, 16, 16),

    (aom_highbd_10_sub_pixel_variance16x8_c, aom_highbd_10_sub_pixel_avg_variance16x8_c, aom_highbd_10_masked_sub_pixel_variance16x8_c, aom_highbd_10_obmc_variance16x8_c, aom_highbd_10_obmc_sub_pixel_variance16x8_c, 16, 8),

    (aom_highbd_10_sub_pixel_variance8x16_c, aom_highbd_10_sub_pixel_avg_variance8x16_c, aom_highbd_10_masked_sub_pixel_variance8x16_c, aom_highbd_10_obmc_variance8x16_c, aom_highbd_10_obmc_sub_pixel_variance8x16_c, 8, 16),

    (aom_highbd_10_sub_pixel_variance8x8_c, aom_highbd_10_sub_pixel_avg_variance8x8_c, aom_highbd_10_masked_sub_pixel_variance8x8_c, aom_highbd_10_obmc_variance8x8_c, aom_highbd_10_obmc_sub_pixel_variance8x8_c, 8, 8),

    (aom_highbd_10_sub_pixel_variance8x4_c, aom_highbd_10_sub_pixel_avg_variance8x4_c, aom_highbd_10_masked_sub_pixel_variance8x4_c, aom_highbd_10_obmc_variance8x4_c, aom_highbd_10_obmc_sub_pixel_variance8x4_c, 8, 4),

    (aom_highbd_10_sub_pixel_variance4x8_c, aom_highbd_10_sub_pixel_avg_variance4x8_c, aom_highbd_10_masked_sub_pixel_variance4x8_c, aom_highbd_10_obmc_variance4x8_c, aom_highbd_10_obmc_sub_pixel_variance4x8_c, 4, 8),

    (aom_highbd_10_sub_pixel_variance4x4_c, aom_highbd_10_sub_pixel_avg_variance4x4_c, aom_highbd_10_masked_sub_pixel_variance4x4_c, aom_highbd_10_obmc_variance4x4_c, aom_highbd_10_obmc_sub_pixel_variance4x4_c, 4, 4),

    (aom_highbd_10_sub_pixel_variance4x16_c, aom_highbd_10_sub_pixel_avg_variance4x16_c, aom_highbd_10_masked_sub_pixel_variance4x16_c, aom_highbd_10_obmc_variance4x16_c, aom_highbd_10_obmc_sub_pixel_variance4x16_c, 4, 16),

    (aom_highbd_10_sub_pixel_variance16x4_c, aom_highbd_10_sub_pixel_avg_variance16x4_c, aom_highbd_10_masked_sub_pixel_variance16x4_c, aom_highbd_10_obmc_variance16x4_c, aom_highbd_10_obmc_sub_pixel_variance16x4_c, 16, 4),

    (aom_highbd_10_sub_pixel_variance8x32_c, aom_highbd_10_sub_pixel_avg_variance8x32_c, aom_highbd_10_masked_sub_pixel_variance8x32_c, aom_highbd_10_obmc_variance8x32_c, aom_highbd_10_obmc_sub_pixel_variance8x32_c, 8, 32),

    (aom_highbd_10_sub_pixel_variance32x8_c, aom_highbd_10_sub_pixel_avg_variance32x8_c, aom_highbd_10_masked_sub_pixel_variance32x8_c, aom_highbd_10_obmc_variance32x8_c, aom_highbd_10_obmc_sub_pixel_variance32x8_c, 32, 8),

    (aom_highbd_10_sub_pixel_variance16x64_c, aom_highbd_10_sub_pixel_avg_variance16x64_c, aom_highbd_10_masked_sub_pixel_variance16x64_c, aom_highbd_10_obmc_variance16x64_c, aom_highbd_10_obmc_sub_pixel_variance16x64_c, 16, 64),

    (aom_highbd_10_sub_pixel_variance64x16_c, aom_highbd_10_sub_pixel_avg_variance64x16_c, aom_highbd_10_masked_sub_pixel_variance64x16_c, aom_highbd_10_obmc_variance64x16_c, aom_highbd_10_obmc_sub_pixel_variance64x16_c, 64, 16),

);

define_subpel_obmc!(
    12;

    (aom_highbd_12_sub_pixel_variance128x128_c, aom_highbd_12_sub_pixel_avg_variance128x128_c, aom_highbd_12_masked_sub_pixel_variance128x128_c, aom_highbd_12_obmc_variance128x128_c, aom_highbd_12_obmc_sub_pixel_variance128x128_c, 128, 128),

    (aom_highbd_12_sub_pixel_variance128x64_c, aom_highbd_12_sub_pixel_avg_variance128x64_c, aom_highbd_12_masked_sub_pixel_variance128x64_c, aom_highbd_12_obmc_variance128x64_c, aom_highbd_12_obmc_sub_pixel_variance128x64_c, 128, 64),

    (aom_highbd_12_sub_pixel_variance64x128_c, aom_highbd_12_sub_pixel_avg_variance64x128_c, aom_highbd_12_masked_sub_pixel_variance64x128_c, aom_highbd_12_obmc_variance64x128_c, aom_highbd_12_obmc_sub_pixel_variance64x128_c, 64, 128),

    (aom_highbd_12_sub_pixel_variance64x64_c, aom_highbd_12_sub_pixel_avg_variance64x64_c, aom_highbd_12_masked_sub_pixel_variance64x64_c, aom_highbd_12_obmc_variance64x64_c, aom_highbd_12_obmc_sub_pixel_variance64x64_c, 64, 64),

    (aom_highbd_12_sub_pixel_variance64x32_c, aom_highbd_12_sub_pixel_avg_variance64x32_c, aom_highbd_12_masked_sub_pixel_variance64x32_c, aom_highbd_12_obmc_variance64x32_c, aom_highbd_12_obmc_sub_pixel_variance64x32_c, 64, 32),

    (aom_highbd_12_sub_pixel_variance32x64_c, aom_highbd_12_sub_pixel_avg_variance32x64_c, aom_highbd_12_masked_sub_pixel_variance32x64_c, aom_highbd_12_obmc_variance32x64_c, aom_highbd_12_obmc_sub_pixel_variance32x64_c, 32, 64),

    (aom_highbd_12_sub_pixel_variance32x32_c, aom_highbd_12_sub_pixel_avg_variance32x32_c, aom_highbd_12_masked_sub_pixel_variance32x32_c, aom_highbd_12_obmc_variance32x32_c, aom_highbd_12_obmc_sub_pixel_variance32x32_c, 32, 32),

    (aom_highbd_12_sub_pixel_variance32x16_c, aom_highbd_12_sub_pixel_avg_variance32x16_c, aom_highbd_12_masked_sub_pixel_variance32x16_c, aom_highbd_12_obmc_variance32x16_c, aom_highbd_12_obmc_sub_pixel_variance32x16_c, 32, 16),

    (aom_highbd_12_sub_pixel_variance16x32_c, aom_highbd_12_sub_pixel_avg_variance16x32_c, aom_highbd_12_masked_sub_pixel_variance16x32_c, aom_highbd_12_obmc_variance16x32_c, aom_highbd_12_obmc_sub_pixel_variance16x32_c, 16, 32),

    (aom_highbd_12_sub_pixel_variance16x16_c, aom_highbd_12_sub_pixel_avg_variance16x16_c, aom_highbd_12_masked_sub_pixel_variance16x16_c, aom_highbd_12_obmc_variance16x16_c, aom_highbd_12_obmc_sub_pixel_variance16x16_c, 16, 16),

    (aom_highbd_12_sub_pixel_variance16x8_c, aom_highbd_12_sub_pixel_avg_variance16x8_c, aom_highbd_12_masked_sub_pixel_variance16x8_c, aom_highbd_12_obmc_variance16x8_c, aom_highbd_12_obmc_sub_pixel_variance16x8_c, 16, 8),

    (aom_highbd_12_sub_pixel_variance8x16_c, aom_highbd_12_sub_pixel_avg_variance8x16_c, aom_highbd_12_masked_sub_pixel_variance8x16_c, aom_highbd_12_obmc_variance8x16_c, aom_highbd_12_obmc_sub_pixel_variance8x16_c, 8, 16),

    (aom_highbd_12_sub_pixel_variance8x8_c, aom_highbd_12_sub_pixel_avg_variance8x8_c, aom_highbd_12_masked_sub_pixel_variance8x8_c, aom_highbd_12_obmc_variance8x8_c, aom_highbd_12_obmc_sub_pixel_variance8x8_c, 8, 8),

    (aom_highbd_12_sub_pixel_variance8x4_c, aom_highbd_12_sub_pixel_avg_variance8x4_c, aom_highbd_12_masked_sub_pixel_variance8x4_c, aom_highbd_12_obmc_variance8x4_c, aom_highbd_12_obmc_sub_pixel_variance8x4_c, 8, 4),

    (aom_highbd_12_sub_pixel_variance4x8_c, aom_highbd_12_sub_pixel_avg_variance4x8_c, aom_highbd_12_masked_sub_pixel_variance4x8_c, aom_highbd_12_obmc_variance4x8_c, aom_highbd_12_obmc_sub_pixel_variance4x8_c, 4, 8),

    (aom_highbd_12_sub_pixel_variance4x4_c, aom_highbd_12_sub_pixel_avg_variance4x4_c, aom_highbd_12_masked_sub_pixel_variance4x4_c, aom_highbd_12_obmc_variance4x4_c, aom_highbd_12_obmc_sub_pixel_variance4x4_c, 4, 4),

    (aom_highbd_12_sub_pixel_variance4x16_c, aom_highbd_12_sub_pixel_avg_variance4x16_c, aom_highbd_12_masked_sub_pixel_variance4x16_c, aom_highbd_12_obmc_variance4x16_c, aom_highbd_12_obmc_sub_pixel_variance4x16_c, 4, 16),

    (aom_highbd_12_sub_pixel_variance16x4_c, aom_highbd_12_sub_pixel_avg_variance16x4_c, aom_highbd_12_masked_sub_pixel_variance16x4_c, aom_highbd_12_obmc_variance16x4_c, aom_highbd_12_obmc_sub_pixel_variance16x4_c, 16, 4),

    (aom_highbd_12_sub_pixel_variance8x32_c, aom_highbd_12_sub_pixel_avg_variance8x32_c, aom_highbd_12_masked_sub_pixel_variance8x32_c, aom_highbd_12_obmc_variance8x32_c, aom_highbd_12_obmc_sub_pixel_variance8x32_c, 8, 32),

    (aom_highbd_12_sub_pixel_variance32x8_c, aom_highbd_12_sub_pixel_avg_variance32x8_c, aom_highbd_12_masked_sub_pixel_variance32x8_c, aom_highbd_12_obmc_variance32x8_c, aom_highbd_12_obmc_sub_pixel_variance32x8_c, 32, 8),

    (aom_highbd_12_sub_pixel_variance16x64_c, aom_highbd_12_sub_pixel_avg_variance16x64_c, aom_highbd_12_masked_sub_pixel_variance16x64_c, aom_highbd_12_obmc_variance16x64_c, aom_highbd_12_obmc_sub_pixel_variance16x64_c, 16, 64),

    (aom_highbd_12_sub_pixel_variance64x16_c, aom_highbd_12_sub_pixel_avg_variance64x16_c, aom_highbd_12_masked_sub_pixel_variance64x16_c, aom_highbd_12_obmc_variance64x16_c, aom_highbd_12_obmc_sub_pixel_variance64x16_c, 64, 16),

);

#[cfg(test)]
mod tests {
    use core::mem::MaybeUninit;

    use super::*;

    fn to_byte_ptr_const(p: *const u16) -> *const u8 {
        ((p as usize) >> 1) as *const u8
    }

    fn to_byte_ptr_mut(p: *mut u16) -> *mut u8 {
        ((p as usize) >> 1) as *mut u8
    }

    #[test]
    fn variance_negative_and_zero_strides_and_uninit_sse() {
        let a_rows = [
            [10u8, 20, 30, 40],
            [50, 60, 70, 80],
            [90, 100, 110, 120],
            [130, 140, 150, 160],
        ];
        let flat_a: [u8; 16] = [
            10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 110, 120, 130, 140, 150, 160,
        ];
        // Reversed rows read via negative stride (-4) from row 3.
        let mut sse_uninit = MaybeUninit::<u32>::uninit();
        let var = unsafe {
            aom_variance4x4_c(
                flat_a.as_ptr().add(12),
                -4,
                a_rows[0].as_ptr(),
                0,
                sse_uninit.as_mut_ptr(),
            )
        };
        let sse = unsafe { sse_uninit.assume_init() };
        // Compare against manual sum/sse of reversed `a_rows` vs repeated `a_rows[0]`.
        let mut exp_sum = 0i32;
        let mut exp_sse = 0u32;
        for y in 0..4 {
            for x in 0..4 {
                let d = a_rows[3 - y][x] as i32 - a_rows[0][x] as i32;
                exp_sum += d;
                exp_sse += (d * d) as u32;
            }
        }
        let exp_var = exp_sse - ((exp_sum as i64 * exp_sum as i64) / 16) as u32;
        assert_eq!(sse, exp_sse);
        assert_eq!(var, exp_var);
    }

    #[test]
    fn comp_mask_and_avg_pred_in_place_matches_out_of_place() {
        let pred: [u8; 16] = [
            10, 30, 50, 70, 90, 110, 130, 150, 170, 190, 210, 230, 250, 20, 40, 60,
        ];
        let ref_buf: [u8; 16] = [
            200, 180, 160, 140, 120, 100, 80, 60, 40, 20, 0, 255, 128, 64, 32, 16,
        ];
        let mask: [u8; 16] = [0, 8, 16, 24, 32, 40, 48, 56, 64, 12, 28, 44, 60, 4, 20, 36];

        for inv in [0, 1] {
            let mut out = [MaybeUninit::<u8>::uninit(); 16];
            let mut in_place = ref_buf;
            unsafe {
                aom_comp_mask_pred_c(
                    out.as_mut_ptr().cast(),
                    pred.as_ptr(),
                    4,
                    4,
                    ref_buf.as_ptr(),
                    4,
                    mask.as_ptr(),
                    4,
                    inv,
                );
                aom_comp_mask_pred_c(
                    in_place.as_mut_ptr(),
                    pred.as_ptr(),
                    4,
                    4,
                    in_place.as_ptr(),
                    4,
                    mask.as_ptr(),
                    4,
                    inv,
                );
            }
            let out_init: [u8; 16] = out.map(|v| unsafe { v.assume_init() });
            assert_eq!(in_place, out_init);
        }

        let pred16: [u16; 16] = pred.map(|v| (v as u16) * 16);
        let ref16: [u16; 16] = ref_buf.map(|v| (v as u16) * 16);
        for inv in [0, 1] {
            let mut out16 = [MaybeUninit::<u16>::uninit(); 16];
            let mut in_place16 = ref16;
            unsafe {
                aom_highbd_comp_mask_pred_c(
                    to_byte_ptr_mut(out16.as_mut_ptr().cast()),
                    to_byte_ptr_const(pred16.as_ptr()),
                    4,
                    4,
                    to_byte_ptr_const(ref16.as_ptr()),
                    4,
                    mask.as_ptr(),
                    4,
                    inv,
                );
                aom_highbd_comp_mask_pred_c(
                    to_byte_ptr_mut(in_place16.as_mut_ptr()),
                    to_byte_ptr_const(pred16.as_ptr()),
                    4,
                    4,
                    to_byte_ptr_const(in_place16.as_ptr()),
                    4,
                    mask.as_ptr(),
                    4,
                    inv,
                );
            }
            let out_init: [u16; 16] = out16.map(|v| unsafe { v.assume_init() });
            assert_eq!(in_place16, out_init);
        }
    }

    #[test]
    fn highbd_obmc_and_calc_variance_stat_edges() {
        let pre16: [u16; 16] = [4095; 16];
        let wsrc = [-4096 * 100i32; 16];
        let mask = [4096i32; 16];
        let mut sse = MaybeUninit::<u32>::uninit();
        let var = unsafe {
            aom_highbd_12_obmc_variance4x4_c(
                to_byte_ptr_const(pre16.as_ptr()),
                4,
                wsrc.as_ptr(),
                mask.as_ptr(),
                sse.as_mut_ptr(),
            )
        };
        let sse = unsafe { sse.assume_init() };
        // diff = -4195 per pixel => sse64 = 16 * 4195^2 = 281_568_400, sum64 = -67_120.
        // 12-bit scaling: sse = (281_568_400 + 128) >> 8 = 1_099_877, sum = -4195,
        // var = 1_099_877 - (4195^2 / 16) = 1.
        assert_eq!(sse, 1_099_877);
        assert_eq!(var, 1);

        let flat_u8 = [100u8; 16];
        let stat_u8 = unsafe { aom_calc_variance_stat_c(flat_u8.as_ptr(), 4, 4, 4) };
        assert_eq!(stat_u8, 0);
        let flat_u16 = [2048u16; 16];
        let stat_u16 = unsafe { aom_highbd_calc_variance_stat_c(flat_u16.as_ptr(), 4, 4, 4) };
        assert_eq!(stat_u16, 0);

        // Zero / non-positive dimensions return 0 without dereferencing.
        assert_eq!(
            unsafe { aom_sse_odd_size(core::ptr::null(), 0, core::ptr::null(), 0, 0, 4) },
            0
        );
        assert_eq!(
            unsafe { aom_highbd_sse_odd_size(core::ptr::null(), 0, core::ptr::null(), 0, -1, 4) },
            0
        );
        assert_eq!(
            unsafe { aom_calc_variance_stat_c(core::ptr::null(), 0, 0, 0) },
            0
        );
    }

    #[test]
    #[should_panic]
    fn plane2d_row_rejects_oob_index() {
        let buf = [0u8; 16];
        let p = unsafe { Plane2D::from_raw(buf.as_ptr(), 4, 4, 4) };
        let _ = p.row(4);
    }

    #[test]
    #[should_panic]
    fn plane2d_rejects_null_ptr() {
        let _ = unsafe { Plane2D::<u8>::from_raw(core::ptr::null(), 4, 4, 4) };
    }

    #[test]
    #[should_panic]
    fn plane2d_rejects_stride_overflow() {
        let buf = [0u8; 16];
        let _ = unsafe { Plane2D::from_raw(buf.as_ptr(), isize::MAX, 4, 4) };
    }

    #[test]
    #[should_panic(expected = "mismatched MiscNeed for MiscOp")]
    fn misc_call_rejects_mismatched_write_variant() {
        let buf = [0u8; 16];
        // SAFETY: valid 4x4 `Stat8` buffer for `MiscCall::new`.
        let mut call = unsafe { env::MiscCall::new(env::MiscOp::Stat8(buf.as_ptr(), 4, 4, 4)) };
        let _ = call.step(env::MiscNeed::WrDual([0; 2], [0; 2], 0, 0));
    }

    #[test]
    #[should_panic(expected = "16-bit planes need a high bit depth")]
    fn var_mse_rejects_wrong_bitdepth_step() {
        let a = [0u8; 16];
        let b = [0u8; 16];
        let mut sse = 0u32;
        // SAFETY: valid 4x4 u8 buffers for `BD = 0`.
        let mut call = unsafe {
            env::VarMse::<4, 4, 0, false>::new(a.as_ptr(), 4, b.as_ptr(), 4, &raw mut sse)
        };
        let _ = call.step(env::VarStep::P16);
    }
}
