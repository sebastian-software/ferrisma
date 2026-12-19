//! Portable platform runtime for the owned `ferrisma-libavif` crate.
use core::ffi::{c_int, c_void};

// MSVC UCRT defines snprintf/vsnprintf as inline header wrappers; link
// legacy_stdio_definitions so translated C extern declarations resolve cleanly.
#[cfg(all(target_os = "windows", target_env = "msvc"))]
#[link(name = "legacy_stdio_definitions")]
extern "C" {}

/// Portable C99 `fabsf` replacement. MSVC x64 UCRT defines `fabsf` only as an
/// inline `<math.h>` wrapper and does not export a `fabsf` symbol from `ucrtbase`.
#[inline]
pub(crate) fn fabsf(x: core::ffi::c_float) -> core::ffi::c_float {
    x.abs()
}

/// Portable 64-bit `fseeko` (`fseeko` on Unix, `_fseeki64` on Windows).
pub(crate) unsafe fn fseeko(stream: *mut libc::FILE, offset: i64, whence: c_int) -> c_int {
    #[cfg(unix)]
    {
        // SAFETY: caller provides a live C `FILE*` stream and valid whence.
        libc::fseeko(stream, offset as libc::off_t, whence)
    }
    #[cfg(target_os = "windows")]
    {
        extern "C" {
            fn _fseeki64(stream: *mut libc::FILE, offset: i64, origin: c_int) -> c_int;
        }
        // SAFETY: caller provides a live C `FILE*` stream and valid origin.
        _fseeki64(stream, offset, whence)
    }
}

/// Portable 64-bit `ftello` (`ftello` on Unix, `_ftelli64` on Windows).
pub(crate) unsafe fn ftello(stream: *mut libc::FILE) -> i64 {
    #[cfg(unix)]
    {
        // SAFETY: caller provides a live C `FILE*` stream.
        libc::ftello(stream) as i64
    }
    #[cfg(target_os = "windows")]
    {
        extern "C" {
            fn _ftelli64(stream: *mut libc::FILE) -> i64;
        }
        // SAFETY: caller provides a live C `FILE*` stream.
        _ftelli64(stream)
    }
}

/// Current Unix timestamp in seconds (`time(NULL)` on Unix, `_time64(NULL)` on Windows).
pub(crate) unsafe fn current_time() -> u64 {
    #[cfg(unix)]
    {
        // SAFETY: passing null to `time` queries the current wall-clock time without writing.
        libc::time(core::ptr::null_mut()) as u64
    }
    #[cfg(target_os = "windows")]
    {
        extern "C" {
            fn _time64(timer: *mut i64) -> i64;
        }
        // SAFETY: passing null to `_time64` queries the current 64-bit Unix timestamp.
        _time64(core::ptr::null_mut()) as u64
    }
}

#[cfg(unix)]
pub type pthread_t = libc::pthread_t;
#[cfg(unix)]
pub type pthread_attr_t = libc::pthread_attr_t;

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

#[cfg(target_os = "windows")]
pub type pthread_t = *mut c_void;

#[cfg(target_os = "windows")]
#[derive(Copy, Clone)]
#[repr(C)]
pub struct pthread_attr_t {
    pub _unused: c_int,
}

#[cfg(target_os = "windows")]
struct JoinState {
    handle: std::thread::JoinHandle<usize>,
}

#[cfg(target_os = "windows")]
pub(crate) unsafe fn pthread_create(
    thread: *mut pthread_t,
    _attr: *const pthread_attr_t,
    start: Option<unsafe extern "C" fn(*mut c_void) -> *mut c_void>,
    arg: *mut c_void,
) -> c_int {
    if thread.is_null() {
        return libc::EINVAL;
    }
    let Some(entry) = start else {
        return libc::EINVAL;
    };
    let arg_addr = arg as usize;
    match std::thread::Builder::new().spawn(move || {
        // SAFETY: caller upholds the pthread_create thread-entry and arg lifetime contract.
        unsafe { entry(arg_addr as *mut c_void) as usize }
    }) {
        Ok(handle) => {
            *thread = Box::into_raw(Box::new(JoinState { handle })).cast::<c_void>();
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
    let state = Box::from_raw(thread.cast::<JoinState>());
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
