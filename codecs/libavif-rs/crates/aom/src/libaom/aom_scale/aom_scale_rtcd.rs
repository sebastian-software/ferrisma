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
// Safe `OnceLock`-initialized RTCD entry point (no `static mut`).
#![forbid(unsafe_code)]

use std::sync::OnceLock;

#[cfg(target_arch = "x86_64")]
use crate::aom_ports::x86::x86_simd_caps;
#[cfg(target_arch = "aarch64")]
use crate::simd::aom_ports__aarch64_cpudetect::aom_arm_cpu_caps;

static AOM_SCALE_RTCD: OnceLock<()> = OnceLock::new();

#[cfg(target_arch = "aarch64")]
fn setup_rtcd_internal() {
    let flags: i32 = aom_arm_cpu_caps();
}

#[cfg(target_arch = "x86_64")]
fn setup_rtcd_internal() {
    let flags: i32 = x86_simd_caps();
}

pub fn aom_scale_rtcd() {
    let _ = AOM_SCALE_RTCD.get_or_init(setup_rtcd_internal);
}
