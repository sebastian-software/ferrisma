// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/read.c.

//! An AV1 decoder behind the function table of the C API.

#![warn(nonstandard_style, unused, unsafe_op_in_unsafe_fn, clippy::all)]

use core::ffi::CStr;
use core::ptr::{self, NonNull};

use crate::avif::{avifCodecCreate, avifCodecDestroy, avifCodecName, avifCodecTypeFromChoice};
use crate::c_api::check;
use crate::image::Image;
use crate::input::{Sample, SharedDiagnostics};
use crate::tiles::{is_alpha, Tile};
use crate::types::*;

/// The settings that a codec gets before each image.
pub(crate) struct Limits {
    pub max_threads: i32,
    pub size_limit: u32,
    pub dimension_limit: u32,
}

/// A codec keeps the pointer to its table, so there is no reference to the table.
pub(crate) struct Codec(NonNull<avifCodec>);

/// The codec could not decode a sample.
pub(crate) struct DecodeError;

impl Codec {
    /// A codec with the settings that a tile needs. It writes its messages to `diag`.
    pub fn new(
        choice: avifCodecChoice,
        tile: &Tile,
        diag: &mut SharedDiagnostics,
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
        let mut codec = ptr::null_mut();
        // SAFETY: the function stores the address of a new codec or null.
        check(unsafe { avifCodecCreate(choice, CAN_DECODE, &mut codec) })?;
        let codec = Self(NonNull::new(codec).ok_or(AVIF_RESULT_OUT_OF_MEMORY)?);
        // SAFETY: the codec is valid and not in use.
        unsafe {
            let codec = codec.0.as_ptr();
            (*codec).diag = diag.as_ptr();
            (*codec).operatingPoint = tile.operating_point;
            (*codec).allLayers = tile.all_layers.into();
        }
        Ok(codec)
    }

    /// # Safety
    ///
    /// `codec` must be a valid codec that belongs to nobody else.
    pub unsafe fn from_raw(codec: NonNull<avifCodec>) -> Self {
        Self(codec)
    }

    pub fn as_ptr(&self) -> *mut avifCodec {
        self.0.as_ptr()
    }

    /// Decodes a sample. The planes of `image` stay memory of the codec. The result says
    /// whether an alpha plane has the limited range.
    ///
    /// # Safety
    ///
    /// The codec keeps pointers to the data of the sample, so this must stay valid until the
    /// codec is destroyed. Afterwards, or after the codec has decoded another sample, nothing
    /// may use samples that are still in `image` or that another image took from there.
    pub unsafe fn decode(
        &mut self,
        sample: &Sample,
        category: avifItemCategory,
        limits: &Limits,
        diag: &mut SharedDiagnostics,
        image: &mut Image,
    ) -> Result<bool, DecodeError> {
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
        let mut is_limited_range = AVIF_FALSE;
        // SAFETY: the codec, the sample, the diagnostics and the image are valid. The codec
        // only gives the image planes that match its other fields.
        let is_decoded = unsafe {
            let codec = self.0.as_ptr();
            (*codec).diag = diag.as_ptr();
            (*codec).maxThreads = limits.max_threads;
            (*codec).imageSizeLimit = limits.size_limit;
            (*codec).imageDimensionLimit = limits.dimension_limit;
            let decode = (*codec).getNextImage.ok_or(DecodeError)?;
            decode(
                codec,
                &sample,
                is_alpha(category).into(),
                &mut is_limited_range,
                image.as_ptr(),
            )
        };
        match is_decoded {
            AVIF_FALSE => Err(DecodeError),
            _ => Ok(is_limited_range != AVIF_FALSE),
        }
    }
}

impl Drop for Codec {
    fn drop(&mut self) {
        // SAFETY: the codec belongs to `self`.
        unsafe { avifCodecDestroy(self.0.as_ptr()) };
    }
}
