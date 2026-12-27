// Copyright © 2018, VideoLAN and dav1d authors
// Copyright © 2026, Sebastian Software GmbH
// SPDX-License-Identifier: BSD-2-Clause

//! Driver for the `dav1d` and `dav1d-mt` fuzz targets. It does the same as
//! `tests/libfuzzer/dav1d_fuzzer.c` of the original at the pinned revision.
//!
//! Both targets read plain IVF bytes: a header of 32 bytes, and then frames
//! with little-endian headers of 12 bytes. So the original's streams, the
//! archived inputs of OSS-Fuzz, and the input of a crash work with the port and
//! with the original.
//!
//! As in the original, a frame has at most `4096 * 4096` pixels, the frames
//! before the first sequence header are skipped, and the last picture is
//! dropped after the decoder. The decoder copies each frame into its own
//! memory, so AddressSanitizer finds reads past its end. There is no logger,
//! because the original's fuzzer has none either.

use dav1d::{Decoder, Settings, parse_sequence_header};

/// `DAV1D_FUZZ_MAX_SIZE` of the original: the most pixels of a frame
pub const DAV1D_FUZZ_MAX_SIZE: u32 = 4096 * 4096;

/// The two fuzzers of the original
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// `dav1d_fuzzer`, with one thread and one frame at a time
    SingleThread,
    /// `dav1d_fuzzer_mt`, with four threads and four frames at a time
    MultiThread,
}

impl Mode {
    fn threads(self) -> u32 {
        match self {
            Self::SingleThread => 1,
            Self::MultiThread => 4,
        }
    }
}

/// What [`run_case`] has seen, for the tests
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RunStats {
    pub saw_sequence_header: bool,
    pub frames_fed: usize,
    pub pictures_decoded: usize,
}

/// Fuzz entry point for one IVF input under the selected threading mode.
pub fn fuzz(data: &[u8], mode: Mode) {
    let _ = run_case(data, mode);
}

/// Decodes one IVF input in the same steps as the original's fuzzer.
pub fn run_case(data: &[u8], mode: Mode) -> RunStats {
    let mut stats = RunStats::default();
    let Some((_, mut rest)) = data.split_at_checked(32) else {
        return stats;
    };
    let settings = Settings {
        threads: mode.threads(),
        max_frame_delay: mode.threads(),
        frame_size_limit: DAV1D_FUZZ_MAX_SIZE,
        ..Settings::default()
    };
    let Ok(mut decoder) = Decoder::open(settings) else {
        return stats;
    };

    while let Some((header, data)) = rest.split_at_checked(12) {
        let size = u32::from_le_bytes([header[0], header[1], header[2], header[3]]);
        let Some((frame, data)) = data.split_at_checked(size as usize) else {
            break;
        };
        rest = data;
        if frame.is_empty() {
            continue;
        }
        if !stats.saw_sequence_header {
            if parse_sequence_header(frame).is_err() {
                continue;
            }
            stats.saw_sequence_header = true;
        }
        stats.frames_fed += 1;
        while let Ok(is_sent) = decoder.send(frame, 0) {
            match decoder.picture() {
                Ok(picture) => stats.pictures_decoded += usize::from(picture.is_some()),
                Err(_) => break,
            }
            if is_sent {
                break;
            }
        }
    }

    // The first of the pictures that are left stays alive longer than the decoder.
    if let Ok(Some(picture)) = decoder.picture() {
        stats.pictures_decoded += 1;
        loop {
            match decoder.picture() {
                Ok(Some(_)) => stats.pictures_decoded += 1,
                Ok(None) => break,
                Err(_) => {}
            }
        }
        drop(decoder);
        drop(picture);
    }
    stats
}

#[cfg(test)]
mod tests {
    use super::*;
    use dav1d::set_cpu_flags_mask;
    use std::path::Path;
    use std::sync::Mutex;

    /// Serializes tests that touch the process-global `set_cpu_flags_mask`.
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
        for input in [&[][..], &[0u8; 31][..], &[0u8; 32][..], &[0xffu8; 64][..]] {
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
        // and draining in both modes, including a picture that is dropped after the decoder.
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
        set_cpu_flags_mask(0);
        let stats = run_case(&ivf, Mode::SingleThread);
        set_cpu_flags_mask(!0);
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
