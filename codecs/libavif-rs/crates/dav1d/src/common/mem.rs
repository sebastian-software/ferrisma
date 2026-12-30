/*
 * Copyright © 2020, VideoLAN and dav1d authors
 * Copyright © 2020, Two Orioles, LLC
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

// Ported from upstream/dav1d/src/mem.c.

#![forbid(unsafe_code)]

use core::ffi::c_void;
use core::mem;
use core::sync::atomic::AtomicU8;
use std::sync::{Arc, Mutex, PoisonError};

use crate::platform::fault_fails;

/// Guaranteed alignment in bytes for all pooled and standalone SIMD/picture buffers.
pub(crate) const BUFFER_ALIGN: usize = 64;

/// A 64-byte-aligned block of interior-mutable bytes.
///
/// Storing `AtomicU8` (which wraps `UnsafeCell<u8>`) makes `&[Align64Block]` both
/// `Send + Sync` and interior-mutable across every byte, so worker threads holding
/// cloned `Arc` handles can legally write to disjoint tiles/rows through raw
/// pointers derived from the whole slice without Stacked Borrows or Tree Borrows UB.
#[repr(C, align(64))]
struct Align64Block([AtomicU8; BUFFER_ALIGN]);

const _: () = assert!(
    mem::size_of::<Align64Block>() == BUFFER_ALIGN
        && mem::align_of::<Align64Block>() == BUFFER_ALIGN
);

impl Align64Block {
    #[inline]
    fn zeroed() -> Self {
        Self([const { AtomicU8::new(0) }; BUFFER_ALIGN])
    }
}

/// An owned, 64-byte-aligned, zero-initialized byte buffer with interior mutability.
pub(crate) struct AlignedBuf {
    storage: Vec<Align64Block>,
    size: usize,
}

impl AlignedBuf {
    /// Allocates a zero-initialized 64-byte-aligned buffer of at least `size` bytes,
    /// or `None` on overflow, fault injection, or out-of-memory.
    pub(crate) fn new_zeroed(size: usize) -> Option<Self> {
        if fault_fails() {
            return None;
        }
        let blocks = size.checked_add(BUFFER_ALIGN - 1)? / BUFFER_ALIGN;
        let alloc_blocks = blocks.max(1);
        if alloc_blocks > (isize::MAX as usize) / BUFFER_ALIGN {
            return None;
        }
        let mut storage = Vec::new();
        storage.try_reserve_exact(alloc_blocks).ok()?;
        storage.resize_with(alloc_blocks, Align64Block::zeroed);
        Some(Self { storage, size })
    }

    /// Allocates a 64-byte-aligned buffer containing a copy of `bytes` (with trailing
    /// padding in the final 64-byte block zeroed), or `None` without memory.
    pub(crate) fn from_slice(bytes: &[u8]) -> Option<Self> {
        let mut buf = Self::new_zeroed(bytes.len())?;
        let (chunks, rem) = bytes.as_chunks::<BUFFER_ALIGN>();
        for (block, chunk) in buf.storage.iter_mut().zip(chunks) {
            for (dst, &src) in block.0.iter_mut().zip(chunk) {
                *dst.get_mut() = src;
            }
        }
        if !rem.is_empty() {
            let last = &mut buf.storage[chunks.len()];
            for (dst, &src) in last.0.iter_mut().zip(rem) {
                *dst.get_mut() = src;
            }
        }
        Some(buf)
    }

    /// Returns a 64-byte-aligned pointer with interior-mutable provenance over the
    /// entire backing allocation.
    #[inline]
    pub(crate) fn as_mut_ptr(&self) -> *mut u8 {
        self.storage.as_slice().as_ptr().cast::<u8>().cast_mut()
    }

    #[inline]
    pub(crate) fn as_void_ptr(&self) -> *mut c_void {
        self.as_mut_ptr().cast()
    }

    #[inline]
    pub(crate) fn size(&self) -> usize {
        self.size
    }
}

struct PoolInner {
    buffers: Vec<AlignedBuf>,
    ended: bool,
}

/// Thread-safe free-list pool of 64-byte-aligned buffers.
///
/// The pool stays alive until the decoder ends it *and* every checked-out
/// [`PooledBuf`] has been dropped.
pub(crate) struct MemPool {
    inner: Mutex<PoolInner>,
}

impl MemPool {
    /// Creates a new memory pool, or `None` on fault injection.
    #[cold]
    pub(crate) fn new() -> Option<Arc<Self>> {
        if fault_fails() {
            return None;
        }
        Some(Arc::new(Self {
            inner: Mutex::new(PoolInner {
                buffers: Vec::new(),
                ended: false,
            }),
        }))
    }

    /// Pops a 64-byte-aligned buffer of `size` bytes from the pool, or allocates a
    /// fresh zeroed one. Returns `None` without memory.
    ///
    /// A newly allocated buffer is zero-initialized; a reused buffer retains whatever
    /// an earlier user wrote (never uninitialized memory, so a damaged frame referencing
    /// an unwritten buffer still sees valid bytes).
    pub(crate) fn pop(self: &Arc<Self>, size: usize) -> Option<PooledBuf> {
        let cached = {
            let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
            inner.buffers.pop()
        };
        let buf = match cached {
            Some(buf) if buf.size() == size => buf,
            other => {
                // Drop any mismatched buffer outside the pool lock.
                drop(other);
                AlignedBuf::new_zeroed(size)?
            }
        };
        Some(PooledBuf {
            buf: Some(buf),
            pool: Arc::clone(self),
        })
    }

    /// Marks the pool ended and immediately frees all currently cached buffers.
    /// Buffers still in use will be freed instead of cached when dropped.
    #[cold]
    pub(crate) fn end(&self) {
        let cached = {
            let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
            inner.ended = true;
            mem::take(&mut inner.buffers)
        };
        drop(cached);
    }
}

/// A 64-byte-aligned buffer checked out from a [`MemPool`].
///
/// Automatically returns its buffer to the pool on drop (or frees it if the pool
/// has already ended).
pub(crate) struct PooledBuf {
    buf: Option<AlignedBuf>,
    pool: Arc<MemPool>,
}

impl PooledBuf {
    #[inline]
    pub(crate) fn as_mut_ptr(&self) -> *mut u8 {
        self.buf
            .as_ref()
            .expect("PooledBuf accessed after drop")
            .as_mut_ptr()
    }

    #[inline]
    pub(crate) fn as_void_ptr(&self) -> *mut c_void {
        self.as_mut_ptr().cast()
    }
}

impl Drop for PooledBuf {
    fn drop(&mut self) {
        let Some(buf) = self.buf.take() else {
            return;
        };
        let to_drop = {
            let mut inner = self
                .pool
                .inner
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if inner.ended {
                Some(buf)
            } else {
                inner.buffers.push(buf);
                None
            }
        };
        drop(to_drop);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::sync::atomic::Ordering;

    #[test]
    fn buffers_always_have_a_value_and_64_byte_alignment() {
        const SIZE: usize = 1 << 16;
        let pool = MemPool::new().unwrap();
        let buf = pool.pop(SIZE).unwrap();
        assert!(buf.as_mut_ptr().addr().is_multiple_of(BUFFER_ALIGN));
        let inner = buf.buf.as_ref().unwrap();
        assert!(inner
            .storage
            .iter()
            .flat_map(|block| block.0.iter())
            .all(|byte| byte.load(Ordering::Relaxed) == 0));
        drop(buf);
        pool.end();
    }

    #[test]
    fn pool_reuses_same_size_and_replaces_different_size() {
        let pool = MemPool::new().unwrap();
        let first = pool.pop(256).unwrap();
        let first_addr = first.as_mut_ptr().addr();
        first.buf.as_ref().unwrap().storage[0].0[0].store(0x5a, Ordering::Relaxed);
        drop(first);

        let reused = pool.pop(256).unwrap();
        assert_eq!(reused.as_mut_ptr().addr(), first_addr);
        assert_eq!(
            reused.buf.as_ref().unwrap().storage[0].0[0].load(Ordering::Relaxed),
            0x5a
        );
        drop(reused);

        let resized = pool.pop(512).unwrap();
        assert!(resized.as_mut_ptr().addr().is_multiple_of(BUFFER_ALIGN));
        assert_eq!(
            resized.buf.as_ref().unwrap().storage[0].0[0].load(Ordering::Relaxed),
            0
        );
        drop(resized);
        pool.end();
    }

    #[test]
    fn pool_outlives_decoder_until_last_buffer_drops() {
        let pool = MemPool::new().unwrap();
        let checked_out = pool.pop(128).unwrap();
        let cached = pool.pop(128).unwrap();
        drop(cached);

        pool.end();
        drop(pool);
        assert!(checked_out.as_mut_ptr().addr().is_multiple_of(BUFFER_ALIGN));
        drop(checked_out);
    }

    #[test]
    fn zero_size_and_overflow_are_handled_cleanly() {
        let zero = AlignedBuf::new_zeroed(0).unwrap();
        assert!(zero.as_mut_ptr().addr().is_multiple_of(BUFFER_ALIGN));
        assert!(!zero.as_mut_ptr().is_null());
        assert_eq!(zero.size(), 0);

        assert!(AlignedBuf::new_zeroed(usize::MAX).is_none());
        assert!(AlignedBuf::new_zeroed((isize::MAX as usize) + 1).is_none());
    }

    #[test]
    fn from_slice_copies_exact_bytes_and_zeroes_padding() {
        let input: Vec<u8> = (0u8..100).collect();
        let buf = AlignedBuf::from_slice(&input).unwrap();
        assert!(buf.as_mut_ptr().addr().is_multiple_of(BUFFER_ALIGN));
        assert_eq!(buf.size(), input.len());
        let bytes: Vec<u8> = buf
            .storage
            .iter()
            .flat_map(|block| block.0.iter())
            .map(|b| b.load(Ordering::Relaxed))
            .collect();
        assert_eq!(&bytes[..input.len()], &input[..]);
        assert!(bytes[input.len()..].iter().all(|&b| b == 0));
    }
}
