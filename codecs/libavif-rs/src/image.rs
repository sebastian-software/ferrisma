// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

//! The images that belong to the decoder or the encoder.
//!
//! [`Image`] is an [`avifImage`] whose pointers match its other fields. Only this module
//! changes the fields, so the rest of the library needs no `unsafe` for an image.

#![warn(nonstandard_style, unused, unsafe_op_in_unsafe_fn, clippy::all)]

use core::mem;
use core::ops::{Deref, DerefMut};
use core::ptr::{self, NonNull};

use crate::avif::{
    avifGainMapCreate, avifGainMapDestroy, avifGainMapSetDefaults, avifImageAllocatePlanes,
    avifImageCopy, avifImageCopySamples, avifImageCreate, avifImageDestroy, avifImageFreePlanes,
    avifImagePushProperty, avifImageSetViewRect, avifImageStealPlanes,
};
use crate::boxes::{Nclx, OpaqueProperty, Properties};
use crate::input::SharedDiagnostics;
use crate::plane::{InputPlane, OutputPlane, Planes};
use crate::rawdata::avifRWDataSet;
use crate::reformat::avifLimitedToFullY;
use crate::scale::avifImageScaleWithLimit;
use crate::source::ImageView;
use crate::types::*;
use crate::utils::check;

/// An image with valid planes, metadata and properties. All samples have values.
///
/// There are two exceptions, and it is `unsafe` to make them: a plane that the image does
/// not own is memory of a codec, see [`Codec::decode`](crate::codec::Codec::decode), and new
/// planes have no values yet, see [`Image::allocate_planes`].
#[repr(transparent)]
pub(crate) struct Image(avifImage);

/// The properties that tell a reader how to show the samples.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Transforms {
    pub pixel_aspect_ratio: Option<avifPixelAspectRatioBox>,
    pub clean_aperture: Option<avifCleanApertureBox>,
    pub rotation: Option<avifImageRotation>,
    pub mirror: Option<avifImageMirror>,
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

impl Deref for Image {
    type Target = avifImage;

    fn deref(&self) -> &avifImage {
        &self.0
    }
}

impl Image {
    /// # Safety
    ///
    /// `image` must be valid during `'a`, and nothing else may access it. Its buffers must
    /// have the sizes that the other fields say and come from the C functions for images.
    pub unsafe fn from_raw<'a>(image: *mut avifImage) -> &'a mut Self {
        // SAFETY: the caller guarantees it. `Self` has the layout of `avifImage`.
        unsafe { &mut *image.cast::<Self>() }
    }

    pub fn as_ptr(&mut self) -> *mut avifImage {
        &mut self.0
    }

    /// The image for code that only reads it.
    pub fn view(&self) -> ImageView<'_> {
        // SAFETY: the type guarantees it. Only an `OutputPlane` can change samples while the
        // image is borrowed.
        unsafe { ImageView::new(&self.0) }
    }

    /// Replaces all metadata, including those of the gain map, and frees the planes.
    pub fn copy_metadata(&mut self, source: ImageView) -> Result<(), avifResult> {
        // SAFETY: both images are valid. `source` is borrowed, so it is not this image.
        check(unsafe { avifImageCopy(&mut self.0, &*source, 0) })
    }

    /// Changes the size and the depth. This frees planes that have others.
    pub fn set_layout(&mut self, width: u32, height: u32, depth: u32) {
        if (self.width, self.height, self.depth) != (width, height, depth) {
            self.free_planes(AVIF_PLANES_ALL);
            self.0.width = width;
            self.0.height = height;
            self.0.depth = depth;
        }
    }

    /// Changes the format. This frees planes that have another one.
    pub fn set_format(&mut self, format: avifPixelFormat) {
        if self.yuvFormat != format {
            self.free_planes(AVIF_PLANES_YUV);
            self.0.yuvFormat = format;
        }
    }

    pub fn set_color(&mut self, color: &Nclx) {
        self.0.colorPrimaries = color.primaries;
        self.0.transferCharacteristics = color.transfer;
        self.0.matrixCoefficients = color.matrix;
        self.0.yuvRange = color.range;
    }

    pub fn set_range(&mut self, range: avifRange) {
        self.0.yuvRange = range;
    }

    pub fn set_chroma_sample_position(&mut self, position: avifChromaSamplePosition) {
        self.0.yuvChromaSamplePosition = position;
    }

    pub fn set_premultiplied(&mut self, is_premultiplied: bool) {
        self.0.alphaPremultiplied = is_premultiplied.into();
    }

    pub fn set_content_light_level(&mut self, level: avifContentLightLevelInformationBox) {
        self.0.clli = level;
    }

    /// Adds the transforms that are there.
    pub fn set_transforms(&mut self, transforms: &Transforms) {
        let image = &mut self.0;
        if let Some(pasp) = transforms.pixel_aspect_ratio {
            image.transformFlags |= AVIF_TRANSFORM_PASP;
            image.pasp = pasp;
        }
        if let Some(clap) = transforms.clean_aperture {
            image.transformFlags |= AVIF_TRANSFORM_CLAP;
            image.clap = clap;
        }
        if let Some(irot) = transforms.rotation {
            image.transformFlags |= AVIF_TRANSFORM_IROT;
            image.irot = irot;
        }
        if let Some(imir) = transforms.mirror {
            image.transformFlags |= AVIF_TRANSFORM_IMIR;
            image.imir = imir;
        }
    }

    pub fn set_icc(&mut self, profile: &[u8]) -> Result<(), avifResult> {
        set_bytes(&mut self.0.icc, profile)
    }

    pub fn set_exif(&mut self, payload: &[u8]) -> Result<(), avifResult> {
        set_bytes(&mut self.0.exif, payload)
    }

    pub fn set_xmp(&mut self, payload: &[u8]) -> Result<(), avifResult> {
        set_bytes(&mut self.0.xmp, payload)
    }

    pub fn push_opaque_properties(&mut self, properties: &Properties) -> Result<(), avifResult> {
        properties.opaque().try_for_each(|property| {
            let OpaqueProperty {
                box_type,
                user_type,
                content,
            } = property;
            // SAFETY: the properties of an image belong to it, and the pointers are those of
            // the arrays and the slice that the function copies.
            check(unsafe {
                avifImagePushProperty(
                    &mut self.0,
                    box_type.as_ptr(),
                    user_type.as_ptr(),
                    content.as_ptr(),
                    content.len(),
                )
            })
        })
    }

    /// Gives the image a gain map. The pointers in `metadata` have no effect.
    pub fn set_gain_map(
        &mut self,
        metadata: &avifGainMap,
        icc: &[u8],
        image: Option<ImageBox>,
    ) -> Result<(), avifResult> {
        // SAFETY: a new gain map owns nothing. The image owns its old gain map.
        unsafe {
            let gain_map = avifGainMapCreate();
            if gain_map.is_null() {
                return Err(AVIF_RESULT_OUT_OF_MEMORY);
            }
            *gain_map = avifGainMap {
                image: image.map_or(ptr::null_mut(), ImageBox::into_raw),
                altICC: avifRWData {
                    data: ptr::null_mut(),
                    size: 0,
                },
                ..*metadata
            };
            let result = set_bytes(&mut (*gain_map).altICC, icc);
            if result.is_err() {
                avifGainMapDestroy(gain_map);
                return result;
            }
            let old = mem::replace(&mut self.0.gainMap, gain_map);
            if !old.is_null() {
                avifGainMapDestroy(old);
            }
        }
        Ok(())
    }

    /// The image of the gain map, if the decoder shall fill it.
    pub fn gain_map_image(&mut self) -> Option<&mut Image> {
        // SAFETY: the image owns the gain map, which owns its image.
        unsafe {
            let image = self.gainMap.as_ref()?.image;
            (!image.is_null()).then(|| Self::from_raw(image))
        }
    }

    /// Adds planes that are not there yet.
    ///
    /// # Safety
    ///
    /// New planes have no values. Nothing may read a sample before it is written.
    pub unsafe fn allocate_planes(&mut self, planes: avifPlanesFlags) -> Result<(), avifResult> {
        // SAFETY: planes that are there have the size of the image.
        check(unsafe { avifImageAllocatePlanes(&mut self.0, planes) })
    }

    pub fn free_planes(&mut self, planes: avifPlanesFlags) {
        // SAFETY: the image says which planes it owns.
        unsafe { avifImageFreePlanes(&mut self.0, planes) };
    }

    /// Takes planes from another image, together with its layout. For planes with color,
    /// this includes the format.
    pub fn steal_planes(&mut self, source: &mut Image, planes: avifPlanesFlags) {
        self.set_layout(source.width, source.height, source.depth);
        // SAFETY: both images have the same layout, and afterwards `source` has no planes.
        unsafe { avifImageStealPlanes(&mut self.0, &mut source.0, planes) };
    }

    /// Copies either the planes with color or the one with alpha to a position in this
    /// image. Samples beyond its right and bottom edge are dropped.
    pub fn copy_from(
        &mut self,
        source: &Image,
        x: u32,
        y: u32,
        planes: avifPlanesFlags,
    ) -> Result<(), avifResult> {
        const FAILED: avifResult = AVIF_RESULT_INTERNAL_ERROR;

        let is_alpha = match planes {
            AVIF_PLANES_A => true,
            AVIF_PLANES_YUV => false,
            _ => return Err(FAILED),
        };
        // A view of the planes that change.
        let mut target = self.0;
        let has_planes = if is_alpha {
            target.yuvFormat = AVIF_PIXEL_FORMAT_NONE;
            target.yuvPlanes = [ptr::null_mut(); 3];
            target.yuvRowBytes = [0; 3];
            !target.alphaPlane.is_null() && target.imageOwnsAlphaPlane != 0
        } else {
            target.alphaPlane = ptr::null_mut();
            target.alphaRowBytes = 0;
            let has_chroma = target.yuvFormat != AVIF_PIXEL_FORMAT_YUV400;
            let [y, u, v] = target.yuvPlanes.map(|plane| !plane.is_null());
            y && (!has_chroma || u && v)
                && target.imageOwnsYUVPlanes != 0
                && source.yuvFormat == target.yuvFormat
        };
        if !has_planes || source.depth != target.depth {
            return Err(FAILED);
        }
        let width = target.width.checked_sub(x).ok_or(FAILED)?;
        let height = target.height.checked_sub(y).ok_or(FAILED)?;
        let size = avifCropRect {
            x: 0,
            y: 0,
            width: width.min(source.width),
            height: height.min(source.height),
        };
        // SAFETY: the views have no buffers of their own, and nothing frees those that they
        // point to. `avifImageSetViewRect` checks that the rectangles are in the images.
        // Both views have the same format, depth and size, and the target has all planes that
        // the function writes.
        unsafe {
            let mut target_view = mem::zeroed();
            let mut source_view = mem::zeroed();
            let target_rect = avifCropRect { x, y, ..size };
            if avifImageSetViewRect(&mut target_view, &target, &target_rect) != AVIF_RESULT_OK
                || avifImageSetViewRect(&mut source_view, &source.0, &size) != AVIF_RESULT_OK
            {
                return Err(FAILED);
            }
            avifImageCopySamples(&mut target_view, &source_view, planes);
        }
        Ok(())
    }

    /// Replaces an alpha plane of a codec that has the limited range.
    pub fn expand_alpha_range(&mut self) -> Result<(), avifResult> {
        if self.imageOwnsAlphaPlane != 0 {
            return Err(AVIF_RESULT_NOT_IMPLEMENTED);
        }
        if self.alphaPlane.is_null() {
            return Err(AVIF_RESULT_INTERNAL_ERROR);
        }
        // SAFETY: the plane belongs to the codec, so freeing the planes of the image does not
        // free it.
        let [.., limited] = unsafe { self.0.input_planes(AVIF_PLANES_A) };
        self.free_planes(AVIF_PLANES_A);
        // SAFETY: the loop writes all samples.
        unsafe { self.allocate_planes(AVIF_PLANES_A)? };
        let [.., full] = self.output_planes(AVIF_PLANES_A);
        let (Some(limited), Some(full)) = (limited, full) else {
            return Err(AVIF_RESULT_INTERNAL_ERROR);
        };
        let (width, height) = limited.layout().dimensions();
        for y in 0..height {
            let (Some(limited), Some(full)) = (limited.row(y), full.row(y)) else {
                return Err(AVIF_RESULT_INTERNAL_ERROR);
            };
            for x in 0..width {
                // SAFETY: the function only computes a value.
                let value = unsafe { avifLimitedToFullY(self.depth, limited.get(x).into()) };
                full.set(x, value as u16);
            }
        }
        Ok(())
    }

    pub fn scale(
        &mut self,
        width: u32,
        height: u32,
        size_limit: u32,
        dimension_limit: u32,
        diag: &mut SharedDiagnostics,
    ) -> Result<(), avifResult> {
        // SAFETY: the image and the diagnostics are valid.
        check(unsafe {
            avifImageScaleWithLimit(
                &mut self.0,
                width,
                height,
                size_limit,
                dimension_limit,
                diag.as_ptr(),
            )
        })
    }

    /// The selected planes to read them.
    pub fn input_planes(&self, planes: avifPlanesFlags) -> Planes<InputPlane<'_>> {
        self.view().input_planes(planes)
    }

    /// The selected planes to write them, without those that the image does not own. They can
    /// be inputs too, and they need no values.
    pub fn output_planes(&self, mut planes: avifPlanesFlags) -> Planes<OutputPlane<'_>> {
        if self.imageOwnsYUVPlanes == 0 {
            planes &= !AVIF_PLANES_YUV;
        }
        if self.imageOwnsAlphaPlane == 0 {
            planes &= !AVIF_PLANES_A;
        }
        // SAFETY: the planes have the layout of the image, and they stay while it is borrowed.
        // The image can write to its own planes, and it is not shared with other threads.
        unsafe { self.0.output_planes(planes) }
    }
}

fn set_bytes(target: &mut avifRWData, bytes: &[u8]) -> Result<(), avifResult> {
    // SAFETY: only `avifRWDataSet` allocates the bytes of an image.
    check(unsafe { avifRWDataSet(target, bytes.as_ptr(), bytes.len()) })
}

/// An image that belongs to Rust code.
pub(crate) struct ImageBox(NonNull<Image>);

impl ImageBox {
    pub fn empty() -> Result<Self, avifResult> {
        Self::new(0, 0, 0, AVIF_PIXEL_FORMAT_NONE)
    }

    /// An image without planes.
    pub fn new(
        width: u32,
        height: u32,
        depth: u32,
        format: avifPixelFormat,
    ) -> Result<Self, avifResult> {
        // SAFETY: the function allocates an image, and returns null if this fails.
        let image = unsafe { avifImageCreate(width, height, depth, format) };
        let image = NonNull::new(image).ok_or(AVIF_RESULT_OUT_OF_MEMORY)?;
        Ok(Self(image.cast()))
    }

    /// The caller has to destroy the image.
    pub fn into_raw(self) -> *mut avifImage {
        mem::ManuallyDrop::new(self).0.as_ptr().cast()
    }
}

impl Deref for ImageBox {
    type Target = Image;

    fn deref(&self) -> &Image {
        // SAFETY: the image is valid until `drop`.
        unsafe { self.0.as_ref() }
    }
}

impl DerefMut for ImageBox {
    fn deref_mut(&mut self) -> &mut Image {
        // SAFETY: the image is valid until `drop`.
        unsafe { self.0.as_mut() }
    }
}

impl Drop for ImageBox {
    fn drop(&mut self) {
        // SAFETY: the image belongs to `self`.
        unsafe { avifImageDestroy(self.0.as_ptr().cast()) };
    }
}

/// The metadata of a gain map that has no values yet.
pub(crate) fn gain_map_defaults() -> avifGainMap {
    // SAFETY: zeros are valid for all fields, and the function sets the other values.
    unsafe {
        let mut metadata = mem::zeroed();
        avifGainMapSetDefaults(&mut metadata);
        metadata
    }
}
