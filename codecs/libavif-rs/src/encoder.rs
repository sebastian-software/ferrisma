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
use crate::codec::{can_encode, Codec, EncodeOutput, EncodedSamples, ImageSettings};
use crate::image::ImageBox;
use crate::input::SharedDiagnostics;
use crate::obu::parse_sequence_header;
use crate::payloads;
use crate::source::ImageView;
use crate::tiles::is_alpha;
use crate::types::*;
use crate::utils::push;

/// The part of an encoder that C code does not see.
pub(crate) struct EncoderData {
    /// The item with the ID `n` is at the index `n - 1`.
    pub items: Vec<Item>,
    pub primary_item: Option<u32>,
    /// The highest ID of an item
    pub last_id: u32,
    /// The durations of the images in timescales
    pub durations: Vec<u64>,
    /// The metadata of the first image
    pub metadata: ImageBox,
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
    pub reference: Option<Reference>,
}

pub(crate) enum Content {
    Image(CodedImage),
    /// Metadata
    Payload(Vec<u8>),
}

/// An image that a codec encodes.
pub(crate) struct CodedImage {
    pub codec: Codec,
    pub output: EncodeOutput,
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
            last_id: 0,
            durations: Vec::new(),
            metadata: ImageBox::empty()?,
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
            reference: None,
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
    width: u32,
    height: u32,
}

#[derive(Clone, Copy, PartialEq)]
struct Quantizers {
    min: i32,
    max: i32,
}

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
        let (tile_rows_log2, tile_columns_log2) = if encoder.autoTiling != 0 {
            tile_configuration(AUTO_TILING_THREADS, width, height)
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
        if is_alpha(category) {
            self.quality_alpha
        } else {
            self.quality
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

/// The number of tiles does not depend on the threads, so the file does not either.
pub(crate) const AUTO_TILING_THREADS: i32 = 8;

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
    if is_alpha(category) {
        AVIF_RESULT_ENCODE_ALPHA_FAILED
    } else {
        AVIF_RESULT_ENCODE_COLOR_FAILED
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
    /// `size` is that of the image.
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
        image: ImageView,
        duration: u64,
        flags: avifAddImageFlags,
    ) -> Result<(), avifResult> {
        let changes = self.prepare(image, flags)?;
        self.encode(image, flags, changes)?;
        push(&mut self.data.durations, duration.max(1))?;
        self.shared.clear_codec_options();
        Ok(())
    }

    /// Checks an image, and creates the items for the first one. Returns what is different from
    /// the settings of the last image.
    fn prepare(
        &mut self,
        image: ImageView,
        flags: avifAddImageFlags,
    ) -> Result<avifEncoderChanges, avifResult> {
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
        self.check_image(image)?;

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
            self.create_items(image, flags)?;
        } else {
            self.check_next_image(image)?;
        }
        if self.data.durations.len() == 1 {
            // It becomes a sequence, whose size has 16 bits in the file. An AV1 image can have
            // the size 65536.
            let (width, height) = self.data.metadata.view().size();
            if width > 65535 || height > 65535 {
                return Err(AVIF_RESULT_INVALID_ARGUMENT);
            }
        }

        Ok(changes)
    }

    /// Encodes the parts of an image for all items.
    fn encode(
        &mut self,
        image: ImageView,
        mut flags: avifAddImageFlags,
        changes: avifEncoderChanges,
    ) -> Result<(), avifResult> {
        for index in 0..self.data.items.len() {
            self.encode_item(index, image, flags, changes)?;
            let output = self.data.items[index].coded_image();
            let output = output.filter(|_| index == 0).map(|image| &image.output);
            if output.is_some_and(|output| self.data.needs_alpha_keyframe(output, flags)) {
                flags |= AVIF_ADD_IMAGE_FLAG_FORCE_KEYFRAME;
            }
        }
        Ok(())
    }

    fn check_image(&mut self, image: ImageView) -> Result<(), avifResult> {
        if !matches!(image.depth, 8 | 10 | 12) {
            return Err(AVIF_RESULT_UNSUPPORTED_DEPTH);
        }
        if image.yuvFormat == AVIF_PIXEL_FORMAT_NONE {
            return Err(AVIF_RESULT_NO_YUV_FORMAT_SELECTED);
        }
        let (width, height) = image.size();
        if width == 0 || height == 0 {
            return Err(AVIF_RESULT_NO_CONTENT);
        }
        self.check_size(image)?;
        if width > 65536 || height > 65536 {
            // In C, a single image is a grid with one cell.
            self.diag.report(format_args!(
                "the first image cell has invalid dimensions for AV1 and AV2: {width}x{height}"
            ));
            return Err(AVIF_RESULT_INVALID_ARGUMENT);
        }
        // AV1 (Version 1.0.0 with Errata 1), Section 6.4.2. The matrix is in the `colr` box and
        // not in the sequence header, but the rule applies anyway.
        if image.matrixCoefficients == AVIF_MATRIX_COEFFICIENTS_IDENTITY
            && image.yuvFormat != AVIF_PIXEL_FORMAT_YUV444
        {
            self.diag
                .report("subsampling must be 0 (4:4:4) with identity matrix coefficients");
            return Err(AVIF_RESULT_INVALID_ARGUMENT);
        }
        if !image.has_luma() {
            return Err(AVIF_RESULT_NO_CONTENT);
        }
        Ok(())
    }

    /// Checks the size of an image.
    ///
    /// Only the layers of an image can have different sizes, and there are two ways to make
    /// them: either the codec scales large images, or the caller sets the size of the last
    /// layer and gives smaller images before it. An encoder can use only one of them.
    fn check_size(&mut self, image: ImageView) -> Result<(), avifResult> {
        const INVALID: avifResult = AVIF_RESULT_INVALID_ARGUMENT;
        const INCOMPATIBLE: avifResult = AVIF_RESULT_INCOMPATIBLE_IMAGE;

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
        let is_first = data.items.is_empty();
        // The AV1 Image File Format Specification v1.2.0, Section 2.2.2 requires that the size
        // of the last layer is that in the `ispe` box.
        let is_last_layer = data.durations.len() == fixed.extra_layer_count as usize;
        let (width, height) = (fixed.width, fixed.height);

        if !fixed.has_size() {
            if is_first {
                return Ok(());
            }
            if image.size() != data.metadata.view().size() {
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
        if is_scaled {
            diag.report(
                "avifEncoder.width/height cannot be set together with encoder->scalingMode",
            );
            return Err(INVALID);
        }
        if fixed.extra_layer_count == 0 {
            diag.report(
                "avifEncoder.width/height can only be set for layered images (extraLayerCount > 0)",
            );
            return Err(INVALID);
        }
        // Codecs do not support that a layer is larger than the next one.
        if width < image.width || height < image.height {
            diag.report(format_args!(
                "avifEncoder.width/height {width}x{height} must be at least the coded image size \
                 {}x{}",
                image.width, image.height
            ));
            return Err(INCOMPATIBLE);
        }
        if is_last_layer && (width, height) != image.size() {
            diag.report(format_args!(
                "avifEncoder.width/height {width}x{height} must exactly match the coded size \
                 {}x{} of the last layer",
                image.width, image.height
            ));
            return Err(INCOMPATIBLE);
        }
        if let Some(clean_aperture) = image.transforms().clean_aperture {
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
        if !is_first && image.transforms() != data.metadata.view().transforms() {
            diag.report(
                "When avifEncoder.width/height is set, 'pasp', 'clap', 'irot' and 'imir' must \
                 match across layers",
            );
            return Err(INCOMPATIBLE);
        }
        Ok(())
    }

    /// Checks an image after the first one.
    fn check_next_image(&mut self, image: ImageView) -> Result<(), avifResult> {
        // The file has only one place for these properties. If the first image had alpha, even
        // without transparent samples, all others must have it too.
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
        Ok(())
    }

    /// Creates all items for the first image.
    fn create_items(
        &mut self,
        image: ImageView,
        flags: avifAddImageFlags,
    ) -> Result<(), avifResult> {
        let fixed = self.settings.fixed;
        self.data.metadata.copy_metadata(image)?;
        if fixed.has_size() {
            let metadata = &mut self.data.metadata;
            metadata.set_layout(fixed.width, fixed.height, image.depth);
        }

        let color = self.add_image_item(AVIF_ITEM_COLOR)?;
        self.data.primary_item = Some(color);
        self.data.has_alpha = image.has_alpha();
        if self.data.has_alpha && flags & AVIF_ADD_IMAGE_FLAG_SINGLE != 0 {
            // Without an alpha plane in the file, the image is opaque too. In a sequence, a
            // later image could have transparent samples.
            self.data.has_alpha = !image.is_opaque();
        }
        if self.data.has_alpha {
            self.add_alpha_item(color)?;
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
        if !image.exif().is_empty() {
            push_metadata(b"Exif", c"Exif", payloads::exif(image.exif())?)?;
        }
        if !image.xmp().is_empty() {
            push_metadata(b"mime", c"XMP", crate::boxes::copy_bytes(image.xmp())?)?;
        }
        Ok(())
    }

    /// Adds the item of an image, and returns its ID.
    fn add_image_item(&mut self, category: avifItemCategory) -> Result<u32, avifResult> {
        let name = if is_alpha(category) {
            c"Alpha"
        } else {
            c"Color"
        };
        let FixedSettings {
            codec_choice,
            extra_layer_count,
            ..
        } = self.settings.fixed;
        let options = self.shared.codec_options();
        let content = Content::Image(CodedImage {
            // SAFETY: the encoder destroys its items before the options.
            codec: unsafe { Codec::for_encoding(codec_choice, options, &mut self.diag)? },
            output: EncodeOutput::new()?,
            extra_layer_count,
        });
        Ok(self.data.push_item(b"av01", name, category, content)?.id)
    }

    /// Adds the item with the alpha of the image `color`.
    fn add_alpha_item(&mut self, color: u32) -> Result<(), avifResult> {
        let alpha = self.add_image_item(AVIF_ITEM_ALPHA)?;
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

    /// Encodes the part of an image that belongs to an item.
    fn encode_item(
        &mut self,
        index: usize,
        image: ImageView,
        flags: avifAddImageFlags,
        changes: avifEncoderChanges,
    ) -> Result<(), avifResult> {
        let item = &mut self.data.items[index];
        let category = item.category;
        let Content::Image(coded) = &mut item.content else {
            return Ok(());
        };
        let settings = ImageSettings {
            is_alpha: is_alpha(category),
            tile_rows_log2: self.settings.tile_rows_log2,
            tile_columns_log2: self.settings.tile_columns_log2,
            quality: self.settings.quality_of(category),
            changes,
            disable_lagged_output: self.data.has_alpha,
            flags,
        };
        // SAFETY: `from_raw` guarantees that the encoder is valid, and there is no reference to
        // its fields. `add_image_item` made the codec.
        let result = unsafe {
            coded.codec.encode(
                self.shared.0,
                image,
                &settings,
                &mut self.diag,
                &mut coded.output,
            )
        };
        result.map_err(|error| match error {
            AVIF_RESULT_UNKNOWN_ERROR => encode_error(category),
            error => error,
        })
    }
}

#[cfg(test)]
mod tests {
    use core::mem;

    use super::*;
    use crate::avif::avifImagePlane;
    use crate::boxes::Nclx;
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
    #[allow(clippy::too_many_arguments)] // The type of the function comes from C.
    unsafe fn encode(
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

    unsafe fn finish(_: *mut avifCodec, _: *mut avifCodecEncodeOutput) -> avifBool {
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

        fn add_with(
            &self,
            image: &ImageBox,
            duration: u64,
            flags: avifAddImageFlags,
        ) -> Result<(), avifResult> {
            let image = image.view();
            // SAFETY: there is no other pointer to the encoder in use.
            let mut encoder = unsafe { Encoder::from_raw(self.0, image.size()) };
            // These are the steps of `add_image`, but with another codec.
            let changes = encoder.prepare(image, flags)?;
            for item in &mut encoder.data.items {
                if let Content::Image(image) = &mut item.content {
                    image.codec.set_encoder(encode, finish);
                }
            }
            encoder.encode(image, flags, changes)?;
            encoder.data.durations.push(duration);
            Ok(())
        }

        fn add(&self, image: &ImageBox) -> Result<(), avifResult> {
            self.add_with(image, 1, AVIF_ADD_IMAGE_FLAG_NONE)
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
                crate::utils::check(result).map(|()| File::new(bytes))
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
        image.allocate_planes(planes).unwrap();
        // SAFETY: the planes have these sizes.
        unsafe {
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
    fn a_single_image_needs_no_alpha_if_it_is_opaque() {
        for (alpha, expected) in [(255, vec![1]), (254, vec![254, 1])] {
            let encoder = TestEncoder::new();
            let source = image(1, Some(alpha));
            let flags = AVIF_ADD_IMAGE_FLAG_SINGLE;
            encoder.add_with(&source, 1, flags).unwrap();
            let file = encoder.finish().unwrap();
            let values: Vec<_> = file.samples(0).iter().map(|sample| sample.first).collect();
            assert_eq!(values, expected);

            // There is only one image, and only one with the flag.
            let result = encoder.add_with(&source, 1, flags);
            assert_eq!(result, Err(AVIF_RESULT_ENCODE_COLOR_FAILED));
        }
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
            encoder.add_with(&source, duration, flags).unwrap();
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
            encoder.add_with(&image(value, None), 1, flags).unwrap();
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
