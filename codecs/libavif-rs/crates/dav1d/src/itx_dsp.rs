/*
 * Copyright © 2018-2019, VideoLAN and dav1d authors
 * Copyright © 2018-2019, Two Orioles, LLC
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

//! Thin C-ABI DSP function-pointer adapters for [`crate::itx`].
//!
//! Keeps all `unsafe` pointer-to-slice boundary logic isolated here so
//! [`crate::itx`] stays under `#![forbid(unsafe_code)]`, while preserving
//! the `Dav1dInvTxfmDSPContext` table layout for SIMD dispatch and
//! `port-test-bridges` checkasm.

#![warn(unsafe_op_in_unsafe_fn)]
#![deny(clippy::undocumented_unsafe_blocks)]

use crate::b16::types::Dav1dInvTxfmDSPContext as Dav1dInvTxfmDSPContext16;
use crate::b8::types::Dav1dInvTxfmDSPContext as Dav1dInvTxfmDSPContext8;
use crate::common::scan::dav1d_init_last_nonzero_col_from_eob_tables;
use crate::common::tables::dav1d_txfm_dimensions;
use crate::itx::{self, Coef, DstRowsMut, Pixel};
use crate::types::{
    ADST_ADST, ADST_DCT, ADST_FLIPADST, DCT_ADST, DCT_DCT, DCT_FLIPADST, FLIPADST_ADST,
    FLIPADST_DCT, FLIPADST_FLIPADST, H_ADST, H_DCT, H_FLIPADST, IDTX, RTX_16X32, RTX_16X4,
    RTX_16X64, RTX_16X8, RTX_32X16, RTX_32X64, RTX_32X8, RTX_4X16, RTX_4X8, RTX_64X16, RTX_64X32,
    RTX_8X16, RTX_8X32, RTX_8X4, TX_16X16, TX_32X32, TX_4X4, TX_64X64, TX_8X8, V_ADST, V_DCT,
    V_FLIPADST, WHT_WHT,
};

trait DspPixel: Pixel {
    fn px_stride(byte_stride: isize) -> isize;
}

impl DspPixel for u8 {
    #[inline(always)]
    fn px_stride(byte_stride: isize) -> isize {
        byte_stride
    }
}

impl DspPixel for u16 {
    #[inline(always)]
    fn px_stride(byte_stride: isize) -> isize {
        assert!(byte_stride & 1 == 0, "odd stride of a 16-bit plane");
        byte_stride >> 1
    }
}

struct RawDstRowsMut<P> {
    base: *mut P,
    px_stride: isize,
    width: usize,
    height: usize,
}

impl<P> DstRowsMut<P> for RawDstRowsMut<P> {
    #[inline(always)]
    fn row_mut(&mut self, y: usize) -> &mut [P] {
        assert!(y < self.height);
        // SAFETY: Caller guarantees `base` points to `height` initialized,
        // writable rows of `width` samples separated by `px_stride` (which may
        // be negative), disjoint from `coeff`. `y` is widened to `isize` before
        // multiplying by `px_stride`.
        unsafe {
            let row = self.base.offset(y as isize * self.px_stride);
            core::slice::from_raw_parts_mut(row, self.width)
        }
    }
}

/// Shared adapter for all 2D inverse transforms (`DCT`/`ADST`/`FLIPADST`/`IDTX`).
///
/// # Safety
/// - `dst` must point to `h` initialized, writable rows of `w` pixels separated
///   by `stride` bytes (which may be negative and must be even for `u16`).
/// - `coeff` must point to `min(w, 32) * min(h, 32)` initialized coefficients
///   (or at least 1 coefficient when `eob == 0 && TXTP == DCT_DCT`), disjoint
///   from `dst`.
#[inline(always)]
unsafe fn dispatch_inv_txfm_add<
    P: DspPixel,
    C: Coef,
    const TX: usize,
    const SHIFT: u8,
    const TXTP: usize,
>(
    dst: *mut P,
    stride: isize,
    coeff: *mut C,
    eob: i32,
    bitdepth_max: i32,
) {
    let t_dim = &dav1d_txfm_dimensions[TX];
    let w = 4 * usize::from(t_dim.w);
    let h = 4 * usize::from(t_dim.h);
    let sw = w.min(32);
    let sh = h.min(32);
    let coeff_len = if eob == 0 && TXTP == DCT_DCT as usize {
        1
    } else {
        sw * sh
    };
    let mut dst_rows = RawDstRowsMut {
        base: dst,
        px_stride: P::px_stride(stride),
        width: w,
        height: h,
    };
    // SAFETY: Caller guarantees `coeff` is initialized and writable for
    // `coeff_len` elements and disjoint from `dst`.
    let coeff_slice = unsafe { core::slice::from_raw_parts_mut(coeff, coeff_len) };
    itx::inv_txfm_add(
        &mut dst_rows,
        coeff_slice,
        eob,
        TX,
        SHIFT,
        TXTP,
        bitdepth_max,
    );
}

/// C-ABI `itxfm_fn` entry point for 8-bit DSP slots.
unsafe extern "C" fn inv_txfm_add_8bpc_c<const TX: usize, const SHIFT: u8, const TXTP: usize>(
    dst: *mut u8,
    stride: isize,
    coeff: *mut i16,
    eob: i32,
) {
    // SAFETY: Caller upholds the 8-bit `itxfm_fn` DSP contract.
    unsafe {
        dispatch_inv_txfm_add::<u8, i16, TX, SHIFT, TXTP>(dst, stride, coeff, eob, 255);
    }
}

/// C-ABI `itxfm_fn` entry point for 10/12-bit DSP slots.
unsafe extern "C" fn inv_txfm_add_16bpc_c<const TX: usize, const SHIFT: u8, const TXTP: usize>(
    dst: *mut u16,
    stride: isize,
    coeff: *mut i32,
    eob: i32,
    bitdepth_max: i32,
) {
    // SAFETY: Caller upholds the 16-bit `itxfm_fn` DSP contract.
    unsafe {
        dispatch_inv_txfm_add::<u16, i32, TX, SHIFT, TXTP>(dst, stride, coeff, eob, bitdepth_max);
    }
}

/// C-ABI `itxfm_fn` entry point for 8-bit 4x4 Walsh-Hadamard transform.
unsafe extern "C" fn inv_txfm_add_wht_wht_4x4_8bpc_c(
    dst: *mut u8,
    stride: isize,
    coeff: *mut i16,
    _eob: i32,
) {
    let mut dst_rows = RawDstRowsMut {
        base: dst,
        px_stride: stride,
        width: 4,
        height: 4,
    };
    // SAFETY: Caller guarantees `coeff` holds 16 writable coefficients disjoint from `dst`.
    let coeff_slice = unsafe { core::slice::from_raw_parts_mut(coeff, 16) };
    itx::inv_txfm_add_wht_wht_4x4(&mut dst_rows, coeff_slice, 255);
}

/// C-ABI `itxfm_fn` entry point for 10/12-bit 4x4 Walsh-Hadamard transform.
unsafe extern "C" fn inv_txfm_add_wht_wht_4x4_16bpc_c(
    dst: *mut u16,
    stride: isize,
    coeff: *mut i32,
    _eob: i32,
    bitdepth_max: i32,
) {
    let mut dst_rows = RawDstRowsMut {
        base: dst,
        px_stride: u16::px_stride(stride),
        width: 4,
        height: 4,
    };
    // SAFETY: Caller guarantees `coeff` holds 16 writable coefficients disjoint from `dst`.
    let coeff_slice = unsafe { core::slice::from_raw_parts_mut(coeff, 16) };
    itx::inv_txfm_add_wht_wht_4x4(&mut dst_rows, coeff_slice, bitdepth_max);
}

macro_rules! assign_itx1 {
    ($table:expr, $fn_name:ident, $tx:ident, $shift:expr) => {{
        const TX_IDX: usize = $tx as usize;
        $table[TX_IDX][DCT_DCT as usize] = Some($fn_name::<TX_IDX, $shift, { DCT_DCT as usize }>);
    }};
}

macro_rules! assign_itx2 {
    ($table:expr, $fn_name:ident, $tx:ident, $shift:expr) => {{
        const TX_IDX: usize = $tx as usize;
        assign_itx1!($table, $fn_name, $tx, $shift);
        $table[TX_IDX][IDTX as usize] = Some($fn_name::<TX_IDX, $shift, { IDTX as usize }>);
    }};
}

macro_rules! assign_itx12 {
    ($table:expr, $fn_name:ident, $tx:ident, $shift:expr) => {{
        const TX_IDX: usize = $tx as usize;
        assign_itx2!($table, $fn_name, $tx, $shift);
        $table[TX_IDX][DCT_ADST as usize] = Some($fn_name::<TX_IDX, $shift, { DCT_ADST as usize }>);
        $table[TX_IDX][ADST_DCT as usize] = Some($fn_name::<TX_IDX, $shift, { ADST_DCT as usize }>);
        $table[TX_IDX][ADST_ADST as usize] =
            Some($fn_name::<TX_IDX, $shift, { ADST_ADST as usize }>);
        $table[TX_IDX][ADST_FLIPADST as usize] =
            Some($fn_name::<TX_IDX, $shift, { ADST_FLIPADST as usize }>);
        $table[TX_IDX][FLIPADST_ADST as usize] =
            Some($fn_name::<TX_IDX, $shift, { FLIPADST_ADST as usize }>);
        $table[TX_IDX][DCT_FLIPADST as usize] =
            Some($fn_name::<TX_IDX, $shift, { DCT_FLIPADST as usize }>);
        $table[TX_IDX][FLIPADST_DCT as usize] =
            Some($fn_name::<TX_IDX, $shift, { FLIPADST_DCT as usize }>);
        $table[TX_IDX][FLIPADST_FLIPADST as usize] =
            Some($fn_name::<TX_IDX, $shift, { FLIPADST_FLIPADST as usize }>);
        $table[TX_IDX][H_DCT as usize] = Some($fn_name::<TX_IDX, $shift, { H_DCT as usize }>);
        $table[TX_IDX][V_DCT as usize] = Some($fn_name::<TX_IDX, $shift, { V_DCT as usize }>);
    }};
}

macro_rules! assign_itx16 {
    ($table:expr, $fn_name:ident, $tx:ident, $shift:expr) => {{
        const TX_IDX: usize = $tx as usize;
        assign_itx12!($table, $fn_name, $tx, $shift);
        $table[TX_IDX][H_FLIPADST as usize] =
            Some($fn_name::<TX_IDX, $shift, { H_FLIPADST as usize }>);
        $table[TX_IDX][V_FLIPADST as usize] =
            Some($fn_name::<TX_IDX, $shift, { V_FLIPADST as usize }>);
        $table[TX_IDX][H_ADST as usize] = Some($fn_name::<TX_IDX, $shift, { H_ADST as usize }>);
        $table[TX_IDX][V_ADST as usize] = Some($fn_name::<TX_IDX, $shift, { V_ADST as usize }>);
    }};
}

macro_rules! fill_scalar_itx_table {
    ($table:expr, $fn_name:ident, $wht_fn:ident) => {{
        $table[TX_4X4 as usize][WHT_WHT as usize] = Some($wht_fn);
        assign_itx16!($table, $fn_name, TX_4X4, 0);
        assign_itx16!($table, $fn_name, RTX_4X8, 0);
        assign_itx16!($table, $fn_name, RTX_4X16, 1);
        assign_itx16!($table, $fn_name, RTX_8X4, 0);
        assign_itx16!($table, $fn_name, TX_8X8, 1);
        assign_itx16!($table, $fn_name, RTX_8X16, 1);
        assign_itx2!($table, $fn_name, RTX_8X32, 2);
        assign_itx16!($table, $fn_name, RTX_16X4, 1);
        assign_itx16!($table, $fn_name, RTX_16X8, 1);
        assign_itx12!($table, $fn_name, TX_16X16, 2);
        assign_itx2!($table, $fn_name, RTX_16X32, 1);
        assign_itx1!($table, $fn_name, RTX_16X64, 2);
        assign_itx2!($table, $fn_name, RTX_32X8, 2);
        assign_itx2!($table, $fn_name, RTX_32X16, 1);
        assign_itx2!($table, $fn_name, TX_32X32, 2);
        assign_itx1!($table, $fn_name, RTX_32X64, 1);
        assign_itx1!($table, $fn_name, RTX_64X16, 2);
        assign_itx1!($table, $fn_name, RTX_64X32, 1);
        assign_itx1!($table, $fn_name, TX_64X64, 2);
    }};
}

/// Initializes the 8-bit inverse transform DSP table with safe scalar kernels
/// and architecture-specific SIMD overrides.
///
/// # Safety
/// `c` must point to a valid, exclusively accessible `Dav1dInvTxfmDSPContext`.
#[cfg_attr(feature = "port-test-bridges", no_mangle)]
#[cold]
pub unsafe extern "C" fn dav1d_itx_dsp_init_8bpc(c: *mut Dav1dInvTxfmDSPContext8, bpc: i32) {
    // SAFETY: Caller guarantees `c` is valid for exclusive writes.
    let ctx = unsafe { &mut *c };
    fill_scalar_itx_table!(
        ctx.itxfm_add,
        inv_txfm_add_8bpc_c,
        inv_txfm_add_wht_wht_4x4_8bpc_c
    );

    let mut all_simd: i32 = 0;
    #[cfg(target_arch = "aarch64")]
    // SAFETY: `c` and `all_simd` are exclusively owned for the duration of init.
    unsafe {
        crate::simd::arm::itx::itx_dsp_init_arm_8bpc(c, bpc, &raw mut all_simd);
        // dav1d-dispatch
    }
    #[cfg(target_arch = "x86_64")]
    // SAFETY: `c` and `all_simd` are exclusively owned for the duration of init.
    unsafe {
        crate::simd::x86::itx::itx_dsp_init_x86_8bpc(c, bpc, &raw mut all_simd);
        // dav1d-dispatch
    }
    if all_simd == 0 {
        dav1d_init_last_nonzero_col_from_eob_tables();
    }
}

/// Initializes the 10/12-bit inverse transform DSP table with safe scalar
/// kernels and architecture-specific SIMD overrides.
///
/// # Safety
/// `c` must point to a valid, exclusively accessible `Dav1dInvTxfmDSPContext`.
#[cfg_attr(feature = "port-test-bridges", no_mangle)]
#[cold]
pub unsafe extern "C" fn dav1d_itx_dsp_init_16bpc(c: *mut Dav1dInvTxfmDSPContext16, bpc: i32) {
    // SAFETY: Caller guarantees `c` is valid for exclusive writes.
    let ctx = unsafe { &mut *c };
    fill_scalar_itx_table!(
        ctx.itxfm_add,
        inv_txfm_add_16bpc_c,
        inv_txfm_add_wht_wht_4x4_16bpc_c
    );

    let mut all_simd: i32 = 0;
    #[cfg(target_arch = "aarch64")]
    // SAFETY: `c` and `all_simd` are exclusively owned for the duration of init.
    unsafe {
        crate::simd::arm::itx::itx_dsp_init_arm_16bpc(c, bpc, &raw mut all_simd);
        // dav1d-dispatch
    }
    #[cfg(target_arch = "x86_64")]
    // SAFETY: `c` and `all_simd` are exclusively owned for the duration of init.
    unsafe {
        crate::simd::x86::itx::itx_dsp_init_x86_16bpc(c, bpc, &raw mut all_simd);
        // dav1d-dispatch
    }
    if all_simd == 0 {
        dav1d_init_last_nonzero_col_from_eob_tables();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dsp_init_populates_exactly_156_scalar_slots() {
        let _guard = crate::simd::cpu::CPU_MASK_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        crate::common::cpu::dav1d_init_cpu();
        crate::common::cpu::dav1d_set_cpu_flags_mask(0);

        // SAFETY: DSP tables are POD arrays of `Option<fn>` slots.
        let mut c8: Dav1dInvTxfmDSPContext8 = unsafe { core::mem::zeroed() };
        // SAFETY: DSP tables are POD arrays of `Option<fn>` slots.
        let mut c16: Dav1dInvTxfmDSPContext16 = unsafe { core::mem::zeroed() };
        // SAFETY: `c8` and `c16` are exclusively owned for DSP table initialization.
        unsafe {
            dav1d_itx_dsp_init_8bpc(&mut c8, 8);
            dav1d_itx_dsp_init_16bpc(&mut c16, 10);
        }
        crate::common::cpu::dav1d_set_cpu_flags_mask(!0);

        let count8 = c8
            .itxfm_add
            .iter()
            .flatten()
            .filter(|f| f.is_some())
            .count();
        let count16 = c16
            .itxfm_add
            .iter()
            .flatten()
            .filter(|f| f.is_some())
            .count();
        assert_eq!(count8, 156);
        assert_eq!(count16, 156);
    }

    #[test]
    fn negative_stride_dsp_call_matches_positive_stride() {
        let _guard = crate::simd::cpu::CPU_MASK_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        crate::common::cpu::dav1d_init_cpu();
        crate::common::cpu::dav1d_set_cpu_flags_mask(0);
        // SAFETY: `Dav1dInvTxfmDSPContext16` is a POD array of `Option<fn>` slots.
        let mut c16: Dav1dInvTxfmDSPContext16 = unsafe { core::mem::zeroed() };
        // SAFETY: `c16` is exclusively owned for DSP table initialization.
        unsafe { dav1d_itx_dsp_init_16bpc(&mut c16, 12) };
        crate::common::cpu::dav1d_set_cpu_flags_mask(!0);

        let init: Vec<u16> = (0..8 * 8).map(|i| ((i * 61 + 11) & 0xfff) as u16).collect();
        let mut pos = vec![0u16; 8 * 16];
        let mut neg = vec![0u16; 8 * 16];
        for y in 0..8 {
            pos[y * 16..y * 16 + 8].copy_from_slice(&init[y * 8..y * 8 + 8]);
            neg[(7 - y) * 16..(7 - y) * 16 + 8].copy_from_slice(&init[y * 8..y * 8 + 8]);
        }
        let mut c_pos = [0i32; 64];
        let mut c_neg = [0i32; 64];
        for (i, slot) in c_pos.iter_mut().enumerate() {
            *slot = ((i as i32 * 37) % 500) - 250;
        }
        c_neg.copy_from_slice(&c_pos);

        let f = c16.itxfm_add[TX_8X8 as usize][ADST_DCT as usize].unwrap();
        let byte_stride = (16 * core::mem::size_of::<u16>()) as isize;
        // SAFETY: `pos` and `neg` hold 8 rows of 16 samples, and `c_pos`/`c_neg` hold 64 coefficients.
        unsafe {
            f(pos.as_mut_ptr(), byte_stride, c_pos.as_mut_ptr(), 63, 4095);
            f(
                neg.as_mut_ptr().add(7 * 16),
                -byte_stride,
                c_neg.as_mut_ptr(),
                63,
                4095,
            );
        }
        for y in 0..8 {
            assert_eq!(
                &pos[y * 16..y * 16 + 8],
                &neg[(7 - y) * 16..(7 - y) * 16 + 8]
            );
        }
        assert_eq!(c_pos, [0; 64]);
        assert_eq!(c_neg, [0; 64]);
    }
}
