// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/write.c.

//! The content of the items that no codec makes: derived images and metadata.

#![forbid(unsafe_code)]
#![warn(nonstandard_style, unused, clippy::all)]

use crate::exif::tiff_header_offset;
use crate::input::SharedDiagnostics;
use crate::sampletransform::recipe_tokens;
use crate::source::GainMapView;
use crate::stream::write_part;
use crate::tiles::Grid;
use crate::types::*;

// ISO/IEC 23008-12 Section 6.6.2.3.2
pub(crate) fn image_grid(grid: &Grid) -> Result<Vec<u8>, avifResult> {
    write_part(|w| {
        w.write_u8(0)?; // version
        let size = u16::try_from(grid.width)
            .ok()
            .zip(u16::try_from(grid.height).ok());
        w.write_u8(size.is_none().into())?; // flags
        w.write_u8((grid.rows - 1) as u8)?;
        w.write_u8((grid.columns - 1) as u8)?;
        match size {
            Some((width, height)) => {
                w.write_u16(width)?;
                w.write_u16(height)
            }
            None => {
                w.write_u32(grid.width)?;
                w.write_u32(grid.height)
            }
        }
    })
}

/// The metadata of a gain map, with a version. The latter is from ISO/IEC 23008-12:2024
/// Section 6.6.2.4.2 (amendment "Support for tone map derived image items and other
/// improvements"), and the metadata is from ISO 21496-1 Section C.2.2.
pub(crate) fn tone_mapped_image(
    gain_map: GainMapView,
    diag: &mut SharedDiagnostics,
) -> Result<Vec<u8>, avifResult> {
    gain_map.check_metadata(diag)?;
    let channels = [0, 1, 2].map(|channel| channel_values(gain_map, channel));
    let is_multichannel = channels[1..].iter().any(|channel| *channel != channels[0]);
    write_part(|w| {
        w.write_u8(0)?; // version of the item
        w.write_u16(0)?; // minimum_version
        w.write_u16(0)?; // writer_version
        w.write_bits(is_multichannel.into(), 1)?;
        w.write_bits(gain_map.useBaseColorSpace as u32, 1)?;
        w.write_bits(0, 6)?;
        for headroom in [gain_map.baseHdrHeadroom, gain_map.alternateHdrHeadroom] {
            w.write_u32(headroom.n)?;
            w.write_u32(headroom.d)?;
        }
        let count = if is_multichannel { 3 } else { 1 };
        channels[..count]
            .iter()
            .flatten()
            .try_for_each(|value| w.write_u32(*value))
    })
}

/// The five fractions of a channel in the order of the file.
fn channel_values(gain_map: GainMapView, channel: usize) -> [u32; 10] {
    let min = gain_map.gainMapMin[channel];
    let max = gain_map.gainMapMax[channel];
    let gamma = gain_map.gainMapGamma[channel];
    let base = gain_map.baseOffset[channel];
    let alternate = gain_map.alternateOffset[channel];
    [
        min.n as u32,
        min.d,
        max.n as u32,
        max.d,
        gamma.n,
        gamma.d,
        base.n as u32,
        base.d,
        alternate.n as u32,
        alternate.d,
    ]
}

/// The expression of a recipe. The inputs together have unsigned values of 16 bits, but the
/// intermediate results are signed, so they need 32 bits.
pub(crate) fn sample_transform(recipe: avifSampleTransformRecipe) -> Result<Vec<u8>, avifResult> {
    let tokens = recipe_tokens(recipe).ok_or(AVIF_RESULT_NOT_IMPLEMENTED)?;
    write_part(|w| {
        // The version (2 bits) and the reserved bits (4) are zero.
        w.write_u8(AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_32 as u8)?;
        w.write_u8(tokens.len() as u8)?;
        tokens.iter().try_for_each(|token| match token.type_0 {
            AVIF_SAMPLE_TRANSFORM_CONSTANT => {
                w.write_u8(AVIF_SAMPLE_TRANSFORM_CONSTANT as u8)?;
                w.write_u32(token.constant as u32)
            }
            AVIF_SAMPLE_TRANSFORM_INPUT_IMAGE_ITEM_INDEX => w.write_u8(token.inputImageItemIndex),
            operator => w.write_u8(operator as u8),
        })
    })
}

/// ISO/IEC 23008-12 Section A.2.1: the position of the TIFF header, and the Exif data.
pub(crate) fn exif(exif: &[u8]) -> Result<Vec<u8>, avifResult> {
    let offset = tiff_header_offset(exif).map_err(|_| AVIF_RESULT_INVALID_EXIF_PAYLOAD)?;
    write_part(|w| {
        w.reserve(4 + exif.len())?;
        w.write_u32(offset as u32)?;
        w.write(exif)
    })
}
