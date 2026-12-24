/*
 * Copyright © 2024, VideoLAN and dav1d authors
 * Copyright © 2024, Two Orioles, LLC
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

// Mechanically translated from upstream/dav1d/src/ctx.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::types::*;
use libc::memset;

unsafe extern "C" fn memset_w1(ptr: *mut core::ffi::c_void, value: i32) {
    (*(&raw mut *(ptr as *mut u8).offset(0) as *mut u8 as *mut alias8)).u8_0 = (value * 0x1) as u8;
}
unsafe extern "C" fn memset_w2(ptr: *mut core::ffi::c_void, value: i32) {
    (*(&raw mut *(ptr as *mut u8).offset(0) as *mut u8 as *mut alias16)).u16_0 =
        (value * 0x101) as u16;
}
unsafe extern "C" fn memset_w4(ptr: *mut core::ffi::c_void, value: i32) {
    (*(&raw mut *(ptr as *mut u8).offset(0) as *mut u8 as *mut alias32)).u32_0 =
        (value as u32).wrapping_mul(0x1010101 as u32) as u32;
}
unsafe extern "C" fn memset_w8(ptr: *mut core::ffi::c_void, value: i32) {
    (*(&raw mut *(ptr as *mut u8).offset(0) as *mut u8 as *mut alias64)).u64_0 =
        (value as u64).wrapping_mul(0x101010101010101 as u64) as u64;
}
unsafe extern "C" fn memset_w16(ptr: *mut core::ffi::c_void, value: i32) {
    memset(
        &raw mut *(ptr as *mut u8).offset(0) as *mut u8 as *mut core::ffi::c_void,
        value,
        16 as usize,
    );
}
unsafe extern "C" fn memset_w32(ptr: *mut core::ffi::c_void, value: i32) {
    memset(
        &raw mut *(ptr as *mut u8).offset(0) as *mut u8 as *mut core::ffi::c_void,
        value,
        32 as usize,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_memset_pow2")]
pub static dav1d_memset_pow2: [dav1d_memset_pow2_fn; 6] = unsafe {
    [
        Some(memset_w1),
        Some(memset_w2),
        Some(memset_w4),
        Some(memset_w8),
        Some(memset_w16),
        Some(memset_w32),
    ]
};
