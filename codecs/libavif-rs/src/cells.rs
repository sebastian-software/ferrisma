// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/write.c.

//! The images that the caller gives to the encoder, and the images that it makes from them
//! for the codec.
//!
//! The messages in the diagnostics are those of the C code.

#![warn(nonstandard_style, unused, unsafe_op_in_unsafe_fn, clippy::all)]

use crate::boxes::copy_bytes;
use crate::codec::{Codec, EncodeOutput, Limits};
use crate::image::ImageBox;
use crate::input::{Bytes, Sample, SharedDiagnostics};
use crate::plane::{InputPlane, Planes};
use crate::sampletransform::{self, constant, input, operator};
use crate::source::ImageView;
use crate::tiles::{is_transform_input, Grid};
use crate::types::*;
use crate::utils::vec_with_capacity;

/// The parts of an image, row by row. A single image is a grid with one cell.
pub(crate) struct Cells<'a> {
    columns: u32,
    rows: u32,
    /// Not empty
    images: Vec<ImageView<'a>>,
    /// What the messages call an image
    name: &'static str,
}

impl<'a> Cells<'a> {
    pub fn new(columns: u32, rows: u32, images: &[ImageView<'a>]) -> Result<Self, avifResult> {
        if images.is_empty() || images.len() != columns as usize * rows as usize {
            return Err(AVIF_RESULT_INVALID_ARGUMENT);
        }
        let mut copy = vec_with_capacity(images.len())?;
        copy.extend_from_slice(images);
        Ok(Self {
            columns,
            rows,
            images: copy,
            name: "image",
        })
    }

    /// The gain maps of all cells, or `None` if there are none.
    pub fn gain_maps(&self, diag: &mut SharedDiagnostics) -> Result<Option<Self>, avifResult> {
        const INVALID: avifResult = AVIF_RESULT_INVALID_IMAGE_GRID;

        let with_image = |cell: &ImageView<'a>| {
            let gain_map = cell.gain_map()?;
            Some((gain_map, gain_map.image()?))
        };
        let first = with_image(&self.first());
        let mut images = vec_with_capacity(self.images.len())?;
        for cell in &self.images {
            let (first, cell) = match (first, with_image(cell)) {
                (None, None) => continue,
                (Some((first, _)), Some(cell)) => (first, cell),
                _ => {
                    diag.report(
                        "cells should either all have a gain map image, or none of them should, \
                         found a mix",
                    );
                    return Err(INVALID);
                }
            };
            let (gain_map, image) = cell;
            if !first.has_same_alternate(gain_map) {
                diag.report(
                    "all cells should have the same alternate image metadata in the gain map",
                );
                return Err(INVALID);
            }
            if !first.has_same_metadata(gain_map) {
                diag.report("all cells should have the same gain map metadata");
                return Err(INVALID);
            }
            images.push(image);
        }
        Ok((!images.is_empty()).then_some(Self {
            images,
            name: "gain map",
            ..*self
        }))
    }

    pub fn first(&self) -> ImageView<'a> {
        self.images[0]
    }

    /// The cell at the bottom right, which can be smaller.
    pub fn last(&self) -> ImageView<'a> {
        self.images[self.images.len() - 1]
    }

    pub fn images(&self) -> &[ImageView<'a>] {
        &self.images
    }

    pub fn is_grid(&self) -> bool {
        self.images.len() > 1
    }

    /// The size of the whole image. The cells must be valid.
    pub fn grid(&self) -> Grid {
        let (first, last) = (self.first(), self.last());
        Grid {
            rows: self.rows,
            columns: self.columns,
            width: (self.columns - 1) * first.width + last.width,
            height: (self.rows - 1) * first.height + last.height,
        }
    }

    pub fn validate(&self, diag: &mut SharedDiagnostics) -> Result<(), avifResult> {
        const INVALID: avifResult = AVIF_RESULT_INVALID_IMAGE_GRID;

        let name = self.name;
        let (first, last) = (self.first(), self.last());
        let (width, height) = first.size();
        let (last_width, last_height) = last.size();
        if width > 65536 || height > 65536 {
            diag.report(format_args!(
                "the first {name} cell has invalid dimensions for AV1 and AV2: {width}x{height}"
            ));
            return Err(AVIF_RESULT_INVALID_ARGUMENT);
        }
        let columns = self.columns as usize;
        for (index, cell) in self.images.iter().enumerate() {
            let is_last_column = (index + 1).is_multiple_of(columns);
            let is_last_row = index + columns >= self.images.len();
            let expected_width = if is_last_column { last_width } else { width };
            let expected_height = if is_last_row { last_height } else { height };
            if cell.size() != (expected_width, expected_height) {
                diag.report(format_args!(
                    "{name} cell {index} has invalid dimensions: expected \
                     {expected_width}x{expected_height} found {}x{}",
                    cell.width, cell.height
                ));
                return Err(INVALID);
            }
            // MIAF (ISO 23000-22:2019), Section 7.3.11.4.1: the cells shall have the same
            // decoder configuration.
            if cell.depth != first.depth
                || cell.yuvFormat != first.yuvFormat
                || cell.color() != first.color()
                || cell.has_alpha() != first.has_alpha()
                || cell.alphaPremultiplied != first.alphaPremultiplied
            {
                diag.report(
                    "all grid cells should have the same value for: depth, yuvFormat, yuvRange, \
                     colorPrimaries, transferCharacteristics, matrixCoefficients, alphaPlane \
                     presence, alphaPremultiplied",
                );
                return Err(INVALID);
            }
            // AV1 (Version 1.0.0 with Errata 1), Section 6.4.2. The matrix is in the `colr`
            // box and not in the sequence header, but the rule applies anyway.
            if cell.matrixCoefficients == AVIF_MATRIX_COEFFICIENTS_IDENTITY
                && cell.yuvFormat != AVIF_PIXEL_FORMAT_YUV444
            {
                diag.report("subsampling must be 0 (4:4:4) with identity matrix coefficients");
                return Err(AVIF_RESULT_INVALID_ARGUMENT);
            }
            if !cell.has_luma() {
                return Err(AVIF_RESULT_NO_CONTENT);
            }
        }
        if last_width > width || last_height > height {
            diag.report(format_args!(
                "the last {name} cell can be smaller but not larger than the other cells which \
                 are {width}x{height}, found {last_width}x{last_height}"
            ));
            return Err(INVALID);
        }
        let grid = self.grid();
        if self.is_grid() && !first.can_be_cell_of(grid.width, grid.height, diag) {
            return Err(INVALID);
        }
        Ok(())
    }
}

/// A larger copy of an image. The new samples are copies of those at the right and the
/// bottom edge.
pub(crate) fn padded(source: ImageView, width: u32, height: u32) -> Result<ImageBox, avifResult> {
    let mut image = ImageBox::empty()?;
    image.copy_metadata(source)?;
    image.set_layout(width, height, source.depth);
    let mut planes = AVIF_PLANES_YUV;
    if source.has_alpha() {
        planes |= AVIF_PLANES_A;
    }
    // SAFETY: the loop writes all samples, or the image is dropped.
    unsafe { image.allocate_planes(planes)? };
    let source_planes = source.input_planes(planes);
    let planes = source_planes.iter().zip(image.output_planes(planes));
    for (source, target) in planes {
        let (Some(source), Some(target)) = (source, target) else {
            continue;
        };
        let (width, height) = target.layout().dimensions();
        let (source_width, source_height) = source.layout().dimensions();
        if width == 0 || height == 0 {
            // There is no chroma.
            continue;
        }
        if source_width == 0 || source_height == 0 {
            return Err(AVIF_RESULT_NO_CONTENT);
        }
        for y in 0..height {
            let source = source.row(y.min(source_height - 1));
            let source = source.ok_or(AVIF_RESULT_INVALID_ARGUMENT)?;
            let target = target.row(y).ok_or(AVIF_RESULT_INTERNAL_ERROR)?;
            for x in 0..width {
                target.set(x, source.get(x.min(source_width - 1)));
            }
        }
    }
    Ok(image)
}

/// Which input of a sample transform an item is.
pub(crate) struct TransformInput {
    pub recipe: avifSampleTransformRecipe,
    pub category: avifItemCategory,
    pub planes: avifPlanesFlags,
    pub is_lossless: bool,
}

impl TransformInput {
    /// Whether this is the image that decoders without support for the transform show.
    fn is_base(&self) -> bool {
        matches!(self.category, AVIF_ITEM_COLOR | AVIF_ITEM_ALPHA)
    }

    /// The part of `original` that the item has to encode. `encode_output` returns the
    /// encoded base image, if there is one.
    pub fn image<'a>(
        &self,
        original: ImageView,
        encoded_base: impl FnOnce() -> Result<&'a EncodeOutput, avifResult>,
        max_threads: i32,
        diag: &mut SharedDiagnostics,
    ) -> Result<ImageBox, avifResult> {
        const X: avifSampleTransformToken = input(1);
        const BASE: avifSampleTransformToken = input(2);
        const SUM: avifSampleTransformToken = operator(AVIF_SAMPLE_TRANSFORM_SUM);
        const DIFFERENCE: avifSampleTransformToken = operator(AVIF_SAMPLE_TRANSFORM_DIFFERENCE);
        const PRODUCT: avifSampleTransformToken = operator(AVIF_SAMPLE_TRANSFORM_PRODUCT);
        const QUOTIENT: avifSampleTransformToken = operator(AVIF_SAMPLE_TRANSFORM_QUOTIENT);
        const AND: avifSampleTransformToken = operator(AVIF_SAMPLE_TRANSFORM_AND);

        if original.depth != 16 || !self.is_base() && !is_transform_input(self.category) {
            return Err(AVIF_RESULT_INTERNAL_ERROR);
        }
        let image = original.input_planes(self.planes);
        let transformed = |depth: u32, tokens: &[_], inputs: &[Planes<InputPlane>]| {
            let mut target =
                ImageBox::new(original.width, original.height, depth, original.yuvFormat)?;
            // SAFETY: `apply` writes all samples, or the image is dropped.
            unsafe { target.allocate_planes(self.planes)? };
            sampletransform::apply(
                &target.output_planes(self.planes),
                AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_32,
                tokens,
                inputs,
            )?;
            Ok(target)
        };
        match (self.recipe, self.is_base()) {
            (AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_8B_8B, true) => {
                transformed(8, &[X, constant(256), QUOTIENT], &[image])
            }
            (AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_8B_8B, false) => {
                transformed(8, &[X, constant(255), AND], &[image])
            }
            (
                AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_4B
                | AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_8B_OVERLAP_4B,
                true,
            ) => transformed(12, &[X, constant(16), QUOTIENT], &[image]),
            (AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_4B, false) => {
                // The least depth of an image item is 8, so the four bits become the upper
                // ones. If the codec changes them, the offset makes the decoder round its
                // result instead of cutting it.
                let offset = if self.is_lossless { 0 } else { 7 };
                let tokens = [
                    X,
                    constant(15),
                    AND,
                    constant(16),
                    PRODUCT,
                    constant(offset),
                    SUM,
                ];
                transformed(8, &tokens, &[image])
            }
            (AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_8B_OVERLAP_4B, false) => {
                // The decoder computes base * 16 + hidden - 128.
                let tokens = [
                    X,
                    BASE,
                    constant(16),
                    PRODUCT,
                    DIFFERENCE,
                    constant(128),
                    SUM,
                ];
                self.with_decoded(encoded_base()?, max_threads, diag, |base| {
                    transformed(8, &tokens, &[image, base])
                })
            }
            _ => Err(AVIF_RESULT_NOT_IMPLEMENTED),
        }
    }

    /// Calls `f` with the planes of an image that was encoded before.
    fn with_decoded<T>(
        &self,
        output: &EncodeOutput,
        max_threads: i32,
        diag: &mut SharedDiagnostics,
        f: impl FnOnce(Planes<InputPlane>) -> Result<T, avifResult>,
    ) -> Result<T, avifResult> {
        let mut samples = output.samples();
        let (Some(encoded), None) = (samples.next(), samples.next()) else {
            return Err(AVIF_RESULT_INTERNAL_ERROR);
        };
        if encoded.data.is_empty() {
            return Err(AVIF_RESULT_INTERNAL_ERROR);
        }
        let mut sample = Sample::in_file(0, encoded.data.len());
        sample.data = Bytes::Owned(copy_bytes(encoded.data)?);
        let limits = Limits {
            max_threads,
            size_limit: AVIF_DEFAULT_IMAGE_SIZE_LIMIT as u32,
            dimension_limit: AVIF_DEFAULT_IMAGE_DIMENSION_LIMIT as u32,
        };
        let mut codec = Codec::for_encoded_image(diag)?;
        let mut decoded = ImageBox::empty()?;
        // SAFETY: the variables are dropped in the opposite order: the image does not outlive
        // the codec, and the codec does not outlive the sample.
        let is_limited_range = unsafe {
            codec.decode(
                &sample,
                self.category_of_base(),
                &limits,
                diag,
                &mut decoded,
            )
        };
        is_limited_range.map_err(|_| AVIF_RESULT_ENCODE_SAMPLE_TRANSFORM_FAILED)?;
        f(decoded.input_planes(self.planes))
    }

    /// The category of the image that decoders without support for the transform show.
    pub fn category_of_base(&self) -> avifItemCategory {
        match self.planes {
            AVIF_PLANES_A => AVIF_ITEM_ALPHA,
            _ => AVIF_ITEM_COLOR,
        }
    }
}
