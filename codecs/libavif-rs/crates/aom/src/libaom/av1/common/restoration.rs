/*
 * Copyright (c) 2016, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 *
 */

// Ported from upstream/aom/av1/common/restoration.c.

use core::mem::MaybeUninit;

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::aom_dsp_common::clip_pixel_highbd;
use crate::aom_mem::aom_mem::{aom_free, aom_memalign};
use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::av1::common::alloccommon::av1_alloc_restoration_buffers;
use crate::av1::common::av1_rtcd::{
    av1_apply_selfguided_restoration, av1_highbd_wiener_convolve_add_src,
    av1_wiener_convolve_add_src,
};
use crate::av1::common::common_data::{mi_size_high, mi_size_wide};
use crate::av1::common::resize::av1_superres_scaled;
use crate::platform::c_assert;
use crate::types::*;

pub type stripe_filter_fun = Option<
    unsafe extern "C-unwind" fn(
        *const RestorationUnitInfo,
        i32,
        i32,
        i32,
        *const u8,
        i32,
        *mut u8,
        i32,
        *mut i32,
        i32,
        *mut aom_internal_error_info,
    ) -> (),
>;

pub type copy_fun = Option<
    unsafe extern "C-unwind" fn(
        *const YV12_BUFFER_CONFIG,
        *mut YV12_BUFFER_CONFIG,
        i32,
        i32,
        i32,
        i32,
    ) -> (),
>;

#[inline(always)]
fn convert_to_byteptr(x: *const u16) -> *mut u8 {
    ((x as usize) >> 1) as *mut u8
}

#[inline]
fn get_conv_params_wiener(bd: i32) -> WienerConvolveParams {
    let mut conv_params = WienerConvolveParams {
        round_0: WIENER_ROUND0_BITS,
        round_1: 2 * FILTER_BITS - WIENER_ROUND0_BITS,
    };
    let intbufrange = bd + FILTER_BITS - conv_params.round_0 + 2;
    c_assert!(
        !(bd < 12) || intbufrange <= 16,
        c"IMPLIES(bd < 12, intbufrange <= 16)",
        c"upstream/aom/av1/common/convolve.h",
        112,
        c"get_conv_params_wiener"
    );
    if intbufrange > 16 {
        conv_params.round_0 += intbufrange - 16;
        conv_params.round_1 -= intbufrange - 16;
    }
    conv_params
}

pub static av1_sgr_params: [sgr_params_type; 16] = [
    sgr_params_type {
        r: [2, 1],
        s: [140, 3236],
    },
    sgr_params_type {
        r: [2, 1],
        s: [112, 2158],
    },
    sgr_params_type {
        r: [2, 1],
        s: [93, 1618],
    },
    sgr_params_type {
        r: [2, 1],
        s: [80, 1438],
    },
    sgr_params_type {
        r: [2, 1],
        s: [70, 1295],
    },
    sgr_params_type {
        r: [2, 1],
        s: [58, 1177],
    },
    sgr_params_type {
        r: [2, 1],
        s: [47, 1079],
    },
    sgr_params_type {
        r: [2, 1],
        s: [37, 996],
    },
    sgr_params_type {
        r: [2, 1],
        s: [30, 925],
    },
    sgr_params_type {
        r: [2, 1],
        s: [25, 863],
    },
    sgr_params_type {
        r: [0, 1],
        s: [-1, 2589],
    },
    sgr_params_type {
        r: [0, 1],
        s: [-1, 1618],
    },
    sgr_params_type {
        r: [0, 1],
        s: [-1, 1177],
    },
    sgr_params_type {
        r: [0, 1],
        s: [-1, 925],
    },
    sgr_params_type {
        r: [2, 0],
        s: [56, -1],
    },
    sgr_params_type {
        r: [2, 0],
        s: [22, -1],
    },
];

pub static av1_x_by_xplus1: [i32; 256] = [
    1, 128, 171, 192, 205, 213, 219, 224, 228, 230, 233, 235, 236, 238, 239, 240, 241, 242, 243,
    243, 244, 244, 245, 245, 246, 246, 247, 247, 247, 247, 248, 248, 248, 248, 249, 249, 249, 249,
    249, 250, 250, 250, 250, 250, 250, 250, 251, 251, 251, 251, 251, 251, 251, 251, 251, 251, 252,
    252, 252, 252, 252, 252, 252, 252, 252, 252, 252, 252, 252, 252, 252, 252, 252, 253, 253, 253,
    253, 253, 253, 253, 253, 253, 253, 253, 253, 253, 253, 253, 253, 253, 253, 253, 253, 253, 253,
    253, 253, 253, 253, 253, 253, 253, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254,
    254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254,
    254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254,
    254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 256,
];

pub static av1_one_by_x: [i32; 25] = [
    4096, 2048, 1365, 1024, 819, 683, 585, 512, 455, 410, 372, 341, 315, 293, 273, 256, 241, 228,
    216, 205, 195, 186, 178, 171, 164,
];

#[inline]
fn upsampled_plane_size(
    superres_upscaled_width: i32,
    height: i32,
    subsampling_x: i32,
    subsampling_y: i32,
    is_uv: i32,
) -> (i32, i32) {
    let ss_x = i32::from(is_uv != 0 && subsampling_x != 0);
    let ss_y = i32::from(is_uv != 0 && subsampling_y != 0);
    let plane_w = (superres_upscaled_width + ((1 << ss_x) >> 1)) >> ss_x;
    let plane_h = (height + ((1 << ss_y) >> 1)) >> ss_y;
    (plane_w, plane_h)
}

#[inline]
fn upsampled_plane_cm(cm: &AV1_COMMON, s: &SequenceHeader, is_uv: i32) -> (i32, i32) {
    upsampled_plane_size(
        cm.superres_upscaled_width,
        cm.height,
        s.subsampling_x,
        s.subsampling_y,
        is_uv,
    )
}

// SAFETY: caller guarantees `cm` and `(*cm).seq_params` are valid for reading,
// and `plane_w` and `plane_h` are valid writable `i32` pointers.
pub unsafe extern "C-unwind" fn av1_get_upsampled_plane_size(
    cm: *const AV1_COMMON,
    is_uv: i32,
    pw: *mut i32,
    ph: *mut i32,
) {
    let (w, h) = upsampled_plane_cm(&*cm, &*(*cm).seq_params, is_uv);
    (pw.write(w), ph.write(h));
}

pub extern "C-unwind" fn av1_lr_count_units(unit_size: i32, plane_size: i32) -> i32 {
    ((plane_size + (unit_size >> 1)) / unit_size).max(1)
}

fn check_alloc_setjmp(setjmp: i32) {
    c_assert!(
        setjmp != 0,
        c"((cm)->error)->setjmp",
        c"upstream/aom/av1/common/restoration.c",
        83,
        c"av1_alloc_restoration_struct"
    );
}

fn alloc_restoration_struct_prep(
    rsi: &mut RestorationInfo,
    pw: i32,
    ph: i32,
    setjmp: i32,
) -> (
    *mut core::ffi::c_void,
    usize,
    *const core::ffi::c_char,
    *const core::ffi::c_char,
) {
    let (hu, vu) = (
        av1_lr_count_units(rsi.restoration_unit_size, pw),
        av1_lr_count_units(rsi.restoration_unit_size, ph),
    );
    (rsi.num_rest_units, rsi.horz_units, rsi.vert_units) = (hu * vu, hu, vu);
    let old = rsi.unit_info.cast();
    rsi.unit_info = core::ptr::null_mut();
    check_alloc_setjmp(setjmp);
    let bytes = core::mem::size_of::<RestorationUnitInfo>().wrapping_mul((hu * vu) as usize);
    let f = c"upstream/aom/av1/common/restoration.c".as_ptr();
    let m = if cfg!(debug_assertions) {
        c"Failed to allocate rsi->unit_info at %s:%d"
    } else {
        c"Failed to allocate rsi->unit_info"
    }
    .as_ptr();
    (old, bytes, m, f)
}

// SAFETY: caller guarantees `cm` (with `seq_params` and `error` with `setjmp`)
// and `rsi` are valid pointers.
pub unsafe extern "C-unwind" fn av1_alloc_restoration_struct(
    cm: *mut AV1_COMMON,
    rsi: *mut RestorationInfo,
    is_uv: i32,
) {
    let (mut pw, mut ph, err) = (0, 0, (*cm).error);
    av1_get_upsampled_plane_size(cm, is_uv, &raw mut pw, &raw mut ph);
    let (old, n, m, f) = alloc_restoration_struct_prep(&mut *rsi, pw, ph, (*err).setjmp);
    aom_free(old);
    (*rsi).unit_info = aom_memalign(16, n).cast();
    if (*rsi).unit_info.is_null() {
        aom_internal_error(err, AOM_CODEC_MEM_ERROR, m, f, 83);
    }
}

// SAFETY: caller guarantees `rst_info` points to a valid `RestorationInfo`
// whose `unit_info` was allocated by `aom_memalign` or is null.
pub unsafe extern "C-unwind" fn av1_free_restoration_struct(rst_info: *mut RestorationInfo) {
    aom_free((*rst_info).unit_info as *mut core::ffi::c_void);
    (*rst_info).unit_info = core::ptr::null_mut();
}

pub extern "C-unwind" fn av1_loop_restoration_precal() {}

#[inline]
fn copy_slice_to_uninit<T: Copy>(src: &[T], dst: &mut [MaybeUninit<T>]) {
    for (d, &s) in dst.iter_mut().zip(src) {
        d.write(s);
    }
}

#[inline]
fn fill_uninit<T: Copy>(dst: &mut [MaybeUninit<T>], val: T) {
    dst.fill(MaybeUninit::new(val));
}

mod raw_rst {
    use core::marker::PhantomData;
    use core::mem::MaybeUninit;

    use crate::aom::aom_codec::aom_internal_error;
    use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
    use crate::aom_scale::generic::yv12extend::{
        aom_yv12_partial_coloc_copy_u_c, aom_yv12_partial_coloc_copy_v_c,
        aom_yv12_partial_coloc_copy_y_c,
    };
    use crate::av1::common::av1_common_int::av1_num_planes;
    use crate::av1::common::resize::av1_superres_scaled;
    use crate::types::*;

    use super::{
        av1_extend_frame, convert_to_byteptr, copy_fun, filter_frame_on_unit,
        foreach_rest_unit_in_row_safe,
    };

    #[derive(Clone, Copy)]
    pub(super) struct RowSpan {
        pub(super) s: isize,
        pub(super) y0: isize,
        pub(super) y1: isize,
        pub(super) x0: isize,
        pub(super) x1: isize,
    }

    #[inline]
    pub(super) fn rspan(s: isize, y0: isize, y1: isize, x0: isize, x1: isize) -> RowSpan {
        RowSpan { s, y0, y1, x0, x1 }
    }

    pub(super) struct SrcRows<'a, T> {
        ptr: *const T,
        sp: RowSpan,
        _marker: PhantomData<&'a [T]>,
    }

    pub(super) struct MutRows<'a, T> {
        src: SrcRows<'a, T>,
        ptr: *mut T,
        _marker: PhantomData<&'a mut [T]>,
    }

    pub(super) trait RstBufPixel: Copy {
        const IS_HIGHBD: bool;
        fn decode_mut(p: *mut u8) -> *mut Self;
        fn decode_const(p: *const u8) -> *const Self;
        fn save_slot(slot: &mut [u16; 392], src: &[Self]);
        fn load_slot(slot: &[u16; 392], dst: &mut [MaybeUninit<Self>]);
    }

    impl RstBufPixel for u8 {
        const IS_HIGHBD: bool = false;
        #[inline]
        fn decode_mut(p: *mut u8) -> *mut Self {
            p
        }
        #[inline]
        fn decode_const(p: *const u8) -> *const Self {
            p
        }
        #[inline]
        fn save_slot(slot: &mut [u16; 392], src: &[Self]) {
            assert!(src.len() <= 392 * 2);
            let mut pairs = src.chunks_exact(2);
            for (d, c) in slot.iter_mut().zip(&mut pairs) {
                *d = u16::from_ne_bytes([c[0], c[1]]);
            }
            if let Some(&b) = pairs.remainder().first() {
                let idx = src.len() / 2;
                let mut cur = slot[idx].to_ne_bytes();
                cur[0] = b;
                slot[idx] = u16::from_ne_bytes(cur);
            }
        }
        #[inline]
        fn load_slot(slot: &[u16; 392], dst: &mut [MaybeUninit<Self>]) {
            let n = dst.len();
            assert!(n <= 392 * 2);
            let mut pairs = dst.chunks_exact_mut(2);
            for (&s, c) in slot.iter().zip(&mut pairs) {
                let b = s.to_ne_bytes();
                c[0].write(b[0]);
                c[1].write(b[1]);
            }
            if let Some(d) = pairs.into_remainder().first_mut() {
                d.write(slot[n / 2].to_ne_bytes()[0]);
            }
        }
    }

    impl RstBufPixel for u16 {
        const IS_HIGHBD: bool = true;
        #[inline]
        fn decode_mut(p: *mut u8) -> *mut Self {
            CONVERT_TO_SHORTPTR(p)
        }
        #[inline]
        fn decode_const(p: *const u8) -> *const Self {
            p.cast::<u16>()
        }
        #[inline]
        fn save_slot(slot: &mut [u16; 392], src: &[Self]) {
            slot[..src.len()].copy_from_slice(src);
        }
        #[inline]
        fn load_slot(slot: &[u16; 392], dst: &mut [MaybeUninit<Self>]) {
            let n = dst.len();
            for (d, &s) in dst.iter_mut().zip(&slot[..n]) {
                d.write(s);
            }
        }
    }

    pub(super) enum LineCopy<'a, T> {
        Save(&'a [T]),
        Load(&'a mut [MaybeUninit<T>]),
    }

    pub(super) struct LineBufSave<'a, T> {
        rlbs: &'a mut RestorationLineBuffers,
        _marker: PhantomData<fn() -> T>,
    }

    struct UnitDims {
        lim: RestorationTileLimits,
        plane_h: i32,
        stride: i32,
        dst_stride: i32,
        highbd: bool,
        bstr: isize,
        /// Samples in each stripe boundary buffer.
        rsb_len: isize,
        ab_ptr: *const u8,
        bl_ptr: *const u8,
    }

    pub(super) struct UnitStripeEnv {
        d: UnitDims,
        rui: *const RestorationUnitInfo,
        rlbs: *mut RestorationLineBuffers,
        data8: *mut u8,
        dst8: *mut u8,
        tmpbuf: *mut i32,
        error_info: *mut aom_internal_error_info,
    }

    struct FrameMeta {
        frame_cw: [i32; 2],
        frame_ch: [i32; 2],
        frame_st: [i32; 2],
        frame_border: i32,
        frame_ss_x: i32,
        frame_ss_y: i32,
        frame_hbd: bool,
        up_plane_w: [i32; 2],
    }

    pub(super) struct FrameEnv {
        frame: *mut YV12_BUFFER_CONFIG,
        cm: *mut AV1_COMMON,
        lr_ctxt: *mut AV1LrStruct,
        m: FrameMeta,
    }

    pub(super) enum StripeCall<'a> {
        Wiener8 {
            row_off: isize,
            col: i32,
            w: i32,
            h: i32,
            cp: &'a WienerConvolveParams,
        },
        WienerHbd {
            row_off: isize,
            col: i32,
            w: i32,
            h: i32,
            cp: &'a WienerConvolveParams,
            bd: i32,
        },
        Sgr {
            row_off: isize,
            col: i32,
            w: i32,
            h: i32,
            bd: i32,
        },
        CopyNone {
            w: i32,
            h: i32,
        },
    }

    impl<'a, T: Copy> SrcRows<'a, T> {
        // SAFETY: caller guarantees `ptr` is aligned for `T` and readable on rows
        // `sp.y0..sp.y1` across columns `sp.x0..sp.x1` at element stride `sp.s`.
        #[inline]
        pub(super) unsafe fn new(ptr: *const T, sp: RowSpan) -> Self {
            Self {
                ptr,
                sp,
                _marker: PhantomData,
            }
        }

        #[inline]
        pub(super) fn row(&self, y: isize, col: isize, len: usize) -> &'a [T] {
            let len_i = isize::try_from(len).expect("len overflow");
            let col_end = col.checked_add(len_i).expect("col overflow");
            let sp = self.sp;
            assert!(y >= sp.y0 && y < sp.y1 && col >= sp.x0 && col_end <= sp.x1);
            // SAFETY: `len` fits in `isize`, `col + len` does not overflow, and `(y, col..col+len)`
            // lies within `[sp.y0..sp.y1) x [sp.x0..sp.x1)` established by `SrcRows::new`.
            unsafe { core::slice::from_raw_parts(self.ptr.offset(y * sp.s + col), len) }
        }
    }

    impl<'a, T: Copy> MutRows<'a, T> {
        // SAFETY: caller guarantees `ptr` is aligned for `T` and exclusively accessible on rows
        // `sp.y0..sp.y1` across columns `sp.x0..sp.x1` at element stride `sp.s`.
        #[inline]
        pub(super) unsafe fn new(ptr: *mut T, sp: RowSpan) -> Self {
            Self {
                src: SrcRows::new(ptr, sp),
                ptr,
                _marker: PhantomData,
            }
        }

        #[inline]
        pub(super) fn row_read(&self, y: isize, col: isize, len: usize) -> &[T] {
            self.src.row(y, col, len)
        }

        #[inline]
        pub(super) fn row_uninit_mut(
            &mut self,
            y: isize,
            col: isize,
            len: usize,
        ) -> &mut [MaybeUninit<T>] {
            let len_i = isize::try_from(len).expect("len overflow");
            let col_end = col.checked_add(len_i).expect("col overflow");
            let sp = self.src.sp;
            assert!(y >= sp.y0 && y < sp.y1 && col >= sp.x0 && col_end <= sp.x1);
            let p = self.ptr.wrapping_offset(y * sp.s + col).cast();
            // SAFETY: `len` fits in `isize`, `col + len` does not overflow, and `(y, col..col+len)`
            // is exclusively writable within `[sp.y0..sp.y1) x [sp.x0..sp.x1)` per `MutRows::new`.
            unsafe { core::slice::from_raw_parts_mut(p, len) }
        }
    }

    impl<'a, T: RstBufPixel> LineBufSave<'a, T> {
        #[inline]
        pub(super) fn from_ref(rlbs: &'a mut RestorationLineBuffers) -> Self {
            Self {
                rlbs,
                _marker: PhantomData,
            }
        }

        #[inline]
        pub(super) fn copy_slot(&mut self, is_above: bool, idx: usize, op: LineCopy<'_, T>) {
            let slot = if is_above {
                &mut self.rlbs.tmp_save_above[idx]
            } else {
                &mut self.rlbs.tmp_save_below[idx]
            };
            match op {
                LineCopy::Save(s) => T::save_slot(slot, s),
                LineCopy::Load(d) => T::load_slot(slot, d),
            }
        }
    }

    impl UnitStripeEnv {
        fn build_dims(
            lim: RestorationTileLimits,
            plane_h: i32,
            stride: i32,
            dst_stride: i32,
            highbd: bool,
            r: Option<&RestorationStripeBoundaries>,
        ) -> UnitDims {
            let (bstr, rsb_len, ab_ptr, bl_ptr) = match r {
                None => (0, 0, core::ptr::null(), core::ptr::null()),
                Some(r) => (
                    r.stripe_boundary_stride as isize,
                    r.stripe_boundary_size as isize / if highbd { 2 } else { 1 },
                    r.stripe_boundary_above.cast_const(),
                    r.stripe_boundary_below.cast_const(),
                ),
            };
            UnitDims {
                lim,
                plane_h,
                stride,
                dst_stride,
                highbd,
                bstr,
                rsb_len,
                ab_ptr,
                bl_ptr,
            }
        }

        // SAFETY: caller guarantees all non-null pointers satisfy `av1_loop_restoration_filter_unit`
        // preconditions for `lim` within `plane_h`, and `rlbs`/`tmpbuf` and the destination unit
        // region are exclusively owned by this thread.
        #[inline]
        #[allow(clippy::too_many_arguments)]
        pub(super) unsafe fn new(
            lim: RestorationTileLimits,
            ph: i32,
            rui: *const RestorationUnitInfo,
            rsb: *const RestorationStripeBoundaries,
            rlbs: *mut RestorationLineBuffers,
            data8: *mut u8,
            st: i32,
            dst8: *mut u8,
            ds: i32,
            tmpbuf: *mut i32,
            error_info: *mut aom_internal_error_info,
            hbd: bool,
        ) -> Self {
            let d = Self::build_dims(lim, ph, st, ds, hbd, (!rsb.is_null()).then(|| &*rsb));
            Self {
                d,
                rui,
                rlbs,
                data8,
                dst8,
                tmpbuf,
                error_info,
            }
        }

        #[inline]
        pub(super) fn copy_none(&mut self, w: i32, h: i32) {
            self.run_stripe(StripeCall::CopyNone { w, h });
        }

        #[inline]
        pub(super) fn run_stripe(&mut self, call: StripeCall<'_>) {
            let ud = &self.d;
            let (ss, ds, hbd) = (ud.stride as isize, ud.dst_stride as isize, ud.highbd);
            let (unit_w, unit_h) = (ud.lim.h_end - ud.lim.h_start, ud.lim.v_end - ud.lim.v_start);
            assert!(!self.data8.is_null() && !self.dst8.is_null());
            if !matches!(call, StripeCall::CopyNone { .. }) {
                assert!(!self.rui.is_null());
            }
            let (row_off, col) = match call {
                StripeCall::CopyNone { w, h } => {
                    assert!(
                        w >= 0
                            && h >= 0
                            && w <= unit_w
                            && h <= unit_h
                            && ud.lim.v_start >= 0
                            && i64::from(ud.lim.v_start) + i64::from(h) <= i64::from(ud.plane_h)
                    );
                    (0isize, 0isize)
                }
                StripeCall::Wiener8 {
                    row_off, col, w, h, ..
                } => {
                    let row_off_i32 = i32::try_from(row_off).expect("row_off overflow");
                    let row_end = i64::from(row_off_i32) + i64::from(h);
                    assert!(
                        !hbd && row_off_i32 >= 0
                            && h >= 0
                            && row_end <= i64::from(unit_h)
                            && i64::from(ud.lim.v_start) + row_end <= i64::from(ud.plane_h)
                            && col >= 0
                            && w >= 0
                            && (w == 0
                                || (col < unit_w
                                    && i64::from(w)
                                        <= ((i64::from(unit_w) - i64::from(col) + 15) & !15)))
                            && w <= RESTORATION_PROC_UNIT_SIZE
                    );
                    (row_off, col as isize)
                }
                StripeCall::WienerHbd {
                    row_off,
                    col,
                    w,
                    h,
                    bd,
                    ..
                } => {
                    let row_off_i32 = i32::try_from(row_off).expect("row_off overflow");
                    let row_end = i64::from(row_off_i32) + i64::from(h);
                    assert!(
                        hbd && (8..=12).contains(&bd)
                            && row_off_i32 >= 0
                            && h >= 0
                            && row_end <= i64::from(unit_h)
                            && i64::from(ud.lim.v_start) + row_end <= i64::from(ud.plane_h)
                            && col >= 0
                            && w >= 0
                            && (w == 0
                                || (col < unit_w
                                    && i64::from(w)
                                        <= ((i64::from(unit_w) - i64::from(col) + 15) & !15)))
                            && w <= RESTORATION_PROC_UNIT_SIZE
                    );
                    (row_off, col as isize)
                }
                StripeCall::Sgr {
                    row_off,
                    col,
                    w,
                    h,
                    bd,
                } => {
                    let row_off_i32 = i32::try_from(row_off).expect("row_off overflow");
                    let row_end = i64::from(row_off_i32) + i64::from(h);
                    assert!(
                        !self.tmpbuf.is_null()
                            && (if hbd { (8..=12).contains(&bd) } else { bd == 8 })
                            && row_off_i32 >= 0
                            && h >= 0
                            && row_end <= i64::from(unit_h)
                            && i64::from(ud.lim.v_start) + row_end <= i64::from(ud.plane_h)
                            && col >= 0
                            && w >= 0
                            && i64::from(col) + i64::from(w) <= i64::from(unit_w)
                            && i64::from(w) * i64::from(h) <= i64::from(RESTORATION_UNITPELS_MAX)
                    );
                    (row_off, col as isize)
                }
            };
            let tl_src = ud.lim.v_start as isize * ss + ud.lim.h_start as isize;
            let tl_dst = ud.lim.v_start as isize * ds + ud.lim.h_start as isize;
            let (so, doff) = (tl_src + row_off * ss + col, tl_dst + row_off * ds + col);
            let (s_ptr, d_ptr) = if hbd {
                (
                    convert_to_byteptr(CONVERT_TO_SHORTPTR(self.data8).wrapping_offset(so)),
                    convert_to_byteptr(CONVERT_TO_SHORTPTR(self.dst8).wrapping_offset(doff)),
                )
            } else {
                (
                    self.data8.wrapping_offset(so),
                    self.dst8.wrapping_offset(doff),
                )
            };
            let (s_c, rui, st, dt, tb, err) = (
                s_ptr.cast_const(),
                self.rui,
                ud.stride,
                ud.dst_stride,
                self.tmpbuf,
                self.error_info,
            );
            let msg = c"Error allocating buffer in av1_apply_selfguided_restoration".as_ptr();
            let hf = rui
                .wrapping_byte_add(
                    core::mem::offset_of!(RestorationUnitInfo, wiener_info)
                        + core::mem::offset_of!(WienerInfo, hfilter),
                )
                .cast::<i16>();
            let vf = rui
                .wrapping_byte_add(
                    core::mem::offset_of!(RestorationUnitInfo, wiener_info)
                        + core::mem::offset_of!(WienerInfo, vfilter),
                )
                .cast::<i16>();
            let xqd = rui
                .wrapping_byte_add(
                    core::mem::offset_of!(RestorationUnitInfo, sgrproj_info)
                        + core::mem::offset_of!(SgrprojInfo, xqd),
                )
                .cast::<i32>();
            let ep_p = rui
                .wrapping_byte_add(
                    core::mem::offset_of!(RestorationUnitInfo, sgrproj_info)
                        + core::mem::offset_of!(SgrprojInfo, ep),
                )
                .cast::<i32>();
            let (fw8, fwh, fsgr) = (
                (*super::av1_wiener_convolve_add_src).expect("non-null"),
                (*super::av1_highbd_wiener_convolve_add_src).expect("non-null"),
                (*super::av1_apply_selfguided_restoration).expect("non-null"),
            );
            let hbi = i32::from(hbd);
            let (s_u16, d_u16) = (
                CONVERT_TO_SHORTPTR(self.data8).wrapping_offset(tl_src),
                CONVERT_TO_SHORTPTR(self.dst8).wrapping_offset(tl_dst),
            );
            let (s_u8, d_u8) = (
                self.data8.wrapping_offset(tl_src),
                self.dst8.wrapping_offset(tl_dst),
            );
            let (cs, cd) = match call {
                StripeCall::CopyNone { w, h } => (
                    rspan(ss, 0, h as isize, 0, w as isize),
                    rspan(ds, 0, h as isize, 0, w as isize),
                ),
                _ => (rspan(0, 0, 0, 0, 0), rspan(0, 0, 0, 0, 0)),
            };
            let (mut cn16, mut cn8) = (None, None);
            use StripeCall::*;
            // SAFETY: required pointers, bit depth, and stripe geometry within `self.d.lim`/`plane_h`
            // were checked above; kernels come from closed RTCD statics and `rui` uses raw projections.
            unsafe {
                match call {
                    Wiener8 { w, h, cp, .. } => fw8(s_c, ss, d_ptr, ds, hf, 16, vf, 16, w, h, cp),
                    WienerHbd { w, h, cp, bd, .. } => {
                        fwh(s_c, ss, d_ptr, ds, hf, 16, vf, 16, w, h, cp, bd)
                    }
                    Sgr { w, h, bd, .. } => {
                        if fsgr(s_c, w, h, st, ep_p.read(), xqd, d_ptr, dt, tb, bd, hbi) != 0 {
                            aom_internal_error(err, AOM_CODEC_MEM_ERROR, msg);
                        }
                    }
                    CopyNone { w, h } if hbd => {
                        cn16 = Some((w, h, SrcRows::new(s_u16, cs), MutRows::new(d_u16, cd)))
                    }
                    CopyNone { w, h } => {
                        cn8 = Some((w, h, SrcRows::new(s_u8, cs), MutRows::new(d_u8, cd)))
                    }
                }
            }
            if let Some((w, h, s, mut d)) = cn16 {
                super::copy_rest_unit_safe(w, h, &s, &mut d);
            }
            if let Some((w, h, s, mut d)) = cn8 {
                super::copy_rest_unit_safe(w, h, &s, &mut d);
            }
        }

        #[inline]
        pub(super) fn with_boundary<T: RstBufPixel>(
            &mut self,
            lim: &RestorationTileLimits,
            h: i32,
            rsb_row: i32,
            f: impl FnOnce(
                &mut MutRows<'_, T>,
                &SrcRows<'_, T>,
                &SrcRows<'_, T>,
                &mut LineBufSave<'_, T>,
            ),
        ) {
            let ud = &self.d;
            assert!(
                T::IS_HIGHBD == ud.highbd
                    && !self.data8.is_null()
                    && !self.rlbs.is_null()
                    && lim.h_start == ud.lim.h_start
                    && lim.h_end == ud.lim.h_end
                    && lim.v_start >= ud.lim.v_start
                    && lim.v_end <= ud.lim.v_end
                    && lim.v_end <= ud.plane_h
                    && h >= 0
                    && i64::from(lim.v_start) + i64::from(h) <= i64::from(lim.v_end)
            );
            let (x0, lw) = (
                (lim.h_start - RESTORATION_EXTRA_HORZ) as isize,
                (lim.h_end - lim.h_start + 2 * RESTORATION_EXTRA_HORZ) as isize,
            );
            let (v0, ve) = (
                lim.v_start as isize,
                (i64::from(lim.v_start) + i64::from(h) + i64::from(RESTORATION_BORDER)) as isize,
            );
            let (bx, r0) = (lim.h_start as isize, rsb_row as isize);
            // The rows can be longer than the stride, see `STRIPE_BOUNDARY_PADDING`.
            let valid_rsb = r0 >= 0
                && bx >= 0
                && ud.bstr > 0
                && (r0 + 1)
                    .checked_mul(ud.bstr)
                    .and_then(|row| row.checked_add(bx + lw))
                    .is_some_and(|end| end <= ud.rsb_len);
            let (dp, rl) = (T::decode_mut(self.data8), self.rlbs);
            let dg: *const T = core::ptr::NonNull::dangling().as_ptr();
            let dsp = rspan(
                ud.stride as isize,
                v0 - RESTORATION_BORDER as isize,
                ve,
                x0,
                x0 + lw,
            );
            let rsb_sp = rspan(ud.bstr, r0, r0 + 2, bx, bx + lw);
            let zsp = rspan(0, 0, 0, 0, 0);
            let (ap, asp) = if !ud.ab_ptr.is_null() && valid_rsb {
                (T::decode_const(ud.ab_ptr), rsb_sp)
            } else {
                (dg, zsp)
            };
            let (bp, bsp) = if !ud.bl_ptr.is_null() && valid_rsb {
                (T::decode_const(ud.bl_ptr), rsb_sp)
            } else {
                (dg, zsp)
            };
            // SAFETY: `self` invariants and the bounds checks above guarantee `data8`, `rlbs`,
            // and any non-null `ab_ptr`/`bl_ptr` cover the requested stripe ranges.
            let (mut d, mut l, a, b) = unsafe {
                (
                    MutRows::new(dp, dsp),
                    LineBufSave::from_ref(&mut *rl),
                    SrcRows::new(ap, asp),
                    SrcRows::new(bp, bsp),
                )
            };
            f(&mut d, &a, &b, &mut l);
        }
    }

    pub(super) struct FrameSnap<'a> {
        pub(super) crop_w: [i32; 2],
        pub(super) crop_h: [i32; 2],
        pub(super) strides: [i32; 2],
        pub(super) rst_strides: [i32; 2],
        pub(super) frame_bufs: [*mut u8; 3],
        pub(super) rst_bufs: [*mut u8; 3],
        pub(super) seq: &'a SequenceHeader,
        pub(super) rst_info: &'a mut [RestorationInfo; 3],
        pub(super) lr_ctxt: Option<&'a mut AV1LrStruct>,
        pub(super) all_lossless: bool,
        pub(super) byte_alignment: i32,
        pub(super) superres_upscaled_width: i32,
        pub(super) height: i32,
        pub(super) num_planes: i32,
        pub(super) superres_scaled: bool,
    }

    pub(super) struct BoundarySaveArgs {
        pub(super) plane: i32,
        pub(super) row: i32,
        pub(super) is_above: bool,
        pub(super) is_deblock: bool,
        pub(super) hbd: bool,
        pub(super) sr: bool,
        pub(super) up_w: i32,
        pub(super) lines: i32,
        pub(super) sstr: i32,
        pub(super) bstr: i32,
        pub(super) boff: isize,
    }

    pub(super) enum FrameFfi {
        ReallocAndBind(i32, i32, i32, i32, i32, i32, usize),
        ExtendPlane(usize, i32, i32, i32, i32),
        RunRow(i32, i32, i32, i32, i32, i32, RestorationTileLimits),
        CopyPlane(usize, i32, i32),
        SaveBoundary(BoundarySaveArgs),
    }

    impl FrameEnv {
        fn build_meta(
            fr: Option<([i32; 2], [i32; 2], [i32; 2], i32, i32, i32, bool)>,
            cm_s: Option<(&AV1_COMMON, &SequenceHeader, bool)>,
        ) -> FrameMeta {
            let (frame_cw, frame_ch, frame_st, frame_border, fr_ss_x, fr_ss_y, frame_hbd) =
                fr.unwrap_or(([0; 2], [0; 2], [0; 2], 0, 0, 0, false));
            let (frame_ss_x, frame_ss_y, up_plane_w) = match cm_s {
                Some((c, sq, sr)) => {
                    let (ss_x, ss_y) =
                        (fr_ss_x.max(sq.subsampling_x), fr_ss_y.max(sq.subsampling_y));
                    let sw = c.superres_upscaled_width;
                    let up_w = if sr {
                        [sw, (sw + ss_x) >> ss_x]
                    } else {
                        frame_cw
                    };
                    (ss_x, ss_y, up_w)
                }
                None => (fr_ss_x, fr_ss_y, frame_cw),
            };
            FrameMeta {
                frame_cw,
                frame_ch,
                frame_st,
                frame_border,
                frame_ss_x,
                frame_ss_y,
                frame_hbd,
                up_plane_w,
            }
        }

        // SAFETY: caller guarantees `frame`, `cm`, and (when non-null) `lr_ctxt` are valid for
        // single-threaded frame-level loop restoration setup, filtering, or boundary saving.
        #[inline]
        pub(super) unsafe fn new(
            f: *mut YV12_BUFFER_CONFIG,
            c: *mut AV1_COMMON,
            lc: *mut AV1LrStruct,
        ) -> Self {
            let cs = (!c.is_null() && !(*c).seq_params.is_null())
                .then(|| (&*c, &*(*c).seq_params, av1_superres_scaled(c) != 0));
            let fm = (!f.is_null()).then(|| {
                let r = &*f;
                (
                    r.c2rust_unnamed_1.crop_widths,
                    r.c2rust_unnamed_2.crop_heights,
                    r.c2rust_unnamed_3.strides,
                    r.border,
                    r.subsampling_x,
                    r.subsampling_y,
                    (r.flags & YV12_FLAG_HIGHBITDEPTH) != 0,
                )
            });
            let m = Self::build_meta(fm, cs);
            Self {
                frame: f,
                cm: c,
                lr_ctxt: lc,
                m,
            }
        }

        #[inline]
        pub(super) fn with_snap<R>(&mut self, f: impl FnOnce(FrameSnap<'_>) -> R) -> R {
            assert!(!self.frame.is_null() && !self.cm.is_null());
            fn make<'a>(
                fr_g: ([i32; 2], [i32; 2], [i32; 2], [*mut u8; 3]),
                rst: ([i32; 2], [*mut u8; 3]),
                cm: &'a mut AV1_COMMON,
                seq: &'a SequenceHeader,
                lc: Option<&'a mut AV1LrStruct>,
                np: i32,
                sr: bool,
            ) -> FrameSnap<'a> {
                FrameSnap {
                    crop_w: fr_g.0,
                    crop_h: fr_g.1,
                    strides: fr_g.2,
                    rst_strides: rst.0,
                    frame_bufs: fr_g.3,
                    rst_bufs: rst.1,
                    seq,
                    rst_info: &mut cm.rst_info,
                    lr_ctxt: lc,
                    all_lossless: cm.features.all_lossless,
                    byte_alignment: cm.features.byte_alignment,
                    superres_upscaled_width: cm.superres_upscaled_width,
                    height: cm.height,
                    num_planes: np,
                    superres_scaled: sr,
                }
            }
            let (cm, fr, lc) = (self.cm, self.frame, self.lr_ctxt);
            // SAFETY: `!frame.is_null()` and `!cm.is_null()` were asserted above, `seq_params` is
            // checked non-null before borrowing, and `frame`, `cm`, `lr_ctxt` are valid
            // single-threaded pointers per `FrameEnv::new` with disjoint borrowed sub-structs.
            let snap = unsafe {
                assert!(!(*cm).seq_params.is_null());
                let (np, sr) = (av1_num_planes(cm), av1_superres_scaled(cm) != 0);
                let (sq, lcr) = (&*(*cm).seq_params, (!lc.is_null()).then(|| &mut *lc));
                let (rf, rc) = (&*fr, &mut *cm);
                let fg = (
                    rf.c2rust_unnamed_1.crop_widths,
                    rf.c2rust_unnamed_2.crop_heights,
                    rf.c2rust_unnamed_3.strides,
                    rf.c2rust_unnamed_4.buffers,
                );
                let rb = (
                    rc.rst_frame.c2rust_unnamed_3.strides,
                    rc.rst_frame.c2rust_unnamed_4.buffers,
                );
                make(fg, rb, rc, sq, lcr, np, sr)
            };
            f(snap)
        }

        pub(super) fn ffi(&mut self, op: FrameFfi) {
            let fm = &self.m;
            assert!(!self.frame.is_null() && !self.cm.is_null());
            match &op {
                FrameFfi::ReallocAndBind(w, h, .., np) => {
                    assert!(!self.lr_ctxt.is_null() && *w > 0 && *h > 0 && *np <= 3);
                }
                FrameFfi::ExtendPlane(p, w, h, st, hbd) => {
                    assert!(*p < 3);
                    let u = usize::from(*p > 0);
                    let (sub_x, sub_y) = if u > 0 {
                        (fm.frame_ss_x, fm.frame_ss_y)
                    } else {
                        (0, 0)
                    };
                    assert!(
                        (0..=1).contains(&sub_x)
                            && (0..=1).contains(&sub_y)
                            && fm.frame_border >= 0
                            && (fm.frame_border >> sub_x) >= RESTORATION_BORDER
                            && (fm.frame_border >> sub_y) >= RESTORATION_BORDER
                            && *w >= 0
                            && *h >= 0
                            && *w <= fm.frame_cw[u]
                            && *h <= fm.frame_ch[u]
                            && *st == fm.frame_st[u]
                            && (*hbd != 0) == fm.frame_hbd
                            && i64::from(*w) + 2 * i64::from(RESTORATION_BORDER) <= i64::from(*st)
                    );
                }
                FrameFfi::RunRow(rp, pw, r, us, _, vu, lim) => {
                    assert!(!self.lr_ctxt.is_null() && (0..3).contains(rp));
                    let u = usize::from(*rp > 0);
                    assert!(
                        *pw >= 0
                            && *pw <= fm.up_plane_w[u]
                            && *us > 0
                            && *r >= 0
                            && *r < *vu
                            && lim.v_start >= 0
                            && lim.v_start <= lim.v_end
                            && lim.v_end <= fm.frame_ch[u]
                    );
                }
                FrameFfi::CopyPlane(p, pw, ph) => {
                    assert!(!self.lr_ctxt.is_null() && *p < 3);
                    let u = usize::from(*p > 0);
                    assert!(*pw >= 0 && *ph >= 0 && *pw <= fm.frame_cw[u] && *ph <= fm.frame_ch[u]);
                }
                FrameFfi::SaveBoundary(a) => {
                    assert!((0..3).contains(&a.plane));
                    let u = usize::from(a.plane > 0);
                    assert!(
                        a.hbd == fm.frame_hbd
                            && a.sstr == fm.frame_st[u]
                            && a.row >= 0
                            && a.lines >= 0
                            && i64::from(a.row) + i64::from(a.lines.max(1))
                                <= i64::from(fm.frame_ch[u])
                            && a.up_w >= 0
                            && a.up_w <= fm.up_plane_w[u]
                            && (a.sr || a.up_w <= fm.frame_cw[u])
                    );
                }
            }
            static COPY_FUNS: [copy_fun; 3] = [
                Some(aom_yv12_partial_coloc_copy_y_c),
                Some(aom_yv12_partial_coloc_copy_u_c),
                Some(aom_yv12_partial_coloc_copy_v_c),
            ];
            let (fr, cm, lc) = (self.frame, self.cm, self.lr_ctxt);
            let rb = RESTORATION_BORDER;
            use core::ptr::null_mut as nm;
            let err_msg = c"Failed to allocate restoration dst buffer".as_ptr();
            use crate::aom_scale::generic::yv12config::aom_realloc_frame_buffer as rfb;
            use crate::av1::common::resize::av1_upscale_normative_rows as up_rows;
            use FrameFfi::*;
            let (bdr, mut post_bind) = (AOM_RESTORATION_FRAME_BORDER, 0usize);
            let (rb_a, rr_a, sb_a) = match &op {
                FrameFfi::ReallocAndBind(w, h, sx, sy, hb, al, np) => (
                    (*w, *h, *sx, *sy, *hb, *al, *np),
                    (0, 0, 0, 0, 0, 0),
                    (0usize, false, false, false, 0isize, 0, 0, 0, 0isize, 0),
                ),
                FrameFfi::RunRow(p, pw, r, us, hu, vu, _) => (
                    (0, 0, 0, 0, 0, 0, 0),
                    (*p, *pw, *r, *us, *hu, *vu),
                    (0, false, false, false, 0, 0, 0, 0, 0, 0),
                ),
                FrameFfi::SaveBoundary(a) => (
                    (0, 0, 0, 0, 0, 0, 0),
                    (0, 0, 0, 0, 0, 0),
                    (
                        a.plane as usize,
                        a.is_above,
                        a.is_deblock && a.sr,
                        a.hbd,
                        a.row as isize * a.sstr as isize,
                        a.sstr,
                        a.bstr,
                        a.plane,
                        a.boff,
                        a.lines,
                    ),
                ),
                _ => (
                    (0, 0, 0, 0, 0, 0, 0),
                    (0, 0, 0, 0, 0, 0),
                    (0, false, false, false, 0, 0, 0, 0, 0, 0),
                ),
            };
            let ((w, h, sx, sy, hb, al, n_pl), (rp, pw, r, us, hu, vu)) = (rb_a, rr_a);
            let (sp_u, ab, do_up, hbd, ro, sstr, bstr, pl, boff, lns) = sb_a;
            fn validate_copy_plane(d: (i32, i32, i32, i32), pw: i32, ph: i32) {
                assert!(pw <= d.0 && ph <= d.1 && pw <= d.2 && ph <= d.3);
            }
            fn validate_save_boundary(
                b: &RestorationStripeBoundaries,
                sr: *mut u8,
                v: (bool, bool, isize, i32, isize, i32),
            ) -> (*mut u8, *const u8, *mut u8) {
                let (ab, hbd, ro, bstr, boff, up_w) = v;
                let bb = if ab {
                    b.stripe_boundary_above
                } else {
                    b.stripe_boundary_below
                };
                let elem = if hbd { 2i64 } else { 1i64 };
                let total_elems = (b.stripe_boundary_size as i64) / elem;
                let eh = i64::from(RESTORATION_EXTRA_HORZ);
                let min_elem = (boff as i64).checked_sub(eh).expect("boff underflow");
                let max_elem = (boff as i64)
                    .checked_add(
                        i64::from(RESTORATION_CTX_VERT - 1) * i64::from(bstr)
                            + i64::from(up_w)
                            + eh,
                    )
                    .expect("boff overflow");
                assert!(
                    !bb.is_null()
                        && !sr.is_null()
                        && bstr > 0
                        && bstr == b.stripe_boundary_stride
                        && min_elem >= 0
                        && max_elem <= total_elems
                );
                let (sp, bp) = if hbd {
                    (
                        convert_to_byteptr(CONVERT_TO_SHORTPTR(sr).wrapping_offset(ro)),
                        convert_to_byteptr(bb.cast::<u16>().wrapping_offset(boff)),
                    )
                } else {
                    (sr.wrapping_offset(ro), bb.wrapping_offset(boff))
                };
                (bb, sp.cast_const(), bp)
            }
            fn run_unit_row(
                lim: &mut RestorationTileLimits,
                d: (i32, i32, i32, i32, i32),
                run: impl FnMut(&mut RestorationTileLimits, i32),
            ) {
                foreach_rest_unit_in_row_safe(lim, d, |_, _| {}, || false, run, |_| {});
            }
            let (mut ps16, mut ps8) = (None, None);
            let (eh, cv) = (
                RESTORATION_EXTRA_HORZ as isize,
                RESTORATION_CTX_VERT as isize,
            );
            let (sb_sp, bd_sp) = match &op {
                FrameFfi::SaveBoundary(a) => (
                    rspan(
                        sstr as isize,
                        0,
                        a.lines.max(1) as isize,
                        0,
                        a.up_w as isize,
                    ),
                    rspan(bstr as isize, 0, cv, -eh, a.up_w as isize + eh),
                ),
                _ => (rspan(0, 0, 0, 0, 0), rspan(0, 0, 0, 0, 0)),
            };
            let (rr_d, cf_fn) = (
                (pw, r, us, hu, vu),
                COPY_FUNS[match &op {
                    CopyPlane(p, ..) => *p,
                    _ => 0,
                }]
                .unwrap(),
            );
            enum RstFfiStep {
                Realloc,
                Ext(usize, i32, i32, i32, i32),
                Run,
                Copy(i32, i32, usize),
                Save,
            }
            let zlim = RestorationTileLimits {
                h_start: 0,
                h_end: 0,
                v_start: 0,
                v_end: 0,
            };
            let (step, mut r_lim, sba_opt) = match op {
                ReallocAndBind(..) => (RstFfiStep::Realloc, zlim, None),
                ExtendPlane(p, w0, h0, st, hbd0) => {
                    (RstFfiStep::Ext(p, w0, h0, st, hbd0), zlim, None)
                }
                RunRow(.., lim) => (RstFfiStep::Run, lim, None),
                CopyPlane(p, pw0, ph0) => {
                    (RstFfiStep::Copy(pw0, ph0, usize::from(p > 0)), zlim, None)
                }
                SaveBoundary(a) => (RstFfiStep::Save, zlim, Some(a)),
            };
            // SAFETY: non-null `fr`/`cm`/`lc`, plane indices, and plane dimensions/borders/strides/HBD
            // were validated above against `FrameEnv::new` (and boundary buffer stride/size/offsets
            // and `CopyPlane` dst/frame extents are checked by the safe helpers below); no conflicting
            // Rust borrows are live during the FFI operations.
            unsafe {
                match step {
                    RstFfiStep::Realloc => {
                        let d = &raw mut (*cm).rst_frame;
                        (*lc).dst = d;
                        if rfb(d, w, h, sx, sy, hb, bdr, al, nm(), None, nm(), false, 0) != 0 {
                            aom_internal_error((*cm).error, AOM_CODEC_MEM_ERROR, err_msg);
                        }
                        ((*lc).on_rest_unit, (*lc).frame, post_bind) =
                            (Some(filter_frame_on_unit as _), fr, n_pl);
                    }
                    RstFfiStep::Ext(p, w0, h0, st, h0b) => {
                        let b = (*fr).c2rust_unnamed_4.buffers[p];
                        assert!(!b.is_null());
                        av1_extend_frame(b, w0, h0, st, rb, rb, h0b);
                    }
                    RstFfiStep::Run => {
                        let (pv, on) = (
                            (&raw mut (*lc).ctxt[rp as usize]).cast(),
                            (*lc).on_rest_unit.unwrap(),
                        );
                        let (tb, lb, er) = ((*cm).rst_tmpbuf, (*cm).rlbs, (*cm).error);
                        run_unit_row(&mut r_lim, rr_d, |l, i| on(l, i, pv, tb, lb, er));
                    }
                    RstFfiStep::Copy(pw0, ph0, u) => {
                        let (df, sf) = ((*lc).dst, (*lc).frame);
                        assert!(!df.is_null() && !sf.is_null());
                        validate_copy_plane(
                            (
                                (*df).c2rust_unnamed_1.crop_widths[u],
                                (*df).c2rust_unnamed_2.crop_heights[u],
                                (*sf).c2rust_unnamed_1.crop_widths[u],
                                (*sf).c2rust_unnamed_2.crop_heights[u],
                            ),
                            pw0,
                            ph0,
                        );
                        cf_fn(df, sf, 0, pw0, 0, ph0);
                    }
                    RstFfiStep::Save => {
                        let (a, sr) = (sba_opt.unwrap(), (*fr).c2rust_unnamed_4.buffers[sp_u]);
                        let (bb, sp, bp) = validate_save_boundary(
                            &(*cm).rst_info[sp_u].boundaries,
                            sr,
                            (ab, hbd, ro, bstr, boff, a.up_w),
                        );
                        if do_up {
                            up_rows(cm, sp, sstr, bp, bstr, pl, lns);
                        }
                        if hbd {
                            ps16 = Some((
                                a,
                                SrcRows::new(CONVERT_TO_SHORTPTR(sr).offset(ro), sb_sp),
                                MutRows::new(bb.cast::<u16>().offset(boff), bd_sp),
                            ));
                        } else {
                            ps8 = Some((
                                a,
                                SrcRows::new(sr.offset(ro), sb_sp),
                                MutRows::new(bb.offset(boff), bd_sp),
                            ));
                        }
                    }
                }
            }
            if post_bind > 0 {
                self.with_snap(|s| {
                    let lc_r = s.lr_ctxt.expect("lr_ctxt");
                    for p in 0..post_bind {
                        lc_r.ctxt[p].rsi = &raw mut s.rst_info[p];
                        lc_r.ctxt[p].data8 = s.frame_bufs[p];
                        lc_r.ctxt[p].dst8 = s.rst_bufs[p];
                    }
                });
            }
            if let Some((a, sr_r, mut bd_r)) = ps16 {
                if a.is_deblock {
                    super::finish_deblock_boundary_safe(a.up_w, a.lines, a.sr, &sr_r, &mut bd_r);
                } else {
                    super::finish_cdef_boundary_safe(a.up_w, &sr_r, &mut bd_r);
                }
            }
            if let Some((a, sr_r, mut bd_r)) = ps8 {
                if a.is_deblock {
                    super::finish_deblock_boundary_safe(a.up_w, a.lines, a.sr, &sr_r, &mut bd_r);
                } else {
                    super::finish_cdef_boundary_safe(a.up_w, &sr_r, &mut bd_r);
                }
            }
        }
    }
}

fn extend_frame_safe<T: Copy>(
    rows: &mut raw_rst::MutRows<'_, T>,
    width: i32,
    height: i32,
    border_horz: i32,
    border_vert: i32,
) {
    if width <= 0 || height <= 0 {
        return;
    }
    let (w, h) = (width as usize, height as usize);
    let (bh, bv) = (border_horz as usize, border_vert as usize);
    let bh_i = border_horz as isize;
    for i in 0..h as isize {
        let (first, last) = {
            let r = rows.row_read(i, 0, w);
            (r[0], r[w - 1])
        };
        if bh > 0 {
            fill_uninit(rows.row_uninit_mut(i, -bh_i, bh), first);
            fill_uninit(rows.row_uninit_mut(i, w as isize, bh), last);
        }
    }
    let full_w = w + 2 * bh;
    if bv > 0 {
        let seed = rows.row_read(0, -bh_i, 1)[0];
        let mut chunk = [seed; 256];
        for i in -(border_vert as isize)..0 {
            let mut off = 0usize;
            while off < full_w {
                let n = (full_w - off).min(chunk.len());
                let c = -bh_i + off as isize;
                chunk[..n].copy_from_slice(rows.row_read(0, c, n));
                copy_slice_to_uninit(&chunk[..n], rows.row_uninit_mut(i, c, n));
                off += n;
            }
        }
        let last_y = h as isize - 1;
        for i in h as isize..(h + bv) as isize {
            let mut off = 0usize;
            while off < full_w {
                let n = (full_w - off).min(chunk.len());
                let c = -bh_i + off as isize;
                chunk[..n].copy_from_slice(rows.row_read(last_y, c, n));
                copy_slice_to_uninit(&chunk[..n], rows.row_uninit_mut(i, c, n));
                off += n;
            }
        }
    }
}

#[inline]
fn extend_bounds(w: i32, h: i32, bh: i32, bv: i32, st: i32) -> Option<raw_rst::RowSpan> {
    (w > 0 && h > 0).then(|| {
        raw_rst::rspan(
            st as isize,
            -bv as isize,
            (h + bv) as isize,
            -bh as isize,
            (w + bh) as isize,
        )
    })
}

#[inline]
fn extend_rows<T: Copy>(mut r: raw_rst::MutRows<'_, T>, a: (i32, i32, i32, i32)) {
    extend_frame_safe(&mut r, a.0, a.1, a.2, a.3);
}

// SAFETY: caller guarantees `data` covers `height` initialized rows of `width`
// elements with `border_horz`/`border_vert` borders.
pub unsafe extern "C-unwind" fn av1_extend_frame(
    d: *mut u8,
    w: i32,
    h: i32,
    st: i32,
    bh: i32,
    bv: i32,
    hbd: i32,
) {
    use raw_rst::MutRows as MR;
    let a = (w, h, bh, bv);
    if let Some(sp) = extend_bounds(w, h, bh, bv, st) {
        if hbd != 0 {
            extend_rows(MR::new(CONVERT_TO_SHORTPTR(d), sp), a);
        } else {
            extend_rows(MR::new(d, sp), a);
        }
    }
}

fn copy_rest_unit_safe<T: Copy>(
    width: i32,
    height: i32,
    src: &raw_rst::SrcRows<'_, T>,
    dst: &mut raw_rst::MutRows<'_, T>,
) {
    if width <= 0 || height <= 0 {
        return;
    }
    let w = width as usize;
    for i in 0..height as isize {
        copy_slice_to_uninit(src.row(i, 0, w), dst.row_uninit_mut(i, 0, w));
    }
}

#[inline]
fn get_stripe_boundary_info_safe(v_start: i32, plane_h: i32, ss_y: i32) -> (bool, bool) {
    let full_stripe_height = RESTORATION_PROC_UNIT_SIZE >> ss_y;
    let runit_offset = RESTORATION_UNIT_OFFSET >> ss_y;
    let first_stripe_in_plane = v_start == 0;
    let this_stripe_height = full_stripe_height
        - if first_stripe_in_plane {
            runit_offset
        } else {
            0
        };
    let last_stripe_in_plane = v_start + this_stripe_height >= plane_h;
    (!first_stripe_in_plane, !last_stripe_in_plane)
}

#[allow(clippy::too_many_arguments)]
fn setup_stripe_boundary_safe<T: raw_rst::RstBufPixel>(
    limits: &RestorationTileLimits,
    data: &mut raw_rst::MutRows<'_, T>,
    above: &raw_rst::SrcRows<'_, T>,
    below: &raw_rst::SrcRows<'_, T>,
    rlbs: &mut raw_rst::LineBufSave<'_, T>,
    rsb_row: i32,
    h: i32,
    copy_above: bool,
    copy_below: bool,
    opt: i32,
) {
    let lw = (limits.h_end - limits.h_start + 2 * RESTORATION_EXTRA_HORZ) as usize;
    let x0 = (limits.h_start - RESTORATION_EXTRA_HORZ) as isize;
    let bx = limits.h_start as isize;
    let v0 = limits.v_start as isize;
    let vb = (limits.v_start + h) as isize;
    if opt == 0 {
        if copy_above {
            for i in -RESTORATION_BORDER..0 {
                let buf_row = (rsb_row + (i + 2).max(0)) as isize;
                let y = v0 + i as isize;
                rlbs.copy_slot(
                    true,
                    (i + RESTORATION_BORDER) as usize,
                    raw_rst::LineCopy::Save(data.row_read(y, x0, lw)),
                );
                copy_slice_to_uninit(above.row(buf_row, bx, lw), data.row_uninit_mut(y, x0, lw));
            }
        }
        if copy_below {
            for i in 0..RESTORATION_BORDER {
                let buf_row = (rsb_row + i.min(1)) as isize;
                let y = vb + i as isize;
                rlbs.copy_slot(
                    false,
                    i as usize,
                    raw_rst::LineCopy::Save(data.row_read(y, x0, lw)),
                );
                copy_slice_to_uninit(below.row(buf_row, bx, lw), data.row_uninit_mut(y, x0, lw));
            }
        }
    } else {
        if copy_above {
            let y_dst = v0 - RESTORATION_BORDER as isize;
            let y_src = y_dst + 1;
            rlbs.copy_slot(
                true,
                0,
                raw_rst::LineCopy::Save(data.row_read(y_dst, x0, lw)),
            );
            let mut tmp = [data.row_read(y_src, x0, 1)[0]; 512];
            if lw <= tmp.len() {
                tmp[..lw].copy_from_slice(data.row_read(y_src, x0, lw));
                copy_slice_to_uninit(&tmp[..lw], data.row_uninit_mut(y_dst, x0, lw));
            } else {
                let v = data.row_read(y_src, x0, lw).to_vec();
                copy_slice_to_uninit(&v, data.row_uninit_mut(y_dst, x0, lw));
            }
        }
        if copy_below {
            let y_dst = vb + 2;
            let y_src = vb + 1;
            rlbs.copy_slot(
                false,
                2,
                raw_rst::LineCopy::Save(data.row_read(y_dst, x0, lw)),
            );
            let mut tmp = [data.row_read(y_src, x0, 1)[0]; 512];
            if lw <= tmp.len() {
                tmp[..lw].copy_from_slice(data.row_read(y_src, x0, lw));
                copy_slice_to_uninit(&tmp[..lw], data.row_uninit_mut(y_dst, x0, lw));
            } else {
                let v = data.row_read(y_src, x0, lw).to_vec();
                copy_slice_to_uninit(&v, data.row_uninit_mut(y_dst, x0, lw));
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn restore_stripe_boundary_safe<T: raw_rst::RstBufPixel>(
    limits: &RestorationTileLimits,
    data: &mut raw_rst::MutRows<'_, T>,
    rlbs: &mut raw_rst::LineBufSave<'_, T>,
    h: i32,
    copy_above: bool,
    copy_below: bool,
    opt: i32,
) {
    let lw = (limits.h_end - limits.h_start + 2 * RESTORATION_EXTRA_HORZ) as usize;
    let x0 = (limits.h_start - RESTORATION_EXTRA_HORZ) as isize;
    let v0 = limits.v_start as isize;
    let stripe_bottom = limits.v_start + h;
    if opt == 0 {
        if copy_above {
            for i in -RESTORATION_BORDER..0 {
                rlbs.copy_slot(
                    true,
                    (i + RESTORATION_BORDER) as usize,
                    raw_rst::LineCopy::Load(data.row_uninit_mut(v0 + i as isize, x0, lw)),
                );
            }
        }
        if copy_below {
            for i in 0..RESTORATION_BORDER {
                if stripe_bottom + i >= limits.v_end + RESTORATION_BORDER {
                    break;
                }
                rlbs.copy_slot(
                    false,
                    i as usize,
                    raw_rst::LineCopy::Load(data.row_uninit_mut(
                        (stripe_bottom + i) as isize,
                        x0,
                        lw,
                    )),
                );
            }
        }
    } else {
        if copy_above {
            rlbs.copy_slot(
                true,
                0,
                raw_rst::LineCopy::Load(data.row_uninit_mut(
                    v0 - RESTORATION_BORDER as isize,
                    x0,
                    lw,
                )),
            );
        }
        if copy_below && stripe_bottom + 2 < limits.v_end + RESTORATION_BORDER {
            rlbs.copy_slot(
                false,
                2,
                raw_rst::LineCopy::Load(data.row_uninit_mut((stripe_bottom + 2) as isize, x0, lw)),
            );
        }
    }
}

fn boxsum1_slice(
    src: &[i32],
    width: usize,
    height: usize,
    src_stride: usize,
    sqr: bool,
    dst: &mut [i32],
    dst_stride: usize,
) {
    c_assert!(
        width > 2 * 3,
        c"width > 2 * SGRPROJ_BORDER_HORZ",
        c"upstream/aom/av1/common/restoration.c",
        421,
        c"boxsum1"
    );
    c_assert!(
        height > 2 * 3,
        c"height > 2 * SGRPROJ_BORDER_VERT",
        c"upstream/aom/av1/common/restoration.c",
        422,
        c"boxsum1"
    );
    if !sqr {
        for j in 0..width {
            let mut a = src[j];
            let mut b = src[src_stride + j];
            let mut c = src[2 * src_stride + j];
            dst[j] = a + b;
            for i in 1..(height - 2) {
                dst[i * dst_stride + j] = a + b + c;
                a = b;
                b = c;
                c = src[(i + 2) * src_stride + j];
            }
            dst[(height - 2) * dst_stride + j] = a + b + c;
            dst[(height - 1) * dst_stride + j] = b + c;
        }
    } else {
        for j in 0..width {
            let s0 = src[j];
            let s1 = src[src_stride + j];
            let s2 = src[2 * src_stride + j];
            let mut a = s0 * s0;
            let mut b = s1 * s1;
            let mut c = s2 * s2;
            dst[j] = a + b;
            for i in 1..(height - 2) {
                dst[i * dst_stride + j] = a + b + c;
                a = b;
                b = c;
                let s = src[(i + 2) * src_stride + j];
                c = s * s;
            }
            dst[(height - 2) * dst_stride + j] = a + b + c;
            dst[(height - 1) * dst_stride + j] = b + c;
        }
    }
    for i in 0..height {
        let row = &mut dst[i * dst_stride..i * dst_stride + width];
        let mut a = row[0];
        let mut b = row[1];
        let mut c = row[2];
        row[0] = a + b;
        for j in 1..(width - 2) {
            row[j] = a + b + c;
            a = b;
            b = c;
            c = row[j + 2];
        }
        row[width - 2] = a + b + c;
        row[width - 1] = b + c;
    }
}

fn boxsum2_slice(
    src: &[i32],
    width: usize,
    height: usize,
    src_stride: usize,
    sqr: bool,
    dst: &mut [i32],
    dst_stride: usize,
) {
    c_assert!(
        width > 2 * 3,
        c"width > 2 * SGRPROJ_BORDER_HORZ",
        c"upstream/aom/av1/common/restoration.c",
        488,
        c"boxsum2"
    );
    c_assert!(
        height > 2 * 3,
        c"height > 2 * SGRPROJ_BORDER_VERT",
        c"upstream/aom/av1/common/restoration.c",
        489,
        c"boxsum2"
    );
    if !sqr {
        for j in 0..width {
            let mut a = src[j];
            let mut b = src[src_stride + j];
            let mut c = src[2 * src_stride + j];
            let mut d = src[3 * src_stride + j];
            let mut e = src[4 * src_stride + j];
            dst[j] = a + b + c;
            dst[dst_stride + j] = a + b + c + d;
            for i in 2..(height - 3) {
                dst[i * dst_stride + j] = a + b + c + d + e;
                a = b;
                b = c;
                c = d;
                d = e;
                e = src[(i + 3) * src_stride + j];
            }
            dst[(height - 3) * dst_stride + j] = a + b + c + d + e;
            dst[(height - 2) * dst_stride + j] = b + c + d + e;
            dst[(height - 1) * dst_stride + j] = c + d + e;
        }
    } else {
        for j in 0..width {
            let s0 = src[j];
            let s1 = src[src_stride + j];
            let s2 = src[2 * src_stride + j];
            let s3 = src[3 * src_stride + j];
            let s4 = src[4 * src_stride + j];
            let mut a = s0 * s0;
            let mut b = s1 * s1;
            let mut c = s2 * s2;
            let mut d = s3 * s3;
            let mut e = s4 * s4;
            dst[j] = a + b + c;
            dst[dst_stride + j] = a + b + c + d;
            for i in 2..(height - 3) {
                dst[i * dst_stride + j] = a + b + c + d + e;
                a = b;
                b = c;
                c = d;
                d = e;
                let s = src[(i + 3) * src_stride + j];
                e = s * s;
            }
            dst[(height - 3) * dst_stride + j] = a + b + c + d + e;
            dst[(height - 2) * dst_stride + j] = b + c + d + e;
            dst[(height - 1) * dst_stride + j] = c + d + e;
        }
    }
    for i in 0..height {
        let row = &mut dst[i * dst_stride..i * dst_stride + width];
        let mut a = row[0];
        let mut b = row[1];
        let mut c = row[2];
        let mut d = row[3];
        let mut e = row[4];
        row[0] = a + b + c;
        row[1] = a + b + c + d;
        for j in 2..(width - 3) {
            row[j] = a + b + c + d + e;
            a = b;
            b = c;
            c = d;
            d = e;
            e = row[j + 3];
        }
        row[width - 3] = a + b + c + d + e;
        row[width - 2] = b + c + d + e;
        row[width - 1] = c + d + e;
    }
}

#[inline]
fn boxsum_slice(
    src: &[i32],
    width: usize,
    height: usize,
    src_stride: usize,
    r: i32,
    sqr: bool,
    dst: &mut [i32],
    dst_stride: usize,
) {
    if r == 1 {
        boxsum1_slice(src, width, height, src_stride, sqr, dst, dst_stride);
    } else if r == 2 {
        boxsum2_slice(src, width, height, src_stride, sqr, dst, dst_stride);
    } else {
        c_assert!(
            false,
            c"0 && \"Invalid value of r in self-guided filter\"",
            c"upstream/aom/av1/common/restoration.c",
            581,
            c"boxsum"
        );
    }
}

#[inline]
fn decode_xq_safe(xqd: &[i32; 2], params: &sgr_params_type) -> [i32; 2] {
    if params.r[0] == 0 {
        [0, (1 << SGRPROJ_PRJ_BITS) - xqd[1]]
    } else if params.r[1] == 0 {
        [xqd[0], 0]
    } else {
        let xq0 = xqd[0];
        [xq0, (1 << SGRPROJ_PRJ_BITS) - xq0 - xqd[1]]
    }
}

// SAFETY: caller guarantees `xqd` points to 2 readable `i32`s, `xq` points to
// 2 writable (possibly uninitialized) `i32`s, and `params` points to a valid
// `sgr_params_type`.
pub unsafe extern "C-unwind" fn av1_decode_xq(
    xqd: *const i32,
    xq: *mut i32,
    params: *const sgr_params_type,
) {
    let xqd_arr = [*xqd, *xqd.add(1)];
    let out = decode_xq_safe(&xqd_arr, &*params);
    xq.write(out[0]);
    xq.add(1).write(out[1]);
}

#[allow(clippy::too_many_arguments)]
fn calculate_intermediate_result_slice(
    dgd32_padded: &[i32],
    width: usize,
    height: usize,
    dgd_stride: usize,
    bit_depth: i32,
    sgr_params_idx: usize,
    radius_idx: usize,
    pass: i32,
    a_buf: &mut [i32],
    b_buf: &mut [i32],
) -> usize {
    let params = &av1_sgr_params[sgr_params_idx];
    let r = params.r[radius_idx];
    let border_h = SGRPROJ_BORDER_HORZ as usize;
    let border_v = SGRPROJ_BORDER_VERT as usize;
    let width_ext = width + 2 * border_h;
    let height_ext = height + 2 * border_v;
    let buf_stride = ((width_ext + 3) & !3) + 16;
    let step = if pass == 0 { 1usize } else { 2usize };

    c_assert!(
        r <= 2,
        c"r <= MAX_RADIUS && \"Need MAX_RADIUS >= r\"",
        c"upstream/aom/av1/common/restoration.c",
        641,
        c"calculate_intermediate_result"
    );
    c_assert!(
        r <= 3 - 1 && r <= 3 - 1,
        c"r <= SGRPROJ_BORDER_VERT - 1 && r <= SGRPROJ_BORDER_HORZ - 1 && \"Need SGRPROJ_BORDER_* >= r+1\"",
        c"upstream/aom/av1/common/restoration.c",
        643,
        c"calculate_intermediate_result"
    );

    boxsum_slice(
        dgd32_padded,
        width_ext,
        height_ext,
        dgd_stride,
        r,
        false,
        b_buf,
        buf_stride,
    );
    boxsum_slice(
        dgd32_padded,
        width_ext,
        height_ext,
        dgd_stride,
        r,
        true,
        a_buf,
        buf_stride,
    );

    let n = ((2 * r + 1) * (2 * r + 1)) as u32;
    let one_by_n = av1_one_by_x[(n - 1) as usize] as u32;
    let s = params.s[radius_idx] as u32;
    let bd_shift = bit_depth - 8;
    let bd_shift2 = 2 * bd_shift;
    let a_round = (1 << bd_shift2) >> 1;
    let b_round = (1 << bd_shift) >> 1;
    let mut i = border_v - 1;
    let i_end = border_v + height + 1;
    while i < i_end {
        let row_off = i * buf_stride;
        for j in (border_h - 1)..(border_h + width + 1) {
            let k = row_off + j;
            let a = ((a_buf[k] + a_round) >> bd_shift2) as u32;
            let b = ((b_buf[k] + b_round) >> bd_shift) as u32;
            let an = a.wrapping_mul(n);
            let bb = b.wrapping_mul(b);
            let p = if an < bb { 0 } else { an.wrapping_sub(bb) };
            let z = p.wrapping_mul(s).wrapping_add(1u32 << 19) >> 20;
            let av = av1_x_by_xplus1[z.min(255) as usize];
            a_buf[k] = av;
            b_buf[k] = ((((1 << 8) - av) as u32)
                .wrapping_mul(b_buf[k] as u32)
                .wrapping_mul(one_by_n)
                .wrapping_add(1u32 << 11)
                >> 12) as i32;
        }
        i += step;
    }
    buf_stride
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn sgr_fast_row(
    a_buf: &[i32],
    b_buf: &[i32],
    buf_stride: usize,
    dgd_row: &[i32],
    dst_row: &mut [MaybeUninit<i32>],
    i: usize,
) {
    let border_v = SGRPROJ_BORDER_VERT as usize;
    let border_h = SGRPROJ_BORDER_HORZ as usize;
    let row_y = border_v + i;
    if i & 1 == 0 {
        let a_prev = &a_buf[(row_y - 1) * buf_stride..];
        let a_next = &a_buf[(row_y + 1) * buf_stride..];
        let b_prev = &b_buf[(row_y - 1) * buf_stride..];
        let b_next = &b_buf[(row_y + 1) * buf_stride..];
        for (j, (dst_px, &dgd_px)) in dst_row.iter_mut().zip(dgd_row).enumerate() {
            let col = border_h + j;
            let a = (a_prev[col] + a_next[col]) * 6
                + (a_prev[col - 1] + a_next[col - 1] + a_prev[col + 1] + a_next[col + 1]) * 5;
            let b = (b_prev[col] + b_next[col]) * 6
                + (b_prev[col - 1] + b_next[col - 1] + b_prev[col + 1] + b_next[col + 1]) * 5;
            let v = a * dgd_px + b;
            dst_px.write((v + (1 << 8)) >> 9);
        }
    } else {
        let a_cur = &a_buf[row_y * buf_stride..];
        let b_cur = &b_buf[row_y * buf_stride..];
        for (j, (dst_px, &dgd_px)) in dst_row.iter_mut().zip(dgd_row).enumerate() {
            let col = border_h + j;
            let a = a_cur[col] * 6 + (a_cur[col - 1] + a_cur[col + 1]) * 5;
            let b = b_cur[col] * 6 + (b_cur[col - 1] + b_cur[col + 1]) * 5;
            let v = a * dgd_px + b;
            dst_px.write((v + (1 << 7)) >> 8);
        }
    }
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn sgr_full_row(
    a_buf: &[i32],
    b_buf: &[i32],
    buf_stride: usize,
    dgd_row: &[i32],
    dst_row: &mut [MaybeUninit<i32>],
    i: usize,
) {
    let border_v = SGRPROJ_BORDER_VERT as usize;
    let border_h = SGRPROJ_BORDER_HORZ as usize;
    let row_y = border_v + i;
    let a_prev = &a_buf[(row_y - 1) * buf_stride..];
    let a_cur = &a_buf[row_y * buf_stride..];
    let a_next = &a_buf[(row_y + 1) * buf_stride..];
    let b_prev = &b_buf[(row_y - 1) * buf_stride..];
    let b_cur = &b_buf[row_y * buf_stride..];
    let b_next = &b_buf[(row_y + 1) * buf_stride..];
    for (j, (dst_px, &dgd_px)) in dst_row.iter_mut().zip(dgd_row).enumerate() {
        let col = border_h + j;
        let a = (a_cur[col] + a_cur[col - 1] + a_cur[col + 1] + a_prev[col] + a_next[col]) * 4
            + (a_prev[col - 1] + a_next[col - 1] + a_prev[col + 1] + a_next[col + 1]) * 3;
        let b = (b_cur[col] + b_cur[col - 1] + b_cur[col + 1] + b_prev[col] + b_next[col]) * 4
            + (b_prev[col - 1] + b_next[col - 1] + b_prev[col + 1] + b_next[col + 1]) * 3;
        let v = a * dgd_px + b;
        dst_px.write((v + (1 << 8)) >> 9);
    }
}

trait SgrPixel: Copy {
    fn to_i32(self) -> i32;
    fn combine_row(
        dat_row: &[Self],
        flt0_row: &[i32],
        flt1_row: &[i32],
        dst_row: &mut [MaybeUninit<Self>],
        has_r0: bool,
        has_r1: bool,
        xq: [i32; 2],
        bit_depth: i32,
    );
}

impl SgrPixel for u8 {
    #[inline]
    fn to_i32(self) -> i32 {
        i32::from(self)
    }
    #[inline]
    fn combine_row(
        dat_row: &[Self],
        flt0_row: &[i32],
        flt1_row: &[i32],
        dst_row: &mut [MaybeUninit<Self>],
        has_r0: bool,
        has_r1: bool,
        xq: [i32; 2],
        bit_depth: i32,
    ) {
        sgr_combine_row_u8(
            dat_row, flt0_row, flt1_row, dst_row, has_r0, has_r1, xq, bit_depth,
        );
    }
}

impl SgrPixel for u16 {
    #[inline]
    fn to_i32(self) -> i32 {
        i32::from(self)
    }
    #[inline]
    fn combine_row(
        dat_row: &[Self],
        flt0_row: &[i32],
        flt1_row: &[i32],
        dst_row: &mut [MaybeUninit<Self>],
        has_r0: bool,
        has_r1: bool,
        xq: [i32; 2],
        bit_depth: i32,
    ) {
        sgr_combine_row_u16(
            dat_row, flt0_row, flt1_row, dst_row, has_r0, has_r1, xq, bit_depth,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn selfguided_restoration_safe<T: SgrPixel>(
    dgd: &raw_rst::SrcRows<'_, T>,
    flt0: &mut raw_rst::MutRows<'_, i32>,
    flt1: &mut raw_rst::MutRows<'_, i32>,
    width: i32,
    height: i32,
    sgr_params_idx: i32,
    bit_depth: i32,
) -> i32 {
    let (w, h) = (width as usize, height as usize);
    let (bh, bv) = (SGRPROJ_BORDER_HORZ as usize, SGRPROJ_BORDER_VERT as usize);
    let dgd32_stride = w + 2 * bh;
    let mut dgd32 = [0i32; 8100];
    for row_i in 0..(h + 2 * bv) {
        let sy = row_i as isize - bv as isize;
        let src_row = dgd.row(sy, -(bh as isize), dgd32_stride);
        let dst_row = &mut dgd32[row_i * dgd32_stride..(row_i + 1) * dgd32_stride];
        for (d, &s) in dst_row.iter_mut().zip(src_row) {
            *d = s.to_i32();
        }
    }
    let params = &av1_sgr_params[sgr_params_idx as usize];
    c_assert!(
        !(params.r[0] == 0 && params.r[1] == 0),
        c"!(params->r[0] == 0 && params->r[1] == 0)",
        c"upstream/aom/av1/common/restoration.c",
        851,
        c"av1_selfguided_restoration_c"
    );
    let mut a_buf = [0i32; 8100];
    let mut b_buf = [0i32; 8100];
    if params.r[0] > 0 {
        c_assert!(
            params.r[0] == 2,
            c"r == 2",
            c"upstream/aom/av1/common/restoration.c",
            741,
            c"selfguided_restoration_fast_internal"
        );
        let buf_stride = calculate_intermediate_result_slice(
            &dgd32,
            w,
            h,
            dgd32_stride,
            bit_depth,
            sgr_params_idx as usize,
            0,
            1,
            &mut a_buf,
            &mut b_buf,
        );
        for i in 0..h {
            let dgd_row = &dgd32[(bv + i) * dgd32_stride + bh..(bv + i) * dgd32_stride + bh + w];
            sgr_fast_row(
                &a_buf,
                &b_buf,
                buf_stride,
                dgd_row,
                flt0.row_uninit_mut(i as isize, 0, w),
                i,
            );
        }
    }
    if params.r[1] > 0 {
        let buf_stride = calculate_intermediate_result_slice(
            &dgd32,
            w,
            h,
            dgd32_stride,
            bit_depth,
            sgr_params_idx as usize,
            1,
            0,
            &mut a_buf,
            &mut b_buf,
        );
        for i in 0..h {
            let dgd_row = &dgd32[(bv + i) * dgd32_stride + bh..(bv + i) * dgd32_stride + bh + w];
            sgr_full_row(
                &a_buf,
                &b_buf,
                buf_stride,
                dgd_row,
                flt1.row_uninit_mut(i as isize, 0, w),
                i,
            );
        }
    }
    0
}

#[inline]
fn sgr_wrap<T: SgrPixel>(
    d: raw_rst::SrcRows<'_, T>,
    f0: &mut raw_rst::MutRows<'_, i32>,
    f1: &mut raw_rst::MutRows<'_, i32>,
    a: (i32, i32, i32, i32),
) -> i32 {
    selfguided_restoration_safe(&d, f0, f1, a.0, a.1, a.2, a.3)
}

#[inline]
fn sgr_spans(w: i32, h: i32, ds: i32, fs: i32) -> (raw_rst::RowSpan, raw_rst::RowSpan) {
    let (wi, hi) = (w as isize, h as isize);
    (
        raw_rst::rspan(ds as isize, -3, hi + 3, -3, wi + 3),
        raw_rst::rspan(fs as isize, 0, hi, 0, wi),
    )
}

// SAFETY: caller guarantees `dgd8` (raw `u8` when `highbd == 0`,
// `CONVERT_TO_BYTEPTR`-encoded `u16` when `highbd != 0`) has a 3-pixel readable
// border around `width x height` at `dgd_stride`, `flt0` (when `r[0] > 0`) and
// `flt1` (when `r[1] > 0`) each cover `height` writable rows of `width` `i32`
// at `flt_stride`, and `sgr_params_idx` is in `0..16`.
pub unsafe extern "C-unwind" fn av1_selfguided_restoration_c(
    d8: *const u8,
    w: i32,
    h: i32,
    ds: i32,
    f0p: *mut i32,
    f1p: *mut i32,
    fs: i32,
    sp: i32,
    bd: i32,
    hbd: i32,
) -> i32 {
    use raw_rst::{MutRows as MR, SrcRows as SR};
    let ((ss, fs_), a) = (sgr_spans(w, h, ds, fs), (w, h, sp, bd));
    let (mut f0, mut f1) = (MR::new(f0p, fs_), MR::new(f1p, fs_));
    if hbd != 0 {
        sgr_wrap(SR::new(CONVERT_TO_SHORTPTR(d8), ss), &mut f0, &mut f1, a)
    } else {
        sgr_wrap(SR::new(d8, ss), &mut f0, &mut f1, a)
    }
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn sgr_combine_row_u8(
    dat_row: &[u8],
    flt0_row: &[i32],
    flt1_row: &[i32],
    dst_row: &mut [MaybeUninit<u8>],
    has_r0: bool,
    has_r1: bool,
    xq: [i32; 2],
    bit_depth: i32,
) {
    for (j, (dst_px, &dat_px)) in dst_row.iter_mut().zip(dat_row).enumerate() {
        let u = i32::from(dat_px) << SGRPROJ_RST_BITS;
        let mut v = u << SGRPROJ_PRJ_BITS;
        if has_r0 {
            v += xq[0] * (flt0_row[j] - u);
        }
        if has_r1 {
            v += xq[1] * (flt1_row[j] - u);
        }
        let w = ((v + (1 << (7 + 4 - 1))) >> (7 + 4)) as i16;
        dst_px.write(clip_pixel_highbd(i32::from(w), bit_depth) as u8);
    }
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn sgr_combine_row_u16(
    dat_row: &[u16],
    flt0_row: &[i32],
    flt1_row: &[i32],
    dst_row: &mut [MaybeUninit<u16>],
    has_r0: bool,
    has_r1: bool,
    xq: [i32; 2],
    bit_depth: i32,
) {
    for (j, (dst_px, &dat_px)) in dst_row.iter_mut().zip(dat_row).enumerate() {
        let u = i32::from(dat_px) << SGRPROJ_RST_BITS;
        let mut v = u << SGRPROJ_PRJ_BITS;
        if has_r0 {
            v += xq[0] * (flt0_row[j] - u);
        }
        if has_r1 {
            v += xq[1] * (flt1_row[j] - u);
        }
        let w = ((v + (1 << (7 + 4 - 1))) >> (7 + 4)) as i16;
        dst_px.write(clip_pixel_highbd(i32::from(w), bit_depth));
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_selfguided_restoration_safe<T: SgrPixel>(
    dat: &raw_rst::SrcRows<'_, T>,
    dst: &mut raw_rst::MutRows<'_, T>,
    flt0: &mut raw_rst::MutRows<'_, i32>,
    flt1: &mut raw_rst::MutRows<'_, i32>,
    width: i32,
    height: i32,
    eps: i32,
    xqd: [i32; 2],
    bit_depth: i32,
) -> i32 {
    c_assert!(
        width * height <= (256 * 3 / 2 + 2 * 3 + 16) * (256 * 3 / 2 + 2 * 3 + 8),
        c"width * height <= RESTORATION_UNITPELS_MAX",
        c"upstream/aom/av1/common/restoration.c",
        870,
        c"av1_apply_selfguided_restoration_c"
    );
    let ret = selfguided_restoration_safe(dat, flt0, flt1, width, height, eps, bit_depth);
    if ret != 0 {
        return ret;
    }
    let params = &av1_sgr_params[eps as usize];
    let xq = decode_xq_safe(&xqd, params);
    let (has_r0, has_r1) = (params.r[0] > 0, params.r[1] > 0);
    let w = width as usize;
    for i in 0..height as isize {
        let f0 = if has_r0 { flt0.row_read(i, 0, w) } else { &[] };
        let f1 = if has_r1 { flt1.row_read(i, 0, w) } else { &[] };
        T::combine_row(
            dat.row(i, 0, w),
            f0,
            f1,
            dst.row_uninit_mut(i, 0, w),
            has_r0,
            has_r1,
            xq,
            bit_depth,
        );
    }
    0
}

#[inline]
fn apply_sgr_wrap<T: SgrPixel>(
    dat: raw_rst::SrcRows<'_, T>,
    mut dst: raw_rst::MutRows<'_, T>,
    f0: &mut raw_rst::MutRows<'_, i32>,
    f1: &mut raw_rst::MutRows<'_, i32>,
    a: (i32, i32, i32, [i32; 2], i32),
) -> i32 {
    apply_selfguided_restoration_safe(&dat, &mut dst, f0, f1, a.0, a.1, a.2, a.3, a.4)
}

#[inline]
fn apply_sgr_spans(
    w: i32,
    h: i32,
    ss: i32,
    ds: i32,
) -> (raw_rst::RowSpan, raw_rst::RowSpan, raw_rst::RowSpan) {
    let (wi, hi) = (w as isize, h as isize);
    (
        raw_rst::rspan(ss as isize, -3, hi + 3, -3, wi + 3),
        raw_rst::rspan(ds as isize, 0, hi, 0, wi),
        raw_rst::rspan(wi, 0, hi, 0, wi),
    )
}

// SAFETY: caller guarantees `dat8` and `dst8` (`CONVERT_TO_BYTEPTR`-encoded when
// `highbd != 0`) cover `width x height` pixels with 3-pixel readable border on
// `dat8`, `xqd` points to 2 readable `i32`s, `tmpbuf` has at least
// `2 * RESTORATION_UNITPELS_MAX` writable `i32`s, and `eps` is in `0..16`.
pub unsafe extern "C-unwind" fn av1_apply_selfguided_restoration_c(
    s8: *const u8,
    w: i32,
    h: i32,
    ss: i32,
    ep: i32,
    xq: *const i32,
    d8: *mut u8,
    ds: i32,
    tb: *mut i32,
    bd: i32,
    hb: i32,
) -> i32 {
    use raw_rst::{MutRows as MR, SrcRows as SR};
    let ((sp, dp, fp), a) = (
        apply_sgr_spans(w, h, ss, ds),
        (w, h, ep, [*xq, *xq.add(1)], bd),
    );
    let (mut f0, mut f1) = (
        MR::new(tb, fp),
        MR::new(tb.wrapping_offset(RESTORATION_UNITPELS_MAX as isize), fp),
    );
    if hb != 0 {
        let (s, d) = (
            SR::new(CONVERT_TO_SHORTPTR(s8), sp),
            MR::new(CONVERT_TO_SHORTPTR(d8), dp),
        );
        apply_sgr_wrap(s, d, &mut f0, &mut f1, a)
    } else {
        apply_sgr_wrap(SR::new(s8, sp), MR::new(d8, dp), &mut f0, &mut f1, a)
    }
}

#[allow(clippy::too_many_arguments)]
fn loop_restoration_filter_unit_safe(
    env: &mut raw_rst::UnitStripeEnv,
    lim: RestorationTileLimits,
    unit_rtype: RestorationType,
    plane_h: i32,
    ss_x: i32,
    ss_y: i32,
    highbd: i32,
    bit_depth: i32,
    optimized_lr: i32,
) {
    let unit_h = lim.v_end - lim.v_start;
    let unit_w = lim.h_end - lim.h_start;
    if unit_rtype as u32 == RESTORE_NONE as u32 {
        env.copy_none(unit_w, unit_h);
        return;
    }
    let is_sgr = unit_rtype as u32 == RESTORE_SGRPROJ as u32;
    let filter_idx = 2 * highbd + i32::from(is_sgr);
    c_assert!(
        filter_idx < 4,
        c"filter_idx < NUM_STRIPE_FILTERS",
        c"upstream/aom/av1/common/restoration.c",
        1009,
        c"av1_loop_restoration_filter_unit"
    );
    if highbd == 0 {
        if is_sgr {
            c_assert!(
                bit_depth == 8,
                c"bit_depth == 8",
                c"upstream/aom/av1/common/restoration.c",
                911,
                c"sgrproj_filter_stripe"
            );
        } else {
            c_assert!(
                bit_depth == 8,
                c"bit_depth == 8",
                c"upstream/aom/av1/common/restoration.c",
                398,
                c"wiener_filter_stripe"
            );
        }
    }
    let procunit_width = RESTORATION_PROC_UNIT_SIZE >> ss_x;
    let full_stripe_height = RESTORATION_PROC_UNIT_SIZE >> ss_y;
    let runit_offset = RESTORATION_UNIT_OFFSET >> ss_y;
    let wiener_cp = get_conv_params_wiener(if highbd != 0 { bit_depth } else { 8 });

    let mut remaining_stripes = lim;
    let mut i = 0;
    while i < unit_h {
        remaining_stripes.v_start = lim.v_start + i;
        let (copy_above, copy_below) =
            get_stripe_boundary_info_safe(remaining_stripes.v_start, plane_h, ss_y);
        let frame_stripe = (remaining_stripes.v_start + runit_offset) / full_stripe_height;
        let rsb_row = RESTORATION_CTX_VERT * frame_stripe;
        let nominal_stripe_height =
            full_stripe_height - if frame_stripe == 0 { runit_offset } else { 0 };
        let h = nominal_stripe_height.min(remaining_stripes.v_end - remaining_stripes.v_start);

        if highbd != 0 {
            env.with_boundary::<u16>(&remaining_stripes, h, rsb_row, |d, ab, bl, lb| {
                setup_stripe_boundary_safe(
                    &remaining_stripes,
                    d,
                    ab,
                    bl,
                    lb,
                    rsb_row,
                    h,
                    copy_above,
                    copy_below,
                    optimized_lr,
                );
            });
        } else {
            env.with_boundary::<u8>(&remaining_stripes, h, rsb_row, |d, ab, bl, lb| {
                setup_stripe_boundary_safe(
                    &remaining_stripes,
                    d,
                    ab,
                    bl,
                    lb,
                    rsb_row,
                    h,
                    copy_above,
                    copy_below,
                    optimized_lr,
                );
            });
        }

        let mut j = 0;
        while j < unit_w {
            let call = if is_sgr {
                let w = procunit_width.min(unit_w - j);
                raw_rst::StripeCall::Sgr {
                    row_off: i as isize,
                    col: j,
                    w,
                    h,
                    bd: bit_depth,
                }
            } else {
                let w = procunit_width.min((unit_w - j + 15) & !15);
                if highbd != 0 {
                    raw_rst::StripeCall::WienerHbd {
                        row_off: i as isize,
                        col: j,
                        w,
                        h,
                        cp: &wiener_cp,
                        bd: bit_depth,
                    }
                } else {
                    raw_rst::StripeCall::Wiener8 {
                        row_off: i as isize,
                        col: j,
                        w,
                        h,
                        cp: &wiener_cp,
                    }
                }
            };
            env.run_stripe(call);
            j += procunit_width;
        }

        if highbd != 0 {
            env.with_boundary::<u16>(&remaining_stripes, h, rsb_row, |d, _, _, lb| {
                restore_stripe_boundary_safe(
                    &remaining_stripes,
                    d,
                    lb,
                    h,
                    copy_above,
                    copy_below,
                    optimized_lr,
                );
            });
        } else {
            env.with_boundary::<u8>(&remaining_stripes, h, rsb_row, |d, _, _, lb| {
                restore_stripe_boundary_safe(
                    &remaining_stripes,
                    d,
                    lb,
                    h,
                    copy_above,
                    copy_below,
                    optimized_lr,
                );
            });
        }
        i += h;
    }
}

// SAFETY: caller guarantees `limits`, `rui`, `rsb`, `rlbs`, `tmpbuf`,
// `error_info`, and `data8`/`dst8` are valid for this restoration unit, and
// `rlbs`/`tmpbuf` and the destination unit region are exclusively owned by this thread.
pub unsafe extern "C-unwind" fn av1_loop_restoration_filter_unit(
    lim: *const RestorationTileLimits,
    rui: *const RestorationUnitInfo,
    rsb: *const RestorationStripeBoundaries,
    rlbs: *mut RestorationLineBuffers,
    _pw: i32,
    ph: i32,
    sx: i32,
    sy: i32,
    hbd: i32,
    bd: i32,
    d8: *mut u8,
    st: i32,
    dst8: *mut u8,
    ds: i32,
    tb: *mut i32,
    opt: i32,
    err: *mut aom_internal_error_info,
) {
    let (l, rt) = (*lim, (&raw const (*rui).restoration_type).read());
    let mut e =
        raw_rst::UnitStripeEnv::new(l, ph, rui, rsb, rlbs, d8, st, dst8, ds, tb, err, hbd != 0);
    loop_restoration_filter_unit_safe(&mut e, l, rt, ph, sx, sy, hbd, bd, opt);
}

// SAFETY: caller guarantees `priv_0` points to a valid `FilterFrameCtxt` and
// `limits`, `tmpbuf`, `rlbs`, and `error_info` satisfy
// `av1_loop_restoration_filter_unit` for `rest_unit_idx`.
unsafe extern "C-unwind" fn filter_frame_on_unit(
    l: *const RestorationTileLimits,
    i: i32,
    p: *mut core::ffi::c_void,
    t: *mut i32,
    lb: *mut RestorationLineBuffers,
    e: *mut aom_internal_error_info,
) {
    use av1_loop_restoration_filter_unit as fu;
    let c = *(p as *const FilterFrameCtxt);
    let u = (&raw const (*c.rsi).unit_info).read().offset(i as isize);
    let (b, o) = (
        &raw const (*c.rsi).boundaries,
        (&raw const (*c.rsi).optimized_lr).read(),
    );
    let (w, h, x, y, hb, bd) = (c.plane_w, c.plane_h, c.ss_x, c.ss_y, c.highbd, c.bit_depth);
    let (d, ds, q, qs) = (c.data8, c.data_stride, c.dst8, c.dst_stride);
    fu(l, u, b, lb, w, h, x, y, hb, bd, d, ds, q, qs, t, o, e);
}

fn filter_frame_init_safe(env: &mut raw_rst::FrameEnv, optimized_lr: i32, num_planes: i32) {
    let (w, h, ss_x, ss_y, hbd, align) = env.with_snap(|s| {
        (
            s.crop_w[0],
            s.crop_h[0],
            s.seq.subsampling_x,
            s.seq.subsampling_y,
            i32::from(s.seq.use_highbitdepth),
            s.byte_alignment,
        )
    });
    env.ffi(raw_rst::FrameFfi::ReallocAndBind(
        w,
        h,
        ss_x,
        ss_y,
        hbd,
        align,
        num_planes as usize,
    ));
    for plane in 0..num_planes as usize {
        let extend_args = env.with_snap(|s| {
            s.rst_info[plane].optimized_lr = optimized_lr;
            if s.rst_info[plane].frame_restoration_type as u32 == RESTORE_NONE as u32 {
                return None;
            }
            let is_uv = usize::from(plane > 0);
            let (pw, ph) = upsampled_plane_size(
                s.superres_upscaled_width,
                s.height,
                s.seq.subsampling_x,
                s.seq.subsampling_y,
                is_uv as i32,
            );
            c_assert!(
                pw == s.crop_w[is_uv],
                c"plane_w == frame->crop_widths[is_uv]",
                c"upstream/aom/av1/common/restoration.c",
                1105,
                c"av1_loop_restoration_filter_frame_init"
            );
            c_assert!(
                ph == s.crop_h[is_uv],
                c"plane_h == frame->crop_heights[is_uv]",
                c"upstream/aom/av1/common/restoration.c",
                1106,
                c"av1_loop_restoration_filter_frame_init"
            );
            let data_stride = s.strides[is_uv];
            let pc = &mut s.lr_ctxt.expect("lr_ctxt").ctxt[plane];
            pc.ss_x = i32::from(is_uv != 0 && s.seq.subsampling_x != 0);
            pc.ss_y = i32::from(is_uv != 0 && s.seq.subsampling_y != 0);
            pc.plane_w = pw;
            pc.plane_h = ph;
            pc.highbd = hbd;
            pc.bit_depth = s.seq.bit_depth as i32;
            pc.data_stride = data_stride;
            pc.dst_stride = s.rst_strides[is_uv];
            Some((pw, ph, data_stride))
        });
        if let Some((pw, ph, stride)) = extend_args {
            env.ffi(raw_rst::FrameFfi::ExtendPlane(plane, pw, ph, stride, hbd));
        }
    }
}

// SAFETY: caller guarantees `lr_ctxt`, `frame`, and `cm` are valid pointers
// with `cm.seq_params` and `cm.error` initialized.
pub unsafe extern "C-unwind" fn av1_loop_restoration_filter_frame_init(
    lr_ctxt: *mut AV1LrStruct,
    frame: *mut YV12_BUFFER_CONFIG,
    cm: *mut AV1_COMMON,
    optimized_lr: i32,
    num_planes: i32,
) {
    let mut env = raw_rst::FrameEnv::new(frame, cm, lr_ctxt);
    filter_frame_init_safe(&mut env, optimized_lr, num_planes);
}

fn filter_frame_safe(env: &mut raw_rst::FrameEnv, optimized_lr: i32) {
    let (all_lossless, num_planes) = env.with_snap(|s| (s.all_lossless, s.num_planes));
    c_assert!(
        !all_lossless,
        c"!cm->features.all_lossless",
        c"upstream/aom/av1/common/restoration.c",
        1200,
        c"av1_loop_restoration_filter_frame"
    );
    filter_frame_init_safe(env, optimized_lr, num_planes);
    for plane in 0..num_planes {
        let info = env.with_snap(|s| {
            let rsi = &s.rst_info[plane as usize];
            if rsi.frame_restoration_type as u32 == RESTORE_NONE as u32 {
                return None;
            }
            let is_uv = i32::from(plane > 0);
            let ss_y = i32::from(is_uv != 0 && s.seq.subsampling_y != 0);
            let (pw, ph) = upsampled_plane_size(
                s.superres_upscaled_width,
                s.height,
                s.seq.subsampling_x,
                s.seq.subsampling_y,
                is_uv,
            );
            Some((
                rsi.horz_units,
                rsi.vert_units,
                rsi.restoration_unit_size,
                ss_y,
                pw,
                ph,
            ))
        });
        let Some((hu, vu, us, ss_y, pw, ph)) = info else {
            continue;
        };
        let ext_size = us * 3 / 2;
        let voffset = RESTORATION_UNIT_OFFSET >> ss_y;
        let (mut y0, mut i) = (0, 0);
        while y0 < ph {
            let rem = ph - y0;
            let h = if rem < ext_size { rem } else { us };
            let v_end = y0 + h;
            c_assert!(
                v_end <= ph,
                c"limits.v_end <= plane_h",
                c"upstream/aom/av1/common/restoration.c",
                1167,
                c"foreach_rest_unit_in_plane"
            );
            let lim = RestorationTileLimits {
                h_start: 0,
                h_end: 0,
                v_start: (y0 - voffset).max(0),
                v_end: if v_end < ph { v_end - voffset } else { v_end },
            };
            env.ffi(raw_rst::FrameFfi::RunRow(plane, pw, i, us, hu, vu, lim));
            y0 += h;
            i += 1;
        }
    }
    c_assert!(
        num_planes <= 3,
        c"num_planes <= 3",
        c"upstream/aom/av1/common/restoration.c",
        1134,
        c"loop_restoration_copy_planes"
    );
    for plane in 0..num_planes as usize {
        let dims = env.with_snap(|s| {
            if s.rst_info[plane].frame_restoration_type as u32 == RESTORE_NONE as u32 {
                return None;
            }
            let pc = &s.lr_ctxt.expect("lr_ctxt").ctxt[plane];
            Some((pc.plane_w, pc.plane_h))
        });
        if let Some((pw, ph)) = dims {
            env.ffi(raw_rst::FrameFfi::CopyPlane(plane, pw, ph));
        }
    }
}

// SAFETY: caller guarantees `frame`, `cm`, and `lr_ctxt` (pointing to a valid
// `AV1LrStruct`) are valid and `cm.features.all_lossless` is false.
pub unsafe extern "C-unwind" fn av1_loop_restoration_filter_frame(
    frame: *mut YV12_BUFFER_CONFIG,
    cm: *mut AV1_COMMON,
    optimized_lr: i32,
    lr_ctxt: *mut core::ffi::c_void,
) {
    let mut env = raw_rst::FrameEnv::new(frame, cm, lr_ctxt as *mut AV1LrStruct);
    filter_frame_safe(&mut env, optimized_lr);
}

#[inline]
fn next_rest_unit_x(x0: i32, plane_w: i32, unit_size: i32) -> (i32, i32) {
    let rem = plane_w - x0;
    let w = if rem < unit_size * 3 / 2 {
        rem
    } else {
        unit_size
    };
    let h_end = x0 + w;
    c_assert!(
        h_end <= plane_w,
        c"limits->h_end <= plane_w",
        c"upstream/aom/av1/common/restoration.c",
        1228,
        c"av1_foreach_rest_unit_in_row"
    );
    (w, h_end)
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn foreach_rest_unit_in_row_safe(
    lim: &mut RestorationTileLimits,
    dims: (i32, i32, i32, i32, i32),
    mut sync_read: impl FnMut(i32, i32),
    mut should_exit: impl FnMut() -> bool,
    mut on_unit: impl FnMut(&mut RestorationTileLimits, i32),
    mut sync_write: impl FnMut(i32),
) {
    let (pw, rn, us, hu, vu) = dims;
    let (mut x0, mut j) = (0, 0);
    while x0 < pw {
        let (w, h_end) = next_rest_unit_x(x0, pw, us);
        (lim.h_start, lim.h_end) = (x0, h_end);
        sync_read(rn, j);
        if rn + 1 < vu {
            sync_read(rn + 2, j);
        }
        if should_exit() {
            return;
        }
        on_unit(lim, rn * hu + j);
        sync_write(j);
        (x0, j) = (x0 + w, j + 1);
    }
}

// SAFETY: caller guarantees `limits` is exclusively owned by this thread,
// `on_rest_unit`, `on_sync_read`, and `on_sync_write` are non-null, `tmpbuf`
// and `rlbs` are thread-local scratch buffers, and `lr_sync` (when non-null
// with `num_workers > 1`) has an initialized `job_mutex`.
pub unsafe extern "C-unwind" fn av1_foreach_rest_unit_in_row(
    lim: *mut RestorationTileLimits,
    pw: i32,
    on: rest_unit_visitor_t,
    rn: i32,
    us: i32,
    hu: i32,
    vu: i32,
    pl: i32,
    pv: *mut core::ffi::c_void,
    tb: *mut i32,
    lb: *mut RestorationLineBuffers,
    sr: sync_read_fn_t,
    sw: sync_write_fn_t,
    ls: *mut AV1LrSyncData,
    er: *mut aom_internal_error_info,
) {
    use crate::platform::{sync_op, SyncOp as S};
    let (rf, wf, uf, lp) = (sr.unwrap(), sw.unwrap(), on.unwrap(), ls.cast());
    let mt = !ls.is_null() && (&raw const (*ls).num_workers).read() > 1;
    let chk = || {
        mt && {
            let m = (&raw const (*ls).job_mutex).read();
            sync_op(S::MutexLock(m));
            let e = (&raw const (*ls).lr_mt_exit).read();
            sync_op(S::MutexUnlock(m));
            e
        }
    };
    let (rd, wr) = (|r, c| rf(lp, r, c, pl), |c| wf(lp, rn, c, hu, pl));
    let u = |l: &mut _, i| uf(l, i, pv, tb, lb, er);
    foreach_rest_unit_in_row_safe(&mut *lim, (pw, rn, us, hu, vu), rd, chk, u, wr);
}

pub extern "C-unwind" fn av1_lr_sync_read_dummy(
    _lr_sync: *mut core::ffi::c_void,
    _r: i32,
    _c: i32,
    _plane: i32,
) {
}

pub extern "C-unwind" fn av1_lr_sync_write_dummy(
    _lr_sync: *mut core::ffi::c_void,
    _r: i32,
    _c: i32,
    _sb_cols: i32,
    _plane: i32,
) {
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn compute_lr_corners_in_sb(
    ptrs_non_null: bool,
    all_lossless: bool,
    plane: i32,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    sb_size: BLOCK_SIZE,
    size: i32,
    horz_units: i32,
    vert_units: i32,
    subsampling_x: i32,
    subsampling_y: i32,
    superres_scaled: bool,
    superres_denom: i32,
) -> Option<(i32, i32, i32, i32)> {
    c_assert!(
        ptrs_non_null,
        c"rcol0 && rcol1 && rrow0 && rrow1",
        c"upstream/aom/av1/common/restoration.c",
        1281,
        c"av1_loop_restoration_corners_in_sb"
    );
    if bsize != sb_size {
        return None;
    }
    c_assert!(
        !all_lossless,
        c"!cm->features.all_lossless",
        c"upstream/aom/av1/common/restoration.c",
        1285,
        c"av1_loop_restoration_corners_in_sb"
    );
    let is_uv = plane > 0;
    let ss_x = i32::from(is_uv && subsampling_x != 0);
    let ss_y = i32::from(is_uv && subsampling_y != 0);
    let mi_row1 = mi_row + i32::from(mi_size_high[bsize as usize]);
    let mi_col1 = mi_col + i32::from(mi_size_wide[bsize as usize]);
    let mi_size_x = MI_SIZE >> ss_x;
    let mi_size_y = MI_SIZE >> ss_y;
    let (mi_to_num_x, denom_x) = if superres_scaled {
        (mi_size_x * superres_denom, size * SCALE_NUMERATOR)
    } else {
        (mi_size_x, size)
    };
    let mi_to_num_y = mi_size_y;
    let denom_y = size;
    let rnd_x = denom_x - 1;
    let rnd_y = denom_y - 1;
    let c0 = (mi_col * mi_to_num_x + rnd_x) / denom_x;
    let r0 = (mi_row * mi_to_num_y + rnd_y) / denom_y;
    let c1 = ((mi_col1 * mi_to_num_x + rnd_x) / denom_x).min(horz_units);
    let r1 = ((mi_row1 * mi_to_num_y + rnd_y) / denom_y).min(vert_units);
    Some((c0, c1, r0, r1))
}

#[inline]
fn compute_lr_corners_refs(
    cm: &AV1Common,
    sq: &SequenceHeader,
    sr: bool,
    ok: bool,
    p: i32,
    mr: i32,
    mc: i32,
    bs: BLOCK_SIZE,
) -> Option<(i32, i32, i32, i32)> {
    let rsi = &cm.rst_info[p as usize];
    compute_lr_corners_in_sb(
        ok,
        cm.features.all_lossless,
        p,
        mr,
        mc,
        bs,
        sq.sb_size,
        rsi.restoration_unit_size,
        rsi.horz_units,
        rsi.vert_units,
        sq.subsampling_x,
        sq.subsampling_y,
        sr,
        i32::from(cm.superres_scale_denominator),
    )
}

// SAFETY: caller guarantees `cm` and `(*cm).seq_params` are valid for reading,
// and `rcol0`, `rcol1`, `rrow0`, `rrow1` are valid writable `i32` pointers.
pub unsafe extern "C-unwind" fn av1_loop_restoration_corners_in_sb(
    cm: *const AV1Common,
    p: i32,
    mr: i32,
    mc: i32,
    bs: BLOCK_SIZE,
    c0: *mut i32,
    c1: *mut i32,
    r0: *mut i32,
    r1: *mut i32,
) -> i32 {
    let ok = !c0.is_null() && !c1.is_null() && !r0.is_null() && !r1.is_null();
    let sr = av1_superres_scaled(cm) != 0;
    let res = compute_lr_corners_refs(&*cm, &*(*cm).seq_params, sr, ok, p, mr, mc, bs);
    let Some((a, b, c, d)) = res else { return 0 };
    (c0.write(a), c1.write(b), r0.write(c), r1.write(d));
    i32::from(a < b && c < d)
}

fn extend_lines_safe<T: Copy>(
    buf: &mut raw_rst::MutRows<'_, T>,
    width: i32,
    height: i32,
    extend: i32,
) {
    if width <= 0 || height <= 0 || extend <= 0 {
        return;
    }
    let (w, ext, ext_i) = (width as usize, extend as usize, extend as isize);
    for i in 0..height as isize {
        let (first, last) = {
            let r = buf.row_read(i, 0, w);
            (r[0], r[w - 1])
        };
        fill_uninit(buf.row_uninit_mut(i, -ext_i, ext), first);
        fill_uninit(buf.row_uninit_mut(i, w as isize, ext), last);
    }
}

fn finish_deblock_boundary_safe<T: Copy>(
    upscaled_width: i32,
    lines_to_save: i32,
    superres: bool,
    src: &raw_rst::SrcRows<'_, T>,
    bdry: &mut raw_rst::MutRows<'_, T>,
) {
    c_assert!(
        lines_to_save == 1 || lines_to_save == 2,
        c"lines_to_save == 1 || lines_to_save == 2",
        c"upstream/aom/av1/common/restoration.c",
        1377,
        c"save_deblock_boundary_lines"
    );
    if !superres {
        copy_rest_unit_safe(upscaled_width, lines_to_save, src, bdry);
    }
    if lines_to_save == 1 {
        let w = upscaled_width as usize;
        let seed = bdry.row_read(0, 0, 1)[0];
        let mut chunk = [seed; 256];
        let mut off = 0;
        while off < w {
            let n = (w - off).min(chunk.len());
            chunk[..n].copy_from_slice(bdry.row_read(0, off as isize, n));
            copy_slice_to_uninit(&chunk[..n], bdry.row_uninit_mut(1, off as isize, n));
            off += n;
        }
    }
    extend_lines_safe(
        bdry,
        upscaled_width,
        RESTORATION_CTX_VERT,
        RESTORATION_EXTRA_HORZ,
    );
}

fn finish_cdef_boundary_safe<T: Copy>(
    upscaled_width: i32,
    src: &raw_rst::SrcRows<'_, T>,
    bdry: &mut raw_rst::MutRows<'_, T>,
) {
    let w = upscaled_width as usize;
    let src_row = src.row(0, 0, w);
    for i in 0..RESTORATION_CTX_VERT as isize {
        copy_slice_to_uninit(src_row, bdry.row_uninit_mut(i, 0, w));
    }
    extend_lines_safe(
        bdry,
        upscaled_width,
        RESTORATION_CTX_VERT,
        RESTORATION_EXTRA_HORZ,
    );
}

/// Width of a plane in the stripe boundaries.
fn boundary_width(s: &raw_rst::FrameSnap<'_>, plane: i32) -> i32 {
    if s.superres_scaled {
        let ss_x = i32::from(plane > 0 && s.seq.subsampling_x != 0);
        (s.superres_upscaled_width + ss_x) >> ss_x
    } else {
        s.crop_w[usize::from(plane > 0)]
    }
}

/// Whether the last stripe of every plane fits into the stripe boundary buffers.
fn boundaries_fit(env: &mut raw_rst::FrameEnv) -> bool {
    env.with_snap(|s| {
        let bytes = if s.seq.use_highbitdepth != 0 { 2 } else { 1 };
        (0..s.num_planes).all(|plane| {
            let is_uv = plane > 0;
            let (_, plane_h) = upsampled_plane_size(
                s.superres_upscaled_width,
                s.height,
                s.seq.subsampling_x,
                s.seq.subsampling_y,
                i32::from(is_uv),
            );
            let ss_y = i32::from(is_uv && s.seq.subsampling_y != 0);
            let stripe_height = RESTORATION_PROC_UNIT_SIZE >> ss_y;
            let stripe_off = RESTORATION_UNIT_OFFSET >> ss_y;
            let stripes = (plane_h + stripe_off + stripe_height - 1) / stripe_height;
            let b = &s.rst_info[plane as usize].boundaries;
            let last_row = i64::from(RESTORATION_CTX_VERT) * i64::from(stripes) - 1;
            let row_len = boundary_width(&s, plane) + 2 * RESTORATION_EXTRA_HORZ;
            let end = last_row * i64::from(b.stripe_boundary_stride) + i64::from(row_len);
            !b.stripe_boundary_above.is_null()
                && !b.stripe_boundary_below.is_null()
                && b.stripe_boundary_stride > 0
                && end * bytes <= i64::from(b.stripe_boundary_size)
        })
    })
}

fn save_boundary_lines_safe(env: &mut raw_rst::FrameEnv, after_cdef: i32) {
    let (num_planes, hbd, sr) =
        env.with_snap(|s| (s.num_planes, s.seq.use_highbitdepth != 0, s.superres_scaled));
    for plane in 0..num_planes {
        let (ss_y, plane_h, plane_height, crop_h, up_w, sstr, bstr) = env.with_snap(|s| {
            let is_uv = usize::from(plane > 0);
            let ss_y = i32::from(is_uv != 0 && s.seq.subsampling_y != 0);
            let (_, plane_h) = upsampled_plane_size(
                s.superres_upscaled_width,
                s.height,
                s.seq.subsampling_x,
                s.seq.subsampling_y,
                is_uv as i32,
            );
            let plane_height = (s.height + ((1 << ss_y) >> 1)) >> ss_y;
            let up_w = boundary_width(&s, plane);
            (
                ss_y,
                plane_h,
                plane_height,
                s.crop_h[is_uv],
                up_w,
                s.strides[is_uv],
                s.rst_info[plane as usize].boundaries.stripe_boundary_stride,
            )
        });
        let stripe_height = RESTORATION_PROC_UNIT_SIZE >> ss_y;
        let stripe_off = RESTORATION_UNIT_OFFSET >> ss_y;
        let mut stripe_idx = 0;
        loop {
            let y0 = (stripe_idx * stripe_height - stripe_off).max(0);
            if y0 >= plane_h {
                break;
            }
            let y1 = ((stripe_idx + 1) * stripe_height - stripe_off).min(plane_h);
            let use_deblock_above = stripe_idx > 0;
            let use_deblock_below = y1 < plane_height;
            let boff = (RESTORATION_CTX_VERT * stripe_idx) as isize * bstr as isize
                + RESTORATION_EXTRA_HORZ as isize;
            let mut emit = |row: i32, is_above: bool, is_deblock: bool| {
                let lines = if is_deblock { 2.min(crop_h - row) } else { 1 };
                env.ffi(raw_rst::FrameFfi::SaveBoundary(raw_rst::BoundarySaveArgs {
                    plane,
                    row,
                    is_above,
                    is_deblock,
                    hbd,
                    sr,
                    up_w,
                    lines,
                    sstr,
                    bstr,
                    boff,
                }));
            };
            if after_cdef == 0 {
                if use_deblock_above {
                    emit(y0 - RESTORATION_CTX_VERT, true, true);
                }
                if use_deblock_below {
                    emit(y1, false, true);
                }
            } else {
                if !use_deblock_above {
                    emit(y0, true, false);
                }
                if !use_deblock_below {
                    emit(y1 - 1, false, false);
                }
            }
            stripe_idx += 1;
        }
    }
}

// SAFETY: caller guarantees `frame` and `cm` are valid with allocated
// restoration stripe boundary buffers for all active planes.
pub unsafe extern "C-unwind" fn av1_loop_restoration_save_boundary_lines(
    frame: *const YV12_BUFFER_CONFIG,
    cm: *mut AV1_COMMON,
    after_cdef: i32,
) {
    let mut env = raw_rst::FrameEnv::new(frame as *mut _, cm, core::ptr::null_mut());
    // The encoder does not allocate the buffers again for a new size if the last frame was
    // lossless. The original then writes behind them if the new frame needs more.
    if after_cdef == 0 && !boundaries_fit(&mut env) {
        av1_alloc_restoration_buffers(cm, true);
    }
    save_boundary_lines_safe(&mut env, after_cdef);
}

#[inline]
fn set_default_sgrproj_safe(sgrproj_info: &mut SgrprojInfo) {
    sgrproj_info.xqd[0] = (SGRPROJ_PRJ_MIN0 + SGRPROJ_PRJ_MAX0) / 2;
    sgrproj_info.xqd[1] = (SGRPROJ_PRJ_MIN1 + SGRPROJ_PRJ_MAX1) / 2;
}

#[inline]
fn set_default_wiener_safe(wiener_info: &mut WienerInfo) {
    let t0 = WIENER_FILT_TAP0_MIDV as i16;
    let t1 = WIENER_FILT_TAP1_MIDV as i16;
    let t2 = WIENER_FILT_TAP2_MIDV as i16;
    let center =
        (-2 * (WIENER_FILT_TAP2_MIDV + WIENER_FILT_TAP1_MIDV + WIENER_FILT_TAP0_MIDV)) as i16;
    let filter = [t0, t1, t2, center, t2, t1, t0];
    for (i, &val) in filter.iter().enumerate() {
        wiener_info.hfilter[i] = val;
        wiener_info.vfilter[i] = val;
    }
}

// SAFETY: caller guarantees `sgrproj_info` points to a valid writable
// `SgrprojInfo`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn set_default_sgrproj(sgrproj_info: *mut SgrprojInfo) {
    set_default_sgrproj_safe(&mut *sgrproj_info);
}

// SAFETY: caller guarantees `wiener_info` points to a valid writable
// `WienerInfo`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn set_default_wiener(wiener_info: *mut WienerInfo) {
    set_default_wiener_safe(&mut *wiener_info);
}

#[cfg(test)]
mod tests {
    use super::*;

    unsafe fn extend_frame_raw<T: Copy>(
        data: *mut T,
        width: i32,
        height: i32,
        stride: isize,
        border_horz: i32,
        border_vert: i32,
    ) {
        let (bh, bv, w, h) = (
            border_horz as isize,
            border_vert as isize,
            width as isize,
            height as isize,
        );
        let mut r = raw_rst::MutRows::new(data, raw_rst::rspan(stride, -bv, h + bv, -bh, w + bh));
        extend_frame_safe(&mut r, width, height, border_horz, border_vert);
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn setup_processing_stripe_boundary(
        limits: &RestorationTileLimits,
        rsb: *const RestorationStripeBoundaries,
        rsb_row: i32,
        use_highbd: i32,
        h: i32,
        data8: *mut u8,
        data_stride: i32,
        rlbs: *mut RestorationLineBuffers,
        copy_above: bool,
        copy_below: bool,
        opt: i32,
    ) {
        let mut env = raw_rst::UnitStripeEnv::new(
            *limits,
            limits.v_end,
            core::ptr::null(),
            rsb,
            rlbs,
            data8,
            data_stride,
            core::ptr::null_mut(),
            0,
            core::ptr::null_mut(),
            core::ptr::null_mut(),
            use_highbd != 0,
        );
        if use_highbd != 0 {
            env.with_boundary::<u16>(limits, h, rsb_row, |d, ab, bl, lb| {
                setup_stripe_boundary_safe(
                    limits, d, ab, bl, lb, rsb_row, h, copy_above, copy_below, opt,
                );
            });
        } else {
            env.with_boundary::<u8>(limits, h, rsb_row, |d, ab, bl, lb| {
                setup_stripe_boundary_safe(
                    limits, d, ab, bl, lb, rsb_row, h, copy_above, copy_below, opt,
                );
            });
        }
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn restore_processing_stripe_boundary(
        limits: &RestorationTileLimits,
        rlbs: *const RestorationLineBuffers,
        use_highbd: i32,
        h: i32,
        data8: *mut u8,
        data_stride: i32,
        copy_above: bool,
        copy_below: bool,
        opt: i32,
    ) {
        let x0 = (limits.h_start - RESTORATION_EXTRA_HORZ) as isize;
        let lw = (limits.h_end - limits.h_start + 2 * RESTORATION_EXTRA_HORZ) as isize;
        let (v0, ve) = (
            limits.v_start as isize,
            (limits.v_start + h + RESTORATION_BORDER) as isize,
        );
        let sp = raw_rst::rspan(
            data_stride as isize,
            v0 - RESTORATION_BORDER as isize,
            ve,
            x0,
            x0 + lw,
        );
        if use_highbd != 0 {
            let mut d = raw_rst::MutRows::new(CONVERT_TO_SHORTPTR(data8), sp);
            let mut lb =
                raw_rst::LineBufSave::from_ref(&mut *(rlbs as *mut RestorationLineBuffers));
            restore_stripe_boundary_safe(limits, &mut d, &mut lb, h, copy_above, copy_below, opt);
        } else {
            let mut d = raw_rst::MutRows::new(data8, sp);
            let mut lb =
                raw_rst::LineBufSave::from_ref(&mut *(rlbs as *mut RestorationLineBuffers));
            restore_stripe_boundary_safe(limits, &mut d, &mut lb, h, copy_above, copy_below, opt);
        }
    }

    #[test]
    fn lr_unit_count_decode_xq_and_defaults() {
        assert_eq!(av1_lr_count_units(64, 64), 1);
        assert_eq!(av1_lr_count_units(64, 95), 1);
        assert_eq!(av1_lr_count_units(64, 96), 2);
        assert_eq!(av1_lr_count_units(64, 256), 4);

        let mut xq = [0i32; 2];
        let xqd = [12i32, -8];
        // SAFETY: `xqd` and `xq` each hold 2 `i32` elements.
        unsafe {
            av1_decode_xq(xqd.as_ptr(), xq.as_mut_ptr(), &raw const av1_sgr_params[0]);
        }
        assert_eq!(xq[0], 12);
        assert_eq!(xq[1], (1 << SGRPROJ_PRJ_BITS) - 12 - (-8));

        // SAFETY: zero-initialized POD `WienerInfo`.
        let mut wiener: WienerInfo = unsafe { core::mem::zeroed() };
        let mut sgr = SgrprojInfo { ep: 0, xqd: [0; 2] };
        // SAFETY: `wiener` and `sgr` are valid mutable locals.
        unsafe {
            set_default_wiener(&raw mut wiener);
            set_default_sgrproj(&raw mut sgr);
        }
        assert_eq!(wiener.hfilter[..7], wiener.vfilter[..7]);
        assert_eq!(
            wiener.hfilter[..7]
                .iter()
                .map(|&v| i32::from(v))
                .sum::<i32>(),
            0
        );
        assert_eq!(sgr.xqd[0], (SGRPROJ_PRJ_MIN0 + SGRPROJ_PRJ_MAX0) / 2);
    }

    #[test]
    fn extend_frame_8bit_and_highbd_positive_and_negative_stride() {
        const W: usize = 6;
        const H: usize = 4;
        const BH: usize = 3;
        const BV: usize = 3;
        const STRIDE: usize = W + 2 * BH;

        let mut buf_pos = [0u8; (H + 2 * BV) * STRIDE];
        let mut buf_neg = [0u8; (H + 2 * BV) * STRIDE];
        for r in 0..H {
            for c in 0..W {
                let v = (r * 17 + c * 5 + 11) as u8;
                buf_pos[(BV + r) * STRIDE + BH + c] = v;
                buf_neg[(BV + H - 1 - r) * STRIDE + BH + c] = v;
            }
        }
        // SAFETY: both buffers have `BH` horizontal and `BV` vertical border elements around
        // `H x W`.
        unsafe {
            av1_extend_frame(
                buf_pos.as_mut_ptr().add(BV * STRIDE + BH),
                W as i32,
                H as i32,
                STRIDE as i32,
                BH as i32,
                BV as i32,
                0,
            );
            av1_extend_frame(
                buf_neg.as_mut_ptr().add((BV + H - 1) * STRIDE + BH),
                W as i32,
                H as i32,
                -(STRIDE as i32),
                BH as i32,
                BV as i32,
                0,
            );
        }
        for r in 0..(H + 2 * BV) {
            for c in 0..STRIDE {
                assert_eq!(
                    buf_pos[r * STRIDE + c],
                    buf_neg[(H + 2 * BV - 1 - r) * STRIDE + c]
                );
            }
        }
        // Verify corner replication matches (0, 0) pixel.
        assert_eq!(buf_pos[0], buf_pos[BV * STRIDE + BH]);

        // High-bitdepth direct raw helper (Miri-safe).
        let mut buf16 = [0u16; (H + 2 * BV) * STRIDE];
        for r in 0..H {
            for c in 0..W {
                buf16[(BV + r) * STRIDE + BH + c] = (r * 257 + c * 31 + 9) as u16;
            }
        }
        // SAFETY: `buf16` has `BH`/`BV` borders around `H x W`.
        unsafe {
            extend_frame_raw::<u16>(
                buf16.as_mut_ptr().add(BV * STRIDE + BH),
                W as i32,
                H as i32,
                STRIDE as isize,
                BH as i32,
                BV as i32,
            );
        }
        assert_eq!(buf16[0], buf16[BV * STRIDE + BH]);
        assert_eq!(
            buf16[(H + 2 * BV - 1) * STRIDE + STRIDE - 1],
            buf16[(BV + H - 1) * STRIDE + BH + W - 1]
        );
    }

    #[test]
    fn stripe_boundary_setup_and_restore_handle_uninit_rlbs() {
        const W: usize = 8;
        const H: usize = 8;
        const PAD: usize = RESTORATION_EXTRA_HORZ as usize;
        const STRIDE: usize = W + 2 * PAD;
        let limits = RestorationTileLimits {
            h_start: 0,
            h_end: W as i32,
            v_start: RESTORATION_BORDER,
            v_end: RESTORATION_BORDER + H as i32,
        };
        let mut frame = [0u8; (H + 2 * RESTORATION_BORDER as usize) * STRIDE];
        for (i, slot) in frame.iter_mut().enumerate() {
            *slot = ((i * 13 + 7) & 0xff) as u8;
        }
        let orig = frame;
        let mut above = [200u8; 2 * STRIDE];
        let mut below = [210u8; 2 * STRIDE];
        let rsb = RestorationStripeBoundaries {
            stripe_boundary_above: above.as_mut_ptr(),
            stripe_boundary_below: below.as_mut_ptr(),
            stripe_boundary_size: (2 * STRIDE) as i32,
            stripe_boundary_stride: STRIDE as i32,
        };
        for opt in [0, 1] {
            let mut rlbs = MaybeUninit::<RestorationLineBuffers>::uninit();
            // SAFETY: `frame` has `RESTORATION_BORDER` rows above/below and `PAD` columns on each
            // side, `rsb` covers 2 rows of `STRIDE` bytes, and `setup/restore` only touch
            // initialized slices via raw field projections into `rlbs`.
            unsafe {
                let data_base = frame.as_mut_ptr().add(PAD);
                setup_processing_stripe_boundary(
                    &limits,
                    &raw const rsb,
                    0,
                    0,
                    H as i32,
                    data_base,
                    STRIDE as i32,
                    rlbs.as_mut_ptr(),
                    true,
                    true,
                    opt,
                );
                restore_processing_stripe_boundary(
                    &limits,
                    rlbs.as_ptr(),
                    0,
                    H as i32,
                    data_base,
                    STRIDE as i32,
                    true,
                    true,
                    opt,
                );
            }
            assert_eq!(frame, orig, "opt={opt}");
        }
    }

    /// After a size change the rows can be longer than the stride, so the second one ends behind
    /// `2 * stride`. The buffer is `missing` samples too short for that.
    fn read_boundary_rows_longer_than_stride(missing: usize) {
        const W: usize = 8;
        const PAD: usize = RESTORATION_EXTRA_HORZ as usize;
        const ROW: usize = W + 2 * PAD;
        const BORDER: usize = RESTORATION_BORDER as usize;
        const STRIDE: usize = 10;
        let limits = RestorationTileLimits {
            h_start: 0,
            h_end: W as i32,
            v_start: RESTORATION_BORDER,
            v_end: RESTORATION_BORDER + W as i32,
        };
        let mut frame = [0u8; (W + 2 * BORDER) * ROW];
        let buffer_len = STRIDE + ROW - missing;
        let mut above: Vec<u8> = (1..).take(buffer_len).collect();
        let rsb = RestorationStripeBoundaries {
            stripe_boundary_above: above.as_mut_ptr(),
            stripe_boundary_below: above.as_mut_ptr(),
            stripe_boundary_size: buffer_len as i32,
            stripe_boundary_stride: STRIDE as i32,
        };
        let mut rlbs = MaybeUninit::<RestorationLineBuffers>::uninit();
        // SAFETY: `frame` has `RESTORATION_BORDER` rows above and below and `PAD` columns on each
        // side, and `rsb` describes the real length of `above`.
        unsafe {
            setup_processing_stripe_boundary(
                &limits,
                &raw const rsb,
                0,
                0,
                W as i32,
                frame.as_mut_ptr().add(PAD),
                ROW as i32,
                rlbs.as_mut_ptr(),
                true,
                false,
                0,
            );
        }
        for (row, start) in [(BORDER - 2, 0), (BORDER - 1, STRIDE)] {
            assert_eq!(frame[row * ROW..][..ROW], above[start..][..ROW]);
        }
    }

    #[test]
    fn boundary_rows_can_be_longer_than_the_stride() {
        read_boundary_rows_longer_than_stride(0);
    }

    #[test]
    #[should_panic(expected = "y < self.end_y")]
    fn boundary_rows_must_end_inside_the_buffer() {
        read_boundary_rows_longer_than_stride(1);
    }

    /// The buffers of a 64x128 frame have six rows with a stride of 96, so 576 bytes in the
    /// original. The last row of a wider frame can also use the padding behind them.
    #[test]
    fn stripe_boundaries_fit_up_to_the_end_of_the_padding() {
        use crate::av1::common::alloccommon::{
            av1_alloc_restoration_buffers, av1_free_restoration_buffers,
        };

        // SAFETY: zeroed POD structs; the buffers are allocated for `cm` and freed once.
        unsafe {
            let mut cm: Box<AV1_COMMON> = Box::new_zeroed().assume_init();
            let mut seq: SequenceHeader = MaybeUninit::zeroed().assume_init();
            let mut error: aom_internal_error_info = MaybeUninit::zeroed().assume_init();
            let mut frame: YV12_BUFFER_CONFIG = MaybeUninit::zeroed().assume_init();
            (seq.monochrome, error.setjmp) = (1, 1);
            (cm.seq_params, cm.error) = (&raw mut seq, &raw mut error);
            (cm.width, cm.superres_upscaled_width) = (64, 64);
            (cm.height, cm.superres_upscaled_height) = (128, 128);
            cm.mi_params.mi_rows = 32;
            av1_alloc_restoration_buffers(&raw mut *cm, false);
            let b = &cm.rst_info[0].boundaries;
            assert_eq!(
                (b.stripe_boundary_stride, b.stripe_boundary_size),
                (96, 576 + 32)
            );
            for (width, fits) in [
                (64, true),
                (88, true),
                (89, true),
                (120, true),
                (121, false),
            ] {
                (cm.width, cm.superres_upscaled_width) = (width, width);
                frame.c2rust_unnamed_1.crop_widths = [width; 2];
                frame.c2rust_unnamed_2.crop_heights = [128; 2];
                let mut env =
                    raw_rst::FrameEnv::new(&raw mut frame, &raw mut *cm, core::ptr::null_mut());
                assert_eq!(boundaries_fit(&mut env), fits, "{width}");
            }
            av1_free_restoration_buffers(&raw mut *cm);
        }
    }

    #[test]
    fn selfguided_restoration_scalar_8bit_dual_and_single_radius_and_negative_stride() {
        const W: usize = 8;
        const H: usize = 8;
        const BH: usize = SGRPROJ_BORDER_HORZ as usize;
        const BV: usize = SGRPROJ_BORDER_VERT as usize;
        const SSTRIDE: usize = 32;

        let mut dat = [0u8; (H + 2 * BV) * SSTRIDE];
        let mut dat_rev = [0u8; (H + 2 * BV) * SSTRIDE];
        for r in 0..(H + 2 * BV) {
            for c in 0..(W + 2 * BH) {
                let v = ((r * 21 + c * 13 + 30) & 0xff) as u8;
                dat[r * SSTRIDE + c] = v;
                dat_rev[(H + 2 * BV - 1 - r) * SSTRIDE + c] = v;
            }
        }

        let xqd = [16i32, -8];
        // eps=0 uses both radii, eps=10 uses only r[1], eps=14 uses only r[0].
        for eps in [0, 10, 14] {
            let mut flt0_pos = [MaybeUninit::<i32>::uninit(); H * W];
            let mut flt1_pos = [MaybeUninit::<i32>::uninit(); H * W];
            let mut flt0_neg = [MaybeUninit::<i32>::uninit(); H * W];
            let mut flt1_neg = [MaybeUninit::<i32>::uninit(); H * W];
            let params = &av1_sgr_params[eps as usize];
            // SAFETY: `dat`/`dat_rev` have `BH`/`BV` borders around `H x W` and `flt0`/`flt1`
            // have `H * W` writable `i32` slots.
            let (rc_pos, rc_neg) = unsafe {
                let rc_pos = av1_selfguided_restoration_c(
                    dat.as_ptr().add(BV * SSTRIDE + BH),
                    W as i32,
                    H as i32,
                    SSTRIDE as i32,
                    flt0_pos.as_mut_ptr().cast(),
                    flt1_pos.as_mut_ptr().cast(),
                    W as i32,
                    eps,
                    8,
                    0,
                );
                let rc_neg = av1_selfguided_restoration_c(
                    dat_rev.as_ptr().add((BV + H - 1) * SSTRIDE + BH),
                    W as i32,
                    H as i32,
                    -(SSTRIDE as i32),
                    flt0_neg.as_mut_ptr().cast(),
                    flt1_neg.as_mut_ptr().cast(),
                    W as i32,
                    eps,
                    8,
                    0,
                );
                (rc_pos, rc_neg)
            };
            assert_eq!(rc_pos, 0);
            assert_eq!(rc_neg, 0);
            let xq = decode_xq_safe(&xqd, params);
            let has_r0 = params.r[0] > 0;
            let has_r1 = params.r[1] > 0;
            for r in 0..H {
                let mut row_pos = [MaybeUninit::<u8>::uninit(); W];
                let mut row_neg = [MaybeUninit::<u8>::uninit(); W];
                // SAFETY: only active filter outputs (where `params.r[k] > 0`) are read.
                unsafe {
                    let f0p = if has_r0 {
                        core::slice::from_raw_parts(flt0_pos.as_ptr().add(r * W).cast::<i32>(), W)
                    } else {
                        &[]
                    };
                    let f1p = if has_r1 {
                        core::slice::from_raw_parts(flt1_pos.as_ptr().add(r * W).cast::<i32>(), W)
                    } else {
                        &[]
                    };
                    let f0n = if has_r0 {
                        core::slice::from_raw_parts(flt0_neg.as_ptr().add(r * W).cast::<i32>(), W)
                    } else {
                        &[]
                    };
                    let f1n = if has_r1 {
                        core::slice::from_raw_parts(flt1_neg.as_ptr().add(r * W).cast::<i32>(), W)
                    } else {
                        &[]
                    };
                    let src_pos = &dat[(BV + r) * SSTRIDE + BH..(BV + r) * SSTRIDE + BH + W];
                    let src_neg = &dat_rev
                        [(BV + H - 1 - r) * SSTRIDE + BH..(BV + H - 1 - r) * SSTRIDE + BH + W];
                    sgr_combine_row_u8(src_pos, f0p, f1p, &mut row_pos, has_r0, has_r1, xq, 8);
                    sgr_combine_row_u8(src_neg, f0n, f1n, &mut row_neg, has_r0, has_r1, xq, 8);
                    for c in 0..W {
                        assert_eq!(
                            row_pos[c].assume_init(),
                            row_neg[c].assume_init(),
                            "eps={eps} r={r} c={c}"
                        );
                    }
                }
            }
        }
    }

    #[cfg(not(miri))]
    #[test]
    fn selfguided_restoration_8bit_dual_and_single_radius_and_negative_stride() {
        crate::av1::common::av1_rtcd::av1_rtcd();
        // Width = 16 matches AVX2's 16-pixel batch size so `flt0`/`flt1` reads never overrun
        // past `width * height`; strides >= 32 with guard rows and 32-byte alignment keep
        // AVX2 16-byte stores and over-reads strictly within allocation bounds.
        const W: usize = 16;
        const H: usize = 8;
        const BH: usize = SGRPROJ_BORDER_HORZ as usize;
        const BV: usize = SGRPROJ_BORDER_VERT as usize;
        const SSTRIDE: usize = 48;
        const DSTRIDE: usize = 32;
        const GUARD_ROWS: usize = 2;

        let mut dat = crate::platform::Aligned32([0u8; (H + 2 * BV + 2 * GUARD_ROWS) * SSTRIDE]);
        let mut dat_rev =
            crate::platform::Aligned32([0u8; (H + 2 * BV + 2 * GUARD_ROWS) * SSTRIDE]);
        for r in 0..(H + 2 * BV) {
            for c in 0..(W + 2 * BH) {
                let v = ((r * 21 + c * 13 + 30) & 0xff) as u8;
                dat.0[(GUARD_ROWS + r) * SSTRIDE + c] = v;
                dat_rev.0[(GUARD_ROWS + H + 2 * BV - 1 - r) * SSTRIDE + c] = v;
            }
        }

        let xqd = [16i32, -8];
        // eps=0 uses both radii, eps=10 uses only r[1], eps=14 uses only r[0].
        for eps in [0, 10, 14] {
            let mut tmpbuf = vec![0i32; 2 * RESTORATION_UNITPELS_MAX as usize];
            let mut dst_pos =
                crate::platform::Aligned32([MaybeUninit::<u8>::uninit(); (H + 2) * DSTRIDE]);
            let mut dst_neg =
                crate::platform::Aligned32([MaybeUninit::<u8>::uninit(); (H + 2) * DSTRIDE]);
            // SAFETY: `dat`/`dat_rev` have `BH`/`BV` borders plus guard rows around `H x W`,
            // `tmpbuf` has `2 * RESTORATION_UNITPELS_MAX` `i32` slots, and `dst_pos`/`dst_neg`
            // have `DSTRIDE = 32` (>= 16) with guard rows for AVX2 16-byte stores.
            unsafe {
                let apply_sgr = av1_apply_selfguided_restoration.expect("rtcd initialized");
                assert_eq!(
                    apply_sgr(
                        dat.0.as_ptr().add((GUARD_ROWS + BV) * SSTRIDE + BH),
                        W as i32,
                        H as i32,
                        SSTRIDE as i32,
                        eps,
                        xqd.as_ptr(),
                        dst_pos.0.as_mut_ptr().add(DSTRIDE).cast(),
                        DSTRIDE as i32,
                        tmpbuf.as_mut_ptr(),
                        8,
                        0,
                    ),
                    0
                );
                assert_eq!(
                    apply_sgr(
                        dat_rev
                            .0
                            .as_ptr()
                            .add((GUARD_ROWS + BV + H - 1) * SSTRIDE + BH),
                        W as i32,
                        H as i32,
                        -(SSTRIDE as i32),
                        eps,
                        xqd.as_ptr(),
                        dst_neg.0.as_mut_ptr().add((1 + H - 1) * DSTRIDE).cast(),
                        -(DSTRIDE as i32),
                        tmpbuf.as_mut_ptr(),
                        8,
                        0,
                    ),
                    0
                );
            }
            for r in 0..H {
                for c in 0..W {
                    // SAFETY: initialized by `av1_apply_selfguided_restoration`.
                    let p = unsafe { dst_pos.0[(1 + r) * DSTRIDE + c].assume_init() };
                    let n = unsafe { dst_neg.0[(1 + H - 1 - r) * DSTRIDE + c].assume_init() };
                    assert_eq!(p, n, "eps={eps} r={r} c={c}");
                }
            }
        }
    }

    #[test]
    #[should_panic]
    fn line_buf_save_rejects_oob_slot_index() {
        // SAFETY: `RestorationLineBuffers` is POD and exclusively owned here.
        let mut rlbs: RestorationLineBuffers = unsafe { core::mem::zeroed() };
        let mut save = raw_rst::LineBufSave::<u8>::from_ref(&mut rlbs);
        save.copy_slot(
            true,
            RESTORATION_BORDER as usize,
            raw_rst::LineCopy::Save(&[1u8; 4]),
        );
    }

    #[test]
    #[should_panic]
    fn line_buf_save_rejects_oversized_slice() {
        // SAFETY: `RestorationLineBuffers` is POD and exclusively owned here.
        let mut rlbs: RestorationLineBuffers = unsafe { core::mem::zeroed() };
        let mut save = raw_rst::LineBufSave::<u8>::from_ref(&mut rlbs);
        let big = [0u8; 392 * 2 + 1];
        save.copy_slot(true, 0, raw_rst::LineCopy::Save(&big));
    }

    #[test]
    #[should_panic]
    fn unit_stripe_env_rejects_oob_height() {
        let mut src = [0u8; 64];
        let mut dst = [0u8; 64];
        let lim = RestorationTileLimits {
            h_start: 0,
            h_end: 8,
            v_start: 0,
            v_end: 8,
        };
        // SAFETY: `src` and `dst` cover 8x8; calling `copy_none(8, 16)` must panic.
        let mut env = unsafe {
            raw_rst::UnitStripeEnv::new(
                lim,
                8,
                core::ptr::null(),
                core::ptr::null(),
                core::ptr::null_mut(),
                src.as_mut_ptr(),
                8,
                dst.as_mut_ptr(),
                8,
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                false,
            )
        };
        env.copy_none(8, 16);
    }

    #[test]
    #[should_panic]
    fn unit_stripe_env_with_boundary_rejects_null_rlbs() {
        let mut src = [0u8; 256];
        let lim = RestorationTileLimits {
            h_start: 0,
            h_end: 8,
            v_start: 3,
            v_end: 11,
        };
        // SAFETY: null `rlbs` must panic inside `with_boundary`.
        let mut env = unsafe {
            raw_rst::UnitStripeEnv::new(
                lim,
                16,
                core::ptr::null(),
                core::ptr::null(),
                core::ptr::null_mut(),
                src.as_mut_ptr(),
                16,
                src.as_mut_ptr(),
                16,
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                false,
            )
        };
        env.with_boundary::<u8>(&lim, 8, 0, |_, _, _, _| {});
    }

    #[test]
    #[should_panic]
    fn frame_env_with_snap_rejects_null_cm() {
        // SAFETY: null `cm` must panic inside `with_snap` before dereferencing.
        let mut env = unsafe {
            raw_rst::FrameEnv::new(
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                core::ptr::null_mut(),
            )
        };
        env.with_snap(|_| {});
    }

    #[test]
    #[should_panic]
    fn src_rows_rejects_usize_max_len_wraparound() {
        let buf = [0u8; 16];
        // SAFETY: `buf` covers 4x4 readable bytes at stride 4.
        let rows = unsafe { raw_rst::SrcRows::new(buf.as_ptr(), raw_rst::rspan(4, 0, 4, 0, 4)) };
        let _ = rows.row(0, 1, usize::MAX);
    }

    #[test]
    #[should_panic]
    fn mut_rows_rejects_usize_max_len_wraparound() {
        let mut buf = [0u8; 16];
        // SAFETY: `buf` covers 4x4 writable bytes at stride 4.
        let mut rows =
            unsafe { raw_rst::MutRows::new(buf.as_mut_ptr(), raw_rst::rspan(4, 0, 4, 0, 4)) };
        let _ = rows.row_uninit_mut(0, 1, usize::MAX);
    }

    #[test]
    #[should_panic]
    fn unit_stripe_env_run_stripe_rejects_isize_max_row_off() {
        let mut src = [0u8; 64];
        let mut dst = [0u8; 64];
        let mut tmp = [0i32; 64];
        // SAFETY: zeroed POD `RestorationUnitInfo`.
        let rui: RestorationUnitInfo = unsafe { core::mem::zeroed() };
        let lim = RestorationTileLimits {
            h_start: 0,
            h_end: 8,
            v_start: 0,
            v_end: 8,
        };
        // SAFETY: buffers cover 8x8; `row_off = isize::MAX` must not wrap past assertion.
        let mut env = unsafe {
            raw_rst::UnitStripeEnv::new(
                lim,
                8,
                &raw const rui,
                core::ptr::null(),
                core::ptr::null_mut(),
                src.as_mut_ptr(),
                8,
                dst.as_mut_ptr(),
                8,
                tmp.as_mut_ptr(),
                core::ptr::null_mut(),
                false,
            )
        };
        env.run_stripe(raw_rst::StripeCall::Sgr {
            row_off: isize::MAX,
            col: 0,
            w: 4,
            h: 1,
            bd: 8,
        });
    }

    #[test]
    #[should_panic]
    fn frame_env_save_boundary_rejects_oob_row() {
        // SAFETY: zeroed POD `YV12_BUFFER_CONFIG` and `AV1_COMMON` with 8x8 plane.
        unsafe {
            let mut frame: YV12_BUFFER_CONFIG = core::mem::zeroed();
            let mut cm: Box<AV1_COMMON> = Box::new_zeroed().assume_init();
            let mut src = [0u8; 64];
            let mut bdry = [0u8; 64];
            frame.c2rust_unnamed_1.crop_widths = [8, 4];
            frame.c2rust_unnamed_2.crop_heights = [8, 4];
            frame.c2rust_unnamed_3.strides = [8, 4];
            frame.c2rust_unnamed_4.buffers[0] = src.as_mut_ptr();
            cm.rst_info[0].boundaries.stripe_boundary_above = bdry.as_mut_ptr();
            cm.rst_info[0].boundaries.stripe_boundary_stride = 16;
            cm.rst_info[0].boundaries.stripe_boundary_size = bdry.len() as i32;
            let mut env =
                raw_rst::FrameEnv::new(&raw mut frame, &raw mut *cm, core::ptr::null_mut());
            // `row = 8` with `lines = 2` exceeds `crop_heights[0] = 8`.
            env.ffi(raw_rst::FrameFfi::SaveBoundary(raw_rst::BoundarySaveArgs {
                plane: 0,
                row: 8,
                is_above: true,
                is_deblock: true,
                hbd: false,
                sr: false,
                up_w: 8,
                lines: 2,
                sstr: 8,
                bstr: 16,
                boff: RESTORATION_EXTRA_HORZ as isize,
            }));
        }
    }

    #[test]
    #[should_panic]
    fn frame_env_extend_plane_rejects_insufficient_subsampled_chroma_border() {
        // Luma border 4 on a 4:2:0 chroma plane gives chroma border `4 >> 1 = 2 < RESTORATION_BORDER (3)`.
        // SAFETY: zeroed POD `YV12_BUFFER_CONFIG`, `SequenceHeader`, and `AV1_COMMON`.
        unsafe {
            let mut frame: YV12_BUFFER_CONFIG = core::mem::zeroed();
            let mut seq: SequenceHeader = core::mem::zeroed();
            let mut cm: Box<AV1_COMMON> = Box::new_zeroed().assume_init();
            seq.subsampling_x = 1;
            seq.subsampling_y = 1;
            cm.seq_params = &raw mut seq;
            let mut chroma = [0u8; 16 * 16];
            frame.c2rust_unnamed_1.crop_widths = [8, 4];
            frame.c2rust_unnamed_2.crop_heights = [8, 4];
            frame.c2rust_unnamed_3.strides = [16, 16];
            frame.c2rust_unnamed_4.buffers[1] = chroma.as_mut_ptr().add(4 * 16 + 4);
            frame.border = 4;
            frame.subsampling_x = 1;
            frame.subsampling_y = 1;
            let mut env =
                raw_rst::FrameEnv::new(&raw mut frame, &raw mut *cm, core::ptr::null_mut());
            env.ffi(raw_rst::FrameFfi::ExtendPlane(1, 4, 4, 16, 0));
        }
    }
}
