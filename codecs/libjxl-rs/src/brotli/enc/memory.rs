// Copyright 2015, 2016 Google Inc. All Rights Reserved.
// Distributed under the MIT license in licenses/BROTLI-MIT.txt.
// Mechanical translation of pinned Brotli c/enc/memory.{h,c} using the
// repository's callback-backed Allocator/Allocation storage.

use super::super::default_memory;
use super::super::memory::{AllocFunc, Allocation, Allocator, FreeFunc};
use std::ffi::c_void;
use std::marker::PhantomData;
use std::mem::{align_of, size_of};
use std::ops::{Deref, DerefMut};

/// Marker trait for plain-old-data encoder storage types where all-zeros is a
/// valid bit pattern and dropping the value is a no-op.
///
/// # Safety
/// Implementors must be `Copy + 'static`, have no drop glue, have alignment at
/// most `align_of::<f64>()` (guaranteed by both `default_memory` and standard C
/// `malloc` callbacks), and allow an all-zero byte representation.
pub(crate) unsafe trait Zeroable: Copy + 'static {}

// SAFETY: Primitive numeric types are POD, Copy, and valid when all-zero.
unsafe impl Zeroable for u8 {}
// SAFETY: Primitive numeric types are POD, Copy, and valid when all-zero.
unsafe impl Zeroable for u16 {}
// SAFETY: Primitive numeric types are POD, Copy, and valid when all-zero.
unsafe impl Zeroable for u32 {}
// SAFETY: Primitive numeric types are POD, Copy, and valid when all-zero.
unsafe impl Zeroable for u64 {}
// SAFETY: Primitive numeric types are POD, Copy, and valid when all-zero.
unsafe impl Zeroable for i32 {}
// SAFETY: Primitive numeric types are POD, Copy, and valid when all-zero.
unsafe impl Zeroable for usize {}
// SAFETY: Primitive numeric types are POD, Copy, and valid when all-zero.
unsafe impl Zeroable for f32 {}
// SAFETY: Primitive numeric types are POD, Copy, and valid when all-zero.
unsafe impl Zeroable for f64 {}

// SAFETY: All encoder POD structs below are `#[repr(C)]`, `Copy + 'static`,
// contain only primitive integers/floats/arrays of Zeroable types with
// alignment at most `align_of::<f64>()`, and have valid all-zero states.
unsafe impl Zeroable for super::command::Command {}
unsafe impl Zeroable for super::entropy_encode::HuffmanTree {}
unsafe impl<const N: usize> Zeroable for super::histogram::Histogram<N> {}
unsafe impl Zeroable for super::cluster::HistogramPair {}
unsafe impl Zeroable for super::bit_stream::MetablockArena {}
unsafe impl Zeroable for super::hash::ChainSlot {}
unsafe impl Zeroable for super::hash::BackwardMatch {}
unsafe impl Zeroable for super::backward_references_hq::ZopfliNode {}
unsafe impl Zeroable for super::compress_fragment::BrotliOnePassArena {}
unsafe impl Zeroable for super::compress_fragment_two_pass::BrotliTwoPassArena {}

/// Encoder memory manager corresponding to `MemoryManager` in `c/enc/memory.h`
/// under `BROTLI_ENCODER_CLEANUP_ON_OOM` semantics (never calls `exit(1)`).
#[derive(Clone, Copy)]
pub(crate) struct EncMemoryManager {
    allocator: Allocator,
    is_oom: bool,
}

impl EncMemoryManager {
    /// Creates a memory manager from optional C allocator callbacks.
    /// Rejects mixed `Some`/`None` pairs without invoking either callback,
    /// matching `BrotliBootstrapAlloc`.
    ///
    /// # Safety
    /// Same safety contract as [`Allocator::from_callbacks`].
    pub(crate) unsafe fn from_callbacks(
        alloc_func: Option<AllocFunc>,
        free_func: Option<FreeFunc>,
        opaque: *mut c_void,
    ) -> Option<Self> {
        let allocator = match (alloc_func, free_func) {
            (None, None) => default_memory::allocator(),
            (Some(alloc), Some(free)) => {
                // SAFETY: Caller upholds Allocator::from_callbacks contract.
                unsafe { Allocator::from_callbacks(Some(alloc), Some(free), opaque) }?
            }
            _ => return None,
        };
        Some(Self {
            allocator,
            is_oom: false,
        })
    }

    pub(crate) fn default_manager() -> Self {
        Self {
            allocator: default_memory::allocator(),
            is_oom: false,
        }
    }

    #[inline]
    pub(crate) fn is_oom(&self) -> bool {
        self.is_oom
    }

    /// Allocates raw bootstrap storage for the encoder instance itself.
    pub(crate) fn bootstrap_alloc(&self, size: usize) -> Option<Allocation> {
        self.allocator.allocate(size)
    }

    /// Allocates `count` zero-initialized elements of type `T`.
    /// Matches `BROTLI_ALLOC(m, T, count)`: returns empty buffer for `count == 0`
    /// without invoking the allocator, and sets `is_oom` on failure or overflow.
    pub(crate) fn alloc<T: Zeroable>(&mut self, count: usize) -> EncBuf<T> {
        if count == 0 {
            return EncBuf::empty();
        }
        if self.is_oom {
            return EncBuf::empty();
        }
        let Some(byte_size) = count.checked_mul(size_of::<T>()) else {
            self.is_oom = true;
            return EncBuf::empty();
        };
        let Some(mut alloc) = self.allocator.allocate(byte_size) else {
            self.is_oom = true;
            return EncBuf::empty();
        };
        if !(alloc.as_ptr() as usize).is_multiple_of(align_of::<T>()) {
            // Custom allocator returned an under-aligned block; refuse cleanly.
            drop(alloc);
            self.is_oom = true;
            return EncBuf::empty();
        }
        let raw = alloc.storage_mut();
        // SAFETY: `raw` is a valid, exclusively owned, writable slice of `byte_size` bytes.
        unsafe {
            std::ptr::write_bytes(raw.as_mut_ptr().cast::<u8>(), 0, raw.len());
        }
        EncBuf {
            alloc: Some(alloc),
            len: count,
            _marker: PhantomData,
        }
    }

    /// Allocates a single zero-initialized element of type `T`.
    pub(crate) fn alloc_one<T: Zeroable>(&mut self) -> Option<EncBox<T>> {
        let buf = self.alloc::<T>(1);
        if self.is_oom || buf.is_empty() {
            return None;
        }
        Some(EncBox { buf })
    }

    /// Releases an `EncBuf<T>`, resetting it to empty.
    #[inline]
    pub(crate) fn free<T: Zeroable>(&mut self, buf: &mut EncBuf<T>) {
        *buf = EncBuf::empty();
    }

    /// Matches `BROTLI_ENSURE_CAPACITY(m, T, buf, cap, requested)`.
    pub(crate) fn ensure_capacity<T: Zeroable>(&mut self, buf: &mut EncBuf<T>, requested: usize) {
        let old_cap = buf.len();
        if old_cap < requested {
            let mut new_size = if old_cap == 0 { requested } else { old_cap };
            while new_size < requested {
                let Some(doubled) = new_size.checked_mul(2) else {
                    self.is_oom = true;
                    return;
                };
                new_size = doubled;
            }
            let mut new_buf = self.alloc::<T>(new_size);
            if !self.is_oom && old_cap != 0 {
                new_buf.as_mut_slice()[..old_cap].copy_from_slice(buf.as_slice());
            }
            *buf = new_buf;
        }
    }
}

/// Callback-backed typed slice allocation owned by the Brotli encoder.
/// Automatically invokes the producing `free_func` on drop, ensuring zero leaks
/// on both normal teardown and OOM early returns.
pub(crate) struct EncBuf<T: Zeroable> {
    alloc: Option<Allocation>,
    len: usize,
    _marker: PhantomData<T>,
}

impl<T: Zeroable> EncBuf<T> {
    pub(crate) const fn empty() -> Self {
        Self {
            alloc: None,
            len: 0,
            _marker: PhantomData,
        }
    }

    #[inline]
    pub(crate) fn len(&self) -> usize {
        self.len
    }

    #[inline]
    pub(crate) fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[inline]
    pub(crate) fn as_slice(&self) -> &[T] {
        match &self.alloc {
            Some(alloc) if self.len > 0 => {
                // SAFETY: `alloc` was allocated for `self.len * size_of::<T>()` bytes,
                // checked for `align_of::<T>()`, and zero-initialized in `alloc`.
                // `T: Zeroable` guarantees all-zero bytes are valid `T` values.
                unsafe { std::slice::from_raw_parts(alloc.as_ptr().cast::<T>(), self.len) }
            }
            _ => &[],
        }
    }

    #[inline]
    pub(crate) fn as_mut_slice(&mut self) -> &mut [T] {
        match &mut self.alloc {
            Some(alloc) if self.len > 0 => {
                let ptr = alloc.storage_mut().as_mut_ptr().cast::<T>();
                // SAFETY: `alloc` is exclusively owned, aligned for `T`, and initialized
                // for `self.len` elements of `T: Zeroable`.
                unsafe { std::slice::from_raw_parts_mut(ptr, self.len) }
            }
            _ => &mut [],
        }
    }
}

impl<T: Zeroable> Default for EncBuf<T> {
    fn default() -> Self {
        Self::empty()
    }
}

impl<T: Zeroable> Deref for EncBuf<T> {
    type Target = [T];

    #[inline]
    fn deref(&self) -> &[T] {
        self.as_slice()
    }
}

impl<T: Zeroable> DerefMut for EncBuf<T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut [T] {
        self.as_mut_slice()
    }
}

/// Callback-backed single-object allocation for large encoder arenas.
pub(crate) struct EncBox<T: Zeroable> {
    buf: EncBuf<T>,
}

impl<T: Zeroable> Deref for EncBox<T> {
    type Target = T;

    #[inline]
    fn deref(&self) -> &T {
        &self.buf.as_slice()[0]
    }
}

impl<T: Zeroable> DerefMut for EncBox<T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut T {
        &mut self.buf.as_mut_slice()[0]
    }
}
