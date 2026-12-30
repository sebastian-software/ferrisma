// Copyright © 2018, VideoLAN and dav1d authors
// Copyright © 2018, Two Orioles, LLC
// All rights reserved. BSD-2-Clause; see LICENSES/ in this crate.

//! `loop_filter_dsp_init_arm` of `upstream/dav1d/src/arm/loopfilter.h`:
//! under `DAV1D_ARM_CPU_FLAG_NEON` the four slots get the rebuilt kernels
//! (`simd/arm64/loopfilter.rs` at 8 bpc, `loopfilter16.rs` at 16 bpc, for
//! every high bit depth as in the original); with the flag masked off the
//! C kernels stay.

#![warn(unsafe_op_in_unsafe_fn)]
#![deny(clippy::undocumented_unsafe_blocks)]

use super::super::arm64::loopfilter::*;
use super::super::arm64::loopfilter16::*;
use super::super::cpu::{dav1d_get_cpu_flags, DAV1D_ARM_CPU_FLAG_NEON};
pub use crate::b16::types::Dav1dLoopFilterDSPContext as Dav1dLoopFilterDSPContext16;
pub use crate::b8::types::Dav1dLoopFilterDSPContext;

/// Called at the end of `dav1d_loop_filter_dsp_init_8bpc`, where the original
/// calls `loop_filter_dsp_init_arm(c)`.
///
/// # Safety
/// `c` must point to a valid, exclusively accessible `Dav1dLoopFilterDSPContext`.
pub unsafe fn loop_filter_dsp_init_arm_8bpc(c: *mut Dav1dLoopFilterDSPContext) {
    // SAFETY: caller guarantees `c` is valid and exclusively accessible.
    let c = unsafe { &mut *c };
    let flags = dav1d_get_cpu_flags();

    if flags & DAV1D_ARM_CPU_FLAG_NEON == 0 {
        return;
    }

    c.loop_filter_sb[0][0] = Some(dav1d_lpf_h_sb_y_8bpc_neon);
    c.loop_filter_sb[0][1] = Some(dav1d_lpf_v_sb_y_8bpc_neon);
    c.loop_filter_sb[1][0] = Some(dav1d_lpf_h_sb_uv_8bpc_neon);
    c.loop_filter_sb[1][1] = Some(dav1d_lpf_v_sb_uv_8bpc_neon);
}

/// Called at the end of `dav1d_loop_filter_dsp_init_16bpc`.
///
/// # Safety
/// `c` must point to a valid, exclusively accessible `Dav1dLoopFilterDSPContext16`.
pub unsafe fn loop_filter_dsp_init_arm_16bpc(c: *mut Dav1dLoopFilterDSPContext16) {
    // SAFETY: caller guarantees `c` is valid and exclusively accessible.
    let c = unsafe { &mut *c };
    let flags = dav1d_get_cpu_flags();

    if flags & DAV1D_ARM_CPU_FLAG_NEON == 0 {
        return;
    }

    c.loop_filter_sb[0][0] = Some(dav1d_lpf_h_sb_y_16bpc_neon);
    c.loop_filter_sb[0][1] = Some(dav1d_lpf_v_sb_y_16bpc_neon);
    c.loop_filter_sb[1][0] = Some(dav1d_lpf_h_sb_uv_16bpc_neon);
    c.loop_filter_sb[1][1] = Some(dav1d_lpf_v_sb_uv_16bpc_neon);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With NEON allowed the rebuilt slots are selected, and with
    /// `dav1d_set_cpu_flags_mask(0)` none is.
    #[test]
    fn neon_selects_the_rebuilt_kernels_and_mask_zero_keeps_c() {
        use crate::b8::loopfilter_tmpl::dav1d_loop_filter_dsp_init_8bpc;
        use crate::b8::types::Dav1dLoopFilterDSPContext as Translated;
        use crate::common::cpu::{dav1d_init_cpu, dav1d_set_cpu_flags_mask};
        let rebuilt = dav1d_lpf_v_sb_y_8bpc_neon as *const () as usize;
        let _guard = crate::simd::cpu::CPU_MASK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let slot = |mask: u32| {
            // SAFETY: `Dav1dLoopFilterDSPContext` is POD and exclusively owned during init.
            unsafe {
                dav1d_init_cpu();
                dav1d_set_cpu_flags_mask(mask);
                let mut c: Translated = core::mem::zeroed();
                dav1d_loop_filter_dsp_init_8bpc(&mut c);
                dav1d_set_cpu_flags_mask(!0);
                c.loop_filter_sb[0][1].map(|f| f as usize)
            }
        };
        assert_eq!(slot(!0), Some(rebuilt));
        assert_ne!(slot(0), Some(rebuilt));
    }

    /// The same at 16 bpc.
    #[test]
    fn neon_selects_the_rebuilt_16bpc_kernels_and_mask_zero_keeps_c() {
        use crate::b16::loopfilter_tmpl::dav1d_loop_filter_dsp_init_16bpc;
        use crate::b16::types::Dav1dLoopFilterDSPContext as Translated;
        use crate::common::cpu::{dav1d_init_cpu, dav1d_set_cpu_flags_mask};
        let rebuilt = dav1d_lpf_h_sb_uv_16bpc_neon as *const () as usize;
        let _guard = crate::simd::cpu::CPU_MASK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let slot = |mask: u32| {
            // SAFETY: `Dav1dLoopFilterDSPContext16` is POD and exclusively owned during init.
            unsafe {
                dav1d_init_cpu();
                dav1d_set_cpu_flags_mask(mask);
                let mut c: Translated = core::mem::zeroed();
                dav1d_loop_filter_dsp_init_16bpc(&mut c);
                dav1d_set_cpu_flags_mask(!0);
                c.loop_filter_sb[1][0].map(|f| f as usize)
            }
        };
        assert_eq!(slot(!0), Some(rebuilt));
        assert_ne!(slot(0), Some(rebuilt));
    }
}
