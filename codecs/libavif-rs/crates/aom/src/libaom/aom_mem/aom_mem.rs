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

// Ported from upstream/aom/aom_mem/aom_mem.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::types::*;
use libc::{free, malloc, memset};

unsafe extern "C-unwind" fn GetAllocationPaddingSize(align: usize) -> usize {
    if cfg!(debug_assertions) as i32 != 0 && !(align > 0 as usize) {
        crate::platform::ferrisma_assert_fail(
            b"align > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_mem/aom_mem.c\0" as *const u8 as *const core::ffi::c_char,
            20 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"GetAllocationPaddingSize\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(align
            < (18446744073709551615 as usize)
                .wrapping_sub(::core::mem::size_of::<usize>() as usize))
    {
        crate::platform::ferrisma_assert_fail(
            b"align < SIZE_MAX - ADDRESS_STORAGE_SIZE\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_mem/aom_mem.c\0" as *const u8 as *const core::ffi::c_char,
            21 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"GetAllocationPaddingSize\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return align
        .wrapping_sub(1 as usize)
        .wrapping_add(ADDRESS_STORAGE_SIZE);
}
unsafe extern "C-unwind" fn check_size_argument_overflow(
    nmemb: usize,
    size: usize,
    align: usize,
) -> i32 {
    if nmemb == 0 as usize {
        return 1;
    }
    let alloc_padding: usize = GetAllocationPaddingSize(align) as usize;
    if cfg!(debug_assertions) as i32 != 0 && !(8589934592 as usize >= alloc_padding) {
        crate::platform::ferrisma_assert_fail(
            b"AOM_MAX_ALLOCABLE_MEMORY >= alloc_padding\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_mem/aom_mem.c\0" as *const u8 as *const core::ffi::c_char,
            31 as u32,
            (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                *b"check_size_argument_overflow\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(8_589_934_592 as usize <= usize::MAX) {
        crate::platform::ferrisma_assert_fail(
            b"AOM_MAX_ALLOCABLE_MEMORY <= SIZE_MAX\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_mem/aom_mem.c\0" as *const u8 as *const core::ffi::c_char,
            32 as u32,
            (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                *b"check_size_argument_overflow\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if size
        > (AOM_MAX_ALLOCABLE_MEMORY as usize)
            .wrapping_sub(alloc_padding)
            .wrapping_div(nmemb)
    {
        return 0;
    }
    return 1;
}
unsafe extern "C-unwind" fn GetMallocAddressLocation(mem: *mut core::ffi::c_void) -> *mut usize {
    return (mem as *mut usize).offset(-(1 as isize));
}
unsafe extern "C-unwind" fn SetActualMallocAddress(
    mem: *mut core::ffi::c_void,
    malloc_addr: *const core::ffi::c_void,
) {
    let malloc_addr_location: *mut usize = GetMallocAddressLocation(mem) as *mut usize;
    *malloc_addr_location = malloc_addr as usize;
}
unsafe extern "C-unwind" fn GetActualMallocAddress(
    mem: *mut core::ffi::c_void,
) -> *mut core::ffi::c_void {
    let malloc_addr_location: *const usize = GetMallocAddressLocation(mem);
    return *malloc_addr_location as *mut core::ffi::c_void;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_memalign")]
pub unsafe extern "C-unwind" fn aom_memalign(align: usize, size: usize) -> *mut core::ffi::c_void {
    let mut x: *mut core::ffi::c_void = core::ptr::null_mut::<core::ffi::c_void>();
    if check_size_argument_overflow(1 as usize, size, align) == 0 {
        return core::ptr::null_mut::<core::ffi::c_void>();
    }
    let aligned_size: usize = size.wrapping_add(GetAllocationPaddingSize(align) as usize);
    let addr: *mut core::ffi::c_void = malloc(aligned_size) as *mut core::ffi::c_void;
    if !addr.is_null() {
        x = (((addr as *mut u8).offset(::core::mem::size_of::<usize>() as usize as isize) as usize)
            .wrapping_add((align as usize).wrapping_sub(1 as usize))
            & !(align.wrapping_sub(1 as usize) as usize)) as *mut core::ffi::c_void;
        SetActualMallocAddress(x, addr);
    }
    return x;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_malloc")]
pub unsafe extern "C-unwind" fn aom_malloc(size: usize) -> *mut core::ffi::c_void {
    return aom_memalign(DEFAULT_ALIGNMENT, size);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_calloc")]
pub unsafe extern "C-unwind" fn aom_calloc(num: usize, size: usize) -> *mut core::ffi::c_void {
    if check_size_argument_overflow(num, size, DEFAULT_ALIGNMENT) == 0 {
        return core::ptr::null_mut::<core::ffi::c_void>();
    }
    let total_size: usize = num.wrapping_mul(size);
    let x: *mut core::ffi::c_void = aom_malloc(total_size) as *mut core::ffi::c_void;
    if !x.is_null() {
        memset(x, 0, total_size);
    }
    return x;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_free")]
pub unsafe extern "C-unwind" fn aom_free(memblk: *mut core::ffi::c_void) {
    if !memblk.is_null() {
        let addr: *mut core::ffi::c_void = GetActualMallocAddress(memblk);
        free(addr);
    }
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn aom_memset16(
    dest: *mut core::ffi::c_void,
    val: i32,
    length: usize,
) -> *mut core::ffi::c_void {
    let mut i: usize = 0;
    let mut dest16: *mut u16 = dest as *mut u16;
    i = 0 as usize;
    while i < length {
        let fresh0 = dest16;
        dest16 = dest16.offset(1);
        *fresh0 = val as u16;
        i = i.wrapping_add(1);
    }
    return dest;
}
