// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/read.c.

//! The decoder: from the tiles to an image, and the questions about the images.

#![warn(nonstandard_style, unused, unsafe_op_in_unsafe_fn, clippy::all)]

use crate::boxes::Nclx;
use crate::codec::{Codec, DecodeError};
use crate::decoder::{Decoder, DecoderData, DecoderSource, ImageTiming, Session};
use crate::diag::Diagnostics;
use crate::image::Image;
use crate::input::Extent;
use crate::tiles::{is_alpha, merge_extents, Grid, Tile, TileInfo};
use crate::types::*;

impl Session<'_, '_> {
    /// Decodes the image after the current one. If not all of its data is there yet, another
    /// call continues with the same image.
    pub fn next_image(&mut self) -> Result<(), avifResult> {
        self.diag.clear();
        let tiles = &mut self.data.tiles;
        if tiles.list.is_empty() {
            return Err(AVIF_RESULT_NO_CONTENT);
        }
        if tiles.is_frame_decoded() {
            tiles.restart_frame();
        }
        if !tiles.has_valid_positions() {
            return Err(AVIF_RESULT_INTERNAL_ERROR);
        }
        let next_index = self.info.index.wrapping_add(1);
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

        let info = &mut *self.info;
        info.index = next_index;
        if self.data.source_table().is_some() {
            image_index(next_index as u32, info.count)?;
        }
        if let Some(timing) = self.data.image_timing(next_index as u32, info.timescale) {
            info.timing = timing;
        }
        Ok(())
    }

    /// Decodes an image that does not have to be the next one.
    pub fn nth_image(&mut self, frame: u32) -> Result<(), avifResult> {
        self.diag.clear();
        let info = &mut *self.info;
        let index = image_index(frame, info.count)?;
        let next_index = info.index.wrapping_add(1);
        if index == next_index {
            return self.next_image();
        }
        let tiles = &mut self.data.tiles;
        if index == info.index && tiles.is_frame_decoded() {
            return Ok(());
        }
        let keyframe = tiles.nearest_keyframe(frame) as i32;
        if keyframe > next_index || index <= info.index {
            // Start again, with the image before the keyframe as the current one.
            info.index = keyframe - 1;
            // Its planes can belong to the codecs. If the next image cannot be decoded, the
            // decoder has none.
            self.data.image.free_planes(AVIF_PLANES_ALL);
            tiles.reset_codecs();
        }
        loop {
            self.next_image()?;
            if self.info.index == index {
                return Ok(());
            }
        }
    }

    fn create_codecs(&mut self) -> Result<(), avifResult> {
        let image_count = self.info.count;
        let DecoderData { tiles, source, .. } = &mut *self.data;
        let is_shared = *source != DecoderSource::Tracks
            && (tiles.list.len() == 1 || image_count == 1 && tiles.can_share_codec());
        tiles.create_codecs(is_shared, |tile| {
            Codec::new(self.settings.codec_choice, tile, self.diag)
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
            sample.read(meta, self.input, 0, self.diag)?;
        }
        Ok(())
    }

    /// Decodes the tiles of a category that have their data, and adds them to the image.
    fn decode_tiles(&mut self, category: avifItemCategory, frame: usize) -> Result<(), avifResult> {
        const FAILED: avifResult = AVIF_RESULT_INTERNAL_ERROR;

        let DecoderData {
            image: target,
            tiles,
            has_color,
            ..
        } = &mut *self.data;
        let limits = &self.settings.limits;
        let diag = &mut *self.diag;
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
            if grid.is_none() {
                // These planes can belong to the codec, which replaces them.
                target.free_planes(planes_of(category));
            }
            let image = &mut tile.image;
            // SAFETY: tiles only share a codec if each image is copied before the codec has the
            // next sample. The image of the decoder does not have planes of the codec any more,
            // and the borrow checker stops the caller of `avif::safe` from keeping them. Before
            // the codecs are destroyed, `nth_image` frees the planes of the image, and `reset`
            // replaces it afterwards.
            let is_limited_range = unsafe { codec.decode(sample, category, limits, diag, image) }
                .map_err(|error| match error {
                DecodeError::OutOfMemory => AVIF_RESULT_OUT_OF_MEMORY,
                DecodeError::Failed => {
                    diag.report("tile->codec->getNextImage() failed");
                    decode_error(category)
                }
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
            if let Some(grid) = grid {
                let range = tiles.info(category).range();
                let index = position - range.start;
                let tiles = tiles.list.get_mut(range).ok_or(FAILED)?;
                let result = match index {
                    0 => allocate_target(target, &tiles[0], grid, has_color, diag),
                    _ => Ok(()),
                }
                .and_then(|()| copy_tile(target, tiles, index, grid, diag));
                // The next tile can have the same codec, which then replaces these planes.
                tiles[index].image.free_planes(AVIF_PLANES_ALL);
                result?;
            } else {
                move_planes(target, &mut tiles.list[position], diag)?;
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
    if is_alpha(category) {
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
    diag: &mut Diagnostics,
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
    grid: Grid,
    has_color: &mut bool,
    diag: &mut Diagnostics,
) -> Result<(), avifResult> {
    const INVALID: avifResult = AVIF_RESULT_INVALID_IMAGE_GRID;

    let source = &first_tile.image;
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
    if !can_be_cell(source, grid, diag) {
        return Err(INVALID);
    }

    let is_alpha = is_alpha(first_tile.category);
    if is_alpha && source.format != AVIF_PIXEL_FORMAT_NONE {
        return Err(AVIF_RESULT_INTERNAL_ERROR);
    }
    let (width, height) = (grid.width, grid.height);
    let is_other_layout =
        (target.width, target.height, target.depth) != (width, height, source.depth);
    if is_other_layout && is_alpha {
        diag.report("Alpha plane dimensions do not match color plane dimensions");
        return Err(INVALID);
    }
    if is_other_layout || !is_alpha && target.format != source.format {
        target.set_layout(width, height, source.depth);
        target.set_format(source.format);
        if !*has_color {
            *has_color = true;
            target.set_color(Nclx {
                range: target.color.range,
                ..source.color
            });
        }
    }
    let planes = planes_of(first_tile.category);
    target.allocate_planes(planes).map_err(|_| {
        diag.report("Image allocation failure");
        AVIF_RESULT_OUT_OF_MEMORY
    })
}

/// Whether an image can be a cell of the grid.
fn can_be_cell(image: &Image, grid: Grid, diag: &mut Diagnostics) -> bool {
    let (width, height) = image.size();
    if width < 64 || height < 64 {
        diag.report(format_args!(
            "Grid image tile width ({width}) or height ({height}) cannot be smaller than 64. See \
             MIAF (ISO/IEC 23000-22:2019), Section 7.3.11.4.2"
        ));
        return false;
    }
    let (is_width_even, is_height_even) = match image.format {
        AVIF_PIXEL_FORMAT_YUV420 => (true, true),
        AVIF_PIXEL_FORMAT_YUV422 => (true, false),
        _ => (false, false),
    };
    let is_odd = |a: u32, b: u32| !a.is_multiple_of(2) || !b.is_multiple_of(2);
    if is_width_even && is_odd(grid.width, width) || is_height_even && is_odd(grid.height, height) {
        diag.report(format_args!(
            "Grid image width ({}) or height ({}) or tile width ({width}) or height ({height}) \
             shall be even if chroma is subsampled in that dimension. See MIAF (ISO/IEC \
             23000-22:2019), Section 7.3.11.4.2",
            grid.width, grid.height
        ));
        return false;
    }
    true
}

/// Copies one of the tiles to its position in the image.
fn copy_tile(
    target: &mut Image,
    tiles: &[Tile],
    index: usize,
    grid: Grid,
    diag: &mut Diagnostics,
) -> Result<(), avifResult> {
    let layout = |tile: &Tile| {
        let image = &tile.image;
        (
            (image.width, image.height, image.depth, image.format),
            image.color,
        )
    };
    let tile = &tiles[index];
    if layout(tile) != layout(&tiles[0]) {
        diag.report("Grid image contains mismatched tiles");
        return Err(AVIF_RESULT_INVALID_IMAGE_GRID);
    }
    // The size of the image has 32 bits, and all tiles start in it.
    let x = tile.image.width * (index as u32 % grid.columns);
    let y = tile.image.height * (index as u32 / grid.columns);
    target.copy_from(&tile.image, x, y, planes_of(tile.category))
}

/// The index of an image, if there is one with this number.
pub(crate) fn image_index(frame: u32, image_count: i32) -> Result<i32, avifResult> {
    i32::try_from(frame)
        .ok()
        .filter(|index| *index < image_count)
        .ok_or(AVIF_RESULT_NO_IMAGES_REMAINING)
}

impl Decoder<'_> {
    /// When an image is shown, and how long.
    pub fn image_timing(&self, frame: u32) -> Result<ImageTiming, avifResult> {
        let data = self.data.as_ref().ok_or(AVIF_RESULT_NO_CONTENT)?;
        image_index(frame, self.info.count)?;
        let timing = data.image_timing(frame, self.info.timescale);
        Ok(timing.unwrap_or(self.info.timing))
    }
}

impl DecoderData<'_> {
    /// When an image of a track is shown, and how long.
    fn image_timing(&self, frame: u32, timescale: u64) -> Option<ImageTiming> {
        let table = self.source_table()?;
        let deltas = (0..frame).map(|image| u64::from(table.image_delta(image)));
        let start = deltas.fold(0, u64::wrapping_add);
        let duration = u64::from(table.image_delta(frame));
        let seconds = |value: u64| match timescale {
            0 => 0.0,
            timescale => value as f64 / timescale as f64,
        };
        Some(ImageTiming {
            timescale,
            pts: seconds(start),
            pts_in_timescales: start,
            duration: seconds(duration),
            duration_in_timescales: duration,
        })
    }

    /// The part of the file that the decoder needs for an image, from the last keyframe on.
    pub fn image_extent(&self, frame: u32) -> Result<Extent, avifResult> {
        let mut extent = Extent::default();
        for frame in self.tiles.nearest_keyframe(frame)..=frame {
            for tile in &self.tiles.list {
                let sample = tile
                    .samples
                    .get(frame as usize)
                    .ok_or(AVIF_RESULT_NO_IMAGES_REMAINING)?;
                let sample_extent = if sample.item_id == 0 {
                    Extent {
                        offset: sample.offset,
                        size: sample.size,
                    }
                } else {
                    let items = &self.meta.items;
                    let item = items.iter().find(|item| item.id == sample.item_id);
                    item.ok_or(AVIF_RESULT_INTERNAL_ERROR)?.max_extent(
                        self.meta.item_data.as_slice(),
                        sample.offset,
                        sample.size,
                    )?
                };
                extent = merge_extents(extent, sample_extent)?;
            }
        }
        Ok(extent)
    }

    /// How many rows from the top have all their samples, if the image is not complete yet.
    pub fn decoded_row_count(&self) -> u32 {
        let height = self.image.height;
        let infos = &self.tiles.infos;
        if infos[AVIF_ITEM_COLOR as usize].tile_count == 0 {
            return 0;
        }
        let row_counts = infos
            .iter()
            .map(|info| self.category_row_count(info, height));
        row_counts.fold(height, u32::min)
    }

    /// The same for the tiles of a category, which make up an image with this height.
    fn category_row_count(&self, info: &TileInfo, height: u32) -> u32 {
        if info.is_decoded() {
            return height;
        }
        if info.decoded_tile_count == 0 {
            return 0;
        }
        let (Some(grid), Some(tile)) = (info.grid, self.tiles.list.get(info.first_tile)) else {
            return height;
        };
        let decoded_rows = info.decoded_tile_count as u32 / grid.columns;
        decoded_rows.saturating_mul(tile.height).min(height)
    }
}

#[cfg(test)]
mod tests {
    use core::cell::Cell;
    use core::mem;
    use core::ptr::NonNull;

    use super::*;
    use crate::input::tests::GrowingFile;
    use crate::input::{Input, Sample};
    use crate::mem::avifAlloc;
    use crate::plane::Channel;
    use crate::tiles::{Grid, Tile};

    const SIZE: u32 = 64;

    /// A codec that always returns the same samples.
    #[derive(Clone, Copy)]
    struct FixedCodec {
        value: u16,
        depth: u32,
        range: avifRange,
    }

    struct Frame {
        codec: FixedCodec,
        samples: Vec<u16>,
    }

    impl FixedCodec {
        fn create(self) -> Codec<'static> {
            // Two samples with 8 bits have the space of one with more.
            let value = match self.depth {
                8 => self.value * 0x101,
                _ => self.value,
            };
            let frame = Box::new(Frame {
                codec: self,
                samples: vec![value; (SIZE * SIZE) as usize],
            });
            // SAFETY: `avifCodecDestroy` frees the memory, and calls `destroy` for the frame.
            unsafe {
                let codec = avifAlloc(size_of::<avifCodec>()).cast::<avifCodec>();
                codec.write(avifCodec {
                    internal: Box::into_raw(frame).cast(),
                    getNextImage: Some(Self::decode),
                    destroyInternal: Some(Self::destroy),
                    ..mem::zeroed()
                });
                // It is none of the real codecs.
                Codec::from_raw(NonNull::new(codec).unwrap(), AVIF_CODEC_CHOICE_AUTO)
            }
        }

        unsafe fn decode(
            codec: *mut avifCodec,
            _: *const avifDecodeSample,
            is_alpha: avifBool,
            is_limited_range_alpha: *mut avifBool,
            image: *mut avifImage,
        ) -> avifBool {
            // SAFETY: `Codec::decode` passes valid pointers, and `create` made the frame.
            unsafe {
                let frame = (*codec).internal.cast::<Frame>();
                let samples = (*frame).samples.as_mut_ptr().cast::<u8>();
                let depth = (*frame).codec.depth;
                let row_bytes = if depth == 8 { SIZE } else { 2 * SIZE };
                let image = &mut *image;
                (image.width, image.height, image.depth) = (SIZE, SIZE, depth);
                image.yuvRange = (*frame).codec.range;
                if is_alpha == AVIF_FALSE {
                    image.yuvFormat = AVIF_PIXEL_FORMAT_YUV400;
                    image.yuvPlanes[0] = samples;
                    image.yuvRowBytes[0] = row_bytes;
                } else {
                    image.alphaPlane = samples;
                    image.alphaRowBytes = row_bytes;
                    *is_limited_range_alpha = (image.yuvRange == AVIF_RANGE_LIMITED).into();
                }
            }
            AVIF_TRUE
        }

        unsafe fn destroy(codec: *mut avifCodec) {
            // SAFETY: `create` made the frame.
            unsafe { drop(Box::from_raw((*codec).internal.cast::<Frame>())) };
        }
    }

    /// Calls `test` with a decoder for tiles that have one byte of data each. The file has data
    /// up to the offset in the cell.
    fn with_tiles(
        tiles: &[(avifItemCategory, FixedCodec)],
        grid: Option<Grid>,
        test: impl Fn(&mut Decoder, &Cell<u64>),
    ) {
        let (width, height) = grid.map_or((SIZE, SIZE), |grid| (grid.width, grid.height));
        let mut data = DecoderData::default();
        data.image = Image::new(width, height, 8, AVIF_PIXEL_FORMAT_YUV400);
        for &(category, _) in tiles {
            let mut tile = Tile::new(category, AVIF_CODEC_TYPE_AV1, SIZE, SIZE, 0).unwrap();
            let offset = data.tiles.list.len() as u64;
            tile.samples.push(Sample::in_file(offset, 1));
            data.tiles.push(tile).unwrap();
            data.tiles.info(category).tile_count += 1;
            data.tiles.info(category).grid = grid;
        }
        data.tiles.set_positions();
        for (index, (_, codec)) in tiles.iter().enumerate() {
            data.tiles.attach_codec(index, codec.create());
        }
        let end = Cell::new(u64::MAX);
        let mut decoder = Decoder {
            input: Some(Input::from_source(GrowingFile {
                file: &[0; 16],
                end: &end,
            })),
            data: Some(data),
            ..Decoder::default()
        };
        decoder.info.index = -1;
        decoder.info.count = 1;
        test(&mut decoder, &end);
    }

    fn next_image(decoder: &mut Decoder) -> Result<(), avifResult> {
        decoder.session()?.next_image()
    }

    fn nth_image(decoder: &mut Decoder, frame: u32) -> Result<(), avifResult> {
        decoder.session()?.nth_image(frame)
    }

    fn data<'a, 'io>(decoder: &'a mut Decoder<'io>) -> &'a mut DecoderData<'io> {
        decoder.data.as_mut().unwrap()
    }

    const FULL: FixedCodec = FixedCodec {
        value: 200,
        depth: 8,
        range: AVIF_RANGE_FULL,
    };

    fn sample(decoder: &mut Decoder, channel: Channel, x: u32, y: u32) -> u16 {
        let plane = data(decoder).image.plane(channel).unwrap();
        match plane.row_u8(y) {
            Some(row) => row[x as usize].into(),
            None => plane.row_u16(y).unwrap()[x as usize],
        }
    }

    #[test]
    fn a_grid_joins_its_tiles_and_cuts_the_last_ones() {
        let grid = Grid {
            rows: 1,
            columns: 2,
            width: 100,
            height: 60,
        };
        let limited = |value| FixedCodec {
            value,
            range: AVIF_RANGE_LIMITED,
            ..FULL
        };
        let tiles = [
            (AVIF_ITEM_COLOR, FixedCodec { value: 1, ..FULL }),
            (AVIF_ITEM_COLOR, FixedCodec { value: 2, ..FULL }),
            (AVIF_ITEM_ALPHA, limited(16)),
            (AVIF_ITEM_ALPHA, limited(235)),
        ];
        with_tiles(&tiles, Some(grid), |decoder, _| {
            assert_eq!(next_image(decoder), Ok(()));
            assert_eq!(decoder.info.index, 0);
            for (x, color, alpha) in [(0, 1, 0), (63, 1, 0), (64, 2, 255), (99, 2, 255)] {
                assert_eq!(sample(decoder, Channel::Y, x, 59), color);
                assert_eq!(sample(decoder, Channel::A, x, 59), alpha);
            }
            // A codec can have several tiles, so no tile keeps the planes of the codec.
            for tile in &data(decoder).tiles.list {
                assert_eq!(tile.image.size(), (64, 64));
                assert!(Channel::ALL
                    .iter()
                    .all(|&channel| !tile.image.has_plane(channel)));
            }
        });
    }

    #[test]
    fn an_image_without_a_grid_has_the_planes_of_the_codec() {
        let tiles = [(AVIF_ITEM_COLOR, FULL), (AVIF_ITEM_ALPHA, FULL)];
        with_tiles(&tiles, None, |decoder, _| {
            assert_eq!(next_image(decoder), Ok(()));
            let image = &mut data(decoder).image;
            assert!(image.samples_mut().iter().all(Option::is_none));
            assert_eq!(sample(decoder, Channel::Y, 63, 63), 200);
            assert_eq!(sample(decoder, Channel::A, 63, 63), 200);
        });
    }

    #[test]
    fn a_tile_that_does_not_fit_is_not_skipped_by_the_next_call() {
        let grid = Grid {
            rows: 2,
            columns: 1,
            width: 64,
            height: 128,
        };
        let limited = FixedCodec {
            range: AVIF_RANGE_LIMITED,
            ..FULL
        };
        let tiles = [(AVIF_ITEM_COLOR, FULL), (AVIF_ITEM_COLOR, limited)];
        with_tiles(&tiles, Some(grid), |decoder, _| {
            for _ in 0..2 {
                let result = next_image(decoder);
                assert_eq!(result, Err(AVIF_RESULT_INVALID_IMAGE_GRID));
                assert_eq!(decoder.info.index, -1);
                assert_eq!(data(decoder).decoded_row_count(), 64);
            }
        });

        // The alpha image has another size.
        let tiles = [(AVIF_ITEM_COLOR, FULL), (AVIF_ITEM_ALPHA, FULL)];
        with_tiles(&tiles, None, |decoder, _| {
            data(decoder).tiles.list[1].width = 32;
            for _ in 0..2 {
                let result = next_image(decoder);
                assert_eq!(result, Err(AVIF_RESULT_DECODE_ALPHA_FAILED));
            }
        });
    }

    #[test]
    fn an_image_can_grow_with_its_data() {
        let grid = Grid {
            rows: 2,
            columns: 1,
            width: 64,
            height: 100,
        };
        let tiles = [
            (AVIF_ITEM_COLOR, FULL),
            (AVIF_ITEM_COLOR, FixedCodec { value: 7, ..FULL }),
        ];
        with_tiles(&tiles, Some(grid), |decoder, end| {
            end.set(1);
            let result = next_image(decoder);
            assert_eq!(result, Err(AVIF_RESULT_WAITING_ON_IO));
            assert_eq!(data(decoder).decoded_row_count(), 0);

            decoder.settings.allow_incremental = true;
            let result = next_image(decoder);
            assert_eq!(result, Err(AVIF_RESULT_WAITING_ON_IO));
            assert_eq!(decoder.info.index, -1);
            assert_eq!(data(decoder).decoded_row_count(), 64);
            assert_eq!(sample(decoder, Channel::Y, 0, 63), 200);

            end.set(2);
            assert_eq!(nth_image(decoder, 0), Ok(()));
            assert_eq!(data(decoder).decoded_row_count(), 100);
            assert_eq!(sample(decoder, Channel::Y, 0, 63), 200);
            assert_eq!(sample(decoder, Channel::Y, 0, 64), 7);
        });
    }

    #[test]
    fn alpha_with_more_than_8_bits_gets_the_full_range() {
        let codec = |value, range| FixedCodec {
            value,
            depth: 10,
            range,
        };
        for (value, expected) in [(64, 0), (940, 1023)] {
            let tiles = [
                (AVIF_ITEM_COLOR, codec(700, AVIF_RANGE_FULL)),
                (AVIF_ITEM_ALPHA, codec(value, AVIF_RANGE_LIMITED)),
            ];
            with_tiles(&tiles, None, |decoder, _| {
                assert_eq!(next_image(decoder), Ok(()));
                assert_eq!(sample(decoder, Channel::Y, 63, 63), 700);
                assert_eq!(sample(decoder, Channel::A, 63, 63), expected);
            });
        }
    }

    #[test]
    fn a_seek_needs_new_codecs() {
        with_tiles(&[(AVIF_ITEM_COLOR, FULL)], None, |decoder, _| {
            for is_sync in [false, true] {
                let mut sample = Sample::in_file(1, 1);
                sample.is_sync = is_sync;
                data(decoder).tiles.list[0].samples.push(sample);
            }
            decoder.info.count = 3;
            // There is no decoder for this choice, so the test has to add the codecs.
            decoder.settings.codec_choice = AVIF_CODEC_CHOICE_RAV1E;
            assert_eq!(nth_image(decoder, 1), Ok(()));
            assert_eq!(decoder.info.index, 1);
            assert_eq!(nth_image(decoder, 1), Ok(()));

            for (value, frame) in [(7, 0), (8, 2)] {
                let result = nth_image(decoder, frame);
                assert_eq!(result, Err(AVIF_RESULT_NO_CODEC_AVAILABLE));
                assert_eq!(decoder.info.index, frame as i32 - 1);
                let codec = FixedCodec { value, ..FULL }.create();
                data(decoder).tiles.attach_codec(0, codec);
                assert_eq!(nth_image(decoder, frame), Ok(()));
                assert_eq!(decoder.info.index, frame as i32);
                assert_eq!(sample(decoder, Channel::Y, 63, 63), value);
            }
            let result = nth_image(decoder, 3);
            assert_eq!(result, Err(AVIF_RESULT_NO_IMAGES_REMAINING));
        });
    }

    #[test]
    fn a_decoder_that_is_not_complete_returns_an_error() {
        let grid = Grid {
            rows: 2,
            columns: 1,
            width: 64,
            height: 128,
        };
        let tiles = [(AVIF_ITEM_COLOR, FULL); 2];
        // One of the codecs could not be created.
        with_tiles(&tiles, Some(grid), |decoder, _| {
            let tiles = &mut data(decoder).tiles;
            tiles.reset_codecs();
            tiles.attach_codec(0, FULL.create());
            for _ in 0..2 {
                let result = next_image(decoder);
                assert_eq!(result, Err(AVIF_RESULT_INTERNAL_ERROR));
            }
        });
        // A category has an old position, but the last one ends with the last tile.
        with_tiles(&tiles, Some(grid), |decoder, _| {
            data(decoder).tiles.info(AVIF_ITEM_COLOR).first_tile = 5;
            let result = next_image(decoder);
            assert_eq!(result, Err(AVIF_RESULT_INTERNAL_ERROR));
            assert_eq!(data(decoder).decoded_row_count(), 0);
        });
        with_tiles(&tiles, Some(grid), |decoder, _| {
            decoder.input = None;
            assert_eq!(next_image(decoder), Err(AVIF_RESULT_IO_NOT_SET));
        });
    }

    #[test]
    fn a_decoder_without_a_file_has_no_images() {
        let mut decoder = Decoder::default();
        assert_eq!(decoder.parse(), Err(AVIF_RESULT_IO_NOT_SET));
        assert_eq!(next_image(&mut decoder), Err(AVIF_RESULT_NO_CONTENT));
        let timing = decoder.image_timing(0);
        assert_eq!(timing, Err(AVIF_RESULT_NO_CONTENT));
    }

    #[test]
    fn a_track_has_a_length() {
        let file = include_bytes!("../upstream/libavif/tests/data/colors-animated-8bpc.avif");
        let mut decoder = Decoder::default();
        decoder.set_input(Some(Input::Memory(file)));
        assert_eq!(decoder.parse(), Ok(()));
        assert_eq!(decoder.info.count, 5);
        assert_eq!(data(&mut decoder).image.width, 150);
        let timing = decoder.image_timing(4).unwrap();
        assert_eq!(timing.timescale, decoder.info.timescale);
        assert_ne!(timing.pts_in_timescales, 0);
        let timing = decoder.image_timing(5);
        assert_eq!(timing, Err(AVIF_RESULT_NO_IMAGES_REMAINING));
    }
}
