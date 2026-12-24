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

#[cfg(target_arch = "aarch64")]
use crate::simd::aom_ports__aarch64_cpudetect::aom_arm_cpu_caps;
#[cfg(target_arch = "x86_64")]
use crate::types::*;
#[cfg(target_arch = "x86_64")]
use libc::{getenv, strtol, strtoul};

#[cfg(target_arch = "x86_64")]
#[inline]
unsafe extern "C-unwind" fn xgetbv() -> u64 {
    let ecx: u32 = 0 as u32;
    // XGETBV (0F 01 D0) through its intrinsic instead of the original's raw
    // opcode bytes (engine ADR-0044): the same instruction with ECX = 0,
    // returning EDX:EAX as one value as the original does.
    #[target_feature(enable = "xsave")]
    unsafe fn read_xcr(xcr: u32) -> u64 {
        core::arch::x86_64::_xgetbv(xcr)
    }
    // SAFETY: XGETBV needs CR4.OSXSAVE, which CPUID.1:ECX bit 27 (OSXSAVE)
    // reports and the OS can set only on a CPU with XSAVE, the feature
    // `read_xcr` enables. The original calls xgetbv() only inside its branch
    // that requires CPUID.1:ECX bits 27 and 28; the callers keep that branch.
    return read_xcr(ecx);
}
#[cfg(target_arch = "x86_64")]
#[inline]
unsafe extern "C-unwind" fn x86_simd_caps() -> i32 {
    let mut flags: u32 = 0 as u32;
    let mut mask: u32 = !(0 as u32);
    let mut max_cpuid_val: u32 = 0;
    let mut reg_eax: u32 = 0;
    let mut reg_ebx: u32 = 0;
    let mut reg_ecx: u32 = 0;
    let mut reg_edx: u32 = 0;
    let mut env: *mut core::ffi::c_char = 0 as *mut core::ffi::c_char;
    env = getenv(b"AOM_SIMD_CAPS\0" as *const u8 as *const core::ffi::c_char);
    if !env.is_null() && *env as i32 != 0 {
        return strtol(env, 0 as *mut *mut core::ffi::c_char, 0) as i32;
    }
    env = getenv(b"AOM_SIMD_CAPS_MASK\0" as *const u8 as *const core::ffi::c_char);
    if !env.is_null() && *env as i32 != 0 {
        mask = strtoul(env, 0 as *mut *mut core::ffi::c_char, 0) as u32;
    }
    let registers = core::arch::x86_64::__cpuid_count(0, 0);
    max_cpuid_val = registers.eax;
    reg_ebx = registers.ebx;
    reg_ecx = registers.ecx;
    reg_edx = registers.edx;
    if max_cpuid_val < 1 as u32 {
        return 0;
    }
    let registers = core::arch::x86_64::__cpuid_count(1, 0);
    reg_eax = registers.eax;
    reg_ebx = registers.ebx;
    reg_ecx = registers.ecx;
    reg_edx = registers.edx;
    flags |= (if reg_edx & (1 as u32) << 23 == (1 as u32) << 23 {
        HAS_MMX
    } else {
        0
    }) as u32;
    flags |= (if reg_edx & (1 as u32) << 25 == (1 as u32) << 25 {
        HAS_SSE
    } else {
        0
    }) as u32;
    flags |= (if reg_edx & (1 as u32) << 26 == (1 as u32) << 26 {
        HAS_SSE2
    } else {
        0
    }) as u32;
    flags |= (if reg_ecx & (1 as u32) << 0 == (1 as u32) << 0 {
        HAS_SSE3
    } else {
        0
    }) as u32;
    flags |= (if reg_ecx & (1 as u32) << 9 == (1 as u32) << 9 {
        HAS_SSSE3
    } else {
        0
    }) as u32;
    flags |= (if reg_ecx & (1 as u32) << 19 == (1 as u32) << 19 {
        HAS_SSE4_1
    } else {
        0
    }) as u32;
    flags |= (if reg_ecx & (1 as u32) << 20 == (1 as u32) << 20 {
        HAS_SSE4_2
    } else {
        0
    }) as u32;
    if reg_ecx & ((1 as u32) << 27 | (1 as u32) << 28) == (1 as u32) << 27 | (1 as u32) << 28 {
        if xgetbv() & 0x6 as u64 == 0x6 as u64 {
            flags |= HAS_AVX as u32;
            if max_cpuid_val >= 7 as u32 {
                let registers = core::arch::x86_64::__cpuid_count(7, 0);
                reg_eax = registers.eax;
                reg_ebx = registers.ebx;
                reg_ecx = registers.ecx;
                reg_edx = registers.edx;
                flags |= (if reg_ebx & (1 as u32) << 5 == (1 as u32) << 5 {
                    HAS_AVX2
                } else {
                    0
                }) as u32;
                if xgetbv() & 0xe6 as u64 == 0xe6 as u64 {
                    flags |= (if reg_ebx
                        & ((1 as u32) << 16
                            | (1 as u32) << 17
                            | (1 as u32) << 28
                            | (1 as u32) << 30
                            | (1 as u32) << 31)
                        == (1 as u32) << 16
                            | (1 as u32) << 17
                            | (1 as u32) << 28
                            | (1 as u32) << 30
                            | (1 as u32) << 31
                        && reg_ecx
                            & ((1 as u32) << 1
                                | (1 as u32) << 6
                                | (1 as u32) << 8
                                | (1 as u32) << 9
                                | (1 as u32) << 10
                                | (1 as u32) << 11
                                | (1 as u32) << 12
                                | (1 as u32) << 14)
                            == (1 as u32) << 1
                                | (1 as u32) << 6
                                | (1 as u32) << 8
                                | (1 as u32) << 9
                                | (1 as u32) << 10
                                | (1 as u32) << 11
                                | (1 as u32) << 12
                                | (1 as u32) << 14
                    {
                        HAS_AVX512
                    } else {
                        0
                    }) as u32;
                }
            }
        }
    }
    return (flags & mask) as i32;
}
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
