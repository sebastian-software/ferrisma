// Copyright © 2018, VideoLAN and dav1d authors
// All rights reserved. BSD-2-Clause; see LICENSES/ in this crate.

//! `cdef_dsp_init_arm` of `upstream/dav1d/src/arm/cdef.h`: under
//! `DAV1D_ARM_CPU_FLAG_NEON` the four slots (`dir`, `fb[0..2]`) get the
//! kernels written from the algorithm (`simd/cdef/`, at 8 bpc and at 16 bpc
//! for every high bit depth, as the original assigns its NEON kernels); with
//! the flag masked off the C kernels stay.
//!
//! The original's `DEFINE_FILTER` wrappers `cdef_filter_{8x8,4x8,4x4}_neon`
//! pad the block into a stack buffer and call the assembly filter; the
//! rewrite's slots do the same in one function (`simd/cdef/mod.rs`: the C
//! `padding`, then the filter), so no wrapper is left here.

#![warn(unsafe_op_in_unsafe_fn)]
#![deny(clippy::undocumented_unsafe_blocks)]

use super::super::cpu::{dav1d_get_cpu_flags, DAV1D_ARM_CPU_FLAG_NEON};
pub use crate::b16::types::Dav1dCdefDSPContext as Dav1dCdefDSPContext16;
pub use crate::b8::types::Dav1dCdefDSPContext;

/// `cdef_dsp_init_arm` at 8 bpc.
fn cdef_dsp_init_arm(c: &mut Dav1dCdefDSPContext) {
    let flags = dav1d_get_cpu_flags();

    if flags & DAV1D_ARM_CPU_FLAG_NEON == 0 {
        return;
    }

    // c->dir = dav1d_cdef_find_dir_8bpc_neon; c->fb[0..2] =
    // cdef_filter_{8x8,4x8,4x4}_8bpc_neon.
    crate::simd::cdef::install_8bpc(c);
}

/// `cdef_dsp_init_arm` at 16 bpc.
fn cdef_dsp_init_arm16(c: &mut Dav1dCdefDSPContext16) {
    let flags = dav1d_get_cpu_flags();

    if flags & DAV1D_ARM_CPU_FLAG_NEON == 0 {
        return;
    }

    // The same slots, `_16bpc_neon`.
    crate::simd::cdef::install_16bpc(c);
}

/// Called at the end of `dav1d_cdef_dsp_init_8bpc`, where the original calls
/// `cdef_dsp_init_arm(c)`.
///
/// # Safety
/// `c` must point to a valid, exclusively accessible `Dav1dCdefDSPContext`.
pub unsafe fn cdef_dsp_init_arm_8bpc(c: *mut Dav1dCdefDSPContext) {
    // SAFETY: caller guarantees `c` is valid and exclusively accessible.
    cdef_dsp_init_arm(unsafe { &mut *c })
}

/// Called at the end of `dav1d_cdef_dsp_init_16bpc`.
///
/// # Safety
/// `c` must point to a valid, exclusively accessible `Dav1dCdefDSPContext16`.
pub unsafe fn cdef_dsp_init_arm_16bpc(c: *mut Dav1dCdefDSPContext16) {
    // SAFETY: caller guarantees `c` is valid and exclusively accessible.
    cdef_dsp_init_arm16(unsafe { &mut *c })
}

#[cfg(test)]
mod tests {


    /// The four slots after the translated init under `mask`, and whether
    /// they differ from the C kernels (`dav1d_set_cpu_flags_mask(0)`).
    fn changed8(mask: u32) -> [bool; 4] {
        use crate::b8::cdef_tmpl::dav1d_cdef_dsp_init_8bpc;
        use crate::b8::types::Dav1dCdefDSPContext as Translated;
        use crate::common::cpu::{dav1d_init_cpu, dav1d_set_cpu_flags_mask};
        let slots = |c: &Translated| {
            let fb = c.fb.map(|f| f.map(|f| f as usize));
            [c.dir.map(|f| f as usize), fb[0], fb[1], fb[2]]
        };
        // SAFETY: `Dav1dCdefDSPContext` is POD and exclusively owned during init.
        unsafe {
            dav1d_init_cpu();
            let mut c: Translated = core::mem::zeroed();
            let mut reference: Translated = core::mem::zeroed();
            dav1d_set_cpu_flags_mask(mask);
            dav1d_cdef_dsp_init_8bpc(&mut c);
            dav1d_set_cpu_flags_mask(0);
            dav1d_cdef_dsp_init_8bpc(&mut reference);
            dav1d_set_cpu_flags_mask(!0);
            core::array::from_fn(|i| slots(&c)[i] != slots(&reference)[i])
        }
    }

    fn changed16(mask: u32) -> [bool; 4] {
        use crate::b16::cdef_tmpl::dav1d_cdef_dsp_init_16bpc;
        use crate::b16::types::Dav1dCdefDSPContext as Translated;
        use crate::common::cpu::{dav1d_init_cpu, dav1d_set_cpu_flags_mask};
        let slots = |c: &Translated| {
            let fb = c.fb.map(|f| f.map(|f| f as usize));
            [c.dir.map(|f| f as usize), fb[0], fb[1], fb[2]]
        };
        // SAFETY: `Dav1dCdefDSPContext16` is POD and exclusively owned during init.
        unsafe {
            dav1d_init_cpu();
            let mut c: Translated = core::mem::zeroed();
            let mut reference: Translated = core::mem::zeroed();
            dav1d_set_cpu_flags_mask(mask);
            dav1d_cdef_dsp_init_16bpc(&mut c);
            dav1d_set_cpu_flags_mask(0);
            dav1d_cdef_dsp_init_16bpc(&mut reference);
            dav1d_set_cpu_flags_mask(!0);
            core::array::from_fn(|i| slots(&c)[i] != slots(&reference)[i])
        }
    }

    /// With NEON allowed all four slots hold the kernels of `simd/cdef/` at
    /// 8 and 16 bpc, and with `dav1d_set_cpu_flags_mask(0)` none does.
    #[test]
    fn neon_selects_the_simd_kernels_and_mask_zero_keeps_c() {
        let _guard = crate::simd::cpu::CPU_MASK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(changed8(!0), [true; 4]);
        assert_eq!(changed16(!0), [true; 4]);
        assert_eq!(changed8(0), [false; 4]);
        assert_eq!(changed16(0), [false; 4]);
    }
}
