// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/avif.c.

//! The part of an image that a `clap` property selects.

#![forbid(unsafe_code)]
#![warn(nonstandard_style, unused, clippy::all)]

use core::fmt;

use crate::diag::Diagnostics;
use crate::types::{avifCleanApertureBox, avifFraction};

/// Checks that a clean aperture selects whole pixels that are in an image of this size. If
/// not, the diagnostics have the reason.
pub(crate) fn is_valid_clean_aperture(
    clean_aperture: &avifCleanApertureBox,
    image_size: (u32, u32),
    diag: &mut Diagnostics,
) -> bool {
    diag.clear();
    match crop_rect(clean_aperture, image_size, diag) {
        Some([_, _, 0, _] | [_, _, _, 0]) => {
            diag.report("[Strict] crop rect width and height must be nonzero");
            false
        }
        Some([x, y, width, height]) => {
            let is_inside = |start: u32, size: u32, image_size: u32| {
                start.checked_add(size).is_some_and(|end| end <= image_size)
            };
            let is_valid = is_inside(x, width, image_size.0) && is_inside(y, height, image_size.1);
            if !is_valid {
                diag.report("[Strict] crop rect is out of the image's bounds");
            }
            is_valid
        }
        None => false,
    }
}

/// The left and top edge, the width and the height, if they are whole numbers of pixels.
fn crop_rect(
    clap: &avifCleanApertureBox,
    image_size: (u32, u32),
    diag: &mut Diagnostics,
) -> Option<[u32; 4]> {
    /// Reports why there is no result.
    fn fail<T>(diag: &mut Diagnostics, message: fmt::Arguments) -> Option<T> {
        diag.report(message);
        None
    }

    // The numbers are signed, unlike in the file.
    let fraction = |n: u32, d: u32| avifFraction {
        n: n as i32,
        d: d as i32,
    };
    let width = fraction(clap.widthN, clap.widthD);
    let height = fraction(clap.heightN, clap.heightD);
    let offset_x = fraction(clap.horizOffN, clap.horizOffD);
    let offset_y = fraction(clap.vertOffN, clap.vertOffD);

    if [width, height, offset_x, offset_y].iter().any(|f| f.d <= 0) {
        return fail(
            diag,
            format_args!("[Strict] clap contains a denominator that is not strictly positive"),
        );
    }
    if width.n < 0 || height.n < 0 {
        return fail(
            diag,
            format_args!("[Strict] clap width or height is negative"),
        );
    }
    for (name, avifFraction { n, d }) in [("width", width), ("height", height)] {
        if n % d != 0 {
            return fail(
                diag,
                format_args!("[Strict] clap {name} {n}/{d} is not an integer"),
            );
        }
    }
    let (width, height) = (width.n / width.d, height.n / height.d);
    let (Ok(image_width), Ok(image_height)) =
        (i32::try_from(image_size.0), i32::try_from(image_size.1))
    else {
        return fail(
            diag,
            format_args!(
                "[Strict] image width {} or height {} is greater than INT32_MAX",
                image_size.0, image_size.1
            ),
        );
    };

    let Some(center_x) = center(image_width).checked_add(offset_x) else {
        return fail(diag, format_args!("[Strict] croppedCenterX overflowed"));
    };
    let Some(center_y) = center(image_height).checked_add(offset_y) else {
        return fail(diag, format_args!("[Strict] croppedCenterY overflowed"));
    };
    let mut start = |name: &str, center: avifFraction, size: i32| {
        let Some(start) = center.checked_sub(avifFraction { n: size, d: 2 }) else {
            return fail(diag, format_args!("[Strict] crop{name} overflowed"));
        };
        let avifFraction { n, d } = start;
        if n % d != 0 {
            return fail(
                diag,
                format_args!("[Strict] calculated crop {name} offset {n}/{d} is not an integer"),
            );
        }
        Some(n / d)
    };
    let x = start("X", center_x, width)?;
    let y = start("Y", center_y, height)?;
    if x < 0 || y < 0 {
        diag.report("[Strict] at least one crop offset is not positive");
        return None;
    }
    Some([x, y, width, height].map(|value| value as u32))
}

fn center(size: i32) -> avifFraction {
    if size % 2 == 0 {
        avifFraction { n: size / 2, d: 1 }
    } else {
        avifFraction { n: size, d: 2 }
    }
}
