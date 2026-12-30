//! Target runtime for the original source assertion macro and OS sync shims.
#[cfg(any(target_os = "macos", all(target_os = "linux", target_env = "gnu")))]
use core::ffi::c_char;
#[cfg(any(target_os = "windows", test))]
use core::ffi::c_void;
use core::ffi::{c_int, CStr};

// MSVC UCRT defines fprintf/fscanf/snprintf/vsnprintf as inline header wrappers;
// link legacy_stdio_definitions so translated C extern declarations resolve cleanly.
#[cfg(all(target_os = "windows", target_env = "msvc"))]
#[link(name = "legacy_stdio_definitions")]
extern "C" {}

/// Portable C99 `fabsf` replacement. MSVC x64 UCRT defines `fabsf` only as an
/// inline `<math.h>` wrapper and does not export a `fabsf` symbol from `ucrtbase`.
#[inline]
pub(crate) fn fabsf(x: core::ffi::c_float) -> core::ffi::c_float {
    x.abs()
}

// Zero-length fields with these types retain C member alignment without
// changing the member's value, indexing, or size.
#[derive(Copy, Clone)]
#[repr(align(16))]
pub struct Align16;
#[derive(Copy, Clone)]
#[repr(align(32))]
pub struct Align32;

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

#[repr(C, align(256))]
pub struct Aligned256<T>(pub T);

// Platform layer of the one owned source (ADR 0063).
// The prepared C inputs reach the C library only through these shims where
// Darwin and glibc differ; everything else is the same translated code.

/// An `assert` of the original. As there, it only runs in a debug build and a
/// release build evaluates nothing of it. A failure is reported with the
/// expression, file, line and function of the C source.
macro_rules! c_assert {
    ($condition:expr, $expression:expr, $file:expr, $line:expr, $function:expr $(,)?) => {
        if cfg!(debug_assertions) && !$condition {
            $crate::platform::assert_failed($expression, $file, $line, $function);
        }
    };
}
pub(crate) use c_assert;

/// Reports a failed [`c_assert!`] as the C library does and ends the process.
#[cold]
pub(crate) fn assert_failed(
    expression: &CStr,
    file: &CStr,
    line: core::ffi::c_uint,
    function: &CStr,
) -> ! {
    #[cfg(any(target_os = "macos", all(target_os = "linux", target_env = "gnu")))]
    // SAFETY: the C library only reads the strings, which end with a NUL.
    unsafe {
        #[cfg(target_os = "macos")]
        {
            extern "C" {
                fn __assert_rtn(
                    function: *const c_char,
                    file: *const c_char,
                    line: c_int,
                    expression: *const c_char,
                ) -> !;
            }
            __assert_rtn(
                function.as_ptr(),
                file.as_ptr(),
                line as c_int,
                expression.as_ptr(),
            )
        }
        #[cfg(target_os = "linux")]
        {
            extern "C" {
                fn __assert_fail(
                    expression: *const c_char,
                    file: *const c_char,
                    line: core::ffi::c_uint,
                    function: *const c_char,
                ) -> !;
            }
            __assert_fail(expression.as_ptr(), file.as_ptr(), line, function.as_ptr())
        }
    }
    #[cfg(not(any(target_os = "macos", all(target_os = "linux", target_env = "gnu"))))]
    {
        let [expression, file, function] =
            [expression, file, function].map(|text| text.to_string_lossy());
        eprintln!(
            "Assertion failed: ({expression}), function {function}, file {file}, line {line}."
        );
        std::process::abort()
    }
}

/// The C library's `stderr`.
pub(crate) unsafe fn ferrisma_stderr() -> *mut libc::FILE {
    #[cfg(target_os = "macos")]
    extern "C" {
        static mut __stderrp: *mut libc::FILE;
    }
    #[cfg(target_os = "macos")]
    // SAFETY: the C library initializes its standard streams before main.
    return __stderrp;
    #[cfg(target_os = "linux")]
    extern "C" {
        static mut stderr: *mut libc::FILE;
    }
    #[cfg(target_os = "linux")]
    // SAFETY: as above.
    return stderr;
    #[cfg(target_os = "windows")]
    extern "C" {
        fn __acrt_iob_func(ix: core::ffi::c_uint) -> *mut libc::FILE;
    }
    #[cfg(target_os = "windows")]
    // SAFETY: MSVC UCRT initializes stdin (0), stdout (1), stderr (2) before main.
    return __acrt_iob_func(2);
}

/// The calling thread's `errno`.
pub(crate) unsafe fn ferrisma_errno() -> *mut c_int {
    // SAFETY: each C runtime returns a valid thread-local pointer to `errno`.
    #[cfg(target_os = "macos")]
    return libc::__error();
    #[cfg(target_os = "linux")]
    return libc::__errno_location();
    #[cfg(target_os = "windows")]
    {
        extern "C" {
            fn _errno() -> *mut c_int;
        }
        return _errno();
    }
}

/// `feenableexcept` exactly where the original calls it: its GNU Linux Debug
/// build (`HAVE_FEXCEPT && CONFIG_DEBUG` in aom_encoder.c). Elsewhere (including
/// musl, which omits `feenableexcept`) the original's macros are empty; -1 makes
/// the translated restore a no-op.
#[cfg(feature = "encode")]
pub(crate) unsafe fn ferrisma_feenableexcept(excepts: c_int) -> c_int {
    #[cfg(all(target_os = "linux", target_env = "gnu", debug_assertions))]
    {
        extern "C" {
            fn feenableexcept(excepts: c_int) -> c_int;
        }
        // SAFETY: changes only the calling thread's floating-point trap mask.
        return feenableexcept(excepts);
    }
    #[cfg(not(all(target_os = "linux", target_env = "gnu", debug_assertions)))]
    {
        let _ = excepts;
        -1
    }
}

/// `fedisableexcept`, under the same condition as `ferrisma_feenableexcept`.
#[cfg(feature = "encode")]
pub(crate) unsafe fn ferrisma_fedisableexcept(excepts: c_int) -> c_int {
    #[cfg(all(target_os = "linux", target_env = "gnu", debug_assertions))]
    {
        extern "C" {
            fn fedisableexcept(excepts: c_int) -> c_int;
        }
        // SAFETY: changes only the calling thread's floating-point trap mask.
        return fedisableexcept(excepts);
    }
    #[cfg(not(all(target_os = "linux", target_env = "gnu", debug_assertions)))]
    {
        let _ = excepts;
        -1
    }
}

/// `jmp_buf` with each C library's size and alignment. The port maps
/// setjmp/longjmp to unwinding (jump.rs); the storage only keeps the original
/// layout of the records that contain it.
#[cfg(target_os = "macos")]
pub type jmp_buf = [c_int; 48];
#[cfg(target_os = "linux")]
pub type jmp_buf = [JmpBufTag; 1];
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[derive(Copy, Clone)]
#[repr(C)]
pub struct JmpBufTag {
    registers: [core::ffi::c_long; 8],
    mask_was_saved: c_int,
    mask: [core::ffi::c_ulong; 16],
}
#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
#[derive(Copy, Clone)]
#[repr(C, align(16))]
pub struct JmpBufTag {
    registers: [u64; 22],
    mask_was_saved: c_int,
    mask: [core::ffi::c_ulong; 16],
}
// MSVC x64 `jmp_buf` is `_JBTYPE[16]` where `_JBTYPE` is 16-byte aligned
// `SETJMP_FLOAT128` (256 bytes total).
#[cfg(target_os = "windows")]
pub type jmp_buf = [JmpBufTag; 1];
#[cfg(target_os = "windows")]
#[derive(Copy, Clone)]
#[repr(C, align(16))]
pub struct JmpBufTag {
    words: [u64; 32],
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

// Windows native synchronization types (`SRWLOCK` + `CONDITION_VARIABLE` +
// boxed `std::thread::JoinHandle` pointer for `pthread_t`).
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
const WIN32_INFINITE: u32 = 0xffff_ffff;

#[cfg(target_os = "windows")]
#[link(name = "kernel32")]
extern "system" {
    fn InitializeSRWLock(lock: *mut pthread_mutex_t);
    fn AcquireSRWLockExclusive(lock: *mut pthread_mutex_t);
    fn ReleaseSRWLockExclusive(lock: *mut pthread_mutex_t);
    fn InitializeConditionVariable(cond: *mut pthread_cond_t);
    fn SleepConditionVariableSRW(
        cond: *mut pthread_cond_t,
        lock: *mut pthread_mutex_t,
        milliseconds: u32,
        flags: u32,
    ) -> c_int;
    fn WakeConditionVariable(cond: *mut pthread_cond_t);
    fn WakeAllConditionVariable(cond: *mut pthread_cond_t);
}

// Windows ignores the attributes.
#[cfg_attr(target_os = "windows", allow(dead_code))]
pub(crate) enum SyncOp {
    MutexInit(*mut pthread_mutex_t, *const pthread_mutexattr_t),
    MutexDestroy(*mut pthread_mutex_t),
    MutexLock(*mut pthread_mutex_t),
    MutexUnlock(*mut pthread_mutex_t),
    CondInit(*mut pthread_cond_t, *const pthread_condattr_t),
    CondDestroy(*mut pthread_cond_t),
    CondWait(*mut pthread_cond_t, *mut pthread_mutex_t),
    CondSignal(*mut pthread_cond_t),
    CondBroadcast(*mut pthread_cond_t),
}

/// Dispatches translated POSIX mutex and condition-variable calls to `libc` on
/// Unix (preserving `--wrap` fault-injection symbols) and to native Win32
/// `SRWLOCK`/`CONDITION_VARIABLE` primitives on Windows.
#[inline(always)]
pub(crate) unsafe fn sync_op(op: SyncOp) -> c_int {
    // SAFETY: callers uphold POSIX mutex/condvar initialization, lock ownership,
    // and lifetime contracts for the pointed-to synchronization objects.
    #[cfg(unix)]
    match op {
        SyncOp::MutexInit(m, a) => libc::pthread_mutex_init(m, a),
        SyncOp::MutexDestroy(m) => libc::pthread_mutex_destroy(m),
        SyncOp::MutexLock(m) => libc::pthread_mutex_lock(m),
        SyncOp::MutexUnlock(m) => libc::pthread_mutex_unlock(m),
        SyncOp::CondInit(c, a) => libc::pthread_cond_init(c, a),
        SyncOp::CondDestroy(c) => libc::pthread_cond_destroy(c),
        SyncOp::CondWait(c, m) => libc::pthread_cond_wait(c, m),
        SyncOp::CondSignal(c) => libc::pthread_cond_signal(c),
        SyncOp::CondBroadcast(c) => libc::pthread_cond_broadcast(c),
    }
    #[cfg(target_os = "windows")]
    match op {
        SyncOp::MutexInit(m, _) => {
            if m.is_null() {
                libc::EINVAL
            } else {
                InitializeSRWLock(m);
                0
            }
        }
        SyncOp::MutexDestroy(m) => {
            if m.is_null() {
                libc::EINVAL
            } else {
                0
            }
        }
        SyncOp::MutexLock(m) => {
            if m.is_null() {
                libc::EINVAL
            } else {
                AcquireSRWLockExclusive(m);
                0
            }
        }
        SyncOp::MutexUnlock(m) => {
            if m.is_null() {
                libc::EINVAL
            } else {
                ReleaseSRWLockExclusive(m);
                0
            }
        }
        SyncOp::CondInit(c, _) => {
            if c.is_null() {
                libc::EINVAL
            } else {
                InitializeConditionVariable(c);
                0
            }
        }
        SyncOp::CondDestroy(c) => {
            if c.is_null() {
                libc::EINVAL
            } else {
                0
            }
        }
        SyncOp::CondWait(c, m) => {
            if c.is_null() || m.is_null() || SleepConditionVariableSRW(c, m, WIN32_INFINITE, 0) == 0
            {
                libc::EINVAL
            } else {
                0
            }
        }
        SyncOp::CondSignal(c) => {
            if c.is_null() {
                libc::EINVAL
            } else {
                WakeConditionVariable(c);
                0
            }
        }
        SyncOp::CondBroadcast(c) => {
            if c.is_null() {
                libc::EINVAL
            } else {
                WakeAllConditionVariable(c);
                0
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn avx_worker_multithreaded_round_trip() {
        use crate::aom_util::aom_thread::aom_get_worker_interface;
        use crate::types::AVxWorker;

        unsafe extern "C-unwind" fn hook(data1: *mut c_void, data2: *mut c_void) -> c_int {
            let input = *(data1.cast::<i32>());
            *(data2.cast::<i32>()) = input * 3 + 7;
            1
        }

        // SAFETY: exercises `aom_get_worker_interface()` init/reset/launch/sync/end
        // end-to-end on a worker thread with disjoint stack inputs/outputs.
        unsafe {
            let iface = &*aom_get_worker_interface();
            let mut worker: AVxWorker = core::mem::zeroed();
            let mut input: i32 = 19;
            let mut output: i32 = 0;

            (iface.init.unwrap())(&raw mut worker);
            worker.thread_name = b"aom-test\0".as_ptr().cast();
            assert_eq!((iface.reset.unwrap())(&raw mut worker), 1);
            worker.hook = Some(hook);
            worker.data1 = (&raw mut input).cast();
            worker.data2 = (&raw mut output).cast();
            (iface.launch.unwrap())(&raw mut worker);
            assert_eq!((iface.sync.unwrap())(&raw mut worker), 1);
            assert_eq!(output, 64);
            (iface.end.unwrap())(&raw mut worker);
        }
    }

    #[cfg(all(feature = "encode", feature = "decode"))]
    #[test]
    fn multithreaded_aom_encode_decode_round_trip() {
        use crate::{
            DecodeConfig, Decoder, EncodeConfig, EncodeFlags, Encoder, EncoderControl, Frame,
            Packet, PixelFormat, RateControlMode, Usage,
        };

        let mut cfg = EncodeConfig::default_for(Usage::GoodQuality).unwrap();
        cfg.set_size(64, 64)
            .set_threads(4)
            .set_lag_in_frames(0)
            .set_end_usage(RateControlMode::Q);

        let mut enc = Encoder::open(&cfg).unwrap();
        enc.set_control(EncoderControl::CpuUsed(8)).unwrap();
        enc.set_control(EncoderControl::CqLevel(30)).unwrap();

        let mut y_plane = vec![0u8; 64 * 64];
        for row in 0..64usize {
            for col in 0..64usize {
                y_plane[row * 64 + col] = (16 + row * 2 + col) as u8;
            }
        }
        let u_plane = vec![128u8; 32 * 32];
        let v_plane = vec![128u8; 32 * 32];
        let frame = Frame::from_u8(
            64,
            64,
            PixelFormat::I420,
            [&y_plane, &u_plane, &v_plane],
            [64, 32, 32],
        )
        .unwrap();

        let mut packet_bytes = Vec::new();
        {
            let mut packets = enc.encode(&frame, 0, 1, EncodeFlags::NONE).unwrap();
            while let Some(pkt) = packets.next_packet() {
                if let Packet::Frame(frame_pkt) = pkt {
                    packet_bytes.extend_from_slice(frame_pkt.data);
                }
            }
        }
        {
            let mut packets = enc.flush(0, 0, EncodeFlags::NONE).unwrap();
            while let Some(pkt) = packets.next_packet() {
                if let Packet::Frame(frame_pkt) = pkt {
                    packet_bytes.extend_from_slice(frame_pkt.data);
                }
            }
        }
        assert!(!packet_bytes.is_empty());
        drop(enc);

        let mut dec = Decoder::open(DecodeConfig {
            threads: 4,
            allow_lowbitdepth: true,
        })
        .unwrap();
        dec.decode(&packet_bytes).unwrap();
        let decoded = dec.next_picture().unwrap().expect("decoded picture");
        assert_eq!(decoded.format(), Some(PixelFormat::I420));
        assert_eq!((decoded.width(), decoded.height()), (64, 64));
        // Verify decoded luma pixels faithfully track the encoded gradient
        // (a corrupted entropy stream fails immediately here).
        let y_out = decoded.plane(0).expect("luma plane");
        let mut max_abs_diff = 0i32;
        for row in 0..64usize {
            let line = y_out.row(row);
            for (col, &sample) in line.iter().enumerate() {
                let expected = (16 + row * 2 + col) as i32;
                let actual = i32::from(sample);
                max_abs_diff = max_abs_diff.max((actual - expected).abs());
            }
        }
        assert!(
            max_abs_diff <= 16,
            "decoded luma diverged from input gradient (max_abs_diff={max_abs_diff})"
        );
    }

    #[cfg(all(feature = "encode", feature = "decode"))]
    #[test]
    fn entenc_bswap64_and_bitstream_regression() {
        use crate::aom_dsp::entdec::{od_ec_dec_init, od_ec_decode_bool_q15};
        use crate::aom_dsp::entenc::{
            od_ec_enc_clear, od_ec_enc_done, od_ec_enc_init, od_ec_encode_bool_q15,
        };
        use crate::types::od_ec_dec;
        use crate::types::od_ec_enc;

        // 256 deterministic non-trivial symbols exercising both upper and lower
        // 32-bit halves of `od_ec_enc`'s 64-bit output register and `BSwap64`.
        let symbols: Vec<(c_int, u32)> = (0..256u32)
            .map(|i| {
                let bit =
                    (((i.wrapping_mul(1_103_515_245).wrapping_add(12345)) >> 16) & 1) as c_int;
                let prob = 4096 + ((i.wrapping_mul(97)) % 24576);
                (bit, prob)
            })
            .collect();

        // SAFETY: exercises `od_ec_enc` and `od_ec_dec` with valid stack structs
        // and owned encoder buffer freed via `od_ec_enc_clear`.
        unsafe {
            let mut enc: od_ec_enc = core::mem::zeroed();
            od_ec_enc_init(&raw mut enc, 128);
            for &(bit, prob) in &symbols {
                od_ec_encode_bool_q15(&raw mut enc, bit, prob);
            }
            let mut nbytes: u32 = 0;
            let buf = od_ec_enc_done(&raw mut enc, &raw mut nbytes);
            assert!(!buf.is_null());
            assert!(
                nbytes >= 16,
                "expected multi-word entropy stream, got {nbytes} bytes"
            );
            let encoded = core::slice::from_raw_parts(buf, nbytes as usize).to_vec();
            assert!(encoded.iter().any(|&b| b != 0));
            od_ec_enc_clear(&raw mut enc);

            let mut dec: od_ec_dec = core::mem::zeroed();
            od_ec_dec_init(&raw mut dec, encoded.as_ptr(), encoded.len() as u32);
            for (idx, &(expected_bit, prob)) in symbols.iter().enumerate() {
                let got = od_ec_decode_bool_q15(&raw mut dec, prob);
                assert_eq!(got, expected_bit, "entropy mismatch at symbol {idx}");
            }
        }
    }

    #[test]
    fn arg_parse_helpers_detect_llp64_overflows() {
        use crate::common::args_helper::{
            arg_parse_enum_helper, arg_parse_int_helper, arg_parse_list_helper,
            arg_parse_rational_helper, arg_parse_uint_helper,
        };
        use crate::types::{arg, arg_def, arg_enum_list};

        let make_arg = |val: &[u8]| arg {
            argv: core::ptr::null_mut(),
            name: b"opt\0".as_ptr().cast(),
            val: val.as_ptr().cast(),
            argv_step: 1,
            def: core::ptr::null(),
        };

        // SAFETY: passes valid NUL-terminated C strings and stack error buffers.
        unsafe {
            let mut err = [0 as core::ffi::c_char; 256];

            // Unsigned boundaries and overflows (LLP64 32-bit c_ulong hazard).
            let a = make_arg(b"4294967295\0");
            assert_eq!(
                arg_parse_uint_helper(&raw const a, err.as_mut_ptr()),
                u32::MAX
            );
            assert_eq!(err[0], 0);

            for bad in [
                b"4294967296\0".as_slice(),
                b"-1\0".as_slice(),
                b"18446744073709551616\0".as_slice(),
            ] {
                let a = make_arg(bad);
                assert_eq!(arg_parse_uint_helper(&raw const a, err.as_mut_ptr()), 0);
                assert_ne!(
                    err[0],
                    0,
                    "expected error for {:?}",
                    core::str::from_utf8(bad)
                );
            }

            // Signed boundaries and overflows.
            let a = make_arg(b"2147483647\0");
            assert_eq!(
                arg_parse_int_helper(&raw const a, err.as_mut_ptr()),
                i32::MAX
            );
            assert_eq!(err[0], 0);
            let a = make_arg(b"-2147483648\0");
            assert_eq!(
                arg_parse_int_helper(&raw const a, err.as_mut_ptr()),
                i32::MIN
            );
            assert_eq!(err[0], 0);

            for bad in [
                b"2147483648\0".as_slice(),
                b"-2147483649\0".as_slice(),
                b"9223372036854775808\0".as_slice(),
            ] {
                let a = make_arg(bad);
                assert_eq!(arg_parse_int_helper(&raw const a, err.as_mut_ptr()), 0);
                assert_ne!(
                    err[0],
                    0,
                    "expected error for {:?}",
                    core::str::from_utf8(bad)
                );
            }

            // Rational boundaries and overflows.
            let a = make_arg(b"2147483647/2147483647\0");
            let r = arg_parse_rational_helper(&raw const a, err.as_mut_ptr());
            assert_eq!((r.num, r.den), (i32::MAX, i32::MAX));
            assert_eq!(err[0], 0);

            for bad in [b"2147483648/1\0".as_slice(), b"1/2147483648\0".as_slice()] {
                let a = make_arg(bad);
                let _ = arg_parse_rational_helper(&raw const a, err.as_mut_ptr());
                assert_ne!(
                    err[0],
                    0,
                    "expected error for {:?}",
                    core::str::from_utf8(bad)
                );
            }

            // List boundaries and overflows.
            let mut list = [0 as c_int; 4];
            let a = make_arg(b"-2147483648,2147483647\0");
            assert_eq!(
                arg_parse_list_helper(&raw const a, list.as_mut_ptr(), 4, err.as_mut_ptr()),
                2
            );
            assert_eq!((list[0], list[1]), (i32::MIN, i32::MAX));
            assert_eq!(err[0], 0);

            let a = make_arg(b"1,2147483648\0");
            assert_eq!(
                arg_parse_list_helper(&raw const a, list.as_mut_ptr(), 4, err.as_mut_ptr()),
                0
            );
            assert_ne!(err[0], 0);

            // Enum boundaries and overflows (both LLP64 and 64-bit ERANGE clamping).
            let enums = [
                arg_enum_list {
                    name: b"max\0".as_ptr().cast(),
                    val: i32::MAX,
                },
                arg_enum_list {
                    name: core::ptr::null(),
                    val: 0,
                },
            ];
            let def = arg_def {
                short_name: core::ptr::null(),
                long_name: b"opt\0".as_ptr().cast(),
                has_val: 1,
                desc: core::ptr::null(),
                enums: enums.as_ptr(),
            };
            let make_enum_arg = |val: &[u8]| arg {
                def: &raw const def,
                ..make_arg(val)
            };
            let a = make_enum_arg(b"2147483647\0");
            assert_eq!(
                arg_parse_enum_helper(&raw const a, err.as_mut_ptr()),
                i32::MAX
            );
            assert_eq!(err[0], 0);
            let a = make_enum_arg(b"max\0");
            assert_eq!(
                arg_parse_enum_helper(&raw const a, err.as_mut_ptr()),
                i32::MAX
            );
            assert_eq!(err[0], 0);

            for bad in [
                b"2147483648\0".as_slice(),
                b"9223372036854775808\0".as_slice(),
                b"-9223372036854775809\0".as_slice(),
            ] {
                let a = make_enum_arg(bad);
                assert_eq!(arg_parse_enum_helper(&raw const a, err.as_mut_ptr()), 0);
                assert_ne!(
                    err[0],
                    0,
                    "expected error for {:?}",
                    core::str::from_utf8(bad)
                );
            }
        }
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn avx_worker_panic_wakes_sync_and_cleans_up() {
        use crate::aom_util::aom_thread::aom_get_worker_interface;
        use crate::types::AVxWorker;
        use std::sync::mpsc;
        use std::time::Duration;

        unsafe extern "C-unwind" fn panicking_hook(_: *mut c_void, _: *mut c_void) -> c_int {
            panic!("deliberate worker panic");
        }

        let (tx, rx) = mpsc::channel();
        let driver = std::thread::spawn(move || {
            // SAFETY: exercises worker panic recovery, wake-up of `sync`, rejection of
            // `reset` prior to cleanup, cleanup in `end`, and panic propagation without
            // deadlocking the owner.
            unsafe {
                let iface = &*aom_get_worker_interface();
                let mut worker: AVxWorker = core::mem::zeroed();
                (iface.init.unwrap())(&raw mut worker);
                assert_eq!((iface.reset.unwrap())(&raw mut worker), 1);
                worker.hook = Some(panicking_hook);
                (iface.launch.unwrap())(&raw mut worker);
                assert_eq!((iface.sync.unwrap())(&raw mut worker), 0);
                assert!(!worker.impl_.is_null());
                // Must reject reset until `end()` frees and joins `impl_`.
                assert_eq!((iface.reset.unwrap())(&raw mut worker), 0);
                assert!(!worker.impl_.is_null());

                let end_outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    (iface.end.unwrap())(&raw mut worker);
                }));
                let payload =
                    end_outcome.expect_err("expected end() to propagate the worker panic");
                let msg = payload
                    .downcast_ref::<&str>()
                    .copied()
                    .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
                    .unwrap_or("");
                assert!(
                    msg.contains("deliberate worker panic"),
                    "unexpected panic payload: {msg:?}"
                );
                assert!(
                    worker.impl_.is_null(),
                    "end() must clear impl_ before unwinding"
                );
                let _ = tx.send(());
            }
        });

        rx.recv_timeout(Duration::from_secs(5))
            .expect("worker panic deadlocked sync() or end()");
        driver.join().expect("driver thread assertions failed");
    }
}

/// Deterministic heap allocation fault injection for internal test harnesses
/// (`ferrisma-libavif-oracle` and AddressSanitizer sweeps). Compiled out in
/// default production builds.
#[cfg(any(libavif_rs_asan, feature = "fault-injection"))]
pub mod faults {
    use core::sync::atomic::{AtomicU64, Ordering::Relaxed};

    /// Calls remaining before the next failure, and interval between subsequent
    /// failures. `u64::MAX` disables fault injection.
    static NEXT: AtomicU64 = AtomicU64::new(u64::MAX);
    static PERIOD: AtomicU64 = AtomicU64::new(u64::MAX);

    /// Configures `aom_memalign` to fail on call index `calls` (0-based), and
    /// again every `period` calls thereafter. Pass `u64::MAX` to disable.
    pub fn fail_after(calls: u64, period: u64) {
        PERIOD.store(period, Relaxed);
        NEXT.store(calls, Relaxed);
    }

    pub(crate) fn fails() -> bool {
        NEXT.try_update(Relaxed, Relaxed, |next| match next {
            0 => Some(PERIOD.load(Relaxed)),
            u64::MAX => None,
            n => Some(n - 1),
        }) == Ok(0)
    }
}

#[cfg(not(any(libavif_rs_asan, feature = "fault-injection")))]
pub(crate) mod faults {
    #[inline(always)]
    pub(crate) fn fails() -> bool {
        false
    }
}

/// Functions of the C math library and of the C runtime that the `libc` crate
/// does not declare on every target. The port calls the library functions the
/// original calls, so results do not depend on a Rust reimplementation.
pub(crate) mod libm {
    use core::ffi::{c_char, c_void};

    extern "C" {
        pub(crate) fn sqrtf(x: f32) -> f32;
        pub(crate) fn ceil(x: f64) -> f64;
        pub(crate) fn cos(x: f64) -> f64;
        pub(crate) fn exp(x: f64) -> f64;
        pub(crate) fn expf(x: f32) -> f32;
        pub(crate) fn fabs(x: f64) -> f64;
        pub(crate) fn floor(x: f64) -> f64;
        pub(crate) fn fmax(x: f64, y: f64) -> f64;
        pub(crate) fn llabs(x: i64) -> i64;
        pub(crate) fn log(x: f64) -> f64;
        pub(crate) fn log10(x: f64) -> f64;
        pub(crate) fn log1p(x: f64) -> f64;
        pub(crate) fn log1pf(x: f32) -> f32;
        pub(crate) fn log2(x: f64) -> f64;
        pub(crate) fn lrint(x: f64) -> core::ffi::c_long;
        pub(crate) fn pow(x: f64, y: f64) -> f64;
        pub(crate) fn qsort(
            base: *mut c_void,
            count: usize,
            size: usize,
            compare: Option<unsafe extern "C-unwind" fn(*const c_void, *const c_void) -> i32>,
        );
        pub(crate) fn rint(x: f64) -> f64;
        pub(crate) fn round(x: f64) -> f64;
        pub(crate) fn roundf(x: f32) -> f32;
        pub(crate) fn sqrt(x: f64) -> f64;
        pub(crate) fn tanh(x: f64) -> f64;
        pub(crate) fn vsnprintf(
            buffer: *mut c_char,
            size: usize,
            format: *const c_char,
            arguments: core::ffi::VaList<'_>,
        ) -> i32;
    }
}
