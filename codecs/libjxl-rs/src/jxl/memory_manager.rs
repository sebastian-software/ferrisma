// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.
//! JxlMemoryManager from include/jxl/memory_manager.h and the complete
//! MemoryManagerInit/Alloc/Free/default callbacks in memory_manager_internal.cc.
//! Custom callbacks receive the original size and own the actual payload.
//! The Rust default allocator keeps its deallocation layout before the returned
//! block; neither that private header nor the payload is zero-initialized.
use super::base::status::{Status, StatusCode};
use std::alloc::{Layout, alloc, dealloc};
use std::ffi::c_void;

pub type JpegxlAllocFunc = unsafe extern "C" fn(*mut c_void, usize) -> *mut c_void;
pub type JpegxlFreeFunc = unsafe extern "C" fn(*mut c_void, *mut c_void);

#[derive(Clone, Copy)]
#[repr(C)]
pub struct JxlMemoryManager {
    pub opaque: *mut c_void,
    pub alloc: Option<JpegxlAllocFunc>,
    pub free: Option<JpegxlFreeFunc>,
}
impl Default for JxlMemoryManager {
    fn default() -> Self {
        Self {
            opaque: std::ptr::null_mut(),
            alloc: None,
            free: None,
        }
    }
}

// Rust's global allocator needs the original Layout on free. Keep only that
// allocation metadata outside the caller's payload. Custom callback blocks do
// not pass through these functions and receive no prefix or extra request.
const DEFAULT_ALIGNMENT: usize = std::mem::align_of::<u128>();
const DEFAULT_HEADER: usize = DEFAULT_ALIGNMENT;
pub(crate) unsafe extern "C" fn default_alloc(_opaque: *mut c_void, size: usize) -> *mut c_void {
    let Some(physical_size) = size.max(1).checked_add(DEFAULT_HEADER) else {
        return std::ptr::null_mut();
    };
    let Ok(layout) = Layout::from_size_align(physical_size, DEFAULT_ALIGNMENT) else {
        return std::ptr::null_mut();
    };
    // SAFETY: Layout is checked and nonzero. The returned allocation has a
    // private initialized size word; default_free alone releases its base.
    let base = unsafe { alloc(layout) };
    if base.is_null() {
        return std::ptr::null_mut();
    }
    // SAFETY: The header is aligned for usize and at least one word long. The
    // payload lies within this allocation and remains entirely uninitialized.
    unsafe {
        base.cast::<usize>().write(physical_size);
        base.add(DEFAULT_HEADER).cast()
    }
}
/// `default_alloc` with a zero-initialized payload, obtained from the global
/// allocator's zeroing path (calloc for this alignment) instead of an explicit
/// write. Large zeroed blocks can then stay lazily mapped until first written,
/// as the original's uninitialized blocks do. Released by `default_free`.
pub(crate) fn default_alloc_zeroed(size: usize) -> *mut c_void {
    let Some(physical_size) = size.max(1).checked_add(DEFAULT_HEADER) else {
        return std::ptr::null_mut();
    };
    let Ok(layout) = Layout::from_size_align(physical_size, DEFAULT_ALIGNMENT) else {
        return std::ptr::null_mut();
    };
    // SAFETY: Layout is checked and nonzero; the block layout is identical to
    // default_alloc's, so default_free releases it unchanged.
    let base = unsafe { std::alloc::alloc_zeroed(layout) };
    if base.is_null() {
        return std::ptr::null_mut();
    }
    // SAFETY: As in default_alloc; the payload is already zeroed.
    unsafe {
        base.cast::<usize>().write(physical_size);
        base.add(DEFAULT_HEADER).cast()
    }
}
/// Whether `manager` allocates through `default_alloc` (its opaque is unused).
///
/// # Safety
/// `manager` is readable and initialized.
pub(crate) unsafe fn uses_default_alloc(manager: *const JxlMemoryManager) -> bool {
    // SAFETY: The caller supplies a readable, initialized manager.
    let alloc = unsafe { (*manager).alloc };
    alloc.map(|f| f as usize) == Some(default_alloc as *const () as usize)
}
pub(crate) unsafe extern "C" fn default_free(_opaque: *mut c_void, address: *mut c_void) {
    if address.is_null() {
        return;
    }
    // SAFETY: This callback's protocol accepts only its still-owned allocation
    // returned by default_alloc (or null). Its initialized header records the
    // exact allocation Layout, and this call ends its unique ownership once.
    unsafe {
        let base = address.cast::<u8>().sub(DEFAULT_HEADER);
        let physical_size = base.cast::<usize>().read();
        let layout = Layout::from_size_align(physical_size, DEFAULT_ALIGNMENT)
            .expect("default allocator retains its original layout");
        dealloc(base, layout);
    }
}

/// A caller's allocator that can also return blocks that are already zeroed.
///
/// The port's safe image storage starts zeroed. `JxlMemoryManager::alloc`
/// promises nothing about a block's contents, so behind such a manager every
/// block is cleared explicitly, which makes all of its pages resident, also
/// those of a plane that is dropped unused. [`Self::manager`] is a manager the
/// port recognizes: image storage then comes from `alloc_zeroed` and is not
/// cleared again. All other requests go to `alloc`.
#[repr(C)]
pub struct ZeroingAllocator {
    /// The opaque value of all three callbacks.
    pub context: *mut c_void,
    pub alloc: JpegxlAllocFunc,
    /// As `alloc`; every byte of a returned block is zero.
    pub alloc_zeroed: JpegxlAllocFunc,
    /// Releases the blocks of both callbacks.
    pub free: JpegxlFreeFunc,
    /// `&ZEROING_TAG`, see `zeroing_alloc`.
    tag: *const u8,
}
static ZEROING_TAG: [u8; 16] = *b"ZeroingAllocator";
impl ZeroingAllocator {
    pub fn new(
        context: *mut c_void,
        alloc: JpegxlAllocFunc,
        alloc_zeroed: JpegxlAllocFunc,
        free: JpegxlFreeFunc,
    ) -> Self {
        Self {
            context,
            alloc,
            alloc_zeroed,
            free,
            tag: ZEROING_TAG.as_ptr(),
        }
    }
    /// The manager that forwards to `this`.
    ///
    /// # Safety
    /// `this` must be readable, initialized and unmodified for as long as the
    /// returned manager or a copy of it is used. Its callbacks must obey the
    /// `JxlMemoryManager` contract with `context`, and `alloc_zeroed` must
    /// zero the whole block it returns.
    pub unsafe fn manager(this: *const Self) -> JxlMemoryManager {
        JxlMemoryManager {
            opaque: this.cast_mut().cast(),
            alloc: Some(zeroing_alloc),
            free: Some(zeroing_free),
        }
    }
}
/// The callback that `memory_manager_alloc_zeroed` recognizes by its address.
///
/// A linker may give functions with the same code one address. The comparison
/// with a private static keeps this code different from that of any callback
/// outside of the port, which could forward to a similar record.
unsafe extern "C" fn zeroing_alloc(opaque: *mut c_void, size: usize) -> *mut c_void {
    // SAFETY: Only ZeroingAllocator::manager installs this callback, with a
    // live allocator as its opaque value.
    unsafe {
        let this = opaque.cast_const().cast::<ZeroingAllocator>();
        if !std::ptr::eq((*this).tag, ZEROING_TAG.as_ptr()) {
            return std::ptr::null_mut();
        }
        ((*this).alloc)((*this).context, size)
    }
}
unsafe extern "C" fn zeroing_free(opaque: *mut c_void, address: *mut c_void) {
    // SAFETY: As in zeroing_alloc; both allocation callbacks share `free`.
    unsafe {
        let this = opaque.cast_const().cast::<ZeroingAllocator>();
        ((*this).free)((*this).context, address);
    }
}
/// A zeroed block of `size` bytes for `memory_manager_free`, or null when the
/// allocation fails; `None` when `manager` cannot return zeroed blocks.
///
/// # Safety
/// As for [`memory_manager_alloc`].
pub(crate) unsafe fn memory_manager_alloc_zeroed(
    manager: *const JxlMemoryManager,
    size: usize,
) -> Option<*mut c_void> {
    // SAFETY: The caller supplies a readable, initialized manager.
    if unsafe { uses_default_alloc(manager) } {
        // The default callback ignores its opaque and has no observable
        // history.
        return Some(default_alloc_zeroed(size));
    }
    // SAFETY: As above.
    let (alloc, opaque) = unsafe { ((*manager).alloc, (*manager).opaque) };
    // `zeroing_alloc` shares its address with no other function. If it has
    // several addresses itself, a miss only costs the explicit clearing.
    if alloc.map(|f| f as usize) != Some(zeroing_alloc as *const () as usize) {
        return None;
    }
    // SAFETY: Only ZeroingAllocator::manager installs `zeroing_alloc`; its
    // caller keeps the allocator live and its callbacks valid.
    unsafe {
        let this = opaque.cast_const().cast::<ZeroingAllocator>();
        Some(((*this).alloc_zeroed)((*this).context, size))
    }
}

/// Original MemoryManagerInit, including a failed pair's copied partial state.
///
/// # Safety
/// `this` must be writable for one manager. A nonnull `manager` must contain
/// initialized fields and be readable for one manager; it may equal `this`.
/// Function pointers must be null or valid callback pointers. No reference to
/// either storage may conflict with the reached read/write operations.
pub unsafe fn memory_manager_init(
    this: *mut JxlMemoryManager,
    manager: *const JxlMemoryManager,
) -> Status {
    // SAFETY: The caller supplies the original readable/writable object ranges.
    // Copying into a value before writing also preserves the self-alias case.
    unsafe {
        let value = if manager.is_null() {
            JxlMemoryManager::default()
        } else {
            manager.read()
        };
        this.write(value);
        let default_alloc_selected = value.alloc.is_none();
        let default_free_selected = value.free.is_none();
        if default_alloc_selected != default_free_selected {
            return Err(StatusCode::GenericError);
        }
        if default_alloc_selected {
            (*this).alloc = Some(default_alloc);
        }
        if default_free_selected {
            (*this).free = Some(default_free);
        }
    }
    Ok(())
}

/// Original MemoryManagerAlloc.
///
/// # Safety
/// The manager must be readable, initialized, and have a valid allocation
/// callback/opaque pair obeying the original allocator contract. It may be
/// changed by that callback; no Rust reference is retained across the call.
pub unsafe fn memory_manager_alloc(manager: *const JxlMemoryManager, size: usize) -> *mut c_void {
    // SAFETY: The caller supplies initialized live fields and a valid callback.
    // Read only the source's reached fields before invoking user code.
    unsafe {
        let allocate = (*manager)
            .alloc
            .expect("source requires an allocation callback");
        let opaque = (*manager).opaque;
        allocate(opaque, size)
    }
}

/// Original MemoryManagerFree, including forwarding a null allocation.
///
/// # Safety
/// The manager and free callback/opaque pair must remain valid. `address` must
/// be null or a still-owned block accepted by that callback, and must not be
/// used after the callback releases it. No conflicting Rust borrow may live.
pub unsafe fn memory_manager_free(manager: *const JxlMemoryManager, address: *mut c_void) {
    // SAFETY: The caller establishes this exact live manager/free protocol.
    unsafe {
        let release = (*manager).free.expect("source requires a free callback");
        let opaque = (*manager).opaque;
        release(opaque, address);
    }
}
