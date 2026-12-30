//! Portable platform runtime for the owned dav1d 1.5.4 port.

#![warn(unsafe_op_in_unsafe_fn)]
#![deny(clippy::undocumented_unsafe_blocks)]

use core::ffi::{c_int, c_void};
use core::sync::atomic::Ordering;

// MSVC UCRT defines printf/fprintf/vfprintf as inline header wrappers; link
// legacy_stdio_definitions so translated C extern declarations resolve cleanly.
#[cfg(all(target_os = "windows", target_env = "msvc"))]
#[link(name = "legacy_stdio_definitions")]
extern "C" {}

// Zero-length fields with these types retain C member alignment without
// changing the member's value, indexing, or size.
#[derive(Copy, Clone)]
#[repr(align(4))]
pub struct Align4;
#[derive(Copy, Clone)]
#[repr(align(8))]
pub struct Align8;
#[derive(Copy, Clone)]
#[repr(align(16))]
pub struct Align16;
#[derive(Copy, Clone)]
#[repr(align(32))]
pub struct Align32;
#[derive(Copy, Clone)]
#[repr(align(64))]
pub struct Align64;

// The single field stays at offset zero. These storage wrappers preserve
// explicit alignment on original C local and static objects; all generated
// value operations continue to address the field itself.
#[repr(C, align(4))]
pub struct Aligned4<T>(pub T);
#[repr(C, align(8))]
pub struct Aligned8<T>(pub T);
#[repr(C, align(16))]
pub struct Aligned16<T>(pub T);
#[repr(C, align(32))]
pub struct Aligned32<T>(pub T);
#[repr(C, align(64))]
pub struct Aligned64<T>(pub T);

/// Logical processor count matching upstream dav1d (`src/cpu.c`):
/// on Linux, count the CPUs in the calling thread's affinity mask (both glibc
/// and musl, without clamping by cgroup CPU quotas so `dav1d_get_frame_delay`
/// stays identical to upstream); elsewhere, query Rust `std` (`hw.logicalcpu`
/// on macOS).
pub(crate) fn logical_processors() -> Option<c_int> {
    #[cfg(target_os = "linux")]
    {
        // SAFETY: `cpu_set_t` is plain zero-initializable data; `sched_getaffinity`
        // with pid 0 writes the calling thread's affinity mask into `set`.
        unsafe {
            let mut set: libc::cpu_set_t = core::mem::zeroed();
            if libc::sched_getaffinity(0, core::mem::size_of::<libc::cpu_set_t>(), &mut set) == 0 {
                let count = libc::CPU_COUNT(&set);
                if count > 0 {
                    return Some(count as c_int);
                }
            }
        }
        None
    }
    #[cfg(not(target_os = "linux"))]
    {
        std::thread::available_parallelism()
            .ok()
            .and_then(|n| c_int::try_from(n.get()).ok())
    }
}

/// Lets the tests see what the decoder does without memory or threads. AddressSanitizer checks
/// them, so it is only in its builds.
#[cfg(libavif_rs_asan)]
pub mod faults {
    use core::sync::atomic::{AtomicU64, Ordering::Relaxed};

    /// The calls until a failure, and the calls between two failures
    static NEXT: AtomicU64 = AtomicU64::new(u64::MAX);
    static PERIOD: AtomicU64 = AtomicU64::new(u64::MAX);

    /// Lets the call with this index fail, and then every call after the same number again. The
    /// calls are those of all decoders that get memory, start a thread or make a lock.
    /// `u64::MAX` is for no failure.
    pub fn fail_after(calls: u64, period: u64) {
        PERIOD.store(period, Relaxed);
        NEXT.store(calls, Relaxed);
    }

    pub(super) fn fails() -> bool {
        let step = |next: u64| match next {
            0 => Some(PERIOD.load(Relaxed)),
            u64::MAX => None,
            next => Some(next - 1),
        };
        NEXT.try_update(Relaxed, Relaxed, step) == Ok(0)
    }
}

#[cfg(not(libavif_rs_asan))]
mod faults {
    #[inline(always)]
    pub(super) fn fails() -> bool {
        false
    }
}

/// Returns `true` when fault injection triggers an allocation or thread-creation failure.
#[inline(always)]
pub(crate) fn fault_fails() -> bool {
    faults::fails()
}

/// Inner storage for [`Shared`]. Kept `#[repr(C)]` so field projections to `count` and
/// `value` are strictly disjoint under Stacked Borrows and Tree Borrows.
#[repr(C)]
struct SharedInner<T> {
    count: core::sync::atomic::AtomicUsize,
    value: T,
}

/// Atomically reference-counted heap pointer with **fallible** allocation.
///
/// Unlike `std::sync::Arc::new`, [`Shared::try_new`] returns `None` instead of aborting
/// when the global allocator returns null or fault injection triggers.
pub(crate) struct Shared<T> {
    ptr: core::ptr::NonNull<SharedInner<T>>,
    _marker: core::marker::PhantomData<SharedInner<T>>,
}

// SAFETY: `Shared<T>` provides shared immutable access across threads and synchronizes
// the final drop with Release/Acquire ordering, matching `std::sync::Arc<T>`.
unsafe impl<T: Send + Sync> Send for Shared<T> {}
// SAFETY: as above.
unsafe impl<T: Send + Sync> Sync for Shared<T> {}

impl<T> Shared<T> {
    /// Allocates `value` on the heap with reference count 1, returning `None` on OOM or
    /// fault injection without aborting.
    pub(crate) fn try_new(value: T) -> Option<Self> {
        const { assert!(core::mem::size_of::<SharedInner<T>>() > 0) };
        if fault_fails() {
            return None;
        }
        let layout = std::alloc::Layout::new::<SharedInner<T>>();
        // SAFETY: `layout` has non-zero size (guaranteed by `count: AtomicUsize` above).
        let raw = unsafe { std::alloc::alloc(layout) }.cast::<SharedInner<T>>();
        let ptr = core::ptr::NonNull::new(raw)?;
        // SAFETY: `ptr` is non-null, properly aligned, and exclusively owned for `layout`.
        unsafe {
            ptr.as_ptr().write(SharedInner {
                count: core::sync::atomic::AtomicUsize::new(1),
                value,
            });
        }
        Some(Self {
            ptr,
            _marker: core::marker::PhantomData,
        })
    }

    /// Returns the current strong reference count.
    #[inline]
    pub(crate) fn strong_count(this: &Self) -> usize {
        // SAFETY: `this.ptr` points to a live `SharedInner<T>`; projecting only `count`
        // avoids aliasing `value`.
        unsafe { (&(*this.ptr.as_ptr()).count).load(Ordering::Acquire) }
    }

    /// Returns a mutable reference to the inner value if this is the sole strong reference.
    #[inline]
    pub(crate) fn get_mut(this: &mut Self) -> Option<&mut T> {
        // SAFETY: `this.ptr` points to a live `SharedInner<T>`.
        let count = unsafe { (&(*this.ptr.as_ptr()).count).load(Ordering::Acquire) };
        if count == 1 {
            // SAFETY: `count == 1` with `Acquire` ordering synchronizes with every prior
            // `Release` drop, and `&mut Self` prevents concurrent clones.
            Some(unsafe { &mut (*this.ptr.as_ptr()).value })
        } else {
            None
        }
    }
}

impl<T> core::ops::Deref for Shared<T> {
    type Target = T;

    #[inline]
    fn deref(&self) -> &T {
        // SAFETY: `self.ptr` points to a live, initialized `SharedInner<T>`; projecting
        // only `value` leaves `count` disjoint.
        unsafe { &(*self.ptr.as_ptr()).value }
    }
}

impl<T> Clone for Shared<T> {
    #[inline]
    fn clone(&self) -> Self {
        // SAFETY: `self.ptr` points to a live `SharedInner<T>`.
        let prev = unsafe {
            (&(*self.ptr.as_ptr()).count).fetch_add(1, core::sync::atomic::Ordering::Relaxed)
        };
        if prev > isize::MAX as usize {
            std::process::abort();
        }
        Self {
            ptr: self.ptr,
            _marker: core::marker::PhantomData,
        }
    }
}

impl<T> Drop for Shared<T> {
    #[inline]
    fn drop(&mut self) {
        // SAFETY: `self.ptr` points to a live `SharedInner<T>`.
        if unsafe {
            (&(*self.ptr.as_ptr()).count).fetch_sub(1, core::sync::atomic::Ordering::Release)
        } != 1
        {
            return;
        }
        core::sync::atomic::fence(Ordering::Acquire);
        let raw = self.ptr.as_ptr();
        let layout = std::alloc::Layout::new::<SharedInner<T>>();
        // SAFETY: `fetch_sub` returned 1 and the `Acquire` fence synchronizes with all
        // prior decrements, so this is the sole remaining handle to `raw`.
        unsafe {
            core::ptr::drop_in_place(raw);
            std::alloc::dealloc(raw.cast(), layout);
        }
    }
}

/// Heap-allocated, pinned cell for a single decoder header or metadata struct with
/// **fallible** allocation and interior-mutable raw-pointer provenance.
///
/// Storing `T` inside an `UnsafeCell<T>` at a fixed heap address ensures raw `*mut T`
/// pointers handed to legacy `decode.rs` / `b8` / `b16` code (such as `dav1d_get_shear_params`
/// mutating `frame_hdr.gmv` while uniquely owned) stay valid under Stacked Borrows and
/// Tree Borrows even after safe `&T` borrows are created and ended.
pub(crate) struct HeaderBuf<T> {
    ptr: core::ptr::NonNull<core::cell::UnsafeCell<T>>,
    _marker: core::marker::PhantomData<T>,
}

// SAFETY: `HeaderBuf<T>` owns a heap allocation of `T`; moving ownership across threads is
// sound whenever `T: Send`.
unsafe impl<T: Send> Send for HeaderBuf<T> {}
// SAFETY: `&HeaderBuf<T>` only exposes shared `&T` access in safe code; raw-pointer mutation
// via `as_mut_ptr` occurs exclusively while uniquely owned on the caller thread before
// worker threads are dispatched.
unsafe impl<T: Send + Sync> Sync for HeaderBuf<T> {}

impl<T> HeaderBuf<T> {
    /// Allocates `value` on the heap, returning `None` on OOM or fault injection without aborting.
    pub(crate) fn try_new(value: T) -> Option<Self> {
        const { assert!(core::mem::size_of::<T>() > 0) };
        if fault_fails() {
            return None;
        }
        let layout = std::alloc::Layout::new::<core::cell::UnsafeCell<T>>();
        // SAFETY: `layout` has non-zero size (asserted above).
        let raw = unsafe { std::alloc::alloc(layout) }.cast::<core::cell::UnsafeCell<T>>();
        let ptr = core::ptr::NonNull::new(raw)?;
        // SAFETY: `ptr` is non-null, properly aligned, and exclusively owned for `layout`.
        unsafe {
            ptr.as_ptr().write(core::cell::UnsafeCell::new(value));
        }
        Some(Self {
            ptr,
            _marker: core::marker::PhantomData,
        })
    }

    /// Returns a shared reference to the contained value.
    #[inline]
    pub(crate) fn get(&self) -> &T {
        // SAFETY: `self.ptr` points to a live, initialized `T`, and no concurrent writer
        // exists while a shared reference is held.
        unsafe { &*(*self.ptr.as_ptr()).get() }
    }

    /// Returns a unique mutable reference to the contained value.
    #[inline]
    pub(crate) fn get_mut(&mut self) -> &mut T {
        // SAFETY: `self.ptr` points to a live, initialized `T`, and `&mut self` guarantees
        // exclusive access.
        unsafe { (*self.ptr.as_ptr()).get_mut() }
    }

    /// Returns a raw pointer with interior-mutable (`UnsafeCell`) provenance over `T`.
    #[inline]
    pub(crate) fn as_mut_ptr(&self) -> *mut T {
        // SAFETY: `self.ptr` points to a live `UnsafeCell<T>`.
        unsafe { (*self.ptr.as_ptr()).get() }
    }
}

impl<T> Drop for HeaderBuf<T> {
    fn drop(&mut self) {
        let raw = self.ptr.as_ptr();
        let layout = std::alloc::Layout::new::<core::cell::UnsafeCell<T>>();
        // SAFETY: `raw` was allocated with `std::alloc::alloc(layout)` and initialized in
        // `try_new`, and `self` owns it exclusively on drop.
        unsafe {
            core::ptr::drop_in_place(raw);
            std::alloc::dealloc(raw.cast(), layout);
        }
    }
}

/// Private OS mutex primitive embedded in [`SharedMutexInner`] at a fixed heap address so
/// locking and unlocking never allocate memory (avoiding macOS `std::sync::Mutex`'s lazy
/// `OnceBox` allocation on first lock, which aborts on OOM in `tests/oom_allocator.rs`).
#[cfg(unix)]
type RawPoolMutex = libc::pthread_mutex_t;

#[cfg(target_os = "windows")]
#[repr(C)]
struct RawPoolMutex {
    ptr: *mut c_void,
}

#[cfg(target_os = "windows")]
#[link(name = "kernel32")]
extern "system" {
    fn InitializeSRWLock(lock: *mut RawPoolMutex);
    fn AcquireSRWLockExclusive(lock: *mut RawPoolMutex);
    fn ReleaseSRWLockExclusive(lock: *mut RawPoolMutex);
}

/// Inner storage for [`SharedMutex`], pinned at a fixed heap address so the OS mutex
/// is initialized once in place and never moved.
#[repr(C)]
struct SharedMutexInner<T> {
    count: core::sync::atomic::AtomicUsize,
    lock: core::cell::UnsafeCell<RawPoolMutex>,
    value: core::cell::UnsafeCell<T>,
}

/// Atomically reference-counted mutex with fallible allocation and zero-allocation
/// locking/unlocking.
pub(crate) struct SharedMutex<T> {
    ptr: core::ptr::NonNull<SharedMutexInner<T>>,
    _marker: core::marker::PhantomData<SharedMutexInner<T>>,
}

// SAFETY: `SharedMutex<T>` serializes all access to `T` via its OS mutex and
// synchronizes final destruction via Release/Acquire reference counting.
unsafe impl<T: Send> Send for SharedMutex<T> {}
// SAFETY: as above.
unsafe impl<T: Send> Sync for SharedMutex<T> {}

pub(crate) struct SharedMutexGuard<'a, T> {
    // Holds an owned strong reference so `mem::forget(guard); drop(mutex);` keeps
    // `SharedMutexInner` alive instead of destroying a locked OS mutex.
    owner: core::mem::ManuallyDrop<SharedMutex<T>>,
    _borrow: core::marker::PhantomData<&'a mut T>,
    // Prevents `Send` (unlocking a POSIX mutex on another thread is UB) and disables
    // default `Sync` unless `T: Sync`.
    _not_send: core::marker::PhantomData<*const ()>,
}

// SAFETY: sharing `&SharedMutexGuard<'_, T>` only exposes `&T`, which is sound iff `T: Sync`.
// `SharedMutexGuard` remains `!Send` via `_not_send`, so unlock always runs on the locking thread.
unsafe impl<T: Sync> Sync for SharedMutexGuard<'_, T> {}

impl<T> SharedMutex<T> {
    /// Allocates and initializes a new [`SharedMutex`], returning `None` on OOM,
    /// mutex initialization failure, or fault injection without aborting.
    pub(crate) fn try_new(value: T) -> Option<Self> {
        const { assert!(core::mem::size_of::<SharedMutexInner<T>>() > 0) };
        if fault_fails() {
            return None;
        }
        let layout = std::alloc::Layout::new::<SharedMutexInner<T>>();
        // SAFETY: `layout` has non-zero size.
        let raw = unsafe { std::alloc::alloc(layout) }.cast::<SharedMutexInner<T>>();
        let ptr = core::ptr::NonNull::new(raw)?;
        // SAFETY: `ptr` is non-null, properly aligned, and exclusively owned; initializing
        // the OS mutex in place at its fixed heap address satisfies POSIX/macOS/Windows rules.
        unsafe {
            (&raw mut (*raw).count).write(core::sync::atomic::AtomicUsize::new(1));
            (&raw mut (*raw).lock).write(core::cell::UnsafeCell::new(core::mem::zeroed()));
            #[cfg(unix)]
            let init_rc = {
                let mut attr: libc::pthread_mutexattr_t = core::mem::zeroed();
                if libc::pthread_mutexattr_init(&raw mut attr) != 0 {
                    std::alloc::dealloc(raw.cast(), layout);
                    return None;
                }
                let set_rc =
                    libc::pthread_mutexattr_settype(&raw mut attr, libc::PTHREAD_MUTEX_ERRORCHECK);
                let rc = if set_rc == 0 {
                    if fault_fails() {
                        libc::ENOMEM
                    } else {
                        libc::pthread_mutex_init((*raw).lock.get(), &raw const attr)
                    }
                } else {
                    set_rc
                };
                let _ = libc::pthread_mutexattr_destroy(&raw mut attr);
                rc
            };
            #[cfg(target_os = "windows")]
            let init_rc = {
                if fault_fails() {
                    libc::ENOMEM
                } else {
                    InitializeSRWLock((*raw).lock.get());
                    0
                }
            };
            if init_rc != 0 {
                std::alloc::dealloc(raw.cast(), layout);
                return None;
            }
            (&raw mut (*raw).value).write(core::cell::UnsafeCell::new(value));
        }
        Some(Self {
            ptr,
            _marker: core::marker::PhantomData,
        })
    }

    /// Acquires the mutex without allocating memory.
    ///
    /// On Unix, the underlying mutex uses `PTHREAD_MUTEX_ERRORCHECK`, so recursive
    /// locking panics cleanly instead of invoking POSIX undefined behavior. On Windows,
    /// `SRWLOCK` is non-recursive and cannot return an aliased guard.
    #[inline]
    pub(crate) fn lock(&self) -> SharedMutexGuard<'_, T> {
        #[cfg(unix)]
        {
            // SAFETY: `self.ptr` points to a live `SharedMutexInner` with an initialized mutex.
            let rc = unsafe { libc::pthread_mutex_lock((*self.ptr.as_ptr()).lock.get()) };
            if rc != 0 {
                panic!("SharedMutex::lock failed (rc={rc}): recursive lock or invalid mutex");
            }
        }
        #[cfg(target_os = "windows")]
        {
            // SAFETY: `self.ptr` points to a live `SharedMutexInner` with an initialized SRWLOCK.
            unsafe { AcquireSRWLockExclusive((*self.ptr.as_ptr()).lock.get()) };
        }
        SharedMutexGuard {
            owner: core::mem::ManuallyDrop::new(self.clone()),
            _borrow: core::marker::PhantomData,
            _not_send: core::marker::PhantomData,
        }
    }
}

impl<T> Clone for SharedMutex<T> {
    #[inline]
    fn clone(&self) -> Self {
        // SAFETY: `self.ptr` points to a live `SharedMutexInner<T>`.
        let prev = unsafe {
            (&(*self.ptr.as_ptr()).count).fetch_add(1, core::sync::atomic::Ordering::Relaxed)
        };
        if prev > isize::MAX as usize {
            std::process::abort();
        }
        Self {
            ptr: self.ptr,
            _marker: core::marker::PhantomData,
        }
    }
}

impl<T> Drop for SharedMutex<T> {
    #[inline]
    fn drop(&mut self) {
        // SAFETY: `self.ptr` points to a live `SharedMutexInner<T>`.
        if unsafe {
            (&(*self.ptr.as_ptr()).count).fetch_sub(1, core::sync::atomic::Ordering::Release)
        } != 1
        {
            return;
        }
        core::sync::atomic::fence(Ordering::Acquire);
        let raw = self.ptr.as_ptr();
        let layout = std::alloc::Layout::new::<SharedMutexInner<T>>();
        // SAFETY: `fetch_sub` returned 1 and the `Acquire` fence synchronizes with all
        // prior decrements, so this is the sole remaining handle to `raw`.
        unsafe {
            core::ptr::drop_in_place((*raw).value.get());
            #[cfg(unix)]
            {
                let _ = libc::pthread_mutex_destroy((*raw).lock.get());
            }
            std::alloc::dealloc(raw.cast(), layout);
        }
    }
}

impl<T> core::ops::Deref for SharedMutexGuard<'_, T> {
    type Target = T;

    #[inline]
    fn deref(&self) -> &T {
        // SAFETY: the mutex is held for the lifetime of `self`.
        unsafe { &*(*self.owner.ptr.as_ptr()).value.get() }
    }
}

impl<T> core::ops::DerefMut for SharedMutexGuard<'_, T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut T {
        // SAFETY: the mutex is exclusively held for the lifetime of `self`.
        unsafe { &mut *(*self.owner.ptr.as_ptr()).value.get() }
    }
}

impl<T> Drop for SharedMutexGuard<'_, T> {
    #[inline]
    fn drop(&mut self) {
        // SAFETY: the mutex was locked by `SharedMutex::lock` on this thread and is held by
        // `self`. Unlock strictly before dropping `self.owner` so `SharedMutex::drop` never
        // destroys a locked mutex.
        unsafe {
            #[cfg(unix)]
            {
                let rc = libc::pthread_mutex_unlock((*self.owner.ptr.as_ptr()).lock.get());
                debug_assert_eq!(rc, 0, "SharedMutexGuard unlock failed (rc={rc})");
            }
            #[cfg(target_os = "windows")]
            {
                ReleaseSRWLockExclusive((*self.owner.ptr.as_ptr()).lock.get());
            }
            core::mem::ManuallyDrop::drop(&mut self.owner);
        }
    }
}

/// `malloc` of C. The memory is for `libc::free`.
pub(crate) unsafe fn malloc(size: usize) -> *mut c_void {
    if faults::fails() {
        return core::ptr::null_mut();
    }
    // SAFETY: forwarded to libc `malloc`.
    unsafe { libc::malloc(size) }
}

/// Aligned heap allocation matching upstream dav1d's `dav1d_alloc_aligned_internal`.
/// Must be freed with [`free_aligned`].
pub(crate) unsafe fn alloc_aligned(sz: usize, align: usize) -> *mut c_void {
    if faults::fails() {
        return core::ptr::null_mut();
    }
    #[cfg(unix)]
    {
        // POSIX `posix_memalign` requires `align` to be a power of two and a
        // multiple of `sizeof(void *)`. Validate up front so sanitizer
        // allocator interceptors (ASan/LSan/TSan/MSan) do not abort on invalid
        // alignments before libc can return `EINVAL`.
        if !align.is_power_of_two() || align < core::mem::size_of::<*mut c_void>() {
            return core::ptr::null_mut();
        }
        let mut ptr: *mut c_void = core::ptr::null_mut();
        // SAFETY: `align` is a power-of-two multiple of `sizeof(void *)`.
        if unsafe { libc::posix_memalign(&raw mut ptr, align, sz) } != 0 {
            return core::ptr::null_mut();
        }
        ptr
    }
    #[cfg(target_os = "windows")]
    {
        // MSVC's `_aligned_malloc` invokes the CRT invalid-parameter handler
        // (terminating the process) when `size == 0` or `alignment` is not a
        // power of two. Reject invalid alignments cleanly as null and allocate
        // 1 byte for zero-sized requests so callers receive a valid aligned
        // pointer freeable by `_aligned_free` (matching `posix_memalign`).
        if !align.is_power_of_two() {
            return core::ptr::null_mut();
        }
        extern "C" {
            fn _aligned_malloc(size: usize, alignment: usize) -> *mut c_void;
        }
        // SAFETY: `align` is a non-zero power of two and `size >= 1`.
        unsafe { _aligned_malloc(sz.max(1), align) }
    }
}

/// Frees memory allocated by [`alloc_aligned`].
pub(crate) unsafe fn free_aligned(ptr: *mut c_void) {
    #[cfg(unix)]
    {
        // SAFETY: `ptr` came from `posix_memalign` or is null.
        unsafe { libc::free(ptr) };
    }
    #[cfg(target_os = "windows")]
    {
        extern "C" {
            fn _aligned_free(ptr: *mut c_void);
        }
        // SAFETY: `ptr` came from `_aligned_malloc` or is null (a documented no-op).
        unsafe { _aligned_free(ptr) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 188-byte AV1 OBU sequence+frame extracted from `tests/fixtures/orientation/avif-1.avif`.
    const AV1_OBU_FIXTURE: &[u8] = &[
        0x12, 0x00, 0x0a, 0x09, 0x18, 0x10, 0xef, 0xec, 0x10, 0x10, 0xd0, 0x68, 0x40, 0x32, 0xac,
        0x01, 0x10, 0x00, 0x00, 0xf1, 0xfd, 0x9f, 0xe9, 0x16, 0x69, 0x42, 0xb8, 0x29, 0xde, 0x44,
        0xdd, 0x91, 0x10, 0x63, 0xd4, 0x9f, 0x87, 0xff, 0xaf, 0xad, 0xbb, 0x1e, 0x4d, 0x14, 0xd0,
        0x2a, 0x79, 0x83, 0x3f, 0x3d, 0xaf, 0xa6, 0x15, 0xa5, 0x38, 0x95, 0xb8, 0x36, 0xc9, 0x55,
        0x26, 0x9f, 0xda, 0x6e, 0xeb, 0xba, 0xe8, 0xbe, 0xbf, 0xef, 0x26, 0xc6, 0x92, 0xe6, 0xaa,
        0x42, 0x67, 0x4a, 0xe3, 0xa4, 0xcd, 0x13, 0xf2, 0xf9, 0x39, 0x58, 0x15, 0xb7, 0xde, 0xe9,
        0x44, 0x25, 0xda, 0x12, 0x42, 0x52, 0x27, 0xda, 0xb2, 0x3e, 0x3d, 0x9b, 0x0a, 0xbd, 0xfd,
        0x65, 0xca, 0xad, 0x90, 0xf9, 0x1e, 0xc0, 0x6b, 0x30, 0x7f, 0xb5, 0x38, 0xfd, 0x0c, 0x92,
        0x7f, 0x8a, 0x58, 0xa6, 0xef, 0xf0, 0x3a, 0x45, 0xa5, 0x22, 0x0b, 0xcf, 0x22, 0x97, 0xaa,
        0xfa, 0x13, 0x7e, 0x2b, 0x3a, 0x71, 0xc6, 0x58, 0xcc, 0xd1, 0x7e, 0x47, 0x92, 0x14, 0x11,
        0x4f, 0x96, 0x00, 0xa2, 0xdd, 0xbf, 0xf1, 0xee, 0x4d, 0x97, 0xf1, 0xa8, 0x6e, 0x70, 0xfd,
        0x0f, 0x05, 0x5e, 0xd6, 0x64, 0x54, 0x1a, 0x92, 0x30, 0xc9, 0xa8, 0x04, 0x5b, 0xfb, 0x0c,
        0x94, 0x1d, 0x58, 0x82, 0xec, 0xa8, 0xaa, 0x40,
    ];

    #[test]
    fn aligned_allocation_round_trip() {
        // SAFETY: exercises valid, zero-size, and invalid-alignment inputs to
        // `alloc_aligned` and pairs every returned pointer with `free_aligned`.
        unsafe {
            let ptr = alloc_aligned(256, 64);
            assert!(!ptr.is_null());
            assert_eq!((ptr as usize) % 64, 0);
            core::ptr::write_bytes(ptr.cast::<u8>(), 0x5a, 256);
            assert_eq!(*ptr.cast::<u8>().add(255), 0x5a);
            free_aligned(ptr);

            // Zero-byte allocation must never trip MSVC's invalid-parameter handler.
            let zero = alloc_aligned(0, 64);
            if !zero.is_null() {
                assert_eq!((zero as usize) % 64, 0);
            }
            free_aligned(zero);

            // Non-power-of-two alignments (including 0) must return null cleanly.
            assert!(alloc_aligned(64, 0).is_null());
            assert!(alloc_aligned(64, 3).is_null());
            assert!(alloc_aligned(64, 48).is_null());

            // POSIX `posix_memalign` also requires alignment >= `sizeof(void *)`.
            #[cfg(unix)]
            {
                assert!(alloc_aligned(64, 1).is_null());
                assert!(alloc_aligned(64, core::mem::size_of::<*mut c_void>() / 2).is_null());
            }

            free_aligned(core::ptr::null_mut());
        }
    }

    fn decode_fixture(threads: u32) -> (u32, u32, u8, Vec<u8>) {
        let mut decoder = crate::Decoder::open(crate::Settings {
            threads,
            ..Default::default()
        })
        .unwrap();
        assert_eq!(decoder.send(AV1_OBU_FIXTURE, 0), Ok(true));
        let picture = decoder.drain().unwrap().unwrap();
        // The picture stays valid without the decoder.
        drop(decoder);
        let size = (picture.width(), picture.height(), picture.bit_depth());
        assert_eq!(size, (24, 16, 8));
        let mut samples = Vec::new();
        for plane in 0..3 {
            for row in 0..picture.plane(plane).unwrap().height {
                samples.extend_from_slice(picture.row(plane, row).unwrap());
            }
        }
        (size.0, size.1, size.2, samples)
    }

    #[test]
    fn multithreaded_dav1d_decodes_av1_frame() {
        let (w1, h1, bpc1, single) = decode_fixture(1);
        let (w4, h4, bpc4, multi) = decode_fixture(4);
        assert_eq!((w1, h1, bpc1), (w4, h4, bpc4));
        assert_eq!(single, multi);
        assert!(!single.is_empty());
        // Verify non-trivial decoded pixels (not all zero / uninitialized).
        assert!(single.iter().any(|&b| b != single[0]));
    }

    #[test]
    fn shared_mutex_guard_is_not_send_and_sync_matches_t() {
        trait Fallback {
            fn is_send() -> bool {
                false
            }
            fn is_sync() -> bool {
                false
            }
        }
        struct SendProbe<T: ?Sized>(core::marker::PhantomData<T>);
        struct SyncProbe<T: ?Sized>(core::marker::PhantomData<T>);
        impl<T: ?Sized> Fallback for SendProbe<T> {}
        impl<T: ?Sized> Fallback for SyncProbe<T> {}
        impl<T: ?Sized + Send> SendProbe<T> {
            fn is_send() -> bool {
                true
            }
        }
        impl<T: ?Sized + Sync> SyncProbe<T> {
            fn is_sync() -> bool {
                true
            }
        }

        assert!(SendProbe::<SharedMutex<core::cell::Cell<i32>>>::is_send());
        assert!(SyncProbe::<SharedMutex<core::cell::Cell<i32>>>::is_sync());
        assert!(!SendProbe::<SharedMutexGuard<'_, i32>>::is_send());
        assert!(!SendProbe::<SharedMutexGuard<'_, core::cell::Cell<i32>>>::is_send());
        assert!(SyncProbe::<SharedMutexGuard<'_, i32>>::is_sync());
        assert!(!SyncProbe::<SharedMutexGuard<'_, core::cell::Cell<i32>>>::is_sync());
    }

    #[cfg(unix)]
    #[test]
    #[should_panic(expected = "recursive lock")]
    fn shared_mutex_recursive_lock_panics_cleanly() {
        let mutex = SharedMutex::try_new(42i32).unwrap();
        let _first = mutex.lock();
        let _second = mutex.lock();
    }

    #[test]
    fn shared_mutex_forgotten_guard_does_not_destroy_locked_mutex() {
        let mutex = SharedMutex::try_new(7i32).unwrap();
        let raw = mutex.ptr.as_ptr();
        let mut guard = mutex.lock();
        *guard = 9;
        core::mem::forget(guard);
        // Dropping the user's `SharedMutex` handle must not destroy the locked mutex
        // because the forgotten guard retains its own strong reference.
        drop(mutex);

        // Verify the allocation is still live and locked with count == 1, then unlock and
        // clean up so Miri's leak detector and LSan stay green without special flags.
        // SAFETY: `raw` remains live and locked by the current thread with count == 1.
        unsafe {
            assert_eq!((*raw).count.load(Ordering::Acquire), 1);
            assert_eq!(*(*raw).value.get(), 9);
            #[cfg(unix)]
            {
                assert_eq!(libc::pthread_mutex_unlock((*raw).lock.get()), 0);
                let _ = libc::pthread_mutex_destroy((*raw).lock.get());
            }
            #[cfg(target_os = "windows")]
            {
                ReleaseSRWLockExclusive((*raw).lock.get());
            }
            std::alloc::dealloc(
                raw.cast(),
                std::alloc::Layout::new::<SharedMutexInner<i32>>(),
            );
        }
    }
}
