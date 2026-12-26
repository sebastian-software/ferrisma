// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/codec_dav1d.c.

//! Decodes with dav1d.

#![warn(nonstandard_style, unused, unsafe_op_in_unsafe_fn, clippy::all)]
#![deny(clippy::undocumented_unsafe_blocks)]

use core::ffi::{c_char, c_void, CStr, VaList};
use core::mem;
use core::ops::Deref;
use core::ptr::{self, NonNull};
use std::sync::{Mutex, MutexGuard, PoisonError};

use dav1d::types::{Dav1dContext, Dav1dData, Dav1dPicture, Dav1dSettings};
use dav1d::{
    dav1d_close, dav1d_data_unref, dav1d_data_wrap, dav1d_default_settings, dav1d_get_picture,
    dav1d_open, dav1d_picture_unref, dav1d_send_data, dav1d_version,
};

use crate::boxes::Nclx;
use crate::codec::{CodecImage, CodecPlane, DecodeError, Layers, Limits, Resource, SampleDecoder};
use crate::diag::Diagnostics;
use crate::image::Header;
use crate::input::Sample;
use crate::mem::try_box;
use crate::types::*;

extern "C" {
    fn vsnprintf(buffer: *mut c_char, size: usize, format: *const c_char, args: VaList) -> i32;
}

/// dav1d needs more data before it can return the next picture, or it cannot take more data
/// before somebody gets the next picture.
const AGAIN: i32 = -libc::EAGAIN;

/// The error of dav1d without memory. It also has it if a thread does not start.
const OUT_OF_MEMORY: i32 = -libc::ENOMEM;

/// The error for data that dav1d cannot decode
const INVALID: i32 = -libc::EINVAL;

const MAX_THREADS: i32 = 256;

pub(crate) struct Dav1dDecoder {
    layers: Layers,
    // The picture is dropped first, then the context, which can still write to the log.
    /// The last picture that the caller got
    picture: Option<Picture>,
    context: Option<Context>,
    log: SharedLog,
    missing_resource: Option<Resource>,
}

impl Dav1dDecoder {
    /// `None` if there is no memory.
    pub fn new(layers: Layers) -> Option<Self> {
        Some(Self {
            layers,
            picture: None,
            context: None,
            log: SharedLog::new()?,
            missing_resource: None,
        })
    }

    /// The error is the one of dav1d.
    ///
    /// # Safety
    ///
    /// The data of the sample must be valid as long as the context.
    unsafe fn next_picture(&mut self, sample: &Sample, limits: &Limits) -> Result<Picture, i32> {
        let context = match &mut self.context {
            Some(context) => context,
            None => {
                // SAFETY: the log has a fixed address, and is dropped after the context.
                let context = unsafe { Context::open(self.layers, limits, &self.log)? };
                self.context.insert(context)
            }
        };
        // SAFETY: the caller guarantees it.
        let mut data = unsafe { Data::new(sample.data.as_slice())? };
        let picture = loop {
            context.send(&mut data)?;
            match context.get_picture()? {
                None if data.is_empty() => return Err(INVALID),
                None => {}
                Some(picture) if !picture.is_layer(sample.spatial_id) => {}
                Some(picture) => break picture,
            }
        };
        // The other pictures of the sample are not needed.
        drop(data);
        while context.get_picture()?.is_some() {}
        Ok(picture)
    }
}

impl SampleDecoder for Dav1dDecoder {
    unsafe fn decode(
        &mut self,
        sample: &Sample,
        limits: &Limits,
        diag: &mut Diagnostics,
    ) -> Result<CodecImage, DecodeError> {
        self.missing_resource = None;
        self.log.lock().clear();
        // SAFETY: the caller guarantees it.
        let picture = unsafe { self.next_picture(sample, limits) };
        if let Some(message) = self.log.lock().message() {
            // As in C, this replaces an earlier message.
            diag.clear();
            diag.report(message);
        }
        match picture {
            Ok(picture) => Ok(self.picture.insert(picture).image()),
            Err(error) => {
                self.missing_resource = missing(error, self.context.is_some(), limits);
                Err(DecodeError::Failed)
            }
        }
    }

    fn missing_resource(&self) -> Option<Resource> {
        self.missing_resource
    }
}

/// The resource that dav1d lacked. It starts its threads when it opens.
fn missing(error: i32, is_open: bool, limits: &Limits) -> Option<Resource> {
    match error {
        OUT_OF_MEMORY if !is_open && limits.max_threads > 1 => Some(Resource::Threads),
        OUT_OF_MEMORY => Some(Resource::Memory),
        _ => None,
    }
}

/// The last message of dav1d. Each of its threads can write one.
#[derive(Default)]
struct Log(Mutex<Diagnostics>);

impl Log {
    fn lock(&self) -> MutexGuard<'_, Diagnostics> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The owner of a log that dav1d also has a pointer to. A `Box` must have the only one when it
/// moves.
struct SharedLog(NonNull<Log>);

impl SharedLog {
    /// `None` if there is no memory.
    fn new() -> Option<Self> {
        let log = try_box(Log::default())?;
        Some(Self(NonNull::from(Box::leak(log))))
    }
}

impl Deref for SharedLog {
    type Target = Log;

    fn deref(&self) -> &Log {
        // SAFETY: the log belongs to `self`, and nobody has a mutable reference to it.
        unsafe { self.0.as_ref() }
    }
}

impl Drop for SharedLog {
    fn drop(&mut self) {
        // SAFETY: the pointer comes from a box, and is not used again.
        drop(unsafe { Box::from_raw(self.0.as_ptr()) });
    }
}

/// # Safety
///
/// `cookie` must be a valid [`Log`], and `args` must match the format.
unsafe extern "C" fn write_log(cookie: *mut c_void, format: *const c_char, args: VaList) {
    let mut text = [0_u8; 256];
    // SAFETY: the caller guarantees it for the format and the log. The function writes at most
    // the size of the buffer.
    let log = unsafe {
        vsnprintf(text.as_mut_ptr().cast(), text.len(), format, args);
        &*cookie.cast::<Log>()
    };
    let message = CStr::from_bytes_until_nul(&text).unwrap_or_default();
    let mut log = log.lock();
    log.clear();
    log.report(message.to_string_lossy());
}

/// An open decoder of dav1d. The errors are those of dav1d.
struct Context(NonNull<Dav1dContext>);

impl Context {
    /// # Safety
    ///
    /// The log must be valid as long as the context.
    unsafe fn open(layers: Layers, limits: &Limits, log: &Log) -> Result<Self, i32> {
        let mut context = ptr::null_mut();
        // SAFETY: zeros are valid for all settings, and `dav1d_default_settings` has no other
        // precondition. The caller guarantees that the log is valid for the callback.
        let result = unsafe {
            let mut settings: Dav1dSettings = mem::zeroed();
            dav1d_default_settings(&mut settings);
            // The decoder returns each picture before it gets the next sample.
            settings.max_frame_delay = 1;
            settings.n_threads = limits.max_threads.clamp(1, MAX_THREADS);
            settings.frame_size_limit = limits.size_limit;
            settings.logger.cookie = ptr::from_ref(log).cast_mut().cast();
            settings.logger.callback = Some(write_log);
            settings.operating_point = layers.operating_point.into();
            settings.all_layers = layers.all.into();
            dav1d_open(&mut context, &settings)
        };
        match NonNull::new(context) {
            Some(context) if result == 0 => Ok(Self(context)),
            _ => Err(result),
        }
    }

    /// Takes a part of the data, or nothing if there are pictures to get before.
    fn send(&mut self, data: &mut Data) -> Result<(), i32> {
        if data.is_empty() {
            return Ok(());
        }
        // SAFETY: the context and the data are valid.
        match unsafe { dav1d_send_data(self.0.as_ptr(), &mut data.0) } {
            result if result < 0 && result != AGAIN => Err(result),
            _ => Ok(()),
        }
    }

    /// The next picture, or `None` if the context needs more data.
    fn get_picture(&mut self) -> Result<Option<Picture>, i32> {
        // SAFETY: zeros are a picture without data.
        let mut picture = Picture(unsafe { mem::zeroed() });
        // SAFETY: the context is valid, and the picture has no data that would be lost.
        let result = unsafe { dav1d_get_picture(self.0.as_ptr(), &mut picture.0) };
        match result {
            AGAIN => Ok(None),
            result if result < 0 => Err(result),
            _ => Ok(Some(picture)),
        }
    }
}

impl Drop for Context {
    fn drop(&mut self) {
        // SAFETY: the context belongs to `self`.
        unsafe { dav1d_close(&mut self.0.as_ptr()) };
    }
}

/// Data that dav1d has not taken yet.
struct Data(Dav1dData);

impl Data {
    /// # Safety
    ///
    /// The bytes must be valid as long as the context that gets the data.
    unsafe fn new(bytes: &[u8]) -> Result<Self, i32> {
        /// The memory does not belong to dav1d.
        unsafe extern "C" fn free(_: *const u8, _: *mut c_void) {}

        // dav1d would stop the program with its debug assertions.
        if bytes.is_empty() {
            return Err(INVALID);
        }
        // SAFETY: zeros are no data. The caller guarantees the rest.
        let (data, result) = unsafe {
            let mut data = Self(mem::zeroed());
            let (start, len) = (bytes.as_ptr(), bytes.len());
            let result = dav1d_data_wrap(&mut data.0, start, len, Some(free), ptr::null_mut());
            (data, result)
        };
        match result {
            0 => Ok(data),
            error => Err(error),
        }
    }

    fn is_empty(&self) -> bool {
        self.0.data.is_null()
    }
}

impl Drop for Data {
    fn drop(&mut self) {
        if !self.is_empty() {
            // SAFETY: the data belongs to `self`.
            unsafe { dav1d_data_unref(&mut self.0) };
        }
    }
}

/// A decoded picture. It shares its memory with the decoder.
struct Picture(Dav1dPicture);

impl Picture {
    /// Whether this is the layer that a sample asks for.
    fn is_layer(&self, spatial_id: u8) -> bool {
        // SAFETY: a decoded picture has a header.
        i32::from(spatial_id) == AVIF_SPATIAL_ID_UNSET
            || unsafe { (*self.0.frame_hdr).spatial_id == spatial_id }
    }

    fn image(&self) -> CodecImage {
        let Dav1dPicture {
            p: layout,
            data: planes,
            stride: [luma_stride, chroma_stride],
            ..
        } = self.0;
        let format = match layout.layout {
            0 => AVIF_PIXEL_FORMAT_YUV400,
            1 => AVIF_PIXEL_FORMAT_YUV420,
            2 => AVIF_PIXEL_FORMAT_YUV422,
            3 => AVIF_PIXEL_FORMAT_YUV444,
            _ => AVIF_PIXEL_FORMAT_NONE,
        };
        // SAFETY: a decoded picture has a sequence header.
        let sequence = unsafe { &*self.0.seq_hdr };
        let plane = |index: usize, stride: isize| {
            let data = NonNull::new(planes[index].cast())?;
            let row_bytes = stride as u32;
            Some(CodecPlane { data, row_bytes })
        };
        CodecImage {
            header: Header {
                width: layout.w as u32,
                height: layout.h as u32,
                depth: layout.bpc as u32,
                format,
                chroma_sample_position: sequence.chr,
                is_premultiplied: false,
                color: Nclx {
                    primaries: sequence.pri as avifColorPrimaries,
                    transfer: sequence.trc as avifTransferCharacteristics,
                    matrix: sequence.mtrx as avifMatrixCoefficients,
                    range: match sequence.color_range {
                        0 => AVIF_RANGE_LIMITED,
                        _ => AVIF_RANGE_FULL,
                    },
                },
            },
            planes: match format {
                AVIF_PIXEL_FORMAT_YUV400 => [plane(0, luma_stride), None, None],
                _ => [
                    plane(0, luma_stride),
                    plane(1, chroma_stride),
                    plane(2, chroma_stride),
                ],
            },
        }
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        // SAFETY: the picture belongs to `self`. The function accepts one without data.
        unsafe { dav1d_picture_unref(&mut self.0) };
    }
}

pub(crate) fn version() -> &'static str {
    // SAFETY: the function returns a constant.
    let version = unsafe { CStr::from_ptr(dav1d_version()) };
    version.to_str().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::Bytes;

    #[test]
    fn dav1d_can_lack_memory_or_threads() {
        for (max_threads, resource) in [(1, Resource::Memory), (4, Resource::Threads)] {
            let limits = Limits {
                max_threads,
                size_limit: 0,
                dimension_limit: 0,
            };
            assert_eq!(missing(OUT_OF_MEMORY, false, &limits), Some(resource));
            // The threads run already.
            let resource = Some(Resource::Memory);
            assert_eq!(missing(OUT_OF_MEMORY, true, &limits), resource);
            for is_open in [false, true] {
                assert_eq!(missing(INVALID, is_open, &limits), None);
            }
        }
    }

    #[test]
    fn data_without_a_picture_is_no_missing_resource() {
        let layers = Layers {
            operating_point: 0,
            all: false,
        };
        let limits = Limits {
            max_threads: 1,
            size_limit: 0,
            dimension_limit: 0,
        };
        let mut decoder = Dav1dDecoder::new(layers).unwrap();
        let mut sample = Sample::in_file(0, 2);
        // Nothing, a temporal delimiter, and an OBU that is not complete
        let samples: [(&[u8], bool); 3] = [(&[], false), (&[0x12, 0], false), (&[0x0a, 5], true)];
        for (data, has_message) in samples {
            sample.data = Bytes::Borrowed(data);
            let mut diag = Diagnostics::default();
            // SAFETY: the data is a constant.
            let result = unsafe { decoder.decode(&sample, &limits, &mut diag) };
            assert!(result.is_err());
            assert_eq!(decoder.missing_resource(), None);
            assert_eq!(
                diag.message().is_some(),
                has_message,
                "{:?}",
                diag.message()
            );
        }
    }
}
