//! Both decoders give the same results for the test files of libavif, for files with
//! random errors, and while a part of a file is missing.

use std::cell::Cell;
use std::ffi::c_void;
use std::path::PathBuf;
use std::ptr::NonNull;
use std::rc::Rc;
use std::{fs, io};

use avif::safe::{self, AddImageFlags, IoReadStatus, IoSource, PixelFormat};
use oracle::c::*;
use oracle::original::{self, message};
use oracle::{assert_often, for_each_case, outcome, port, Look, Outcome, Random};

const CODECS: [safe::CodecChoice; 4] = [
    safe::CodecChoice::Auto,
    safe::CodecChoice::Aom,
    safe::CodecChoice::Dav1d,
    safe::CodecChoice::Rav1e,
];
const SOURCES: [safe::DecoderSource; 3] = [
    safe::DecoderSource::Auto,
    safe::DecoderSource::PrimaryItem,
    safe::DecoderSource::Tracks,
];
const PROGRESSIVE_STATES: [safe::ProgressiveState; 3] = [
    safe::ProgressiveState::Unavailable,
    safe::ProgressiveState::Available,
    safe::ProgressiveState::Active,
];

/// The settings of a decoder. The numbers are those of the C API.
#[derive(Clone, Debug)]
struct Settings {
    codec: usize,
    source: usize,
    progressive: bool,
    incremental: bool,
    ignore: [bool; 3],
    size_limit: u32,
    dimension_limit: u32,
    count_limit: u32,
    strict: u32,
    /// Both sides get the bytes and not a reader. This needs a complete file.
    memory: bool,
}

impl Settings {
    const DEFAULT: Self = Self {
        codec: 0,
        source: 0,
        progressive: false,
        incremental: false,
        ignore: [false; 3],
        size_limit: 16384 * 16384,
        dimension_limit: 32768,
        count_limit: 12 * 3600 * 60,
        strict: 7,
        memory: false,
    };

    fn random(random: &mut Random) -> Self {
        Self {
            codec: if random.once_in(100) {
                3
            } else {
                random.below(3) as usize
            },
            source: random.pick(&[0, 0, 0, 1, 2]),
            progressive: random.once_in(2),
            incremental: random.once_in(2),
            ignore: [(); 3].map(|()| random.once_in(5)),
            size_limit: if random.once_in(8) {
                1 + random.below(40000)
            } else {
                1 << 22
            },
            dimension_limit: if random.once_in(8) {
                random.below(400)
            } else {
                32768
            },
            count_limit: if random.once_in(8) {
                random.below(6)
            } else {
                1000
            },
            strict: random.pick(&[7, 7, 0, 0, 1, 2, 4, 6]),
            memory: false,
        }
    }
}

/// The error of the reader after the end of a file
const READ_ERROR: io::ErrorKind = io::ErrorKind::UnexpectedEof;

/// A file of which only the first bytes can be read
#[derive(Clone)]
struct File {
    bytes: Rc<Vec<u8>>,
    available: Rc<Cell<usize>>,
    size_hint: u64,
}

impl File {
    fn read(&self, offset: u64, size: usize) -> Result<&[u8], avifResult> {
        let start = usize::try_from(offset)
            .ok()
            .filter(|start| *start <= self.bytes.len());
        let start = start.ok_or(AVIF_RESULT_IO_ERROR)?;
        let end = start + size.min(self.bytes.len() - start);
        if end > self.available.get() {
            return Err(AVIF_RESULT_WAITING_ON_IO);
        }
        Ok(&self.bytes[start..end])
    }
}

impl IoSource for File {
    fn read_at(&mut self, offset: u64, buffer: &mut [u8]) -> io::Result<IoReadStatus> {
        match self.read(offset, buffer.len()) {
            Ok(bytes) => {
                buffer[..bytes.len()].copy_from_slice(bytes);
                Ok(IoReadStatus::Read(bytes.len()))
            }
            Err(AVIF_RESULT_WAITING_ON_IO) => Ok(IoReadStatus::WaitingOnIo),
            Err(_) => Err(READ_ERROR.into()),
        }
    }

    fn size_hint(&self) -> u64 {
        self.size_hint
    }
}

/// Everything that a decoder tells about a file and its position in it
#[derive(Debug, PartialEq)]
struct State {
    index: i32,
    count: u32,
    alpha: bool,
    tracks: bool,
    progressive: u32,
    timescale: u64,
    duration: (u64, u64),
    repetitions: i32,
    timing: Timing,
    obu_sizes: (usize, usize),
}

/// Bits of a `f64` instead of seconds
type Timing = (u64, u64, u64, u64, u64);

struct Original {
    decoder: NonNull<avifDecoder>,
    /// The decoder uses the reader but does not free it. Both are raw pointers, because
    /// the decoder has copies of them.
    reader: NonNull<avifIO>,
    file: NonNull<File>,
}

unsafe extern "C" fn read(
    reader: *mut avifIO,
    _flags: u32,
    offset: u64,
    size: usize,
    output: *mut avifROData,
) -> avifResult {
    // SAFETY: `Original` made the reader, and the file lives as long as it.
    unsafe {
        match (*(*reader).data.cast::<File>()).read(offset, size) {
            Ok(bytes) => {
                (*output).data = bytes.as_ptr();
                (*output).size = bytes.len();
                AVIF_RESULT_OK
            }
            Err(error) => error,
        }
    }
}

// SAFETY: all functions get the valid decoder that only `self` owns.
impl Original {
    fn new(file: &File, settings: &Settings) -> Self {
        let size_hint = file.size_hint;
        let memory = settings.memory.then(|| Rc::clone(&file.bytes));
        let file = NonNull::from(Box::leak(Box::new(file.clone())));
        let mut this = Self {
            decoder: NonNull::new(unsafe { original::avifDecoderCreate() }).unwrap(),
            reader: NonNull::from(Box::leak(Box::new(avifIO {
                destroy: None,
                read: Some(read),
                write: None,
                sizeHint: size_hint,
                persistent: 0,
                data: file.as_ptr().cast::<c_void>(),
            }))),
            file,
        };
        let decoder = unsafe { this.decoder.as_mut() };
        decoder.codecChoice = [0, 1, 2, 4][settings.codec];
        decoder.maxThreads = 1;
        decoder.requestedSource = settings.source as u32;
        decoder.allowProgressive = settings.progressive.into();
        decoder.allowIncremental = settings.incremental.into();
        [decoder.ignoreExif, decoder.ignoreXMP, decoder.ignoreICC] = settings.ignore.map(i32::from);
        decoder.imageSizeLimit = settings.size_limit;
        decoder.imageDimensionLimit = settings.dimension_limit;
        decoder.imageCountLimit = settings.count_limit;
        decoder.strictFlags = settings.strict;
        if let Some(bytes) = memory {
            // `file` keeps the bytes alive.
            let result =
                unsafe { original::avifDecoderSetIOMemory(decoder, bytes.as_ptr(), bytes.len()) };
            assert_eq!(result, AVIF_RESULT_OK);
        } else {
            unsafe { original::avifDecoderSetIO(decoder, this.reader.as_ptr()) };
        }
        this
    }

    fn get(&self) -> &avifDecoder {
        unsafe { self.decoder.as_ref() }
    }

    fn outcome(&self, result: avifResult) -> Outcome {
        outcome(result, message(&self.get().diag))
    }

    fn run(&mut self, action: Action) -> Outcome {
        let decoder = self.decoder.as_ptr();
        let result = unsafe {
            match action {
                Action::Parse => original::avifDecoderParse(decoder),
                Action::Next => original::avifDecoderNextImage(decoder),
                Action::Nth(index) => original::avifDecoderNthImage(decoder, index),
                Action::Reset => original::avifDecoderReset(decoder),
                Action::SetSource(source) => original::avifDecoderSetSource(decoder, source as u32),
            }
        };
        self.outcome(result)
    }

    fn state(&self) -> State {
        let decoder = self.get();
        State {
            index: decoder.imageIndex,
            count: decoder.imageCount as u32,
            alpha: decoder.alphaPresent != 0,
            tracks: decoder.imageSequenceTrackPresent != 0,
            progressive: decoder.progressiveState,
            timescale: decoder.timescale,
            duration: (decoder.duration.to_bits(), decoder.durationInTimescales),
            repetitions: decoder.repetitionCount,
            timing: Self::timing(&decoder.imageTiming),
            obu_sizes: (decoder.ioStats.colorOBUSize, decoder.ioStats.alphaOBUSize),
        }
    }

    fn timing(timing: &avifImageTiming) -> Timing {
        (
            timing.timescale,
            timing.pts.to_bits(),
            timing.ptsInTimescales,
            timing.duration.to_bits(),
            timing.durationInTimescales,
        )
    }

    fn rows(&self) -> u32 {
        unsafe { original::avifDecoderDecodedRowCount(self.get()) }
    }

    fn look(&self, rows: u32) -> Look {
        unsafe { original::look(&*self.get().image, rows) }
    }

    fn frame(&self, index: u32) -> Frame {
        let decoder = self.get();
        unsafe {
            let mut timing: avifImageTiming = std::mem::zeroed();
            let timing_result = original::avifDecoderNthImageTiming(decoder, index, &mut timing);
            let mut extent: avifExtent = std::mem::zeroed();
            let extent_result = original::avifDecoderNthImageMaxExtent(decoder, index, &mut extent);
            Frame {
                keyframe: original::avifDecoderIsKeyframe(decoder, index) != 0,
                nearest_keyframe: original::avifDecoderNearestKeyframe(decoder, index),
                timing: match timing_result {
                    0 => Ok(Self::timing(&timing)),
                    error => Err(error),
                },
                extent: match extent_result {
                    0 => Ok((extent.offset, extent.size)),
                    error => Err(error),
                },
            }
        }
    }
}

impl Drop for Original {
    fn drop(&mut self) {
        unsafe {
            original::avifDecoderDestroy(self.decoder.as_ptr());
            drop(Box::from_raw(self.reader.as_ptr()));
            drop(Box::from_raw(self.file.as_ptr()));
        }
    }
}

/// What a decoder tells about an image without decoding it
#[derive(Debug, PartialEq)]
struct Frame {
    keyframe: bool,
    nearest_keyframe: u32,
    timing: Result<Timing, avifResult>,
    extent: Result<(u64, usize), avifResult>,
}

struct Port<'a>(safe::Decoder<'a>);

impl<'a> Port<'a> {
    fn new(file: &'a File, settings: &Settings) -> Self {
        let mut decoder = safe::Decoder::new().unwrap();
        decoder
            .set_codec_choice(CODECS[settings.codec])
            .set_max_threads(1)
            .set_allow_progressive(settings.progressive)
            .set_allow_incremental(settings.incremental)
            .set_ignore_exif(settings.ignore[0])
            .set_ignore_xmp(settings.ignore[1])
            .set_ignore_icc(settings.ignore[2])
            .set_image_size_limit(settings.size_limit)
            .set_image_dimension_limit(settings.dimension_limit)
            .set_image_count_limit(settings.count_limit)
            .set_strict_flags(safe::StrictFlags::from_bits(settings.strict))
            .set_source(SOURCES[settings.source])
            .unwrap();
        if settings.memory {
            decoder.set_io_memory(&file.bytes).unwrap();
        } else {
            decoder.set_io(file.clone());
        }
        Self(decoder)
    }

    fn run(&mut self, action: Action) -> Outcome {
        let result = match action {
            Action::Parse => self.0.parse(),
            Action::Next => self.0.next_image(),
            Action::Nth(index) => self.0.nth_image(index),
            Action::Reset => self.0.reset(),
            Action::SetSource(source) => self.0.set_source(SOURCES[source]).map(drop),
        };
        port::check(&result)
    }

    fn state(&self) -> State {
        let decoder = &self.0;
        let stats = decoder.io_stats();
        let progressive = decoder.progressive_state();
        State {
            index: decoder.image_index(),
            count: decoder.image_count(),
            alpha: decoder.alpha_present(),
            tracks: decoder.image_sequence_track_present(),
            progressive: PROGRESSIVE_STATES
                .iter()
                .position(|s| *s == progressive)
                .unwrap() as u32,
            timescale: decoder.timescale(),
            duration: (
                decoder.duration().to_bits(),
                decoder.duration_in_timescales(),
            ),
            repetitions: decoder.repetition_count(),
            timing: Self::timing(decoder.image_timing()),
            obu_sizes: (stats.color_obu_size, stats.alpha_obu_size),
        }
    }

    fn timing(timing: safe::ImageTiming) -> Timing {
        (
            timing.timescale,
            timing.pts.to_bits(),
            timing.pts_in_timescales,
            timing.duration.to_bits(),
            timing.duration_in_timescales,
        )
    }

    fn frame(&self, index: u32) -> Frame {
        let timing = self.0.nth_image_timing(index);
        let extent = self.0.nth_image_max_extent(index);
        Frame {
            keyframe: self.0.is_keyframe(index).unwrap(),
            nearest_keyframe: self.0.nearest_keyframe(index).unwrap(),
            timing: timing.map(Self::timing).map_err(|error| error.raw_result()),
            extent: extent
                .map(|extent| (extent.offset, extent.size))
                .map_err(|error| error.raw_result()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Action {
    Parse,
    Next,
    Nth(u32),
    Reset,
    SetSource(usize),
}

/// The message about a codec that has no image and no message
const NO_NEXT_IMAGE: &str = "tile->codec->getNextImage() failed";

struct Both<'a> {
    original: Original,
    port: Port<'a>,
    incremental: bool,
    /// There is no image, or the original cannot go on after an error.
    ended: bool,
    /// The channels whose planes the port may not have. Without a new image, the original can
    /// keep pointers to planes that its codec has already freed, and the port has none then:
    /// none at all if it had to start with another image, and otherwise none of the color
    /// that its codec could not decode.
    freed: [bool; 4],
    /// Whether the original can return the last alpha image again, because a sample has none.
    /// libaom may already have reused or freed the memory of that image, so the port returns
    /// an error. This needs libaom and a file with errors.
    reuses_alpha: bool,
}

impl<'a> Both<'a> {
    fn new(file: &'a File, settings: &Settings) -> Self {
        Self {
            original: Original::new(file, settings),
            port: Port::new(file, settings),
            incremental: settings.incremental,
            ended: false,
            freed: [false; 4],
            reuses_alpha: false,
        }
    }

    /// Runs an action on both sides, compares everything after it and returns the result.
    fn run(&mut self, action: Action) -> avifResult {
        let expected = self.original.run(action);
        let mut actual = self.port.run(action);
        let result = expected
            .as_ref()
            .err()
            .map_or(AVIF_RESULT_OK, |error| error.0);
        if let (Err((AVIF_RESULT_IO_ERROR, None)), Err((_, message))) = (&expected, &mut actual) {
            // Without a message of libavif, the port has the one of the reader.
            let reader = io::Error::from(READ_ERROR).to_string();
            message.take_if(|message| *message == reader);
        }
        let decodes = matches!(action, Action::Next | Action::Nth(_));
        let no_alpha = (AVIF_RESULT_DECODE_ALPHA_FAILED, Some(NO_NEXT_IMAGE.into()));
        if self.reuses_alpha && decodes && expected.is_ok() && actual == Err(no_alpha) {
            self.ended = true;
            return AVIF_RESULT_DECODE_ALPHA_FAILED;
        }
        assert_eq!(expected, actual, "{action:?}");
        assert_eq!(self.original.state(), self.port.state(), "{action:?}");
        let original_has_image = !self.original.get().image.is_null();
        let port_has_image = self.port.0.image().is_some();
        if decodes || result == AVIF_RESULT_OK {
            // After an error of the parser, only the original has an image.
            assert_eq!(original_has_image, port_has_image, "{action:?}");
        }
        self.ended = !(original_has_image && port_has_image);
        if self.ended {
            assert_ne!(result, AVIF_RESULT_OK, "no image after {action:?}");
            return result;
        }
        let rows = match result {
            // After these errors, the original counts the tile as decoded.
            AVIF_RESULT_INVALID_IMAGE_GRID
            | AVIF_RESULT_OUT_OF_MEMORY
            | AVIF_RESULT_DECODE_ALPHA_FAILED
                if decodes =>
            {
                self.ended = true;
                return result;
            }
            AVIF_RESULT_OK if decodes => u32::MAX,
            AVIF_RESULT_WAITING_ON_IO if self.incremental => self.original.rows(),
            _ => 0,
        };
        assert_eq!(self.original.rows(), self.port.0.decoded_row_count());
        let look = port::look(self.port.0.image().unwrap(), rows);
        let mut expected = self.original.look(rows);
        match (action, result) {
            (_, AVIF_RESULT_OK) => self.freed = [false; 4],
            (Action::Nth(_), _) => self.freed = [true; 4],
            (Action::Next, AVIF_RESULT_DECODE_COLOR_FAILED) => self.freed[..3].fill(true),
            _ => {}
        }
        if rows == 0 {
            for channel in (0..4).filter(|&channel| self.freed[channel]) {
                expected.planes[channel].take_if(|_| look.planes[channel].is_none());
            }
        }
        assert!(
            expected.planes == look.planes,
            "different samples in {rows} rows after {action:?}"
        );
        assert_eq!(expected, look, "{action:?}");
        result
    }

    fn compare_frame(&self, index: u32) {
        assert_eq!(
            self.original.frame(index),
            self.port.frame(index),
            "{index}"
        );
    }
}

/// The test files of libavif, some of which are wrong
fn test_files() -> Vec<(String, Vec<u8>)> {
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../upstream/libavif/tests/data");
    let mut files = Vec::new();
    let mut directories = vec![data];
    while let Some(directory) = directories.pop() {
        for entry in fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                directories.push(path);
            } else if path
                .extension()
                .is_some_and(|extension| extension == "avif")
            {
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                files.push((name, fs::read(path).unwrap()));
            }
        }
    }
    files.sort();
    assert!(files.len() > 50, "only {} files", files.len());
    files
}

fn complete_file(bytes: Vec<u8>) -> File {
    File {
        size_hint: bytes.len() as u64,
        available: Rc::new(Cell::new(bytes.len())),
        bytes: Rc::new(bytes),
    }
}

#[test]
fn test_files_of_libavif() {
    let mut decoded = 0;
    for (name, bytes) in test_files() {
        println!("{name}");
        let file = complete_file(bytes);
        for (codec, progressive, strict, memory) in [(2, false, 7, true), (1, true, 0, false)] {
            let settings = Settings {
                codec,
                progressive,
                strict,
                memory,
                ..Settings::DEFAULT
            };
            let mut both = Both::new(&file, &settings);
            if both.run(Action::Parse) != AVIF_RESULT_OK {
                continue;
            }
            for index in 0..both.original.get().imageCount.min(20) as u32 + 1 {
                both.compare_frame(index);
            }
            for _ in 0..5 {
                if both.run(Action::Next) != AVIF_RESULT_OK {
                    break;
                }
                decoded += 1;
            }
        }
    }
    assert!(decoded > 100, "only {decoded} images");
}

/// Small files of the port with sequences, layers and alpha, which the test files of
/// libavif do not have in this size
fn encoded_files() -> Vec<Vec<u8>> {
    let encode = |count: u64, layers: u32, alpha: bool, depth: u32| {
        let repetitions = if alpha {
            3
        } else {
            safe::REPETITION_COUNT_INFINITE
        };
        let mut encoder = safe::Encoder::new().unwrap();
        encoder
            .set_speed(10)
            .unwrap()
            .set_extra_layer_count(layers)
            .unwrap();
        encoder.set_repetition_count(repetitions);
        for index in 0..count {
            let mut image = safe::Image::new(48, 32, depth, PixelFormat::Yuv420).unwrap();
            image.allocate_planes(safe::Planes::YUV).unwrap();
            if alpha {
                image.allocate_planes(safe::Planes::ALPHA).unwrap();
            }
            for (channel, height) in [
                (safe::Channel::Y, 32),
                (safe::Channel::U, 16),
                (safe::Channel::V, 16),
                (safe::Channel::A, if alpha { 32 } else { 0 }),
            ] {
                for y in 0..height {
                    let sample = |x: usize| (x as u64 * 3 + u64::from(y) * index * 2) as u16 % 250;
                    if let Some(row) = image.plane_row_u8_mut(channel, y) {
                        (0..)
                            .zip(row)
                            .for_each(|(x, target)| *target = sample(x) as u8);
                    } else {
                        let row = image.plane_row_u16_mut(channel, y).unwrap();
                        (0..)
                            .zip(row)
                            .for_each(|(x, target)| *target = sample(x) * 4);
                    }
                }
            }
            encoder
                .add_image(&image, 1 + index, AddImageFlags::NONE)
                .unwrap();
        }
        encoder.finish().unwrap().to_vec()
    };
    vec![
        encode(1, 0, false, 8),
        encode(1, 0, true, 10),
        encode(4, 0, false, 8),
        encode(5, 0, true, 10),
        encode(3, 2, false, 8),
        encode(2, 1, true, 8),
    ]
}

const BOXES: [&[u8; 4]; 58] = [
    b"ispe", b"auxC", b"auxi", b"colr", b"av1C", b"pasp", b"clap", b"irot", b"imir", b"pixi",
    b"a1op", b"lsel", b"a1lx", b"clli", b"hdlr", b"tkhd", b"mdhd", b"elst", b"edts", b"ftyp",
    b"meta", b"iloc", b"iinf", b"infe", b"iprp", b"ipco", b"ipma", b"iref", b"pitm", b"grpl",
    b"idat", b"trak", b"mdia", b"minf", b"stbl", b"stsd", b"stco", b"stsc", b"stsz", b"stts",
    b"stss", b"tref", b"moov", b"uuid", b"av01", b"grid", b"tmap", b"sato", b"avif", b"avis",
    b"nclx", b"prof", b"altr", b"dimg", b"auxl", b"cdsc", b"co64", b"zzzz",
];
const NUMBERS: [u32; 20] = [
    0,
    1,
    2,
    3,
    4,
    7,
    8,
    16,
    17,
    31,
    32,
    64,
    255,
    256,
    0xffff,
    0x1_0000,
    0x7fff_ffff,
    0x8000_0000,
    0xffff_ffff,
    0xffff_fff0,
];

/// A file with the positions where its boxes have their types
struct Template {
    bytes: Vec<u8>,
    boxes: Vec<usize>,
    /// The start of the coded samples
    media: usize,
}

impl Template {
    fn new(bytes: Vec<u8>) -> Self {
        let types = bytes.windows(4).enumerate().skip(4);
        let types = types.filter(|(_, name)| BOXES.iter().any(|other| *name == *other));
        Self {
            boxes: types.map(|(position, _)| position).collect(),
            media: bytes
                .windows(4)
                .position(|name| name == b"mdat")
                .unwrap_or(bytes.len()),
            bytes,
        }
    }

    /// The file with some errors, most of them in the fields of boxes
    fn with_errors(&self, random: &mut Random) -> Vec<u8> {
        let mut bytes = self.bytes.clone();
        let area = if random.once_in(4) {
            bytes.len()
        } else {
            self.media.max(1)
        };
        for _ in 0..random.below(5) {
            let mut position = random.below(area as u32) as usize;
            let in_box = !self.boxes.is_empty() && !random.once_in(8);
            if in_box {
                position = random.pick(&self.boxes);
            }
            let kind = random.below(9);
            if in_box && (1..=5).contains(&kind) {
                let end = if random.once_in(3) { 60 } else { 16 };
                // Most fields are numbers with four bytes.
                position += if random.once_in(2) {
                    4 * (1 + random.below(end / 4) as usize)
                } else {
                    4 + random.below(end) as usize
                };
            } else if in_box && kind >= 6 {
                position -= 4;
            }
            let Some(field) = bytes.get_mut(position..position + 4) else {
                continue;
            };
            let field: &mut [u8; 4] = field.try_into().unwrap();
            let number = u32::from_be_bytes(*field);
            match kind {
                0 => *field = *random.pick(&BOXES),
                1 => field[0] = random.bits() as u8,
                2 => field[0] ^= 1 << random.below(8),
                3 => field[0] = random.pick(&NUMBERS) as u8,
                4 => *field = random.pick(&NUMBERS).to_be_bytes(),
                5 => *field = random.below(300).to_be_bytes(),
                6 | 7 => {
                    let number = number.wrapping_add(random.below(9)).wrapping_sub(4);
                    *field = number.to_be_bytes();
                }
                _ => *field = random.below(64).to_be_bytes(),
            }
        }
        if random.once_in(20) {
            bytes.truncate(1 + random.below(bytes.len() as u32) as usize);
        }
        bytes
    }
}

#[test]
fn files_with_errors_and_missing_parts() {
    let small = test_files()
        .into_iter()
        .map(|(_, bytes)| bytes)
        .filter(|b| b.len() < 60_000);
    // Each file of the port counts several times, because there are few of them.
    let own = encoded_files().into_iter().cycle().take(30);
    let templates: Vec<_> = small.chain(own).map(Template::new).collect();
    let (parsed, decoded, waited) = (Cell::new(0), Cell::new(0), Cell::new(0));
    let parsed_later = Cell::new(0);
    for_each_case(6000, |random| {
        let template = &templates[random.below(templates.len() as u32) as usize];
        let bytes = if random.once_in(4) {
            template.bytes.clone()
        } else {
            template.with_errors(random)
        };
        let has_errors = bytes != template.bytes;
        let size = bytes.len();
        let mut file = complete_file(bytes);
        if random.once_in(3) {
            let wrong = u64::from(random.below(size as u32 + 9));
            file.size_hint = random.pick(&[0, wrong]);
        }
        let random_part = |random: &mut Random| random.below(size as u32 + 1) as usize;
        let input = avifROData {
            data: file.bytes.as_ptr(),
            size,
        };
        // SAFETY: the pointer is valid.
        let peek = unsafe { original::avifPeekCompatibleFileType(&input) } != 0;
        assert_eq!(peek, safe::peek_compatible_file_type(&file.bytes));

        let mut settings = Settings::random(random);
        settings.memory = random.once_in(6);
        if settings.memory {
            file.size_hint = size as u64;
        } else if random.once_in(3) {
            file.available.set(random_part(random));
        }
        let more = |random: &mut Random| {
            let count = random.below(size as u32 / 3 + 2) as usize;
            file.available.set(file.available.get() + count);
        };
        let mut both = Both::new(&file, &settings);
        both.reuses_alpha = has_errors && CODECS[settings.codec] == safe::CodecChoice::Aom;
        let mut result = both.run(Action::Parse);
        if result == AVIF_RESULT_WAITING_ON_IO {
            while result == AVIF_RESULT_WAITING_ON_IO {
                more(random);
                result = both.run(Action::Parse);
            }
            parsed_later.set(parsed_later.get() + u32::from(result == AVIF_RESULT_OK));
        }
        if result != AVIF_RESULT_OK {
            return;
        }
        parsed.set(parsed.get() + 1);
        for index in 0..5 {
            both.compare_frame(index);
        }
        if !settings.memory && random.once_in(2) {
            file.available.set(random_part(random));
        }
        for _ in 0..2 + random.below(10) {
            let count = both.original.get().imageCount.clamp(0, 50) as u32;
            let index = random.below(count + 2);
            let action = match random.below(12) {
                0 | 1 => Action::Nth(index),
                2 => Action::Reset,
                3 if random.once_in(3) => Action::SetSource(random.below(3) as usize),
                4 => {
                    both.compare_frame(random.pick(&[index, 99_999]));
                    continue;
                }
                _ => Action::Next,
            };
            let result = both.run(action);
            let decodes = matches!(action, Action::Next | Action::Nth(_));
            match result {
                AVIF_RESULT_OK => decoded.set(decoded.get() + u32::from(decodes)),
                AVIF_RESULT_WAITING_ON_IO => {
                    waited.set(waited.get() + 1);
                    more(random);
                }
                _ if !decodes => return,
                _ => {}
            }
            if both.ended {
                return;
            }
        }
    });
    assert_often("parsed files", &parsed, 400);
    assert_often("files that the parser had to wait for", &parsed_later, 100);
    assert_often("decoded images", &decoded, 400);
    assert_often("images that were not complete", &waited, 400);
}
