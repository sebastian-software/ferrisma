// Copyright © 2018, VideoLAN and dav1d authors
// Copyright © 2026, Sebastian Software GmbH
// SPDX-License-Identifier: BSD-2-Clause

//! The interface of the crate. It has the features of `include/dav1d` of the original, except
//! those that are only for callers in C.

#![warn(missing_docs, unsafe_op_in_unsafe_fn, clippy::all)]
#![deny(clippy::undocumented_unsafe_blocks)]

use core::ptr::NonNull;
use core::{fmt, mem, slice};

use crate::common::picture::dav1d_picture_unref;
use crate::common::{context, obu};
use crate::types::*;

/// The version of the original
pub const VERSION: &str = "1.5.4";

/// The most threads and frames at once
pub const MAX_THREADS: u32 = DAV1D_MAX_THREADS as u32;

/// Gets each message of a decoder, from any of its threads. A message ends with a line feed.
///
/// It must not panic. This can end the process.
pub type Logger = Box<dyn Fn(&str) + Send + Sync>;

/// Why the decoder failed
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// The data is not valid, or a setting is not.
    Invalid,
    /// There is no sequence header in the data.
    NotFound,
    /// There is not enough memory, or a thread did not start.
    OutOfMemory,
    /// The frame is larger than [`Settings::frame_size_limit`].
    TooLarge,
}

impl Error {
    pub(crate) fn from_code(code: i32) -> Self {
        match -code {
            libc::ENOMEM => Self::OutOfMemory,
            libc::ENOENT => Self::NotFound,
            libc::ERANGE => Self::TooLarge,
            _ => Self::Invalid,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Self::Invalid => "invalid data or settings",
            Self::NotFound => "no sequence header",
            Self::OutOfMemory => "not enough memory or threads",
            Self::TooLarge => "the frame is larger than the limit",
        })
    }
}

impl std::error::Error for Error {}

/// The filters after the reconstruction of a frame. A decoder without one of them is faster, but
/// its pictures differ from those of the standard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InloopFilters {
    /// The deblocking filter
    pub deblock: bool,
    /// The constrained directional enhancement filter
    pub cdef: bool,
    /// The loop restoration
    pub restoration: bool,
}

impl InloopFilters {
    /// All filters, as in the standard
    pub const ALL: Self = Self {
        deblock: true,
        cdef: true,
        restoration: true,
    };

    pub(crate) fn flags(self) -> Dav1dInloopFilterType {
        let mut flags = DAV1D_INLOOPFILTER_NONE;
        if self.deblock {
            flags |= DAV1D_INLOOPFILTER_DEBLOCK;
        }
        if self.cdef {
            flags |= DAV1D_INLOOPFILTER_CDEF;
        }
        if self.restoration {
            flags |= DAV1D_INLOOPFILTER_RESTORATION;
        }
        flags
    }
}

/// The frames to decode
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum FrameTypes {
    /// All frames
    All = DAV1D_DECODEFRAMETYPE_ALL,
    /// Only frames that others refer to
    Reference = DAV1D_DECODEFRAMETYPE_REFERENCE,
    /// Only frames that do not refer to others
    Intra = DAV1D_DECODEFRAMETYPE_INTRA,
    /// Only key frames
    Key = DAV1D_DECODEFRAMETYPE_KEY,
}

/// How to decode. The default is the one of the original, without a logger.
pub struct Settings {
    /// Up to [`MAX_THREADS`]. 0 is one for each processor.
    pub threads: u32,
    /// The most frames that are decoded at the same time, up to [`MAX_THREADS`]. With 1, the
    /// decoder returns each picture right after its data. 0 depends on the number of threads.
    ///
    /// With more than one, a damaged stream can block the decoder forever. The original has the
    /// same problem.
    pub max_frame_delay: u32,
    /// Whether the pictures get their film grain.
    pub apply_grain: bool,
    /// Up to 31. Others than 0 are for scalable streams.
    pub operating_point: u8,
    /// Whether all spatial layers of a frame are pictures, or only the highest one.
    pub all_layers: bool,
    /// The most pixels of a frame. 0 is without a limit.
    pub frame_size_limit: u32,
    /// Whether violations of the standard are errors if the decoder could ignore them.
    pub strict: bool,
    /// Whether frames that are not for display are pictures too.
    pub output_invisible_frames: bool,
    /// The filters to apply
    pub inloop_filters: InloopFilters,
    /// The frames to decode
    pub frame_types: FrameTypes,
    /// Gets the messages of the decoder.
    pub logger: Option<Logger>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            threads: 0,
            max_frame_delay: 0,
            apply_grain: true,
            operating_point: 0,
            all_layers: true,
            frame_size_limit: 0,
            strict: false,
            output_invisible_frames: false,
            inloop_filters: InloopFilters::ALL,
            frame_types: FrameTypes::All,
            logger: None,
        }
    }
}

/// What has changed in the stream
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Events {
    /// There is a new sequence header.
    pub new_sequence: bool,
    /// The operating parameters of the sequence header are new.
    pub new_operating_parameters: bool,
}

/// Decodes a stream of AV1.
///
/// Give it the data of the stream with [`send`](Self::send), and get the pictures with
/// [`picture`](Self::picture). At the end of the stream, get the rest of them with
/// [`drain`](Self::drain).
///
/// ```
/// use dav1d::{Decoder, Error, Picture, Settings};
///
/// fn decode(units: &[&[u8]]) -> Result<Vec<Picture>, Error> {
///     let mut decoder = Decoder::open(Settings::default())?;
///     let mut pictures = Vec::new();
///     for unit in units {
///         while !decoder.send(unit, 0)? {
///             pictures.extend(decoder.picture()?);
///         }
///     }
///     while let Some(picture) = decoder.drain()? {
///         pictures.push(picture);
///     }
///     Ok(pictures)
/// }
/// # assert!(decode(&[]).unwrap().is_empty());
/// ```
pub struct Decoder(NonNull<Dav1dContext>);

// SAFETY: the context does not depend on a thread, and its logger can be used by all of them.
unsafe impl Send for Decoder {}

impl Decoder {
    /// Starts the threads.
    pub fn open(settings: Settings) -> Result<Self, Error> {
        let limit = MAX_THREADS;
        if settings.threads > limit
            || settings.max_frame_delay > limit
            || settings.operating_point > 31
        {
            return Err(Error::Invalid);
        }
        // SAFETY: the settings are valid.
        match unsafe { context::open(settings) } {
            Ok(context) => Ok(Self(NonNull::new(context).unwrap())),
            Err(error) => Err(Error::from_code(error)),
        }
    }

    /// Takes a copy of the data, usually of a temporal unit, and decodes it up to the next
    /// picture. The result is `false` if the decoder still has other data, and does not take any.
    /// Get a picture before the next attempt then.
    ///
    /// The pictures of the data have the timestamp. It has no meaning for the decoder.
    ///
    /// After an error, the rest of the data is lost, but the decoder can go on.
    pub fn send(&mut self, data: &[u8], timestamp: i64) -> Result<bool, Error> {
        let context = self.0.as_ptr();
        if data.is_empty() {
            return Err(Error::Invalid);
        }
        // SAFETY: the context is open.
        if !unsafe { context::can_take_data(context) } {
            // SAFETY: as above.
            unsafe { context::set_drain(context, false) };
            return Ok(false);
        }
        let data = Dav1dData::copy(data, timestamp).ok_or(Error::OutOfMemory)?;
        // SAFETY: the context is open and can take data, and the data is valid.
        let result = unsafe {
            context::set_drain(context, false);
            context::send(context, data)
        };
        match result {
            0 => Ok(true),
            error => Err(Error::from_code(error)),
        }
    }

    /// The next picture, or `None` if the decoder needs more data.
    ///
    /// With more than one frame at a time, the decoder can still work on pictures then. Use
    /// [`drain`](Self::drain) at the end of the stream.
    pub fn picture(&mut self) -> Result<Option<Picture>, Error> {
        // SAFETY: zeros are a picture without data.
        let mut picture = unsafe { mem::zeroed() };
        // SAFETY: the context is open, and the picture is empty.
        match unsafe { context::get_picture(self.0.as_ptr(), &mut picture) } {
            0 => Ok(Some(Picture(picture))),
            context::AGAIN => Ok(None),
            error => Err(Error::from_code(error)),
        }
    }

    /// The next picture after the end of the data, or `None` if there are no more. This waits for
    /// the frames that the decoder still works on.
    pub fn drain(&mut self) -> Result<Option<Picture>, Error> {
        // SAFETY: the context is open.
        unsafe { context::set_drain(self.0.as_ptr(), true) };
        self.picture()
    }

    /// Forgets the stream, for example before a jump to another position. The next data must have
    /// a sequence header and a key frame.
    pub fn flush(&mut self) {
        // SAFETY: the context is open.
        unsafe { context::flush(self.0.as_ptr()) };
    }

    /// What has changed since the last call
    pub fn take_events(&mut self) -> Events {
        // SAFETY: the context is open, and only its owner uses the flags.
        let flags = unsafe { mem::take(&mut (*self.0.as_ptr()).event_flags) };
        Events {
            new_sequence: flags & DAV1D_EVENT_FLAG_NEW_SEQUENCE != 0,
            new_operating_parameters: flags & DAV1D_EVENT_FLAG_NEW_OP_PARAMS_INFO != 0,
        }
    }

    /// The timestamp of the last data that could not be parsed or decoded, once. Some errors do not
    /// have it, for example [`Error::TooLarge`].
    pub fn take_error_timestamp(&mut self) -> Option<i64> {
        // SAFETY: the context is open, and only its owner uses the timestamp.
        let timestamp = unsafe { &mut (*self.0.as_ptr()).cached_error_timestamp };
        match mem::replace(timestamp, NO_TIMESTAMP) {
            NO_TIMESTAMP => None,
            timestamp => Some(timestamp),
        }
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        // SAFETY: the context is open, and nobody uses it again.
        unsafe { context::close(self.0.as_ptr()) };
    }
}

/// How the samples of the chroma planes belong to those of the luma plane
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum PixelLayout {
    /// Only luma
    I400 = DAV1D_PIXEL_LAYOUT_I400,
    /// Chroma has half of the width and half of the height.
    I420 = DAV1D_PIXEL_LAYOUT_I420,
    /// Chroma has half of the width.
    I422 = DAV1D_PIXEL_LAYOUT_I422,
    /// Chroma has the same size.
    I444 = DAV1D_PIXEL_LAYOUT_I444,
}

/// The place of a plane in memory
#[derive(Clone, Copy, Debug)]
pub struct Plane {
    /// The first row. The samples are `u8`, or `u16` with more than 8 bits, and they stay valid
    /// and unchanged as long as the picture.
    pub data: NonNull<u8>,
    /// The bytes from one row to the next
    pub stride: usize,
    /// Samples in a row
    pub width: usize,
    /// Rows
    pub height: usize,
}

/// Metadata after ITU-T T.35
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItutT35<'a> {
    /// The country code
    pub country_code: u8,
    /// The second byte if the country code is 0xff, or else 0
    pub country_code_extension: u8,
    /// The bytes after the country code
    pub payload: &'a [u8],
}

/// A decoded picture. It does not need its decoder any more.
pub struct Picture(Dav1dPicture);

// SAFETY: nobody writes to the picture, and its counters of references are atomic.
unsafe impl Send for Picture {}
// SAFETY: as above.
unsafe impl Sync for Picture {}

impl Picture {
    /// The width in pixels
    pub fn width(&self) -> u32 {
        self.0.p.w as u32
    }

    /// The height in pixels
    pub fn height(&self) -> u32 {
        self.0.p.h as u32
    }

    /// The bits of a sample: 8, 10 or 12
    pub fn bit_depth(&self) -> u8 {
        self.0.p.bpc as u8
    }

    /// The layout of the chroma planes
    pub fn layout(&self) -> PixelLayout {
        match self.0.p.layout {
            DAV1D_PIXEL_LAYOUT_I400 => PixelLayout::I400,
            DAV1D_PIXEL_LAYOUT_I420 => PixelLayout::I420,
            DAV1D_PIXEL_LAYOUT_I422 => PixelLayout::I422,
            _ => PixelLayout::I444,
        }
    }

    /// The timestamp of the data
    pub fn timestamp(&self) -> i64 {
        self.0.timestamp
    }

    /// Plane 0 is luma. The chroma planes 1 and 2 are `None` in a picture without them.
    ///
    /// # Panics
    ///
    /// For any other plane
    pub fn plane(&self, index: usize) -> Option<Plane> {
        let data = NonNull::new(self.0.data[index].cast())?;
        let (width, height) = (self.width() as usize, self.height() as usize);
        let (width, height) = match self.layout() {
            _ if index == 0 => (width, height),
            PixelLayout::I420 => (width.div_ceil(2), height.div_ceil(2)),
            PixelLayout::I422 => (width.div_ceil(2), height),
            _ => (width, height),
        };
        let stride = self.0.stride[usize::from(index > 0)] as usize;
        Some(Plane {
            data,
            stride,
            width,
            height,
        })
    }

    /// The bytes of the samples in a row, or `None` for a chroma plane that the picture does not
    /// have. Samples with more than 8 bits have two bytes in the order of the processor.
    ///
    /// # Panics
    ///
    /// For any other plane or row
    pub fn row(&self, plane: usize, row: usize) -> Option<&[u8]> {
        let plane = self.plane(plane)?;
        assert!(row < plane.height);
        let bytes = plane.width * if self.bit_depth() > 8 { 2 } else { 1 };
        // SAFETY: the row is a part of the plane, and the decoder has written its samples.
        Some(unsafe { slice::from_raw_parts(plane.data.as_ptr().add(row * plane.stride), bytes) })
    }

    /// The header of the sequence
    pub fn sequence_header(&self) -> &Dav1dSequenceHeader {
        // SAFETY: each picture has one, and a reference to it.
        unsafe { &*self.0.seq_hdr }
    }

    /// The header of the frame
    pub fn frame_header(&self) -> &Dav1dFrameHeader {
        // SAFETY: each picture has one, and a reference to it.
        unsafe { &*self.0.frame_hdr }
    }

    /// The brightness of the content
    pub fn content_light(&self) -> Option<&Dav1dContentLightLevel> {
        // SAFETY: the picture has a reference to it.
        unsafe { self.0.content_light.as_ref() }
    }

    /// The colors of the display that the content was made with
    pub fn mastering_display(&self) -> Option<&Dav1dMasteringDisplay> {
        // SAFETY: the picture has a reference to it.
        unsafe { self.0.mastering_display.as_ref() }
    }

    /// All metadata after ITU-T T.35
    pub fn itut_t35(&self) -> impl ExactSizeIterator<Item = ItutT35<'_>> {
        let items = match self.0.n_itut_t35 {
            0 => &[],
            // SAFETY: the picture has a reference to this number of items.
            count => unsafe { slice::from_raw_parts(self.0.itut_t35, count) },
        };
        items.iter().map(|item| ItutT35 {
            country_code: item.country_code,
            country_code_extension: item.country_code_extension_byte,
            // SAFETY: the item belongs to the picture, and it always has a payload.
            payload: unsafe { slice::from_raw_parts(item.payload, item.payload_size) },
        })
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        // SAFETY: the references belong to `self`.
        unsafe { dav1d_picture_unref(&mut self.0) };
    }
}

/// Finds the last sequence header in the data, without a decoder.
pub fn parse_sequence_header(data: &[u8]) -> Result<Dav1dSequenceHeader, Error> {
    if data.is_empty() {
        return Err(Error::Invalid);
    }
    // SAFETY: zeros are valid for all fields.
    let mut header = unsafe { mem::zeroed() };
    // SAFETY: the pointers are valid, and there is data.
    match unsafe { obu::dav1d_parse_sequence_header(&mut header, data.as_ptr(), data.len()) } {
        0 => Ok(header),
        error => Err(Error::from_code(error)),
    }
}
