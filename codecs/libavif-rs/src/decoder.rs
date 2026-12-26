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
use crate::boxes::{self, Brand, ColourInformation, GainMapMetadata, Nclx, Properties};
use crate::codec::Limits;
use crate::exif::tiff_header_offset;
use crate::gainmap::avifGainMapValidateMetadata;
use crate::image::{gain_map_defaults, Image, ImageBox, Transforms};
use crate::input::{Input, Sample, SharedDiagnostics};
use crate::items::{self, AlphaItem, Item, ItemSamples, Meta};
use crate::obu::parse_sequence_header;
use crate::tiles::{is_alpha, Tile, Tiles};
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
    pub sample_transform: Option<SampleTransform>,
    major_brand: Brand,
    /// Whether `tmap` is one of the compatible brands
    has_tone_mapped_brand: bool,
}

/// The image is computed from the samples of other images.
pub(crate) struct SampleTransform {
    /// The category of each input
    pub inputs: Vec<avifItemCategory>,
    pub expression: Vec<avifSampleTransformToken>,
    pub depth: u32,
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
    content: avifImageContentTypeFlags,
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
            content: decoder.imageContentToDecode,
            limits: Limits {
                max_threads: decoder.maxThreads,
                size_limit: decoder.imageSizeLimit,
                dimension_limit: decoder.imageDimensionLimit,
            },
        }
    }

    fn has_content(&self, content: avifImageContentTypeFlags) -> bool {
        self.content & content != 0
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
        data.sample_transform = None;
        self.shared.reset_image()?;
        let info = self.shared.info();
        *info.progressive_state = AVIF_PROGRESSIVE_STATE_UNAVAILABLE;
        *info.io_stats = avifIOStats {
            colorOBUSize: 0,
            alphaOBUSize: 0,
        };
        data.has_color = false;
        check_content(self.settings.content, &mut self.diag)?;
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
        set_configuration(image, color)?;
        if let Some(transform) = &self.data.sample_transform {
            if transform.depth == 0 {
                return Err(AVIF_RESULT_INTERNAL_ERROR);
            }
            image.set_layout(image.width, image.height, transform.depth);
        }
        image.push_opaque_properties(color)?;
        if let Some(place) = places.gain_map {
            let gain_map = image.gain_map_image().ok_or(AVIF_RESULT_INTERNAL_ERROR)?;
            gain_map.push_opaque_properties(place.properties(self.data)?)?;
        }
        Ok(())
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
                    AVIF_ITEM_ALPHA => &mut stats.alphaOBUSize,
                    _ => continue,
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
        let gain_map = match places.gain_map {
            Some(gain_map) => Some(Transforms::new(gain_map.properties(self.data)?)),
            None => None,
        };
        self.data.has_color = has_color;
        result?;

        if let Some(message) = alpha.and_then(|alpha| alpha_mismatch(&transforms, &alpha)) {
            self.diag.report(message);
            return Err(AVIF_RESULT_NOT_IMPLEMENTED);
        }
        if let Some(message) = gain_map.and_then(|map| gain_map_mismatch(&transforms, &map)) {
            self.diag.report(message);
            return Err(AVIF_RESULT_DECODE_GAIN_MAP_FAILED);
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
        let mut color_sample_count = None;
        if self.settings.has_content(AVIF_IMAGE_CONTENT_COLOR) {
            let count = push_tile(color_track, color_table, color_codec, AVIF_ITEM_COLOR)?;
            color_sample_count = Some(count);
        }
        if self.settings.has_content(AVIF_IMAGE_CONTENT_ALPHA) {
            if let Some((_, track, table, codec_type)) = alpha_track {
                push_tile(track, table, codec_type, AVIF_ITEM_ALPHA)?;
            }
        }

        *source_track = Some(color);
        let info = self.shared.info();
        *info.index = -1;
        let image_count = match color_sample_count {
            Some(count) => count,
            None => color_table.sample_count(&mut self.diag.get())? as usize,
        };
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
            gain_map: None,
        })
    }

    fn reset_from_items(&mut self) -> Result<ImagePlaces, avifResult> {
        let content = self.settings.content;
        if self.data.meta.primary_item_id == 0 {
            self.diag.report("Primary item not specified");
            return Err(AVIF_RESULT_MISSING_IMAGE_ITEM);
        }
        let Some(color) = self.data.meta.color_item() else {
            self.diag.report("Primary item not found");
            return Err(AVIF_RESULT_MISSING_IMAGE_ITEM);
        };
        let mut main_items = MainItems::default();
        main_items.set(AVIF_ITEM_COLOR, color);
        self.read_grid(AVIF_ITEM_COLOR, color)?;

        let (alpha, is_alpha_in_file) = self.find_alpha(color, AVIF_ITEM_COLOR, AVIF_ITEM_ALPHA)?;
        if let Some(alpha) = alpha {
            main_items.set(AVIF_ITEM_ALPHA, alpha);
        }

        // Without the brand, the file is not valid, but the parser may not have seen all items.
        let mut gain_map = None;
        if self.data.has_tone_mapped_brand {
            gain_map = self
                .find_gain_map(color)?
                .filter(|_| content & AVIF_IMAGE_CONTENT_GAIN_MAP != 0);
        }
        if let Some(gain_map) = gain_map {
            main_items.set(AVIF_ITEM_GAIN_MAP, gain_map);
        }

        if content & AVIF_IMAGE_CONTENT_COLOR != 0
            && content & AVIF_IMAGE_CONTENT_SAMPLE_TRANSFORMS != 0
        {
            if let Some(item) = self.data.meta.sample_transform_item() {
                self.read_sample_transform(item, &mut main_items, is_alpha_in_file)?;
            }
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
        for (category, item) in (0..).zip(main_items.0) {
            let Some(item) = item else {
                continue;
            };
            if is_alpha(category) {
                let alpha = &mut self.data.meta.items[item];
                if (alpha.width, alpha.height) == (0, 0) {
                    // The parser has checked this.
                    if self.settings.strict_flags & AVIF_STRICT_ALPHA_ISPE_REQUIRED != 0 {
                        return Err(AVIF_RESULT_INTERNAL_ERROR);
                    }
                    alpha.width = width;
                    alpha.height = height;
                }
            }
            self.push_tiles(category, item, is_alpha_in_file)?;
        }

        let DecoderData { meta, tiles, .. } = &*self.data;
        let info = self.shared.info();
        if meta.items[color].is_progressive {
            // There can be no tile if the caller has changed the content after the parser.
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
        image.set_premultiplied(main_items.is_premultiplied(
            meta,
            AVIF_ITEM_COLOR,
            AVIF_ITEM_ALPHA,
        ));
        if let Some(gain_map) = gain_map {
            let image = image.gain_map_image().ok_or(AVIF_RESULT_INTERNAL_ERROR)?;
            let item = &meta.items[gain_map];
            image.set_layout(item.width, item.height, image.depth);
            set_configuration(image, &item.properties)?;
        }
        Ok(ImagePlaces {
            color: Place::Item(color),
            alpha: alpha.map(Place::Item),
            gain_map: gain_map.map(Place::Item),
        })
    }

    /// Reads the grid of an item if it is one, and checks that the decoder knows the codec.
    fn read_grid(&mut self, category: avifItemCategory, item: usize) -> Result<(), avifResult> {
        let DecoderData { meta, tiles, .. } = &mut *self.data;
        if meta.items[item].is_grid() {
            let limits = &self.settings.limits;
            let content = meta.read_item(item, &mut self.input, 0, 0, &mut self.diag)?;
            let grid = boxes::image_grid(
                content,
                limits.size_limit,
                limits.dimension_limit,
                &mut self.diag.get(),
            )?;
            tiles.info(category).grid = Some(grid);
            if meta.items[item].inputs.len() != grid.cell_count() {
                return Err(AVIF_RESULT_INVALID_IMAGE_GRID);
            }
        }
        check_codec_type(meta, item)
    }

    /// Finds the alpha image of a color image. It is not always in the file, because the
    /// alpha images of the cells of a grid can make up another grid.
    fn find_alpha(
        &mut self,
        color: usize,
        color_category: avifItemCategory,
        alpha_category: avifItemCategory,
    ) -> Result<(Option<usize>, bool), avifResult> {
        let DecoderData { meta, tiles, .. } = &mut *self.data;
        let grid = tiles.info(color_category).grid;
        match meta.alpha_item(color, grid)? {
            None => Ok((None, false)),
            Some(AlphaItem::InFile(item)) => {
                self.read_grid(alpha_category, item)?;
                Ok((Some(item), true))
            }
            Some(AlphaItem::Synthetic(item)) => {
                tiles.info(alpha_category).grid = grid;
                check_codec_type(meta, item)?;
                Ok((Some(item), false))
            }
        }
    }

    /// Finds the gain map of the image, and stores its metadata.
    fn find_gain_map(&mut self, color: usize) -> Result<Option<usize>, avifResult> {
        let meta = &mut self.data.meta;
        let Item {
            id: color_id,
            width,
            height,
            ..
        } = meta.items[color];
        let found = meta.tone_mapped_item(color_id, &mut self.diag.get())?;
        let Some((tone_mapped, gain_map_id)) = found else {
            return Ok(None);
        };
        if !meta.is_preferred_alternative(meta.items[tone_mapped].id, color_id) {
            return Ok(None);
        }
        let content = meta.read_item(tone_mapped, &mut self.input, 0, 0, &mut self.diag)?;
        let mut metadata = match boxes::tone_mapped_image(content, &mut self.diag.get()) {
            Err(AVIF_RESULT_NOT_IMPLEMENTED) => return Ok(None),
            result => gain_map_metadata(&result?),
        };
        // SAFETY: the metadata and the diagnostics are valid.
        if unsafe { avifGainMapValidateMetadata(&metadata, self.diag.as_ptr()) } != AVIF_RESULT_OK {
            return Err(AVIF_RESULT_INVALID_TONE_MAPPED_IMAGE);
        }

        let gain_map = meta.find_or_create(gain_map_id)?;
        if !meta.items[gain_map].is_usable_image() {
            return Err(AVIF_RESULT_NOT_IMPLEMENTED);
        }
        match self.read_grid(AVIF_ITEM_GAIN_MAP, gain_map) {
            Err(AVIF_RESULT_NOT_IMPLEMENTED) => return Ok(None),
            result => result?,
        }

        let items = &self.data.meta.items;
        let properties = &items[tone_mapped].properties;
        let mut icc = Vec::new();
        read_profile(
            &mut self.input,
            properties,
            self.settings.ignore_icc,
            |profile| {
                icc = boxes::copy_bytes(profile)?;
                Ok(())
            },
        )?;
        let (signaling, result) = color_signaling(properties);
        result?;
        if let Some(signaling) = signaling {
            metadata.altColorPrimaries = signaling.primaries;
            metadata.altTransferCharacteristics = signaling.transfer;
            metadata.altMatrixCoefficients = signaling.matrix;
            metadata.altYUVRange = signaling.range;
        }
        if let Some(level) = properties.content_light_level() {
            metadata.altCLLI = *level;
        }
        if let Some(pixi) = properties.pixel_information() {
            metadata.altPlaneCount = pixi.plane_count.into();
            metadata.altDepth = pixi.depth.into();
        }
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

        let (signaling, result) = color_signaling(&items[gain_map].properties);
        result?;
        let mut image = None;
        if self.settings.has_content(AVIF_IMAGE_CONTENT_GAIN_MAP) {
            let mut empty = ImageBox::empty()?;
            if let Some(signaling) = signaling {
                empty.set_color(signaling);
            }
            image = Some(empty);
        }
        self.shared.image()?.set_gain_map(&metadata, &icc, image)?;
        Ok(Some(gain_map))
    }

    /// Reads a `sato` item, which computes the image from others.
    fn read_sample_transform(
        &mut self,
        item: usize,
        main_items: &mut MainItems,
        is_alpha_in_file: bool,
    ) -> Result<(), avifResult> {
        let inputs = self.find_transform_inputs(item, main_items, is_alpha_in_file)?;
        let meta = &mut self.data.meta;
        let content = meta.read_item(item, &mut self.input, 0, 0, &mut self.diag)?;
        let expression = boxes::sample_transform(content, inputs.len(), &mut self.diag.get())?;
        let depth = meta.check_sample_transform(item, &mut self.diag.get())?;
        self.data.sample_transform = Some(SampleTransform {
            inputs,
            expression,
            depth: depth.into(),
        });
        Ok(())
    }

    /// Finds the images that a `sato` item transforms, and their alpha images. They get
    /// categories of their own, unless they are the image itself. The result has the category
    /// of each input.
    fn find_transform_inputs(
        &mut self,
        transform: usize,
        main_items: &mut MainItems,
        is_alpha_in_file: bool,
    ) -> Result<Vec<avifItemCategory>, avifResult> {
        const MAX_EXTRA_INPUTS: u32 =
            AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA - AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR;
        const MAX_INPUTS: usize = 1 + MAX_EXTRA_INPUTS as usize;

        let &Item { id, ref inputs, .. } = &self.data.meta.items[transform];
        // Like in C, the count has 8 bits, so there can be more inputs than it says.
        let count = inputs.len() as u8;
        if count == 0 {
            self.diag
                .report(format_args!("Box[sato] item {id} has no input image items"));
            return Err(PARSE_FAILED);
        }
        if count > 32 {
            self.diag.report(format_args!(
                "Box[sato] too many input items, format allows up to 32, got {count}"
            ));
            return Err(PARSE_FAILED);
        }
        if usize::from(count) > MAX_INPUTS {
            return Err(AVIF_RESULT_NOT_IMPLEMENTED);
        }
        let mut categories = vec_with_capacity(MAX_INPUTS)?;
        categories.resize(MAX_INPUTS, AVIF_ITEM_COLOR);

        let color = main_items.get(AVIF_ITEM_COLOR);
        let is_premultiplied =
            main_items.is_premultiplied(&self.data.meta, AVIF_ITEM_COLOR, AVIF_ITEM_ALPHA);
        let mut extra_input_count = 0;
        // An alpha image that is not in the file becomes a new item.
        let mut input = 0;
        while let Some(item) = self.data.meta.items.get(input) {
            let index = input;
            input += 1;
            let input_id = item.id;
            let inputs = &self.data.meta.items[transform].inputs;
            let Some(position) = inputs.iter().position(|id| *id == input_id) else {
                continue;
            };
            if !item.is_usable_image() {
                self.diag.report(format_args!(
                    "Box[sato] input item {input_id} is not a supported image type"
                ));
                return Err(AVIF_RESULT_DECODE_SAMPLE_TRANSFORM_FAILED);
            }
            let input_category = categories
                .get_mut(position)
                .ok_or(AVIF_RESULT_INTERNAL_ERROR)?;
            if color == Some(index) {
                continue;
            }
            if main_items.0.contains(&Some(index)) || extra_input_count >= MAX_EXTRA_INPUTS {
                return Err(AVIF_RESULT_NOT_IMPLEMENTED);
            }
            let category = AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR + extra_input_count;
            let alpha_category = AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA + extra_input_count;
            extra_input_count += 1;
            *input_category = category;
            main_items.set(category, index);
            self.read_grid(category, index)?;
            if !self.settings.has_content(AVIF_IMAGE_CONTENT_ALPHA) {
                continue;
            }

            let DecoderData { meta, tiles, .. } = &mut *self.data;
            let grid = tiles.info(category).grid;
            let alpha = meta.alpha_item(index, grid)?;
            let (alpha, is_in_file) = match (alpha, main_items.get(AVIF_ITEM_ALPHA)) {
                (None, None) => continue,
                (Some(AlphaItem::InFile(alpha)), Some(_)) => (alpha, true),
                (Some(AlphaItem::Synthetic(alpha)), Some(_)) => (alpha, false),
                _ => return Err(AVIF_RESULT_NOT_IMPLEMENTED),
            };
            main_items.set(alpha_category, alpha);
            if is_in_file != is_alpha_in_file
                || main_items.is_premultiplied(meta, category, alpha_category) != is_premultiplied
            {
                return Err(AVIF_RESULT_NOT_IMPLEMENTED);
            }
            if is_in_file {
                self.read_grid(alpha_category, alpha)?;
            } else {
                tiles.info(alpha_category).grid = grid;
                check_codec_type(meta, alpha)?;
            }
        }
        categories.truncate(count.into());
        Ok(categories)
    }

    /// Makes the tiles of an image, if the caller wants it, and checks its properties.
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
        // The items of the other categories are only there if the decoder needs them.
        let needed_content = match category {
            AVIF_ITEM_COLOR => AVIF_IMAGE_CONTENT_COLOR,
            AVIF_ITEM_ALPHA => AVIF_IMAGE_CONTENT_ALPHA,
            _ => AVIF_IMAGE_CONTENT_NONE,
        };
        if needed_content != AVIF_IMAGE_CONTENT_NONE && !self.settings.has_content(needed_content) {
            return Ok(());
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

/// The item of each category, for example a grid.
#[derive(Default)]
struct MainItems([Option<usize>; AVIF_ITEM_CATEGORY_COUNT as usize]);

impl MainItems {
    fn get(&self, category: avifItemCategory) -> Option<usize> {
        self.0[category as usize]
    }

    fn set(&mut self, category: avifItemCategory, item: usize) {
        self.0[category as usize] = Some(item);
    }

    /// Whether the color values of an image are multiplied with those of its alpha image.
    fn is_premultiplied(
        &self,
        meta: &Meta,
        color: avifItemCategory,
        alpha: avifItemCategory,
    ) -> bool {
        let (Some(color), Some(alpha)) = (self.get(color), self.get(alpha)) else {
            return false;
        };
        let alpha_id = meta.items[alpha].id;
        meta.items[color].references.contains(b"prem", alpha_id)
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
    gain_map: Option<Place>,
}

/// The decoder cannot return alpha without color.
pub(crate) fn check_content(
    content: avifImageContentTypeFlags,
    diag: &mut SharedDiagnostics,
) -> Result<(), avifResult> {
    if content & AVIF_IMAGE_CONTENT_COLOR_AND_ALPHA == AVIF_IMAGE_CONTENT_ALPHA {
        diag.report("imageContentToDecode set to only alpha is not supported");
        return Err(AVIF_RESULT_NOT_IMPLEMENTED);
    }
    Ok(())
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

/// The message for a gain map that has other transforms than the color image.
fn gain_map_mismatch(color: &Transforms, gain_map: &Transforms) -> Option<&'static str> {
    if gain_map.pixel_aspect_ratio != color.pixel_aspect_ratio {
        Some(
            "Pixel aspect ratio property mismatch between input items of tone-mapping derived \
             image item",
        )
    } else if gain_map.clean_aperture != color.clean_aperture {
        Some(
            "Clean aperture property mismatch between input items of tone-mapping derived image \
             item",
        )
    } else if gain_map.rotation != color.rotation {
        Some("Rotation property mismatch between input items of tone-mapping derived image item")
    } else if gain_map.mirror != color.mirror {
        Some("Mirroring property mismatch between input items of tone-mapping derived image item")
    } else {
        None
    }
}

fn gain_map_metadata(parsed: &GainMapMetadata) -> avifGainMap {
    let channels = &parsed.channels;
    avifGainMap {
        useBaseColorSpace: parsed.use_base_color_space.into(),
        baseHdrHeadroom: parsed.base_hdr_headroom,
        alternateHdrHeadroom: parsed.alternate_hdr_headroom,
        gainMapMin: channels.each_ref().map(|channel| channel.min),
        gainMapMax: channels.each_ref().map(|channel| channel.max),
        gainMapGamma: channels.each_ref().map(|channel| channel.gamma),
        baseOffset: channels.each_ref().map(|channel| channel.base_offset),
        alternateOffset: channels.each_ref().map(|channel| channel.alternate_offset),
        ..gain_map_defaults()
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::read::{avifDecoderCreate, avifDecoderDestroy};

    /// The categories of the inputs of a sample transform with the IDs from 1 to `count`. The
    /// items with `ids` are images, and the first one is the image itself.
    fn transform_inputs(count: u32, ids: &[u32]) -> Result<Vec<avifItemCategory>, avifResult> {
        let mut data = Box::<DecoderData>::default();
        let mut transform = Item::new(1000);
        transform.inputs = (1..=count).collect();
        data.meta.items.push(transform);
        for &id in ids {
            let mut item = Item::new(id);
            item.item_type = *b"av01";
            item.size = 1;
            data.meta.items.push(item);
        }
        // SAFETY: the decoder is valid, and there is no other pointer to it.
        unsafe {
            let pointer = avifDecoderCreate();
            (*pointer).data = Box::into_raw(data);
            let mut decoder = Decoder::from_raw(pointer).unwrap();
            let mut main_items = MainItems::default();
            main_items.set(AVIF_ITEM_COLOR, 1);
            let result = decoder.find_transform_inputs(0, &mut main_items, false);
            avifDecoderDestroy(pointer);
            result
        }
    }

    #[test]
    fn a_sample_transform_has_at_most_three_inputs() {
        const INPUT_0: avifItemCategory = AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR;
        let categories = |list: &[avifItemCategory]| Ok(list.to_vec());
        assert_eq!(transform_inputs(1, &[1]), categories(&[AVIF_ITEM_COLOR]));
        assert_eq!(
            transform_inputs(3, &[1, 3, 2]),
            categories(&[AVIF_ITEM_COLOR, INPUT_0 + 1, INPUT_0])
        );
        let error = Err(AVIF_RESULT_NOT_IMPLEMENTED);
        assert_eq!(transform_inputs(4, &[1]), error);
        assert_eq!(transform_inputs(33, &[1]), Err(PARSE_FAILED));
        assert_eq!(transform_inputs(256, &[1]), Err(PARSE_FAILED));
        // As in C, the count wraps around, and only a fourth input is an error.
        assert_eq!(
            transform_inputs(257, &[1, 2]),
            categories(&[AVIF_ITEM_COLOR])
        );
        let error = Err(AVIF_RESULT_INTERNAL_ERROR);
        assert_eq!(transform_inputs(257, &[1, 2, 4]), error);
    }
}
