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

// Ported from upstream/aom/aom_dsp/psnr.c.

use crate::types::*;

mod env {
    use core::marker::PhantomData;
    use core::slice::from_raw_parts;

    use crate::aom_dsp::aom_dsp_rtcd::{aom_highbd_sse, aom_sse, aom_var_2d_u16, aom_var_2d_u8};
    use crate::aom_dsp::sse::sse_row;
    use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
    use crate::types::*;

    use super::core_impl::{highbd_sse_shift_row, plane_offset};

    pub(super) struct YuvBufView<'a> {
        buffers: [*mut u8; 3],
        strides: [i32; 2],
        widths: [i32; 2],
        heights: [i32; 2],
        crop_widths: [i32; 2],
        crop_heights: [i32; 2],
        border: i32,
        ss_x: i32,
        ss_y: i32,
        flags: i32,
        _marker: PhantomData<&'a YV12_BUFFER_CONFIG>,
    }

    impl<'a> YuvBufView<'a> {
        // SAFETY: caller guarantees `a` is non-null and points to a valid
        // `YV12_BUFFER_CONFIG` whose plane buffers remain valid for `'a` over
        // their configured dimensions (and border when `border > 0`), using
        // `CONVERT_TO_BYTEPTR` encoding whenever `YV12_FLAG_HIGHBITDEPTH` is set.
        #[inline]
        pub(super) unsafe fn new(a: *const YV12_BUFFER_CONFIG) -> Self {
            assert!(!a.is_null());
            let (ss_x, ss_y) = (
                (&raw const (*a).subsampling_x).read(),
                (&raw const (*a).subsampling_y).read(),
            );
            assert!((0..=2).contains(&ss_x) && (0..=2).contains(&ss_y));
            Self {
                buffers: (&raw const (*a).c2rust_unnamed_4.buffers).read(),
                strides: (&raw const (*a).c2rust_unnamed_3.strides).read(),
                widths: (&raw const (*a).c2rust_unnamed.widths).read(),
                heights: (&raw const (*a).c2rust_unnamed_0.heights).read(),
                crop_widths: (&raw const (*a).c2rust_unnamed_1.crop_widths).read(),
                crop_heights: (&raw const (*a).c2rust_unnamed_2.crop_heights).read(),
                border: (&raw const (*a).border).read(),
                ss_x,
                ss_y,
                flags: (&raw const (*a).flags).read(),
                _marker: PhantomData,
            }
        }

        #[inline]
        pub(super) fn is_hbd(&self) -> bool {
            self.flags & YV12_FLAG_HIGHBITDEPTH != 0
        }

        #[inline]
        pub(super) fn flags(&self) -> i32 {
            self.flags
        }

        #[inline]
        pub(super) fn crop_width(&self, plane: usize) -> i32 {
            assert!(plane < 3);
            self.crop_widths[usize::from(plane != 0)]
        }

        #[inline]
        pub(super) fn crop_height(&self, plane: usize) -> i32 {
            assert!(plane < 3);
            self.crop_heights[usize::from(plane != 0)]
        }

        fn checked_rect_offset(
            &self,
            plane: usize,
            hstart: i32,
            width: i32,
            vstart: i32,
            height: i32,
            highbd: bool,
        ) -> (*mut u8, i32, isize) {
            assert!(plane < 3);
            assert_eq!(highbd, self.is_hbd());
            assert!(width > 0 && height > 0);
            let s_idx = usize::from(plane != 0);
            let max_w = self.widths[s_idx].max(self.crop_widths[s_idx]) as i64;
            let max_h = self.heights[s_idx].max(self.crop_heights[s_idx]) as i64;
            let bx = if self.border > 0 {
                (self.border >> if s_idx != 0 { self.ss_x } else { 0 }) as i64
            } else {
                0
            };
            let by = if self.border > 0 {
                (self.border >> if s_idx != 0 { self.ss_y } else { 0 }) as i64
            } else {
                0
            };
            let h0 = hstart as i64;
            let v0 = vstart as i64;
            let h1 = h0
                .checked_add(width as i64)
                .expect("hstart + width overflow");
            let v1 = v0
                .checked_add(height as i64)
                .expect("vstart + height overflow");
            assert!(h0 >= -bx && h1 <= max_w + bx);
            assert!(v0 >= -by && v1 <= max_h + by);
            let base = self.buffers[plane];
            assert!(!base.is_null());
            let stride = self.strides[s_idx];
            let off = (vstart as isize)
                .checked_mul(stride as isize)
                .and_then(|v| v.checked_add(hstart as isize))
                .expect("plane offset overflow");
            let _end_off = (vstart as isize + height as isize - 1)
                .checked_mul(stride as isize)
                .and_then(|v| v.checked_add(hstart as isize + width as isize))
                .expect("plane end offset overflow");
            (base, stride, off)
        }

        pub(super) fn var_2d(
            &self,
            plane: usize,
            hstart: i32,
            width: i32,
            vstart: i32,
            height: i32,
            highbd: bool,
        ) -> u64 {
            let (base, st, off) =
                self.checked_rect_offset(plane, hstart, width, vstart, height, highbd);
            let ptr = base.wrapping_offset(off);
            let f = if highbd {
                aom_var_2d_u16.expect("non-null function pointer")
            } else {
                aom_var_2d_u8.expect("non-null function pointer")
            };
            // SAFETY: `checked_rect_offset` verified `plane < 3`, `highbd == self.is_hbd()`,
            // non-null `base`, positive dims, in-bounds rect, and non-overflowing offsets.
            unsafe { f(ptr, st, width, height) }
        }

        pub(super) fn sse_op(
            &self,
            other: &Self,
            plane: usize,
            hstart: i32,
            vstart: i32,
            width: i32,
            height: i32,
            highbd: bool,
            input_shift: u32,
            is_tile_16x16: bool,
        ) -> i64 {
            if width <= 0 || height <= 0 {
                return 0;
            }
            if is_tile_16x16 {
                assert!(width == 16 && height == 16 && input_shift == 0);
            }
            let (ab, ast, aoff) =
                self.checked_rect_offset(plane, hstart, width, vstart, height, highbd);
            let (bb, bst, boff) =
                other.checked_rect_offset(plane, hstart, width, vstart, height, highbd);
            let (ac, bc) = (ab.cast_const(), bb.cast_const());
            let f = if highbd {
                aom_highbd_sse.expect("non-null function pointer")
            } else {
                aom_sse.expect("non-null function pointer")
            };
            let w = width as usize;
            let mut sum: i64 = 0;
            let rows = if is_tile_16x16 { 1 } else { height };
            for y in 0..rows {
                let (ao, bo) = (
                    aoff + plane_offset(y, ast, 0),
                    boff + plane_offset(y, bst, 0),
                );
                // SAFETY: `checked_rect_offset` validated both non-null planes, bitdepth, and bounds.
                let row = unsafe {
                    if is_tile_16x16 {
                        f(
                            ac.wrapping_offset(aoff),
                            ast,
                            bc.wrapping_offset(boff),
                            bst,
                            16,
                            16,
                        )
                    } else if highbd {
                        let (ra, rb) = (
                            from_raw_parts(CONVERT_TO_SHORTPTR(ac).offset(ao), w),
                            from_raw_parts(CONVERT_TO_SHORTPTR(bc).offset(bo), w),
                        );
                        if input_shift != 0 {
                            highbd_sse_shift_row(ra, rb, input_shift)
                        } else {
                            sse_row(ra, rb)
                        }
                    } else {
                        sse_row(
                            from_raw_parts(ac.offset(ao), w),
                            from_raw_parts(bc.offset(bo), w),
                        )
                    }
                };
                sum = sum.wrapping_add(row);
            }
            sum
        }
    }

    pub(super) struct PsnrOut<'a> {
        ptr: *mut PSNR_STATS,
        _marker: PhantomData<&'a mut PSNR_STATS>,
    }

    impl<'a> PsnrOut<'a> {
        // SAFETY: caller guarantees `ptr` is non-null, aligned, and valid for writes
        // to `PSNR_STATS` (it may point to uninitialized memory) for `'a`.
        #[inline]
        pub(super) unsafe fn new(ptr: *mut PSNR_STATS) -> Self {
            assert!(!ptr.is_null());
            Self {
                ptr,
                _marker: PhantomData,
            }
        }

        pub(super) fn write_stats(
            &mut self,
            main: ([f64; 4], [u64; 4], [u32; 4]),
            hbd: Option<([f64; 4], [u64; 4], [u32; 4])>,
        ) {
            // SAFETY: `PsnrOut::new` validated non-null aligned writable `self.ptr`.
            unsafe {
                (&raw mut (*self.ptr).psnr).write(main.0);
                (&raw mut (*self.ptr).sse).write(main.1);
                (&raw mut (*self.ptr).samples).write(main.2);
                if let Some((p, s, n)) = hbd {
                    (&raw mut (*self.ptr).psnr_hbd).write(p);
                    (&raw mut (*self.ptr).sse_hbd).write(s);
                    (&raw mut (*self.ptr).samples_hbd).write(n);
                }
            }
        }
    }
}

#[forbid(unsafe_code)]
mod core_impl {
    use super::env::{PsnrOut, YuvBufView};
    use crate::platform::c_assert;
    use crate::types::MAX_PSNR;

    #[inline]
    fn sse_to_psnr(samples: f64, peak: f64, sse: f64) -> f64 {
        if sse > 0.0f64 {
            let psnr = 10.0f64 * (samples * peak * peak / sse).log10();
            if psnr > MAX_PSNR {
                MAX_PSNR
            } else {
                psnr
            }
        } else {
            MAX_PSNR
        }
    }

    #[inline]
    pub(super) fn highbd_sse_shift_row(a: &[u16], b: &[u16], input_shift: u32) -> i64 {
        let mut sse: i64 = 0;
        for (&av, &bv) in a.iter().zip(b) {
            let diff = i64::from((i32::from(av) >> input_shift) - (i32::from(bv) >> input_shift));
            sse = sse.wrapping_add(diff.wrapping_mul(diff));
        }
        sse
    }

    #[inline]
    fn var_from_plane_sum(var_2d: u64, width: i32, height: i32) -> u64 {
        var_2d.wrapping_div(width.wrapping_mul(height) as u64)
    }

    #[inline]
    pub(super) fn plane_offset(vstart: i32, stride: i32, hstart: i32) -> isize {
        vstart as isize * stride as isize + hstart as isize
    }

    #[inline]
    fn validate_plane_sse(
        is_y: bool,
        highbd: bool,
        a_w: i32,
        b_w: i32,
        a_h: i32,
        b_h: i32,
        a_flags: i32,
        b_flags: i32,
    ) {
        if is_y {
            c_assert!(
                a_w == b_w,
                c"a->y_crop_width == b->y_crop_width",
                c"upstream/aom/aom_dsp/psnr.c",
                193,
                c"aom_get_y_sse"
            );
            c_assert!(
                a_h == b_h,
                c"a->y_crop_height == b->y_crop_height",
                c"upstream/aom/aom_dsp/psnr.c",
                194,
                c"aom_get_y_sse"
            );
        } else {
            c_assert!(
                a_w == b_w,
                c"a->uv_crop_width == b->uv_crop_width",
                c"upstream/aom/aom_dsp/psnr.c",
                210,
                c"aom_get_u_sse"
            );
            c_assert!(
                a_h == b_h,
                c"a->uv_crop_height == b->uv_crop_height",
                c"upstream/aom/aom_dsp/psnr.c",
                211,
                c"aom_get_u_sse"
            );
        }
        if highbd {
            c_assert!(
                a_flags & crate::types::YV12_FLAG_HIGHBITDEPTH != 0,
                c"(a->flags & YV12_FLAG_HIGHBITDEPTH) != 0",
                c"upstream/aom/aom_dsp/psnr.c",
                268,
                c"aom_highbd_get_y_sse"
            );
            c_assert!(
                b_flags & crate::types::YV12_FLAG_HIGHBITDEPTH != 0,
                c"(b->flags & YV12_FLAG_HIGHBITDEPTH) != 0",
                c"upstream/aom/aom_dsp/psnr.c",
                269,
                c"aom_highbd_get_y_sse"
            );
        }
    }

    #[inline]
    fn validate_psnr_dims(a: &YuvBufView<'_>, b: &YuvBufView<'_>) {
        c_assert!(
            a.crop_width(0) == b.crop_width(0),
            c"a->y_crop_width == b->y_crop_width",
            c"upstream/aom/aom_dsp/psnr.c",
            349,
            c"aom_calc_highbd_psnr"
        );
        c_assert!(
            a.crop_height(0) == b.crop_height(0),
            c"a->y_crop_height == b->y_crop_height",
            c"upstream/aom/aom_dsp/psnr.c",
            350,
            c"aom_calc_highbd_psnr"
        );
        c_assert!(
            a.crop_width(1) == b.crop_width(1),
            c"a->uv_crop_width == b->uv_crop_width",
            c"upstream/aom/aom_dsp/psnr.c",
            351,
            c"aom_calc_highbd_psnr"
        );
        c_assert!(
            a.crop_height(1) == b.crop_height(1),
            c"a->uv_crop_height == b->uv_crop_height",
            c"upstream/aom/aom_dsp/psnr.c",
            352,
            c"aom_calc_highbd_psnr"
        );
    }

    fn tiled_sse_rect(
        a: &YuvBufView<'_>,
        b: &YuvBufView<'_>,
        plane: usize,
        hstart: i32,
        vstart: i32,
        width: i32,
        height: i32,
        highbd: bool,
    ) -> i64 {
        if width <= 0 || height <= 0 {
            return 0;
        }
        let dw = width % 16;
        let dh = height % 16;
        let w_main = width - dw;
        let h_main = height - dh;
        let mut total: i64 = 0;
        if dw > 0 {
            total = total.wrapping_add(a.sse_op(
                b,
                plane,
                hstart + w_main,
                vstart,
                dw,
                height,
                highbd,
                0,
                false,
            ));
        }
        if dh > 0 && w_main > 0 {
            total = total.wrapping_add(a.sse_op(
                b,
                plane,
                hstart,
                vstart + h_main,
                w_main,
                dh,
                highbd,
                0,
                false,
            ));
        }
        for y in 0..(height / 16) {
            for x in 0..(width / 16) {
                total = total.wrapping_add(a.sse_op(
                    b,
                    plane,
                    hstart + x * 16,
                    vstart + y * 16,
                    16,
                    16,
                    highbd,
                    0,
                    true,
                ));
            }
        }
        total
    }

    fn compute_psnr_arrays(
        widths: [i32; 3],
        heights: [i32; 3],
        peak: f64,
        mut plane_sse: impl FnMut(usize, i32, i32) -> u64,
    ) -> ([f64; 4], [u64; 4], [u32; 4]) {
        let mut psnr = [0.0f64; 4];
        let mut sse_arr = [0u64; 4];
        let mut samples_arr = [0u32; 4];
        let mut total_sse: u64 = 0;
        let mut total_samples: u32 = 0;
        for i in 0..3 {
            let (w, h) = (widths[i], heights[i]);
            let samples = w.wrapping_mul(h) as u32;
            let sse = plane_sse(i, w, h);
            sse_arr[1 + i] = sse;
            samples_arr[1 + i] = samples;
            psnr[1 + i] = sse_to_psnr(samples as f64, peak, sse as f64);
            total_sse = total_sse.wrapping_add(sse);
            total_samples = total_samples.wrapping_add(samples);
        }
        sse_arr[0] = total_sse;
        samples_arr[0] = total_samples;
        psnr[0] = sse_to_psnr(total_samples as f64, peak, total_sse as f64);
        (psnr, sse_arr, samples_arr)
    }

    #[inline]
    pub(super) fn pvar(
        a: &YuvBufView<'_>,
        p: usize,
        h: i32,
        w: i32,
        v: i32,
        ht: i32,
        hbd: bool,
    ) -> u64 {
        var_from_plane_sum(a.var_2d(p, h, w, v, ht, hbd), w, ht)
    }

    #[inline]
    pub(super) fn psse(
        a: &YuvBufView<'_>,
        b: &YuvBufView<'_>,
        p: usize,
        h: i32,
        w: i32,
        v: i32,
        ht: i32,
        hbd: bool,
    ) -> i64 {
        tiled_sse_rect(a, b, p, h, v, w, ht, hbd)
    }

    #[inline]
    pub(super) fn fsse(a: &YuvBufView<'_>, b: &YuvBufView<'_>, p: usize, hbd: bool) -> i64 {
        let (aw, bw, ah, bh) = (
            a.crop_width(p),
            b.crop_width(p),
            a.crop_height(p),
            b.crop_height(p),
        );
        validate_plane_sse(p == 0, hbd, aw, bw, ah, bh, a.flags(), b.flags());
        tiled_sse_rect(a, b, p, 0, 0, aw, ah, hbd)
    }

    #[inline]
    pub(super) fn sse_plane(a: &YuvBufView<'_>, b: &YuvBufView<'_>, p: i32, hbd: bool) -> i64 {
        match p {
            0..=2 => fsse(a, b, p as usize, hbd),
            _ => {
                c_assert!(
                    false,
                    c"plane >= 0 && plane <= 2",
                    c"upstream/aom/aom_dsp/psnr.c",
                    if hbd { 324 } else { 331 },
                    c"aom_get_sse_plane"
                );
                0
            }
        }
    }

    pub(super) fn calc_hbd(
        a: &YuvBufView<'_>,
        b: &YuvBufView<'_>,
        psnr: &mut PsnrOut<'_>,
        bd: u32,
        ibd: u32,
    ) {
        validate_psnr_dims(a, b);
        let widths = [a.crop_width(0), a.crop_width(1), a.crop_width(2)];
        let heights = [a.crop_height(0), a.crop_height(1), a.crop_height(2)];
        let is_hbd = a.is_hbd();
        let shift = bd.wrapping_sub(ibd);
        let peak = (255u32 << ibd.wrapping_sub(8)) as f64;
        let main = compute_psnr_arrays(widths, heights, peak, |i, w, h| {
            if is_hbd && shift != 0 {
                a.sse_op(b, i, 0, 0, w, h, true, shift, false) as u64
            } else {
                tiled_sse_rect(a, b, i, 0, 0, w, h, is_hbd) as u64
            }
        });
        let hbd = (is_hbd && ibd < bd).then(|| {
            let hbd_peak = (255u32 << bd.wrapping_sub(8)) as f64;
            compute_psnr_arrays(widths, heights, hbd_peak, |i, w, h| {
                tiled_sse_rect(a, b, i, 0, 0, w, h, true) as u64
            })
        });
        psnr.write_stats(main, hbd);
    }

    pub(super) fn calc_lbd(a: &YuvBufView<'_>, b: &YuvBufView<'_>, psnr: &mut PsnrOut<'_>) {
        validate_psnr_dims(a, b);
        let widths = [a.crop_width(0), a.crop_width(1), a.crop_width(2)];
        let heights = [a.crop_height(0), a.crop_height(1), a.crop_height(2)];
        let main = compute_psnr_arrays(widths, heights, 255.0f64, |i, w, h| {
            tiled_sse_rect(a, b, i, 0, 0, w, h, false) as u64
        });
        psnr.write_stats(main, None);
    }
}

use core_impl as C;
use env::{PsnrOut as P, YuvBufView as V};

// SAFETY: caller guarantees `a` points to a valid 8-bit `YV12_BUFFER_CONFIG`
// whose Y plane covers `[h..h+w] x [v..v+ht]`.
pub unsafe extern "C-unwind" fn aom_get_y_var(
    a: *const YV12_BUFFER_CONFIG,
    h: i32,
    w: i32,
    v: i32,
    ht: i32,
) -> u64 {
    C::pvar(&V::new(a), 0, h, w, v, ht, false)
}

// SAFETY: caller guarantees `a` points to a valid 8-bit `YV12_BUFFER_CONFIG`
// whose U plane covers `[h..h+w] x [v..v+ht]`.
pub unsafe extern "C-unwind" fn aom_get_u_var(
    a: *const YV12_BUFFER_CONFIG,
    h: i32,
    w: i32,
    v: i32,
    ht: i32,
) -> u64 {
    C::pvar(&V::new(a), 1, h, w, v, ht, false)
}

// SAFETY: caller guarantees `a` points to a valid 8-bit `YV12_BUFFER_CONFIG`
// whose V plane covers `[h..h+w] x [v..v+ht]`.
pub unsafe extern "C-unwind" fn aom_get_v_var(
    a: *const YV12_BUFFER_CONFIG,
    h: i32,
    w: i32,
    v: i32,
    ht: i32,
) -> u64 {
    C::pvar(&V::new(a), 2, h, w, v, ht, false)
}

// SAFETY: caller guarantees `a` and `b` point to valid 8-bit `YV12_BUFFER_CONFIG`
// buffers whose Y planes cover `[h..h+w] x [v..v+ht]`.
pub unsafe extern "C-unwind" fn aom_get_y_sse_part(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
    h: i32,
    w: i32,
    v: i32,
    ht: i32,
) -> i64 {
    C::psse(&V::new(a), &V::new(b), 0, h, w, v, ht, false)
}

// SAFETY: caller guarantees `a` and `b` point to valid 8-bit `YV12_BUFFER_CONFIG`
// buffers with matching Y crop dimensions.
pub unsafe extern "C-unwind" fn aom_get_y_sse(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
) -> i64 {
    C::fsse(&V::new(a), &V::new(b), 0, false)
}

// SAFETY: caller guarantees `a` and `b` point to valid 8-bit `YV12_BUFFER_CONFIG`
// buffers whose U planes cover `[h..h+w] x [v..v+ht]`.
pub unsafe extern "C-unwind" fn aom_get_u_sse_part(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
    h: i32,
    w: i32,
    v: i32,
    ht: i32,
) -> i64 {
    C::psse(&V::new(a), &V::new(b), 1, h, w, v, ht, false)
}

// SAFETY: caller guarantees `a` and `b` point to valid 8-bit `YV12_BUFFER_CONFIG`
// buffers with matching UV crop dimensions.
pub unsafe extern "C-unwind" fn aom_get_u_sse(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
) -> i64 {
    C::fsse(&V::new(a), &V::new(b), 1, false)
}

// SAFETY: caller guarantees `a` and `b` point to valid 8-bit `YV12_BUFFER_CONFIG`
// buffers whose V planes cover `[h..h+w] x [v..v+ht]`.
pub unsafe extern "C-unwind" fn aom_get_v_sse_part(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
    h: i32,
    w: i32,
    v: i32,
    ht: i32,
) -> i64 {
    C::psse(&V::new(a), &V::new(b), 2, h, w, v, ht, false)
}

// SAFETY: caller guarantees `a` and `b` point to valid 8-bit `YV12_BUFFER_CONFIG`
// buffers with matching UV crop dimensions.
pub unsafe extern "C-unwind" fn aom_get_v_sse(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
) -> i64 {
    C::fsse(&V::new(a), &V::new(b), 2, false)
}

// SAFETY: caller guarantees `a` points to a valid high-bitdepth `YV12_BUFFER_CONFIG`
// whose Y plane covers `[h..h+w] x [v..v+ht]`.
pub unsafe extern "C-unwind" fn aom_highbd_get_y_var(
    a: *const YV12_BUFFER_CONFIG,
    h: i32,
    w: i32,
    v: i32,
    ht: i32,
) -> u64 {
    C::pvar(&V::new(a), 0, h, w, v, ht, true)
}

// SAFETY: caller guarantees `a` points to a valid high-bitdepth `YV12_BUFFER_CONFIG`
// whose U plane covers `[h..h+w] x [v..v+ht]`.
pub unsafe extern "C-unwind" fn aom_highbd_get_u_var(
    a: *const YV12_BUFFER_CONFIG,
    h: i32,
    w: i32,
    v: i32,
    ht: i32,
) -> u64 {
    C::pvar(&V::new(a), 1, h, w, v, ht, true)
}

// SAFETY: caller guarantees `a` points to a valid high-bitdepth `YV12_BUFFER_CONFIG`
// whose V plane covers `[h..h+w] x [v..v+ht]`.
pub unsafe extern "C-unwind" fn aom_highbd_get_v_var(
    a: *const YV12_BUFFER_CONFIG,
    h: i32,
    w: i32,
    v: i32,
    ht: i32,
) -> u64 {
    C::pvar(&V::new(a), 2, h, w, v, ht, true)
}

// SAFETY: caller guarantees `a` and `b` point to valid high-bitdepth
// `YV12_BUFFER_CONFIG` buffers whose Y planes cover `[h..h+w] x [v..v+ht]`.
pub unsafe extern "C-unwind" fn aom_highbd_get_y_sse_part(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
    h: i32,
    w: i32,
    v: i32,
    ht: i32,
) -> i64 {
    C::psse(&V::new(a), &V::new(b), 0, h, w, v, ht, true)
}

// SAFETY: caller guarantees `a` and `b` point to valid high-bitdepth
// `YV12_BUFFER_CONFIG` buffers with matching Y crop dimensions.
pub unsafe extern "C-unwind" fn aom_highbd_get_y_sse(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
) -> i64 {
    C::fsse(&V::new(a), &V::new(b), 0, true)
}

// SAFETY: caller guarantees `a` and `b` point to valid high-bitdepth
// `YV12_BUFFER_CONFIG` buffers whose U planes cover `[h..h+w] x [v..v+ht]`.
pub unsafe extern "C-unwind" fn aom_highbd_get_u_sse_part(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
    h: i32,
    w: i32,
    v: i32,
    ht: i32,
) -> i64 {
    C::psse(&V::new(a), &V::new(b), 1, h, w, v, ht, true)
}

// SAFETY: caller guarantees `a` and `b` point to valid high-bitdepth
// `YV12_BUFFER_CONFIG` buffers with matching UV crop dimensions.
pub unsafe extern "C-unwind" fn aom_highbd_get_u_sse(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
) -> i64 {
    C::fsse(&V::new(a), &V::new(b), 1, true)
}

// SAFETY: caller guarantees `a` and `b` point to valid high-bitdepth
// `YV12_BUFFER_CONFIG` buffers whose V planes cover `[h..h+w] x [v..v+ht]`.
pub unsafe extern "C-unwind" fn aom_highbd_get_v_sse_part(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
    h: i32,
    w: i32,
    v: i32,
    ht: i32,
) -> i64 {
    C::psse(&V::new(a), &V::new(b), 2, h, w, v, ht, true)
}

// SAFETY: caller guarantees `a` and `b` point to valid high-bitdepth
// `YV12_BUFFER_CONFIG` buffers with matching UV crop dimensions.
pub unsafe extern "C-unwind" fn aom_highbd_get_v_sse(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
) -> i64 {
    C::fsse(&V::new(a), &V::new(b), 2, true)
}

// SAFETY: caller guarantees `a` and `b` point to valid `YV12_BUFFER_CONFIG`
// buffers with matching crop dimensions for `p` (`0..=2`), and highbd flags
// set when `hbd != 0`.
pub unsafe extern "C-unwind" fn aom_get_sse_plane(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
    p: i32,
    hbd: i32,
) -> i64 {
    C::sse_plane(&V::new(a), &V::new(b), p, hbd != 0)
}

// SAFETY: caller guarantees `a` and `b` point to valid `YV12_BUFFER_CONFIG`
// buffers with matching Y and UV crop dimensions and readable planes, and
// `psnr` is valid for writes (it may point to uninitialized `PSNR_STATS`).
pub unsafe extern "C-unwind" fn aom_calc_highbd_psnr(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
    psnr: *mut PSNR_STATS,
    bd: u32,
    ibd: u32,
) {
    C::calc_hbd(&V::new(a), &V::new(b), &mut P::new(psnr), bd, ibd);
}

// SAFETY: caller guarantees `a` and `b` point to valid 8-bit `YV12_BUFFER_CONFIG`
// buffers with matching Y and UV crop dimensions and readable planes, and
// `psnr` is valid for writes (it may point to uninitialized `PSNR_STATS`).
pub unsafe extern "C-unwind" fn aom_calc_psnr(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
    psnr: *mut PSNR_STATS,
) {
    C::calc_lbd(&V::new(a), &V::new(b), &mut P::new(psnr));
}

#[cfg(test)]
mod tests {
    use core::mem::MaybeUninit;

    use super::*;
    use crate::aom_dsp::aom_dsp_rtcd::aom_dsp_rtcd;

    #[test]
    fn calc_psnr_handles_uninitialized_output_and_non_multiple_of_16_dims() {
        aom_dsp_rtcd();

        let (w, h) = (19usize, 17usize);
        let (uw, uh) = (10usize, 9usize);
        let mut ay = vec![100u8; w * h];
        let mut by = vec![102u8; w * h];
        let mut au = vec![128u8; uw * uh];
        let mut bu = vec![128u8; uw * uh];
        let mut av = vec![64u8; uw * uh];
        let mut bv = vec![65u8; uw * uh];

        let mut cfg_a: YV12_BUFFER_CONFIG = unsafe { core::mem::zeroed() };
        let mut cfg_b: YV12_BUFFER_CONFIG = unsafe { core::mem::zeroed() };
        cfg_a.c2rust_unnamed_1.c2rust_unnamed.y_crop_width = w as i32;
        cfg_a.c2rust_unnamed_2.c2rust_unnamed.y_crop_height = h as i32;
        cfg_a.c2rust_unnamed_1.c2rust_unnamed.uv_crop_width = uw as i32;
        cfg_a.c2rust_unnamed_2.c2rust_unnamed.uv_crop_height = uh as i32;
        cfg_a.c2rust_unnamed_3.c2rust_unnamed.y_stride = w as i32;
        cfg_a.c2rust_unnamed_3.c2rust_unnamed.uv_stride = uw as i32;
        cfg_a.c2rust_unnamed_4.buffers = [ay.as_mut_ptr(), au.as_mut_ptr(), av.as_mut_ptr()];

        cfg_b.c2rust_unnamed_1.c2rust_unnamed.y_crop_width = w as i32;
        cfg_b.c2rust_unnamed_2.c2rust_unnamed.y_crop_height = h as i32;
        cfg_b.c2rust_unnamed_1.c2rust_unnamed.uv_crop_width = uw as i32;
        cfg_b.c2rust_unnamed_2.c2rust_unnamed.uv_crop_height = uh as i32;
        cfg_b.c2rust_unnamed_3.c2rust_unnamed.y_stride = w as i32;
        cfg_b.c2rust_unnamed_3.c2rust_unnamed.uv_stride = uw as i32;
        cfg_b.c2rust_unnamed_4.buffers = [by.as_mut_ptr(), bu.as_mut_ptr(), bv.as_mut_ptr()];

        let mut out = MaybeUninit::<PSNR_STATS>::uninit();
        unsafe { aom_calc_psnr(&cfg_a, &cfg_b, out.as_mut_ptr()) };

        let (sse, samples) = unsafe {
            let p = out.as_ptr();
            ((*p).sse, (*p).samples)
        };
        assert_eq!(sse[1], (w * h * 4) as u64);
        assert_eq!(sse[2], 0);
        assert_eq!(sse[3], (uw * uh) as u64);
        assert_eq!(sse[0], sse[1] + sse[2] + sse[3]);
        assert_eq!(
            samples,
            [
                (w * h + 2 * uw * uh) as u32,
                (w * h) as u32,
                (uw * uh) as u32,
                (uw * uh) as u32
            ]
        );
    }

    #[test]
    fn plane_offset_widens_to_isize_without_i32_overflow() {
        assert_eq!(
            core_impl::plane_offset(22904, 93760, 4608),
            2_147_483_648isize
        );
        assert_eq!(
            core_impl::plane_offset(22904, -93760, 4608),
            -2_147_474_432isize
        );
    }

    #[test]
    #[should_panic]
    fn yuv_buf_view_rejects_null_ptr() {
        let _ = unsafe { env::YuvBufView::new(core::ptr::null()) };
    }

    #[test]
    #[should_panic]
    fn yuv_buf_view_rejects_oob_rect() {
        let mut y = [0u8; 16];
        let mut cfg: YV12_BUFFER_CONFIG = unsafe { core::mem::zeroed() };
        cfg.c2rust_unnamed_1.c2rust_unnamed.y_crop_width = 4;
        cfg.c2rust_unnamed_2.c2rust_unnamed.y_crop_height = 4;
        cfg.c2rust_unnamed_3.c2rust_unnamed.y_stride = 4;
        cfg.c2rust_unnamed_4.buffers =
            [y.as_mut_ptr(), core::ptr::null_mut(), core::ptr::null_mut()];
        let v = unsafe { env::YuvBufView::new(&cfg) };
        let _ = v.sse_op(&v, 0, 1, 0, 4, 4, false, 0, false);
    }

    #[test]
    #[should_panic]
    fn yuv_buf_view_rejects_hbd_mismatch() {
        let mut y = [0u8; 16];
        let mut cfg: YV12_BUFFER_CONFIG = unsafe { core::mem::zeroed() };
        cfg.c2rust_unnamed_1.c2rust_unnamed.y_crop_width = 4;
        cfg.c2rust_unnamed_2.c2rust_unnamed.y_crop_height = 4;
        cfg.c2rust_unnamed_3.c2rust_unnamed.y_stride = 4;
        cfg.c2rust_unnamed_4.buffers =
            [y.as_mut_ptr(), core::ptr::null_mut(), core::ptr::null_mut()];
        let v = unsafe { env::YuvBufView::new(&cfg) };
        let _ = v.sse_op(&v, 0, 0, 0, 4, 4, true, 0, false);
    }

    #[test]
    #[should_panic]
    fn psnr_out_rejects_null_ptr() {
        let _ = unsafe { env::PsnrOut::new(core::ptr::null_mut()) };
    }
}
