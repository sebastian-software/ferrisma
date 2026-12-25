// Copyright 2023 Google LLC
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/gainmap.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::avif::{
    avifImageCreateEmpty, avifImageDestroy, avifImageFreePlanes, avifImageSetViewRect,
    avifRGBImageAllocatePixels, avifRGBImageFreePixels, avifRGBImageSetDefaults,
};
use crate::colr::{
    avifColorPrimariesComputeYCoeffs, avifTransferCharacteristicsGetGammaToLinearFunction,
    avifTransferCharacteristicsGetLinearToGammaFunction,
};
use crate::colrconvert::{avifColorPrimariesComputeRGBToRGBMatrix, avifLinearRGBConvertColorSpace};
use crate::diag::{avifDiagnosticsClearError, avifDiagnosticsPrintf};
use crate::mem::{avifAlloc, avifCalloc, avifFree};
use crate::rawdata::avifRWDataSet;
use crate::reformat::{
    avifGetRGBAPixel, avifGetRGBColorSpaceInfo, avifImageRGBToYUV, avifImageYUVToRGB,
    avifSetRGBAPixel,
};
use crate::scale::avifImageScale;
use crate::types::*;
use crate::utils::{avifDoubleToSignedFraction, avifDoubleToUnsignedFraction, avifRoundf};
use libc::{memcmp, memcpy, memset};

extern "C" {
    fn exp2f(_: f32) -> f32;
    fn log2f(_: f32) -> f32;
    fn powf(_: f32, _: f32) -> f32;
    fn ceilf(_: f32) -> f32;
    fn fmaxf(_: f32, _: f32) -> f32;
    fn fminf(_: f32, _: f32) -> f32;
}
#[inline(always)]
unsafe extern "C" fn __inline_isnanf(mut __x: f32) -> i32 {
    (__x != __x) as i32
}
#[inline(always)]
unsafe extern "C" fn __inline_isnand(mut __x: f64) -> i32 {
    (__x != __x) as i32
}
#[inline(always)]
unsafe extern "C" fn __inline_isnanl(mut __x: f64) -> i32 {
    (__x != __x) as i32
}
unsafe extern "C" fn avifNanSafeClamp(val: f32) -> f32 {
    fminf(1.0f32, fmaxf(0.0f32, val))
}
unsafe extern "C" fn avifGainMapSetEncodingDefaults(gainMap: *mut avifGainMap) {
    let mut i: i32 = 0;
    while i < 3 {
        (*gainMap).gainMapMin[i as usize] = avifSignedFraction { n: 1, d: 1 };
        (*gainMap).gainMapMax[i as usize] = avifSignedFraction { n: 1, d: 1 };
        (*gainMap).baseOffset[i as usize] = avifSignedFraction { n: 1, d: 64 };
        (*gainMap).alternateOffset[i as usize] = avifSignedFraction { n: 1, d: 64 };
        (*gainMap).gainMapGamma[i as usize] = avifUnsignedFraction { n: 1, d: 1 };
        i += 1;
    }
    (*gainMap).baseHdrHeadroom = avifUnsignedFraction { n: 0, d: 1 };
    (*gainMap).alternateHdrHeadroom = avifUnsignedFraction { n: 1, d: 1 };
    (*gainMap).useBaseColorSpace = AVIF_TRUE;
}
unsafe extern "C" fn avifSignedFractionToFloat(f: avifSignedFraction) -> f32 {
    if f.d == 0 {
        return 0.0f32;
    }
    f.n as f32 / f.d as f32
}
unsafe extern "C" fn avifUnsignedFractionToFloat(f: avifUnsignedFraction) -> f32 {
    if f.d == 0 {
        return 0.0f32;
    }
    f.n as f32 / f.d as f32
}
unsafe extern "C" fn avifGetGainMapWeight(hdrHeadroom: f32, gainMap: *const avifGainMap) -> f32 {
    let baseHdrHeadroom: f32 = avifUnsignedFractionToFloat((*gainMap).baseHdrHeadroom);
    let alternateHdrHeadroom: f32 = avifUnsignedFractionToFloat((*gainMap).alternateHdrHeadroom);
    if baseHdrHeadroom == alternateHdrHeadroom {
        return 0.0f32;
    }
    let w: f32 = if (hdrHeadroom - baseHdrHeadroom) / (alternateHdrHeadroom - baseHdrHeadroom)
        < 0.0f32
    {
        0.0f32
    } else if 1.0f32 < (hdrHeadroom - baseHdrHeadroom) / (alternateHdrHeadroom - baseHdrHeadroom) {
        1.0f32
    } else {
        (hdrHeadroom - baseHdrHeadroom) / (alternateHdrHeadroom - baseHdrHeadroom)
    };
    if alternateHdrHeadroom < baseHdrHeadroom {
        -w
    } else {
        w
    }
}
#[inline]
unsafe extern "C" fn lerp(a: f32, b: f32, w: f32) -> f32 {
    (1.0f32 - w) * a + w * b
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifRGBImageApplyGainMap"
)]
pub unsafe extern "C" fn avifRGBImageApplyGainMap(
    baseImage: *const avifRGBImage,
    baseColorPrimaries: avifColorPrimaries,
    baseTransferCharacteristics: avifTransferCharacteristics,
    gainMap: *const avifGainMap,
    hdrHeadroom: f32,
    outputColorPrimaries: avifColorPrimaries,
    outputTransferCharacteristics: avifTransferCharacteristics,
    toneMappedImage: *mut avifRGBImage,
    clli: *mut avifContentLightLevelInformationBox,
    diag: *mut avifDiagnostics,
) -> avifResult {
    let mut baseRGBInfo: avifRGBColorSpaceInfo = avifRGBColorSpaceInfo {
        channelBytes: 0,
        pixelBytes: 0,
        offsetBytesR: 0,
        offsetBytesG: 0,
        offsetBytesB: 0,
        offsetBytesA: 0,
        offsetBytesGray: 0,
        maxChannel: 0,
        maxChannelF: 0.,
    };
    let mut toneMappedPixelRGBInfo: avifRGBColorSpaceInfo = avifRGBColorSpaceInfo {
        channelBytes: 0,
        pixelBytes: 0,
        offsetBytesR: 0,
        offsetBytesG: 0,
        offsetBytesB: 0,
        offsetBytesA: 0,
        offsetBytesGray: 0,
        maxChannel: 0,
        maxChannelF: 0.,
    };
    let mut gammaToLinear: avifTransferFunction = None;
    let mut linearToGamma: avifTransferFunction = None;
    let mut inputConversionCoeffs: [[f64; 3]; 3] = [[0.; 3]; 3];
    let mut outputConversionCoeffs: [[f64; 3]; 3] = [[0.; 3]; 3];
    let mut gainMapImage: *const avifImage = core::ptr::null();
    let mut gainMapRGBInfo: avifRGBColorSpaceInfo = avifRGBColorSpaceInfo {
        channelBytes: 0,
        pixelBytes: 0,
        offsetBytesR: 0,
        offsetBytesG: 0,
        offsetBytesB: 0,
        offsetBytesA: 0,
        offsetBytesGray: 0,
        maxChannel: 0,
        maxChannelF: 0.,
    };
    let mut rgbMaxLinear: f32 = 0.;
    let mut rgbSumLinear: f32 = 0.;
    let mut gammaInv: [f32; 3] = [0.; 3];
    let mut gainMapMin: [f32; 3] = [0.; 3];
    let mut gainMapMax: [f32; 3] = [0.; 3];
    let mut baseOffset: [f32; 3] = [0.; 3];
    let mut alternateOffset: [f32; 3] = [0.; 3];
    let mut current_block: u64;
    avifDiagnosticsClearError(diag);
    if hdrHeadroom < 0.0f32 {
        avifDiagnosticsPrintf(
            diag,
            c"hdrHeadroom should be >= 0, got %f".as_ptr(),
            hdrHeadroom as f64,
        );
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    if baseImage.is_null() || gainMap.is_null() || toneMappedImage.is_null() {
        avifDiagnosticsPrintf(diag, c"NULL input image".as_ptr());
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    if (*gainMap).image.is_null() {
        avifDiagnosticsPrintf(
            diag,
            c"gainMap->image is null (gain map image not decoded?)".as_ptr(),
        );
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    let result__: avifResult = avifGainMapValidateMetadata(gainMap, diag);
    if result__ != AVIF_RESULT_OK {
        return result__;
    }
    let width: u32 = (*baseImage).width;
    let height: u32 = (*baseImage).height;
    let useBaseColorSpace: avifBool = (*gainMap).useBaseColorSpace;
    let gainMapMathPrimaries: avifColorPrimaries = (if useBaseColorSpace != 0
        || (*gainMap).altColorPrimaries as i32 == AVIF_COLOR_PRIMARIES_UNSPECIFIED as i32
    {
        baseColorPrimaries as i32
    } else {
        (*gainMap).altColorPrimaries as i32
    }) as avifColorPrimaries;
    let needsInputColorConversion: avifBool =
        (baseColorPrimaries as i32 != gainMapMathPrimaries as i32) as i32;
    let needsOutputColorConversion: avifBool =
        (gainMapMathPrimaries as i32 != outputColorPrimaries as i32) as i32;
    let mut rescaledGainMap: *mut avifImage = core::ptr::null_mut();
    let mut rgbGainMap: avifRGBImage = avifRGBImage {
        width: 0,
        height: 0,
        depth: 0,
        format: AVIF_RGB_FORMAT_RGB,
        chromaUpsampling: AVIF_CHROMA_UPSAMPLING_AUTOMATIC,
        chromaDownsampling: AVIF_CHROMA_DOWNSAMPLING_AUTOMATIC,
        avoidLibYUV: 0,
        ignoreAlpha: 0,
        alphaPremultiplied: 0,
        isFloat: 0,
        maxThreads: 0,
        pixels: core::ptr::null_mut(),
        rowBytes: 0,
    };
    memset(
        &mut rgbGainMap as *mut avifRGBImage as *mut core::ffi::c_void,
        0,
        size_of::<avifRGBImage>(),
    );
    let mut res: avifResult = AVIF_RESULT_OK;
    (*toneMappedImage).width = width;
    (*toneMappedImage).height = height;
    let result___0: avifResult = avifRGBImageAllocatePixels(toneMappedImage);
    if result___0 != AVIF_RESULT_OK {
        return result___0;
    }
    let weight: f32 = avifGetGainMapWeight(hdrHeadroom, gainMap);
    if weight == 0.0f32
        && outputTransferCharacteristics as i32 == baseTransferCharacteristics as i32
        && outputColorPrimaries as i32 == baseColorPrimaries as i32
        && (*baseImage).format == (*toneMappedImage).format
        && (*baseImage).depth == (*toneMappedImage).depth
        && (*baseImage).isFloat == (*toneMappedImage).isFloat
        && (*baseImage).rowBytes == (*toneMappedImage).rowBytes
    {
        memcpy(
            (*toneMappedImage).pixels as *mut core::ffi::c_void,
            (*baseImage).pixels as *const core::ffi::c_void,
            ((*baseImage).rowBytes as usize).wrapping_mul((*baseImage).height as usize),
        );
    } else {
        baseRGBInfo = avifRGBColorSpaceInfo {
            channelBytes: 0,
            pixelBytes: 0,
            offsetBytesR: 0,
            offsetBytesG: 0,
            offsetBytesB: 0,
            offsetBytesA: 0,
            offsetBytesGray: 0,
            maxChannel: 0,
            maxChannelF: 0.,
        };
        toneMappedPixelRGBInfo = avifRGBColorSpaceInfo {
            channelBytes: 0,
            pixelBytes: 0,
            offsetBytesR: 0,
            offsetBytesG: 0,
            offsetBytesB: 0,
            offsetBytesA: 0,
            offsetBytesGray: 0,
            maxChannel: 0,
            maxChannelF: 0.,
        };
        if avifGetRGBColorSpaceInfo(baseImage, &mut baseRGBInfo) == 0
            || avifGetRGBColorSpaceInfo(toneMappedImage, &mut toneMappedPixelRGBInfo) == 0
        {
            avifDiagnosticsPrintf(diag, c"Unsupported RGB color space".as_ptr());
            res = AVIF_RESULT_NOT_IMPLEMENTED;
        } else {
            gammaToLinear =
                avifTransferCharacteristicsGetGammaToLinearFunction(baseTransferCharacteristics);
            linearToGamma =
                avifTransferCharacteristicsGetLinearToGammaFunction(outputTransferCharacteristics);
            if weight == 0.0f32 {
                let primariesDiffer: avifBool =
                    (baseColorPrimaries as i32 != outputColorPrimaries as i32) as i32;
                let mut conversionCoeffs: [[f64; 3]; 3] = [[0.; 3]; 3];
                if primariesDiffer != 0
                    && avifColorPrimariesComputeRGBToRGBMatrix(
                        baseColorPrimaries,
                        outputColorPrimaries,
                        conversionCoeffs.as_mut_ptr(),
                    ) == 0
                {
                    avifDiagnosticsPrintf(diag, c"Unsupported RGB color space conversion".as_ptr());
                    res = AVIF_RESULT_NOT_IMPLEMENTED;
                } else {
                    let mut j: u32 = 0;
                    while j < height {
                        let mut i: u32 = 0;
                        while i < width {
                            let mut basePixelRGBA: [f32; 4] = [0.; 4];
                            avifGetRGBAPixel(
                                baseImage,
                                i,
                                j,
                                &baseRGBInfo,
                                basePixelRGBA.as_mut_ptr(),
                            );
                            if outputTransferCharacteristics as i32
                                != baseTransferCharacteristics as i32
                                || primariesDiffer != 0
                            {
                                let mut c: i32 = 0;
                                while c < 3 {
                                    basePixelRGBA[c as usize] = gammaToLinear
                                        .expect("non-null function pointer")(
                                        basePixelRGBA[c as usize],
                                    );
                                    c += 1;
                                }
                                if primariesDiffer != 0 {
                                    avifLinearRGBConvertColorSpace(
                                        basePixelRGBA.as_mut_ptr(),
                                        conversionCoeffs.as_mut_ptr(),
                                    );
                                }
                                let mut c_0: i32 = 0;
                                while c_0 < 3 {
                                    basePixelRGBA[c_0 as usize] = avifNanSafeClamp(linearToGamma
                                        .expect("non-null function pointer")(
                                        basePixelRGBA[c_0 as usize],
                                    ));
                                    c_0 += 1;
                                }
                            }
                            avifSetRGBAPixel(
                                toneMappedImage,
                                i,
                                j,
                                &toneMappedPixelRGBInfo,
                                basePixelRGBA.as_mut_ptr() as *const f32,
                            );
                            i = i.wrapping_add(1);
                        }
                        j = j.wrapping_add(1);
                    }
                }
            } else {
                inputConversionCoeffs = [[0.; 3]; 3];
                outputConversionCoeffs = [[0.; 3]; 3];
                if needsInputColorConversion != 0
                    && avifColorPrimariesComputeRGBToRGBMatrix(
                        baseColorPrimaries,
                        gainMapMathPrimaries,
                        inputConversionCoeffs.as_mut_ptr(),
                    ) == 0
                {
                    avifDiagnosticsPrintf(diag, c"Unsupported RGB color space conversion".as_ptr());
                    res = AVIF_RESULT_NOT_IMPLEMENTED;
                } else if needsOutputColorConversion != 0
                    && avifColorPrimariesComputeRGBToRGBMatrix(
                        gainMapMathPrimaries,
                        outputColorPrimaries,
                        outputConversionCoeffs.as_mut_ptr(),
                    ) == 0
                {
                    avifDiagnosticsPrintf(diag, c"Unsupported RGB color space conversion".as_ptr());
                    res = AVIF_RESULT_NOT_IMPLEMENTED;
                } else {
                    if (*(*gainMap).image).width != width || (*(*gainMap).image).height != height {
                        rescaledGainMap = avifImageCreateEmpty();
                        if rescaledGainMap.is_null() {
                            res = AVIF_RESULT_OUT_OF_MEMORY;
                            current_block = 0;
                        } else {
                            let rect: avifCropRect = avifCropRect {
                                x: 0,
                                y: 0,
                                width: (*(*gainMap).image).width,
                                height: (*(*gainMap).image).height,
                            };
                            res = avifImageSetViewRect(rescaledGainMap, (*gainMap).image, &rect);
                            if res != AVIF_RESULT_OK {
                                current_block = 0;
                            } else {
                                res = avifImageScale(rescaledGainMap, width, height, diag);
                                if res != AVIF_RESULT_OK {
                                    current_block = 0;
                                } else {
                                    current_block = 1;
                                }
                            }
                        }
                    } else {
                        current_block = 1;
                    }
                    match current_block {
                        0 => {}
                        _ => {
                            gainMapImage = if !rescaledGainMap.is_null() {
                                rescaledGainMap as *mut avifImage
                            } else {
                                (*gainMap).image
                            };
                            avifRGBImageSetDefaults(&mut rgbGainMap, gainMapImage);
                            res = avifRGBImageAllocatePixels(&mut rgbGainMap);
                            if (res == AVIF_RESULT_OK) {
                                res = avifImageYUVToRGB(gainMapImage, &mut rgbGainMap);
                                if (res == AVIF_RESULT_OK) {
                                    gainMapRGBInfo = avifRGBColorSpaceInfo {
                                        channelBytes: 0,
                                        pixelBytes: 0,
                                        offsetBytesR: 0,
                                        offsetBytesG: 0,
                                        offsetBytesB: 0,
                                        offsetBytesA: 0,
                                        offsetBytesGray: 0,
                                        maxChannel: 0,
                                        maxChannelF: 0.,
                                    };
                                    if avifGetRGBColorSpaceInfo(&rgbGainMap, &mut gainMapRGBInfo)
                                        == 0
                                    {
                                        avifDiagnosticsPrintf(
                                            diag,
                                            c"Unsupported RGB color space".as_ptr(),
                                        );
                                        res = AVIF_RESULT_NOT_IMPLEMENTED;
                                    } else {
                                        rgbMaxLinear = 0.0;
                                        rgbSumLinear = 0.0;
                                        gammaInv = [
                                            1.0f32
                                                / avifUnsignedFractionToFloat(
                                                    (*gainMap).gainMapGamma[0],
                                                ),
                                            1.0f32
                                                / avifUnsignedFractionToFloat(
                                                    (*gainMap).gainMapGamma[1],
                                                ),
                                            1.0f32
                                                / avifUnsignedFractionToFloat(
                                                    (*gainMap).gainMapGamma[2],
                                                ),
                                        ];
                                        gainMapMin = [
                                            avifSignedFractionToFloat((*gainMap).gainMapMin[0]),
                                            avifSignedFractionToFloat((*gainMap).gainMapMin[1]),
                                            avifSignedFractionToFloat((*gainMap).gainMapMin[2]),
                                        ];
                                        gainMapMax = [
                                            avifSignedFractionToFloat((*gainMap).gainMapMax[0]),
                                            avifSignedFractionToFloat((*gainMap).gainMapMax[1]),
                                            avifSignedFractionToFloat((*gainMap).gainMapMax[2]),
                                        ];
                                        baseOffset = [
                                            avifSignedFractionToFloat((*gainMap).baseOffset[0]),
                                            avifSignedFractionToFloat((*gainMap).baseOffset[1]),
                                            avifSignedFractionToFloat((*gainMap).baseOffset[2]),
                                        ];
                                        alternateOffset = [
                                            avifSignedFractionToFloat(
                                                (*gainMap).alternateOffset[0],
                                            ),
                                            avifSignedFractionToFloat(
                                                (*gainMap).alternateOffset[1],
                                            ),
                                            avifSignedFractionToFloat(
                                                (*gainMap).alternateOffset[2],
                                            ),
                                        ];
                                        let mut j_0: u32 = 0;
                                        's_398: loop {
                                            if (j_0 >= height) {
                                                current_block = 2;
                                                break;
                                            }
                                            let mut i_0: u32 = 0;
                                            while i_0 < width {
                                                let mut basePixelRGBA_0: [f32; 4] = [0.; 4];
                                                avifGetRGBAPixel(
                                                    baseImage,
                                                    i_0,
                                                    j_0,
                                                    &baseRGBInfo,
                                                    basePixelRGBA_0.as_mut_ptr(),
                                                );
                                                let mut gainMapRGBA: [f32; 4] = [0.; 4];
                                                avifGetRGBAPixel(
                                                    &rgbGainMap,
                                                    i_0,
                                                    j_0,
                                                    &gainMapRGBInfo,
                                                    gainMapRGBA.as_mut_ptr(),
                                                );
                                                let mut toneMappedPixelRGBA: [f32; 4] = [0.; 4];
                                                let mut pixelRgbMaxLinear: f32 = 0.0f32;
                                                let mut c_1: i32 = 0;
                                                while c_1 < 3 {
                                                    basePixelRGBA_0[c_1 as usize] = gammaToLinear
                                                        .expect("non-null function pointer")(
                                                        basePixelRGBA_0[c_1 as usize],
                                                    );
                                                    c_1 += 1;
                                                }
                                                if needsInputColorConversion != 0 {
                                                    avifLinearRGBConvertColorSpace(
                                                        basePixelRGBA_0.as_mut_ptr(),
                                                        inputConversionCoeffs.as_mut_ptr(),
                                                    );
                                                }
                                                let mut c_2: i32 = 0;
                                                while c_2 < 3 {
                                                    let baseLinear: f32 =
                                                        basePixelRGBA_0[c_2 as usize];
                                                    let gainMapValue: f32 =
                                                        gainMapRGBA[c_2 as usize];
                                                    let gainMapLog2: f32 = lerp(
                                                        gainMapMin[c_2 as usize],
                                                        gainMapMax[c_2 as usize],
                                                        powf(gainMapValue, gammaInv[c_2 as usize]),
                                                    );
                                                    let toneMappedLinear: f32 = (baseLinear
                                                        + baseOffset[c_2 as usize])
                                                        * exp2f(gainMapLog2 * weight)
                                                        - alternateOffset[c_2 as usize];
                                                    if toneMappedLinear > rgbMaxLinear {
                                                        rgbMaxLinear = toneMappedLinear;
                                                    }
                                                    if toneMappedLinear > pixelRgbMaxLinear {
                                                        pixelRgbMaxLinear = toneMappedLinear;
                                                    }
                                                    toneMappedPixelRGBA[c_2 as usize] =
                                                        toneMappedLinear;
                                                    c_2 += 1;
                                                }
                                                if needsOutputColorConversion != 0 {
                                                    avifLinearRGBConvertColorSpace(
                                                        toneMappedPixelRGBA.as_mut_ptr(),
                                                        outputConversionCoeffs.as_mut_ptr(),
                                                    );
                                                }
                                                let mut c_3: i32 = 0;
                                                while c_3 < 3 {
                                                    if if size_of::<f32>() == size_of::<f32>() {
                                                        __inline_isnanf(
                                                            toneMappedPixelRGBA[c_3 as usize],
                                                        )
                                                    } else if size_of::<f32>() == size_of::<f64>() {
                                                        __inline_isnand(
                                                            toneMappedPixelRGBA[c_3 as usize]
                                                                as f64,
                                                        )
                                                    } else {
                                                        __inline_isnanl(
                                                            toneMappedPixelRGBA[c_3 as usize]
                                                                as f64,
                                                        )
                                                    } != 0
                                                    {
                                                        avifDiagnosticsPrintf(
                                                            diag,
                                                            c"Degenerate gain map parameters produce NaN at pixel (%u, %u)".as_ptr(),
                                                            i_0,
                                                            j_0,
                                                        );
                                                        res = AVIF_RESULT_INVALID_TONE_MAPPED_IMAGE;
                                                        current_block = 0;
                                                        break 's_398;
                                                    } else {
                                                        toneMappedPixelRGBA[c_3 as usize] =
                                                            avifNanSafeClamp(linearToGamma.expect(
                                                                "non-null function pointer",
                                                            )(
                                                                toneMappedPixelRGBA[c_3 as usize],
                                                            ));
                                                        c_3 += 1;
                                                    }
                                                }
                                                toneMappedPixelRGBA[3] = basePixelRGBA_0[3];
                                                rgbSumLinear += pixelRgbMaxLinear;
                                                avifSetRGBAPixel(
                                                    toneMappedImage,
                                                    i_0,
                                                    j_0,
                                                    &toneMappedPixelRGBInfo,
                                                    toneMappedPixelRGBA.as_mut_ptr() as *const f32,
                                                );
                                                i_0 = i_0.wrapping_add(1);
                                            }
                                            j_0 = j_0.wrapping_add(1);
                                        }
                                        match current_block {
                                            0 => {}
                                            _ => {
                                                if !clli.is_null() {
                                                    (*clli).maxCLL =
                                                        (if avifRoundf(rgbMaxLinear * 203.0f32)
                                                            < 0.0f32
                                                        {
                                                            0.0f32
                                                        } else if (65535.0)
                                                            < avifRoundf(rgbMaxLinear * 203.0f32)
                                                        {
                                                            65535.0
                                                        } else {
                                                            avifRoundf(rgbMaxLinear * 203.0f32)
                                                        })
                                                            as u16;
                                                    let rgbAverageLinear: f32 = rgbSumLinear
                                                        / (width as usize)
                                                            .wrapping_mul(height as usize)
                                                            as f32;
                                                    (*clli).maxPALL =
                                                        (if avifRoundf(rgbAverageLinear * 203.0f32)
                                                            < 0.0f32
                                                        {
                                                            0.0f32
                                                        } else if (65535.0)
                                                            < avifRoundf(
                                                                rgbAverageLinear * 203.0f32,
                                                            )
                                                        {
                                                            65535.0
                                                        } else {
                                                            avifRoundf(rgbAverageLinear * 203.0f32)
                                                        })
                                                            as u16;
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    avifRGBImageFreePixels(&mut rgbGainMap);
    if !rescaledGainMap.is_null() {
        avifImageDestroy(rescaledGainMap);
    }
    if res != AVIF_RESULT_OK {
        avifRGBImageFreePixels(toneMappedImage);
    }
    res
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageApplyGainMap")]
pub unsafe extern "C" fn avifImageApplyGainMap(
    baseImage: *const avifImage,
    gainMap: *const avifGainMap,
    hdrHeadroom: f32,
    outputColorPrimaries: avifColorPrimaries,
    outputTransferCharacteristics: avifTransferCharacteristics,
    toneMappedImage: *mut avifRGBImage,
    clli: *mut avifContentLightLevelInformationBox,
    diag: *mut avifDiagnostics,
) -> avifResult {
    avifDiagnosticsClearError(diag);
    if (*baseImage).icc.size > 0 || (*gainMap).altICC.size > 0 {
        avifDiagnosticsPrintf(
            diag,
            c"Tone mapping for images with ICC profiles is not supported".as_ptr(),
        );
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    let mut baseImageRgb: avifRGBImage = avifRGBImage {
        width: 0,
        height: 0,
        depth: 0,
        format: AVIF_RGB_FORMAT_RGB,
        chromaUpsampling: AVIF_CHROMA_UPSAMPLING_AUTOMATIC,
        chromaDownsampling: AVIF_CHROMA_DOWNSAMPLING_AUTOMATIC,
        avoidLibYUV: 0,
        ignoreAlpha: 0,
        alphaPremultiplied: 0,
        isFloat: 0,
        maxThreads: 0,
        pixels: core::ptr::null_mut(),
        rowBytes: 0,
    };
    avifRGBImageSetDefaults(&mut baseImageRgb, baseImage);
    let result__: avifResult = avifRGBImageAllocatePixels(&mut baseImageRgb);
    if result__ != AVIF_RESULT_OK {
        return result__;
    }
    let mut res: avifResult = avifImageYUVToRGB(baseImage, &mut baseImageRgb);
    if (res == AVIF_RESULT_OK) {
        res = avifRGBImageApplyGainMap(
            &baseImageRgb,
            (*baseImage).colorPrimaries,
            (*baseImage).transferCharacteristics,
            gainMap,
            hdrHeadroom,
            outputColorPrimaries,
            outputTransferCharacteristics,
            toneMappedImage,
            clli,
            diag,
        );
    }
    avifRGBImageFreePixels(&mut baseImageRgb);
    res
}
unsafe extern "C" fn avifValueToBucketIdx(
    mut v: f32,
    bucketMin: f32,
    bucketMax: f32,
    numBuckets: i32,
) -> i32 {
    v = if v < bucketMin {
        bucketMin
    } else if bucketMax < v {
        bucketMax
    } else {
        v
    };
    if (avifRoundf((v - bucketMin) / (bucketMax - bucketMin) * numBuckets as f32) as i32)
        < numBuckets - 1
    {
        avifRoundf((v - bucketMin) / (bucketMax - bucketMin) * numBuckets as f32) as i32
    } else {
        numBuckets - 1
    }
}
unsafe extern "C" fn avifBucketIdxToValue(
    idx: i32,
    bucketMin: f32,
    bucketMax: f32,
    numBuckets: i32,
) -> f32 {
    idx as f32 * (bucketMax - bucketMin) / numBuckets as f32 + bucketMin
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifFindMinMaxWithoutOutliers"
)]
pub unsafe extern "C" fn avifFindMinMaxWithoutOutliers(
    gainMapF: *const f32,
    numPixels: usize,
    rangeMin: *mut f32,
    rangeMax: *mut f32,
) -> avifResult {
    let bucketSize: f32 = 0.01f32;
    let maxOutliersRatio: f32 = 0.001f32;
    let maxOutliersOnEachSide: i32 =
        avifRoundf(numPixels as f32 * maxOutliersRatio / 2.0f32) as i32;
    let mut min: f32 = *gainMapF;
    let mut max: f32 = *gainMapF;
    let mut i: usize = 1;
    while i < numPixels {
        min = if min < *gainMapF.add(i) {
            min
        } else {
            *gainMapF.add(i)
        };
        max = if max > *gainMapF.add(i) {
            max
        } else {
            *gainMapF.add(i)
        };
        i = i.wrapping_add(1);
    }
    *rangeMin = min;
    *rangeMax = max;
    if max - min <= bucketSize * 2.0 || maxOutliersOnEachSide == 0 {
        return AVIF_RESULT_OK;
    }
    let maxNumBuckets: i32 = 10000;
    let numBuckets: i32 = if (ceilf((max - min) / bucketSize) as i32) < maxNumBuckets {
        ceilf((max - min) / bucketSize) as i32
    } else {
        maxNumBuckets
    };
    let histogram: *mut i32 = avifCalloc(numBuckets as usize, size_of::<i32>()) as *mut i32;
    if histogram.is_null() {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    let mut i_0: usize = 0;
    while i_0 < numPixels {
        let fresh0 = histogram
            .offset(avifValueToBucketIdx(*gainMapF.add(i_0), min, max, numBuckets) as isize);
        *fresh0 += 1;
        i_0 = i_0.wrapping_add(1);
    }
    let mut leftOutliers: i32 = 0;
    let mut i_1: i32 = 0;
    while i_1 < numBuckets {
        leftOutliers += *histogram.offset(i_1 as isize);
        if leftOutliers > maxOutliersOnEachSide {
            break;
        }
        if *histogram.offset(i_1 as isize) == 0 {
            *rangeMin = avifBucketIdxToValue(i_1 + 1, min, max, numBuckets);
        }
        i_1 += 1;
    }
    let mut rightOutliers: i32 = 0;
    let mut i_2: i32 = numBuckets - 1;
    while i_2 >= 0 {
        rightOutliers += *histogram.offset(i_2 as isize);
        if rightOutliers > maxOutliersOnEachSide {
            break;
        }
        if *histogram.offset(i_2 as isize) == 0 {
            *rangeMax = avifBucketIdxToValue(i_2, min, max, numBuckets);
        }
        i_2 -= 1;
    }
    avifFree(histogram as *mut core::ffi::c_void);
    AVIF_RESULT_OK
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifGainMapValidateMetadata"
)]
pub unsafe extern "C" fn avifGainMapValidateMetadata(
    gainMap: *const avifGainMap,
    diag: *mut avifDiagnostics,
) -> avifResult {
    let mut i: i32 = 0;
    while i < 3 {
        if (*gainMap).gainMapMin[i as usize].d == 0
            || (*gainMap).gainMapMax[i as usize].d == 0
            || (*gainMap).gainMapGamma[i as usize].d == 0
            || (*gainMap).baseOffset[i as usize].d == 0
            || (*gainMap).alternateOffset[i as usize].d == 0
        {
            avifDiagnosticsPrintf(
                diag,
                c"Per-channel denominator is 0 in gain map metadata".as_ptr(),
            );
            return AVIF_RESULT_INVALID_ARGUMENT;
        }
        if ((*gainMap).gainMapMax[i as usize].n as i64 * (*gainMap).gainMapMin[i as usize].d as i64)
            < (*gainMap).gainMapMin[i as usize].n as i64
                * (*gainMap).gainMapMax[i as usize].d as i64
        {
            avifDiagnosticsPrintf(
                diag,
                c"Per-channel max is less than per-channel min in gain map metadata".as_ptr(),
            );
            return AVIF_RESULT_INVALID_ARGUMENT;
        }
        if (*gainMap).gainMapGamma[i as usize].n == 0 {
            avifDiagnosticsPrintf(
                diag,
                c"Per-channel gamma is 0 in gain map metadata".as_ptr(),
            );
            return AVIF_RESULT_INVALID_ARGUMENT;
        }
        i += 1;
    }
    if (*gainMap).baseHdrHeadroom.d == 0 || (*gainMap).alternateHdrHeadroom.d == 0 {
        avifDiagnosticsPrintf(
            diag,
            c"Headroom denominator is 0 in gain map metadata".as_ptr(),
        );
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    if (*gainMap).useBaseColorSpace != 0 && (*gainMap).useBaseColorSpace != 1 {
        avifDiagnosticsPrintf(
            diag,
            c"useBaseColorSpace is %d in gain map metadata".as_ptr(),
            (*gainMap).useBaseColorSpace,
        );
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    AVIF_RESULT_OK
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifSameGainMapMetadata"
)]
pub unsafe extern "C" fn avifSameGainMapMetadata(
    a: *const avifGainMap,
    b: *const avifGainMap,
) -> avifBool {
    if (*a).baseHdrHeadroom.n != (*b).baseHdrHeadroom.n
        || (*a).baseHdrHeadroom.d != (*b).baseHdrHeadroom.d
        || (*a).alternateHdrHeadroom.n != (*b).alternateHdrHeadroom.n
        || (*a).alternateHdrHeadroom.d != (*b).alternateHdrHeadroom.d
    {
        return AVIF_FALSE;
    }
    let mut c: i32 = 0;
    while c < 3 {
        if (*a).gainMapMin[c as usize].n != (*b).gainMapMin[c as usize].n
            || (*a).gainMapMin[c as usize].d != (*b).gainMapMin[c as usize].d
            || (*a).gainMapMax[c as usize].n != (*b).gainMapMax[c as usize].n
            || (*a).gainMapMax[c as usize].d != (*b).gainMapMax[c as usize].d
            || (*a).gainMapGamma[c as usize].n != (*b).gainMapGamma[c as usize].n
            || (*a).gainMapGamma[c as usize].d != (*b).gainMapGamma[c as usize].d
            || (*a).baseOffset[c as usize].n != (*b).baseOffset[c as usize].n
            || (*a).baseOffset[c as usize].d != (*b).baseOffset[c as usize].d
            || (*a).alternateOffset[c as usize].n != (*b).alternateOffset[c as usize].n
            || (*a).alternateOffset[c as usize].d != (*b).alternateOffset[c as usize].d
        {
            return AVIF_FALSE;
        }
        c += 1;
    }
    AVIF_TRUE
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifSameGainMapAltMetadata"
)]
pub unsafe extern "C" fn avifSameGainMapAltMetadata(
    a: *const avifGainMap,
    b: *const avifGainMap,
) -> avifBool {
    if (*a).altICC.size != (*b).altICC.size
        || (*a).altICC.size > 0
            && memcmp(
                (*a).altICC.data as *const core::ffi::c_void,
                (*b).altICC.data as *const core::ffi::c_void,
                (*a).altICC.size,
            ) != 0
        || (*a).altColorPrimaries as i32 != (*b).altColorPrimaries as i32
        || (*a).altTransferCharacteristics as i32 != (*b).altTransferCharacteristics as i32
        || (*a).altMatrixCoefficients as i32 != (*b).altMatrixCoefficients as i32
        || (*a).altYUVRange != (*b).altYUVRange
        || (*a).altDepth != (*b).altDepth
        || (*a).altPlaneCount != (*b).altPlaneCount
        || (*a).altCLLI.maxCLL as i32 != (*b).altCLLI.maxCLL as i32
        || (*a).altCLLI.maxPALL as i32 != (*b).altCLLI.maxPALL as i32
    {
        return AVIF_FALSE;
    }
    AVIF_TRUE
}
static mut kEpsilon: f32 = 1e-10f32;
unsafe extern "C" fn avifChooseColorSpaceForGainMapMath(
    basePrimaries: avifColorPrimaries,
    altPrimaries: avifColorPrimaries,
    gainMapMathColorSpace: *mut avifColorPrimaries,
) -> avifResult {
    if basePrimaries as i32 == altPrimaries as i32 {
        *gainMapMathColorSpace = basePrimaries;
        return AVIF_RESULT_OK;
    }
    let mut rgba: [f32; 4] = [0.0, 0., 0., 0.];
    let mut baseToAltCoeffs: [[f64; 3]; 3] = [[0.; 3]; 3];
    let mut altToBaseCoeffs: [[f64; 3]; 3] = [[0.; 3]; 3];
    if avifColorPrimariesComputeRGBToRGBMatrix(
        basePrimaries,
        altPrimaries,
        baseToAltCoeffs.as_mut_ptr(),
    ) == 0
        || avifColorPrimariesComputeRGBToRGBMatrix(
            altPrimaries,
            basePrimaries,
            altToBaseCoeffs.as_mut_ptr(),
        ) == 0
    {
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    let mut baseColorspaceChannelMin: f32 = 0.0;
    let mut altColorspaceChannelMin: f32 = 0.0;
    let mut c: i32 = 0;
    while c < 3 {
        rgba[2] = 0.0;
        rgba[1] = rgba[2];
        rgba[0] = rgba[1];
        rgba[c as usize] = 1.0f32;
        avifLinearRGBConvertColorSpace(rgba.as_mut_ptr(), altToBaseCoeffs.as_mut_ptr());
        let mut i: i32 = 0;
        while i < 3 {
            baseColorspaceChannelMin = if baseColorspaceChannelMin < rgba[i as usize] {
                baseColorspaceChannelMin
            } else {
                rgba[i as usize]
            };
            i += 1;
        }
        rgba[2] = 0.0;
        rgba[1] = rgba[2];
        rgba[0] = rgba[1];
        rgba[c as usize] = 1.0f32;
        avifLinearRGBConvertColorSpace(rgba.as_mut_ptr(), baseToAltCoeffs.as_mut_ptr());
        let mut i_0: i32 = 0;
        while i_0 < 3 {
            altColorspaceChannelMin = if altColorspaceChannelMin < rgba[i_0 as usize] {
                altColorspaceChannelMin
            } else {
                rgba[i_0 as usize]
            };
            i_0 += 1;
        }
        c += 1;
    }
    *gainMapMathColorSpace = (if altColorspaceChannelMin <= baseColorspaceChannelMin {
        basePrimaries as i32
    } else {
        altPrimaries as i32
    }) as avifColorPrimaries;
    AVIF_RESULT_OK
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifRGBImageComputeGainMap"
)]
pub unsafe extern "C" fn avifRGBImageComputeGainMap(
    baseRgbImage: *const avifRGBImage,
    baseColorPrimaries: avifColorPrimaries,
    baseTransferCharacteristics: avifTransferCharacteristics,
    altRgbImage: *const avifRGBImage,
    altColorPrimaries: avifColorPrimaries,
    altTransferCharacteristics: avifTransferCharacteristics,
    gainMap: *mut avifGainMap,
    diag: *mut avifDiagnostics,
) -> avifResult {
    let mut gainMapChannelSize: usize = 0;
    let mut singleChannel: avifBool = 0;
    let mut numGainMapChannels: i32 = 0;
    let mut baseGammaToLinear: Option<unsafe extern "C" fn(f32) -> f32> = None;
    let mut altGammaToLinear: Option<unsafe extern "C" fn(f32) -> f32> = None;
    let mut yCoeffs: [f32; 3] = [0.; 3];
    let mut rgbConversionCoeffs: [[f64; 3]; 3] = [[0.; 3]; 3];
    let mut baseOffset: [f32; 3] = [0.; 3];
    let mut alternateOffset: [f32; 3] = [0.; 3];
    let mut baseMax: f32 = 0.;
    let mut altMax: f32 = 0.;
    let mut baseHeadroom: f64 = 0.;
    let mut alternateHeadroom: f64 = 0.;
    let mut gainMapMinLog2: [f32; 3] = [0.; 3];
    let mut gainMapMaxLog2: [f32; 3] = [0.; 3];
    let mut requestedWidth: u32 = 0;
    let mut requestedHeight: u32 = 0;
    let mut gainMapRGBInfo: avifRGBColorSpaceInfo = avifRGBColorSpaceInfo {
        channelBytes: 0,
        pixelBytes: 0,
        offsetBytesR: 0,
        offsetBytesG: 0,
        offsetBytesB: 0,
        offsetBytesA: 0,
        offsetBytesGray: 0,
        maxChannel: 0,
        maxChannelF: 0.,
    };
    let mut current_block: u64;
    avifDiagnosticsClearError(diag);
    if !(!baseRgbImage.is_null()
        && !altRgbImage.is_null()
        && !gainMap.is_null()
        && !(*gainMap).image.is_null())
    {
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    if (*baseRgbImage).width != (*altRgbImage).width
        || (*baseRgbImage).height != (*altRgbImage).height
    {
        avifDiagnosticsPrintf(
            diag,
            c"Both images should have the same dimensions".as_ptr(),
        );
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    if (*(*gainMap).image).width == 0
        || (*(*gainMap).image).height == 0
        || (*(*gainMap).image).depth == 0
        || (*(*gainMap).image).yuvFormat <= AVIF_PIXEL_FORMAT_NONE
        || (*(*gainMap).image).yuvFormat >= AVIF_PIXEL_FORMAT_COUNT
    {
        avifDiagnosticsPrintf(
            diag,
            c"gainMap->image should be non null with desired width, height, depth and yuvFormat set".as_ptr(),
        );
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    let colorSpacesDiffer: avifBool =
        (baseColorPrimaries as i32 != altColorPrimaries as i32) as i32;
    let mut gainMapMathPrimaries: avifColorPrimaries = 0;
    let result__: avifResult = avifChooseColorSpaceForGainMapMath(
        baseColorPrimaries,
        altColorPrimaries,
        &mut gainMapMathPrimaries,
    );
    if result__ != AVIF_RESULT_OK {
        return result__;
    }
    let width: u32 = (*baseRgbImage).width;
    let height: u32 = (*baseRgbImage).height;
    let mut baseRGBInfo: avifRGBColorSpaceInfo = avifRGBColorSpaceInfo {
        channelBytes: 0,
        pixelBytes: 0,
        offsetBytesR: 0,
        offsetBytesG: 0,
        offsetBytesB: 0,
        offsetBytesA: 0,
        offsetBytesGray: 0,
        maxChannel: 0,
        maxChannelF: 0.,
    };
    let mut altRGBInfo: avifRGBColorSpaceInfo = avifRGBColorSpaceInfo {
        channelBytes: 0,
        pixelBytes: 0,
        offsetBytesR: 0,
        offsetBytesG: 0,
        offsetBytesB: 0,
        offsetBytesA: 0,
        offsetBytesGray: 0,
        maxChannel: 0,
        maxChannelF: 0.,
    };
    if avifGetRGBColorSpaceInfo(baseRgbImage, &mut baseRGBInfo) == 0
        || avifGetRGBColorSpaceInfo(altRgbImage, &mut altRGBInfo) == 0
    {
        avifDiagnosticsPrintf(diag, c"Unsupported RGB color space".as_ptr());
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    let mut gainMapF: [*mut f32; 3] = [
        core::ptr::null_mut(),
        core::ptr::null_mut(),
        core::ptr::null_mut(),
    ];
    let mut gainMapRGB: avifRGBImage = avifRGBImage {
        width: 0,
        height: 0,
        depth: 0,
        format: AVIF_RGB_FORMAT_RGB,
        chromaUpsampling: AVIF_CHROMA_UPSAMPLING_AUTOMATIC,
        chromaDownsampling: AVIF_CHROMA_DOWNSAMPLING_AUTOMATIC,
        avoidLibYUV: 0,
        ignoreAlpha: 0,
        alphaPremultiplied: 0,
        isFloat: 0,
        maxThreads: 0,
        pixels: core::ptr::null_mut(),
        rowBytes: 0,
    };
    memset(
        &mut gainMapRGB as *mut avifRGBImage as *mut core::ffi::c_void,
        0,
        size_of::<avifRGBImage>(),
    );
    let gainMapImage: *mut avifImage = (*gainMap).image as *mut avifImage;
    let mut res: avifResult = AVIF_RESULT_OK;
    let numPixels: usize = (width as usize).wrapping_mul(height as usize);
    if numPixels > usize::MAX.wrapping_div(size_of::<f32>()) {
        res = AVIF_RESULT_INVALID_ARGUMENT;
    } else {
        gainMapChannelSize = numPixels.wrapping_mul(size_of::<f32>());
        singleChannel = ((*(*gainMap).image).yuvFormat == AVIF_PIXEL_FORMAT_YUV400) as i32;
        numGainMapChannels = if singleChannel != 0 { 1 } else { 3 };
        let mut c: i32 = 0;
        loop {
            if (c >= numGainMapChannels) {
                current_block = 3;
                break;
            }
            gainMapF[c as usize] = avifAlloc(gainMapChannelSize) as *mut f32;
            if gainMapF[c as usize].is_null() {
                res = AVIF_RESULT_OUT_OF_MEMORY;
                current_block = 4;
                break;
            } else {
                c += 1;
            }
        }
        match current_block {
            4 => {}
            _ => {
                avifGainMapSetEncodingDefaults(gainMap);
                (*gainMap).useBaseColorSpace =
                    (gainMapMathPrimaries as i32 == baseColorPrimaries as i32) as i32 as avifBool;
                baseGammaToLinear = avifTransferCharacteristicsGetGammaToLinearFunction(
                    baseTransferCharacteristics,
                ) as Option<unsafe extern "C" fn(f32) -> f32>;
                altGammaToLinear =
                    avifTransferCharacteristicsGetGammaToLinearFunction(altTransferCharacteristics)
                        as Option<unsafe extern "C" fn(f32) -> f32>;
                yCoeffs = [0.; 3];
                avifColorPrimariesComputeYCoeffs(gainMapMathPrimaries, yCoeffs.as_mut_ptr());
                rgbConversionCoeffs = [[0.; 3]; 3];
                if colorSpacesDiffer != 0 {
                    if (*gainMap).useBaseColorSpace != 0 {
                        if avifColorPrimariesComputeRGBToRGBMatrix(
                            altColorPrimaries,
                            baseColorPrimaries,
                            rgbConversionCoeffs.as_mut_ptr(),
                        ) == 0
                        {
                            avifDiagnosticsPrintf(
                                diag,
                                c"Unsupported RGB color space conversion".as_ptr(),
                            );
                            res = AVIF_RESULT_NOT_IMPLEMENTED;
                            current_block = 4;
                        } else {
                            current_block = 5;
                        }
                    } else if avifColorPrimariesComputeRGBToRGBMatrix(
                        baseColorPrimaries,
                        altColorPrimaries,
                        rgbConversionCoeffs.as_mut_ptr(),
                    ) == 0
                    {
                        avifDiagnosticsPrintf(
                            diag,
                            c"Unsupported RGB color space conversion".as_ptr(),
                        );
                        res = AVIF_RESULT_NOT_IMPLEMENTED;
                        current_block = 4;
                    } else {
                        current_block = 5;
                    }
                } else {
                    current_block = 5;
                }
                match current_block {
                    4 => {}
                    _ => {
                        baseOffset = [
                            avifSignedFractionToFloat((*gainMap).baseOffset[0]),
                            avifSignedFractionToFloat((*gainMap).baseOffset[1]),
                            avifSignedFractionToFloat((*gainMap).baseOffset[2]),
                        ];
                        alternateOffset = [
                            avifSignedFractionToFloat((*gainMap).alternateOffset[0]),
                            avifSignedFractionToFloat((*gainMap).alternateOffset[1]),
                            avifSignedFractionToFloat((*gainMap).alternateOffset[2]),
                        ];
                        if colorSpacesDiffer != 0 {
                            let mut rgba: [f32; 4] = [0.0f32, 0., 0., 0.];
                            let mut channelMin: [f32; 3] = [0.0f32, 0., 0.];
                            let mut j: u32 = 0;
                            while j < height {
                                let mut i: u32 = 0;
                                while i < width {
                                    avifGetRGBAPixel(
                                        if (*gainMap).useBaseColorSpace != 0 {
                                            altRgbImage
                                        } else {
                                            baseRgbImage
                                        },
                                        i,
                                        j,
                                        if (*gainMap).useBaseColorSpace != 0 {
                                            &mut altRGBInfo
                                        } else {
                                            &mut baseRGBInfo
                                        },
                                        rgba.as_mut_ptr(),
                                    );
                                    let mut c_0: i32 = 0;
                                    while c_0 < 3 {
                                        if (*gainMap).useBaseColorSpace != 0 {
                                            rgba[c_0 as usize] = altGammaToLinear
                                                .expect("non-null function pointer")(
                                                rgba[c_0 as usize],
                                            );
                                        } else {
                                            rgba[c_0 as usize] = baseGammaToLinear
                                                .expect("non-null function pointer")(
                                                rgba[c_0 as usize],
                                            );
                                        }
                                        c_0 += 1;
                                    }
                                    avifLinearRGBConvertColorSpace(
                                        rgba.as_mut_ptr(),
                                        rgbConversionCoeffs.as_mut_ptr(),
                                    );
                                    let mut c_1: i32 = 0;
                                    while c_1 < 3 {
                                        channelMin[c_1 as usize] =
                                            if channelMin[c_1 as usize] < rgba[c_1 as usize] {
                                                channelMin[c_1 as usize]
                                            } else {
                                                rgba[c_1 as usize]
                                            };
                                        c_1 += 1;
                                    }
                                    i = i.wrapping_add(1);
                                }
                                j = j.wrapping_add(1);
                            }
                            let mut c_2: i32 = 0;
                            while c_2 < 3 {
                                let maxOffset: f32 = 0.1f32;
                                if channelMin[c_2 as usize] < -kEpsilon {
                                    if (*gainMap).useBaseColorSpace != 0 {
                                        alternateOffset[c_2 as usize] = if alternateOffset
                                            [c_2 as usize]
                                            - channelMin[c_2 as usize]
                                            < maxOffset
                                        {
                                            alternateOffset[c_2 as usize] - channelMin[c_2 as usize]
                                        } else {
                                            maxOffset
                                        };
                                    } else {
                                        baseOffset[c_2 as usize] = if baseOffset[c_2 as usize]
                                            - channelMin[c_2 as usize]
                                            < maxOffset
                                        {
                                            baseOffset[c_2 as usize] - channelMin[c_2 as usize]
                                        } else {
                                            maxOffset
                                        };
                                    }
                                }
                                c_2 += 1;
                            }
                        }
                        baseMax = 1.0f32;
                        altMax = 1.0f32;
                        let mut j_0: u32 = 0;
                        while j_0 < height {
                            let mut i_0: u32 = 0;
                            while i_0 < width {
                                let mut baseRGBA: [f32; 4] = [0.; 4];
                                avifGetRGBAPixel(
                                    baseRgbImage,
                                    i_0,
                                    j_0,
                                    &baseRGBInfo,
                                    baseRGBA.as_mut_ptr(),
                                );
                                let mut altRGBA: [f32; 4] = [0.; 4];
                                avifGetRGBAPixel(
                                    altRgbImage,
                                    i_0,
                                    j_0,
                                    &altRGBInfo,
                                    altRGBA.as_mut_ptr(),
                                );
                                let mut c_3: i32 = 0;
                                while c_3 < 3 {
                                    baseRGBA[c_3 as usize] = baseGammaToLinear
                                        .expect("non-null function pointer")(
                                        baseRGBA[c_3 as usize],
                                    );
                                    altRGBA[c_3 as usize] = altGammaToLinear
                                        .expect("non-null function pointer")(
                                        altRGBA[c_3 as usize]
                                    );
                                    c_3 += 1;
                                }
                                if colorSpacesDiffer != 0 {
                                    if (*gainMap).useBaseColorSpace != 0 {
                                        avifLinearRGBConvertColorSpace(
                                            altRGBA.as_mut_ptr(),
                                            rgbConversionCoeffs.as_mut_ptr(),
                                        );
                                    } else {
                                        avifLinearRGBConvertColorSpace(
                                            baseRGBA.as_mut_ptr(),
                                            rgbConversionCoeffs.as_mut_ptr(),
                                        );
                                    }
                                }
                                let mut c_4: i32 = 0;
                                while c_4 < numGainMapChannels {
                                    let mut base: f32 = baseRGBA[c_4 as usize];
                                    let mut alt: f32 = altRGBA[c_4 as usize];
                                    if singleChannel != 0 {
                                        base = yCoeffs[0] * baseRGBA[0]
                                            + yCoeffs[1] * baseRGBA[1]
                                            + yCoeffs[2] * baseRGBA[2];
                                        alt = yCoeffs[0] * altRGBA[0]
                                            + yCoeffs[1] * altRGBA[1]
                                            + yCoeffs[2] * altRGBA[2];
                                    }
                                    if base > baseMax {
                                        baseMax = base;
                                    }
                                    if alt > altMax {
                                        altMax = alt;
                                    }
                                    let ratio: f32 = (alt + alternateOffset[c_4 as usize])
                                        / (base + baseOffset[c_4 as usize]);
                                    let ratioLog2: f32 =
                                        log2f(if ratio > kEpsilon { ratio } else { kEpsilon });
                                    *gainMapF[c_4 as usize].add(
                                        (j_0 as usize)
                                            .wrapping_mul(width as usize)
                                            .wrapping_add(i_0 as usize),
                                    ) = ratioLog2;
                                    c_4 += 1;
                                }
                                i_0 = i_0.wrapping_add(1);
                            }
                            j_0 = j_0.wrapping_add(1);
                        }
                        baseHeadroom = log2f(if baseMax > kEpsilon {
                            baseMax
                        } else {
                            kEpsilon
                        }) as f64;
                        alternateHeadroom =
                            log2f(if altMax > kEpsilon { altMax } else { kEpsilon }) as f64;
                        if avifDoubleToUnsignedFraction(
                            baseHeadroom,
                            &mut (*gainMap).baseHdrHeadroom,
                        ) == 0
                            || avifDoubleToUnsignedFraction(
                                alternateHeadroom,
                                &mut (*gainMap).alternateHdrHeadroom,
                            ) == 0
                        {
                            res = AVIF_RESULT_INVALID_ARGUMENT;
                        } else {
                            if alternateHeadroom < baseHeadroom {
                                let mut c_5: i32 = 0;
                                while c_5 < numGainMapChannels {
                                    let mut j_1: u32 = 0;
                                    while j_1 < height {
                                        let mut i_1: u32 = 0;
                                        while i_1 < width {
                                            *gainMapF[c_5 as usize].add(
                                                (j_1 as usize)
                                                    .wrapping_mul(width as usize)
                                                    .wrapping_add(i_1 as usize),
                                            ) *= -1.0f32;
                                            i_1 = i_1.wrapping_add(1);
                                        }
                                        j_1 = j_1.wrapping_add(1);
                                    }
                                    c_5 += 1;
                                }
                            }
                            gainMapMinLog2 = [0.0f32, 0.0f32, 0.0f32];
                            gainMapMaxLog2 = [0.0f32, 0.0f32, 0.0f32];
                            let mut c_6: i32 = 0;
                            loop {
                                if (c_6 >= numGainMapChannels) {
                                    current_block = 6;
                                    break;
                                }
                                res = avifFindMinMaxWithoutOutliers(
                                    gainMapF[c_6 as usize],
                                    numPixels,
                                    gainMapMinLog2.as_mut_ptr().offset(c_6 as isize),
                                    gainMapMaxLog2.as_mut_ptr().offset(c_6 as isize),
                                );
                                if res != AVIF_RESULT_OK {
                                    current_block = 4;
                                    break;
                                }
                                c_6 += 1;
                            }
                            match current_block {
                                4 => {}
                                _ => {
                                    let mut c_7: i32 = 0;
                                    loop {
                                        if (c_7 >= 3) {
                                            current_block = 7;
                                            break;
                                        }
                                        if avifDoubleToSignedFraction(
                                            gainMapMinLog2[(if singleChannel != 0 {
                                                0
                                            } else {
                                                c_7
                                            })
                                                as usize]
                                                as f64,
                                            (*gainMap).gainMapMin.as_mut_ptr().offset(c_7 as isize),
                                        ) == 0
                                            || avifDoubleToSignedFraction(
                                                gainMapMaxLog2[(if singleChannel != 0 {
                                                    0
                                                } else {
                                                    c_7
                                                })
                                                    as usize]
                                                    as f64,
                                                (*gainMap)
                                                    .gainMapMax
                                                    .as_mut_ptr()
                                                    .offset(c_7 as isize),
                                            ) == 0
                                            || avifDoubleToSignedFraction(
                                                alternateOffset[c_7 as usize] as f64,
                                                (*gainMap)
                                                    .alternateOffset
                                                    .as_mut_ptr()
                                                    .offset(c_7 as isize),
                                            ) == 0
                                            || avifDoubleToSignedFraction(
                                                baseOffset[c_7 as usize] as f64,
                                                (*gainMap)
                                                    .baseOffset
                                                    .as_mut_ptr()
                                                    .offset(c_7 as isize),
                                            ) == 0
                                        {
                                            res = AVIF_RESULT_INVALID_ARGUMENT;
                                            current_block = 4;
                                            break;
                                        } else {
                                            c_7 += 1;
                                        }
                                    }
                                    match current_block {
                                        4 => {}
                                        _ => {
                                            let mut c_8: i32 = 0;
                                            while c_8 < numGainMapChannels {
                                                let range: f32 = if gainMapMaxLog2[c_8 as usize]
                                                    - gainMapMinLog2[c_8 as usize]
                                                    > 0.0f32
                                                {
                                                    gainMapMaxLog2[c_8 as usize]
                                                        - gainMapMinLog2[c_8 as usize]
                                                } else {
                                                    0.0f32
                                                };
                                                if range == 0.0f32 {
                                                    let mut j_2: u32 = 0;
                                                    while j_2 < height {
                                                        let mut i_2: u32 = 0;
                                                        while i_2 < width {
                                                            *gainMapF[c_8 as usize].add(
                                                                (j_2 as usize)
                                                                    .wrapping_mul(width as usize)
                                                                    .wrapping_add(i_2 as usize),
                                                            ) = 0.0f32;
                                                            i_2 = i_2.wrapping_add(1);
                                                        }
                                                        j_2 = j_2.wrapping_add(1);
                                                    }
                                                } else {
                                                    let gainMapGamma: f32 =
                                                        avifUnsignedFractionToFloat(
                                                            (*gainMap).gainMapGamma[c_8 as usize],
                                                        );
                                                    let mut j_3: u32 = 0;
                                                    while j_3 < height {
                                                        let mut i_3: u32 = 0;
                                                        while i_3 < width {
                                                            let mut v: f32 =
                                                                *gainMapF[c_8 as usize].add(
                                                                    (j_3 as usize)
                                                                        .wrapping_mul(
                                                                            width as usize,
                                                                        )
                                                                        .wrapping_add(i_3 as usize),
                                                                );
                                                            v = if v < gainMapMinLog2[c_8 as usize]
                                                            {
                                                                gainMapMinLog2[c_8 as usize]
                                                            } else if gainMapMaxLog2[c_8 as usize]
                                                                < v
                                                            {
                                                                gainMapMaxLog2[c_8 as usize]
                                                            } else {
                                                                v
                                                            };
                                                            v = powf(
                                                                (v - gainMapMinLog2[c_8 as usize])
                                                                    / range,
                                                                gainMapGamma,
                                                            );
                                                            *gainMapF[c_8 as usize].add(
                                                                (j_3 as usize)
                                                                    .wrapping_mul(width as usize)
                                                                    .wrapping_add(i_3 as usize),
                                                            ) = avifNanSafeClamp(v);
                                                            i_3 = i_3.wrapping_add(1);
                                                        }
                                                        j_3 = j_3.wrapping_add(1);
                                                    }
                                                }
                                                c_8 += 1;
                                            }
                                            requestedWidth = (*gainMapImage).width;
                                            requestedHeight = (*gainMapImage).height;
                                            (*gainMapImage).width = width;
                                            (*gainMapImage).height = height;
                                            avifImageFreePlanes(gainMapImage, AVIF_PLANES_ALL);
                                            avifRGBImageSetDefaults(&mut gainMapRGB, gainMapImage);
                                            res = avifRGBImageAllocatePixels(&mut gainMapRGB);
                                            if (res == AVIF_RESULT_OK) {
                                                gainMapRGBInfo = avifRGBColorSpaceInfo {
                                                    channelBytes: 0,
                                                    pixelBytes: 0,
                                                    offsetBytesR: 0,
                                                    offsetBytesG: 0,
                                                    offsetBytesB: 0,
                                                    offsetBytesA: 0,
                                                    offsetBytesGray: 0,
                                                    maxChannel: 0,
                                                    maxChannelF: 0.,
                                                };
                                                if avifGetRGBColorSpaceInfo(
                                                    &gainMapRGB,
                                                    &mut gainMapRGBInfo,
                                                ) == 0
                                                {
                                                    avifDiagnosticsPrintf(
                                                        diag,
                                                        c"Unsupported RGB color space".as_ptr(),
                                                    );
                                                    res = AVIF_RESULT_NOT_IMPLEMENTED;
                                                } else {
                                                    let mut j_4: u32 = 0;
                                                    while j_4 < height {
                                                        let mut i_4: u32 = 0;
                                                        while i_4 < width {
                                                            let offset: usize = (j_4 as usize)
                                                                .wrapping_mul(width as usize)
                                                                .wrapping_add(i_4 as usize);
                                                            let r: f32 = *gainMapF[0].add(offset);
                                                            let g: f32 = if singleChannel != 0 {
                                                                r
                                                            } else {
                                                                *gainMapF[1].add(offset)
                                                            };
                                                            let b: f32 = if singleChannel != 0 {
                                                                r
                                                            } else {
                                                                *gainMapF[2].add(offset)
                                                            };
                                                            let rgbaPixel: [f32; 4] =
                                                                [r, g, b, 1.0f32];
                                                            avifSetRGBAPixel(
                                                                &gainMapRGB,
                                                                i_4,
                                                                j_4,
                                                                &gainMapRGBInfo,
                                                                rgbaPixel.as_ptr(),
                                                            );
                                                            i_4 = i_4.wrapping_add(1);
                                                        }
                                                        j_4 = j_4.wrapping_add(1);
                                                    }
                                                    res = avifImageRGBToYUV(
                                                        gainMapImage,
                                                        &gainMapRGB,
                                                    );
                                                    if (res == AVIF_RESULT_OK) {
                                                        if requestedWidth != (*gainMapImage).width
                                                            || requestedHeight
                                                                != (*gainMapImage).height
                                                        {
                                                            res = avifImageScale(
                                                                (*gainMap).image as *mut avifImage,
                                                                requestedWidth,
                                                                requestedHeight,
                                                                diag,
                                                            );
                                                            res != AVIF_RESULT_OK;
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    let mut c_9: i32 = 0;
    while c_9 < 3 {
        avifFree(gainMapF[c_9 as usize] as *mut core::ffi::c_void);
        c_9 += 1;
    }
    avifRGBImageFreePixels(&mut gainMapRGB);
    if res != AVIF_RESULT_OK {
        avifImageFreePlanes(gainMapImage, AVIF_PLANES_ALL);
    }
    res
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifImageComputeGainMap"
)]
pub unsafe extern "C" fn avifImageComputeGainMap(
    baseImage: *const avifImage,
    altImage: *const avifImage,
    gainMap: *mut avifGainMap,
    diag: *mut avifDiagnostics,
) -> avifResult {
    avifDiagnosticsClearError(diag);
    if baseImage.is_null() || altImage.is_null() || gainMap.is_null() {
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    if (*baseImage).icc.size > 0 || (*altImage).icc.size > 0 {
        avifDiagnosticsPrintf(
            diag,
            c"Computing gain maps for images with ICC profiles is not supported".as_ptr(),
        );
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    if (*baseImage).width != (*altImage).width || (*baseImage).height != (*altImage).height {
        avifDiagnosticsPrintf(
            diag,
            c"Image dimensions don't match, got %dx%d and %dx%d".as_ptr(),
            (*baseImage).width,
            (*baseImage).height,
            (*altImage).width,
            (*altImage).height,
        );
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    let mut res: avifResult = AVIF_RESULT_OK;
    let mut baseImageRgb: avifRGBImage = avifRGBImage {
        width: 0,
        height: 0,
        depth: 0,
        format: AVIF_RGB_FORMAT_RGB,
        chromaUpsampling: AVIF_CHROMA_UPSAMPLING_AUTOMATIC,
        chromaDownsampling: AVIF_CHROMA_DOWNSAMPLING_AUTOMATIC,
        avoidLibYUV: 0,
        ignoreAlpha: 0,
        alphaPremultiplied: 0,
        isFloat: 0,
        maxThreads: 0,
        pixels: core::ptr::null_mut(),
        rowBytes: 0,
    };
    avifRGBImageSetDefaults(&mut baseImageRgb, baseImage);
    let mut altImageRgb: avifRGBImage = avifRGBImage {
        width: 0,
        height: 0,
        depth: 0,
        format: AVIF_RGB_FORMAT_RGB,
        chromaUpsampling: AVIF_CHROMA_UPSAMPLING_AUTOMATIC,
        chromaDownsampling: AVIF_CHROMA_DOWNSAMPLING_AUTOMATIC,
        avoidLibYUV: 0,
        ignoreAlpha: 0,
        alphaPremultiplied: 0,
        isFloat: 0,
        maxThreads: 0,
        pixels: core::ptr::null_mut(),
        rowBytes: 0,
    };
    avifRGBImageSetDefaults(&mut altImageRgb, altImage);
    let result__: avifResult = avifRGBImageAllocatePixels(&mut baseImageRgb);
    if result__ != AVIF_RESULT_OK {
        return result__;
    }
    res = avifImageYUVToRGB(baseImage, &mut baseImageRgb);
    if (res == AVIF_RESULT_OK) {
        res = avifRGBImageAllocatePixels(&mut altImageRgb);
        if (res == AVIF_RESULT_OK) {
            res = avifImageYUVToRGB(altImage, &mut altImageRgb);
            if (res == AVIF_RESULT_OK) {
                res = avifRGBImageComputeGainMap(
                    &baseImageRgb,
                    (*baseImage).colorPrimaries,
                    (*baseImage).transferCharacteristics,
                    &altImageRgb,
                    (*altImage).colorPrimaries,
                    (*altImage).transferCharacteristics,
                    gainMap,
                    diag,
                );
                if (res == AVIF_RESULT_OK) {
                    let result___0: avifResult = avifRWDataSet(
                        &mut (*gainMap).altICC,
                        (*altImage).icc.data,
                        (*altImage).icc.size,
                    );
                    if result___0 != AVIF_RESULT_OK {
                        return result___0;
                    }
                    (*gainMap).altColorPrimaries = (*altImage).colorPrimaries;
                    (*gainMap).altTransferCharacteristics = (*altImage).transferCharacteristics;
                    (*gainMap).altMatrixCoefficients = (*altImage).matrixCoefficients;
                    (*gainMap).altDepth = (*altImage).depth;
                    (*gainMap).altPlaneCount = (if (*altImage).yuvFormat == AVIF_PIXEL_FORMAT_YUV400
                    {
                        1
                    } else {
                        3
                    }) as u32;
                    (*gainMap).altCLLI = (*altImage).clli;
                }
            }
        }
    }
    avifRGBImageFreePixels(&mut baseImageRgb);
    avifRGBImageFreePixels(&mut altImageRgb);
    res
}
