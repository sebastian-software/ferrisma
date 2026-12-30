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

#![forbid(unsafe_code)]

use crate::common::r#ref::Dav1dRef;
use crate::types::{Dav1dData, NO_TIMESTAMP};

impl Dav1dData {
    pub(crate) const EMPTY: Self = Self {
        data: core::ptr::null(),
        sz: 0,
        ref_0: None,
        timestamp: NO_TIMESTAMP,
    };

    /// A copy of the bytes, or `None` without memory.
    pub(crate) fn copy(bytes: &[u8], timestamp: i64) -> Option<Self> {
        let ref_0 = Dav1dRef::from_slice(bytes)?;
        let data = ref_0.as_mut_ptr().cast::<u8>().cast_const();
        Some(Self {
            data,
            sz: bytes.len(),
            ref_0: Some(ref_0),
            timestamp,
        })
    }
}

/// Shares `src`'s underlying data reference into an empty `dst`.
pub(crate) fn dav1d_data_ref(dst: &mut Dav1dData, src: &Dav1dData) {
    debug_assert!(dst.data.is_null());
    if src.ref_0.is_some() {
        debug_assert!(!src.data.is_null());
    }
    *dst = src.clone();
}

/// Releases any reference held by `data` and resets it to [`Dav1dData::EMPTY`].
pub(crate) fn dav1d_data_unref(data: &mut Dav1dData) {
    *data = Dav1dData::EMPTY;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_copy_ref_and_unref() {
        let mut src = Dav1dData::copy(b"av1-obu", 42).unwrap();
        assert_eq!(src.sz, 7);
        assert_eq!(src.timestamp, 42);
        assert!(src.ref_0.as_ref().unwrap().is_unique());

        let mut dst = Dav1dData::EMPTY;
        dav1d_data_ref(&mut dst, &src);
        assert_eq!(dst.data, src.data);
        assert_eq!(dst.sz, 7);
        assert_eq!(dst.timestamp, 42);
        assert!(!src.ref_0.as_ref().unwrap().is_unique());

        dav1d_data_unref(&mut src);
        assert!(src.data.is_null());
        assert_eq!(src.sz, 0);
        assert!(src.ref_0.is_none());
        assert_eq!(src.timestamp, NO_TIMESTAMP);
        assert!(dst.ref_0.as_ref().unwrap().is_unique());

        dav1d_data_unref(&mut dst);
        assert!(dst.ref_0.is_none());
    }
}
