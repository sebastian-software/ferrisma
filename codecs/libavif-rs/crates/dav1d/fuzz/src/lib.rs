// Copyright © 2018, VideoLAN and dav1d authors
// Copyright © 2026, Sebastian Software GmbH
// SPDX-License-Identifier: BSD-2-Clause
//! Driver for the `dav1d` and `dav1d-mt` fuzz targets: upstream's
//! `tests/libfuzzer/dav1d_fuzzer.c` at the pinned revision, over the
//! `ferrisma-dav1d` C API.
//!
//! Both targets consume plain IVF bytes (a 32-byte IVF header followed by
//! 12-byte little-endian frame headers and raw AV1 OBU payloads), matching
//! upstream `dav1d_fuzzer` and `dav1d_fuzzer_mt` so upstream's
//! `dav1d-test-data` streams, archived OSS-Fuzz regressions, and any crash
//! artifact transfer directly between the port and the C original.
//!
//! Limits and lifecycle match upstream: `frame_size_limit` is capped at
//! `4096 * 4096` pixels (`DAV1D_FUZZ_MAX_SIZE`), frames before the first valid
//! sequence header are skipped via `dav1d_parse_sequence_header`, each frame is
//! copied into a fresh `dav1d_data_create` buffer so ASan detects reads past
//! the end of a packet, and when a picture is ready during final drain it is
//! released with `dav1d_picture_unref` *after* `dav1d_close`.
//!
//! Deviation from default `dav1d_fuzzer.c` settings: `settings.logger.callback`
//! is set to `None` to suppress per-input stderr logging during mutation runs
//! (upstream fuzz builds disable logging at compile time with
//! `-Denable_logging=false`, while this port is translated with logging
//! enabled).

use core::ffi::c_int;
use core::mem::MaybeUninit;
use core::ptr;
use dav1d::{
    Dav1dContext, Dav1dData, Dav1dPicture, Dav1dSequenceHeader, Dav1dSettings, dav1d_close,
    dav1d_data_create, dav1d_data_unref, dav1d_default_settings, dav1d_get_picture, dav1d_open,
    dav1d_parse_sequence_header, dav1d_picture_unref, dav1d_send_data, dav1d_version,
};

/// Upstream `DAV1D_FUZZ_MAX_SIZE`: `4096 * 4096` pixels per frame.
pub const DAV1D_FUZZ_MAX_SIZE: u32 = 4096 * 4096;

/// `DAV1D_ERR(EAGAIN)` for the current platform (`-35` on macOS, `-11` on Linux).
const DAV1D_EAGAIN: c_int = -libc::EAGAIN;

/// Threading configuration matching upstream's two libFuzzer executables.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Upstream `dav1d_fuzzer`: `n_threads = 1`, `max_frame_delay = 1`.
    SingleThread,
    /// Upstream `dav1d_fuzzer_mt`: `n_threads = 4`, `max_frame_delay = 4`.
    MultiThread,
}

impl Mode {
    fn threads(self) -> c_int {
        match self {
            Self::SingleThread => 1,
            Self::MultiThread => 4,
        }
    }

    fn max_frame_delay(self) -> c_int {
        match self {
            Self::SingleThread => 1,
            Self::MultiThread => 4,
        }
    }
}

/// Summary returned by [`run_case`] for deterministic seed verification.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RunStats {
    pub saw_sequence_header: bool,
    pub frames_fed: usize,
    pub pictures_decoded: usize,
}

struct ContextGuard {
    ctx: *mut Dav1dContext,
}

impl ContextGuard {
    fn close_now(&mut self) {
        if !self.ctx.is_null() {
            // SAFETY: `self.ctx` was initialized by `dav1d_open` and has not
            // been closed yet. `dav1d_close` sets `*c_out = NULL`.
            unsafe {
                dav1d_close(&mut self.ctx);
            }
        }
    }
}

impl Drop for ContextGuard {
    fn drop(&mut self) {
        self.close_now();
    }
}

/// Fuzz entry point for one IVF input under the selected threading mode.
pub fn fuzz(data: &[u8], mode: Mode) {
    let _ = run_case(data, mode);
}

/// Runs one IVF input through the upstream `dav1d_fuzzer.c` loop and reports
/// basic progress counts for tests.
pub fn run_case(data: &[u8], mode: Mode) -> RunStats {
    let mut stats = RunStats::default();

    // SAFETY: `dav1d_version` takes no arguments and returns a static string.
    let _ = unsafe { dav1d_version() };

    if data.len() < 32 {
        return stats;
    }
    let mut rest = &data[32..];

    // SAFETY: `Dav1dSettings` is a plain C struct; zero-initialization followed
    // by `dav1d_default_settings` matches upstream `dav1d_fuzzer.c`.
    let mut settings: Dav1dSettings = unsafe { core::mem::zeroed() };
    unsafe {
        dav1d_default_settings(&mut settings);
    }
    settings.n_threads = mode.threads();
    settings.max_frame_delay = mode.max_frame_delay();
    settings.frame_size_limit = DAV1D_FUZZ_MAX_SIZE;
    settings.logger.callback = None;

    let mut ctx: *mut Dav1dContext = ptr::null_mut();
    // SAFETY: `ctx` and `settings` are valid aligned pointers.
    let err = unsafe { dav1d_open(&mut ctx, &settings) };
    if err < 0 || ctx.is_null() {
        return stats;
    }
    let mut guard = ContextGuard { ctx };

    while rest.len() >= 12 {
        let frame_size = u32::from_le_bytes([rest[0], rest[1], rest[2], rest[3]]) as usize;
        rest = &rest[12..];

        if frame_size > rest.len() {
            break;
        }
        let frame = &rest[..frame_size];
        rest = &rest[frame_size..];

        if frame.is_empty() {
            continue;
        }

        if !stats.saw_sequence_header {
            let mut seq = MaybeUninit::<Dav1dSequenceHeader>::zeroed();
            // SAFETY: `seq` is writable aligned storage and `frame` has
            // `frame.len()` readable bytes.
            let seq_err =
                unsafe { dav1d_parse_sequence_header(seq.as_mut_ptr(), frame.as_ptr(), frame.len()) };
            if seq_err != 0 {
                continue;
            }
            stats.saw_sequence_header = true;
        }

        // Copy frame data into a fresh dav1d buffer so ASan catches reads past
        // the end of the packet, matching upstream `dav1d_fuzzer.c`.
        // SAFETY: `Dav1dData` is a plain C struct initialized by `dav1d_data_create`.
        let mut buf: Dav1dData = unsafe { core::mem::zeroed() };
        let dst = unsafe { dav1d_data_create(&mut buf, frame.len()) };
        if dst.is_null() {
            return stats;
        }
        // SAFETY: `dav1d_data_create` returned a non-null writable buffer of
        // at least `frame.len()` bytes disjoint from `frame`.
        unsafe {
            ptr::copy_nonoverlapping(frame.as_ptr(), dst, frame.len());
        }
        stats.frames_fed += 1;

        loop {
            // SAFETY: `guard.ctx` is live and `buf` was initialized above.
            let send_err = unsafe { dav1d_send_data(guard.ctx, &mut buf) };
            if send_err < 0 && send_err != DAV1D_EAGAIN {
                break;
            }
            // SAFETY: `Dav1dPicture` must be zero-initialized before `dav1d_get_picture`.
            let mut pic: Dav1dPicture = unsafe { core::mem::zeroed() };
            let get_err = unsafe { dav1d_get_picture(guard.ctx, &mut pic) };
            if get_err == 0 {
                stats.pictures_decoded += 1;
                unsafe {
                    dav1d_picture_unref(&mut pic);
                }
            } else if get_err != DAV1D_EAGAIN {
                break;
            }
            if buf.sz == 0 {
                break;
            }
        }

        if buf.sz > 0 {
            // SAFETY: `buf` still owns its remaining packet reference.
            unsafe {
                dav1d_data_unref(&mut buf);
            }
        }
    }

    // Drain queued frames; when a picture is returned, release it after
    // `dav1d_close` to exercise post-close picture lifetime, as upstream does.
    // SAFETY: `guard.ctx` is live and `pic` is zero-initialized.
    let mut pic: Dav1dPicture = unsafe { core::mem::zeroed() };
    let drain_err = unsafe { dav1d_get_picture(guard.ctx, &mut pic) };
    if drain_err == 0 {
        stats.pictures_decoded += 1;
        loop {
            let mut pic2: Dav1dPicture = unsafe { core::mem::zeroed() };
            let err = unsafe { dav1d_get_picture(guard.ctx, &mut pic2) };
            if err == 0 {
                stats.pictures_decoded += 1;
                unsafe {
                    dav1d_picture_unref(&mut pic2);
                }
            }
            if err == DAV1D_EAGAIN {
                break;
            }
        }
        guard.close_now();
        // SAFETY: `pic` was populated by a successful `dav1d_get_picture` call
        // and may be unreferenced after `dav1d_close`.
        unsafe {
            dav1d_picture_unref(&mut pic);
        }
    }

    stats
}

#[cfg(test)]
mod tests {
    use super::*;
    use dav1d::dav1d_set_cpu_flags_mask;
    use std::path::Path;
    use std::sync::Mutex;

    /// Serializes tests that touch the process-global `dav1d_cpu_flags_mask`.
    static CPU_MASK_LOCK: Mutex<()> = Mutex::new(());

    /// Primary AV1 OBU payload from `upstream/libavif/tests/data/white_1x1.avif`
    /// (BSD-2-Clause, 1x1 8-bit frame).
    const WHITE_1X1_OBU: &[u8] = &[
        0x12, 0x00, 0x0a, 0x07, 0x38, 0x00, 0x06, 0x10, 0x10, 0xd0, 0x69, 0x32, 0x0a, 0x1f, 0xf0,
        0x3f, 0xff, 0xff, 0xc4, 0x00, 0x00, 0xaf, 0x70,
    ];

    fn wrap_ivf(frames: &[&[u8]], width: u16, height: u16) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"DKIF");
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(b"AV01");
        out.extend_from_slice(&width.to_le_bytes());
        out.extend_from_slice(&height.to_le_bytes());
        out.extend_from_slice(&30u32.to_le_bytes());
        out.extend_from_slice(&1u32.to_le_bytes());
        out.extend_from_slice(&(frames.len() as u32).to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        for (pts, frame) in frames.iter().enumerate() {
            out.extend_from_slice(&(frame.len() as u32).to_le_bytes());
            out.extend_from_slice(&(pts as u64).to_le_bytes());
            out.extend_from_slice(frame);
        }
        out
    }

    #[test]
    fn short_and_malformed_inputs_return_cleanly() {
        let _guard = CPU_MASK_LOCK.lock().unwrap();
        for input in [
            &[][..],
            &[0u8; 31][..],
            &[0u8; 32][..],
            &[0xffu8; 64][..],
        ] {
            for mode in [Mode::SingleThread, Mode::MultiThread] {
                let stats = run_case(input, mode);
                assert_eq!(stats.pictures_decoded, 0);
            }
        }
    }

    #[test]
    fn valid_ivf_decodes_single_and_multi_threaded() {
        let _guard = CPU_MASK_LOCK.lock().unwrap();
        let single = wrap_ivf(&[WHITE_1X1_OBU], 1, 1);
        for mode in [Mode::SingleThread, Mode::MultiThread] {
            let stats = run_case(&single, mode);
            assert!(stats.saw_sequence_header, "{mode:?} missed sequence header");
            assert_eq!(stats.frames_fed, 1, "{mode:?}");
            assert_eq!(stats.pictures_decoded, 1, "{mode:?}");
        }

        // Repeat the keyframe across 6 frames to exercise multi-frame queuing
        // and draining in both modes, including post-close `dav1d_picture_unref`.
        let multi = wrap_ivf(&[WHITE_1X1_OBU; 6], 1, 1);
        for mode in [Mode::SingleThread, Mode::MultiThread] {
            let stats = run_case(&multi, mode);
            assert!(stats.saw_sequence_header, "{mode:?}");
            assert_eq!(stats.frames_fed, 6, "{mode:?}");
            assert_eq!(stats.pictures_decoded, 6, "{mode:?}");
        }
    }

    #[test]
    fn scalar_cpu_mask_decodes_cleanly() {
        let _guard = CPU_MASK_LOCK.lock().unwrap();
        let ivf = wrap_ivf(&[WHITE_1X1_OBU; 2], 1, 1);
        // SAFETY: serialized by `CPU_MASK_LOCK`; restored before releasing the lock.
        unsafe {
            dav1d_set_cpu_flags_mask(0);
        }
        let stats = run_case(&ivf, Mode::SingleThread);
        unsafe {
            dav1d_set_cpu_flags_mask(!0);
        }
        assert_eq!(stats.pictures_decoded, 2);
    }

    #[test]
    fn corpus_seeds_run_cleanly() {
        let _guard = CPU_MASK_LOCK.lock().unwrap();
        let Ok(dir) = std::env::var("DAV1D_FUZZ_SEEDS") else {
            return;
        };
        let mut entries: Vec<_> = std::fs::read_dir(Path::new(&dir))
            .expect("read DAV1D_FUZZ_SEEDS directory")
            .map(|entry| entry.expect("seed entry").path())
            .filter(|path| path.is_file())
            .collect();
        entries.sort();
        assert!(!entries.is_empty(), "DAV1D_FUZZ_SEEDS directory is empty");

        for mode in [Mode::SingleThread, Mode::MultiThread] {
            let mut decoded_seeds = 0usize;
            let mut total_pictures = 0usize;
            for path in &entries {
                let bytes = std::fs::read(path).expect("read seed file");
                let stats = run_case(&bytes, mode);
                if stats.pictures_decoded > 0 {
                    decoded_seeds += 1;
                    total_pictures += stats.pictures_decoded;
                }
            }
            println!(
                "dav1d seeds ({mode:?}): {}/{} decoded at least one picture ({total_pictures} pictures total)",
                decoded_seeds,
                entries.len()
            );
            assert!(
                decoded_seeds > 0,
                "no seed decoded a picture in {mode:?} mode"
            );
        }
    }
}
