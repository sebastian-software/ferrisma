//! What the file of a [`Decoder`] says besides its image.
//!
//! None of this reads the file again or decodes a sample.

use super::{
    ChromaSamplePosition, Cicp, ColorPrimaries, Decoder, Error, MatrixCoefficients, PixelFormat,
    Result, TransferCharacteristics, YuvRange,
};
use crate::boxes::{self, ColourInformation, Properties, Property};
use crate::decoder;
use crate::items::Meta;
use crate::obu::parse_sequence_header;
use crate::tiles::{is_alpha, Grid};
use crate::types::*;
use crate::utils::vec_with_capacity;

/// Color signaling with the code points of ITU-T H.273.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Nclx {
    /// Primaries, transfer characteristics and matrix coefficients
    pub cicp: Cicp,
    /// The range of the samples
    pub range: YuvRange,
}

/// What a file has besides the image that a decoder returns.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)]
pub struct ContainerFindings {
    /// A gain map
    pub gain_map: bool,
    /// Exif metadata
    pub exif: bool,
    /// XMP metadata
    pub xmp: bool,
    /// More than one item with Exif metadata
    pub extra_exif: bool,
    /// More than one item with XMP metadata
    pub extra_xmp: bool,
    /// Metadata of another type
    pub other_metadata: bool,
    /// Properties that do not change the decoded image, of an item that it is made of
    pub unknown_properties: bool,
    /// One of them is `mdcv`, the color volume of the mastering display.
    pub mastering_display: bool,
    /// One of them is neither `clli` nor `mdcv`.
    pub unknown_non_hdr_properties: bool,
}

/// What the items of a file say. The image is made of the primary item, its alpha item, and
/// the cells of both if they are grids.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)]
pub struct ContainerMetadata {
    /// The color signaling of the primary item
    pub nclx: Option<Nclx>,
    /// Position and size of the ICC profile of the primary item in the file
    pub icc_range: Option<(u64, usize)>,
    /// The primary item has two profiles, two color signalings, or two sizes.
    pub duplicate_property: bool,
    /// Width and height of the primary item
    pub extent: Option<(u32, u32)>,
    /// The pixels of the largest item that the image is made of
    pub max_consumed_extent_pixels: Option<u64>,
    /// Quarter turns of the primary item, anticlockwise
    pub rotation: u8,
    /// How the primary item is mirrored: 0 exchanges top and bottom, 1 left and right.
    pub mirror: Option<u8>,
    /// Whether the primary item is cropped (`clap`)
    pub clean_aperture: bool,
    /// Whether the primary item has the mirror before the rotation
    pub mirror_before_rotation: bool,
    /// The first property that a reader must understand, but this one does not
    pub unsupported_essential_property: Option<[u8; 4]>,
    /// What the image does not contain
    pub findings: ContainerFindings,
}

/// The sequence header of an AV1 stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SequenceHeader {
    /// The largest width of a frame
    pub max_width: u32,
    /// The largest height of a frame
    pub max_height: u32,
    /// Bits per sample
    pub depth: u32,
    /// The planes and the size of the chroma planes
    pub yuv_format: PixelFormat,
    /// Where the chroma samples are
    pub chroma_sample_position: ChromaSamplePosition,
    /// Primaries, transfer characteristics and matrix coefficients
    pub cicp: Cicp,
    /// The range of the samples
    pub range: YuvRange,
}

/// A coded image: the whole image, or a cell of a grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TileHeader {
    /// Whether it has the alpha samples
    pub is_alpha: bool,
    /// The width that the file gives, and to which the decoder scales the tile
    pub width: u32,
    /// The height that the file gives
    pub height: u32,
    /// The header of the first sample
    pub sequence: SequenceHeader,
}

/// All coded images that the next image needs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TileHeaders {
    /// The tiles for color and alpha
    pub tiles: Vec<TileHeader>,
    /// Width and height of the images that are grids
    pub grid_extents: Vec<(u32, u32)>,
}

impl Decoder<'_> {
    fn data(&self) -> Option<&decoder::DecoderData> {
        // SAFETY: the decoder is valid, and it owns its data or has none.
        unsafe { self.raw.as_ref().data.as_ref() }
    }

    /// What the items of the file say. This works after [`Self::parse`] has returned, also
    /// with an error. `None` if there is nothing to look at.
    #[must_use]
    pub fn container_metadata(&self) -> Option<ContainerMetadata> {
        let mut metadata = metadata(&self.data()?.meta);
        // The parser refuses a `clap` that is not essential, so the item does not have it.
        let item = self
            .diagnostics()
            .and_then(|message| non_essential_clap_item(&message));
        metadata.clean_aperture |= item.is_some_and(|item| {
            let primary = self.data().map_or(0, |data| data.meta.primary_item_id);
            primary == 0 || item == primary
        });
        Some(metadata)
    }

    /// Whether the file has tracks. This works after [`Self::parse`] has returned, also with
    /// an error.
    #[must_use]
    pub fn has_tracks(&self) -> bool {
        self.data().is_some_and(|data| !data.tracks.is_empty())
    }

    /// Whether the alpha item is rotated or mirrored in another way than the primary item.
    /// This works after [`Self::parse`] has returned, also with an error.
    #[must_use]
    pub fn has_mismatched_alpha_orientation(&self) -> bool {
        self.data()
            .is_some_and(|data| has_mismatched_alpha_orientation(&data.meta))
    }

    /// The sizes and sequence headers of all tiles of the first image. This reads their
    /// samples, but does not decode them.
    pub fn tile_headers(&mut self) -> Result<TileHeaders> {
        if !self.parsed {
            return Err(Error::invalid_argument(
                "Decoder::parse must succeed before calling tile_headers",
            ));
        }
        // SAFETY: the decoder comes from `avifDecoderCreate`, and nothing else accesses it.
        let decoder = unsafe { decoder::Decoder::from_raw(self.raw.as_ptr()) };
        let headers = decoder.ok_or(AVIF_RESULT_NO_CONTENT).and_then(tile_headers);
        self.resume_if_io_panicked();
        headers.map_err(|result| self.error_from_result(result))
    }
}

/// The item that a message of the parser is about, if it is this message.
fn non_essential_clap_item(message: &str) -> Option<u32> {
    let (item, message) = message.strip_prefix("Item ID [")?.split_once(']')?;
    message
        .starts_with(" has a clap property association which must be marked essential, but is not")
        .then(|| item.parse().ok())?
}

fn metadata(meta: &Meta) -> ContainerMetadata {
    let Meta {
        items,
        primary_item_id,
        ..
    } = meta;
    let find_item = |id: u32| items.iter().find(|item| item.id == id);

    let mut result = ContainerMetadata::default();
    let primary_id = *primary_item_id;

    if primary_id != 0 {
        if let Some(primary) = find_item(primary_id) {
            for prop in &primary.properties.0 {
                match prop {
                    Property::ColourInformation(ColourInformation::Nclx(nclx)) => {
                        if result.nclx.is_some() {
                            result.duplicate_property = true;
                        } else {
                            result.nclx = Some(nclx.into());
                        }
                    }
                    Property::ColourInformation(ColourInformation::Profile { offset, size }) => {
                        if result.icc_range.is_some() {
                            result.duplicate_property = true;
                        } else {
                            result.icc_range = Some((*offset, *size));
                        }
                    }
                    Property::SpatialExtents(ispe) => {
                        if result.extent.is_some() {
                            result.duplicate_property = true;
                        } else {
                            result.extent = Some((ispe.width, ispe.height));
                        }
                    }
                    Property::Rotation(irot) => {
                        result.mirror_before_rotation |= result.mirror.is_some();
                        result.rotation = irot.angle & 0b11;
                    }
                    Property::Mirror(imir) => {
                        result.mirror = Some(imir.axis & 1);
                    }
                    Property::CleanAperture(_) => {
                        result.clean_aperture = true;
                    }
                    _ => {}
                }
            }
        }

        // Collect every item the reader consumes: primary, its `dimg` grid
        // cells, alpha auxiliary items referencing a consumed color item
        // (including those libavif would skip for an unsupported essential
        // property), and their `dimg` cells.
        let mut consumed = vec![primary_id];
        let expand_dimg = |consumed: &mut Vec<u32>, start: usize| {
            let mut at = start;
            while at < consumed.len() {
                let id = consumed[at];
                if let Some(item) = find_item(id) {
                    for &target in &item.inputs {
                        if !consumed.contains(&target) {
                            consumed.push(target);
                        }
                    }
                }
                at += 1;
            }
        };
        expand_dimg(&mut consumed, 0);
        let color_count = consumed.len();
        for item in items {
            let references_color = item
                .references
                .to(b"auxl")
                .any(|id| consumed[..color_count].contains(&id));
            if !references_color {
                continue;
            }
            let is_alpha =
                item.properties.0.iter().any(
                    |prop| matches!(prop, Property::AuxiliaryType(aux_type) if aux_type.is_alpha),
                );
            if is_alpha && !consumed.contains(&item.id) {
                consumed.push(item.id);
            }
        }
        expand_dimg(&mut consumed, color_count);

        for &id in &consumed {
            let Some(item) = find_item(id) else {
                continue;
            };
            if item.has_unsupported_essential_property
                && result.unsupported_essential_property.is_none()
            {
                let mut opaque = item.properties.opaque();
                let kind = opaque.next().unwrap_or(*b"????");
                result.unsupported_essential_property = Some(kind);
            }
            for prop in &item.properties.0 {
                match prop {
                    Property::SpatialExtents(ispe) if item.is_usable_image() => {
                        let pixels = u64::from(ispe.width) * u64::from(ispe.height);
                        result.max_consumed_extent_pixels = Some(
                            result
                                .max_consumed_extent_pixels
                                .map_or(pixels, |prev| prev.max(pixels)),
                        );
                    }
                    Property::ContentLightLevel(_) => result.findings.unknown_properties = true,
                    Property::Opaque([b'm', b'd', b'c', b'v']) => {
                        result.findings.unknown_properties = true;
                        result.findings.mastering_display = true;
                    }
                    Property::ColourInformation(ColourInformation::Unknown)
                    | Property::PixelAspectRatio(_)
                    | Property::Opaque(_) => {
                        result.findings.unknown_properties = true;
                        result.findings.unknown_non_hdr_properties = true;
                    }
                    // The reader or the decoder uses these.
                    Property::SpatialExtents(_)
                    | Property::ColourInformation(_)
                    | Property::CodecConfiguration(_)
                    | Property::PixelInformation(_)
                    | Property::Rotation(_)
                    | Property::Mirror(_)
                    | Property::CleanAperture(_)
                    | Property::AuxiliaryType(_)
                    | Property::OperatingPoint(_)
                    | Property::LayerSelector(_)
                    | Property::LayerSizes(_) => {}
                }
            }
        }
    }

    for item in items {
        match &item.item_type {
            b"tmap" => result.findings.gain_map = true,
            b"Exif" => {
                if result.findings.exif {
                    result.findings.extra_exif = true;
                }
                result.findings.exif = true;
            }
            b"mime" => {
                if item.is_xmp {
                    if result.findings.xmp {
                        result.findings.extra_xmp = true;
                    }
                    result.findings.xmp = true;
                } else {
                    result.findings.other_metadata = true;
                }
            }
            b"uri " => result.findings.other_metadata = true,
            _ => {}
        }
    }

    result
}

fn has_mismatched_alpha_orientation(meta: &Meta) -> bool {
    let items = &meta.items;
    let Some(color) = meta.color_item().map(|index| &items[index]) else {
        return false;
    };

    // Follow the same order and selection as `Meta::alpha_item` for alpha
    // associated with the primary item. Synthetic grid alpha has no separate
    // item orientation to compare.
    items
        .iter()
        .find(|item| item.is_usable_image() && item.is_alpha_of(color.id))
        .is_some_and(|alpha| {
            !item_orientation(&color.properties).eq(item_orientation(&alpha.properties))
        })
}

#[derive(PartialEq, Eq)]
enum ItemOrientation {
    Rotation(u8),
    Mirror(u8),
}

/// Compare orientation properties in the order they are associated.
fn item_orientation(properties: &Properties) -> impl Iterator<Item = ItemOrientation> + '_ {
    properties.0.iter().filter_map(|prop| match prop {
        Property::Rotation(irot) => Some(ItemOrientation::Rotation(irot.angle)),
        Property::Mirror(imir) => Some(ItemOrientation::Mirror(imir.axis)),
        _ => None,
    })
}

impl From<&boxes::Nclx> for Nclx {
    fn from(nclx: &boxes::Nclx) -> Self {
        Self {
            cicp: cicp(nclx.primaries, nclx.transfer, nclx.matrix),
            range: YuvRange::from_raw(nclx.range),
        }
    }
}

impl From<avifSequenceHeader> for SequenceHeader {
    fn from(header: avifSequenceHeader) -> Self {
        Self {
            max_width: header.maxWidth,
            max_height: header.maxHeight,
            depth: header.bitDepth,
            yuv_format: PixelFormat::from_raw(header.yuvFormat),
            chroma_sample_position: ChromaSamplePosition::from_raw(header.chromaSamplePosition),
            cicp: cicp(
                header.colorPrimaries,
                header.transferCharacteristics,
                header.matrixCoefficients,
            ),
            range: YuvRange::from_raw(header.range),
        }
    }
}

fn cicp(primaries: u16, transfer: u16, matrix: u16) -> Cicp {
    Cicp {
        color_primaries: ColorPrimaries(primaries),
        transfer_characteristics: TransferCharacteristics(transfer),
        matrix_coefficients: MatrixCoefficients(matrix),
    }
}

fn tile_headers(decoder: decoder::Decoder) -> core::result::Result<TileHeaders, avifResult> {
    let decoder::Decoder {
        data,
        mut input,
        mut diag,
        ..
    } = decoder;
    let decoder::DecoderData { tiles, meta, .. } = data;
    let mut headers = TileHeaders {
        tiles: vec_with_capacity(tiles.list.len())?,
        grid_extents: Vec::new(),
    };
    let grids = tiles.infos.iter().filter_map(|info| info.grid);
    let extents = grids.map(|Grid { width, height, .. }| (width, height));
    headers.grid_extents.extend(extents);
    for tile in &mut tiles.list {
        let sample = match tile.samples.first_mut() {
            Some(sample) if tile.codec_type == AVIF_CODEC_TYPE_AV1 => sample,
            _ => return Err(AVIF_RESULT_NOT_IMPLEMENTED),
        };
        // SAFETY: `DecoderData` has the tiles and their items.
        unsafe { sample.read(meta, &mut input, 0, &mut diag)? };
        let header = parse_sequence_header(sample.data.as_slice(), tile.codec_type);
        headers.tiles.push(TileHeader {
            is_alpha: is_alpha(tile.category),
            width: tile.width,
            height: tile.height,
            sequence: header.ok_or(AVIF_RESULT_BMFF_PARSE_FAILED)?.into(),
        });
    }
    if headers.tiles.iter().all(|tile| tile.is_alpha) {
        return Err(AVIF_RESULT_NO_CONTENT);
    }
    Ok(headers)
}
