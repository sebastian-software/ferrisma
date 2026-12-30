// Copyright © 2018-2021, VideoLAN and dav1d authors
// Copyright © 2018-2021, Two Orioles, LLC
// All rights reserved. BSD-2-Clause; see LICENSES/ in this crate.

//! `intra_pred_dsp_init_x86` of `upstream/dav1d/src/x86/ipred.h` for x86-64,
//! statement by statement: under `DAV1D_X86_CPU_FLAG_AVX2` the fourteen
//! `intra_pred` slots, the four `cfl_pred` slots, the three `cfl_ac` slots
//! and `pal_pred` get the rebuilt AVX2 kernels (`simd/x86_64/ipred_avx2.rs`
//! at 8 bpc, `simd/x86_64/ipred16_avx2.rs` at 16 bpc, for every high bit
//! depth as in the original); with the flags masked off the C kernels stay.
//!
//! On x86 the original assigns the assembly to the slots directly (no C
//! wrapper around the directional predictors as on ARM): each kernel
//! prepares its edges itself.
//!
//! The original's SSSE3 assignments, which it selects only on a CPU without
//! AVX2 (its AVX2 block assigns every slot they assign), and its AVX-512
//! assignments have no counterpart (ADR 0062, "Levels"; engine ADR-0041
//! section 4): below AVX2 the C kernels stay.

#![warn(unsafe_op_in_unsafe_fn)]
#![deny(clippy::undocumented_unsafe_blocks)]

use super::super::cpu::{dav1d_get_cpu_flags, DAV1D_X86_CPU_FLAG_AVX2, DAV1D_X86_CPU_FLAG_SSSE3};
use super::super::x86_64::ipred16_avx2::*;
use super::super::x86_64::ipred_avx2::*;
pub use crate::b16::types::Dav1dIntraPredDSPContext as Dav1dIntraPredDSPContext16;
pub use crate::b8::types::Dav1dIntraPredDSPContext;

// `enum IntraPredMode` (src/levels.h), the indices of `intra_pred` and
// `cfl_pred`.
const DC_PRED: usize = 0;
const VERT_PRED: usize = 1;
const HOR_PRED: usize = 2;
const LEFT_DC_PRED: usize = 3;
const TOP_DC_PRED: usize = 4;
const DC_128_PRED: usize = 5;
const Z1_PRED: usize = 6;
const Z2_PRED: usize = 7;
const Z3_PRED: usize = 8;
const SMOOTH_PRED: usize = 9;
const SMOOTH_V_PRED: usize = 10;
const SMOOTH_H_PRED: usize = 11;
const PAETH_PRED: usize = 12;
const FILTER_PRED: usize = 13;
// `enum Dav1dPixelLayout` (include/dav1d/picture.h).
const DAV1D_PIXEL_LAYOUT_I420: usize = 1;
const DAV1D_PIXEL_LAYOUT_I422: usize = 2;
const DAV1D_PIXEL_LAYOUT_I444: usize = 3;

/// Called at the end of `dav1d_intra_pred_dsp_init_8bpc`, where the original
/// calls `intra_pred_dsp_init_x86(c)`.
///
/// # Safety
/// `c` must point to a valid, exclusively accessible `Dav1dIntraPredDSPContext`.
pub unsafe fn intra_pred_dsp_init_x86_8bpc(c: *mut Dav1dIntraPredDSPContext) {
    // SAFETY: caller guarantees `c` is valid and exclusively accessible.
    let c = unsafe { &mut *c };
    let flags = dav1d_get_cpu_flags();

    if flags & DAV1D_X86_CPU_FLAG_SSSE3 == 0 {
        return;
    }

    // The ssse3 assignments of every slot: not rebuilt, the C kernels stay
    // (module documentation).

    if flags & DAV1D_X86_CPU_FLAG_AVX2 == 0 {
        return;
    }

    c.intra_pred[DC_PRED] = Some(dav1d_ipred_dc_8bpc_avx2);
    c.intra_pred[DC_128_PRED] = Some(dav1d_ipred_dc_128_8bpc_avx2);
    c.intra_pred[TOP_DC_PRED] = Some(dav1d_ipred_dc_top_8bpc_avx2);
    c.intra_pred[LEFT_DC_PRED] = Some(dav1d_ipred_dc_left_8bpc_avx2);
    c.intra_pred[HOR_PRED] = Some(dav1d_ipred_h_8bpc_avx2);
    c.intra_pred[VERT_PRED] = Some(dav1d_ipred_v_8bpc_avx2);
    c.intra_pred[PAETH_PRED] = Some(dav1d_ipred_paeth_8bpc_avx2);
    c.intra_pred[SMOOTH_PRED] = Some(dav1d_ipred_smooth_8bpc_avx2);
    c.intra_pred[SMOOTH_H_PRED] = Some(dav1d_ipred_smooth_h_8bpc_avx2);
    c.intra_pred[SMOOTH_V_PRED] = Some(dav1d_ipred_smooth_v_8bpc_avx2);
    c.intra_pred[Z1_PRED] = Some(dav1d_ipred_z1_8bpc_avx2);
    c.intra_pred[Z2_PRED] = Some(dav1d_ipred_z2_8bpc_avx2);
    c.intra_pred[Z3_PRED] = Some(dav1d_ipred_z3_8bpc_avx2);
    c.intra_pred[FILTER_PRED] = Some(dav1d_ipred_filter_8bpc_avx2);

    c.cfl_pred[DC_PRED] = Some(dav1d_ipred_cfl_8bpc_avx2);
    c.cfl_pred[DC_128_PRED] = Some(dav1d_ipred_cfl_128_8bpc_avx2);
    c.cfl_pred[TOP_DC_PRED] = Some(dav1d_ipred_cfl_top_8bpc_avx2);
    c.cfl_pred[LEFT_DC_PRED] = Some(dav1d_ipred_cfl_left_8bpc_avx2);

    c.cfl_ac[DAV1D_PIXEL_LAYOUT_I420 - 1] = Some(dav1d_ipred_cfl_ac_420_8bpc_avx2);
    c.cfl_ac[DAV1D_PIXEL_LAYOUT_I422 - 1] = Some(dav1d_ipred_cfl_ac_422_8bpc_avx2);
    c.cfl_ac[DAV1D_PIXEL_LAYOUT_I444 - 1] = Some(dav1d_ipred_cfl_ac_444_8bpc_avx2);

    c.pal_pred = Some(dav1d_pal_pred_8bpc_avx2);

    // if (!(flags & DAV1D_X86_CPU_FLAG_AVX512ICL)) return; and the
    // avx512icl assignments: above the scope (module documentation).
}

/// Called at the end of `dav1d_intra_pred_dsp_init_16bpc`.
///
/// # Safety
/// `c` must point to a valid, exclusively accessible `Dav1dIntraPredDSPContext16`.
pub unsafe fn intra_pred_dsp_init_x86_16bpc(c: *mut Dav1dIntraPredDSPContext16) {
    // SAFETY: caller guarantees `c` is valid and exclusively accessible.
    let c = unsafe { &mut *c };
    let flags = dav1d_get_cpu_flags();

    if flags & DAV1D_X86_CPU_FLAG_SSSE3 == 0 {
        return;
    }

    // The ssse3 assignments of every slot: not rebuilt, the C kernels stay
    // (module documentation).

    if flags & DAV1D_X86_CPU_FLAG_AVX2 == 0 {
        return;
    }

    c.intra_pred[DC_PRED] = Some(dav1d_ipred_dc_16bpc_avx2);
    c.intra_pred[DC_128_PRED] = Some(dav1d_ipred_dc_128_16bpc_avx2);
    c.intra_pred[TOP_DC_PRED] = Some(dav1d_ipred_dc_top_16bpc_avx2);
    c.intra_pred[LEFT_DC_PRED] = Some(dav1d_ipred_dc_left_16bpc_avx2);
    c.intra_pred[HOR_PRED] = Some(dav1d_ipred_h_16bpc_avx2);
    c.intra_pred[VERT_PRED] = Some(dav1d_ipred_v_16bpc_avx2);
    c.intra_pred[PAETH_PRED] = Some(dav1d_ipred_paeth_16bpc_avx2);
    c.intra_pred[SMOOTH_PRED] = Some(dav1d_ipred_smooth_16bpc_avx2);
    c.intra_pred[SMOOTH_H_PRED] = Some(dav1d_ipred_smooth_h_16bpc_avx2);
    c.intra_pred[SMOOTH_V_PRED] = Some(dav1d_ipred_smooth_v_16bpc_avx2);
    c.intra_pred[Z1_PRED] = Some(dav1d_ipred_z1_16bpc_avx2);
    c.intra_pred[Z2_PRED] = Some(dav1d_ipred_z2_16bpc_avx2);
    c.intra_pred[Z3_PRED] = Some(dav1d_ipred_z3_16bpc_avx2);
    c.intra_pred[FILTER_PRED] = Some(dav1d_ipred_filter_16bpc_avx2);

    c.cfl_pred[DC_PRED] = Some(dav1d_ipred_cfl_16bpc_avx2);
    c.cfl_pred[DC_128_PRED] = Some(dav1d_ipred_cfl_128_16bpc_avx2);
    c.cfl_pred[TOP_DC_PRED] = Some(dav1d_ipred_cfl_top_16bpc_avx2);
    c.cfl_pred[LEFT_DC_PRED] = Some(dav1d_ipred_cfl_left_16bpc_avx2);

    c.cfl_ac[DAV1D_PIXEL_LAYOUT_I420 - 1] = Some(dav1d_ipred_cfl_ac_420_16bpc_avx2);
    c.cfl_ac[DAV1D_PIXEL_LAYOUT_I422 - 1] = Some(dav1d_ipred_cfl_ac_422_16bpc_avx2);
    c.cfl_ac[DAV1D_PIXEL_LAYOUT_I444 - 1] = Some(dav1d_ipred_cfl_ac_444_16bpc_avx2);

    c.pal_pred = Some(dav1d_pal_pred_16bpc_avx2);

    // if (!(flags & DAV1D_X86_CPU_FLAG_AVX512ICL)) return; and the
    // avx512icl assignments: above the scope (module documentation).
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The intra prediction slots load the edge only inside the caller's array: every slot, every block size,
    /// the directional modes over their angles and flags, the edge array (257 pixels, `topleft` at index 128, or
    /// at 32 for the inter-intra modes) placed directly after and directly before a page without access, so that
    /// a load outside the array faults (`crate::simd::edge_test::check`). The kernels whose loads would leave the
    /// array run on a copy of the pixels the C kernel reads (`crate::simd::copy_edge`). The blocks of
    /// z1, z3, smooth and smooth_h also equal the C kernel's.
    #[test]
    fn the_kernels_read_only_the_edge_array() {
        if !std::arch::is_x86_feature_detected!("avx2") {
            return;
        }
        use crate::common::cpu::{dav1d_init_cpu, dav1d_set_cpu_flags_mask};
        let _guard = crate::simd::cpu::CPU_MASK_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        // The blocks are compared with the C kernel's for the kernels that run on a copy of the edge. The others
        // run against the guard pages only: the per-kernel gate compares them with the original's assembly, and
        // z2 differs from C on some of these inputs (first: 4x4, angle 147 with the edge filter, `max_width` =
        // `max_height` = 4): 147 is not an AV1 angle, and the derivative table holds 0 for it (see
        // `gather_index_p4` in `simd/x86_64/ipred_avx2.rs`).
        let compared = |mode: usize| matches!(mode, Z1_PRED | Z3_PRED | SMOOTH_PRED | SMOOTH_H_PRED);
        {
            use crate::ipred_dsp::dav1d_intra_pred_dsp_init_8bpc;
            use crate::b8::types::Dav1dIntraPredDSPContext as Translated;
            let init = |mask: u32| {
                // SAFETY: `Dav1dIntraPredDSPContext` is POD and exclusively owned during init.
                unsafe {
                    dav1d_init_cpu();
                    dav1d_set_cpu_flags_mask(mask);
                    let mut c: Translated = core::mem::zeroed();
                    dav1d_intra_pred_dsp_init_8bpc(&mut c);
                    dav1d_set_cpu_flags_mask(!0);
                    c
                }
            };
            let (port, c) = (init(!0), init(0));
            assert_ne!(
                port.intra_pred[Z1_PRED].map(|f| f as usize),
                c.intra_pred[Z1_PRED].map(|f| f as usize)
            );
            crate::simd::edge_test::check(
                |v| v as u8,
                compared,
                |is_port, mode, dst, stride, topleft, w, h, angle| {
                    // SAFETY: `edge_test::check` provides valid `dst` and guarded 257-pixel `topleft`.
                    unsafe {
                        let f = if is_port {
                            port.intra_pred[mode]
                        } else {
                            c.intra_pred[mode]
                        };
                        f.unwrap()(dst, stride, topleft, w, h, angle, w, h)
                    }
                },
            );
        }
        {
            use crate::ipred_dsp::dav1d_intra_pred_dsp_init_16bpc;
            use crate::b16::types::Dav1dIntraPredDSPContext as Translated;
            let init = |mask: u32| {
                // SAFETY: `Dav1dIntraPredDSPContext16` is POD and exclusively owned during init.
                unsafe {
                    dav1d_init_cpu();
                    dav1d_set_cpu_flags_mask(mask);
                    let mut c: Translated = core::mem::zeroed();
                    dav1d_intra_pred_dsp_init_16bpc(&mut c);
                    dav1d_set_cpu_flags_mask(!0);
                    c
                }
            };
            let (port, c) = (init(!0), init(0));
            assert_ne!(
                port.intra_pred[Z1_PRED].map(|f| f as usize),
                c.intra_pred[Z1_PRED].map(|f| f as usize)
            );
            for bitdepth_max in [1023, 4095] {
                crate::simd::edge_test::check(
                    |v| (v & bitdepth_max) as u16,
                    compared,
                    |is_port, mode, dst, stride, topleft, w, h, angle| {
                        // SAFETY: `edge_test::check` provides valid `dst` and guarded 257-pixel `topleft`.
                        unsafe {
                            let f = if is_port {
                                port.intra_pred[mode]
                            } else {
                                c.intra_pred[mode]
                            };
                            f.unwrap()(dst, stride, topleft, w, h, angle, w, h, bitdepth_max as core::ffi::c_int)
                        }
                    },
                );
            }
        }
    }

    /// The 24 slots after the translated init under a CPU mask.
    fn slots8(mask: u32) -> Vec<Option<usize>> {
        use crate::ipred_dsp::dav1d_intra_pred_dsp_init_8bpc;
        use crate::b8::types::Dav1dIntraPredDSPContext as Translated;
        use crate::common::cpu::{dav1d_init_cpu, dav1d_set_cpu_flags_mask};
        // SAFETY: `Dav1dIntraPredDSPContext` is POD and exclusively owned during init.
        unsafe {
            dav1d_init_cpu();
            dav1d_set_cpu_flags_mask(mask);
            let mut c: Translated = core::mem::zeroed();
            dav1d_intra_pred_dsp_init_8bpc(&mut c);
            dav1d_set_cpu_flags_mask(!0);
            let mut v: Vec<Option<usize>> = c.intra_pred.iter().map(|f| f.map(|f| f as usize)).collect();
            v.extend(c.cfl_ac.iter().map(|f| f.map(|f| f as usize)));
            v.extend(c.cfl_pred.iter().map(|f| f.map(|f| f as usize)));
            v.push(c.pal_pred.map(|f| f as usize));
            v
        }
    }

    fn slots16(mask: u32) -> Vec<Option<usize>> {
        use crate::ipred_dsp::dav1d_intra_pred_dsp_init_16bpc;
        use crate::b16::types::Dav1dIntraPredDSPContext as Translated;
        use crate::common::cpu::{dav1d_init_cpu, dav1d_set_cpu_flags_mask};
        // SAFETY: `Dav1dIntraPredDSPContext16` is POD and exclusively owned during init.
        unsafe {
            dav1d_init_cpu();
            dav1d_set_cpu_flags_mask(mask);
            let mut c: Translated = core::mem::zeroed();
            dav1d_intra_pred_dsp_init_16bpc(&mut c);
            dav1d_set_cpu_flags_mask(!0);
            let mut v: Vec<Option<usize>> = c.intra_pred.iter().map(|f| f.map(|f| f as usize)).collect();
            v.extend(c.cfl_ac.iter().map(|f| f.map(|f| f as usize)));
            v.extend(c.cfl_pred.iter().map(|f| f.map(|f| f as usize)));
            v.push(c.pal_pred.map(|f| f as usize));
            v
        }
    }

    /// With AVX2 allowed (and detected) the 22 assigned slots hold the
    /// rebuilt kernels (the two unused `cfl_pred` entries stay empty); below
    /// AVX2 every slot keeps its C kernel, also where the original has an
    /// SSSE3 kernel.
    #[test]
    fn avx2_selects_the_rebuilt_kernels_and_lower_masks_keep_c() {
        let _guard = crate::simd::cpu::CPU_MASK_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let avx2 = std::arch::is_x86_feature_detected!("avx2");
        for (all, c, below) in [
            (
                slots8(!0),
                slots8(0),
                slots8(DAV1D_X86_CPU_FLAG_SSSE3 | crate::simd::cpu::DAV1D_X86_CPU_FLAG_SSE41),
            ),
            (
                slots16(!0),
                slots16(0),
                slots16(DAV1D_X86_CPU_FLAG_SSSE3 | crate::simd::cpu::DAV1D_X86_CPU_FLAG_SSE41),
            ),
        ] {
            assert_eq!(c, below);
            for i in 0..24 {
                if c[i].is_none() {
                    assert!(all[i].is_none(), "slot {i}");
                    continue;
                }
                assert_eq!(all[i] != c[i], avx2, "slot {i}");
            }
        }
        if avx2 {
            let s8 = slots8(!0);
            assert_eq!(s8[DC_PRED], Some(dav1d_ipred_dc_8bpc_avx2 as *const () as usize));
            assert_eq!(s8[23], Some(dav1d_pal_pred_8bpc_avx2 as *const () as usize));
            let s16 = slots16(!0);
            assert_eq!(
                s16[Z2_PRED],
                Some(dav1d_ipred_z2_16bpc_avx2 as *const () as usize)
            );
            assert_eq!(s16[14], Some(dav1d_ipred_cfl_ac_420_16bpc_avx2 as *const () as usize));
        }
    }
}
