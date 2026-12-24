//! Portable platform runtime for the owned dav1d 1.5.4 port.
use core::ffi::{c_char, c_int, c_void};
use std::sync::Once;

// MSVC UCRT defines printf/fprintf/vfprintf as inline header wrappers; link
// legacy_stdio_definitions so translated C extern declarations resolve cleanly.
#[cfg(all(target_os = "windows", target_env = "msvc"))]
#[link(name = "legacy_stdio_definitions")]
extern "C" {}

// Zero-length fields with these types retain C member alignment without
// changing the member's value, indexing, or size.
#[derive(Copy, Clone)]
#[repr(align(2))]
pub struct Align2;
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
#[repr(C, align(2))]
pub struct Aligned2<T>(pub T);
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

/// Debug-only `validate_input_or_ret` failure matching upstream dav1d's
/// `#ifndef NDEBUG` diagnostic and abort.
#[cfg(debug_assertions)]
pub(crate) unsafe fn validation_fail(expr: *const c_char, func: *const c_char) -> ! {
    extern "C" {
        fn fprintf(stream: *mut libc::FILE, format: *const c_char, ...) -> c_int;
    }
    // SAFETY: `stderr()` returns the initialized C stderr stream and both
    // arguments are static NUL-terminated strings.
    fprintf(
        stderr(),
        b"Input validation check '%s' failed in %s!\n\0"
            .as_ptr()
            .cast::<c_char>(),
        expr,
        func,
    );
    std::process::abort();
}

/// The C library's `stderr` stream.
pub(crate) unsafe fn stderr() -> *mut libc::FILE {
    #[cfg(target_os = "macos")]
    {
        extern "C" {
            static mut __stderrp: *mut libc::FILE;
        }
        // SAFETY: the C library initializes its standard streams before main.
        __stderrp
    }
    #[cfg(target_os = "linux")]
    {
        extern "C" {
            static mut stderr: *mut libc::FILE;
        }
        // SAFETY: the C library initializes its standard streams before main.
        stderr
    }
    #[cfg(target_os = "windows")]
    {
        extern "C" {
            fn __acrt_iob_func(ix: core::ffi::c_uint) -> *mut libc::FILE;
        }
        // SAFETY: MSVC UCRT initializes stdin (0), stdout (1), stderr (2) before main.
        __acrt_iob_func(2)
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

/// Pointer to the calling thread's `errno`.
pub(crate) unsafe fn errno_ptr() -> *mut c_int {
    #[cfg(target_os = "macos")]
    {
        // SAFETY: thread-local errno pointer provided by libSystem.
        libc::__error()
    }
    #[cfg(target_os = "linux")]
    {
        // SAFETY: thread-local errno pointer provided by libc (glibc or musl).
        libc::__errno_location()
    }
    #[cfg(target_os = "windows")]
    {
        extern "C" {
            fn _errno() -> *mut c_int;
        }
        // SAFETY: thread-local errno pointer provided by MSVC UCRT.
        _errno()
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

/// Aligned heap allocation matching upstream dav1d's `dav1d_alloc_aligned_internal`.
/// Must be freed with [`free_aligned`].
pub(crate) unsafe fn alloc_aligned(sz: usize, align: usize) -> *mut c_void {
    #[cfg(unix)]
    {
        let mut ptr: *mut c_void = core::ptr::null_mut();
        // SAFETY: caller ensures `align` is a power-of-two multiple of pointer size.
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
pub type pthread_once_t = libc::pthread_once_t;

#[cfg(unix)]
#[inline(always)]
pub(crate) unsafe fn pthread_mutex_init(
    mutex: *mut pthread_mutex_t,
    attr: *const pthread_mutexattr_t,
) -> c_int {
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
#[derive(Copy, Clone)]
#[repr(C)]
pub struct pthread_once_t {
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

/// Portable one-time initializer backed by `std::sync::Once`.
pub(crate) unsafe fn run_once(once: &Once, init: unsafe extern "C" fn()) {
    once.call_once(|| {
        // SAFETY: caller guarantees `init` is safe to invoke once during process init.
        unsafe { init() };
    });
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
use core::sync::atomic::Ordering::{self, Acquire, Relaxed, SeqCst};
use core::sync::atomic::{AtomicI32, AtomicU32};

pub(crate) trait AtomicWord: Copy {
    unsafe fn load(p: *mut Self, order: Ordering) -> Self;
    unsafe fn store(p: *mut Self, value: Self, order: Ordering);
    unsafe fn swap(p: *mut Self, value: Self, order: Ordering) -> Self;
    unsafe fn fetch_add(p: *mut Self, value: Self, order: Ordering) -> Self;
    unsafe fn fetch_sub(p: *mut Self, value: Self, order: Ordering) -> Self;
    unsafe fn fetch_or(p: *mut Self, value: Self, order: Ordering) -> Self;
    unsafe fn compare_exchange(
        p: *mut Self,
        current: Self,
        new: Self,
        success: Ordering,
        failure: Ordering,
    ) -> (Self, bool);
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
            unsafe fn swap(p: *mut Self, value: Self, order: Ordering) -> Self {
                <$atomic>::from_ptr(p).swap(value, order)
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
            #[inline(always)]
            unsafe fn compare_exchange(
                p: *mut Self,
                current: Self,
                new: Self,
                success: Ordering,
                failure: Ordering,
            ) -> (Self, bool) {
                // The intrinsic is the strong exchange and returns the
                // previous value with the success flag.
                match <$atomic>::from_ptr(p).compare_exchange(current, new, success, failure) {
                    Ok(previous) => (previous, true),
                    Err(previous) => (previous, false),
                }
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
atomic_helpers!(atomic_load_seqcst SeqCst, atomic_load_relaxed Relaxed,
                atomic_load_acquire Acquire;
                atomic_store_seqcst SeqCst;
                atomic_xchg_seqcst swap SeqCst, atomic_xadd_seqcst fetch_add SeqCst,
                atomic_xadd_relaxed fetch_add Relaxed, atomic_xsub_seqcst fetch_sub SeqCst,
                atomic_or_seqcst fetch_or SeqCst);

#[inline(always)]
pub(crate) unsafe fn atomic_cxchg_seqcst_seqcst<T: AtomicWord>(
    p: *mut T,
    current: T,
    new: T,
) -> (T, bool) {
    T::compare_exchange(p, current, new, SeqCst, SeqCst)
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

    fn decode_fixture_planes(
        n_threads: c_int,
        max_frame_delay: c_int,
    ) -> (c_int, c_int, c_int, Vec<u8>) {
        // SAFETY: exercises the full dav1d C ABI lifecycle (settings, open,
        // data_create, send_data, get_picture, picture_unref, close) on a pinned
        // AV1 OBU fixture so worker dispatch, aligned allocation, intra prediction,
        // and `.CRT$XCU` static initializers are all executed at runtime.
        unsafe {
            let mut settings: crate::Dav1dSettings = core::mem::zeroed();
            crate::dav1d_default_settings(&raw mut settings);
            settings.n_threads = n_threads;
            settings.max_frame_delay = max_frame_delay;
            let mut ctx: *mut crate::Dav1dContext = core::ptr::null_mut();
            assert_eq!(crate::dav1d_open(&raw mut ctx, &raw const settings), 0);
            assert!(!ctx.is_null());

            let mut data: crate::Dav1dData = core::mem::zeroed();
            let dst = crate::dav1d_data_create(&raw mut data, AV1_OBU_FIXTURE.len());
            assert!(!dst.is_null());
            core::ptr::copy_nonoverlapping(AV1_OBU_FIXTURE.as_ptr(), dst, AV1_OBU_FIXTURE.len());
            assert_eq!(crate::dav1d_send_data(ctx, &raw mut data), 0);

            let mut pic: crate::Dav1dPicture = core::mem::zeroed();
            let mut res = crate::dav1d_get_picture(ctx, &raw mut pic);
            if res == -libc::EAGAIN {
                // Drain the single delayed frame when `max_frame_delay > 1`.
                res = crate::dav1d_get_picture(ctx, &raw mut pic);
            }
            assert_eq!(res, 0, "dav1d_get_picture failed with {res}");

            let w = pic.p.w;
            let h = pic.p.h;
            let bpc = pic.p.bpc;
            assert_eq!((w, h, bpc), (24, 16, 8));

            let mut bytes = Vec::new();
            let y_ptr = pic.data[0].cast::<u8>();
            let y_stride = pic.stride[0];
            for row in 0..h as isize {
                let slice = core::slice::from_raw_parts(y_ptr.offset(row * y_stride), w as usize);
                bytes.extend_from_slice(slice);
            }
            let uv_w = ((w + 1) / 2) as usize;
            let uv_h = ((h + 1) / 2) as isize;
            let uv_stride = pic.stride[1];
            for plane in 1..=2 {
                let p_ptr = pic.data[plane].cast::<u8>();
                for row in 0..uv_h {
                    let slice = core::slice::from_raw_parts(p_ptr.offset(row * uv_stride), uv_w);
                    bytes.extend_from_slice(slice);
                }
            }

            crate::dav1d_picture_unref(&raw mut pic);
            crate::dav1d_close(&raw mut ctx);
            assert!(ctx.is_null());
            (w, h, bpc, bytes)
        }
    }

    #[test]
    fn multithreaded_dav1d_decodes_av1_frame() {
        let (w1, h1, bpc1, single) = decode_fixture_planes(1, 1);
        let (w4, h4, bpc4, multi) = decode_fixture_planes(4, 2);
        assert_eq!((w1, h1, bpc1), (w4, h4, bpc4));
        assert_eq!(single, multi);
        assert!(!single.is_empty());
        // Verify non-trivial decoded pixels (not all zero / uninitialized).
        assert!(single.iter().any(|&b| b != single[0]));
    }
}
