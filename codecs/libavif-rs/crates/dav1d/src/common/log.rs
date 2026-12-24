/*
 * Copyright © 2018, VideoLAN and dav1d authors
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

// Mechanically translated from upstream/dav1d/src/log.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::types::*;

extern "C" {
    fn vfprintf(_: *mut FILE, _: *const core::ffi::c_char, _: core::ffi::VaList) -> i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_log_default_callback"
)]
#[cold]
pub unsafe extern "C" fn dav1d_log_default_callback(
    cookie: *mut core::ffi::c_void,
    format: *const core::ffi::c_char,
    mut ap: core::ffi::VaList,
) {
    vfprintf(crate::platform::stderr(), format, ap);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_log")]
#[cold]
pub unsafe extern "C" fn dav1d_log(
    c: *mut Dav1dContext,
    format: *const core::ffi::c_char,
    mut args: ...
) {
    if c.is_null() as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(*b"dav1d_log\0")).as_ptr(),
            b"log.c\0" as *const u8 as *const core::ffi::c_char,
            47,
            b"c != NULL\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    if ((*c).logger.callback).is_none() {
        return;
    }
    let ap = args.clone();
    ((*c).logger.callback).expect("non-null function pointer")((*c).logger.cookie, format, ap);
}
