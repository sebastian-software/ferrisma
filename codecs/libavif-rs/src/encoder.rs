// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/write.c.
// The C entry points are in `write.rs`, and `finish.rs` makes the file.

//! The encoder: from images to the items of a file.
//!
//! The messages in the diagnostics are those of the C code. After an error, the encoder has
//! the results of the steps before it, like in C.

#![warn(nonstandard_style, unused, unsafe_op_in_unsafe_fn, clippy::all)]

use core::ffi::CStr;

use crate::avif::{avifCodecSpecificOptionsClear, avifCropRectFromCleanApertureBox};
use crate::boxes::Nclx;
use crate::cells::{padded, Cells, TransformInput};
use crate::codec::{can_encode, Codec, EncodeOutput, EncodedSamples, ImageSettings};
use crate::image::ImageBox;
use crate::input::SharedDiagnostics;
use crate::obu::parse_sequence_header;
use crate::payloads;
use crate::source::{GainMapView, ImageView};
use crate::tiles::{is_alpha, is_transform_input, Grid};
use crate::types::*;
use crate::utils::push;

/// The part of an encoder that C code does not see.
pub(crate) struct EncoderData {
    /// The item with the ID `n` is at the index `n - 1`.
    pub items: Vec<Item>,
    pub primary_item: Option<u32>,
    /// The items of which a reader shall show the first one that it supports
    pub alternatives: Vec<u32>,
    /// The highest ID of an item or a group
    pub last_id: u32,
    /// The durations of the images in timescales
    pub durations: Vec<u64>,
    /// The metadata of the first image. For a grid, this is the first cell.
    pub metadata: ImageBox,
    /// The metadata of the image to which a gain map leads
    pub alternate_metadata: ImageBox,
    pub gain_map_size: usize,
    has_alpha: bool,
    /// Whether the caller has promised that there is only one image
    is_single_image: bool,
    /// The settings of the last image
    last_settings: Option<Settings>,
}

/// An item of the file.
pub(crate) struct Item {
    pub id: u32,
    pub item_type: [u8; 4],
    pub name: &'static CStr,
    pub category: avifItemCategory,
    pub content: Content,
    /// Only for the type `grid`
    pub grid: Option<Grid>,
    /// Whether the item is only a part of another one
    pub is_hidden: bool,
    pub reference: Option<Reference>,
    /// The image that is computed from this one
    pub derived_image: Option<u32>,
}

pub(crate) enum Content {
    Image(CodedImage),
    /// Metadata, or how an image is derived from others
    Payload(Vec<u8>),
}

/// An image that a codec encodes.
pub(crate) struct CodedImage {
    pub codec: Codec,
    pub output: EncodeOutput,
    /// The index of the cell of a grid
    pub cell: usize,
    /// How many layers there are besides the first one
    pub extra_layer_count: u32,
}

#[derive(Clone, Copy)]
pub(crate) struct Reference {
    pub kind: [u8; 4],
    pub to_id: u32,
}

impl Item {
    pub fn coded_image(&self) -> Option<&CodedImage> {
        match &self.content {
            Content::Image(image) => Some(image),
            Content::Payload(_) => None,
        }
    }

    /// The samples of a coded image. Other items have none.
    pub fn samples(&self) -> EncodedSamples<'_> {
        let samples = self.coded_image().map(|image| image.output.samples());
        samples.unwrap_or_default()
    }

    /// What a decoder has to know about a coded image.
    pub fn configuration(&self) -> Result<Option<avifCodecConfigurationBox>, avifResult> {
        if self.coded_image().is_none() {
            return Ok(None);
        }
        let Some(sample) = self.samples().next() else {
            return Ok(Some(avifCodecConfigurationBox::default()));
        };
        let header = parse_sequence_header(sample.data, AVIF_CODEC_TYPE_AV1);
        let header = header.ok_or_else(|| encode_error(self.category))?;
        Ok(Some(header.av1C))
    }
}

impl EncoderData {
    pub fn new() -> Result<Self, avifResult> {
        Ok(Self {
            items: Vec::new(),
            primary_item: None,
            alternatives: Vec::new(),
            last_id: 0,
            durations: Vec::new(),
            metadata: ImageBox::empty()?,
            alternate_metadata: ImageBox::empty()?,
            gain_map_size: 0,
            has_alpha: false,
            is_single_image: false,
            last_settings: None,
        })
    }

    fn item(&mut self, id: u32) -> &mut Item {
        &mut self.items[id as usize - 1]
    }

    fn push_item(
        &mut self,
        item_type: &[u8; 4],
        name: &'static CStr,
        category: avifItemCategory,
        content: Content,
    ) -> Result<&mut Item, avifResult> {
        // The IDs of the items need 32 bits.
        let id = self
            .last_id
            .checked_add(1)
            .ok_or(AVIF_RESULT_INTERNAL_ERROR)?;
        let item = Item {
            id,
            item_type: *item_type,
            name,
            category,
            content,
            grid: None,
            is_hidden: false,
            reference: None,
            derived_image: None,
        };
        let item = push(&mut self.items, item)?;
        self.last_id = id;
        Ok(item)
    }

    /// Whether the codec shall make a keyframe of the next image with alpha, because it did
    /// so for the image with color.
    fn needs_alpha_keyframe(&self, color: &EncodeOutput, flags: avifAddImageFlags) -> bool {
        let frame_count = self.durations.len();
        if !self.has_alpha || flags & AVIF_ADD_IMAGE_FLAG_SINGLE != 0 || frame_count == 0 {
            return false;
        }
        let samples = color.samples();
        // With a delayed output, it is too late when the codec says what it did.
        samples.len() == frame_count + 1 && samples.last().is_some_and(|sample| sample.is_sync)
    }
}

/// The settings that C code makes in an [`avifEncoder`].
#[derive(Clone, Copy)]
struct Settings {
    fixed: FixedSettings,
    quality: i32,
    quality_alpha: i32,
    quality_gain_map: i32,
    quantizers: Quantizers,
    quantizers_alpha: Quantizers,
    tile_rows_log2: i32,
    tile_columns_log2: i32,
    scaling_mode: avifScalingMode,
}

/// The settings that are the same for all images.
#[derive(Clone, Copy, PartialEq)]
struct FixedSettings {
    codec_choice: avifCodecChoice,
    max_threads: i32,
    speed: i32,
    keyframe_interval: i32,
    timescale: u64,
    repetition_count: i32,
    extra_layer_count: u32,
    recipe: avifSampleTransformRecipe,
    width: u32,
    height: u32,
}

#[derive(Clone, Copy, PartialEq)]
struct Quantizers {
    min: i32,
    max: i32,
}

const LOSSLESS: Quantizers = Quantizers {
    min: AVIF_QUANTIZER_LOSSLESS,
    max: AVIF_QUANTIZER_LOSSLESS,
};
const ALL_QUANTIZERS: Quantizers = Quantizers {
    min: AVIF_QUANTIZER_BEST_QUALITY,
    max: AVIF_QUANTIZER_WORST_QUALITY,
};

impl FixedSettings {
    fn new(encoder: &avifEncoder) -> Self {
        Self {
            codec_choice: encoder.codecChoice,
            max_threads: encoder.maxThreads,
            speed: encoder.speed,
            keyframe_interval: encoder.keyframeInterval,
            timescale: encoder.timescale,
            repetition_count: encoder.repetitionCount,
            extra_layer_count: encoder.extraLayerCount,
            recipe: encoder.sampleTransformRecipe,
            width: encoder.width,
            height: encoder.height,
        }
    }

    /// Whether the caller has set the size of a layered image.
    fn has_size(&self) -> bool {
        self.width != 0 || self.height != 0
    }
}

impl Settings {
    /// The settings for an image with this size.
    fn new(encoder: &avifEncoder, (width, height): (u32, u32)) -> Self {
        let quantizers = Quantizers {
            min: encoder.minQuantizer,
            max: encoder.maxQuantizer,
        };
        let quantizers_alpha = Quantizers {
            min: encoder.minQuantizerAlpha,
            max: encoder.maxQuantizerAlpha,
        };
        let quality = resolve_quality(encoder.quality, quantizers);
        let quality_alpha = match encoder.qualityAlpha {
            AVIF_QUALITY_DEFAULT if quantizers_alpha == ALL_QUANTIZERS => quality,
            quality_alpha => resolve_quality(quality_alpha, quantizers_alpha),
        };
        let quality_gain_map = match encoder.qualityGainMap {
            AVIF_QUALITY_DEFAULT => quality,
            quality_gain_map => resolve_quality(quality_gain_map, ALL_QUANTIZERS),
        };
        let (tile_rows_log2, tile_columns_log2) = if encoder.autoTiling != 0 {
            tile_configuration(8, width, height)
        } else {
            (
                encoder.tileRowsLog2.clamp(0, 6),
                encoder.tileColsLog2.clamp(0, 6),
            )
        };
        Self {
            fixed: FixedSettings::new(encoder),
            quality,
            quality_alpha,
            quality_gain_map,
            quantizers,
            quantizers_alpha,
            tile_rows_log2,
            tile_columns_log2,
            scaling_mode: encoder.scalingMode,
        }
    }

    /// The bits for the settings that are different from those of the last image.
    fn changes(&self, last: Option<&Self>, has_codec_options: bool) -> avifEncoderChanges {
        let Some(last) = last else {
            return 0;
        };
        let changes = [
            (self.quality != last.quality, AVIF_ENCODER_CHANGE_QUALITY),
            (
                self.quality_alpha != last.quality_alpha,
                AVIF_ENCODER_CHANGE_QUALITY_ALPHA,
            ),
            (
                self.quantizers.min != last.quantizers.min,
                AVIF_ENCODER_CHANGE_MIN_QUANTIZER,
            ),
            (
                self.quantizers.max != last.quantizers.max,
                AVIF_ENCODER_CHANGE_MAX_QUANTIZER,
            ),
            (
                self.quantizers_alpha.min != last.quantizers_alpha.min,
                AVIF_ENCODER_CHANGE_MIN_QUANTIZER_ALPHA,
            ),
            (
                self.quantizers_alpha.max != last.quantizers_alpha.max,
                AVIF_ENCODER_CHANGE_MAX_QUANTIZER_ALPHA,
            ),
            (
                self.tile_rows_log2 != last.tile_rows_log2,
                AVIF_ENCODER_CHANGE_TILE_ROWS_LOG2,
            ),
            (
                self.tile_columns_log2 != last.tile_columns_log2,
                AVIF_ENCODER_CHANGE_TILE_COLS_LOG2,
            ),
            (
                self.scaling_mode != last.scaling_mode,
                AVIF_ENCODER_CHANGE_SCALING_MODE,
            ),
            (has_codec_options, AVIF_ENCODER_CHANGE_CODEC_SPECIFIC),
        ];
        let bits = changes.iter().filter(|(is_changed, _)| *is_changed);
        bits.fold(0, |bits, (_, bit)| bits | *bit as avifEncoderChanges)
    }

    fn quality_of(&self, category: avifItemCategory) -> i32 {
        match category {
            AVIF_ITEM_GAIN_MAP => self.quality_gain_map,
            category if is_alpha(category) => self.quality_alpha,
            _ => self.quality,
        }
    }

    fn quantizers_of(&mut self, category: avifItemCategory) -> &mut Quantizers {
        if is_alpha(category) {
            &mut self.quantizers_alpha
        } else {
            &mut self.quantizers
        }
    }
}

/// Older versions of libavif had only quantizers, so the default comes from them.
fn resolve_quality(quality: i32, quantizers: Quantizers) -> i32 {
    match quality {
        AVIF_QUALITY_DEFAULT => {
            let quantizer = (quantizers.min.wrapping_add(quantizers.max) / 2).clamp(0, 63);
            ((63 - quantizer) * 100 + 31) / 63
        }
        quality => quality.clamp(0, 100),
    }
}

/// The base 2 logarithms of the number of rows and columns of AV1 tiles, with at most one
/// tile per thread.
///
/// More tiles are faster but compress worse, because prediction stops at their edges. So
/// tiles are not small, and their shape is close to a square.
pub(crate) fn tile_configuration(threads: i32, width: u32, height: u32) -> (i32, i32) {
    const MIN_TILE_AREA: u64 = 512 * 512;
    const MAX_TILES: u64 = 32;

    if threads <= 1 || width == 0 || height == 0 {
        return (0, 0);
    }
    let area = u64::from(width) * u64::from(height);
    let tiles = area
        .div_ceil(MIN_TILE_AREA)
        .min(MAX_TILES)
        .min(threads as u64);
    let tiles_log2 = tiles.ilog2();
    let (long, short) = (width.max(height), width.min(height));
    let short_log2 = tiles_log2.saturating_sub((long / short).ilog2()) / 2;
    let long_log2 = tiles_log2 - short_log2;
    if width >= height {
        (short_log2 as i32, long_log2 as i32)
    } else {
        (long_log2 as i32, short_log2 as i32)
    }
}

/// The error for an item that a codec cannot encode.
pub(crate) fn encode_error(category: avifItemCategory) -> avifResult {
    match category {
        AVIF_ITEM_GAIN_MAP => AVIF_RESULT_ENCODE_GAIN_MAP_FAILED,
        AVIF_ITEM_SAMPLE_TRANSFORM => AVIF_RESULT_ENCODE_SAMPLE_TRANSFORM_FAILED,
        category if is_transform_input(category) => AVIF_RESULT_ENCODE_SAMPLE_TRANSFORM_FAILED,
        category if is_alpha(category) => AVIF_RESULT_ENCODE_ALPHA_FAILED,
        _ => AVIF_RESULT_ENCODE_COLOR_FAILED,
    }
}

/// The structure of the C API. The codec can also access it, so there is no reference to its
/// settings while a function of the codec runs.
struct Shared(*mut avifEncoder);

impl Shared {
    fn settings(&self, size: (u32, u32)) -> Settings {
        // SAFETY: `Encoder::from_raw` guarantees it.
        Settings::new(unsafe { &*self.0 }, size)
    }

    fn set_quantizers(&mut self, category: avifItemCategory, quantizers: Quantizers) {
        // SAFETY: `Encoder::from_raw` guarantees it.
        unsafe {
            if is_alpha(category) {
                (*self.0).minQuantizerAlpha = quantizers.min;
                (*self.0).maxQuantizerAlpha = quantizers.max;
            } else {
                (*self.0).minQuantizer = quantizers.min;
                (*self.0).maxQuantizer = quantizers.max;
            }
        }
    }

    fn codec_options(&self) -> *mut avifCodecSpecificOptions {
        // SAFETY: `Encoder::from_raw` guarantees it.
        unsafe { (*self.0).csOptions }
    }

    fn has_codec_options(&self) -> bool {
        // SAFETY: the options belong to the encoder.
        unsafe { (*self.codec_options()).count != 0 }
    }

    fn clear_codec_options(&mut self) {
        // SAFETY: the options belong to the encoder.
        unsafe { avifCodecSpecificOptionsClear(self.codec_options()) };
    }
}

/// An encoder while it gets an image.
pub(crate) struct Encoder<'a> {
    shared: Shared,
    settings: Settings,
    data: &'a mut EncoderData,
    diag: SharedDiagnostics,
}

impl<'a> Encoder<'a> {
    /// `size` is that of the first cell of the image.
    ///
    /// # Safety
    ///
    /// `encoder` must come from `avifEncoderCreate`. During `'a`, only the result may access
    /// it.
    pub unsafe fn from_raw(encoder: *mut avifEncoder, size: (u32, u32)) -> Self {
        let shared = Shared(encoder);
        // SAFETY: the caller guarantees it, and `avifEncoderCreate` made the data.
        unsafe {
            Self {
                settings: shared.settings(size),
                shared,
                data: &mut *(*encoder).data,
                diag: SharedDiagnostics::new(&raw mut (*encoder).diag),
            }
        }
    }

    /// Encodes an image. It is the first one, the next one of a sequence, or the next layer.
    pub fn add_image(
        &mut self,
        cells: &Cells,
        duration: u64,
        flags: avifAddImageFlags,
    ) -> Result<(), avifResult> {
        let (gain_maps, changes) = self.prepare(cells, flags)?;
        self.encode(cells, gain_maps.as_ref(), flags, changes)?;
        push(&mut self.data.durations, duration.max(1))?;
        self.shared.clear_codec_options();
        Ok(())
    }

    /// Checks an image, and creates the items for the first one. Returns the gain maps and
    /// what is different from the settings of the last image.
    fn prepare<'b>(
        &mut self,
        cells: &Cells<'b>,
        flags: avifAddImageFlags,
    ) -> Result<(Option<Cells<'b>>, avifEncoderChanges), avifResult> {
        let fixed = self.settings.fixed;
        if !can_encode(fixed.codec_choice) {
            return Err(AVIF_RESULT_NO_CODEC_AVAILABLE);
        }
        if fixed.extra_layer_count >= AVIF_MAX_AV1_LAYER_COUNT as u32 {
            self.diag.report(format_args!(
                "extraLayerCount [{}] must be less than {AVIF_MAX_AV1_LAYER_COUNT}",
                fixed.extra_layer_count
            ));
            return Err(AVIF_RESULT_INVALID_ARGUMENT);
        }
        let gain_maps = self.check_cells(cells)?;

        if self.data.is_single_image {
            return Err(AVIF_RESULT_ENCODE_COLOR_FAILED);
        }
        let is_first = self.data.items.is_empty();
        if flags & AVIF_ADD_IMAGE_FLAG_SINGLE != 0 {
            self.data.is_single_image = true;
            if fixed.extra_layer_count > 0 || !is_first {
                return Err(AVIF_RESULT_INVALID_ARGUMENT);
            }
        }

        let last = self.data.last_settings.as_ref();
        if last.is_some_and(|last| last.fixed != fixed) {
            return Err(AVIF_RESULT_CANNOT_CHANGE_SETTING);
        }
        let changes = self.settings.changes(last, self.shared.has_codec_options());
        self.data.last_settings = Some(self.settings);

        if is_first {
            self.create_items(cells, gain_maps.as_ref(), flags)?;
        } else {
            self.check_next_image(cells, gain_maps.is_some())?;
        }
        if self.data.durations.len() == 1 {
            // It becomes a sequence, whose size has 16 bits in the file. An AV1 image can have
            // the size 65536.
            let (width, height) = self.data.metadata.view().size();
            if width > 65535 || height > 65535 {
                return Err(AVIF_RESULT_INVALID_ARGUMENT);
            }
        }

        Ok((gain_maps, changes))
    }

    /// Encodes the parts of an image for all items.
    fn encode(
        &mut self,
        cells: &Cells,
        gain_maps: Option<&Cells>,
        mut flags: avifAddImageFlags,
        mut changes: avifEncoderChanges,
    ) -> Result<(), avifResult> {
        for index in 0..self.data.items.len() {
            self.encode_item(index, cells, gain_maps, flags, &mut changes)?;
            let output = self.data.items[index].coded_image();
            let output = output.filter(|_| index == 0).map(|image| &image.output);
            if output.is_some_and(|output| self.data.needs_alpha_keyframe(output, flags)) {
                flags |= AVIF_ADD_IMAGE_FLAG_FORCE_KEYFRAME;
            }
        }
        Ok(())
    }

    /// Checks an image, and returns its gain maps.
    fn check_cells<'b>(&mut self, cells: &Cells<'b>) -> Result<Option<Cells<'b>>, avifResult> {
        let first = cells.first();
        let has_recipe = self.settings.fixed.recipe != AVIF_SAMPLE_TRANSFORM_NONE;
        if !matches!(first.depth, 8 | 10 | 12) && !(first.depth == 16 && has_recipe) {
            return Err(AVIF_RESULT_UNSUPPORTED_DEPTH);
        }
        if first.yuvFormat == AVIF_PIXEL_FORMAT_NONE {
            return Err(AVIF_RESULT_NO_YUV_FORMAT_SELECTED);
        }
        let is_empty = |image: ImageView| image.width == 0 || image.height == 0;
        if is_empty(first) || is_empty(cells.last()) {
            return Err(AVIF_RESULT_NO_CONTENT);
        }
        self.check_size(cells)?;
        cells.validate(&mut self.diag)?;

        let gain_maps = cells.gain_maps(&mut self.diag)?;
        if let Some(gain_maps) = &gain_maps {
            let first = gain_maps.first();
            // The sample transforms for more bits do not support gain maps.
            if !matches!(first.depth, 8 | 10 | 12) {
                return Err(AVIF_RESULT_UNSUPPORTED_DEPTH);
            }
            if first.yuvFormat == AVIF_PIXEL_FORMAT_NONE {
                return Err(AVIF_RESULT_NO_YUV_FORMAT_SELECTED);
            }
            gain_maps.validate(&mut self.diag)?;
            if first.colorPrimaries != AVIF_COLOR_PRIMARIES_UNSPECIFIED
                || first.transferCharacteristics != AVIF_TRANSFER_CHARACTERISTICS_UNSPECIFIED
            {
                self.diag.report(
                    "the gain map image must have colorPrimaries = 2 and \
                     transferCharacteristics = 2",
                );
                return Err(AVIF_RESULT_INVALID_ARGUMENT);
            }
        }
        Ok(gain_maps)
    }

    /// Checks the size of an image.
    ///
    /// Only the layers of an image can have different sizes, and there are two ways to make
    /// them: either the codec scales large images, or the caller sets the size of the last
    /// layer and gives smaller images before it. An encoder can use only one of them.
    fn check_size(&mut self, cells: &Cells) -> Result<(), avifResult> {
        const INVALID: avifResult = AVIF_RESULT_INVALID_ARGUMENT;
        const INCOMPATIBLE: avifResult = AVIF_RESULT_INCOMPATIBLE_IMAGE;
        const NOT_IMPLEMENTED: avifResult = AVIF_RESULT_NOT_IMPLEMENTED;

        let Self {
            settings:
                Settings {
                    fixed,
                    scaling_mode,
                    ..
                },
            data,
            diag,
            ..
        } = self;
        let avifScalingMode {
            horizontal,
            vertical,
        } = *scaling_mode;
        let is_scaled = horizontal.n != horizontal.d || vertical.n != vertical.d;
        let first = cells.first();
        let is_first = data.items.is_empty();
        // The AV1 Image File Format Specification v1.2.0, Section 2.2.2 requires that the size
        // of the last layer is that in the `ispe` box.
        let is_last_layer = data.durations.len() == fixed.extra_layer_count as usize;
        let (width, height) = (fixed.width, fixed.height);

        if !fixed.has_size() {
            if is_first {
                return Ok(());
            }
            if first.size() != data.metadata.view().size() {
                diag.report(
                    "All images must have the same width/height unless avifEncoder.width/height \
                     is set",
                );
                return Err(INVALID);
            }
            if is_last_layer && is_scaled {
                diag.report(format_args!(
                    "The last layer must not be scaled, but got scalingMode=({}/{}, {}/{})",
                    horizontal.n, horizontal.d, vertical.n, vertical.d
                ));
                return Err(INVALID);
            }
            return Ok(());
        }

        if width == 0 || height == 0 {
            diag.report(
                "avifEncoder.width and avifEncoder.height must either both be zero or both be \
                 nonzero",
            );
            return Err(INVALID);
        }
        if cells.is_grid() {
            diag.report("avifEncoder.width/height cannot be set with grid images");
            return Err(NOT_IMPLEMENTED);
        }
        if is_scaled {
            diag.report(
                "avifEncoder.width/height cannot be set together with encoder->scalingMode",
            );
            return Err(INVALID);
        }
        if fixed.recipe != AVIF_SAMPLE_TRANSFORM_NONE {
            diag.report("avifEncoder.width/height cannot be set with sample transforms");
            return Err(NOT_IMPLEMENTED);
        }
        if first.gain_map_image().is_some() {
            diag.report("avifEncoder.width/height cannot be set with gain maps");
            return Err(NOT_IMPLEMENTED);
        }
        if fixed.extra_layer_count == 0 {
            diag.report(
                "avifEncoder.width/height can only be set for layered images (extraLayerCount > 0)",
            );
            return Err(INVALID);
        }
        // Codecs do not support that a layer is larger than the next one.
        if width < first.width || height < first.height {
            diag.report(format_args!(
                "avifEncoder.width/height {width}x{height} must be at least the coded image size \
                 {}x{}",
                first.width, first.height
            ));
            return Err(INCOMPATIBLE);
        }
        if is_last_layer && (width, height) != first.size() {
            diag.report(format_args!(
                "avifEncoder.width/height {width}x{height} must exactly match the coded size \
                 {}x{} of the last layer",
                first.width, first.height
            ));
            return Err(INCOMPATIBLE);
        }
        if let Some(clean_aperture) = first.transforms().clean_aperture {
            let mut rect = avifCropRect {
                x: 0,
                y: 0,
                width: 0,
                height: 0,
            };
            // SAFETY: the pointers are valid.
            let is_valid = unsafe {
                avifCropRectFromCleanApertureBox(
                    &mut rect,
                    &clean_aperture,
                    width,
                    height,
                    diag.as_ptr(),
                )
            };
            if is_valid == AVIF_FALSE {
                return Err(INVALID);
            }
        }
        if !is_first && first.transforms() != data.metadata.view().transforms() {
            diag.report(
                "When avifEncoder.width/height is set, 'pasp', 'clap', 'irot' and 'imir' must \
                 match across layers",
            );
            return Err(INCOMPATIBLE);
        }
        Ok(())
    }

    /// Checks an image after the first one.
    fn check_next_image(&mut self, cells: &Cells, has_gain_map: bool) -> Result<(), avifResult> {
        if has_gain_map {
            self.diag
                .report("gain maps are not supported for image sequences or layered images");
            return Err(AVIF_RESULT_NOT_IMPLEMENTED);
        }
        // The file has only one place for these properties. If the first image had alpha, even
        // without transparent samples, all others must have it too.
        let image = cells.first();
        let first = self.data.metadata.view();
        if image.depth != first.depth
            || image.yuvFormat != first.yuvFormat
            || image.yuvChromaSamplePosition != first.yuvChromaSamplePosition
            || image.color() != first.color()
            || image.alphaPremultiplied != first.alphaPremultiplied
            || self.data.has_alpha && !image.has_alpha()
        {
            return Err(AVIF_RESULT_INCOMPATIBLE_IMAGE);
        }
        // The C code reads after the end of the array here.
        let mut images = self.data.items.iter().filter_map(Item::coded_image);
        if images.any(|image| image.cell >= cells.images().len()) {
            return Err(AVIF_RESULT_INVALID_IMAGE_GRID);
        }
        Ok(())
    }

    /// Creates all items for the first image.
    fn create_items(
        &mut self,
        cells: &Cells,
        gain_maps: Option<&Cells>,
        flags: avifAddImageFlags,
    ) -> Result<(), avifResult> {
        let fixed = self.settings.fixed;
        let first = cells.first();
        let grid = cells.grid();
        let EncoderData {
            metadata,
            alternate_metadata,
            ..
        } = self.data;
        metadata.copy_metadata(first)?;
        if fixed.has_size() {
            metadata.set_layout(fixed.width, fixed.height, first.depth);
        }
        if let Some(gain_map) = metadata.view().gain_map().filter(|_| gain_maps.is_some()) {
            set_alternate_metadata(alternate_metadata, metadata.view(), gain_map, &grid)?;
        }

        let color = self.add_image_items(&grid, AVIF_ITEM_COLOR)?;
        self.data.primary_item = Some(color);
        self.data.has_alpha = first.has_alpha();
        if self.data.has_alpha && flags & AVIF_ADD_IMAGE_FLAG_SINGLE != 0 {
            // Without an alpha plane in the file, the image is opaque too. In a sequence, a
            // later image could have transparent samples.
            self.data.has_alpha = cells.images().iter().any(|image| !image.is_opaque());
        }
        if self.data.has_alpha {
            self.add_alpha_items(&grid, AVIF_ITEM_ALPHA, color)?;
        }

        if let (Some(gain_maps), Some(gain_map)) = (gain_maps, first.gain_map()) {
            let payload = payloads::tone_mapped_image(gain_map, &mut self.diag)?;
            // The item stands for an image with color, so it has that category.
            let content = Content::Payload(payload);
            let item = self
                .data
                .push_item(b"tmap", c"GMap", AVIF_ITEM_COLOR, content)?;
            let tone_mapped = item.id;
            self.add_derived_image(tone_mapped, color)?;
            let gain_map = self.add_image_items(&gain_maps.grid(), AVIF_ITEM_GAIN_MAP)?;
            self.set_second_input(tone_mapped, gain_map);
        }

        match fixed.recipe {
            AVIF_SAMPLE_TRANSFORM_NONE => {}
            AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_8B_8B
            | AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_4B
            | AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_8B_OVERLAP_4B
                if first.depth == 16 && first.gain_map().is_none() =>
            {
                self.add_sample_transform(&grid, color)?;
            }
            // Other depths are not supported. Together with a gain map, there would have to be
            // two groups of alternatives.
            _ => return Err(AVIF_RESULT_NOT_IMPLEMENTED),
        }

        let mut push_metadata = |item_type, name, payload| -> Result<(), avifResult> {
            let content = Content::Payload(payload);
            let item = self
                .data
                .push_item(item_type, name, AVIF_ITEM_COLOR, content)?;
            item.reference = Some(Reference {
                kind: *b"cdsc",
                to_id: color,
            });
            Ok(())
        };
        if !first.exif().is_empty() {
            push_metadata(b"Exif", c"Exif", payloads::exif(first.exif())?)?;
        }
        if !first.xmp().is_empty() {
            push_metadata(b"mime", c"XMP", crate::boxes::copy_bytes(first.xmp())?)?;
        }
        Ok(())
    }

    /// Adds the item of an image. If there is more than one cell, this is a grid, and the cells
    /// have their own items.
    fn add_image_items(
        &mut self,
        grid: &Grid,
        category: avifItemCategory,
    ) -> Result<u32, avifResult> {
        let name = match category {
            category if is_alpha(category) => c"Alpha",
            AVIF_ITEM_GAIN_MAP => c"GMap",
            category if is_transform_input(category) => c"SampleTransform",
            _ => c"Color",
        };
        let FixedSettings {
            codec_choice,
            extra_layer_count,
            ..
        } = self.settings.fixed;
        let mut grid_id = None;
        if grid.cell_count() > 1 {
            let content = Content::Payload(payloads::image_grid(grid)?);
            let item = self.data.push_item(b"grid", name, category, content)?;
            item.grid = Some(*grid);
            grid_id = Some(item.id);
        }
        for cell in 0..grid.cell_count() {
            let options = self.shared.codec_options();
            let content = Content::Image(CodedImage {
                // SAFETY: the encoder destroys its items before the options.
                codec: unsafe { Codec::for_encoding(codec_choice, options, &mut self.diag)? },
                output: EncodeOutput::new()?,
                cell,
                extra_layer_count,
            });
            let item = self.data.push_item(b"av01", name, category, content)?;
            item.derived_image = grid_id;
            item.is_hidden = grid_id.is_some();
        }
        Ok(grid_id.unwrap_or(self.data.last_id))
    }

    /// Adds the items with the alpha of the image `color`.
    fn add_alpha_items(
        &mut self,
        grid: &Grid,
        category: avifItemCategory,
        color: u32,
    ) -> Result<(), avifResult> {
        let alpha = self.add_image_items(grid, category)?;
        self.data.item(alpha).reference = Some(Reference {
            kind: *b"auxl",
            to_id: color,
        });
        if self.data.metadata.alphaPremultiplied != 0 {
            self.data.item(color).reference = Some(Reference {
                kind: *b"prem",
                to_id: alpha,
            });
        }
        Ok(())
    }

    /// Makes `derived` an alternative to its first input.
    fn add_derived_image(&mut self, derived: u32, input: u32) -> Result<(), avifResult> {
        push(&mut self.data.alternatives, derived)?;
        push(&mut self.data.alternatives, input)?;
        self.data.item(input).derived_image = Some(derived);
        Ok(())
    }

    /// The order of the inputs in the file is that of their IDs.
    fn set_second_input(&mut self, derived: u32, input: u32) {
        let input = self.data.item(input);
        input.derived_image = Some(derived);
        input.is_hidden = true;
    }

    /// Adds an image that is computed from two others, of which the first one is the primary
    /// item. So decoders without support for it can show that one. The alpha has no such item.
    fn add_sample_transform(&mut self, grid: &Grid, color: u32) -> Result<(), avifResult> {
        let recipe = self.settings.fixed.recipe;
        let content = Content::Payload(payloads::sample_transform(recipe)?);
        let category = AVIF_ITEM_SAMPLE_TRANSFORM;
        let item = self
            .data
            .push_item(b"sato", c"SampleTransform", category, content)?;
        let transform = item.id;
        self.add_derived_image(transform, color)?;
        let second = self.add_image_items(grid, AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR)?;
        self.set_second_input(transform, second);
        if self.data.has_alpha {
            self.add_alpha_items(grid, AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA, second)?;
        }
        Ok(())
    }

    /// Encodes the part of an image that belongs to an item. `changes` stays for the next item.
    fn encode_item(
        &mut self,
        index: usize,
        cells: &Cells,
        gain_maps: Option<&Cells>,
        flags: avifAddImageFlags,
        changes: &mut avifEncoderChanges,
    ) -> Result<(), avifResult> {
        let item = &self.data.items[index];
        let Some(coded) = item.coded_image() else {
            return Ok(());
        };
        let (category, cell) = (item.category, coded.cell);
        let cells = match category {
            AVIF_ITEM_GAIN_MAP => gain_maps.ok_or(AVIF_RESULT_INTERNAL_ERROR)?,
            _ => cells,
        };
        let mut image = cells.images()[cell];
        let fixed = self.settings.fixed;
        let mut quality = self.settings.quality_of(category);

        // All cells need the same size, so those at the right and the bottom get more samples.
        let first = cells.first();
        let larger;
        if image.size() != first.size() {
            larger = padded(image, first.width, first.height)?;
            image = larger.view();
        }

        let mut new_quantizers = None;
        let transformed;
        if fixed.recipe != AVIF_SAMPLE_TRANSFORM_NONE {
            if matches!(category, AVIF_ITEM_COLOR | AVIF_ITEM_ALPHA)
                && matches!(
                    fixed.recipe,
                    AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_8B_8B
                        | AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_4B
                )
            {
                // The lower bits of a sample have no use if the upper bits are not exact.
                quality = AVIF_QUALITY_LOSSLESS;
                new_quantizers = Some(LOSSLESS);
            }
            let input = TransformInput {
                recipe: fixed.recipe,
                category,
                planes: if is_alpha(category) {
                    AVIF_PLANES_A
                } else {
                    AVIF_PLANES_YUV
                },
                is_lossless: quality == AVIF_QUALITY_LOSSLESS,
            };
            let items = &self.data.items;
            let encoded_base = || {
                let base = items
                    .iter()
                    .filter(|item| item.category == input.category_of_base())
                    .filter_map(Item::coded_image)
                    .find(|image| image.cell == cell);
                Ok(&base.ok_or(AVIF_RESULT_INTERNAL_ERROR)?.output)
            };
            transformed = input.image(image, encoded_base, fixed.max_threads, &mut self.diag)?;
            image = transformed.view();
        }

        // The codec reads the quantizers from the C structure.
        let old_quantizers = *self.settings.quantizers_of(category);
        if let Some(new_quantizers) = new_quantizers {
            *self.settings.quantizers_of(category) = new_quantizers;
            self.shared.set_quantizers(category, new_quantizers);
            *changes = self.settings.changes(
                self.data.last_settings.as_ref(),
                self.shared.has_codec_options(),
            );
        }
        let settings = ImageSettings {
            is_alpha: is_alpha(category),
            tile_rows_log2: self.settings.tile_rows_log2,
            tile_columns_log2: self.settings.tile_columns_log2,
            quality,
            changes: *changes,
            disable_lagged_output: self.data.has_alpha,
            flags,
        };
        let Content::Image(coded) = &mut self.data.items[index].content else {
            return Err(AVIF_RESULT_INTERNAL_ERROR);
        };
        // SAFETY: `from_raw` guarantees that the encoder is valid, and there is no reference to
        // its fields. `add_image_items` made the codec.
        let result = unsafe {
            coded.codec.encode(
                self.shared.0,
                image,
                &settings,
                &mut self.diag,
                &mut coded.output,
            )
        };
        if new_quantizers.is_some_and(|new| new != old_quantizers) {
            self.data.last_settings = Some(self.settings);
            *self.settings.quantizers_of(category) = old_quantizers;
            self.shared.set_quantizers(category, old_quantizers);
        }
        result.map_err(|error| match error {
            AVIF_RESULT_UNKNOWN_ERROR => encode_error(category),
            error => error,
        })
    }
}

/// Fills the metadata of the image to which the gain map of `image` leads.
fn set_alternate_metadata(
    target: &mut ImageBox,
    image: ImageView,
    gain_map: GainMapView,
    grid: &Grid,
) -> Result<(), avifResult> {
    let depth = match gain_map.altDepth {
        0 => gain_map
            .image()
            .map_or(image.depth, |map| map.depth.max(image.depth)),
        depth => depth,
    };
    target.set_layout(grid.width, grid.height, depth);
    target.set_format(match gain_map.altPlaneCount {
        1 => AVIF_PIXEL_FORMAT_YUV400,
        _ => AVIF_PIXEL_FORMAT_YUV444,
    });
    target.set_color(&Nclx {
        primaries: gain_map.altColorPrimaries,
        transfer: gain_map.altTransferCharacteristics,
        matrix: gain_map.altMatrixCoefficients,
        range: gain_map.altYUVRange,
    });
    target.set_content_light_level(gain_map.altCLLI);
    target.set_icc(gain_map.alternate_icc())
}

#[cfg(test)]
mod tests {
    use core::{mem, slice};

    use super::*;
    use crate::avif::{avifImageAddOpaqueProperty, avifImageAddUUIDProperty, avifImagePlane};
    use crate::image::{gain_map_defaults, Transforms};
    use crate::rawdata::avifRWDataFree;
    use crate::read::{
        avifDecoderCreate, avifDecoderDestroy, avifDecoderNthImageMaxExtent,
        avifDecoderNthImageTiming, avifDecoderParse, avifDecoderSetIOMemory,
    };
    use crate::write::*;

    const SIZE: u32 = 64;

    /// The sequence header for an image with 8 bits and 4:2:0.
    const SEQUENCE_HEADER: [u8; 10] = [0x12, 0, 0x0a, 6, 0x18, 0x15, 0x7f, 0xfd, 0xb1, 8];

    /// The settings that a sample of [`encode`] has after the header.
    #[derive(Debug, PartialEq)]
    struct Sample {
        /// The luma or alpha sample at the top left
        first: u8,
        /// The one at the bottom right
        last: u8,
        width: u8,
        height: u8,
        quality: u8,
        max_quantizer: u8,
        tile_columns_log2: u8,
        /// Makes the sample larger, like an image with more details
        padding: usize,
    }

    impl Sample {
        const SIZE: usize = SEQUENCE_HEADER.len() + 7;

        fn new(bytes: &[u8]) -> Self {
            assert!(bytes.starts_with(&SEQUENCE_HEADER));
            let (settings, padding) = bytes[SEQUENCE_HEADER.len()..].split_at(7);
            Self {
                first: settings[0],
                last: settings[1],
                width: settings[2],
                height: settings[3],
                quality: settings[4],
                max_quantizer: settings[5],
                tile_columns_log2: settings[6],
                padding: padding.len(),
            }
        }
    }

    /// Stores some samples and settings instead of the image. Like a real codec, it uses the
    /// encoder and the image through their pointers. An image with the value 13 is an error.
    unsafe extern "C" fn encode(
        codec: *mut avifCodec,
        encoder: *mut avifEncoder,
        image: *const avifImage,
        is_alpha: avifBool,
        _: i32,
        tile_columns_log2: i32,
        quality: i32,
        _: avifEncoderChanges,
        _: avifBool,
        flags: avifAddImageFlags,
        output: *mut avifCodecEncodeOutput,
    ) -> avifResult {
        // SAFETY: `Codec::encode` passes valid pointers.
        unsafe {
            let (width, height) = ((*image).width as usize, (*image).height as usize);
            let (channel, row_bytes, quantizer) = if is_alpha != AVIF_FALSE {
                let row_bytes = (*image).alphaRowBytes;
                (AVIF_CHAN_A, row_bytes, (*encoder).maxQuantizerAlpha)
            } else {
                let row_bytes = (*image).yuvRowBytes[0];
                (AVIF_CHAN_Y, row_bytes, (*encoder).maxQuantizer)
            };
            let plane = avifImagePlane(image, channel as i32);
            let last = plane.add((height - 1) * row_bytes as usize + width - 1);
            if *plane == 13 {
                (*(*codec).diag).error[0] = b'!' as _;
                return AVIF_RESULT_UNKNOWN_ERROR;
            }
            let mut data = SEQUENCE_HEADER.to_vec();
            data.extend([*plane, *last, width as u8, height as u8]);
            data.extend([quality as u8, quantizer as u8, tile_columns_log2 as u8]);
            data.resize(data.len() + (*encoder).speed.max(0) as usize, 0);
            let is_sync =
                (*output).samples.count == 0 || flags & AVIF_ADD_IMAGE_FLAG_FORCE_KEYFRAME != 0;
            avifCodecEncodeOutputAddSample(output, data.as_ptr(), data.len(), is_sync.into())
        }
    }

    unsafe extern "C" fn finish(_: *mut avifCodec, _: *mut avifCodecEncodeOutput) -> avifBool {
        AVIF_TRUE
    }

    /// An encoder with the codec [`encode`].
    struct TestEncoder(*mut avifEncoder);

    impl TestEncoder {
        fn new() -> Self {
            // SAFETY: the function has no precondition.
            let encoder = Self(unsafe { avifEncoderCreate() });
            // The current time is not available under Miri.
            encoder.settings().creationTime = 1;
            encoder.settings().modificationTime = 2;
            encoder.settings().timescale = 30;
            encoder
        }

        #[allow(clippy::mut_from_ref)]
        fn settings(&self) -> &mut avifEncoder {
            // SAFETY: the tests do not keep the reference.
            unsafe { &mut *self.0 }
        }

        fn add_cells(
            &self,
            (columns, rows): (u32, u32),
            images: &[&ImageBox],
            duration: u64,
            flags: avifAddImageFlags,
        ) -> Result<(), avifResult> {
            let views: Vec<_> = images.iter().map(|image| image.view()).collect();
            let cells = Cells::new(columns, rows, &views)?;
            // SAFETY: there is no other pointer to the encoder in use.
            let mut encoder = unsafe { Encoder::from_raw(self.0, cells.first().size()) };
            // These are the steps of `add_image`, but with another codec.
            let (gain_maps, changes) = encoder.prepare(&cells, flags)?;
            for item in &mut encoder.data.items {
                if let Content::Image(image) = &mut item.content {
                    image.codec.set_encoder(encode, finish);
                }
            }
            encoder.encode(&cells, gain_maps.as_ref(), flags, changes)?;
            encoder.data.durations.push(duration);
            Ok(())
        }

        fn add(&self, image: &ImageBox) -> Result<(), avifResult> {
            self.add_cells((1, 1), &[image], 1, AVIF_ADD_IMAGE_FLAG_NONE)
        }

        fn finish(&self) -> Result<File, avifResult> {
            let mut output = avifRWData {
                data: core::ptr::null_mut(),
                size: 0,
            };
            // SAFETY: the pointers are valid, and nothing else uses the output.
            unsafe {
                let result = avifEncoderFinish(self.0, &mut output);
                let bytes = output.as_slice().to_vec();
                avifRWDataFree(&mut output);
                crate::c_api::check(result).map(|()| File::new(bytes))
            }
        }

        fn message(&self) -> String {
            let error = &self.settings().diag.error;
            let bytes = error.iter().map(|byte| *byte as u8);
            let bytes: Vec<_> = bytes.take_while(|byte| *byte != 0).collect();
            String::from_utf8(bytes).unwrap()
        }
    }

    impl Drop for TestEncoder {
        fn drop(&mut self) {
            // SAFETY: the encoder belongs to `self`.
            unsafe { avifEncoderDestroy(self.0) };
        }
    }

    /// A file and the decoder that has read it.
    struct File {
        bytes: Vec<u8>,
        decoder: *mut avifDecoder,
    }

    impl File {
        fn new(bytes: Vec<u8>) -> Self {
            // SAFETY: the pointers are valid, and the bytes do not move.
            unsafe {
                let decoder = avifDecoderCreate();
                (*decoder).imageContentToDecode = AVIF_IMAGE_CONTENT_ALL;
                let result = avifDecoderSetIOMemory(decoder, bytes.as_ptr(), bytes.len());
                assert_eq!(result, AVIF_RESULT_OK);
                let result = avifDecoderParse(decoder);
                assert_eq!(result, AVIF_RESULT_OK);
                Self { bytes, decoder }
            }
        }

        fn decoder(&self) -> &avifDecoder {
            // SAFETY: the decoder is valid.
            unsafe { &*self.decoder }
        }

        fn image(&self) -> ImageView<'_> {
            // SAFETY: the image is valid after the file was read.
            unsafe { ImageView::new(&*(*self.decoder).image) }
        }

        /// The data for an image, which can also contain what is between its items.
        fn extent(&self, index: u32) -> &[u8] {
            let mut extent = avifExtent { offset: 0, size: 0 };
            // SAFETY: the pointers are valid.
            let result = unsafe { avifDecoderNthImageMaxExtent(self.decoder, index, &mut extent) };
            assert_eq!(result, AVIF_RESULT_OK);
            &self.bytes[extent.offset as usize..][..extent.size]
        }

        fn samples(&self, index: u32) -> Vec<Sample> {
            let extent = self.extent(index);
            let headers = extent.windows(SEQUENCE_HEADER.len());
            let starts = headers
                .enumerate()
                .filter(|(_, bytes)| *bytes == SEQUENCE_HEADER);
            let starts: Vec<_> = starts.map(|(start, _)| start).collect();
            let ends = starts.iter().skip(1).copied().chain([extent.len()]);
            let samples = starts.iter().zip(ends);
            samples
                .map(|(start, end)| Sample::new(&extent[*start..end]))
                .collect()
        }

        fn contains(&self, bytes: &[u8]) -> bool {
            self.bytes
                .windows(bytes.len())
                .any(|window| window == bytes)
        }
    }

    impl Drop for File {
        fn drop(&mut self) {
            // SAFETY: the decoder belongs to `self`.
            unsafe { avifDecoderDestroy(self.decoder) };
        }
    }

    /// An image whose samples all have the value.
    fn image_with_size((width, height): (u32, u32), value: u8, alpha: Option<u8>) -> ImageBox {
        let mut image = ImageBox::new(width, height, 8, AVIF_PIXEL_FORMAT_YUV420).unwrap();
        let planes = match alpha {
            Some(_) => AVIF_PLANES_ALL,
            None => AVIF_PLANES_YUV,
        };
        // SAFETY: all samples get values here.
        unsafe {
            image.allocate_planes(planes).unwrap();
            for (plane, row_bytes, height, value) in [
                (image.yuvPlanes[0], image.yuvRowBytes[0], height, value),
                (
                    image.yuvPlanes[1],
                    image.yuvRowBytes[1],
                    height.div_ceil(2),
                    128,
                ),
                (
                    image.yuvPlanes[2],
                    image.yuvRowBytes[2],
                    height.div_ceil(2),
                    128,
                ),
                (
                    image.alphaPlane,
                    image.alphaRowBytes,
                    height,
                    alpha.unwrap_or(0),
                ),
            ] {
                if !plane.is_null() {
                    plane.write_bytes(value, row_bytes as usize * height as usize);
                }
            }
        }
        image
    }

    fn image(value: u8, alpha: Option<u8>) -> ImageBox {
        image_with_size((SIZE, SIZE), value, alpha)
    }

    fn set_transforms(image: &mut ImageBox) {
        // SAFETY: the image is valid, and there is no other reference.
        let image = unsafe { &mut *image.as_ptr() };
        image.transformFlags =
            AVIF_TRANSFORM_PASP | AVIF_TRANSFORM_CLAP | AVIF_TRANSFORM_IROT | AVIF_TRANSFORM_IMIR;
        (image.pasp.hSpacing, image.pasp.vSpacing) = (1, 2);
        image.clap = avifCleanApertureBox {
            widthN: 32,
            widthD: 1,
            heightN: 32,
            heightD: 1,
            horizOffN: 0,
            horizOffD: 1,
            vertOffN: 0,
            vertOffD: 1,
        };
        image.irot.angle = 3;
        image.imir.axis = 1;
        (image.clli.maxCLL, image.clli.maxPALL) = (1000, 400);
    }

    #[test]
    fn a_file_has_all_metadata() {
        const EXIF: &[u8] = b"II*\0\x08\0\0\0\0\0\0\0\0\0";
        const UUID: [u8; 16] = [7, 7, 7, 7, 7, 7, 0x47, 7, 0x87, 7, 7, 7, 7, 7, 7, 7];

        let mut source = image(50, Some(60));
        set_transforms(&mut source);
        source.set_icc(b"profile").unwrap();
        source.set_exif(EXIF).unwrap();
        source.set_xmp(b"<x/>").unwrap();
        source.set_premultiplied(true);
        let color = Nclx {
            primaries: 9,
            transfer: 16,
            matrix: 9,
            range: AVIF_RANGE_LIMITED,
        };
        source.set_color(&color);
        // SAFETY: the pointers are valid.
        unsafe {
            let source = source.as_ptr();
            let content = b"content";
            let (data, size) = (content.as_ptr(), content.len());
            let result = avifImageAddOpaqueProperty(source, b"abcd".as_ptr(), data, size);
            assert_eq!(result, AVIF_RESULT_OK);
            assert_eq!(
                avifImageAddUUIDProperty(source, UUID.as_ptr(), data, size),
                AVIF_RESULT_OK
            );
        }

        let encoder = TestEncoder::new();
        encoder.settings().qualityAlpha = 30;
        encoder.settings().maxQuantizerAlpha = 40;
        encoder.settings().tileColsLog2 = 9;
        encoder.add(&source).unwrap();
        let file = encoder.finish().unwrap();
        let decoded = file.image();
        assert_eq!(decoded.size(), (SIZE, SIZE));
        assert_eq!(decoded.icc(), b"profile");
        assert_eq!(decoded.exif(), EXIF);
        assert_eq!(decoded.xmp(), b"<x/>");
        assert!(decoded.color() == color);
        assert!(decoded.transforms() == source.view().transforms());
        assert_eq!((decoded.clli.maxCLL, decoded.clli.maxPALL), (1000, 400));
        assert_eq!(decoded.alphaPremultiplied, AVIF_TRUE);
        assert_eq!(file.decoder().alphaPresent, AVIF_TRUE);
        let mut properties = decoded.opaque_properties();
        for (box_type, user_type) in [(b"abcd", [0; 16]), (b"uuid", UUID)] {
            let property = properties.next().unwrap();
            assert_eq!(property.box_type, box_type);
            assert_eq!(property.user_type, &user_type);
            assert_eq!(property.content, b"content");
        }
        assert!(properties.next().is_none());

        // Alpha is before color.
        let samples = file.samples(0);
        let values: Vec<_> = samples
            .iter()
            .map(|sample| (sample.first, sample.quality))
            .collect();
        assert_eq!(values, [(60, 30), (50, 51)]);
        assert_eq!(
            (samples[0].max_quantizer, samples[1].max_quantizer),
            (40, 63)
        );
        assert_eq!(samples[0].tile_columns_log2, 6);
        let statistics = encoder.settings().ioStats;
        assert_eq!(statistics.colorOBUSize, Sample::SIZE);
        assert_eq!(statistics.alphaOBUSize, Sample::SIZE);
    }

    #[test]
    fn equal_data_is_in_the_file_only_once() {
        let encoder = TestEncoder::new();
        let mut source = image(7, Some(7));
        source.set_xmp(b"xmp").unwrap();
        encoder.add(&source).unwrap();
        let file = encoder.finish().unwrap();
        assert_eq!(file.samples(0).len(), 1);
        // The statistics count what is in the file.
        assert_eq!(encoder.settings().ioStats.alphaOBUSize, Sample::SIZE);
        assert_eq!(encoder.settings().ioStats.colorOBUSize, 0);
        // The file is the same each time.
        assert_eq!(encoder.finish().unwrap().bytes, file.bytes);
    }

    #[test]
    fn cells_at_the_edges_get_the_size_of_the_others() {
        let encoder = TestEncoder::new();
        let sizes = [(64, 64), (20, 64), (64, 30), (20, 30)];
        let mut value = 0;
        let images = sizes.map(|size| {
            value += 1;
            image_with_size(size, value, Some(255))
        });
        let cells = images.each_ref();
        let flags = AVIF_ADD_IMAGE_FLAG_SINGLE;
        encoder.add_cells((2, 2), &cells, 1, flags).unwrap();
        let file = encoder.finish().unwrap();
        assert_eq!(file.image().size(), (84, 94));
        let samples = file.samples(0);
        // All of them are opaque, so there is no alpha in the file.
        let values: Vec<_> = samples.iter().map(|sample| sample.first).collect();
        assert_eq!(values, [1, 2, 3, 4]);
        for sample in &samples {
            assert_eq!((sample.width, sample.height), (64, 64));
            assert_eq!(sample.first, sample.last);
        }

        // There is only one image, and only one with the flag.
        let result = encoder.add_cells((2, 2), &cells, 1, flags);
        assert_eq!(result, Err(AVIF_RESULT_ENCODE_COLOR_FAILED));
    }

    #[test]
    fn a_track_has_the_properties_of_the_image() {
        let encoder = TestEncoder::new();
        encoder.settings().repetitionCount = 4;
        let keyframe = AVIF_ADD_IMAGE_FLAG_FORCE_KEYFRAME;
        let durations = [10, 10, 20, 1];
        for (index, duration) in (0..).zip(durations) {
            let mut source = image(index, Some(100 + index));
            set_transforms(&mut source);
            source.set_xmp(b"<x/>").unwrap();
            let flags = if index == 2 { keyframe } else { 0 };
            encoder
                .add_cells((1, 1), &[&source], duration, flags)
                .unwrap();
        }
        let file = encoder.finish().unwrap();
        assert!(file.bytes[4..].starts_with(b"ftypavis"));
        assert!(!file.contains(b"avio"));
        let decoder = file.decoder();
        assert_eq!(decoder.imageCount, 4);
        assert_eq!(decoder.repetitionCount, 4);
        assert_eq!(decoder.timescale, 30);
        assert_eq!(decoder.durationInTimescales, 41);
        assert_eq!(decoder.alphaPresent, AVIF_TRUE);
        let mut expected = image(0, None);
        set_transforms(&mut expected);
        assert!(file.image().transforms() == expected.view().transforms());
        assert_eq!(file.image().clli.maxCLL, 1000);
        assert_eq!(file.image().xmp(), b"<x/>");
        for (index, duration) in (0..).zip(durations) {
            // SAFETY: zeros are valid for all fields.
            let mut timing: avifImageTiming = unsafe { mem::zeroed() };
            // SAFETY: the pointers are valid.
            let result = unsafe { avifDecoderNthImageTiming(decoder, index, &mut timing) };
            assert_eq!(result, AVIF_RESULT_OK);
            assert_eq!(timing.durationInTimescales, duration);
            // The third image needs no other one, neither for color nor for alpha.
            let samples = file.samples(index);
            let first = if index < 2 { 0 } else { 2 };
            assert_eq!(samples[0].first, 100 + first);
            assert_eq!(samples.last().unwrap().first, index as u8);
        }
    }

    #[test]
    fn a_sequence_of_keyframes_has_its_own_brand() {
        let encoder = TestEncoder::new();
        for value in 0..2 {
            let flags = AVIF_ADD_IMAGE_FLAG_FORCE_KEYFRAME;
            encoder
                .add_cells((1, 1), &[&image(value, None)], 1, flags)
                .unwrap();
        }
        let file = encoder.finish().unwrap();
        assert!(file.contains(b"avio"));
        assert!(!file.contains(b"stss"));
        assert_eq!(
            file.decoder().repetitionCount,
            AVIF_REPETITION_COUNT_INFINITE
        );
    }

    #[test]
    fn layers_of_alpha_and_color_alternate() {
        let encoder = TestEncoder::new();
        encoder.settings().extraLayerCount = 1;
        for (value, size) in [(1, 0), (2, 5)] {
            encoder.settings().speed = 4;
            encoder.settings().quality = 10 * i32::from(value) + size;
            encoder.add(&image(value, Some(100 + value))).unwrap();
        }
        let file = encoder.finish().unwrap();
        assert_eq!(
            file.decoder().progressiveState,
            AVIF_PROGRESSIVE_STATE_AVAILABLE
        );
        let samples = file.samples(0);
        let values: Vec<_> = samples.iter().map(|sample| sample.first).collect();
        assert_eq!(values, [101, 1, 102, 2]);
        assert!(samples.iter().all(|sample| sample.padding == 4));
        let qualities: Vec<_> = samples.iter().map(|sample| sample.quality).collect();
        assert_eq!(qualities, [10, 10, 25, 25]);
        // C cannot do this for layers.
        assert_eq!(encoder.finish().unwrap().bytes, file.bytes);
    }

    #[test]
    fn a_layered_image_needs_all_layers() {
        let encoder = TestEncoder::new();
        encoder.settings().extraLayerCount = 2;
        encoder.add(&image(1, None)).unwrap();
        let result = encoder.finish().err();
        assert_eq!(result, Some(AVIF_RESULT_INVALID_ARGUMENT));
        assert!(encoder.message().ends_with("but got 1 frames."));
    }

    #[test]
    fn the_layers_of_a_grid_need_the_same_cells() {
        let encoder = TestEncoder::new();
        encoder.settings().extraLayerCount = 1;
        let cell = image(1, None);
        encoder.add_cells((2, 1), &[&cell, &cell], 1, 0).unwrap();
        let result = encoder.add(&cell);
        assert_eq!(result, Err(AVIF_RESULT_INVALID_IMAGE_GRID));
        encoder.add_cells((2, 1), &[&cell, &cell], 1, 0).unwrap();
        assert_eq!(encoder.finish().unwrap().image().size(), (2 * SIZE, SIZE));
    }

    fn image_with_gain_map() -> ImageBox {
        let mut source = image(50, Some(60));
        source.set_transforms(&Transforms {
            pixel_aspect_ratio: None,
            clean_aperture: None,
            rotation: Some(avifImageRotation { angle: 1 }),
            mirror: None,
        });
        let mut gain_map_image = image_with_size((32, 32), 70, None);
        gain_map_image.set_color(&Nclx {
            primaries: AVIF_COLOR_PRIMARIES_UNSPECIFIED,
            transfer: AVIF_TRANSFER_CHARACTERISTICS_UNSPECIFIED,
            matrix: AVIF_MATRIX_COEFFICIENTS_BT601,
            range: AVIF_RANGE_FULL,
        });
        let mut gain_map = gain_map_defaults();
        gain_map.alternateHdrHeadroom.n = 3;
        gain_map.altDepth = 10;
        gain_map.altPlaneCount = 3;
        gain_map.altCLLI.maxCLL = 500;
        source
            .set_gain_map(&gain_map, b"alternate", Some(gain_map_image))
            .unwrap();
        source
    }

    #[test]
    fn a_gain_map_has_its_own_items() {
        let encoder = TestEncoder::new();
        encoder.settings().qualityGainMap = 20;
        encoder.add(&image_with_gain_map()).unwrap();
        let file = encoder.finish().unwrap();
        assert!(file.contains(b"altr"));
        let gain_map = file.image().gain_map().unwrap();
        assert_eq!(gain_map.alternate_icc(), b"alternate");
        assert_eq!(gain_map.alternateHdrHeadroom.n, 3);
        assert_eq!((gain_map.altDepth, gain_map.altPlaneCount), (10, 3));
        assert_eq!(gain_map.altCLLI.maxCLL, 500);
        assert_eq!(gain_map.image().unwrap().size(), (32, 32));
        let samples = file.samples(0);
        let values: Vec<_> = samples
            .iter()
            .map(|sample| (sample.first, sample.quality))
            .collect();
        assert_eq!(values, [(60, 51), (70, 20), (50, 51)]);
        // SAFETY: the encoder is valid.
        let size = unsafe { avifEncoderGetGainMapSizeBytes(encoder.0) };
        assert_eq!(size, Sample::SIZE);
    }

    #[test]
    #[cfg_attr(miri, ignore = "the message comes from `vsnprintf`")]
    fn an_encoder_with_a_wrong_gain_map_has_no_item_for_it() {
        let mut source = image_with_gain_map();
        // SAFETY: the gain map is valid.
        unsafe { (*source.gainMap).gainMapGamma[0].n = 0 };
        let encoder = TestEncoder::new();
        assert!(encoder.add(&source).is_err());
        // SAFETY: the encoder is valid.
        let data = unsafe { &*(*encoder.0).data };
        assert!(data.items.iter().all(|item| &item.item_type != b"tmap"));
    }

    #[test]
    fn the_second_input_of_a_sample_transform_has_the_lower_bits() {
        let encoder = TestEncoder::new();
        encoder.settings().sampleTransformRecipe = AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_8B_8B;
        encoder.settings().maxQuantizer = 40;
        let mut sources = [(64, 0x0a0b), (30, 0x0c0e)].map(|(width, value)| {
            let mut source = ImageBox::new(width, 64, 16, AVIF_PIXEL_FORMAT_YUV420).unwrap();
            // SAFETY: all samples get values here.
            unsafe {
                source.allocate_planes(AVIF_PLANES_YUV).unwrap();
                for (plane, row_bytes, height) in [
                    (source.yuvPlanes[0], source.yuvRowBytes[0], 64),
                    (source.yuvPlanes[1], source.yuvRowBytes[1], 32),
                    (source.yuvPlanes[2], source.yuvRowBytes[2], 32),
                ] {
                    let count = row_bytes as usize * height / 2;
                    slice::from_raw_parts_mut(plane.cast::<mem::MaybeUninit<u16>>(), count)
                        .fill(mem::MaybeUninit::new(value));
                }
            }
            source
        });
        let cells = sources.each_ref();
        let flags = AVIF_ADD_IMAGE_FLAG_SINGLE;
        encoder.add_cells((2, 1), &cells, 1, flags).unwrap();
        assert_eq!(encoder.settings().maxQuantizer, 40);
        let file = encoder.finish().unwrap();
        assert!(file.contains(b"sato"));
        // SAFETY: the encoder is valid.
        let data = unsafe { &*(*encoder.0).data };
        let samples: Vec<_> = data
            .items
            .iter()
            .flat_map(Item::samples)
            .map(|sample| Sample::new(sample.data))
            .map(|sample| {
                (
                    sample.first,
                    sample.last,
                    sample.quality,
                    sample.max_quantizer,
                )
            })
            .collect();
        let quality = 68;
        assert_eq!(
            samples,
            [
                (0x0a, 0x0a, 100, 0),
                (0x0c, 0x0c, 100, 0),
                (0x0b, 0x0b, quality, 40),
                (0x0e, 0x0e, quality, 40),
            ]
        );

        // Without the second image, there is nothing for the edge.
        sources[1].free_planes(AVIF_PLANES_YUV);
        let encoder = TestEncoder::new();
        let result = encoder.add_cells((2, 1), &sources.each_ref(), 1, flags);
        assert!(result.is_err());
    }

    #[test]
    fn a_codec_can_fail() {
        let encoder = TestEncoder::new();
        assert_eq!(
            encoder.add(&image(13, None)),
            Err(AVIF_RESULT_ENCODE_COLOR_FAILED)
        );
        assert_eq!(encoder.message(), "!");
        // The items are there, but not the image.
        assert_eq!(encoder.add(&image(1, Some(2))), Ok(()));
        let encoder = TestEncoder::new();
        let result = encoder.add(&image(1, Some(13)));
        assert_eq!(result, Err(AVIF_RESULT_ENCODE_ALPHA_FAILED));
        assert_eq!(
            encoder.finish().err(),
            Some(AVIF_RESULT_ENCODE_COLOR_FAILED)
        );
        assert_eq!(encoder.message(), "");
    }

    #[test]
    fn an_encoder_without_images_makes_no_file() {
        let encoder = TestEncoder::new();
        assert_eq!(encoder.finish().err(), Some(AVIF_RESULT_NO_CONTENT));
        let empty = ImageBox::new(0, 0, 8, AVIF_PIXEL_FORMAT_YUV420).unwrap();
        assert_eq!(encoder.add(&empty), Err(AVIF_RESULT_NO_CONTENT));
        assert_eq!(
            encoder.add(&ImageBox::empty().unwrap()),
            Err(AVIF_RESULT_UNSUPPORTED_DEPTH)
        );
    }

    #[test]
    fn some_settings_cannot_change() {
        let encoder = TestEncoder::new();
        encoder.add(&image(1, None)).unwrap();
        encoder.settings().timescale = 31;
        let result = encoder.add(&image(1, None));
        assert_eq!(result, Err(AVIF_RESULT_CANNOT_CHANGE_SETTING));
        encoder.settings().timescale = 30;
        let result = encoder.add(&image_with_size((64, 32), 1, None));
        assert_eq!(result, Err(AVIF_RESULT_INVALID_ARGUMENT));
        encoder.settings().quality = 3;
        encoder.add(&image(1, None)).unwrap();
    }

    #[test]
    fn changes_have_a_bit_for_each_setting() {
        let encoder = TestEncoder::new();
        let size = (SIZE, SIZE);
        let last = Settings::new(encoder.settings(), size);
        assert_eq!(last.changes(None, true), 0);
        assert_eq!(last.changes(Some(&last), false), 0);
        encoder.settings().maxQuantizer = 20;
        encoder.settings().tileRowsLog2 = 2;
        encoder.settings().scalingMode.vertical.d = 2;
        let settings = Settings::new(encoder.settings(), size);
        let expected = AVIF_ENCODER_CHANGE_QUALITY
            | AVIF_ENCODER_CHANGE_QUALITY_ALPHA
            | AVIF_ENCODER_CHANGE_MAX_QUANTIZER
            | AVIF_ENCODER_CHANGE_TILE_ROWS_LOG2
            | AVIF_ENCODER_CHANGE_SCALING_MODE
            | AVIF_ENCODER_CHANGE_CODEC_SPECIFIC;
        assert_eq!(
            settings.changes(Some(&last), true),
            expected as avifEncoderChanges
        );
    }

    #[test]
    fn tiles_are_not_small_and_close_to_a_square() {
        assert_eq!(tile_configuration(1, 4096, 4096), (0, 0));
        assert_eq!(tile_configuration(8, 512, 512), (0, 0));
        assert_eq!(tile_configuration(8, 1024, 1024), (1, 1));
        assert_eq!(tile_configuration(8, 2048, 1024), (1, 2));
        assert_eq!(tile_configuration(8, 1024, 2048), (2, 1));
        assert_eq!(tile_configuration(8, 65536, 64), (0, 3));
        assert_eq!(tile_configuration(100, 65536, 65536), (2, 3));
        // The C code divides by zero for these.
        assert_eq!(tile_configuration(8, 0, 5), (0, 0));
        assert_eq!(tile_configuration(8, 5, 0), (0, 0));
    }

    /// If there is an ID with more than 16 bits, all IDs have 32 bits.
    #[test]
    fn a_file_can_have_large_ids() {
        let encoder = TestEncoder::new();
        let mut source = image(1, Some(2));
        source.set_xmp(b"<x/>").unwrap();
        encoder.add(&source).unwrap();
        let small = encoder.finish().unwrap();
        // SAFETY: the encoder is valid, and there is no other reference to its data.
        unsafe { (*(*encoder.0).data).last_id = 0x1_0000 };
        let large = encoder.finish().unwrap();
        for (file, versions) in [(&small, [0, 0, 0, 2, 0, 0]), (&large, [1, 2, 1, 3, 1, 1])] {
            let boxes = [b"pitm", b"iloc", b"iinf", b"infe", b"iref", b"ipma"];
            for (box_type, version) in boxes.into_iter().zip(versions) {
                assert!(file.contains(&[box_type.as_slice(), &[version]].concat()));
            }
            assert_eq!(file.image().xmp(), b"<x/>");
            assert_eq!(file.decoder().alphaPresent, AVIF_TRUE);
            let values: Vec<_> = file.samples(0).iter().map(|sample| sample.first).collect();
            assert_eq!(values, [2, 1]);
        }
        assert!(small.bytes.len() < large.bytes.len());
    }
}
