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
    mut image: *mut avifImage,
    mut rgb: *const avifRGBImage,
) -> avifResult {
    return AVIF_RESULT_NOT_IMPLEMENTED;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifImageYUVToRGBLibYUV"
)]
pub unsafe extern "C" fn avifImageYUVToRGBLibYUV(
    mut image: *const avifImage,
    mut rgb: *mut avifRGBImage,
    mut reformatAlpha: avifBool,
    mut alphaReformattedWithLibYUV: *mut avifBool,
) -> avifResult {
    *alphaReformattedWithLibYUV = AVIF_FALSE;
    return AVIF_RESULT_NOT_IMPLEMENTED;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifRGBImagePremultiplyAlphaLibYUV"
)]
pub unsafe extern "C" fn avifRGBImagePremultiplyAlphaLibYUV(
    mut rgb: *mut avifRGBImage,
) -> avifResult {
    return AVIF_RESULT_NOT_IMPLEMENTED;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifRGBImageUnpremultiplyAlphaLibYUV"
)]
pub unsafe extern "C" fn avifRGBImageUnpremultiplyAlphaLibYUV(
    mut rgb: *mut avifRGBImage,
) -> avifResult {
    return AVIF_RESULT_NOT_IMPLEMENTED;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifRGBImageToF16LibYUV"
)]
pub unsafe extern "C" fn avifRGBImageToF16LibYUV(mut rgb: *mut avifRGBImage) -> avifResult {
    return AVIF_RESULT_NOT_IMPLEMENTED;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifLibYUVVersion")]
pub unsafe extern "C" fn avifLibYUVVersion() -> u32 {
    return 0 as u32;
}
