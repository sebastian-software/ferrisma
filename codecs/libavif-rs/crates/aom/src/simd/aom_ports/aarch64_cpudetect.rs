/*
 * Copyright (c) 2023, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Translated from upstream/aom/aom_ports/aarch64_cpudetect.c and the
// environment helpers in aom_ports/arm_cpudetect.h (ADR 0056, issue #627).
// Uses `std::arch::is_aarch64_feature_detected!` (sysctl on macOS,
// AT_HWCAP/AT_HWCAP2 via auxval on Linux glibc and musl) and safe Rust
// environment parsing.
#![forbid(unsafe_code)]

use core::ffi::c_int;

use crate::fast_paths::parse_c_radix0;

// aom_ports/arm.h
pub const HAS_NEON: c_int = 1 << 0;
pub const HAS_ARM_CRC32: c_int = 1 << 1;
pub const HAS_NEON_DOTPROD: c_int = 1 << 2;
pub const HAS_NEON_I8MM: c_int = 1 << 3;
pub const HAS_SVE: c_int = 1 << 4;
pub const HAS_SVE2: c_int = 1 << 5;

fn arm_cpu_env_flags() -> Option<c_int> {
    std::env::var("AOM_SIMD_CAPS")
        .ok()
        .filter(|s| !s.is_empty())
        .map(|env| parse_c_radix0(&env) as c_int)
}

fn arm_cpu_env_mask() -> c_int {
    match std::env::var("AOM_SIMD_CAPS_MASK")
        .ok()
        .filter(|s| !s.is_empty())
    {
        Some(env) => parse_c_radix0(&env) as c_int,
        None => !0,
    }
}

fn arm_get_cpu_caps() -> c_int {
    if cfg!(miri) {
        return 0;
    }
    let mut flags: c_int = HAS_NEON;
    if std::arch::is_aarch64_feature_detected!("crc") {
        flags |= HAS_ARM_CRC32;
    }
    if std::arch::is_aarch64_feature_detected!("dotprod") {
        flags |= HAS_NEON_DOTPROD;
    }
    if std::arch::is_aarch64_feature_detected!("i8mm") {
        flags |= HAS_NEON_I8MM;
    }
    flags
}

fn restrict_arm_cpu_caps(mut flags: c_int) -> c_int {
    // Restrict flags: FEAT_I8MM assumes that FEAT_DotProd is available.
    if flags & HAS_NEON_DOTPROD == 0 {
        flags &= !HAS_NEON_I8MM;
    }

    // Restrict flags: SVE assumes that FEAT_{DotProd,I8MM} are available.
    if flags & HAS_NEON_DOTPROD == 0 {
        flags &= !HAS_SVE;
    }
    if flags & HAS_NEON_I8MM == 0 {
        flags &= !HAS_SVE;
    }

    // Restrict flags: SVE2 assumes that FEAT_SVE is available.
    if flags & HAS_SVE == 0 {
        flags &= !HAS_SVE2;
    }

    flags
}

pub fn aom_arm_cpu_caps() -> c_int {
    let flags = match arm_cpu_env_flags() {
        Some(override_flags) => override_flags,
        None => arm_get_cpu_caps() & arm_cpu_env_mask(),
    };
    restrict_arm_cpu_caps(flags)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restrict_clears_dependent_extensions() {
        let neon_only = HAS_NEON;
        let neon_i8mm = HAS_NEON | HAS_NEON_I8MM;
        let neon_dp = HAS_NEON | HAS_NEON_DOTPROD;
        let neon_dp_sve = HAS_NEON | HAS_NEON_DOTPROD | HAS_SVE | HAS_SVE2;
        let all = HAS_NEON | HAS_NEON_DOTPROD | HAS_NEON_I8MM | HAS_SVE | HAS_SVE2;
        assert_eq!(restrict_arm_cpu_caps(neon_i8mm), neon_only);
        assert_eq!(restrict_arm_cpu_caps(neon_dp_sve), neon_dp);
        assert_eq!(restrict_arm_cpu_caps(all), all);
    }
}
