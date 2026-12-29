// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/read.c.

//! The coded images that make up the image of a decoder, by category.
//!
//! An image is one tile, or a grid of them. Each tile has a sample for each frame.

#![forbid(unsafe_code)]
#![warn(nonstandard_style, unused, clippy::all)]

use core::ops::Range;

use crate::avif::ErrorCode;
use crate::boxes::CodecType;
use crate::codec::Codec;
use crate::image::Image;
use crate::input::{Extent, Sample};
use crate::plane::Planes;
use crate::utils::push;

/// The category of an image item or tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ItemCategory {
    Color = 0,
    Alpha = 1,
}

impl ItemCategory {
    pub const ALL: [Self; 2] = [Self::Color, Self::Alpha];

    pub fn is_alpha(self) -> bool {
        self == Self::Alpha
    }
}

/// How the tiles of an image are arranged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Grid {
    /// Not zero
    pub rows: u32,
    /// Not zero
    pub columns: u32,
    /// The size of the image. The tiles can cover more.
    pub width: u32,
    pub height: u32,
}

impl Grid {
    pub fn cell_count(&self) -> usize {
        self.rows as usize * self.columns as usize
    }
}

/// The tiles of a category.
#[derive(Clone, Copy, Default)]
pub(crate) struct TileInfo {
    pub tile_count: usize,
    /// How many tiles of the current frame are decoded
    pub decoded_tile_count: usize,
    pub first_tile: usize,
    /// `None`, if there is only one tile
    pub grid: Option<Grid>,
}

impl TileInfo {
    /// The positions of the tiles in the list of all tiles.
    pub fn range(&self) -> Range<usize> {
        self.first_tile..self.first_tile + self.tile_count
    }

    /// The positions of the tiles that are not decoded yet.
    pub fn remaining_range(&self) -> Range<usize> {
        self.first_tile + self.decoded_tile_count..self.first_tile + self.tile_count
    }

    pub fn is_decoded(&self) -> bool {
        self.decoded_tile_count == self.tile_count
    }
}

pub(crate) struct Tile<'io> {
    pub category: ItemCategory,
    pub codec_type: CodecType,
    /// The size according to the container. The coded size can be another one.
    pub width: u32,
    pub height: u32,
    pub operating_point: u8,
    /// Whether the codec has to return all layers
    pub all_layers: bool,
    pub samples: Vec<Sample<'io>>,
    pub image: Image,
    /// The position in the list of all codecs, because tiles can share one
    codec: Option<usize>,
}

impl Tile<'_> {
    pub fn new(
        category: ItemCategory,
        codec_type: CodecType,
        width: u32,
        height: u32,
        operating_point: u8,
    ) -> Result<Self, ErrorCode> {
        Ok(Self {
            category,
            codec_type,
            width,
            height,
            operating_point,
            all_layers: false,
            samples: Vec::new(),
            image: Image::default(),
            codec: None,
        })
    }
}

const CATEGORY_COUNT: usize = ItemCategory::ALL.len();

/// All tiles of a decoder.
#[derive(Default)]
pub(crate) struct Tiles<'io> {
    /// The tiles, ordered by category. Their images can have planes of the codecs, so they are
    /// dropped first.
    pub list: Vec<Tile<'io>>,
    codecs: Vec<Codec<'io>>,
    pub infos: [TileInfo; CATEGORY_COUNT],
}

impl<'io> Tiles<'io> {
    pub fn info(&mut self, category: ItemCategory) -> &mut TileInfo {
        &mut self.infos[category as usize]
    }

    pub fn push(&mut self, tile: Tile<'io>) -> Result<&mut Tile<'io>, ErrorCode> {
        push(&mut self.list, tile)
    }

    /// Destroys the tiles. This keeps the positions that they had.
    pub fn clear(&mut self) {
        self.list.clear();
        self.codecs.clear();
        for info in &mut self.infos {
            *info = TileInfo {
                first_tile: info.first_tile,
                ..TileInfo::default()
            };
        }
    }

    /// Sets the positions of the tiles after all categories have theirs.
    pub fn set_positions(&mut self) {
        let mut first_tile = 0;
        for info in &mut self.infos {
            info.first_tile = first_tile;
            first_tile += info.tile_count;
        }
    }

    /// Whether the last category ends with the last tile.
    pub fn has_valid_positions(&self) -> bool {
        self.infos[CATEGORY_COUNT - 1].range().end == self.list.len()
    }

    pub fn restart_frame(&mut self) {
        for info in &mut self.infos {
            info.decoded_tile_count = 0;
        }
    }

    pub fn is_frame_decoded(&self) -> bool {
        self.infos.iter().all(TileInfo::is_decoded)
    }

    /// Destroys the codecs, so that the decoder can start with another frame.
    pub fn reset_codecs(&mut self) {
        for tile in &mut self.list {
            // Its planes can belong to the codec.
            tile.image.free_planes(Planes::ALL);
            tile.codec = None;
        }
        self.restart_frame();
        self.codecs.clear();
    }

    pub fn has_codecs(&self) -> bool {
        self.list.first().is_some_and(|tile| tile.codec.is_some())
    }

    /// Makes a codec for each tile, or one for all if `is_shared`.
    pub fn create_codecs(
        &mut self,
        is_shared: bool,
        mut create: impl FnMut(&Tile) -> Result<Codec<'io>, ErrorCode>,
    ) -> Result<(), ErrorCode> {
        self.reset_codecs();
        for tile in &mut self.list {
            if self.codecs.is_empty() || !is_shared {
                push(&mut self.codecs, create(tile)?)?;
            }
            tile.codec = Some(self.codecs.len() - 1);
        }
        Ok(())
    }

    /// Gives a tile that has no codec its own.
    #[cfg(test)]
    pub fn attach_codec(&mut self, tile: usize, codec: Codec<'io>) {
        self.codecs.push(codec);
        self.list[tile].codec = Some(self.codecs.len() - 1);
    }

    /// The codec of a tile, if there is this tile and it has one.
    pub fn codec(&self, tile: usize) -> Option<&Codec<'io>> {
        self.codecs.get(self.list.get(tile)?.codec?)
    }

    /// A tile and its codec.
    pub fn tile_with_codec(
        &mut self,
        tile: usize,
    ) -> Result<(&mut Tile<'io>, &mut Codec<'io>), ErrorCode> {
        let tile = self.list.get_mut(tile);
        tile.and_then(|tile| {
            let codec = self.codecs.get_mut(tile.codec?)?;
            Some((tile, codec))
        })
        .ok_or(ErrorCode::InternalError)
    }

    /// Whether one codec can decode all tiles of an image, one after the other.
    pub fn can_share_codec(&self) -> bool {
        // The image takes the planes of a category with only one tile from the codec. The
        // next category would destroy them.
        let has_borrowed_planes = self.infos.iter().any(|info| info.tile_count == 1);
        let image_count = self.infos.iter().filter(|info| info.tile_count > 0).count();
        if has_borrowed_planes && image_count > 1 {
            return false;
        }
        let settings = |tile: &Tile| (tile.operating_point, tile.all_layers);
        self.list
            .windows(2)
            .all(|pair| settings(&pair[0]) == settings(&pair[1]))
    }

    /// Whether the decoder can start with a frame.
    pub fn is_keyframe(&self, frame: usize) -> bool {
        !self.list.is_empty()
            && self
                .list
                .iter()
                .all(|tile| tile.samples.get(frame).is_some_and(|sample| sample.is_sync))
    }

    /// The last frame up to `frame` with which the decoder can start.
    pub fn nearest_keyframe(&self, frame: u32) -> u32 {
        let frame_counts = self.list.iter().map(|tile| tile.samples.len());
        let last = frame_counts.min().unwrap_or(0).saturating_sub(1);
        (1..=last.min(frame as usize))
            .rev()
            .find(|&frame| self.is_keyframe(frame))
            .unwrap_or(0) as u32
    }
}

/// The smallest extent with two others. An extent without bytes has no position.
pub(crate) fn merge_extents(a: Extent, b: Extent) -> Result<Extent, ErrorCode> {
    let end = |extent: &Extent| {
        extent
            .offset
            .checked_add(extent.size as u64)
            .ok_or(ErrorCode::BmffParseFailed)
    };
    let end = end(&a)?.max(end(&b)?);
    if a.size == 0 {
        return Ok(b);
    }
    if b.size == 0 {
        return Ok(a);
    }
    let offset = a.offset.min(b.offset);
    let size = usize::try_from(end - offset).map_err(|_| ErrorCode::BmffParseFailed)?;
    Ok(Extent { offset, size })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tiles with one sample for each value, which says whether it is a sync sample.
    fn tiles(list: &[(ItemCategory, &[bool])]) -> Tiles<'static> {
        let mut tiles = Tiles::default();
        for &(category, samples) in list {
            let mut tile = Tile::new(category, CodecType::Av1, 64, 64, 0).unwrap();
            for &is_sync in samples {
                let mut sample = Sample::in_file(0, 1);
                sample.is_sync = is_sync;
                tile.samples.push(sample);
            }
            tiles.push(tile).unwrap();
            tiles.info(category).tile_count += 1;
        }
        tiles.set_positions();
        tiles
    }

    #[test]
    fn a_keyframe_needs_a_sync_sample_in_each_tile() {
        let tiles = tiles(&[
            (ItemCategory::Color, &[true, false, true, true, false]),
            (ItemCategory::Alpha, &[true, true, false, true]),
        ]);
        let keyframes = [0, 1, 2, 3, 4, 5].map(|frame| tiles.is_keyframe(frame));
        assert_eq!(keyframes, [true, false, false, true, false, false]);
        let nearest = [0, 1, 2, 3, 4, 9].map(|frame| tiles.nearest_keyframe(frame));
        assert_eq!(nearest, [0, 0, 0, 3, 3, 3]);
        assert!(!Tiles::default().is_keyframe(0));
    }

    #[test]
    fn categories_have_a_range_of_tiles() {
        let mut tiles = tiles(&[
            (ItemCategory::Color, &[]),
            (ItemCategory::Color, &[]),
            (ItemCategory::Alpha, &[]),
        ]);
        assert!(tiles.has_valid_positions());
        assert_eq!(tiles.info(ItemCategory::Color).range(), 0..2);
        assert_eq!(tiles.info(ItemCategory::Alpha).range(), 2..3);
        assert!(!tiles.is_frame_decoded());
        tiles.info(ItemCategory::Color).decoded_tile_count = 2;
        tiles.info(ItemCategory::Alpha).decoded_tile_count = 1;
        assert!(tiles.is_frame_decoded());
        // As in C, the old positions stay until there are new ones.
        tiles.clear();
        assert_eq!(tiles.info(ItemCategory::Alpha).first_tile, 2);
        assert!(!tiles.has_valid_positions());
    }

    #[test]
    fn a_shared_codec_must_not_destroy_planes_of_the_image() {
        const NONE: &[bool] = &[];
        let can_share = |categories: &[ItemCategory]| {
            let list: Vec<_> = categories.iter().map(|&c| (c, NONE)).collect();
            tiles(&list).can_share_codec()
        };
        const COLOR: ItemCategory = ItemCategory::Color;
        const ALPHA: ItemCategory = ItemCategory::Alpha;
        assert!(can_share(&[COLOR]));
        assert!(can_share(&[COLOR, COLOR]));
        assert!(can_share(&[COLOR, COLOR, ALPHA, ALPHA]));
        assert!(!can_share(&[COLOR, ALPHA]));
        assert!(!can_share(&[COLOR, COLOR, ALPHA]));
        assert!(!can_share(&[COLOR, ALPHA, ALPHA]));

        let mut tiles = tiles(&[(COLOR, NONE), (COLOR, NONE)]);
        tiles.list[1].operating_point = 1;
        assert!(!tiles.can_share_codec());
        tiles.list[1].operating_point = 0;
        tiles.list[1].all_layers = true;
        assert!(!tiles.can_share_codec());
    }

    #[test]
    fn a_merged_extent_has_the_bytes_between_the_parts() {
        let merge = |a: (u64, usize), b: (u64, usize)| {
            let [a, b] = [a, b].map(|(offset, size)| Extent { offset, size });
            merge_extents(a, b).map(|extent| (extent.offset, extent.size))
        };
        assert_eq!(merge((10, 5), (30, 2)), Ok((10, 22)));
        assert_eq!(merge((30, 2), (10, 50)), Ok((10, 50)));
        assert_eq!(merge((0, 0), (30, 2)), Ok((30, 2)));
        assert_eq!(merge((30, 2), (7, 0)), Ok((30, 2)));
        let invalid = Err(ErrorCode::BmffParseFailed);
        assert_eq!(merge((1, 1), (u64::MAX, 1)), invalid);
    }
}
