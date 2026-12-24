// Copyright 2022 Google LLC
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/reformat_libsharpyuv.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::types::*;

extern "C" {
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_SharpYuvOptionsInitInternal")]
    fn SharpYuvOptionsInitInternal(
        _: *const SharpYuvConversionMatrix,
        _: *mut SharpYuvOptions,
        _: i32,
    ) -> i32;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_SharpYuvConvertWithOptions")]
    fn SharpYuvConvertWithOptions(
        r_ptr: *const core::ffi::c_void,
        g_ptr: *const core::ffi::c_void,
        b_ptr: *const core::ffi::c_void,
        rgb_step: i32,
        rgb_stride: i32,
        rgb_bit_depth: i32,
        y_ptr: *mut core::ffi::c_void,
        y_stride: i32,
        u_ptr: *mut core::ffi::c_void,
        u_stride: i32,
        v_ptr: *mut core::ffi::c_void,
        v_stride: i32,
        yuv_bit_depth: i32,
        width: i32,
        height: i32,
        options: *const SharpYuvOptions,
    ) -> i32;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_SharpYuvComputeConversionMatrix")]
    fn SharpYuvComputeConversionMatrix(
        yuv_color_space: *const SharpYuvColorSpace,
        matrix: *mut SharpYuvConversionMatrix,
    );
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct SharpYuvOptions {
    pub yuv_matrix: *const SharpYuvConversionMatrix,
    pub transfer_type: SharpYuvTransferFunctionType,
}
pub type SharpYuvTransferFunctionType = u32;
pub const kSharpYuvTransferFunctionNum: SharpYuvTransferFunctionType = 19;
pub const kSharpYuvTransferFunctionHlg: SharpYuvTransferFunctionType = 18;
pub const kSharpYuvTransferFunctionSmpte428: SharpYuvTransferFunctionType = 17;
pub const kSharpYuvTransferFunctionSmpte2084: SharpYuvTransferFunctionType = 16;
pub const kSharpYuvTransferFunctionBt2020_12Bit: SharpYuvTransferFunctionType = 15;
pub const kSharpYuvTransferFunctionBt2020_10Bit: SharpYuvTransferFunctionType = 14;
pub const kSharpYuvTransferFunctionSrgb: SharpYuvTransferFunctionType = 13;
pub const kSharpYuvTransferFunctionBt1361: SharpYuvTransferFunctionType = 12;
pub const kSharpYuvTransferFunctionIec61966: SharpYuvTransferFunctionType = 11;
pub const kSharpYuvTransferFunctionLog100_Sqrt10: SharpYuvTransferFunctionType = 10;
pub const kSharpYuvTransferFunctionLog100: SharpYuvTransferFunctionType = 9;
pub const kSharpYuvTransferFunctionLinear: SharpYuvTransferFunctionType = 8;
pub const kSharpYuvTransferFunctionSmpte240: SharpYuvTransferFunctionType = 7;
pub const kSharpYuvTransferFunctionBt601: SharpYuvTransferFunctionType = 6;
pub const kSharpYuvTransferFunctionBt470Bg: SharpYuvTransferFunctionType = 5;
pub const kSharpYuvTransferFunctionBt470M: SharpYuvTransferFunctionType = 4;
pub const kSharpYuvTransferFunctionBt709: SharpYuvTransferFunctionType = 1;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct SharpYuvConversionMatrix {
    pub rgb_to_y: [i32; 4],
    pub rgb_to_u: [i32; 4],
    pub rgb_to_v: [i32; 4],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct SharpYuvColorSpace {
    pub kr: f32,
    pub kb: f32,
    pub bit_depth: i32,
    pub range: SharpYuvRange,
}
pub type SharpYuvRange = u32;
pub const kSharpYuvRangeLimited: SharpYuvRange = 1;
pub const kSharpYuvRangeFull: SharpYuvRange = 0;
pub const SHARPYUV_VERSION: i32 = (0 as i32)
    << 24 as i32 | (4 as i32) << 16 as i32
    | 2 as i32;
#[inline]
unsafe extern "C" fn SharpYuvOptionsInit(
    mut yuv_matrix: *const SharpYuvConversionMatrix,
    mut options: *mut SharpYuvOptions,
) -> i32 {
    return SharpYuvOptionsInitInternal(yuv_matrix, options, SHARPYUV_VERSION);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageRGBToYUVLibSharpYUV")]
pub unsafe extern "C" fn avifImageRGBToYUVLibSharpYUV(
    mut image: *mut avifImage,
    mut rgb: *const avifRGBImage,
    mut state: *const avifReformatState,
) -> avifResult {
    if (*rgb).width > i32::MAX as u32 || (*rgb).height > i32::MAX as u32
        || (*rgb).rowBytes > i32::MAX as u32
        || (*image).yuvRowBytes[AVIF_CHAN_Y as i32 as usize]
            > i32::MAX as u32
    {
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    let colorSpace: SharpYuvColorSpace = {
        let mut init = SharpYuvColorSpace {
            kr: (*state).yuv.kr,
            kb: (*state).yuv.kb,
            bit_depth: (*image).depth as i32,
            range: (if (*state).yuv.range as u32
                == AVIF_RANGE_LIMITED as i32 as u32
            {
                kSharpYuvRangeLimited as i32
            } else {
                kSharpYuvRangeFull as i32
            }) as SharpYuvRange,
        };
        init
    };
    let mut matrix: SharpYuvConversionMatrix = SharpYuvConversionMatrix {
        rgb_to_y: [0; 4],
        rgb_to_u: [0; 4],
        rgb_to_v: [0; 4],
    };
    SharpYuvComputeConversionMatrix(&colorSpace, &mut matrix);
    let mut options: SharpYuvOptions = SharpYuvOptions {
        yuv_matrix: 0 as *const SharpYuvConversionMatrix,
        transfer_type: 0 as SharpYuvTransferFunctionType,
    };
    SharpYuvOptionsInit(&mut matrix, &mut options);
    if (*image).transferCharacteristics as i32
        != AVIF_TRANSFER_CHARACTERISTICS_UNSPECIFIED as i32
    {
        options.transfer_type = (*image).transferCharacteristics
            as SharpYuvTransferFunctionType;
    }
    let sharpyuvRes: i32 = SharpYuvConvertWithOptions(
        &mut *((*rgb).pixels).offset((*state).rgb.offsetBytesR as isize) as *mut u8
            as *const core::ffi::c_void,
        &mut *((*rgb).pixels).offset((*state).rgb.offsetBytesG as isize) as *mut u8
            as *const core::ffi::c_void,
        &mut *((*rgb).pixels).offset((*state).rgb.offsetBytesB as isize) as *mut u8
            as *const core::ffi::c_void,
        (*state).rgb.pixelBytes as i32,
        (*rgb).rowBytes as i32,
        (*rgb).depth as i32,
        (*image).yuvPlanes[AVIF_CHAN_Y as i32 as usize]
            as *mut core::ffi::c_void,
        (*image).yuvRowBytes[AVIF_CHAN_Y as i32 as usize]
            as i32,
        (*image).yuvPlanes[AVIF_CHAN_U as i32 as usize]
            as *mut core::ffi::c_void,
        (*image).yuvRowBytes[AVIF_CHAN_U as i32 as usize]
            as i32,
        (*image).yuvPlanes[AVIF_CHAN_V as i32 as usize]
            as *mut core::ffi::c_void,
        (*image).yuvRowBytes[AVIF_CHAN_V as i32 as usize]
            as i32,
        (*image).depth as i32,
        (*rgb).width as i32,
        (*rgb).height as i32,
        &mut options,
    ) as i32;
    if sharpyuvRes == 0 {
        return AVIF_RESULT_REFORMAT_FAILED;
    }
    return AVIF_RESULT_OK;
}
