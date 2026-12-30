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

// Ported from upstream/dav1d/src/ref.c.

#![forbid(unsafe_code)]

use core::ffi::c_void;

use crate::common::mem::{AlignedBuf, HeaderPool, MemPool, PooledBuf, PooledHeader};
use crate::platform::{fault_fails, HeaderBuf, Shared};
use crate::types::{
    Dav1dContentLightLevel, Dav1dFrameHeader, Dav1dMasteringDisplay, Dav1dSequenceHeader,
};

/// Owned ITU-T T.35 metadata entry stored behind a shared [`Dav1dRef`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OwnedItutT35 {
    pub country_code: u8,
    pub country_code_extension: u8,
    pub payload: Vec<u8>,
}

enum RefPayload {
    Aligned(AlignedBuf),
    Pooled(PooledBuf),
    ItutT35(Vec<OwnedItutT35>),
    SeqHdr(PooledHeader<Dav1dSequenceHeader>),
    FrameHdr(PooledHeader<Dav1dFrameHeader>),
    ContentLight(HeaderBuf<Dav1dContentLightLevel>),
    MasteringDisplay(HeaderBuf<Dav1dMasteringDisplay>),
}

/// Atomically reference-counted ownership handle for decoder buffers and metadata.
///
/// Cloning increments the reference count; dropping decrements it and frees or
/// returns the backing buffer to its [`MemPool`] once the last handle drops.
#[derive(Clone)]
pub(crate) struct Dav1dRef(Shared<RefPayload>);

impl Dav1dRef {
    /// Allocates a standalone 64-byte-aligned, zero-initialized buffer of `size` bytes,
    /// or `None` without memory.
    #[cfg(test)]
    pub(crate) fn create(size: usize) -> Option<Self> {
        let buf = AlignedBuf::new_zeroed(size)?;
        Some(Self(Shared::try_new(RefPayload::Aligned(buf))?))
    }

    /// Allocates a standalone 64-byte-aligned buffer initialized with a copy of `bytes`,
    /// or `None` without memory.
    pub(crate) fn from_slice(bytes: &[u8]) -> Option<Self> {
        let buf = AlignedBuf::from_slice(bytes)?;
        Some(Self(Shared::try_new(RefPayload::Aligned(buf))?))
    }

    /// Pops a 64-byte-aligned buffer of `size` bytes from `pool`, or `None` without memory.
    pub(crate) fn create_using_pool(pool: &MemPool, size: usize) -> Option<Self> {
        let buf = pool.pop(size)?;
        Some(Self(Shared::try_new(RefPayload::Pooled(buf))?))
    }

    /// Pops a typed sequence header buffer from `pool`, or `None` without memory.
    pub(crate) fn create_seq_hdr(pool: &HeaderPool<Dav1dSequenceHeader>) -> Option<Self> {
        let buf = pool.pop()?;
        Some(Self(Shared::try_new(RefPayload::SeqHdr(buf))?))
    }

    /// Pops a typed frame header buffer from `pool`, or `None` without memory.
    pub(crate) fn create_frame_hdr(pool: &HeaderPool<Dav1dFrameHeader>) -> Option<Self> {
        let buf = pool.pop()?;
        Some(Self(Shared::try_new(RefPayload::FrameHdr(buf))?))
    }

    /// Allocates a standalone content light level metadata buffer, or `None` without memory.
    pub(crate) fn create_content_light(value: Dav1dContentLightLevel) -> Option<Self> {
        let buf = HeaderBuf::try_new(value)?;
        Some(Self(Shared::try_new(RefPayload::ContentLight(buf))?))
    }

    /// Allocates a standalone mastering display metadata buffer, or `None` without memory.
    pub(crate) fn create_mastering_display(value: Dav1dMasteringDisplay) -> Option<Self> {
        let buf = HeaderBuf::try_new(value)?;
        Some(Self(Shared::try_new(RefPayload::MasteringDisplay(buf))?))
    }

    /// Returns a 64-byte-aligned pointer with interior-mutable provenance over the
    /// backing byte buffer.
    #[inline]
    pub(crate) fn as_mut_ptr(&self) -> *mut c_void {
        match &*self.0 {
            RefPayload::Aligned(buf) => buf.as_void_ptr(),
            RefPayload::Pooled(buf) => buf.as_void_ptr(),
            _ => panic!("as_mut_ptr called on non-byte Dav1dRef"),
        }
    }

    /// Loads `N` bytes starting at `byte_offset` using relaxed atomic loads.
    #[inline]
    pub(crate) fn load_bytes<const N: usize>(&self, byte_offset: usize) -> [u8; N] {
        match &*self.0 {
            RefPayload::Aligned(buf) => buf.load_bytes(byte_offset),
            RefPayload::Pooled(buf) => buf.load_bytes(byte_offset),
            _ => panic!("load_bytes called on non-byte Dav1dRef"),
        }
    }

    /// Stores `N` bytes starting at `byte_offset` using relaxed atomic stores.
    #[inline]
    pub(crate) fn store_bytes<const N: usize>(&self, byte_offset: usize, bytes: [u8; N]) {
        match &*self.0 {
            RefPayload::Aligned(buf) => buf.store_bytes(byte_offset, bytes),
            RefPayload::Pooled(buf) => buf.store_bytes(byte_offset, bytes),
            _ => panic!("store_bytes called on non-byte Dav1dRef"),
        }
    }

    /// Borrows the sequence header owned by this reference.
    #[inline]
    pub(crate) fn as_seq_hdr(&self) -> &Dav1dSequenceHeader {
        match &*self.0 {
            RefPayload::SeqHdr(hdr) => hdr.get(),
            _ => panic!("as_seq_hdr called on non-sequence-header Dav1dRef"),
        }
    }

    /// Mutably borrows the sequence header when uniquely owned.
    #[inline]
    pub(crate) fn as_seq_hdr_mut(&mut self) -> Option<&mut Dav1dSequenceHeader> {
        match Shared::get_mut(&mut self.0)? {
            RefPayload::SeqHdr(hdr) => Some(hdr.get_mut()),
            _ => panic!("as_seq_hdr_mut called on non-sequence-header Dav1dRef"),
        }
    }

    /// Returns the stable raw pointer to the sequence header.
    #[inline]
    pub(crate) fn as_seq_hdr_ptr(&self) -> *mut Dav1dSequenceHeader {
        match &*self.0 {
            RefPayload::SeqHdr(hdr) => hdr.as_mut_ptr(),
            _ => panic!("as_seq_hdr_ptr called on non-sequence-header Dav1dRef"),
        }
    }

    /// Borrows the frame header owned by this reference.
    #[inline]
    pub(crate) fn as_frame_hdr(&self) -> &Dav1dFrameHeader {
        match &*self.0 {
            RefPayload::FrameHdr(hdr) => hdr.get(),
            _ => panic!("as_frame_hdr called on non-frame-header Dav1dRef"),
        }
    }

    /// Mutably borrows the frame header when uniquely owned.
    #[inline]
    pub(crate) fn as_frame_hdr_mut(&mut self) -> Option<&mut Dav1dFrameHeader> {
        match Shared::get_mut(&mut self.0)? {
            RefPayload::FrameHdr(hdr) => Some(hdr.get_mut()),
            _ => panic!("as_frame_hdr_mut called on non-frame-header Dav1dRef"),
        }
    }

    /// Returns the stable raw pointer with interior-mutable provenance to the frame header.
    #[inline]
    pub(crate) fn as_frame_hdr_ptr(&self) -> *mut Dav1dFrameHeader {
        match &*self.0 {
            RefPayload::FrameHdr(hdr) => hdr.as_mut_ptr(),
            _ => panic!("as_frame_hdr_ptr called on non-frame-header Dav1dRef"),
        }
    }

    /// Borrows the content light level metadata owned by this reference.
    #[inline]
    pub(crate) fn as_content_light(&self) -> &Dav1dContentLightLevel {
        match &*self.0 {
            RefPayload::ContentLight(cll) => cll.get(),
            _ => panic!("as_content_light called on non-content-light Dav1dRef"),
        }
    }

    /// Returns the stable raw pointer to the content light level metadata.
    #[inline]
    pub(crate) fn as_content_light_ptr(&self) -> *mut Dav1dContentLightLevel {
        match &*self.0 {
            RefPayload::ContentLight(cll) => cll.as_mut_ptr(),
            _ => panic!("as_content_light_ptr called on non-content-light Dav1dRef"),
        }
    }

    /// Borrows the mastering display metadata owned by this reference.
    #[inline]
    pub(crate) fn as_mastering_display(&self) -> &Dav1dMasteringDisplay {
        match &*self.0 {
            RefPayload::MasteringDisplay(mdcv) => mdcv.get(),
            _ => panic!("as_mastering_display called on non-mastering-display Dav1dRef"),
        }
    }

    /// Returns the stable raw pointer to the mastering display metadata.
    #[inline]
    pub(crate) fn as_mastering_display_ptr(&self) -> *mut Dav1dMasteringDisplay {
        match &*self.0 {
            RefPayload::MasteringDisplay(mdcv) => mdcv.as_mut_ptr(),
            _ => panic!("as_mastering_display_ptr called on non-mastering-display Dav1dRef"),
        }
    }

    /// Returns `true` if this is the sole strong reference to the underlying payload.
    #[inline]
    pub(crate) fn is_unique(&self) -> bool {
        Shared::strong_count(&self.0) == 1
    }

    /// Appends an ITU-T T.35 metadata item to a uniquely owned stream metadata list,
    /// creating the list on the first item. Returns `Err(-EINVAL)` on limit overflow or
    /// `Err(-ENOMEM)` on OOM / fault injection.
    pub(crate) fn push_itut_t35(
        slot: &mut Option<Self>,
        country_code: u8,
        country_code_extension: u8,
        payload_bytes: &[u8],
    ) -> Result<(), i32> {
        // Match upstream dav1d's upper bound (`INT_MAX / sizeof(Dav1dITUTT35)`).
        const MAX_ITEMS: usize = (i32::MAX as usize) / 24;

        let current_len = slot.as_ref().map_or(0, |r| r.itut_t35_items().len());
        if current_len >= MAX_ITEMS {
            return Err(-libc::EINVAL);
        }
        if fault_fails() {
            return Err(-libc::ENOMEM);
        }
        let mut payload = Vec::new();
        if payload.try_reserve_exact(payload_bytes.len()).is_err() {
            return Err(-libc::ENOMEM);
        }
        payload.extend_from_slice(payload_bytes);
        let item = OwnedItutT35 {
            country_code,
            country_code_extension,
            payload,
        };

        match slot {
            None => {
                if fault_fails() {
                    return Err(-libc::ENOMEM);
                }
                let mut items = Vec::new();
                if items.try_reserve(1).is_err() {
                    return Err(-libc::ENOMEM);
                }
                items.push(item);
                let Some(shared) = Shared::try_new(RefPayload::ItutT35(items)) else {
                    return Err(-libc::ENOMEM);
                };
                *slot = Some(Self(shared));
                Ok(())
            }
            Some(existing) => {
                debug_assert!(existing.is_unique());
                let Some(RefPayload::ItutT35(items)) = Shared::get_mut(&mut existing.0) else {
                    return Err(-libc::EINVAL);
                };
                if fault_fails() {
                    return Err(-libc::ENOMEM);
                }
                if items.try_reserve(1).is_err() {
                    return Err(-libc::ENOMEM);
                }
                items.push(item);
                Ok(())
            }
        }
    }

    /// Borrows the ITU-T T.35 metadata entries owned by this reference.
    #[inline]
    pub(crate) fn itut_t35_items(&self) -> &[OwnedItutT35] {
        match &*self.0 {
            RefPayload::ItutT35(items) => items.as_slice(),
            _ => &[],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::mem::BUFFER_ALIGN;

    #[test]
    fn standalone_ref_tracks_uniqueness_and_alignment() {
        let r1 = Dav1dRef::create(128).unwrap();
        assert!(r1.is_unique());
        assert!(r1.as_mut_ptr().addr().is_multiple_of(BUFFER_ALIGN));

        let r2 = r1.clone();
        assert!(!r1.is_unique());
        assert!(!r2.is_unique());
        assert_eq!(r1.as_mut_ptr(), r2.as_mut_ptr());

        drop(r2);
        assert!(r1.is_unique());
    }

    #[test]
    fn pooled_ref_returns_buffer_on_last_drop() {
        let pool = MemPool::new().unwrap();
        let r1 = Dav1dRef::create_using_pool(&pool, 256).unwrap();
        let addr = r1.as_mut_ptr().addr();
        let r2 = r1.clone();
        drop(r1);
        assert!(r2.is_unique());
        drop(r2);

        let reused = Dav1dRef::create_using_pool(&pool, 256).unwrap();
        assert_eq!(reused.as_mut_ptr().addr(), addr);
        drop(reused);
        pool.end();
    }

    #[test]
    fn itut_t35_push_and_share() {
        let mut slot = None;
        assert_eq!(
            Dav1dRef::push_itut_t35(&mut slot, 0xb5, 0, b"hello"),
            Ok(())
        );
        assert_eq!(
            Dav1dRef::push_itut_t35(&mut slot, 0xff, 0x12, b"world"),
            Ok(())
        );

        let shared = slot.clone().unwrap();
        let items = shared.itut_t35_items();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].country_code, 0xb5);
        assert_eq!(items[0].payload, b"hello");
        assert_eq!(items[1].country_code, 0xff);
        assert_eq!(items[1].country_code_extension, 0x12);
        assert_eq!(items[1].payload, b"world");
    }
}
