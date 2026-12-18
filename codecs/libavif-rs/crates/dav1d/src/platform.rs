//! Portable platform runtime for the owned dav1d 1.5.4 port.
use core::ffi::{c_char, c_int};
use std::sync::Once;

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
        not(any(
            target_os = "macos",
            all(target_os = "linux", target_env = "gnu")
        ))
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
pub(crate) unsafe fn glibc_extra_stack_size(thread_attr: *const libc::pthread_attr_t) -> usize {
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

/// Portable one-time initializer backed by `std::sync::Once`.
pub(crate) unsafe fn run_once(once: &Once, init: unsafe extern "C" fn()) {
    once.call_once(|| {
        // SAFETY: caller guarantees `init` is safe to invoke once during process init.
        unsafe { init() };
    });
}

// C11 atomics of the translation on stable Rust (tools/stable_rust.py, port
// ADR 0060). C2Rust lowered each C `atomic_*` call to a
// `core::intrinsics::atomic_*` call; the tool rewrites it to the helper below
// that names the same operation and ordering, for example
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
    unsafe fn compare_exchange(p: *mut Self, current: Self, new: Self,
                               success: Ordering, failure: Ordering) -> (Self, bool);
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
            unsafe fn compare_exchange(p: *mut Self, current: Self, new: Self,
                                       success: Ordering, failure: Ordering) -> (Self, bool) {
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
pub(crate) unsafe fn atomic_cxchg_seqcst_seqcst<T: AtomicWord>(p: *mut T, current: T, new: T)
                                                              -> (T, bool) {
    T::compare_exchange(p, current, new, SeqCst, SeqCst)
}
