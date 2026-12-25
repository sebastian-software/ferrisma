// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/reformat.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::alpha::{
    avifFillAlpha, avifRGBImagePremultiplyAlpha, avifRGBImageUnpremultiplyAlpha, avifReformatAlpha,
};
use crate::avif::{
    avifGetPixelFormatInfo, avifImageAllocatePlanes, avifImageSetViewRect,
    avifRGBFormatChannelCount, avifRGBFormatHasAlpha, avifRGBFormatIsGray, avifRGBImagePixelSize,
};
use crate::colr::avifCalcYUVCoefficients;
use crate::mem::{avifAlloc, avifFree};
use crate::platform::{pthread_attr_t, pthread_create, pthread_join, pthread_t};
use crate::reformat_libsharpyuv::avifImageRGBToYUVLibSharpYUV;
use crate::reformat_libyuv::{
    avifImageRGBToYUVLibYUV, avifImageYUVToRGBLibYUV, avifRGBImageToF16LibYUV,
};
use crate::types::*;
use crate::utils::avifRoundf;
use libc::memset;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct YUVBlock {
    pub y: f32,
    pub u: f32,
    pub v: f32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct YUVToRGBThreadData {
    pub thread: pthread_t,
    pub image: avifImage,
    pub rgb: avifRGBImage,
    pub state: *mut avifReformatState,
    pub alphaMultiplyMode: avifAlphaMultiplyMode,
    pub result: avifResult,
    pub threadCreated: avifBool,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub union avifF16 {
    pub f: f32,
    pub u32_0: u32,
}
unsafe extern "C" fn avifMemset16(
    dest: *mut core::ffi::c_void,
    val: i32,
    count: usize,
) -> *mut core::ffi::c_void {
    let mut dest16: *mut u16 = dest as *mut u16;
    let mut i: usize = 0;
    while i < count {
        let fresh0 = dest16;
        dest16 = dest16.add(1);
        *fresh0 = val as u16;
        i = i.wrapping_add(1);
    }
    dest
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifGetRGBColorSpaceInfo"
)]
pub unsafe extern "C" fn avifGetRGBColorSpaceInfo(
    rgb: *const avifRGBImage,
    info: *mut avifRGBColorSpaceInfo,
) -> avifBool {
    if !((*rgb).depth == 8 || (*rgb).depth == 10 || (*rgb).depth == 12 || (*rgb).depth == 16) {
        return AVIF_FALSE;
    }
    if (*rgb).isFloat != 0 {
        if ((*rgb).depth != 16) {
            return AVIF_FALSE;
        }
    }
    if (*rgb).format == AVIF_RGB_FORMAT_RGB_565 {
        if ((*rgb).depth != 8) {
            return AVIF_FALSE;
        }
    }
    if !((*rgb).format as i32 >= AVIF_RGB_FORMAT_RGB as i32
        && (*rgb).format < AVIF_RGB_FORMAT_COUNT)
    {
        return AVIF_FALSE;
    }
    (*info).channelBytes = (if (*rgb).depth > 8 { 2 } else { 1 }) as u32;
    (*info).pixelBytes = avifRGBImagePixelSize(rgb);
    (*info).offsetBytesR = 0;
    (*info).offsetBytesG = 0;
    (*info).offsetBytesB = 0;
    (*info).offsetBytesA = 0;
    (*info).offsetBytesGray = 0;
    match (*rgb).format {
        0 => {
            (*info).offsetBytesR = (*info).channelBytes.wrapping_mul(0);
            (*info).offsetBytesG = (*info).channelBytes.wrapping_mul(1);
            (*info).offsetBytesB = (*info).channelBytes.wrapping_mul(2);
        }
        1 => {
            (*info).offsetBytesR = (*info).channelBytes.wrapping_mul(0);
            (*info).offsetBytesG = (*info).channelBytes.wrapping_mul(1);
            (*info).offsetBytesB = (*info).channelBytes.wrapping_mul(2);
            (*info).offsetBytesA = (*info).channelBytes.wrapping_mul(3);
        }
        2 => {
            (*info).offsetBytesA = (*info).channelBytes.wrapping_mul(0);
            (*info).offsetBytesR = (*info).channelBytes.wrapping_mul(1);
            (*info).offsetBytesG = (*info).channelBytes.wrapping_mul(2);
            (*info).offsetBytesB = (*info).channelBytes.wrapping_mul(3);
        }
        3 => {
            (*info).offsetBytesB = (*info).channelBytes.wrapping_mul(0);
            (*info).offsetBytesG = (*info).channelBytes.wrapping_mul(1);
            (*info).offsetBytesR = (*info).channelBytes.wrapping_mul(2);
        }
        4 => {
            (*info).offsetBytesB = (*info).channelBytes.wrapping_mul(0);
            (*info).offsetBytesG = (*info).channelBytes.wrapping_mul(1);
            (*info).offsetBytesR = (*info).channelBytes.wrapping_mul(2);
            (*info).offsetBytesA = (*info).channelBytes.wrapping_mul(3);
        }
        5 => {
            (*info).offsetBytesA = (*info).channelBytes.wrapping_mul(0);
            (*info).offsetBytesB = (*info).channelBytes.wrapping_mul(1);
            (*info).offsetBytesG = (*info).channelBytes.wrapping_mul(2);
            (*info).offsetBytesR = (*info).channelBytes.wrapping_mul(3);
        }
        6 => {
            (*info).offsetBytesR = 0;
            (*info).offsetBytesG = 0;
            (*info).offsetBytesB = 0;
        }
        7 => {
            (*info).offsetBytesGray = (*info).channelBytes.wrapping_mul(0);
        }
        8 => {
            (*info).offsetBytesGray = (*info).channelBytes.wrapping_mul(0);
            (*info).offsetBytesA = (*info).channelBytes.wrapping_mul(1);
        }
        9 => {
            (*info).offsetBytesA = (*info).channelBytes.wrapping_mul(0);
            (*info).offsetBytesGray = (*info).channelBytes.wrapping_mul(1);
        }
        10 => return AVIF_FALSE,
        _ => {}
    }
    (*info).maxChannel = ((1) << (*rgb).depth) - 1;
    (*info).maxChannelF = (*info).maxChannel as f32;
    AVIF_TRUE
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifGetYUVColorSpaceInfo"
)]
pub unsafe extern "C" fn avifGetYUVColorSpaceInfo(
    image: *const avifImage,
    info: *mut avifYUVColorSpaceInfo,
) -> avifBool {
    if !((*image).depth == 8
        || (*image).depth == 10
        || (*image).depth == 12
        || (*image).depth == 16)
    {
        return AVIF_FALSE;
    }
    if !((*image).yuvFormat >= AVIF_PIXEL_FORMAT_YUV444
        && (*image).yuvFormat < AVIF_PIXEL_FORMAT_COUNT)
    {
        return AVIF_FALSE;
    }
    if !((*image).yuvRange == AVIF_RANGE_LIMITED || (*image).yuvRange == AVIF_RANGE_FULL) {
        return AVIF_FALSE;
    }
    if (*image).matrixCoefficients as i32 == 3
        || ((*image).matrixCoefficients as i32 == AVIF_MATRIX_COEFFICIENTS_YCGCO as i32
            || (*image).matrixCoefficients as i32 == AVIF_MATRIX_COEFFICIENTS_YCGCO_RE as i32
            || (*image).matrixCoefficients as i32 == AVIF_MATRIX_COEFFICIENTS_YCGCO_RO as i32)
            && (*image).yuvRange == AVIF_RANGE_LIMITED
        || (*image).matrixCoefficients as i32 == AVIF_MATRIX_COEFFICIENTS_BT2020_CL as i32
        || (*image).matrixCoefficients as i32 == AVIF_MATRIX_COEFFICIENTS_SMPTE2085 as i32
        || (*image).matrixCoefficients as i32 == AVIF_MATRIX_COEFFICIENTS_CHROMA_DERIVED_CL as i32
        || (*image).matrixCoefficients as i32 == AVIF_MATRIX_COEFFICIENTS_ICTCP as i32
        || (*image).matrixCoefficients as i32 >= AVIF_MATRIX_COEFFICIENTS_LAST as i32
    {
        return AVIF_FALSE;
    }
    if (*image).matrixCoefficients as i32 == AVIF_MATRIX_COEFFICIENTS_IDENTITY as i32
        && (*image).yuvFormat != AVIF_PIXEL_FORMAT_YUV444
        && (*image).yuvFormat != AVIF_PIXEL_FORMAT_YUV400
    {
        return AVIF_FALSE;
    }
    avifGetPixelFormatInfo((*image).yuvFormat, &mut (*info).formatInfo);
    avifCalcYUVCoefficients(image, &mut (*info).kr, &mut (*info).kg, &mut (*info).kb);
    (*info).channelBytes = (if (*image).depth > 8 { 2 } else { 1 }) as u32;
    (*info).depth = (*image).depth;
    (*info).range = (*image).yuvRange;
    (*info).maxChannel = ((1) << (*image).depth) - 1;
    (*info).biasY = if (*info).range == AVIF_RANGE_LIMITED {
        ((16) << (*info).depth.wrapping_sub(8)) as f32
    } else {
        0.0f32
    };
    (*info).biasUV = ((1) << (*info).depth.wrapping_sub(1)) as f32;
    (*info).rangeY = (if (*info).range == AVIF_RANGE_LIMITED {
        (219) << (*info).depth.wrapping_sub(8)
    } else {
        (*info).maxChannel
    }) as f32;
    (*info).rangeUV = (if (*info).range == AVIF_RANGE_LIMITED {
        (224) << (*info).depth.wrapping_sub(8)
    } else {
        (*info).maxChannel
    }) as f32;
    AVIF_TRUE
}
unsafe extern "C" fn avifPrepareReformatState(
    image: *const avifImage,
    rgb: *const avifRGBImage,
    state: *mut avifReformatState,
) -> avifBool {
    if (*rgb).width != (*image).width || (*rgb).height != (*image).height {
        return AVIF_FALSE;
    }
    let useYCgCoRe: avifBool =
        ((*image).matrixCoefficients as i32 == AVIF_MATRIX_COEFFICIENTS_YCGCO_RE as i32) as i32;
    let useYCgCoRo: avifBool =
        ((*image).matrixCoefficients as i32 == AVIF_MATRIX_COEFFICIENTS_YCGCO_RO as i32) as i32;
    if useYCgCoRe != 0 || useYCgCoRo != 0 {
        let bitOffset: i32 = if useYCgCoRe != 0 { 2 } else { 1 };
        if (*image).depth.wrapping_sub(bitOffset as u32) != (*rgb).depth {
            return AVIF_FALSE;
        }
    }
    if avifGetRGBColorSpaceInfo(rgb, &mut (*state).rgb) == 0 {
        return AVIF_FALSE;
    }
    if avifGetYUVColorSpaceInfo(image, &mut (*state).yuv) == 0 {
        return AVIF_FALSE;
    }
    (*state).yuv.mode = AVIF_REFORMAT_MODE_YUV_COEFFICIENTS;
    if (*image).matrixCoefficients as i32 == AVIF_MATRIX_COEFFICIENTS_IDENTITY as i32 {
        (*state).yuv.mode = AVIF_REFORMAT_MODE_IDENTITY;
    } else if (*image).matrixCoefficients as i32 == AVIF_MATRIX_COEFFICIENTS_YCGCO as i32 {
        (*state).yuv.mode = AVIF_REFORMAT_MODE_YCGCO;
    } else if useYCgCoRe != 0 {
        (*state).yuv.mode = AVIF_REFORMAT_MODE_YCGCO_RE;
    } else if useYCgCoRo != 0 {
        (*state).yuv.mode = AVIF_REFORMAT_MODE_YCGCO_RO;
    }
    if (*state).yuv.mode != AVIF_REFORMAT_MODE_YUV_COEFFICIENTS {
        (*state).yuv.kr = 0.0f32;
        (*state).yuv.kg = 0.0f32;
        (*state).yuv.kb = 0.0f32;
    }
    AVIF_TRUE
}
unsafe extern "C" fn avifYUVColorSpaceInfoYToUNorm(
    info: *mut avifYUVColorSpaceInfo,
    v: f32,
) -> i32 {
    let unorm: i32 = avifRoundf(v * (*info).rangeY + (*info).biasY) as i32;
    if unorm < 0 {
        0
    } else if (*info).maxChannel < unorm {
        (*info).maxChannel
    } else {
        unorm
    }
}
unsafe extern "C" fn avifYUVColorSpaceInfoUVToUNorm(
    info: *mut avifYUVColorSpaceInfo,
    v: f32,
) -> i32 {
    let mut unorm: i32 = 0;
    if (*info).mode == AVIF_REFORMAT_MODE_IDENTITY {
        unorm = avifRoundf(v * (*info).rangeY + (*info).biasY) as i32;
    } else {
        unorm = avifRoundf(v * (*info).rangeUV + (*info).biasUV) as i32;
    }
    if unorm < 0 {
        0
    } else if (*info).maxChannel < unorm {
        (*info).maxChannel
    } else {
        unorm
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageRGBToYUV")]
pub unsafe extern "C" fn avifImageRGBToYUV(
    image: *mut avifImage,
    rgb: *const avifRGBImage,
) -> avifResult {
    if (*rgb).pixels.is_null() || (*rgb).format == AVIF_RGB_FORMAT_RGB_565 {
        return AVIF_RESULT_REFORMAT_FAILED;
    }
    let mut state: avifReformatState = avifReformatState {
        rgb: avifRGBColorSpaceInfo {
            channelBytes: 0,
            pixelBytes: 0,
            offsetBytesR: 0,
            offsetBytesG: 0,
            offsetBytesB: 0,
            offsetBytesA: 0,
            offsetBytesGray: 0,
            maxChannel: 0,
            maxChannelF: 0.,
        },
        yuv: avifYUVColorSpaceInfo {
            kr: 0.,
            kg: 0.,
            kb: 0.,
            channelBytes: 0,
            depth: 0,
            range: AVIF_RANGE_LIMITED,
            maxChannel: 0,
            biasY: 0.,
            biasUV: 0.,
            rangeY: 0.,
            rangeUV: 0.,
            formatInfo: avifPixelFormatInfo {
                monochrome: 0,
                chromaShiftX: 0,
                chromaShiftY: 0,
            },
            mode: AVIF_REFORMAT_MODE_YUV_COEFFICIENTS,
        },
    };
    if avifPrepareReformatState(image, rgb, &mut state) == 0 {
        return AVIF_RESULT_REFORMAT_FAILED;
    }
    if (*rgb).isFloat != 0 {
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    let hasAlpha: avifBool =
        (avifRGBFormatHasAlpha((*rgb).format) != 0 && (*rgb).ignoreAlpha == 0) as i32;
    let allocationResult: avifResult = avifImageAllocatePlanes(
        image,
        (if hasAlpha != 0 {
            AVIF_PLANES_ALL as i32
        } else {
            AVIF_PLANES_YUV as i32
        }) as avifPlanesFlags,
    );
    if allocationResult != AVIF_RESULT_OK {
        return allocationResult;
    }
    let mut alphaMode: avifAlphaMultiplyMode = AVIF_ALPHA_MULTIPLY_MODE_NO_OP;
    if hasAlpha != 0 {
        if (*rgb).alphaPremultiplied == 0 && (*image).alphaPremultiplied != 0 {
            alphaMode = AVIF_ALPHA_MULTIPLY_MODE_MULTIPLY;
        } else if (*rgb).alphaPremultiplied != 0 && (*image).alphaPremultiplied == 0 {
            alphaMode = AVIF_ALPHA_MULTIPLY_MODE_UNMULTIPLY;
        }
    }
    let isGray: avifBool = avifRGBFormatIsGray((*rgb).format);
    let mut converted: avifBool = AVIF_FALSE;
    if isGray == 0 {
        if (*rgb).chromaDownsampling == AVIF_CHROMA_DOWNSAMPLING_SHARP_YUV
            && (*image).yuvFormat == AVIF_PIXEL_FORMAT_YUV420
        {
            let libSharpYUVResult: avifResult = avifImageRGBToYUVLibSharpYUV(image, rgb, &state);
            if libSharpYUVResult != AVIF_RESULT_OK {
                return libSharpYUVResult;
            }
            converted = AVIF_TRUE;
        }
        if converted == 0 && (*rgb).avoidLibYUV == 0 && alphaMode == AVIF_ALPHA_MULTIPLY_MODE_NO_OP
        {
            let libyuvResult: avifResult = avifImageRGBToYUVLibYUV(image, rgb);
            if libyuvResult == AVIF_RESULT_OK {
                converted = AVIF_TRUE;
            } else if libyuvResult != AVIF_RESULT_NOT_IMPLEMENTED {
                return libyuvResult;
            }
        }
    }
    if converted == 0 && isGray == 0 {
        let kr: f32 = state.yuv.kr;
        let kg: f32 = state.yuv.kg;
        let kb: f32 = state.yuv.kb;
        let mut yuvBlock: [[YUVBlock; 2]; 2] = [[YUVBlock {
            y: 0.,
            u: 0.,
            v: 0.,
        }; 2]; 2];
        let mut rgbPixel: [f32; 3] = [0.; 3];
        let rgbPixelBytes: u32 = state.rgb.pixelBytes;
        let offsetBytesR: u32 = state.rgb.offsetBytesR;
        let offsetBytesG: u32 = state.rgb.offsetBytesG;
        let offsetBytesB: u32 = state.rgb.offsetBytesB;
        let offsetBytesA: u32 = state.rgb.offsetBytesA;
        let rgbRowBytes: usize = (*rgb).rowBytes as usize;
        let rgbMaxChannelF: f32 = state.rgb.maxChannelF;
        let yPlane: *mut u8 = (*image).yuvPlanes[AVIF_CHAN_Y as i32 as usize];
        let uPlane: *mut u8 = (*image).yuvPlanes[AVIF_CHAN_U as i32 as usize];
        let vPlane: *mut u8 = (*image).yuvPlanes[AVIF_CHAN_V as i32 as usize];
        let yRowBytes: usize = (*image).yuvRowBytes[AVIF_CHAN_Y as i32 as usize] as usize;
        let uRowBytes: usize = (*image).yuvRowBytes[AVIF_CHAN_U as i32 as usize] as usize;
        let vRowBytes: usize = (*image).yuvRowBytes[AVIF_CHAN_V as i32 as usize] as usize;
        let mut outerJ: usize = 0;
        while outerJ < (*image).height as usize {
            let mut outerI: usize = 0;
            while outerI < (*image).width as usize {
                let mut blockW: u32 = 2;
                let mut blockH: u32 = 2;
                if outerI.wrapping_add(1) >= (*image).width as usize {
                    blockW = 1;
                }
                if outerJ.wrapping_add(1) >= (*image).height as usize {
                    blockH = 1;
                }
                let mut bJ: u32 = 0;
                while bJ < blockH {
                    let mut bI: u32 = 0;
                    while bI < blockW {
                        let i: usize = outerI.wrapping_add(bI as usize);
                        let j: usize = outerJ.wrapping_add(bJ as usize);
                        if state.rgb.channelBytes > 1 {
                            rgbPixel[0] = *((*rgb).pixels.add(
                                (offsetBytesR as usize)
                                    .wrapping_add(i.wrapping_mul(rgbPixelBytes as usize))
                                    .wrapping_add(j.wrapping_mul(rgbRowBytes)),
                            ) as *mut u16) as i32 as f32
                                / rgbMaxChannelF;
                            rgbPixel[1] = *((*rgb).pixels.add(
                                (offsetBytesG as usize)
                                    .wrapping_add(i.wrapping_mul(rgbPixelBytes as usize))
                                    .wrapping_add(j.wrapping_mul(rgbRowBytes)),
                            ) as *mut u16) as i32 as f32
                                / rgbMaxChannelF;
                            rgbPixel[2] = *((*rgb).pixels.add(
                                (offsetBytesB as usize)
                                    .wrapping_add(i.wrapping_mul(rgbPixelBytes as usize))
                                    .wrapping_add(j.wrapping_mul(rgbRowBytes)),
                            ) as *mut u16) as i32 as f32
                                / rgbMaxChannelF;
                        } else {
                            rgbPixel[0] = *(*rgb).pixels.add(
                                (offsetBytesR as usize)
                                    .wrapping_add(i.wrapping_mul(rgbPixelBytes as usize))
                                    .wrapping_add(j.wrapping_mul(rgbRowBytes)),
                            ) as i32 as f32
                                / rgbMaxChannelF;
                            rgbPixel[1] = *(*rgb).pixels.add(
                                (offsetBytesG as usize)
                                    .wrapping_add(i.wrapping_mul(rgbPixelBytes as usize))
                                    .wrapping_add(j.wrapping_mul(rgbRowBytes)),
                            ) as i32 as f32
                                / rgbMaxChannelF;
                            rgbPixel[2] = *(*rgb).pixels.add(
                                (offsetBytesB as usize)
                                    .wrapping_add(i.wrapping_mul(rgbPixelBytes as usize))
                                    .wrapping_add(j.wrapping_mul(rgbRowBytes)),
                            ) as i32 as f32
                                / rgbMaxChannelF;
                        }
                        if alphaMode != AVIF_ALPHA_MULTIPLY_MODE_NO_OP {
                            let mut a: f32 = 0.;
                            if state.rgb.channelBytes > 1 {
                                a = *((*rgb).pixels.add(
                                    (offsetBytesA as usize)
                                        .wrapping_add(i.wrapping_mul(rgbPixelBytes as usize))
                                        .wrapping_add(j.wrapping_mul(rgbRowBytes)),
                                ) as *mut u16) as i32 as f32
                                    / rgbMaxChannelF;
                            } else {
                                a = *(*rgb).pixels.add(
                                    (offsetBytesA as usize)
                                        .wrapping_add(i.wrapping_mul(rgbPixelBytes as usize))
                                        .wrapping_add(j.wrapping_mul(rgbRowBytes)),
                                ) as i32 as f32
                                    / rgbMaxChannelF;
                            }
                            if alphaMode == AVIF_ALPHA_MULTIPLY_MODE_MULTIPLY {
                                if a == 0.0 {
                                    rgbPixel[0] = 0.0;
                                    rgbPixel[1] = 0.0;
                                    rgbPixel[2] = 0.0;
                                } else if a < 1.0f32 {
                                    rgbPixel[0] *= a;
                                    rgbPixel[1] *= a;
                                    rgbPixel[2] *= a;
                                }
                            } else if a == 0.0 {
                                rgbPixel[0] = 0.0;
                                rgbPixel[1] = 0.0;
                                rgbPixel[2] = 0.0;
                            } else if a < 1.0f32 {
                                rgbPixel[0] /= a;
                                rgbPixel[1] /= a;
                                rgbPixel[2] /= a;
                                rgbPixel[0] = if rgbPixel[0] < 1.0f32 {
                                    rgbPixel[0]
                                } else {
                                    1.0f32
                                };
                                rgbPixel[1] = if rgbPixel[1] < 1.0f32 {
                                    rgbPixel[1]
                                } else {
                                    1.0f32
                                };
                                rgbPixel[2] = if rgbPixel[2] < 1.0f32 {
                                    rgbPixel[2]
                                } else {
                                    1.0f32
                                };
                            }
                        }
                        if state.yuv.mode == AVIF_REFORMAT_MODE_IDENTITY {
                            yuvBlock[bI as usize][bJ as usize].y = rgbPixel[1];
                            yuvBlock[bI as usize][bJ as usize].u = rgbPixel[2];
                            yuvBlock[bI as usize][bJ as usize].v = rgbPixel[0];
                        } else if state.yuv.mode == AVIF_REFORMAT_MODE_YCGCO {
                            yuvBlock[bI as usize][bJ as usize].y =
                                0.5f32 * rgbPixel[1] + 0.25f32 * (rgbPixel[0] + rgbPixel[2]);
                            yuvBlock[bI as usize][bJ as usize].u =
                                0.5f32 * rgbPixel[1] - 0.25f32 * (rgbPixel[0] + rgbPixel[2]);
                            yuvBlock[bI as usize][bJ as usize].v =
                                0.5f32 * (rgbPixel[0] - rgbPixel[2]);
                        } else if state.yuv.mode == AVIF_REFORMAT_MODE_YCGCO_RE
                            || state.yuv.mode == AVIF_REFORMAT_MODE_YCGCO_RO
                        {
                            let R: i32 = avifRoundf(if rgbPixel[0] * rgbMaxChannelF < 0.0f32 {
                                0.0f32
                            } else if rgbMaxChannelF < rgbPixel[0] * rgbMaxChannelF {
                                rgbMaxChannelF
                            } else {
                                rgbPixel[0] * rgbMaxChannelF
                            }) as i32;
                            let G: i32 = avifRoundf(if rgbPixel[1] * rgbMaxChannelF < 0.0f32 {
                                0.0f32
                            } else if rgbMaxChannelF < rgbPixel[1] * rgbMaxChannelF {
                                rgbMaxChannelF
                            } else {
                                rgbPixel[1] * rgbMaxChannelF
                            }) as i32;
                            let B: i32 = avifRoundf(if rgbPixel[2] * rgbMaxChannelF < 0.0f32 {
                                0.0f32
                            } else if rgbMaxChannelF < rgbPixel[2] * rgbMaxChannelF {
                                rgbMaxChannelF
                            } else {
                                rgbPixel[2] * rgbMaxChannelF
                            }) as i32;
                            let Co: i32 = R - B;
                            let t: i32 = B + (Co >> 1);
                            let Cg: i32 = G - t;
                            yuvBlock[bI as usize][bJ as usize].y =
                                (t + (Cg >> 1)) as f32 / state.yuv.rangeY;
                            yuvBlock[bI as usize][bJ as usize].u = Cg as f32 / state.yuv.rangeUV;
                            yuvBlock[bI as usize][bJ as usize].v = Co as f32 / state.yuv.rangeUV;
                        } else {
                            let Y: f32 = kr * rgbPixel[0] + kg * rgbPixel[1] + kb * rgbPixel[2];
                            yuvBlock[bI as usize][bJ as usize].y = Y;
                            yuvBlock[bI as usize][bJ as usize].u =
                                (rgbPixel[2] - Y) / (2.0 * (1.0 - kb));
                            yuvBlock[bI as usize][bJ as usize].v =
                                (rgbPixel[0] - Y) / (2.0 * (1.0 - kr));
                        }
                        if state.yuv.channelBytes > 1 {
                            let pY: *mut u16 = yPlane
                                .add(i.wrapping_mul(2).wrapping_add(j.wrapping_mul(yRowBytes)))
                                as *mut u16;
                            *pY = avifYUVColorSpaceInfoYToUNorm(
                                &mut state.yuv,
                                yuvBlock[bI as usize][bJ as usize].y,
                            ) as u16;
                            if (*image).yuvFormat == AVIF_PIXEL_FORMAT_YUV444 {
                                let pU: *mut u16 = uPlane
                                    .add(i.wrapping_mul(2).wrapping_add(j.wrapping_mul(uRowBytes)))
                                    as *mut u16;
                                *pU = avifYUVColorSpaceInfoUVToUNorm(
                                    &mut state.yuv,
                                    yuvBlock[bI as usize][bJ as usize].u,
                                ) as u16;
                                let pV: *mut u16 = vPlane
                                    .add(i.wrapping_mul(2).wrapping_add(j.wrapping_mul(vRowBytes)))
                                    as *mut u16;
                                *pV = avifYUVColorSpaceInfoUVToUNorm(
                                    &mut state.yuv,
                                    yuvBlock[bI as usize][bJ as usize].v,
                                ) as u16;
                            }
                        } else {
                            *yPlane.add(i.wrapping_add(j.wrapping_mul(yRowBytes))) =
                                avifYUVColorSpaceInfoYToUNorm(
                                    &mut state.yuv,
                                    yuvBlock[bI as usize][bJ as usize].y,
                                ) as u8;
                            if (*image).yuvFormat == AVIF_PIXEL_FORMAT_YUV444 {
                                *uPlane.add(i.wrapping_add(j.wrapping_mul(uRowBytes))) =
                                    avifYUVColorSpaceInfoUVToUNorm(
                                        &mut state.yuv,
                                        yuvBlock[bI as usize][bJ as usize].u,
                                    ) as u8;
                                *vPlane.add(i.wrapping_add(j.wrapping_mul(vRowBytes))) =
                                    avifYUVColorSpaceInfoUVToUNorm(
                                        &mut state.yuv,
                                        yuvBlock[bI as usize][bJ as usize].v,
                                    ) as u8;
                            }
                        }
                        bI = bI.wrapping_add(1);
                    }
                    bJ = bJ.wrapping_add(1);
                }
                if ((*image).yuvFormat != AVIF_PIXEL_FORMAT_YUV400) {
                    if (*image).yuvFormat == AVIF_PIXEL_FORMAT_YUV420 {
                        let mut sumU: f32 = 0.0f32;
                        let mut sumV: f32 = 0.0f32;
                        let mut bJ_0: u32 = 0;
                        while bJ_0 < blockH {
                            let mut bI_0: u32 = 0;
                            while bI_0 < blockW {
                                sumU += yuvBlock[bI_0 as usize][bJ_0 as usize].u;
                                sumV += yuvBlock[bI_0 as usize][bJ_0 as usize].v;
                                bI_0 = bI_0.wrapping_add(1);
                            }
                            bJ_0 = bJ_0.wrapping_add(1);
                        }
                        let totalSamples: f32 = blockW.wrapping_mul(blockH) as f32;
                        let avgU: f32 = sumU / totalSamples;
                        let avgV: f32 = sumV / totalSamples;
                        let chromaShiftX: i32 = 1;
                        let chromaShiftY: i32 = 1;
                        let uvI: usize = outerI >> chromaShiftX;
                        let uvJ: usize = outerJ >> chromaShiftY;
                        if state.yuv.channelBytes > 1 {
                            let pU_0: *mut u16 = uPlane.add(
                                uvI.wrapping_mul(2)
                                    .wrapping_add(uvJ.wrapping_mul(uRowBytes)),
                            ) as *mut u16;
                            *pU_0 = avifYUVColorSpaceInfoUVToUNorm(&mut state.yuv, avgU) as u16;
                            let pV_0: *mut u16 = vPlane.add(
                                uvI.wrapping_mul(2)
                                    .wrapping_add(uvJ.wrapping_mul(vRowBytes)),
                            ) as *mut u16;
                            *pV_0 = avifYUVColorSpaceInfoUVToUNorm(&mut state.yuv, avgV) as u16;
                        } else {
                            *uPlane.add(uvI.wrapping_add(uvJ.wrapping_mul(uRowBytes))) =
                                avifYUVColorSpaceInfoUVToUNorm(&mut state.yuv, avgU) as u8;
                            *vPlane.add(uvI.wrapping_add(uvJ.wrapping_mul(vRowBytes))) =
                                avifYUVColorSpaceInfoUVToUNorm(&mut state.yuv, avgV) as u8;
                        }
                    } else if (*image).yuvFormat == AVIF_PIXEL_FORMAT_YUV422 {
                        let mut bJ_1: u32 = 0;
                        while bJ_1 < blockH {
                            let mut sumU_0: f32 = 0.0f32;
                            let mut sumV_0: f32 = 0.0f32;
                            let mut bI_1: u32 = 0;
                            while bI_1 < blockW {
                                sumU_0 += yuvBlock[bI_1 as usize][bJ_1 as usize].u;
                                sumV_0 += yuvBlock[bI_1 as usize][bJ_1 as usize].v;
                                bI_1 = bI_1.wrapping_add(1);
                            }
                            let totalSamples_0: f32 = blockW as f32;
                            let avgU_0: f32 = sumU_0 / totalSamples_0;
                            let avgV_0: f32 = sumV_0 / totalSamples_0;
                            let chromaShiftX_0: i32 = 1;
                            let uvI_0: usize = outerI >> chromaShiftX_0;
                            let uvJ_0: usize = outerJ.wrapping_add(bJ_1 as usize);
                            if state.yuv.channelBytes > 1 {
                                let pU_1: *mut u16 = uPlane.add(
                                    uvI_0
                                        .wrapping_mul(2)
                                        .wrapping_add(uvJ_0.wrapping_mul(uRowBytes)),
                                ) as *mut u16;
                                *pU_1 =
                                    avifYUVColorSpaceInfoUVToUNorm(&mut state.yuv, avgU_0) as u16;
                                let pV_1: *mut u16 = vPlane.add(
                                    uvI_0
                                        .wrapping_mul(2)
                                        .wrapping_add(uvJ_0.wrapping_mul(vRowBytes)),
                                ) as *mut u16;
                                *pV_1 =
                                    avifYUVColorSpaceInfoUVToUNorm(&mut state.yuv, avgV_0) as u16;
                            } else {
                                *uPlane.add(uvI_0.wrapping_add(uvJ_0.wrapping_mul(uRowBytes))) =
                                    avifYUVColorSpaceInfoUVToUNorm(&mut state.yuv, avgU_0) as u8;
                                *vPlane.add(uvI_0.wrapping_add(uvJ_0.wrapping_mul(vRowBytes))) =
                                    avifYUVColorSpaceInfoUVToUNorm(&mut state.yuv, avgV_0) as u8;
                            }
                            bJ_1 = bJ_1.wrapping_add(1);
                        }
                    }
                }
                outerI = outerI.wrapping_add(2);
            }
            outerJ = outerJ.wrapping_add(2);
        }
    } else if converted == 0 && isGray != 0 {
        let grayPixelBytes: u32 = state.rgb.pixelBytes;
        let offsetBytesGray: u32 = state.rgb.offsetBytesGray;
        let offsetBytesA_0: u32 = state.rgb.offsetBytesA;
        let grayRowBytes: usize = (*rgb).rowBytes as usize;
        let grayMaxChannelF: f32 = state.rgb.maxChannelF;
        let yPlane_0: *mut u8 = (*image).yuvPlanes[AVIF_CHAN_Y as i32 as usize];
        let yRowBytes_0: usize = (*image).yuvRowBytes[AVIF_CHAN_Y as i32 as usize] as usize;
        let mut j_0: usize = 0;
        while j_0 < (*image).height as usize {
            let mut i_0: usize = 0;
            while i_0 < (*image).width as usize {
                let mut g: f32 = 0.;
                if state.rgb.channelBytes > 1 {
                    g = *((*rgb).pixels.add(
                        (offsetBytesGray as usize)
                            .wrapping_add(i_0.wrapping_mul(grayPixelBytes as usize))
                            .wrapping_add(j_0.wrapping_mul(grayRowBytes)),
                    ) as *mut u16) as i32 as f32
                        / grayMaxChannelF;
                } else {
                    g = *(*rgb).pixels.add(
                        (offsetBytesGray as usize)
                            .wrapping_add(i_0.wrapping_mul(grayPixelBytes as usize))
                            .wrapping_add(j_0.wrapping_mul(grayRowBytes)),
                    ) as i32 as f32
                        / grayMaxChannelF;
                }
                if alphaMode != AVIF_ALPHA_MULTIPLY_MODE_NO_OP {
                    let mut a_0: f32 = 0.;
                    if state.rgb.channelBytes > 1 {
                        a_0 = *((*rgb).pixels.add(
                            (offsetBytesA_0 as usize)
                                .wrapping_add(i_0.wrapping_mul(grayPixelBytes as usize))
                                .wrapping_add(j_0.wrapping_mul(grayRowBytes)),
                        ) as *mut u16) as i32 as f32
                            / grayMaxChannelF;
                    } else {
                        a_0 = *(*rgb).pixels.add(
                            (offsetBytesA_0 as usize)
                                .wrapping_add(i_0.wrapping_mul(grayPixelBytes as usize))
                                .wrapping_add(j_0.wrapping_mul(grayRowBytes)),
                        ) as i32 as f32
                            / grayMaxChannelF;
                    }
                    if alphaMode == AVIF_ALPHA_MULTIPLY_MODE_MULTIPLY {
                        if a_0 == 0.0 {
                            g = 0.0;
                        } else if a_0 < 1.0f32 {
                            g *= a_0;
                        }
                    } else if a_0 == 0.0 {
                        g = 0.0;
                    } else if a_0 < 1.0f32 {
                        g /= a_0;
                        g = if g < 1.0f32 { g } else { 1.0f32 };
                    }
                }
                let gInt: i32 = avifYUVColorSpaceInfoYToUNorm(&mut state.yuv, g);
                if state.yuv.channelBytes > 1 {
                    let pY_0: *mut u16 = yPlane_0.add(
                        i_0.wrapping_mul(2)
                            .wrapping_add(j_0.wrapping_mul(yRowBytes_0)),
                    ) as *mut u16;
                    *pY_0 = gInt as u16;
                } else {
                    *yPlane_0.add(i_0.wrapping_add(j_0.wrapping_mul(yRowBytes_0))) = gInt as u8;
                }
                i_0 = i_0.wrapping_add(1);
            }
            j_0 = j_0.wrapping_add(1);
        }
        let mut info: avifPixelFormatInfo = avifPixelFormatInfo {
            monochrome: 0,
            chromaShiftX: 0,
            chromaShiftY: 0,
        };
        avifGetPixelFormatInfo((*image).yuvFormat, &mut info);
        let shiftedH: u32 = (((*image).height as u64).wrapping_add(info.chromaShiftY as u64)
            >> info.chromaShiftY) as u32;
        let half: i32 = (1) << (*image).depth.wrapping_sub(1);
        if !((*image).yuvPlanes[AVIF_CHAN_U as i32 as usize]).is_null() {
            let uPlane_0: *mut u8 = (*image).yuvPlanes[AVIF_CHAN_U as i32 as usize];
            let uRowBytes_0: usize = (*image).yuvRowBytes[AVIF_CHAN_U as i32 as usize] as usize;
            if state.yuv.channelBytes > 1 {
                avifMemset16(
                    uPlane_0 as *mut core::ffi::c_void,
                    half,
                    (shiftedH as usize)
                        .wrapping_mul(uRowBytes_0)
                        .wrapping_div(2),
                );
            } else {
                memset(
                    uPlane_0 as *mut core::ffi::c_void,
                    half,
                    (shiftedH as usize).wrapping_mul(uRowBytes_0),
                );
            }
        }
        if !((*image).yuvPlanes[AVIF_CHAN_V as i32 as usize]).is_null() {
            let vPlane_0: *mut u8 = (*image).yuvPlanes[AVIF_CHAN_V as i32 as usize];
            let vRowBytes_0: usize = (*image).yuvRowBytes[AVIF_CHAN_V as i32 as usize] as usize;
            if state.yuv.channelBytes > 1 {
                avifMemset16(
                    vPlane_0 as *mut core::ffi::c_void,
                    half,
                    (shiftedH as usize)
                        .wrapping_mul(vRowBytes_0)
                        .wrapping_div(2),
                );
            } else {
                memset(
                    vPlane_0 as *mut core::ffi::c_void,
                    half,
                    (shiftedH as usize).wrapping_mul(vRowBytes_0),
                );
            }
        }
    }
    if !(*image).alphaPlane.is_null() && (*image).alphaRowBytes != 0 {
        let mut params: avifAlphaParams = avifAlphaParams {
            width: 0,
            height: 0,
            srcDepth: 0,
            srcPlane: core::ptr::null(),
            srcRowBytes: 0,
            srcOffsetBytes: 0,
            srcPixelBytes: 0,
            dstDepth: 0,
            dstPlane: core::ptr::null_mut(),
            dstRowBytes: 0,
            dstOffsetBytes: 0,
            dstPixelBytes: 0,
        };
        params.width = (*image).width;
        params.height = (*image).height;
        params.dstDepth = (*image).depth;
        params.dstPlane = (*image).alphaPlane;
        params.dstRowBytes = (*image).alphaRowBytes;
        params.dstOffsetBytes = 0;
        params.dstPixelBytes = state.yuv.channelBytes;
        if avifRGBFormatHasAlpha((*rgb).format) != 0 && (*rgb).ignoreAlpha == 0 {
            params.srcDepth = (*rgb).depth;
            params.srcPlane = (*rgb).pixels;
            params.srcRowBytes = (*rgb).rowBytes;
            params.srcOffsetBytes = state.rgb.offsetBytesA;
            params.srcPixelBytes = state.rgb.pixelBytes;
            avifReformatAlpha(&params);
        } else {
            avifFillAlpha(&params);
        }
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifCreateYUVToRGBLookUpTables(
    unormFloatTableY: *mut *mut f32,
    unormFloatTableUV: *mut *mut f32,
    depth: u32,
    state: *const avifReformatState,
) -> avifBool {
    let cpCount: usize = (1) << depth;
    *unormFloatTableY = avifAlloc(cpCount.wrapping_mul(size_of::<f32>())) as *mut f32;
    if (*unormFloatTableY).is_null() {
        return AVIF_FALSE;
    }
    let mut cp: u32 = 0;
    while (cp as usize) < cpCount {
        *(*unormFloatTableY).offset(cp as isize) =
            (cp as f32 - (*state).yuv.biasY) / (*state).yuv.rangeY;
        cp = cp.wrapping_add(1);
    }
    if !unormFloatTableUV.is_null() {
        if (*state).yuv.mode == AVIF_REFORMAT_MODE_IDENTITY {
            *unormFloatTableUV = *unormFloatTableY;
        } else {
            *unormFloatTableUV = avifAlloc(cpCount.wrapping_mul(size_of::<f32>())) as *mut f32;
            if (*unormFloatTableUV).is_null() {
                avifFree(*unormFloatTableY as *mut core::ffi::c_void);
                *unormFloatTableY = core::ptr::null_mut();
                return AVIF_FALSE;
            }
            let mut cp_0: u32 = 0;
            while (cp_0 as usize) < cpCount {
                *(*unormFloatTableUV).offset(cp_0 as isize) =
                    (cp_0 as f32 - (*state).yuv.biasUV) / (*state).yuv.rangeUV;
                cp_0 = cp_0.wrapping_add(1);
            }
        }
    }
    AVIF_TRUE
}
unsafe extern "C" fn avifFreeYUVToRGBLookUpTables(
    unormFloatTableY: *mut *mut f32,
    unormFloatTableUV: *mut *mut f32,
) {
    if !unormFloatTableUV.is_null() {
        if *unormFloatTableUV != *unormFloatTableY {
            avifFree(*unormFloatTableUV as *mut core::ffi::c_void);
        }
        *unormFloatTableUV = core::ptr::null_mut();
    }
    avifFree(*unormFloatTableY as *mut core::ffi::c_void);
    *unormFloatTableY = core::ptr::null_mut();
}
unsafe extern "C" fn avifStoreRGB8Pixel(
    format: avifRGBFormat,
    R: u8,
    G: u8,
    B: u8,
    ptrR: *mut u8,
    ptrG: *mut u8,
    ptrB: *mut u8,
) {
    if format == AVIF_RGB_FORMAT_RGB_565 {
        *(ptrR as *mut u16) = (B as i32 >> 3 | (G as i32 >> 2) << 5 | (R as i32 >> 3) << 11) as u16;
        return;
    }
    *ptrR = R;
    *ptrG = G;
    *ptrB = B;
}
unsafe extern "C" fn avifGetRGB565(ptrR: *const u8, R: *mut u8, G: *mut u8, B: *mut u8) {
    let rgb656: u16 = *(ptrR as *const u16);
    let r5: u16 = ((rgb656 as i32 & 0xf800) >> 11) as u16;
    let g6: u16 = ((rgb656 as i32 & 0x7e0) >> 5) as u16;
    let b5: u16 = (rgb656 as i32 & 0x1f) as u16;
    *R = ((r5 as i32) << 3 | r5 as i32 >> 2) as u8;
    *G = ((g6 as i32) << 2 | g6 as i32 >> 4) as u8;
    *B = ((b5 as i32) << 3 | b5 as i32 >> 2) as u8;
}
unsafe extern "C" fn avifImageYUVAnyToRGBAnySlow(
    image: *const avifImage,
    rgb: *mut avifRGBImage,
    state: *const avifReformatState,
    alphaMultiplyMode: avifAlphaMultiplyMode,
) -> avifResult {
    let kr: f32 = (*state).yuv.kr;
    let kg: f32 = (*state).yuv.kg;
    let kb: f32 = (*state).yuv.kb;
    let mut unormFloatTableY: *mut f32 = core::ptr::null_mut();
    let mut unormFloatTableUV: *mut f32 = core::ptr::null_mut();
    if avifCreateYUVToRGBLookUpTables(
        &mut unormFloatTableY,
        &mut unormFloatTableUV,
        (*image).depth,
        state,
    ) == 0
    {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    let yuvChannelBytes: usize = (*state).yuv.channelBytes as usize;
    let rgbPixelBytes: u32 = (*state).rgb.pixelBytes;
    let yPlane: *const u8 = (*image).yuvPlanes[AVIF_CHAN_Y as i32 as usize];
    let uPlane: *const u8 = (*image).yuvPlanes[AVIF_CHAN_U as i32 as usize];
    let vPlane: *const u8 = (*image).yuvPlanes[AVIF_CHAN_V as i32 as usize];
    let aPlane: *const u8 = (*image).alphaPlane;
    let yRowBytes: usize = (*image).yuvRowBytes[AVIF_CHAN_Y as i32 as usize] as usize;
    let uRowBytes: usize = (*image).yuvRowBytes[AVIF_CHAN_U as i32 as usize] as usize;
    let vRowBytes: usize = (*image).yuvRowBytes[AVIF_CHAN_V as i32 as usize] as usize;
    let aRowBytes: usize = (*image).alphaRowBytes as usize;
    let yuvHasColor: avifBool = (!uPlane.is_null()
        && !vPlane.is_null()
        && (*image).yuvFormat != AVIF_PIXEL_FORMAT_YUV400) as i32;
    let rgbHasColor: avifBool = (avifRGBFormatIsGray((*rgb).format) == 0) as i32;
    let yuvMaxChannel: u16 = (*state).yuv.maxChannel as u16;
    let rgbMaxChannelF: f32 = (*state).rgb.maxChannelF;
    let mut j: u32 = 0;
    while j < (*image).height {
        let uvJ: u32 = if yuvHasColor != 0 {
            j >> (*state).yuv.formatInfo.chromaShiftY
        } else {
            0
        };
        let ptrY8: *const u8 = yPlane.add((j as usize).wrapping_mul(yRowBytes));
        let ptrU8: *const u8 = if !uPlane.is_null() {
            uPlane.add((uvJ as usize).wrapping_mul(uRowBytes))
        } else {
            core::ptr::null()
        };
        let ptrV8: *const u8 = if !vPlane.is_null() {
            vPlane.add((uvJ as usize).wrapping_mul(vRowBytes))
        } else {
            core::ptr::null()
        };
        let ptrA8: *const u8 = if !aPlane.is_null() {
            aPlane.add((j as usize).wrapping_mul(aRowBytes))
        } else {
            core::ptr::null()
        };
        let ptrY16: *const u16 = ptrY8 as *const u16;
        let ptrU16: *const u16 = ptrU8 as *const u16;
        let ptrV16: *const u16 = ptrV8 as *const u16;
        let ptrA16: *const u16 = ptrA8 as *const u16;
        let mut ptrR: *mut u8 = (*rgb).pixels.add(
            ((*state).rgb.offsetBytesR as usize)
                .wrapping_add((j as usize).wrapping_mul((*rgb).rowBytes as usize)),
        );
        let mut ptrG: *mut u8 = (*rgb).pixels.add(
            ((*state).rgb.offsetBytesG as usize)
                .wrapping_add((j as usize).wrapping_mul((*rgb).rowBytes as usize)),
        );
        let mut ptrB: *mut u8 = (*rgb).pixels.add(
            ((*state).rgb.offsetBytesB as usize)
                .wrapping_add((j as usize).wrapping_mul((*rgb).rowBytes as usize)),
        );
        let mut ptrGray: *mut u8 = (*rgb).pixels.add(
            ((*state).rgb.offsetBytesGray as usize)
                .wrapping_add((j as usize).wrapping_mul((*rgb).rowBytes as usize)),
        );
        let mut i: u32 = 0;
        while i < (*image).width {
            let mut Y: f32 = 0.;
            let mut Cb: f32 = 0.5f32;
            let mut Cr: f32 = 0.5f32;
            let mut unormY: u16 = 0;
            if (*image).depth == 8 {
                unormY = *ptrY8.offset(i as isize) as u16;
            } else {
                unormY = (if (*ptrY16.offset(i as isize) as i32) < yuvMaxChannel as i32 {
                    *ptrY16.offset(i as isize) as i32
                } else {
                    yuvMaxChannel as i32
                }) as u16;
            }
            Y = *unormFloatTableY.offset(unormY as isize);
            if yuvHasColor != 0 {
                let uvI: u32 = i >> (*state).yuv.formatInfo.chromaShiftX;
                if (*image).yuvFormat == AVIF_PIXEL_FORMAT_YUV444 {
                    let mut unormU: u16 = 0;
                    let mut unormV: u16 = 0;
                    if (*image).depth == 8 {
                        unormU = *ptrU8.offset(uvI as isize) as u16;
                        unormV = *ptrV8.offset(uvI as isize) as u16;
                    } else {
                        unormU = (if (*ptrU16.offset(uvI as isize) as i32) < yuvMaxChannel as i32 {
                            *ptrU16.offset(uvI as isize) as i32
                        } else {
                            yuvMaxChannel as i32
                        }) as u16;
                        unormV = (if (*ptrV16.offset(uvI as isize) as i32) < yuvMaxChannel as i32 {
                            *ptrV16.offset(uvI as isize) as i32
                        } else {
                            yuvMaxChannel as i32
                        }) as u16;
                    }
                    Cb = *unormFloatTableUV.offset(unormU as isize);
                    Cr = *unormFloatTableUV.offset(unormV as isize);
                } else {
                    let mut unormU_0: [[u16; 2]; 2] = [[0; 2]; 2];
                    let mut unormV_0: [[u16; 2]; 2] = [[0; 2]; 2];
                    let mut uAdjCol: isize = 0;
                    let mut vAdjCol: isize = 0;
                    let mut uAdjRow: isize = 0;
                    let mut vAdjRow: isize = 0;
                    if i == 0 || i == (*image).width.wrapping_sub(1) && i.wrapping_rem(2) != 0 {
                        uAdjCol = 0;
                        vAdjCol = 0;
                    } else if i.wrapping_rem(2) != 0 {
                        uAdjCol = yuvChannelBytes as isize;
                        vAdjCol = yuvChannelBytes as isize;
                    } else {
                        uAdjCol = -1_isize * yuvChannelBytes as isize;
                        vAdjCol = -1_isize * yuvChannelBytes as isize;
                    }
                    if j == 0
                        || j == (*image).height.wrapping_sub(1) && j.wrapping_rem(2) != 0
                        || (*image).yuvFormat == AVIF_PIXEL_FORMAT_YUV422
                    {
                        uAdjRow = 0;
                        vAdjRow = 0;
                    } else if j.wrapping_rem(2) != 0 {
                        uAdjRow = uRowBytes as isize;
                        vAdjRow = vRowBytes as isize;
                    } else {
                        uAdjRow = -1_isize * uRowBytes as isize;
                        vAdjRow = -1_isize * vRowBytes as isize;
                    }
                    let pU: *const u8 = uPlane.add(
                        (uvJ as usize)
                            .wrapping_mul(uRowBytes)
                            .wrapping_add((uvI as usize).wrapping_mul(yuvChannelBytes)),
                    );
                    let pV: *const u8 = vPlane.add(
                        (uvJ as usize)
                            .wrapping_mul(vRowBytes)
                            .wrapping_add((uvI as usize).wrapping_mul(yuvChannelBytes)),
                    );
                    if (*image).depth == 8 {
                        unormU_0[0][0] = *pU as u16;
                        unormV_0[0][0] = *pV as u16;
                        unormU_0[1][0] = *pU.offset(uAdjCol) as u16;
                        unormV_0[1][0] = *pV.offset(vAdjCol) as u16;
                        unormU_0[0][1] = *pU.offset(uAdjRow) as u16;
                        unormV_0[0][1] = *pV.offset(vAdjRow) as u16;
                        unormU_0[1][1] = *pU.offset(uAdjCol).offset(uAdjRow) as u16;
                        unormV_0[1][1] = *pV.offset(vAdjCol).offset(vAdjRow) as u16;
                    } else {
                        unormU_0[0][0] = *(pU as *const u16);
                        unormV_0[0][0] = *(pV as *const u16);
                        unormU_0[1][0] = *(pU.offset(uAdjCol) as *const u16);
                        unormV_0[1][0] = *(pV.offset(vAdjCol) as *const u16);
                        unormU_0[0][1] = *(pU.offset(uAdjRow) as *const u16);
                        unormV_0[0][1] = *(pV.offset(vAdjRow) as *const u16);
                        unormU_0[1][1] = *(pU.offset(uAdjCol).offset(uAdjRow) as *const u16);
                        unormV_0[1][1] = *(pV.offset(vAdjCol).offset(vAdjRow) as *const u16);
                        let mut bJ: i32 = 0;
                        while bJ < 2 {
                            let mut bI: i32 = 0;
                            while bI < 2 {
                                unormU_0[bI as usize][bJ as usize] =
                                    (if (unormU_0[bI as usize][bJ as usize] as i32)
                                        < yuvMaxChannel as i32
                                    {
                                        unormU_0[bI as usize][bJ as usize] as i32
                                    } else {
                                        yuvMaxChannel as i32
                                    }) as u16;
                                unormV_0[bI as usize][bJ as usize] =
                                    (if (unormV_0[bI as usize][bJ as usize] as i32)
                                        < yuvMaxChannel as i32
                                    {
                                        unormV_0[bI as usize][bJ as usize] as i32
                                    } else {
                                        yuvMaxChannel as i32
                                    }) as u16;
                                bI += 1;
                            }
                            bJ += 1;
                        }
                    }
                    if (*rgb).chromaUpsampling == AVIF_CHROMA_UPSAMPLING_FASTEST
                        || (*rgb).chromaUpsampling == AVIF_CHROMA_UPSAMPLING_NEAREST
                    {
                        Cb = *unormFloatTableUV.offset(unormU_0[0][0] as isize);
                        Cr = *unormFloatTableUV.offset(unormV_0[0][0] as isize);
                    } else {
                        Cb = *unormFloatTableUV.offset(unormU_0[0][0] as isize)
                            * (9.0f32 / 16.0f32)
                            + *unormFloatTableUV.offset(unormU_0[1][0] as isize)
                                * (3.0f32 / 16.0f32)
                            + *unormFloatTableUV.offset(unormU_0[0][1] as isize)
                                * (3.0f32 / 16.0f32)
                            + *unormFloatTableUV.offset(unormU_0[1][1] as isize)
                                * (1.0f32 / 16.0f32);
                        Cr = *unormFloatTableUV.offset(unormV_0[0][0] as isize)
                            * (9.0f32 / 16.0f32)
                            + *unormFloatTableUV.offset(unormV_0[1][0] as isize)
                                * (3.0f32 / 16.0f32)
                            + *unormFloatTableUV.offset(unormV_0[0][1] as isize)
                                * (3.0f32 / 16.0f32)
                            + *unormFloatTableUV.offset(unormV_0[1][1] as isize)
                                * (1.0f32 / 16.0f32);
                    }
                }
            }
            let mut Rc: f32 = 0.0f32;
            let mut Gc: f32 = 0.0f32;
            let mut Bc: f32 = 0.0f32;
            let mut grayc: f32 = 0.0f32;
            if rgbHasColor != 0 {
                let mut R: f32 = 0.;
                let mut G: f32 = 0.;
                let mut B: f32 = 0.;
                if yuvHasColor != 0 {
                    if (*state).yuv.mode == AVIF_REFORMAT_MODE_IDENTITY {
                        G = Y;
                        B = Cb;
                        R = Cr;
                    } else if (*state).yuv.mode == AVIF_REFORMAT_MODE_YCGCO {
                        let t: f32 = Y - Cb;
                        G = Y + Cb;
                        B = t - Cr;
                        R = t + Cr;
                    } else if (*state).yuv.mode == AVIF_REFORMAT_MODE_YCGCO_RE
                        || (*state).yuv.mode == AVIF_REFORMAT_MODE_YCGCO_RO
                    {
                        let YY: i32 = unormY as i32;
                        let Cg: i32 = avifRoundf(Cb * yuvMaxChannel as i32 as f32) as i32;
                        let Co: i32 = avifRoundf(Cr * yuvMaxChannel as i32 as f32) as i32;
                        let t_0: i32 = YY - (Cg >> 1);
                        G = (if t_0 + Cg < 0 {
                            0
                        } else if (*state).rgb.maxChannel < t_0 + Cg {
                            (*state).rgb.maxChannel
                        } else {
                            t_0 + Cg
                        }) as f32;
                        B = (if t_0 - (Co >> 1) < 0 {
                            0
                        } else if (*state).rgb.maxChannel < t_0 - (Co >> 1) {
                            (*state).rgb.maxChannel
                        } else {
                            t_0 - (Co >> 1)
                        }) as f32;
                        R = if (B + Co as f32) < 0.0 {
                            0.0
                        } else if ((*state).rgb.maxChannel as f32) < B + Co as f32 {
                            (*state).rgb.maxChannel as f32
                        } else {
                            B + Co as f32
                        };
                        G /= rgbMaxChannelF;
                        B /= rgbMaxChannelF;
                        R /= rgbMaxChannelF;
                    } else {
                        R = Y + 2.0 * (1.0 - kr) * Cr;
                        B = Y + 2.0 * (1.0 - kb) * Cb;
                        G = Y - 2.0 * (kr * (1.0 - kr) * Cr + kb * (1.0 - kb) * Cb) / kg;
                    }
                } else {
                    R = Y;
                    G = Y;
                    B = Y;
                }
                Rc = if R < 0.0f32 {
                    0.0f32
                } else if 1.0f32 < R {
                    1.0f32
                } else {
                    R
                };
                Gc = if G < 0.0f32 {
                    0.0f32
                } else if 1.0f32 < G {
                    1.0f32
                } else {
                    G
                };
                Bc = if B < 0.0f32 {
                    0.0f32
                } else if 1.0f32 < B {
                    1.0f32
                } else {
                    B
                };
            } else {
                let gray: f32 = Y;
                grayc = if gray < 0.0f32 {
                    0.0f32
                } else if 1.0f32 < gray {
                    1.0f32
                } else {
                    gray
                };
            }
            if alphaMultiplyMode != AVIF_ALPHA_MULTIPLY_MODE_NO_OP {
                let mut unormA: u16 = 0;
                if (*image).depth == 8 {
                    unormA = *ptrA8.offset(i as isize) as u16;
                } else {
                    unormA = (if (*ptrA16.offset(i as isize) as i32) < yuvMaxChannel as i32 {
                        *ptrA16.offset(i as isize) as i32
                    } else {
                        yuvMaxChannel as i32
                    }) as u16;
                }
                let A: f32 = unormA as i32 as f32 / (*state).yuv.maxChannel as f32;
                let Ac: f32 = if A < 0.0f32 {
                    0.0f32
                } else if 1.0f32 < A {
                    1.0f32
                } else {
                    A
                };
                if alphaMultiplyMode == AVIF_ALPHA_MULTIPLY_MODE_MULTIPLY {
                    if rgbHasColor != 0 {
                        if Ac == 0.0f32 {
                            Rc = 0.0f32;
                            Gc = 0.0f32;
                            Bc = 0.0f32;
                        } else if Ac < 1.0f32 {
                            Rc *= Ac;
                            Gc *= Ac;
                            Bc *= Ac;
                        }
                    } else if Ac == 0.0f32 {
                        grayc = 0.0f32;
                    } else if Ac < 1.0f32 {
                        grayc *= Ac;
                    }
                } else if rgbHasColor != 0 {
                    if Ac == 0.0f32 {
                        Rc = 0.0f32;
                        Gc = 0.0f32;
                        Bc = 0.0f32;
                    } else if Ac < 1.0f32 {
                        Rc /= Ac;
                        Gc /= Ac;
                        Bc /= Ac;
                        Rc = if Rc < 1.0f32 { Rc } else { 1.0f32 };
                        Gc = if Gc < 1.0f32 { Gc } else { 1.0f32 };
                        Bc = if Bc < 1.0f32 { Bc } else { 1.0f32 };
                    }
                } else if Ac == 0.0f32 {
                    grayc = 0.0f32;
                } else if Ac < 1.0f32 {
                    grayc /= Ac;
                    grayc = if grayc < 1.0f32 { grayc } else { 1.0f32 };
                }
            }
            if rgbHasColor != 0 {
                if (*rgb).depth == 8 {
                    avifStoreRGB8Pixel(
                        (*rgb).format,
                        (0.5f32 + Rc * rgbMaxChannelF) as u8,
                        (0.5f32 + Gc * rgbMaxChannelF) as u8,
                        (0.5f32 + Bc * rgbMaxChannelF) as u8,
                        ptrR,
                        ptrG,
                        ptrB,
                    );
                } else {
                    *(ptrR as *mut u16) = (0.5f32 + Rc * rgbMaxChannelF) as u16;
                    *(ptrG as *mut u16) = (0.5f32 + Gc * rgbMaxChannelF) as u16;
                    *(ptrB as *mut u16) = (0.5f32 + Bc * rgbMaxChannelF) as u16;
                }
                ptrR = ptrR.offset(rgbPixelBytes as isize);
                ptrG = ptrG.offset(rgbPixelBytes as isize);
                ptrB = ptrB.offset(rgbPixelBytes as isize);
            } else {
                if (*rgb).depth == 8 {
                    *ptrGray = (0.5f32 + grayc * rgbMaxChannelF) as u8;
                } else {
                    *(ptrGray as *mut u16) = (0.5f32 + grayc * rgbMaxChannelF) as u16;
                }
                ptrGray = ptrGray.offset(rgbPixelBytes as isize);
            }
            i = i.wrapping_add(1);
        }
        j = j.wrapping_add(1);
    }
    avifFreeYUVToRGBLookUpTables(&mut unormFloatTableY, &mut unormFloatTableUV);
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifImageYUV16ToRGB16Color(
    image: *const avifImage,
    rgb: *mut avifRGBImage,
    state: *mut avifReformatState,
) -> avifResult {
    let kr: f32 = (*state).yuv.kr;
    let kg: f32 = (*state).yuv.kg;
    let kb: f32 = (*state).yuv.kb;
    let rgbPixelBytes: u32 = (*state).rgb.pixelBytes;
    let mut unormFloatTableY: *mut f32 = core::ptr::null_mut();
    let mut unormFloatTableUV: *mut f32 = core::ptr::null_mut();
    if avifCreateYUVToRGBLookUpTables(
        &mut unormFloatTableY,
        &mut unormFloatTableUV,
        (*image).depth,
        state,
    ) == 0
    {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    let yuvMaxChannel: u16 = (*state).yuv.maxChannel as u16;
    let rgbMaxChannelF: f32 = (*state).rgb.maxChannelF;
    let mut j: usize = 0;
    while j < (*image).height as usize {
        let uvJ: usize = j >> (*state).yuv.formatInfo.chromaShiftY;
        let ptrY: *const u16 = (*(*image)
            .yuvPlanes
            .as_ptr()
            .offset(AVIF_CHAN_Y as i32 as isize))
        .add(
            j.wrapping_mul(
                *(*image)
                    .yuvRowBytes
                    .as_ptr()
                    .offset(AVIF_CHAN_Y as i32 as isize) as usize,
            ),
        ) as *mut u16;
        let ptrU: *const u16 = (*(*image)
            .yuvPlanes
            .as_ptr()
            .offset(AVIF_CHAN_U as i32 as isize))
        .add(
            uvJ.wrapping_mul(
                *(*image)
                    .yuvRowBytes
                    .as_ptr()
                    .offset(AVIF_CHAN_U as i32 as isize) as usize,
            ),
        ) as *mut u16;
        let ptrV: *const u16 = (*(*image)
            .yuvPlanes
            .as_ptr()
            .offset(AVIF_CHAN_V as i32 as isize))
        .add(
            uvJ.wrapping_mul(
                *(*image)
                    .yuvRowBytes
                    .as_ptr()
                    .offset(AVIF_CHAN_V as i32 as isize) as usize,
            ),
        ) as *mut u16;
        let mut ptrR: *mut u8 = (*rgb).pixels.add(
            ((*state).rgb.offsetBytesR as usize)
                .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)),
        );
        let mut ptrG: *mut u8 = (*rgb).pixels.add(
            ((*state).rgb.offsetBytesG as usize)
                .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)),
        );
        let mut ptrB: *mut u8 = (*rgb).pixels.add(
            ((*state).rgb.offsetBytesB as usize)
                .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)),
        );
        let mut i: usize = 0;
        while i < (*image).width as usize {
            let uvI: usize = i >> (*state).yuv.formatInfo.chromaShiftX;
            let unormY: u16 = (if (*ptrY.add(i) as i32) < yuvMaxChannel as i32 {
                *ptrY.add(i) as i32
            } else {
                yuvMaxChannel as i32
            }) as u16;
            let unormU: u16 = (if (*ptrU.add(uvI) as i32) < yuvMaxChannel as i32 {
                *ptrU.add(uvI) as i32
            } else {
                yuvMaxChannel as i32
            }) as u16;
            let unormV: u16 = (if (*ptrV.add(uvI) as i32) < yuvMaxChannel as i32 {
                *ptrV.add(uvI) as i32
            } else {
                yuvMaxChannel as i32
            }) as u16;
            let Y: f32 = *unormFloatTableY.offset(unormY as isize);
            let Cb: f32 = *unormFloatTableUV.offset(unormU as isize);
            let Cr: f32 = *unormFloatTableUV.offset(unormV as isize);
            let R: f32 = Y + 2.0 * (1.0 - kr) * Cr;
            let B: f32 = Y + 2.0 * (1.0 - kb) * Cb;
            let G: f32 = Y - 2.0 * (kr * (1.0 - kr) * Cr + kb * (1.0 - kb) * Cb) / kg;
            let Rc: f32 = if R < 0.0f32 {
                0.0f32
            } else if 1.0f32 < R {
                1.0f32
            } else {
                R
            };
            let Gc: f32 = if G < 0.0f32 {
                0.0f32
            } else if 1.0f32 < G {
                1.0f32
            } else {
                G
            };
            let Bc: f32 = if B < 0.0f32 {
                0.0f32
            } else if 1.0f32 < B {
                1.0f32
            } else {
                B
            };
            *(ptrR as *mut u16) = (0.5f32 + Rc * rgbMaxChannelF) as u16;
            *(ptrG as *mut u16) = (0.5f32 + Gc * rgbMaxChannelF) as u16;
            *(ptrB as *mut u16) = (0.5f32 + Bc * rgbMaxChannelF) as u16;
            ptrR = ptrR.offset(rgbPixelBytes as isize);
            ptrG = ptrG.offset(rgbPixelBytes as isize);
            ptrB = ptrB.offset(rgbPixelBytes as isize);
            i = i.wrapping_add(1);
        }
        j = j.wrapping_add(1);
    }
    avifFreeYUVToRGBLookUpTables(&mut unormFloatTableY, &mut unormFloatTableUV);
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifImageYUV16ToRGB16Mono(
    image: *const avifImage,
    rgb: *mut avifRGBImage,
    state: *mut avifReformatState,
) -> avifResult {
    let kr: f32 = (*state).yuv.kr;
    let kg: f32 = (*state).yuv.kg;
    let kb: f32 = (*state).yuv.kb;
    let rgbPixelBytes: u32 = (*state).rgb.pixelBytes;
    let mut unormFloatTableY: *mut f32 = core::ptr::null_mut();
    if avifCreateYUVToRGBLookUpTables(
        &mut unormFloatTableY,
        core::ptr::null_mut(),
        (*image).depth,
        state,
    ) == 0
    {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    let maxChannel: u16 = (*state).yuv.maxChannel as u16;
    let maxChannelF: f32 = (*state).rgb.maxChannelF;
    let mut j: usize = 0;
    while j < (*image).height as usize {
        let ptrY: *const u16 = (*(*image)
            .yuvPlanes
            .as_ptr()
            .offset(AVIF_CHAN_Y as i32 as isize))
        .add(
            j.wrapping_mul(
                *(*image)
                    .yuvRowBytes
                    .as_ptr()
                    .offset(AVIF_CHAN_Y as i32 as isize) as usize,
            ),
        ) as *mut u16;
        let mut ptrR: *mut u8 = (*rgb).pixels.add(
            ((*state).rgb.offsetBytesR as usize)
                .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)),
        );
        let mut ptrG: *mut u8 = (*rgb).pixels.add(
            ((*state).rgb.offsetBytesG as usize)
                .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)),
        );
        let mut ptrB: *mut u8 = (*rgb).pixels.add(
            ((*state).rgb.offsetBytesB as usize)
                .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)),
        );
        let mut i: usize = 0;
        while i < (*image).width as usize {
            let unormY: u16 = (if (*ptrY.add(i) as i32) < maxChannel as i32 {
                *ptrY.add(i) as i32
            } else {
                maxChannel as i32
            }) as u16;
            let Y: f32 = *unormFloatTableY.offset(unormY as isize);
            let Cb: f32 = 0.0f32;
            let Cr: f32 = 0.0f32;
            let R: f32 = Y + 2.0 * (1.0 - kr) * Cr;
            let B: f32 = Y + 2.0 * (1.0 - kb) * Cb;
            let G: f32 = Y - 2.0 * (kr * (1.0 - kr) * Cr + kb * (1.0 - kb) * Cb) / kg;
            let Rc: f32 = if R < 0.0f32 {
                0.0f32
            } else if 1.0f32 < R {
                1.0f32
            } else {
                R
            };
            let Gc: f32 = if G < 0.0f32 {
                0.0f32
            } else if 1.0f32 < G {
                1.0f32
            } else {
                G
            };
            let Bc: f32 = if B < 0.0f32 {
                0.0f32
            } else if 1.0f32 < B {
                1.0f32
            } else {
                B
            };
            *(ptrR as *mut u16) = (0.5f32 + Rc * maxChannelF) as u16;
            *(ptrG as *mut u16) = (0.5f32 + Gc * maxChannelF) as u16;
            *(ptrB as *mut u16) = (0.5f32 + Bc * maxChannelF) as u16;
            ptrR = ptrR.offset(rgbPixelBytes as isize);
            ptrG = ptrG.offset(rgbPixelBytes as isize);
            ptrB = ptrB.offset(rgbPixelBytes as isize);
            i = i.wrapping_add(1);
        }
        j = j.wrapping_add(1);
    }
    avifFreeYUVToRGBLookUpTables(&mut unormFloatTableY, core::ptr::null_mut());
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifImageYUV16ToRGB8Color(
    image: *const avifImage,
    rgb: *mut avifRGBImage,
    state: *mut avifReformatState,
) -> avifResult {
    let kr: f32 = (*state).yuv.kr;
    let kg: f32 = (*state).yuv.kg;
    let kb: f32 = (*state).yuv.kb;
    let rgbPixelBytes: u32 = (*state).rgb.pixelBytes;
    let mut unormFloatTableY: *mut f32 = core::ptr::null_mut();
    let mut unormFloatTableUV: *mut f32 = core::ptr::null_mut();
    if avifCreateYUVToRGBLookUpTables(
        &mut unormFloatTableY,
        &mut unormFloatTableUV,
        (*image).depth,
        state,
    ) == 0
    {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    let yuvMaxChannel: u16 = (*state).yuv.maxChannel as u16;
    let rgbMaxChannelF: f32 = (*state).rgb.maxChannelF;
    let mut j: usize = 0;
    while j < (*image).height as usize {
        let uvJ: usize = j >> (*state).yuv.formatInfo.chromaShiftY;
        let ptrY: *const u16 = (*(*image)
            .yuvPlanes
            .as_ptr()
            .offset(AVIF_CHAN_Y as i32 as isize))
        .add(
            j.wrapping_mul(
                *(*image)
                    .yuvRowBytes
                    .as_ptr()
                    .offset(AVIF_CHAN_Y as i32 as isize) as usize,
            ),
        ) as *mut u16;
        let ptrU: *const u16 = (*(*image)
            .yuvPlanes
            .as_ptr()
            .offset(AVIF_CHAN_U as i32 as isize))
        .add(
            uvJ.wrapping_mul(
                *(*image)
                    .yuvRowBytes
                    .as_ptr()
                    .offset(AVIF_CHAN_U as i32 as isize) as usize,
            ),
        ) as *mut u16;
        let ptrV: *const u16 = (*(*image)
            .yuvPlanes
            .as_ptr()
            .offset(AVIF_CHAN_V as i32 as isize))
        .add(
            uvJ.wrapping_mul(
                *(*image)
                    .yuvRowBytes
                    .as_ptr()
                    .offset(AVIF_CHAN_V as i32 as isize) as usize,
            ),
        ) as *mut u16;
        let mut ptrR: *mut u8 = (*rgb).pixels.add(
            ((*state).rgb.offsetBytesR as usize)
                .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)),
        );
        let mut ptrG: *mut u8 = (*rgb).pixels.add(
            ((*state).rgb.offsetBytesG as usize)
                .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)),
        );
        let mut ptrB: *mut u8 = (*rgb).pixels.add(
            ((*state).rgb.offsetBytesB as usize)
                .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)),
        );
        let mut i: usize = 0;
        while i < (*image).width as usize {
            let uvI: usize = i >> (*state).yuv.formatInfo.chromaShiftX;
            let unormY: u16 = (if (*ptrY.add(i) as i32) < yuvMaxChannel as i32 {
                *ptrY.add(i) as i32
            } else {
                yuvMaxChannel as i32
            }) as u16;
            let unormU: u16 = (if (*ptrU.add(uvI) as i32) < yuvMaxChannel as i32 {
                *ptrU.add(uvI) as i32
            } else {
                yuvMaxChannel as i32
            }) as u16;
            let unormV: u16 = (if (*ptrV.add(uvI) as i32) < yuvMaxChannel as i32 {
                *ptrV.add(uvI) as i32
            } else {
                yuvMaxChannel as i32
            }) as u16;
            let Y: f32 = *unormFloatTableY.offset(unormY as isize);
            let Cb: f32 = *unormFloatTableUV.offset(unormU as isize);
            let Cr: f32 = *unormFloatTableUV.offset(unormV as isize);
            let R: f32 = Y + 2.0 * (1.0 - kr) * Cr;
            let B: f32 = Y + 2.0 * (1.0 - kb) * Cb;
            let G: f32 = Y - 2.0 * (kr * (1.0 - kr) * Cr + kb * (1.0 - kb) * Cb) / kg;
            let Rc: f32 = if R < 0.0f32 {
                0.0f32
            } else if 1.0f32 < R {
                1.0f32
            } else {
                R
            };
            let Gc: f32 = if G < 0.0f32 {
                0.0f32
            } else if 1.0f32 < G {
                1.0f32
            } else {
                G
            };
            let Bc: f32 = if B < 0.0f32 {
                0.0f32
            } else if 1.0f32 < B {
                1.0f32
            } else {
                B
            };
            avifStoreRGB8Pixel(
                (*rgb).format,
                (0.5f32 + Rc * rgbMaxChannelF) as u8,
                (0.5f32 + Gc * rgbMaxChannelF) as u8,
                (0.5f32 + Bc * rgbMaxChannelF) as u8,
                ptrR,
                ptrG,
                ptrB,
            );
            ptrR = ptrR.offset(rgbPixelBytes as isize);
            ptrG = ptrG.offset(rgbPixelBytes as isize);
            ptrB = ptrB.offset(rgbPixelBytes as isize);
            i = i.wrapping_add(1);
        }
        j = j.wrapping_add(1);
    }
    avifFreeYUVToRGBLookUpTables(&mut unormFloatTableY, &mut unormFloatTableUV);
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifImageYUV16ToRGB8Mono(
    image: *const avifImage,
    rgb: *mut avifRGBImage,
    state: *mut avifReformatState,
) -> avifResult {
    let kr: f32 = (*state).yuv.kr;
    let kg: f32 = (*state).yuv.kg;
    let kb: f32 = (*state).yuv.kb;
    let rgbPixelBytes: u32 = (*state).rgb.pixelBytes;
    let mut unormFloatTableY: *mut f32 = core::ptr::null_mut();
    if avifCreateYUVToRGBLookUpTables(
        &mut unormFloatTableY,
        core::ptr::null_mut(),
        (*image).depth,
        state,
    ) == 0
    {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    let yuvMaxChannel: u16 = (*state).yuv.maxChannel as u16;
    let rgbMaxChannelF: f32 = (*state).rgb.maxChannelF;
    let mut j: usize = 0;
    while j < (*image).height as usize {
        let ptrY: *const u16 = (*(*image)
            .yuvPlanes
            .as_ptr()
            .offset(AVIF_CHAN_Y as i32 as isize))
        .add(
            j.wrapping_mul(
                *(*image)
                    .yuvRowBytes
                    .as_ptr()
                    .offset(AVIF_CHAN_Y as i32 as isize) as usize,
            ),
        ) as *mut u16;
        let mut ptrR: *mut u8 = (*rgb).pixels.add(
            ((*state).rgb.offsetBytesR as usize)
                .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)),
        );
        let mut ptrG: *mut u8 = (*rgb).pixels.add(
            ((*state).rgb.offsetBytesG as usize)
                .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)),
        );
        let mut ptrB: *mut u8 = (*rgb).pixels.add(
            ((*state).rgb.offsetBytesB as usize)
                .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)),
        );
        let mut i: usize = 0;
        while i < (*image).width as usize {
            let unormY: u16 = (if (*ptrY.add(i) as i32) < yuvMaxChannel as i32 {
                *ptrY.add(i) as i32
            } else {
                yuvMaxChannel as i32
            }) as u16;
            let Y: f32 = *unormFloatTableY.offset(unormY as isize);
            let Cb: f32 = 0.0f32;
            let Cr: f32 = 0.0f32;
            let R: f32 = Y + 2.0 * (1.0 - kr) * Cr;
            let B: f32 = Y + 2.0 * (1.0 - kb) * Cb;
            let G: f32 = Y - 2.0 * (kr * (1.0 - kr) * Cr + kb * (1.0 - kb) * Cb) / kg;
            let Rc: f32 = if R < 0.0f32 {
                0.0f32
            } else if 1.0f32 < R {
                1.0f32
            } else {
                R
            };
            let Gc: f32 = if G < 0.0f32 {
                0.0f32
            } else if 1.0f32 < G {
                1.0f32
            } else {
                G
            };
            let Bc: f32 = if B < 0.0f32 {
                0.0f32
            } else if 1.0f32 < B {
                1.0f32
            } else {
                B
            };
            avifStoreRGB8Pixel(
                (*rgb).format,
                (0.5f32 + Rc * rgbMaxChannelF) as u8,
                (0.5f32 + Gc * rgbMaxChannelF) as u8,
                (0.5f32 + Bc * rgbMaxChannelF) as u8,
                ptrR,
                ptrG,
                ptrB,
            );
            ptrR = ptrR.offset(rgbPixelBytes as isize);
            ptrG = ptrG.offset(rgbPixelBytes as isize);
            ptrB = ptrB.offset(rgbPixelBytes as isize);
            i = i.wrapping_add(1);
        }
        j = j.wrapping_add(1);
    }
    avifFreeYUVToRGBLookUpTables(&mut unormFloatTableY, core::ptr::null_mut());
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifImageYUV8ToRGB16Color(
    image: *const avifImage,
    rgb: *mut avifRGBImage,
    state: *mut avifReformatState,
) -> avifResult {
    let kr: f32 = (*state).yuv.kr;
    let kg: f32 = (*state).yuv.kg;
    let kb: f32 = (*state).yuv.kb;
    let rgbPixelBytes: u32 = (*state).rgb.pixelBytes;
    let mut unormFloatTableY: *mut f32 = core::ptr::null_mut();
    let mut unormFloatTableUV: *mut f32 = core::ptr::null_mut();
    if avifCreateYUVToRGBLookUpTables(
        &mut unormFloatTableY,
        &mut unormFloatTableUV,
        (*image).depth,
        state,
    ) == 0
    {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    let rgbMaxChannelF: f32 = (*state).rgb.maxChannelF;
    let mut j: usize = 0;
    while j < (*image).height as usize {
        let uvJ: usize = j >> (*state).yuv.formatInfo.chromaShiftY;
        let ptrY: *const u8 = (*(*image)
            .yuvPlanes
            .as_ptr()
            .offset(AVIF_CHAN_Y as i32 as isize))
        .add(
            j.wrapping_mul(
                *(*image)
                    .yuvRowBytes
                    .as_ptr()
                    .offset(AVIF_CHAN_Y as i32 as isize) as usize,
            ),
        );
        let ptrU: *const u8 = (*(*image)
            .yuvPlanes
            .as_ptr()
            .offset(AVIF_CHAN_U as i32 as isize))
        .add(
            uvJ.wrapping_mul(
                *(*image)
                    .yuvRowBytes
                    .as_ptr()
                    .offset(AVIF_CHAN_U as i32 as isize) as usize,
            ),
        );
        let ptrV: *const u8 = (*(*image)
            .yuvPlanes
            .as_ptr()
            .offset(AVIF_CHAN_V as i32 as isize))
        .add(
            uvJ.wrapping_mul(
                *(*image)
                    .yuvRowBytes
                    .as_ptr()
                    .offset(AVIF_CHAN_V as i32 as isize) as usize,
            ),
        );
        let mut ptrR: *mut u8 = (*rgb).pixels.add(
            ((*state).rgb.offsetBytesR as usize)
                .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)),
        );
        let mut ptrG: *mut u8 = (*rgb).pixels.add(
            ((*state).rgb.offsetBytesG as usize)
                .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)),
        );
        let mut ptrB: *mut u8 = (*rgb).pixels.add(
            ((*state).rgb.offsetBytesB as usize)
                .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)),
        );
        let mut i: usize = 0;
        while i < (*image).width as usize {
            let uvI: usize = i >> (*state).yuv.formatInfo.chromaShiftX;
            let Y: f32 = *unormFloatTableY.offset(*ptrY.add(i) as isize);
            let Cb: f32 = *unormFloatTableUV.offset(*ptrU.add(uvI) as isize);
            let Cr: f32 = *unormFloatTableUV.offset(*ptrV.add(uvI) as isize);
            let R: f32 = Y + 2.0 * (1.0 - kr) * Cr;
            let B: f32 = Y + 2.0 * (1.0 - kb) * Cb;
            let G: f32 = Y - 2.0 * (kr * (1.0 - kr) * Cr + kb * (1.0 - kb) * Cb) / kg;
            let Rc: f32 = if R < 0.0f32 {
                0.0f32
            } else if 1.0f32 < R {
                1.0f32
            } else {
                R
            };
            let Gc: f32 = if G < 0.0f32 {
                0.0f32
            } else if 1.0f32 < G {
                1.0f32
            } else {
                G
            };
            let Bc: f32 = if B < 0.0f32 {
                0.0f32
            } else if 1.0f32 < B {
                1.0f32
            } else {
                B
            };
            *(ptrR as *mut u16) = (0.5f32 + Rc * rgbMaxChannelF) as u16;
            *(ptrG as *mut u16) = (0.5f32 + Gc * rgbMaxChannelF) as u16;
            *(ptrB as *mut u16) = (0.5f32 + Bc * rgbMaxChannelF) as u16;
            ptrR = ptrR.offset(rgbPixelBytes as isize);
            ptrG = ptrG.offset(rgbPixelBytes as isize);
            ptrB = ptrB.offset(rgbPixelBytes as isize);
            i = i.wrapping_add(1);
        }
        j = j.wrapping_add(1);
    }
    avifFreeYUVToRGBLookUpTables(&mut unormFloatTableY, &mut unormFloatTableUV);
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifImageYUV8ToRGB16Mono(
    image: *const avifImage,
    rgb: *mut avifRGBImage,
    state: *mut avifReformatState,
) -> avifResult {
    let kr: f32 = (*state).yuv.kr;
    let kg: f32 = (*state).yuv.kg;
    let kb: f32 = (*state).yuv.kb;
    let rgbPixelBytes: u32 = (*state).rgb.pixelBytes;
    let mut unormFloatTableY: *mut f32 = core::ptr::null_mut();
    if avifCreateYUVToRGBLookUpTables(
        &mut unormFloatTableY,
        core::ptr::null_mut(),
        (*image).depth,
        state,
    ) == 0
    {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    let rgbMaxChannelF: f32 = (*state).rgb.maxChannelF;
    let mut j: usize = 0;
    while j < (*image).height as usize {
        let ptrY: *const u8 = (*(*image)
            .yuvPlanes
            .as_ptr()
            .offset(AVIF_CHAN_Y as i32 as isize))
        .add(
            j.wrapping_mul(
                *(*image)
                    .yuvRowBytes
                    .as_ptr()
                    .offset(AVIF_CHAN_Y as i32 as isize) as usize,
            ),
        );
        let mut ptrR: *mut u8 = (*rgb).pixels.add(
            ((*state).rgb.offsetBytesR as usize)
                .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)),
        );
        let mut ptrG: *mut u8 = (*rgb).pixels.add(
            ((*state).rgb.offsetBytesG as usize)
                .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)),
        );
        let mut ptrB: *mut u8 = (*rgb).pixels.add(
            ((*state).rgb.offsetBytesB as usize)
                .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)),
        );
        let mut i: usize = 0;
        while i < (*image).width as usize {
            let Y: f32 = *unormFloatTableY.offset(*ptrY.add(i) as isize);
            let Cb: f32 = 0.0f32;
            let Cr: f32 = 0.0f32;
            let R: f32 = Y + 2.0 * (1.0 - kr) * Cr;
            let B: f32 = Y + 2.0 * (1.0 - kb) * Cb;
            let G: f32 = Y - 2.0 * (kr * (1.0 - kr) * Cr + kb * (1.0 - kb) * Cb) / kg;
            let Rc: f32 = if R < 0.0f32 {
                0.0f32
            } else if 1.0f32 < R {
                1.0f32
            } else {
                R
            };
            let Gc: f32 = if G < 0.0f32 {
                0.0f32
            } else if 1.0f32 < G {
                1.0f32
            } else {
                G
            };
            let Bc: f32 = if B < 0.0f32 {
                0.0f32
            } else if 1.0f32 < B {
                1.0f32
            } else {
                B
            };
            *(ptrR as *mut u16) = (0.5f32 + Rc * rgbMaxChannelF) as u16;
            *(ptrG as *mut u16) = (0.5f32 + Gc * rgbMaxChannelF) as u16;
            *(ptrB as *mut u16) = (0.5f32 + Bc * rgbMaxChannelF) as u16;
            ptrR = ptrR.offset(rgbPixelBytes as isize);
            ptrG = ptrG.offset(rgbPixelBytes as isize);
            ptrB = ptrB.offset(rgbPixelBytes as isize);
            i = i.wrapping_add(1);
        }
        j = j.wrapping_add(1);
    }
    avifFreeYUVToRGBLookUpTables(&mut unormFloatTableY, core::ptr::null_mut());
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifImageIdentity8ToRGB8ColorFullRange(
    image: *const avifImage,
    rgb: *mut avifRGBImage,
    state: *mut avifReformatState,
) -> avifResult {
    let rgbPixelBytes: u32 = (*state).rgb.pixelBytes;
    let mut j: usize = 0;
    while j < (*image).height as usize {
        let ptrY: *const u8 = (*(*image)
            .yuvPlanes
            .as_ptr()
            .offset(AVIF_CHAN_Y as i32 as isize))
        .add(
            j.wrapping_mul(
                *(*image)
                    .yuvRowBytes
                    .as_ptr()
                    .offset(AVIF_CHAN_Y as i32 as isize) as usize,
            ),
        );
        let ptrU: *const u8 = (*(*image)
            .yuvPlanes
            .as_ptr()
            .offset(AVIF_CHAN_U as i32 as isize))
        .add(
            j.wrapping_mul(
                *(*image)
                    .yuvRowBytes
                    .as_ptr()
                    .offset(AVIF_CHAN_U as i32 as isize) as usize,
            ),
        );
        let ptrV: *const u8 = (*(*image)
            .yuvPlanes
            .as_ptr()
            .offset(AVIF_CHAN_V as i32 as isize))
        .add(
            j.wrapping_mul(
                *(*image)
                    .yuvRowBytes
                    .as_ptr()
                    .offset(AVIF_CHAN_V as i32 as isize) as usize,
            ),
        );
        let mut ptrR: *mut u8 = (*rgb).pixels.add(
            ((*state).rgb.offsetBytesR as usize)
                .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)),
        );
        let mut ptrG: *mut u8 = (*rgb).pixels.add(
            ((*state).rgb.offsetBytesG as usize)
                .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)),
        );
        let mut ptrB: *mut u8 = (*rgb).pixels.add(
            ((*state).rgb.offsetBytesB as usize)
                .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)),
        );
        if (*rgb).format == AVIF_RGB_FORMAT_RGB_565 {
            let mut i: usize = 0;
            while i < (*image).width as usize {
                *(ptrR as *mut u16) = (*ptrU.add(i) as i32 >> 3
                    | (*ptrY.add(i) as i32 >> 2) << 5
                    | (*ptrV.add(i) as i32 >> 3) << 11)
                    as u16;
                ptrR = ptrR.offset(rgbPixelBytes as isize);
                i = i.wrapping_add(1);
            }
        } else {
            let mut i_0: usize = 0;
            while i_0 < (*image).width as usize {
                *ptrR = *ptrV.add(i_0);
                *ptrG = *ptrY.add(i_0);
                *ptrB = *ptrU.add(i_0);
                ptrR = ptrR.offset(rgbPixelBytes as isize);
                ptrG = ptrG.offset(rgbPixelBytes as isize);
                ptrB = ptrB.offset(rgbPixelBytes as isize);
                i_0 = i_0.wrapping_add(1);
            }
        }
        j = j.wrapping_add(1);
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifImageYUV8ToRGB8Color(
    image: *const avifImage,
    rgb: *mut avifRGBImage,
    state: *mut avifReformatState,
) -> avifResult {
    let kr: f32 = (*state).yuv.kr;
    let kg: f32 = (*state).yuv.kg;
    let kb: f32 = (*state).yuv.kb;
    let rgbPixelBytes: u32 = (*state).rgb.pixelBytes;
    let mut unormFloatTableY: *mut f32 = core::ptr::null_mut();
    let mut unormFloatTableUV: *mut f32 = core::ptr::null_mut();
    if avifCreateYUVToRGBLookUpTables(
        &mut unormFloatTableY,
        &mut unormFloatTableUV,
        (*image).depth,
        state,
    ) == 0
    {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    let rgbMaxChannelF: f32 = (*state).rgb.maxChannelF;
    let mut j: usize = 0;
    while j < (*image).height as usize {
        let uvJ: usize = j >> (*state).yuv.formatInfo.chromaShiftY;
        let ptrY: *const u8 = (*(*image)
            .yuvPlanes
            .as_ptr()
            .offset(AVIF_CHAN_Y as i32 as isize))
        .add(
            j.wrapping_mul(
                *(*image)
                    .yuvRowBytes
                    .as_ptr()
                    .offset(AVIF_CHAN_Y as i32 as isize) as usize,
            ),
        );
        let ptrU: *const u8 = (*(*image)
            .yuvPlanes
            .as_ptr()
            .offset(AVIF_CHAN_U as i32 as isize))
        .add(
            uvJ.wrapping_mul(
                *(*image)
                    .yuvRowBytes
                    .as_ptr()
                    .offset(AVIF_CHAN_U as i32 as isize) as usize,
            ),
        );
        let ptrV: *const u8 = (*(*image)
            .yuvPlanes
            .as_ptr()
            .offset(AVIF_CHAN_V as i32 as isize))
        .add(
            uvJ.wrapping_mul(
                *(*image)
                    .yuvRowBytes
                    .as_ptr()
                    .offset(AVIF_CHAN_V as i32 as isize) as usize,
            ),
        );
        let mut ptrR: *mut u8 = (*rgb).pixels.add(
            ((*state).rgb.offsetBytesR as usize)
                .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)),
        );
        let mut ptrG: *mut u8 = (*rgb).pixels.add(
            ((*state).rgb.offsetBytesG as usize)
                .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)),
        );
        let mut ptrB: *mut u8 = (*rgb).pixels.add(
            ((*state).rgb.offsetBytesB as usize)
                .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)),
        );
        let mut i: usize = 0;
        while i < (*image).width as usize {
            let uvI: usize = i >> (*state).yuv.formatInfo.chromaShiftX;
            let Y: f32 = *unormFloatTableY.offset(*ptrY.add(i) as isize);
            let Cb: f32 = *unormFloatTableUV.offset(*ptrU.add(uvI) as isize);
            let Cr: f32 = *unormFloatTableUV.offset(*ptrV.add(uvI) as isize);
            let R: f32 = Y + 2.0 * (1.0 - kr) * Cr;
            let B: f32 = Y + 2.0 * (1.0 - kb) * Cb;
            let G: f32 = Y - 2.0 * (kr * (1.0 - kr) * Cr + kb * (1.0 - kb) * Cb) / kg;
            let Rc: f32 = if R < 0.0f32 {
                0.0f32
            } else if 1.0f32 < R {
                1.0f32
            } else {
                R
            };
            let Gc: f32 = if G < 0.0f32 {
                0.0f32
            } else if 1.0f32 < G {
                1.0f32
            } else {
                G
            };
            let Bc: f32 = if B < 0.0f32 {
                0.0f32
            } else if 1.0f32 < B {
                1.0f32
            } else {
                B
            };
            avifStoreRGB8Pixel(
                (*rgb).format,
                (0.5f32 + Rc * rgbMaxChannelF) as u8,
                (0.5f32 + Gc * rgbMaxChannelF) as u8,
                (0.5f32 + Bc * rgbMaxChannelF) as u8,
                ptrR,
                ptrG,
                ptrB,
            );
            ptrR = ptrR.offset(rgbPixelBytes as isize);
            ptrG = ptrG.offset(rgbPixelBytes as isize);
            ptrB = ptrB.offset(rgbPixelBytes as isize);
            i = i.wrapping_add(1);
        }
        j = j.wrapping_add(1);
    }
    avifFreeYUVToRGBLookUpTables(&mut unormFloatTableY, &mut unormFloatTableUV);
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifImageYUV8ToRGB8Mono(
    image: *const avifImage,
    rgb: *mut avifRGBImage,
    state: *mut avifReformatState,
) -> avifResult {
    let kr: f32 = (*state).yuv.kr;
    let kg: f32 = (*state).yuv.kg;
    let kb: f32 = (*state).yuv.kb;
    let rgbPixelBytes: u32 = (*state).rgb.pixelBytes;
    let mut unormFloatTableY: *mut f32 = core::ptr::null_mut();
    if avifCreateYUVToRGBLookUpTables(
        &mut unormFloatTableY,
        core::ptr::null_mut(),
        (*image).depth,
        state,
    ) == 0
    {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    let rgbMaxChannelF: f32 = (*state).rgb.maxChannelF;
    let mut j: usize = 0;
    while j < (*image).height as usize {
        let ptrY: *const u8 = (*(*image)
            .yuvPlanes
            .as_ptr()
            .offset(AVIF_CHAN_Y as i32 as isize))
        .add(
            j.wrapping_mul(
                *(*image)
                    .yuvRowBytes
                    .as_ptr()
                    .offset(AVIF_CHAN_Y as i32 as isize) as usize,
            ),
        );
        let mut ptrR: *mut u8 = (*rgb).pixels.add(
            ((*state).rgb.offsetBytesR as usize)
                .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)),
        );
        let mut ptrG: *mut u8 = (*rgb).pixels.add(
            ((*state).rgb.offsetBytesG as usize)
                .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)),
        );
        let mut ptrB: *mut u8 = (*rgb).pixels.add(
            ((*state).rgb.offsetBytesB as usize)
                .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)),
        );
        let mut i: usize = 0;
        while i < (*image).width as usize {
            let Y: f32 = *unormFloatTableY.offset(*ptrY.add(i) as isize);
            let Cb: f32 = 0.0f32;
            let Cr: f32 = 0.0f32;
            let R: f32 = Y + 2.0 * (1.0 - kr) * Cr;
            let B: f32 = Y + 2.0 * (1.0 - kb) * Cb;
            let G: f32 = Y - 2.0 * (kr * (1.0 - kr) * Cr + kb * (1.0 - kb) * Cb) / kg;
            let Rc: f32 = if R < 0.0f32 {
                0.0f32
            } else if 1.0f32 < R {
                1.0f32
            } else {
                R
            };
            let Gc: f32 = if G < 0.0f32 {
                0.0f32
            } else if 1.0f32 < G {
                1.0f32
            } else {
                G
            };
            let Bc: f32 = if B < 0.0f32 {
                0.0f32
            } else if 1.0f32 < B {
                1.0f32
            } else {
                B
            };
            avifStoreRGB8Pixel(
                (*rgb).format,
                (0.5f32 + Rc * rgbMaxChannelF) as u8,
                (0.5f32 + Gc * rgbMaxChannelF) as u8,
                (0.5f32 + Bc * rgbMaxChannelF) as u8,
                ptrR,
                ptrG,
                ptrB,
            );
            ptrR = ptrR.offset(rgbPixelBytes as isize);
            ptrG = ptrG.offset(rgbPixelBytes as isize);
            ptrB = ptrB.offset(rgbPixelBytes as isize);
            i = i.wrapping_add(1);
        }
        j = j.wrapping_add(1);
    }
    avifFreeYUVToRGBLookUpTables(&mut unormFloatTableY, core::ptr::null_mut());
    AVIF_RESULT_OK
}
pub const F16_MULTIPLIER: f32 = 1.9259299444e-34f32;
unsafe extern "C" fn avifRGBImageToF16(rgb: *mut avifRGBImage) -> avifResult {
    let mut libyuvResult: avifResult = AVIF_RESULT_NOT_IMPLEMENTED;
    if (*rgb).avoidLibYUV == 0 {
        libyuvResult = avifRGBImageToF16LibYUV(rgb);
    }
    if libyuvResult != AVIF_RESULT_NOT_IMPLEMENTED {
        return libyuvResult;
    }
    let channelCount: usize = avifRGBFormatChannelCount((*rgb).format) as usize;
    let scale: f32 = 1.0f32 / (((1) << (*rgb).depth) - 1) as f32;
    let multiplier: f32 = F16_MULTIPLIER * scale;
    let mut pixelRowBase: *mut u16 = (*rgb).pixels as *mut u16;
    let stride: u32 = (*rgb).rowBytes >> 1;
    let mut j: usize = 0;
    while j < (*rgb).height as usize {
        let mut pixel: *mut u16 = pixelRowBase;
        let mut i: usize = 0;
        while i < ((*rgb).width as usize).wrapping_mul(channelCount) {
            let mut f16: avifF16 = avifF16 { f: 0. };
            f16.f = *pixel as i32 as f32 * multiplier;
            *pixel = (f16.u32_0 >> 13) as u16;
            i = i.wrapping_add(1);
            pixel = pixel.add(1);
        }
        pixelRowBase = pixelRowBase.offset(stride as isize);
        j = j.wrapping_add(1);
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifImageYUVToRGBImpl(
    image: *const avifImage,
    rgb: *mut avifRGBImage,
    state: *mut avifReformatState,
    mut alphaMultiplyMode: avifAlphaMultiplyMode,
) -> avifResult {
    let mut convertedWithLibYUV: avifBool = AVIF_FALSE;
    let reformatAlpha: avifBool = (avifRGBFormatHasAlpha((*rgb).format) != 0
        && ((*rgb).ignoreAlpha == 0 || alphaMultiplyMode != AVIF_ALPHA_MULTIPLY_MODE_NO_OP))
        as i32;
    let mut alphaReformattedWithLibYUV: avifBool = AVIF_FALSE;
    if (*rgb).avoidLibYUV == 0
        && (alphaMultiplyMode == AVIF_ALPHA_MULTIPLY_MODE_NO_OP
            || avifRGBFormatHasAlpha((*rgb).format) != 0)
    {
        let libyuvResult: avifResult =
            avifImageYUVToRGBLibYUV(image, rgb, reformatAlpha, &mut alphaReformattedWithLibYUV);
        if libyuvResult == AVIF_RESULT_OK {
            convertedWithLibYUV = AVIF_TRUE;
        } else if libyuvResult != AVIF_RESULT_NOT_IMPLEMENTED {
            return libyuvResult;
        }
    }
    if reformatAlpha != 0 && alphaReformattedWithLibYUV == 0 {
        let mut params: avifAlphaParams = avifAlphaParams {
            width: 0,
            height: 0,
            srcDepth: 0,
            srcPlane: core::ptr::null(),
            srcRowBytes: 0,
            srcOffsetBytes: 0,
            srcPixelBytes: 0,
            dstDepth: 0,
            dstPlane: core::ptr::null_mut(),
            dstRowBytes: 0,
            dstOffsetBytes: 0,
            dstPixelBytes: 0,
        };
        params.width = (*rgb).width;
        params.height = (*rgb).height;
        params.dstDepth = (*rgb).depth;
        params.dstPlane = (*rgb).pixels;
        params.dstRowBytes = (*rgb).rowBytes;
        params.dstOffsetBytes = (*state).rgb.offsetBytesA;
        params.dstPixelBytes = (*state).rgb.pixelBytes;
        if !(*image).alphaPlane.is_null() && (*image).alphaRowBytes != 0 {
            params.srcDepth = (*image).depth;
            params.srcPlane = (*image).alphaPlane;
            params.srcRowBytes = (*image).alphaRowBytes;
            params.srcOffsetBytes = 0;
            params.srcPixelBytes = (*state).yuv.channelBytes;
            avifReformatAlpha(&params);
        } else {
            avifFillAlpha(&params);
        }
    }
    if convertedWithLibYUV == 0 {
        let mut convertResult: avifResult = AVIF_RESULT_NOT_IMPLEMENTED;
        let hasColor: avifBool = ((*image).yuvRowBytes[AVIF_CHAN_U as i32 as usize] != 0
            && (*image).yuvRowBytes[AVIF_CHAN_V as i32 as usize] != 0
            && (*image).yuvFormat != AVIF_PIXEL_FORMAT_YUV400)
            as i32;
        if avifRGBFormatIsGray((*rgb).format) == 0
            && (hasColor == 0
                || (*image).yuvFormat == AVIF_PIXEL_FORMAT_YUV444
                || ((*rgb).chromaUpsampling == AVIF_CHROMA_UPSAMPLING_FASTEST
                    || (*rgb).chromaUpsampling == AVIF_CHROMA_UPSAMPLING_NEAREST))
            && (alphaMultiplyMode == AVIF_ALPHA_MULTIPLY_MODE_NO_OP
                || avifRGBFormatHasAlpha((*rgb).format) != 0)
        {
            if (*state).yuv.mode == AVIF_REFORMAT_MODE_IDENTITY {
                if (*image).depth == 8
                    && (*rgb).depth == 8
                    && (*image).yuvFormat == AVIF_PIXEL_FORMAT_YUV444
                    && (*image).yuvRange == AVIF_RANGE_FULL
                {
                    convertResult = avifImageIdentity8ToRGB8ColorFullRange(image, rgb, state);
                }
            } else if (*state).yuv.mode == AVIF_REFORMAT_MODE_YUV_COEFFICIENTS {
                if (*image).depth > 8 {
                    if (*rgb).depth > 8 {
                        if hasColor != 0 {
                            convertResult = avifImageYUV16ToRGB16Color(image, rgb, state);
                        } else {
                            convertResult = avifImageYUV16ToRGB16Mono(image, rgb, state);
                        }
                    } else if hasColor != 0 {
                        convertResult = avifImageYUV16ToRGB8Color(image, rgb, state);
                    } else {
                        convertResult = avifImageYUV16ToRGB8Mono(image, rgb, state);
                    }
                } else if (*rgb).depth > 8 {
                    if hasColor != 0 {
                        convertResult = avifImageYUV8ToRGB16Color(image, rgb, state);
                    } else {
                        convertResult = avifImageYUV8ToRGB16Mono(image, rgb, state);
                    }
                } else if hasColor != 0 {
                    convertResult = avifImageYUV8ToRGB8Color(image, rgb, state);
                } else {
                    convertResult = avifImageYUV8ToRGB8Mono(image, rgb, state);
                }
            }
        }
        if convertResult == AVIF_RESULT_NOT_IMPLEMENTED {
            convertResult = avifImageYUVAnyToRGBAnySlow(image, rgb, state, alphaMultiplyMode);
            alphaMultiplyMode = AVIF_ALPHA_MULTIPLY_MODE_NO_OP;
        }
        if convertResult != AVIF_RESULT_OK {
            return convertResult;
        }
    }
    if alphaMultiplyMode == AVIF_ALPHA_MULTIPLY_MODE_MULTIPLY {
        let result: avifResult = avifRGBImagePremultiplyAlpha(rgb);
        if result != AVIF_RESULT_OK {
            return result;
        }
    } else if alphaMultiplyMode == AVIF_ALPHA_MULTIPLY_MODE_UNMULTIPLY {
        let result_0: avifResult = avifRGBImageUnpremultiplyAlpha(rgb);
        if result_0 != AVIF_RESULT_OK {
            return result_0;
        }
    }
    if (*rgb).isFloat != 0 {
        return avifRGBImageToF16(rgb);
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifImageYUVToRGBThreadWorker(
    arg: *mut core::ffi::c_void,
) -> *mut core::ffi::c_void {
    let data: *mut YUVToRGBThreadData = arg as *mut YUVToRGBThreadData;
    (*data).result = avifImageYUVToRGBImpl(
        &(*data).image,
        &mut (*data).rgb,
        (*data).state,
        (*data).alphaMultiplyMode,
    );
    core::ptr::null_mut()
}
unsafe extern "C" fn avifCreateYUVToRGBThread(tdata: *mut YUVToRGBThreadData) -> avifBool {
    (pthread_create(
        &mut (*tdata).thread,
        core::ptr::null(),
        Some(
            avifImageYUVToRGBThreadWorker
                as unsafe extern "C" fn(*mut core::ffi::c_void) -> *mut core::ffi::c_void,
        ),
        tdata as *mut core::ffi::c_void,
    ) == 0) as i32
}
unsafe extern "C" fn avifJoinYUVToRGBThread(tdata: *mut YUVToRGBThreadData) -> avifBool {
    (pthread_join((*tdata).thread, core::ptr::null_mut()) == 0) as i32
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageYUVToRGB")]
pub unsafe extern "C" fn avifImageYUVToRGB(
    image: *const avifImage,
    rgb: *mut avifRGBImage,
) -> avifResult {
    if (*image).yuvPlanes[AVIF_CHAN_Y as i32 as usize].is_null() || (*rgb).maxThreads < 0 {
        return AVIF_RESULT_REFORMAT_FAILED;
    }
    let mut state: avifReformatState = avifReformatState {
        rgb: avifRGBColorSpaceInfo {
            channelBytes: 0,
            pixelBytes: 0,
            offsetBytesR: 0,
            offsetBytesG: 0,
            offsetBytesB: 0,
            offsetBytesA: 0,
            offsetBytesGray: 0,
            maxChannel: 0,
            maxChannelF: 0.,
        },
        yuv: avifYUVColorSpaceInfo {
            kr: 0.,
            kg: 0.,
            kb: 0.,
            channelBytes: 0,
            depth: 0,
            range: AVIF_RANGE_LIMITED,
            maxChannel: 0,
            biasY: 0.,
            biasUV: 0.,
            rangeY: 0.,
            rangeUV: 0.,
            formatInfo: avifPixelFormatInfo {
                monochrome: 0,
                chromaShiftX: 0,
                chromaShiftY: 0,
            },
            mode: AVIF_REFORMAT_MODE_YUV_COEFFICIENTS,
        },
    };
    if avifPrepareReformatState(image, rgb, &mut state) == 0 {
        return AVIF_RESULT_REFORMAT_FAILED;
    }
    let mut alphaMultiplyMode: avifAlphaMultiplyMode = AVIF_ALPHA_MULTIPLY_MODE_NO_OP;
    if !(*image).alphaPlane.is_null() {
        if avifRGBFormatHasAlpha((*rgb).format) == 0 || (*rgb).ignoreAlpha != 0 {
            if (*image).alphaPremultiplied == 0 {
                alphaMultiplyMode = AVIF_ALPHA_MULTIPLY_MODE_MULTIPLY;
            }
        } else if (*image).alphaPremultiplied == 0 && (*rgb).alphaPremultiplied != 0 {
            alphaMultiplyMode = AVIF_ALPHA_MULTIPLY_MODE_MULTIPLY;
        } else if (*image).alphaPremultiplied != 0 && (*rgb).alphaPremultiplied == 0 {
            alphaMultiplyMode = AVIF_ALPHA_MULTIPLY_MODE_UNMULTIPLY;
        }
    }
    let mut jobs: u32 = (if (*rgb).maxThreads < 1 {
        1
    } else if (8) < (*rgb).maxThreads {
        8
    } else {
        (*rgb).maxThreads
    }) as u32;
    if (*image).yuvFormat == AVIF_PIXEL_FORMAT_YUV420
        && ((*rgb).chromaUpsampling == AVIF_CHROMA_UPSAMPLING_AUTOMATIC
            || (*rgb).chromaUpsampling == AVIF_CHROMA_UPSAMPLING_BEST_QUALITY
            || (*rgb).chromaUpsampling == AVIF_CHROMA_UPSAMPLING_BILINEAR)
    {
        jobs = 1;
    }
    if jobs == 1 || (*image).height.wrapping_div(2) < jobs {
        return avifImageYUVToRGBImpl(image, rgb, &mut state, alphaMultiplyMode);
    }
    let byteCount: usize = (size_of::<YUVToRGBThreadData>()).wrapping_mul(jobs as usize);
    let threadData: *mut YUVToRGBThreadData = avifAlloc(byteCount) as *mut YUVToRGBThreadData;
    if threadData.is_null() {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    memset(threadData as *mut core::ffi::c_void, 0, byteCount);
    let mut rowsPerJob: u32 = (*image).height.wrapping_div(jobs);
    if rowsPerJob.wrapping_rem(2) != 0 {
        rowsPerJob = rowsPerJob.wrapping_add(1);
        jobs = (*image)
            .height
            .wrapping_add(rowsPerJob)
            .wrapping_sub(1)
            .wrapping_div(rowsPerJob);
    }
    let rowsForLastJob: u32 = (*image)
        .height
        .wrapping_sub(rowsPerJob.wrapping_mul(jobs.wrapping_sub(1)));
    let mut startRow: u32 = 0;
    let mut i: u32 = 0;
    i = 0;
    while i < jobs {
        let tdata: *mut YUVToRGBThreadData = threadData.offset(i as isize);
        let rect: avifCropRect = avifCropRect {
            x: 0,
            y: startRow,
            width: (*image).width,
            height: if i == jobs.wrapping_sub(1) {
                rowsForLastJob
            } else {
                rowsPerJob
            },
        };
        if avifImageSetViewRect(&mut (*tdata).image, image, &rect) != AVIF_RESULT_OK {
            (*tdata).result = AVIF_RESULT_REFORMAT_FAILED;
            break;
        } else {
            (*tdata).rgb = *rgb;
            (*tdata).rgb.pixels = (*tdata)
                .rgb
                .pixels
                .add((startRow as usize).wrapping_mul((*rgb).rowBytes as usize));
            (*tdata).rgb.height = (*tdata).image.height;
            (*tdata).state = &mut state;
            (*tdata).alphaMultiplyMode = alphaMultiplyMode;
            if i > 0 {
                (*tdata).threadCreated = avifCreateYUVToRGBThread(tdata);
                if (*tdata).threadCreated == 0 {
                    (*tdata).result = AVIF_RESULT_REFORMAT_FAILED;
                    break;
                }
            }
            i = i.wrapping_add(1);
            startRow = startRow.wrapping_add(rowsPerJob);
        }
    }
    if i == jobs {
        avifImageYUVToRGBThreadWorker(
            &mut *threadData as *mut YUVToRGBThreadData as *mut core::ffi::c_void,
        );
    }
    let mut result: avifResult = AVIF_RESULT_OK;
    i = 0;
    while i < jobs {
        let tdata_0: *mut YUVToRGBThreadData = threadData.offset(i as isize);
        if (*tdata_0).threadCreated != 0 && avifJoinYUVToRGBThread(tdata_0) == 0 {
            result = AVIF_RESULT_REFORMAT_FAILED;
        }
        if (*tdata_0).result != AVIF_RESULT_OK {
            result = (*tdata_0).result;
        }
        i = i.wrapping_add(1);
    }
    avifFree(threadData as *mut core::ffi::c_void);
    result
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifLimitedToFullY")]
pub unsafe extern "C" fn avifLimitedToFullY(depth: u32, mut v: i32) -> i32 {
    match depth {
        8 => {
            v = ((v - 16) * 255 + (235 - 16) / 2) / (235 - 16);
            v = if v < 0 {
                0
            } else if (255) < v {
                255
            } else {
                v
            };
        }
        10 => {
            v = ((v - 64) * 1023 + (940 - 64) / 2) / (940 - 64);
            v = if v < 0 {
                0
            } else if (1023) < v {
                1023
            } else {
                v
            };
        }
        12 => {
            v = ((v - 256) * 4095 + (3760 - 256) / 2) / (3760 - 256);
            v = if v < 0 {
                0
            } else if (4095) < v {
                4095
            } else {
                v
            };
        }
        _ => {}
    }
    v
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifLimitedToFullUV")]
pub unsafe extern "C" fn avifLimitedToFullUV(depth: u32, mut v: i32) -> i32 {
    match depth {
        8 => {
            v = ((v - 16) * 255 + (240 - 16) / 2) / (240 - 16);
            v = if v < 0 {
                0
            } else if (255) < v {
                255
            } else {
                v
            };
        }
        10 => {
            v = ((v - 64) * 1023 + (960 - 64) / 2) / (960 - 64);
            v = if v < 0 {
                0
            } else if (1023) < v {
                1023
            } else {
                v
            };
        }
        12 => {
            v = ((v - 256) * 4095 + (3840 - 256) / 2) / (3840 - 256);
            v = if v < 0 {
                0
            } else if (4095) < v {
                4095
            } else {
                v
            };
        }
        _ => {}
    }
    v
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifFullToLimitedY")]
pub unsafe extern "C" fn avifFullToLimitedY(depth: u32, mut v: i32) -> i32 {
    match depth {
        8 => {
            v = (v * (235 - 16) + 255 / 2) / 255 + 16;
            v = if v < 16 {
                16
            } else if (235) < v {
                235
            } else {
                v
            };
        }
        10 => {
            v = (v * (940 - 64) + 1023 / 2) / 1023 + 64;
            v = if v < 64 {
                64
            } else if (940) < v {
                940
            } else {
                v
            };
        }
        12 => {
            v = (v * (3760 - 256) + 4095 / 2) / 4095 + 256;
            v = if v < 256 {
                256
            } else if (3760) < v {
                3760
            } else {
                v
            };
        }
        _ => {}
    }
    v
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifFullToLimitedUV")]
pub unsafe extern "C" fn avifFullToLimitedUV(depth: u32, mut v: i32) -> i32 {
    match depth {
        8 => {
            v = (v * (240 - 16) + 255 / 2) / 255 + 16;
            v = if v < 16 {
                16
            } else if (240) < v {
                240
            } else {
                v
            };
        }
        10 => {
            v = (v * (960 - 64) + 1023 / 2) / 1023 + 64;
            v = if v < 64 {
                64
            } else if (960) < v {
                960
            } else {
                v
            };
        }
        12 => {
            v = (v * (3840 - 256) + 4095 / 2) / 4095 + 256;
            v = if v < 256 {
                256
            } else if (3840) < v {
                3840
            } else {
                v
            };
        }
        _ => {}
    }
    v
}
#[inline]
unsafe extern "C" fn avifFloatToF16(v: f32) -> u16 {
    let mut f16: avifF16 = avifF16 { f: 0. };
    f16.f = v * F16_MULTIPLIER;
    (f16.u32_0 >> 13) as u16
}
#[inline]
unsafe extern "C" fn avifF16ToFloat(v: u16) -> f32 {
    let mut f16: avifF16 = avifF16 { f: 0. };
    f16.u32_0 = ((v as i32) << 13) as u32;
    f16.f / F16_MULTIPLIER
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifGetRGBAPixel")]
pub unsafe extern "C" fn avifGetRGBAPixel(
    src: *const avifRGBImage,
    x: u32,
    y: u32,
    info: *const avifRGBColorSpaceInfo,
    rgbaPixel: *mut f32,
) {
    let srcPixel: *const u8 = (*src).pixels.add(
        (y as usize)
            .wrapping_mul((*src).rowBytes as usize)
            .wrapping_add((x as usize).wrapping_mul((*info).pixelBytes as usize)),
    );
    if (*info).channelBytes > 1 {
        let r: u16 = *(srcPixel.offset((*info).offsetBytesR as isize) as *const u16);
        let g: u16 = *(srcPixel.offset((*info).offsetBytesG as isize) as *const u16);
        let b: u16 = *(srcPixel.offset((*info).offsetBytesB as isize) as *const u16);
        let a: u16 = (if avifRGBFormatHasAlpha((*src).format) != 0 {
            *(srcPixel.offset((*info).offsetBytesA as isize) as *const u16) as i32
        } else {
            (*info).maxChannel as u16 as i32
        }) as u16;
        if (*src).isFloat != 0 {
            *rgbaPixel = avifF16ToFloat(r);
            *rgbaPixel.add(1) = avifF16ToFloat(g);
            *rgbaPixel.add(2) = avifF16ToFloat(b);
            *rgbaPixel.add(3) = if avifRGBFormatHasAlpha((*src).format) != 0 {
                avifF16ToFloat(a)
            } else {
                1.0f32
            };
        } else {
            *rgbaPixel = r as i32 as f32 / (*info).maxChannelF;
            *rgbaPixel.add(1) = g as i32 as f32 / (*info).maxChannelF;
            *rgbaPixel.add(2) = b as i32 as f32 / (*info).maxChannelF;
            *rgbaPixel.add(3) = a as i32 as f32 / (*info).maxChannelF;
        }
    } else if (*src).format == AVIF_RGB_FORMAT_RGB_565 {
        let mut r_0: u8 = 0;
        let mut g_0: u8 = 0;
        let mut b_0: u8 = 0;
        avifGetRGB565(
            srcPixel.offset((*info).offsetBytesR as isize),
            &mut r_0,
            &mut g_0,
            &mut b_0,
        );
        *rgbaPixel = r_0 as i32 as f32 / (*info).maxChannelF;
        *rgbaPixel.add(1) = g_0 as i32 as f32 / (*info).maxChannelF;
        *rgbaPixel.add(2) = b_0 as i32 as f32 / (*info).maxChannelF;
        *rgbaPixel.add(3) = 1.0f32;
    } else {
        *rgbaPixel =
            *srcPixel.offset((*info).offsetBytesR as isize) as i32 as f32 / (*info).maxChannelF;
        *rgbaPixel.add(1) =
            *srcPixel.offset((*info).offsetBytesG as isize) as i32 as f32 / (*info).maxChannelF;
        *rgbaPixel.add(2) =
            *srcPixel.offset((*info).offsetBytesB as isize) as i32 as f32 / (*info).maxChannelF;
        *rgbaPixel.add(3) = if avifRGBFormatHasAlpha((*src).format) != 0 {
            *srcPixel.offset((*info).offsetBytesA as isize) as i32 as f32 / (*info).maxChannelF
        } else {
            1.0f32
        };
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifSetRGBAPixel")]
pub unsafe extern "C" fn avifSetRGBAPixel(
    dst: *const avifRGBImage,
    x: u32,
    y: u32,
    info: *const avifRGBColorSpaceInfo,
    rgbaPixel: *const f32,
) {
    let dstPixel: *mut u8 = (*dst).pixels.add(
        (y as usize)
            .wrapping_mul((*dst).rowBytes as usize)
            .wrapping_add((x as usize).wrapping_mul((*info).pixelBytes as usize)),
    );
    let ptrR: *mut u8 = dstPixel.offset((*info).offsetBytesR as isize);
    let ptrG: *mut u8 = dstPixel.offset((*info).offsetBytesG as isize);
    let ptrB: *mut u8 = dstPixel.offset((*info).offsetBytesB as isize);
    let ptrA: *mut u8 = if avifRGBFormatHasAlpha((*dst).format) != 0 {
        dstPixel.offset((*info).offsetBytesA as isize)
    } else {
        core::ptr::null_mut()
    };
    if (*dst).depth > 8 {
        if (*dst).isFloat != 0 {
            *(ptrR as *mut u16) = avifFloatToF16(*rgbaPixel);
            *(ptrG as *mut u16) = avifFloatToF16(*rgbaPixel.add(1));
            *(ptrB as *mut u16) = avifFloatToF16(*rgbaPixel.add(2));
            if !ptrA.is_null() {
                *(ptrA as *mut u16) = avifFloatToF16(*rgbaPixel.add(3));
            }
        } else {
            *(ptrR as *mut u16) = (0.5f32 + *rgbaPixel * (*info).maxChannelF) as u16;
            *(ptrG as *mut u16) = (0.5f32 + *rgbaPixel.add(1) * (*info).maxChannelF) as u16;
            *(ptrB as *mut u16) = (0.5f32 + *rgbaPixel.add(2) * (*info).maxChannelF) as u16;
            if !ptrA.is_null() {
                *(ptrA as *mut u16) = (0.5f32 + *rgbaPixel.add(3) * (*info).maxChannelF) as u16;
            }
        }
    } else {
        avifStoreRGB8Pixel(
            (*dst).format,
            (0.5f32 + *rgbaPixel * (*info).maxChannelF) as u8,
            (0.5f32 + *rgbaPixel.add(1) * (*info).maxChannelF) as u8,
            (0.5f32 + *rgbaPixel.add(2) * (*info).maxChannelF) as u8,
            ptrR,
            ptrG,
            ptrB,
        );
        if !ptrA.is_null() {
            *ptrA = (0.5f32 + *rgbaPixel.add(3) * (*info).maxChannelF) as u8;
        }
    };
}
