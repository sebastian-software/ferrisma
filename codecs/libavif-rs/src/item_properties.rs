// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/write.c.

//! The properties of the images that the encoder writes. In an item, they are descriptive
//! properties before transformative ones. A track has some of them in its sample entry.

#![forbid(unsafe_code)]
#![warn(nonstandard_style, unused, clippy::all)]

use crate::avif::{ErrorCode, MAX_AV1_LAYER_COUNT};
use crate::boxes::{CodecConfiguration, Nclx, URN_ALPHA0};
use crate::colr::YuvRange;
use crate::encoder::{CodedImage, Content, EncoderData, Item};
use crate::image::{Image, PixelFormat};
use crate::stream::write_part;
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
    pub fn new(data: &EncoderData) -> Result<Self, ErrorCode> {
        let mut properties = Self {
            boxes: Vec::new(),
            associations: vec_with_capacity(data.items.len())?,
        };
        for item in &data.items {
            let mut associations = Vec::new();
            write_item(data, item, &mut |property| {
                push(&mut associations, properties.add(property)?)?;
                Ok(())
            })?;
            properties.associations.push(associations);
        }
        Ok(properties)
    }

    fn add(&mut self, property: PropertyBox) -> Result<Association, ErrorCode> {
        let PropertyBox {
            bytes,
            is_essential,
        } = property;
        let position = self.boxes.iter().position(|other| *other == bytes);
        let position = position.unwrap_or(self.boxes.len());
        let index = u8::try_from(position + 1)
            .ok()
            .filter(|index| *index <= MAX_INDEX)
            .ok_or(ErrorCode::InvalidArgument)?;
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
type Sink<'a> = dyn FnMut(PropertyBox) -> Result<(), ErrorCode> + 'a;

fn descriptive(add: &mut Sink, bytes: Result<Vec<u8>, ErrorCode>) -> Result<(), ErrorCode> {
    add(PropertyBox {
        bytes: bytes?,
        is_essential: false,
    })
}

fn essential(add: &mut Sink, bytes: Result<Vec<u8>, ErrorCode>) -> Result<(), ErrorCode> {
    add(PropertyBox {
        bytes: bytes?,
        is_essential: true,
    })
}

fn write_item(data: &EncoderData, item: &Item, add: &mut Sink) -> Result<(), ErrorCode> {
    let Content::Image(coded_image) = &item.content else {
        // Metadata
        return Ok(());
    };
    let image = &data.metadata;
    let is_alpha = item.category.is_alpha();
    let (width, height) = image.size();
    descriptive(add, spatial_extents(width, height))?;
    let is_monochrome = is_alpha || image.format == PixelFormat::Yuv400;
    let channel_count = if is_monochrome { 1 } else { 3 };
    descriptive(add, pixel_information(channel_count, image.depth as u8))?;
    if let Some(configuration) = item.configuration()? {
        essential(add, codec_configuration(&configuration))?;
    }
    if is_alpha {
        descriptive(add, auxiliary_type(b"auxC"))?;
    } else {
        write_color(image, add)?;
        write_light_level(image, add)?;
    }
    if coded_image.extra_layer_count > 0 {
        descriptive(add, layer_sizes(coded_image))?;
    }
    write_transforms(image, add)
}

/// The properties for the sample entry of a track with color.
pub(crate) fn write_track_properties(image: &Image, add: &mut Sink) -> Result<(), ErrorCode> {
    write_color(image, add)?;
    write_light_level(image, add)?;
    write_transforms(image, add)
}

/// HEIF Section 6.5.5.1 (Amendment 3) allows one `colr` box for each type of the content, so
/// the code points are always there, also after an ICC profile.
fn write_color(image: &Image, add: &mut Sink) -> Result<(), ErrorCode> {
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
    descriptive(add, colour_code_points(&image.color))?;
    write_aspect_ratio(image, add)
}

fn write_aspect_ratio(image: &Image, add: &mut Sink) -> Result<(), ErrorCode> {
    let Some(pasp) = image.transforms.pixel_aspect_ratio else {
        return Ok(());
    };
    let bytes = write_part(|w| {
        w.write_box(b"pasp", |w| {
            w.write_u32(pasp.h_spacing)?;
            w.write_u32(pasp.v_spacing)
        })
    });
    descriptive(add, bytes)
}

fn write_light_level(image: &Image, add: &mut Sink) -> Result<(), ErrorCode> {
    let clli = image.content_light_level;
    if clli.max_cll == 0 && clli.max_pall == 0 {
        return Ok(());
    }
    let bytes = write_part(|w| {
        w.write_box(b"clli", |w| {
            w.write_u16(clli.max_cll)?;
            w.write_u16(clli.max_pall)
        })
    });
    descriptive(add, bytes)
}

fn write_transforms(image: &Image, add: &mut Sink) -> Result<(), ErrorCode> {
    let transforms = image.transforms;
    if let Some(clap) = transforms.clean_aperture {
        let values = [
            clap.width_n,
            clap.width_d,
            clap.height_n,
            clap.height_d,
            clap.horiz_off_n,
            clap.horiz_off_d,
            clap.vert_off_n,
            clap.vert_off_d,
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

fn spatial_extents(width: u32, height: u32) -> Result<Vec<u8>, ErrorCode> {
    write_part(|w| {
        w.write_full_box(b"ispe", (0, 0), |w| {
            w.write_u32(width)?;
            w.write_u32(height)
        })
    })
}

fn pixel_information(channel_count: u8, depth: u8) -> Result<Vec<u8>, ErrorCode> {
    write_part(|w| {
        w.write_full_box(b"pixi", (0, 0), |w| {
            w.write_u8(channel_count)?;
            (0..channel_count).try_for_each(|_| w.write_u8(depth))
        })
    })
}

fn colour_code_points(color: &Nclx) -> Result<Vec<u8>, ErrorCode> {
    write_part(|w| {
        w.write_box(b"colr", |w| {
            w.write(b"nclx")?;
            w.write_u16(color.primaries.0)?;
            w.write_u16(color.transfer.0)?;
            w.write_u16(color.matrix.0)?;
            w.write_bits((color.range == YuvRange::Full).into(), 1)?;
            w.write_bits(0, 7)
        })
    })
}

/// The type of an image with alpha. In a track, the box has another type.
pub(crate) fn auxiliary_type(box_type: &[u8; 4]) -> Result<Vec<u8>, ErrorCode> {
    write_part(|w| {
        w.write_full_box(box_type, (0, 0), |w| {
            w.write(URN_ALPHA0.to_bytes_with_nul())
        })
    })
}

/// The sizes of all layers but the last one.
fn layer_sizes(image: &CodedImage) -> Result<Vec<u8>, ErrorCode> {
    let mut sizes = [0; MAX_AV1_LAYER_COUNT as usize - 1];
    let samples = image.samples.iter().take(image.extra_layer_count as usize);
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
    configuration: &CodecConfiguration,
) -> Result<Vec<u8>, ErrorCode> {
    let fields = [
        (1, 1), // marker
        (1, 7), // version
        (configuration.seq_profile, 3),
        (configuration.seq_level_idx_0, 5),
        (configuration.seq_tier_0, 1),
        (configuration.high_bitdepth, 1),
        (configuration.twelve_bit, 1),
        (configuration.monochrome, 1),
        (configuration.chroma_subsampling_x, 1),
        (configuration.chroma_subsampling_y, 1),
        (configuration.chroma_sample_position, 2),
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
