// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/codec_dav1d.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::avif::avifImageFreePlanes;
use crate::mem::{avifCalloc, avifFree};
use crate::types::*;
use dav1d::types::{Dav1dContext, Dav1dData, Dav1dPicture, Dav1dSettings};
use dav1d::{
    dav1d_close, dav1d_data_unref, dav1d_data_wrap, dav1d_default_settings, dav1d_get_picture,
    dav1d_open, dav1d_picture_unref, dav1d_send_data, dav1d_version,
};

extern "C" {
    fn vsnprintf(
        __str: *mut core::ffi::c_char,
        __size: usize,
        __format: *const core::ffi::c_char,
        _: core::ffi::VaList,
    ) -> i32;
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifCodecInternal {
    pub dav1dContext: *mut Dav1dContext,
    pub dav1dPicture: Dav1dPicture,
    pub hasPicture: avifBool,
    pub colorRange: avifRange,
}
#[inline(always)]
unsafe fn codecInternal(codec: *mut avifCodec) -> *mut avifCodecInternal {
    (*codec).internal.cast()
}
unsafe extern "C" fn avifDav1dFreeCallback(buf: *const u8, cookie: *mut core::ffi::c_void) {}
unsafe extern "C" fn avifDav1dLogCallback(
    cookie: *mut core::ffi::c_void,
    format: *const core::ffi::c_char,
    ap: core::ffi::VaList,
) {
    let codec: *mut avifCodec = cookie as *mut avifCodec;
    vsnprintf(
        (*(*codec).diag).error.as_mut_ptr(),
        AVIF_DIAGNOSTICS_ERROR_BUFFER_SIZE as usize,
        format,
        ap,
    );
}
unsafe extern "C" fn dav1dCodecDestroyInternal(codec: *mut avifCodec) {
    if (*codecInternal(codec)).hasPicture != 0 {
        dav1d_picture_unref(&mut (*codecInternal(codec)).dav1dPicture);
    }
    if !((*codecInternal(codec)).dav1dContext).is_null() {
        dav1d_close(&mut (*codecInternal(codec)).dav1dContext);
    }
    avifFree((*codec).internal as *mut core::ffi::c_void);
}
unsafe extern "C" fn dav1dCodecGetNextImage(
    codec: *mut avifCodec,
    sample: *const avifDecodeSample,
    alpha: avifBool,
    isLimitedRangeAlpha: *mut avifBool,
    image: *mut avifImage,
) -> avifBool {
    if (*codecInternal(codec)).dav1dContext.is_null() {
        let mut dav1dSettings: Dav1dSettings = core::mem::zeroed();
        dav1d_default_settings(&mut dav1dSettings);
        dav1dSettings.max_frame_delay = 1;
        dav1dSettings.n_threads = if (*codec).maxThreads < 1 {
            1
        } else if (256) < (*codec).maxThreads {
            256
        } else {
            (*codec).maxThreads
        };
        dav1dSettings.frame_size_limit = (if (size_of::<usize>()) < 8 {
            if (*codec).imageSizeLimit < (8192 * 8192) {
                (*codec).imageSizeLimit
            } else {
                (8192 * 8192)
            }
        } else {
            (*codec).imageSizeLimit
        }) as u32;
        dav1dSettings.logger.cookie = codec as *mut core::ffi::c_void;
        dav1dSettings.logger.callback = Some(avifDav1dLogCallback);
        dav1dSettings.operating_point = (*codec).operatingPoint as i32;
        dav1dSettings.all_layers = (*codec).allLayers;
        if dav1d_open(&mut (*codecInternal(codec)).dav1dContext, &dav1dSettings) != 0 {
            return AVIF_FALSE;
        }
    }
    let mut gotPicture: avifBool = AVIF_FALSE;
    let mut nextFrame: Dav1dPicture = core::mem::zeroed();
    let mut dav1dData: Dav1dData = core::mem::zeroed();
    if dav1d_data_wrap(
        &mut dav1dData,
        (*sample).data.data,
        (*sample).data.size,
        Some(avifDav1dFreeCallback),
        core::ptr::null_mut(),
    ) != 0
    {
        return AVIF_FALSE;
    }
    let mut res: i32 = 0;
    loop {
        if !dav1dData.data.is_null() {
            res = dav1d_send_data((*codecInternal(codec)).dav1dContext, &mut dav1dData);
            if res < 0 && res != -libc::EAGAIN {
                dav1d_data_unref(&mut dav1dData);
                return AVIF_FALSE;
            }
        }
        res = dav1d_get_picture((*codecInternal(codec)).dav1dContext, &mut nextFrame);
        if res == -libc::EAGAIN {
            if !dav1dData.data.is_null() {
                continue;
            }
            return AVIF_FALSE;
        } else if res < 0 {
            if !dav1dData.data.is_null() {
                dav1d_data_unref(&mut dav1dData);
            }
            return AVIF_FALSE;
        } else if (*sample).spatialID as i32 != AVIF_SPATIAL_ID_UNSET
            && (*sample).spatialID as i32 != (*nextFrame.frame_hdr).spatial_id as i32
        {
            dav1d_picture_unref(&mut nextFrame);
        } else {
            gotPicture = AVIF_TRUE;
            break;
        }
    }
    if !dav1dData.data.is_null() {
        dav1d_data_unref(&mut dav1dData);
    }
    let mut bufferedFrame: Dav1dPicture = core::mem::zeroed();
    loop {
        res = dav1d_get_picture((*codecInternal(codec)).dav1dContext, &mut bufferedFrame);
        if res < 0 {
            if res != -libc::EAGAIN {
                if gotPicture != 0 {
                    dav1d_picture_unref(&mut nextFrame);
                }
                return AVIF_FALSE;
            }
        } else {
            dav1d_picture_unref(&mut bufferedFrame);
        }
        if (res != 0) {
            break;
        }
    }
    if gotPicture != 0 {
        dav1d_picture_unref(&mut (*codecInternal(codec)).dav1dPicture);
        (*codecInternal(codec)).dav1dPicture = nextFrame;
        (*codecInternal(codec)).colorRange =
            (if (*(*codecInternal(codec)).dav1dPicture.seq_hdr).color_range as i32 != 0 {
                AVIF_RANGE_FULL as i32
            } else {
                AVIF_RANGE_LIMITED as i32
            }) as avifRange;
        (*codecInternal(codec)).hasPicture = AVIF_TRUE;
    } else if alpha != 0 && (*codecInternal(codec)).hasPicture != 0 {
    } else {
        return AVIF_FALSE;
    }
    let dav1dImage: *mut Dav1dPicture = &mut (*codecInternal(codec)).dav1dPicture;
    let isColor: avifBool = (alpha == 0) as i32;
    if isColor != 0 {
        let mut yuvFormat: avifPixelFormat = AVIF_PIXEL_FORMAT_NONE;
        match (*dav1dImage).p.layout {
            0 => {
                yuvFormat = AVIF_PIXEL_FORMAT_YUV400;
            }
            1 => {
                yuvFormat = AVIF_PIXEL_FORMAT_YUV420;
            }
            2 => {
                yuvFormat = AVIF_PIXEL_FORMAT_YUV422;
            }
            3 => {
                yuvFormat = AVIF_PIXEL_FORMAT_YUV444;
            }
            _ => {}
        }
        (*image).width = (*dav1dImage).p.w as u32;
        (*image).height = (*dav1dImage).p.h as u32;
        (*image).depth = (*dav1dImage).p.bpc as u32;
        (*image).yuvFormat = yuvFormat;
        (*image).yuvRange = (*codecInternal(codec)).colorRange;
        (*image).yuvChromaSamplePosition = (*(*dav1dImage).seq_hdr).chr;
        (*image).colorPrimaries = (*(*dav1dImage).seq_hdr).pri as avifColorPrimaries;
        (*image).transferCharacteristics =
            (*(*dav1dImage).seq_hdr).trc as avifTransferCharacteristics;
        (*image).matrixCoefficients = (*(*dav1dImage).seq_hdr).mtrx as avifMatrixCoefficients;
        avifImageFreePlanes(image, AVIF_PLANES_YUV);
        let yuvPlaneCount: i32 = if yuvFormat == AVIF_PIXEL_FORMAT_YUV400 {
            1
        } else {
            3
        };
        let mut yuvPlane: i32 = 0;
        while yuvPlane < yuvPlaneCount {
            (*image).yuvPlanes[yuvPlane as usize] =
                (*dav1dImage).data[yuvPlane as usize] as *mut u8;
            (*image).yuvRowBytes[yuvPlane as usize] = (*dav1dImage).stride
                [(if yuvPlane == AVIF_CHAN_Y as i32 { 0 } else { 1 }) as usize]
                as u32;
            yuvPlane += 1;
        }
        (*image).imageOwnsYUVPlanes = AVIF_FALSE;
    } else {
        (*image).width = (*dav1dImage).p.w as u32;
        (*image).height = (*dav1dImage).p.h as u32;
        (*image).depth = (*dav1dImage).p.bpc as u32;
        avifImageFreePlanes(image, AVIF_PLANES_A);
        (*image).alphaPlane = (*dav1dImage).data[0] as *mut u8;
        (*image).alphaRowBytes = (*dav1dImage).stride[0] as u32;
        *isLimitedRangeAlpha =
            ((*codecInternal(codec)).colorRange == AVIF_RANGE_LIMITED) as i32 as avifBool;
        (*image).imageOwnsAlphaPlane = AVIF_FALSE;
    }
    AVIF_TRUE
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifCodecVersionDav1d")]
pub unsafe extern "C" fn avifCodecVersionDav1d() -> *const core::ffi::c_char {
    dav1d_version()
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifCodecCreateDav1d")]
pub unsafe extern "C" fn avifCodecCreateDav1d() -> *mut avifCodec {
    let codec: *mut avifCodec = avifCalloc(1, size_of::<avifCodec>()) as *mut avifCodec;
    if codec.is_null() {
        return core::ptr::null_mut();
    }
    (*codec).getNextImage = Some(
        dav1dCodecGetNextImage
            as unsafe extern "C" fn(
                *mut avifCodec,
                *const avifDecodeSample,
                avifBool,
                *mut avifBool,
                *mut avifImage,
            ) -> avifBool,
    ) as avifCodecGetNextImageFunc;
    (*codec).destroyInternal =
        Some(dav1dCodecDestroyInternal as unsafe extern "C" fn(*mut avifCodec) -> ())
            as avifCodecDestroyInternalFunc;
    (*codec).internal =
        avifCalloc(1, size_of::<avifCodecInternal>()) as *mut crate::types::avifCodecInternal;
    if (*codec).internal.is_null() {
        avifFree(codec as *mut core::ffi::c_void);
        return core::ptr::null_mut();
    }
    codec
}
