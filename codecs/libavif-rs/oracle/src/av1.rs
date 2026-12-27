//! The original dav1d and the port, with the same view of both.

use std::ffi::{c_char, c_int, c_void, CStr};
use std::fmt::Debug;
use std::mem::MaybeUninit;
use std::ptr::NonNull;
use std::slice;
use std::sync::{Mutex, PoisonError};

use ::dav1d::types::{
    Dav1dContentLightLevel, Dav1dFrameHeader, Dav1dMasteringDisplay, Dav1dSequenceHeader,
};

use crate::Random;

/// dav1d needs more data, or somebody has to get a picture first.
pub const AGAIN: c_int = -libc::EAGAIN;

/// The settings of dav1d that change pictures or errors
#[derive(Clone, Copy, Debug)]
pub struct Settings {
    pub threads: c_int,
    pub frame_delay: c_int,
    pub apply_grain: bool,
    pub operating_point: c_int,
    pub all_layers: bool,
    pub frame_size_limit: u32,
    pub strict: bool,
    pub invisible_frames: bool,
    pub inloop_filters: u32,
    pub frame_type: u32,
}

impl Default for Settings {
    /// Those of dav1d, with one thread
    fn default() -> Self {
        Self {
            threads: 1,
            frame_delay: 0,
            apply_grain: true,
            operating_point: 0,
            all_layers: true,
            frame_size_limit: 0,
            strict: false,
            invisible_frames: false,
            inloop_filters: 7,
            frame_type: 0,
        }
    }
}

impl Settings {
    /// Often the default ones, because the others hide a part of the result.
    pub fn random(random: &mut Random) -> Self {
        let threads = random.pick(&[1, 1, 1, 2, 3, 4, 8]);
        let layers = random.once_in(4);
        Self {
            threads,
            frame_delay: random.pick(&[0, 0, 1, 2, threads]),
            apply_grain: !random.once_in(6),
            operating_point: if layers { random.below(4) as c_int } else { 0 },
            all_layers: !layers || random.once_in(3),
            frame_size_limit: if random.once_in(20) { 100 * 100 } else { 0 },
            strict: random.once_in(6),
            invisible_frames: random.once_in(6),
            inloop_filters: if random.once_in(6) {
                random.below(8)
            } else {
                7
            },
            frame_type: if random.once_in(8) {
                random.below(4)
            } else {
                0
            },
        }
    }

    /// Several frames at once can wait for each other forever after an error, in the original
    /// and in the port. libavif only has one frame at a time.
    pub fn for_damaged_streams(self) -> Self {
        Self {
            frame_delay: 1,
            ..self
        }
    }
}

/// Everything that dav1d returns with a picture
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub size: (c_int, c_int),
    pub layout: u32,
    pub depth: c_int,
    pub timestamp: i64,
    pub duration: i64,
    pub offset: i64,
    pub packet_size: usize,
    pub sequence: Dav1dSequenceHeader,
    pub frame: Dav1dFrameHeader,
    pub light: Option<Dav1dContentLightLevel>,
    pub mastering: Option<Dav1dMasteringDisplay>,
    /// Country codes and payloads
    pub t35: Vec<([u8; 2], Vec<u8>)>,
    /// The rows without padding
    pub planes: [Vec<u8>; 3],
}

/// Errors are the numbers of dav1d.
pub trait Decoder: Sized {
    fn open(settings: &Settings) -> Result<Self, c_int>;
    /// Takes all of the data, or nothing.
    fn send(&mut self, data: &[u8], timestamp: i64) -> Result<(), c_int>;
    fn picture(&mut self) -> Result<Picture, c_int>;
    fn flush(&mut self);
    /// What has changed since the last call
    fn events(&mut self) -> u32;
    /// The timestamp of the data with the last error
    fn error_timestamp(&mut self) -> i64;
    /// The messages since the last call
    fn messages(&mut self) -> Vec<String>;
}

/// The messages of a decoder. Its threads can write to it.
#[derive(Default)]
struct Log(Mutex<Vec<String>>);

impl Log {
    fn write(&self, message: &CStr) {
        let message = message.to_string_lossy().into_owned();
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(message);
    }

    fn take(&self) -> Vec<String> {
        std::mem::take(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// The rows of a picture, one after another.
///
/// # Safety
///
/// The planes and strides must be those of a decoded picture.
unsafe fn planes(
    planes: [*const c_void; 3],
    strides: [isize; 2],
    size: (c_int, c_int),
    layout: u32,
    depth: c_int,
) -> [Vec<u8>; 3] {
    let sample = if depth > 8 { 2 } else { 1 };
    let mut index = 0;
    planes.map(|plane| {
        let is_chroma = index > 0;
        index += 1;
        // 0 is without chroma, 1 is 4:2:0, 2 is 4:2:2 and 3 is 4:4:4.
        if is_chroma && layout == 0 {
            return Vec::new();
        }
        let (width, height) = (size.0 as usize, size.1 as usize);
        let width = if is_chroma && layout != 3 {
            width.div_ceil(2)
        } else {
            width
        };
        let height = if is_chroma && layout == 1 {
            height.div_ceil(2)
        } else {
            height
        };
        let mut samples = Vec::with_capacity(width * height * sample);
        for y in 0..height {
            // SAFETY: the row is a part of the plane.
            let row = unsafe {
                let row = plane
                    .cast::<u8>()
                    .offset(y as isize * strides[usize::from(is_chroma)]);
                slice::from_raw_parts(row, width * sample)
            };
            samples.extend_from_slice(row);
        }
        samples
    })
}

/// The bytes of some metadata, or `None` without any.
///
/// # Safety
///
/// The pointer must be null, or valid for the size.
unsafe fn bytes(start: *const c_void, size: usize) -> Option<Vec<u8>> {
    if start.is_null() {
        return None;
    }
    // SAFETY: the caller guarantees it.
    Some(unsafe { slice::from_raw_parts(start.cast::<u8>(), size) }.to_vec())
}

mod original {
    use super::*;

    #[repr(C)]
    struct OracleSettings {
        threads: c_int,
        frame_delay: c_int,
        apply_grain: c_int,
        operating_point: c_int,
        all_layers: c_int,
        frame_size_limit: u32,
        strict: c_int,
        invisible_frames: c_int,
        inloop_filters: u32,
        frame_type: u32,
        log: unsafe extern "C" fn(*mut c_void, *const c_char),
        cookie: *mut c_void,
    }

    #[repr(C)]
    struct OraclePicture {
        width: c_int,
        height: c_int,
        layout: c_int,
        depth: c_int,
        timestamp: i64,
        duration: i64,
        offset: i64,
        size: usize,
        planes: [*const c_void; 3],
        strides: [isize; 2],
        // The port has the same structures. `sizes` is a check for that.
        sequence: *const Dav1dSequenceHeader,
        frame: *const Dav1dFrameHeader,
        light: *const Dav1dContentLightLevel,
        mastering: *const Dav1dMasteringDisplay,
        t35_count: usize,
    }

    extern "C" {
        fn dav1d_set_cpu_flags_mask(mask: u32);
        fn oracle_dav1d_open(settings: *const OracleSettings, result: *mut c_int) -> *mut c_void;
        fn oracle_dav1d_close(decoder: *mut c_void);
        fn oracle_dav1d_send(
            decoder: *mut c_void,
            bytes: *const u8,
            size: usize,
            timestamp: i64,
        ) -> c_int;
        fn oracle_dav1d_picture(
            decoder: *mut c_void,
            out: *mut *mut c_void,
            view: *mut OraclePicture,
        ) -> c_int;
        fn oracle_dav1d_t35(
            picture: *const c_void,
            index: usize,
            country: *mut u8,
            size: *mut usize,
        ) -> *const c_void;
        fn oracle_dav1d_release(picture: *mut c_void);
        fn oracle_dav1d_flush(decoder: *mut c_void);
        fn oracle_dav1d_events(decoder: *mut c_void) -> u32;
        fn oracle_dav1d_error_timestamp(decoder: *mut c_void) -> i64;
        fn oracle_dav1d_parse_sequence(
            out: *mut Dav1dSequenceHeader,
            bytes: *const u8,
            size: usize,
        ) -> c_int;
        fn oracle_dav1d_sizes(sizes: *mut usize);
    }

    /// The sizes of the headers of a sequence and a frame, and of the two kinds of metadata
    pub fn sizes() -> [usize; 4] {
        let mut sizes = [0; 4];
        // SAFETY: the function writes four numbers.
        unsafe { oracle_dav1d_sizes(sizes.as_mut_ptr()) };
        sizes
    }

    pub fn set_cpu_mask(mask: u32) {
        // SAFETY: the function only stores the number.
        unsafe { dav1d_set_cpu_flags_mask(mask) };
    }

    pub fn parse_sequence(data: &[u8]) -> Result<Dav1dSequenceHeader, c_int> {
        assert_eq!(sizes(), port::sizes());
        let mut header = MaybeUninit::zeroed();
        // SAFETY: the header has enough space, and the data is valid.
        let result =
            unsafe { oracle_dav1d_parse_sequence(header.as_mut_ptr(), data.as_ptr(), data.len()) };
        match result {
            // SAFETY: the fields are numbers, and all numbers are valid for them.
            0 => Ok(unsafe { header.assume_init() }),
            error => Err(error),
        }
    }

    pub struct Decoder {
        decoder: NonNull<c_void>,
        /// From a box, because the decoder also has a pointer to it
        log: NonNull<Log>,
    }

    unsafe extern "C" fn write_log(cookie: *mut c_void, message: *const c_char) {
        // SAFETY: the cookie is the log of an open decoder, and the message ends with a zero.
        let (log, message) = unsafe { (&*cookie.cast::<Log>(), CStr::from_ptr(message)) };
        log.write(message);
    }

    impl super::Decoder for Decoder {
        fn open(settings: &Settings) -> Result<Self, c_int> {
            let log = NonNull::from(Box::leak(Box::<Log>::default()));
            let settings = OracleSettings {
                threads: settings.threads,
                frame_delay: settings.frame_delay,
                apply_grain: settings.apply_grain.into(),
                operating_point: settings.operating_point,
                all_layers: settings.all_layers.into(),
                frame_size_limit: settings.frame_size_limit,
                strict: settings.strict.into(),
                invisible_frames: settings.invisible_frames.into(),
                inloop_filters: settings.inloop_filters,
                frame_type: settings.frame_type,
                log: write_log,
                cookie: log.as_ptr().cast(),
            };
            let mut result = 0;
            // SAFETY: the settings are valid, and the log as long as the decoder.
            let decoder = unsafe { oracle_dav1d_open(&settings, &mut result) };
            let decoder = Self {
                decoder: NonNull::new(decoder).unwrap(),
                log,
            };
            match result {
                0 => Ok(decoder),
                error => Err(error),
            }
        }

        fn send(&mut self, data: &[u8], timestamp: i64) -> Result<(), c_int> {
            // SAFETY: the decoder and the data are valid, and the function copies the data.
            let result = unsafe {
                oracle_dav1d_send(self.decoder.as_ptr(), data.as_ptr(), data.len(), timestamp)
            };
            match result {
                0 => Ok(()),
                error => Err(error),
            }
        }

        fn picture(&mut self) -> Result<Picture, c_int> {
            let mut picture = std::ptr::null_mut();
            // SAFETY: zeros are valid for all fields.
            let mut view: OraclePicture = unsafe { std::mem::zeroed() };
            // SAFETY: all pointers are valid.
            let result =
                unsafe { oracle_dav1d_picture(self.decoder.as_ptr(), &mut picture, &mut view) };
            if result != 0 {
                return Err(result);
            }
            let size = (view.width, view.height);
            let layout = view.layout as u32;
            // SAFETY: the pointers belong to the picture, which is released at the end.
            unsafe {
                let t35 = (0..view.t35_count).map(|index| {
                    let (mut country, mut size) = ([0; 2], 0);
                    let start = oracle_dav1d_t35(picture, index, country.as_mut_ptr(), &mut size);
                    (country, bytes(start, size).unwrap_or_default())
                });
                let look = Picture {
                    size,
                    layout,
                    depth: view.depth,
                    timestamp: view.timestamp,
                    duration: view.duration,
                    offset: view.offset,
                    packet_size: view.size,
                    sequence: *view.sequence,
                    frame: *view.frame,
                    light: view.light.as_ref().copied(),
                    mastering: view.mastering.as_ref().copied(),
                    t35: t35.collect(),
                    planes: planes(view.planes, view.strides, size, layout, view.depth),
                };
                oracle_dav1d_release(picture);
                Ok(look)
            }
        }

        fn flush(&mut self) {
            // SAFETY: the decoder is open.
            unsafe { oracle_dav1d_flush(self.decoder.as_ptr()) };
        }

        fn events(&mut self) -> u32 {
            // SAFETY: the decoder is open.
            unsafe { oracle_dav1d_events(self.decoder.as_ptr()) }
        }

        fn error_timestamp(&mut self) -> i64 {
            // SAFETY: the decoder is open.
            unsafe { oracle_dav1d_error_timestamp(self.decoder.as_ptr()) }
        }

        fn messages(&mut self) -> Vec<String> {
            // SAFETY: the log belongs to `self`.
            unsafe { self.log.as_ref() }.take()
        }
    }

    impl Drop for Decoder {
        fn drop(&mut self) {
            // SAFETY: both belong to `self`, and the decoder uses the log until it is closed.
            unsafe {
                oracle_dav1d_close(self.decoder.as_ptr());
                drop(Box::from_raw(self.log.as_ptr()));
            }
        }
    }
}

mod port {
    use std::ffi::VaList;
    use std::mem;

    use ::dav1d::types::*;
    use ::dav1d::*;

    use super::*;

    extern "C" {
        fn vsnprintf(
            buffer: *mut c_char,
            size: usize,
            format: *const c_char,
            args: VaList,
        ) -> c_int;
    }

    pub fn sizes() -> [usize; 4] {
        [
            size_of::<Dav1dSequenceHeader>(),
            size_of::<Dav1dFrameHeader>(),
            size_of::<Dav1dContentLightLevel>(),
            size_of::<Dav1dMasteringDisplay>(),
        ]
    }

    pub fn set_cpu_mask(mask: u32) {
        // SAFETY: the function only stores the number.
        unsafe { dav1d_set_cpu_flags_mask(mask) };
    }

    pub fn parse_sequence(data: &[u8]) -> Result<Dav1dSequenceHeader, c_int> {
        // SAFETY: the header and the data are valid, and zeros are valid for the header.
        unsafe {
            let mut header = mem::zeroed();
            match dav1d_parse_sequence_header(&mut header, data.as_ptr(), data.len()) {
                0 => Ok(header),
                error => Err(error),
            }
        }
    }

    pub struct Decoder {
        context: *mut Dav1dContext,
        /// From a box, because the context also has a pointer to it
        log: NonNull<Log>,
    }

    unsafe extern "C" fn write_log(cookie: *mut c_void, format: *const c_char, args: VaList) {
        let mut text = [0_u8; 256];
        // SAFETY: the cookie is the log of an open decoder, and the arguments are those of the
        // format.
        let log = unsafe {
            vsnprintf(text.as_mut_ptr().cast(), text.len(), format, args);
            &*cookie.cast::<Log>()
        };
        log.write(CStr::from_bytes_until_nul(&text).unwrap());
    }

    impl super::Decoder for Decoder {
        fn open(from: &Settings) -> Result<Self, c_int> {
            let log = NonNull::from(Box::leak(Box::<Log>::default()));
            let mut decoder = Self {
                context: std::ptr::null_mut(),
                log,
            };
            // SAFETY: zeros are valid for all settings, and the log is as long as the context.
            let result = unsafe {
                let mut settings: Dav1dSettings = mem::zeroed();
                dav1d_default_settings(&mut settings);
                settings.n_threads = from.threads;
                settings.max_frame_delay = from.frame_delay;
                settings.apply_grain = from.apply_grain.into();
                settings.operating_point = from.operating_point;
                settings.all_layers = from.all_layers.into();
                settings.frame_size_limit = from.frame_size_limit;
                settings.strict_std_compliance = from.strict.into();
                settings.output_invisible_frames = from.invisible_frames.into();
                settings.inloop_filters = from.inloop_filters;
                settings.decode_frame_type = from.frame_type;
                settings.logger.callback = Some(write_log);
                settings.logger.cookie = log.as_ptr().cast();
                dav1d_open(&mut decoder.context, &settings)
            };
            match result {
                0 => Ok(decoder),
                error => Err(error),
            }
        }

        fn send(&mut self, bytes: &[u8], timestamp: i64) -> Result<(), c_int> {
            // SAFETY: the context is open, and the data has its own memory.
            let result = unsafe {
                let mut data: Dav1dData = mem::zeroed();
                let copy = dav1d_data_create(&mut data, bytes.len());
                assert!(!copy.is_null());
                copy.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
                data.m.timestamp = timestamp;
                let result = dav1d_send_data(self.context, &mut data);
                dav1d_data_unref(&mut data);
                result
            };
            match result {
                0 => Ok(()),
                error => Err(error),
            }
        }

        fn picture(&mut self) -> Result<Picture, c_int> {
            // SAFETY: the context is open, and the pointers belong to the picture, which is
            // released at the end.
            unsafe {
                let mut picture: Dav1dPicture = mem::zeroed();
                let result = dav1d_get_picture(self.context, &mut picture);
                if result != 0 {
                    return Err(result);
                }
                let size = (picture.p.w, picture.p.h);
                let t35 = (0..picture.n_itut_t35).map(|index| {
                    let t35 = &*picture.itut_t35.add(index);
                    let payload = bytes(t35.payload.cast_const().cast(), t35.payload_size);
                    (
                        [t35.country_code, t35.country_code_extension_byte],
                        payload.unwrap_or_default(),
                    )
                });
                let look = Picture {
                    size,
                    layout: picture.p.layout,
                    depth: picture.p.bpc,
                    timestamp: picture.m.timestamp,
                    duration: picture.m.duration,
                    offset: picture.m.offset,
                    packet_size: picture.m.size,
                    sequence: *picture.seq_hdr,
                    frame: *picture.frame_hdr,
                    light: picture.content_light.as_ref().copied(),
                    mastering: picture.mastering_display.as_ref().copied(),
                    t35: t35.collect(),
                    planes: planes(
                        picture.data.map(<*mut c_void>::cast_const),
                        picture.stride,
                        size,
                        picture.p.layout,
                        picture.p.bpc,
                    ),
                };
                dav1d_picture_unref(&mut picture);
                Ok(look)
            }
        }

        fn flush(&mut self) {
            // SAFETY: the context is open.
            unsafe { dav1d_flush(self.context) };
        }

        fn events(&mut self) -> u32 {
            let mut flags = 0;
            // SAFETY: the context is open.
            assert_eq!(0, unsafe {
                dav1d_get_event_flags(self.context, &mut flags)
            });
            flags
        }

        fn error_timestamp(&mut self) -> i64 {
            // SAFETY: the context is open, and zeros are properties without data.
            unsafe {
                let mut properties: Dav1dDataProps = mem::zeroed();
                let result = dav1d_get_decode_error_data_props(self.context, &mut properties);
                assert_eq!(result, 0);
                let timestamp = properties.timestamp;
                dav1d_data_props_unref(&mut properties);
                timestamp
            }
        }

        fn messages(&mut self) -> Vec<String> {
            // SAFETY: the log belongs to `self`.
            unsafe { self.log.as_ref() }.take()
        }
    }

    impl Drop for Decoder {
        fn drop(&mut self) {
            // SAFETY: both belong to `self`, and the context uses the log until it is closed.
            unsafe {
                if !self.context.is_null() {
                    dav1d_close(&mut self.context);
                }
                drop(Box::from_raw(self.log.as_ptr()));
            }
        }
    }
}

/// Restricts both to the features of the processor in `mask`. 0 leaves only the code without
/// SIMD, but the symbol decoder of the port also needs a build with `--cfg dav1d_portable`.
pub fn set_cpu_mask(mask: u32) {
    original::set_cpu_mask(mask);
    port::set_cpu_mask(mask);
}

/// What came out of a stream
#[derive(Clone, Copy, Debug, Default)]
pub struct Count {
    pub pictures: u32,
    pub errors: u32,
    pub messages: u32,
}

/// Makes all errors of broken frames the same, if `any_error` is set.
fn simplify<T>(result: Result<T, c_int>, any_error: bool) -> Result<T, c_int> {
    result.map_err(|error| match error {
        AGAIN => AGAIN,
        _ if any_error => -libc::EINVAL,
        error => error,
    })
}

/// Decodes a stream with both step by step. Everything must be the same.
pub struct Pair {
    original: original::Decoder,
    port: port::Decoder,
    /// With frame threads, the error of a broken frame depends on the thread that finds it, in
    /// the original too.
    any_error: bool,
    pub count: Count,
}

impl Pair {
    /// `None` if dav1d refuses the settings.
    pub fn open(settings: &Settings) -> Option<Self> {
        assert_eq!(original::sizes(), port::sizes());
        let original = original::Decoder::open(settings);
        let port = port::Decoder::open(settings);
        assert_eq!(original.as_ref().err(), port.as_ref().err());
        Some(Self {
            original: original.ok()?,
            port: port.ok()?,
            any_error: settings.threads > 1 && settings.frame_delay != 1,
            count: Count::default(),
        })
    }

    fn both<T: Debug + PartialEq>(
        &mut self,
        what: &str,
        original: impl FnOnce(&mut original::Decoder) -> T,
        port: impl FnOnce(&mut port::Decoder) -> T,
    ) -> T {
        let value = original(&mut self.original);
        assert_eq!(value, port(&mut self.port), "{what}");
        let messages = self.original.messages();
        assert_eq!(messages, self.port.messages(), "messages of {what}");
        self.count.messages += messages.len() as u32;
        value
    }

    fn check<T>(&mut self, result: Result<T, c_int>) -> Result<T, c_int> {
        if result.as_ref().is_err_and(|&error| error != AGAIN) {
            self.count.errors += 1;
            self.both(
                "error timestamp",
                Decoder::error_timestamp,
                Decoder::error_timestamp,
            );
        }
        result
    }

    fn send(&mut self, data: &[u8], timestamp: i64) -> Result<(), c_int> {
        let any_error = self.any_error;
        let result = self.both(
            "send",
            |decoder| simplify(decoder.send(data, timestamp), any_error),
            |decoder| simplify(decoder.send(data, timestamp), any_error),
        );
        self.check(result)
    }

    fn picture(&mut self) -> Result<(), c_int> {
        let original = simplify(self.original.picture(), self.any_error);
        let port = simplify(self.port.picture(), self.any_error);
        if let (Ok(original), Ok(port)) = (&original, &port) {
            // The samples would fill the terminal.
            let head = |picture: &Picture| Picture {
                planes: Default::default(),
                ..picture.clone()
            };
            assert_eq!(head(original), head(port));
            for (plane, (original, port)) in original.planes.iter().zip(&port.planes).enumerate() {
                let position = original.iter().zip(port).position(|(a, b)| a != b);
                assert_eq!(position, None, "first difference in plane {plane}");
                assert_eq!(original.len(), port.len());
            }
            self.count.pictures += 1;
        }
        let result = self.both("picture", |_| original.map(drop), |_| port.map(drop));
        self.both("events", Decoder::events, Decoder::events);
        self.check(result)
    }

    pub fn flush(&mut self) {
        self.both("flush", Decoder::flush, Decoder::flush);
        assert_eq!(self.picture(), Err(AGAIN));
    }

    /// Sends data, and gets the pictures that dav1d has at once, or only as many as are needed
    /// to get rid of the data.
    pub fn decode(&mut self, data: &[u8], timestamp: i64, all: bool) {
        loop {
            let sent = self.send(data, timestamp);
            while self.picture().is_ok() && all {}
            if sent != Err(AGAIN) {
                return;
            }
        }
    }

    /// Gets the pictures that dav1d still has.
    pub fn drain(&mut self) {
        while self.picture() != Err(AGAIN) {}
    }
}

/// Reads only the header of a sequence with both.
pub fn compare_sequence_headers(data: &[u8]) -> bool {
    let original = original::parse_sequence(data);
    assert_eq!(original, port::parse_sequence(data));
    original.is_ok()
}

/// Splits a file into the packets that the tools of dav1d read from it.
pub mod files {
    fn split<'a>(rest: &mut &'a [u8], size: usize) -> Option<&'a [u8]> {
        let (start, end) = rest.split_at_checked(size)?;
        *rest = end;
        Some(start)
    }

    fn number(rest: &mut &[u8]) -> Option<usize> {
        let mut value = 0;
        for shift in 0..8 {
            let byte = split(rest, 1)?[0];
            value |= usize::from(byte & 0x7f) << (7 * shift);
            if byte & 0x80 == 0 {
                return Some(value);
            }
        }
        None
    }

    /// An IVF file. It can end in the middle of a packet.
    pub fn ivf(file: &[u8]) -> Vec<&[u8]> {
        let mut rest = file.get(32..).unwrap_or_default();
        std::iter::from_fn(|| {
            let header = split(&mut rest, 12)?;
            let size = u32::from_le_bytes(header[..4].try_into().unwrap());
            split(&mut rest, size as usize)
        })
        .filter(|packet| !packet.is_empty())
        .collect()
    }

    /// OBUs with their sizes, as in section 5 of the standard. Each temporal delimiter starts a
    /// packet.
    pub fn section5(file: &[u8]) -> Vec<&[u8]> {
        let mut starts = Vec::new();
        let mut rest = file;
        while !rest.is_empty() {
            let start = file.len() - rest.len();
            let header = rest[0];
            if header >> 3 & 15 == 2 || starts.is_empty() {
                starts.push(start);
            }
            let has_extension = header & 4 != 0;
            let skipped = split(&mut rest, 1 + usize::from(has_extension))
                .and_then(|_| number(&mut rest))
                .and_then(|size| split(&mut rest, size));
            if skipped.is_none() {
                break;
            }
        }
        let ends = starts.iter().skip(1).copied().chain([file.len()]);
        starts
            .iter()
            .zip(ends)
            .map(|(&start, end)| &file[start..end])
            .collect()
    }

    /// The format of annex B, with one OBU in each packet
    pub fn annex_b(file: &[u8]) -> Vec<&[u8]> {
        fn units(mut rest: &[u8]) -> impl Iterator<Item = &[u8]> {
            std::iter::from_fn(move || {
                let size = number(&mut rest)?;
                split(&mut rest, size)
            })
        }
        let packets = units(file).flat_map(units).flat_map(units);
        packets.filter(|packet| !packet.is_empty()).collect()
    }
}
