//! Deterministic multi-threaded worker-creation/sync fault sweeps, allocation
//! overflow checks, and VMAF/tuning scenarios for `ferrisma-libaom` (issue #144).
//!
//! Per ADR 0057, `ferrisma-libaom` is compiled with `CONFIG_TUNE_VMAF=0` and
//! `CONFIG_MULTITHREAD=1` without native `libvmaf`. The VMAF tests below verify
//! upstream's `CONFIG_TUNE_VMAF=0` rejection paths and exercise every supported
//! tuning mode (`psnr`, `ssim`, `iq`, `ssimulacra2`) under multi-threaded tiled
//! configurations.

use std::ffi::CStr;
#[cfg(feature = "encode")]
use std::ffi::CString;
#[cfg(feature = "encode")]
use std::sync::Mutex;
#[cfg(feature = "encode")]
use std::sync::atomic::{AtomicIsize, AtomicUsize, Ordering};

#[cfg(feature = "encode")]
use aom::aom_util__aom_thread::{
    AVxWorker, AVxWorkerInterface, aom_get_worker_interface, aom_set_worker_interface,
};
use aom::raw::*;

/// Serializes tests that install a process-global `AVxWorkerInterface` hook.
#[cfg(feature = "encode")]
static WORKER_HOOK_LOCK: Mutex<()> = Mutex::new(());

#[cfg(feature = "encode")]
mod worker_fault_hook {
    use super::*;

    static mut ORIGINAL_INTERFACE: Option<AVxWorkerInterface> = None;
    static RESET_CALLS: AtomicUsize = AtomicUsize::new(0);
    static RESET_FAIL_AT: AtomicUsize = AtomicUsize::new(0);
    static RESET_FAILURES: AtomicUsize = AtomicUsize::new(0);
    static SYNC_CALLS: AtomicUsize = AtomicUsize::new(0);
    static SYNC_FAIL_AT: AtomicUsize = AtomicUsize::new(0);
    static SYNC_FAILURES: AtomicUsize = AtomicUsize::new(0);
    static LIVE_WORKERS: AtomicIsize = AtomicIsize::new(0);

    unsafe extern "C-unwind" fn hooked_init(worker: *mut AVxWorker) {
        // SAFETY: `ORIGINAL_INTERFACE` is installed before enabling the hook
        // and restored only after all codec contexts using it are destroyed.
        let orig = unsafe { ORIGINAL_INTERFACE.expect("original worker interface") };
        unsafe { (orig.init.expect("init"))(worker) };
    }

    unsafe extern "C-unwind" fn hooked_reset(worker: *mut AVxWorker) -> core::ffi::c_int {
        let orig = unsafe { ORIGINAL_INTERFACE.expect("original worker interface") };
        let was_inactive = unsafe { (*worker).impl_.is_null() };
        if was_inactive {
            let call = RESET_CALLS.fetch_add(1, Ordering::SeqCst) + 1;
            let fail_at = RESET_FAIL_AT.load(Ordering::SeqCst);
            if fail_at != 0 && call == fail_at {
                RESET_FAILURES.fetch_add(1, Ordering::SeqCst);
                return 0;
            }
        }
        let ok = unsafe { (orig.reset.expect("reset"))(worker) };
        if was_inactive && ok != 0 {
            LIVE_WORKERS.fetch_add(1, Ordering::SeqCst);
        }
        ok
    }

    unsafe extern "C-unwind" fn hooked_sync(worker: *mut AVxWorker) -> core::ffi::c_int {
        let orig = unsafe { ORIGINAL_INTERFACE.expect("original worker interface") };
        let call = SYNC_CALLS.fetch_add(1, Ordering::SeqCst) + 1;
        // Always complete the underlying sync first so the worker thread leaves
        // `AVX_WORKER_STATUS_WORKING` cleanly before teardown (`end()`).
        let ok = unsafe { (orig.sync.expect("sync"))(worker) };
        let fail_at = SYNC_FAIL_AT.load(Ordering::SeqCst);
        if fail_at != 0 && call == fail_at {
            SYNC_FAILURES.fetch_add(1, Ordering::SeqCst);
            unsafe {
                (*worker).had_error = 1;
            }
            return 0;
        }
        ok
    }

    unsafe extern "C-unwind" fn hooked_launch(worker: *mut AVxWorker) {
        let orig = unsafe { ORIGINAL_INTERFACE.expect("original worker interface") };
        unsafe { (orig.launch.expect("launch"))(worker) };
    }

    unsafe extern "C-unwind" fn hooked_execute(worker: *mut AVxWorker) {
        let orig = unsafe { ORIGINAL_INTERFACE.expect("original worker interface") };
        unsafe { (orig.execute.expect("execute"))(worker) };
    }

    unsafe extern "C-unwind" fn hooked_end(worker: *mut AVxWorker) {
        let orig = unsafe { ORIGINAL_INTERFACE.expect("original worker interface") };
        let was_active = unsafe { !(*worker).impl_.is_null() };
        unsafe { (orig.end.expect("end"))(worker) };
        if was_active {
            LIVE_WORKERS.fetch_sub(1, Ordering::SeqCst);
        }
    }

    pub struct WorkerFaultGuard<'a> {
        _lock: std::sync::MutexGuard<'a, ()>,
        original: AVxWorkerInterface,
    }

    impl<'a> WorkerFaultGuard<'a> {
        pub fn install(fail_reset_at: usize, fail_sync_at: usize) -> Self {
            let lock = WORKER_HOOK_LOCK
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            RESET_CALLS.store(0, Ordering::SeqCst);
            RESET_FAIL_AT.store(fail_reset_at, Ordering::SeqCst);
            RESET_FAILURES.store(0, Ordering::SeqCst);
            SYNC_CALLS.store(0, Ordering::SeqCst);
            SYNC_FAIL_AT.store(fail_sync_at, Ordering::SeqCst);
            SYNC_FAILURES.store(0, Ordering::SeqCst);
            LIVE_WORKERS.store(0, Ordering::SeqCst);

            // SAFETY: Protected by `WORKER_HOOK_LOCK`; `aom_get_worker_interface`
            // returns a pointer to the static worker interface struct.
            let original = unsafe { *aom_get_worker_interface() };
            unsafe {
                ORIGINAL_INTERFACE = Some(original);
                let wrapper = AVxWorkerInterface {
                    init: Some(hooked_init),
                    reset: Some(hooked_reset),
                    sync: Some(hooked_sync),
                    launch: Some(hooked_launch),
                    execute: Some(hooked_execute),
                    end: Some(hooked_end),
                };
                assert_eq!(aom_set_worker_interface(&raw const wrapper), 1);
            }
            Self {
                _lock: lock,
                original,
            }
        }

        pub fn reset_calls(&self) -> usize {
            RESET_CALLS.load(Ordering::SeqCst)
        }

        pub fn reset_failures(&self) -> usize {
            RESET_FAILURES.load(Ordering::SeqCst)
        }

        #[cfg(feature = "decode")]
        pub fn sync_calls(&self) -> usize {
            SYNC_CALLS.load(Ordering::SeqCst)
        }

        #[cfg(feature = "decode")]
        pub fn sync_failures(&self) -> usize {
            SYNC_FAILURES.load(Ordering::SeqCst)
        }

        pub fn live_workers(&self) -> isize {
            LIVE_WORKERS.load(Ordering::SeqCst)
        }
    }

    impl Drop for WorkerFaultGuard<'_> {
        fn drop(&mut self) {
            // SAFETY: Restores the saved default `AVxWorkerInterface` while
            // still holding `WORKER_HOOK_LOCK`.
            unsafe {
                assert_eq!(aom_set_worker_interface(&raw const self.original), 1);
                ORIGINAL_INTERFACE = None;
            }
        }
    }
}

#[cfg(feature = "encode")]
fn fill_i420_pattern(width: usize, height: usize, frame_index: usize) -> Vec<u8> {
    let y_size = width * height;
    let uv_size = (width / 2) * (height / 2);
    let mut buf = vec![0u8; y_size + 2 * uv_size];
    for (i, byte) in buf.iter_mut().enumerate() {
        *byte = (i.wrapping_mul(97) + i / 31 + frame_index.wrapping_mul(53)) as u8;
    }
    buf
}

#[cfg(feature = "encode")]
struct EncodeRunOutcome {
    init: aom_codec_err_t,
    control: aom_codec_err_t,
    encode: aom_codec_err_t,
    destroy: aom_codec_err_t,
    bitstream: Vec<u8>,
}

#[cfg(feature = "encode")]
fn run_mt_tiled_encode(
    usage: core::ffi::c_uint,
    threads: core::ffi::c_uint,
    frames: usize,
    tuning: Option<aom_tune_metric>,
) -> EncodeRunOutcome {
    // SAFETY: All libaom contexts and images follow the header contract and are
    // destroyed before returning.
    unsafe {
        let iface = aom_codec_av1_cx();
        let mut cfg: aom_codec_enc_cfg_t = core::mem::zeroed();
        assert_eq!(
            aom_codec_enc_config_default(iface, &raw mut cfg, usage),
            AOM_CODEC_OK
        );
        cfg.g_w = 128;
        cfg.g_h = 128;
        cfg.g_threads = threads;
        cfg.g_lag_in_frames = 0;
        cfg.rc_end_usage = AOM_Q;

        let mut ctx: aom_codec_ctx_t = core::mem::zeroed();
        let init =
            aom_codec_enc_init_ver(&raw mut ctx, iface, &raw const cfg, 0, AOM_ENCODER_ABI_VERSION);
        let mut control = AOM_CODEC_OK;
        let mut encode = AOM_CODEC_OK;
        let mut bitstream = Vec::new();

        if init == AOM_CODEC_OK {
            control = aom_codec_control(&raw mut ctx, AOME_SET_CPUUSED as core::ffi::c_int, 8i32);
            if control == AOM_CODEC_OK {
                control = aom_codec_control(
                    &raw mut ctx,
                    AV1E_SET_SUPERBLOCK_SIZE as core::ffi::c_int,
                    AOM_SUPERBLOCK_SIZE_64X64,
                );
            }
            if control == AOM_CODEC_OK {
                control = aom_codec_control(
                    &raw mut ctx,
                    AV1E_SET_TILE_COLUMNS as core::ffi::c_int,
                    1u32,
                );
            }
            if control == AOM_CODEC_OK {
                control = aom_codec_control(
                    &raw mut ctx,
                    AV1E_SET_TILE_ROWS as core::ffi::c_int,
                    1u32,
                );
            }
            if control == AOM_CODEC_OK {
                control = aom_codec_control(
                    &raw mut ctx,
                    AV1E_SET_ROW_MT as core::ffi::c_int,
                    1u32,
                );
            }
            if control == AOM_CODEC_OK {
                if let Some(metric) = tuning {
                    control = aom_codec_control(
                        &raw mut ctx,
                        AOME_SET_TUNING as core::ffi::c_int,
                        metric,
                    );
                }
            }

            if control == AOM_CODEC_OK {
                for frame_idx in 0..frames {
                    let mut samples = fill_i420_pattern(128, 128, frame_idx);
                    let mut image: aom_image_t = core::mem::zeroed();
                    let wrapped = aom_img_wrap(
                        &raw mut image,
                        AOM_IMG_FMT_I420,
                        128,
                        128,
                        1,
                        samples.as_mut_ptr(),
                    );
                    assert!(!wrapped.is_null());
                    encode = aom_codec_encode(
                        &raw mut ctx,
                        &raw const image,
                        frame_idx as aom_codec_pts_t,
                        1,
                        0,
                    );
                    aom_img_free(&raw mut image);
                    if encode != AOM_CODEC_OK {
                        break;
                    }
                    let mut iter: aom_codec_iter_t = core::ptr::null();
                    loop {
                        let pkt = aom_codec_get_cx_data(&raw mut ctx, &raw mut iter);
                        if pkt.is_null() {
                            break;
                        }
                        if (*pkt).kind == AOM_CODEC_CX_FRAME_PKT {
                            let bytes = core::slice::from_raw_parts(
                                (*pkt).data.frame.buf.cast::<u8>(),
                                (*pkt).data.frame.sz,
                            );
                            bitstream.extend_from_slice(bytes);
                        }
                    }
                }
                if encode == AOM_CODEC_OK {
                    encode = aom_codec_encode(&raw mut ctx, core::ptr::null(), -1, 0, 0);
                    let mut iter: aom_codec_iter_t = core::ptr::null();
                    loop {
                        let pkt = aom_codec_get_cx_data(&raw mut ctx, &raw mut iter);
                        if pkt.is_null() {
                            break;
                        }
                        if (*pkt).kind == AOM_CODEC_CX_FRAME_PKT {
                            let bytes = core::slice::from_raw_parts(
                                (*pkt).data.frame.buf.cast::<u8>(),
                                (*pkt).data.frame.sz,
                            );
                            bitstream.extend_from_slice(bytes);
                        }
                    }
                }
            }
        }

        let destroy = if init == AOM_CODEC_OK {
            aom_codec_destroy(&raw mut ctx)
        } else {
            AOM_CODEC_OK
        };

        EncodeRunOutcome {
            init,
            control,
            encode,
            destroy,
            bitstream,
        }
    }
}

#[cfg(all(feature = "encode", feature = "decode"))]
struct DecodeRunOutcome {
    init: aom_codec_err_t,
    control: aom_codec_err_t,
    decode: aom_codec_err_t,
    destroy: aom_codec_err_t,
    decoded_dims: Option<(u32, u32)>,
}

#[cfg(all(feature = "encode", feature = "decode"))]
fn run_mt_tiled_decode(bitstream: &[u8], threads: core::ffi::c_uint) -> DecodeRunOutcome {
    // SAFETY: Decoder config and context follow the libaom header contract and
    // are destroyed before return.
    unsafe {
        let iface = aom_codec_av1_dx();
        let mut cfg: aom_codec_dec_cfg_t = core::mem::zeroed();
        cfg.threads = threads;
        cfg.allow_lowbitdepth = 1;

        let mut ctx: aom_codec_ctx_t = core::mem::zeroed();
        let init =
            aom_codec_dec_init_ver(&raw mut ctx, iface, &raw const cfg, 0, AOM_DECODER_ABI_VERSION);
        let mut control = AOM_CODEC_OK;
        let mut decode = AOM_CODEC_OK;
        let mut decoded_dims = None;

        if init == AOM_CODEC_OK {
            control = aom_codec_control(
                &raw mut ctx,
                aom::av1__av1_dx_iface::AV1D_SET_ROW_MT as core::ffi::c_int,
                1u32,
            );
            if control == AOM_CODEC_OK {
                decode = aom_codec_decode(
                    &raw mut ctx,
                    bitstream.as_ptr(),
                    bitstream.len(),
                    core::ptr::null_mut(),
                );
                if decode == AOM_CODEC_OK {
                    let mut iter: aom_codec_iter_t = core::ptr::null();
                    let frame = aom_codec_get_frame(&raw mut ctx, &raw mut iter);
                    if !frame.is_null() {
                        decoded_dims = Some(((*frame).d_w, (*frame).d_h));
                    }
                }
            }
        }

        let destroy = if init == AOM_CODEC_OK {
            aom_codec_destroy(&raw mut ctx)
        } else {
            AOM_CODEC_OK
        };

        DecodeRunOutcome {
            init,
            control,
            decode,
            destroy,
            decoded_dims,
        }
    }
}

#[cfg(feature = "encode")]
#[test]
fn mt_encoder_worker_creation_fault_sweep() {
    use worker_fault_hook::WorkerFaultGuard;

    let baseline_calls = {
        let guard = WorkerFaultGuard::install(0, 0);
        let outcome = run_mt_tiled_encode(AOM_USAGE_ALL_INTRA, 4, 1, None);
        assert_eq!(outcome.init, AOM_CODEC_OK);
        assert_eq!(outcome.control, AOM_CODEC_OK);
        assert_eq!(outcome.encode, AOM_CODEC_OK);
        assert_eq!(outcome.destroy, AOM_CODEC_OK);
        assert!(!outcome.bitstream.is_empty());
        assert_eq!(guard.live_workers(), 0, "baseline leaked workers");
        assert!(
            guard.reset_calls() >= 3,
            "expected at least 3 worker creation calls for 4 threads, got {}",
            guard.reset_calls()
        );
        guard.reset_calls()
    };

    for fail_index in 1..=baseline_calls {
        let guard = WorkerFaultGuard::install(fail_index, 0);
        let outcome = run_mt_tiled_encode(AOM_USAGE_ALL_INTRA, 4, 1, None);
        assert_eq!(
            guard.reset_failures(),
            1,
            "expected exactly 1 worker creation failure at index {fail_index}"
        );
        assert_ne!(
            (outcome.init, outcome.encode),
            (AOM_CODEC_OK, AOM_CODEC_OK),
            "expected codec error when worker creation fails at index {fail_index}"
        );
        assert_eq!(outcome.destroy, AOM_CODEC_OK);
        assert_eq!(
            guard.live_workers(),
            0,
            "worker creation failure at index {fail_index} leaked live workers"
        );
    }
}

#[cfg(feature = "encode")]
#[test]
fn mt_inter_encoder_worker_creation_fault_sweep() {
    use worker_fault_hook::WorkerFaultGuard;

    let baseline_calls = {
        let guard = WorkerFaultGuard::install(0, 0);
        let outcome = run_mt_tiled_encode(AOM_USAGE_REALTIME, 4, 2, None);
        assert_eq!(outcome.init, AOM_CODEC_OK);
        assert_eq!(outcome.control, AOM_CODEC_OK);
        assert_eq!(outcome.encode, AOM_CODEC_OK);
        assert_eq!(outcome.destroy, AOM_CODEC_OK);
        assert!(!outcome.bitstream.is_empty());
        assert_eq!(guard.live_workers(), 0);
        assert!(guard.reset_calls() >= 3);
        guard.reset_calls()
    };

    for fail_index in 1..=baseline_calls {
        let guard = WorkerFaultGuard::install(fail_index, 0);
        let outcome = run_mt_tiled_encode(AOM_USAGE_REALTIME, 4, 2, None);
        assert_eq!(guard.reset_failures(), 1);
        assert_ne!((outcome.init, outcome.encode), (AOM_CODEC_OK, AOM_CODEC_OK));
        assert_eq!(outcome.destroy, AOM_CODEC_OK);
        assert_eq!(
            guard.live_workers(),
            0,
            "inter encoder worker creation failure at index {fail_index} leaked live workers"
        );
    }
}

#[cfg(all(feature = "encode", feature = "decode"))]
#[test]
fn mt_decoder_worker_creation_fault_sweep() {
    use worker_fault_hook::WorkerFaultGuard;

    let encoded = {
        let _lock = WORKER_HOOK_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        run_mt_tiled_encode(AOM_USAGE_ALL_INTRA, 1, 1, None)
    };
    assert_eq!(encoded.init, AOM_CODEC_OK);
    assert_eq!(encoded.encode, AOM_CODEC_OK);
    assert!(!encoded.bitstream.is_empty());

    let baseline_calls = {
        let guard = WorkerFaultGuard::install(0, 0);
        let outcome = run_mt_tiled_decode(&encoded.bitstream, 4);
        assert_eq!(outcome.init, AOM_CODEC_OK);
        assert_eq!(outcome.control, AOM_CODEC_OK);
        assert_eq!(outcome.decode, AOM_CODEC_OK);
        assert_eq!(outcome.destroy, AOM_CODEC_OK);
        assert_eq!(outcome.decoded_dims, Some((128, 128)));
        assert_eq!(guard.live_workers(), 0);
        assert!(
            guard.reset_calls() >= 3,
            "expected at least 3 decoder worker creations, got {}",
            guard.reset_calls()
        );
        guard.reset_calls()
    };

    for fail_index in 1..=baseline_calls {
        let guard = WorkerFaultGuard::install(fail_index, 0);
        let outcome = run_mt_tiled_decode(&encoded.bitstream, 4);
        assert_eq!(guard.reset_failures(), 1);
        assert_ne!((outcome.init, outcome.decode), (AOM_CODEC_OK, AOM_CODEC_OK));
        assert_eq!(outcome.destroy, AOM_CODEC_OK);
        assert_eq!(
            guard.live_workers(),
            0,
            "decoder worker creation failure at index {fail_index} leaked live workers"
        );
    }
}

#[cfg(all(feature = "encode", feature = "decode"))]
#[test]
fn mt_encoder_and_decoder_worker_sync_fault_sweep() {
    use worker_fault_hook::WorkerFaultGuard;

    // 1. Multi-threaded 2x2-tiled encoder sync fault sweep.
    let enc_sync_calls = {
        let guard = WorkerFaultGuard::install(0, 0);
        let outcome = run_mt_tiled_encode(AOM_USAGE_ALL_INTRA, 4, 1, None);
        assert_eq!(outcome.encode, AOM_CODEC_OK);
        assert_eq!(guard.live_workers(), 0);
        assert!(guard.sync_calls() > 0, "expected encoder worker sync calls");
        guard.sync_calls()
    };

    for fail_index in 1..=enc_sync_calls {
        let guard = WorkerFaultGuard::install(0, fail_index);
        let outcome = run_mt_tiled_encode(AOM_USAGE_ALL_INTRA, 4, 1, None);
        assert_eq!(
            guard.sync_failures(),
            1,
            "expected 1 encoder sync failure at index {fail_index}"
        );
        assert_eq!(outcome.destroy, AOM_CODEC_OK);
        assert_eq!(
            guard.live_workers(),
            0,
            "encoder sync fault at index {fail_index} leaked workers"
        );
    }

    // 2. Multi-threaded 2x2-tiled decoder sync fault sweep.
    let encoded = {
        let _lock = WORKER_HOOK_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        run_mt_tiled_encode(AOM_USAGE_ALL_INTRA, 1, 1, None)
    };
    assert_eq!(encoded.encode, AOM_CODEC_OK);

    let dec_sync_calls = {
        let guard = WorkerFaultGuard::install(0, 0);
        let outcome = run_mt_tiled_decode(&encoded.bitstream, 4);
        assert_eq!(outcome.decode, AOM_CODEC_OK);
        assert_eq!(guard.live_workers(), 0);
        assert!(guard.sync_calls() > 0, "expected decoder worker sync calls");
        guard.sync_calls()
    };

    for fail_index in 1..=dec_sync_calls {
        let guard = WorkerFaultGuard::install(0, fail_index);
        let outcome = run_mt_tiled_decode(&encoded.bitstream, 4);
        assert_eq!(
            guard.sync_failures(),
            1,
            "expected 1 decoder sync failure at index {fail_index}"
        );
        assert_eq!(outcome.destroy, AOM_CODEC_OK);
        assert_eq!(
            guard.live_workers(),
            0,
            "decoder sync fault at index {fail_index} leaked workers"
        );
    }
}

#[cfg(feature = "encode")]
#[test]
fn mt_perceptual_tuning_worker_creation_fault_sweep() {
    use worker_fault_hook::WorkerFaultGuard;

    for tuning in [AOM_TUNE_IQ, AOM_TUNE_SSIMULACRA2] {
        let baseline_calls = {
            let guard = WorkerFaultGuard::install(0, 0);
            let outcome = run_mt_tiled_encode(AOM_USAGE_ALL_INTRA, 4, 1, Some(tuning));
            assert_eq!(outcome.init, AOM_CODEC_OK);
            assert_eq!(outcome.control, AOM_CODEC_OK);
            assert_eq!(outcome.encode, AOM_CODEC_OK);
            assert_eq!(outcome.destroy, AOM_CODEC_OK);
            assert_eq!(guard.live_workers(), 0);
            assert!(guard.reset_calls() >= 3);
            guard.reset_calls()
        };

        for fail_index in 1..=baseline_calls {
            let guard = WorkerFaultGuard::install(fail_index, 0);
            let outcome = run_mt_tiled_encode(AOM_USAGE_ALL_INTRA, 4, 1, Some(tuning));
            assert_eq!(guard.reset_failures(), 1);
            assert_ne!((outcome.init, outcome.encode), (AOM_CODEC_OK, AOM_CODEC_OK));
            assert_eq!(outcome.destroy, AOM_CODEC_OK);
            assert_eq!(guard.live_workers(), 0);
        }
    }
}

#[test]
fn allocation_overflow_paths_fail_cleanly_without_panicking() {
    // SAFETY: Passing oversized dimensions to `aom_img_alloc` and
    // `aom_img_alloc_with_border` tests upstream's overflow guards; null return
    // is expected and checked.
    unsafe {
        let huge = aom_img_alloc(
            core::ptr::null_mut(),
            AOM_IMG_FMT_I420,
            u32::MAX,
            u32::MAX,
            16,
        );
        assert!(huge.is_null(), "expected overflow rejection in aom_img_alloc");

        let huge_border = aom_img_alloc_with_border(
            core::ptr::null_mut(),
            AOM_IMG_FMT_I42016,
            1 << 20,
            1 << 20,
            32,
            32,
            128,
        );
        assert!(
            huge_border.is_null(),
            "expected overflow rejection in aom_img_alloc_with_border"
        );
    }
}

#[test]
fn build_config_reflects_multithread_enabled_and_vmaf_disabled() {
    // SAFETY: `aom_codec_build_config` returns a static NUL-terminated string.
    let build_config = unsafe {
        CStr::from_ptr(aom_codec_build_config())
            .to_str()
            .expect("UTF-8 build config")
    };
    assert!(
        build_config.contains("CONFIG_TUNE_VMAF=0"),
        "ADR 0057 requires CONFIG_TUNE_VMAF=0, got: {build_config}"
    );
    assert!(
        !build_config.contains("CONFIG_MULTITHREAD=0"),
        "expected multithreading enabled (not disabled), got: {build_config}"
    );
}

#[cfg(feature = "encode")]
#[test]
fn vmaf_disabled_tuning_and_model_path_rejection_scenarios() {
    let _lock = WORKER_HOOK_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    // SAFETY: All encoder contexts are initialized, controlled, inspected, and
    // destroyed strictly according to libaom's C API contract.
    unsafe {
        let iface = aom_codec_av1_cx();
        let mut cfg: aom_codec_enc_cfg_t = core::mem::zeroed();
        assert_eq!(
            aom_codec_enc_config_default(iface, &raw mut cfg, AOM_USAGE_ALL_INTRA),
            AOM_CODEC_OK
        );
        cfg.g_w = 64;
        cfg.g_h = 64;
        cfg.g_threads = 2;
        cfg.g_lag_in_frames = 0;

        let mut ctx: aom_codec_ctx_t = core::mem::zeroed();
        assert_eq!(
            aom_codec_enc_init_ver(&raw mut ctx, iface, &raw const cfg, 0, AOM_ENCODER_ABI_VERSION),
            AOM_CODEC_OK
        );

        // Every VMAF tuning enum value gated by CONFIG_TUNE_VMAF must fail with
        // AOM_CODEC_INVALID_PARAM and upstream's exact CMake hint detail.
        let vmaf_modes = [
            (AOM_TUNE_VMAF_WITH_PREPROCESSING, "vmaf_with_preprocessing"),
            (
                AOM_TUNE_VMAF_WITHOUT_PREPROCESSING,
                "vmaf_without_preprocessing",
            ),
            (AOM_TUNE_VMAF_MAX_GAIN, "vmaf"),
            (AOM_TUNE_VMAF_NEG_MAX_GAIN, "vmaf_neg"),
        ];

        for (metric, option_name) in vmaf_modes {
            let ctrl_err = aom_codec_control(
                &raw mut ctx,
                AOME_SET_TUNING as core::ffi::c_int,
                metric,
            );
            assert_eq!(
                ctrl_err, AOM_CODEC_INVALID_PARAM,
                "expected AOM_CODEC_INVALID_PARAM for control metric {metric}"
            );
            let detail_ptr = aom_codec_error_detail(&raw const ctx);
            assert!(!detail_ptr.is_null());
            let detail = CStr::from_ptr(detail_ptr).to_str().unwrap();
            assert!(
                detail.contains("CONFIG_TUNE_VMAF=1"),
                "expected CONFIG_TUNE_VMAF=1 guidance for {option_name}, got: {detail:?}"
            );

            let opt_key = CString::new("tune").unwrap();
            let opt_val = CString::new(option_name).unwrap();
            let opt_err = aom_codec_set_option(&raw mut ctx, opt_key.as_ptr(), opt_val.as_ptr());
            assert_eq!(
                opt_err, AOM_CODEC_INVALID_PARAM,
                "expected AOM_CODEC_INVALID_PARAM for option tune={option_name}"
            );
            let opt_detail = CStr::from_ptr(aom_codec_error_detail(&raw const ctx))
                .to_str()
                .unwrap();
            assert!(
                opt_detail.contains("CONFIG_TUNE_VMAF=1"),
                "expected CONFIG_TUNE_VMAF=1 guidance for option tune={option_name}, got: {opt_detail:?}"
            );
        }

        // Butteraugli is similarly disabled (`CONFIG_TUNE_BUTTERAUGLI=0`).
        assert_eq!(
            aom_codec_control(
                &raw mut ctx,
                AOME_SET_TUNING as core::ffi::c_int,
                AOM_TUNE_BUTTERAUGLI,
            ),
            AOM_CODEC_INVALID_PARAM
        );
        let butter_detail = CStr::from_ptr(aom_codec_error_detail(&raw const ctx))
            .to_str()
            .unwrap();
        assert!(
            butter_detail.contains("CONFIG_TUNE_BUTTERAUGLI=1"),
            "expected CONFIG_TUNE_BUTTERAUGLI=1 guidance, got: {butter_detail:?}"
        );

        // `vmaf-model-path` is an unknown option under `CONFIG_TUNE_VMAF=0`
        // regardless of the supplied path or model variant.
        let model_key = CString::new("vmaf-model-path").unwrap();
        for model_path in [
            "/usr/local/share/model/vmaf_v0.6.1.json",
            "/usr/local/share/model/vmaf_float_v0.6.1.json",
            "/nonexistent/vmaf_model.json",
            "",
        ] {
            let val = CString::new(model_path).unwrap();
            let err = aom_codec_set_option(&raw mut ctx, model_key.as_ptr(), val.as_ptr());
            assert_eq!(
                err, AOM_CODEC_INVALID_PARAM,
                "expected AOM_CODEC_INVALID_PARAM for vmaf-model-path={model_path:?}"
            );
        }

        // Unknown tune names and out-of-range numeric tuning IDs fail cleanly.
        let tune_key = CString::new("tune").unwrap();
        let bad_tune = CString::new("vmaf_nonexistent_model").unwrap();
        assert_eq!(
            aom_codec_set_option(&raw mut ctx, tune_key.as_ptr(), bad_tune.as_ptr()),
            AOM_CODEC_INVALID_PARAM
        );
        assert_eq!(
            aom_codec_control(&raw mut ctx, AOME_SET_TUNING as core::ffi::c_int, 99u32),
            AOM_CODEC_INVALID_PARAM
        );

        // `AOM_TUNE_VMAF_SALIENCY_MAP` passes upstream's `validate_config`
        // range check even with `CONFIG_SALIENCY_MAP=0` and must not crash.
        let saliency_val = CString::new("vmaf_saliency_map").unwrap();
        assert_eq!(
            aom_codec_set_option(&raw mut ctx, tune_key.as_ptr(), saliency_val.as_ptr()),
            AOM_CODEC_OK
        );

        // Context remains healthy and destroys cleanly after all rejected calls.
        assert_eq!(aom_codec_destroy(&raw mut ctx), AOM_CODEC_OK);
    }
}

#[cfg(all(feature = "encode", feature = "decode"))]
#[test]
fn supported_tuning_modes_multithreaded_roundtrip() {
    let _lock = WORKER_HOOK_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let modes = [
        (AOM_TUNE_PSNR, "psnr"),
        (AOM_TUNE_SSIM, "ssim"),
        (AOM_TUNE_IQ, "iq"),
        (AOM_TUNE_SSIMULACRA2, "ssimulacra2"),
    ];

    for (metric, option_name) in modes {
        // 1. Control-API path with multi-threaded 2x2 tiles + row-mt.
        let encoded = run_mt_tiled_encode(AOM_USAGE_ALL_INTRA, 4, 1, Some(metric));
        assert_eq!(encoded.init, AOM_CODEC_OK, "init failed for {option_name}");
        assert_eq!(
            encoded.control, AOM_CODEC_OK,
            "control failed for {option_name}"
        );
        assert_eq!(
            encoded.encode, AOM_CODEC_OK,
            "encode failed for {option_name}"
        );
        assert_eq!(
            encoded.destroy, AOM_CODEC_OK,
            "destroy failed for {option_name}"
        );
        assert!(
            !encoded.bitstream.is_empty(),
            "empty bitstream for {option_name}"
        );

        let decoded = run_mt_tiled_decode(&encoded.bitstream, 4);
        assert_eq!(decoded.init, AOM_CODEC_OK);
        assert_eq!(decoded.control, AOM_CODEC_OK);
        assert_eq!(decoded.decode, AOM_CODEC_OK);
        assert_eq!(decoded.destroy, AOM_CODEC_OK);
        assert_eq!(
            decoded.decoded_dims,
            Some((128, 128)),
            "decoded dimensions mismatch for {option_name}"
        );

        // 2. String-option (`aom_codec_set_option("tune", ...)`) path.
        // SAFETY: Valid encoder context initialized and destroyed per contract.
        unsafe {
            let iface = aom_codec_av1_cx();
            let mut cfg: aom_codec_enc_cfg_t = core::mem::zeroed();
            assert_eq!(
                aom_codec_enc_config_default(iface, &raw mut cfg, AOM_USAGE_ALL_INTRA),
                AOM_CODEC_OK
            );
            cfg.g_w = 64;
            cfg.g_h = 64;
            cfg.g_threads = 2;
            cfg.g_lag_in_frames = 0;

            let mut ctx: aom_codec_ctx_t = core::mem::zeroed();
            assert_eq!(
                aom_codec_enc_init_ver(
                    &raw mut ctx,
                    iface,
                    &raw const cfg,
                    0,
                    AOM_ENCODER_ABI_VERSION,
                ),
                AOM_CODEC_OK
            );
            let key = CString::new("tune").unwrap();
            let val = CString::new(option_name).unwrap();
            assert_eq!(
                aom_codec_set_option(&raw mut ctx, key.as_ptr(), val.as_ptr()),
                AOM_CODEC_OK,
                "aom_codec_set_option(tune={option_name}) failed"
            );
            assert_eq!(aom_codec_destroy(&raw mut ctx), AOM_CODEC_OK);
        }
    }
}
