// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

//! Images that a module only reads, such as those that the caller gives to the encoder.

#![warn(nonstandard_style, unused, unsafe_op_in_unsafe_fn, clippy::all)]

use core::ops::Deref;

use crate::avif::{avifAreGridDimensionsValid, avifImageIsOpaque};
use crate::boxes::Nclx;
use crate::gainmap::{
    avifGainMapValidateMetadata, avifSameGainMapAltMetadata, avifSameGainMapMetadata,
};
use crate::image::Transforms;
use crate::input::SharedDiagnostics;
use crate::plane::{InputPlane, Planes};
use crate::rawdata::slice_from_raw;
use crate::types::*;

/// An [`avifImage`] with valid pointers. Samples that are read have values.
#[derive(Clone, Copy)]
#[repr(transparent)]
pub(crate) struct ImageView<'a>(&'a avifImage);

/// The gain map of a valid image.
#[derive(Clone, Copy)]
pub(crate) struct GainMapView<'a>(&'a avifGainMap);

/// A property that libavif does not know.
#[derive(Clone, Copy)]
pub(crate) struct OpaquePropertyView<'a> {
    pub box_type: &'a [u8; 4],
    /// For the type `uuid`
    pub user_type: &'a [u8; 16],
    pub content: &'a [u8],
}

impl Deref for ImageView<'_> {
    type Target = avifImage;

    fn deref(&self) -> &avifImage {
        self.0
    }
}

impl Deref for GainMapView<'_> {
    type Target = avifGainMap;

    fn deref(&self) -> &avifGainMap {
        self.0
    }
}

impl<'a> ImageView<'a> {
    /// # Safety
    ///
    /// During `'a`, the pointers of the image must be null or valid for the sizes that the
    /// other fields say, also those of its gain map and its properties. Nothing may change
    /// what they point to, except the owner of an image with an
    /// [`OutputPlane`](crate::plane::OutputPlane). Samples that are read must have values.
    pub unsafe fn new(image: &'a avifImage) -> Self {
        Self(image)
    }

    /// The images of an array of the C API.
    ///
    /// # Safety
    ///
    /// During `'a`, `images` must point to `count` pointers to images. For each of them, the
    /// contract is that of [`new`](Self::new).
    pub unsafe fn from_array(images: *const *const avifImage, count: usize) -> &'a [Self] {
        // SAFETY: the caller guarantees it. `Self` has the layout of a pointer to an image.
        unsafe { slice_from_raw(images.cast::<Self>(), count) }
    }

    pub fn icc(&self) -> &'a [u8] {
        // SAFETY: `new` guarantees it.
        unsafe { self.0.icc.as_slice() }
    }

    pub fn exif(&self) -> &'a [u8] {
        // SAFETY: `new` guarantees it.
        unsafe { self.0.exif.as_slice() }
    }

    pub fn xmp(&self) -> &'a [u8] {
        // SAFETY: `new` guarantees it.
        unsafe { self.0.xmp.as_slice() }
    }

    pub fn color(&self) -> Nclx {
        Nclx {
            primaries: self.colorPrimaries,
            transfer: self.transferCharacteristics,
            matrix: self.matrixCoefficients,
            range: self.yuvRange,
        }
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub fn has_alpha(&self) -> bool {
        !self.alphaPlane.is_null()
    }

    pub fn has_luma(&self) -> bool {
        !self.yuvPlanes[AVIF_CHAN_Y as usize].is_null()
    }

    /// Whether all samples of the alpha plane have the highest value, or there is no such
    /// plane.
    pub fn is_opaque(&self) -> bool {
        // SAFETY: `new` guarantees it.
        unsafe { avifImageIsOpaque(self.0) != AVIF_FALSE }
    }

    /// The properties that tell a reader how to show the samples. As in C, those without a
    /// flag need no values.
    pub fn transforms(&self) -> Transforms {
        let has = |flag: avifTransformFlag| self.transformFlags & flag != 0;
        Transforms {
            pixel_aspect_ratio: has(AVIF_TRANSFORM_PASP).then(|| self.pasp),
            clean_aperture: has(AVIF_TRANSFORM_CLAP).then(|| self.clap),
            rotation: has(AVIF_TRANSFORM_IROT).then(|| self.irot),
            mirror: has(AVIF_TRANSFORM_IMIR).then(|| self.imir),
        }
    }

    pub fn opaque_properties(&self) -> impl Iterator<Item = OpaquePropertyView<'a>> {
        // SAFETY: `new` guarantees it.
        let properties = unsafe { slice_from_raw(self.0.properties, self.0.numProperties) };
        properties.iter().map(|property| OpaquePropertyView {
            box_type: &property.boxtype,
            user_type: &property.usertype,
            // SAFETY: `new` guarantees it.
            content: unsafe { property.boxPayload.as_slice() },
        })
    }

    pub fn gain_map(&self) -> Option<GainMapView<'a>> {
        // SAFETY: `new` guarantees it.
        unsafe { self.0.gainMap.as_ref() }.map(GainMapView)
    }

    /// The image of the gain map.
    pub fn gain_map_image(&self) -> Option<ImageView<'a>> {
        self.gain_map()?.image()
    }

    /// Whether a grid of images like this one can be an image with that size.
    pub fn can_be_cell_of(&self, width: u32, height: u32, diag: &mut SharedDiagnostics) -> bool {
        // SAFETY: the diagnostics are valid.
        let is_valid = unsafe {
            avifAreGridDimensionsValid(
                self.yuvFormat,
                width,
                height,
                self.width,
                self.height,
                diag.as_ptr(),
            )
        };
        is_valid != AVIF_FALSE
    }

    /// The selected planes to read them.
    pub fn input_planes(&self, planes: avifPlanesFlags) -> Planes<InputPlane<'a>> {
        // SAFETY: `new` guarantees it.
        unsafe { self.0.input_planes(planes) }
    }
}

impl<'a> GainMapView<'a> {
    pub fn image(&self) -> Option<ImageView<'a>> {
        // SAFETY: the image with the gain map guarantees it.
        unsafe { self.0.image.as_ref() }.map(ImageView)
    }

    /// The color profile of the image to which the gain map leads.
    pub fn alternate_icc(&self) -> &'a [u8] {
        // SAFETY: the image with the gain map guarantees it.
        unsafe { self.0.altICC.as_slice() }
    }

    pub fn check_metadata(&self, diag: &mut SharedDiagnostics) -> Result<(), avifResult> {
        // SAFETY: the gain map and the diagnostics are valid.
        crate::c_api::check(unsafe { avifGainMapValidateMetadata(self.0, diag.as_ptr()) })
    }

    pub fn has_same_metadata(&self, other: GainMapView) -> bool {
        // SAFETY: both gain maps are valid.
        unsafe { avifSameGainMapMetadata(self.0, other.0) != AVIF_FALSE }
    }

    /// Whether both gain maps lead to images with the same metadata.
    pub fn has_same_alternate(&self, other: GainMapView) -> bool {
        // SAFETY: both gain maps are valid.
        unsafe { avifSameGainMapAltMetadata(self.0, other.0) != AVIF_FALSE }
    }
}
