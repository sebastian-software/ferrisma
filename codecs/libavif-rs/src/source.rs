// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

//! Images that a module only reads, such as those that the caller gives to the encoder.

#![warn(nonstandard_style, unused, unsafe_op_in_unsafe_fn, clippy::all)]

use core::ops::Deref;

use crate::avif::{avifAreGridDimensionsValid, avifImageIsOpaque};
use crate::boxes::Nclx;
use crate::image::Transforms;
use crate::input::SharedDiagnostics;
use crate::types::*;

/// An [`avifImage`] with valid pointers. Samples that are read have values.
#[derive(Clone, Copy)]
#[repr(transparent)]
pub(crate) struct ImageView<'a>(&'a avifImage);

impl Deref for ImageView<'_> {
    type Target = avifImage;

    fn deref(&self) -> &avifImage {
        self.0
    }
}

impl<'a> ImageView<'a> {
    /// # Safety
    ///
    /// During `'a`, the pointers of the image must be null or valid for the sizes that the
    /// other fields say. Nothing may change
    /// what they point to, except the owner of an image with an
    /// [`OutputPlane`](crate::plane::OutputPlane). Samples that are read must have values.
    pub unsafe fn new(image: &'a avifImage) -> Self {
        Self(image)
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
}
