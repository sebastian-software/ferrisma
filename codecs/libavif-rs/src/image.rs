// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/avif.c.

//! An image with its planes and its metadata.
//!
//! Only this module changes the size, the depth and the format of an [`Image`], so its planes
//! always match them.

#![warn(nonstandard_style, unused, unsafe_op_in_unsafe_fn, clippy::all)]

use core::ops::Deref;
use core::ptr::{self, NonNull};

use crate::boxes::{copy_bytes, Nclx, Properties};
use crate::exif;
use crate::mem::zeroed_vec;
use crate::plane::{Channel, Plane, SamplesMut};
use crate::types::*;
use crate::utils::vec_with_capacity;

const INVALID: avifResult = AVIF_RESULT_INVALID_ARGUMENT;
const INTERNAL_ERROR: avifResult = AVIF_RESULT_INTERNAL_ERROR;

/// What is needed to interpret the samples of an image.
#[derive(Clone, Copy)]
pub(crate) struct Header {
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    pub format: avifPixelFormat,
    pub chroma_sample_position: avifChromaSamplePosition,
    /// Whether the color values are already multiplied with alpha
    pub is_premultiplied: bool,
    pub color: Nclx,
}

/// The properties that tell a reader how to show the samples.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Transforms {
    pub pixel_aspect_ratio: Option<avifPixelAspectRatioBox>,
    pub clean_aperture: Option<avifCleanApertureBox>,
    pub rotation: Option<avifImageRotation>,
    pub mirror: Option<avifImageMirror>,
}

/// All samples have values.
enum PlaneBuffer {
    /// The samples of an image with up to 8 bits, without padding
    U8(Vec<u8>),
    /// The samples of an image with more than 8 bits, without padding
    U16(Vec<u16>),
    /// Memory of a codec, see [`Image::set_codec_planes`]
    Codec { data: NonNull<u8>, row_bytes: u32 },
}

pub(crate) struct Image {
    /// Private, because the planes must match it.
    header: Header,
    pub content_light_level: avifContentLightLevelInformationBox,
    pub transforms: Transforms,
    icc: Vec<u8>,
    exif: Vec<u8>,
    xmp: Vec<u8>,
    /// By [`Channel`]
    planes: [Option<PlaneBuffer>; 4],
}

impl Header {
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub fn sample_bytes(&self) -> usize {
        if self.depth > 8 {
            2
        } else {
            1
        }
    }

    /// The binary logarithm of how many columns and rows share a chroma sample.
    pub fn chroma_shift(&self) -> (u32, u32) {
        match self.format {
            AVIF_PIXEL_FORMAT_YUV422 => (1, 0),
            AVIF_PIXEL_FORMAT_YUV420 | AVIF_PIXEL_FORMAT_YUV400 => (1, 1),
            _ => (0, 0),
        }
    }

    /// The size of a plane, or zero if the format does not have it.
    pub fn plane_size(&self, channel: Channel) -> (u32, u32) {
        if !channel.is_chroma() {
            return self.size();
        }
        if self.format == AVIF_PIXEL_FORMAT_YUV400 {
            return (0, 0);
        }
        let (shift_x, shift_y) = self.chroma_shift();
        (
            self.width.div_ceil(1 << shift_x),
            self.height.div_ceil(1 << shift_y),
        )
    }

    /// The image for the functions that are still translated C, without planes.
    pub fn as_c(&self) -> avifImage {
        avifImage {
            width: self.width,
            height: self.height,
            depth: self.depth,
            yuvFormat: self.format,
            yuvRange: self.color.range,
            yuvChromaSamplePosition: self.chroma_sample_position,
            alphaPremultiplied: self.is_premultiplied.into(),
            colorPrimaries: self.color.primaries,
            transferCharacteristics: self.color.transfer,
            matrixCoefficients: self.color.matrix,
            ..avifImage::EMPTY
        }
    }

    /// The same with these planes, which must have the size of the header. The pointers can
    /// be used to write as long as nobody else uses `planes`.
    pub fn as_c_mut(&self, planes: &mut [Option<SamplesMut>; 4]) -> avifImage {
        let mut image = self.as_c();
        for (channel, samples) in Channel::ALL.into_iter().zip(planes) {
            if let Some(samples) = samples {
                let (width, _) = self.plane_size(channel);
                image.set_plane(
                    channel,
                    samples.as_mut_ptr(),
                    width * self.sample_bytes() as u32,
                );
            }
        }
        image
    }
}

impl avifImage {
    pub const EMPTY: Self = Self {
        width: 0,
        height: 0,
        depth: 0,
        yuvFormat: AVIF_PIXEL_FORMAT_NONE,
        yuvRange: AVIF_RANGE_FULL,
        yuvChromaSamplePosition: AVIF_CHROMA_SAMPLE_POSITION_UNKNOWN,
        yuvPlanes: [ptr::null_mut(); 3],
        yuvRowBytes: [0; 3],
        alphaPlane: ptr::null_mut(),
        alphaRowBytes: 0,
        alphaPremultiplied: AVIF_FALSE,
        colorPrimaries: AVIF_COLOR_PRIMARIES_UNSPECIFIED,
        transferCharacteristics: AVIF_TRANSFER_CHARACTERISTICS_UNSPECIFIED,
        matrixCoefficients: AVIF_MATRIX_COEFFICIENTS_UNSPECIFIED,
    };

    fn set_plane(&mut self, channel: Channel, data: *mut u8, row_bytes: u32) {
        match channel {
            Channel::A => (self.alphaPlane, self.alphaRowBytes) = (data, row_bytes),
            _ => {
                self.yuvPlanes[channel as usize] = data;
                self.yuvRowBytes[channel as usize] = row_bytes;
            }
        }
    }

    fn plane(&self, channel: Channel) -> (*mut u8, u32) {
        match channel {
            Channel::A => (self.alphaPlane, self.alphaRowBytes),
            _ => (
                self.yuvPlanes[channel as usize],
                self.yuvRowBytes[channel as usize],
            ),
        }
    }
}

impl Transforms {
    pub fn new(properties: &Properties) -> Self {
        Self {
            pixel_aspect_ratio: properties.pixel_aspect_ratio().copied(),
            clean_aperture: properties.clean_aperture().copied(),
            rotation: properties.rotation().copied(),
            mirror: properties.mirror().copied(),
        }
    }
}

impl PlaneBuffer {
    /// Samples that are zero.
    fn zeroed((width, height): (u32, u32), sample_bytes: usize) -> Result<Self, avifResult> {
        // `Image::allocate_planes` has checked the size.
        let len = width as usize * height as usize;
        Ok(match sample_bytes {
            1 => Self::U8(zeroed_vec(len)?),
            _ => Self::U16(zeroed_vec(len)?),
        })
    }

    fn copy(plane: &Plane) -> Result<Self, avifResult> {
        fn copy<'a, T: Copy + 'a>(
            plane: &Plane,
            row: impl Fn(u32) -> Option<&'a [T]>,
        ) -> Result<Vec<T>, avifResult> {
            let mut samples = vec_with_capacity(plane.width() as usize * plane.height() as usize)?;
            for y in 0..plane.height() {
                samples.extend_from_slice(row(y).ok_or(INTERNAL_ERROR)?);
            }
            Ok(samples)
        }

        Ok(match plane.sample_bytes() {
            1 => Self::U8(copy(plane, |y| plane.row_u8(y))?),
            _ => Self::U16(copy(plane, |y| plane.row_u16(y))?),
        })
    }

    /// `None` if the plane belongs to a codec.
    fn samples_mut(&mut self) -> Option<SamplesMut<'_>> {
        match self {
            Self::U8(samples) => Some(SamplesMut::U8(samples)),
            Self::U16(samples) => Some(SamplesMut::U16(samples)),
            Self::Codec { .. } => None,
        }
    }
}

impl Deref for Image {
    type Target = Header;

    fn deref(&self) -> &Header {
        &self.header
    }
}

impl Default for Image {
    fn default() -> Self {
        Self::new(0, 0, 0, AVIF_PIXEL_FORMAT_NONE)
    }
}

impl From<Header> for Image {
    /// An image without planes and metadata.
    fn from(header: Header) -> Self {
        Self {
            header,
            content_light_level: avifContentLightLevelInformationBox {
                maxCLL: 0,
                maxPALL: 0,
            },
            transforms: Transforms::default(),
            icc: Vec::new(),
            exif: Vec::new(),
            xmp: Vec::new(),
            planes: [const { None }; 4],
        }
    }
}

impl Image {
    /// An image without planes.
    pub fn new(width: u32, height: u32, depth: u32, format: avifPixelFormat) -> Self {
        Self::from(Header {
            width,
            height,
            depth,
            format,
            chroma_sample_position: AVIF_CHROMA_SAMPLE_POSITION_UNKNOWN,
            is_premultiplied: false,
            color: Nclx {
                primaries: AVIF_COLOR_PRIMARIES_UNSPECIFIED,
                transfer: AVIF_TRANSFER_CHARACTERISTICS_UNSPECIFIED,
                matrix: AVIF_MATRIX_COEFFICIENTS_UNSPECIFIED,
                range: AVIF_RANGE_FULL,
            },
        })
    }

    /// A copy without planes.
    pub fn copy_metadata(&self) -> Result<Self, avifResult> {
        Ok(Self {
            content_light_level: self.content_light_level,
            transforms: self.transforms,
            icc: copy_bytes(&self.icc)?,
            exif: copy_bytes(&self.exif)?,
            xmp: copy_bytes(&self.xmp)?,
            ..Self::from(self.header)
        })
    }

    /// A copy with the selected planes, as far as this image has them. They belong to the copy.
    pub fn copy(&self, planes: avifPlanesFlags) -> Result<Self, avifResult> {
        let mut copy = self.copy_metadata()?;
        for channel in Channel::ALL {
            if channel.is_in(planes) {
                let plane = self.plane(channel);
                copy.planes[channel as usize] =
                    plane.as_ref().map(PlaneBuffer::copy).transpose()?;
            }
        }
        Ok(copy)
    }

    /// Changes the size and the depth. This frees planes that have others.
    pub fn set_layout(&mut self, width: u32, height: u32, depth: u32) {
        if (self.width, self.height, self.depth) != (width, height, depth) {
            self.free_planes(AVIF_PLANES_ALL);
            self.header.width = width;
            self.header.height = height;
            self.header.depth = depth;
        }
    }

    /// Changes the format. This frees planes that have another one.
    pub fn set_format(&mut self, format: avifPixelFormat) {
        if self.format != format {
            self.free_planes(AVIF_PLANES_YUV);
            self.header.format = format;
        }
    }

    pub fn set_color(&mut self, color: Nclx) {
        self.header.color = color;
    }

    pub fn set_chroma_sample_position(&mut self, position: avifChromaSamplePosition) {
        self.header.chroma_sample_position = position;
    }

    pub fn set_premultiplied(&mut self, is_premultiplied: bool) {
        self.header.is_premultiplied = is_premultiplied;
    }

    /// Adds the transforms that are there.
    pub fn add_transforms(&mut self, transforms: &Transforms) {
        let Transforms {
            pixel_aspect_ratio,
            clean_aperture,
            rotation,
            mirror,
        } = &mut self.transforms;
        *pixel_aspect_ratio = transforms.pixel_aspect_ratio.or(*pixel_aspect_ratio);
        *clean_aperture = transforms.clean_aperture.or(*clean_aperture);
        *rotation = transforms.rotation.or(*rotation);
        *mirror = transforms.mirror.or(*mirror);
    }

    pub fn icc(&self) -> &[u8] {
        &self.icc
    }

    pub fn exif(&self) -> &[u8] {
        &self.exif
    }

    pub fn xmp(&self) -> &[u8] {
        &self.xmp
    }

    pub fn set_icc(&mut self, profile: &[u8]) -> Result<(), avifResult> {
        self.icc = copy_bytes(profile)?;
        Ok(())
    }

    pub fn set_exif(&mut self, payload: &[u8]) -> Result<(), avifResult> {
        self.exif = copy_bytes(payload)?;
        Ok(())
    }

    /// Takes the rotation and the mirroring from the Exif payload, if this is valid.
    pub fn apply_exif_orientation(&mut self) {
        if let Ok(offset) = exif::orientation_offset(&self.exif) {
            let orientation = offset.map(|offset| self.exif[offset]);
            exif::set_orientation(&mut self.transforms, orientation);
        }
    }

    pub fn set_xmp(&mut self, payload: &[u8]) -> Result<(), avifResult> {
        self.xmp = copy_bytes(payload)?;
        Ok(())
    }

    pub fn has_plane(&self, channel: Channel) -> bool {
        self.planes[channel as usize].is_some()
    }

    /// The distance between two rows in bytes, or zero if there is no such plane.
    pub fn row_bytes(&self, channel: Channel) -> u32 {
        match &self.planes[channel as usize] {
            None => 0,
            Some(PlaneBuffer::Codec { row_bytes, .. }) => *row_bytes,
            Some(_) => self.plane_size(channel).0 * self.sample_bytes() as u32,
        }
    }

    pub fn plane(&self, channel: Channel) -> Option<Plane<'_>> {
        let data = match self.planes[channel as usize].as_ref()? {
            PlaneBuffer::U8(samples) => samples.as_ptr(),
            PlaneBuffer::U16(samples) => samples.as_ptr().cast(),
            PlaneBuffer::Codec { data, .. } => data.as_ptr().cast_const(),
        };
        // SAFETY: a plane has the size and the depth that the header says. Its samples have
        // values, and only `&mut self` changes them. For planes of a codec,
        // `set_codec_planes` guarantees this.
        unsafe {
            Plane::new(
                data,
                self.plane_size(channel),
                self.row_bytes(channel) as usize,
                self.sample_bytes(),
            )
        }
    }

    /// The samples of the planes that belong to the image, by [`Channel`].
    pub fn samples_mut(&mut self) -> [Option<SamplesMut<'_>>; 4] {
        let planes = self.planes.each_mut();
        planes.map(|plane| plane.as_mut()?.samples_mut())
    }

    /// Whether all samples of the alpha plane have the highest value, or there is no such
    /// plane.
    pub fn is_opaque(&self) -> bool {
        let Some(plane) = self.plane(Channel::A) else {
            return true;
        };
        let opaque = (1_u32 << self.depth) - 1;
        (0..plane.height()).filter_map(|y| plane.row(y)).all(|row| {
            if plane.sample_bytes() == 1 {
                row.iter().all(|sample| u32::from(*sample) == opaque)
            } else {
                let (samples, _) = row.as_chunks();
                let mut samples = samples.iter().map(|bytes| u16::from_ne_bytes(*bytes));
                samples.all(|sample| u32::from(sample) == opaque)
            }
        })
    }

    /// Adds planes that are not there yet. Their samples are zero. After an error, the image
    /// is as before.
    pub fn allocate_planes(&mut self, planes: avifPlanesFlags) -> Result<(), avifResult> {
        let sample_bytes = self.sample_bytes();
        let row_bytes = self.width.checked_mul(sample_bytes as u32).ok_or(INVALID)?;
        if row_bytes == 0 || self.height == 0 || self.depth == 0 || self.depth > 16 {
            return Err(INVALID);
        }
        isize::try_from(u64::from(row_bytes) * u64::from(self.height)).map_err(|_| INVALID)?;

        let mut new = [const { None }; 4];
        for channel in Channel::ALL {
            let is_in_format = match channel {
                Channel::Y => self.format != AVIF_PIXEL_FORMAT_NONE,
                Channel::U | Channel::V => !matches!(
                    self.format,
                    AVIF_PIXEL_FORMAT_NONE | AVIF_PIXEL_FORMAT_YUV400
                ),
                Channel::A => true,
            };
            if channel.is_in(planes) && is_in_format && !self.has_plane(channel) {
                let buffer = PlaneBuffer::zeroed(self.plane_size(channel), sample_bytes)?;
                new[channel as usize] = Some(buffer);
            }
        }
        for (plane, new) in self.planes.iter_mut().zip(new) {
            if new.is_some() {
                *plane = new;
            }
        }
        Ok(())
    }

    /// Adds planes that are not there yet, and calls a function that writes all of them. After
    /// an error, the new planes are gone.
    pub fn write_planes(
        &mut self,
        planes: avifPlanesFlags,
        write: impl FnOnce(&mut avifImage) -> Result<(), avifResult>,
    ) -> Result<(), avifResult> {
        let was_there = Channel::ALL.map(|channel| self.has_plane(channel));
        self.allocate_planes(planes)?;
        let header = self.header;
        let mut samples = self.samples_mut();
        write(&mut header.as_c_mut(&mut samples)).inspect_err(|_| {
            for (plane, was_there) in self.planes.iter_mut().zip(was_there) {
                if !was_there {
                    *plane = None;
                }
            }
        })
    }

    pub fn free_planes(&mut self, planes: avifPlanesFlags) {
        for channel in Channel::ALL {
            if channel.is_in(planes) {
                self.planes[channel as usize] = None;
            }
        }
    }

    /// Replaces the planes and the metadata that belongs to them, but not the other metadata.
    pub fn replace_samples(&mut self, source: Self) {
        self.header = source.header;
        self.planes = source.planes;
    }

    /// Takes planes from another image, together with its layout. For planes with color,
    /// this includes the format.
    pub fn steal_planes(&mut self, source: &mut Self, planes: avifPlanesFlags) {
        self.set_layout(source.width, source.height, source.depth);
        if planes & AVIF_PLANES_YUV != 0 {
            self.set_format(source.format);
        }
        for channel in Channel::ALL {
            if channel.is_in(planes) {
                self.planes[channel as usize] = source.planes[channel as usize].take();
            }
        }
    }

    /// Replaces all planes by those that a codec has decoded: either the ones with color, or
    /// the one with alpha. The image takes their layout too.
    ///
    /// # Safety
    ///
    /// The planes must have the size, the depth and the format of `decoded`, and their samples
    /// must have values. They must be valid and nothing may write to them until the image that
    /// has them is dropped or loses them. This can be another image, because of
    /// [`steal_planes`](Self::steal_planes).
    pub unsafe fn set_codec_planes(&mut self, decoded: &avifImage, is_alpha: bool) {
        self.set_layout(decoded.width, decoded.height, decoded.depth);
        self.free_planes(AVIF_PLANES_ALL);
        if !is_alpha {
            self.header.format = decoded.yuvFormat;
            self.header.chroma_sample_position = decoded.yuvChromaSamplePosition;
            self.header.color = Nclx {
                primaries: decoded.colorPrimaries,
                transfer: decoded.transferCharacteristics,
                matrix: decoded.matrixCoefficients,
                range: decoded.yuvRange,
            };
        }
        for channel in Channel::ALL {
            if (channel == Channel::A) == is_alpha {
                let (data, row_bytes) = decoded.plane(channel);
                self.planes[channel as usize] =
                    NonNull::new(data).map(|data| PlaneBuffer::Codec { data, row_bytes });
            }
        }
    }

    /// Copies either the planes with color or the one with alpha to a position in this
    /// image. Samples beyond its right and bottom edge are dropped. After an error, the image
    /// is as before.
    pub fn copy_from(
        &mut self,
        source: &Self,
        x: u32,
        y: u32,
        planes: avifPlanesFlags,
    ) -> Result<(), avifResult> {
        let is_monochrome = self.format == AVIF_PIXEL_FORMAT_YUV400;
        let channels: &[Channel] = match planes {
            AVIF_PLANES_A => &[Channel::A],
            AVIF_PLANES_YUV if source.format != self.format => return Err(INTERNAL_ERROR),
            AVIF_PLANES_YUV if is_monochrome => &[Channel::Y],
            AVIF_PLANES_YUV => &[Channel::Y, Channel::U, Channel::V],
            _ => return Err(INTERNAL_ERROR),
        };
        if source.depth != self.depth {
            return Err(INTERNAL_ERROR);
        }
        let width = self.width.checked_sub(x).ok_or(INTERNAL_ERROR)?;
        let height = self.height.checked_sub(y).ok_or(INTERNAL_ERROR)?;
        let header = self.header;
        let part = Header {
            width: width.min(source.width),
            height: height.min(source.height),
            ..header
        };
        let mut targets = self.samples_mut();
        let shift = |channel: Channel| match channel.is_chroma() {
            true => header.chroma_shift(),
            false => (0, 0),
        };
        let can_copy = |&channel: &Channel| {
            let (shift_x, shift_y) = shift(channel);
            x.is_multiple_of(1 << shift_x)
                && y.is_multiple_of(1 << shift_y)
                && source.plane(channel).is_some()
                && targets[channel as usize].is_some()
        };
        if !channels.iter().all(can_copy) {
            return Err(INTERNAL_ERROR);
        }
        for &channel in channels {
            let (shift_x, shift_y) = shift(channel);
            let (x, y) = ((x >> shift_x) as usize, (y >> shift_y) as usize);
            let (stride, _) = header.plane_size(channel);
            let (width, height) = part.plane_size(channel);
            let source = source.plane(channel).ok_or(INTERNAL_ERROR)?;
            let target = targets[channel as usize].as_mut().ok_or(INTERNAL_ERROR)?;
            for row in 0..height {
                let start = (y + row as usize) * stride as usize + x;
                let target_row = start..start + width as usize;
                match target {
                    SamplesMut::U8(samples) => {
                        let source_row = source.row_u8(row).ok_or(INTERNAL_ERROR)?;
                        samples[target_row].copy_from_slice(&source_row[..width as usize]);
                    }
                    SamplesMut::U16(samples) => {
                        let source_row = source.row_u16(row).ok_or(INTERNAL_ERROR)?;
                        samples[target_row].copy_from_slice(&source_row[..width as usize]);
                    }
                }
            }
        }
        Ok(())
    }

    /// Replaces an alpha plane of a codec that has the limited range.
    pub fn expand_alpha_range(&mut self) -> Result<(), avifResult> {
        match self.planes[Channel::A as usize] {
            Some(PlaneBuffer::Codec { .. }) => {}
            Some(_) => return Err(AVIF_RESULT_NOT_IMPLEMENTED),
            None => return Err(INTERNAL_ERROR),
        }
        let limited = self.plane(Channel::A).ok_or(INTERNAL_ERROR)?;
        let mut full = PlaneBuffer::copy(&limited)?;
        let expand = |value: u16| limited_to_full(self.depth, value);
        match &mut full {
            PlaneBuffer::U8(samples) => {
                for sample in samples {
                    *sample = expand((*sample).into()) as u8;
                }
            }
            PlaneBuffer::U16(samples) => {
                for sample in samples {
                    *sample = expand(*sample);
                }
            }
            PlaneBuffer::Codec { .. } => return Err(INTERNAL_ERROR),
        }
        self.planes[Channel::A as usize] = Some(full);
        Ok(())
    }

    /// The image for the functions that are still translated C. They may only read it.
    pub fn as_c(&self) -> avifImage {
        let mut image = self.header.as_c();
        for channel in Channel::ALL {
            if let Some(plane) = self.plane(channel) {
                let row_bytes = plane.row_bytes() as u32;
                image.set_plane(channel, plane.as_ptr().cast_mut(), row_bytes);
            }
        }
        image
    }
}

/// The value with the full range for a luma or alpha sample with the limited one.
fn limited_to_full(depth: u32, value: u16) -> u16 {
    let (black, white, max) = match depth {
        8 => (16, 235, 255),
        10 => (64, 940, 1023),
        12 => (256, 3760, 4095),
        _ => return value,
    };
    let range = white - black;
    let value = (i32::from(value) - black) * max + range / 2;
    (value / range).clamp(0, max) as u16
}

#[cfg(test)]
mod tests {
    use super::*;

    const YUV420: avifPixelFormat = AVIF_PIXEL_FORMAT_YUV420;

    /// An image with different samples.
    fn image(width: u32, height: u32, depth: u32, format: avifPixelFormat, first: u16) -> Image {
        let mut image = Image::new(width, height, depth, format);
        image.allocate_planes(AVIF_PLANES_ALL).unwrap();
        for (channel, plane) in (0..).zip(image.samples_mut()) {
            let value = |index: usize| first + 50 * channel + index as u16;
            match plane {
                Some(SamplesMut::U8(samples)) => {
                    for (index, sample) in samples.iter_mut().enumerate() {
                        *sample = value(index) as u8;
                    }
                }
                Some(SamplesMut::U16(samples)) => {
                    for (index, sample) in samples.iter_mut().enumerate() {
                        *sample = 0x100 + value(index);
                    }
                }
                None => {}
            }
        }
        image
    }

    fn samples(image: &Image, channel: Channel) -> Vec<u16> {
        let Some(plane) = image.plane(channel) else {
            return Vec::new();
        };
        let rows = (0..plane.height()).flat_map(|y| match plane.sample_bytes() {
            1 => plane
                .row_u8(y)
                .unwrap()
                .iter()
                .map(|v| (*v).into())
                .collect(),
            _ => plane.row_u16(y).unwrap().to_vec(),
        });
        rows.collect()
    }

    #[test]
    fn planes_have_the_size_that_the_format_says() {
        for (format, chroma) in [
            (AVIF_PIXEL_FORMAT_YUV444, (5, 3)),
            (AVIF_PIXEL_FORMAT_YUV422, (3, 3)),
            (AVIF_PIXEL_FORMAT_YUV420, (3, 2)),
            (AVIF_PIXEL_FORMAT_YUV400, (0, 0)),
        ] {
            let mut image = Image::new(5, 3, 10, format);
            assert!(!Channel::ALL
                .into_iter()
                .any(|channel| image.has_plane(channel)));
            image.allocate_planes(AVIF_PLANES_YUV).unwrap();
            assert!(image.has_plane(Channel::Y) && !image.has_plane(Channel::A));
            image.allocate_planes(AVIF_PLANES_A).unwrap();
            for channel in Channel::ALL {
                let expected = if channel.is_chroma() { chroma } else { (5, 3) };
                assert_eq!(image.plane_size(channel), expected);
                let count = (expected.0 * expected.1) as usize;
                assert_eq!(samples(&image, channel), vec![0; count]);
                assert_eq!(image.row_bytes(channel), 2 * expected.0);
            }
        }
        let mut image = Image::new(5, 3, 8, AVIF_PIXEL_FORMAT_NONE);
        image.allocate_planes(AVIF_PLANES_ALL).unwrap();
        assert!(!image.has_plane(Channel::Y) && image.has_plane(Channel::A));
    }

    #[test]
    fn planes_need_a_valid_size() {
        for (width, height, depth) in [
            (0, 1, 8),
            (1, 0, 8),
            (1, 1, 0),
            (1, 1, 17),
            (1 << 31, 1, 10),
            (u32::MAX, u32::MAX, 8),
        ] {
            let mut image = Image::new(width, height, depth, YUV420);
            assert_eq!(image.allocate_planes(AVIF_PLANES_ALL), Err(INVALID));
            assert!(!image.has_plane(Channel::Y));
        }
    }

    #[test]
    fn a_new_layout_frees_the_planes_that_do_not_match() {
        let mut image = image(4, 4, 8, YUV420, 0);
        image.set_layout(4, 4, 8);
        image.set_format(YUV420);
        assert!(image.has_plane(Channel::Y));
        image.set_format(AVIF_PIXEL_FORMAT_YUV444);
        assert!(!image.has_plane(Channel::Y) && image.has_plane(Channel::A));
        image.set_layout(4, 4, 10);
        assert!(!image.has_plane(Channel::A));
    }

    #[test]
    fn a_tile_is_cut_at_the_edges() {
        for depth in [8, 10] {
            let mut target = Image::new(5, 3, depth, YUV420);
            target.allocate_planes(AVIF_PLANES_ALL).unwrap();
            let tile = image(4, 2, depth, YUV420, 1);
            for planes in [AVIF_PLANES_YUV, AVIF_PLANES_A] {
                target.copy_from(&tile, 4, 2, planes).unwrap();
            }
            let first = if depth == 8 { 0 } else { 0x100 };
            let mut expected = vec![0; 15];
            expected[14] = first + 1;
            assert_eq!(samples(&target, Channel::Y), expected);
            expected[14] = first + 151;
            assert_eq!(samples(&target, Channel::A), expected);
            assert_eq!(samples(&target, Channel::V), [0, 0, 0, 0, 0, first + 101]);

            target.copy_from(&tile, 0, 0, AVIF_PLANES_YUV).unwrap();
            assert_eq!(
                samples(&target, Channel::Y)[5..9],
                [5, 6, 7, 8].map(|v| first + v)
            );
        }
    }

    #[test]
    fn a_tile_must_match_the_image() {
        let mut target = image(4, 4, 8, YUV420, 0);
        let mut copy = |tile: &Image, x, y| target.copy_from(tile, x, y, AVIF_PLANES_YUV);
        let tile = image(2, 2, 8, YUV420, 1);
        assert_eq!(copy(&tile, 2, 2), Ok(()));
        // This is directly after the last column.
        assert_eq!(copy(&tile, 4, 0), Ok(()));
        let mut without_chroma = image(2, 2, 8, YUV420, 3);
        without_chroma.planes[Channel::V as usize] = None;
        assert_eq!(copy(&without_chroma, 0, 0), Err(INTERNAL_ERROR));
        for (x, y) in [(5, 0), (0, 5), (1, 0), (0, 1)] {
            assert_eq!(copy(&tile, x, y), Err(INTERNAL_ERROR));
        }
        for tile in [
            image(2, 2, 10, YUV420, 1),
            image(2, 2, 8, AVIF_PIXEL_FORMAT_YUV444, 1),
            Image::new(2, 2, 8, YUV420),
        ] {
            assert_eq!(copy(&tile, 0, 0), Err(INTERNAL_ERROR));
        }
        let all = target.copy_from(&tile, 0, 0, AVIF_PLANES_ALL);
        assert_eq!(all, Err(INTERNAL_ERROR));
        // The errors did not change any samples.
        let luma = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 1, 2, 12, 13, 3, 4];
        assert_eq!(samples(&target, Channel::Y), luma);
        assert_eq!(samples(&target, Channel::U), [50, 51, 52, 51]);
    }

    /// The image has planes with padding that has no values, like those of a codec.
    #[test]
    fn planes_of_a_codec_can_be_replaced_by_own_ones() {
        use core::mem::MaybeUninit;

        let mut rows = [MaybeUninit::<u16>::uninit(); 8];
        for (index, value) in [(0, 0), (1, 64), (2, 502), (4, 940), (5, 1023), (6, 65)] {
            rows[index].write(value);
        }
        let mut decoded = avifImage {
            width: 3,
            height: 2,
            depth: 10,
            ..avifImage::EMPTY
        };
        decoded.set_plane(Channel::A, rows.as_mut_ptr().cast(), 8);
        let mut image = Image::default();
        // SAFETY: there are two rows, and they are valid until the end of the test.
        unsafe { image.set_codec_planes(&decoded, true) };
        assert_eq!((image.size(), image.depth), ((3, 2), 10));
        assert_eq!(image.row_bytes(Channel::A), 8);
        assert!(image.samples_mut()[3].is_none());
        assert!(!image.is_opaque());
        let limited = [0, 64, 502, 940, 1023, 65];
        assert_eq!(samples(&image, Channel::A), limited);
        let copy = image.copy(AVIF_PLANES_ALL).unwrap();
        assert_eq!(copy.row_bytes(Channel::A), 6);
        assert_eq!(samples(&copy, Channel::A), limited);

        let mut other = Image::default();
        other.steal_planes(&mut image, AVIF_PLANES_A);
        assert!(!image.has_plane(Channel::A));
        other.expand_alpha_range().unwrap();
        assert!(other.samples_mut()[3].is_some());
        assert_eq!(samples(&other, Channel::A), [0, 0, 512, 1023, 1023, 1]);
        let again = other.expand_alpha_range();
        assert_eq!(again, Err(AVIF_RESULT_NOT_IMPLEMENTED));
        assert_eq!(image.expand_alpha_range(), Err(INTERNAL_ERROR));
    }

    #[test]
    fn an_opaque_image_has_only_the_highest_value() {
        for depth in [8, 10, 12] {
            let mut image = Image::new(3, 2, depth, YUV420);
            assert!(image.is_opaque());
            image.allocate_planes(AVIF_PLANES_A).unwrap();
            assert!(!image.is_opaque());
            let mut fill = |last: u16| {
                let max = (1 << depth) - 1;
                match &mut image.samples_mut()[3] {
                    Some(SamplesMut::U8(samples)) => {
                        samples.fill(max as u8);
                        samples[5] = last as u8;
                    }
                    Some(SamplesMut::U16(samples)) => {
                        samples.fill(max);
                        samples[5] = last;
                    }
                    None => unreachable!(),
                }
                image.is_opaque()
            };
            assert!(fill((1 << depth) - 1));
            assert!(!fill((1 << depth) - 2));
        }
    }

    #[test]
    fn new_planes_are_gone_after_an_error() {
        let mut image = Image::new(2, 2, 8, YUV420);
        image.allocate_planes(AVIF_PLANES_A).unwrap();
        let mut write = |result| {
            let result = image.write_planes(AVIF_PLANES_ALL, |raw| {
                assert_eq!((raw.yuvRowBytes, raw.alphaRowBytes), ([2, 1, 1], 2));
                // SAFETY: the plane has four samples.
                unsafe { raw.yuvPlanes[0].write_bytes(7, 4) };
                result
            });
            (
                result,
                samples(&image, Channel::Y),
                image.has_plane(Channel::A),
            )
        };
        assert_eq!(write(Err(INVALID)), (Err(INVALID), vec![], true));
        assert_eq!(write(Ok(())), (Ok(()), vec![7; 4], true));
        assert_eq!(write(Err(INVALID)), (Err(INVALID), vec![7; 4], true));
    }

    #[test]
    fn samples_outside_the_limited_range_get_the_nearest_value() {
        for (depth, value, expected) in [
            (8, 0, 0),
            (8, 16, 0),
            (8, 17, 1),
            (8, 126, 128),
            (8, 235, 255),
            (8, 255, 255),
            (10, 940, 1023),
            (12, 257, 1),
            (12, 3759, 4094),
            (12, 4095, 4095),
            (9, 77, 77),
        ] {
            assert_eq!(limited_to_full(depth, value), expected);
        }
    }
}
