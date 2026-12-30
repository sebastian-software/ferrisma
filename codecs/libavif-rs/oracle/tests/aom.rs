//! libaom returns the same packets, decoded frames, stream info, and errors as the original.
//!
//! By default, `build.rs` builds portable C libaom without SIMD and sets `AOM_SIMD_CAPS_MASK=0`
//! unless the caller sets a non-empty `AOM_SIMD_CAPS*` or links a native SIMD archive with
//! `ORACLE_AOM` (ADR-0041: scalar vs scalar, SIMD vs SIMD).

use std::cell::Cell;
use std::ffi::{c_int, c_uint};
use std::num::NonZero;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::thread;

use ::aom::{EncodeFlags, RateControlMode, SuperblockSize, TuneMetric, Usage};
use oracle::aom::{
    check_declarations, compare_stream_info, default_enc_config, link, Control, DecodeConfig,
    DecodeCount, DecoderPair, EncodeConfig, EncoderPair, FrameInput, PixelFormat,
};

const AOM_VBR: u32 = RateControlMode::Vbr as u32;
const AOM_CBR: u32 = RateControlMode::Cbr as u32;
const AOM_CQ: u32 = RateControlMode::Cq as u32;
const AOM_Q: u32 = RateControlMode::Q as u32;
const AOM_USAGE_GOOD_QUALITY: u32 = Usage::GoodQuality as u32;
const AOM_USAGE_REALTIME: u32 = Usage::Realtime as u32;
const AOM_USAGE_ALL_INTRA: u32 = Usage::AllIntra as u32;
const AOM_TUNE_PSNR: u32 = TuneMetric::Psnr as u32;
const AOM_TUNE_SSIM: u32 = TuneMetric::Ssim as u32;
const AOM_TUNE_IQ: u32 = TuneMetric::Iq as u32;
const AOM_TUNE_SSIMULACRA2: u32 = TuneMetric::Ssimulacra2 as u32;
const AOM_SUPERBLOCK_SIZE_64X64: u32 = SuperblockSize::Size64x64 as u32;
const AOM_SUPERBLOCK_SIZE_128X128: u32 = SuperblockSize::Size128x128 as u32;
const AOM_SUPERBLOCK_SIZE_DYNAMIC: u32 = SuperblockSize::Dynamic as u32;
const AOM_EFLAG_FORCE_KF: u32 = EncodeFlags::FORCE_KEYFRAME.bits();
const AOM_EFLAG_NO_REF_GF: u32 = EncodeFlags::NO_REF_GF.bits();
const AOM_EFLAG_NO_REF_ARF: u32 = EncodeFlags::NO_REF_ARF.bits();
const AOM_EFLAG_NO_REF_BWD: u32 = EncodeFlags::NO_REF_BWD.bits();
const AOM_EFLAG_NO_REF_ARF2: u32 = EncodeFlags::NO_REF_ARF2.bits();
const AOM_EFLAG_NO_UPD_GF: u32 = EncodeFlags::NO_UPD_GF.bits();
const AOM_EFLAG_NO_UPD_ARF: u32 = EncodeFlags::NO_UPD_ARF.bits();
use oracle::streams::{damage, files, random_stream, File};
use oracle::{assert_often, for_each_case, Random};

#[test]
fn declarations_and_metadata_match_original() {
    link();
    check_declarations();
}

fn random_size(random: &mut Random) -> (u32, u32) {
    let end = if random.once_in(10) { 130 } else { 44 };
    (1 + random.below(end), 1 + random.below(end))
}

/// Applies a random mix of valid encoder controls and string options to both encoders.
fn apply_random_controls(
    pair: &mut EncoderPair,
    random: &mut Random,
    usage: u32,
    lossless: bool,
    cq_level: u32,
) {
    let speed = if usage == AOM_USAGE_REALTIME {
        random.pick(&[6, 7, 8, 9, 10])
    } else if random.once_in(30) {
        // Occasionally exercise the slowest preset on tiny frames.
        random.pick(&[2, 4])
    } else {
        random.pick(&[6, 7, 8, 9])
    };
    let _ = pair.control(Control::CpuUsed(speed));
    let _ = pair.control(Control::CqLevel(cq_level));
    if lossless {
        let _ = pair.control(Control::Lossless(true));
    }
    let tile_rows = random.pick(&[0, 0, 0, 1, 2]);
    let tile_cols = random.pick(&[0, 0, 0, 1, 2]);
    if tile_rows != 0 {
        let _ = pair.control(Control::TileRows(tile_rows));
    }
    if tile_cols != 0 {
        let _ = pair.control(Control::TileColumns(tile_cols));
    }
    if random.once_in(3) {
        let _ = pair.control(Control::RowMt(random.below(2) != 0));
    }
    let mut uses_variance_boost = false;
    if !lossless && random.once_in(2) {
        let tuning = if usage == AOM_USAGE_ALL_INTRA {
            random.pick(&[
                AOM_TUNE_PSNR,
                AOM_TUNE_SSIM,
                AOM_TUNE_IQ,
                AOM_TUNE_SSIMULACRA2,
            ])
        } else {
            random.pick(&[AOM_TUNE_PSNR, AOM_TUNE_SSIM])
        };
        uses_variance_boost = matches!(tuning, AOM_TUNE_IQ | AOM_TUNE_SSIMULACRA2);
        let _ = pair.control(Control::Tuning(tuning as c_int));
    }
    if usage == AOM_USAGE_ALL_INTRA && random.once_in(2) {
        let _ = pair.control(Control::SkipPostprocFiltering(true));
    }
    if random.once_in(3) {
        let _ = pair.control(Control::ColorPrimaries(random.pick(&[1, 2, 9, 12])));
        let _ = pair.control(Control::TransferCharacteristics(
            random.pick(&[1, 2, 13, 16]),
        ));
        let _ = pair.control(Control::MatrixCoefficients(random.pick(&[1, 2, 5, 6, 9])));
        let _ = pair.control(Control::ChromaSamplePosition(random.below(3) as c_int));
        let _ = pair.control(Control::ColorRange(random.below(2) as c_int));
    }
    if random.once_in(4) {
        let _ = pair.control(Control::EnableQm(true));
        // Avoid C's out-of-bounds qmatrix table read at qindex >= 254 with
        // enable-chroma-deltaq=1 and qm-max=15 in non-all-intra modes (ADR 0059,
        // 2026-12-25; tested explicitly in `crates/aom/tests/qmatrix_level.rs`).
        if usage != AOM_USAGE_ALL_INTRA {
            let _ = pair.control(Control::QmMax(14));
        }
    }
    if random.once_in(5) {
        let _ = pair.control(Control::EnableCdef(random.below(2) != 0));
    }
    if random.once_in(5) {
        let _ = pair.control(Control::EnableRestoration(random.below(2) != 0));
    }
    if random.once_in(5) {
        let _ = pair.control(Control::AqMode(random.below(4)));
    }
    if random.once_in(5) {
        let _ = pair.control(Control::DeltaqMode(random.pick(&[0, 1, 3])));
    }
    if random.once_in(5) {
        let _ = pair.control(Control::Sharpness(random.below(8)));
    }
    if random.once_in(5) {
        // `AOM_CONTENT_FILM` (2) initializes its grain seed from libc's global `rand()`,
        // which advances between the two encoders in one process. Film grain is covered
        // deterministically via `Control::FilmGrainTestVector` below.
        let _ = pair.control(Control::TuneContent(random.below(2) as c_int));
    }
    if random.once_in(5) {
        // Upstream variance boost (enabled by `AOM_TUNE_IQ` / `AOM_TUNE_SSIMULACRA2`) only
        // supports 64x64 superblocks and asserts `sb_size == BLOCK_64X64` in debug builds
        // (`upstream/aom/av1/encoder/allintra_vis.c:1081`).
        let sb_size = if uses_variance_boost {
            random.pick(&[AOM_SUPERBLOCK_SIZE_64X64, AOM_SUPERBLOCK_SIZE_DYNAMIC])
        } else {
            random.pick(&[
                AOM_SUPERBLOCK_SIZE_64X64,
                AOM_SUPERBLOCK_SIZE_128X128,
                AOM_SUPERBLOCK_SIZE_DYNAMIC,
            ])
        };
        let _ = pair.control(Control::SuperblockSize(sb_size));
    }
    if random.once_in(5) {
        let _ = pair.control(Control::EnablePalette(random.below(2) != 0));
    }
    if random.once_in(5) {
        let _ = pair.control(Control::EnableIntrabc(random.below(2) != 0));
    }
    if random.once_in(8) {
        let _ = pair.control(Control::FilmGrainTestVector(random.pick(&[1, 4, 9, 14])));
    }
    if random.once_in(4) {
        let (key, value) = random.pick(&[
            ("enable-tx64", "0"),
            ("reduced-tx-type-set", "1"),
            ("cdf-update-mode", "0"),
            ("frame-parallel", "1"),
            ("enable-chroma-deltaq", "1"),
        ]);
        let _ = pair.set_option(key, value);
    }
}

/// Decodes all encoded packets with both decoders and returns the number of decoded frames.
fn decode_packets(packets: &[Vec<u8>], config: &DecodeConfig) -> DecodeCount {
    let Some(mut pair) = DecoderPair::open(config) else {
        return DecodeCount::default();
    };
    for packet in packets {
        compare_stream_info(packet);
        let _ = pair.decode(Some(packet));
    }
    let _ = pair.decode(None);
    pair.count
}

#[test]
fn encode_still_and_decode() {
    let (encoded, decoded) = (Cell::new(0), Cell::new(0));
    for_each_case(250, |random| {
        let size = random_size(random);
        let depth = random.pick(&[8, 8, 10, 12]);
        let format = PixelFormat::random(random);
        let lossless = random.once_in(8);
        let cq_level = if lossless { 0 } else { random.below(64) };
        let end_usage = if lossless || !random.once_in(10) {
            AOM_Q
        } else {
            random.pick(&[AOM_CQ, AOM_VBR, AOM_CBR])
        };
        let (min_q, max_q) = if lossless {
            (0, 0)
        } else if end_usage == AOM_Q || end_usage == AOM_CQ {
            (0, 63)
        } else {
            (cq_level.saturating_sub(4), (cq_level + 4).min(63))
        };
        let config = EncodeConfig {
            usage: AOM_USAGE_ALL_INTRA,
            width: size.0,
            height: size.1,
            depth,
            format,
            threads: random.pick(&[1, 1, 2, 4]),
            end_usage,
            target_bitrate: random.pick(&[50, 200, 1000]),
            min_quantizer: min_q,
            max_quantizer: max_q,
            lag_in_frames: 0,
            limit: 1,
            kf_max_dist: 0,
            use_fixed_qp_offsets: 0,
        };
        let Ok(mut encoder) = EncoderPair::open(&config) else {
            return;
        };
        apply_random_controls(&mut encoder, random, config.usage, lossless, cq_level);
        let frame = FrameInput::random(random, size, depth, format);
        let Ok(mut packets) = encoder.encode(Some(&frame), 0, 1, 0) else {
            return;
        };
        let Ok(tail) = encoder.flush(1) else {
            return;
        };
        packets.extend(tail);
        let stream: Vec<Vec<u8>> = packets
            .into_iter()
            .filter(|pkt| !pkt.data.is_empty())
            .map(|pkt| pkt.data)
            .collect();
        if stream.is_empty() {
            return;
        }
        encoded.set(encoded.get() + 1);
        let dec = decode_packets(&stream, &DecodeConfig::default());
        assert_ne!(dec.frames, 0, "valid still frame produced no decoded frame");
        assert_eq!(dec.errors, 0);
        decoded.set(decoded.get() + dec.frames);
    });
    assert_often("encoded stills", &encoded, 200);
    assert_often("decoded stills", &decoded, 200);
}

#[test]
fn encode_sequences_and_layers() {
    let (sequences, layers, decoded) = (Cell::new(0), Cell::new(0), Cell::new(0));
    for_each_case(120, |random| {
        let size = (1 + random.below(40), 1 + random.below(40));
        let is_layered = random.once_in(3);
        let usage = if is_layered {
            AOM_USAGE_GOOD_QUALITY
        } else {
            random.pick(&[
                AOM_USAGE_GOOD_QUALITY,
                AOM_USAGE_GOOD_QUALITY,
                AOM_USAGE_REALTIME,
            ])
        };
        let depth = if usage == AOM_USAGE_REALTIME && !random.once_in(6) {
            8
        } else {
            random.pick(&[8, 8, 10, 12])
        };
        let format = if usage == AOM_USAGE_REALTIME && !random.once_in(6) {
            PixelFormat::I420
        } else {
            PixelFormat::random(random)
        };
        let frame_count = if is_layered {
            2 + random.below(3)
        } else {
            2 + random.below(4)
        };
        let cq_level = random.below(60);
        let end_usage = if is_layered {
            AOM_Q
        } else if usage == AOM_USAGE_REALTIME {
            random.pick(&[AOM_CBR, AOM_VBR, AOM_Q])
        } else {
            random.pick(&[AOM_Q, AOM_CQ, AOM_VBR, AOM_CBR])
        };
        let config = EncodeConfig {
            usage,
            width: size.0,
            height: size.1,
            depth,
            format,
            threads: random.pick(&[1, 1, 2]),
            end_usage,
            target_bitrate: random.pick(&[80, 300, 1200]),
            min_quantizer: 0,
            max_quantizer: 62,
            // Upstream temporal filtering (`lag_in_frames > 1`) uses 32x32/16x16 subblock
            // motion search and hits `temporal_filter.c:126` (`av1_is_subpelmv_in_range`) in
            // debug builds on frames smaller than 32x32.
            lag_in_frames: if is_layered
                || usage == AOM_USAGE_REALTIME
                || size.0 < 32
                || size.1 < 32
            {
                0
            } else {
                random.pick(&[0, 0, 2, 4])
            },
            limit: frame_count,
            kf_max_dist: random.pick(&[0, 2, 5]),
            use_fixed_qp_offsets: if is_layered && end_usage == AOM_Q {
                2
            } else {
                0
            },
        };
        let Ok(mut encoder) = EncoderPair::open(&config) else {
            return;
        };
        apply_random_controls(&mut encoder, random, usage, false, cq_level);
        if is_layered {
            let _ = encoder.control(Control::NumberSpatialLayers(frame_count as c_int));
        }
        let mut frame = FrameInput::random(random, size, depth, format);
        let mut stream = Vec::new();
        for index in 0..frame_count {
            if index > 0 {
                if random.once_in(3) {
                    frame = FrameInput::random(random, size, depth, format);
                } else {
                    frame.perturb(random);
                }
                if !is_layered && random.once_in(3) {
                    let new_cq = random.below(60);
                    if end_usage == AOM_Q || end_usage == AOM_CQ {
                        let _ = encoder.control(Control::CqLevel(new_cq));
                    } else if let Ok(mut updated) = default_enc_config(usage) {
                        // Upstream `rc_pick_q_and_bounds_no_stats` (`ratectrl.c:1750-1769`)
                        // asserts `q` stays inside `[best_quality, worst_quality]` in debug
                        // builds, and narrowing `rc_min_quantizer`/`rc_max_quantizer` mid-stream
                        // in VBR/CBR can leave `last_boosted_qindex` outside the new bounds.
                        // Reconfigure `rc_target_bitrate` when exercising `aom_codec_enc_config_set`.
                        let mut next = config.clone();
                        next.target_bitrate = random.pick(&[80, 300, 1200]);
                        next.apply(&mut updated);
                        let _ = encoder.set_config(&updated);
                    }
                }
            }
            let mut flags = 0;
            if is_layered {
                let _ = encoder.control(Control::SpatialLayerId(index as c_int));
                if index > 0 {
                    flags |= AOM_EFLAG_NO_REF_GF
                        | AOM_EFLAG_NO_REF_ARF
                        | AOM_EFLAG_NO_REF_BWD
                        | AOM_EFLAG_NO_REF_ARF2
                        | AOM_EFLAG_NO_UPD_GF
                        | AOM_EFLAG_NO_UPD_ARF;
                }
            } else if random.once_in(4) {
                flags |= AOM_EFLAG_FORCE_KF;
            }
            let Ok(packets) = encoder.encode(Some(&frame), i64::from(index), 1, flags) else {
                return;
            };
            for pkt in packets {
                if !pkt.data.is_empty() {
                    stream.push(pkt.data);
                }
            }
        }
        let Ok(tail) = encoder.flush(i64::from(frame_count)) else {
            return;
        };
        for pkt in tail {
            if !pkt.data.is_empty() {
                stream.push(pkt.data);
            }
        }
        if stream.is_empty() {
            return;
        }
        if is_layered {
            layers.set(layers.get() + 1);
        } else {
            sequences.set(sequences.get() + 1);
        }
        let dec = decode_packets(&stream, &DecodeConfig::default());
        assert_ne!(dec.frames, 0);
        assert_eq!(dec.errors, 0);
        decoded.set(decoded.get() + dec.frames);
        let rand_dec = decode_packets(&stream, &DecodeConfig::random(random));
        decoded.set(decoded.get() + rand_dec.frames);
    });
    assert_often("sequences", &sequences, 50);
    assert_often("layered streams", &layers, 20);
    assert_often("decoded frames", &decoded, 150);
}

#[test]
fn invalid_configs_and_options_match_original() {
    let (bad_configs, bad_options, bad_controls) = (Cell::new(0), Cell::new(0), Cell::new(0));
    for_each_case(100, |random| {
        let usage = random.pick(&[0, 1, 2, 3, 99]);
        let Ok(mut cfg) = default_enc_config(usage) else {
            bad_configs.set(bad_configs.get() + 1);
            return;
        };
        cfg.set_size(random.pick(&[0, 16, 65537]), random.pick(&[0, 16, 65537]))
            .set_profile(random.pick(&[0, 1, 2, 3, 9]))
            .set_bit_depth(random.pick(&[8, 10, 12, 16]))
            .set_input_bit_depth(random.pick(&[8, 10, 12, 16]))
            .set_quantizer_range(
                random.pick(&[0, 20, 64, 100]),
                random.pick(&[0, 10, 63, 100]),
            )
            .set_threads(random.pick(&[0, 1, 65, 999]));
        let high_bit_depth = cfg.bit_depth() > 8 && random.once_in(2);
        let Ok(mut pair) = EncoderPair::open_config(&cfg, high_bit_depth) else {
            bad_configs.set(bad_configs.get() + 1);
            return;
        };
        for _ in 0..4 {
            let (k, v) = random.pick(&[
                ("no-such-option", "1"),
                ("cpu-used", "99"),
                ("cpu-used", "not-a-number"),
                ("sharpness", "99"),
                ("tune", "invalid-metric"),
                ("aq-mode", "99"),
                ("end-usage", "bogus"),
                ("cq-level", "100"),
                ("tile-columns", "99"),
            ]);
            if pair.set_option(k, v).is_err() {
                bad_options.set(bad_options.get() + 1);
            }
        }
        for _ in 0..3 {
            let ctrl = match random.below(4) {
                0 => Control::CpuUsed(random.pick(&[-1, 11, 99])),
                1 => Control::CqLevel(random.pick(&[64, 100, 999])),
                2 => Control::Sharpness(random.pick(&[8, 50])),
                _ => Control::UnknownControl(1),
            };
            if pair.control(ctrl).is_err() {
                bad_controls.set(bad_controls.get() + 1);
            }
        }
    });
    assert_often("rejected configs", &bad_configs, 50);
    // Also exercise invalid options/controls on a guaranteed-valid encoder.
    let valid = EncodeConfig {
        usage: AOM_USAGE_ALL_INTRA,
        width: 16,
        height: 16,
        depth: 8,
        format: PixelFormat::I420,
        threads: 1,
        end_usage: AOM_Q,
        target_bitrate: 100,
        min_quantizer: 0,
        max_quantizer: 63,
        lag_in_frames: 0,
        limit: 1,
        kf_max_dist: 0,
        use_fixed_qp_offsets: 0,
    };
    let mut pair = EncoderPair::open(&valid).unwrap();
    for (k, v) in [
        ("no-such-option", "1"),
        ("cpu-used", "99"),
        ("sharpness", "not-a-number"),
        ("tune", "invalid"),
    ] {
        assert!(pair.set_option(k, v).is_err());
        bad_options.set(bad_options.get() + 1);
    }
    assert!(pair.set_option("auto-tiles", "1").is_ok());
    for (k, v) in [("tile-columns", "abc"), ("tile-rows", "-1")] {
        assert!(pair.set_option(k, v).is_err());
        bad_options.set(bad_options.get() + 1);
    }
    for ctrl in [
        Control::CpuUsed(99),
        Control::CqLevel(99),
        Control::Sharpness(99 as c_uint),
        Control::UnknownControl(0),
    ] {
        assert!(pair.control(ctrl).is_err());
        bad_controls.set(bad_controls.get() + 1);
    }
    assert_often("rejected options", &bad_options, 4);
    assert_often("rejected controls", &bad_controls, 4);
}

#[test]
fn decode_random_streams() {
    let (streams, frames) = (Cell::new(0), Cell::new(0));
    for_each_case(100, |random| {
        let packets = random_stream(random);
        if packets.is_empty() {
            return;
        }
        streams.set(streams.get() + 1);
        let base = decode_packets(&packets, &DecodeConfig::default());
        assert_ne!(base.frames, 0);
        assert_eq!(base.errors, 0);
        frames.set(frames.get() + base.frames);
        for _ in 0..3 {
            let config = DecodeConfig::random(random);
            let count = decode_packets(&packets, &config);
            frames.set(frames.get() + count.frames);
        }
    });
    assert_often("streams", &streams, 80);
    assert_often("frames", &frames, 200);
}

#[test]
fn decode_damaged_streams() {
    let (frames, errors) = (Cell::new(0), Cell::new(0));
    for_each_case(50, |random| {
        let packets = random_stream(random);
        if packets.is_empty() {
            return;
        }
        for _ in 0..15 {
            let mut damaged = packets.clone();
            damage(random, &mut damaged);
            damaged.retain(|packet| !packet.is_empty());
            let config = DecodeConfig {
                // Bound memory for damaged frame headers declaring huge dimensions.
                frame_size_limit: 1 << 20,
                ..DecodeConfig::random(random).for_damaged_streams()
            };
            let count = decode_packets(&damaged, &config);
            frames.set(frames.get() + count.frames);
            errors.set(errors.get() + count.errors);
        }
    });
    assert_often("frames", &frames, 100);
    assert_often("errors", &errors, 100);
}

#[test]
fn peek_stream_info_random_bytes() {
    let valid = Cell::new(0);
    for_each_case(10_000, |random| {
        // Sequence header of a 1x1 AV1 frame followed by random bytes.
        let mut data = b"\x12\0\x0a\x07\x38\0\x06\x10\x10\xd0\x69\x32\x0a\x1f\xf0".to_vec();
        for _ in 0..random.below(4) {
            let pos = 3 + random.below(9) as usize;
            data[pos] = random.bits() as u8;
        }
        let extra = random.below(40) as usize;
        data.extend(random.bytes(extra));
        if random.once_in(4) {
            let end = 1 + random.below(data.len() as u32) as usize;
            data.truncate(end);
        }
        valid.set(valid.get() + u32::from(compare_stream_info(&data)));
    });
    assert_often("valid headers", &valid, 100);
}

fn for_each_file(test: impl Fn(&File, &mut Random) -> DecodeCount + Sync) -> u32 {
    link();
    let files = files();
    let (next, failed, frames) = (AtomicUsize::new(0), AtomicU32::new(0), AtomicU32::new(0));
    let seed = std::env::var("ORACLE_SEED").map_or(0, |seed| seed.parse::<u64>().unwrap());
    thread::scope(|scope| {
        for _ in 0..thread::available_parallelism().map_or(1, NonZero::get) {
            scope.spawn(|| {
                while let Some((index, file)) = {
                    let index = next.fetch_add(1, Relaxed);
                    files.get(index).map(|file| (index, file))
                } {
                    let run = || test(file, &mut Random::new(seed << 32 | index as u64));
                    match catch_unwind(AssertUnwindSafe(run)) {
                        Ok(count) => {
                            frames.fetch_add(count.frames, Relaxed);
                        }
                        Err(_) => {
                            eprintln!("This was {}.", file.name);
                            failed.fetch_add(1, Relaxed);
                        }
                    }
                }
            });
        }
    });
    assert_eq!(failed.into_inner(), 0, "files are different");
    assert!(files.len() > 900, "only {} files", files.len());
    frames.into_inner()
}

#[test]
#[ignore = "needs the files that tools/import_dav1d.py --fetch downloads"]
fn decode_files_of_dav1d_tests() {
    let frames = for_each_file(|file, random| {
        let mut packets = file.packets();
        // Bound runtime on long video streams while still exercising every corpus file.
        packets.truncate(8);
        if packets.is_empty() {
            return DecodeCount::default();
        }
        let mut config = DecodeConfig {
            frame_size_limit: 4096 * 4096,
            ..DecodeConfig::random(random)
        };
        if file.name.starts_with("oss-fuzz") {
            config = config.for_damaged_streams();
        }
        decode_packets(&packets, &config)
    });
    assert!(frames > 1500, "only {frames} frames");
}
