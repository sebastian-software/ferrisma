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

// Ported from upstream/dav1d/src/data.c.

use crate::common::r#ref::{dav1d_ref_create, dav1d_ref_dec, dav1d_ref_inc};
use crate::types::{Dav1dData, NO_TIMESTAMP};

impl Dav1dData {
    pub(crate) const EMPTY: Self = Self {
        data: core::ptr::null(),
        sz: 0,
        ref_0: core::ptr::null_mut(),
        timestamp: NO_TIMESTAMP,
    };

    /// A copy of the bytes, or `None` without memory.
    pub(crate) fn copy(bytes: &[u8], timestamp: i64) -> Option<Self> {
        // SAFETY: the new buffer has the size of the bytes.
        unsafe {
            let ref_0 = dav1d_ref_create(bytes.len());
            if ref_0.is_null() {
                return None;
            }
            let data = (*ref_0).data.cast::<u8>();
            data.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
            Some(Self {
                data,
                sz: bytes.len(),
                ref_0,
                timestamp,
            })
        }
    }
}

/// `dst` must be empty, or it leaks.
pub(crate) unsafe fn dav1d_data_ref(dst: *mut Dav1dData, src: *const Dav1dData) {
    debug_assert!((*dst).data.is_null());
    if !(*src).ref_0.is_null() {
        debug_assert!(!(*src).data.is_null());
        dav1d_ref_inc((*src).ref_0);
    }
    *dst = *src;
}

pub(crate) unsafe fn dav1d_data_unref(data: *mut Dav1dData) {
    dav1d_ref_dec(&raw mut (*data).ref_0);
    *data = Dav1dData::EMPTY;
}
