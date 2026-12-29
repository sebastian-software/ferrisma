// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/read.c.

//! Parsers for the boxes and items whose content stands on its own: item properties,
//! derived images, the headers of a track and the file type.
//!
//! The messages in the diagnostics are those of the C code.

#![forbid(unsafe_code)]
#![warn(nonstandard_style, unused, missing_docs, clippy::all)]

use core::ffi::CStr;
use core::fmt;

use crate::avif::{dimensions_too_large, ErrorCode, MAX_AV1_LAYER_COUNT};
use crate::colr::{ColorPrimaries, MatrixCoefficients, TransferCharacteristics, YuvRange};
use crate::diag::Diagnostics;
use crate::stream::{BoxHeader, ReadError, Reader};
use crate::tiles::Grid;
use crate::utils::{push, vec_with_capacity};

pub(crate) const URN_ALPHA0: &CStr = c"urn:mpeg:mpegB:cicp:systems:auxiliary:alpha";
const URN_ALPHA1: &CStr = c"urn:mpeg:hevc:2015:auxid:1";
pub(crate) const CONTENT_TYPE_XMP: &CStr = c"application/rdf+xml";

pub(crate) const INDEFINITE_DURATION_64: u64 = u64::MAX;
const INDEFINITE_DURATION_32: u32 = u32::MAX;

/// The coded bitstream format of an item or track sample entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CodecType {
    Unknown,
    Av1,
}

/// AV1 codec configuration (`av1C`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct CodecConfiguration {
    pub seq_profile: u8,
    pub seq_level_idx_0: u8,
    pub seq_tier_0: u8,
    pub high_bitdepth: u8,
    pub twelve_bit: u8,
    pub monochrome: u8,
    pub chroma_subsampling_x: u8,
    pub chroma_subsampling_y: u8,
    pub chroma_sample_position: u8,
}

/// Pixel aspect ratio (`pasp`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PixelAspectRatio {
    pub h_spacing: u32,
    pub v_spacing: u32,
}

/// Clean aperture crop (`clap`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CleanAperture {
    pub width_n: u32,
    pub width_d: u32,
    pub height_n: u32,
    pub height_d: u32,
    pub horiz_off_n: u32,
    pub horiz_off_d: u32,
    pub vert_off_n: u32,
    pub vert_off_d: u32,
}

/// Image rotation (`irot`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Rotation {
    pub angle: u8,
}

/// Image mirror (`imir`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Mirror {
    pub axis: u8,
}

/// Content Light Level Information (`avifContentLightLevelInformationBox`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ContentLightLevelInfo {
    /// Maximum content light level in cd/m^2 (`maxCLL`).
    pub max_cll: u16,
    /// Maximum frame-average light level in cd/m^2 (`maxPALL`).
    pub max_pall: u16,
}

/// Why the content of a box is not usable.
pub(crate) enum Failure {
    /// The box ends too early or has another version. This has no message yet.
    Read(ReadError),
    /// The result of the parser. If there is a message, the diagnostics have it.
    Result(ErrorCode),
}

impl From<ReadError> for Failure {
    fn from(error: ReadError) -> Self {
        Self::Read(error)
    }
}

impl From<ErrorCode> for Failure {
    fn from(result: ErrorCode) -> Self {
        Self::Result(result)
    }
}

/// Calls `parse` with a reader for the content of a box. A failed read is reported
/// with the name of the box.
pub(crate) fn parse_box<'a, T>(
    name: &str,
    content: &'a [u8],
    diag: &mut Diagnostics,
    parse: impl FnOnce(&mut Reader<'a>, &mut Diagnostics) -> Result<T, Failure>,
) -> Result<T, ErrorCode> {
    let context = format_args!("Box[{name}]");
    parse_in(context, ErrorCode::BmffParseFailed, content, diag, parse)
}

/// Like [`parse_box`], but with the start of the message and the result for a failed read.
pub(crate) fn parse_in<'a, T>(
    context: impl fmt::Display,
    read_failed: ErrorCode,
    content: &'a [u8],
    diag: &mut Diagnostics,
    parse: impl FnOnce(&mut Reader<'a>, &mut Diagnostics) -> Result<T, Failure>,
) -> Result<T, ErrorCode> {
    let mut reader = Reader {
        data: content,
        offset: 0,
        used_bits: 0,
    };
    parse(&mut reader, diag).map_err(|failure| match failure {
        Failure::Read(error) => {
            diag.report(format_args!("{context}: {error}"));
            read_failed
        }
        Failure::Result(result) => result,
    })
}

/// The codec of an item or of a sample description with this type.
pub(crate) fn codec_type(four_cc: &[u8; 4]) -> CodecType {
    match four_cc {
        b"av01" => CodecType::Av1,
        _ => CodecType::Unknown,
    }
}

/// Reads an integer of at most 8 bits.
fn read_bits_u8(s: &mut Reader, count: usize) -> Result<u8, ReadError> {
    debug_assert!(count <= 8);
    Ok(s.read_bits(count)? as u8)
}

/// Reads bits that must be zero.
fn read_reserved(
    s: &mut Reader,
    count: usize,
    name: &str,
    diag: &mut Diagnostics,
) -> Result<(), Failure> {
    let reserved = s.read_bits(count)?;
    if reserved != 0 {
        diag.report(format_args!(
            "Box[{name}] contains nonzero reserved bits [{reserved}]"
        ));
        return Err(ErrorCode::BmffParseFailed.into());
    }
    Ok(())
}

/// Reads a duration or a time, which has 64 bits in version 1 and 32 bits in version 0.
fn read_time(s: &mut Reader, version: u8) -> Result<u64, ReadError> {
    s.read_uint(if version == 1 { 8 } else { 4 })
}

fn check_time_version(version: u8, name: &str, diag: &mut Diagnostics) -> Result<(), ErrorCode> {
    if version > 1 {
        diag.report(format_args!(
            "Box[{name}] has an unsupported version [{version}]"
        ));
        return Err(ErrorCode::BmffParseFailed);
    }
    Ok(())
}

// Item properties

/// A property of an item or of a track.
#[derive(Clone, Copy)]
pub(crate) enum Property {
    SpatialExtents(SpatialExtents),
    AuxiliaryType(AuxiliaryType),
    ColourInformation(ColourInformation),
    CodecConfiguration(CodecConfiguration),
    PixelAspectRatio(PixelAspectRatio),
    CleanAperture(CleanAperture),
    Rotation(Rotation),
    Mirror(Mirror),
    PixelInformation(PixelInformation),
    OperatingPoint(OperatingPoint),
    LayerSelector(LayerSelector),
    LayerSizes(LayerSizes),
    ContentLightLevel(ContentLightLevelInfo),
    /// A property that libavif does not know, with the type of its box
    Opaque([u8; 4]),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SpatialExtents {
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy)]
pub(crate) struct AuxiliaryType {
    pub is_alpha: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ColourInformation {
    /// A range of the file with an ICC profile, which is not empty.
    Profile {
        offset: u64,
        size: usize,
    },
    Nclx(Nclx),
    Unknown,
}

/// Color signaling with the code points of ITU-T H.273.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Nclx {
    pub primaries: ColorPrimaries,
    pub transfer: TransferCharacteristics,
    pub matrix: MatrixCoefficients,
    pub range: YuvRange,
}

/// All planes have the same depth.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PixelInformation {
    /// From 1 to 4
    pub plane_count: u8,
    pub depth: u8,
}

#[derive(Clone, Copy)]
pub(crate) struct OperatingPoint(pub u8);

/// A layer below [`MAX_AV1_LAYER_COUNT`], or `None` for all layers.
#[derive(Clone, Copy)]
pub(crate) struct LayerSelector(pub Option<u8>);

/// The sizes of all layers but the last one. After a size of zero there is one more
/// layer, which has the rest of the data.
#[derive(Clone, Copy)]
pub(crate) struct LayerSizes(pub [u32; 3]);

pub(crate) fn copy_bytes(bytes: &[u8]) -> Result<Vec<u8>, ErrorCode> {
    let mut copy = vec_with_capacity(bytes.len())?;
    copy.extend_from_slice(bytes);
    Ok(copy)
}

/// The properties of an item or of a track, in the order of the file.
#[derive(Default)]
pub(crate) struct Properties(pub Vec<Property>);

/// Defines methods that return the first property of a kind.
macro_rules! first_property {
    ($($method:ident: $variant:ident -> $value:ty,)*) => {$(
        pub fn $method(&self) -> Option<&$value> {
            self.0.iter().find_map(|property| match property {
                Property::$variant(value) => Some(value),
                _ => None,
            })
        }
    )*};
}

impl Properties {
    first_property! {
        spatial_extents: SpatialExtents -> SpatialExtents,
        auxiliary_type: AuxiliaryType -> AuxiliaryType,
        codec_configuration: CodecConfiguration -> CodecConfiguration,
        pixel_aspect_ratio: PixelAspectRatio -> PixelAspectRatio,
        clean_aperture: CleanAperture -> CleanAperture,
        rotation: Rotation -> Rotation,
        mirror: Mirror -> Mirror,
        pixel_information: PixelInformation -> PixelInformation,
        operating_point: OperatingPoint -> OperatingPoint,
        layer_selector: LayerSelector -> LayerSelector,
        layer_sizes: LayerSizes -> LayerSizes,
        content_light_level: ContentLightLevel -> ContentLightLevelInfo,
    }

    pub fn is_alpha(&self) -> bool {
        self.auxiliary_type().is_some_and(|value| value.is_alpha)
    }

    pub fn colour_information(&self) -> impl Iterator<Item = &ColourInformation> + '_ {
        self.0.iter().filter_map(|property| match property {
            Property::ColourInformation(value) => Some(value),
            _ => None,
        })
    }

    /// The types of the properties that libavif does not know.
    pub fn opaque(&self) -> impl Iterator<Item = [u8; 4]> + '_ {
        self.0.iter().filter_map(|property| match property {
            Property::Opaque(box_type) => Some(*box_type),
            _ => None,
        })
    }

    pub fn push(&mut self, property: Property) -> Result<(), ErrorCode> {
        push(&mut self.0, property)?;
        Ok(())
    }

    /// Appends the properties in the content of an `ipco` box or of a sample entry.
    /// `offset` is the position of the content in the file.
    pub fn parse(
        &mut self,
        offset: u64,
        content: &[u8],
        is_track: bool,
        diag: &mut Diagnostics,
    ) -> Result<(), ErrorCode> {
        parse_box("ipco", content, diag, |s, diag| {
            while !s.remaining().is_empty() {
                let header = s.read_box_header()?;
                let offset = offset.wrapping_add(s.offset as u64);
                let content = s.read(header.size)?;
                self.push(property(&header, offset, content, is_track, diag)?)?;
            }
            Ok(())
        })
    }
}

/// Parses the content of an item property. `offset` is the position of the content in
/// the file.
pub(crate) fn property(
    header: &BoxHeader,
    offset: u64,
    content: &[u8],
    is_track: bool,
    diag: &mut Diagnostics,
) -> Result<Property, ErrorCode> {
    Ok(match &header.box_type {
        b"ispe" => Property::SpatialExtents(parse_box("ispe", content, diag, spatial_extents)?),
        // A track has the same content in a box with another type.
        box_type @ (b"auxC" | b"auxi") if is_track == (box_type == b"auxi") => {
            Property::AuxiliaryType(parse_box("auxC", content, diag, auxiliary_type)?)
        }
        b"colr" => {
            let colr = parse_box("colr", content, diag, |s, diag| {
                colour_information(s, offset, diag)
            })?;
            Property::ColourInformation(colr)
        }
        b"av1C" => {
            Property::CodecConfiguration(parse_box("av1C", content, diag, codec_configuration)?)
        }
        b"pasp" => {
            Property::PixelAspectRatio(parse_box("pasp", content, diag, pixel_aspect_ratio)?)
        }
        b"clap" => Property::CleanAperture(parse_box("clap", content, diag, clean_aperture)?),
        b"irot" => Property::Rotation(parse_box("irot", content, diag, rotation)?),
        b"imir" => Property::Mirror(parse_box("imir", content, diag, mirror)?),
        b"pixi" => Property::PixelInformation(parse_box("pixi", content, diag, pixel_information)?),
        b"a1op" => Property::OperatingPoint(parse_box("a1op", content, diag, operating_point)?),
        b"lsel" => Property::LayerSelector(parse_box("lsel", content, diag, layer_selector)?),
        b"a1lx" => Property::LayerSizes(parse_box("a1lx", content, diag, layer_sizes)?),
        b"clli" => {
            Property::ContentLightLevel(parse_box("clli", content, diag, content_light_level)?)
        }
        box_type => Property::Opaque(*box_type),
    })
}

// ISO/IEC 23008-12 Section 6.5.3.2
fn spatial_extents(s: &mut Reader, _: &mut Diagnostics) -> Result<SpatialExtents, Failure> {
    s.read_flags_of_version(0)?;
    Ok(SpatialExtents {
        width: s.read_u32()?,
        height: s.read_u32()?,
    })
}

fn auxiliary_type(s: &mut Reader, _: &mut Diagnostics) -> Result<AuxiliaryType, Failure> {
    s.read_flags_of_version(0)?;
    let urn = s.read_string()?;
    Ok(AuxiliaryType {
        is_alpha: [URN_ALPHA0, URN_ALPHA1]
            .iter()
            .any(|alpha| alpha.to_bytes() == urn),
    })
}

fn colour_information(
    s: &mut Reader,
    offset: u64,
    diag: &mut Diagnostics,
) -> Result<ColourInformation, Failure> {
    Ok(match &s.read_array()? {
        b"rICC" | b"prof" => {
            let size = s.remaining().len();
            if size == 0 {
                diag.report("Box[colr] contains empty ICC_profile");
                return Err(ErrorCode::BmffParseFailed.into());
            }
            ColourInformation::Profile {
                offset: offset.wrapping_add(s.offset as u64),
                size,
            }
        }
        b"nclx" => {
            let nclx = Nclx {
                primaries: ColorPrimaries(s.read_u16()?),
                transfer: TransferCharacteristics(s.read_u16()?),
                matrix: MatrixCoefficients(s.read_u16()?),
                range: match s.read_bits(1)? {
                    0 => YuvRange::Limited,
                    _ => YuvRange::Full,
                },
            };
            read_reserved(s, 7, "colr", diag)?;
            ColourInformation::Nclx(nclx)
        }
        _ => ColourInformation::Unknown,
    })
}

// https://aomediacodec.github.io/av1-isobmff/v1.2.0.html#av1codecconfigurationbox-syntax
fn codec_configuration(
    s: &mut Reader,
    diag: &mut Diagnostics,
) -> Result<CodecConfiguration, Failure> {
    let marker = s.read_bits(1)?;
    if marker == 0 {
        diag.report(format_args!("av1C contains illegal marker: [{marker}]"));
        return Err(ErrorCode::BmffParseFailed.into());
    }
    let version = s.read_bits(7)?;
    if version != 1 {
        diag.report(format_args!("av1C contains illegal version: [{version}]"));
        return Err(ErrorCode::BmffParseFailed.into());
    }
    let config = CodecConfiguration {
        seq_profile: read_bits_u8(s, 3)?,
        seq_level_idx_0: read_bits_u8(s, 5)?,
        seq_tier_0: read_bits_u8(s, 1)?,
        high_bitdepth: read_bits_u8(s, 1)?,
        twelve_bit: read_bits_u8(s, 1)?,
        monochrome: read_bits_u8(s, 1)?,
        chroma_subsampling_x: read_bits_u8(s, 1)?,
        chroma_subsampling_y: read_bits_u8(s, 1)?,
        chroma_sample_position: read_bits_u8(s, 2)?,
    };
    // The presentation delay has no use here.
    s.skip(1)?;
    Ok(config)
}

fn pixel_aspect_ratio(s: &mut Reader, _: &mut Diagnostics) -> Result<PixelAspectRatio, Failure> {
    Ok(PixelAspectRatio {
        h_spacing: s.read_u32()?,
        v_spacing: s.read_u32()?,
    })
}

fn clean_aperture(s: &mut Reader, _: &mut Diagnostics) -> Result<CleanAperture, Failure> {
    Ok(CleanAperture {
        width_n: s.read_u32()?,
        width_d: s.read_u32()?,
        height_n: s.read_u32()?,
        height_d: s.read_u32()?,
        horiz_off_n: s.read_u32()?,
        horiz_off_d: s.read_u32()?,
        vert_off_n: s.read_u32()?,
        vert_off_d: s.read_u32()?,
    })
}

fn rotation(s: &mut Reader, diag: &mut Diagnostics) -> Result<Rotation, Failure> {
    read_reserved(s, 6, "irot", diag)?;
    Ok(Rotation {
        angle: read_bits_u8(s, 2)?,
    })
}

fn mirror(s: &mut Reader, diag: &mut Diagnostics) -> Result<Mirror, Failure> {
    read_reserved(s, 7, "imir", diag)?;
    Ok(Mirror {
        axis: read_bits_u8(s, 1)?,
    })
}

// ISO/IEC 23008-12 Section 6.5.6.2
fn pixel_information(s: &mut Reader, diag: &mut Diagnostics) -> Result<PixelInformation, Failure> {
    const MAX_PLANE_COUNT: u8 = 4;

    s.read_flags_of_version(0)?;
    let [plane_count] = s.read_array()?;
    if plane_count == 0 || plane_count > MAX_PLANE_COUNT {
        diag.report(format_args!(
            "Box[pixi] contains unsupported plane count [{plane_count}]"
        ));
        return Err(ErrorCode::NotImplemented.into());
    }
    let mut first = None;
    for channel in 0..plane_count {
        let [depth] = s.read_array()?;
        if depth == 0 {
            diag.report(format_args!(
                "Box[pixi] plane depth shall not be 0 for channel {channel}"
            ));
            return Err(ErrorCode::BmffParseFailed.into());
        }
        if depth > 16 {
            diag.report(format_args!(
                "Box[pixi] plane depth {depth} is not supported"
            ));
            return Err(ErrorCode::NotImplemented.into());
        }
        let first = *first.get_or_insert(depth);
        if depth != first {
            diag.report(format_args!(
                "Box[pixi] contains unsupported mismatched plane depths [{depth} != {first}]"
            ));
            return Err(ErrorCode::NotImplemented.into());
        }
    }
    Ok(PixelInformation {
        plane_count,
        depth: first.expect("there is a plane"),
    })
}

// https://aomediacodec.github.io/av1-avif/#operating-point-selector-property-syntax
fn operating_point(s: &mut Reader, diag: &mut Diagnostics) -> Result<OperatingPoint, Failure> {
    let [index] = s.read_array()?;
    if index > 31 {
        diag.report(format_args!(
            "Box[a1op] contains an unsupported operating point [{index}]"
        ));
        return Err(ErrorCode::BmffParseFailed.into());
    }
    Ok(OperatingPoint(index))
}

// ISO/IEC 23008-12 Section 6.5.11.1
fn layer_selector(s: &mut Reader, diag: &mut Diagnostics) -> Result<LayerSelector, Failure> {
    let layer = s.read_u16()?;
    if layer == 0xffff {
        return Ok(LayerSelector(None));
    }
    match u8::try_from(layer) {
        Ok(layer) if u32::from(layer) < MAX_AV1_LAYER_COUNT => Ok(LayerSelector(Some(layer))),
        _ => {
            diag.report(format_args!(
                "Box[lsel] contains an unsupported layer [{layer}]"
            ));
            Err(ErrorCode::BmffParseFailed.into())
        }
    }
}

// https://aomediacodec.github.io/av1-avif/#layered-image-indexing-property-syntax
fn layer_sizes(s: &mut Reader, diag: &mut Diagnostics) -> Result<LayerSizes, Failure> {
    let [large_size] = s.read_array()?;
    if large_size > 1 {
        diag.report(format_args!(
            "Box[a1lx] has bits set in the reserved section [{large_size}]"
        ));
        return Err(ErrorCode::BmffParseFailed.into());
    }
    let mut sizes = [0; 3];
    for size in &mut sizes {
        *size = match large_size {
            0 => s.read_u16()?.into(),
            _ => s.read_u32()?,
        };
    }
    Ok(LayerSizes(sizes))
}

fn content_light_level(
    s: &mut Reader,
    _: &mut Diagnostics,
) -> Result<ContentLightLevelInfo, Failure> {
    Ok(ContentLightLevelInfo {
        max_cll: s.read_bits(16)? as u16,
        max_pall: s.read_bits(16)? as u16,
    })
}

// References

/// A reference from an item or from a track.
struct Reference {
    kind: [u8; 4],
    to_id: u32,
}

#[derive(Default)]
pub(crate) struct References(Vec<Reference>);

impl References {
    pub fn push(&mut self, kind: [u8; 4], to_id: u32) -> Result<(), ErrorCode> {
        push(&mut self.0, Reference { kind, to_id })?;
        Ok(())
    }

    /// The IDs that the references of a kind have.
    pub fn to<'a>(&'a self, kind: &'a [u8; 4]) -> impl Iterator<Item = u32> + 'a {
        self.0
            .iter()
            .filter(move |reference| reference.kind == *kind)
            .map(|reference| reference.to_id)
    }

    pub fn contains(&self, kind: &[u8; 4], to_id: u32) -> bool {
        self.to(kind).any(|id| id == to_id)
    }

    pub fn contains_kind(&self, kind: &[u8; 4]) -> bool {
        self.to(kind).next().is_some()
    }
}

// Derived images

/// Parses the content of a `grid` item. A limit of zero is no limit.
pub(crate) fn image_grid(
    content: &[u8],
    size_limit: u32,
    dimension_limit: u32,
    diag: &mut Diagnostics,
) -> Result<Grid, ErrorCode> {
    parse_box("grid", content, diag, |s, diag| {
        let [version] = s.read_array()?;
        if version != 0 {
            diag.report(format_args!(
                "Box[grid] has unsupported version [{version}]"
            ));
            return Err(ErrorCode::NotImplemented.into());
        }
        let [flags] = s.read_array()?;
        let [rows_minus_one] = s.read_array()?;
        let [columns_minus_one] = s.read_array()?;
        let (width, height) = if flags & 1 == 0 {
            (s.read_u16()?.into(), s.read_u16()?.into())
        } else {
            (s.read_u32()?, s.read_u32()?)
        };
        if width == 0 || height == 0 {
            diag.report(format_args!(
                "Grid box contains illegal dimensions: [{width} x {height}]"
            ));
            return Err(ErrorCode::InvalidImageGrid.into());
        }
        if dimensions_too_large(width, height, size_limit, dimension_limit) {
            diag.report(format_args!(
                "Grid box dimensions are too large: [{width} x {height}]"
            ));
            return Err(ErrorCode::NotImplemented.into());
        }
        if !s.remaining().is_empty() {
            return Err(ErrorCode::BmffParseFailed.into());
        }
        Ok(Grid {
            rows: u32::from(rows_minus_one) + 1,
            columns: u32::from(columns_minus_one) + 1,
            width,
            height,
        })
    })
}

/// The fractions of a channel in the metadata of a gain map.
#[derive(Clone, Copy)]
struct GainMapChannel {
    min: (i32, u32),
    max: (i32, u32),
    gamma: (u32, u32),
    base_offset: (i32, u32),
    alternate_offset: (i32, u32),
}

/// Checks the content of a `tmap` item, which is the metadata of a gain map.
pub(crate) fn check_tone_mapped_image(
    content: &[u8],
    diag: &mut Diagnostics,
) -> Result<(), ErrorCode> {
    const INVALID: ErrorCode = ErrorCode::InvalidToneMappedImage;
    const SUPPORTED_VERSION: u16 = 0;

    parse_in("Box[tmap]", INVALID, content, diag, |s, diag| {
        let [version] = s.read_array()?;
        if version != 0 {
            diag.report(format_args!(
                "Box[tmap] has unsupported version [{version}]"
            ));
            return Err(ErrorCode::NotImplemented.into());
        }
        let minimum_version = s.read_u16()?;
        if minimum_version > SUPPORTED_VERSION {
            diag.report(format_args!(
                "Box[tmap] has unsupported minimum version [{minimum_version}]"
            ));
            return Err(ErrorCode::NotImplemented.into());
        }
        let writer_version = s.read_u16()?;
        if writer_version < minimum_version {
            return Err(INVALID.into());
        }
        let error = gain_map_error(s)?;
        let may_have_new_fields = writer_version > SUPPORTED_VERSION;
        if !may_have_new_fields && !s.remaining().is_empty() {
            return Err(INVALID.into());
        }
        if let Some(message) = error {
            diag.report(message);
            return Err(INVALID.into());
        }
        Ok(())
    })
}

/// Reads the metadata of a gain map, and says what is wrong with it.
fn gain_map_error(s: &mut Reader) -> Result<Option<&'static str>, ReadError> {
    let is_multichannel = s.read_bits(1)? != 0;
    // Whether the gain map uses the color space of the base image, and reserved bits
    s.read_bits(7)?;
    // For the base image and the alternate image
    let headrooms = [read_fraction(s)?, read_fraction(s)?];
    let first = gain_map_channel(s)?;
    let mut channels = [first; 3];
    if is_multichannel {
        for channel in &mut channels[1..] {
            *channel = gain_map_channel(s)?;
        }
    }
    let has_no_denominator = headrooms.iter().any(|(_, denominator)| *denominator == 0);
    Ok(channels
        .iter()
        .find_map(gain_map_channel_error)
        .or(has_no_denominator.then_some("Headroom denominator is 0 in gain map metadata")))
}

fn gain_map_channel_error(channel: &GainMapChannel) -> Option<&'static str> {
    let (min, max, gamma) = (channel.min, channel.max, channel.gamma);
    let denominators = [
        min.1,
        max.1,
        gamma.1,
        channel.base_offset.1,
        channel.alternate_offset.1,
    ];
    if denominators.contains(&0) {
        Some("Per-channel denominator is 0 in gain map metadata")
    } else if i64::from(max.0) * i64::from(min.1) < i64::from(min.0) * i64::from(max.1) {
        Some("Per-channel max is less than per-channel min in gain map metadata")
    } else if gamma.0 == 0 {
        Some("Per-channel gamma is 0 in gain map metadata")
    } else {
        None
    }
}

fn gain_map_channel(s: &mut Reader) -> Result<GainMapChannel, ReadError> {
    Ok(GainMapChannel {
        min: read_signed_fraction(s)?,
        max: read_signed_fraction(s)?,
        gamma: read_fraction(s)?,
        base_offset: read_signed_fraction(s)?,
        alternate_offset: read_signed_fraction(s)?,
    })
}

/// Reads a numerator and a denominator.
fn read_fraction(s: &mut Reader) -> Result<(u32, u32), ReadError> {
    Ok((s.read_u32()?, s.read_u32()?))
}

fn read_signed_fraction(s: &mut Reader) -> Result<(i32, u32), ReadError> {
    let (numerator, denominator) = read_fraction(s)?;
    Ok((numerator as i32, denominator))
}

// Headers

/// Parses a `hdlr` box and returns the type of the handler.
pub(crate) fn handler(content: &[u8], diag: &mut Diagnostics) -> Result<[u8; 4], ErrorCode> {
    parse_box("hdlr", content, diag, |s, diag| {
        s.read_flags_of_version(0)?;
        if s.read_u32()? != 0 {
            diag.report("Box[hdlr] contains a pre_defined value that is nonzero");
            return Err(ErrorCode::BmffParseFailed.into());
        }
        let handler_type = s.read_array()?;
        for _ in 0..3 {
            // Reserved
            s.read_u32()?;
        }
        // The name has no use here, but it must have a terminator.
        s.read_string()?;
        Ok(handler_type)
    })
}

/// The content of a `tkhd` box.
pub(crate) struct TrackHeader {
    pub id: u32,
    pub duration: u64,
    pub width: u32,
    pub height: u32,
}

pub(crate) fn track_header(
    content: &[u8],
    diag: &mut Diagnostics,
) -> Result<TrackHeader, ErrorCode> {
    parse_box("tkhd", content, diag, |s, diag| {
        let (version, _) = s.read_version_and_flags()?;
        check_time_version(version, "tkhd", diag)?;
        // Creation time and modification time
        read_time(s, version)?;
        read_time(s, version)?;
        let id = s.read_u32()?;
        // Reserved
        s.read_u32()?;
        let mut duration = read_time(s, version)?;
        if version == 0 && duration == u64::from(INDEFINITE_DURATION_32) {
            duration = INDEFINITE_DURATION_64;
        }
        // Reserved fields, layer, alternate group, volume and matrix
        s.skip(52)?;
        // The dimensions are 16.16 fixed-point numbers.
        Ok(TrackHeader {
            id,
            duration,
            width: s.read_u32()? >> 16,
            height: s.read_u32()? >> 16,
        })
    })
}

/// The content of a `mdhd` box.
pub(crate) struct MediaHeader {
    pub timescale: u32,
    pub duration: u64,
}

pub(crate) fn media_header(
    content: &[u8],
    diag: &mut Diagnostics,
) -> Result<MediaHeader, ErrorCode> {
    parse_box("mdhd", content, diag, |s, diag| {
        let (version, _) = s.read_version_and_flags()?;
        check_time_version(version, "mdhd", diag)?;
        // Creation time and modification time
        read_time(s, version)?;
        read_time(s, version)?;
        Ok(MediaHeader {
            timescale: s.read_u32()?,
            duration: read_time(s, version)?,
        })
    })
}

/// Parses an `edts` box. Returns the duration of the segment that repeats, or `None` if
/// the track does not repeat.
pub(crate) fn edit(content: &[u8], diag: &mut Diagnostics) -> Result<Option<u64>, ErrorCode> {
    parse_box("edts", content, diag, |s, diag| {
        let mut edit = None;
        while !s.remaining().is_empty() {
            let header = s.read_box_header()?;
            let content = s.read(header.size)?;
            if &header.box_type == b"elst" {
                if edit.is_some() {
                    diag.report("More than one [elst] Box was found.");
                    return Err(ErrorCode::BmffParseFailed.into());
                }
                edit = Some(edit_list(content, diag)?);
            }
        }
        edit.ok_or_else(|| {
            diag.report("Box[edts] contains no [elst] Box.");
            ErrorCode::BmffParseFailed.into()
        })
    })
}

fn edit_list(content: &[u8], diag: &mut Diagnostics) -> Result<Option<u64>, ErrorCode> {
    parse_box("elst", content, diag, |s, diag| {
        let (version, flags) = s.read_version_and_flags()?;
        if flags & 1 == 0 {
            return Ok(None);
        }
        let entry_count = s.read_u32()?;
        if entry_count != 1 {
            diag.report(format_args!(
                "Box[elst] contains an entry_count != 1 [{entry_count}]"
            ));
            return Err(ErrorCode::BmffParseFailed.into());
        }
        check_time_version(version, "elst", diag)?;
        let segment_duration = read_time(s, version)?;
        if segment_duration == 0 {
            diag.report("Box[elst] Invalid value for segment_duration (0).");
            return Err(ErrorCode::BmffParseFailed.into());
        }
        Ok(Some(segment_duration))
    })
}

pub(crate) type Brand = [u8; 4];

/// The content of a `ftyp` box.
pub(crate) struct FileType<'a> {
    pub major_brand: Brand,
    pub compatible_brands: &'a [Brand],
}

impl FileType<'_> {
    pub fn has_brand(&self, brand: &Brand) -> bool {
        self.major_brand == *brand || self.compatible_brands.contains(brand)
    }

    /// Whether libavif can read the file.
    pub fn is_compatible(&self) -> bool {
        self.has_brand(b"avif") || self.has_brand(b"avis")
    }
}

pub(crate) fn file_type<'a>(
    content: &'a [u8],
    diag: &mut Diagnostics,
) -> Result<FileType<'a>, ErrorCode> {
    parse_box("ftyp", content, diag, |s, diag| {
        let major_brand = s.read_array()?;
        // The minor version
        s.read(4)?;
        let brands = s.remaining();
        let (compatible_brands, rest) = brands.as_chunks();
        if !rest.is_empty() {
            diag.report(format_args!(
                "Box[ftyp] contains a compatible brands section that isn't divisible by 4 [{}]",
                brands.len()
            ));
            return Err(ErrorCode::BmffParseFailed.into());
        }
        Ok(FileType {
            major_brand,
            compatible_brands,
        })
    })
}

/// Whether the data starts with a complete `ftyp` box of a file that libavif can read.
pub(crate) fn is_compatible_file(data: &[u8]) -> bool {
    let mut s = Reader {
        data,
        offset: 0,
        used_bits: 0,
    };
    let content = s
        .read_box_header_partial(true)
        .ok()
        .filter(|header| &header.box_type == b"ftyp" && !header.is_size_zero)
        .and_then(|header| s.read(header.size).ok());
    content
        .and_then(|content| file_type(content, &mut Diagnostics::default()).ok())
        .is_some_and(|file_type| file_type.is_compatible())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const PARSE_FAILED: ErrorCode = ErrorCode::BmffParseFailed;
    const NOT_IMPLEMENTED: ErrorCode = ErrorCode::NotImplemented;

    /// Appends a box to `bytes`.
    pub(crate) fn push_box(bytes: &mut Vec<u8>, box_type: &[u8; 4], content: &[u8]) {
        bytes.extend((content.len() as u32 + 8).to_be_bytes());
        bytes.extend(box_type);
        bytes.extend(content);
    }

    /// The content of a full box of version 0.
    pub(crate) fn words(values: &[u32]) -> Vec<u8> {
        let words = [0].iter().chain(values);
        words.flat_map(|value| value.to_be_bytes()).collect()
    }

    pub(crate) fn boxes(list: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
        let mut bytes = Vec::new();
        for (box_type, content) in list {
            push_box(&mut bytes, box_type, content);
        }
        bytes
    }

    fn parse_property(
        box_type: &[u8; 4],
        content: &[u8],
        is_track: bool,
    ) -> Result<Property, ErrorCode> {
        let header = BoxHeader {
            is_size_zero: false,
            size: content.len(),
            box_type: *box_type,
        };
        property(
            &header,
            1000,
            content,
            is_track,
            &mut Diagnostics::default(),
        )
    }

    #[test]
    fn properties_check_their_values() {
        for (box_type, content, error) in [
            (b"ispe", &[0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 2][..], None),
            (
                b"ispe",
                &[0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0],
                Some(PARSE_FAILED),
            ),
            (
                b"ispe",
                &[1, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 2],
                Some(PARSE_FAILED),
            ),
            (b"auxC", b"\0\0\0\0urn", Some(PARSE_FAILED)),
            (b"colr", b"prof", Some(PARSE_FAILED)),
            (b"colr", b"nclx\0\x01\0\x0d\0\x06\x80", None),
            (b"colr", b"nclx\0\x01\0\x0d\0\x06\x81", Some(PARSE_FAILED)),
            (b"colr", b"none", None),
            (b"av1C", &[0x81, 0, 0, 0], None),
            (b"av1C", &[0x01, 0, 0, 0], Some(PARSE_FAILED)),
            (b"av1C", &[0x82, 0, 0, 0], Some(PARSE_FAILED)),
            (b"pasp", &[0; 8], None),
            (b"pasp", &[0; 7], Some(PARSE_FAILED)),
            (b"clap", &[0; 32], None),
            (b"clap", &[0; 31], Some(PARSE_FAILED)),
            (b"clli", &[0; 4], None),
            (b"clli", &[0; 3], Some(PARSE_FAILED)),
            (b"irot", &[3], None),
            (b"irot", &[4], Some(PARSE_FAILED)),
            (b"imir", &[1], None),
            (b"imir", &[2], Some(PARSE_FAILED)),
            (b"pixi", &[0, 0, 0, 0, 0], Some(NOT_IMPLEMENTED)),
            (
                b"pixi",
                &[0, 0, 0, 0, 5, 8, 8, 8, 8, 8],
                Some(NOT_IMPLEMENTED),
            ),
            (b"pixi", &[0, 0, 0, 0, 4, 16, 16, 16, 16], None),
            (b"pixi", &[0, 0, 0, 0, 1, 0], Some(PARSE_FAILED)),
            (b"pixi", &[0, 0, 0, 0, 1, 17], Some(NOT_IMPLEMENTED)),
            (b"pixi", &[0, 0, 0, 0, 2, 8, 10], Some(NOT_IMPLEMENTED)),
            (b"a1op", &[31], None),
            (b"a1op", &[32], Some(PARSE_FAILED)),
            (b"lsel", &[0xff, 0xff], None),
            (b"lsel", &[0, 3], None),
            (b"lsel", &[0, 4], Some(PARSE_FAILED)),
            (b"a1lx", &[0, 0, 1, 0, 2, 0, 3], None),
            (b"a1lx", &[1, 0, 1, 0, 2, 0, 3], Some(PARSE_FAILED)),
            (b"a1lx", &[2, 0, 1, 0, 2, 0, 3], Some(PARSE_FAILED)),
        ] {
            let name = str::from_utf8(box_type).unwrap();
            assert_eq!(
                parse_property(box_type, content, false).err(),
                error,
                "{name} {content:?}"
            );
        }
    }

    #[test]
    fn the_auxiliary_type_has_another_box_in_a_track() {
        for (box_type, is_track, is_known) in [
            (b"auxC", false, true),
            (b"auxC", true, false),
            (b"auxi", false, false),
            (b"auxi", true, true),
        ] {
            let property = parse_property(box_type, b"\0\0\0\0\0", is_track);
            assert_eq!(matches!(property, Ok(Property::AuxiliaryType(_))), is_known);
            assert_eq!(matches!(property, Ok(Property::Opaque(_))), !is_known);
        }
    }

    #[test]
    fn an_auxiliary_image_is_alpha_with_one_of_two_names() {
        for (name, is_alpha) in [
            ("urn:mpeg:mpegB:cicp:systems:auxiliary:alpha\0", true),
            ("urn:mpeg:hevc:2015:auxid:1\0subtypes", true),
            ("urn:mpeg:hevc:2015:auxid:10\0", false),
            ("urn:mpeg:hevc:2015:auxid:\0", false),
        ] {
            let content = [b"\0\0\0\0", name.as_bytes()].concat();
            let mut properties = Properties::default();
            assert!(!properties.is_alpha());
            let property = parse_property(b"auxC", &content, false).ok().unwrap();
            assert!(properties.push(property).is_ok());
            assert_eq!(properties.is_alpha(), is_alpha, "{name}");
        }
    }

    #[test]
    fn a_profile_is_a_range_of_the_file() {
        let Ok(Property::ColourInformation(colr)) = parse_property(b"colr", b"rICCdata!", false)
        else {
            panic!("the box is valid");
        };
        let expected = ColourInformation::Profile {
            offset: 1004,
            size: 5,
        };
        assert_eq!(colr, expected);
    }

    #[test]
    fn a_container_has_known_and_opaque_properties_in_the_order_of_the_file() {
        let user_type = *b"0123456789abcdef";
        let mut content = Vec::new();
        push_box(&mut content, b"irot", &[1]);
        push_box(&mut content, b"uuid", &[&user_type[..], b"abc"].concat());
        push_box(&mut content, b"irot", &[2]);
        push_box(&mut content, b"free", b"");
        let mut diag = Diagnostics::default();
        let mut properties = Properties::default();
        assert_eq!(properties.parse(0, &content, false, &mut diag), Ok(()));
        // A second container appends its properties.
        assert_eq!(properties.parse(0, &content, false, &mut diag), Ok(()));

        assert_eq!(properties.0.len(), 8);
        assert_eq!(properties.rotation().map(|value| value.angle), Some(1));
        assert!(properties.mirror().is_none());
        let opaque: Vec<_> = properties.opaque().collect();
        assert_eq!(opaque, [*b"uuid", *b"free", *b"uuid", *b"free"]);

        content.pop();
        assert_eq!(
            properties.parse(0, &content, false, &mut diag),
            Err(PARSE_FAILED)
        );
    }

    #[test]
    fn a_reference_has_a_kind_and_a_target() {
        let mut references = References::default();
        for (kind, to_id) in [(*b"auxl", 2), (*b"cdsc", 1), (*b"auxl", 3)] {
            assert_eq!(references.push(kind, to_id), Ok(()));
        }
        assert!(references.to(b"auxl").eq([2, 3]));
        assert!(references.contains(b"cdsc", 1));
        assert!(!references.contains(b"cdsc", 2));
        assert!(references.contains_kind(b"cdsc"));
        assert!(!references.contains_kind(b"thmb"));
    }

    #[test]
    fn a_grid_has_nonzero_dimensions_within_the_limits() {
        let grid = |content: &[u8]| {
            image_grid(content, 6, 0, &mut Diagnostics::default())
                .map(|grid| (grid.rows, grid.columns, grid.width, grid.height))
        };
        assert_eq!(grid(&[0, 0, 0, 255, 0, 2, 0, 3]), Ok((1, 256, 2, 3)));
        let large = [0, 1, 1, 0, 0, 0, 0, 3, 0, 0, 0, 2];
        assert_eq!(grid(&large), Ok((2, 1, 3, 2)));
        assert_eq!(grid(&[1, 0, 0, 0, 0, 2, 0, 3]), Err(NOT_IMPLEMENTED));
        assert_eq!(
            grid(&[0, 0, 0, 0, 0, 2, 0, 0]),
            Err(ErrorCode::InvalidImageGrid)
        );
        assert_eq!(grid(&[0, 0, 0, 0, 0, 2, 0, 4]), Err(NOT_IMPLEMENTED));
        assert_eq!(grid(&[0, 0, 0, 0, 0, 2, 0, 3, 0]), Err(PARSE_FAILED));
    }

    #[test]
    fn the_metadata_of_a_gain_map_has_one_or_three_channels() {
        const INVALID: Result<(), ErrorCode> = Err(ErrorCode::InvalidToneMappedImage);

        let check = |content: &[u8]| check_tone_mapped_image(content, &mut Diagnostics::default());
        // Two headrooms, and the minimum, the maximum, the gamma and two offsets of a channel
        let bytes = |values: &[u32]| values.iter().flat_map(|v| v.to_be_bytes()).collect();
        let headrooms: Vec<u8> = bytes(&[0, 1, 1, 1]);
        let channel: Vec<u8> = bytes(&[0, 1, 0, 1, 1, 1, 0, 1, 0, 1]);
        let header = |writer_version, flags| vec![0, 0, 0, 0, writer_version, flags];
        let one = |header: Vec<u8>| [&header[..], &headrooms, &channel].concat();
        let mut content = one(header(0, 0x40));
        assert_eq!(check(&content), Ok(()));
        content.push(0);
        assert_eq!(check(&content), INVALID);
        // Only a newer writer adds data.
        content[4] = 1;
        assert_eq!(check(&content), Ok(()));
        // Three channels need more data.
        content = one(header(0, 0x80));
        assert_eq!(check(&content), INVALID);
        content.extend([&channel[..], &channel].concat());
        assert_eq!(check(&content), Ok(()));
        content[2] = 1;
        assert_eq!(check(&content), Err(NOT_IMPLEMENTED));
    }

    #[test]
    fn the_metadata_of_a_gain_map_must_have_valid_values() {
        const VALID: GainMapChannel = GainMapChannel {
            min: (-1, 2),
            max: (-2, 4),
            gamma: (1, 1),
            base_offset: (0, 1),
            alternate_offset: (0, 1),
        };
        let invalid = |change: fn(&mut GainMapChannel)| {
            let mut channel = VALID;
            change(&mut channel);
            gain_map_channel_error(&channel)
                .unwrap()
                .strip_prefix("Per-channel ")
                .and_then(|message| message.strip_suffix(" in gain map metadata"))
        };
        assert_eq!(gain_map_channel_error(&VALID), None);
        let without_denominator: [fn(&mut GainMapChannel); 5] = [
            |channel| channel.min.1 = 0,
            |channel| channel.max.1 = 0,
            |channel| channel.gamma.1 = 0,
            |channel| channel.base_offset.1 = 0,
            |channel| channel.alternate_offset.1 = 0,
        ];
        for change in without_denominator {
            assert_eq!(invalid(change), Some("denominator is 0"));
        }
        let smaller = invalid(|channel| channel.max.0 = -3);
        assert_eq!(smaller, Some("max is less than per-channel min"));
        assert_eq!(invalid(|channel| channel.gamma.0 = 0), Some("gamma is 0"));
    }

    #[test]
    fn an_unknown_duration_has_all_bits_set() {
        let header = |content: &[u8]| {
            track_header(content, &mut Diagnostics::default())
                .map(|header| (header.id, header.duration, header.width, header.height))
        };
        let mut content = vec![0; 84];
        content[15] = 7;
        content[20..24].fill(0xff);
        content[77] = 5;
        content[81] = 6;
        assert_eq!(header(&content), Ok((7, u64::MAX, 5, 6)));
        content[23] = 0xfe;
        assert_eq!(header(&content), Ok((7, 0xffff_fffe, 5, 6)));
        content[0] = 2;
        assert_eq!(header(&content), Err(PARSE_FAILED));

        // Version 1 has times of 64 bits.
        content[0] = 1;
        assert_eq!(header(&content), Err(PARSE_FAILED));
        content = vec![0; 96];
        content[0] = 1;
        content[23] = 7;
        content[32..36].fill(0xff);
        content[89] = 5;
        content[93] = 6;
        assert_eq!(header(&content), Ok((7, 0xffff_ffff, 5, 6)));
    }

    #[test]
    fn media_headers_have_two_versions() {
        let header = |content: &[u8]| {
            media_header(content, &mut Diagnostics::default())
                .map(|header| (header.timescale, header.duration))
        };
        let mut content = vec![0; 20];
        content[15] = 3;
        content[16] = 1;
        assert_eq!(header(&content), Ok((3, 1 << 24)));
        content[0] = 1;
        assert_eq!(header(&content), Err(PARSE_FAILED));
        content = vec![0; 32];
        content[0] = 1;
        content[23] = 3;
        content[24] = 1;
        assert_eq!(header(&content), Ok((3, 1 << 56)));
        content[0] = 2;
        assert_eq!(header(&content), Err(PARSE_FAILED));
    }

    #[test]
    fn a_handler_has_a_name() {
        let parse = |content: &[u8]| handler(content, &mut Diagnostics::default());
        let mut content = [0; 25];
        content[8..12].copy_from_slice(b"pict");
        assert_eq!(parse(&content), Ok(*b"pict"));
        assert_eq!(parse(&content[..24]), Err(PARSE_FAILED));
        content[7] = 1;
        assert_eq!(parse(&content), Err(PARSE_FAILED));
    }

    #[test]
    fn an_edit_box_has_one_edit_list() {
        let parse = |content: &[u8]| edit(content, &mut Diagnostics::default());
        let mut content = Vec::new();
        push_box(&mut content, b"free", &[]);
        assert_eq!(parse(&content), Err(PARSE_FAILED));
        push_box(&mut content, b"elst", &[0; 4]);
        assert_eq!(parse(&content), Ok(None));
        push_box(&mut content, b"elst", &[0; 4]);
        assert_eq!(parse(&content), Err(PARSE_FAILED));

        for (list, expected) in [
            (&[0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 9][..], Ok(Some(9))),
            (&[0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 0], Err(PARSE_FAILED)),
            (&[0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0, 9], Err(PARSE_FAILED)),
            (&[2, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 9], Err(PARSE_FAILED)),
            (&[1, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 9], Err(PARSE_FAILED)),
            (
                &[1, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 0],
                Ok(Some(1 << 32)),
            ),
        ] {
            content.clear();
            push_box(&mut content, b"elst", list);
            assert_eq!(parse(&content), expected);
        }
    }

    #[test]
    fn a_compatible_file_starts_with_a_complete_file_type() {
        let mut data = Vec::new();
        push_box(&mut data, b"ftyp", b"mif1\0\0\0\0mif1avis");
        assert!(!is_compatible_file(&data[..data.len() - 1]));
        assert!(is_compatible_file(&data));
        data.push(0);
        assert!(is_compatible_file(&data));
        // A box of size zero ends with the file.
        data[3] = 0;
        assert!(!is_compatible_file(&data));

        for (content, expected) in [
            (&b"avif\0\0\0\0"[..], true),
            (b"avif\0\0\0\0mif", false),
            (b"mif1\0\0\0\0heic", false),
        ] {
            data.clear();
            push_box(&mut data, b"ftyp", content);
            assert_eq!(is_compatible_file(&data), expected);
        }
    }
}
