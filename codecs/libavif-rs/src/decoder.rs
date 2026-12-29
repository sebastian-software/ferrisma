// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/read.c.
// `decode.rs` has the part that makes images.

//! The decoder: from a file to the list of tiles that it has to decode.
//!
//! The messages in the diagnostics are those of the C code. After an error, the decoder has
//! the results of the steps before it, like in C.

#![forbid(unsafe_code)]
#![warn(nonstandard_style, unused, missing_docs, clippy::all)]

use core::ops::{BitAnd, BitOr};

use crate::avif::{
    ErrorCode, DEFAULT_IMAGE_COUNT_LIMIT, DEFAULT_IMAGE_DIMENSION_LIMIT, DEFAULT_IMAGE_SIZE_LIMIT,
};
use crate::boxes::{self, Brand, CodecType, ColourInformation, Nclx, Properties};
use crate::clean_aperture::is_valid_clean_aperture;
use crate::codec::{CodecChoice, Limits};
use crate::diag::Diagnostics;
use crate::exif::tiff_header_offset;
use crate::image::{ChromaSamplePosition, Image, PixelFormat, Transforms};
use crate::input::{Input, Sample};
use crate::items::{self, AlphaItem, Item, ItemSamples, Meta};
use crate::obu::parse_sequence_header;
use crate::plane::Planes;
use crate::tiles::{Grid, ItemCategory, Tile, Tiles};
use crate::tracks::{self, SampleTable, Track};
use crate::utils::{push, vec_with_capacity};

const PARSE_FAILED: ErrorCode = ErrorCode::BmffParseFailed;

/// Source selection for multi-item/track AVIF files (`avifDecoderSource`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DecoderSource {
    /// Automatic selection based on major brand (`AVIF_DECODER_SOURCE_AUTO`).
    #[default]
    Auto,
    /// Primary item and auxiliary alpha item (`AVIF_DECODER_SOURCE_PRIMARY_ITEM`).
    PrimaryItem,
    /// Sequence tracks in `moov` (`AVIF_DECODER_SOURCE_TRACKS`).
    Tracks,
}

/// Progressive decoding availability state (`avifProgressiveState`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ProgressiveState {
    /// Progressive decoding is not available (`AVIF_PROGRESSIVE_STATE_UNAVAILABLE`).
    #[default]
    Unavailable,
    /// Progressive layers exist but `allow_progressive` is false (`AVIF_PROGRESSIVE_STATE_AVAILABLE`).
    Available,
    /// Progressive decoding is active (`AVIF_PROGRESSIVE_STATE_ACTIVE`).
    Active,
}

/// Strictness bitflags for decoding (`avifStrictFlags`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StrictFlags(u32);

impl StrictFlags {
    /// Disable all strict checks (`AVIF_STRICT_DISABLED`).
    pub const DISABLED: Self = Self(0);
    /// Require `pixi` property (`AVIF_STRICT_PIXI_REQUIRED`).
    pub const PIXI_REQUIRED: Self = Self(1);
    /// Require valid `clap` box (`AVIF_STRICT_CLAP_VALID`).
    pub const CLAP_VALID: Self = Self(2);
    /// Require `ispe` property on alpha auxiliary items (`AVIF_STRICT_ALPHA_ISPE_REQUIRED`).
    pub const ALPHA_ISPE_REQUIRED: Self = Self(4);
    /// All strict checks enabled (`AVIF_STRICT_ENABLED`, decoder default).
    pub const ENABLED: Self = Self(7);

    /// Construct from raw `avifStrictFlags` bits.
    #[must_use]
    pub const fn from_bits(bits: u32) -> Self {
        Self(bits)
    }

    /// Raw `avifStrictFlags` bitmask.
    #[must_use]
    pub const fn bits(self) -> u32 {
        self.0
    }

    fn contains(self, flag: Self) -> bool {
        self & flag == flag
    }
}

impl BitOr for StrictFlags {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self::Output {
        Self(self.0 | rhs.0)
    }
}

impl BitAnd for StrictFlags {
    type Output = Self;

    fn bitand(self, rhs: Self) -> Self::Output {
        Self(self.0 & rhs.0)
    }
}

/// Read/write OBU size statistics (`avifIOStats`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct IoStats {
    /// Size in bytes of the color AV1 OBU data.
    pub color_obu_size: usize,
    /// Size in bytes of the alpha AV1 OBU data.
    pub alpha_obu_size: usize,
}

/// Sequence frame timing information (`avifImageTiming`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ImageTiming {
    /// Media timescale in Hz.
    pub timescale: u64,
    /// Presentation timestamp in seconds.
    pub pts: f64,
    /// Presentation timestamp in timescale units.
    pub pts_in_timescales: u64,
    /// Frame duration in seconds.
    pub duration: f64,
    /// Frame duration in timescale units.
    pub duration_in_timescales: u64,
}

/// What the decoder has read from its file.
#[derive(Default)]
pub(crate) struct DecoderData<'io> {
    /// The current image. Before the first one it has no planes.
    pub image: Image,
    pub tiles: Tiles<'io>,
    pub meta: Meta<'io>,
    pub tracks: Vec<Track<'io>>,
    /// Where the tiles come from. This is never the automatic choice.
    pub source: DecoderSource,
    /// The track that has the timing of the images
    pub source_track: Option<usize>,
    /// Whether the image has color signaling from the file
    pub has_color: bool,
    major_brand: Brand,
    /// Whether `tmap` is one of the compatible brands
    has_tone_mapped_brand: bool,
}

impl DecoderData<'_> {
    /// The sample table that has the timing of the images.
    pub fn source_table(&self) -> Option<&SampleTable> {
        self.tracks.get(self.source_track?)?.sample_table.as_ref()
    }
}

/// How a decoder reads its file.
#[derive(Clone)]
pub(crate) struct Settings {
    pub codec_choice: CodecChoice,
    pub source: DecoderSource,
    pub allow_progressive: bool,
    pub allow_incremental: bool,
    pub ignore_exif: bool,
    pub ignore_xmp: bool,
    pub ignore_icc: bool,
    /// Zero is no limit.
    pub image_count_limit: u32,
    pub strict_flags: StrictFlags,
    pub limits: Limits,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            codec_choice: CodecChoice::Auto,
            source: DecoderSource::Auto,
            allow_progressive: false,
            allow_incremental: false,
            ignore_exif: false,
            ignore_xmp: false,
            ignore_icc: false,
            image_count_limit: DEFAULT_IMAGE_COUNT_LIMIT,
            strict_flags: StrictFlags::ENABLED,
            limits: Limits {
                max_threads: 1,
                size_limit: DEFAULT_IMAGE_SIZE_LIMIT,
                dimension_limit: DEFAULT_IMAGE_DIMENSION_LIMIT,
            },
        }
    }
}

/// What the file says about its images.
#[derive(Clone, Default)]
pub(crate) struct Info {
    pub has_sequence_track: bool,
    pub has_alpha: bool,
    pub progressive_state: ProgressiveState,
    pub io_stats: IoStats,
    /// The current image, or -1 before the first one
    pub index: i32,
    pub count: i32,
    pub timing: ImageTiming,
    pub timescale: u64,
    pub duration: f64,
    pub duration_in_timescales: u64,
    pub repetition_count: i32,
}

#[derive(Default)]
pub(crate) struct Decoder<'io> {
    pub settings: Settings,
    pub info: Info,
    pub diag: Diagnostics,
    /// `None` before the decoder has started to parse the file
    pub data: Option<DecoderData<'io>>,
    pub input: Option<Input<'io>>,
}

/// A decoder that has a file and is about to read it.
pub(crate) struct Session<'a, 'io> {
    pub settings: &'a Settings,
    pub info: &'a mut Info,
    pub diag: &'a mut Diagnostics,
    pub data: &'a mut DecoderData<'io>,
    pub input: &'a mut Input<'io>,
}

impl<'io> Decoder<'io> {
    /// Replaces the file. The decoder keeps only its settings.
    pub fn set_input(&mut self, input: Option<Input<'io>>) {
        *self = Self {
            settings: self.settings.clone(),
            input,
            ..Self::default()
        };
    }

    /// Parses the file, and prepares the decoder for the first image.
    pub fn parse(&mut self) -> Result<(), ErrorCode> {
        self.diag.clear();
        if self.input.is_none() {
            return Err(ErrorCode::IoNotSet);
        }
        self.data = Some(DecoderData::default());
        self.session()?.parse()
    }

    /// The parts of a decoder that has parsed a file.
    pub fn session(&mut self) -> Result<Session<'_, 'io>, ErrorCode> {
        Ok(Session {
            settings: &self.settings,
            info: &mut self.info,
            diag: &mut self.diag,
            data: self.data.as_mut().ok_or(ErrorCode::NoContent)?,
            input: self.input.as_mut().ok_or(ErrorCode::IoNotSet)?,
        })
    }

    /// Parses the file and returns a copy of its first image.
    pub fn read(&mut self) -> Result<Image, ErrorCode> {
        self.parse()?;
        let mut session = self.session()?;
        session.next_image()?;
        session.data.image.copy(Planes::ALL)
    }
}

impl Session<'_, '_> {
    // Parser

    fn parse(&mut self) -> Result<(), ErrorCode> {
        self.parse_file()?;
        let limits = &self.settings.limits;
        self.data.meta.set_dimensions(
            limits.size_limit,
            limits.dimension_limit,
            self.settings
                .strict_flags
                .contains(StrictFlags::ALPHA_ISPE_REQUIRED),
            self.diag,
        )?;
        self.reset()
    }

    /// Parses boxes until there is all that the file type asks for.
    fn parse_file(&mut self) -> Result<(), ErrorCode> {
        /// The size of a buffer for the header of any box.
        const HEADER_SIZE: usize = 32;

        let mut has_file_type = false;
        let mut has_meta = false;
        let mut has_movie = false;
        let mut has_tone_mapped_image = false;
        let (mut needs_meta, mut needs_movie, mut needs_tone_mapped_image) = (false, false, false);
        let mut is_meta_open_ended = false;
        let mut offset = 0_u64;
        loop {
            let size_hint = self.input.size_hint();
            if size_hint > 0 && offset > size_hint {
                return Err(PARSE_FAILED);
            }
            let bytes = self.input.read(offset, HEADER_SIZE)?;
            if bytes.is_empty() {
                break;
            }
            let (header, header_size) = boxes::parse_in(
                "File-level box header",
                PARSE_FAILED,
                bytes,
                self.diag,
                |s, _| Ok((s.read_box_header_partial(true)?, s.offset)),
            )?;
            offset = offset.wrapping_add(header_size as u64);
            let size_hint = self.input.size_hint();
            if size_hint != 0 && offset > size_hint {
                return Err(ErrorCode::InternalError);
            }

            let is_open_ended = header.is_size_zero;
            let has_content = matches!(&header.box_type, b"ftyp" | b"meta" | b"moov");
            if &header.box_type == b"meta" {
                is_meta_open_ended = is_open_ended;
            }
            if !has_file_type
                && matches!(
                    &header.box_type,
                    b"meta" | b"moov" | b"free" | b"skip" | b"mdat"
                )
            {
                return Err(PARSE_FAILED);
            }
            if !has_content {
                if is_open_ended {
                    return Err(PARSE_FAILED);
                }
                offset = offset.checked_add(header.size as u64).ok_or(PARSE_FAILED)?;
                continue;
            }

            let size = match (is_open_ended, size_hint) {
                (false, _) => header.size,
                (true, 0) => usize::MAX,
                (true, size_hint) => usize::try_from(size_hint - offset).unwrap_or(usize::MAX),
            };
            let content = self.input.read(offset, size)?;
            if !is_open_ended && content.len() != size {
                return Err(ErrorCode::TruncatedData);
            }
            let content_offset = offset;
            offset = offset.wrapping_add(content.len() as u64);
            let diag = &mut *self.diag;
            match &header.box_type {
                b"ftyp" => {
                    if has_file_type {
                        return Err(PARSE_FAILED);
                    }
                    let file_type = boxes::file_type(content, diag)?;
                    if !file_type.is_compatible() {
                        return Err(ErrorCode::InvalidFtyp);
                    }
                    has_file_type = true;
                    self.data.major_brand = file_type.major_brand;
                    self.data.has_tone_mapped_brand = file_type.compatible_brands.contains(b"tmap");
                    needs_movie = file_type.has_brand(b"avis");
                    needs_tone_mapped_image = file_type.has_brand(b"tmap");
                    needs_meta = needs_tone_mapped_image || file_type.has_brand(b"avif");
                }
                b"meta" => {
                    if has_meta {
                        return Err(PARSE_FAILED);
                    }
                    self.data.meta.parse(content_offset, content, diag)?;
                    has_meta = true;
                    has_tone_mapped_image = self.data.meta.has_tone_mapped_image();
                }
                _ => {
                    if has_movie {
                        return Err(PARSE_FAILED);
                    }
                    tracks::parse_movie(
                        &mut self.data.tracks,
                        content_offset,
                        content,
                        self.settings.limits.size_limit,
                        self.settings.limits.dimension_limit,
                        diag,
                    )?;
                    has_movie = true;
                    self.info.has_sequence_track = true;
                }
            }
            if has_file_type
                && (has_meta || !needs_meta)
                && (has_movie || !needs_movie)
                && (has_tone_mapped_image || !needs_tone_mapped_image)
            {
                return Ok(());
            }
        }
        if !has_file_type {
            return Err(ErrorCode::InvalidFtyp);
        }
        if needs_meta && !has_meta || needs_movie && !has_movie {
            return Err(ErrorCode::TruncatedData);
        }
        if needs_tone_mapped_image && !has_tone_mapped_image {
            return Err(if is_meta_open_ended {
                ErrorCode::TruncatedData
            } else {
                PARSE_FAILED
            });
        }
        Ok(())
    }

    // Preparation of the first image

    /// Makes the tiles for the requested source, and an image without samples.
    pub fn reset(&mut self) -> Result<(), ErrorCode> {
        self.diag.clear();
        let data = &mut *self.data;
        data.image = Image::default();
        data.tiles.clear();
        self.info.progressive_state = ProgressiveState::Unavailable;
        self.info.io_stats = IoStats::default();
        data.has_color = false;
        data.source_track = None;
        data.source = match (self.settings.source, &data.major_brand) {
            (DecoderSource::Auto, b"avis") => DecoderSource::Tracks,
            (DecoderSource::Auto, b"avif") => DecoderSource::PrimaryItem,
            (DecoderSource::Auto, _) if data.tracks.is_empty() => DecoderSource::PrimaryItem,
            (DecoderSource::Auto, _) => DecoderSource::Tracks,
            (source, _) => source,
        };
        let places = if data.source == DecoderSource::Tracks {
            self.reset_from_tracks()?
        } else {
            self.reset_from_items()?
        };

        self.data.tiles.set_positions();
        self.sum_sizes()?;
        self.set_image_properties(&places)?;
        if !self.data.has_color {
            self.read_sequence_header()?;
        }

        // Reading a sample may have changed the items, but not their properties.
        let DecoderData {
            image,
            meta,
            tracks,
            ..
        } = &mut *self.data;
        set_configuration(image, places.color.properties(meta, tracks)?)
    }

    /// Adds up the sizes of the coded data. No sample may be empty.
    fn sum_sizes(&mut self) -> Result<(), ErrorCode> {
        let stats = &mut self.info.io_stats;
        for tile in &self.data.tiles.list {
            for sample in &tile.samples {
                if sample.size == 0 {
                    return Err(PARSE_FAILED);
                }
                let sum = match tile.category {
                    ItemCategory::Color => &mut stats.color_obu_size,
                    ItemCategory::Alpha => &mut stats.alpha_obu_size,
                };
                *sum = sum.wrapping_add(sample.size);
            }
        }
        Ok(())
    }

    /// Takes the color signaling and the transforms from the properties. The other images
    /// must have the same transforms.
    fn set_image_properties(&mut self, places: &ImagePlaces) -> Result<(), ErrorCode> {
        let DecoderData {
            image,
            meta,
            tracks,
            has_color,
            ..
        } = &mut *self.data;
        let color = places.color.properties(meta, tracks)?;
        read_profile(self.input, color, self.settings.ignore_icc, |profile| {
            image.set_icc(profile)
        })?;
        let (signaling, result) = color_signaling(color);
        if let Some(signaling) = signaling {
            image.set_color(*signaling);
        }
        *has_color = signaling.is_some();
        let transforms = Transforms::new(color);
        if result.is_ok() {
            if let Some(level) = color.content_light_level() {
                image.content_light_level = *level;
            }
            image.add_transforms(&transforms);
        }
        result?;
        let alpha = match places.alpha {
            Some(alpha) => Some(Transforms::new(alpha.properties(meta, tracks)?)),
            None => None,
        };

        if let Some(message) = alpha.and_then(|alpha| alpha_mismatch(&transforms, &alpha)) {
            self.diag.report(message);
            return Err(ErrorCode::NotImplemented);
        }
        Ok(())
    }

    /// Takes the color signaling from the sequence header of the first tile. The header is
    /// somewhere at the start of the first sample.
    fn read_sequence_header(&mut self) -> Result<(), ErrorCode> {
        const CHUNK_SIZE: usize = 64;
        const MAX_SIZE: usize = 4096;

        let DecoderData {
            image,
            tiles,
            meta,
            has_color,
            ..
        } = &mut *self.data;
        let Some(tile) = tiles.list.first_mut() else {
            return Ok(());
        };
        let Some(sample) = tile.samples.first_mut() else {
            return Ok(());
        };
        let mut size = 0;
        loop {
            size = sample.size.min(size + CHUNK_SIZE);
            sample.read(meta, self.input, size, self.diag)?;
            if let Some(header) = parse_sequence_header(sample.data.as_slice(), tile.codec_type) {
                *has_color = true;
                image.set_color(Nclx {
                    primaries: header.color_primaries,
                    transfer: header.transfer_characteristics,
                    matrix: header.matrix_coefficients,
                    range: header.range,
                });
                return Ok(());
            }
            if size == sample.size || size >= MAX_SIZE {
                return Ok(());
            }
        }
    }

    fn reset_from_tracks(&mut self) -> Result<ImagePlaces, ErrorCode> {
        let is_color = |track: &Track| {
            track
                .usable_sample_table()
                .is_some_and(|table| table.codec().is_some())
                && !track.references.contains_kind(b"auxl")
        };
        let Some(color) = self.data.tracks.iter().position(is_color) else {
            self.diag.report("Failed to find AV1 color track");
            return Err(ErrorCode::NoContent);
        };
        let DecoderData {
            image,
            tracks,
            tiles,
            source_track,
            ..
        } = &mut *self.data;
        let meta = &mut tracks[color].meta;
        read_metadata(meta, None, self.settings, self.input, self.diag, image)?;

        let color_track = &tracks[color];
        let (Some(color_table), Some((color_codec, _))) = (
            &color_track.sample_table,
            color_track
                .sample_table
                .as_ref()
                .and_then(SampleTable::codec),
        ) else {
            return Err(ErrorCode::InternalError);
        };
        let alpha_track = tracks.iter().enumerate().find_map(|(index, track)| {
            let table = track.usable_sample_table()?;
            let (codec_type, properties) = table.codec()?;
            let may_be_alpha = properties
                .auxiliary_type()
                .is_none_or(|value| value.is_alpha);
            (may_be_alpha && track.references.contains(b"auxl", color_track.id))
                .then_some((index, track, table, codec_type))
        });

        let mut push_tile = |track: &Track, table: &SampleTable, codec_type, category| {
            let tile = Tile::new(category, codec_type, track.width, track.height, 0)?;
            let samples = &mut tiles.push(tile)?.samples;
            table.for_each_sample(
                self.settings.image_count_limit,
                self.input.size_hint(),
                self.diag,
                |offset, size| push(samples, Sample::in_file(offset, size as usize)).map(|_| ()),
            )?;
            for index in table.sync_samples() {
                if let Some(sample) = samples.get_mut(index) {
                    sample.is_sync = true;
                }
            }
            let count = samples.len();
            tiles.info(category).tile_count = 1;
            Ok::<_, ErrorCode>(count)
        };
        let image_count = push_tile(color_track, color_table, color_codec, ItemCategory::Color)?;
        if let Some((_, track, table, codec_type)) = alpha_track {
            push_tile(track, table, codec_type, ItemCategory::Alpha)?;
        }

        *source_track = Some(color);
        let info = &mut *self.info;
        info.index = -1;
        info.count = i32::try_from(image_count).map_err(|_| {
            self.diag.report("Total number of samples exceeds INT_MAX");
            PARSE_FAILED
        })?;
        info.timescale = color_track.media_timescale.into();
        info.duration_in_timescales = color_track.media_duration;
        info.duration = match color_track.media_timescale {
            0 => 0.0,
            timescale => color_track.media_duration as f64 / f64::from(timescale),
        };
        info.repetition_count = color_track.repetition_count;
        info.timing = ImageTiming::default();
        info.has_alpha = alpha_track.is_some();
        let is_premultiplied = alpha_track
            .is_some_and(|(_, track, ..)| color_track.references.contains(b"prem", track.id));
        image.set_layout(color_track.width, color_track.height, image.depth);
        image.set_premultiplied(is_premultiplied);
        Ok(ImagePlaces {
            color: Place::Track(color),
            alpha: alpha_track.map(|(index, ..)| Place::Track(index)),
        })
    }

    fn reset_from_items(&mut self) -> Result<ImagePlaces, ErrorCode> {
        if self.data.meta.primary_item_id == 0 {
            self.diag.report("Primary item not specified");
            return Err(ErrorCode::MissingImageItem);
        }
        let Some(color) = self.data.meta.color_item() else {
            self.diag.report("Primary item not found");
            return Err(ErrorCode::MissingImageItem);
        };
        self.data.tiles.info(ItemCategory::Color).grid = self.read_grid(color)?;
        let (alpha, is_alpha_in_file) = self.find_alpha(color)?;
        // Without the brand, the file is not valid, but the parser may not have seen all items.
        if self.data.has_tone_mapped_brand {
            self.check_tone_mapped_image(color)?;
        }

        let DecoderData { image, meta, .. } = &mut *self.data;
        let color_id = Some(meta.items[color].id);
        read_metadata(meta, color_id, self.settings, self.input, self.diag, image)?;

        // An image has the timing of a sequence with one second.
        let info = &mut *self.info;
        info.index = -1;
        info.count = 1;
        info.timing = ImageTiming {
            timescale: 1,
            duration: 1.0,
            duration_in_timescales: 1,
            ..ImageTiming::default()
        };
        info.timescale = 1;
        info.duration = 1.0;
        info.duration_in_timescales = 1;

        let Item { width, height, .. } = self.data.meta.items[color];
        self.push_tiles(ItemCategory::Color, color, is_alpha_in_file)?;
        if let Some(alpha) = alpha {
            let item = &mut self.data.meta.items[alpha];
            if (item.width, item.height) == (0, 0) {
                // The parser has checked this.
                let strict_flags = self.settings.strict_flags;
                if strict_flags.contains(StrictFlags::ALPHA_ISPE_REQUIRED) {
                    return Err(ErrorCode::InternalError);
                }
                item.width = width;
                item.height = height;
            }
            self.push_tiles(ItemCategory::Alpha, alpha, is_alpha_in_file)?;
        }

        let DecoderData {
            image, meta, tiles, ..
        } = &mut *self.data;
        let info = &mut *self.info;
        if meta.items[color].is_progressive {
            if let Some(tile) = tiles.list.first() {
                info.progressive_state = ProgressiveState::Available;
                if tile.samples.len() > 1 {
                    info.progressive_state = ProgressiveState::Active;
                    info.count = tile.samples.len() as i32;
                }
            }
        }
        info.has_alpha = alpha.is_some();
        image.set_layout(width, height, image.depth);
        // Whether the color values are multiplied with those of the alpha image.
        image.set_premultiplied(alpha.is_some_and(|alpha| {
            let references = &meta.items[color].references;
            references.contains(b"prem", meta.items[alpha].id)
        }));
        Ok(ImagePlaces {
            color: Place::Item(color),
            alpha: alpha.map(Place::Item),
        })
    }

    /// Reads the grid of an item if it is one, and checks that the decoder knows the codec.
    fn read_grid(&mut self, item: usize) -> Result<Option<Grid>, ErrorCode> {
        let meta = &mut self.data.meta;
        let mut grid = None;
        if meta.items[item].is_grid() {
            let limits = &self.settings.limits;
            let content = meta.read_item(item, self.input, 0, 0, self.diag)?;
            let new_grid = boxes::image_grid(
                content.as_slice(),
                limits.size_limit,
                limits.dimension_limit,
                self.diag,
            )?;
            if meta.items[item].inputs.len() != new_grid.cell_count() {
                return Err(ErrorCode::InvalidImageGrid);
            }
            grid = Some(new_grid);
        }
        check_codec_type(meta, item)?;
        Ok(grid)
    }

    /// Finds the alpha image, and whether it is in the file: the alpha images of the cells of
    /// a grid can make up another grid, which is not.
    fn find_alpha(&mut self, color: usize) -> Result<(Option<usize>, bool), ErrorCode> {
        let DecoderData { meta, tiles, .. } = &mut *self.data;
        let color_grid = tiles.info(ItemCategory::Color).grid;
        let (alpha, grid, is_in_file) = match meta.alpha_item(color, color_grid)? {
            None => return Ok((None, false)),
            Some(AlphaItem::InFile(item)) => (item, self.read_grid(item)?, true),
            Some(AlphaItem::Synthetic(item)) => {
                check_codec_type(meta, item)?;
                (item, color_grid, false)
            }
        };
        self.data.tiles.info(ItemCategory::Alpha).grid = grid;
        Ok((Some(alpha), is_in_file))
    }

    /// Checks the image that is computed from this one and a gain map, if there is one. The
    /// decoder does not support them, but like in C, an invalid one is an error.
    fn check_tone_mapped_image(&mut self, color: usize) -> Result<(), ErrorCode> {
        let meta = &mut self.data.meta;
        let Item {
            id: color_id,
            width,
            height,
            ..
        } = meta.items[color];
        let found = meta.tone_mapped_item(color_id, self.diag)?;
        let Some((tone_mapped, gain_map_id)) = found else {
            return Ok(());
        };
        if !meta.is_preferred_alternative(meta.items[tone_mapped].id, color_id) {
            return Ok(());
        }
        let content = meta.read_item(tone_mapped, self.input, 0, 0, self.diag)?;
        match boxes::check_tone_mapped_image(content.as_slice(), self.diag) {
            Err(ErrorCode::NotImplemented) => return Ok(()),
            result => result?,
        }

        let gain_map = meta.find_or_create(gain_map_id)?;
        if !meta.items[gain_map].is_usable_image() {
            return Err(ErrorCode::NotImplemented);
        }
        match self.read_grid(gain_map) {
            Err(ErrorCode::NotImplemented) => return Ok(()),
            result => result?,
        };

        let items = &self.data.meta.items;
        let properties = &items[tone_mapped].properties;
        read_profile(self.input, properties, self.settings.ignore_icc, |_| Ok(()))?;
        color_signaling(properties).1?;
        let Some(ispe) = properties.spatial_extents() else {
            self.diag
                .report("Box[tmap] missing mandatory ispe property");
            return Err(PARSE_FAILED);
        };
        if (ispe.width, ispe.height) != (width, height) {
            self.diag
                .report("Box[tmap] ispe property width/height does not match base image");
            return Err(PARSE_FAILED);
        }
        if !matches!(
            Transforms::new(properties),
            Transforms {
                pixel_aspect_ratio: None,
                clean_aperture: None,
                rotation: None,
                mirror: None
            }
        ) {
            self.diag.report(
                "Box[tmap] 'pasp', 'clap', 'irot' and 'imir' properties must be associated with \
                 base and gain map items instead of 'tmap'",
            );
            return Err(ErrorCode::InvalidToneMappedImage);
        }

        color_signaling(&items[gain_map].properties).1
    }

    /// Makes the tiles of an image, and checks its properties.
    fn push_tiles(
        &mut self,
        category: ItemCategory,
        item: usize,
        is_alpha_in_file: bool,
    ) -> Result<(), ErrorCode> {
        let DecoderData { meta, tiles, .. } = &mut *self.data;
        let mut cells = None;
        if let Some(grid) = tiles.info(category).grid {
            let items = meta.grid_cells(item, grid.cell_count())?;
            meta.adopt_cell_configuration(item, &items, self.diag)?;
            cells = Some(items);
        }
        let old_tile_count = tiles.list.len();
        let size_hint = self.input.size_hint();
        let mut push_tile = |item: &mut Item| {
            push_item_tile(tiles, category, item, self.settings, size_hint, self.diag)
        };
        if let Some(cells) = cells {
            let mut is_progressive = true;
            for cell in cells {
                let cell = &mut meta.items[cell];
                if cell.codec_type() == CodecType::Unknown {
                    return Err(ErrorCode::InvalidImageGrid);
                }
                push_tile(cell)?;
                is_progressive &= cell.is_progressive;
            }
            if category == ItemCategory::Color && is_progressive {
                meta.items[item].is_progressive = true;
            }
        } else {
            let item = &mut meta.items[item];
            if item.size == 0 {
                return Err(ErrorCode::MissingImageItem);
            }
            if item.codec_type() == CodecType::Unknown {
                return Err(ErrorCode::InternalError);
            }
            push_tile(item)?;
        }
        tiles.info(category).tile_count = tiles.list.len() - old_tile_count;

        let mut strict_flags = self.settings.strict_flags;
        if category.is_alpha() && !is_alpha_in_file {
            // A grid that is not in the file has no property for the depth.
            strict_flags = strict_flags & StrictFlags(!StrictFlags::PIXI_REQUIRED.0);
        }
        check_properties(meta, item, strict_flags, self.diag)
    }
}

/// Where the properties of an image are, as an index.
#[derive(Clone, Copy)]
enum Place {
    /// The sample table of a track
    Track(usize),
    Item(usize),
}

impl Place {
    fn properties<'a>(
        self,
        meta: &'a Meta,
        tracks: &'a [Track],
    ) -> Result<&'a Properties, ErrorCode> {
        match self {
            Self::Track(track) => tracks[track]
                .sample_table
                .as_ref()
                .and_then(SampleTable::codec)
                .map(|(_, properties)| properties)
                .ok_or(ErrorCode::InternalError),
            Self::Item(item) => Ok(&meta.items[item].properties),
        }
    }
}

struct ImagePlaces {
    color: Place,
    alpha: Option<Place>,
}

/// Reads the Exif and XMP metadata of an image, or that of all images without an ID.
fn read_metadata<'io>(
    meta: &mut Meta<'io>,
    color_id: Option<u32>,
    settings: &Settings,
    input: &mut Input<'io>,
    diag: &mut Diagnostics,
    image: &mut Image,
) -> Result<(), ErrorCode> {
    for index in 0..meta.items.len() {
        let item = &meta.items[index];
        let is_exif = &item.item_type == b"Exif" && !settings.ignore_exif;
        let is_xmp = item.is_xmp && !settings.ignore_xmp;
        if !(is_exif || is_xmp)
            || item.size == 0
            || item.has_unsupported_essential_property
            || color_id.is_some_and(|id| !item.references.contains(b"cdsc", id))
        {
            continue;
        }
        let content = meta.read_item(index, input, 0, 0, diag)?;
        let content = content.as_slice();
        if is_exif {
            let Some((offset, payload)) = content.split_first_chunk() else {
                diag.report("Exif header: Failed to read 4 bytes, truncated data?");
                return Err(ErrorCode::InvalidExifPayload);
            };
            if tiff_header_offset(payload) != Ok(u32::from_be_bytes(*offset) as usize) {
                return Err(ErrorCode::InvalidExifPayload);
            }
            image.set_exif(payload)?;
        } else {
            image.set_xmp(content)?;
        }
    }
    Ok(())
}

/// Checks that the decoder knows the codec of an image or of the cells of a grid.
fn check_codec_type(meta: &Meta, item: usize) -> Result<(), ErrorCode> {
    let (codec_type, error) = if meta.items[item].is_grid() {
        (meta.grid_codec_type(item), ErrorCode::InvalidImageGrid)
    } else {
        (meta.items[item].codec_type(), ErrorCode::InternalError)
    };
    match codec_type {
        CodecType::Unknown => Err(error),
        CodecType::Av1 => Ok(()),
    }
}

/// Passes the ICC profile to `store`, unless it is ignored. There must not be another one.
fn read_profile(
    input: &mut Input,
    properties: &Properties,
    is_ignored: bool,
    mut store: impl FnMut(&[u8]) -> Result<(), ErrorCode>,
) -> Result<(), ErrorCode> {
    let mut has_profile = false;
    for colour_information in properties.colour_information() {
        let &ColourInformation::Profile { offset, size } = colour_information else {
            continue;
        };
        if has_profile {
            return Err(PARSE_FAILED);
        }
        if !is_ignored {
            store(input.read(offset, size)?)?;
        }
        has_profile = true;
    }
    Ok(())
}

/// The first color signaling of an image. It is an error if there is another one.
fn color_signaling(properties: &Properties) -> (Option<&Nclx>, Result<(), ErrorCode>) {
    let mut signaling = properties
        .colour_information()
        .filter_map(|colour_information| match colour_information {
            ColourInformation::Nclx(nclx) => Some(nclx),
            _ => None,
        });
    let first = signaling.next();
    let result = match signaling.next() {
        Some(_) => Err(PARSE_FAILED),
        None => Ok(()),
    };
    (first, result)
}

/// Takes the depth and the format of an image from its codec configuration.
fn set_configuration(image: &mut Image, properties: &Properties) -> Result<(), ErrorCode> {
    let configuration = properties.codec_configuration().ok_or(PARSE_FAILED)?;
    image.set_layout(image.width, image.height, items::depth(configuration));
    image.set_format(if configuration.monochrome != 0 {
        PixelFormat::Yuv400
    } else {
        match (
            configuration.chroma_subsampling_x,
            configuration.chroma_subsampling_y,
        ) {
            (0, _) => PixelFormat::Yuv444,
            (_, 0) => PixelFormat::Yuv422,
            _ => PixelFormat::Yuv420,
        }
    });
    image.set_chroma_sample_position(ChromaSamplePosition::from_code(
        configuration.chroma_sample_position.into(),
    ));
    Ok(())
}

/// The message for an alpha image that has other transforms than the color image. Without
/// transforms it takes those of the color image.
fn alpha_mismatch(color: &Transforms, alpha: &Transforms) -> Option<&'static str> {
    if alpha.clean_aperture.is_none() && alpha.rotation.is_none() && alpha.mirror.is_none() {
        None
    } else if alpha.clean_aperture != color.clean_aperture {
        Some("Clean aperture property mismatch between alpha auxiliary image item and color item")
    } else if alpha.rotation != color.rotation {
        Some("Rotation property mismatch between alpha auxiliary image item and color item")
    } else if alpha.mirror != color.mirror {
        Some("Mirroring property mismatch between alpha auxiliary image item and color item")
    } else {
        None
    }
}

/// Makes the tile of a coded image. This also finds out whether the item is progressive.
fn push_item_tile(
    tiles: &mut Tiles,
    category: ItemCategory,
    item: &mut Item,
    settings: &Settings,
    size_hint: u64,
    diag: &mut Diagnostics,
) -> Result<(), ErrorCode> {
    let tile = tiles.push(Tile::new(
        category,
        item.codec_type(),
        item.width,
        item.height,
        item.operating_point(),
    )?)?;
    let ItemSamples {
        all_layers,
        samples,
    } = item.samples(
        settings.allow_progressive,
        settings.image_count_limit,
        size_hint,
        diag,
    )?;
    tile.all_layers = all_layers;
    tile.samples = vec_with_capacity(samples.len())?;
    let samples = samples.iter();
    tile.samples
        .extend(samples.map(|sample| Sample::in_item(item.id, sample)));
    Ok(())
}

/// Checks the properties of an image as the caller has asked for it.
fn check_properties(
    meta: &Meta,
    item: usize,
    strict_flags: StrictFlags,
    diag: &mut Diagnostics,
) -> Result<(), ErrorCode> {
    let is_pixi_required = strict_flags.contains(StrictFlags::PIXI_REQUIRED);
    meta.check_configuration(item, is_pixi_required, diag)?;
    let Item { id, properties, .. } = &meta.items[item];
    let Some(clean_aperture) = properties
        .clean_aperture()
        .filter(|_| strict_flags.contains(StrictFlags::CLAP_VALID))
    else {
        return Ok(());
    };
    let Some(ispe) = properties.spatial_extents() else {
        diag.report(format_args!(
            "[Strict] Item ID {id} is missing an ispe property, so its clap property cannot be \
             validated"
        ));
        return Err(PARSE_FAILED);
    };
    if !is_valid_clean_aperture(clean_aperture, (ispe.width, ispe.height), diag) {
        return Err(PARSE_FAILED);
    }
    Ok(())
}
