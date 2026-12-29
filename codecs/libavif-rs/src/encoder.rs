// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/write.c.
// `finish.rs` makes the file.

//! The encoder: from images to the items of a file.
//!
//! The messages in the diagnostics are those of the C code. After an error, the encoder has
//! the results of the steps before it, like in C.

#![forbid(unsafe_code)]
#![warn(nonstandard_style, unused, missing_docs, clippy::all)]

use core::ffi::CStr;
use core::ops::BitOr;

use crate::avif::{
    ErrorCode, MAX_AV1_LAYER_COUNT, QUALITY_DEFAULT, REPETITION_COUNT_INFINITE, SPEED_DEFAULT,
};
use crate::boxes::{CodecConfiguration, CodecType};
use crate::codec::{
    encoder_name, new_encoder, Changes, CodecChoice, CodecOption, EncodedSample, ImageEncoder,
    ImageSettings,
};
use crate::colr::MatrixCoefficients;
use crate::decoder::IoStats;
use crate::diag::Diagnostics;
use crate::finish::finish;
use crate::image::{Image, PixelFormat};
use crate::obu::parse_sequence_header;
use crate::payloads;
use crate::plane::Channel;
use crate::tiles::ItemCategory;
use crate::utils::push;

/// Flags passed to [`Encoder::add_image`](crate::safe::Encoder::add_image) (`avifAddImageFlags`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AddImageFlags(u32);

impl AddImageFlags {
    /// No special flags (`AVIF_ADD_IMAGE_FLAG_NONE`).
    pub const NONE: Self = Self(0);
    /// Force this frame to be a keyframe (`AVIF_ADD_IMAGE_FLAG_FORCE_KEYFRAME`).
    pub const FORCE_KEYFRAME: Self = Self(1);
    /// Single still image (`AVIF_ADD_IMAGE_FLAG_SINGLE`).
    pub const SINGLE: Self = Self(2);

    /// Raw `avifAddImageFlags` bitmask.
    #[must_use]
    pub const fn bits(self) -> u32 {
        self.0
    }

    pub(crate) const fn contains(self, flag: Self) -> bool {
        (self.0 & flag.0) == flag.0
    }
}

impl BitOr for AddImageFlags {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self::Output {
        Self(self.0 | rhs.0)
    }
}

/// The settings that are the same for all images.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FixedSettings {
    pub codec_choice: CodecChoice,
    pub max_threads: i32,
    pub speed: i32,
    /// Zero is no limit.
    pub keyframe_interval: i32,
    pub timescale: u64,
    pub repetition_count: i32,
    pub extra_layer_count: u32,
}

/// The settings of the caller.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Settings {
    pub fixed: FixedSettings,
    pub quality: i32,
    pub quality_alpha: i32,
    pub tile_rows_log2: i32,
    pub tile_columns_log2: i32,
    pub auto_tiling: bool,
    pub creation_time: u64,
    pub modification_time: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            fixed: FixedSettings {
                codec_choice: CodecChoice::Auto,
                max_threads: 1,
                speed: SPEED_DEFAULT,
                keyframe_interval: 0,
                timescale: 1,
                repetition_count: REPETITION_COUNT_INFINITE,
                extra_layer_count: 0,
            },
            quality: QUALITY_DEFAULT,
            quality_alpha: QUALITY_DEFAULT,
            tile_rows_log2: 0,
            tile_columns_log2: 0,
            auto_tiling: false,
            creation_time: 0,
            modification_time: 0,
        }
    }
}

#[derive(Default)]
pub(crate) struct Encoder {
    pub settings: Settings,
    /// Settings for the codec that the next image gets
    pub options: Vec<CodecOption>,
    pub diag: Diagnostics,
    /// The sizes in the last file
    pub io_stats: IoStats,
    data: EncoderData,
}

/// What an encoder has made of its images.
#[derive(Default)]
pub(crate) struct EncoderData {
    /// The item with the ID `n` is at the index `n - 1`.
    pub items: Vec<Item>,
    pub primary_item: Option<u32>,
    /// The highest ID of an item
    pub last_id: u32,
    /// The durations of the images in timescales
    pub durations: Vec<u64>,
    /// The metadata of the first image
    pub metadata: Image,
    has_alpha: bool,
    /// Whether the caller has promised that there is only one image
    is_single_image: bool,
    /// The settings of the last image
    last_settings: Option<(FixedSettings, FrameSettings)>,
}

/// An item of the file.
pub(crate) struct Item {
    pub id: u32,
    pub item_type: [u8; 4],
    pub name: &'static CStr,
    pub category: ItemCategory,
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
    pub codec: Box<dyn ImageEncoder>,
    pub samples: Vec<EncodedSample>,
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
    pub fn samples(&self) -> &[EncodedSample] {
        self.coded_image().map_or(&[], |image| &image.samples)
    }

    /// What a decoder has to know about a coded image.
    pub fn configuration(&self) -> Result<Option<CodecConfiguration>, ErrorCode> {
        if self.coded_image().is_none() {
            return Ok(None);
        }
        let Some(sample) = self.samples().first() else {
            return Ok(Some(CodecConfiguration::default()));
        };
        let header = parse_sequence_header(&sample.data, CodecType::Av1);
        let header = header.ok_or_else(|| encode_error(self.category))?;
        Ok(Some(header.av1_config))
    }
}

impl EncoderData {
    fn item(&mut self, id: u32) -> &mut Item {
        &mut self.items[id as usize - 1]
    }

    fn push_item(
        &mut self,
        item_type: &[u8; 4],
        name: &'static CStr,
        category: ItemCategory,
        content: Content,
    ) -> Result<&mut Item, ErrorCode> {
        // The IDs of the items need 32 bits.
        let id = self
            .last_id
            .checked_add(1)
            .ok_or(ErrorCode::InternalError)?;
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
    fn needs_alpha_keyframe(&self, samples: &[EncodedSample], flags: AddImageFlags) -> bool {
        let frame_count = self.durations.len();
        if !self.has_alpha || flags.contains(AddImageFlags::SINGLE) || frame_count == 0 {
            return false;
        }
        // With a delayed output, it is too late when the codec says what it did.
        samples.len() == frame_count + 1 && samples.last().is_some_and(|sample| sample.is_sync)
    }
}

/// The settings for an image that can be different for the next one.
#[derive(Clone, Copy, Debug, PartialEq)]
struct FrameSettings {
    quality: i32,
    quality_alpha: i32,
    tile_rows_log2: i32,
    tile_columns_log2: i32,
}

impl FrameSettings {
    /// The settings for an image with this size.
    fn new(settings: &Settings, (width, height): (u32, u32)) -> Self {
        // In C, the default comes from the settings that older versions had.
        const DEFAULT_QUALITY: i32 = 51;

        let quality = match settings.quality {
            QUALITY_DEFAULT => DEFAULT_QUALITY,
            quality => quality.clamp(0, 100),
        };
        let quality_alpha = match settings.quality_alpha {
            QUALITY_DEFAULT => quality,
            quality => quality.clamp(0, 100),
        };
        let (tile_rows_log2, tile_columns_log2) = if settings.auto_tiling {
            tile_configuration(AUTO_TILING_THREADS, width, height)
        } else {
            (
                settings.tile_rows_log2.clamp(0, 6),
                settings.tile_columns_log2.clamp(0, 6),
            )
        };
        Self {
            quality,
            quality_alpha,
            tile_rows_log2,
            tile_columns_log2,
        }
    }

    fn quality_of(&self, category: ItemCategory) -> i32 {
        if category.is_alpha() {
            self.quality_alpha
        } else {
            self.quality
        }
    }

    /// What is different from the settings of the last image, for the images of an item.
    fn changes(&self, last: Option<&Self>, category: ItemCategory) -> Changes {
        last.map_or(Changes::default(), |last| Changes {
            quality: self.quality_of(category) != last.quality_of(category),
            tile_rows: self.tile_rows_log2 != last.tile_rows_log2,
            tile_columns: self.tile_columns_log2 != last.tile_columns_log2,
        })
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
pub(crate) fn encode_error(category: ItemCategory) -> ErrorCode {
    if category.is_alpha() {
        ErrorCode::EncodeAlphaFailed
    } else {
        ErrorCode::EncodeColorFailed
    }
}

/// The error for an item, if the codec returned `error` for it.
pub(crate) fn codec_error(error: ErrorCode, category: ItemCategory) -> ErrorCode {
    match error {
        ErrorCode::UnknownError => encode_error(category),
        error => error,
    }
}

/// The settings of an image and of the one before.
#[derive(Clone, Copy)]
struct Frame {
    settings: FrameSettings,
    last: Option<FrameSettings>,
}

impl Encoder {
    /// Encodes an image. It is the first one, the next one of a sequence, or the next layer.
    pub fn add_image(
        &mut self,
        image: &Image,
        duration: u64,
        flags: AddImageFlags,
    ) -> Result<(), ErrorCode> {
        self.diag.clear();
        let frame = self.prepare(image, flags)?;
        self.encode(image, flags, frame)?;
        push(&mut self.data.durations, duration.max(1))?;
        self.options.clear();
        Ok(())
    }

    /// Sets an option, or removes it. An option that is there keeps its position.
    pub fn set_option(&mut self, key: &CStr, value: Option<&CStr>) {
        let position = self.options.iter().position(|option| *option.key == *key);
        match (position, value) {
            (Some(position), Some(value)) => self.options[position].value = value.into(),
            (Some(position), None) => drop(self.options.remove(position)),
            (None, Some(value)) => self.options.push(CodecOption {
                key: key.into(),
                value: value.into(),
            }),
            (None, None) => {}
        }
    }

    /// Ends the encoding and makes the file.
    pub fn finish(&mut self) -> Result<Vec<u8>, ErrorCode> {
        self.diag.clear();
        finish(
            &mut self.data,
            &self.settings,
            &mut self.diag,
            &mut self.io_stats,
        )
    }

    /// Makes a file with only one image.
    pub fn write(&mut self, image: &Image) -> Result<Vec<u8>, ErrorCode> {
        self.add_image(image, 1, AddImageFlags::SINGLE)?;
        self.finish()
    }

    /// Checks an image, and creates the items for the first one.
    fn prepare(&mut self, image: &Image, flags: AddImageFlags) -> Result<Frame, ErrorCode> {
        let fixed = self.settings.fixed;
        if encoder_name(fixed.codec_choice).is_none() {
            return Err(ErrorCode::NoCodecAvailable);
        }
        if fixed.extra_layer_count >= MAX_AV1_LAYER_COUNT {
            self.diag.report(format_args!(
                "extraLayerCount [{}] must be less than {MAX_AV1_LAYER_COUNT}",
                fixed.extra_layer_count
            ));
            return Err(ErrorCode::InvalidArgument);
        }
        self.check_image(image)?;

        if self.data.is_single_image {
            return Err(ErrorCode::EncodeColorFailed);
        }
        let is_first = self.data.items.is_empty();
        if flags.contains(AddImageFlags::SINGLE) {
            self.data.is_single_image = true;
            if fixed.extra_layer_count > 0 || !is_first {
                return Err(ErrorCode::InvalidArgument);
            }
        }

        let last = self.data.last_settings;
        if last.is_some_and(|(last, _)| last != fixed) {
            return Err(ErrorCode::CannotChangeSetting);
        }
        let settings = FrameSettings::new(&self.settings, image.size());
        self.data.last_settings = Some((fixed, settings));

        if is_first {
            self.create_items(image, flags)?;
        } else {
            self.check_next_image(image)?;
        }
        if self.data.durations.len() == 1 {
            // It becomes a sequence, whose size has 16 bits in the file. An AV1 image can have
            // the size 65536.
            let (width, height) = self.data.metadata.size();
            if width > 65535 || height > 65535 {
                return Err(ErrorCode::InvalidArgument);
            }
        }

        Ok(Frame {
            settings,
            last: last.map(|(_, settings)| settings),
        })
    }

    /// Encodes the parts of an image for all items.
    fn encode(
        &mut self,
        image: &Image,
        mut flags: AddImageFlags,
        frame: Frame,
    ) -> Result<(), ErrorCode> {
        for index in 0..self.data.items.len() {
            self.encode_item(index, image, flags, frame)?;
            let samples = self.data.items[index].samples();
            if index == 0 && self.data.needs_alpha_keyframe(samples, flags) {
                flags = flags | AddImageFlags::FORCE_KEYFRAME;
            }
        }
        Ok(())
    }

    fn check_image(&mut self, image: &Image) -> Result<(), ErrorCode> {
        if !matches!(image.depth, 8 | 10 | 12) {
            return Err(ErrorCode::UnsupportedDepth);
        }
        if image.format == PixelFormat::None {
            return Err(ErrorCode::NoYuvFormatSelected);
        }
        let (width, height) = image.size();
        if width == 0 || height == 0 {
            return Err(ErrorCode::NoContent);
        }
        if !self.data.items.is_empty() && image.size() != self.data.metadata.size() {
            self.diag
                .report("All images must have the same width/height");
            return Err(ErrorCode::InvalidArgument);
        }
        if width > 65536 || height > 65536 {
            // In C, a single image is a grid with one cell.
            self.diag.report(format_args!(
                "the first image cell has invalid dimensions for AV1 and AV2: {width}x{height}"
            ));
            return Err(ErrorCode::InvalidArgument);
        }
        // AV1 (Version 1.0.0 with Errata 1), Section 6.4.2. The matrix is in the `colr` box and
        // not in the sequence header, but the rule applies anyway.
        if image.color.matrix == MatrixCoefficients::IDENTITY && image.format != PixelFormat::Yuv444
        {
            self.diag
                .report("subsampling must be 0 (4:4:4) with identity matrix coefficients");
            return Err(ErrorCode::InvalidArgument);
        }
        if !image.has_plane(Channel::Y) {
            return Err(ErrorCode::NoContent);
        }
        Ok(())
    }

    /// Checks an image after the first one.
    fn check_next_image(&mut self, image: &Image) -> Result<(), ErrorCode> {
        // The file has only one place for these properties. If the first image had alpha, even
        // without transparent samples, all others must have it too.
        let first = &self.data.metadata;
        if image.depth != first.depth
            || image.format != first.format
            || image.chroma_sample_position != first.chroma_sample_position
            || image.color != first.color
            || image.is_premultiplied != first.is_premultiplied
            || self.data.has_alpha && !image.has_plane(Channel::A)
        {
            return Err(ErrorCode::IncompatibleImage);
        }
        Ok(())
    }

    /// Creates all items for the first image.
    fn create_items(&mut self, image: &Image, flags: AddImageFlags) -> Result<(), ErrorCode> {
        self.data.metadata = image.copy_metadata()?;

        let color = self.add_image_item(ItemCategory::Color)?;
        self.data.primary_item = Some(color);
        self.data.has_alpha = image.has_plane(Channel::A);
        if self.data.has_alpha && flags.contains(AddImageFlags::SINGLE) {
            // Without an alpha plane in the file, the image is opaque too. In a sequence, a
            // later image could have transparent samples.
            self.data.has_alpha = !image.is_opaque();
        }
        if self.data.has_alpha {
            self.add_alpha_item(color)?;
        }

        let mut push_metadata = |item_type, name, payload| -> Result<(), ErrorCode> {
            let content = Content::Payload(payload);
            let item = self
                .data
                .push_item(item_type, name, ItemCategory::Color, content)?;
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
    fn add_image_item(&mut self, category: ItemCategory) -> Result<u32, ErrorCode> {
        let name = if category.is_alpha() {
            c"Alpha"
        } else {
            c"Color"
        };
        let FixedSettings {
            codec_choice,
            extra_layer_count,
            ..
        } = self.settings.fixed;
        let content = Content::Image(CodedImage {
            codec: new_encoder(codec_choice)?,
            samples: Vec::new(),
            extra_layer_count,
        });
        Ok(self.data.push_item(b"av01", name, category, content)?.id)
    }

    /// Adds the item with the alpha of the image `color`.
    fn add_alpha_item(&mut self, color: u32) -> Result<(), ErrorCode> {
        let alpha = self.add_image_item(ItemCategory::Alpha)?;
        self.data.item(alpha).reference = Some(Reference {
            kind: *b"auxl",
            to_id: color,
        });
        if self.data.metadata.is_premultiplied {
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
        image: &Image,
        flags: AddImageFlags,
        Frame { settings, last }: Frame,
    ) -> Result<(), ErrorCode> {
        let has_alpha = self.data.has_alpha;
        let item = &mut self.data.items[index];
        let category = item.category;
        let Content::Image(CodedImage { codec, samples, .. }) = &mut item.content else {
            return Ok(());
        };
        let settings = ImageSettings {
            fixed: &self.settings.fixed,
            is_alpha: category.is_alpha(),
            quality: settings.quality_of(category),
            tile_rows_log2: settings.tile_rows_log2,
            tile_columns_log2: settings.tile_columns_log2,
            changes: settings.changes(last.as_ref(), category),
            options: &self.options,
            disable_lagged_output: has_alpha,
            is_single: flags.contains(AddImageFlags::SINGLE),
            force_keyframe: flags.contains(AddImageFlags::FORCE_KEYFRAME),
        };
        let result = codec.encode(image, &settings, &mut self.diag, samples);
        result.map_err(|error| codec_error(error, category))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boxes::{
        CleanAperture, ContentLightLevelInfo, Mirror, Nclx, PixelAspectRatio, Rotation,
    };
    use crate::colr::{ColorPrimaries, TransferCharacteristics, YuvRange};
    use crate::decoder::{Decoder, DecoderData, ProgressiveState};
    use crate::image::Transforms;
    use crate::input::Input;
    use crate::plane::{Planes, SamplesMut};

    const SIZE: u32 = 64;

    /// The sequence header for an image with 8 bits and 4:2:0.
    const SEQUENCE_HEADER: [u8; 10] = [0x12, 0, 0x0a, 6, 0x18, 0x15, 0x7f, 0xfd, 0xb1, 8];

    /// What a sample of [`TestCodec`] has after the header.
    #[derive(Debug, PartialEq)]
    struct Sample {
        /// The luma or alpha sample at the top left
        first: u8,
        /// The one at the bottom right
        last: u8,
        width: u8,
        height: u8,
        quality: u8,
        tile_columns_log2: u8,
        /// Makes the sample larger, like an image with more details
        padding: usize,
    }

    impl Sample {
        const SIZE: usize = SEQUENCE_HEADER.len() + 6;

        fn new(bytes: &[u8]) -> Self {
            assert!(bytes.starts_with(&SEQUENCE_HEADER));
            let (settings, padding) = bytes[SEQUENCE_HEADER.len()..].split_at(6);
            Self {
                first: settings[0],
                last: settings[1],
                width: settings[2],
                height: settings[3],
                quality: settings[4],
                tile_columns_log2: settings[5],
                padding: padding.len(),
            }
        }
    }

    /// A codec that stores some samples and settings instead of the image. An image with the
    /// value 13 is an error.
    struct TestCodec;

    impl ImageEncoder for TestCodec {
        fn encode(
            &mut self,
            image: &Image,
            settings: &ImageSettings,
            diag: &mut Diagnostics,
            output: &mut Vec<EncodedSample>,
        ) -> Result<(), ErrorCode> {
            let (width, height) = image.size();
            let channel = match settings.is_alpha {
                true => Channel::A,
                false => Channel::Y,
            };
            let plane = image.plane(channel).unwrap();
            let first = plane.row_u8(0).unwrap()[0];
            let last = plane.row_u8(height - 1).unwrap()[width as usize - 1];
            if first == 13 {
                diag.report("!");
                return Err(ErrorCode::UnknownError);
            }
            let mut data = SEQUENCE_HEADER.to_vec();
            data.extend([first, last, width as u8, height as u8]);
            data.extend([settings.quality as u8, settings.tile_columns_log2 as u8]);
            data.resize(data.len() + settings.fixed.speed.max(0) as usize, 0);
            output.push(EncodedSample {
                data,
                is_sync: output.is_empty() || settings.force_keyframe,
            });
            Ok(())
        }

        fn finish(
            &mut self,
            _: &mut Diagnostics,
            _: &mut Vec<EncodedSample>,
        ) -> Result<(), ErrorCode> {
            Ok(())
        }
    }

    /// An encoder with [`TestCodec`].
    struct TestEncoder(Encoder);

    impl TestEncoder {
        fn new() -> Self {
            let mut encoder = Self(Encoder::default());
            encoder.fixed().timescale = 30;
            encoder
        }

        fn settings(&mut self) -> &mut Settings {
            &mut self.0.settings
        }

        fn fixed(&mut self) -> &mut FixedSettings {
            &mut self.0.settings.fixed
        }

        fn add_with(
            &mut self,
            image: &Image,
            duration: u64,
            flags: AddImageFlags,
        ) -> Result<(), ErrorCode> {
            // These are the steps of `add_image`, but with another codec.
            let frame = self.0.prepare(image, flags)?;
            for item in &mut self.0.data.items {
                if let Content::Image(image) = &mut item.content {
                    image.codec = Box::new(TestCodec);
                }
            }
            self.0.encode(image, flags, frame)?;
            self.0.data.durations.push(duration);
            Ok(())
        }

        fn add(&mut self, image: &Image) -> Result<(), ErrorCode> {
            self.add_with(image, 1, AddImageFlags::NONE)
        }

        fn finish(&mut self) -> Result<File, ErrorCode> {
            self.0.finish().map(File::new)
        }

        fn message(&self) -> String {
            self.0.diag.message().unwrap_or_default()
        }
    }

    /// A file and the decoder that has read it.
    struct File {
        bytes: Vec<u8>,
        decoder: Decoder<'static>,
    }

    impl File {
        fn new(bytes: Vec<u8>) -> Self {
            let mut decoder = Decoder::default();
            decoder.set_input(Some(Input::from_source(bytes.clone())));
            assert_eq!(decoder.parse(), Ok(()));
            Self { bytes, decoder }
        }

        fn data(&self) -> &DecoderData<'static> {
            self.decoder.data.as_ref().unwrap()
        }

        fn image(&self) -> &Image {
            &self.data().image
        }

        /// The data for an image, which can also contain what is between its items.
        fn extent(&self, index: u32) -> &[u8] {
            let extent = self.data().image_extent(index).unwrap();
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

    /// An image whose samples all have the value.
    fn image_with_size((width, height): (u32, u32), value: u8, alpha: Option<u8>) -> Image {
        let mut image = Image::new(width, height, 8, PixelFormat::Yuv420);
        let planes = match alpha {
            Some(_) => Planes::ALL,
            None => Planes::YUV,
        };
        image.allocate_planes(planes).unwrap();
        let values = [value, 128, 128, alpha.unwrap_or(0)];
        for (samples, value) in image.samples_mut().into_iter().zip(values) {
            if let Some(SamplesMut::U8(samples)) = samples {
                samples.fill(value);
            }
        }
        image
    }

    fn image(value: u8, alpha: Option<u8>) -> Image {
        image_with_size((SIZE, SIZE), value, alpha)
    }

    fn set_transforms(image: &mut Image) {
        image.transforms = Transforms {
            pixel_aspect_ratio: Some(PixelAspectRatio {
                h_spacing: 1,
                v_spacing: 2,
            }),
            clean_aperture: Some(CleanAperture {
                width_n: 32,
                width_d: 1,
                height_n: 32,
                height_d: 1,
                horiz_off_n: 0,
                horiz_off_d: 1,
                vert_off_n: 0,
                vert_off_d: 1,
            }),
            rotation: Some(Rotation { angle: 3 }),
            mirror: Some(Mirror { axis: 1 }),
        };
        image.content_light_level = ContentLightLevelInfo {
            max_cll: 1000,
            max_pall: 400,
        };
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
            primaries: ColorPrimaries::BT2020,
            transfer: TransferCharacteristics::PQ,
            matrix: MatrixCoefficients::BT2020_NCL,
            range: YuvRange::Limited,
        };
        source.set_color(color);
        let mut encoder = TestEncoder::new();
        encoder.settings().quality_alpha = 30;
        encoder.settings().tile_columns_log2 = 9;
        encoder.add(&source).unwrap();
        let file = encoder.finish().unwrap();
        let decoded = file.image();
        assert_eq!(decoded.size(), (SIZE, SIZE));
        assert_eq!(decoded.icc(), b"profile");
        assert_eq!(decoded.exif(), EXIF);
        assert_eq!(decoded.xmp(), b"<x/>");
        assert!(decoded.color == color);
        assert!(decoded.transforms == source.transforms);
        assert_eq!(
            (
                decoded.content_light_level.max_cll,
                decoded.content_light_level.max_pall
            ),
            (1000, 400)
        );
        assert!(decoded.is_premultiplied);
        assert!(file.decoder.info.has_alpha);
        // Alpha is before color.
        let samples = file.samples(0);
        let values: Vec<_> = samples
            .iter()
            .map(|sample| (sample.first, sample.quality))
            .collect();
        assert_eq!(values, [(60, 30), (50, 51)]);
        assert_eq!(samples[0].tile_columns_log2, 6);
        let statistics = encoder.0.io_stats;
        assert_eq!(statistics.color_obu_size, Sample::SIZE);
        assert_eq!(statistics.alpha_obu_size, Sample::SIZE);
    }

    #[test]
    fn equal_data_is_in_the_file_only_once() {
        let mut encoder = TestEncoder::new();
        let mut source = image(7, Some(7));
        source.set_xmp(b"xmp").unwrap();
        encoder.add(&source).unwrap();
        let file = encoder.finish().unwrap();
        assert_eq!(file.samples(0).len(), 1);
        // The statistics count what is in the file.
        assert_eq!(encoder.0.io_stats.alpha_obu_size, Sample::SIZE);
        assert_eq!(encoder.0.io_stats.color_obu_size, 0);
        // The file is the same each time.
        assert_eq!(encoder.finish().unwrap().bytes, file.bytes);
    }

    #[test]
    fn a_single_image_needs_no_alpha_if_it_is_opaque() {
        for (alpha, expected) in [(255, vec![1]), (254, vec![254, 1])] {
            let mut encoder = TestEncoder::new();
            let source = image(1, Some(alpha));
            let flags = AddImageFlags::SINGLE;
            encoder.add_with(&source, 1, flags).unwrap();
            let file = encoder.finish().unwrap();
            let values: Vec<_> = file.samples(0).iter().map(|sample| sample.first).collect();
            assert_eq!(values, expected);

            // There is only one image, and only one with the flag.
            let result = encoder.add_with(&source, 1, flags);
            assert_eq!(result, Err(ErrorCode::EncodeColorFailed));
        }
    }

    #[test]
    fn a_track_has_the_properties_of_the_image() {
        let mut encoder = TestEncoder::new();
        encoder.fixed().repetition_count = 4;
        let keyframe = AddImageFlags::FORCE_KEYFRAME;
        let durations = [10, 10, 20, 1];
        for (index, duration) in (0..).zip(durations) {
            let mut source = image(index, Some(100 + index));
            set_transforms(&mut source);
            source.set_xmp(b"<x/>").unwrap();
            let flags = if index == 2 {
                keyframe
            } else {
                AddImageFlags::NONE
            };
            encoder.add_with(&source, duration, flags).unwrap();
        }
        let file = encoder.finish().unwrap();
        assert!(file.bytes[4..].starts_with(b"ftypavis"));
        assert!(!file.contains(b"avio"));
        let info = &file.decoder.info;
        assert_eq!(info.count, 4);
        assert_eq!(info.repetition_count, 4);
        assert_eq!(info.timescale, 30);
        assert_eq!(info.duration_in_timescales, 41);
        assert!(info.has_alpha);
        let mut expected = image(0, None);
        set_transforms(&mut expected);
        assert!(file.image().transforms == expected.transforms);
        assert_eq!(file.image().content_light_level.max_cll, 1000);
        assert_eq!(file.image().xmp(), b"<x/>");
        for (index, duration) in (0..).zip(durations) {
            let timing = file.decoder.image_timing(index).unwrap();
            assert_eq!(timing.duration_in_timescales, duration);
            // The third image needs no other one, neither for color nor for alpha.
            let samples = file.samples(index);
            let first = if index < 2 { 0 } else { 2 };
            assert_eq!(samples[0].first, 100 + first);
            assert_eq!(samples.last().unwrap().first, index as u8);
        }
    }

    #[test]
    fn a_sequence_of_keyframes_has_its_own_brand() {
        let mut encoder = TestEncoder::new();
        for value in 0..2 {
            let flags = AddImageFlags::FORCE_KEYFRAME;
            encoder.add_with(&image(value, None), 1, flags).unwrap();
        }
        let file = encoder.finish().unwrap();
        assert!(file.contains(b"avio"));
        assert!(!file.contains(b"stss"));
        assert_eq!(
            file.decoder.info.repetition_count,
            REPETITION_COUNT_INFINITE
        );
    }

    #[test]
    fn layers_of_alpha_and_color_alternate() {
        let mut encoder = TestEncoder::new();
        encoder.fixed().extra_layer_count = 1;
        for (value, size) in [(1, 0), (2, 5)] {
            encoder.fixed().speed = 4;
            encoder.settings().quality = 10 * i32::from(value) + size;
            encoder.add(&image(value, Some(100 + value))).unwrap();
        }
        let file = encoder.finish().unwrap();
        assert_eq!(
            file.decoder.info.progressive_state,
            ProgressiveState::Available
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
        let mut encoder = TestEncoder::new();
        encoder.fixed().extra_layer_count = 2;
        encoder.add(&image(1, None)).unwrap();
        let result = encoder.finish().err();
        assert_eq!(result, Some(ErrorCode::InvalidArgument));
        assert!(encoder.message().ends_with("but got 1 frames."));
    }

    #[test]
    fn a_codec_can_fail() {
        let mut encoder = TestEncoder::new();
        assert_eq!(
            encoder.add(&image(13, None)),
            Err(ErrorCode::EncodeColorFailed)
        );
        assert_eq!(encoder.message(), "!");
        // The items are there, but not the image.
        assert_eq!(encoder.add(&image(1, Some(2))), Ok(()));
        let mut encoder = TestEncoder::new();
        let result = encoder.add(&image(1, Some(13)));
        assert_eq!(result, Err(ErrorCode::EncodeAlphaFailed));
        assert_eq!(encoder.finish().err(), Some(ErrorCode::EncodeColorFailed));
        assert_eq!(encoder.message(), "");
    }

    #[test]
    fn an_encoder_without_images_makes_no_file() {
        let mut encoder = TestEncoder::new();
        assert_eq!(encoder.finish().err(), Some(ErrorCode::NoContent));
        let empty = Image::new(0, 0, 8, PixelFormat::Yuv420);
        assert_eq!(encoder.add(&empty), Err(ErrorCode::NoContent));
        assert_eq!(
            encoder.add(&Image::default()),
            Err(ErrorCode::UnsupportedDepth)
        );
    }

    #[test]
    fn some_settings_cannot_change() {
        let mut encoder = TestEncoder::new();
        encoder.add(&image(1, None)).unwrap();
        encoder.fixed().timescale = 31;
        let result = encoder.add(&image(1, None));
        assert_eq!(result, Err(ErrorCode::CannotChangeSetting));
        encoder.fixed().timescale = 30;
        let result = encoder.add(&image_with_size((64, 32), 1, None));
        assert_eq!(result, Err(ErrorCode::InvalidArgument));
        encoder.settings().quality = 3;
        encoder.add(&image(1, None)).unwrap();
    }

    #[test]
    fn the_codec_gets_what_has_changed() {
        let mut settings = Settings::default();
        let last = FrameSettings::new(&settings, (SIZE, SIZE));
        assert_eq!((last.quality, last.quality_alpha), (51, 51));
        let changes = |settings: &Settings, last, category| {
            let settings = FrameSettings::new(settings, (SIZE, SIZE));
            settings.changes(last, category)
        };
        let nothing = Changes::default();
        assert_eq!(changes(&settings, None, ItemCategory::Color), nothing);
        assert_eq!(
            changes(&settings, Some(&last), ItemCategory::Color),
            nothing
        );
        settings.quality_alpha = 20;
        settings.tile_rows_log2 = 2;
        let tiles = Changes {
            tile_rows: true,
            ..nothing
        };
        assert_eq!(changes(&settings, Some(&last), ItemCategory::Color), tiles);
        let expected = Changes {
            quality: true,
            ..tiles
        };
        assert_eq!(
            changes(&settings, Some(&last), ItemCategory::Alpha),
            expected
        );
    }

    #[test]
    fn options_can_be_replaced_and_removed() {
        let mut encoder = Encoder::default();
        for (key, value) in [
            (c"a", Some(c"1")),
            (c"b", Some(c"2")),
            (c"c", Some(c"3")),
            (c"a", Some(c"4")),
            (c"b", None),
            (c"d", None),
        ] {
            encoder.set_option(key, value);
        }
        let options = encoder.options.iter();
        let options: Vec<_> = options
            .map(|option| (&*option.key, &*option.value))
            .collect();
        assert_eq!(options, [(c"a", c"4"), (c"c", c"3")]);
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
        let mut encoder = TestEncoder::new();
        let mut source = image(1, Some(2));
        source.set_xmp(b"<x/>").unwrap();
        encoder.add(&source).unwrap();
        let small = encoder.finish().unwrap();
        encoder.0.data.last_id = 0x1_0000;
        let large = encoder.finish().unwrap();
        for (file, versions) in [(&small, [0, 0, 0, 2, 0, 0]), (&large, [1, 2, 1, 3, 1, 1])] {
            let boxes = [b"pitm", b"iloc", b"iinf", b"infe", b"iref", b"ipma"];
            for (box_type, version) in boxes.into_iter().zip(versions) {
                assert!(file.contains(&[box_type.as_slice(), &[version]].concat()));
            }
            assert_eq!(file.image().xmp(), b"<x/>");
            assert!(file.decoder.info.has_alpha);
            let values: Vec<_> = file.samples(0).iter().map(|sample| sample.first).collect();
            assert_eq!(values, [2, 1]);
        }
        assert!(small.bytes.len() < large.bytes.len());
    }

    #[test]
    fn a_sequence_writes_configured_timestamps() {
        const SECONDS_TO_UNIX_EPOCH: u64 = 2_082_844_800;

        let check_boxes = |file: &File, creation: u64, modification: u64| {
            let expected = [
                (creation + SECONDS_TO_UNIX_EPOCH).to_be_bytes(),
                (modification + SECONDS_TO_UNIX_EPOCH).to_be_bytes(),
            ]
            .concat();
            for header in [
                b"mvhd\x01\0\0\0".as_slice(),
                b"tkhd\x01\0\0\x01".as_slice(),
                b"mdhd\x01\0\0\0".as_slice(),
            ] {
                let mut pattern = header.to_vec();
                pattern.extend_from_slice(&expected);
                assert!(
                    file.contains(&pattern),
                    "missing expected timestamps in {:?}",
                    core::str::from_utf8(&header[..4])
                );
            }
        };

        // Explicit creation and modification times, changed between frames.
        let mut encoder = TestEncoder::new();
        encoder.settings().creation_time = 10;
        encoder.settings().modification_time = 20;
        encoder.add(&image(1, Some(100))).unwrap();
        encoder.settings().creation_time = 1_700_000_000;
        encoder.settings().modification_time = 1_700_000_123;
        encoder.add(&image(2, Some(101))).unwrap();
        let file = encoder.finish().unwrap();
        check_boxes(&file, 1_700_000_000, 1_700_000_123);

        // creation_time == 0 inherits a non-zero modification_time.
        let mut encoder = TestEncoder::new();
        encoder.settings().modification_time = 42;
        encoder.add(&image(1, None)).unwrap();
        encoder.add(&image(2, None)).unwrap();
        let file = encoder.finish().unwrap();
        check_boxes(&file, 42, 42);
    }
}
