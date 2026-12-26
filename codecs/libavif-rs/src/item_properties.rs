// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/write.c.

//! The properties of the images that the encoder writes. In an item, they are descriptive
//! properties before transformative ones. A track has some of them in its sample entry.

#![forbid(unsafe_code)]
#![warn(nonstandard_style, unused, clippy::all)]

use crate::boxes::Nclx;
use crate::encoder::{CodedImage, Content, EncoderData, Item};
use crate::source::ImageView;
use crate::stream::write_part;
use crate::tiles::is_alpha;
use crate::types::*;
use crate::utils::{push, vec_with_capacity};

/// The highest index of a property in an association without the flag for large ones.
const MAX_INDEX: u8 = 0x7f;

/// A box with a property.
pub(crate) struct PropertyBox {
    pub bytes: Vec<u8>,
    /// Whether a reader must know the property to show the image
    pub is_essential: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct Association {
    /// The position in the list of all properties, from one to [`MAX_INDEX`]
    pub index: u8,
    pub is_essential: bool,
}

/// The properties of all items. Items share those that are equal.
pub(crate) struct ItemProperties {
    pub boxes: Vec<Vec<u8>>,
    /// The properties of each item
    pub associations: Vec<Vec<Association>>,
}

impl ItemProperties {
    pub fn new(data: &EncoderData, recipe: avifSampleTransformRecipe) -> Result<Self, avifResult> {
        let mut properties = Self {
            boxes: Vec::new(),
            associations: vec_with_capacity(data.items.len())?,
        };
        for item in &data.items {
            let associations = match properties.of_similar_cell(data, item) {
                Some(associations) => {
                    let mut copy = vec_with_capacity(associations.len())?;
                    copy.extend_from_slice(associations);
                    copy
                }
                None => {
                    let mut associations = Vec::new();
                    write_item(data, item, recipe, &mut |property| {
                        push(&mut associations, properties.add(property)?)?;
                        Ok(())
                    })?;
                    associations
                }
            };
            properties.associations.push(associations);
        }
        Ok(properties)
    }

    /// The properties of another cell of the same grid. All cells have the same ones, unless
    /// they have layers, whose sizes are properties.
    fn of_similar_cell(&self, data: &EncoderData, item: &Item) -> Option<&[Association]> {
        let has_layers = |item: &Item| {
            item.coded_image()
                .is_some_and(|image| image.extra_layer_count != 0)
        };
        let grid = data.items.get(item.derived_image? as usize - 1)?;
        if grid.grid.is_none() || has_layers(item) {
            return None;
        }
        let mut items = data.items.iter().zip(&self.associations);
        let (_, associations) = items
            .find(|(other, _)| other.derived_image == item.derived_image && !has_layers(other))?;
        Some(associations)
    }

    fn add(&mut self, property: PropertyBox) -> Result<Association, avifResult> {
        let PropertyBox {
            bytes,
            is_essential,
        } = property;
        let position = self.boxes.iter().position(|other| *other == bytes);
        let position = position.unwrap_or(self.boxes.len());
        let index = u8::try_from(position + 1)
            .ok()
            .filter(|index| *index <= MAX_INDEX)
            .ok_or(AVIF_RESULT_INVALID_ARGUMENT)?;
        if position == self.boxes.len() {
            push(&mut self.boxes, bytes)?;
        }
        Ok(Association {
            index,
            is_essential,
        })
    }
}

/// What gets the properties one after the other.
type Sink<'a> = dyn FnMut(PropertyBox) -> Result<(), avifResult> + 'a;

fn descriptive(add: &mut Sink, bytes: Result<Vec<u8>, avifResult>) -> Result<(), avifResult> {
    add(PropertyBox {
        bytes: bytes?,
        is_essential: false,
    })
}

fn essential(add: &mut Sink, bytes: Result<Vec<u8>, avifResult>) -> Result<(), avifResult> {
    add(PropertyBox {
        bytes: bytes?,
        is_essential: true,
    })
}

fn write_item(
    data: &EncoderData,
    item: &Item,
    recipe: avifSampleTransformRecipe,
    add: &mut Sink,
) -> Result<(), avifResult> {
    let image = data.metadata.view();
    let is_tone_mapped = &item.item_type == b"tmap";
    let coded_image = match &item.content {
        Content::Image(image) => Some(image),
        Content::Payload(_)
            if item.grid.is_some() || is_tone_mapped || &item.item_type == b"sato" =>
        {
            None
        }
        // Metadata
        Content::Payload(_) => return Ok(()),
    };
    let item_image = if is_tone_mapped {
        data.alternate_metadata.view()
    } else if item.category == AVIF_ITEM_GAIN_MAP {
        image.gain_map_image().ok_or(AVIF_RESULT_INTERNAL_ERROR)?
    } else {
        image
    };
    let (width, height) = match &item.grid {
        Some(grid) => (grid.width, grid.height),
        None => item_image.size(),
    };
    descriptive(add, spatial_extents(width, height))?;

    let depth = depth(item.category, item_image.depth as u8, recipe)?;
    let has_pixel_information = !is_tone_mapped
        || image
            .gain_map()
            .is_none_or(|gain_map| gain_map.altDepth != 0 || gain_map.altPlaneCount != 0);
    if has_pixel_information {
        let is_monochrome =
            is_alpha(item.category) || item_image.yuvFormat == AVIF_PIXEL_FORMAT_YUV400;
        let channel_count = if is_monochrome { 1 } else { 3 };
        descriptive(add, pixel_information(channel_count, depth))?;
    }
    if let Some(configuration) = item.configuration()? {
        essential(add, codec_configuration(&configuration))?;
    }

    let category = item.category;
    if is_alpha(category) {
        descriptive(add, auxiliary_type(b"auxC"))?;
    } else if category == AVIF_ITEM_COLOR {
        write_color(item_image, add)?;
        write_light_level(item_image, add)?;
    } else if category == AVIF_ITEM_GAIN_MAP {
        descriptive(add, colour_code_points(&item_image.color()))?;
        write_aspect_ratio(image, add)?;
    }
    if let Some(coded_image) = coded_image.filter(|image| image.extra_layer_count > 0) {
        descriptive(add, layer_sizes(coded_image))?;
    }
    for property in item_image.opaque_properties() {
        let bytes = write_part(|w| {
            w.write_box(property.box_type, |w| {
                if property.box_type == b"uuid" {
                    w.write(property.user_type)?;
                }
                w.write(property.content)
            })
        });
        descriptive(add, bytes)?;
    }

    match category {
        AVIF_ITEM_COLOR | AVIF_ITEM_ALPHA => write_transforms(item_image, add),
        AVIF_ITEM_GAIN_MAP => {
            // The base image and the gain map have the same transforms, and the image that is
            // computed from both has none. The API has only one place for them. The AV1 Image
            // File Format does not allow transforms of the inputs yet, but the alternatives
            // are worse: samples that are already rotated, or a base image that looks
            // different alone.
            if image.transforms().clean_aperture.is_some() && image.size() == item_image.size() {
                return Err(AVIF_RESULT_NOT_IMPLEMENTED);
            }
            if item_image.transformFlags != AVIF_TRANSFORM_NONE {
                return Err(AVIF_RESULT_ENCODE_GAIN_MAP_FAILED);
            }
            write_transforms(image, add)
        }
        _ => Ok(()),
    }
}

/// The depth of an item, if the image that it belongs to has `depth` bits.
fn depth(
    category: avifItemCategory,
    depth: u8,
    recipe: avifSampleTransformRecipe,
) -> Result<u8, avifResult> {
    match (recipe, category) {
        (AVIF_SAMPLE_TRANSFORM_NONE, _) => Ok(depth),
        (
            AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_8B_8B
            | AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_4B
            | AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_8B_OVERLAP_4B,
            AVIF_ITEM_SAMPLE_TRANSFORM,
        ) if depth == 16 => Ok(16),
        (AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_8B_8B, category)
            if category != AVIF_ITEM_SAMPLE_TRANSFORM =>
        {
            Ok(8)
        }
        (
            AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_4B
            | AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_8B_OVERLAP_4B,
            category,
        ) => match category {
            AVIF_ITEM_COLOR | AVIF_ITEM_ALPHA => Ok(12),
            AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR | AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA => {
                Ok(8)
            }
            _ => Err(AVIF_RESULT_INTERNAL_ERROR),
        },
        (AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_8B_8B, _) => Err(AVIF_RESULT_INTERNAL_ERROR),
        _ => Err(AVIF_RESULT_NOT_IMPLEMENTED),
    }
}

/// The properties for the sample entry of a track with color.
pub(crate) fn write_track_properties(image: ImageView, add: &mut Sink) -> Result<(), avifResult> {
    write_color(image, add)?;
    write_light_level(image, add)?;
    write_transforms(image, add)
}

/// HEIF Section 6.5.5.1 (Amendment 3) allows one `colr` box for each type of the content, so
/// the code points are always there, also after an ICC profile.
fn write_color(image: ImageView, add: &mut Sink) -> Result<(), avifResult> {
    let icc = image.icc();
    if !icc.is_empty() {
        let bytes = write_part(|w| {
            w.write_box(b"colr", |w| {
                w.write(b"prof")?;
                w.write(icc)
            })
        });
        descriptive(add, bytes)?;
    }
    descriptive(add, colour_code_points(&image.color()))?;
    write_aspect_ratio(image, add)
}

fn write_aspect_ratio(image: ImageView, add: &mut Sink) -> Result<(), avifResult> {
    let Some(pasp) = image.transforms().pixel_aspect_ratio else {
        return Ok(());
    };
    let bytes = write_part(|w| {
        w.write_box(b"pasp", |w| {
            w.write_u32(pasp.hSpacing)?;
            w.write_u32(pasp.vSpacing)
        })
    });
    descriptive(add, bytes)
}

fn write_light_level(image: ImageView, add: &mut Sink) -> Result<(), avifResult> {
    let clli = image.clli;
    if clli.maxCLL == 0 && clli.maxPALL == 0 {
        return Ok(());
    }
    let bytes = write_part(|w| {
        w.write_box(b"clli", |w| {
            w.write_u16(clli.maxCLL)?;
            w.write_u16(clli.maxPALL)
        })
    });
    descriptive(add, bytes)
}

fn write_transforms(image: ImageView, add: &mut Sink) -> Result<(), avifResult> {
    let transforms = image.transforms();
    if let Some(clap) = transforms.clean_aperture {
        let values = [
            clap.widthN,
            clap.widthD,
            clap.heightN,
            clap.heightD,
            clap.horizOffN,
            clap.horizOffD,
            clap.vertOffN,
            clap.vertOffD,
        ];
        let bytes = write_part(|w| {
            w.write_box(b"clap", |w| {
                values.iter().try_for_each(|value| w.write_u32(*value))
            })
        });
        essential(add, bytes)?;
    }
    if let Some(irot) = transforms.rotation {
        let bytes = write_part(|w| w.write_box(b"irot", |w| w.write_u8(irot.angle & 3)));
        essential(add, bytes)?;
    }
    if let Some(imir) = transforms.mirror {
        let axis = (imir.axis != 0).into();
        essential(
            add,
            write_part(|w| w.write_box(b"imir", |w| w.write_u8(axis))),
        )?;
    }
    Ok(())
}

fn spatial_extents(width: u32, height: u32) -> Result<Vec<u8>, avifResult> {
    write_part(|w| {
        w.write_full_box(b"ispe", (0, 0), |w| {
            w.write_u32(width)?;
            w.write_u32(height)
        })
    })
}

fn pixel_information(channel_count: u8, depth: u8) -> Result<Vec<u8>, avifResult> {
    write_part(|w| {
        w.write_full_box(b"pixi", (0, 0), |w| {
            w.write_u8(channel_count)?;
            (0..channel_count).try_for_each(|_| w.write_u8(depth))
        })
    })
}

fn colour_code_points(color: &Nclx) -> Result<Vec<u8>, avifResult> {
    write_part(|w| {
        w.write_box(b"colr", |w| {
            w.write(b"nclx")?;
            w.write_u16(color.primaries)?;
            w.write_u16(color.transfer)?;
            w.write_u16(color.matrix)?;
            w.write_bits((color.range == AVIF_RANGE_FULL).into(), 1)?;
            w.write_bits(0, 7)
        })
    })
}

/// The type of an image with alpha. In a track, the box has another type.
pub(crate) fn auxiliary_type(box_type: &[u8; 4]) -> Result<Vec<u8>, avifResult> {
    write_part(|w| {
        w.write_full_box(box_type, (0, 0), |w| {
            w.write(AVIF_URN_ALPHA0.to_bytes_with_nul())
        })
    })
}

/// The sizes of all layers but the last one.
fn layer_sizes(image: &CodedImage) -> Result<Vec<u8>, avifResult> {
    let mut sizes = [0; AVIF_MAX_AV1_LAYER_COUNT as usize - 1];
    let samples = image
        .output
        .samples()
        .take(image.extra_layer_count as usize);
    for (size, sample) in sizes.iter_mut().zip(samples) {
        *size = sample.data.len() as u32;
    }
    let is_large = sizes.iter().any(|size| *size > 0xffff);
    write_part(|w| {
        w.write_box(b"a1lx", |w| {
            w.write_u8(is_large.into())?;
            sizes.iter().try_for_each(|size| {
                if is_large {
                    w.write_u32(*size)
                } else {
                    w.write_u16(*size as u16)
                }
            })
        })
    })
}

// AV1 Codec ISO Media File Format Binding v1.2.0, Section 2.3.3. The AV1 Image File Format
// says that there is no need for OBUs in the box.
pub(crate) fn codec_configuration(
    configuration: &avifCodecConfigurationBox,
) -> Result<Vec<u8>, avifResult> {
    let fields = [
        (1, 1), // marker
        (1, 7), // version
        (configuration.seqProfile, 3),
        (configuration.seqLevelIdx0, 5),
        (configuration.seqTier0, 1),
        (configuration.highBitdepth, 1),
        (configuration.twelveBit, 1),
        (configuration.monochrome, 1),
        (configuration.chromaSubsamplingX, 1),
        (configuration.chromaSubsamplingY, 1),
        (configuration.chromaSamplePosition, 2),
        (0, 3), // reserved
        (0, 1), // initial_presentation_delay_present
        (0, 4), // reserved
    ];
    write_part(|w| {
        w.write_box(b"av1C", |w| {
            fields
                .iter()
                .try_for_each(|(value, bits)| w.write_bits((*value).into(), *bits))
        })
    })
}
