/*
 * Copyright (c) 2016, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/aom_mem/aom_mem.c and aom_mem.h.

use core::ffi::c_void;
use core::mem::MaybeUninit;

use crate::types::{ADDRESS_STORAGE_SIZE, AOM_MAX_ALLOCABLE_MEMORY, DEFAULT_ALIGNMENT};
use libc::{free, malloc};

const _: () = {
    assert!(core::mem::size_of::<*mut c_void>() == ADDRESS_STORAGE_SIZE);
    assert!(AOM_MAX_ALLOCABLE_MEMORY <= usize::MAX as u64);
};

#[inline]
fn allocation_padding_size(align: usize) -> Option<usize> {
    if align == 0 || !align.is_power_of_two() {
        return None;
    }
    align.checked_sub(1)?.checked_add(ADDRESS_STORAGE_SIZE)
}

/// Validates `nmemb * size` against `AOM_MAX_ALLOCABLE_MEMORY` including
/// alignment padding and header storage, returning `(total_size, padding)`.
#[inline]
fn checked_alloc_size(nmemb: usize, size: usize, align: usize) -> Option<(usize, usize)> {
    let padding = allocation_padding_size(align)?;
    let max_alloc = usize::try_from(AOM_MAX_ALLOCABLE_MEMORY).ok()?;
    let max_payload = max_alloc.checked_sub(padding)?;
    let total_size = nmemb.checked_mul(size)?;
    (total_size <= max_payload).then_some((total_size, padding))
}

/// Computes the byte offset within a raw allocation at `base_addr` where an
/// `align`-aligned payload starts with `ADDRESS_STORAGE_SIZE` bytes reserved
/// immediately before it for storing the original allocation pointer.
#[inline]
fn align_offset_for_header(base_addr: usize, align: usize) -> usize {
    debug_assert!(align > 0 && align.is_power_of_two());
    let rem = base_addr.wrapping_add(ADDRESS_STORAGE_SIZE) & (align - 1);
    let pad = if rem == 0 { 0 } else { align - rem };
    ADDRESS_STORAGE_SIZE + pad
}

#[inline]
fn fill_u16_uninit(dst: &mut [MaybeUninit<u16>], val: u16) {
    for slot in dst {
        slot.write(val);
    }
}

pub fn aom_memalign(align: usize, size: usize) -> *mut c_void {
    if crate::platform::faults::fails() {
        return core::ptr::null_mut();
    }
    let Some((payload_size, padding)) = checked_alloc_size(1, size, align) else {
        return core::ptr::null_mut();
    };
    let aligned_size = payload_size + padding;
    // SAFETY: `aligned_size` is positive (`>= ADDRESS_STORAGE_SIZE`) and
    // bounded by `AOM_MAX_ALLOCABLE_MEMORY` (`<= isize::MAX`). When `malloc`
    // succeeds, it returns a live allocation of `aligned_size` bytes. `offset`
    // lies in `ADDRESS_STORAGE_SIZE..=padding`, so `x` is aligned to `align`,
    // `[offset - ADDRESS_STORAGE_SIZE..offset]` lies inside the allocation for
    // storing `addr`, and `[offset..offset + payload_size]` stays in bounds.
    unsafe {
        let addr = malloc(aligned_size);
        if addr.is_null() {
            return core::ptr::null_mut();
        }
        let offset = align_offset_for_header(addr as usize, align);
        let x = addr.cast::<u8>().add(offset);
        let header = x.sub(ADDRESS_STORAGE_SIZE).cast::<*mut c_void>();
        header.write_unaligned(addr);
        x.cast::<c_void>()
    }
}

pub fn aom_malloc(size: usize) -> *mut c_void {
    aom_memalign(DEFAULT_ALIGNMENT, size)
}

pub fn aom_calloc(num: usize, size: usize) -> *mut c_void {
    let Some((total_size, _)) = checked_alloc_size(num, size, DEFAULT_ALIGNMENT) else {
        return core::ptr::null_mut();
    };
    let x = aom_malloc(total_size);
    if !x.is_null() && total_size > 0 {
        // SAFETY: `aom_malloc(total_size)` returned a live allocation with at
        // least `total_size` writable bytes starting at `x`.
        unsafe {
            core::ptr::write_bytes(x.cast::<u8>(), 0, total_size);
        }
    }
    x
}

// SAFETY: `memblk` must either be null or a live pointer previously returned
// by `aom_memalign`, `aom_malloc`, or `aom_calloc` that has not yet been freed.
pub unsafe fn aom_free(memblk: *mut c_void) {
    if !memblk.is_null() {
        let header = memblk
            .cast::<u8>()
            .sub(ADDRESS_STORAGE_SIZE)
            .cast::<*mut c_void>();
        let addr = header.read_unaligned();
        free(addr);
    }
}

// SAFETY: caller guarantees that when `length > 0`, `dest` is non-null,
// 2-byte aligned, and valid for writing `length` (possibly uninitialized)
// `u16` elements.
#[inline]
pub(crate) unsafe fn aom_memset16(dest: *mut c_void, val: i32, length: usize) -> *mut c_void {
    if length > 0 {
        let slice = core::slice::from_raw_parts_mut(dest.cast::<MaybeUninit<u16>>(), length);
        fill_u16_uninit(slice, val as u16);
    }
    dest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn align_offset_properties() {
        for shift in 0..=10u32 {
            let align = 1usize << shift;
            for base in [
                0usize,
                1,
                7,
                8,
                15,
                16,
                31,
                32,
                63,
                64,
                0x1234_5678_9abc,
                usize::MAX - align - ADDRESS_STORAGE_SIZE,
                usize::MAX,
            ] {
                let offset = align_offset_for_header(base, align);
                assert!(offset >= ADDRESS_STORAGE_SIZE);
                assert!(offset <= ADDRESS_STORAGE_SIZE + align - 1);
                assert_eq!(base.wrapping_add(offset) % align, 0);
            }
        }
    }

    #[test]
    fn memalign_alignments_and_zero_size() {
        for align in [1usize, 2, 4, 8, 16, 32, 64, 128, 256] {
            for size in [0usize, 1, 17, 64, 4096] {
                let ptr = aom_memalign(align, size);
                assert!(
                    !ptr.is_null(),
                    "aom_memalign({align}, {size}) returned null"
                );
                assert_eq!(
                    (ptr as usize) % align,
                    0,
                    "pointer {:p} not aligned to {align}",
                    ptr
                );
                // SAFETY: `ptr` was returned by `aom_memalign(align, size)`
                // with `size` writable bytes and has not been freed.
                unsafe {
                    if size > 0 {
                        core::ptr::write_bytes(ptr.cast::<u8>(), 0xA5, size);
                        assert_eq!(ptr.cast::<u8>().read(), 0xA5);
                        assert_eq!(ptr.cast::<u8>().add(size - 1).read(), 0xA5);
                    }
                    aom_free(ptr);
                }
            }
        }

        // `aom_free(null)` is a safe no-op.
        // SAFETY: null is explicitly allowed by `aom_free`.
        unsafe {
            aom_free(core::ptr::null_mut());
        }
    }

    #[test]
    fn malloc_and_calloc_semantics() {
        let p = aom_malloc(128);
        assert!(!p.is_null());
        assert_eq!((p as usize) % DEFAULT_ALIGNMENT, 0);
        // SAFETY: `p` came from `aom_malloc`.
        unsafe { aom_free(p) };

        let z = aom_calloc(64, 4);
        assert!(!z.is_null());
        assert_eq!((z as usize) % DEFAULT_ALIGNMENT, 0);
        // SAFETY: `z` is a live zero-initialized allocation of 256 bytes.
        unsafe {
            let bytes = core::slice::from_raw_parts(z.cast::<u8>(), 256);
            assert!(bytes.iter().all(|&b| b == 0));
            aom_free(z);
        }

        // Zero-count and zero-size calloc return valid freeable pointers even
        // when the other argument is `usize::MAX`.
        for (n, s) in [(0usize, 0usize), (0, usize::MAX), (usize::MAX, 0)] {
            let z0 = aom_calloc(n, s);
            assert!(!z0.is_null());
            assert_eq!((z0 as usize) % DEFAULT_ALIGNMENT, 0);
            // SAFETY: `z0` came from `aom_calloc`.
            unsafe { aom_free(z0) };
        }
    }

    #[test]
    fn rejects_invalid_align_and_overflow_or_limit() {
        // Invalid alignments: zero, non-powers-of-two, and huge alignments.
        for bad_align in [0usize, 3, 5, 6, 12, 48, usize::MAX, 1usize << 62] {
            assert!(aom_memalign(bad_align, 16).is_null());
        }

        // Size exceeding `AOM_MAX_ALLOCABLE_MEMORY - padding`.
        let max_alloc = AOM_MAX_ALLOCABLE_MEMORY as usize;
        assert!(aom_memalign(32, max_alloc).is_null());
        assert!(aom_memalign(32, max_alloc - 32).is_null());
        assert!(aom_memalign(32, usize::MAX).is_null());
        assert!(aom_malloc(max_alloc).is_null());
        assert!(aom_malloc(usize::MAX).is_null());

        // Multiplication overflow and limit rejection in `aom_calloc`.
        assert!(aom_calloc(usize::MAX, 2).is_null());
        assert!(aom_calloc(2, usize::MAX).is_null());
        assert!(aom_calloc(1 << 20, 1 << 20).is_null());
        assert!(aom_calloc(max_alloc, 1).is_null());
        assert!(checked_alloc_size(
            1,
            max_alloc - (DEFAULT_ALIGNMENT - 1 + ADDRESS_STORAGE_SIZE),
            DEFAULT_ALIGNMENT
        )
        .is_some());
        assert!(checked_alloc_size(
            1,
            max_alloc - (DEFAULT_ALIGNMENT - 1 + ADDRESS_STORAGE_SIZE) + 1,
            DEFAULT_ALIGNMENT
        )
        .is_none());
    }

    #[test]
    fn memset16_fills_uninitialized_and_handles_zero_len() {
        let mut buf = [MaybeUninit::<u16>::uninit(); 11];
        // SAFETY: `buf` is aligned for `u16` and writable for 11 elements.
        unsafe {
            let ret = aom_memset16(buf.as_mut_ptr().cast(), 0x1_ABCD, buf.len());
            assert_eq!(ret, buf.as_mut_ptr().cast());
            for slot in &buf {
                assert_eq!(slot.assume_init(), 0xABCD);
            }
            // Zero-length fill must not dereference the pointer.
            let ret0 = aom_memset16(core::ptr::null_mut(), 0x1234, 0);
            assert!(ret0.is_null());
        }
    }
}
