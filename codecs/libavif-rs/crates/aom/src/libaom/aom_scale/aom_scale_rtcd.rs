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

// Ported from upstream/aom/aom_scale/aom_scale_rtcd.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.
// Ported from upstream/aom/aom_scale/aom_scale_rtcd.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

#[cfg(target_arch = "x86_64")]
use crate::aom_ports::x86::x86_simd_caps;
#[cfg(target_arch = "aarch64")]
use crate::simd::aom_ports__aarch64_cpudetect::aom_arm_cpu_caps;

#[cfg(target_arch = "aarch64")]
unsafe extern "C-unwind" fn setup_rtcd_internal() {
    let flags: i32 = aom_arm_cpu_caps();
}
#[cfg(target_arch = "x86_64")]
unsafe extern "C-unwind" fn setup_rtcd_internal() {
    let flags: i32 = x86_simd_caps();
}
unsafe extern "C-unwind" fn aom_once(func: Option<unsafe extern "C-unwind" fn() -> ()>) {
    static LOCK: std::sync::Once = std::sync::Once::new();
    LOCK.call_once(|| {
        if let Some(routine) = func {
            unsafe { routine() }
        }
    });
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_scale_rtcd")]
pub unsafe extern "C-unwind" fn aom_scale_rtcd() {
    aom_once(Some(setup_rtcd_internal));
}
