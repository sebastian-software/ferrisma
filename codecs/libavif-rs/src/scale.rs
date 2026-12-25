// Copyright 2021 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/scale.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::avif::{
    avifDimensionsTooLarge, avifImageAllocatePlanes, avifImagePlaneHeight, avifImagePlaneWidth,
    avifResultToString,
};
use crate::diag::{avifDiagnosticsClearError, avifDiagnosticsPrintf};
use crate::libyuv::scale::{ScalePlane, ScalePlane_12};
use crate::libyuv::scale_common::kFilterBox;
use crate::mem::avifFree;
use crate::types::*;

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifImageScaleWithLimit"
)]
pub unsafe extern "C" fn avifImageScaleWithLimit(
    image: *mut avifImage,
    dstWidth: u32,
    dstHeight: u32,
    imageSizeLimit: u32,
    imageDimensionLimit: u32,
    diag: *mut avifDiagnostics,
) -> avifResult {
    let mut current_block: u64;
    if (*image).width == dstWidth && (*image).height == dstHeight {
        return AVIF_RESULT_OK;
    }
    if dstWidth == 0 || dstHeight == 0 {
        avifDiagnosticsPrintf(
            diag,
            c"avifImageScaleWithLimit requested invalid dst dimensions [%ux%u]".as_ptr(),
            dstWidth,
            dstHeight,
        );
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    if avifDimensionsTooLarge(dstWidth, dstHeight, imageSizeLimit, imageDimensionLimit) != 0 {
        avifDiagnosticsPrintf(
            diag,
            c"avifImageScaleWithLimit requested dst dimensions that are too large [%ux%u]".as_ptr(),
            dstWidth,
            dstHeight,
        );
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    let mut srcYUVPlanes: [*mut u8; 3] = [core::ptr::null_mut(); 3];
    let mut srcYUVRowBytes: [u32; 3] = [0; 3];
    let mut i: i32 = 0;
    while i < AVIF_PLANE_COUNT_YUV {
        srcYUVPlanes[i as usize] = (*image).yuvPlanes[i as usize];
        (*image).yuvPlanes[i as usize] = core::ptr::null_mut();
        srcYUVRowBytes[i as usize] = (*image).yuvRowBytes[i as usize];
        (*image).yuvRowBytes[i as usize] = 0;
        i += 1;
    }
    let srcImageOwnsYUVPlanes: avifBool = (*image).imageOwnsYUVPlanes;
    (*image).imageOwnsYUVPlanes = AVIF_FALSE;
    let srcAlphaPlane: *mut u8 = (*image).alphaPlane;
    (*image).alphaPlane = core::ptr::null_mut();
    let srcAlphaRowBytes: u32 = (*image).alphaRowBytes;
    (*image).alphaRowBytes = 0;
    let srcImageOwnsAlphaPlane: avifBool = (*image).imageOwnsAlphaPlane;
    (*image).imageOwnsAlphaPlane = AVIF_FALSE;
    let srcWidth: u32 = (*image).width;
    let srcHeight: u32 = (*image).height;
    let srcUVWidth: u32 = avifImagePlaneWidth(image, AVIF_CHAN_U as i32);
    let srcUVHeight: u32 = avifImagePlaneHeight(image, AVIF_CHAN_U as i32);
    (*image).width = dstWidth;
    (*image).height = dstHeight;
    let mut result: avifResult = AVIF_RESULT_OK;
    if !(srcYUVPlanes[0]).is_null() || !srcAlphaPlane.is_null() {
        if srcWidth > 16384 {
            avifDiagnosticsPrintf(
                diag,
                c"avifImageScaleWithLimit requested invalid width scale for libyuv [%u -> %u]"
                    .as_ptr(),
                srcWidth,
                dstWidth,
            );
            result = AVIF_RESULT_NOT_IMPLEMENTED;
            current_block = 0;
        } else if srcHeight > 16384 {
            avifDiagnosticsPrintf(
                diag,
                c"avifImageScaleWithLimit requested invalid height scale for libyuv [%u -> %u]"
                    .as_ptr(),
                srcHeight,
                dstHeight,
            );
            result = AVIF_RESULT_NOT_IMPLEMENTED;
            current_block = 0;
        } else {
            current_block = 1;
        }
    } else {
        current_block = 1;
    }
    match current_block {
        1 => {
            if !(srcYUVPlanes[0]).is_null() {
                let allocationResult: avifResult = avifImageAllocatePlanes(image, AVIF_PLANES_YUV);
                if allocationResult != AVIF_RESULT_OK {
                    avifDiagnosticsPrintf(
                        diag,
                        c"Allocation of YUV planes failed: %s".as_ptr(),
                        avifResultToString(allocationResult),
                    );
                    result = AVIF_RESULT_OUT_OF_MEMORY;
                    current_block = 0;
                } else {
                    let mut i_0: i32 = 0;
                    loop {
                        if (i_0 >= AVIF_PLANE_COUNT_YUV) {
                            current_block = 2;
                            break;
                        }
                        if !(srcYUVPlanes[i_0 as usize]).is_null() {
                            let srcW: u32 = if i_0 == AVIF_CHAN_Y as i32 {
                                srcWidth
                            } else {
                                srcUVWidth
                            };
                            let srcH: u32 = if i_0 == AVIF_CHAN_Y as i32 {
                                srcHeight
                            } else {
                                srcUVHeight
                            };
                            let dstW: u32 = avifImagePlaneWidth(image, i_0);
                            let dstH: u32 = avifImagePlaneHeight(image, i_0);
                            if (*image).depth > 8 {
                                let srcPlane: *mut u16 = srcYUVPlanes[i_0 as usize] as *mut u16;
                                let srcStride: u32 = srcYUVRowBytes[i_0 as usize].wrapping_div(2);
                                let dstPlane: *mut u16 =
                                    (*image).yuvPlanes[i_0 as usize] as *mut u16;
                                let dstStride: u32 =
                                    (*image).yuvRowBytes[i_0 as usize].wrapping_div(2);
                                let failure: i32 = ScalePlane_12(
                                    srcPlane,
                                    srcStride as i32,
                                    srcW as i32,
                                    srcH as i32,
                                    dstPlane,
                                    dstStride as i32,
                                    dstW as i32,
                                    dstH as i32,
                                    kFilterBox,
                                );
                                if failure != 0 {
                                    avifDiagnosticsPrintf(
                                        diag,
                                        c"ScalePlane_12() failed (%d)".as_ptr(),
                                        failure,
                                    );
                                    result = (if failure == 1 {
                                        AVIF_RESULT_OUT_OF_MEMORY as i32
                                    } else {
                                        AVIF_RESULT_UNKNOWN_ERROR as i32
                                    }) as avifResult;
                                    current_block = 0;
                                    break;
                                }
                            } else {
                                let srcPlane_0: *mut u8 = srcYUVPlanes[i_0 as usize];
                                let srcStride_0: u32 = srcYUVRowBytes[i_0 as usize];
                                let dstPlane_0: *mut u8 = (*image).yuvPlanes[i_0 as usize];
                                let dstStride_0: u32 = (*image).yuvRowBytes[i_0 as usize];
                                let failure_0: i32 = ScalePlane(
                                    srcPlane_0,
                                    srcStride_0 as i32,
                                    srcW as i32,
                                    srcH as i32,
                                    dstPlane_0,
                                    dstStride_0 as i32,
                                    dstW as i32,
                                    dstH as i32,
                                    kFilterBox,
                                );
                                if failure_0 != 0 {
                                    avifDiagnosticsPrintf(
                                        diag,
                                        c"ScalePlane() failed (%d)".as_ptr(),
                                        failure_0,
                                    );
                                    result = (if failure_0 == 1 {
                                        AVIF_RESULT_OUT_OF_MEMORY as i32
                                    } else {
                                        AVIF_RESULT_UNKNOWN_ERROR as i32
                                    }) as avifResult;
                                    current_block = 0;
                                    break;
                                }
                            }
                        }
                        i_0 += 1;
                    }
                }
            } else {
                current_block = 2;
            }
            match current_block {
                0 => {}
                _ => {
                    if !srcAlphaPlane.is_null() {
                        let allocationResult_0: avifResult =
                            avifImageAllocatePlanes(image, AVIF_PLANES_A);
                        if allocationResult_0 != AVIF_RESULT_OK {
                            avifDiagnosticsPrintf(
                                diag,
                                c"Allocation of alpha plane failed: %s".as_ptr(),
                                avifResultToString(allocationResult_0),
                            );
                            result = AVIF_RESULT_OUT_OF_MEMORY;
                        } else if (*image).depth > 8 {
                            let srcPlane_1: *mut u16 = srcAlphaPlane as *mut u16;
                            let srcStride_1: u32 = srcAlphaRowBytes.wrapping_div(2);
                            let dstPlane_1: *mut u16 = (*image).alphaPlane as *mut u16;
                            let dstStride_1: u32 = (*image).alphaRowBytes.wrapping_div(2);
                            let failure_1: i32 = ScalePlane_12(
                                srcPlane_1,
                                srcStride_1 as i32,
                                srcWidth as i32,
                                srcHeight as i32,
                                dstPlane_1,
                                dstStride_1 as i32,
                                dstWidth as i32,
                                dstHeight as i32,
                                kFilterBox,
                            );
                            if failure_1 != 0 {
                                avifDiagnosticsPrintf(
                                    diag,
                                    c"ScalePlane_12() failed (%d)".as_ptr(),
                                    failure_1,
                                );
                                result = (if failure_1 == 1 {
                                    AVIF_RESULT_OUT_OF_MEMORY as i32
                                } else {
                                    AVIF_RESULT_UNKNOWN_ERROR as i32
                                }) as avifResult;
                            }
                        } else {
                            let srcPlane_2: *mut u8 = srcAlphaPlane;
                            let srcStride_2: u32 = srcAlphaRowBytes;
                            let dstPlane_2: *mut u8 = (*image).alphaPlane;
                            let dstStride_2: u32 = (*image).alphaRowBytes;
                            let failure_2: i32 = ScalePlane(
                                srcPlane_2,
                                srcStride_2 as i32,
                                srcWidth as i32,
                                srcHeight as i32,
                                dstPlane_2,
                                dstStride_2 as i32,
                                dstWidth as i32,
                                dstHeight as i32,
                                kFilterBox,
                            );
                            if failure_2 != 0 {
                                avifDiagnosticsPrintf(
                                    diag,
                                    c"ScalePlane() failed (%d)".as_ptr(),
                                    failure_2,
                                );
                                result = (if failure_2 == 1 {
                                    AVIF_RESULT_OUT_OF_MEMORY as i32
                                } else {
                                    AVIF_RESULT_UNKNOWN_ERROR as i32
                                }) as avifResult;
                            }
                        }
                    }
                }
            }
        }
        _ => {}
    }
    if !(srcYUVPlanes[0]).is_null() && srcImageOwnsYUVPlanes != 0 {
        let mut i_1: i32 = 0;
        while i_1 < AVIF_PLANE_COUNT_YUV {
            avifFree(srcYUVPlanes[i_1 as usize] as *mut core::ffi::c_void);
            i_1 += 1;
        }
    }
    if !srcAlphaPlane.is_null() && srcImageOwnsAlphaPlane != 0 {
        avifFree(srcAlphaPlane as *mut core::ffi::c_void);
    }
    result
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageScale")]
pub unsafe extern "C" fn avifImageScale(
    image: *mut avifImage,
    dstWidth: u32,
    dstHeight: u32,
    diag: *mut avifDiagnostics,
) -> avifResult {
    avifDiagnosticsClearError(diag);
    avifImageScaleWithLimit(
        image,
        dstWidth,
        dstHeight,
        AVIF_DEFAULT_IMAGE_SIZE_LIMIT as u32,
        AVIF_DEFAULT_IMAGE_DIMENSION_LIMIT as u32,
        diag,
    )
}
