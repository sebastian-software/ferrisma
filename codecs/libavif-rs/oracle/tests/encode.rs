//! The files that both encoders write are the same, and so are their errors.

use std::cell::Cell;

use avif::safe::{self, AddImageFlags};
use oracle::original::{self, Output};
use oracle::{
    assert_often, for_each_case, port, random_image, random_planes, Look, Outcome, Random,
};

const CODECS: [safe::CodecChoice; 3] = [
    safe::CodecChoice::Auto,
    safe::CodecChoice::Aom,
    safe::CodecChoice::Dav1d,
];

/// The settings of an encoder. The numbers are those of the C API.
#[derive(Clone, Debug)]
struct Settings {
    codec: usize,
    max_threads: i32,
    speed: i32,
    quality: i32,
    quality_alpha: i32,
    keyframe_interval: i32,
    timescale: u64,
    repetition_count: i32,
    creation_time: u64,
    modification_time: u64,
    tiles: (i32, i32),
    auto_tiling: bool,
    extra_layers: u32,
}

impl Settings {
    fn random(random: &mut Random) -> Self {
        let mut quality = || match random.below(8) {
            0 => -1,
            1 => 100,
            _ => random.below(101) as i32,
        };
        let (quality, quality_alpha) = (quality(), quality());
        Self {
            codec: if random.once_in(60) {
                2
            } else {
                random.below(2) as usize
            },
            max_threads: random.pick(&[1, 1, 1, 2]),
            // The slow ones only take time.
            speed: random.pick(&[6, 7, 8, 9, 10, 10, 10]),
            quality,
            quality_alpha,
            keyframe_interval: random.pick(&[0, 0, 1, 2, 3]),
            timescale: random.pick(&[1, 30, 1000, 90000]),
            repetition_count: random.pick(&[-2, -1, 0, 1, 5]),
            // Non-zero modification_time avoids wall-clock timestamps in sequences.
            creation_time: if random.once_in(3) {
                0
            } else {
                1 + u64::from(random.bits() as u32)
            },
            modification_time: 1 + u64::from(random.bits() as u32),
            tiles: (random.pick(&[0, 0, 0, 1, 6]), random.pick(&[0, 0, 0, 1, 6])),
            auto_tiling: random.once_in(4),
            extra_layers: 0,
        }
    }

    fn apply_to_original(&self, encoder: &mut original::Encoder) {
        let encoder = encoder.get();
        encoder.codecChoice = self.codec as u32;
        encoder.maxThreads = self.max_threads;
        encoder.speed = self.speed;
        encoder.quality = self.quality;
        encoder.qualityAlpha = self.quality_alpha;
        encoder.keyframeInterval = self.keyframe_interval;
        encoder.timescale = self.timescale;
        encoder.repetitionCount = self.repetition_count;
        encoder.creationTime = self.creation_time;
        encoder.modificationTime = self.modification_time;
        (encoder.tileRowsLog2, encoder.tileColsLog2) = self.tiles;
        encoder.autoTiling = self.auto_tiling.into();
        encoder.extraLayerCount = self.extra_layers;
    }

    fn apply_to_port(&self, encoder: &mut safe::Encoder) -> safe::Result<()> {
        encoder
            .set_codec_choice(CODECS[self.codec])
            .set_max_threads(self.max_threads as u32)
            .set_timescale(self.timescale)
            .set_repetition_count(self.repetition_count)
            .set_creation_time(self.creation_time)
            .set_modification_time(self.modification_time)
            .set_auto_tiling(self.auto_tiling)
            .set_speed(self.speed)?
            .set_quality(self.quality)?
            .set_quality_alpha(self.quality_alpha)?
            .set_keyframe_interval(self.keyframe_interval)?
            .set_tile_rows_log2(self.tiles.0)?
            .set_tile_cols_log2(self.tiles.1)?
            .set_extra_layer_count(self.extra_layers)?;
        Ok(())
    }
}

/// An image with the settings that apply from now on
struct Frame {
    image: Look,
    settings: Settings,
    option: Option<(&'static str, Option<&'static str>)>,
    duration: u64,
    flags: AddImageFlags,
}

#[derive(Debug, PartialEq)]
struct Encoded {
    outcomes: Vec<Outcome>,
    file: Vec<u8>,
    obu_sizes: (usize, usize),
}

fn encode_with_original(frames: &[Frame]) -> Encoded {
    let mut encoder = original::Encoder::new();
    let mut outcomes = Vec::new();
    let mut output = Output::new();
    // SAFETY: all pointers are valid.
    unsafe {
        for frame in frames {
            frame.settings.apply_to_original(&mut encoder);
            if let Some((key, value)) = frame.option {
                let key = std::ffi::CString::new(key).unwrap();
                let value = value.map(|value| std::ffi::CString::new(value).unwrap());
                let result = encoder.set_option(&key, value.as_deref());
                assert_eq!(result, 0);
            }
            let image = original::Image::new(&frame.image);
            let result = original::avifEncoderAddImage(
                encoder.as_ptr(),
                image.as_ptr(),
                frame.duration,
                frame.flags.bits(),
            );
            outcomes.push(encoder.check(result));
            if result != 0 {
                break;
            }
        }
        if outcomes.iter().all(Result::is_ok) {
            let result = original::avifEncoderFinish(encoder.as_ptr(), &mut output.0);
            outcomes.push(encoder.check(result));
        }
    }
    let failed = outcomes.iter().any(Result::is_err);
    let stats = &encoder.get().ioStats;
    Encoded {
        outcomes,
        file: if failed { Vec::new() } else { output.to_vec() },
        obu_sizes: if failed {
            (0, 0)
        } else {
            (stats.colorOBUSize, stats.alphaOBUSize)
        },
    }
}

fn encode_with_port(frames: &[Frame]) -> Encoded {
    let mut encoder = safe::Encoder::new().unwrap();
    let mut encoded = Encoded {
        outcomes: Vec::new(),
        file: Vec::new(),
        obu_sizes: (0, 0),
    };
    for frame in frames {
        frame.settings.apply_to_port(&mut encoder).unwrap();
        if let Some((key, value)) = frame.option {
            encoder.set_codec_specific_option(key, value).unwrap();
        }
        let image = port::image(&frame.image);
        let result = encoder.add_image(&image, frame.duration, frame.flags);
        encoded.outcomes.push(port::check(&result));
        if result.is_err() {
            return encoded;
        }
    }
    let result = encoder.finish_with_stats();
    encoded.outcomes.push(port::check(&result));
    if let Ok((file, stats)) = result {
        encoded.file = file.to_vec();
        encoded.obu_sizes = (stats.color_obu_size, stats.alpha_obu_size);
    }
    encoded
}

fn assert_same(frames: &[Frame]) -> Encoded {
    let (original, port) = (encode_with_original(frames), encode_with_port(frames));
    assert_eq!(original.outcomes, port.outcomes);
    assert_eq!(original.obu_sizes, port.obu_sizes);
    let difference = original
        .file
        .iter()
        .zip(&port.file)
        .position(|(a, b)| a != b);
    assert!(
        original.file == port.file,
        "sizes {} and {}, different at {difference:?}",
        original.file.len(),
        port.file.len()
    );
    port
}

fn random_option(random: &mut Random) -> Option<(&'static str, Option<&'static str>)> {
    random.once_in(6).then(|| {
        random.pick(&[
            ("tune", Some("ssim")),
            ("tune", Some("psnr")),
            ("tune", None),
            ("color:enable-chroma-deltaq", Some("1")),
            ("a:sharpness", Some("2")),
            ("end-usage", Some("q")),
            ("cq-level", Some("20")),
            ("no-such-option", Some("1")),
            ("sharpness", Some("nothing")),
        ])
    })
}

fn random_size(random: &mut Random) -> (u32, u32) {
    let end = if random.once_in(8) { 140 } else { 40 };
    (1 + random.below(end), 1 + random.below(end))
}

#[test]
fn still_images() {
    let files = Cell::new(0);
    for_each_case(1000, |random| {
        let size = random_size(random);
        let encoded = assert_same(&[Frame {
            image: random_image(random, size),
            settings: Settings::random(random),
            option: random_option(random),
            duration: random.pick(&[0, 1, 7]),
            flags: random.pick(&[AddImageFlags::SINGLE, AddImageFlags::NONE]),
        }]);
        files.set(files.get() + u32::from(!encoded.file.is_empty()));
    });
    assert_often("files", &files, 500);
}

/// Images that follow each other, with changes that are sometimes not possible
fn random_frames(random: &mut Random, settings: Settings, count: u32) -> Vec<Frame> {
    let size = random_size(random);
    let sequence = settings.extra_layers == 0;
    let new_image = |random: &mut Random| {
        let mut image = random_image(random, size);
        if sequence {
            // The original writes their boxes to a null pointer.
            image.light = (0, 0);
            image.exif = None;
        }
        image
    };
    let first = new_image(random);
    let mut planes = first.planes.clone();
    let mut settings = settings;
    let mut has_cq_override = false;
    (0..count)
        .map(|index| {
            if index != 0 && random.once_in(3) {
                let alpha = first.planes[3].is_some();
                planes = random_planes(random, size, first.depth, first.format, alpha);
            } else if index != 0 {
                // The samples of the last image move, or stay where they are.
                let distance = random.below(4) as usize;
                for plane in planes.iter_mut().flatten() {
                    let distance = distance.min(plane.len());
                    plane.rotate_right(distance);
                }
            }
            let image = if index != 0 && random.once_in(40) {
                new_image(random)
            } else {
                Look {
                    planes: planes.clone(),
                    ..first.clone()
                }
            };
            if index != 0 && random.once_in(4) {
                // Switching a lossy layered encoder (which enables `AOM_TUNE_IQ` / fixed QP
                // offsets) or a stream with sticky `cq-level=20` to lossless (`quality == 100`)
                // hits upstream `encoder.c:2902` (`is_lossless_requested => all_lossless`) in
                // debug builds.
                let disallow_lossless =
                    has_cq_override || (settings.extra_layers > 0 && settings.quality != 100);
                let limit = if disallow_lossless { 100 } else { 101 };
                settings.quality = random.below(limit) as i32;
            }
            if index != 0 && random.once_in(10) {
                settings.modification_time += 1;
            }
            if index != 0 && random.once_in(25) {
                settings.speed = 9;
            }
            let mut flags = AddImageFlags::NONE;
            if random.once_in(5) {
                flags = flags | AddImageFlags::FORCE_KEYFRAME;
            }
            if random.once_in(60) {
                flags = flags | AddImageFlags::SINGLE;
            }
            let mut option = if random.once_in(4) {
                random_option(random)
            } else {
                None
            };
            if option == Some(("cq-level", Some("20"))) {
                if settings.quality == 100 || settings.quality_alpha == 100 {
                    option = None;
                } else {
                    has_cq_override = true;
                }
            }
            Frame {
                image,
                settings: settings.clone(),
                option,
                duration: random.pick(&[0, 1, 1, 1, 2, 500]),
                flags,
            }
        })
        .collect()
}

#[test]
fn sequences() {
    let files = Cell::new(0);
    for_each_case(300, |random| {
        let settings = Settings::random(random);
        let count = 2 + random.below(4);
        let encoded = assert_same(&random_frames(random, settings, count));
        files.set(files.get() + u32::from(!encoded.file.is_empty()));
    });
    assert_often("files", &files, 100);
}

#[test]
fn layers() {
    let files = Cell::new(0);
    for_each_case(300, |random| {
        let mut settings = Settings::random(random);
        settings.extra_layers = 1 + random.below(3);
        // The number of images is sometimes wrong.
        let count = settings.extra_layers + 1 + u32::from(random.once_in(9));
        let count = count - u32::from(random.once_in(9));
        let encoded = assert_same(&random_frames(random, settings, count));
        files.set(files.get() + u32::from(!encoded.file.is_empty()));
    });
    assert_often("files", &files, 100);
}

#[test]
fn images_without_samples_are_errors() {
    for_each_case(20, |random| {
        let mut image = random_image(random, (8, 8));
        image.planes = [const { None }; 4];
        let encoded = assert_same(&[Frame {
            image,
            settings: Settings::random(random),
            option: None,
            duration: 1,
            flags: AddImageFlags::SINGLE,
        }]);
        assert!(encoded.outcomes.iter().any(Result::is_err));
    });
}
