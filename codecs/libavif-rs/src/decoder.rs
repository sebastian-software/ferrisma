// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/read.c.
// The C entry points are in `read.rs`, and `decode.rs` has the part that makes images.

//! The decoder: from a file to the list of tiles that it has to decode.
//!
//! The messages in the diagnostics are those of the C code. After an error, the decoder has
//! the results of the steps before it, like in C.

#![warn(nonstandard_style, unused, unsafe_op_in_unsafe_fn, clippy::all)]

use core::mem;

use crate::avif::avifCropRectFromCleanApertureBox;
use crate::boxes::{self, Brand, ColourInformation, Nclx, Properties};
use crate::codec::Limits;
use crate::exif::tiff_header_offset;
use crate::image::{Image, ImageBox, Transforms};
use crate::input::{Input, Sample, SharedDiagnostics};
use crate::items::{self, AlphaItem, Item, ItemSamples, Meta};
use crate::obu::parse_sequence_header;
use crate::tiles::{is_alpha, Grid, Tile, Tiles};
use crate::tracks::{self, SampleTable, Track};
use crate::types::*;
use crate::utils::{push, vec_with_capacity};

const PARSE_FAILED: avifResult = AVIF_RESULT_BMFF_PARSE_FAILED;

/// The part of a decoder that C code does not see.
#[derive(Default)]
pub(crate) struct DecoderData {
    // The samples of the tiles have pointers to the data of the items.
    pub tiles: Tiles,
    pub meta: Meta,
    pub tracks: Vec<Track>,
    /// Where the tiles come from
    pub source: avifDecoderSource,
    /// The track that has the timing of the images
    pub source_track: Option<usize>,
    /// Whether the image has color signaling from the file
    pub has_color: bool,
    major_brand: Brand,
    /// Whether `tmap` is one of the compatible brands
    has_tone_mapped_brand: bool,
}

impl DecoderData {
    /// The sample table that has the timing of the images.
    pub fn source_table(&self) -> Option<&SampleTable> {
        self.tracks.get(self.source_track?)?.sample_table.as_ref()
    }
}

/// The settings that C code makes in an [`avifDecoder`].
pub(crate) struct Settings {
    pub codec_choice: avifCodecChoice,
    requested_source: avifDecoderSource,
    allow_progressive: bool,
    pub allow_incremental: bool,
    ignore_exif: bool,
    ignore_xmp: bool,
    ignore_icc: bool,
    image_count_limit: u32,
    strict_flags: avifStrictFlags,
    pub limits: Limits,
}

impl Settings {
    fn new(decoder: &avifDecoder) -> Self {
        Self {
            codec_choice: decoder.codecChoice,
            requested_source: decoder.requestedSource,
            allow_progressive: decoder.allowProgressive != 0,
            allow_incremental: decoder.allowIncremental != 0,
            ignore_exif: decoder.ignoreExif != 0,
            ignore_xmp: decoder.ignoreXMP != 0,
            ignore_icc: decoder.ignoreICC != 0,
            image_count_limit: decoder.imageCountLimit,
            strict_flags: decoder.strictFlags,
            limits: Limits {
                max_threads: decoder.maxThreads,
                size_limit: decoder.imageSizeLimit,
                dimension_limit: decoder.imageDimensionLimit,
            },
        }
    }
}

/// The structure of the C API. The caller can also access it while its reader runs, and the
/// diagnostics are a part of it, so there is never a reference to the whole structure.
pub(crate) struct Shared(*mut avifDecoder);

/// What the C API says about the images of a file.
pub(crate) struct ImageInfo<'a> {
    pub sequence_track_present: &'a mut avifBool,
    pub alpha_present: &'a mut avifBool,
    pub progressive_state: &'a mut avifProgressiveState,
    pub io_stats: &'a mut avifIOStats,
    /// The current image, or -1 before the first one
    pub index: &'a mut i32,
    pub count: &'a mut i32,
    pub timing: &'a mut avifImageTiming,
    pub timescale: &'a mut u64,
    pub duration: &'a mut f64,
    pub duration_in_timescales: &'a mut u64,
    pub repetition_count: &'a mut i32,
}

impl Shared {
    pub fn info(&mut self) -> ImageInfo<'_> {
        let decoder = self.0;
        // SAFETY: `Decoder::from_raw` guarantees that the fields are valid. Nothing else in
        // `Decoder` points to them.
        unsafe {
            ImageInfo {
                sequence_track_present: &mut (*decoder).imageSequenceTrackPresent,
                alpha_present: &mut (*decoder).alphaPresent,
                progressive_state: &mut (*decoder).progressiveState,
                io_stats: &mut (*decoder).ioStats,
                index: &mut (*decoder).imageIndex,
                count: &mut (*decoder).imageCount,
                timing: &mut (*decoder).imageTiming,
                timescale: &mut (*decoder).timescale,
                duration: &mut (*decoder).duration,
                duration_in_timescales: &mut (*decoder).durationInTimescales,
                repetition_count: &mut (*decoder).repetitionCount,
            }
        }
    }

    pub fn image(&mut self) -> Result<&mut Image, avifResult> {
        // SAFETY: `Decoder::from_raw` guarantees it.
        let image = unsafe { (*self.0).image };
        if image.is_null() {
            return Err(AVIF_RESULT_INTERNAL_ERROR);
        }
        // SAFETY: the image belongs to the decoder. A caller must not change it.
        Ok(unsafe { Image::from_raw(image) })
    }

    /// Replaces the image with an empty one.
    fn reset_image(&mut self) -> Result<&mut Image, avifResult> {
        // SAFETY: the image belongs to the decoder.
        unsafe {
            destroy_image(mem::replace(&mut (*self.0).image, core::ptr::null_mut()));
            (*self.0).image = ImageBox::empty()?.into_raw();
        }
        self.image()
    }
}

/// # Safety
///
/// Unless `image` is null, it must belong to the caller.
pub(crate) unsafe fn destroy_image(image: *mut avifImage) {
    if !image.is_null() {
        // SAFETY: the caller guarantees it.
        unsafe { crate::avif::avifImageDestroy(image) };
    }
}

/// A decoder during a call of the C API.
pub(crate) struct Decoder<'a> {
    pub shared: Shared,
    pub settings: Settings,
    pub data: &'a mut DecoderData,
    pub input: Input,
    pub diag: SharedDiagnostics,
}

impl<'a> Decoder<'a> {
    /// `None`, if there is no file.
    ///
    /// # Safety
    ///
    /// `decoder` must come from `avifDecoderCreate`. During `'a`, only the result and the
    /// reader of the decoder may access it. The reader must be valid, or null.
    pub unsafe fn from_raw(decoder: *mut avifDecoder) -> Option<Self> {
        // SAFETY: the caller guarantees it. The parser allocated the data.
        unsafe {
            Some(Self {
                data: (*decoder).data.as_mut()?,
                shared: Shared(decoder),
                settings: Settings::new(&*decoder),
                input: Input::new((*decoder).io),
                diag: SharedDiagnostics::new(&raw mut (*decoder).diag),
            })
        }
    }

    // Parser

    /// Parses the file of a new decoder, and prepares it for the first image.
    pub fn parse(&mut self) -> Result<(), avifResult> {
        self.parse_file()?;
        let limits = &self.settings.limits;
        self.data.meta.set_dimensions(
            limits.size_limit,
            limits.dimension_limit,
            self.settings.strict_flags & AVIF_STRICT_ALPHA_ISPE_REQUIRED != 0,
            &mut self.diag.get(),
        )?;
        self.reset()
    }

    /// Parses boxes until there is all that the file type asks for.
    fn parse_file(&mut self) -> Result<(), avifResult> {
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
                &mut self.diag.get(),
                |s, _| Ok((s.read_box_header_partial(true)?, s.offset)),
            )?;
            offset = offset.wrapping_add(header_size as u64);
            let size_hint = self.input.size_hint();
            if size_hint != 0 && offset > size_hint {
                return Err(AVIF_RESULT_INTERNAL_ERROR);
            }

            let is_open_ended = header.isSizeZeroBox != 0;
            let has_content = matches!(&header.type_0, b"ftyp" | b"meta" | b"moov");
            if &header.type_0 == b"meta" {
                is_meta_open_ended = is_open_ended;
            }
            if !has_file_type
                && matches!(
                    &header.type_0,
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
                return Err(AVIF_RESULT_TRUNCATED_DATA);
            }
            let content_offset = offset;
            offset = offset.wrapping_add(content.len() as u64);
            let diag = &mut self.diag.get();
            match &header.type_0 {
                b"ftyp" => {
                    if has_file_type {
                        return Err(PARSE_FAILED);
                    }
                    let file_type = boxes::file_type(content, diag)?;
                    if !file_type.is_compatible() {
                        return Err(AVIF_RESULT_INVALID_FTYP);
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
                    *self.shared.info().sequence_track_present = AVIF_TRUE;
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
            return Err(AVIF_RESULT_INVALID_FTYP);
        }
        if needs_meta && !has_meta || needs_movie && !has_movie {
            return Err(AVIF_RESULT_TRUNCATED_DATA);
        }
        if needs_tone_mapped_image && !has_tone_mapped_image {
            return Err(if is_meta_open_ended {
                AVIF_RESULT_TRUNCATED_DATA
            } else {
                PARSE_FAILED
            });
        }
        Ok(())
    }

    // Preparation of the first image

    /// Makes the tiles for the requested source, and an image without samples.
    pub fn reset(&mut self) -> Result<(), avifResult> {
        self.diag.clear();
        let data = &mut *self.data;
        data.tiles.clear();
        self.shared.reset_image()?;
        let info = self.shared.info();
        *info.progressive_state = AVIF_PROGRESSIVE_STATE_UNAVAILABLE;
        *info.io_stats = avifIOStats {
            colorOBUSize: 0,
            alphaOBUSize: 0,
        };
        data.has_color = false;
        data.source_track = None;
        data.source = match (self.settings.requested_source, &data.major_brand) {
            (AVIF_DECODER_SOURCE_AUTO, b"avis") => AVIF_DECODER_SOURCE_TRACKS,
            (AVIF_DECODER_SOURCE_AUTO, b"avif") => AVIF_DECODER_SOURCE_PRIMARY_ITEM,
            (AVIF_DECODER_SOURCE_AUTO, _) if data.tracks.is_empty() => {
                AVIF_DECODER_SOURCE_PRIMARY_ITEM
            }
            (AVIF_DECODER_SOURCE_AUTO, _) => AVIF_DECODER_SOURCE_TRACKS,
            (source, _) => source,
        };
        let places = if data.source == AVIF_DECODER_SOURCE_TRACKS {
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
        let color = places.color.properties(self.data)?;
        let image = self.shared.image()?;
        set_configuration(image, color)
    }

    /// Adds up the sizes of the coded data. No sample may be empty.
    fn sum_sizes(&mut self) -> Result<(), avifResult> {
        let stats = self.shared.info().io_stats;
        for tile in &self.data.tiles.list {
            for sample in &tile.samples {
                if sample.size == 0 {
                    return Err(PARSE_FAILED);
                }
                let sum = match tile.category {
                    AVIF_ITEM_COLOR => &mut stats.colorOBUSize,
                    _ => &mut stats.alphaOBUSize,
                };
                *sum = sum.wrapping_add(sample.size);
            }
        }
        Ok(())
    }

    /// Takes the color signaling and the transforms from the properties. The other images
    /// must have the same transforms.
    fn set_image_properties(&mut self, places: &ImagePlaces) -> Result<(), avifResult> {
        let color = places.color.properties(self.data)?;
        read_profile(
            &mut self.input,
            color,
            self.settings.ignore_icc,
            |profile| self.shared.image()?.set_icc(profile),
        )?;
        let image = self.shared.image()?;
        let (signaling, result) = color_signaling(color);
        if let Some(signaling) = signaling {
            image.set_color(signaling);
        }
        let has_color = signaling.is_some();
        let transforms = Transforms::new(color);
        if result.is_ok() {
            if let Some(level) = color.content_light_level() {
                image.set_content_light_level(*level);
            }
            image.set_transforms(&transforms);
        }
        let alpha = match places.alpha {
            Some(alpha) => Some(Transforms::new(alpha.properties(self.data)?)),
            None => None,
        };
        self.data.has_color = has_color;
        result?;

        if let Some(message) = alpha.and_then(|alpha| alpha_mismatch(&transforms, &alpha)) {
            self.diag.report(message);
            return Err(AVIF_RESULT_NOT_IMPLEMENTED);
        }
        Ok(())
    }

    /// Takes the color signaling from the sequence header of the first tile. The header is
    /// somewhere at the start of the first sample.
    fn read_sequence_header(&mut self) -> Result<(), avifResult> {
        const CHUNK_SIZE: usize = 64;
        const MAX_SIZE: usize = 4096;

        let DecoderData {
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
            // SAFETY: `DecoderData` has the tiles and their items.
            unsafe { sample.read(meta, &mut self.input, size, &mut self.diag)? };
            if let Some(header) = parse_sequence_header(sample.data.as_slice(), tile.codec_type) {
                *has_color = true;
                self.shared.image()?.set_color(&Nclx {
                    primaries: header.colorPrimaries,
                    transfer: header.transferCharacteristics,
                    matrix: header.matrixCoefficients,
                    range: header.range,
                });
                return Ok(());
            }
            if size == sample.size || size >= MAX_SIZE {
                return Ok(());
            }
        }
    }

    fn reset_from_tracks(&mut self) -> Result<ImagePlaces, avifResult> {
        let is_color = |track: &Track| {
            track
                .usable_sample_table()
                .is_some_and(|table| table.codec().is_some())
                && !track.references.contains_kind(b"auxl")
        };
        let Some(color) = self.data.tracks.iter().position(is_color) else {
            self.diag.report("Failed to find AV1 color track");
            return Err(AVIF_RESULT_NO_CONTENT);
        };
        let meta = &mut self.data.tracks[color].meta;
        read_metadata(
            meta,
            None,
            &self.settings,
            &mut self.input,
            &mut self.diag,
            &mut self.shared,
        )?;

        let DecoderData {
            tracks,
            tiles,
            source_track,
            ..
        } = &mut *self.data;
        let color_track = &tracks[color];
        let (Some(color_table), Some((color_codec, _))) = (
            &color_track.sample_table,
            color_track
                .sample_table
                .as_ref()
                .and_then(SampleTable::codec),
        ) else {
            return Err(AVIF_RESULT_INTERNAL_ERROR);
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
                &mut self.diag.get(),
                |offset, size| push(samples, Sample::in_file(offset, size as usize)).map(|_| ()),
            )?;
            for index in table.sync_samples() {
                if let Some(sample) = samples.get_mut(index) {
                    sample.is_sync = true;
                }
            }
            let count = samples.len();
            tiles.info(category).tile_count = 1;
            Ok::<_, avifResult>(count)
        };
        let image_count = push_tile(color_track, color_table, color_codec, AVIF_ITEM_COLOR)?;
        if let Some((_, track, table, codec_type)) = alpha_track {
            push_tile(track, table, codec_type, AVIF_ITEM_ALPHA)?;
        }

        *source_track = Some(color);
        let info = self.shared.info();
        *info.index = -1;
        *info.count = i32::try_from(image_count).map_err(|_| {
            self.diag.report("Total number of samples exceeds INT_MAX");
            PARSE_FAILED
        })?;
        *info.timescale = color_track.media_timescale.into();
        *info.duration_in_timescales = color_track.media_duration;
        *info.duration = match color_track.media_timescale {
            0 => 0.0,
            timescale => color_track.media_duration as f64 / f64::from(timescale),
        };
        *info.repetition_count = color_track.repetition_count;
        *info.timing = avifImageTiming {
            timescale: 0,
            pts: 0.0,
            ptsInTimescales: 0,
            duration: 0.0,
            durationInTimescales: 0,
        };
        *info.alpha_present = alpha_track.is_some().into();
        let is_premultiplied = alpha_track
            .is_some_and(|(_, track, ..)| color_track.references.contains(b"prem", track.id));
        let image = self.shared.image()?;
        image.set_layout(color_track.width, color_track.height, image.depth);
        image.set_premultiplied(is_premultiplied);
        Ok(ImagePlaces {
            color: Place::Track(color),
            alpha: alpha_track.map(|(index, ..)| Place::Track(index)),
        })
    }

    fn reset_from_items(&mut self) -> Result<ImagePlaces, avifResult> {
        if self.data.meta.primary_item_id == 0 {
            self.diag.report("Primary item not specified");
            return Err(AVIF_RESULT_MISSING_IMAGE_ITEM);
        }
        let Some(color) = self.data.meta.color_item() else {
            self.diag.report("Primary item not found");
            return Err(AVIF_RESULT_MISSING_IMAGE_ITEM);
        };
        self.data.tiles.info(AVIF_ITEM_COLOR).grid = self.read_grid(color)?;
        let (alpha, is_alpha_in_file) = self.find_alpha(color)?;
        // Without the brand, the file is not valid, but the parser may not have seen all items.
        if self.data.has_tone_mapped_brand {
            self.check_tone_mapped_image(color)?;
        }

        let color_id = self.data.meta.items[color].id;
        read_metadata(
            &mut self.data.meta,
            Some(color_id),
            &self.settings,
            &mut self.input,
            &mut self.diag,
            &mut self.shared,
        )?;

        // An image has the timing of a sequence with one second.
        let info = self.shared.info();
        *info.index = -1;
        *info.count = 1;
        *info.timing = avifImageTiming {
            timescale: 1,
            pts: 0.0,
            ptsInTimescales: 0,
            duration: 1.0,
            durationInTimescales: 1,
        };
        *info.timescale = 1;
        *info.duration = 1.0;
        *info.duration_in_timescales = 1;

        let Item { width, height, .. } = self.data.meta.items[color];
        self.push_tiles(AVIF_ITEM_COLOR, color, is_alpha_in_file)?;
        if let Some(alpha) = alpha {
            let item = &mut self.data.meta.items[alpha];
            if (item.width, item.height) == (0, 0) {
                // The parser has checked this.
                if self.settings.strict_flags & AVIF_STRICT_ALPHA_ISPE_REQUIRED != 0 {
                    return Err(AVIF_RESULT_INTERNAL_ERROR);
                }
                item.width = width;
                item.height = height;
            }
            self.push_tiles(AVIF_ITEM_ALPHA, alpha, is_alpha_in_file)?;
        }

        let DecoderData { meta, tiles, .. } = &*self.data;
        let info = self.shared.info();
        if meta.items[color].is_progressive {
            if let Some(tile) = tiles.list.first() {
                *info.progressive_state = AVIF_PROGRESSIVE_STATE_AVAILABLE;
                if tile.samples.len() > 1 {
                    *info.progressive_state = AVIF_PROGRESSIVE_STATE_ACTIVE;
                    *info.count = tile.samples.len() as i32;
                }
            }
        }
        *info.alpha_present = alpha.is_some().into();
        let image = self.shared.image()?;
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
    fn read_grid(&mut self, item: usize) -> Result<Option<Grid>, avifResult> {
        let meta = &mut self.data.meta;
        let mut grid = None;
        if meta.items[item].is_grid() {
            let limits = &self.settings.limits;
            let content = meta.read_item(item, &mut self.input, 0, 0, &mut self.diag)?;
            let new_grid = boxes::image_grid(
                content,
                limits.size_limit,
                limits.dimension_limit,
                &mut self.diag.get(),
            )?;
            if meta.items[item].inputs.len() != new_grid.cell_count() {
                return Err(AVIF_RESULT_INVALID_IMAGE_GRID);
            }
            grid = Some(new_grid);
        }
        check_codec_type(meta, item)?;
        Ok(grid)
    }

    /// Finds the alpha image, and whether it is in the file: the alpha images of the cells of
    /// a grid can make up another grid, which is not.
    fn find_alpha(&mut self, color: usize) -> Result<(Option<usize>, bool), avifResult> {
        let DecoderData { meta, tiles, .. } = &mut *self.data;
        let color_grid = tiles.info(AVIF_ITEM_COLOR).grid;
        let (alpha, grid, is_in_file) = match meta.alpha_item(color, color_grid)? {
            None => return Ok((None, false)),
            Some(AlphaItem::InFile(item)) => (item, self.read_grid(item)?, true),
            Some(AlphaItem::Synthetic(item)) => {
                check_codec_type(meta, item)?;
                (item, color_grid, false)
            }
        };
        self.data.tiles.info(AVIF_ITEM_ALPHA).grid = grid;
        Ok((Some(alpha), is_in_file))
    }

    /// Checks the image that is computed from this one and a gain map, if there is one. The
    /// decoder does not support them, but like in C, an invalid one is an error.
    fn check_tone_mapped_image(&mut self, color: usize) -> Result<(), avifResult> {
        let meta = &mut self.data.meta;
        let Item {
            id: color_id,
            width,
            height,
            ..
        } = meta.items[color];
        let found = meta.tone_mapped_item(color_id, &mut self.diag.get())?;
        let Some((tone_mapped, gain_map_id)) = found else {
            return Ok(());
        };
        if !meta.is_preferred_alternative(meta.items[tone_mapped].id, color_id) {
            return Ok(());
        }
        let content = meta.read_item(tone_mapped, &mut self.input, 0, 0, &mut self.diag)?;
        match boxes::check_tone_mapped_image(content, &mut self.diag.get()) {
            Err(AVIF_RESULT_NOT_IMPLEMENTED) => return Ok(()),
            result => result?,
        }

        let gain_map = meta.find_or_create(gain_map_id)?;
        if !meta.items[gain_map].is_usable_image() {
            return Err(AVIF_RESULT_NOT_IMPLEMENTED);
        }
        match self.read_grid(gain_map) {
            Err(AVIF_RESULT_NOT_IMPLEMENTED) => return Ok(()),
            result => result?,
        };

        let items = &self.data.meta.items;
        let properties = &items[tone_mapped].properties;
        read_profile(
            &mut self.input,
            properties,
            self.settings.ignore_icc,
            |_| Ok(()),
        )?;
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
            return Err(AVIF_RESULT_INVALID_TONE_MAPPED_IMAGE);
        }

        color_signaling(&items[gain_map].properties).1
    }

    /// Makes the tiles of an image, and checks its properties.
    fn push_tiles(
        &mut self,
        category: avifItemCategory,
        item: usize,
        is_alpha_in_file: bool,
    ) -> Result<(), avifResult> {
        let DecoderData { meta, tiles, .. } = &mut *self.data;
        let mut cells = None;
        if let Some(grid) = tiles.info(category).grid {
            let items = meta.grid_cells(item, grid.cell_count())?;
            meta.adopt_cell_configuration(item, &items, &mut self.diag.get())?;
            cells = Some(items);
        }
        let old_tile_count = tiles.list.len();
        let size_hint = self.input.size_hint();
        let mut push_tile = |item: &mut Item| {
            push_item_tile(
                tiles,
                category,
                item,
                &self.settings,
                size_hint,
                &mut self.diag,
            )
        };
        if let Some(cells) = cells {
            let mut is_progressive = true;
            for cell in cells {
                let cell = &mut meta.items[cell];
                if cell.codec_type() == AVIF_CODEC_TYPE_UNKNOWN {
                    return Err(AVIF_RESULT_INVALID_IMAGE_GRID);
                }
                push_tile(cell)?;
                is_progressive &= cell.is_progressive;
            }
            if category == AVIF_ITEM_COLOR && is_progressive {
                meta.items[item].is_progressive = true;
            }
        } else {
            let item = &mut meta.items[item];
            if item.size == 0 {
                return Err(AVIF_RESULT_MISSING_IMAGE_ITEM);
            }
            if item.codec_type() == AVIF_CODEC_TYPE_UNKNOWN {
                return Err(AVIF_RESULT_INTERNAL_ERROR);
            }
            push_tile(item)?;
        }
        tiles.info(category).tile_count = tiles.list.len() - old_tile_count;

        let mut strict_flags = self.settings.strict_flags;
        if is_alpha(category) && !is_alpha_in_file {
            // A grid that is not in the file has no property for the depth.
            strict_flags &= !AVIF_STRICT_PIXI_REQUIRED;
        }
        check_properties(meta, item, strict_flags, &mut self.diag)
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
    fn properties(self, data: &DecoderData) -> Result<&Properties, avifResult> {
        match self {
            Self::Track(track) => data.tracks[track]
                .sample_table
                .as_ref()
                .and_then(SampleTable::codec)
                .map(|(_, properties)| properties)
                .ok_or(AVIF_RESULT_INTERNAL_ERROR),
            Self::Item(item) => Ok(&data.meta.items[item].properties),
        }
    }
}

struct ImagePlaces {
    color: Place,
    alpha: Option<Place>,
}

/// Reads the Exif and XMP metadata of an image, or that of all images without an ID.
fn read_metadata(
    meta: &mut Meta,
    color_id: Option<u32>,
    settings: &Settings,
    input: &mut Input,
    diag: &mut SharedDiagnostics,
    shared: &mut Shared,
) -> Result<(), avifResult> {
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
        if is_exif {
            let Some((offset, payload)) = content.split_first_chunk() else {
                diag.report("Exif header: Failed to read 4 bytes, truncated data?");
                return Err(AVIF_RESULT_INVALID_EXIF_PAYLOAD);
            };
            if tiff_header_offset(payload) != Ok(u32::from_be_bytes(*offset) as usize) {
                return Err(AVIF_RESULT_INVALID_EXIF_PAYLOAD);
            }
            shared.image()?.set_exif(payload)?;
        } else {
            shared.image()?.set_xmp(content)?;
        }
    }
    Ok(())
}

/// Checks that the decoder knows the codec of an image or of the cells of a grid.
fn check_codec_type(meta: &Meta, item: usize) -> Result<(), avifResult> {
    let (codec_type, error) = if meta.items[item].is_grid() {
        (meta.grid_codec_type(item), AVIF_RESULT_INVALID_IMAGE_GRID)
    } else {
        (meta.items[item].codec_type(), AVIF_RESULT_INTERNAL_ERROR)
    };
    match codec_type {
        AVIF_CODEC_TYPE_UNKNOWN => Err(error),
        _ => Ok(()),
    }
}

/// Passes the ICC profile to `store`, unless it is ignored. There must not be another one.
fn read_profile(
    input: &mut Input,
    properties: &Properties,
    is_ignored: bool,
    mut store: impl FnMut(&[u8]) -> Result<(), avifResult>,
) -> Result<(), avifResult> {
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
fn color_signaling(properties: &Properties) -> (Option<&Nclx>, Result<(), avifResult>) {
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
fn set_configuration(image: &mut Image, properties: &Properties) -> Result<(), avifResult> {
    let configuration = properties.codec_configuration().ok_or(PARSE_FAILED)?;
    image.set_layout(image.width, image.height, items::depth(configuration));
    image.set_format(if configuration.monochrome != 0 {
        AVIF_PIXEL_FORMAT_YUV400
    } else {
        match (
            configuration.chromaSubsamplingX,
            configuration.chromaSubsamplingY,
        ) {
            (0, _) => AVIF_PIXEL_FORMAT_YUV444,
            (_, 0) => AVIF_PIXEL_FORMAT_YUV422,
            _ => AVIF_PIXEL_FORMAT_YUV420,
        }
    });
    image.set_chroma_sample_position(configuration.chromaSamplePosition.into());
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
    category: avifItemCategory,
    item: &mut Item,
    settings: &Settings,
    size_hint: u64,
    diag: &mut SharedDiagnostics,
) -> Result<(), avifResult> {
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
        &mut diag.get(),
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
    strict_flags: avifStrictFlags,
    diag: &mut SharedDiagnostics,
) -> Result<(), avifResult> {
    let is_pixi_required = strict_flags & AVIF_STRICT_PIXI_REQUIRED != 0;
    meta.check_configuration(item, is_pixi_required, &mut diag.get())?;
    let Item { id, properties, .. } = &meta.items[item];
    let Some(clean_aperture) = properties
        .clean_aperture()
        .filter(|_| strict_flags & AVIF_STRICT_CLAP_VALID != 0)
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
    let mut rect = avifCropRect {
        x: 0,
        y: 0,
        width: 0,
        height: 0,
    };
    // SAFETY: all pointers are valid.
    let is_valid = unsafe {
        avifCropRectFromCleanApertureBox(
            &mut rect,
            clean_aperture,
            ispe.width,
            ispe.height,
            diag.as_ptr(),
        )
    };
    match is_valid {
        AVIF_FALSE => Err(PARSE_FAILED),
        _ => Ok(()),
    }
}
