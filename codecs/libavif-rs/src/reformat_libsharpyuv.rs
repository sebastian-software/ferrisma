// Copyright 2022 Google LLC
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/reformat_libsharpyuv.c.
// Pointer validity and bounds follow the original headers.

use sharpyuv::{
    kSharpYuvRangeFull, kSharpYuvRangeLimited, SharpYuvColorSpace, SharpYuvComputeConversionMatrix,
    SharpYuvConversionMatrix, SharpYuvConvertWithOptions, SharpYuvOptions, SharpYuvOptionsInit,
    SharpYuvTransferFunctionType,
};

use crate::types::*;

pub unsafe fn avifImageRGBToYUVLibSharpYUV(
    image: *mut avifImage,
    rgb: *const avifRGBImage,
    state: *const avifReformatState,
) -> avifResult {
    if (*rgb).width > i32::MAX as u32
        || (*rgb).height > i32::MAX as u32
        || (*rgb).rowBytes > i32::MAX as u32
        || (*image).yuvRowBytes[AVIF_CHAN_Y as i32 as usize] > i32::MAX as u32
    {
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    let colorSpace: SharpYuvColorSpace = SharpYuvColorSpace {
        kr: (*state).yuv.kr,
        kb: (*state).yuv.kb,
        bit_depth: (*image).depth as i32,
        range: if (*state).yuv.range == AVIF_RANGE_LIMITED {
            kSharpYuvRangeLimited
        } else {
            kSharpYuvRangeFull
        },
    };
    let mut matrix: SharpYuvConversionMatrix = SharpYuvConversionMatrix {
        rgb_to_y: [0; 4],
        rgb_to_u: [0; 4],
        rgb_to_v: [0; 4],
    };
    SharpYuvComputeConversionMatrix(&colorSpace, &mut matrix);
    let mut options: SharpYuvOptions = SharpYuvOptions {
        yuv_matrix: core::ptr::null(),
        transfer_type: 0 as SharpYuvTransferFunctionType,
    };
    SharpYuvOptionsInit(&matrix, &mut options);
    if (*image).transferCharacteristics != AVIF_TRANSFER_CHARACTERISTICS_UNSPECIFIED {
        options.transfer_type = (*image).transferCharacteristics as SharpYuvTransferFunctionType;
    }
    let sharpyuvRes: i32 = SharpYuvConvertWithOptions(
        (*rgb).pixels.offset((*state).rgb.offsetBytesR as isize) as *const core::ffi::c_void,
        (*rgb).pixels.offset((*state).rgb.offsetBytesG as isize) as *const core::ffi::c_void,
        (*rgb).pixels.offset((*state).rgb.offsetBytesB as isize) as *const core::ffi::c_void,
        (*state).rgb.pixelBytes as i32,
        (*rgb).rowBytes as i32,
        (*rgb).depth as i32,
        (*image).yuvPlanes[AVIF_CHAN_Y as i32 as usize] as *mut core::ffi::c_void,
        (*image).yuvRowBytes[AVIF_CHAN_Y as i32 as usize] as i32,
        (*image).yuvPlanes[AVIF_CHAN_U as i32 as usize] as *mut core::ffi::c_void,
        (*image).yuvRowBytes[AVIF_CHAN_U as i32 as usize] as i32,
        (*image).yuvPlanes[AVIF_CHAN_V as i32 as usize] as *mut core::ffi::c_void,
        (*image).yuvRowBytes[AVIF_CHAN_V as i32 as usize] as i32,
        (*image).depth as i32,
        (*rgb).width as i32,
        (*rgb).height as i32,
        &options,
    );
    if sharpyuvRes == 0 {
        return AVIF_RESULT_REFORMAT_FAILED;
    }
    AVIF_RESULT_OK
}
