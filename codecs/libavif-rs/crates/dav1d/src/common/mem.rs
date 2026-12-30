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
use core::sync::atomic::{AtomicU8, Ordering};

use crate::platform::{fault_fails, HeaderBuf, SharedMutex};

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

    /// Loads `N` bytes starting at `byte_offset` using relaxed atomic loads.
    ///
    /// Safe for concurrent tile workers reading immutable or disjoint regions.
    #[inline]
    pub(crate) fn load_bytes<const N: usize>(&self, byte_offset: usize) -> [u8; N] {
        const { assert!(N <= BUFFER_ALIGN) };
        debug_assert!(byte_offset
            .checked_add(N)
            .is_some_and(|end| end <= self.size));
        let block_idx = byte_offset / BUFFER_ALIGN;
        let in_block = byte_offset % BUFFER_ALIGN;
        let mut out = [0u8; N];
        if in_block + N <= BUFFER_ALIGN {
            let block = &self.storage[block_idx].0;
            for i in 0..N {
                out[i] = block[in_block + i].load(Ordering::Relaxed);
            }
        } else {
            let first = &self.storage[block_idx].0;
            let second = &self.storage[block_idx + 1].0;
            let split = BUFFER_ALIGN - in_block;
            for i in 0..split {
                out[i] = first[in_block + i].load(Ordering::Relaxed);
            }
            for i in split..N {
                out[i] = second[i - split].load(Ordering::Relaxed);
            }
        }
        out
    }

    /// Stores `N` bytes starting at `byte_offset` using relaxed atomic stores.
    ///
    /// Safe for concurrent tile workers writing disjoint byte ranges.
    #[inline]
    pub(crate) fn store_bytes<const N: usize>(&self, byte_offset: usize, bytes: [u8; N]) {
        const { assert!(N <= BUFFER_ALIGN) };
        debug_assert!(byte_offset
            .checked_add(N)
            .is_some_and(|end| end <= self.size));
        let block_idx = byte_offset / BUFFER_ALIGN;
        let in_block = byte_offset % BUFFER_ALIGN;
        if in_block + N <= BUFFER_ALIGN {
            let block = &self.storage[block_idx].0;
            for i in 0..N {
                block[in_block + i].store(bytes[i], Ordering::Relaxed);
            }
        } else {
            let first = &self.storage[block_idx].0;
            let second = &self.storage[block_idx + 1].0;
            let split = BUFFER_ALIGN - in_block;
            for i in 0..split {
                first[in_block + i].store(bytes[i], Ordering::Relaxed);
            }
            for i in split..N {
                second[i - split].store(bytes[i], Ordering::Relaxed);
            }
        }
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
#[derive(Clone)]
pub(crate) struct MemPool {
    inner: SharedMutex<PoolInner>,
}

impl MemPool {
    /// Creates a new memory pool, or `None` on OOM or fault injection.
    #[cold]
    pub(crate) fn new() -> Option<Self> {
        let inner = SharedMutex::try_new(PoolInner {
            buffers: Vec::new(),
            ended: false,
        })?;
        Some(Self { inner })
    }

    /// Pops a 64-byte-aligned buffer of `size` bytes from the pool, or allocates a
    /// fresh zeroed one. Returns `None` without memory.
    ///
    /// A newly allocated buffer is zero-initialized; a reused buffer retains whatever
    /// an earlier user wrote (never uninitialized memory, so a damaged frame referencing
    /// an unwritten buffer still sees valid bytes).
    pub(crate) fn pop(&self, size: usize) -> Option<PooledBuf> {
        let cached = {
            let mut inner = self.inner.lock();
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
            pool: self.clone(),
        })
    }

    /// Marks the pool ended and immediately frees all currently cached buffers.
    /// Buffers still in use will be freed instead of cached when dropped.
    #[cold]
    pub(crate) fn end(&self) {
        let cached = {
            let mut inner = self.inner.lock();
            inner.ended = true;
            mem::take(&mut inner.buffers)
        };
        drop(cached);
    }
}

/// A 64-byte-aligned buffer checked out from a [`MemPool`].
///
/// Automatically returns its buffer to the pool on drop (or frees it if the pool
/// has already ended or caching cannot reserve space).
pub(crate) struct PooledBuf {
    buf: Option<AlignedBuf>,
    pool: MemPool,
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

    #[inline]
    pub(crate) fn load_bytes<const N: usize>(&self, byte_offset: usize) -> [u8; N] {
        self.buf
            .as_ref()
            .expect("PooledBuf accessed after drop")
            .load_bytes(byte_offset)
    }

    #[inline]
    pub(crate) fn store_bytes<const N: usize>(&self, byte_offset: usize, bytes: [u8; N]) {
        self.buf
            .as_ref()
            .expect("PooledBuf accessed after drop")
            .store_bytes(byte_offset, bytes);
    }
}

impl Drop for PooledBuf {
    fn drop(&mut self) {
        let Some(buf) = self.buf.take() else {
            return;
        };
        let to_drop = {
            let mut inner = self.pool.inner.lock();
            if !inner.ended && inner.buffers.try_reserve(1).is_ok() {
                inner.buffers.push(buf);
                None
            } else {
                Some(buf)
            }
        };
        drop(to_drop);
    }
}

struct HeaderPoolInner<T> {
    buffers: Vec<HeaderBuf<T>>,
    ended: bool,
}

/// Thread-safe free-list pool of typed, pinned header buffers with fallible allocation.
pub(crate) struct HeaderPool<T> {
    inner: SharedMutex<HeaderPoolInner<T>>,
}

impl<T> Clone for HeaderPool<T> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
        }
    }
}

impl<T: Default> HeaderPool<T> {
    /// Creates a new header pool, or `None` on OOM or fault injection.
    #[cold]
    pub(crate) fn new() -> Option<Self> {
        let inner = SharedMutex::try_new(HeaderPoolInner {
            buffers: Vec::new(),
            ended: false,
        })?;
        Some(Self { inner })
    }

    /// Pops a cached [`HeaderBuf<T>`] from the pool or allocates a fresh default-initialized
    /// one. Returns `None` on OOM or fault injection.
    pub(crate) fn pop(&self) -> Option<PooledHeader<T>> {
        let cached = {
            let mut inner = self.inner.lock();
            inner.buffers.pop()
        };
        let buf = match cached {
            Some(buf) => buf,
            None => HeaderBuf::try_new(T::default())?,
        };
        Some(PooledHeader {
            buf: Some(buf),
            pool: self.clone(),
        })
    }

    /// Marks the pool ended and immediately frees all currently cached buffers.
    #[cold]
    pub(crate) fn end(&self) {
        let cached = {
            let mut inner = self.inner.lock();
            inner.ended = true;
            mem::take(&mut inner.buffers)
        };
        drop(cached);
    }
}

/// A typed header buffer checked out from a [`HeaderPool<T>`].
///
/// Automatically returns its buffer to the pool on drop (or frees it if the pool
/// has already ended or caching cannot reserve space).
pub(crate) struct PooledHeader<T> {
    buf: Option<HeaderBuf<T>>,
    pool: HeaderPool<T>,
}

impl<T> PooledHeader<T> {
    #[inline]
    pub(crate) fn get(&self) -> &T {
        self.buf
            .as_ref()
            .expect("PooledHeader accessed after drop")
            .get()
    }

    #[inline]
    pub(crate) fn get_mut(&mut self) -> &mut T {
        self.buf
            .as_mut()
            .expect("PooledHeader accessed after drop")
            .get_mut()
    }

    #[inline]
    pub(crate) fn as_mut_ptr(&self) -> *mut T {
        self.buf
            .as_ref()
            .expect("PooledHeader accessed after drop")
            .as_mut_ptr()
    }
}

impl<T> Drop for PooledHeader<T> {
    fn drop(&mut self) {
        let Some(buf) = self.buf.take() else {
            return;
        };
        let to_drop = {
            let mut inner = self.pool.inner.lock();
            if !inner.ended && inner.buffers.try_reserve(1).is_ok() {
                inner.buffers.push(buf);
                None
            } else {
                Some(buf)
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
        let buf = MemPool::pop(&pool, SIZE).unwrap();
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
        let first = MemPool::pop(&pool, 256).unwrap();
        let first_addr = first.as_mut_ptr().addr();
        first.buf.as_ref().unwrap().storage[0].0[0].store(0x5a, Ordering::Relaxed);
        drop(first);

        let reused = MemPool::pop(&pool, 256).unwrap();
        assert_eq!(reused.as_mut_ptr().addr(), first_addr);
        assert_eq!(
            reused.buf.as_ref().unwrap().storage[0].0[0].load(Ordering::Relaxed),
            0x5a
        );
        drop(reused);

        let resized = MemPool::pop(&pool, 512).unwrap();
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
        let checked_out = MemPool::pop(&pool, 128).unwrap();
        let cached = MemPool::pop(&pool, 128).unwrap();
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

    #[test]
    fn load_and_store_bytes_work_within_and_across_block_boundaries() {
        let buf = AlignedBuf::new_zeroed(130).unwrap();
        for offset in [0usize, 5, 59, 60, 61, 62, 63, 64, 125] {
            let pattern = [
                (offset as u8).wrapping_add(1),
                (offset as u8).wrapping_add(2),
                (offset as u8).wrapping_add(3),
                (offset as u8).wrapping_add(4),
                (offset as u8).wrapping_add(5),
            ];
            buf.store_bytes(offset, pattern);
            assert_eq!(buf.load_bytes::<5>(offset), pattern);
        }
    }
}
