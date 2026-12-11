//! The driver of the `decode` fuzz target (ADR 0009): the safe decoding API
//! (ADR 0006) on arbitrary bytes, covering both single-threaded and
//! multi-threaded (`2..=4` threads, issue #499) strip/DRI/progressive decode
//! paths with serial-vs-parallel byte-exact parity checks.
//!
//! The input is the JPEG data itself, so upstream's test images and its
//! `fuzz/jpeg.dict` apply unchanged. Each input runs through [`CASES`],
//! modeled on upstream's `fuzz/decompress.cc`, which drives the `TurboJPEG`
//! API, mapped onto `jpeg::Decoder` and `jpeg::Scanlines`: every pixel format
//! family, the slow, fast and float IDCTs, fancy and fast upsampling, reduced
//! and enlarged scaling, a column crop with skipped rows, and failing on the
//! first warning. Every case reads the header, the EXIF data and the ICC
//! profile, asks for the output dimensions, decodes all remaining rows via
//! `for_each_row` (so images at or above `parallel.rs`'s 262,144-pixel
//! threshold reach the multi-threaded DRI, pipelined, and progressive paths),
//! and finishes.
//!
//! Like upstream's targets, it ignores images of more than one megapixel to
//! bound memory. A `jpeg::Error` ends a case: the API documents that the
//! decoder cannot continue after one. A panic, a serial-vs-parallel mismatch,
//! a crash, a timeout or a sanitizer report is a finding.

use jpeg::{DctMethod, Decoder, DecoderOptions, OutputOptions, PixelFormat, Scale, StreamError};

/// Upstream's limit on `width * height`, as in Google's OSS-Fuzz target.
pub const MAX_PIXELS: u64 = 1_048_576;

/// The output size limit for enlarged scaling: four times the input limit.
pub const MAX_OUTPUT_PIXELS: u64 = 4 * MAX_PIXELS;

/// Minimum output pixels at which `parallel.rs` activates worker threads.
const PARALLEL_PIXEL_THRESHOLD: u64 = 262_144;

/// One decode of the input.
#[derive(Clone, Copy, Debug)]
pub struct Case {
    /// A short name for reports.
    pub name: &'static str,
    /// The output layout; `None` keeps libjpeg's default.
    pub format: Option<PixelFormat>,
    /// The scaling factor.
    pub scale: Scale,
    /// The inverse DCT.
    pub dct_method: DctMethod,
    /// `do_fancy_upsampling`.
    pub fancy_upsampling: bool,
    /// `do_block_smoothing`.
    pub block_smoothing: bool,
    /// Upstream's cropping region `{ 32, 16, 65, 59 }` for images of at
    /// least 97 x 75 output pixels: crop the columns, skip the rows above.
    pub crop: bool,
    /// [`DecoderOptions::fail_on_warning`].
    pub fail_on_warning: bool,
}

/// The cases every input runs through, in order.
pub const CASES: [Case; 8] = [
    // Upstream's first iteration: fast upsampling and the fast IDCT.
    Case {
        name: "rgb-ifast-fastupsample",
        format: Some(PixelFormat::Rgb),
        scale: Scale::ONE,
        dct_method: DctMethod::IntFast,
        fancy_upsampling: false,
        block_smoothing: false,
        crop: false,
        fail_on_warning: false,
    },
    // Ferrisma's default RGB decode configuration (slow IDCT, fancy upsampling,
    // block smoothing, full image), reaching parallel.rs on >= 262,144 px inputs.
    Case {
        name: "rgb-islow-fancy",
        format: Some(PixelFormat::Rgb),
        scale: Scale::ONE,
        dct_method: DctMethod::IntSlow,
        fancy_upsampling: true,
        block_smoothing: true,
        crop: false,
        fail_on_warning: false,
    },
    Case {
        name: "bgrx-half-crop",
        format: Some(PixelFormat::Bgrx),
        scale: Scale { num: 1, denom: 2 },
        dct_method: DctMethod::IntSlow,
        fancy_upsampling: true,
        block_smoothing: true,
        crop: true,
        fail_on_warning: false,
    },
    Case {
        name: "abgr-eighth",
        format: Some(PixelFormat::Abgr),
        scale: Scale { num: 1, denom: 8 },
        dct_method: DctMethod::IntSlow,
        fancy_upsampling: true,
        block_smoothing: true,
        crop: false,
        fail_on_warning: false,
    },
    // The float IDCT, from upstream's `decompress_libjpeg.cc`.
    Case {
        name: "gray-float-crop",
        format: Some(PixelFormat::Grayscale),
        scale: Scale::ONE,
        dct_method: DctMethod::Float,
        fancy_upsampling: true,
        block_smoothing: true,
        crop: true,
        fail_on_warning: false,
    },
    // Only CMYK and YCCK files convert to CMYK.
    Case {
        name: "cmyk-fail-on-warning",
        format: Some(PixelFormat::Cmyk),
        scale: Scale::ONE,
        dct_method: DctMethod::IntSlow,
        fancy_upsampling: true,
        block_smoothing: true,
        crop: false,
        fail_on_warning: true,
    },
    // The stored color space at 6/8, an IDCT size between upstream's cases.
    Case {
        name: "ycbcr-three-quarters",
        format: Some(PixelFormat::YCbCr),
        scale: Scale { num: 3, denom: 4 },
        dct_method: DctMethod::IntSlow,
        fancy_upsampling: true,
        block_smoothing: true,
        crop: false,
        fail_on_warning: false,
    },
    // libjpeg's default output at 16/8, the largest scale.
    Case {
        name: "default-double",
        format: None,
        scale: Scale { num: 2, denom: 1 },
        dct_method: DctMethod::IntSlow,
        fancy_upsampling: true,
        block_smoothing: true,
        crop: false,
        fail_on_warning: false,
    },
];

/// Why a case stopped before finishing.
#[derive(Debug)]
pub enum Stop {
    /// The image or its output exceeds the size limits.
    TooLarge,
    /// The API returned an error.
    Error(jpeg::Error),
}

impl From<jpeg::Error> for Stop {
    fn from(error: jpeg::Error) -> Self {
        Stop::Error(error)
    }
}

/// Deterministic order-sensitive digest of every decoded scanline, metadata
/// summary, and warning count produced by one decode pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DecodeDigest {
    pub width: u32,
    pub height: u32,
    pub row_bytes: usize,
    pub rows_decoded: u32,
    pub total_bytes: u64,
    pub hash_a: u64,
    pub hash_b: u64,
    pub sample_sum: u64,
    pub exif_len: u64,
    pub icc_sum: u64,
    pub warning_count: u64,
}

impl DecodeDigest {
    /// Legacy scalar checksum matching the original [`decode`] return value.
    #[must_use]
    pub fn legacy_sum(self) -> u64 {
        self.exif_len
            .wrapping_add(self.icc_sum)
            .wrapping_add(self.sample_sum)
            .wrapping_add(self.warning_count)
    }
}

/// Deterministically chooses `2..=4` worker threads from arbitrary JPEG bytes
/// without consuming or altering the bitstream.
#[must_use]
pub fn parallel_threads_for_input(data: &[u8]) -> usize {
    let tail = usize::from(data.last().copied().unwrap_or(0));
    2 + (data.len().wrapping_add(tail) % 3)
}

/// Decodes `data` as `case` describes on a single thread; on success, returns
/// a sum over the metadata, every output sample, and the warning count.
///
/// # Errors
///
/// [`Stop`] when the image is too large or a call fails.
pub fn decode(data: &[u8], case: &Case) -> Result<u64, Stop> {
    decode_with_threads(data, case, 1).map(DecodeDigest::legacy_sum)
}

/// Decodes `data` as `case` describes using `threads` worker threads via
/// [`jpeg::Scanlines::for_each_row`] over the full remaining height so eligible
/// images (`>= 262,144` output pixels) enter `parallel.rs`.
///
/// # Errors
///
/// [`Stop`] when the image is too large or a call fails.
pub fn decode_with_threads(data: &[u8], case: &Case, threads: usize) -> Result<DecodeDigest, Stop> {
    let options = DecoderOptions {
        max_memory: None,
        fail_on_warning: case.fail_on_warning,
    };
    let mut decoder = Decoder::with_options(data, &options)?;
    let header = *decoder.header();
    let pixels = u64::from(header.width) * u64::from(header.height);
    if pixels == 0 || pixels > MAX_PIXELS {
        return Err(Stop::TooLarge);
    }
    let exif_len = decoder.exif().map_or(0, |exif| exif.len() as u64);
    let icc_sum = if let Some(icc) = decoder.icc_profile()? {
        icc.iter().map(|&byte| u64::from(byte)).sum::<u64>()
    } else {
        0
    };
    let output = OutputOptions {
        format: case.format,
        scale: case.scale,
        dct_method: case.dct_method,
        fancy_upsampling: case.fancy_upsampling,
        block_smoothing: case.block_smoothing,
    };
    let info = decoder.output_info(&output)?;
    if u64::from(info.width) * u64::from(info.height) > MAX_OUTPUT_PIXELS {
        return Err(Stop::TooLarge);
    }
    let mut scanlines = decoder.start(&output)?;
    scanlines.set_threads(threads);
    if case.crop && info.width >= 97 && info.height >= 75 {
        scanlines.crop(32, 65)?;
        scanlines.skip_rows(16)?;
    }
    let final_info = *scanlines.info();
    let row_bytes = final_info.row_bytes();
    let start_y = scanlines.next_row();
    let remaining = final_info.height.saturating_sub(start_y);

    let mut expected_y = start_y;
    let mut hash_a: u64 = 0xcbf2_9ce4_8422_2325;
    let mut hash_b: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut sample_sum: u64 = 0;
    let mut total_bytes: u64 = 0;

    let rows_decoded = scanlines
        .for_each_row::<()>(remaining, |y, row| {
            assert_eq!(y, expected_y, "out-of-order scanline delivery");
            assert_eq!(row.len(), row_bytes, "unexpected scanline length");
            expected_y += 1;
            total_bytes = total_bytes.wrapping_add(row.len() as u64);
            // Touch every output sample and fold into two independent hashes.
            for &sample in row {
                let s = u64::from(sample);
                sample_sum = sample_sum.wrapping_add(s);
                hash_a ^= s;
                hash_a = hash_a.wrapping_mul(0x0000_0100_0000_01b3);
                hash_b = hash_b
                    .wrapping_mul(0xbf58_476d_1ce4_e5b9)
                    .wrapping_add(s + 1);
            }
            hash_b ^= u64::from(y).wrapping_mul(0x94d0_49bb_1331_11eb);
            Ok(())
        })
        .map_err(|err| match err {
            StreamError::Decode(decode_err) => Stop::Error(decode_err),
            StreamError::Sink(()) => unreachable!("digest sink is infallible"),
        })?;
    let report = scanlines.finish()?;
    Ok(DecodeDigest {
        width: final_info.width,
        height: final_info.height,
        row_bytes,
        rows_decoded,
        total_bytes,
        hash_a,
        hash_b,
        sample_sum,
        exif_len,
        icc_sum,
        warning_count: report.warning_count,
    })
}

/// Full-pixel decode used only for diagnostic reporting on a parity mismatch
/// and in unit tests.
fn decode_pixels_with_threads(
    data: &[u8],
    case: &Case,
    threads: usize,
) -> Result<(Vec<u8>, u64), Stop> {
    let options = DecoderOptions {
        max_memory: None,
        fail_on_warning: case.fail_on_warning,
    };
    let mut decoder = Decoder::with_options(data, &options)?;
    let header = *decoder.header();
    let pixels = u64::from(header.width) * u64::from(header.height);
    if pixels == 0 || pixels > MAX_PIXELS {
        return Err(Stop::TooLarge);
    }
    let output = OutputOptions {
        format: case.format,
        scale: case.scale,
        dct_method: case.dct_method,
        fancy_upsampling: case.fancy_upsampling,
        block_smoothing: case.block_smoothing,
    };
    let info = decoder.output_info(&output)?;
    if u64::from(info.width) * u64::from(info.height) > MAX_OUTPUT_PIXELS {
        return Err(Stop::TooLarge);
    }
    let mut scanlines = decoder.start(&output)?;
    scanlines.set_threads(threads);
    if case.crop && info.width >= 97 && info.height >= 75 {
        scanlines.crop(32, 65)?;
        scanlines.skip_rows(16)?;
    }
    let final_info = *scanlines.info();
    let row_bytes = final_info.row_bytes();
    let remaining = final_info.height.saturating_sub(scanlines.next_row());
    let mut out = Vec::with_capacity(row_bytes.saturating_mul(remaining as usize));
    scanlines
        .for_each_row::<()>(remaining, |_, row| {
            out.extend_from_slice(row);
            Ok(())
        })
        .map_err(|err| match err {
            StreamError::Decode(decode_err) => Stop::Error(decode_err),
            StreamError::Sink(()) => unreachable!("vec sink is infallible"),
        })?;
    let report = scanlines.finish()?;
    Ok((out, report.warning_count))
}

/// Runs `case` with `threads == 1` and `threads == parallel_threads` (`2..=4`)
/// and asserts matching success/failure and byte-exact pixel and warning
/// parity (ADR 0006, ADR-0041, issue #499).
///
/// # Errors
///
/// Returns the shared [`Stop`] outcome when both serial and parallel paths
/// reject or skip the input.
///
/// # Panics
///
/// Panics if serial and parallel disagree on success/failure, decoded bytes,
/// dimensions, or warning count.
pub fn decode_and_verify_parallel(
    data: &[u8],
    case: &Case,
    parallel_threads: usize,
) -> Result<DecodeDigest, Stop> {
    let serial = decode_with_threads(data, case, 1);
    if matches!(serial, Err(Stop::TooLarge)) {
        return serial;
    }
    let parallel = decode_with_threads(data, case, parallel_threads);
    match (serial, parallel) {
        (Ok(s), Ok(p)) => {
            if s != p {
                let detail = match (
                    decode_pixels_with_threads(data, case, 1),
                    decode_pixels_with_threads(data, case, parallel_threads),
                ) {
                    (Ok((sp, sw)), Ok((pp, pw))) => {
                        let first_diff = sp
                            .iter()
                            .zip(pp.iter())
                            .enumerate()
                            .find(|(_, (a, b))| a != b)
                            .map(|(idx, (a, b))| (idx, *a, *b));
                        format!(
                            "serial_len={} parallel_len={} serial_warnings={sw} parallel_warnings={pw} first_diff={first_diff:?}",
                            sp.len(),
                            pp.len()
                        )
                    }
                    _ => format!("serial={s:?} parallel={p:?}"),
                };
                panic!(
                    "parallel JPEG parity mismatch for case {} at threads={parallel_threads}: {detail}",
                    case.name
                );
            }
            Ok(s)
        }
        (Err(Stop::Error(s_err)), Err(Stop::Error(p_err))) => {
            assert!(
                !matches!(s_err, jpeg::Error::InvalidArgument(_))
                    && !matches!(p_err, jpeg::Error::InvalidArgument(_)),
                "unexpected InvalidArgument in fuzz harness: serial={s_err:?} parallel={p_err:?}"
            );
            Err(Stop::Error(s_err))
        }
        (Ok(s), Err(Stop::Error(jpeg::Error::ThreadSpawn))) => Ok(s),
        (s, p) => {
            panic!(
                "parallel JPEG outcome mismatch for case {} at threads={parallel_threads}: serial={s:?} parallel={p:?}",
                case.name
            );
        }
    }
}

/// Runs every case on `data`; the fuzz target's body.
///
/// Selects `2..=4` threads deterministically from `data`. Any case whose
/// output can reach `parallel.rs`'s 262,144-pixel threshold, as well as the
/// default `rgb-islow-fancy` case on every input, is decoded both serially and
/// in parallel with byte-exact parity verification.
pub fn fuzz(data: &[u8]) {
    let threads = parallel_threads_for_input(data);
    let base_pixels = Decoder::new(data).ok().map_or(0, |d| {
        let h = d.header();
        u64::from(h.width) * u64::from(h.height)
    });
    for case in &CASES {
        let max_scaled_pixels = if case.scale.num >= case.scale.denom {
            let factor = u64::from(case.scale.num).div_ceil(u64::from(case.scale.denom.max(1)));
            base_pixels.saturating_mul(factor).saturating_mul(factor)
        } else {
            base_pixels
        };
        if max_scaled_pixels >= PARALLEL_PIXEL_THRESHOLD || case.name == "rgb-islow-fancy" {
            let _ = std::hint::black_box(decode_and_verify_parallel(data, case, threads));
        } else {
            let _ = std::hint::black_box(decode_with_threads(data, case, 1));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        CASES, Stop, decode, decode_and_verify_parallel, fuzz, parallel_threads_for_input,
    };
    use std::path::Path;

    fn read(path: &str) -> Vec<u8> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
        std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
    }

    /// Minimal valid YUV420 baseline JPEG generator (with optional DRI) used
    /// to test multi-threaded `parallel.rs` paths (>= 262,144 pixels).
    fn synth_yuv420_jpeg(width: u16, height: u16, restart_interval: u16) -> Vec<u8> {
        let mcu_cols = usize::from(width).div_ceil(16);
        let mcu_rows = usize::from(height).div_ceil(16);
        let total_mcus = mcu_cols * mcu_rows;
        let mut out = vec![0xFF, 0xD8];
        // DQT table 0.
        out.extend_from_slice(&[0xFF, 0xDB, 0x00, 67, 0x00]);
        out.extend_from_slice(&[16u8; 64]);
        // DHT DC table 0: 1-bit code `0` -> symbol 0.
        out.extend_from_slice(&[0xFF, 0xC4, 0x00, 20, 0x00, 1]);
        out.extend_from_slice(&[0u8; 15]);
        out.push(0x00);
        // DHT AC table 0: 1-bit code `0` -> symbol 0x00 (EOB).
        out.extend_from_slice(&[0xFF, 0xC4, 0x00, 20, 0x10, 1]);
        out.extend_from_slice(&[0u8; 15]);
        out.push(0x00);
        // SOF0.
        out.extend_from_slice(&[0xFF, 0xC0, 0x00, 17, 8]);
        out.extend_from_slice(&height.to_be_bytes());
        out.extend_from_slice(&width.to_be_bytes());
        out.extend_from_slice(&[3, 1, 0x22, 0, 2, 0x11, 0, 3, 0x11, 0]);
        if restart_interval > 0 {
            out.extend_from_slice(&[0xFF, 0xDD, 0x00, 0x04]);
            out.extend_from_slice(&restart_interval.to_be_bytes());
        }
        // SOS.
        out.extend_from_slice(&[0xFF, 0xDA, 0x00, 12, 3, 1, 0, 2, 0, 3, 0, 0, 63, 0]);
        let mut bit_buf = 0u32;
        let mut bit_count = 0u8;
        let mut rst = 0u8;
        let push_zero_bits = |buf: &mut Vec<u8>, bb: &mut u32, bc: &mut u8, count: u8| {
            *bb <<= count;
            *bc += count;
            while *bc >= 8 {
                *bc -= 8;
                let byte = ((*bb >> *bc) & 0xFF) as u8;
                buf.push(byte);
                if byte == 0xFF {
                    buf.push(0x00);
                }
            }
            *bb &= (1u32 << *bc) - 1;
        };
        let flush_ones = |buf: &mut Vec<u8>, bb: &mut u32, bc: &mut u8| {
            if *bc > 0 {
                let pad = 8 - *bc;
                let byte = ((*bb << pad) | ((1u32 << pad) - 1)) as u8;
                buf.push(byte);
                if byte == 0xFF {
                    buf.push(0x00);
                }
                *bb = 0;
                *bc = 0;
            }
        };
        for mcu in 0..total_mcus {
            push_zero_bits(&mut out, &mut bit_buf, &mut bit_count, 12);
            if restart_interval > 0
                && mcu + 1 < total_mcus
                && (mcu + 1).is_multiple_of(usize::from(restart_interval))
            {
                flush_ones(&mut out, &mut bit_buf, &mut bit_count);
                out.push(0xFF);
                out.push(0xD0 + (rst & 7));
                rst = (rst + 1) & 7;
            }
        }
        flush_ones(&mut out, &mut bit_buf, &mut bit_count);
        out.extend_from_slice(&[0xFF, 0xD9]);
        out
    }

    /// The names of the cases that finish on `data`.
    fn finishing(data: &[u8]) -> Vec<&'static str> {
        CASES
            .iter()
            .filter(|case| decode(data, case).is_ok())
            .map(|case| case.name)
            .collect()
    }

    #[test]
    fn a_ycbcr_image_finishes_every_case_but_cmyk() {
        let data = read("../upstream/libjpeg-turbo/testimages/testorig.jpg");
        let expected: Vec<_> = CASES
            .iter()
            .map(|case| case.name)
            .filter(|&name| name != "cmyk-fail-on-warning")
            .collect();
        assert_eq!(finishing(&data), expected);
        let cmyk = CASES
            .iter()
            .find(|case| case.name == "cmyk-fail-on-warning");
        assert!(matches!(
            decode(&data, cmyk.unwrap()),
            Err(Stop::Error(jpeg::Error::Library(_)))
        ));
    }

    #[test]
    fn a_cmyk_image_reaches_the_cmyk_case() {
        let data = read("../../../tests/fixtures/cmyk.jpg");
        assert!(finishing(&data).contains(&"cmyk-fail-on-warning"));
    }

    #[test]
    fn an_arithmetic_image_finishes() {
        let data = read("../upstream/libjpeg-turbo/testimages/testimgari.jpg");
        assert!(finishing(&data).contains(&"rgb-ifast-fastupsample"));
    }

    #[test]
    fn a_twelve_bit_image_is_an_error() {
        let data = read("../upstream/libjpeg-turbo/testimages/monkey12.jpg");
        assert_eq!(finishing(&data), Vec::<&str>::new());
    }

    #[test]
    fn non_jpeg_data_is_an_error() {
        assert_eq!(finishing(b""), Vec::<&str>::new());
        assert_eq!(finishing(b"\xff\xd8\xff"), Vec::<&str>::new());
    }

    #[test]
    fn parallel_threads_selector_covers_two_to_four() {
        let mut seen = [false; 5];
        for len in 0..16 {
            let t = parallel_threads_for_input(&vec![0u8; len]);
            assert!((2..=4).contains(&t));
            seen[t] = true;
        }
        assert!(seen[2] && seen[3] && seen[4]);
    }

    #[test]
    fn parallel_dri_and_non_dri_large_jpegs_match_serial_byte_for_byte() {
        for (label, data) in [
            ("dri-row-aligned", synth_yuv420_jpeg(640, 512, 40)),
            ("dri-odd-interval", synth_yuv420_jpeg(640, 512, 17)),
            ("no-dri-pipelined", synth_yuv420_jpeg(640, 512, 0)),
        ] {
            fuzz(&data);
            for case in &CASES {
                if case.name == "cmyk-fail-on-warning" {
                    continue;
                }
                for threads in [2, 3, 4] {
                    let digest = decode_and_verify_parallel(&data, case, threads)
                        .unwrap_or_else(|err| panic!("{label}/{} t={threads}: {err:?}", case.name));
                    assert!(digest.rows_decoded > 0);
                    assert!(digest.total_bytes > 0);
                }
            }
        }
    }

    #[test]
    fn corrupt_dri_marker_matches_serial_behavior() {
        let mut corrupt = synth_yuv420_jpeg(640, 512, 40);
        if let Some(pos) = corrupt.windows(2).position(|w| w == [0xFF, 0xD3]) {
            corrupt[pos + 1] = 0xD4;
        }
        fuzz(&corrupt);
        for threads in [2, 4] {
            let case = &CASES[1]; // rgb-islow-fancy
            let digest = decode_and_verify_parallel(&corrupt, case, threads)
                .expect("lenient corrupt DRI decode finishes cleanly");
            assert!(digest.warning_count > 0);
        }
    }

    /// Classifies every starting seed in `LIBJPEG_FUZZ_SEEDS`, written by
    /// `fuzz/seed_corpus.py`: each 8-bit seed must finish at least one case
    /// and pass serial-vs-parallel parity checks.
    #[test]
    fn seeds_are_classified() {
        let Some(root) = std::env::var_os("LIBJPEG_FUZZ_SEEDS") else {
            eprintln!("LIBJPEG_FUZZ_SEEDS is unset; no seeds classified");
            return;
        };
        let mut paths: Vec<_> = std::fs::read_dir(&root)
            .expect("the seed directory")
            .map(|entry| entry.expect("a seed").path())
            .collect();
        paths.sort();
        assert!(
            !paths.is_empty(),
            "no seeds in {}",
            Path::new(&root).display()
        );
        for path in paths {
            let data = std::fs::read(&path).expect("a seed");
            fuzz(&data);
            let finished = finishing(&data);
            let name = path.file_name().unwrap().to_string_lossy();
            println!(
                "seed {name}: {} of {} cases finish: {finished:?}",
                finished.len(),
                CASES.len()
            );
            if !name.contains("monkey12") {
                assert!(!finished.is_empty(), "seed {name} finishes no case");
            }
        }
    }
}
