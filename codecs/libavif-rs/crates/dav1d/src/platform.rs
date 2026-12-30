//! Portable platform runtime for the owned dav1d 1.5.4 port.
use core::ffi::{c_char, c_int, c_void};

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

/// C `assert` failure. Aborts with the C diagnostic under `debug_assertions`
/// (`#ifndef NDEBUG`) and panics via `unreachable!()` in Release builds,
/// matching upstream dav1d's `assert()` (`__builtin_unreachable()` under
/// `NDEBUG` as translated by C2Rust).
pub(crate) unsafe fn assertion(
    function: *const c_char,
    file: *const c_char,
    line: c_int,
    expression: *const c_char,
) -> ! {
    #[cfg(all(debug_assertions, target_os = "macos"))]
    {
        extern "C" {
            fn __assert_rtn(
                function: *const c_char,
                file: *const c_char,
                line: c_int,
                expression: *const c_char,
            ) -> !;
        }
        // SAFETY: callers supply static NUL-terminated strings.
        __assert_rtn(function, file, line, expression)
    }
    #[cfg(all(debug_assertions, target_os = "linux", target_env = "gnu"))]
    {
        extern "C" {
            fn __assert_fail(
                expression: *const c_char,
                file: *const c_char,
                line: core::ffi::c_uint,
                function: *const c_char,
            ) -> !;
        }
        // SAFETY: callers supply static NUL-terminated strings.
        __assert_fail(expression, file, line as core::ffi::c_uint, function)
    }
    #[cfg(all(
        debug_assertions,
        not(any(target_os = "macos", all(target_os = "linux", target_env = "gnu")))
    ))]
    {
        // SAFETY: callers supply static NUL-terminated strings.
        let func = core::ffi::CStr::from_ptr(function).to_string_lossy();
        let path = core::ffi::CStr::from_ptr(file).to_string_lossy();
        let expr = core::ffi::CStr::from_ptr(expression).to_string_lossy();
        eprintln!("Assertion failed: ({expr}), function {func}, file {path}, line {line}.");
        std::process::abort()
    }
    #[cfg(not(debug_assertions))]
    {
        let _ = (function, file, line, expression);
        unreachable!()
    }
}

/// The C library's `stdout` stream.
pub(crate) unsafe fn stdout() -> *mut libc::FILE {
    #[cfg(target_os = "macos")]
    {
        extern "C" {
            static mut __stdoutp: *mut libc::FILE;
        }
        // SAFETY: the C library initializes its standard streams before main.
        __stdoutp
    }
    #[cfg(target_os = "linux")]
    {
        extern "C" {
            static mut stdout: *mut libc::FILE;
        }
        // SAFETY: the C library initializes its standard streams before main.
        stdout
    }
    #[cfg(target_os = "windows")]
    {
        extern "C" {
            fn __acrt_iob_func(ix: core::ffi::c_uint) -> *mut libc::FILE;
        }
        // SAFETY: MSVC UCRT initializes stdin (0), stdout (1), stderr (2) before main.
        __acrt_iob_func(1)
    }
}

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

/// Sets the calling thread's name where the OS supports it.
pub(crate) unsafe fn set_thread_name(name: *const c_char) {
    #[cfg(target_os = "macos")]
    {
        extern "C" {
            fn pthread_setname_np(name: *const c_char) -> c_int;
        }
        // SAFETY: `name` is a NUL-terminated C string.
        let _ = pthread_setname_np(name);
    }
    #[cfg(target_os = "linux")]
    {
        // SAFETY: PR_SET_NAME takes a NUL-terminated C string up to 16 bytes.
        let _ = libc::prctl(libc::PR_SET_NAME, name, 0, 0, 0);
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    let _ = name;
}

/// Extra stack headroom required on glibc to account for static TLS blocks
/// (upstream dav1d `get_stack_size_internal` in `src/lib.c`).
pub(crate) unsafe fn glibc_extra_stack_size(thread_attr: *const pthread_attr_t) -> usize {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        // SAFETY: probes glibc's optional `__pthread_get_minstack` symbol via `dlsym`.
        let sym = libc::dlsym(
            libc::RTLD_DEFAULT,
            b"__pthread_get_minstack\0".as_ptr().cast::<c_char>(),
        );
        if !sym.is_null() {
            let get_minstack: unsafe extern "C" fn(*const libc::pthread_attr_t) -> usize =
                core::mem::transmute(sym);
            let min_stack = libc::sysconf(libc::_SC_THREAD_STACK_MIN);
            if min_stack >= 0 {
                return get_minstack(thread_attr).saturating_sub(min_stack as usize);
            }
        }
        0
    }
    #[cfg(not(all(target_os = "linux", target_env = "gnu")))]
    {
        let _ = thread_attr;
        0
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

/// Returns `true` when fault injection triggers an allocation failure.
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

/// Inner storage for [`SharedMutex`], pinned at a fixed heap address so
/// `pthread_mutex_t` is initialized once in place and never moved (avoiding macOS
/// `std::sync::Mutex`'s lazy `OnceBox` allocation on first lock, which aborts on OOM).
#[repr(C)]
struct SharedMutexInner<T> {
    count: core::sync::atomic::AtomicUsize,
    lock: core::cell::UnsafeCell<pthread_mutex_t>,
    value: core::cell::UnsafeCell<T>,
}

/// Atomically reference-counted mutex with fallible allocation and zero-allocation
/// locking/unlocking.
pub(crate) struct SharedMutex<T> {
    ptr: core::ptr::NonNull<SharedMutexInner<T>>,
    _marker: core::marker::PhantomData<SharedMutexInner<T>>,
}

// SAFETY: `SharedMutex<T>` serializes all access to `T` via `pthread_mutex_t` and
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
        // `pthread_mutex_t` in place at its fixed heap address satisfies POSIX/macOS/Windows rules.
        unsafe {
            (&raw mut (*raw).count).write(core::sync::atomic::AtomicUsize::new(1));
            (&raw mut (*raw).lock).write(core::cell::UnsafeCell::new(core::mem::zeroed()));
            #[cfg(unix)]
            let init_rc = {
                let mut attr: pthread_mutexattr_t = core::mem::zeroed();
                if libc::pthread_mutexattr_init(&raw mut attr) != 0 {
                    std::alloc::dealloc(raw.cast(), layout);
                    return None;
                }
                let set_rc =
                    libc::pthread_mutexattr_settype(&raw mut attr, libc::PTHREAD_MUTEX_ERRORCHECK);
                let rc = if set_rc == 0 {
                    pthread_mutex_init((*raw).lock.get(), &raw const attr)
                } else {
                    set_rc
                };
                let _ = libc::pthread_mutexattr_destroy(&raw mut attr);
                rc
            };
            #[cfg(not(unix))]
            let init_rc = pthread_mutex_init((*raw).lock.get(), core::ptr::null());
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
        // SAFETY: `self.ptr` points to a live `SharedMutexInner` with an initialized mutex.
        let rc = unsafe { pthread_mutex_lock((*self.ptr.as_ptr()).lock.get()) };
        if rc != 0 {
            panic!("SharedMutex::lock failed (rc={rc}): recursive lock or invalid mutex");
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
            pthread_mutex_destroy((*raw).lock.get());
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
            let rc = pthread_mutex_unlock((*self.owner.ptr.as_ptr()).lock.get());
            debug_assert_eq!(rc, 0, "SharedMutexGuard unlock failed (rc={rc})");
            core::mem::ManuallyDrop::drop(&mut self.owner);
        }
    }
}

/// `malloc` of C. The memory is for `free`.
pub(crate) unsafe fn malloc(size: usize) -> *mut c_void {
    if faults::fails() {
        return core::ptr::null_mut();
    }
    libc::malloc(size)
}

/// `realloc` of C. The memory is for `free`.
pub(crate) unsafe fn realloc(memory: *mut c_void, size: usize) -> *mut c_void {
    if faults::fails() {
        return core::ptr::null_mut();
    }
    libc::realloc(memory, size)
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
        if libc::posix_memalign(&raw mut ptr, align, sz) != 0 {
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
        _aligned_malloc(sz.max(1), align)
    }
}

/// Frees memory allocated by [`alloc_aligned`].
pub(crate) unsafe fn free_aligned(ptr: *mut c_void) {
    #[cfg(unix)]
    {
        // SAFETY: `ptr` came from `posix_memalign` or is null.
        libc::free(ptr);
    }
    #[cfg(target_os = "windows")]
    {
        extern "C" {
            fn _aligned_free(ptr: *mut c_void);
        }
        // SAFETY: `ptr` came from `_aligned_malloc` or is null (a documented no-op).
        _aligned_free(ptr);
    }
}

#[cfg(unix)]
pub type pthread_t = libc::pthread_t;
#[cfg(unix)]
pub type pthread_attr_t = libc::pthread_attr_t;
#[cfg(unix)]
pub type pthread_mutex_t = libc::pthread_mutex_t;
#[cfg(unix)]
pub type pthread_mutexattr_t = libc::pthread_mutexattr_t;
#[cfg(unix)]
pub type pthread_cond_t = libc::pthread_cond_t;
#[cfg(unix)]
pub type pthread_condattr_t = libc::pthread_condattr_t;

#[cfg(unix)]
#[inline(always)]
pub(crate) unsafe fn pthread_mutex_init(
    mutex: *mut pthread_mutex_t,
    attr: *const pthread_mutexattr_t,
) -> c_int {
    if faults::fails() {
        return libc::ENOMEM;
    }
    libc::pthread_mutex_init(mutex, attr)
}

#[cfg(unix)]
#[inline(always)]
pub(crate) unsafe fn pthread_mutex_destroy(mutex: *mut pthread_mutex_t) -> c_int {
    libc::pthread_mutex_destroy(mutex)
}

#[cfg(unix)]
#[inline(always)]
pub(crate) unsafe fn pthread_mutex_lock(mutex: *mut pthread_mutex_t) -> c_int {
    libc::pthread_mutex_lock(mutex)
}

#[cfg(unix)]
#[inline(always)]
pub(crate) unsafe fn pthread_mutex_unlock(mutex: *mut pthread_mutex_t) -> c_int {
    libc::pthread_mutex_unlock(mutex)
}

#[cfg(unix)]
#[inline(always)]
pub(crate) unsafe fn pthread_cond_init(
    cond: *mut pthread_cond_t,
    attr: *const pthread_condattr_t,
) -> c_int {
    if faults::fails() {
        return libc::ENOMEM;
    }
    libc::pthread_cond_init(cond, attr)
}

#[cfg(unix)]
#[inline(always)]
pub(crate) unsafe fn pthread_cond_destroy(cond: *mut pthread_cond_t) -> c_int {
    libc::pthread_cond_destroy(cond)
}

#[cfg(unix)]
#[inline(always)]
pub(crate) unsafe fn pthread_cond_wait(
    cond: *mut pthread_cond_t,
    mutex: *mut pthread_mutex_t,
) -> c_int {
    libc::pthread_cond_wait(cond, mutex)
}

#[cfg(unix)]
#[inline(always)]
pub(crate) unsafe fn pthread_cond_signal(cond: *mut pthread_cond_t) -> c_int {
    libc::pthread_cond_signal(cond)
}

#[cfg(unix)]
#[inline(always)]
pub(crate) unsafe fn pthread_cond_broadcast(cond: *mut pthread_cond_t) -> c_int {
    libc::pthread_cond_broadcast(cond)
}

#[cfg(unix)]
#[inline(always)]
pub(crate) unsafe fn pthread_attr_init(attr: *mut pthread_attr_t) -> c_int {
    libc::pthread_attr_init(attr)
}

#[cfg(unix)]
#[inline(always)]
pub(crate) unsafe fn pthread_attr_destroy(attr: *mut pthread_attr_t) -> c_int {
    libc::pthread_attr_destroy(attr)
}

#[cfg(unix)]
#[inline(always)]
pub(crate) unsafe fn pthread_attr_setstacksize(
    attr: *mut pthread_attr_t,
    stacksize: usize,
) -> c_int {
    libc::pthread_attr_setstacksize(attr, stacksize)
}

#[cfg(unix)]
#[inline(always)]
pub(crate) unsafe fn pthread_create(
    thread: *mut pthread_t,
    attr: *const pthread_attr_t,
    start: Option<unsafe extern "C" fn(*mut c_void) -> *mut c_void>,
    arg: *mut c_void,
) -> c_int {
    if faults::fails() {
        return libc::ENOMEM;
    }
    extern "C" {
        fn pthread_create(
            thread: *mut libc::pthread_t,
            attr: *const libc::pthread_attr_t,
            start: Option<unsafe extern "C" fn(*mut c_void) -> *mut c_void>,
            arg: *mut c_void,
        ) -> c_int;
    }
    pthread_create(thread, attr, start, arg)
}

#[cfg(unix)]
#[inline(always)]
pub(crate) unsafe fn pthread_join(thread: pthread_t, retval: *mut *mut c_void) -> c_int {
    libc::pthread_join(thread, retval)
}

// Windows native synchronization & threading primitives (SRWLOCK +
// CONDITION_VARIABLE + std::thread), matching upstream dav1d's Windows
// backend without requiring pthreads-win32.
#[cfg(target_os = "windows")]
pub type pthread_t = *mut c_void;

#[cfg(target_os = "windows")]
#[derive(Copy, Clone)]
#[repr(C)]
pub struct pthread_attr_t {
    pub stack_size: usize,
}

#[cfg(target_os = "windows")]
#[derive(Copy, Clone)]
#[repr(C)]
pub struct pthread_mutex_t {
    pub ptr: *mut c_void,
}

#[cfg(target_os = "windows")]
#[derive(Copy, Clone)]
#[repr(C)]
pub struct pthread_mutexattr_t {
    pub _unused: c_int,
}

#[cfg(target_os = "windows")]
#[derive(Copy, Clone)]
#[repr(C)]
pub struct pthread_cond_t {
    pub ptr: *mut c_void,
}

#[cfg(target_os = "windows")]
#[derive(Copy, Clone)]
#[repr(C)]
pub struct pthread_condattr_t {
    pub _unused: c_int,
}

#[cfg(target_os = "windows")]
mod win32_sync {
    use super::{c_int, pthread_cond_t, pthread_mutex_t};

    pub(super) const INFINITE: u32 = 0xffff_ffff;

    #[link(name = "kernel32")]
    extern "system" {
        pub(super) fn InitializeSRWLock(lock: *mut pthread_mutex_t);
        pub(super) fn AcquireSRWLockExclusive(lock: *mut pthread_mutex_t);
        pub(super) fn ReleaseSRWLockExclusive(lock: *mut pthread_mutex_t);
        pub(super) fn InitializeConditionVariable(cond: *mut pthread_cond_t);
        pub(super) fn SleepConditionVariableSRW(
            cond: *mut pthread_cond_t,
            lock: *mut pthread_mutex_t,
            milliseconds: u32,
            flags: u32,
        ) -> c_int;
        pub(super) fn WakeConditionVariable(cond: *mut pthread_cond_t);
        pub(super) fn WakeAllConditionVariable(cond: *mut pthread_cond_t);
    }

    pub(super) struct JoinState {
        pub(super) handle: std::thread::JoinHandle<usize>,
    }
}

#[cfg(target_os = "windows")]
pub(crate) unsafe fn pthread_mutex_init(
    mutex: *mut pthread_mutex_t,
    _attr: *const pthread_mutexattr_t,
) -> c_int {
    if faults::fails() {
        return libc::ENOMEM;
    }
    if mutex.is_null() {
        return libc::EINVAL;
    }
    win32_sync::InitializeSRWLock(mutex);
    0
}

#[cfg(target_os = "windows")]
pub(crate) unsafe fn pthread_mutex_destroy(mutex: *mut pthread_mutex_t) -> c_int {
    if mutex.is_null() {
        return libc::EINVAL;
    }
    // SRWLOCK requires no explicit destruction.
    0
}

#[cfg(target_os = "windows")]
pub(crate) unsafe fn pthread_mutex_lock(mutex: *mut pthread_mutex_t) -> c_int {
    if mutex.is_null() {
        return libc::EINVAL;
    }
    win32_sync::AcquireSRWLockExclusive(mutex);
    0
}

#[cfg(target_os = "windows")]
pub(crate) unsafe fn pthread_mutex_unlock(mutex: *mut pthread_mutex_t) -> c_int {
    if mutex.is_null() {
        return libc::EINVAL;
    }
    win32_sync::ReleaseSRWLockExclusive(mutex);
    0
}

#[cfg(target_os = "windows")]
pub(crate) unsafe fn pthread_cond_init(
    cond: *mut pthread_cond_t,
    _attr: *const pthread_condattr_t,
) -> c_int {
    if faults::fails() {
        return libc::ENOMEM;
    }
    if cond.is_null() {
        return libc::EINVAL;
    }
    win32_sync::InitializeConditionVariable(cond);
    0
}

#[cfg(target_os = "windows")]
pub(crate) unsafe fn pthread_cond_destroy(cond: *mut pthread_cond_t) -> c_int {
    if cond.is_null() {
        return libc::EINVAL;
    }
    // CONDITION_VARIABLE requires no explicit destruction.
    0
}

#[cfg(target_os = "windows")]
pub(crate) unsafe fn pthread_cond_wait(
    cond: *mut pthread_cond_t,
    mutex: *mut pthread_mutex_t,
) -> c_int {
    if cond.is_null() || mutex.is_null() {
        return libc::EINVAL;
    }
    if win32_sync::SleepConditionVariableSRW(cond, mutex, win32_sync::INFINITE, 0) != 0 {
        0
    } else {
        libc::EINVAL
    }
}

#[cfg(target_os = "windows")]
pub(crate) unsafe fn pthread_cond_signal(cond: *mut pthread_cond_t) -> c_int {
    if cond.is_null() {
        return libc::EINVAL;
    }
    win32_sync::WakeConditionVariable(cond);
    0
}

#[cfg(target_os = "windows")]
pub(crate) unsafe fn pthread_cond_broadcast(cond: *mut pthread_cond_t) -> c_int {
    if cond.is_null() {
        return libc::EINVAL;
    }
    win32_sync::WakeAllConditionVariable(cond);
    0
}

#[cfg(target_os = "windows")]
pub(crate) unsafe fn pthread_attr_init(attr: *mut pthread_attr_t) -> c_int {
    if attr.is_null() {
        return libc::EINVAL;
    }
    (*attr).stack_size = 0;
    0
}

#[cfg(target_os = "windows")]
pub(crate) unsafe fn pthread_attr_destroy(attr: *mut pthread_attr_t) -> c_int {
    if attr.is_null() {
        return libc::EINVAL;
    }
    0
}

#[cfg(target_os = "windows")]
pub(crate) unsafe fn pthread_attr_setstacksize(
    attr: *mut pthread_attr_t,
    stacksize: usize,
) -> c_int {
    if attr.is_null() {
        return libc::EINVAL;
    }
    (*attr).stack_size = stacksize;
    0
}

#[cfg(target_os = "windows")]
pub(crate) unsafe fn pthread_create(
    thread: *mut pthread_t,
    attr: *const pthread_attr_t,
    start: Option<unsafe extern "C" fn(*mut c_void) -> *mut c_void>,
    arg: *mut c_void,
) -> c_int {
    if faults::fails() {
        return libc::ENOMEM;
    }
    if thread.is_null() {
        return libc::EINVAL;
    }
    let Some(entry) = start else {
        return libc::EINVAL;
    };
    let mut builder = std::thread::Builder::new();
    if !attr.is_null() && (*attr).stack_size != 0 {
        builder = builder.stack_size((*attr).stack_size);
    }
    let arg_addr = arg as usize;
    match builder.spawn(move || {
        // SAFETY: caller upholds the pthread_create thread-entry and arg lifetime contract.
        unsafe { entry(arg_addr as *mut c_void) as usize }
    }) {
        Ok(handle) => {
            *thread = Box::into_raw(Box::new(win32_sync::JoinState { handle })).cast::<c_void>();
            0
        }
        Err(_) => libc::EAGAIN,
    }
}

#[cfg(target_os = "windows")]
pub(crate) unsafe fn pthread_join(thread: pthread_t, retval: *mut *mut c_void) -> c_int {
    if thread.is_null() {
        return libc::EINVAL;
    }
    // SAFETY: `thread` was produced by `pthread_create` and is joined at most once.
    let state = Box::from_raw(thread.cast::<win32_sync::JoinState>());
    match state.handle.join() {
        Ok(ret) => {
            if !retval.is_null() {
                *retval = ret as *mut c_void;
            }
            0
        }
        Err(payload) => std::panic::resume_unwind(payload),
    }
}

// C11 atomics of the translation on stable Rust (port ADR 0060). C2Rust
// lowered each C `atomic_*` call to a `core::intrinsics::atomic_*` call; each
// became a call of the helper below that names the same operation and
// ordering, for example
// `atomic_load::<_, {SeqCst}, false>` (a non-volatile load) to
// `atomic_load_seqcst`. Each helper performs exactly one access through
// `Atomic*::from_ptr`, which compiles to the same LLVM atomic instruction.
//
// SAFETY contract of every helper, identical to the intrinsic it replaces:
// `p` points to a live, writable C `atomic_int`/`atomic_uint` object (dav1d
// declares every such object `_Atomic`, in context, frame, task and
// picture-progress records allocated writable), aligned to its size (C's
// alignment of `int`/`unsigned`, which equals `align_of::<AtomicI32>()` on
// both targets), and every concurrent access to it is atomic and of the same
// size (C11 data-race rules, which the original keeps).
use core::sync::atomic::Ordering::{self, Acquire, SeqCst};
use core::sync::atomic::{AtomicI32, AtomicU32};

pub(crate) trait AtomicWord: Copy {
    unsafe fn load(p: *mut Self, order: Ordering) -> Self;
    unsafe fn store(p: *mut Self, value: Self, order: Ordering);
    unsafe fn fetch_add(p: *mut Self, value: Self, order: Ordering) -> Self;
    unsafe fn fetch_sub(p: *mut Self, value: Self, order: Ordering) -> Self;
    unsafe fn fetch_or(p: *mut Self, value: Self, order: Ordering) -> Self;
}

macro_rules! atomic_word {
    ($word:ty, $atomic:ty) => {
        impl AtomicWord for $word {
            #[inline(always)]
            unsafe fn load(p: *mut Self, order: Ordering) -> Self {
                <$atomic>::from_ptr(p).load(order)
            }
            #[inline(always)]
            unsafe fn store(p: *mut Self, value: Self, order: Ordering) {
                <$atomic>::from_ptr(p).store(value, order)
            }
            #[inline(always)]
            unsafe fn fetch_add(p: *mut Self, value: Self, order: Ordering) -> Self {
                <$atomic>::from_ptr(p).fetch_add(value, order)
            }
            #[inline(always)]
            unsafe fn fetch_sub(p: *mut Self, value: Self, order: Ordering) -> Self {
                <$atomic>::from_ptr(p).fetch_sub(value, order)
            }
            #[inline(always)]
            unsafe fn fetch_or(p: *mut Self, value: Self, order: Ordering) -> Self {
                <$atomic>::from_ptr(p).fetch_or(value, order)
            }
        }
    };
}
atomic_word!(i32, AtomicI32);
atomic_word!(u32, AtomicU32);

macro_rules! atomic_helpers {
    ($($load:ident $order:ident),* ; $($store:ident $sorder:ident),* ;
     $($rmw:ident $method:ident $rorder:ident),*) => {
        $(#[inline(always)]
        pub(crate) unsafe fn $load<T: AtomicWord>(p: *const T) -> T {
            T::load(p as *mut T, $order)
        })*
        $(#[inline(always)]
        pub(crate) unsafe fn $store<T: AtomicWord>(p: *mut T, value: T) {
            T::store(p, value, $sorder)
        })*
        $(#[inline(always)]
        pub(crate) unsafe fn $rmw<T: AtomicWord>(p: *mut T, value: T) -> T {
            T::$method(p, value, $rorder)
        })*
    };
}
atomic_helpers!(atomic_load_seqcst SeqCst, atomic_load_acquire Acquire;
                atomic_store_seqcst SeqCst;
                atomic_xadd_seqcst fetch_add SeqCst,
                atomic_xsub_seqcst fetch_sub SeqCst, atomic_or_seqcst fetch_or SeqCst);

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

    #[test]
    fn pthread_mutex_cond_and_join_round_trip() {
        #[repr(C)]
        struct Shared {
            lock: pthread_mutex_t,
            cond: pthread_cond_t,
            ready: bool,
            value: u32,
        }

        unsafe extern "C" fn worker(arg: *mut c_void) -> *mut c_void {
            let shared = arg.cast::<Shared>();
            assert_eq!(pthread_mutex_lock(&raw mut (*shared).lock), 0);
            (*shared).value = 42;
            (*shared).ready = true;
            assert_eq!(pthread_cond_signal(&raw mut (*shared).cond), 0);
            assert_eq!(pthread_mutex_unlock(&raw mut (*shared).lock), 0);
            0x1234usize as *mut c_void
        }

        // SAFETY: `shared` outlives the joined worker thread; every pthread primitive
        // is initialized before use and destroyed after the thread joins, and all
        // cross-thread accesses use raw pointers rather than `&mut Shared`.
        unsafe {
            let mut shared: Shared = core::mem::zeroed();
            let shared_ptr: *mut Shared = &raw mut shared;
            assert_eq!(
                pthread_mutex_init(&raw mut (*shared_ptr).lock, core::ptr::null()),
                0
            );
            assert_eq!(
                pthread_cond_init(&raw mut (*shared_ptr).cond, core::ptr::null()),
                0
            );

            let mut attr: pthread_attr_t = core::mem::zeroed();
            assert_eq!(pthread_attr_init(&raw mut attr), 0);
            assert_eq!(pthread_attr_setstacksize(&raw mut attr, 1024 * 1024), 0);

            let mut thread: pthread_t = core::mem::zeroed();
            assert_eq!(
                pthread_create(
                    &raw mut thread,
                    &raw const attr,
                    Some(worker),
                    shared_ptr.cast::<c_void>(),
                ),
                0
            );
            assert_eq!(pthread_attr_destroy(&raw mut attr), 0);

            assert_eq!(pthread_mutex_lock(&raw mut (*shared_ptr).lock), 0);
            while !(*shared_ptr).ready {
                assert_eq!(
                    pthread_cond_wait(&raw mut (*shared_ptr).cond, &raw mut (*shared_ptr).lock),
                    0
                );
            }
            assert_eq!((*shared_ptr).value, 42);
            assert_eq!(pthread_mutex_unlock(&raw mut (*shared_ptr).lock), 0);

            let mut ret: *mut c_void = core::ptr::null_mut();
            assert_eq!(pthread_join(thread, &raw mut ret), 0);
            assert_eq!(ret as usize, 0x1234);

            assert_eq!(pthread_cond_destroy(&raw mut (*shared_ptr).cond), 0);
            assert_eq!(pthread_mutex_destroy(&raw mut (*shared_ptr).lock), 0);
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
            assert_eq!(pthread_mutex_unlock((*raw).lock.get()), 0);
            pthread_mutex_destroy((*raw).lock.get());
            std::alloc::dealloc(
                raw.cast(),
                std::alloc::Layout::new::<SharedMutexInner<i32>>(),
            );
        }
    }
}
