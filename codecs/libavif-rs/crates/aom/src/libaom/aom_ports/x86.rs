/*
 * Copyright (c) 2022, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/aom_ports/x86.h: safe Rust CPU feature detection
// using `std::arch::is_x86_feature_detected!` and `AOM_SIMD_CAPS` /
// `AOM_SIMD_CAPS_MASK` overrides.
#![forbid(unsafe_code)]

use crate::fast_paths::parse_c_radix0;
use crate::types::*;

#[cfg(target_arch = "x86_64")]
fn detect_x86_cpu_caps() -> u32 {
    if cfg!(miri) {
        return 0;
    }
    let mut flags: u32 = 0;
    if std::arch::is_x86_feature_detected!("mmx") {
        flags |= HAS_MMX as u32;
    }
    if std::arch::is_x86_feature_detected!("sse") {
        flags |= HAS_SSE as u32;
    }
    if std::arch::is_x86_feature_detected!("sse2") {
        flags |= HAS_SSE2 as u32;
    }
    if std::arch::is_x86_feature_detected!("sse3") {
        flags |= HAS_SSE3 as u32;
    }
    if std::arch::is_x86_feature_detected!("ssse3") {
        flags |= HAS_SSSE3 as u32;
    }
    if std::arch::is_x86_feature_detected!("sse4.1") {
        flags |= HAS_SSE4_1 as u32;
    }
    if std::arch::is_x86_feature_detected!("sse4.2") {
        flags |= HAS_SSE4_2 as u32;
    }
    if std::arch::is_x86_feature_detected!("avx") {
        flags |= HAS_AVX as u32;
        if std::arch::is_x86_feature_detected!("avx2") {
            flags |= HAS_AVX2 as u32;
        }
        if std::arch::is_x86_feature_detected!("avx512f")
            && std::arch::is_x86_feature_detected!("avx512dq")
            && std::arch::is_x86_feature_detected!("avx512cd")
            && std::arch::is_x86_feature_detected!("avx512bw")
            && std::arch::is_x86_feature_detected!("avx512vl")
            && std::arch::is_x86_feature_detected!("avx512vbmi")
            && std::arch::is_x86_feature_detected!("avx512vbmi2")
            && std::arch::is_x86_feature_detected!("gfni")
            && std::arch::is_x86_feature_detected!("vaes")
            && std::arch::is_x86_feature_detected!("vpclmulqdq")
            && std::arch::is_x86_feature_detected!("avx512vnni")
            && std::arch::is_x86_feature_detected!("avx512bitalg")
            && std::arch::is_x86_feature_detected!("avx512vpopcntdq")
        {
            flags |= HAS_AVX512 as u32;
        }
    }
    flags
}

#[cfg(target_arch = "x86_64")]
#[inline]
pub(crate) fn x86_simd_caps() -> i32 {
    if let Some(env) = std::env::var("AOM_SIMD_CAPS")
        .ok()
        .filter(|s| !s.is_empty())
    {
        return parse_c_radix0(&env) as i32;
    }
    let mask: u32 = match std::env::var("AOM_SIMD_CAPS_MASK")
        .ok()
        .filter(|s| !s.is_empty())
    {
        Some(env) => parse_c_radix0(&env) as u32,
        None => !0u32,
    };
    (detect_x86_cpu_caps() & mask) as i32
}
