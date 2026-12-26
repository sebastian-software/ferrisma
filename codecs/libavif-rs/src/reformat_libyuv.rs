// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/reformat_libyuv.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::types::*;

pub unsafe fn avifImageRGBToYUVLibYUV(
    image: *mut avifImage,
    rgb: *const avifRGBImage,
) -> avifResult {
    AVIF_RESULT_NOT_IMPLEMENTED
}
pub unsafe fn avifImageYUVToRGBLibYUV(
    image: *const avifImage,
    rgb: *mut avifRGBImage,
    reformatAlpha: avifBool,
    alphaReformattedWithLibYUV: *mut avifBool,
) -> avifResult {
    *alphaReformattedWithLibYUV = AVIF_FALSE;
    AVIF_RESULT_NOT_IMPLEMENTED
}
pub unsafe fn avifRGBImagePremultiplyAlphaLibYUV(rgb: *mut avifRGBImage) -> avifResult {
    AVIF_RESULT_NOT_IMPLEMENTED
}
pub unsafe fn avifRGBImageUnpremultiplyAlphaLibYUV(rgb: *mut avifRGBImage) -> avifResult {
    AVIF_RESULT_NOT_IMPLEMENTED
}
pub unsafe fn avifRGBImageToF16LibYUV(rgb: *mut avifRGBImage) -> avifResult {
    AVIF_RESULT_NOT_IMPLEMENTED
}
pub unsafe fn avifLibYUVVersion() -> u32 {
    0
}
