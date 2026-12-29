// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/codec_dav1d.c.

//! Decodes with dav1d.

#![deny(unsafe_code)]
#![warn(nonstandard_style, unused, clippy::all)]

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use dav1d::{Decoder, Error, Picture, PixelLayout, Settings, MAX_THREADS};

use crate::boxes::Nclx;
use crate::codec::{CodecImage, CodecPlane, DecodeError, Layers, Limits, Resource, SampleDecoder};
use crate::colr::{ColorPrimaries, MatrixCoefficients, TransferCharacteristics, YuvRange};
use crate::diag::Diagnostics;
use crate::image::{ChromaSamplePosition, Header, PixelFormat};
use crate::input::Sample;

pub(crate) struct Dav1dDecoder {
    layers: Layers,
    /// The last picture that the caller got
    picture: Option<Picture>,
    decoder: Option<Decoder>,
    log: Arc<Log>,
    missing_resource: Option<Resource>,
}

impl Dav1dDecoder {
    pub fn new(layers: Layers) -> Self {
        Self {
            layers,
            picture: None,
            decoder: None,
            log: Arc::default(),
            missing_resource: None,
        }
    }

    fn next_picture(&mut self, sample: &Sample, limits: &Limits) -> Result<Picture, Error> {
        let decoder = match &mut self.decoder {
            Some(decoder) => decoder,
            None => self.decoder.insert(open(self.layers, limits, &self.log)?),
        };
        let mut is_sent = false;
        let picture = loop {
            if !is_sent {
                is_sent = decoder.send(sample.data.as_slice(), 0)?;
            }
            match decoder.picture()? {
                None if is_sent => return Err(Error::Invalid),
                Some(picture) if is_layer(&picture, sample.spatial_id) => break picture,
                _ => {}
            }
        };
        // The other pictures of the sample are not needed.
        while decoder.picture()?.is_some() {}
        Ok(picture)
    }
}

fn open(layers: Layers, limits: &Limits, log: &Arc<Log>) -> Result<Decoder, Error> {
    let log = Arc::clone(log);
    Decoder::open(Settings {
        threads: limits.max_threads.clamp(1, MAX_THREADS as i32) as u32,
        // The decoder returns each picture before it gets the next sample.
        max_frame_delay: 1,
        frame_size_limit: limits.size_limit,
        operating_point: layers.operating_point,
        all_layers: layers.all,
        logger: Some(Box::new(move |message| log.write(message))),
        ..Settings::default()
    })
}

impl SampleDecoder for Dav1dDecoder {
    // Only the trait makes this unsafe. dav1d copies the data.
    #[allow(unsafe_code)]
    unsafe fn decode(
        &mut self,
        sample: &Sample,
        limits: &Limits,
        diag: &mut Diagnostics,
    ) -> Result<CodecImage, DecodeError> {
        self.missing_resource = None;
        self.log.lock().clear();
        let picture = self.next_picture(sample, limits);
        if let Some(message) = self.log.lock().message() {
            // As in C, this replaces an earlier message.
            diag.clear();
            diag.report(message);
        }
        match picture {
            Ok(picture) => Ok(image(self.picture.insert(picture))),
            Err(error) => {
                self.missing_resource = missing(error, self.decoder.is_some(), limits);
                Err(DecodeError::Failed)
            }
        }
    }

    fn missing_resource(&self) -> Option<Resource> {
        self.missing_resource
    }
}

/// The resource that dav1d lacked. It starts its threads when it opens.
fn missing(error: Error, is_open: bool, limits: &Limits) -> Option<Resource> {
    match error {
        Error::OutOfMemory if !is_open && limits.max_threads > 1 => Some(Resource::Threads),
        Error::OutOfMemory => Some(Resource::Memory),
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

    fn write(&self, message: &str) {
        let mut log = self.lock();
        log.clear();
        log.report(message);
    }
}

/// Whether this is the layer that a sample asks for.
fn is_layer(picture: &Picture, spatial_id: Option<u8>) -> bool {
    spatial_id.is_none_or(|id| picture.frame_header().spatial_id == id)
}

/// The planes stay memory of the picture.
fn image(picture: &Picture) -> CodecImage {
    let sequence = picture.sequence_header();
    CodecImage {
        header: Header {
            width: picture.width(),
            height: picture.height(),
            depth: picture.bit_depth().into(),
            format: match picture.layout() {
                PixelLayout::I400 => PixelFormat::Yuv400,
                PixelLayout::I420 => PixelFormat::Yuv420,
                PixelLayout::I422 => PixelFormat::Yuv422,
                PixelLayout::I444 => PixelFormat::Yuv444,
            },
            chroma_sample_position: ChromaSamplePosition::from_code(sequence.chr),
            is_premultiplied: false,
            color: Nclx {
                primaries: ColorPrimaries(sequence.pri as u16),
                transfer: TransferCharacteristics(sequence.trc as u16),
                matrix: MatrixCoefficients(sequence.mtrx as u16),
                range: match sequence.color_range {
                    0 => YuvRange::Limited,
                    _ => YuvRange::Full,
                },
            },
        },
        planes: [0, 1, 2].map(|index| {
            let plane = picture.plane(index)?;
            Some(CodecPlane {
                data: plane.data,
                row_bytes: plane.stride as u32,
            })
        }),
    }
}

pub(crate) fn version() -> &'static str {
    dav1d::VERSION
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
            assert_eq!(missing(Error::OutOfMemory, false, &limits), Some(resource));
            // The threads run already.
            let resource = Some(Resource::Memory);
            assert_eq!(missing(Error::OutOfMemory, true, &limits), resource);
            for is_open in [false, true] {
                assert_eq!(missing(Error::Invalid, is_open, &limits), None);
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
        let mut decoder = Dav1dDecoder::new(layers);
        let mut sample = Sample::in_file(0, 2);
        // Nothing, a temporal delimiter, and an OBU that is not complete
        let samples: [(&[u8], bool); 3] = [(&[], false), (&[0x12, 0], false), (&[0x0a, 5], true)];
        for (data, has_message) in samples {
            sample.data = Bytes::Borrowed(data);
            let mut diag = Diagnostics::default();
            // SAFETY: the data is a constant.
            #[allow(unsafe_code)]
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
