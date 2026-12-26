// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/read.c.

//! The decoder: from the tiles to an image, and the questions about the images.

#![warn(nonstandard_style, unused, unsafe_op_in_unsafe_fn, clippy::all)]

use crate::boxes::Nclx;
use crate::codec::Codec;
use crate::decoder::{Decoder, DecoderData, SampleTransform};
use crate::image::{Image, ImageBox};
use crate::input::SharedDiagnostics;
use crate::sampletransform;
use crate::tiles::{is_alpha, is_transform_input, merge_extents, Grid, Tile, TileInfo, Tiles};
use crate::types::*;
use crate::utils::vec_with_capacity;

impl Decoder<'_> {
    /// Decodes the image after the current one. If not all of its data is there yet, another
    /// call continues with the same image.
    pub fn next_image(&mut self) -> Result<(), avifResult> {
        self.diag.clear();
        let tiles = &mut self.data.tiles;
        if tiles.list.is_empty() {
            return Err(AVIF_RESULT_NO_CONTENT);
        }
        if !self.input.can_read() {
            return Err(AVIF_RESULT_IO_NOT_SET);
        }
        if tiles.is_frame_decoded() {
            tiles.restart_frame();
        }
        if !tiles.has_valid_positions() {
            return Err(AVIF_RESULT_INTERNAL_ERROR);
        }
        let next_index = self.shared.info().index.wrapping_add(1);
        let frame = next_index as u32 as usize;
        if !tiles.has_codecs() {
            self.create_codecs()?;
        }

        let mut is_waiting = false;
        for category in 0..AVIF_ITEM_CATEGORY_COUNT {
            match self.read_samples(category, frame) {
                Err(AVIF_RESULT_WAITING_ON_IO) if self.settings.allow_incremental => {
                    is_waiting = true;
                }
                result => result?,
            }
        }
        for category in 0..AVIF_ITEM_CATEGORY_COUNT {
            self.decode_tiles(category, frame)?;
        }
        match (self.data.tiles.is_frame_decoded(), is_waiting) {
            (true, false) => {}
            (false, true) => return Err(AVIF_RESULT_WAITING_ON_IO),
            _ => return Err(AVIF_RESULT_INTERNAL_ERROR),
        }

        let DecoderData {
            tiles,
            sample_transform,
            ..
        } = &*self.data;
        if let Some(transform) = sample_transform {
            if tiles.infos[AVIF_ITEM_COLOR as usize].tile_count != 0 {
                apply_sample_transform(transform, tiles, self.shared.image()?, &mut self.diag)?;
            }
        }
        let info = self.shared.info();
        *info.index = next_index;
        if self.data.source_table().is_some() {
            image_index(next_index as u32, *info.count)?;
        }
        if let Some(timing) = self.data.image_timing(next_index as u32, *info.timescale) {
            *info.timing = timing;
        }
        Ok(())
    }

    /// Decodes an image that does not have to be the next one.
    pub fn nth_image(&mut self, frame: u32) -> Result<(), avifResult> {
        self.diag.clear();
        let info = self.shared.info();
        let index = image_index(frame, *info.count)?;
        let next_index = info.index.wrapping_add(1);
        if index == next_index {
            return self.next_image();
        }
        let tiles = &mut self.data.tiles;
        if index == *info.index && tiles.is_frame_decoded() {
            return Ok(());
        }
        let keyframe = tiles.nearest_keyframe(frame) as i32;
        if keyframe > next_index || index <= *info.index {
            // Start again, with the image before the keyframe as the current one.
            *info.index = keyframe - 1;
            tiles.reset_codecs();
        }
        loop {
            self.next_image()?;
            if *self.shared.info().index == index {
                return Ok(());
            }
        }
    }

    fn create_codecs(&mut self) -> Result<(), avifResult> {
        let image_count = *self.shared.info().count;
        let DecoderData {
            tiles,
            source,
            sample_transform,
            ..
        } = &mut *self.data;
        let is_shared = *source != AVIF_DECODER_SOURCE_TRACKS
            && sample_transform.is_none()
            && (tiles.list.len() == 1 || image_count == 1 && tiles.can_share_codec());
        tiles.create_codecs(is_shared, |tile| {
            Codec::new(self.settings.codec_choice, tile, &mut self.diag)
        })
    }

    /// Reads the data for the tiles of a category that are not decoded yet.
    fn read_samples(&mut self, category: avifItemCategory, frame: usize) -> Result<(), avifResult> {
        let DecoderData { tiles, meta, .. } = &mut *self.data;
        let range = tiles.info(category).remaining_range();
        let tiles = tiles.list.get_mut(range);
        for tile in tiles.ok_or(AVIF_RESULT_INTERNAL_ERROR)? {
            let sample = tile
                .samples
                .get_mut(frame)
                .ok_or(AVIF_RESULT_NO_IMAGES_REMAINING)?;
            // SAFETY: `DecoderData` has the tiles and their items.
            unsafe { sample.read(meta, &mut self.input, 0, &mut self.diag)? };
        }
        Ok(())
    }

    /// Decodes the tiles of a category that have their data, and adds them to the image.
    fn decode_tiles(&mut self, category: avifItemCategory, frame: usize) -> Result<(), avifResult> {
        const FAILED: avifResult = AVIF_RESULT_INTERNAL_ERROR;

        let DecoderData {
            tiles,
            has_color,
            sample_transform,
            ..
        } = &mut *self.data;
        let limits = &self.settings.limits;
        let diag = &mut self.diag;
        let grid = tiles.info(category).grid;
        for position in tiles.info(category).remaining_range() {
            let (tile, codec) = tiles.tile_with_codec(position)?;
            let sample = tile.samples.get(frame).ok_or(FAILED)?;
            if !sample.has_all_data() {
                return match self.settings.allow_incremental {
                    true => Ok(()),
                    false => Err(FAILED),
                };
            }
            let image = &mut *tile.image;
            // SAFETY: `Tiles` destroys its codecs before the samples, and a sample with all of
            // its data does not change. Tiles only share a codec if each image is copied before
            // the codec has the next sample. If the image of the decoder takes the planes,
            // nothing here reads them, and the C API says how long the caller can.
            let is_limited_range = unsafe { codec.decode(sample, category, limits, diag, image) }
                .map_err(|_| {
                diag.report("tile->codec->getNextImage() failed");
                decode_error(category)
            })?;
            if is_limited_range && is_alpha(category) {
                image
                    .expand_alpha_range()
                    .inspect_err(|_| diag.report("avifImageLimitedToFullAlpha failed"))?;
            }
            if (image.width, image.height) != (tile.width, tile.height) {
                image
                    .scale(
                        tile.width,
                        tile.height,
                        limits.size_limit,
                        limits.dimension_limit,
                        diag,
                    )
                    .map_err(|_| decode_error(category))?;
            }
            if !is_transform_input(category) {
                let mut target = self.shared.image()?;
                if category == AVIF_ITEM_GAIN_MAP {
                    target = target.gain_map_image().ok_or(FAILED)?;
                }
                if grid.is_some() || sample_transform.is_some() {
                    let range = tiles.info(category).range();
                    let index = position - range.start;
                    let tiles = tiles.list.get(range).ok_or(FAILED)?;
                    if index == 0 {
                        allocate_target(target, &tiles[0], grid, has_color, diag)?;
                    }
                    copy_tile(target, tiles, index, grid, diag)?;
                } else {
                    move_planes(target, &mut tiles.list[position], diag)?;
                }
            }
            // In C, a tile also counts if it did not get into the image. After such an error,
            // the next call can return an image without it.
            tiles.info(category).decoded_tile_count += 1;
        }
        Ok(())
    }
}

/// The result if the decoder cannot decode an image.
fn decode_error(category: avifItemCategory) -> avifResult {
    if category == AVIF_ITEM_GAIN_MAP {
        AVIF_RESULT_DECODE_GAIN_MAP_FAILED
    } else if is_transform_input(category) {
        AVIF_RESULT_DECODE_SAMPLE_TRANSFORM_FAILED
    } else if is_alpha(category) {
        AVIF_RESULT_DECODE_ALPHA_FAILED
    } else {
        AVIF_RESULT_DECODE_COLOR_FAILED
    }
}

fn planes_of(category: avifItemCategory) -> avifPlanesFlags {
    match is_alpha(category) {
        true => AVIF_PLANES_A,
        false => AVIF_PLANES_YUV,
    }
}

/// Gives the image the planes of its only tile.
fn move_planes(
    target: &mut Image,
    tile: &mut Tile,
    diag: &mut SharedDiagnostics,
) -> Result<(), avifResult> {
    let layout = |image: &Image| (image.width, image.height, image.depth);
    if is_alpha(tile.category) && layout(target) != layout(&tile.image) {
        diag.report(
            "The color image item does not match the alpha image item in width, height, or bit \
             depth",
        );
        return Err(AVIF_RESULT_DECODE_ALPHA_FAILED);
    }
    target.steal_planes(&mut tile.image, planes_of(tile.category));
    Ok(())
}

/// Allocates the planes that the tiles of a category get copied to. The first tile, which is
/// already decoded, says which layout they have.
fn allocate_target(
    target: &mut Image,
    first_tile: &Tile,
    grid: Option<Grid>,
    has_color: &mut bool,
    diag: &mut SharedDiagnostics,
) -> Result<(), avifResult> {
    const INVALID: avifResult = AVIF_RESULT_INVALID_IMAGE_GRID;

    let source = &*first_tile.image;
    let mut size = (first_tile.width, first_tile.height);
    if let Some(grid) = grid {
        size = (grid.width, grid.height);
        let covered = |size: u32, count: u32| u64::from(size) * u64::from(count);
        if covered(source.width, grid.columns) < grid.width.into()
            || covered(source.height, grid.rows) < grid.height.into()
        {
            diag.report(
                "Grid image tiles do not completely cover the image (HEIF (ISO/IEC \
                 23008-12:2017), Section 6.6.2.3.1)",
            );
            return Err(INVALID);
        }
        if covered(source.width, grid.columns - 1) >= grid.width.into()
            || covered(source.height, grid.rows - 1) >= grid.height.into()
        {
            diag.report(
                "Grid image tiles in the rightmost column and bottommost row do not overlap the \
                 reconstructed image grid canvas. See MIAF (ISO/IEC 23000-22:2019), Section \
                 7.3.11.4.2, Figure 2",
            );
            return Err(INVALID);
        }
        if !source.view().can_be_cell_of(grid.width, grid.height, diag) {
            return Err(INVALID);
        }
    }

    let is_alpha = is_alpha(first_tile.category);
    if is_alpha && source.yuvFormat != AVIF_PIXEL_FORMAT_NONE {
        return Err(AVIF_RESULT_INTERNAL_ERROR);
    }
    let (width, height) = size;
    let is_other_layout =
        (target.width, target.height, target.depth) != (width, height, source.depth);
    if is_other_layout && is_alpha {
        diag.report("Alpha plane dimensions do not match color plane dimensions");
        return Err(INVALID);
    }
    if is_other_layout || !is_alpha && target.yuvFormat != source.yuvFormat {
        target.set_layout(width, height, source.depth);
        target.set_format(source.yuvFormat);
        if !*has_color {
            *has_color = true;
            target.set_color(&Nclx {
                primaries: source.colorPrimaries,
                transfer: source.transferCharacteristics,
                matrix: source.matrixCoefficients,
                range: target.yuvRange,
            });
        }
    }
    // SAFETY: the tiles cover the image, and a sample transform only reads it after all of them
    // are copied.
    unsafe { target.allocate_planes(planes_of(first_tile.category)) }.map_err(|_| {
        diag.report("Image allocation failure");
        AVIF_RESULT_OUT_OF_MEMORY
    })
}

/// Copies one of the tiles to its position in the image.
fn copy_tile(
    target: &mut Image,
    tiles: &[Tile],
    index: usize,
    grid: Option<Grid>,
    diag: &mut SharedDiagnostics,
) -> Result<(), avifResult> {
    let layout = |tile: &Tile| {
        let image = &tile.image;
        (
            (image.width, image.height, image.depth, image.yuvFormat),
            image.yuvRange,
            image.colorPrimaries,
            image.transferCharacteristics,
            image.matrixCoefficients,
        )
    };
    let tile = &tiles[index];
    if layout(tile) != layout(&tiles[0]) {
        diag.report("Grid image contains mismatched tiles");
        return Err(AVIF_RESULT_INVALID_IMAGE_GRID);
    }
    let (x, y) = match grid {
        // The size of the image has 32 bits, and all tiles start in it.
        Some(grid) => (
            tile.image.width * (index as u32 % grid.columns),
            tile.image.height * (index as u32 / grid.columns),
        ),
        None => (0, 0),
    };
    target.copy_from(&tile.image, x, y, planes_of(tile.category))
}

/// Replaces the samples of the image with those that the expression has as its result.
fn apply_sample_transform(
    transform: &SampleTransform,
    tiles: &Tiles,
    image: &mut Image,
    diag: &mut SharedDiagnostics,
) -> Result<(), avifResult> {
    if image.depth == transform.depth {
        return transform_samples(transform, tiles, image, image, diag);
    }
    if image.yuvPlanes[0].is_null() || image.imageOwnsYUVPlanes == 0 {
        return Err(AVIF_RESULT_INTERNAL_ERROR);
    }
    let mut result = ImageBox::new(image.width, image.height, transform.depth, image.yuvFormat)?;
    result.set_range(image.yuvRange);
    let planes = match image.alphaPlane.is_null() {
        true => AVIF_PLANES_YUV,
        false => AVIF_PLANES_ALL,
    };
    // SAFETY: the function below writes the samples before the image takes them.
    unsafe { result.allocate_planes(planes)? };
    transform_samples(transform, tiles, image, &result, diag)?;
    image.steal_planes(&mut result, AVIF_PLANES_ALL);
    Ok(())
}

/// Writes the results to the planes of `output`, which can be the same image as `color`.
fn transform_samples(
    transform: &SampleTransform,
    tiles: &Tiles,
    color: &Image,
    output: &Image,
    diag: &mut SharedDiagnostics,
) -> Result<(), avifResult> {
    const ALPHA_OFFSET: u32 =
        AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA - AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR;

    let has_alpha = tiles.infos[AVIF_ITEM_ALPHA as usize].tile_count != 0;
    for planes in [AVIF_PLANES_YUV, AVIF_PLANES_A] {
        if planes == AVIF_PLANES_A && !has_alpha {
            continue;
        }
        // The images that have to be joined first.
        let mut joined = vec_with_capacity(transform.inputs.len())?;
        let mut inputs = vec_with_capacity(transform.inputs.len())?;
        for &input in &transform.inputs {
            if input == AVIF_ITEM_COLOR {
                joined.push(None);
                inputs.push(Some(color));
                continue;
            }
            let category = match planes {
                AVIF_PLANES_A => input + ALPHA_OFFSET,
                _ => input,
            };
            let input_tiles = tiles.of(category)?;
            if let [tile] = input_tiles {
                joined.push(None);
                inputs.push(Some(&*tile.image));
                continue;
            }
            let grid = tiles.infos[category as usize].grid;
            let first = &input_tiles[0];
            let mut image = ImageBox::new(
                color.width,
                color.height,
                first.image.depth,
                first.image.yuvFormat,
            )?;
            allocate_target(&mut image, first, grid, &mut true, diag)?;
            for index in 0..input_tiles.len() {
                copy_tile(&mut image, input_tiles, index, grid, diag)?;
            }
            joined.push(Some(image));
            inputs.push(None);
        }
        let mut input_planes = vec_with_capacity(inputs.len())?;
        input_planes.extend(
            inputs
                .iter()
                .zip(&joined)
                .filter_map(|(input, joined)| input.or(joined.as_deref()))
                .map(|image| image.input_planes(planes)),
        );
        sampletransform::apply(
            &output.output_planes(planes),
            AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_32,
            &transform.expression,
            &input_planes,
        )?;
    }
    Ok(())
}

/// The index of an image, if there is one with this number.
pub(crate) fn image_index(frame: u32, image_count: i32) -> Result<i32, avifResult> {
    i32::try_from(frame)
        .ok()
        .filter(|index| *index < image_count)
        .ok_or(AVIF_RESULT_NO_IMAGES_REMAINING)
}

impl DecoderData {
    /// When an image of a track is shown, and how long.
    pub fn image_timing(&self, frame: u32, timescale: u64) -> Option<avifImageTiming> {
        let table = self.source_table()?;
        let deltas = (0..frame).map(|image| u64::from(table.image_delta(image)));
        let start = deltas.fold(0, u64::wrapping_add);
        let duration = u64::from(table.image_delta(frame));
        let seconds = |value: u64| match timescale {
            0 => 0.0,
            timescale => value as f64 / timescale as f64,
        };
        Some(avifImageTiming {
            timescale,
            pts: seconds(start),
            ptsInTimescales: start,
            duration: seconds(duration),
            durationInTimescales: duration,
        })
    }

    /// Extends `extent` with the part of the file that the decoder needs for an image, from
    /// the last keyframe on. After an error, it has the part that was found before.
    pub fn add_image_extent(&self, frame: u32, extent: &mut avifExtent) -> Result<(), avifResult> {
        for frame in self.tiles.nearest_keyframe(frame)..=frame {
            for tile in &self.tiles.list {
                let sample = tile
                    .samples
                    .get(frame as usize)
                    .ok_or(AVIF_RESULT_NO_IMAGES_REMAINING)?;
                let sample_extent = if sample.item_id == 0 {
                    avifExtent {
                        offset: sample.offset,
                        size: sample.size,
                    }
                } else {
                    let items = &self.meta.items;
                    let item = items.iter().find(|item| item.id == sample.item_id);
                    item.ok_or(AVIF_RESULT_INTERNAL_ERROR)?.max_extent(
                        &self.meta.item_data,
                        sample.offset,
                        sample.size,
                    )?
                };
                *extent = merge_extents(*extent, sample_extent)?;
            }
        }
        Ok(())
    }

    /// How many rows from the top have all their samples, if the image is not complete yet.
    pub fn decoded_row_count(&self, image: &avifImage, gain_map: Option<&avifImage>) -> u32 {
        let infos = &self.tiles.infos;
        if infos[AVIF_ITEM_COLOR as usize].tile_count == 0 {
            return 0;
        }
        let mut row_count = image.height;
        for (category, info) in (0..).zip(infos) {
            if category != AVIF_ITEM_GAIN_MAP {
                row_count = row_count.min(self.category_row_count(info, image.height));
                continue;
            }
            let Some(gain_map) = gain_map.filter(|gain_map| gain_map.height != 0) else {
                continue;
            };
            if info.tile_count == 0 {
                continue;
            }
            let mut gain_map_rows = self.category_row_count(info, gain_map.height);
            if gain_map.height != image.height {
                // The rows of the image that the rows of the gain map cover.
                let scaled = (gain_map_rows as f32 / gain_map.height as f32 * image.height as f32)
                    .floor() as u32;
                let needed =
                    f64::from(scaled) / f64::from(image.height) * f64::from(gain_map.height);
                if needed.round() as u32 > gain_map_rows {
                    return 0;
                }
                gain_map_rows = scaled;
            }
            row_count = row_count.min(gain_map_rows);
        }
        row_count
    }

    /// The same for the tiles of a category, which make up an image with this height.
    fn category_row_count(&self, info: &TileInfo, height: u32) -> u32 {
        if info.is_decoded() {
            return height;
        }
        if info.decoded_tile_count == 0 || self.sample_transform.is_some() {
            return 0;
        }
        let (Some(grid), Some(tile)) = (info.grid, self.tiles.list.get(info.first_tile)) else {
            return height;
        };
        let decoded_rows = info.decoded_tile_count as u32 / grid.columns;
        decoded_rows.saturating_mul(tile.height).min(height)
    }
}
