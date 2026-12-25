// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/read.c.

//! The items in a `meta` box, and the questions that the decoder has about them.
//!
//! The messages in the diagnostics are those of the C code. After an error, the metadata
//! has what was read before, like in C.

#![forbid(unsafe_code)]
#![warn(nonstandard_style, unused, clippy::all)]

use core::fmt::{self, Write};
use core::mem;

use crate::avif::dimensions_too_large;
use crate::boxes::{
    self, codec_type, copy_bytes, parse_box, parse_in, LayerSizes, Properties, Property,
    References, SpatialExtents,
};
use crate::diag::Diagnostics;
use crate::read::avifImageGrid;
use crate::stream::{ReadError, Reader};
use crate::types::*;
use crate::utils::{push, vec_with_capacity};

const PARSE_FAILED: avifResult = AVIF_RESULT_BMFF_PARSE_FAILED;

/// The content of a `meta` box.
#[derive(Default)]
pub(crate) struct Meta {
    pub items: Vec<Item>,
    /// The content of the `idat` box
    pub item_data: Vec<u8>,
    /// Zero, if there is no primary item
    pub primary_item_id: u32,
    /// All properties. Each item has copies of those that belong to it.
    properties: Properties,
    entity_groups: Vec<EntityGroup>,
}

pub(crate) struct Item {
    /// Not zero
    pub id: u32,
    pub item_type: [u8; 4],
    /// Whether the item is of the type `mime` and has XMP metadata
    pub is_xmp: bool,
    /// The sum of the sizes of the extents
    pub size: usize,
    pub extents: Vec<avifExtent>,
    /// Whether the extents are in the `idat` box and not in the file
    pub is_in_item_data: bool,
    pub width: u32,
    pub height: u32,
    pub properties: Properties,
    pub has_unsupported_essential_property: bool,
    has_associations: bool,
    /// All references but those to the inputs
    pub references: References,
    /// The IDs of the items that a derived image consists of. These items exist.
    pub inputs: Vec<u32>,
    has_input_references: bool,
    /// Whether the item has layers, and the decoder may show each of them
    pub is_progressive: bool,
    pub data: ItemData,
    /// Whether `data` has not all bytes of the item yet
    pub is_data_partial: bool,
}

/// What was read of the data of an item.
pub(crate) enum ItemData {
    None,
    /// Bytes in the `idat` box or in memory of `avifIO` that stays valid
    Borrowed(avifROData),
    /// The capacity is the size of the item.
    Owned(Vec<u8>),
}

impl ItemData {
    /// The bytes that the item has now.
    pub fn bytes(&self) -> Option<avifROData> {
        match self {
            Self::None => None,
            Self::Borrowed(data) => Some(*data),
            Self::Owned(bytes) => Some(avifROData {
                data: bytes.as_ptr(),
                size: bytes.len(),
            }),
        }
    }
}

struct EntityGroup {
    kind: [u8; 4],
    entity_ids: Vec<u32>,
}

/// A part of the data of an item for the AV1 decoder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ItemSample {
    pub offset: usize,
    pub size: usize,
    /// The layer to show, or [`AVIF_SPATIAL_ID_UNSET`]
    pub spatial_id: u8,
    pub is_sync: bool,
}

pub(crate) struct ItemSamples {
    /// Whether the decoder has to return all layers
    pub all_layers: bool,
    pub samples: Vec<ItemSample>,
}

/// The alpha image for a color image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AlphaItem {
    InFile(usize),
    /// A grid that [`Meta::alpha_item`] made of the alpha images of the cells
    Synthetic(usize),
}

/// A type in a message. It ends at a zero, like a C string.
struct FourCc([u8; 4]);

impl fmt::Display for FourCc {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.0
            .iter()
            .take_while(|&&byte| byte != 0)
            .try_for_each(|&byte| f.write_char(byte.into()))
    }
}

impl Item {
    pub fn new(id: u32) -> Self {
        Self {
            id,
            item_type: [0; 4],
            is_xmp: false,
            size: 0,
            extents: Vec::new(),
            is_in_item_data: false,
            width: 0,
            height: 0,
            properties: Properties::default(),
            has_unsupported_essential_property: false,
            has_associations: false,
            references: References::default(),
            inputs: Vec::new(),
            has_input_references: false,
            is_progressive: false,
            data: ItemData::None,
            is_data_partial: false,
        }
    }

    pub fn codec_type(&self) -> avifCodecType {
        codec_type(&self.item_type)
    }

    pub fn is_grid(&self) -> bool {
        &self.item_type == b"grid"
    }

    /// Whether the decoder has to ignore the item because it is empty, a thumbnail or not
    /// understood.
    fn is_unusable(&self) -> bool {
        self.size == 0
            || self.has_unsupported_essential_property
            || self.references.contains_kind(b"thmb")
    }

    /// Whether the item is an image that the decoder can show.
    pub fn is_usable_image(&self) -> bool {
        !self.is_unusable() && (self.codec_type() != AVIF_CODEC_TYPE_UNKNOWN || self.is_grid())
    }

    /// Whether the item has the alpha channel of a color image.
    pub fn is_alpha_of(&self, color_id: u32) -> bool {
        self.references.contains(b"auxl", color_id) && self.properties.is_alpha()
    }

    pub fn operating_point(&self) -> u8 {
        self.properties
            .operating_point()
            .map_or(0, |operating_point| operating_point.0)
    }

    /// The samples of a coded image. This also finds out whether the item is progressive.
    /// A limit or a hint of zero is none.
    pub fn samples(
        &mut self,
        allow_progressive: bool,
        count_limit: u32,
        size_hint: u64,
        diag: &mut Diagnostics,
    ) -> Result<ItemSamples, avifResult> {
        if size_hint != 0 && self.size as u64 > size_hint {
            diag.report("Exceeded avifIO's sizeHint, possibly truncated data");
            return Err(PARSE_FAILED);
        }
        let layer_sizes = self.layer_sizes(diag)?;
        let selected_layer = self
            .properties
            .layer_selector()
            .and_then(|selector| selector.0);
        self.is_progressive = !layer_sizes.is_empty() && selected_layer.is_none();

        let mut samples = vec_with_capacity(layer_sizes.len().max(1))?;
        let mut sample = ItemSample {
            offset: 0,
            size: self.size,
            spatial_id: AVIF_SPATIAL_ID_UNSET as u8,
            is_sync: true,
        };
        let all_layers = if let Some(layer) = selected_layer {
            sample.spatial_id = layer;
            if !layer_sizes.is_empty() {
                let Some(sizes) = layer_sizes.get(..=usize::from(layer)) else {
                    diag.report(format_args!(
                        "lsel property requests layer index [{layer}] which isn't present in \
                         a1lx property ([{}] layers)",
                        layer_sizes.len()
                    ));
                    return Err(PARSE_FAILED);
                };
                sample.size = sizes.iter().sum();
            }
            samples.push(sample);
            true
        } else if allow_progressive && self.is_progressive {
            if count_limit != 0 && layer_sizes.len() as u64 > count_limit.into() {
                diag.report("Exceeded avifDecoder's imageCountLimit (progressive)");
                return Err(PARSE_FAILED);
            }
            for size in layer_sizes {
                sample.size = size;
                samples.push(sample);
                sample.offset += size;
                sample.is_sync = false;
            }
            true
        } else {
            samples.push(sample);
            false
        };
        Ok(ItemSamples {
            all_layers,
            samples,
        })
    }

    /// The size of each layer, or nothing if the item does not say it. The sum of the sizes
    /// is the size of the item.
    fn layer_sizes(&self, diag: &mut Diagnostics) -> Result<Vec<usize>, avifResult> {
        let Some(LayerSizes(sizes)) = self.properties.layer_sizes() else {
            return Ok(Vec::new());
        };
        let mut layers = vec_with_capacity(sizes.len() + 1)?;
        let mut remaining = self.size;
        for (index, &size) in sizes.iter().enumerate() {
            let size = size as usize;
            if size == 0 {
                break;
            }
            if size >= remaining {
                diag.report(format_args!(
                    "a1lx layer index [{index}] does not fit in item size"
                ));
                return Err(PARSE_FAILED);
            }
            layers.push(size);
            remaining -= size;
        }
        layers.push(remaining);
        Ok(layers)
    }

    /// The smallest range of the file with a part of the data. It is empty if the data is
    /// in the `idat` box.
    pub fn max_extent(
        &self,
        item_data: &[u8],
        offset: u64,
        size: usize,
    ) -> Result<avifExtent, avifResult> {
        if self.extents.is_empty() {
            return Err(AVIF_RESULT_TRUNCATED_DATA);
        }
        if self.is_in_item_data {
            return match item_data {
                [] => Err(AVIF_RESULT_NO_CONTENT),
                _ => Ok(avifExtent { offset: 0, size: 0 }),
            };
        }
        if size == 0 {
            return Err(AVIF_RESULT_TRUNCATED_DATA);
        }
        let mut skipped = offset;
        let mut remaining = size;
        let (mut min, mut max) = (u64::MAX, 0);
        for extent in &self.extents {
            if skipped != 0 && skipped >= extent.size as u64 {
                skipped -= extent.size as u64;
                continue;
            }
            let start = extent.offset.checked_add(skipped).ok_or(PARSE_FAILED)?;
            let used = remaining.min(extent.size - skipped as usize);
            skipped = 0;
            let end = start.checked_add(used as u64).ok_or(PARSE_FAILED)?;
            min = min.min(start);
            max = max.max(end);
            remaining -= used;
            if remaining == 0 {
                return Ok(avifExtent {
                    offset: min,
                    size: usize::try_from(max - min).map_err(|_| PARSE_FAILED)?,
                });
            }
        }
        Err(AVIF_RESULT_TRUNCATED_DATA)
    }
}

/// The index of the item with an ID, which must not be zero. If there is none, it becomes
/// the last item.
fn find_or_create(items: &mut Vec<Item>, id: u32) -> Result<usize, avifResult> {
    if id == 0 {
        return Err(AVIF_RESULT_INTERNAL_ERROR);
    }
    if let Some(index) = items.iter().position(|item| item.id == id) {
        return Ok(index);
    }
    push(items, Item::new(id))?;
    Ok(items.len() - 1)
}

/// Reads an ID with 16 or 32 bits.
fn read_id(s: &mut Reader, is_large: bool) -> Result<u32, ReadError> {
    if is_large {
        s.read_u32()
    } else {
        s.read_u16().map(u32::from)
    }
}

fn check_item_id(name: &str, id: u32, diag: &mut Diagnostics) -> Result<(), avifResult> {
    if id == 0 {
        diag.report(format_args!("Box[{name}] has an invalid item ID [{id}]"));
        return Err(PARSE_FAILED);
    }
    Ok(())
}

// Parsers

impl Meta {
    /// Reads the content of a `meta` box. `offset` is its position in the file.
    pub fn parse(
        &mut self,
        offset: u64,
        content: &[u8],
        diag: &mut Diagnostics,
    ) -> Result<(), avifResult> {
        const UNIQUE_BOXES: [&[u8; 4]; 8] = [
            b"hdlr", b"iloc", b"pitm", b"idat", b"iprp", b"iinf", b"iref", b"grpl",
        ];

        parse_box("meta", content, diag, |s, diag| {
            s.read_flags_of_version(0)?;
            let mut is_first = true;
            let mut seen = [false; UNIQUE_BOXES.len()];
            while !s.remaining().is_empty() {
                let header = s.read_box_header()?;
                let offset = offset.wrapping_add(s.offset as u64);
                let content = s.read(header.size)?;
                let box_type = &header.type_0;
                if mem::take(&mut is_first) && box_type != b"hdlr" {
                    diag.report("Box[meta] does not have a Box[hdlr] as its first child box");
                    return Err(PARSE_FAILED.into());
                }
                if let Some(index) = UNIQUE_BOXES.iter().position(|unique| *unique == box_type) {
                    if mem::replace(&mut seen[index], true) {
                        diag.report(format_args!(
                            "Box[meta] contains a duplicate unique box of type '{}'",
                            FourCc(*box_type)
                        ));
                        return Err(PARSE_FAILED.into());
                    }
                }
                match box_type {
                    b"hdlr" => {
                        if &boxes::handler(content, diag)? != b"pict" {
                            diag.report("Box[hdlr] handler_type is not 'pict'");
                            return Err(PARSE_FAILED.into());
                        }
                    }
                    b"iloc" => self.parse_locations(content, diag)?,
                    b"pitm" => self.parse_primary_item(content, diag)?,
                    b"idat" => self.parse_item_data(content, diag)?,
                    b"iprp" => self.parse_properties(offset, content, diag)?,
                    b"iinf" => self.parse_item_infos(content, diag)?,
                    b"iref" => self.parse_references(content, diag)?,
                    b"grpl" => self.parse_entity_groups(content, diag)?,
                    _ => {}
                }
            }
            if is_first {
                diag.report("Box[meta] has no child boxes");
                return Err(PARSE_FAILED.into());
            }
            Ok(())
        })
    }

    // ISO/IEC 14496-12 Section 8.11.3
    fn parse_locations(
        &mut self,
        content: &[u8],
        diag: &mut Diagnostics,
    ) -> Result<(), avifResult> {
        parse_box("iloc", content, diag, |s, diag| {
            let (version, _) = s.read_version_and_flags()?;
            if version > 2 {
                diag.report(format_args!(
                    "Box[iloc] has an unsupported version [{version}]"
                ));
                return Err(PARSE_FAILED.into());
            }
            let offset_size = s.read_bits(4)?;
            let length_size = s.read_bits(4)?;
            let base_offset_size = s.read_bits(4)?;
            let index_size = match (version, s.read_bits(4)?) {
                // Reserved
                (0, _) => 0,
                (_, size) => size,
            };
            let sizes = [offset_size, length_size, base_offset_size, index_size];
            if sizes.iter().any(|size| !matches!(size, 0 | 4 | 8)) {
                diag.report("Box[iloc] has an invalid size");
                return Err(PARSE_FAILED.into());
            }
            for _ in 0..read_id(s, version == 2)? {
                let id = read_id(s, version == 2)?;
                check_item_id("iloc", id, diag)?;
                let index = find_or_create(&mut self.items, id)?;
                let item = &mut self.items[index];
                if !item.extents.is_empty() {
                    diag.report(format_args!(
                        "Item ID [{id}] contains duplicate sets of extents"
                    ));
                    return Err(PARSE_FAILED.into());
                }
                if version != 0 {
                    let reserved = s.read_bits(12)?;
                    if reserved != 0 {
                        diag.report(format_args!(
                            "Box[iloc] has a non null reserved field [{reserved}]"
                        ));
                        return Err(PARSE_FAILED.into());
                    }
                    match s.read_bits(4)? {
                        0 => {}
                        1 => item.is_in_item_data = true,
                        method => {
                            diag.report(format_args!(
                                "Box[iloc] has an unsupported construction method [{method}]"
                            ));
                            return Err(PARSE_FAILED.into());
                        }
                    }
                }
                // The index of the data reference
                s.read_u16()?;
                let base_offset = s.read_uint(base_offset_size.into())?;
                for _ in 0..s.read_u16()? {
                    // The index of the item reference
                    s.read_uint(index_size.into())?;
                    let offset = s.read_uint(offset_size.into())?;
                    let size = s.read_uint(length_size.into())?;
                    let extent = push(&mut item.extents, avifExtent { offset: 0, size: 0 })?;
                    extent.offset = base_offset.checked_add(offset).ok_or_else(|| {
                        diag.report(format_args!(
                            "Item ID [{id}] contains an extent offset which overflows: \
                             [base: {base_offset} offset:{offset}]"
                        ));
                        PARSE_FAILED
                    })?;
                    let size = usize::try_from(size).map_err(|_| {
                        diag.report(format_args!(
                            "Item ID [{id}] contains an extent length which overflows: [{size}]"
                        ));
                        PARSE_FAILED
                    })?;
                    extent.size = size;
                    item.size = item.size.checked_add(size).ok_or_else(|| {
                        diag.report(format_args!(
                            "Item ID [{id}] contains an extent length which overflows the item \
                             size: [{size}, {}]",
                            item.size
                        ));
                        PARSE_FAILED
                    })?;
                }
            }
            Ok(())
        })
    }

    // ISO/IEC 14496-12 Section 8.11.4
    fn parse_primary_item(
        &mut self,
        content: &[u8],
        diag: &mut Diagnostics,
    ) -> Result<(), avifResult> {
        if self.primary_item_id != 0 {
            diag.report("Multiple boxes of unique Box[pitm] found");
            return Err(PARSE_FAILED);
        }
        parse_box("pitm", content, diag, |s, _| {
            let (version, _) = s.read_version_and_flags()?;
            self.primary_item_id = read_id(s, version != 0)?;
            Ok(())
        })
    }

    fn parse_item_data(
        &mut self,
        content: &[u8],
        diag: &mut Diagnostics,
    ) -> Result<(), avifResult> {
        if !self.item_data.is_empty() {
            diag.report("Meta box contains multiple idat boxes");
            return Err(PARSE_FAILED);
        }
        if content.is_empty() {
            diag.report("idat box has a length of 0");
            return Err(PARSE_FAILED);
        }
        self.item_data = copy_bytes(content).map_err(|_| PARSE_FAILED)?;
        Ok(())
    }

    fn parse_properties(
        &mut self,
        offset: u64,
        content: &[u8],
        diag: &mut Diagnostics,
    ) -> Result<(), avifResult> {
        /// The number of pairs that ISO/IEC 14496-12 allows
        const MAX_VERSIONS_AND_FLAGS: usize = 4;

        parse_box("iprp", content, diag, |s, diag| {
            let header = s.read_box_header()?;
            if &header.type_0 != b"ipco" {
                diag.report("Failed to find Box[ipco] as the first box in Box[iprp]");
                return Err(PARSE_FAILED.into());
            }
            let offset = offset.wrapping_add(s.offset as u64);
            let content = s.read(header.size)?;
            self.properties.parse(offset, content, false, diag)?;

            let mut seen = [None; MAX_VERSIONS_AND_FLAGS];
            while !s.remaining().is_empty() {
                let header = s.read_box_header()?;
                if &header.type_0 != b"ipma" {
                    diag.report("Box[iprp] contains a box that isn't type 'ipma'");
                    return Err(PARSE_FAILED.into());
                }
                let version_and_flags = Some(self.parse_associations(s.read(header.size)?, diag)?);
                if seen.contains(&version_and_flags) {
                    diag.report(
                        "Multiple Box[ipma] with a given pair of values of version and flags. \
                         See BMFF (ISO/IEC 14496-12:2022) 8.11.14.1",
                    );
                    return Err(PARSE_FAILED.into());
                }
                let Some(free) = seen.iter_mut().find(|seen| seen.is_none()) else {
                    diag.report("Exceeded possible count of unique ipma version and flags tuples");
                    return Err(PARSE_FAILED.into());
                };
                *free = version_and_flags;
            }
            Ok(())
        })
    }

    /// Reads which properties belong to an item, and returns the version and the flags.
    // ISO/IEC 14496-12 Section 8.11.14
    fn parse_associations(
        &mut self,
        content: &[u8],
        diag: &mut Diagnostics,
    ) -> Result<(u8, u32), avifResult> {
        parse_box("ipma", content, diag, |s, diag| {
            let (version, flags) = s.read_version_and_flags()?;
            let index_bits = if flags & 1 != 0 { 15 } else { 7 };
            let mut previous_id = 0;
            for _ in 0..s.read_u32()? {
                let id = read_id(s, version != 0)?;
                check_item_id("ipma", id, diag)?;
                if id <= previous_id {
                    diag.report("Box[ipma] item IDs are not ordered by increasing ID");
                    return Err(PARSE_FAILED.into());
                }
                previous_id = id;
                let index = find_or_create(&mut self.items, id)?;
                let item = &mut self.items[index];
                if mem::replace(&mut item.has_associations, true) {
                    diag.report(format_args!("Duplicate Box[ipma] for item ID [{id}]"));
                    return Err(PARSE_FAILED.into());
                }
                let [count] = s.read_array()?;
                for _ in 0..count {
                    let is_essential = s.read_bits(1)? != 0;
                    let number = s.read_bits(index_bits)?;
                    item.associate(&self.properties.0, number, is_essential, diag)?;
                }
            }
            Ok((version, flags))
        })
    }

    // ISO/IEC 14496-12 Section 8.11.6
    fn parse_item_infos(
        &mut self,
        content: &[u8],
        diag: &mut Diagnostics,
    ) -> Result<(), avifResult> {
        parse_box("iinf", content, diag, |s, diag| {
            let (version, _) = s.read_version_and_flags()?;
            if version > 1 {
                diag.report(format_args!(
                    "Box[iinf] has an unsupported version {version}"
                ));
                return Err(PARSE_FAILED.into());
            }
            for _ in 0..read_id(s, version == 1)? {
                let header = s.read_box_header()?;
                if &header.type_0 != b"infe" {
                    diag.report("Box[iinf] contains a box that isn't type 'infe'");
                    return Err(PARSE_FAILED.into());
                }
                self.parse_item_info(s.read(header.size)?, diag)?;
            }
            Ok(())
        })
    }

    fn parse_item_info(
        &mut self,
        content: &[u8],
        diag: &mut Diagnostics,
    ) -> Result<(), avifResult> {
        parse_box("infe", content, diag, |s, diag| {
            let (version, _) = s.read_version_and_flags()?;
            if !matches!(version, 2 | 3) {
                diag.report(format_args!(
                    "Box[infe]: Expecting box version 2 or 3, got version {version}"
                ));
                return Err(PARSE_FAILED.into());
            }
            let id = read_id(s, version == 3)?;
            check_item_id("infe", id, diag)?;
            // The index of the protection
            s.read_u16()?;
            let item_type = s.read_array()?;
            // The name
            s.read_string()?;
            let is_xmp =
                &item_type == b"mime" && s.read_string()? == AVIF_CONTENT_TYPE_XMP.to_bytes();
            let index = find_or_create(&mut self.items, id)?;
            let item = &mut self.items[index];
            item.item_type = item_type;
            item.is_xmp = is_xmp;
            Ok(())
        })
    }

    // ISO/IEC 14496-12 Section 8.11.12
    fn parse_references(
        &mut self,
        content: &[u8],
        diag: &mut Diagnostics,
    ) -> Result<(), avifResult> {
        parse_box("iref", content, diag, |s, diag| {
            let (version, _) = s.read_version_and_flags()?;
            if version > 1 {
                // A box with an unknown version has no effect.
                return Ok(());
            }
            while !s.remaining().is_empty() {
                let header = s.read_box_header()?;
                let content = s.read(header.size)?;
                self.parse_references_of_kind(&header.type_0, version == 1, content, diag)?;
            }
            Ok(())
        })
    }

    fn parse_references_of_kind(
        &mut self,
        kind: &[u8; 4],
        has_large_ids: bool,
        content: &[u8],
        diag: &mut Diagnostics,
    ) -> Result<(), avifResult> {
        let context = "Box[iref] SingleItemTypeReference";
        parse_in(context, PARSE_FAILED, content, diag, |s, diag| {
            let from_id = read_id(s, has_large_ids)?;
            check_item_id("iref", from_id, diag)?;
            let index = find_or_create(&mut self.items, from_id)?;
            if kind == b"dimg" && mem::replace(&mut self.items[index].has_input_references, true) {
                diag.report(format_args!(
                    "Box[iinf] contains duplicate boxes of type 'dimg' with the same \
                     from_item_ID value {from_id}"
                ));
                return Err(PARSE_FAILED.into());
            }
            for _ in 0..s.read_u16()? {
                let to_id = read_id(s, has_large_ids)?;
                check_item_id("iref", to_id, diag)?;
                match kind {
                    b"thmb" | b"auxl" | b"cdsc" | b"prem" => {
                        self.items[index].references.push(*kind, to_id)?;
                    }
                    b"dimg" => {
                        find_or_create(&mut self.items, to_id)?;
                        let inputs = &mut self.items[index].inputs;
                        if inputs.contains(&to_id) {
                            return Err(AVIF_RESULT_INVALID_IMAGE_GRID.into());
                        }
                        push(inputs, to_id)?;
                    }
                    _ => {}
                }
            }
            Ok(())
        })
    }

    // ISO/IEC 14496-12 Section 8.18
    fn parse_entity_groups(
        &mut self,
        content: &[u8],
        diag: &mut Diagnostics,
    ) -> Result<(), avifResult> {
        parse_box("grpl", content, diag, |s, diag| {
            while !s.remaining().is_empty() {
                let header = s.read_box_header()?;
                let content = s.read(header.size)?;
                let context = "Box[grpl] EntityToGroup";
                parse_in(context, PARSE_FAILED, content, diag, |s, _| {
                    s.read_version_and_flags()?;
                    let group = EntityGroup {
                        kind: header.type_0,
                        entity_ids: Vec::new(),
                    };
                    let group = push(&mut self.entity_groups, group)?;
                    // The ID of the group
                    s.read_u32()?;
                    for _ in 0..s.read_u32()? {
                        push(&mut group.entity_ids, s.read_u32()?)?;
                    }
                    Ok(())
                })?;
            }
            Ok(())
        })
    }
}

impl Item {
    /// Adds a copy of a property. The first property has the number 1, and zero is none.
    fn associate(
        &mut self,
        properties: &[Property],
        number: u32,
        is_essential: bool,
        diag: &mut Diagnostics,
    ) -> Result<(), avifResult> {
        let id = self.id;
        let Some(index) = number.checked_sub(1) else {
            if is_essential {
                diag.report(format_args!(
                    "Box[ipma] for item ID [{id}] contains an illegal essential property index 0"
                ));
                return Err(PARSE_FAILED);
            }
            return Ok(());
        };
        let Some(property) = properties.get(index as usize) else {
            diag.report(format_args!(
                "Box[ipma] for item ID [{id}] contains an illegal property index [{index}] \
                 (out of [{}] properties)",
                properties.len()
            ));
            return Err(PARSE_FAILED);
        };
        let must_be_essential = match property {
            Property::Opaque(_) => {
                self.has_unsupported_essential_property |= is_essential;
                None
            }
            // https://aomediacodec.github.io/av1-avif/#layered-image-indexing-property-description
            Property::LayerSizes(_) if is_essential => {
                diag.report(format_args!(
                    "Item ID [{id}] has a a1lx property association which must not be marked \
                     essential, but is"
                ));
                return Err(PARSE_FAILED);
            }
            Property::OperatingPoint(_) => Some("a1op"),
            Property::LayerSelector(_) => Some("lsel"),
            Property::CleanAperture(_) => Some("clap"),
            Property::Rotation(_) => Some("irot"),
            Property::Mirror(_) => Some("imir"),
            _ => None,
        };
        if let Some(name) = must_be_essential.filter(|_| !is_essential) {
            diag.report(format_args!(
                "Item ID [{id}] has a {name} property association which must be marked \
                 essential, but is not"
            ));
            return Err(PARSE_FAILED);
        }
        self.properties.push(property.try_clone()?)
    }
}

// Queries

impl Meta {
    /// The index of the item with an ID. If there is none, it becomes the last item.
    pub fn find_or_create(&mut self, id: u32) -> Result<usize, avifResult> {
        find_or_create(&mut self.items, id)
    }

    pub fn has_tone_mapped_image(&self) -> bool {
        self.items.iter().any(|item| &item.item_type == b"tmap")
    }

    /// The inputs of a derived image in the order of the items. This is not always the
    /// order of the references.
    fn inputs<'a>(&'a self, derived: &'a Item) -> impl Iterator<Item = &'a Item> + 'a {
        self.items
            .iter()
            .filter(|item| derived.inputs.contains(&item.id))
    }

    /// Takes the dimensions of all images from their properties and checks them.
    pub fn set_dimensions(
        &mut self,
        size_limit: u32,
        dimension_limit: u32,
        is_required_for_alpha: bool,
        diag: &mut Diagnostics,
    ) -> Result<(), avifResult> {
        for item in self.items.iter_mut().filter(|item| item.is_usable_image()) {
            let id = item.id;
            if let Some(&SpatialExtents { width, height }) = item.properties.spatial_extents() {
                item.width = width;
                item.height = height;
                if width == 0 || height == 0 {
                    diag.report(format_args!(
                        "Item ID [{id}] has an invalid size [{width}x{height}]"
                    ));
                    return Err(PARSE_FAILED);
                }
                if dimensions_too_large(width, height, size_limit, dimension_limit) {
                    diag.report(format_args!(
                        "Item ID [{id}] dimensions are too large [{width}x{height}]"
                    ));
                    return Err(PARSE_FAILED);
                }
            } else if !item.properties.is_alpha() {
                diag.report(format_args!(
                    "Item ID [{id}] is missing a mandatory ispe property"
                ));
                return Err(PARSE_FAILED);
            } else if is_required_for_alpha {
                diag.report(format_args!(
                    "[Strict] Alpha auxiliary image item ID [{id}] is missing a mandatory ispe \
                     property"
                ));
                return Err(PARSE_FAILED);
            }
        }
        Ok(())
    }

    /// The primary item, if it is an image that the decoder can show.
    pub fn color_item(&self) -> Option<usize> {
        self.items
            .iter()
            .position(|item| item.id == self.primary_item_id && item.is_usable_image())
    }

    /// The image with the alpha channel of a color image. If each cell of a color grid has
    /// one, but not the grid, a new grid joins them. This grid has no properties.
    pub fn alpha_item(
        &mut self,
        color: usize,
        color_grid: &avifImageGrid,
    ) -> Result<Option<AlphaItem>, avifResult> {
        let color = &self.items[color];
        if let Some(index) = self
            .items
            .iter()
            .position(|item| item.is_usable_image() && item.is_alpha_of(color.id))
        {
            return Ok(Some(AlphaItem::InFile(index)));
        }
        let Some(cell_count) = color_grid.cell_count().filter(|_| color.is_grid()) else {
            return Ok(None);
        };
        let cell_count = cell_count as usize;

        let mut alpha_ids = vec_with_capacity(cell_count)?;
        alpha_ids.resize(cell_count, None);
        for cell in self.inputs(color) {
            let mut items = self.items.iter().filter(|item| item.is_alpha_of(cell.id));
            let Some(alpha) = items.next() else {
                return Ok(None);
            };
            let position = color.inputs.iter().position(|&id| id == cell.id);
            let slot = position.and_then(|position| alpha_ids.get_mut(position));
            match slot {
                Some(slot) if items.next().is_none() => *slot = Some(alpha.id),
                _ => return Err(AVIF_RESULT_INVALID_IMAGE_GRID),
            }
        }
        let mut inputs = vec_with_capacity(cell_count)?;
        for id in alpha_ids {
            inputs.push(id.ok_or(AVIF_RESULT_INVALID_IMAGE_GRID)?);
        }

        let (width, height) = (color.width, color.height);
        let new_id = (1..=u32::MAX)
            .find(|id| self.items.iter().all(|item| item.id != *id))
            .ok_or(AVIF_RESULT_DECODE_ALPHA_FAILED)?;
        let index = self.find_or_create(new_id)?;
        let alpha = &mut self.items[index];
        alpha.item_type = *b"grid";
        alpha.width = width;
        alpha.height = height;
        alpha.inputs = inputs;
        Ok(Some(AlphaItem::Synthetic(index)))
    }

    /// The first `tmap` item for a color image, and the ID of its gain map.
    pub fn tone_mapped_item(
        &self,
        color_id: u32,
        diag: &mut Diagnostics,
    ) -> Result<Option<(usize, u32)>, avifResult> {
        for (index, item) in self.items.iter().enumerate() {
            if item.is_unusable() || &item.item_type != b"tmap" {
                continue;
            }
            let &[base_id, gain_map_id] = &item.inputs[..] else {
                diag.report(format_args!(
                    "box[dimg] for 'tmap' item {} must have exactly 2 entries with distinct ids",
                    item.id as i32
                ));
                return Err(AVIF_RESULT_INVALID_TONE_MAPPED_IMAGE);
            };
            if base_id == color_id {
                return Ok(Some((index, gain_map_id)));
            }
        }
        Ok(None)
    }

    /// The first `sato` item that a decoder should prefer to the primary item.
    pub fn sample_transform_item(&self) -> Option<usize> {
        let primary_id = self.primary_item_id;
        self.items.iter().position(|item| {
            &item.item_type == b"sato"
                && item.id != primary_id
                && !item.is_unusable()
                && self.is_preferred_alternative(item.id, primary_id)
        })
    }

    /// Whether an item comes before another one in a group of alternatives.
    pub fn is_preferred_alternative(&self, id: u32, other_id: u32) -> bool {
        self.entity_groups
            .iter()
            .filter(|group| &group.kind == b"altr")
            .find_map(|group| {
                let ids = &group.entity_ids;
                let position = ids.iter().position(|id| *id == other_id)?;
                Some(ids[..position].contains(&id))
            })
            .unwrap_or(false)
    }

    /// The codec of the cells of a grid.
    pub fn grid_codec_type(&self, grid: usize) -> avifCodecType {
        self.inputs(&self.items[grid])
            .map(Item::codec_type)
            .find(|codec_type| *codec_type != AVIF_CODEC_TYPE_UNKNOWN)
            .unwrap_or(AVIF_CODEC_TYPE_UNKNOWN)
    }

    /// The index of the item for each cell of a grid.
    pub fn grid_cells(&self, grid: usize, count: u32) -> Result<Vec<usize>, avifResult> {
        let ids = &self.items[grid].inputs;
        if ids.len() != count as usize {
            return Err(AVIF_RESULT_INVALID_IMAGE_GRID);
        }
        let mut cells = vec_with_capacity(ids.len())?;
        for id in ids {
            let index = self.items.iter().position(|item| item.id == *id);
            cells.push(index.ok_or(AVIF_RESULT_INVALID_IMAGE_GRID)?);
        }
        Ok(cells)
    }

    /// Checks the types of the cells of a grid, and gives the grid the codec configuration
    /// of the first cell.
    pub fn adopt_cell_configuration(
        &mut self,
        grid: usize,
        cells: &[usize],
        diag: &mut Diagnostics,
    ) -> Result<(), avifResult> {
        const INVALID: avifResult = AVIF_RESULT_INVALID_IMAGE_GRID;

        let mut configuration = None;
        for &cell in cells {
            let cell = &self.items[cell];
            if cell.codec_type() == AVIF_CODEC_TYPE_UNKNOWN {
                let [a, b, c, d] = cell.item_type;
                let printable = cell.item_type.map(|byte| match byte {
                    b' '..=b'~' => byte,
                    _ => b'.',
                });
                diag.report(format_args!(
                    "Tile item ID {} has an unknown item type '{}' ({a:02x}{b:02x}{c:02x}{d:02x})",
                    cell.id,
                    FourCc(printable)
                ));
                return Err(INVALID);
            }
            if cell.has_unsupported_essential_property {
                diag.report(
                    "Grid image contains tile with an unsupported property marked as essential",
                );
                return Err(INVALID);
            }
            if configuration.is_none() {
                configuration = cell.properties.codec_configuration().copied();
                if configuration.is_none() {
                    diag.report("Grid image's first tile is missing an av1C property");
                    return Err(INVALID);
                }
            }
        }
        if let Some(configuration) = configuration {
            self.items[grid]
                .properties
                .push(Property::CodecConfiguration(configuration))?;
        }
        Ok(())
    }

    /// Checks the codec configuration and the depth of an image.
    pub fn check_configuration(
        &self,
        item: usize,
        is_pixi_required: bool,
        diag: &mut Diagnostics,
    ) -> Result<(), avifResult> {
        let item = &self.items[item];
        let (id, item_type) = (item.id, FourCc(item.item_type));
        let Some(configuration) = item.properties.codec_configuration() else {
            diag.report(format_args!(
                "Item ID {id} of type '{item_type}' is missing mandatory av1C property"
            ));
            return Err(PARSE_FAILED);
        };
        if item.is_grid() {
            for cell in self.inputs(item) {
                let (id, cell_type) = (cell.id, FourCc(cell.item_type));
                let Some(cell_configuration) = cell.properties.codec_configuration() else {
                    diag.report(format_args!(
                        "Tile item ID {id} of type '{cell_type}' is missing mandatory av1C property"
                    ));
                    return Err(PARSE_FAILED);
                };
                if cell_configuration != configuration {
                    diag.report(format_args!(
                        "The fields of the av1C property of tile item ID {id} of type \
                         '{cell_type}' differs from other tiles"
                    ));
                    return Err(PARSE_FAILED);
                }
            }
        }
        match item.properties.pixel_information() {
            Some(pixi) => {
                let depth = depth(configuration);
                if u32::from(pixi.depth) != depth {
                    diag.report(format_args!(
                        "Item ID {id} depth specified by pixi property [{}] does not match av1C \
                         property depth [{depth}]",
                        pixi.depth
                    ));
                    return Err(PARSE_FAILED);
                }
            }
            None if is_pixi_required => {
                diag.report(format_args!(
                    "[Strict] Item ID {id} of type '{item_type}' is missing mandatory pixi property"
                ));
                return Err(PARSE_FAILED);
            }
            None => {}
        }
        Ok(())
    }

    /// The codec configuration of an image, or of the first cell of a grid.
    fn codec_configuration<'a>(&'a self, item: &'a Item) -> Option<&'a avifCodecConfigurationBox> {
        let first_cell = self.inputs(item).next().filter(|_| item.is_grid());
        match first_cell {
            Some(cell) if cell.codec_type() == AVIF_CODEC_TYPE_UNKNOWN => None,
            Some(cell) => cell.properties.codec_configuration(),
            None => item.properties.codec_configuration(),
        }
    }

    /// Checks the properties of a `sato` item and of its inputs, and returns its depth.
    // https://aomediacodec.github.io/av1-avif/#sample-transform-derived-image-item
    pub fn check_sample_transform(
        &self,
        item: usize,
        diag: &mut Diagnostics,
    ) -> Result<u8, avifResult> {
        let item = &self.items[item];
        let id = item.id;
        let Some(pixi) = item.properties.pixel_information() else {
            diag.report(format_args!(
                "Item ID {id} of type 'sato' is missing mandatory pixi property"
            ));
            return Err(PARSE_FAILED);
        };
        if !matches!(pixi.depth, 8 | 10 | 12 | 16) {
            diag.report(format_args!(
                "Item ID {id} of type 'sato' with depth {} (specified by pixi property) is not \
                 supported",
                pixi.depth
            ));
            return Err(AVIF_RESULT_NOT_IMPLEMENTED);
        }
        if item.properties.spatial_extents().is_none() {
            diag.report(format_args!(
                "Item ID {id} of type 'sato' is missing mandatory ispe property"
            ));
            return Err(PARSE_FAILED);
        }
        let mut inputs = self.inputs(item);
        if let Some(first) = inputs.next() {
            let (id, item_type) = (first.id, FourCc(first.item_type));
            let Some(extents) = first.properties.spatial_extents() else {
                diag.report(format_args!(
                    "Item ID {id} is missing mandatory ispe property"
                ));
                return Err(PARSE_FAILED);
            };
            let configuration = self.required_configuration(first, diag)?;
            for other in inputs {
                let other_id = other.id;
                let Some(other_extents) = other.properties.spatial_extents() else {
                    diag.report(format_args!(
                        "Item ID {other_id} of type '{}' is missing mandatory ispe property",
                        FourCc(other.item_type)
                    ));
                    return Err(PARSE_FAILED);
                };
                if extents != other_extents {
                    diag.report(format_args!(
                        "The fields of the ispe property of item ID {id} of type '{item_type}' \
                         differs from item ID {other_id}"
                    ));
                    return Err(PARSE_FAILED);
                }
                let other_configuration = self.required_configuration(other, diag)?;
                let format = |configuration: &avifCodecConfigurationBox| {
                    (
                        configuration.monochrome,
                        configuration.chromaSubsamplingX,
                        configuration.chromaSubsamplingY,
                        configuration.chromaSamplePosition,
                    )
                };
                if format(configuration) != format(other_configuration) {
                    diag.report(format_args!(
                        "The plane count or subsampling in the codec configuration property of \
                         item ID {id} of type '{item_type}' differs from item ID {other_id}"
                    ));
                    return Err(PARSE_FAILED);
                }
            }
        }
        if item.properties.clean_aperture().is_some() {
            return Err(AVIF_RESULT_NOT_IMPLEMENTED);
        }
        Ok(pixi.depth)
    }

    fn required_configuration<'a>(
        &'a self,
        item: &'a Item,
        diag: &mut Diagnostics,
    ) -> Result<&'a avifCodecConfigurationBox, avifResult> {
        self.codec_configuration(item).ok_or_else(|| {
            diag.report(format_args!(
                "Item ID {} of type '{}' is missing mandatory codec configuration property",
                item.id,
                FourCc(item.item_type)
            ));
            PARSE_FAILED
        })
    }
}

/// The bit depth of a coded image.
pub(crate) fn depth(configuration: &avifCodecConfigurationBox) -> u32 {
    match configuration {
        avifCodecConfigurationBox { twelveBit: 1.., .. } => 12,
        avifCodecConfigurationBox {
            highBitdepth: 1.., ..
        } => 10,
        _ => 8,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boxes::tests::{boxes, words};

    const INVALID_GRID: avifResult = AVIF_RESULT_INVALID_IMAGE_GRID;

    type Boxes<'a> = &'a [(&'a [u8; 4], &'a [u8])];

    /// Parses a `meta` box with these boxes after the handler.
    fn parse(list: Boxes) -> (Result<(), avifResult>, Meta) {
        let handler = [&words(&[0])[..], b"pict", &[0; 13]].concat();
        let mut content = words(&[]);
        content.extend(boxes(&[(b"hdlr", &handler)]));
        content.extend(boxes(list));
        let mut meta = Meta::default();
        let result = meta.parse(0, &content, &mut Diagnostics::ignored());
        (result, meta)
    }

    fn parsed(list: Boxes) -> Meta {
        let (result, meta) = parse(list);
        assert_eq!(result, Ok(()));
        meta
    }

    /// Bytes from numbers with 16 bits.
    fn shorts(values: &[u16]) -> Vec<u8> {
        values
            .iter()
            .flat_map(|value| value.to_be_bytes())
            .collect()
    }

    fn item(id: u32, item_type: &[u8; 4], properties: Vec<Property>) -> Item {
        Item {
            item_type: *item_type,
            size: 100,
            properties: Properties(properties),
            ..Item::new(id)
        }
    }

    fn with_items(items: Vec<Item>) -> Meta {
        Meta {
            items,
            primary_item_id: 1,
            ..Meta::default()
        }
    }

    fn configuration(is_monochrome: bool) -> Property {
        Property::CodecConfiguration(avifCodecConfigurationBox {
            seqProfile: 0,
            seqLevelIdx0: 0,
            seqTier0: 0,
            highBitdepth: 0,
            twelveBit: 0,
            monochrome: is_monochrome.into(),
            chromaSubsamplingX: 1,
            chromaSubsamplingY: 1,
            chromaSamplePosition: 0,
        })
    }

    fn extents(width: u32, height: u32) -> Property {
        Property::SpatialExtents(SpatialExtents { width, height })
    }

    fn pixi(depth: u8) -> Property {
        Property::PixelInformation(boxes::PixelInformation {
            plane_count: 3,
            depth,
        })
    }

    fn alpha() -> Property {
        Property::AuxiliaryType(boxes::AuxiliaryType { is_alpha: true })
    }

    fn alpha_of(id: u32, color_id: u32) -> Item {
        let mut item = item(id, b"av01", vec![alpha()]);
        item.references.push(*b"auxl", color_id).unwrap();
        item
    }

    fn grid(rows: u32, columns: u32) -> avifImageGrid {
        avifImageGrid {
            rows,
            columns,
            outputWidth: 1,
            outputHeight: 1,
        }
    }

    #[test]
    fn a_meta_box_needs_a_handler_and_has_other_boxes_once() {
        let mut meta = Meta::default();
        let mut diag = Diagnostics::ignored();
        assert_eq!(meta.parse(0, &words(&[]), &mut diag), Err(PARSE_FAILED));
        let mut content = words(&[]);
        content.extend(boxes(&[(b"free", b"")]));
        assert_eq!(meta.parse(0, &content, &mut diag), Err(PARSE_FAILED));

        let primary: (&[u8; 4], &[u8]) = (b"pitm", &[0, 0, 0, 0, 0, 7]);
        assert_eq!(parsed(&[(b"free", b""), primary]).primary_item_id, 7);
        let large = parsed(&[(b"pitm", &[1, 0, 0, 0, 0, 1, 0, 7])]);
        assert_eq!(large.primary_item_id, 0x1_0007);
        // The first of the two boxes stays.
        let (result, meta) = parse(&[primary, primary]);
        assert_eq!((result, meta.primary_item_id), (Err(PARSE_FAILED), 7));

        assert_eq!(parsed(&[(b"idat", b"abc")]).item_data, b"abc");
        assert_eq!(parse(&[(b"idat", b"")]).0, Err(PARSE_FAILED));
    }

    #[test]
    fn locations_have_numbers_with_different_sizes() {
        let small = [
            &[0, 0, 0, 0, 0x44, 0x4f][..],
            &shorts(&[1, 5, 0, 0, 100, 2, 0, 1, 0, 10, 0, 20, 0, 30]),
        ]
        .concat();
        // Version 2 has large IDs, the construction method and indices.
        let large = [
            &[2, 0, 0, 0, 0x88, 0x04][..],
            &shorts(&[0, 1, 0, 5, 1, 0, 1, 0, 9, 0, 1, 0, 2, 0, 0, 0, 30]),
        ]
        .concat();
        for (content, expected, is_in_item_data) in [
            (small, &[(101, 10), (120, 30)][..], false),
            (large, &[((1 << 32) + 2, 30)], true),
        ] {
            let meta = parsed(&[(b"iloc", &content)]);
            let item = &meta.items[0];
            let extents = item
                .extents
                .iter()
                .map(|extent| (extent.offset, extent.size));
            assert!(extents.eq(expected.iter().copied()));
            let size: usize = expected.iter().map(|(_, size)| size).sum();
            assert_eq!((item.id, item.size), (5, size));
            assert_eq!(item.is_in_item_data, is_in_item_data);
        }
    }

    #[test]
    fn invalid_locations_are_errors() {
        let max = [u16::MAX; 4];
        for (version, sizes, values) in [
            // Another version, a wrong size and the ID zero
            (3, [0x44, 0], vec![0, 0]),
            (0, [0x43, 0], vec![0]),
            (0, [0x44, 0], vec![1, 0, 0, 0]),
            // Reserved bits and another construction method
            (1, [0x44, 0], vec![1, 1, 0x10, 0, 0]),
            (1, [0x44, 0], vec![1, 1, 2, 0, 0]),
            // The same item two times
            (0, [0x44, 0], vec![2, 1, 0, 1, 0, 0, 0, 1, 1, 0, 0]),
            // Sums that are too large
            (
                0,
                [0x44, 0x80],
                [&[1, 1, 0][..], &max, &[1, 0, 1, 0, 1]].concat(),
            ),
            (
                0,
                [0x08, 0],
                [&[1, 1, 0, 2][..], &max, &[0, 0, 0, 1]].concat(),
            ),
        ] {
            let content = [&[version, 0, 0, 0][..], &sizes, &shorts(&values)].concat();
            assert_eq!(
                parse(&[(b"iloc", &content)]).0,
                Err(PARSE_FAILED),
                "{values:?}"
            );
        }
    }

    #[test]
    fn items_get_copies_of_their_properties() {
        let properties = boxes(&[
            (b"ispe", &words(&[3, 4])),
            (b"irot", &[1]),
            (b"a1lx", &[0; 7]),
            (b"new!", b"content"),
        ]);
        let associations = |version_and_flags: [u8; 4], indices: &[u8]| {
            let mut content = version_and_flags.to_vec();
            content.extend(1_u32.to_be_bytes());
            if version_and_flags[0] != 0 {
                content.extend([0, 0]);
            }
            content.extend([0, 5]);
            let index_size = 1 + usize::from(version_and_flags[3] & 1);
            content.push((indices.len() / index_size) as u8);
            content.extend(indices);
            content
        };
        let parse = |lists: &[Vec<u8>]| {
            let mut content = boxes(&[(b"ipco", &properties)]);
            for list in lists {
                content.extend(boxes(&[(b"ipma", list)]));
            }
            parse(&[(b"iprp", &content)])
        };

        for list in [
            associations([0; 4], &[0, 1, 0x82, 3, 4]),
            associations([1, 0, 0, 1], &[0, 0, 0, 1, 0x80, 2, 0, 3, 0, 4]),
        ] {
            let (result, meta) = parse(&[list]);
            assert_eq!(result, Ok(()));
            let item = &meta.items[0];
            assert_eq!((item.id, item.properties.0.len()), (5, 4));
            let expected = SpatialExtents {
                width: 3,
                height: 4,
            };
            assert_eq!(item.properties.spatial_extents(), Some(&expected));
            assert!(!item.has_unsupported_essential_property);
        }
        let (result, meta) = parse(&[associations([0; 4], &[0x84])]);
        assert_eq!(result, Ok(()));
        assert!(meta.items[0].has_unsupported_essential_property);

        // No property that is essential, too large, not essential and wrongly essential
        for index in [0x80, 5, 2, 0x83] {
            let (result, _) = parse(&[associations([0; 4], &[index])]);
            assert_eq!(result, Err(PARSE_FAILED), "{index}");
        }
        // The same item again, also with another version
        let list = associations([0; 4], &[1]);
        for other in [list.clone(), associations([1, 0, 0, 0], &[1])] {
            assert_eq!(parse(&[list.clone(), other]).0, Err(PARSE_FAILED));
        }
        // At most four lists, which must differ in the version or in the flags
        let empty = |flags| [0, 0, 0, flags, 0, 0, 0, 0].to_vec();
        assert_eq!(parse(&[empty(0), empty(1), empty(2), empty(3)]).0, Ok(()));
        assert_eq!(parse(&[empty(0), empty(0)]).0, Err(PARSE_FAILED));
        let too_many = [empty(0), empty(1), empty(2), empty(3), empty(4)];
        assert_eq!(parse(&too_many).0, Err(PARSE_FAILED));
    }

    #[test]
    fn items_have_a_type_and_references() {
        let image = [&[2, 0, 0, 0, 0, 1, 0, 0][..], b"av01name\0"].concat();
        let xmp = [
            &[3, 0, 0, 0, 0, 0, 0, 2, 0, 0][..],
            b"mime\0application/rdf+xml\0",
        ]
        .concat();
        let infos = [
            &words(&[])[..],
            &[0, 2],
            &boxes(&[(b"infe", &image), (b"infe", &xmp)]),
        ]
        .concat();
        let references = [
            words(&[]),
            boxes(&[
                (b"cdsc", &shorts(&[2, 1, 1])),
                (b"dimg", &shorts(&[1, 2, 3, 2])),
                (b"new!", &shorts(&[1, 1, 2])),
            ]),
        ]
        .concat();
        let meta = parsed(&[(b"iinf", &infos), (b"iref", &references)]);
        let ids: Vec<_> = meta.items.iter().map(|item| item.id).collect();
        assert_eq!(ids, [1, 2, 3]);
        assert_eq!(&meta.items[0].item_type, b"av01");
        assert!(meta.items[1].is_xmp && !meta.items[0].is_xmp);
        assert!(meta.items[1].references.contains(b"cdsc", 1));
        assert!(!meta.items[0].references.contains(b"new!", 2));
        assert_eq!(meta.items[0].inputs, [3, 2]);

        // The same input again, and a second box for the same item
        for (list, expected) in [
            (
                &[(b"dimg", &shorts(&[1, 2, 3, 3])[..])][..],
                Err(INVALID_GRID),
            ),
            (
                &[
                    (b"dimg", &shorts(&[1, 0])[..]),
                    (b"dimg", &shorts(&[1, 1, 2])[..]),
                ],
                Err(PARSE_FAILED),
            ),
            (&[(b"auxl", &shorts(&[1, 1, 0])[..])], Err(PARSE_FAILED)),
        ] {
            let content = [words(&[]), boxes(list)].concat();
            assert_eq!(parse(&[(b"iref", &content)]).0, expected);
        }
        // An unknown version has no effect.
        let content = [&[2, 0, 0, 0][..], b"anything"].concat();
        assert!(parsed(&[(b"iref", &content)]).items.is_empty());
    }

    #[test]
    fn the_first_group_with_the_other_item_decides_what_is_preferred() {
        let groups = boxes(&[
            (b"new!", &words(&[9, 2, 1, 2])),
            (b"altr", &words(&[9, 3, 2, 1, 3])),
            (b"altr", &words(&[9, 2, 3, 1])),
        ]);
        let mut meta = parsed(&[(b"grpl", &groups)]);
        assert!(meta.is_preferred_alternative(2, 1));
        assert!(!meta.is_preferred_alternative(1, 2));
        assert!(!meta.is_preferred_alternative(3, 1));
        assert!(!meta.is_preferred_alternative(1, 4));

        meta.primary_item_id = 1;
        for id in [3, 2] {
            meta.items.push(item(id, b"sato", Vec::new()));
        }
        assert_eq!(meta.sample_transform_item(), Some(1));
        meta.items[1].size = 0;
        assert_eq!(meta.sample_transform_item(), None);
        let truncated = boxes(&[(b"altr", &words(&[9, 2, 1]))]);
        assert_eq!(parse(&[(b"grpl", &truncated)]).0, Err(PARSE_FAILED));
    }

    #[test]
    fn an_item_has_a_sample_for_each_layer() {
        let samples =
            |sizes: Option<[u32; 3]>, layer: Option<Option<u8>>, is_progressive, limit| {
                let mut properties = Vec::new();
                properties.extend(sizes.map(|sizes| Property::LayerSizes(LayerSizes(sizes))));
                properties.extend(
                    layer.map(|layer| Property::LayerSelector(boxes::LayerSelector(layer))),
                );
                let mut item = item(1, b"av01", properties);
                let samples = item.samples(is_progressive, limit, 100, &mut Diagnostics::ignored());
                samples.map(|samples| {
                    let list = samples.samples.iter();
                    let list = list.map(|sample| {
                        (
                            sample.offset,
                            sample.size,
                            sample.spatial_id,
                            sample.is_sync,
                        )
                    });
                    (
                        item.is_progressive,
                        samples.all_layers,
                        list.collect::<Vec<_>>(),
                    )
                })
            };
        const UNSET: u8 = AVIF_SPATIAL_ID_UNSET as u8;
        let whole = vec![(0, 100, UNSET, true)];
        assert_eq!(
            samples(None, None, true, 1),
            Ok((false, false, whole.clone()))
        );
        let sizes = Some([10, 20, 0]);
        assert_eq!(samples(sizes, None, false, 1), Ok((true, false, whole)));
        let layers = vec![
            (0, 10, UNSET, true),
            (10, 20, UNSET, false),
            (30, 70, UNSET, false),
        ];
        assert_eq!(samples(sizes, None, true, 3), Ok((true, true, layers)));
        assert_eq!(samples(sizes, Some(None), true, 2), Err(PARSE_FAILED));
        assert_eq!(
            samples(sizes, Some(Some(1)), true, 1),
            Ok((false, true, vec![(0, 30, 1, true)]))
        );
        assert_eq!(samples(sizes, Some(Some(3)), true, 1), Err(PARSE_FAILED));
        assert_eq!(
            samples(None, Some(Some(3)), true, 1),
            Ok((false, true, vec![(0, 100, 3, true)]))
        );
        // The last layer needs a byte.
        assert_eq!(samples(Some([99, 1, 0]), None, true, 0), Err(PARSE_FAILED));
        let four = samples(Some([1, 2, 3]), None, true, 0).ok().unwrap();
        assert_eq!(four.2.last(), Some(&(6, 94, UNSET, false)));
    }

    #[test]
    fn an_extent_covers_all_parts_that_a_sample_needs() {
        let mut item = item(1, b"av01", Vec::new());
        let max_extent = |item: &Item, item_data: &[u8], offset, size| {
            item.max_extent(item_data, offset, size)
                .map(|extent| (extent.offset, extent.size))
        };
        assert_eq!(
            max_extent(&item, b"", 0, 1),
            Err(AVIF_RESULT_TRUNCATED_DATA)
        );
        for (offset, size) in [(100, 10), (50, 20), (u64::MAX - 5, 10)] {
            item.extents.push(avifExtent { offset, size });
        }
        assert_eq!(max_extent(&item, b"", 0, 10), Ok((100, 10)));
        assert_eq!(max_extent(&item, b"", 5, 10), Ok((50, 60)));
        assert_eq!(max_extent(&item, b"", 12, 3), Ok((52, 3)));
        assert_eq!(max_extent(&item, b"", 30, 5), Ok((u64::MAX - 5, 5)));
        assert_eq!(max_extent(&item, b"", 30, 6), Err(PARSE_FAILED));
        for (offset, size) in [(0, 0), (40, 1)] {
            assert_eq!(
                max_extent(&item, b"", offset, size),
                Err(AVIF_RESULT_TRUNCATED_DATA)
            );
        }
        item.is_in_item_data = true;
        assert_eq!(max_extent(&item, b"", 0, 1), Err(AVIF_RESULT_NO_CONTENT));
        assert_eq!(max_extent(&item, b"a", 0, 1), Ok((0, 0)));
    }

    #[test]
    fn images_have_valid_dimensions() {
        let check = |item, limit, is_required_for_alpha| {
            let mut meta = with_items(vec![item]);
            let mut diag = Diagnostics::ignored();
            let result = meta.set_dimensions(limit, 0, is_required_for_alpha, &mut diag);
            result.map(|()| (meta.items[0].width, meta.items[0].height))
        };
        let image = |properties| item(1, b"av01", properties);
        assert_eq!(check(image(vec![extents(4, 5)]), 20, true), Ok((4, 5)));
        assert_eq!(
            check(image(vec![extents(4, 5)]), 19, true),
            Err(PARSE_FAILED)
        );
        assert_eq!(
            check(image(vec![extents(4, 0)]), 20, true),
            Err(PARSE_FAILED)
        );
        assert_eq!(check(image(Vec::new()), 20, false), Err(PARSE_FAILED));
        assert_eq!(check(image(vec![alpha()]), 20, true), Err(PARSE_FAILED));
        assert_eq!(check(image(vec![alpha()]), 20, false), Ok((0, 0)));
        // Not an image
        assert_eq!(check(item(1, b"Exif", Vec::new()), 20, true), Ok((0, 0)));
    }

    #[test]
    fn the_alpha_images_of_cells_become_a_grid() {
        let color_grid = || {
            let mut color = item(1, b"grid", Vec::new());
            // Another order than that of the items
            color.inputs = vec![3, 2];
            (color.width, color.height) = (7, 8);
            color
        };
        let cell = |id| item(id, b"av01", Vec::new());
        let find = |items, grid| {
            let mut meta = with_items(items);
            let result = meta.alpha_item(0, &grid);
            (result, meta)
        };

        let items = || {
            vec![
                color_grid(),
                cell(2),
                cell(3),
                alpha_of(4, 2),
                alpha_of(6, 3),
            ]
        };
        let (result, meta) = find(items(), grid(1, 2));
        assert_eq!(result, Ok(Some(AlphaItem::Synthetic(5))));
        let new = &meta.items[5];
        assert_eq!((new.id, new.width, new.height), (5, 7, 8));
        assert!(new.is_grid());
        assert_eq!(new.inputs, [6, 4]);

        // The grid has its own alpha image.
        let mut list = items();
        list.push(alpha_of(9, 1));
        assert_eq!(find(list, grid(1, 2)).0, Ok(Some(AlphaItem::InFile(5))));
        // One cell has no alpha image, or it has two.
        let mut list = items();
        list.pop();
        assert_eq!(find(list, grid(1, 2)).0, Ok(None));
        let mut list = items();
        list.push(alpha_of(9, 2));
        assert_eq!(find(list, grid(1, 2)).0, Err(INVALID_GRID));
        // The grid has another number of cells.
        for grid in [grid(1, 1), grid(1, 3)] {
            assert_eq!(find(items(), grid).0, Err(INVALID_GRID));
        }
        // Not a grid
        assert_eq!(find(vec![cell(1)], grid(0, 0)).0, Ok(None));
    }

    #[test]
    fn a_grid_has_the_configuration_of_its_cells() {
        let check = |cells: Vec<Item>| {
            let mut diag = Diagnostics::ignored();
            let mut grid = item(1, b"grid", vec![pixi(8)]);
            grid.inputs = cells.iter().rev().map(|cell| cell.id).collect();
            let mut items = vec![grid];
            items.extend(cells);
            let mut meta = with_items(items);
            let count = meta.items.len() as u32 - 1;
            assert_eq!(meta.grid_cells(0, count + 1), Err(INVALID_GRID));
            let indices = meta.grid_cells(0, count)?;
            assert!(indices.iter().copied().eq((1..=count as usize).rev()));
            meta.adopt_cell_configuration(0, &indices, &mut diag)?;
            meta.check_configuration(0, true, &mut diag)
        };
        let cell = |id, is_monochrome| item(id, b"av01", vec![configuration(is_monochrome)]);
        let without = |id| item(id, b"av01", Vec::new());
        assert_eq!(check(vec![cell(2, true), cell(3, true)]), Ok(()));
        assert_eq!(
            check(vec![cell(2, true), cell(3, false)]),
            Err(PARSE_FAILED)
        );
        // The first cell is the last item.
        assert_eq!(check(vec![cell(2, true), without(3)]), Err(INVALID_GRID));
        assert_eq!(check(vec![without(2), cell(3, true)]), Err(PARSE_FAILED));
        let mut unsupported = cell(2, true);
        unsupported.has_unsupported_essential_property = true;
        assert_eq!(check(vec![unsupported]), Err(INVALID_GRID));
        let unknown = item(2, b"what", vec![configuration(true)]);
        assert_eq!(check(vec![unknown]), Err(INVALID_GRID));
    }

    #[test]
    fn the_depth_of_an_image_is_that_of_its_configuration() {
        let check = |properties, is_pixi_required| {
            let meta = with_items(vec![item(1, b"av01", properties)]);
            meta.check_configuration(0, is_pixi_required, &mut Diagnostics::ignored())
        };
        assert_eq!(check(vec![configuration(false), pixi(8)], true), Ok(()));
        assert_eq!(
            check(vec![configuration(false), pixi(10)], false),
            Err(PARSE_FAILED)
        );
        assert_eq!(check(vec![configuration(false)], false), Ok(()));
        assert_eq!(check(vec![configuration(false)], true), Err(PARSE_FAILED));
        assert_eq!(check(vec![pixi(8)], false), Err(PARSE_FAILED));
    }

    #[test]
    fn a_tone_mapped_item_has_a_base_image_and_a_gain_map() {
        let find = |inputs: &[&[u32]]| {
            let items = (1..).zip(inputs).map(|(id, inputs)| Item {
                inputs: inputs.to_vec(),
                ..item(id, b"tmap", Vec::new())
            });
            let meta = with_items(items.collect());
            assert!(meta.has_tone_mapped_image());
            meta.tone_mapped_item(8, &mut Diagnostics::ignored())
        };
        assert_eq!(find(&[&[9, 8], &[8, 7], &[8, 6]]), Ok(Some((1, 7))));
        assert_eq!(find(&[&[9, 8]]), Ok(None));
        for inputs in [&[][..], &[8], &[8, 7, 6]] {
            assert_eq!(find(&[inputs]), Err(AVIF_RESULT_INVALID_TONE_MAPPED_IMAGE));
        }
    }

    #[test]
    fn the_inputs_of_a_sample_transform_have_the_same_format() {
        let check = |properties, inputs: Vec<Item>| {
            let mut transform = item(1, b"sato", properties);
            transform.inputs = inputs.iter().map(|input| input.id).collect();
            let mut items = vec![transform];
            items.extend(inputs);
            with_items(items).check_sample_transform(0, &mut Diagnostics::ignored())
        };
        let valid = || vec![pixi(16), extents(4, 4)];
        let input = |id, size, is_monochrome| {
            let properties = vec![extents(size, size), configuration(is_monochrome)];
            item(id, b"av01", properties)
        };
        let two = |other| vec![input(2, 4, false), other];
        assert_eq!(check(valid(), two(input(3, 4, false))), Ok(16));
        for (properties, expected) in [
            (vec![extents(4, 4)], PARSE_FAILED),
            (vec![pixi(9), extents(4, 4)], AVIF_RESULT_NOT_IMPLEMENTED),
            (vec![pixi(8)], PARSE_FAILED),
        ] {
            assert_eq!(check(properties, Vec::new()), Err(expected));
        }
        for other in [
            input(3, 5, false),
            input(3, 4, true),
            item(3, b"av01", vec![extents(4, 4)]),
            item(3, b"av01", vec![configuration(false)]),
        ] {
            assert_eq!(check(valid(), two(other)), Err(PARSE_FAILED));
        }
        // A grid has the format of its first cell.
        let mut grid = item(3, b"grid", vec![extents(4, 4)]);
        assert_eq!(check(valid(), two(grid)), Err(PARSE_FAILED));
        grid = item(3, b"grid", vec![extents(4, 4)]);
        grid.inputs = vec![2];
        assert_eq!(check(valid(), two(grid)), Ok(16));
    }
}
