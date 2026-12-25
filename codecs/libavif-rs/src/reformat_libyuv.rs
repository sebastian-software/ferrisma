// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/reformat_libyuv.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::types::*;

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifImageRGBToYUVLibYUV"
)]
pub unsafe extern "C" fn avifImageRGBToYUVLibYUV(
    image: *mut avifImage,
    rgb: *const avifRGBImage,
) -> avifResult {
    AVIF_RESULT_NOT_IMPLEMENTED
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifImageYUVToRGBLibYUV"
)]
pub unsafe extern "C" fn avifImageYUVToRGBLibYUV(
    image: *const avifImage,
    rgb: *mut avifRGBImage,
    reformatAlpha: avifBool,
    alphaReformattedWithLibYUV: *mut avifBool,
) -> avifResult {
    *alphaReformattedWithLibYUV = AVIF_FALSE;
    AVIF_RESULT_NOT_IMPLEMENTED
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifRGBImagePremultiplyAlphaLibYUV"
)]
pub unsafe extern "C" fn avifRGBImagePremultiplyAlphaLibYUV(rgb: *mut avifRGBImage) -> avifResult {
    AVIF_RESULT_NOT_IMPLEMENTED
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifRGBImageUnpremultiplyAlphaLibYUV"
)]
pub unsafe extern "C" fn avifRGBImageUnpremultiplyAlphaLibYUV(
    rgb: *mut avifRGBImage,
) -> avifResult {
    AVIF_RESULT_NOT_IMPLEMENTED
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifRGBImageToF16LibYUV"
)]
pub unsafe extern "C" fn avifRGBImageToF16LibYUV(rgb: *mut avifRGBImage) -> avifResult {
    AVIF_RESULT_NOT_IMPLEMENTED
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifLibYUVVersion")]
pub unsafe extern "C" fn avifLibYUVVersion() -> u32 {
    0
}
