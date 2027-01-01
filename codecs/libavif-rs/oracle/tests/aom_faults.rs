//! Deterministic allocation-failure sweeps for `ferrisma-libaom` encode and
//! decode paths, mirroring `dav1d_faults.rs`.
//!
//! Under AddressSanitizer (`nightly-avif.yml` and `avif-deep.yml`), every
//! injected allocation failure is also verified to unwind cleanly without
//! leaking memory or touching freed pointers.
//!
//! These errors are not compared one-to-one with the original C library because
//! allocation counts differ across wrappers.

use std::cell::Cell;
use std::sync::{Mutex, MutexGuard, PoisonError};

use ::aom::faults::fail_after;
use ::aom::{
    DecodeConfig, Decoder, DecoderControl, EncodeConfig, EncodeFlags, Encoder, EncoderControl,
    Error, ErrorCode, Frame, Packet, PixelFormat, Usage,
};
use oracle::streams::random_stream;
use oracle::{assert_often, for_each_case};

/// Serializes tests that share the process-global fault counter and always
/// disables fault injection when dropped.
struct FaultGuard<'a> {
    _lock: MutexGuard<'a, ()>,
}

impl FaultGuard<'_> {
    fn acquire() -> Self {
        static FAULTS: Mutex<()> = Mutex::new(());
        let lock = FAULTS.lock().unwrap_or_else(PoisonError::into_inner);
        fail_after(u64::MAX, u64::MAX);
        Self { _lock: lock }
    }

    fn set(&self, calls: u64, period: u64) {
        fail_after(calls, period);
    }

    fn clear(&self) {
        fail_after(u64::MAX, u64::MAX);
    }
}

impl Drop for FaultGuard<'_> {
    fn drop(&mut self) {
        fail_after(u64::MAX, u64::MAX);
    }
}

fn encode_once(bit_depth: u32, threads: u32) -> Result<Vec<u8>, Error> {
    let mut cfg = EncodeConfig::default_for(Usage::AllIntra)?;
    cfg.set_size(32, 32)
        .set_bit_depth(bit_depth)
        .set_threads(threads)
        .set_limit(1)
        .set_lag_in_frames(0);
    let mut encoder = Encoder::open(&cfg)?;
    encoder.set_control(EncoderControl::CpuUsed(8))?;
    encoder.set_control(EncoderControl::CqLevel(32))?;

    let mut bitstream = Vec::new();
    if bit_depth == 8 {
        let y: Vec<u8> = (0..(32 * 32)).map(|i| ((i * 7 + 31) % 251) as u8).collect();
        let u = vec![128u8; 16 * 16];
        let v = vec![128u8; 16 * 16];
        let frame = Frame::from_u8(32, 32, PixelFormat::I420, [&y, &u, &v], [32, 16, 16])?;
        let mut packets = encoder.encode(&frame, 0, 1, EncodeFlags::NONE)?;
        while let Some(pkt) = packets.next_packet() {
            if let Packet::Frame(fp) = pkt {
                bitstream.extend_from_slice(fp.data);
            }
        }
    } else {
        let y: Vec<u16> = (0..(32 * 32))
            .map(|i| ((i * 19 + 100) % 1020) as u16)
            .collect();
        let u = vec![512u16; 16 * 16];
        let v = vec![512u16; 16 * 16];
        let frame = Frame::from_u16(32, 32, PixelFormat::I420, [&y, &u, &v], [32, 16, 16])?;
        let mut packets = encoder.encode(&frame, 0, 1, EncodeFlags::NONE)?;
        while let Some(pkt) = packets.next_packet() {
            if let Packet::Frame(fp) = pkt {
                bitstream.extend_from_slice(fp.data);
            }
        }
    }
    {
        let mut packets = encoder.flush(-1, 0, EncodeFlags::NONE)?;
        while let Some(pkt) = packets.next_packet() {
            if let Packet::Frame(fp) = pkt {
                bitstream.extend_from_slice(fp.data);
            }
        }
    }
    Ok(bitstream)
}

fn decode_packets(packets: &[Vec<u8>], threads: u32) -> (Vec<Vec<u8>>, Vec<Error>) {
    let mut errors = Vec::new();
    let mut decoder = match Decoder::open(DecodeConfig {
        threads,
        allow_lowbitdepth: true,
    }) {
        Ok(decoder) => decoder,
        Err(error) => return (Vec::new(), vec![error]),
    };
    let mut pictures = Vec::new();
    for packet in packets {
        match decoder.decode(packet) {
            Ok(()) => loop {
                match decoder.next_picture() {
                    Ok(Some(picture)) => {
                        if let Some(y) = picture.plane(0) {
                            let mut bytes =
                                Vec::with_capacity(y.height() * y.width() * y.sample_bytes());
                            for row in 0..y.height() {
                                bytes.extend_from_slice(y.row(row));
                            }
                            pictures.push(bytes);
                        }
                    }
                    Ok(None) => break,
                    Err(error) => {
                        errors.push(error);
                        break;
                    }
                }
            },
            Err(error) => {
                errors.push(error);
                break;
            }
        }
        if !errors.is_empty() {
            break;
        }
    }
    if errors.is_empty() {
        if let Err(error) = decoder.flush() {
            errors.push(error);
        } else {
            loop {
                match decoder.next_picture() {
                    Ok(Some(picture)) => {
                        if let Some(y) = picture.plane(0) {
                            let mut bytes =
                                Vec::with_capacity(y.height() * y.width() * y.sample_bytes());
                            for row in 0..y.height() {
                                bytes.extend_from_slice(y.row(row));
                            }
                            pictures.push(bytes);
                        }
                    }
                    Ok(None) => break,
                    Err(error) => {
                        errors.push(error);
                        break;
                    }
                }
            }
        }
    }
    (pictures, errors)
}

/// Sweeps every allocation during `Encoder::open` (8-bit and 10-bit, single-
/// and multi-threaded, with and without lookahead) to verify clean error
/// propagation without leaks.
#[test]
fn encoder_opens_completely_or_not_at_all() {
    let guard = FaultGuard::acquire();
    for (usage, bit_depth, threads, lag) in [
        (Usage::AllIntra, 8, 1, 0),
        (Usage::AllIntra, 8, 2, 0),
        (Usage::AllIntra, 10, 1, 0),
        // This one also creates the first-pass encoder for the lookahead.
        (Usage::GoodQuality, 8, 1, 19),
    ] {
        let mut cfg = EncodeConfig::default_for(usage).unwrap();
        cfg.set_size(32, 32)
            .set_bit_depth(bit_depth)
            .set_threads(threads)
            .set_lag_in_frames(lag);
        if usage == Usage::AllIntra {
            cfg.set_limit(1);
        }

        let mut failures = 0u64;
        loop {
            guard.set(failures, u64::MAX);
            let result = Encoder::open(&cfg);
            guard.clear();
            match result {
                Ok(_) => break,
                Err(_) => failures += 1,
            }
            assert!(
                failures < 4096,
                "Encoder::open({usage:?}, depth={bit_depth}, threads={threads}) never succeeded"
            );
        }
        assert!(
            failures >= 3,
            "expected at least 3 heap allocations in Encoder::open, saw {failures}"
        );

        // A clean open afterwards must succeed.
        Encoder::open(&cfg).unwrap();
    }
}

/// Sweeps every allocation during `Decoder::open` (single- and multi-threaded)
/// to verify clean error propagation without leaks.
#[test]
fn decoder_opens_completely_or_not_at_all() {
    let guard = FaultGuard::acquire();
    for threads in [1, 2, 4] {
        let mut failures = 0u64;
        loop {
            guard.set(failures, u64::MAX);
            let result = Decoder::open(DecodeConfig {
                threads,
                allow_lowbitdepth: true,
            });
            guard.clear();
            match result {
                Ok(_) => break,
                Err(_) => failures += 1,
            }
            assert!(
                failures < 1024,
                "Decoder::open(threads={threads}) never succeeded"
            );
        }
        assert!(
            failures >= 1,
            "expected at least 1 heap allocation in Decoder::open, saw {failures}"
        );

        Decoder::open(DecodeConfig {
            threads,
            allow_lowbitdepth: true,
        })
        .unwrap();
    }
}

/// Injects single-shot allocation failures across full encode cycles (8-bit
/// and 10-bit, single- and multi-threaded) and verifies deterministic recovery.
#[test]
fn encode_allocation_fault_sweep() {
    let guard = FaultGuard::acquire();
    for (bit_depth, threads) in [(8, 1), (8, 2), (10, 1)] {
        let baseline = encode_once(bit_depth, threads).unwrap();
        assert!(!baseline.is_empty());

        let mut error_count = 0usize;
        let mut first_success = None;
        for call in 0..200u64 {
            guard.set(call, u64::MAX);
            let result = encode_once(bit_depth, threads);
            guard.clear();
            match result {
                Ok(bitstream) => {
                    assert_eq!(bitstream, baseline);
                    first_success = Some(call);
                    break;
                }
                Err(_) => error_count += 1,
            }
        }
        assert!(
            error_count >= 5,
            "expected at least 5 failing allocation points in encode(depth={bit_depth}, threads={threads}), saw {error_count}"
        );
        // Probe deeper allocation points if encoding makes more than 200 calls.
        if first_success.is_none() {
            for step in (200..2000u64).step_by(37) {
                guard.set(step, u64::MAX);
                let result = encode_once(bit_depth, threads);
                guard.clear();
                if let Ok(bitstream) = result {
                    assert_eq!(bitstream, baseline);
                    break;
                }
            }
        }
        assert_eq!(encode_once(bit_depth, threads).unwrap(), baseline);
    }
}

/// Injects deterministic and periodic allocation failures while decoding both
/// locally encoded frames and random AV1 streams.
#[test]
fn decode_allocation_fault_sweep() {
    let guard = FaultGuard::acquire();

    // 1. Exhaustive early-allocation sweep on 8-bit and 10-bit frames.
    for (bit_depth, threads) in [(8, 1), (10, 1), (8, 2)] {
        let packet = encode_once(bit_depth, 1).unwrap();
        let packets = [packet];
        let (expected, errors) = decode_packets(&packets, threads);
        assert!(errors.is_empty());
        assert_eq!(expected.len(), 1);

        let mut saw_error = 0usize;
        for call in 0..128u64 {
            guard.set(call, u64::MAX);
            let (pictures, errors) = decode_packets(&packets, threads);
            guard.clear();
            if errors.is_empty() {
                assert_eq!(pictures, expected);
                break;
            }
            saw_error += 1;
        }
        assert!(
            saw_error >= 3,
            "expected at least 3 failing allocation points in decode(depth={bit_depth}, threads={threads}), saw {saw_error}"
        );
        let (recovered, errors) = decode_packets(&packets, threads);
        assert!(errors.is_empty());
        assert_eq!(recovered, expected);
    }

    // 2. Randomized single-shot and periodic fault sweep across random streams.
    let (at_start, later, survived) = (Cell::new(0), Cell::new(0), Cell::new(0));
    for_each_case(12, |random| {
        let packets = random_stream(random);
        if packets.is_empty() {
            return;
        }
        let threads = random.pick(&[1, 1, 2]);
        let (expected, errors) = decode_packets(&packets, threads);
        assert!(errors.is_empty());
        for _ in 0..12 {
            let bound = random.pick(&[15, 60, 200]);
            let calls = u64::from(random.below(bound));
            let period = match random.below(3) {
                0 => u64::from(random.below(40)),
                _ => u64::MAX,
            };
            guard.set(calls, period);
            let (pictures, errors) = decode_packets(&packets, threads);
            guard.clear();
            let count = match (pictures.is_empty(), errors.is_empty()) {
                (true, false) => &at_start,
                (false, false) => {
                    assert!(pictures.len() <= expected.len());
                    assert_eq!(pictures.as_slice(), &expected[..pictures.len()]);
                    &later
                }
                (_, true) => {
                    assert_eq!(pictures, expected);
                    &survived
                }
            };
            count.set(count.get() + 1);
        }
        let (pictures, errors) = decode_packets(&packets, threads);
        assert!(errors.is_empty());
        assert_eq!(pictures, expected);
    });
    assert_often("errors before the first picture", &at_start, 20);
    assert_often("streams without an effect", &survived, 10);
    let _ = later.get();
}

/// Film-grain buffer allocation failures during `Decoder::next_picture()` must
/// report `ErrorCode::OutOfMemory` (ADR-0042), never `Ok(None)` or
/// `ErrorCode::CorruptFrame`.
#[test]
fn film_grain_allocation_failure_reports_out_of_memory() {
    let guard = FaultGuard::acquire();

    let mut cfg = EncodeConfig::default_for(Usage::AllIntra).unwrap();
    cfg.set_size(32, 32)
        .set_threads(1)
        .set_limit(1)
        .set_lag_in_frames(0);
    let mut encoder = Encoder::open(&cfg).unwrap();
    encoder.set_control(EncoderControl::CpuUsed(8)).unwrap();
    encoder.set_control(EncoderControl::CqLevel(32)).unwrap();
    encoder
        .set_control(EncoderControl::FilmGrainTestVector(1))
        .unwrap();

    let y: Vec<u8> = (0..(32 * 32)).map(|i| ((i * 7 + 31) % 251) as u8).collect();
    let u = vec![128u8; 16 * 16];
    let v = vec![128u8; 16 * 16];
    let frame = Frame::from_u8(32, 32, PixelFormat::I420, [&y, &u, &v], [32, 16, 16]).unwrap();

    let mut bitstream = Vec::new();
    {
        let mut packets = encoder.encode(&frame, 0, 1, EncodeFlags::NONE).unwrap();
        while let Some(pkt) = packets.next_packet() {
            if let Packet::Frame(fp) = pkt {
                bitstream.extend_from_slice(fp.data);
            }
        }
    }
    {
        let mut packets = encoder.flush(-1, 0, EncodeFlags::NONE).unwrap();
        while let Some(pkt) = packets.next_packet() {
            if let Packet::Frame(fp) = pkt {
                bitstream.extend_from_slice(fp.data);
            }
        }
    }
    assert!(!bitstream.is_empty());

    let (baseline, errors) = decode_packets(std::slice::from_ref(&bitstream), 1);
    assert!(errors.is_empty());
    assert_eq!(baseline.len(), 1);

    // Sweep every allocation inside `next_picture()` (both `aom_img_alloc_with_cb`
    // at call 0 and `alloc_arrays` inside `av1_add_film_grain` at subsequent calls).
    let mut oom_count = 0usize;
    for call in 0..128u64 {
        let mut decoder = Decoder::open(DecodeConfig {
            threads: 1,
            allow_lowbitdepth: true,
        })
        .unwrap();
        decoder.decode(&bitstream).unwrap();

        guard.set(call, u64::MAX);
        let outcome = decoder.next_picture();
        guard.clear();

        match outcome {
            Ok(Some(pic)) => {
                let plane = pic.plane(0).expect("Y plane");
                let mut bytes = Vec::with_capacity(plane.height() * plane.width());
                for row in 0..plane.height() {
                    bytes.extend_from_slice(plane.row(row));
                }
                assert_eq!(bytes, baseline[0]);
                break;
            }
            Ok(None) => panic!("call={call}: film-grain OOM silently returned Ok(None)"),
            Err(err) => {
                assert_eq!(
                    err.code(),
                    ErrorCode::OutOfMemory,
                    "call={call}: expected OutOfMemory, got {err:?}"
                );
                oom_count += 1;
            }
        }
    }
    assert!(
        oom_count >= 2,
        "expected at least 2 film-grain OOM points (frame buffer + grain arrays), saw {oom_count}"
    );
}

/// Option-string allocation in `Encoder::set_option()` must flow through the
/// codec allocator so allocation failures return `ErrorCode::OutOfMemory`.
#[test]
fn set_option_allocation_failure_reports_out_of_memory() {
    let guard = FaultGuard::acquire();
    let mut cfg = EncodeConfig::default_for(Usage::AllIntra).unwrap();
    cfg.set_size(32, 32)
        .set_threads(1)
        .set_limit(1)
        .set_lag_in_frames(0);
    let mut encoder = Encoder::open(&cfg).unwrap();

    guard.set(0, u64::MAX);
    let err = encoder
        .set_option("no-such-option", "1")
        .expect_err("expected OutOfMemory on injected set_option allocation failure");
    guard.clear();
    assert_eq!(err.code(), ErrorCode::OutOfMemory);
}

fn is_out_of_memory<T>(result: Result<T, Error>) -> bool {
    result.is_err_and(|err| err.code() == ErrorCode::OutOfMemory)
}

/// An encoder that ran out of memory may lack buffers. Using it again must
/// repeat the error and must not reach the codec, which would crash.
#[test]
fn encoder_repeats_out_of_memory() {
    let guard = FaultGuard::acquire();
    let (w, h) = (160usize, 96usize);
    let y: Vec<u8> = (0..w * h).map(|i| ((i * 7 + 31) % 251) as u8).collect();
    let chroma = vec![128u8; w * h / 4];
    let frame = Frame::from_u8(
        w as u32,
        h as u32,
        PixelFormat::I420,
        [&y, &chroma, &chroma],
        [w, w / 2, w / 2],
    )
    .unwrap();

    for (usage, threads, lag) in [
        (Usage::AllIntra, 1, 0),
        (Usage::GoodQuality, 2, 3),
        (Usage::Realtime, 1, 0),
    ] {
        let mut cfg = EncodeConfig::default_for(usage).unwrap();
        cfg.set_size(w as u32, h as u32)
            .set_threads(threads)
            .set_lag_in_frames(lag);
        let mut failures = 0;
        for call in (0..1200u64).step_by(7) {
            let mut encoder = Encoder::open(&cfg).unwrap();
            encoder.set_control(EncoderControl::CpuUsed(8)).unwrap();

            guard.set(call, u64::MAX);
            let mut failed = false;
            for pts in 0..3 {
                failed = failed || encoder.encode(&frame, pts, 1, EncodeFlags::NONE).is_err();
            }
            failed = failed || encoder.flush(-1, 0, EncodeFlags::NONE).is_err();
            guard.clear();
            if !failed {
                break;
            }
            failures += 1;

            let none = EncodeFlags::NONE;
            assert!(is_out_of_memory(encoder.flush(-1, 0, none)), "{call}");
            assert!(is_out_of_memory(encoder.encode(&frame, 3, 1, none)));
            assert!(is_out_of_memory(encoder.set_config(&cfg)));
            assert!(is_out_of_memory(encoder.set_option("cpu-used", "7")));
            let control = EncoderControl::CpuUsed(7);
            assert!(is_out_of_memory(encoder.set_control(control)));
            assert!(is_out_of_memory(encoder.reconstructed_samples(3)));
        }
        assert!(failures >= 5, "{usage:?}: only {failures} failures");
    }
}

/// The same for a decoder, with one and with several threads.
#[test]
fn decoder_repeats_out_of_memory() {
    let guard = FaultGuard::acquire();
    let failures = Cell::new(0);
    for_each_case(12, |random| {
        let packets = random_stream(random);
        let threads = random.pick(&[1, 2, 4]);
        for _ in 0..12 {
            let mut decoder = Decoder::open(DecodeConfig {
                threads,
                allow_lowbitdepth: true,
            })
            .unwrap();
            guard.set(u64::from(random.below(60)), u64::MAX);
            let failed = packets
                .iter()
                .any(|packet| is_out_of_memory(decoder.decode(packet)));
            guard.clear();
            if !failed {
                continue;
            }
            failures.set(failures.get() + 1);

            for packet in &packets {
                assert!(is_out_of_memory(decoder.decode(packet)));
                assert!(is_out_of_memory(decoder.next_picture()));
            }
            assert!(is_out_of_memory(decoder.flush()));
            assert!(is_out_of_memory(decoder.stream_info()));
            let control = DecoderControl::RowMt(true);
            assert!(is_out_of_memory(decoder.set_control(control)));
        }
    });
    assert_often("decoders without memory", &failures, 20);
}
