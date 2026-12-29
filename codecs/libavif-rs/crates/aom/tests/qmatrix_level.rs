//! Quantization matrix levels at the top of the qindex range.
//!
//! With `enable-chroma-deltaq` the chroma qindex is the frame's plus 2. From
//! frame qindex 254 on, the C original maps that to one level more than
//! `qm-max`. For `qm-max` 15 this is level 16: C reads past its matrix tables
//! and signals level 0. The port uses and signals level 15 (ADR 0059).
#![cfg(all(feature = "encode", feature = "decode"))]

use aom::{
    DecodeConfig, Decoder, EncodeConfig, EncodeFlags, Encoder, Frame, Packet, PixelFormat,
    RateControlMode, Usage,
};

const WIDTH: usize = 66;
const HEIGHT: usize = 35;
const FRAMES: usize = 3;
const CHROMA_DELTA: [(&str, &str); 2] = [("enable-qm", "1"), ("enable-chroma-deltaq", "1")];

#[derive(Clone, Copy, Debug)]
struct Case {
    usage: Usage,
    format: PixelFormat,
    depth: usize,
    quantizer: u32,
    qm_min: u32,
    qm_max: u32,
}

const TOP: Case = Case {
    usage: Usage::GoodQuality,
    format: PixelFormat::I420,
    depth: 8,
    quantizer: 63,
    qm_min: 0,
    qm_max: 15,
};

/// Encodes a few frames, decodes each, requires the decoder to reconstruct the
/// encoder's picture, and returns the signaled Y, U, and V levels per frame.
fn signaled_levels(case: Case, options: &[(&str, &str)]) -> Vec<[i32; 3]> {
    let mut levels = Vec::new();
    let planes = case.format.plane_count();
    let high = case.depth > 8;
    let (shift_x, shift_y) = case.format.chroma_shift();

    let mut cfg = EncodeConfig::default_for(case.usage).unwrap();
    cfg.set_size(WIDTH as u32, HEIGHT as u32)
        .set_threads(1)
        .set_lag_in_frames(0)
        .set_end_usage(RateControlMode::Q)
        .set_quantizer_range(case.quantizer, case.quantizer)
        .set_bit_depth(case.depth as u32)
        .set_monochrome(case.format == PixelFormat::I400)
        .set_profile(match case.format {
            _ if case.depth == 12 => 2,
            PixelFormat::I422 => 2,
            PixelFormat::I444 => 1,
            PixelFormat::I400 | PixelFormat::I420 => 0,
        });
    let mut encoder = Encoder::open(&cfg).unwrap();

    let speed = if case.usage == Usage::Realtime { "8" } else { "5" };
    let numbers = [case.quantizer, case.qm_min, case.qm_max].map(|n| n.to_string());
    let fixed = [("cpu-used", speed), ("cq-level", numbers[0].as_str())];
    // `tune` resets the matrix range, so the range comes last.
    let range = [
        ("qm-min", numbers[1].as_str()),
        ("qm-max", numbers[2].as_str()),
    ];
    for (key, value) in fixed.iter().chain(options).chain(&range) {
        encoder
            .set_option(key, value)
            .unwrap_or_else(|e| panic!("{key}={value}: {e}"));
    }

    let mut decoder = Decoder::open(DecodeConfig {
        threads: 0,
        allow_lowbitdepth: false,
    })
    .unwrap();

    let plane_dims = |plane: usize| {
        if plane == 0 {
            (WIDTH, HEIGHT)
        } else {
            ((WIDTH + shift_x as usize) >> shift_x, (HEIGHT + shift_y as usize) >> shift_y)
        }
    };

    for frame_idx in 0..FRAMES {
        let mut frame_packets = Vec::new();
        if high {
            let mut bufs: [Vec<u16>; 3] = Default::default();
            let mut strides = [0usize; 3];
            for plane in 0..planes {
                let (pw, ph) = plane_dims(plane);
                strides[plane] = pw;
                let mut data = vec![0u16; pw * ph];
                for y in 0..ph {
                    for x in 0..pw {
                        let texture =
                            x * (7 + 6 * plane) + y * 31 + frame_idx * 53 + (x * y) % 61 * 3;
                        let value = texture % 256;
                        data[y * pw + x] = (value << (case.depth - 8)) as u16;
                    }
                }
                bufs[plane] = data;
            }
            let frame = Frame::from_u16(
                WIDTH as u32,
                HEIGHT as u32,
                case.format,
                [&bufs[0], &bufs[1], &bufs[2]],
                strides,
            )
            .unwrap();
            let mut packets = encoder
                .encode(&frame, frame_idx as i64, 1, EncodeFlags::NONE)
                .unwrap();
            while let Some(pkt) = packets.next_packet() {
                if let Packet::Frame(frame_pkt) = pkt {
                    frame_packets.push(frame_pkt.data.to_vec());
                }
            }
        } else {
            let mut bufs: [Vec<u8>; 3] = Default::default();
            let mut strides = [0usize; 3];
            for plane in 0..planes {
                let (pw, ph) = plane_dims(plane);
                strides[plane] = pw;
                let mut data = vec![0u8; pw * ph];
                for y in 0..ph {
                    for x in 0..pw {
                        let texture =
                            x * (7 + 6 * plane) + y * 31 + frame_idx * 53 + (x * y) % 61 * 3;
                        data[y * pw + x] = (texture % 256) as u8;
                    }
                }
                bufs[plane] = data;
            }
            let frame = Frame::from_u8(
                WIDTH as u32,
                HEIGHT as u32,
                case.format,
                [&bufs[0], &bufs[1], &bufs[2]],
                strides,
            )
            .unwrap();
            let mut packets = encoder
                .encode(&frame, frame_idx as i64, 1, EncodeFlags::NONE)
                .unwrap();
            while let Some(pkt) = packets.next_packet() {
                if let Packet::Frame(frame_pkt) = pkt {
                    frame_packets.push(frame_pkt.data.to_vec());
                }
            }
        }

        for data in frame_packets {
            decoder.decode(&data).unwrap();
            // The check of `aomenc --test-decode`.
            let encoded = encoder.reconstructed_samples(planes).unwrap();
            let decoded = decoder.reconstructed_samples(planes).unwrap();
            assert!(
                encoded == decoded,
                "the decoder reconstructs another picture: {case:?} {options:?} frame {frame_idx}"
            );
            levels.push(decoder.qmatrix_levels().expect("qmatrix enabled"));
        }
    }
    assert_eq!(levels.len(), FRAMES);
    levels
}

#[test]
fn chroma_level_past_the_tables_becomes_the_last_level() {
    for usage in [Usage::GoodQuality, Usage::Realtime] {
        for (format, depth) in [
            (PixelFormat::I400, 8),
            (PixelFormat::I420, 8),
            (PixelFormat::I422, 8),
            (PixelFormat::I444, 8),
            (PixelFormat::I420, 10),
            (PixelFormat::I422, 12),
        ] {
            for qm_min in [0, 15] {
                let case = Case {
                    usage,
                    format,
                    depth,
                    qm_min,
                    ..TOP
                };
                let levels = signaled_levels(case, &CHROMA_DELTA);
                assert_eq!(levels, [[15; 3]; FRAMES], "{case:?}");
            }
        }
    }
}

#[test]
fn adaptive_quantization_keeps_the_last_level() {
    for option in [
        ("aq-mode", "1"),
        ("aq-mode", "2"),
        ("aq-mode", "3"),
        ("deltaq-mode", "1"),
        ("deltaq-mode", "3"),
        ("enable-tx64", "0"),
    ] {
        let options = [CHROMA_DELTA[0], CHROMA_DELTA[1], option];
        assert_eq!(
            signaled_levels(TOP, &options),
            [[15; 3]; FRAMES],
            "{option:?}"
        );
    }
}

/// These levels are those of the C original.
#[test]
fn levels_inside_the_tables_do_not_change() {
    // One more than `qm-max`, but a valid level.
    let case = Case { qm_max: 14, ..TOP };
    assert_eq!(signaled_levels(case, &CHROMA_DELTA), [[14, 15, 15]; FRAMES]);
    let case = Case {
        qm_min: 5,
        qm_max: 9,
        ..TOP
    };
    assert_eq!(signaled_levels(case, &CHROMA_DELTA), [[9, 10, 10]; FRAMES]);
    // The next lower quantizer, and the top one without a chroma delta.
    let case = Case {
        quantizer: 62,
        ..TOP
    };
    assert_eq!(signaled_levels(case, &CHROMA_DELTA), [[15; 3]; FRAMES]);
    assert_eq!(signaled_levels(TOP, &CHROMA_DELTA[..1]), [[15; 3]; FRAMES]);
}

/// These levels are those of the C original too. The level functions for still
/// images and for the perceptual tunings limit their result themselves.
#[test]
fn all_intra_and_perceptual_tunings_do_not_change() {
    let case = Case {
        usage: Usage::AllIntra,
        ..TOP
    };
    assert_eq!(signaled_levels(case, &CHROMA_DELTA), [[4; 3]; FRAMES]);
    for (format, iq, ssimulacra2) in [
        (PixelFormat::I420, [4, 5, 5], [2, 5, 5]),
        (PixelFormat::I422, [4, 4, 4], [2, 4, 4]),
        (PixelFormat::I444, [4, 2, 2], [2, 2, 2]),
    ] {
        let case = Case { format, ..TOP };
        for (tune, expected) in [("iq", iq), ("ssimulacra2", ssimulacra2)] {
            let options = [("tune", tune), CHROMA_DELTA[0], CHROMA_DELTA[1]];
            assert_eq!(
                signaled_levels(case, &options),
                [expected; FRAMES],
                "{format:?} {tune}"
            );
        }
    }
}
