//! The `VP8GetCPUInfo` data symbol of the C ABI (ADR 0004, data symbols):
//! this test writes the exported pointer as a C program does, and checks
//! that the library's selection (`webp::dsp::cpu::features()`) follows it at
//! the next call of an exported function, and not before. One test, in a test
//! binary of its own, because the pointer and the selection are process-wide.

use core::ffi::{c_int, c_void};
use std::sync::atomic::{AtomicPtr, AtomicUsize, Ordering};

use webp::dsp::cpu::{CPUFeature, Features, features};
use webp_abi::decode::webp_get_decoder_version;

unsafe extern "C" {
    // upstream: src/dsp/cpu.h VP8GetCPUInfo
    /// The exported pointer, declared as a C file declares it (`extern
    /// VP8CPUInfo VP8GetCPUInfo;`); the crate keeps its Rust name private.
    #[link_name = "VP8GetCPUInfo"]
    static VP8_GET_CPU_INFO: AtomicPtr<c_void>;
}

static QUERY_CALLS: AtomicUsize = AtomicUsize::new(0);

extern "C" fn no_feature(_: CPUFeature) -> c_int {
    QUERY_CALLS.fetch_add(1, Ordering::Relaxed);
    0
}

extern "C" fn every_feature(_: CPUFeature) -> c_int {
    1
}

/// Stores `query` in the pointer, as the C assignment `VP8GetCPUInfo = query`.
fn assign(query: *mut c_void) {
    // SAFETY: the symbol is the pointer-sized static that the crate exports;
    // the values stored are `NULL`, its initial value and the two functions
    // above, which have the `VP8CPUInfo` signature and live as long as the
    // process.
    unsafe { VP8_GET_CPU_INFO.store(query, Ordering::Release) };
}

/// Any exported function: each brings the library's selection in line with
/// the pointer first.
fn call_the_library() {
    assert_eq!(webp_get_decoder_version(), 0x0001_0600);
}

#[test]
fn the_library_follows_the_pointer_at_the_next_call() {
    // SAFETY: as in `assign`; a load of the same static.
    let initial = unsafe { VP8_GET_CPU_INFO.load(Ordering::Acquire) };
    assert_eq!(
        !initial.is_null(),
        cfg!(any(
            target_arch = "x86",
            target_arch = "x86_64",
            all(feature = "simd", target_arch = "aarch64")
        )),
        "the pointer of the configuration: the translation's query, or NULL"
    );
    call_the_library();
    let detected = features();
    let off = Features {
        neon: detected.neon,
        ..Features::default()
    };

    // -noasm: the tools store NULL. Nothing changes until the next call.
    assign(core::ptr::null_mut());
    assert_eq!(features(), detected);
    call_the_library();
    assert_eq!(features(), off);

    // A function that C stores is called when the record is recomputed.
    assign(no_feature as *mut c_void);
    call_the_library();
    assert_eq!(features(), off);
    assert!(QUERY_CALLS.load(Ordering::Relaxed) > 0);

    // It can only restrict the selection: a function that claims every
    // feature selects what the translation's own query reports.
    assign(every_feature as *mut c_void);
    call_the_library();
    assert_eq!(features(), detected);

    // Back to the query of the configuration.
    assign(core::ptr::null_mut());
    call_the_library();
    assert_eq!(features(), off);
    assign(initial);
    call_the_library();
    assert_eq!(features(), detected);
}
