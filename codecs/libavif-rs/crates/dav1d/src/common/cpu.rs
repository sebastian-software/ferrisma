/*
 * Copyright © 2018, VideoLAN and dav1d authors
 * Copyright © 2018, Two Orioles, LLC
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

// Mechanically translated from upstream/dav1d/src/cpu.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::common::log::dav1d_log;
use crate::types::*;

pub const ENOSYS: i32 = libc::ENOSYS;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_cpu_flags")]
pub static mut dav1d_cpu_flags: u32 = 0 as u32;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_cpu_flags_mask")]
pub static mut dav1d_cpu_flags_mask: u32 = !(0 as u32);
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_init_cpu")]
#[cold]
pub unsafe extern "C" fn dav1d_init_cpu() {
    dav1d_cpu_flags = crate::simd::cpu::dav1d_get_cpu_flags_native(); // dav1d-dispatch
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_set_cpu_flags_mask"
)]
#[cold]
pub unsafe extern "C" fn dav1d_set_cpu_flags_mask(mask: u32) {
    dav1d_cpu_flags_mask = mask;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_num_logical_processors"
)]
#[cold]
pub unsafe extern "C" fn dav1d_num_logical_processors(c: *mut Dav1dContext) -> i32 {
    if let Some(num_processors) = crate::platform::logical_processors() {
        return num_processors;
    }
    if !c.is_null() {
        dav1d_log(
            c,
            b"Unable to detect thread count, defaulting to single-threaded mode\n\0" as *const u8
                as *const core::ffi::c_char,
        );
    }
    return 1;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_getauxval")]
#[cold]
pub unsafe extern "C" fn dav1d_getauxval(mut type_0: core::ffi::c_ulong) -> core::ffi::c_ulong {
    *crate::platform::errno_ptr() = ENOSYS;
    return 0 as core::ffi::c_ulong;
}
