// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/read.c and upstream/libavif/src/write.c.

//! An AV1 codec behind a function table.

#![warn(nonstandard_style, unused, unsafe_op_in_unsafe_fn, clippy::all)]

use core::ffi::CStr;
use core::ptr::{self, NonNull};
use core::slice;

use crate::avif::{
    avifCodecCreate, avifCodecDestroy, avifCodecName, avifCodecTypeFromChoice, resolve_codec,
};
use crate::diag::Diagnostics;
use crate::image::Image;
use crate::input::{Bytes, Sample};
use crate::rawdata::slice_from_raw;
use crate::tiles::{is_alpha, Tile};
use crate::types::*;
use crate::utils::{check, push};
use crate::write::{avifCodecEncodeOutputCreate, avifCodecEncodeOutputDestroy};

/// The settings that a codec gets before each image.
#[derive(Clone)]
pub(crate) struct Limits {
    pub max_threads: i32,
    pub size_limit: u32,
    pub dimension_limit: u32,
}

/// A codec keeps the pointer to its table, so there is no reference to the table.
pub(crate) struct Codec<'io> {
    raw: NonNull<avifCodec>,
    /// Which codec it is, never the automatic choice
    kind: avifCodecChoice,
    /// The data that the codec has got. It can still have pointers to it.
    samples: Vec<Bytes<'io>>,
}

/// Why there is no image for a sample
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DecodeError {
    /// The codec could not decode it.
    Failed,
    /// There was no memory before the codec got it.
    OutOfMemory,
}

/// How a codec encodes an image. The other settings are in the [`avifEncoder`].
pub(crate) struct ImageSettings {
    pub is_alpha: bool,
    pub tile_rows_log2: i32,
    pub tile_columns_log2: i32,
    pub quality: i32,
    /// What is different from the settings of the last image
    pub changes: avifEncoderChanges,
    /// Whether the codec shall return the sample of an image before it gets the next one
    pub disable_lagged_output: bool,
    pub flags: avifAddImageFlags,
}

/// The samples of an [`EncodeOutput`].
#[derive(Clone, Default)]
pub(crate) struct EncodedSamples<'a>(slice::Iter<'a, avifEncodeSample>);

/// The samples that a codec has encoded.
pub(crate) struct EncodeOutput(NonNull<avifCodecEncodeOutput>);

#[derive(Clone, Copy)]
pub(crate) struct EncodedSample<'a> {
    pub data: &'a [u8],
    /// Whether a decoder can start with this sample
    pub is_sync: bool,
}

/// Whether there is a codec with this name that encodes. All of them make AV1.
pub(crate) fn can_encode(choice: avifCodecChoice) -> bool {
    // SAFETY: the function only searches a table.
    unsafe { !avifCodecName(choice, AVIF_CODEC_FLAG_CAN_ENCODE).is_null() }
}

impl<'io> Codec<'io> {
    /// A codec with the settings that a tile needs.
    pub fn new(
        choice: avifCodecChoice,
        tile: &Tile,
        diag: &mut Diagnostics,
    ) -> Result<Self, avifResult> {
        const CAN_DECODE: avifCodecFlags = AVIF_CODEC_FLAG_CAN_DECODE;

        // SAFETY: the function only searches a table.
        let codec_type = unsafe { avifCodecTypeFromChoice(choice, CAN_DECODE) };
        if codec_type == AVIF_CODEC_TYPE_UNKNOWN {
            diag.report(
                "Tile type is av1C but there is no compatible codec available to decode it",
            );
            return Err(AVIF_RESULT_NO_CODEC_AVAILABLE);
        }
        if choice != AVIF_CODEC_CHOICE_AUTO && codec_type != tile.codec_type {
            // SAFETY: the codec that has the type above also has a name.
            let name = unsafe { CStr::from_ptr(avifCodecName(choice, CAN_DECODE)) };
            diag.report(format_args!(
                "Tile type is av1C but incompatible {} codec was explicitly set as decoding \
                 implementation",
                name.to_string_lossy()
            ));
            return Err(AVIF_RESULT_DECODE_COLOR_FAILED);
        }
        let codec = Self::create(choice, CAN_DECODE)?;
        // SAFETY: the codec is valid and not in use.
        unsafe {
            let codec = codec.raw.as_ptr();
            (*codec).operatingPoint = tile.operating_point;
            (*codec).allLayers = tile.all_layers.into();
        }
        Ok(codec)
    }

    /// A codec that encodes images.
    ///
    /// # Safety
    ///
    /// `options` must be valid as long as the result.
    pub unsafe fn for_encoding(
        choice: avifCodecChoice,
        options: *const avifCodecSpecificOptions,
    ) -> Result<Self, avifResult> {
        let codec = Self::create(choice, AVIF_CODEC_FLAG_CAN_ENCODE)?;
        // SAFETY: the codec is valid and not in use.
        unsafe { (*codec.raw.as_ptr()).csOptions = options };
        Ok(codec)
    }

    fn create(choice: avifCodecChoice, flags: avifCodecFlags) -> Result<Self, avifResult> {
        let kind = resolve_codec(choice, flags).ok_or(AVIF_RESULT_NO_CODEC_AVAILABLE)?;
        let mut codec = ptr::null_mut();
        // SAFETY: the function stores the address of a new codec or null.
        check(unsafe { avifCodecCreate(kind, flags, &mut codec) })?;
        let raw = NonNull::new(codec).ok_or(AVIF_RESULT_OUT_OF_MEMORY)?;
        Ok(Self {
            raw,
            kind,
            samples: Vec::new(),
        })
    }

    /// # Safety
    ///
    /// `raw` must be a valid codec of this kind that belongs to nobody else.
    #[cfg(test)]
    pub unsafe fn from_raw(raw: NonNull<avifCodec>, kind: avifCodecChoice) -> Self {
        Self {
            raw,
            kind,
            samples: Vec::new(),
        }
    }

    /// Which codec it is. This is never the automatic choice.
    pub fn kind(&self) -> avifCodecChoice {
        self.kind
    }

    pub fn as_ptr(&self) -> *mut avifCodec {
        self.raw.as_ptr()
    }

    /// Calls a function of the codec, which can write messages to `diag` meanwhile.
    fn call<R>(&mut self, diag: &mut Diagnostics, function: impl FnOnce(*mut avifCodec) -> R) -> R {
        let codec = self.raw.as_ptr();
        // SAFETY: the codec is valid and not in use.
        unsafe { (*codec).diag = diag };
        let result = function(codec);
        // SAFETY: as above.
        unsafe { (*codec).diag = ptr::null_mut() };
        result
    }

    /// Decodes a sample. The planes of `image` stay memory of the codec. The result says
    /// whether an alpha plane has the limited range. After an error, the image has no planes.
    ///
    /// # Safety
    ///
    /// After the codec is destroyed or has decoded another sample, nothing may use samples that
    /// are still in `image` or that another image took from there.
    pub unsafe fn decode(
        &mut self,
        sample: &Sample<'io>,
        category: avifItemCategory,
        limits: &Limits,
        diag: &mut Diagnostics,
        image: &mut Image,
    ) -> Result<bool, DecodeError> {
        // The next call after an error can have the same sample again.
        let is_new = |last: &Bytes| !last.shares_memory_with(&sample.data);
        if self.samples.last().is_none_or(is_new) {
            push(&mut self.samples, sample.data.clone()).map_err(|_| DecodeError::OutOfMemory)?;
        }
        let bytes = sample.data.as_slice();
        let sample = avifDecodeSample {
            data: avifROData {
                data: bytes.as_ptr(),
                size: bytes.len(),
            },
            ownsData: AVIF_FALSE,
            partialData: AVIF_FALSE,
            itemID: sample.item_id,
            offset: sample.offset,
            size: sample.size,
            spatialID: sample.spatial_id,
            sync: sample.is_sync.into(),
        };
        // The codec replaces what these planes point to.
        image.free_planes(AVIF_PLANES_ALL);
        let is_alpha = is_alpha(category);
        let mut is_limited_range = AVIF_FALSE;
        let mut decoded = avifImage::EMPTY;
        // SAFETY: the codec, the sample and the image are valid. The codec can keep pointers to
        // the data of the sample, because `samples` shares it.
        let is_decoded = self.call(diag, |codec| unsafe {
            (*codec).maxThreads = limits.max_threads;
            (*codec).imageSizeLimit = limits.size_limit;
            (*codec).imageDimensionLimit = limits.dimension_limit;
            let decode = (*codec).getNextImage.ok_or(DecodeError::Failed)?;
            Ok(decode(
                codec,
                &sample,
                is_alpha.into(),
                &mut is_limited_range,
                &mut decoded,
            ))
        })?;
        match is_decoded {
            AVIF_FALSE => Err(DecodeError::Failed),
            _ => {
                // SAFETY: a codec only returns planes that match the other fields. The caller
                // guarantees that nobody uses them for too long.
                unsafe { image.set_codec_planes(&decoded, is_alpha) };
                Ok(is_limited_range != AVIF_FALSE)
            }
        }
    }

    /// Encodes an image. A codec without another reason for an error returns
    /// [`AVIF_RESULT_UNKNOWN_ERROR`].
    ///
    /// # Safety
    ///
    /// `encoder` must be valid, and there must be no reference to its settings. The codec
    /// must come from [`for_encoding`](Self::for_encoding).
    pub unsafe fn encode(
        &mut self,
        encoder: *mut avifEncoder,
        image: &Image,
        settings: &ImageSettings,
        diag: &mut Diagnostics,
        output: &mut EncodeOutput,
    ) -> Result<(), avifResult> {
        // SAFETY: the caller guarantees it for the encoder. The codec only reads the image,
        // and it adds samples to the output with `avifCodecEncodeOutputAddSample`.
        self.call(diag, |codec| unsafe {
            let encode = (*codec).encodeImage.ok_or(AVIF_RESULT_INTERNAL_ERROR)?;
            check(encode(
                codec,
                encoder,
                &image.as_c(),
                settings.is_alpha.into(),
                settings.tile_rows_log2,
                settings.tile_columns_log2,
                settings.quality,
                settings.changes,
                settings.disable_lagged_output.into(),
                settings.flags,
                output.0.as_ptr(),
            ))
        })
    }

    /// Replaces the functions that encode.
    #[cfg(test)]
    pub fn set_encoder(
        &mut self,
        encode: <avifCodecEncodeImageFunc as IntoIterator>::Item,
        finish: <avifCodecEncodeFinishFunc as IntoIterator>::Item,
    ) {
        // SAFETY: the codec is valid and not in use.
        unsafe {
            (*self.raw.as_ptr()).encodeImage = Some(encode);
            (*self.raw.as_ptr()).encodeFinish = Some(finish);
        }
    }

    /// Adds the samples that the codec has not returned yet, and says whether that worked.
    pub fn finish(&mut self, diag: &mut Diagnostics, output: &mut EncodeOutput) -> bool {
        // SAFETY: the codec is valid. For the output, see `encode`.
        self.call(diag, |codec| unsafe {
            (*codec)
                .encodeFinish
                .is_some_and(|finish| finish(codec, output.0.as_ptr()) != AVIF_FALSE)
        })
    }
}

impl Drop for Codec<'_> {
    fn drop(&mut self) {
        // SAFETY: the codec belongs to `self`.
        unsafe { avifCodecDestroy(self.raw.as_ptr()) };
    }
}

impl EncodeOutput {
    pub fn new() -> Result<Self, avifResult> {
        // SAFETY: the function has no precondition.
        let output = unsafe { avifCodecEncodeOutputCreate() };
        Ok(Self(NonNull::new(output).ok_or(AVIF_RESULT_OUT_OF_MEMORY)?))
    }

    pub fn samples(&self) -> EncodedSamples<'_> {
        // SAFETY: the output is valid.
        let samples = unsafe {
            let samples = &self.0.as_ref().samples;
            slice_from_raw(samples.sample, samples.count as usize)
        };
        EncodedSamples(samples.iter())
    }
}

impl<'a> Iterator for EncodedSamples<'a> {
    type Item = EncodedSample<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        let sample = self.0.next()?;
        Some(EncodedSample {
            // SAFETY: the sample comes from a valid output and owns its data.
            data: unsafe { sample.data.as_slice() },
            is_sync: sample.sync != AVIF_FALSE,
        })
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.0.size_hint()
    }
}

impl ExactSizeIterator for EncodedSamples<'_> {}

impl Drop for EncodeOutput {
    fn drop(&mut self) {
        // SAFETY: the output belongs to `self`.
        unsafe { avifCodecEncodeOutputDestroy(self.0.as_ptr()) };
    }
}
