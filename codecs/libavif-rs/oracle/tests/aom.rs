//! libaom returns the same packets, decoded frames, stream info, and errors as the original.
//!
//! By default, `build.rs` builds portable C libaom without SIMD and sets `AOM_SIMD_CAPS_MASK=0`
//! unless the caller sets a non-empty `AOM_SIMD_CAPS*` or links a native SIMD archive with
//! `ORACLE_AOM` (ADR-0041: scalar vs scalar, SIMD vs SIMD).

use std::cell::Cell;
use std::ffi::{c_int, c_uint};
use std::num::NonZero;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::thread;

use ::aom::{EncodeFlags, RateControlMode, SuperblockSize, TuneMetric, Usage};
use oracle::aom::{
    check_declarations, compare_stream_info, default_enc_config, link, Control, DecodeConfig,
    DecodeCount, DecoderPair, EncodeConfig, EncoderPair, FrameInput, PixelFormat, PortEncoder,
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

/// What [`moving_frame`] shows.
#[derive(Clone, Copy, Debug)]
enum Content {
    /// A texture that pans, with a bright disc that moves by itself.
    Pan,
    /// Blocks of different gray with soft edges, which turn and grow.
    Zoom,
    /// A scrolling pattern with four colors.
    Screen,
}

fn moving_frame(
    size: (u32, u32),
    depth: u32,
    format: PixelFormat,
    content: Content,
    time: u32,
) -> FrameInput {
    let noise = |x: u32, y: u32| (x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263)) >> 13;
    let sample = |x: u32, y: u32, plane: u32| match content {
        Content::Pan => {
            let (pan_x, pan_y) = (x + 3 * time, y + time);
            let texture = ((pan_x * 3 + pan_y * 2) % 160) / 2 + (((pan_x / 9) ^ (pan_y / 7)) & 31);
            let (dx, dy) = (x.abs_diff(30 + 5 * time), y.abs_diff(40 + 2 * time));
            let disc = if dx * dx + dy * dy < 500 { 60 } else { 0 };
            (110 + texture + disc + noise(pan_x, pan_y) % 9 - plane * 25).min(255)
        }
        Content::Zoom => {
            // In 1/1000 of a sample.
            let (scale, turn) = (1000 + 6 * time, 4 * time);
            let source_x = 1_000_000 + x * scale - y * turn;
            let source_y = 1_000_000 + x * turn + y * scale;
            let (column, row) = (source_x / 7000, source_y / 7000);
            let mix = |a: u32, b: u32, position: u32| {
                let b_part = (position % 7000).saturating_sub(6300);
                (a * (700 - b_part) + b * b_part) / 700
            };
            let gray = |row| {
                let gray = |column| noise(column, row) % 200;
                mix(gray(column), gray(column + 1), source_x)
            };
            20 + mix(gray(row), gray(row + 1), source_y) - 8 * plane
        }
        Content::Screen => {
            let glyph = (x / 2) ^ ((y + 8 * time) / 3);
            [240, 16, 90, 200][(glyph % 7 % 4) as usize] - 5 * plane
        }
    };
    let (shift_x, shift_y) = format.chroma_shift();
    let plane = |index: u32| {
        let (step_x, step_y) = match index {
            0 => (1, 1),
            _ => (1 << shift_x, 1 << shift_y),
        };
        let columns = (0..size.0).step_by(step_x);
        let rows = (0..size.1).step_by(step_y);
        let row = |y| columns.clone().map(move |x| sample(x, y, index));
        rows.flat_map(row).collect::<Vec<u32>>()
    };
    let width = size.0 as usize;
    let chroma_width = width.div_ceil(1 << shift_x);
    let strides = [width, chroma_width, chroma_width];
    let planes = match format {
        PixelFormat::Mono => [plane(0), Vec::new(), Vec::new()],
        _ => [plane(0), plane(1), plane(2)],
    };
    if depth == 8 {
        let planes = planes.map(|p| p.into_iter().map(|v| v as u8).collect());
        FrameInput::from_u8(size.0, size.1, format, planes, strides).unwrap()
    } else {
        let planes = planes.map(|p| p.into_iter().map(|v| (v << (depth - 8)) as u16).collect());
        FrameInput::from_u16(size.0, size.1, depth, format, planes, strides).unwrap()
    }
}

/// A sequence of [`moving_frame`]s and its settings.
#[derive(Clone, Copy, Debug)]
struct Sequence {
    usage: u32,
    end_usage: u32,
    speed: c_int,
    size: (u32, u32),
    /// The size of the second quarter of the frames.
    size_between: Option<(u32, u32)>,
    /// The size of the second half of the frames.
    new_size: Option<(u32, u32)>,
    depth: u32,
    format: PixelFormat,
    /// More than one thread also means 2x2 tiles.
    threads: u32,
    row_mt: bool,
    lag_in_frames: u32,
    content: Content,
    target_bitrate: u32,
    options: &'static [(&'static str, &'static str)],
}

const GOOD_QUALITY: Sequence = Sequence {
    usage: AOM_USAGE_GOOD_QUALITY,
    end_usage: AOM_Q,
    speed: 5,
    size: (178, 146),
    size_between: None,
    new_size: None,
    depth: 8,
    format: PixelFormat::I420,
    threads: 1,
    row_mt: true,
    lag_in_frames: 0,
    content: Content::Pan,
    target_bitrate: 300,
    options: &[],
};

const REALTIME: Sequence = Sequence {
    usage: AOM_USAGE_REALTIME,
    end_usage: AOM_CBR,
    speed: 7,
    ..GOOD_QUALITY
};

/// The second size gets lossless frames. The encoder then keeps the stripe boundary buffers of that
/// size for the third one, which is wider but lower.
const SHRINK_AND_GROW: Sequence = Sequence {
    end_usage: AOM_CBR,
    speed: 6,
    size: (144, 192),
    size_between: Some((48, 128)),
    new_size: Some((128, 64)),
    content: Content::Screen,
    target_bitrate: 600,
    ..GOOD_QUALITY
};

/// With another size, the original can read outside the layers of an image pyramid in the search for
/// global motion (libavif-rs ADR 0059, 2027-01-01).
const NO_GLOBAL_MOTION: &[(&str, &str)] = &[("enable-global-motion", "0")];

impl Sequence {
    const FRAMES: u32 = 8;

    fn config(&self, size: (u32, u32)) -> EncodeConfig {
        EncodeConfig {
            usage: self.usage,
            width: size.0,
            height: size.1,
            depth: self.depth,
            format: self.format,
            threads: self.threads,
            end_usage: self.end_usage,
            target_bitrate: self.target_bitrate,
            min_quantizer: 0,
            max_quantizer: 63,
            lag_in_frames: self.lag_in_frames,
            limit: 0,
            kf_max_dist: 9999,
            use_fixed_qp_offsets: 0,
        }
    }

    fn controls(&self) -> Vec<Control> {
        let mut controls = vec![Control::CpuUsed(self.speed), Control::CqLevel(30)];
        if self.threads > 1 {
            controls.push(Control::RowMt(self.row_mt));
            controls.extend([Control::TileColumns(1), Control::TileRows(1)]);
        }
        if self.usage == AOM_USAGE_REALTIME {
            controls.push(Control::AqMode(3));
        }
        if matches!(self.content, Content::Screen) {
            controls.extend([Control::TuneContent(1), Control::EnablePalette(true)]);
        }
        controls
    }

    fn size_at(&self, time: u32) -> (u32, u32) {
        let size = match time * 4 / Self::FRAMES {
            0 => None,
            1 => self.size_between,
            _ => self.new_size,
        };
        size.unwrap_or(self.size)
    }

    fn frame(&self, time: u32) -> FrameInput {
        let size = self.size_at(time);
        moving_frame(size, self.depth, self.format, self.content, time)
    }

    /// Calls `encode` with every frame, and before that `set_config` where the size changes.
    fn for_each_frame<T>(
        &self,
        encoder: &mut T,
        set_config: impl Fn(&mut T, &::aom::EncodeConfig) -> Result<(), c_int>,
        mut encode: impl FnMut(&mut T, &FrameInput, i64),
    ) {
        for time in 0..Self::FRAMES {
            if time > 0 && self.size_at(time) != self.size_at(time - 1) {
                let mut config = default_enc_config(self.usage).unwrap();
                self.config(self.size_at(time)).apply(&mut config);
                set_config(encoder, &config).unwrap();
            }
            encode(encoder, &self.frame(time), time.into());
        }
    }

    /// Encodes with both libraries, which must return the same packets, and decodes the result.
    fn compare(&self, prepare: impl Fn(&mut EncoderPair)) {
        let mut pair = EncoderPair::open(&self.config(self.size)).unwrap();
        for control in self.controls() {
            pair.control(control).unwrap();
        }
        for (name, value) in self.options {
            pair.set_option(name, value).unwrap();
        }
        prepare(&mut pair);
        let mut packets = Vec::new();
        self.for_each_frame(&mut pair, EncoderPair::set_config, |pair, frame, time| {
            packets.extend(pair.encode(Some(frame), time, 1, 0).unwrap());
        });
        packets.extend(pair.flush(Self::FRAMES.into()).unwrap());
        self.check_picture(packets.into_iter().map(|packet| packet.data));
    }

    /// Encodes with the port alone.
    fn encode_with_port(&self) -> Vec<Vec<u8>> {
        let mut config = default_enc_config(self.usage).unwrap();
        self.config(self.size).apply(&mut config);
        let mut encoder = PortEncoder::open(&config, self.depth > 8).unwrap();
        for control in self.controls() {
            encoder.control(control).unwrap();
        }
        let mut packets = Vec::new();
        self.for_each_frame(
            &mut encoder,
            PortEncoder::set_config,
            |encoder, frame, time| {
                packets.extend(encoder.encode(Some(frame), time, 1, 0).unwrap());
            },
        );
        loop {
            let tail = encoder.encode(None, Self::FRAMES.into(), 1, 0).unwrap();
            if tail.is_empty() {
                return packets.into_iter().map(|packet| packet.data).collect();
            }
            packets.extend(tail);
        }
    }

    /// Decodes with both libraries. Every frame must look like its input.
    fn check_picture(&self, packets: impl IntoIterator<Item = Vec<u8>>) {
        let mut pair = DecoderPair::open(&DecodeConfig::default()).unwrap();
        let mut frames = Vec::new();
        for packet in packets {
            frames.extend(pair.decode(Some(&packet)).unwrap());
        }
        frames.extend(pair.decode(None).unwrap());
        assert_eq!(frames.len(), Self::FRAMES as usize);
        for (time, frame) in (0..).zip(&frames) {
            let input = self.frame(time);
            assert_eq!(frame.size, (input.width(), input.height()));
            let psnr = input.psnr(frame);
            assert!(psnr >= 28.0, "frame {time} has a PSNR of {psnr:.1} dB");
        }
    }
}

fn for_each_sequence(sequences: &[Sequence], test: impl Fn(&Sequence)) {
    link();
    for sequence in sequences {
        if let Err(panic) = catch_unwind(AssertUnwindSafe(|| test(sequence))) {
            eprintln!("This was {sequence:?}.");
            resume_unwind(panic);
        }
    }
}

/// Longer sequences in larger frames than the random ones of [`encode_sequences_and_layers`].
#[test]
fn encode_sequences_with_tiles_and_threads() {
    let (good, realtime) = (GOOD_QUALITY, REALTIME);
    let sequences = [good, realtime].into_iter().flat_map(|sequence| {
        [PixelFormat::I420, PixelFormat::Mono]
            .into_iter()
            .flat_map(move |format| {
                [(1, (178, 146)), (4, (322, 200))].map(move |(threads, size)| Sequence {
                    format,
                    threads,
                    size,
                    lag_in_frames: if sequence.usage == AOM_USAGE_REALTIME {
                        0
                    } else {
                        6
                    },
                    ..sequence
                })
            })
    });
    for_each_sequence(&sequences.collect::<Vec<_>>(), |sequence| {
        sequence.compare(|_| ())
    });
}

/// Four tiles in three groups are two groups with two tiles each and one without tiles, and with
/// more groups than tiles every tile gets its own. The original writes headers for the groups
/// without tiles past the end of its buffer, so it gets the number of groups that have tiles.
#[test]
fn encode_more_tile_groups_than_used() {
    for (threads, used, groups) in [(1, "2", "3"), (4, "2", "3"), (4, "4", "9")] {
        let sequence = Sequence {
            threads,
            lag_in_frames: 6,
            ..GOOD_QUALITY
        };
        for_each_sequence(&[sequence], |sequence| {
            sequence.compare(|pair| {
                pair.control(Control::TileColumns(1)).unwrap();
                pair.control(Control::TileRows(1)).unwrap();
                pair.set_options("num-tile-groups", used, groups).unwrap();
            });
        });
    }
}

/// After a change to a smaller size, the encoder keeps its larger source buffers, and the new size
/// need not be a multiple of 8.
#[test]
fn encode_sequences_with_new_size() {
    let good = Sequence {
        new_size: Some((132, 108)),
        options: NO_GLOBAL_MOTION,
        ..GOOD_QUALITY
    };
    let global_motion = |size, new_size| Sequence {
        size,
        new_size: Some(new_size),
        speed: 3,
        options: &[],
        ..good
    };
    let realtime = Sequence {
        new_size: good.new_size,
        ..REALTIME
    };
    let threads = |sequence| Sequence {
        threads: 4,
        size: (322, 200),
        new_size: Some((240, 150)),
        ..sequence
    };
    for_each_sequence(
        &[
            good,
            threads(good),
            Sequence {
                format: PixelFormat::Mono,
                ..good
            },
            Sequence { depth: 10, ..good },
            // Here the search for global motion stays inside the buffers of the original. The
            // corners of 10-bit frames are still those of the old size.
            global_motion((178, 146), (176, 146)),
            Sequence {
                depth: 10,
                ..global_motion((256, 144), (256, 128))
            },
            Sequence {
                depth: 10,
                ..global_motion((256, 86), (256, 64))
            },
            Sequence {
                content: Content::Zoom,
                ..global_motion((46, 266), (46, 243))
            },
            // Blocks with a palette that are larger than the frame.
            Sequence {
                size: (71, 246),
                new_size: Some((52, 184)),
                content: Content::Screen,
                ..good
            },
            SHRINK_AND_GROW,
            realtime,
            threads(realtime),
            // A height for which the source has the smallest border.
            Sequence {
                size: (111, 298),
                new_size: Some((82, 222)),
                ..realtime
            },
            Sequence {
                size: (34, 236),
                new_size: Some((24, 176)),
                threads: 4,
                row_mt: false,
                speed: 9,
                ..realtime
            },
        ],
        |sequence| sequence.compare(|_| ()),
    );
}

/// The original reads or writes outside its buffers here, so there is nothing to compare with. The
/// port leaves out the global motion for these references, or allocates the stripe boundary buffers
/// again, and must return the same each time.
#[test]
fn encode_sequences_with_new_size_outside_the_original_buffers() {
    let sequence = Sequence {
        new_size: Some((132, 108)),
        ..GOOD_QUALITY
    };
    let sequences = [
        sequence,
        Sequence {
            depth: 10,
            ..sequence
        },
        Sequence {
            threads: 4,
            size: (322, 200),
            new_size: Some((240, 150)),
            ..sequence
        },
        // Here only single patches of the flow search are outside the reference.
        Sequence {
            size: (52, 140),
            new_size: Some((52, 78)),
            depth: 10,
            speed: 3,
            content: Content::Zoom,
            ..sequence
        },
        Sequence {
            size: (194, 141),
            size_between: Some((41, 109)),
            new_size: Some((134, 105)),
            content: Content::Pan,
            target_bitrate: 2000,
            ..SHRINK_AND_GROW
        },
    ];
    for_each_sequence(&sequences, |sequence| {
        let packets = sequence.encode_with_port();
        assert_eq!(packets, sequence.encode_with_port());
        sequence.check_picture(packets);
    });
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
