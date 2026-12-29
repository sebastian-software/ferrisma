// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/avif.c, upstream/libavif/src/read.c and
// upstream/libavif/src/write.c.

//! What libavif needs of an AV1 codec, and the codecs that this build has.

#![warn(
    nonstandard_style,
    unused,
    missing_docs,
    unsafe_op_in_unsafe_fn,
    clippy::all
)]

use core::ffi::CStr;
use core::ptr::NonNull;

use crate::avif::ErrorCode;
#[cfg(feature = "codec-aom-decode")]
use crate::codec_aom::AomDecoder;
#[cfg(feature = "codec-aom-encode")]
use crate::codec_aom::AomEncoder;
use crate::codec_dav1d::Dav1dDecoder;
use crate::colr::YuvRange;
use crate::diag::Diagnostics;
use crate::encoder::FixedSettings;
use crate::image::{Header, Image};
use crate::input::{Bytes, Sample};
use crate::mem::try_box;
use crate::plane::Planes;
use crate::tiles::{ItemCategory, Tile};
use crate::utils::push;

/// Underlying AV1/AV2 codec selection (`avifCodecChoice`).
///
/// This crate contains libaom and dav1d. The other names exist because
/// libavif defines them; selecting one reports [`ErrorCode::NoCodecAvailable`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CodecChoice {
    /// Automatic selection (`AVIF_CODEC_CHOICE_AUTO`).
    #[default]
    Auto,
    /// libaom encoder and decoder (`AVIF_CODEC_CHOICE_AOM`).
    Aom,
    /// dav1d decoder (`AVIF_CODEC_CHOICE_DAV1D`).
    Dav1d,
    /// libgav1 decoder (`AVIF_CODEC_CHOICE_LIBGAV1`).
    Libgav1,
    /// rav1e encoder (`AVIF_CODEC_CHOICE_RAV1E`).
    Rav1e,
    /// SVT-AV1 encoder (`AVIF_CODEC_CHOICE_SVT`).
    Svt,
    /// Experimental AVM/AV2 codec (`AVIF_CODEC_CHOICE_AVM`).
    Avm,
}

impl CodecChoice {
    /// Return the codec name if available for decoding.
    #[must_use]
    pub fn decode_name(self) -> Option<&'static str> {
        decoder_name(self)
    }

    /// Return the codec name if available for encoding.
    #[must_use]
    pub fn encode_name(self) -> Option<&'static str> {
        encoder_name(self)
    }
}

/// What the machine did not have enough of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Resource {
    /// Memory
    Memory,
    /// Threads: one could not start.
    Threads,
}

/// The settings that a decoder gets with each sample.
#[derive(Clone)]
pub(crate) struct Limits {
    pub max_threads: i32,
    pub size_limit: u32,
    pub dimension_limit: u32,
}

/// Which layers of an image a decoder returns.
#[derive(Clone, Copy)]
pub(crate) struct Layers {
    pub operating_point: u8,
    /// Whether it returns all of them, or only the last one
    pub all: bool,
}

/// Why there is no image for a sample
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DecodeError {
    /// The codec could not decode it.
    Failed,
    /// There was no memory before the codec got it.
    OutOfMemory,
}

/// A decoder for AV1.
pub(crate) trait SampleDecoder {
    /// Decodes the next image. With color, it is in the planes Y, U and V. An image for alpha
    /// only needs Y. The planes are valid until the decoder gets another sample or is dropped.
    ///
    /// # Safety
    ///
    /// The data of the sample must be valid as long as the decoder, because this can have
    /// pointers to it afterwards.
    unsafe fn decode(
        &mut self,
        sample: &Sample,
        limits: &Limits,
        diag: &mut Diagnostics,
    ) -> Result<CodecImage, DecodeError>;

    /// What was missing when the decoder failed. `None` if the data is the reason, or if the
    /// reason is not known.
    fn missing_resource(&self) -> Option<Resource>;
}

/// An image whose planes are memory of a codec. All samples have values.
pub(crate) struct CodecImage {
    pub header: Header,
    /// Y, U and V
    pub planes: [Option<CodecPlane>; 3],
}

#[derive(Clone, Copy)]
pub(crate) struct CodecPlane {
    pub data: NonNull<u8>,
    /// The distance between two rows
    pub row_bytes: u32,
}

/// A decoder together with the data that it has got.
pub(crate) struct Codec<'io> {
    // Before `samples`, so that it is dropped first
    decoder: Box<dyn SampleDecoder>,
    /// The decoder can still have pointers to all of this.
    samples: Vec<Bytes<'io>>,
}

impl<'io> Codec<'io> {
    /// A codec with the settings that a tile needs.
    pub fn new(
        choice: CodecChoice,
        tile: &Tile,
        diag: &mut Diagnostics,
    ) -> Result<Self, ErrorCode> {
        let layers = Layers {
            operating_point: tile.operating_point,
            all: tile.all_layers,
        };
        let decoder: Option<Box<dyn SampleDecoder>> = match find(choice, |codec| codec.can_decode) {
            Some(AvailableCodec {
                choice: CodecChoice::Dav1d,
                ..
            }) => try_box(Dav1dDecoder::new(layers)).map(|decoder| decoder as _),
            #[cfg(feature = "codec-aom-decode")]
            Some(_) => try_box(AomDecoder::new(layers)).map(|decoder| decoder as _),
            _ => {
                diag.report(
                    "Tile type is av1C but there is no compatible codec available to decode it",
                );
                return Err(ErrorCode::NoCodecAvailable);
            }
        };
        decoder
            .map(Self::from_decoder)
            .ok_or(ErrorCode::OutOfMemory)
    }

    pub fn from_decoder(decoder: Box<dyn SampleDecoder>) -> Self {
        Self {
            decoder,
            samples: Vec::new(),
        }
    }

    /// Decodes a sample. The planes of `image` stay memory of the codec. The result says
    /// whether they have the limited range. After an error, the image has no planes.
    ///
    /// # Safety
    ///
    /// After the codec is destroyed or has decoded another sample, nothing may use planes that
    /// are still in `image` or that another image took from there.
    pub unsafe fn decode(
        &mut self,
        sample: &Sample<'io>,
        category: ItemCategory,
        limits: &Limits,
        diag: &mut Diagnostics,
        image: &mut Image,
    ) -> Result<bool, DecodeError> {
        // The codec replaces what these planes point to.
        image.free_planes(Planes::ALL);
        // The next call after an error can have the same sample again.
        let is_new = |last: &Bytes| !last.shares_memory_with(&sample.data);
        if self.samples.last().is_none_or(is_new) {
            push(&mut self.samples, sample.data.clone()).map_err(|_| DecodeError::OutOfMemory)?;
        }
        // SAFETY: `samples` shares the data, and lives longer than the decoder.
        let decoded = unsafe { self.decoder.decode(sample, limits, diag)? };
        let is_limited_range = decoded.header.color.range == YuvRange::Limited;
        // SAFETY: the planes match the header. The caller guarantees that nobody uses them for
        // too long.
        unsafe { image.set_codec_planes(&decoded, category.is_alpha()) };
        Ok(is_limited_range)
    }

    /// See [`SampleDecoder::missing_resource`].
    pub fn missing_resource(&self) -> Option<Resource> {
        self.decoder.missing_resource()
    }
}

/// An encoder for AV1. It gets all images of an item.
pub(crate) trait ImageEncoder: Send {
    /// Encodes an image, and adds the samples that are complete to `output`. Without another
    /// reason for an error, this returns [`ErrorCode::UnknownError`].
    fn encode(
        &mut self,
        image: &Image,
        settings: &ImageSettings,
        diag: &mut Diagnostics,
        output: &mut Vec<EncodedSample>,
    ) -> Result<(), ErrorCode>;

    /// Adds the samples that the encoder has not returned yet.
    fn finish(
        &mut self,
        diag: &mut Diagnostics,
        output: &mut Vec<EncodedSample>,
    ) -> Result<(), ErrorCode>;
}

/// How a codec encodes an image.
#[cfg_attr(not(feature = "codec-aom-encode"), allow(dead_code))]
pub(crate) struct ImageSettings<'a> {
    pub fixed: &'a FixedSettings,
    pub is_alpha: bool,
    pub quality: i32,
    pub tile_rows_log2: i32,
    pub tile_columns_log2: i32,
    pub changes: Changes,
    /// Settings that only the codec knows, for this image and the next ones
    pub options: &'a [CodecOption],
    /// Whether the codec shall return the sample of an image before it gets the next one
    pub disable_lagged_output: bool,
    /// Whether this is the only image
    pub is_single: bool,
    pub force_keyframe: bool,
}

/// What is different from the settings of the last image.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Changes {
    pub quality: bool,
    pub tile_rows: bool,
    pub tile_columns: bool,
}

/// A setting that only the codec knows.
pub(crate) struct CodecOption {
    /// The name. Before it, `color:`, `c:`, `alpha:` or `a:` can say for which images it is.
    pub key: Box<CStr>,
    pub value: Box<CStr>,
}

pub(crate) struct EncodedSample {
    pub data: Vec<u8>,
    /// Whether a decoder can start with this sample
    pub is_sync: bool,
}

/// An encoder for the images of an item.
pub(crate) fn new_encoder(choice: CodecChoice) -> Result<Box<dyn ImageEncoder>, ErrorCode> {
    match find(choice, |codec| codec.can_encode) {
        #[cfg(feature = "codec-aom-encode")]
        Some(_) => match try_box(AomEncoder::new()) {
            Some(encoder) => Ok(encoder),
            None => Err(ErrorCode::OutOfMemory),
        },
        _ => Err(ErrorCode::NoCodecAvailable),
    }
}

/// A codec that this build has.
struct AvailableCodec {
    choice: CodecChoice,
    name: &'static str,
    version: fn() -> &'static str,
    can_decode: bool,
    can_encode: bool,
}

/// In the order in which the automatic choice takes them.
static AVAILABLE_CODECS: [AvailableCodec; 2] = [
    AvailableCodec {
        choice: CodecChoice::Dav1d,
        name: "dav1d",
        version: crate::codec_dav1d::version,
        can_decode: true,
        can_encode: false,
    },
    AvailableCodec {
        choice: CodecChoice::Aom,
        name: "aom",
        version: crate::codec_aom::version,
        can_decode: cfg!(feature = "codec-aom-decode"),
        can_encode: cfg!(feature = "codec-aom-encode"),
    },
];

fn find(
    choice: CodecChoice,
    is_suitable: fn(&AvailableCodec) -> bool,
) -> Option<&'static AvailableCodec> {
    AVAILABLE_CODECS
        .iter()
        .find(|codec| (choice == CodecChoice::Auto || codec.choice == choice) && is_suitable(codec))
}

/// The name of the codec that decodes with this choice.
pub(crate) fn decoder_name(choice: CodecChoice) -> Option<&'static str> {
    find(choice, |codec| codec.can_decode).map(|codec| codec.name)
}

/// The name of the codec that encodes with this choice.
pub(crate) fn encoder_name(choice: CodecChoice) -> Option<&'static str> {
    find(choice, |codec| codec.can_encode).map(|codec| codec.name)
}

/// The names and versions of all codecs, and what they can do.
pub(crate) fn versions() -> String {
    let versions = AVAILABLE_CODECS.iter().map(|codec| {
        let abilities = match (codec.can_encode, codec.can_decode) {
            (true, true) => " [enc/dec]",
            (true, false) => " [enc]",
            (false, true) => " [dec]",
            (false, false) => "",
        };
        format!("{}{abilities}:{}", codec.name, (codec.version)())
    });
    versions.collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A codec that always fails.
    pub(crate) struct Failing(pub Option<Resource>);

    impl SampleDecoder for Failing {
        unsafe fn decode(
            &mut self,
            _: &Sample,
            _: &Limits,
            _: &mut Diagnostics,
        ) -> Result<CodecImage, DecodeError> {
            Err(DecodeError::Failed)
        }

        fn missing_resource(&self) -> Option<Resource> {
            self.0
        }
    }

    #[test]
    fn codecs_can_do_what_the_features_say() {
        use crate::boxes::CodecType;

        let encodes = cfg!(feature = "codec-aom-encode");
        let decodes = cfg!(feature = "codec-aom-decode");
        for (choice, decoder, encoder) in [
            (CodecChoice::Auto, Some("dav1d"), encodes.then_some("aom")),
            (CodecChoice::Dav1d, Some("dav1d"), None),
            (
                CodecChoice::Aom,
                decodes.then_some("aom"),
                encodes.then_some("aom"),
            ),
            (CodecChoice::Rav1e, None, None),
        ] {
            assert_eq!(decoder_name(choice), decoder);
            assert_eq!(encoder_name(choice), encoder);
            let result = new_encoder(choice).err();
            let expected = ErrorCode::NoCodecAvailable;
            assert_eq!(result, encoder.is_none().then_some(expected));
            let tile = Tile::new(ItemCategory::Color, CodecType::Av1, 1, 1, 0).unwrap();
            let mut diag = Diagnostics::default();
            let result = Codec::new(choice, &tile, &mut diag).err();
            assert_eq!(result, decoder.is_none().then_some(expected));
            assert_eq!(diag.message().is_some(), decoder.is_none());
        }
    }
}
