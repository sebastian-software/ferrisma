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

// Ported from upstream/dav1d/src/cpu.c.

use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

use crate::common::log::log;
use crate::types::Dav1dContext;

#[cfg_attr(feature = "port-test-bridges", no_mangle)]
pub(crate) static dav1d_cpu_flags: AtomicU32 = AtomicU32::new(0);

#[cfg_attr(feature = "port-test-bridges", no_mangle)]
pub(crate) static dav1d_cpu_flags_mask: AtomicU32 = AtomicU32::new(!0);

#[cfg_attr(feature = "port-test-bridges", no_mangle)]
#[cold]
pub(crate) extern "C" fn dav1d_init_cpu() {
    dav1d_cpu_flags.store(crate::simd::cpu::dav1d_get_cpu_flags_native(), Relaxed);
    // dav1d-dispatch
}

/// Restricts the SIMD instructions of all decoders that open afterwards to those of the original
/// with the same mask. With 0, there are none.
#[cfg_attr(feature = "port-test-bridges", no_mangle)]
#[cold]
pub extern "C" fn dav1d_set_cpu_flags_mask(mask: u32) {
    dav1d_cpu_flags_mask.store(mask, Relaxed);
}

#[cold]
pub(crate) unsafe fn dav1d_num_logical_processors(c: *mut Dav1dContext) -> i32 {
    crate::platform::logical_processors().unwrap_or_else(|| {
        log(
            c,
            format_args!("Unable to detect thread count, defaulting to single-threaded mode\n"),
        );
        1
    })
}
