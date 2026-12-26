// Copyright 2021 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/scale.c.

//! Changes the size of an image.

#![warn(nonstandard_style, unused, unsafe_op_in_unsafe_fn, clippy::all)]

use crate::avif::{dimensions_too_large, result_text};
use crate::image::{Header, Image};
use crate::input::SharedDiagnostics;
use crate::libyuv::scale::{ScalePlane, ScalePlane_12};
use crate::libyuv::scale_common::kFilterBox;
use crate::plane::{Channel, Plane, SamplesMut};
use crate::types::*;

/// The largest size that the scaler can read.
const MAX_SOURCE_SIZE: u32 = 16384;

impl Image {
    /// Scales all planes. After an error, the image is as before.
    pub fn scale(
        &mut self,
        width: u32,
        height: u32,
        size_limit: u32,
        dimension_limit: u32,
        diag: &mut SharedDiagnostics,
    ) -> Result<(), avifResult> {
        if self.size() == (width, height) {
            return Ok(());
        }
        if width == 0 || height == 0 {
            diag.report(format_args!(
                "avifImageScaleWithLimit requested invalid dst dimensions [{width}x{height}]"
            ));
            return Err(AVIF_RESULT_INVALID_ARGUMENT);
        }
        if dimensions_too_large(width, height, size_limit, dimension_limit) {
            diag.report(format_args!(
                "avifImageScaleWithLimit requested dst dimensions that are too large \
                 [{width}x{height}]"
            ));
            return Err(AVIF_RESULT_NOT_IMPLEMENTED);
        }
        let mut scaled = Image::from(Header {
            width,
            height,
            ..**self
        });
        if self.has_plane(Channel::Y) || self.has_plane(Channel::A) {
            for (name, from, to) in [
                ("width", self.width, width),
                ("height", self.height, height),
            ] {
                if from > MAX_SOURCE_SIZE {
                    diag.report(format_args!(
                        "avifImageScaleWithLimit requested invalid {name} scale for libyuv \
                         [{from} -> {to}]"
                    ));
                    return Err(AVIF_RESULT_NOT_IMPLEMENTED);
                }
            }
        }
        for (first, name, planes) in [
            (Channel::Y, "YUV planes", AVIF_PLANES_YUV),
            (Channel::A, "alpha plane", AVIF_PLANES_A),
        ] {
            if !self.has_plane(first) {
                continue;
            }
            scaled.allocate_planes(planes).map_err(|error| {
                let error = result_text(error).to_string_lossy();
                diag.report(format_args!("Allocation of {name} failed: {error}"));
                AVIF_RESULT_OUT_OF_MEMORY
            })?;
            for channel in Channel::ALL
                .into_iter()
                .filter(|channel| channel.is_in(planes))
            {
                let size = scaled.plane_size(channel);
                let target = &mut scaled.samples_mut()[channel as usize];
                if let (Some(source), Some(target)) = (self.plane(channel), target) {
                    scale_plane(&source, target, size, diag)?;
                }
            }
        }
        self.replace_samples(scaled);
        Ok(())
    }
}

fn scale_plane(
    source: &Plane,
    target: &mut SamplesMut,
    (width, height): (u32, u32),
    diag: &mut SharedDiagnostics,
) -> Result<(), avifResult> {
    let (source_width, source_height) = (source.width() as i32, source.height() as i32);
    let source_stride = (source.row_bytes() / source.sample_bytes()) as i32;
    let (width, height) = (width as i32, height as i32);
    // SAFETY: the function reads the samples of the source. The target has space for all rows,
    // which have no padding. Its samples have the same type, because both images have the same
    // depth.
    let (name, failure) = unsafe {
        match target {
            SamplesMut::U8(target) => {
                let failure = ScalePlane(
                    source.as_ptr(),
                    source_stride,
                    source_width,
                    source_height,
                    target.as_mut_ptr(),
                    width,
                    width,
                    height,
                    kFilterBox,
                );
                ("ScalePlane", failure)
            }
            SamplesMut::U16(target) => {
                let failure = ScalePlane_12(
                    source.as_ptr().cast(),
                    source_stride,
                    source_width,
                    source_height,
                    target.as_mut_ptr(),
                    width,
                    width,
                    height,
                    kFilterBox,
                );
                ("ScalePlane_12", failure)
            }
        }
    };
    if failure == 0 {
        return Ok(());
    }
    diag.report(format_args!("{name}() failed ({failure})"));
    Err(match failure {
        1 => AVIF_RESULT_OUT_OF_MEMORY,
        _ => AVIF_RESULT_UNKNOWN_ERROR,
    })
}
