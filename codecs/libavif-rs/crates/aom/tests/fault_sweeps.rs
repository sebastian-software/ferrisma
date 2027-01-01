//! Deterministic multi-threaded worker-creation/sync fault sweeps, allocation
//! overflow checks, and VMAF/tuning scenarios for `ferrisma-libaom` (issue #144).
//!
//! Per ADR 0057, `ferrisma-libaom` is compiled with `CONFIG_TUNE_VMAF=0` and
//! `CONFIG_MULTITHREAD=1` without native `libvmaf`. The VMAF tests below verify
//! upstream's `CONFIG_TUNE_VMAF=0` rejection paths and exercise every supported
//! tuning mode (`psnr`, `ssim`, `iq`, `ssimulacra2`) under multi-threaded tiled
//! configurations.

#[cfg(feature = "encode")]
use std::sync::atomic::{AtomicIsize, AtomicUsize, Ordering};
#[cfg(feature = "encode")]
use std::sync::Mutex;

#[cfg(feature = "encode")]
use aom::aom_util::aom_thread::{aom_get_worker_interface, aom_set_worker_interface};
#[cfg(feature = "encode")]
use aom::types::{AVxWorker, AVxWorkerInterface};
#[cfg(all(feature = "encode", feature = "decode"))]
use aom::{DecodeConfig, Decoder, DecoderControl};
#[cfg(feature = "encode")]
use aom::{
    EncodeConfig, EncodeFlags, Encoder, EncoderControl, ErrorCode, Frame, Packet, PixelFormat,
    RateControlMode, SuperblockSize, TuneMetric, Usage,
};
use aom::BUILD_CONFIG;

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
fn fill_i420_pattern(width: usize, height: usize, frame_index: usize) -> [Vec<u8>; 3] {
    let y_size = width * height;
    let uv_size = (width / 2) * (height / 2);
    let mut y = vec![0u8; y_size];
    let mut u = vec![0u8; uv_size];
    let mut v = vec![0u8; uv_size];
    for (i, byte) in y.iter_mut().chain(&mut u).chain(&mut v).enumerate() {
        *byte = (i.wrapping_mul(97) + i / 31 + frame_index.wrapping_mul(53)) as u8;
    }
    [y, u, v]
}

#[cfg(feature = "encode")]
struct EncodeRunOutcome {
    init_ok: bool,
    control_ok: bool,
    encode_ok: bool,
    bitstream: Vec<u8>,
}

#[cfg(feature = "encode")]
fn run_mt_tiled_encode(
    usage: Usage,
    threads: u32,
    frames: usize,
    tuning: Option<TuneMetric>,
) -> EncodeRunOutcome {
    let mut cfg = EncodeConfig::default_for(usage).unwrap();
    cfg.set_size(128, 128)
        .set_threads(threads)
        .set_lag_in_frames(0)
        .set_end_usage(RateControlMode::Q);

    let Ok(mut encoder) = Encoder::open(&cfg) else {
        return EncodeRunOutcome {
            init_ok: false,
            control_ok: true,
            encode_ok: true,
            bitstream: Vec::new(),
        };
    };

    let controls = [
        Some(EncoderControl::CpuUsed(8)),
        Some(EncoderControl::SuperblockSize(SuperblockSize::Size64x64)),
        Some(EncoderControl::TileColumns(1)),
        Some(EncoderControl::TileRows(1)),
        Some(EncoderControl::RowMt(true)),
        tuning.map(EncoderControl::Tuning),
    ];
    for ctrl in controls.into_iter().flatten() {
        if encoder.set_control(ctrl).is_err() {
            return EncodeRunOutcome {
                init_ok: true,
                control_ok: false,
                encode_ok: true,
                bitstream: Vec::new(),
            };
        }
    }

    let mut bitstream = Vec::new();
    let mut encode_ok = true;
    for frame_idx in 0..frames {
        let [y, u, v] = fill_i420_pattern(128, 128, frame_idx);
        let frame =
            Frame::from_u8(128, 128, PixelFormat::I420, [&y, &u, &v], [128, 64, 64]).unwrap();
        match encoder.encode(&frame, frame_idx as i64, 1, EncodeFlags::NONE) {
            Ok(mut packets) => {
                while let Some(pkt) = packets.next_packet() {
                    if let Packet::Frame(frame_pkt) = pkt {
                        bitstream.extend_from_slice(frame_pkt.data);
                    }
                }
            }
            Err(_) => {
                encode_ok = false;
                break;
            }
        }
    }
    if encode_ok {
        match encoder.flush(-1, 0, EncodeFlags::NONE) {
            Ok(mut packets) => {
                while let Some(pkt) = packets.next_packet() {
                    if let Packet::Frame(frame_pkt) = pkt {
                        bitstream.extend_from_slice(frame_pkt.data);
                    }
                }
            }
            Err(_) => encode_ok = false,
        }
    }

    EncodeRunOutcome {
        init_ok: true,
        control_ok: true,
        encode_ok,
        bitstream,
    }
}

#[cfg(all(feature = "encode", feature = "decode"))]
struct DecodeRunOutcome {
    init_ok: bool,
    control_ok: bool,
    decode_ok: bool,
    decoded_dims: Option<(u32, u32)>,
}

#[cfg(all(feature = "encode", feature = "decode"))]
fn run_mt_tiled_decode(bitstream: &[u8], threads: u32) -> DecodeRunOutcome {
    let Ok(mut decoder) = Decoder::open(DecodeConfig {
        threads,
        allow_lowbitdepth: true,
    }) else {
        return DecodeRunOutcome {
            init_ok: false,
            control_ok: true,
            decode_ok: true,
            decoded_dims: None,
        };
    };
    if decoder.set_control(DecoderControl::RowMt(true)).is_err() {
        return DecodeRunOutcome {
            init_ok: true,
            control_ok: false,
            decode_ok: true,
            decoded_dims: None,
        };
    }
    if decoder.decode(bitstream).is_err() {
        return DecodeRunOutcome {
            init_ok: true,
            control_ok: true,
            decode_ok: false,
            decoded_dims: None,
        };
    }
    let decoded_dims = match decoder.next_picture() {
        Ok(pic) => pic.map(|p| (p.width(), p.height())),
        Err(_) => {
            return DecodeRunOutcome {
                init_ok: true,
                control_ok: true,
                decode_ok: false,
                decoded_dims: None,
            };
        }
    };
    DecodeRunOutcome {
        init_ok: true,
        control_ok: true,
        decode_ok: true,
        decoded_dims,
    }
}

#[cfg(feature = "encode")]
#[test]
fn mt_encoder_worker_creation_fault_sweep() {
    use worker_fault_hook::WorkerFaultGuard;

    let baseline_calls = {
        let guard = WorkerFaultGuard::install(0, 0);
        let outcome = run_mt_tiled_encode(Usage::AllIntra, 4, 1, None);
        assert!(outcome.init_ok);
        assert!(outcome.control_ok);
        assert!(outcome.encode_ok);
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
        let outcome = run_mt_tiled_encode(Usage::AllIntra, 4, 1, None);
        assert_eq!(
            guard.reset_failures(),
            1,
            "expected exactly 1 worker creation failure at index {fail_index}"
        );
        assert!(
            !outcome.init_ok || !outcome.encode_ok,
            "expected codec error when worker creation fails at index {fail_index}"
        );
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
        let outcome = run_mt_tiled_encode(Usage::Realtime, 4, 2, None);
        assert!(outcome.init_ok);
        assert!(outcome.control_ok);
        assert!(outcome.encode_ok);
        assert!(!outcome.bitstream.is_empty());
        assert_eq!(guard.live_workers(), 0);
        assert!(guard.reset_calls() >= 3);
        guard.reset_calls()
    };

    for fail_index in 1..=baseline_calls {
        let guard = WorkerFaultGuard::install(fail_index, 0);
        let outcome = run_mt_tiled_encode(Usage::Realtime, 4, 2, None);
        assert_eq!(guard.reset_failures(), 1);
        assert!(!outcome.init_ok || !outcome.encode_ok);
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
        run_mt_tiled_encode(Usage::AllIntra, 1, 1, None)
    };
    assert!(encoded.init_ok);
    assert!(encoded.encode_ok);
    assert!(!encoded.bitstream.is_empty());

    let baseline_calls = {
        let guard = WorkerFaultGuard::install(0, 0);
        let outcome = run_mt_tiled_decode(&encoded.bitstream, 4);
        assert!(outcome.init_ok);
        assert!(outcome.control_ok);
        assert!(outcome.decode_ok);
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
        assert!(!outcome.init_ok || !outcome.decode_ok);
        assert_eq!(
            guard.live_workers(),
            0,
            "decoder worker creation failure at index {fail_index} leaked live workers"
        );
    }
}

/// An encoder or decoder without one of its threads must not be used again:
/// later calls repeat the error instead of reaching the missing worker.
#[cfg(all(feature = "encode", feature = "decode"))]
#[test]
fn encoder_and_decoder_repeat_a_failed_worker_creation() {
    use worker_fault_hook::WorkerFaultGuard;

    let bitstream = {
        let _lock = WORKER_HOOK_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        run_mt_tiled_encode(Usage::AllIntra, 1, 1, None).bitstream
    };
    let (width, height) = (128usize, 128usize);
    let [y, u, v] = fill_i420_pattern(width, height, 0);
    let strides = [width, width / 2, width / 2];
    let format = PixelFormat::I420;
    let frame = Frame::from_u8(128, 128, format, [&y, &u, &v], strides).unwrap();
    let mut cfg = EncodeConfig::default_for(Usage::AllIntra).unwrap();
    cfg.set_size(128, 128).set_threads(4).set_lag_in_frames(0);

    for fail_index in 1..=3 {
        let guard = WorkerFaultGuard::install(fail_index, 0);
        let mut decoder = Decoder::open(DecodeConfig {
            threads: 4,
            allow_lowbitdepth: true,
        })
        .unwrap();
        let error = decoder.decode(&bitstream).unwrap_err();
        assert!(error.to_string().ends_with("thread creation failed"));
        assert_eq!(guard.reset_failures(), 1);
        assert_eq!(decoder.decode(&bitstream), Err(error.clone()));
        assert_eq!(decoder.next_picture().err(), Some(error.clone()));
        assert_eq!(decoder.flush(), Err(error));
        drop(decoder);
        assert_eq!(guard.live_workers(), 0);
        drop(guard);

        let guard = WorkerFaultGuard::install(fail_index, 0);
        let mut encoder = Encoder::open(&cfg).unwrap();
        for control in [
            EncoderControl::CpuUsed(8),
            EncoderControl::SuperblockSize(SuperblockSize::Size64x64),
            EncoderControl::TileColumns(1),
            EncoderControl::TileRows(1),
            EncoderControl::RowMt(true),
        ] {
            encoder.set_control(control).unwrap();
        }
        let none = EncodeFlags::NONE;
        let error = encoder.encode(&frame, 0, 1, none).err().unwrap();
        assert!(error.to_string().ends_with("thread creation failed"));
        assert_eq!(guard.reset_failures(), 1);
        let again = encoder.encode(&frame, 1, 1, none).err();
        assert_eq!(again, Some(error.clone()));
        assert_eq!(encoder.flush(-1, 0, none).err(), Some(error.clone()));
        assert_eq!(encoder.set_config(&cfg), Err(error));
        drop(encoder);
        assert_eq!(guard.live_workers(), 0);
    }
}

#[cfg(all(feature = "encode", feature = "decode"))]
#[test]
fn mt_encoder_and_decoder_worker_sync_fault_sweep() {
    use worker_fault_hook::WorkerFaultGuard;

    // 1. Multi-threaded 2x2-tiled encoder sync fault sweep.
    let enc_sync_calls = {
        let guard = WorkerFaultGuard::install(0, 0);
        let outcome = run_mt_tiled_encode(Usage::AllIntra, 4, 1, None);
        assert!(outcome.encode_ok);
        assert_eq!(guard.live_workers(), 0);
        assert!(guard.sync_calls() > 0, "expected encoder worker sync calls");
        guard.sync_calls()
    };

    for fail_index in 1..=enc_sync_calls {
        let guard = WorkerFaultGuard::install(0, fail_index);
        let _outcome = run_mt_tiled_encode(Usage::AllIntra, 4, 1, None);
        assert_eq!(
            guard.sync_failures(),
            1,
            "expected 1 encoder sync failure at index {fail_index}"
        );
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
        run_mt_tiled_encode(Usage::AllIntra, 1, 1, None)
    };
    assert!(encoded.encode_ok);

    let dec_sync_calls = {
        let guard = WorkerFaultGuard::install(0, 0);
        let outcome = run_mt_tiled_decode(&encoded.bitstream, 4);
        assert!(outcome.decode_ok);
        assert_eq!(guard.live_workers(), 0);
        assert!(guard.sync_calls() > 0, "expected decoder worker sync calls");
        guard.sync_calls()
    };

    for fail_index in 1..=dec_sync_calls {
        let guard = WorkerFaultGuard::install(0, fail_index);
        let _outcome = run_mt_tiled_decode(&encoded.bitstream, 4);
        assert_eq!(
            guard.sync_failures(),
            1,
            "expected 1 decoder sync failure at index {fail_index}"
        );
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

    for tuning in [TuneMetric::Iq, TuneMetric::Ssimulacra2] {
        let baseline_calls = {
            let guard = WorkerFaultGuard::install(0, 0);
            let outcome = run_mt_tiled_encode(Usage::AllIntra, 4, 1, Some(tuning));
            assert!(outcome.init_ok);
            assert!(outcome.control_ok);
            assert!(outcome.encode_ok);
            assert_eq!(guard.live_workers(), 0);
            assert!(guard.reset_calls() >= 3);
            guard.reset_calls()
        };

        for fail_index in 1..=baseline_calls {
            let guard = WorkerFaultGuard::install(fail_index, 0);
            let outcome = run_mt_tiled_encode(Usage::AllIntra, 4, 1, Some(tuning));
            assert_eq!(guard.reset_failures(), 1);
            assert!(!outcome.init_ok || !outcome.encode_ok);
            assert_eq!(guard.live_workers(), 0);
        }
    }
}

#[cfg(feature = "encode")]
#[test]
fn oversized_frame_dimensions_fail_cleanly_without_panicking() {
    let empty = &[];
    let err = Frame::from_u8(u32::MAX, u32::MAX, PixelFormat::I420, [empty; 3], [0; 3]);
    assert!(err.is_err(), "expected overflow rejection in Frame::from_u8");
    let err = Frame::from_u16(
        1 << 20,
        1 << 20,
        PixelFormat::I420,
        [&[], &[], &[]],
        [1 << 20, 1 << 19, 1 << 19],
    );
    assert!(err.is_err(), "expected overflow rejection in Frame::from_u16");
}

#[test]
fn build_config_reflects_multithread_enabled_and_vmaf_disabled() {
    assert!(
        BUILD_CONFIG.contains("CONFIG_TUNE_VMAF=0"),
        "ADR 0057 requires CONFIG_TUNE_VMAF=0, got: {BUILD_CONFIG}"
    );
    assert!(
        !BUILD_CONFIG.contains("CONFIG_MULTITHREAD=0"),
        "expected multithreading enabled (not disabled), got: {BUILD_CONFIG}"
    );
}

#[cfg(feature = "encode")]
#[test]
fn vmaf_disabled_tuning_and_model_path_rejection_scenarios() {
    let _lock = WORKER_HOOK_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut cfg = EncodeConfig::default_for(Usage::AllIntra).unwrap();
    cfg.set_size(64, 64).set_threads(2).set_lag_in_frames(0);

    let mut encoder = Encoder::open(&cfg).unwrap();

    // Every VMAF tuning enum value gated by CONFIG_TUNE_VMAF must fail with
    // InvalidParam and upstream's exact CMake hint detail.
    let vmaf_modes = [
        (TuneMetric::VmafWithPreprocessing, "vmaf_with_preprocessing"),
        (
            TuneMetric::VmafWithoutPreprocessing,
            "vmaf_without_preprocessing",
        ),
        (TuneMetric::VmafMaxGain, "vmaf"),
        (TuneMetric::VmafNegMaxGain, "vmaf_neg"),
    ];

    for (metric, option_name) in vmaf_modes {
        let ctrl_err = encoder
            .set_control(EncoderControl::Tuning(metric))
            .unwrap_err();
        assert_eq!(
            ctrl_err.code(),
            ErrorCode::InvalidParam,
            "expected InvalidParam for control metric {metric:?}"
        );
        let detail = ctrl_err.detail().expect("expected error detail");
        assert!(
            detail.contains("CONFIG_TUNE_VMAF=1"),
            "expected CONFIG_TUNE_VMAF=1 guidance for {option_name}, got: {detail:?}"
        );

        let opt_err = encoder.set_option("tune", option_name).unwrap_err();
        assert_eq!(
            opt_err.code(),
            ErrorCode::InvalidParam,
            "expected InvalidParam for option tune={option_name}"
        );
        let opt_detail = opt_err.detail().expect("expected option error detail");
        assert!(
            opt_detail.contains("CONFIG_TUNE_VMAF=1"),
            "expected CONFIG_TUNE_VMAF=1 guidance for option tune={option_name}, got: {opt_detail:?}"
        );
    }

    // Butteraugli is similarly disabled (`CONFIG_TUNE_BUTTERAUGLI=0`).
    let butter_err = encoder
        .set_control(EncoderControl::Tuning(TuneMetric::Butteraugli))
        .unwrap_err();
    assert_eq!(butter_err.code(), ErrorCode::InvalidParam);
    let butter_detail = butter_err.detail().expect("butteraugli detail");
    assert!(
        butter_detail.contains("CONFIG_TUNE_BUTTERAUGLI=1"),
        "expected CONFIG_TUNE_BUTTERAUGLI=1 guidance, got: {butter_detail:?}"
    );

    // `vmaf-model-path` is an unknown option under `CONFIG_TUNE_VMAF=0`
    // regardless of the supplied path or model variant.
    for model_path in [
        "/usr/local/share/model/vmaf_v0.6.1.json",
        "/usr/local/share/model/vmaf_float_v0.6.1.json",
        "/nonexistent/vmaf_model.json",
        "",
    ] {
        let err = encoder
            .set_option("vmaf-model-path", model_path)
            .unwrap_err();
        assert_eq!(
            err.code(),
            ErrorCode::InvalidParam,
            "expected InvalidParam for vmaf-model-path={model_path:?}"
        );
    }

    // Unknown tune names and out-of-range numeric tuning IDs fail cleanly.
    assert_eq!(
        encoder
            .set_option("tune", "vmaf_nonexistent_model")
            .unwrap_err()
            .code(),
        ErrorCode::InvalidParam
    );
    assert_eq!(
        encoder.set_raw_tuning(99).unwrap_err().code(),
        ErrorCode::InvalidParam
    );

    // `AOM_TUNE_VMAF_SALIENCY_MAP` passes upstream's `validate_config`
    // range check even with `CONFIG_SALIENCY_MAP=0` and must not crash.
    encoder.set_option("tune", "vmaf_saliency_map").unwrap();
}

#[cfg(all(feature = "encode", feature = "decode"))]
#[test]
fn supported_tuning_modes_multithreaded_roundtrip() {
    let _lock = WORKER_HOOK_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let modes = [
        (TuneMetric::Psnr, "psnr"),
        (TuneMetric::Ssim, "ssim"),
        (TuneMetric::Iq, "iq"),
        (TuneMetric::Ssimulacra2, "ssimulacra2"),
    ];

    for (metric, option_name) in modes {
        // 1. Control-API path with multi-threaded 2x2 tiles + row-mt.
        let encoded = run_mt_tiled_encode(Usage::AllIntra, 4, 1, Some(metric));
        assert!(encoded.init_ok, "init failed for {option_name}");
        assert!(encoded.control_ok, "control failed for {option_name}");
        assert!(encoded.encode_ok, "encode failed for {option_name}");
        assert!(
            !encoded.bitstream.is_empty(),
            "empty bitstream for {option_name}"
        );

        let decoded = run_mt_tiled_decode(&encoded.bitstream, 4);
        assert!(decoded.init_ok);
        assert!(decoded.control_ok);
        assert!(decoded.decode_ok);
        assert_eq!(
            decoded.decoded_dims,
            Some((128, 128)),
            "decoded dimensions mismatch for {option_name}"
        );

        // 2. String-option (`Encoder::set_option("tune", ...)`) path.
        let mut cfg = EncodeConfig::default_for(Usage::AllIntra).unwrap();
        cfg.set_size(64, 64).set_threads(2).set_lag_in_frames(0);
        let mut encoder = Encoder::open(&cfg).unwrap();
        encoder
            .set_option("tune", option_name)
            .unwrap_or_else(|e| panic!("set_option(tune={option_name}) failed: {e}"));
    }
}

/// A decoder that lacks an `mc_buf` must not be used again (PR #842): every
/// later call repeats the out-of-memory error, and a new decoder works.
///
/// Lives in this serialized integration binary (not `--lib`) because
/// `aom::faults::fail_after` uses a process-global atomic counter that would
/// race with parallel unit tests.
#[cfg(all(feature = "encode", feature = "decode", feature = "fault-injection"))]
#[test]
fn decoder_repeats_mc_buf_oom_and_a_new_one_decodes() {
    let _lock = WORKER_HOOK_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());

    struct FaultResetGuard;
    impl Drop for FaultResetGuard {
        fn drop(&mut self) {
            aom::faults::fail_after(u64::MAX, u64::MAX);
        }
    }
    let _fault_guard = FaultResetGuard;

    let (w, h) = (64usize, 64usize);
    let mk_frame = |shift: usize| {
        let mut y = vec![0u8; w * h];
        let u = vec![128u8; (w / 2) * (h / 2)];
        let v = vec![128u8; (w / 2) * (h / 2)];
        for r in 0..h {
            for c in 0..w {
                y[r * w + c] = (((r + shift) * 5 + (c + shift) * 3) & 0xff) as u8;
            }
        }
        (y, u, v)
    };

    let mut cfg = EncodeConfig::default_for(Usage::Realtime).expect("encode cfg");
    cfg.set_size(w as u32, h as u32)
        .set_threads(1)
        .set_bit_depth(8);
    let mut enc = Encoder::open(&cfg).expect("open enc");
    enc.set_control(EncoderControl::CpuUsed(8)).unwrap();
    let mut packets = Vec::<Vec<u8>>::new();
    for i in 0..2 {
        let (y, u, v) = mk_frame(i * 4);
        let frame = Frame::from_u8(
            w as u32,
            h as u32,
            PixelFormat::I420,
            [&y, &u, &v],
            [w, w / 2, w / 2],
        )
        .unwrap();
        let mut pkts = enc.encode(&frame, i as i64, 1, EncodeFlags::NONE).unwrap();
        while let Some(pkt) = pkts.next_packet() {
            if let Packet::Frame(f) = pkt {
                packets.push(f.data.to_vec());
            }
        }
    }
    {
        let mut pkts = enc.flush(2, 1, EncodeFlags::NONE).unwrap();
        while let Some(pkt) = pkts.next_packet() {
            if let Packet::Frame(f) = pkt {
                packets.push(f.data.to_vec());
            }
        }
    }
    assert!(packets.len() >= 2, "expected keyframe + inter frame");

    let grab_luma = |dec: &mut Decoder| -> Vec<u8> {
        let pic = dec.next_picture().unwrap().expect("decoded picture");
        let pl = pic.plane(0).unwrap();
        let mut out = Vec::with_capacity(pl.width() * pl.height());
        for row in 0..pl.height() {
            out.extend_from_slice(pl.row(row));
        }
        out
    };

    let mut ref_dec = Decoder::open(DecodeConfig {
        threads: 1,
        allow_lowbitdepth: true,
    })
    .unwrap();
    let mut expected = Vec::new();
    for pkt in &packets {
        ref_dec.decode(pkt).unwrap();
        expected.push(grab_luma(&mut ref_dec));
    }

    // Sweep allocation faults on a fresh Decoder's first frame (which allocates
    // `td.mc_buf[0..2]`), verifying we hit OOM on both `mc_buf[0]` and
    // `mc_buf[1]`, that the same Decoder then refuses the full keyframe +
    // inter-frame sequence with no SIGSEGV, and that a new one decodes it
    // bit-identically.
    let mut mc_buf_oom_hits = 0usize;
    for k in 0..80u64 {
        let mut dec = Decoder::open(DecodeConfig {
            threads: 1,
            allow_lowbitdepth: true,
        })
        .unwrap();

        aom::faults::fail_after(k, u64::MAX);
        let res = dec.decode(&packets[0]);
        aom::faults::fail_after(u64::MAX, u64::MAX);
        let hit_mc_buf = match &res {
            Err(err) => {
                err.code() == ErrorCode::OutOfMemory
                    && err.detail().is_some_and(|d| d.contains("mc_buf"))
            }
            Ok(()) => {
                let _ = dec.next_picture();
                false
            }
        };
        if !hit_mc_buf {
            continue;
        }
        mc_buf_oom_hits += 1;

        for pkt in &packets {
            let err = dec.decode(pkt).unwrap_err();
            assert_eq!(err.code(), ErrorCode::OutOfMemory, "k={k}");
            let err = dec.next_picture().err().unwrap();
            assert_eq!(err.code(), ErrorCode::OutOfMemory, "k={k}");
        }

        // The inter frame exercises `td.mc_buf` during motion compensation.
        let mut new_dec = Decoder::open(DecodeConfig {
            threads: 1,
            allow_lowbitdepth: true,
        })
        .unwrap();
        for (pkt, luma) in packets.iter().zip(&expected) {
            new_dec.decode(pkt).unwrap();
            assert_eq!(&grab_luma(&mut new_dec), luma);
        }
    }
    assert!(
        mc_buf_oom_hits >= 2,
        "expected OOM hits on both mc_buf[0] and mc_buf[1], got {mc_buf_oom_hits}"
    );
}
