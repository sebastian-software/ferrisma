// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/codec_aom.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

#[cfg(feature = "codec-aom-decode")]
use crate::avif::avifImageFreePlanes;
#[cfg(feature = "codec-aom-encode")]
use crate::avif::{
    avifGetPixelFormatInfo, avifImagePlaneHeight, avifImagePlaneWidth, avifResultToString,
};
use crate::diag::avifDiagnosticsPrintf;
use crate::mem::{avifCalloc, avifFree};
use crate::types::*;
use crate::utils::avifFractionSimplify;
#[cfg(feature = "codec-aom-encode")]
use crate::write::avifCodecEncodeOutputAddSample;
use aom::raw::*;
// `avifCodecInternal` exposes the decoder context and with it this error code.
pub use aom::raw::AOM_CODEC_MEM_ERROR;
#[cfg(feature = "codec-aom-encode")]
use libc::memcpy;
use libc::{memset, strcmp, strncmp, strtol};

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifCodecInternal {
    pub decoderInitialized: avifBool,
    pub decoder: aom_codec_ctx_t,
    pub iter: aom_codec_iter_t,
    pub image: *mut aom_image_t,
    pub encoderInitialized: avifBool,
    pub encoder: aom_codec_ctx_t,
    pub cfg: aom_codec_enc_cfg,
    pub formatInfo: avifPixelFormatInfo,
    pub aomFormat: aom_img_fmt_t,
    pub currentLayer: u32,
    pub qualityFirstLayer: i32,
    pub previousFrameUsedTuneIq: avifBool,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aomScalingModeMapList {
    pub avifMode: avifFraction,
    pub aomMode: AOM_SCALING_MODE,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aomOptionEnumList {
    pub name: *const core::ffi::c_char,
    pub val: i32,
}
pub const TWO_LAYER_ALL_INTRA_QUALITY_THRESHOLD: i32 = 10 as i32;
/// Return this codec's private state, which `avifCodec` holds behind an opaque pointer.
///
/// # Safety
///
/// `codec` must come from [`avifCodecCreateAOM`].
#[inline(always)]
unsafe fn codecInternal(codec: *mut avifCodec) -> *mut avifCodecInternal {
    (*codec).internal.cast()
}
unsafe extern "C" fn aomCodecDestroyInternal(mut codec: *mut avifCodec) {
    #[cfg(feature = "codec-aom-decode")]
    if (*codecInternal(codec)).decoderInitialized != 0 {
        aom_codec_destroy(&mut (*codecInternal(codec)).decoder);
    }
    #[cfg(feature = "codec-aom-encode")]
    if (*codecInternal(codec)).encoderInitialized != 0 {
        aom_codec_destroy(&mut (*codecInternal(codec)).encoder);
    }
    avifFree((*codec).internal as *mut core::ffi::c_void);
}
unsafe extern "C" fn aomDiagPrintf(
    mut diag: *mut avifDiagnostics,
    mut func: *const core::ffi::c_char,
    mut ctx: *const aom_codec_ctx_t,
) {
    let mut error: *const core::ffi::c_char = aom_codec_error(ctx);
    let mut error_detail: *const core::ffi::c_char = aom_codec_error_detail(ctx);
    avifDiagnosticsPrintf(
        diag,
        b"%s failed: %s: %s\0" as *const u8 as *const core::ffi::c_char,
        func,
        error,
        if !error_detail.is_null() {
            error_detail
        } else {
            b"no error detail\0" as *const u8 as *const core::ffi::c_char
        },
    );
}
#[cfg(feature = "codec-aom-decode")]
unsafe extern "C" fn aomCodecGetNextImage(
    mut codec: *mut avifCodec,
    mut sample: *const avifDecodeSample,
    mut alpha: avifBool,
    mut isLimitedRangeAlpha: *mut avifBool,
    mut image: *mut avifImage,
) -> avifBool {
    let decoderInterface: *const aom_codec_iface_t = aom_codec_av1_dx() as *const aom_codec_iface_t;
    if (*codecInternal(codec)).decoderInitialized == 0 {
        let mut cfg: aom_codec_dec_cfg_t = aom_codec_dec_cfg {
            threads: 0,
            w: 0,
            h: 0,
            allow_lowbitdepth: 0,
        };
        memset(
            &mut cfg as *mut aom_codec_dec_cfg_t as *mut core::ffi::c_void,
            0 as i32,
            ::core::mem::size_of::<aom_codec_dec_cfg_t>() as usize,
        );
        cfg.threads = (*codec).maxThreads as u32;
        cfg.allow_lowbitdepth = 1 as u32;
        if aom_codec_dec_init_ver(
            &mut (*codecInternal(codec)).decoder,
            decoderInterface,
            &mut cfg,
            0 as aom_codec_flags_t,
            AOM_DECODER_ABI_VERSION,
        ) as u64
            != 0
        {
            aomDiagPrintf(
                (*codec).diag,
                b"aom_codec_dec_init()\0" as *const u8 as *const core::ffi::c_char,
                &mut (*codecInternal(codec)).decoder,
            );
            return AVIF_FALSE;
        }
        (*codecInternal(codec)).decoderInitialized = AVIF_TRUE;
        if (*codec).imageSizeLimit != 0 as u32
            && aom_codec_control(
                &mut (*codecInternal(codec)).decoder as *mut aom_codec_ctx_t,
                AOMD_SET_FRAME_SIZE_LIMIT as i32,
                (*codec).imageSizeLimit,
            ) as u32
                != 0
        {
            aomDiagPrintf(
                (*codec).diag,
                b"aom_codec_control(AOMD_SET_FRAME_SIZE_LIMIT)\0" as *const u8
                    as *const core::ffi::c_char,
                &mut (*codecInternal(codec)).decoder,
            );
            return AVIF_FALSE;
        }
        if aom_codec_control(
            &mut (*codecInternal(codec)).decoder as *mut aom_codec_ctx_t,
            AV1D_SET_OUTPUT_ALL_LAYERS as i32,
            (*codec).allLayers,
        ) as u64
            != 0
        {
            aomDiagPrintf(
                (*codec).diag,
                b"aom_codec_control(AV1D_SET_OUTPUT_ALL_LAYERS)\0" as *const u8
                    as *const core::ffi::c_char,
                &mut (*codecInternal(codec)).decoder,
            );
            return AVIF_FALSE;
        }
        if aom_codec_control(
            &mut (*codecInternal(codec)).decoder as *mut aom_codec_ctx_t,
            AV1D_SET_OPERATING_POINT as i32,
            (*codec).operatingPoint as i32,
        ) as u64
            != 0
        {
            aomDiagPrintf(
                (*codec).diag,
                b"aom_codec_control(AV1D_SET_OPERATING_POINT)\0" as *const u8
                    as *const core::ffi::c_char,
                &mut (*codecInternal(codec)).decoder,
            );
            return AVIF_FALSE;
        }
        (*codecInternal(codec)).iter = 0 as aom_codec_iter_t;
    }
    let mut nextFrame: *mut aom_image_t = 0 as *mut aom_image_t;
    let mut spatialID: u8 = AVIF_SPATIAL_ID_UNSET as u8;
    loop {
        nextFrame = aom_codec_get_frame(
            &mut (*codecInternal(codec)).decoder,
            &mut (*codecInternal(codec)).iter,
        );
        if !nextFrame.is_null() {
            if !(spatialID as i32 != AVIF_SPATIAL_ID_UNSET) {
                break;
            }
            if spatialID as i32 == (*nextFrame).spatial_id {
                break;
            }
        } else {
            if sample.is_null() {
                break;
            }
            (*codecInternal(codec)).iter = 0 as aom_codec_iter_t;
            if aom_codec_decode(
                &mut (*codecInternal(codec)).decoder,
                (*sample).data.data,
                (*sample).data.size,
                core::ptr::null_mut(),
            ) as u64
                != 0
            {
                aomDiagPrintf(
                    (*codec).diag,
                    b"aom_codec_decode()\0" as *const u8 as *const core::ffi::c_char,
                    &mut (*codecInternal(codec)).decoder,
                );
                return AVIF_FALSE;
            }
            spatialID = (*sample).spatialID;
            sample = 0 as *const avifDecodeSample;
        }
    }
    if !nextFrame.is_null() {
        (*codecInternal(codec)).image = nextFrame;
    } else if alpha != 0 && !((*codecInternal(codec)).image).is_null() {
    } else {
        return AVIF_FALSE;
    }
    let mut isColor: avifBool = (alpha == 0) as i32;
    if isColor != 0 {
        let mut yuvFormat: avifPixelFormat = AVIF_PIXEL_FORMAT_NONE;
        match (*(*codecInternal(codec)).image).fmt as u32 {
            258 | 2306 => {
                yuvFormat = AVIF_PIXEL_FORMAT_YUV420;
            }
            261 | 2309 => {
                yuvFormat = AVIF_PIXEL_FORMAT_YUV422;
            }
            262 | 2310 => {
                yuvFormat = AVIF_PIXEL_FORMAT_YUV444;
            }
            0 | 263 | 769 | 2817 | _ => return AVIF_FALSE,
        }
        if (*(*codecInternal(codec)).image).monochrome != 0 {
            yuvFormat = AVIF_PIXEL_FORMAT_YUV400;
        }
        (*image).width = (*(*codecInternal(codec)).image).d_w as u32;
        (*image).height = (*(*codecInternal(codec)).image).d_h as u32;
        (*image).depth = (*(*codecInternal(codec)).image).bit_depth as u32;
        (*image).yuvFormat = yuvFormat;
        (*image).yuvRange = (if (*(*codecInternal(codec)).image).range as u32
            == AOM_CR_STUDIO_RANGE as i32 as u32
        {
            AVIF_RANGE_LIMITED as i32
        } else {
            AVIF_RANGE_FULL as i32
        }) as avifRange;
        (*image).yuvChromaSamplePosition =
            (*(*codecInternal(codec)).image).csp as avifChromaSamplePosition;
        (*image).colorPrimaries = (*(*codecInternal(codec)).image).cp as avifColorPrimaries;
        (*image).transferCharacteristics =
            (*(*codecInternal(codec)).image).tc as avifTransferCharacteristics;
        (*image).matrixCoefficients = (*(*codecInternal(codec)).image).mc as avifMatrixCoefficients;
        avifImageFreePlanes(image, AVIF_PLANES_YUV as i32 as avifPlanesFlags);
        let mut yuvPlaneCount: i32 = if yuvFormat as u32 == AVIF_PIXEL_FORMAT_YUV400 as i32 as u32 {
            1 as i32
        } else {
            3 as i32
        };
        let mut yuvPlane: i32 = 0 as i32;
        while yuvPlane < yuvPlaneCount {
            (*image).yuvPlanes[yuvPlane as usize] =
                (*(*codecInternal(codec)).image).planes[yuvPlane as usize] as *mut u8;
            (*image).yuvRowBytes[yuvPlane as usize] =
                (*(*codecInternal(codec)).image).stride[yuvPlane as usize] as u32;
            yuvPlane += 1;
        }
        (*image).imageOwnsYUVPlanes = AVIF_FALSE;
    } else {
        (*image).width = (*(*codecInternal(codec)).image).d_w as u32;
        (*image).height = (*(*codecInternal(codec)).image).d_h as u32;
        (*image).depth = (*(*codecInternal(codec)).image).bit_depth as u32;
        avifImageFreePlanes(image, AVIF_PLANES_A as i32 as avifPlanesFlags);
        (*image).alphaPlane = (*(*codecInternal(codec)).image).planes[0 as i32 as usize] as *mut u8;
        (*image).alphaRowBytes = (*(*codecInternal(codec)).image).stride[0 as i32 as usize] as u32;
        *isLimitedRangeAlpha = ((*(*codecInternal(codec)).image).range as u32
            == AOM_CR_STUDIO_RANGE as i32 as u32) as i32 as avifBool;
        (*image).imageOwnsAlphaPlane = AVIF_FALSE;
    }
    return AVIF_TRUE;
}
unsafe extern "C" fn avifImageCalcAOMFmt(
    mut image: *const avifImage,
    mut alpha: avifBool,
) -> aom_img_fmt_t {
    let mut fmt: aom_img_fmt_t = AOM_IMG_FMT_NONE;
    if alpha != 0 {
        fmt = AOM_IMG_FMT_I420;
    } else {
        match (*image).yuvFormat as u32 {
            1 => {
                fmt = AOM_IMG_FMT_I444;
            }
            2 => {
                fmt = AOM_IMG_FMT_I422;
            }
            3 | 4 => {
                fmt = AOM_IMG_FMT_I420;
            }
            0 | 5 | _ => return AOM_IMG_FMT_NONE,
        }
    }
    if (*image).depth > 8 as u32 {
        fmt = ::core::mem::transmute::<u32, aom_img_fmt_t>(
            fmt as u32 | AOM_IMG_FMT_HIGHBITDEPTH as u32,
        );
    }
    return fmt;
}
unsafe extern "C" fn aomOptionParseEnum(
    mut str: *const core::ffi::c_char,
    mut enums: *const aomOptionEnumList,
    mut val: *mut i32,
) -> avifBool {
    let mut listptr: *const aomOptionEnumList = 0 as *const aomOptionEnumList;
    let mut rawval: core::ffi::c_long = 0;
    let mut endptr: *mut core::ffi::c_char = 0 as *mut core::ffi::c_char;
    rawval = strtol(str, &mut endptr, 10 as i32);
    if *str.offset(0 as i32 as isize) as i32 != '\0' as i32
        && *endptr.offset(0 as i32 as isize) as i32 == '\0' as i32
    {
        listptr = enums;
        while !((*listptr).name).is_null() {
            if (*listptr).val as core::ffi::c_long == rawval {
                *val = rawval as i32;
                return AVIF_TRUE;
            }
            listptr = listptr.offset(1);
        }
    }
    listptr = enums;
    while !((*listptr).name).is_null() {
        if strcmp(str, (*listptr).name) == 0 {
            *val = (*listptr).val;
            return AVIF_TRUE;
        }
        listptr = listptr.offset(1);
    }
    return AVIF_FALSE;
}
static mut endUsageEnum: [aomOptionEnumList; 5] = [
    {
        let mut init = aomOptionEnumList {
            name: b"vbr\0" as *const u8 as *const core::ffi::c_char,
            val: AOM_VBR as i32,
        };
        init
    },
    {
        let mut init = aomOptionEnumList {
            name: b"cbr\0" as *const u8 as *const core::ffi::c_char,
            val: AOM_CBR as i32,
        };
        init
    },
    {
        let mut init = aomOptionEnumList {
            name: b"cq\0" as *const u8 as *const core::ffi::c_char,
            val: AOM_CQ as i32,
        };
        init
    },
    {
        let mut init = aomOptionEnumList {
            name: b"q\0" as *const u8 as *const core::ffi::c_char,
            val: AOM_Q as i32,
        };
        init
    },
    {
        let mut init = aomOptionEnumList {
            name: 0 as *const core::ffi::c_char,
            val: 0 as i32,
        };
        init
    },
];
unsafe extern "C" fn avifKeyEqualsName(
    mut key: *const core::ffi::c_char,
    mut name: *const core::ffi::c_char,
    mut alpha: avifBool,
) -> avifBool {
    let mut prefix: *const core::ffi::c_char = if alpha != 0 {
        b"alpha:\0" as *const u8 as *const core::ffi::c_char
    } else {
        b"color:\0" as *const u8 as *const core::ffi::c_char
    };
    let mut prefixLen: usize = 6 as usize;
    let mut shortPrefix: *const core::ffi::c_char = if alpha != 0 {
        b"a:\0" as *const u8 as *const core::ffi::c_char
    } else {
        b"c:\0" as *const u8 as *const core::ffi::c_char
    };
    let mut shortPrefixLen: usize = 2 as usize;
    return (strcmp(key, name) == 0
        || strncmp(key, prefix, prefixLen) == 0
            && strcmp(key.offset(prefixLen as isize), name) == 0
        || strncmp(key, shortPrefix, shortPrefixLen) == 0
            && strcmp(key.offset(shortPrefixLen as isize), name) == 0) as i32;
}
static mut tuneIqEnum: [aomOptionEnumList; 2] = [
    {
        let mut init = aomOptionEnumList {
            name: b"iq\0" as *const u8 as *const core::ffi::c_char,
            val: AOM_TUNE_IQ as i32,
        };
        init
    },
    {
        let mut init = aomOptionEnumList {
            name: 0 as *const core::ffi::c_char,
            val: 0 as i32,
        };
        init
    },
];
unsafe extern "C" fn avifAOMOptionsContainExplicitTuning(
    mut codec: *const avifCodec,
    mut alpha: avifBool,
    mut useTuneIq: *mut avifBool,
) -> avifBool {
    *useTuneIq = AVIF_FALSE;
    let mut isAnyTuneDefined: avifBool = AVIF_FALSE;
    let mut i: u32 = 0 as u32;
    while i < (*(*codec).csOptions).count {
        let mut entry: *const avifCodecSpecificOption = &mut *((*(*codec).csOptions).entries)
            .offset(i as isize)
            as *mut avifCodecSpecificOption;
        if avifKeyEqualsName(
            (*entry).key,
            b"tune\0" as *const u8 as *const core::ffi::c_char,
            alpha,
        ) != 0
        {
            isAnyTuneDefined = AVIF_TRUE;
            let mut val: i32 = 0;
            if aomOptionParseEnum(
                (*entry).value,
                core::ptr::addr_of!(tuneIqEnum).cast::<aomOptionEnumList>(),
                &mut val,
            ) != 0
            {
                *useTuneIq = AVIF_TRUE;
            } else {
                *useTuneIq = AVIF_FALSE;
            }
        }
        i = i.wrapping_add(1);
    }
    return isAnyTuneDefined;
}
unsafe extern "C" fn avifProcessAOMOptionsPreInit(
    mut codec: *mut avifCodec,
    mut alpha: avifBool,
    mut cfg: *mut aom_codec_enc_cfg,
) -> avifBool {
    let mut i: u32 = 0 as u32;
    while i < (*(*codec).csOptions).count {
        let mut entry: *const avifCodecSpecificOption = &mut *((*(*codec).csOptions).entries)
            .offset(i as isize)
            as *mut avifCodecSpecificOption;
        let mut val: i32 = 0;
        if avifKeyEqualsName(
            (*entry).key,
            b"end-usage\0" as *const u8 as *const core::ffi::c_char,
            alpha,
        ) != 0
        {
            if aomOptionParseEnum(
                (*entry).value,
                core::ptr::addr_of!(endUsageEnum).cast::<aomOptionEnumList>(),
                &mut val,
            ) == 0
            {
                avifDiagnosticsPrintf(
                    (*codec).diag,
                    b"Invalid value for end-usage: %s\0" as *const u8 as *const core::ffi::c_char,
                    (*entry).value,
                );
                return AVIF_FALSE;
            }
            (*cfg).rc_end_usage = val as aom_rc_mode;
        }
        i = i.wrapping_add(1);
    }
    return AVIF_TRUE;
}
unsafe extern "C" fn avifProcessAOMOptionsPostInit(
    mut codec: *mut avifCodec,
    mut alpha: avifBool,
) -> avifBool {
    let mut i: u32 = 0 as u32;
    while i < (*(*codec).csOptions).count {
        let mut entry: *const avifCodecSpecificOption = &mut *((*(*codec).csOptions).entries)
            .offset(i as isize)
            as *mut avifCodecSpecificOption;
        let mut otherPrefix: *const core::ffi::c_char = if alpha != 0 {
            b"color:\0" as *const u8 as *const core::ffi::c_char
        } else {
            b"alpha:\0" as *const u8 as *const core::ffi::c_char
        };
        let mut otherPrefixLen: usize = 6 as usize;
        let mut otherShortPrefix: *const core::ffi::c_char = if alpha != 0 {
            b"c:\0" as *const u8 as *const core::ffi::c_char
        } else {
            b"a:\0" as *const u8 as *const core::ffi::c_char
        };
        let mut otherShortPrefixLen: usize = 2 as usize;
        if !(strncmp((*entry).key, otherPrefix, otherPrefixLen) == 0
            || strncmp((*entry).key, otherShortPrefix, otherShortPrefixLen) == 0)
        {
            if !(avifKeyEqualsName(
                (*entry).key,
                b"end-usage\0" as *const u8 as *const core::ffi::c_char,
                alpha,
            ) != 0)
            {
                let mut prefix: *const core::ffi::c_char = if alpha != 0 {
                    b"alpha:\0" as *const u8 as *const core::ffi::c_char
                } else {
                    b"color:\0" as *const u8 as *const core::ffi::c_char
                };
                let mut prefixLen: usize = 6 as usize;
                let mut shortPrefix: *const core::ffi::c_char = if alpha != 0 {
                    b"a:\0" as *const u8 as *const core::ffi::c_char
                } else {
                    b"c:\0" as *const u8 as *const core::ffi::c_char
                };
                let mut shortPrefixLen: usize = 2 as usize;
                let mut key: *const core::ffi::c_char = (*entry).key;
                if strncmp(key, prefix, prefixLen) == 0 {
                    key = key.offset(prefixLen as isize);
                } else if strncmp(key, shortPrefix, shortPrefixLen) == 0 {
                    key = key.offset(shortPrefixLen as isize);
                }
                if aom_codec_set_option(&mut (*codecInternal(codec)).encoder, key, (*entry).value)
                    as u32
                    != AOM_CODEC_OK as i32 as u32
                {
                    let mut error_detail: *const core::ffi::c_char =
                        aom_codec_error_detail(&mut (*codecInternal(codec)).encoder);
                    avifDiagnosticsPrintf(
                        (*codec).diag,
                        b"aom_codec_set_option(\"%s\", \"%s\") failed: %s: %s\0" as *const u8
                            as *const core::ffi::c_char,
                        key,
                        (*entry).value,
                        aom_codec_error(&mut (*codecInternal(codec)).encoder),
                        if !error_detail.is_null() {
                            error_detail
                        } else {
                            b"no error detail\0" as *const u8 as *const core::ffi::c_char
                        },
                    );
                    return AVIF_FALSE;
                }
            }
        }
        i = i.wrapping_add(1);
    }
    return AVIF_TRUE;
}
static mut scalingModeMap: [aomScalingModeMapList; 7] = [
    {
        let mut init = aomScalingModeMapList {
            avifMode: {
                let mut init = avifFraction {
                    n: 1 as i32,
                    d: 1 as i32,
                };
                init
            },
            aomMode: AOME_NORMAL,
        };
        init
    },
    {
        let mut init = aomScalingModeMapList {
            avifMode: {
                let mut init = avifFraction {
                    n: 1 as i32,
                    d: 2 as i32,
                };
                init
            },
            aomMode: AOME_ONETWO,
        };
        init
    },
    {
        let mut init = aomScalingModeMapList {
            avifMode: {
                let mut init = avifFraction {
                    n: 1 as i32,
                    d: 4 as i32,
                };
                init
            },
            aomMode: AOME_ONEFOUR,
        };
        init
    },
    {
        let mut init = aomScalingModeMapList {
            avifMode: {
                let mut init = avifFraction {
                    n: 1 as i32,
                    d: 8 as i32,
                };
                init
            },
            aomMode: AOME_ONEEIGHT,
        };
        init
    },
    {
        let mut init = aomScalingModeMapList {
            avifMode: {
                let mut init = avifFraction {
                    n: 3 as i32,
                    d: 4 as i32,
                };
                init
            },
            aomMode: AOME_THREEFOUR,
        };
        init
    },
    {
        let mut init = aomScalingModeMapList {
            avifMode: {
                let mut init = avifFraction {
                    n: 3 as i32,
                    d: 5 as i32,
                };
                init
            },
            aomMode: AOME_THREEFIVE,
        };
        init
    },
    {
        let mut init = aomScalingModeMapList {
            avifMode: {
                let mut init = avifFraction {
                    n: 4 as i32,
                    d: 5 as i32,
                };
                init
            },
            aomMode: AOME_FOURFIVE,
        };
        init
    },
];
static mut scalingModeMapSize: i32 = 0;
unsafe extern "C" fn avifFindAOMScalingMode(
    mut avifMode: *const avifFraction,
    mut aomMode: *mut AOM_SCALING_MODE,
) -> avifBool {
    let mut simplifiedFraction: avifFraction = *avifMode;
    avifFractionSimplify(&mut simplifiedFraction);
    let mut i: i32 = 0 as i32;
    while i < scalingModeMapSize {
        if scalingModeMap[i as usize].avifMode.n == simplifiedFraction.n
            && scalingModeMap[i as usize].avifMode.d == simplifiedFraction.d
        {
            *aomMode = scalingModeMap[i as usize].aomMode;
            return AVIF_TRUE;
        }
        i += 1;
    }
    return AVIF_FALSE;
}
unsafe extern "C" fn doesLevelMatch(
    mut width: i32,
    mut height: i32,
    mut levelWidth: i32,
    mut levelHeight: i32,
    mut levelDimMult: i32,
) -> avifBool {
    let levelLumaPels: i64 = levelWidth as i64 * levelHeight as i64;
    let lumaPels: i64 = width as i64 * height as i64;
    return (lumaPels <= levelLumaPels
        && width <= levelWidth * levelDimMult
        && height <= levelHeight * levelDimMult) as i32;
}
static mut tuneIqQualityToQuantizer: [i32; 101] = [
    63 as i32, 63 as i32, 63 as i32, 62 as i32, 62 as i32, 62 as i32, 61 as i32, 61 as i32,
    60 as i32, 60 as i32, 59 as i32, 59 as i32, 58 as i32, 58 as i32, 57 as i32, 57 as i32,
    56 as i32, 56 as i32, 55 as i32, 55 as i32, 54 as i32, 54 as i32, 53 as i32, 53 as i32,
    52 as i32, 52 as i32, 51 as i32, 51 as i32, 50 as i32, 50 as i32, 49 as i32, 49 as i32,
    48 as i32, 48 as i32, 47 as i32, 46 as i32, 46 as i32, 45 as i32, 45 as i32, 44 as i32,
    43 as i32, 43 as i32, 42 as i32, 42 as i32, 41 as i32, 40 as i32, 40 as i32, 39 as i32,
    39 as i32, 38 as i32, 37 as i32, 37 as i32, 36 as i32, 36 as i32, 35 as i32, 34 as i32,
    33 as i32, 33 as i32, 32 as i32, 31 as i32, 30 as i32, 30 as i32, 29 as i32, 28 as i32,
    27 as i32, 27 as i32, 26 as i32, 25 as i32, 24 as i32, 24 as i32, 23 as i32, 22 as i32,
    21 as i32, 21 as i32, 20 as i32, 19 as i32, 18 as i32, 18 as i32, 17 as i32, 16 as i32,
    15 as i32, 15 as i32, 14 as i32, 13 as i32, 12 as i32, 12 as i32, 11 as i32, 10 as i32,
    9 as i32, 9 as i32, 8 as i32, 7 as i32, 6 as i32, 6 as i32, 5 as i32, 4 as i32, 3 as i32,
    3 as i32, 2 as i32, 1 as i32, 0 as i32,
];
unsafe extern "C" fn aomQualityToQuantizer(mut quality: i32, mut isTuneIq: avifBool) -> i32 {
    let mut quantizer: i32 = 0;
    if isTuneIq != 0 {
        quantizer = tuneIqQualityToQuantizer[quality as usize];
    } else {
        quantizer = ((100 as i32 - quality) * 63 as i32 + 50 as i32) / 100 as i32;
    }
    return quantizer;
}
#[cfg(feature = "codec-aom-encode")]
unsafe extern "C" fn aomCodecEncodeImage(
    mut codec: *mut avifCodec,
    mut encoder: *mut avifEncoder,
    mut image: *const avifImage,
    mut alpha: avifBool,
    mut tileRowsLog2: i32,
    mut tileColsLog2: i32,
    mut quality: i32,
    mut encoderChanges: avifEncoderChanges,
    mut disableLaggedOutput: avifBool,
    mut addImageFlags: avifAddImageFlags,
    mut output: *mut avifCodecEncodeOutput,
) -> avifResult {
    if (*encoder).extraLayerCount > 0 as u32 && (*codecInternal(codec)).currentLayer == 0 as u32 {
        (*codecInternal(codec)).qualityFirstLayer = quality;
    }
    static mut aomVersion_3_14_0: i32 = (3 as i32) << 16 as i32 | (14 as i32) << 8 as i32;
    let aomVersion: i32 = aom_codec_version() as i32;
    let mut useAllIntraForLayered: avifBool = (aomVersion < aomVersion_3_14_0
        && (*encoder).extraLayerCount == 1 as u32
        && (*codecInternal(codec)).qualityFirstLayer <= TWO_LAYER_ALL_INTRA_QUALITY_THRESHOLD)
        as i32;
    let mut useAllIntra: avifBool =
        (addImageFlags & AVIF_ADD_IMAGE_FLAG_SINGLE as i32 as avifAddImageFlags != 0
            || useAllIntraForLayered != 0) as i32;
    let mut aomUsage: u32 = AOM_USAGE_GOOD_QUALITY;
    if useAllIntra != 0 {
        aomUsage = AOM_USAGE_ALL_INTRA;
    }
    let mut aomCpuUsed: i32 = -(1 as i32);
    if (*encoder).speed != AVIF_SPEED_DEFAULT {
        aomCpuUsed = if (*encoder).speed < 0 as i32 {
            0 as i32
        } else if (9 as i32) < (*encoder).speed {
            9 as i32
        } else {
            (*encoder).speed
        };
        if aomCpuUsed >= 7 as i32 {
            if useAllIntra == 0 {
                aomUsage = AOM_USAGE_REALTIME;
            }
        }
    }
    static mut aomVersion_2_0_0: i32 = (2 as i32) << 16 as i32;
    if aomVersion <= aomVersion_2_0_0 {
        avifDiagnosticsPrintf(
            (*codec).diag,
            b"a libaom version strictly greater than 2.0.0 is required\0" as *const u8
                as *const core::ffi::c_char,
        );
        return AVIF_RESULT_UNKNOWN_ERROR;
    }
    let mut useLibavifDefaultTuneMetric: avifBool = AVIF_FALSE;
    let mut libavifDefaultTuneMetric: aom_tune_metric = AOM_TUNE_PSNR;
    let mut useTuneIq: avifBool = 0;
    if !(avifAOMOptionsContainExplicitTuning(codec, alpha, &mut useTuneIq) != 0) {
        if (*codecInternal(codec)).encoderInitialized == 0 {
            if quality == AVIF_QUALITY_LOSSLESS {
                useTuneIq = AVIF_FALSE;
            } else {
                useLibavifDefaultTuneMetric = AVIF_TRUE;
                if alpha != 0 {
                    libavifDefaultTuneMetric = AOM_TUNE_PSNR;
                } else {
                    libavifDefaultTuneMetric = AOM_TUNE_SSIM;
                    static mut aomVersion_3_13_0: i32 =
                        (3 as i32) << 16 as i32 | (13 as i32) << 8 as i32;
                    if (*image).matrixCoefficients as i32
                        != AVIF_MATRIX_COEFFICIENTS_IDENTITY as i32
                        && (aomUsage == AOM_USAGE_ALL_INTRA && aomVersion >= aomVersion_3_13_0
                            || (*encoder).extraLayerCount > 0 as u32
                                && aomVersion >= aomVersion_3_14_0)
                    {
                        libavifDefaultTuneMetric = AOM_TUNE_IQ;
                    }
                }
                useTuneIq = (libavifDefaultTuneMetric as u32 == AOM_TUNE_IQ as i32 as u32) as i32
                    as avifBool;
            }
        } else {
            useTuneIq = (*codecInternal(codec)).previousFrameUsedTuneIq;
        }
    }
    (*codecInternal(codec)).previousFrameUsedTuneIq = useTuneIq;
    let mut cfg: *mut aom_codec_enc_cfg = &mut (*codecInternal(codec)).cfg;
    let mut quantizerUpdated: avifBool = AVIF_FALSE;
    let quantizer: i32 = aomQualityToQuantizer(quality, useTuneIq) as i32;
    encoderChanges &= !(AVIF_ENCODER_CHANGE_SCALING_MODE as i32);
    if (*codecInternal(codec)).encoderInitialized == 0 {
        (*codecInternal(codec)).aomFormat = avifImageCalcAOMFmt(image, alpha);
        if (*codecInternal(codec)).aomFormat as u32 == AOM_IMG_FMT_NONE as i32 as u32 {
            return AVIF_RESULT_UNKNOWN_ERROR;
        }
        avifGetPixelFormatInfo((*image).yuvFormat, &mut (*codecInternal(codec)).formatInfo);
        let mut encoderInterface: *const aom_codec_iface_t = aom_codec_av1_cx();
        let mut err: aom_codec_err_t = aom_codec_enc_config_default(
            encoderInterface,
            cfg as *mut aom_codec_enc_cfg_t,
            aomUsage,
        );
        if err as u32 != AOM_CODEC_OK as i32 as u32 {
            avifDiagnosticsPrintf(
                (*codec).diag,
                b"aom_codec_enc_config_default() failed: %s\0" as *const u8
                    as *const core::ffi::c_char,
                aom_codec_err_to_string(err),
            );
            return AVIF_RESULT_UNKNOWN_ERROR;
        }
        match aomUsage {
            AOM_USAGE_GOOD_QUALITY => {
                (*cfg).rc_end_usage = AOM_Q;
            }
            AOM_USAGE_REALTIME => {
                (*cfg).rc_end_usage = AOM_CBR;
            }
            AOM_USAGE_ALL_INTRA => {
                (*cfg).rc_end_usage = AOM_Q;
            }
            _ => {}
        }
        let mut seqProfile: u8 = 0 as u8;
        if (*image).depth == 12 as u32 {
            seqProfile = 2 as u8;
        } else if alpha != 0 {
            seqProfile = 0 as u8;
        } else {
            match (*image).yuvFormat as u32 {
                1 => {
                    seqProfile = 1 as u8;
                }
                2 => {
                    seqProfile = 2 as u8;
                }
                3 => {
                    seqProfile = 0 as u8;
                }
                4 => {
                    seqProfile = 0 as u8;
                }
                0 | 5 | _ => {}
            }
        }
        (*cfg).g_profile = seqProfile as u32;
        (*cfg).g_bit_depth = (*image).depth as aom_bit_depth_t;
        (*cfg).g_input_bit_depth = (*image).depth as u32;
        (*cfg).g_w = (*image).width as u32;
        (*cfg).g_h = (*image).height as u32;
        (*cfg).g_forced_max_frame_width = (*encoder).width as u32;
        (*cfg).g_forced_max_frame_height = (*encoder).height as u32;
        static mut aomVersion_3_6_0: i32 = (3 as i32) << 16 as i32 | (6 as i32) << 8 as i32;
        if aomVersion == aomVersion_3_6_0 {
            if doesLevelMatch(
                (*image).width as i32,
                (*image).height as i32,
                8192 as i32,
                4352 as i32,
                2 as i32,
            ) == 0
                && (doesLevelMatch(
                    (*image).width as i32,
                    (*image).height as i32,
                    16384 as i32,
                    8704 as i32,
                    2 as i32,
                ) != 0
                    || doesLevelMatch(
                        (*image).width as i32,
                        (*image).height as i32,
                        32768 as i32,
                        17408 as i32,
                        2 as i32,
                    ) != 0)
            {
                avifDiagnosticsPrintf(
                    (*codec).diag,
                    b"Detected libaom v3.6.0 bug with large images. Upgrade to libaom v3.6.1 or later.\0"
                        as *const u8 as *const core::ffi::c_char,
                );
                return AVIF_RESULT_UNKNOWN_ERROR;
            }
        }
        if addImageFlags & AVIF_ADD_IMAGE_FLAG_SINGLE as i32 as avifAddImageFlags != 0 {
            (*cfg).g_limit = 1 as u32;
        }
        if !(useAllIntra != 0) {
            if (*encoder).keyframeInterval > 0 as i32 {
                (*cfg).kf_max_dist = (*encoder).keyframeInterval as u32;
            }
        }
        if (*encoder).extraLayerCount > 0 as u32 {
            (*cfg).g_limit = ((*encoder).extraLayerCount).wrapping_add(1 as u32) as u32;
            (*cfg).g_lag_in_frames = 0 as u32;
            if aomVersion >= aomVersion_3_14_0 {
                if (*cfg).rc_end_usage as u32 == AOM_Q as i32 as u32 {
                    (*cfg).use_fixed_qp_offsets = 2 as u32;
                }
            }
        }
        if disableLaggedOutput != 0 {
            (*cfg).g_lag_in_frames = 0 as u32;
        }
        if ((*encoder).width != 0 || (*encoder).height != 0) && (*cfg).g_lag_in_frames > 1 as u32 {
            (*cfg).g_lag_in_frames = 1 as u32;
        }
        if (*encoder).maxThreads > 1 as i32 {
            (*cfg).g_threads = (if (*encoder).maxThreads < 64 as i32 {
                (*encoder).maxThreads
            } else {
                64 as i32
            }) as u32;
            static mut aomVersion_3_15_2: i32 =
                (3 as i32) << 16 as i32 | (15 as i32) << 8 as i32 | 2 as i32;
            if aom_codec_version() < aomVersion_3_15_2 {
                if aomUsage == AOM_USAGE_GOOD_QUALITY
                    && ((*encoder).width != 0 || (*encoder).height != 0)
                {
                    (*cfg).g_threads = 1 as u32;
                }
            }
        }
        if alpha != 0 || (*image).yuvFormat as u32 == AVIF_PIXEL_FORMAT_YUV400 as i32 as u32 {
            (*cfg).monochrome = 1 as u32;
        }
        if avifProcessAOMOptionsPreInit(codec, alpha, cfg) == 0 {
            return AVIF_RESULT_INVALID_CODEC_SPECIFIC_OPTION;
        }
        let mut minQuantizer: i32 = 0;
        let mut maxQuantizer: i32 = 0;
        if alpha != 0 {
            minQuantizer = (*encoder).minQuantizerAlpha;
            maxQuantizer = (*encoder).maxQuantizerAlpha;
        } else {
            minQuantizer = (*encoder).minQuantizer;
            maxQuantizer = (*encoder).maxQuantizer;
        }
        minQuantizer = if minQuantizer < 0 as i32 {
            0 as i32
        } else if (63 as i32) < minQuantizer {
            63 as i32
        } else {
            minQuantizer
        };
        maxQuantizer = if maxQuantizer < 0 as i32 {
            0 as i32
        } else if (63 as i32) < maxQuantizer {
            63 as i32
        } else {
            maxQuantizer
        };
        if (*cfg).rc_end_usage as u32 == AOM_VBR as i32 as u32
            || (*cfg).rc_end_usage as u32 == AOM_CBR as i32 as u32
        {
            if quantizer == AVIF_QUANTIZER_LOSSLESS {
                minQuantizer = AVIF_QUANTIZER_LOSSLESS;
                maxQuantizer = AVIF_QUANTIZER_LOSSLESS;
            } else {
                minQuantizer = if quantizer - 4 as i32 > minQuantizer {
                    quantizer - 4 as i32
                } else {
                    minQuantizer
                };
                maxQuantizer = if (quantizer + 4 as i32) < maxQuantizer {
                    quantizer + 4 as i32
                } else {
                    maxQuantizer
                };
            }
        }
        (*cfg).rc_min_quantizer = minQuantizer as u32;
        (*cfg).rc_max_quantizer = maxQuantizer as u32;
        quantizerUpdated = AVIF_TRUE;
        let mut encoderFlags: aom_codec_flags_t = 0 as aom_codec_flags_t;
        if (*image).depth > 8 as u32 {
            encoderFlags |= AOM_CODEC_USE_HIGHBITDEPTH as aom_codec_flags_t;
        }
        if aom_codec_enc_init_ver(
            &mut (*codecInternal(codec)).encoder,
            encoderInterface,
            cfg,
            encoderFlags,
            AOM_ENCODER_ABI_VERSION,
        ) as u32
            != AOM_CODEC_OK as i32 as u32
        {
            aomDiagPrintf(
                (*codec).diag,
                b"aom_codec_enc_init()\0" as *const u8 as *const core::ffi::c_char,
                &mut (*codecInternal(codec)).encoder,
            );
            return AVIF_RESULT_UNKNOWN_ERROR;
        }
        (*codecInternal(codec)).encoderInitialized = AVIF_TRUE;
        if (*cfg).rc_end_usage as u32 == AOM_CQ as i32 as u32
            || (*cfg).rc_end_usage as u32 == AOM_Q as i32 as u32
        {
            aom_codec_control(
                &mut (*codecInternal(codec)).encoder as *mut aom_codec_ctx_t,
                AOME_SET_CQ_LEVEL as i32,
                quantizer,
            );
        }
        let mut lossless: avifBool = (quantizer == AVIF_QUANTIZER_LOSSLESS) as i32;
        if lossless != 0 {
            aom_codec_control(
                &mut (*codecInternal(codec)).encoder as *mut aom_codec_ctx_t,
                AV1E_SET_LOSSLESS as i32,
                1 as i32,
            );
        }
        if tileRowsLog2 != 0 as i32 {
            aom_codec_control(
                &mut (*codecInternal(codec)).encoder as *mut aom_codec_ctx_t,
                AV1E_SET_TILE_ROWS as i32,
                tileRowsLog2,
            );
        }
        if tileColsLog2 != 0 as i32 {
            aom_codec_control(
                &mut (*codecInternal(codec)).encoder as *mut aom_codec_ctx_t,
                AV1E_SET_TILE_COLUMNS as i32,
                tileColsLog2,
            );
        }
        if (*encoder).extraLayerCount > 0 as u32 {
            let mut layerCount: i32 = ((*encoder).extraLayerCount).wrapping_add(1 as u32) as i32;
            if aom_codec_control(
                &mut (*codecInternal(codec)).encoder as *mut aom_codec_ctx_t,
                AOME_SET_NUMBER_SPATIAL_LAYERS as i32,
                layerCount,
            ) as u32
                != AOM_CODEC_OK as i32 as u32
            {
                aomDiagPrintf(
                    (*codec).diag,
                    b"aom_codec_control(AOME_SET_NUMBER_SPATIAL_LAYERS)\0" as *const u8
                        as *const core::ffi::c_char,
                    &mut (*codecInternal(codec)).encoder,
                );
                return AVIF_RESULT_UNKNOWN_ERROR;
            }
        }
        if aomCpuUsed != -(1 as i32) {
            if aom_codec_control(
                &mut (*codecInternal(codec)).encoder as *mut aom_codec_ctx_t,
                AOME_SET_CPUUSED as i32,
                aomCpuUsed,
            ) as u32
                != AOM_CODEC_OK as i32 as u32
            {
                aomDiagPrintf(
                    (*codec).diag,
                    b"aom_codec_control(AOME_SET_CPUUSED)\0" as *const u8
                        as *const core::ffi::c_char,
                    &mut (*codecInternal(codec)).encoder,
                );
                return AVIF_RESULT_UNKNOWN_ERROR;
            }
        }
        if alpha != 0 {
            aom_codec_control(
                &mut (*codecInternal(codec)).encoder as *mut aom_codec_ctx_t,
                AV1E_SET_COLOR_RANGE as i32,
                AOM_CR_FULL_RANGE as i32,
            );
        } else {
            if (*image).colorPrimaries as i32 != AVIF_COLOR_PRIMARIES_UNSPECIFIED as i32 {
                aom_codec_control(
                    &mut (*codecInternal(codec)).encoder as *mut aom_codec_ctx_t,
                    AV1E_SET_COLOR_PRIMARIES as i32,
                    (*image).colorPrimaries as i32,
                );
            }
            if (*image).transferCharacteristics as i32
                != AVIF_TRANSFER_CHARACTERISTICS_UNSPECIFIED as i32
            {
                aom_codec_control(
                    &mut (*codecInternal(codec)).encoder as *mut aom_codec_ctx_t,
                    AV1E_SET_TRANSFER_CHARACTERISTICS as i32,
                    (*image).transferCharacteristics as i32,
                );
            }
            if (*image).matrixCoefficients as i32 != AVIF_MATRIX_COEFFICIENTS_UNSPECIFIED as i32 {
                aom_codec_control(
                    &mut (*codecInternal(codec)).encoder as *mut aom_codec_ctx_t,
                    AV1E_SET_MATRIX_COEFFICIENTS as i32,
                    (*image).matrixCoefficients as i32,
                );
            }
            if (*image).yuvChromaSamplePosition as u32
                != AVIF_CHROMA_SAMPLE_POSITION_UNKNOWN as i32 as u32
            {
                aom_codec_control(
                    &mut (*codecInternal(codec)).encoder as *mut aom_codec_ctx_t,
                    AV1E_SET_CHROMA_SAMPLE_POSITION as i32,
                    (*image).yuvChromaSamplePosition as i32,
                );
            }
            if (*image).yuvRange as u32 != AVIF_RANGE_LIMITED as i32 as u32 {
                aom_codec_control(
                    &mut (*codecInternal(codec)).encoder as *mut aom_codec_ctx_t,
                    AV1E_SET_COLOR_RANGE as i32,
                    (*image).yuvRange as i32,
                );
            }
        }
        if (*cfg).g_usage == AOM_USAGE_ALL_INTRA {
            aom_codec_control(
                &mut (*codecInternal(codec)).encoder as *mut aom_codec_ctx_t,
                AV1E_SET_SKIP_POSTPROC_FILTERING as i32,
                1 as i32,
            );
        }
        if useLibavifDefaultTuneMetric != 0
            && aom_codec_control(
                &mut (*codecInternal(codec)).encoder as *mut aom_codec_ctx_t,
                AOME_SET_TUNING as i32,
                libavifDefaultTuneMetric as u32,
            ) as u32
                != AOM_CODEC_OK as i32 as u32
        {
            aomDiagPrintf(
                (*codec).diag,
                b"aom_codec_control(AOME_SET_TUNING)\0" as *const u8 as *const core::ffi::c_char,
                &mut (*codecInternal(codec)).encoder,
            );
            return AVIF_RESULT_UNKNOWN_ERROR;
        }
        if avifProcessAOMOptionsPostInit(codec, alpha) == 0 {
            return AVIF_RESULT_INVALID_CODEC_SPECIFIC_OPTION;
        }
        static mut aomVersion_3_15_2_0: i32 =
            (3 as i32) << 16 as i32 | (15 as i32) << 8 as i32 | 2 as i32;
        if aomVersion < aomVersion_3_15_2_0 && (*image).depth == 12 as u32 {
            if aom_codec_control(
                &mut (*codecInternal(codec)).encoder as *mut aom_codec_ctx_t,
                AV1E_SET_ENABLE_RESTORATION as i32,
                0 as i32,
            ) as u32
                != AOM_CODEC_OK as i32 as u32
            {
                aomDiagPrintf(
                    (*codec).diag,
                    b"aom_codec_control(AV1E_SET_ENABLE_RESTORATION)\0" as *const u8
                        as *const core::ffi::c_char,
                    &mut (*codecInternal(codec)).encoder,
                );
                return AVIF_RESULT_UNKNOWN_ERROR;
            }
        }
    } else {
        let mut dimensionsChanged: avifBool = AVIF_FALSE;
        if (*cfg).g_w as u32 != (*image).width || (*cfg).g_h as u32 != (*image).height {
            (*cfg).g_w = (*image).width as u32;
            (*cfg).g_h = (*image).height as u32;
            dimensionsChanged = AVIF_TRUE;
        }
        if alpha != 0 {
            if encoderChanges as i32
                & (AVIF_ENCODER_CHANGE_MIN_QUANTIZER_ALPHA as i32
                    | AVIF_ENCODER_CHANGE_MAX_QUANTIZER_ALPHA as i32)
                != 0
            {
                (*cfg).rc_min_quantizer = (if (*encoder).minQuantizerAlpha < 0 as i32 {
                    0 as i32
                } else if (63 as i32) < (*encoder).minQuantizerAlpha {
                    63 as i32
                } else {
                    (*encoder).minQuantizerAlpha
                }) as u32;
                (*cfg).rc_max_quantizer = (if (*encoder).maxQuantizerAlpha < 0 as i32 {
                    0 as i32
                } else if (63 as i32) < (*encoder).maxQuantizerAlpha {
                    63 as i32
                } else {
                    (*encoder).maxQuantizerAlpha
                }) as u32;
                quantizerUpdated = AVIF_TRUE;
            }
        } else if encoderChanges as i32
            & (AVIF_ENCODER_CHANGE_MIN_QUANTIZER as i32 | AVIF_ENCODER_CHANGE_MAX_QUANTIZER as i32)
            != 0
        {
            (*cfg).rc_min_quantizer = (if (*encoder).minQuantizer < 0 as i32 {
                0 as i32
            } else if (63 as i32) < (*encoder).minQuantizer {
                63 as i32
            } else {
                (*encoder).minQuantizer
            }) as u32;
            (*cfg).rc_max_quantizer = (if (*encoder).maxQuantizer < 0 as i32 {
                0 as i32
            } else if (63 as i32) < (*encoder).maxQuantizer {
                63 as i32
            } else {
                (*encoder).maxQuantizer
            }) as u32;
            quantizerUpdated = AVIF_TRUE;
        }
        let qualityChangedBit: i32 = if alpha != 0 {
            AVIF_ENCODER_CHANGE_QUALITY_ALPHA as i32 as i32
        } else {
            AVIF_ENCODER_CHANGE_QUALITY as i32 as i32
        };
        if encoderChanges as i32 & qualityChangedBit != 0 {
            if (*cfg).rc_end_usage as u32 == AOM_VBR as i32 as u32
                || (*cfg).rc_end_usage as u32 == AOM_CBR as i32 as u32
            {
                if quantizer == AVIF_QUANTIZER_LOSSLESS {
                    (*cfg).rc_min_quantizer = AVIF_QUANTIZER_LOSSLESS as u32;
                    (*cfg).rc_max_quantizer = AVIF_QUANTIZER_LOSSLESS as u32;
                } else {
                    let mut minQuantizer_0: i32 = 0;
                    let mut maxQuantizer_0: i32 = 0;
                    if alpha != 0 {
                        minQuantizer_0 = (*encoder).minQuantizerAlpha;
                        maxQuantizer_0 = (*encoder).maxQuantizerAlpha;
                    } else {
                        minQuantizer_0 = (*encoder).minQuantizer;
                        maxQuantizer_0 = (*encoder).maxQuantizer;
                    }
                    minQuantizer_0 = if minQuantizer_0 < 0 as i32 {
                        0 as i32
                    } else if (63 as i32) < minQuantizer_0 {
                        63 as i32
                    } else {
                        minQuantizer_0
                    };
                    maxQuantizer_0 = if maxQuantizer_0 < 0 as i32 {
                        0 as i32
                    } else if (63 as i32) < maxQuantizer_0 {
                        63 as i32
                    } else {
                        maxQuantizer_0
                    };
                    (*cfg).rc_min_quantizer = (if quantizer - 4 as i32 > minQuantizer_0 {
                        quantizer - 4 as i32
                    } else {
                        minQuantizer_0
                    }) as u32;
                    (*cfg).rc_max_quantizer = (if (quantizer + 4 as i32) < maxQuantizer_0 {
                        quantizer + 4 as i32
                    } else {
                        maxQuantizer_0
                    }) as u32;
                }
                quantizerUpdated = AVIF_TRUE;
            }
        }
        if quantizerUpdated != 0 || dimensionsChanged != 0 {
            let mut err_0: aom_codec_err_t =
                aom_codec_enc_config_set(&mut (*codecInternal(codec)).encoder, cfg);
            if err_0 as u32 != AOM_CODEC_OK as i32 as u32 {
                aomDiagPrintf(
                    (*codec).diag,
                    b"aom_codec_enc_config_set()\0" as *const u8 as *const core::ffi::c_char,
                    &mut (*codecInternal(codec)).encoder,
                );
                return AVIF_RESULT_UNKNOWN_ERROR;
            }
        }
        if encoderChanges as i32 & AVIF_ENCODER_CHANGE_TILE_ROWS_LOG2 as i32 != 0 {
            aom_codec_control(
                &mut (*codecInternal(codec)).encoder as *mut aom_codec_ctx_t,
                AV1E_SET_TILE_ROWS as i32,
                tileRowsLog2,
            );
        }
        if encoderChanges as i32 & AVIF_ENCODER_CHANGE_TILE_COLS_LOG2 as i32 != 0 {
            aom_codec_control(
                &mut (*codecInternal(codec)).encoder as *mut aom_codec_ctx_t,
                AV1E_SET_TILE_COLUMNS as i32,
                tileColsLog2,
            );
        }
        if encoderChanges as i32 & qualityChangedBit != 0 {
            if (*cfg).rc_end_usage as u32 == AOM_CQ as i32 as u32
                || (*cfg).rc_end_usage as u32 == AOM_Q as i32 as u32
            {
                aom_codec_control(
                    &mut (*codecInternal(codec)).encoder as *mut aom_codec_ctx_t,
                    AOME_SET_CQ_LEVEL as i32,
                    quantizer,
                );
            }
            let mut lossless_0: avifBool = (quantizer == AVIF_QUANTIZER_LOSSLESS) as i32;
            aom_codec_control(
                &mut (*codecInternal(codec)).encoder as *mut aom_codec_ctx_t,
                AV1E_SET_LOSSLESS as i32,
                lossless_0,
            );
        }
        if encoderChanges as i32 & AVIF_ENCODER_CHANGE_CODEC_SPECIFIC as i32 != 0 {
            if avifProcessAOMOptionsPostInit(codec, alpha) == 0 {
                return AVIF_RESULT_INVALID_CODEC_SPECIFIC_OPTION;
            }
        }
    }
    if (*codecInternal(codec)).currentLayer > (*encoder).extraLayerCount {
        avifDiagnosticsPrintf(
            (*codec).diag,
            b"Too many layers sent. Expected %u layers, but got %u layers.\0" as *const u8
                as *const core::ffi::c_char,
            ((*encoder).extraLayerCount).wrapping_add(1 as u32),
            ((*codecInternal(codec)).currentLayer).wrapping_add(1 as u32),
        );
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    if (*encoder).extraLayerCount > 0 as u32 {
        aom_codec_control(
            &mut (*codecInternal(codec)).encoder as *mut aom_codec_ctx_t,
            AOME_SET_SPATIAL_LAYER_ID as i32,
            (*codecInternal(codec)).currentLayer,
        );
    }
    let mut aomScalingMode: aom_scaling_mode_t = aom_scaling_mode {
        h_scaling_mode: AOME_NORMAL,
        v_scaling_mode: AOME_NORMAL,
    };
    if avifFindAOMScalingMode(
        &mut (*encoder).scalingMode.horizontal,
        &mut aomScalingMode.h_scaling_mode,
    ) == 0
    {
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    if avifFindAOMScalingMode(
        &mut (*encoder).scalingMode.vertical,
        &mut aomScalingMode.v_scaling_mode,
    ) == 0
    {
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    if aomScalingMode.h_scaling_mode as u32 != AOME_NORMAL as i32 as u32
        || aomScalingMode.v_scaling_mode as u32 != AOME_NORMAL as i32 as u32
    {
        aom_codec_control(
            &mut (*codecInternal(codec)).encoder as *mut aom_codec_ctx_t,
            AOME_SET_SCALEMODE as i32,
            &mut aomScalingMode as *mut aom_scaling_mode_t,
        );
        static mut aomVersion_3_13_3: i32 =
            (3 as i32) << 16 as i32 | (13 as i32) << 8 as i32 | 3 as i32;
        if aomVersion < aomVersion_3_13_3
            && (*encoder).maxThreads > 1 as i32
            && (*encoder).extraLayerCount > 0 as u32
            && (*codecInternal(codec)).currentLayer == 0 as u32
        {
            aom_codec_control(
                &mut (*codecInternal(codec)).encoder as *mut aom_codec_ctx_t,
                AV1E_SET_ENABLE_RESTORATION as i32,
                0 as i32,
            );
        }
    }
    let mut aomImage: aom_image_t = aom_image {
        fmt: AOM_IMG_FMT_NONE,
        cp: AOM_CICP_CP_RESERVED_0,
        tc: AOM_CICP_TC_RESERVED_0,
        mc: AOM_CICP_MC_IDENTITY,
        monochrome: 0,
        csp: AOM_CSP_UNKNOWN,
        range: AOM_CR_STUDIO_RANGE,
        w: 0,
        h: 0,
        bit_depth: 0,
        d_w: 0,
        d_h: 0,
        r_w: 0,
        r_h: 0,
        x_chroma_shift: 0,
        y_chroma_shift: 0,
        planes: [0 as *mut u8; 3],
        stride: [0; 3],
        sz: 0,
        bps: 0,
        temporal_id: 0,
        spatial_id: 0,
        user_priv: 0 as *mut core::ffi::c_void,
        img_data: 0 as *mut u8,
        img_data_owner: 0,
        self_allocd: 0,
        metadata: 0 as *mut aom_metadata_array_t,
        fb_priv: 0 as *mut core::ffi::c_void,
    };
    let mut aomImageAllocated: avifBool =
        ((*image).width == 1 as u32 || (*image).height == 1 as u32) as i32;
    if aomImageAllocated != 0 {
        aom_img_alloc(
            &mut aomImage,
            (*codecInternal(codec)).aomFormat,
            (*image).width as u32,
            (*image).height as u32,
            16 as u32,
        );
    } else {
        memset(
            &mut aomImage as *mut aom_image_t as *mut core::ffi::c_void,
            0 as i32,
            ::core::mem::size_of::<aom_image_t>() as usize,
        );
        aomImage.fmt = (*codecInternal(codec)).aomFormat;
        aomImage.bit_depth = (if (*image).depth > 8 as u32 {
            16 as i32
        } else {
            8 as i32
        }) as u32;
        aomImage.w = (*image).width as u32;
        aomImage.h = (*image).height as u32;
        aomImage.d_w = (*image).width as u32;
        aomImage.d_h = (*image).height as u32;
        let mut bps: u32 = 0;
        if (*codecInternal(codec)).aomFormat as u32 == AOM_IMG_FMT_I420 as i32 as u32 {
            bps = 12 as u32;
        } else if (*codecInternal(codec)).aomFormat as u32 == AOM_IMG_FMT_I422 as i32 as u32 {
            bps = 16 as u32;
        } else if (*codecInternal(codec)).aomFormat as u32 == AOM_IMG_FMT_I444 as i32 as u32 {
            bps = 24 as u32;
        } else if (*codecInternal(codec)).aomFormat as u32 == AOM_IMG_FMT_I42016 as i32 as u32 {
            bps = 24 as u32;
        } else if (*codecInternal(codec)).aomFormat as u32 == AOM_IMG_FMT_I42216 as i32 as u32 {
            bps = 32 as u32;
        } else if (*codecInternal(codec)).aomFormat as u32 == AOM_IMG_FMT_I44416 as i32 as u32 {
            bps = 48 as u32;
        } else {
            bps = 16 as u32;
        }
        aomImage.bps = bps as i32;
        aomImage.x_chroma_shift =
            (if alpha != 0 || (*codecInternal(codec)).formatInfo.monochrome != 0 {
                1 as i32
            } else {
                (*codecInternal(codec)).formatInfo.chromaShiftX
            }) as u32;
        aomImage.y_chroma_shift =
            (if alpha != 0 || (*codecInternal(codec)).formatInfo.monochrome != 0 {
                1 as i32
            } else {
                (*codecInternal(codec)).formatInfo.chromaShiftY
            }) as u32;
    }
    if alpha != 0 {
        if aomImageAllocated != 0 {
            let bytesPerRow: u32 = ((if (*image).depth > 8 as u32 {
                2 as i32
            } else {
                1 as i32
            }) as u32)
                .wrapping_mul((*image).width);
            let mut j: u32 = 0 as u32;
            while j < (*image).height {
                let mut srcAlphaRow: *const u8 = &mut *((*image).alphaPlane)
                    .offset((j as usize).wrapping_mul((*image).alphaRowBytes as usize) as isize)
                    as *mut u8;
                let mut dstAlphaRow: *mut u8 =
                    &mut *(*(aomImage.planes).as_mut_ptr().offset(0 as i32 as isize)).offset(
                        (j as usize).wrapping_mul(
                            *(aomImage.stride).as_mut_ptr().offset(0 as i32 as isize) as usize,
                        ) as isize,
                    ) as *mut u8;
                memcpy(
                    dstAlphaRow as *mut core::ffi::c_void,
                    srcAlphaRow as *const core::ffi::c_void,
                    bytesPerRow as usize,
                );
                j = j.wrapping_add(1);
            }
        } else {
            aomImage.planes[0 as i32 as usize] = (*image).alphaPlane as *mut u8;
            aomImage.stride[0 as i32 as usize] = (*image).alphaRowBytes as i32;
        }
    } else {
        let mut yuvPlaneCount: i32 = 3 as i32;
        if (*image).yuvFormat as u32 == AVIF_PIXEL_FORMAT_YUV400 as i32 as u32 {
            yuvPlaneCount = 1 as i32;
        }
        if aomImageAllocated != 0 {
            let mut bytesPerPixel: u32 = (if (*image).depth > 8 as u32 {
                2 as i32
            } else {
                1 as i32
            }) as u32;
            let mut yuvPlane: i32 = 0 as i32;
            while yuvPlane < yuvPlaneCount {
                let mut planeWidth: u32 = avifImagePlaneWidth(image, yuvPlane);
                let mut planeHeight: u32 = avifImagePlaneHeight(image, yuvPlane);
                let mut bytesPerRow_0: u32 = bytesPerPixel.wrapping_mul(planeWidth);
                let mut j_0: u32 = 0 as u32;
                while j_0 < planeHeight {
                    let mut srcRow: *const u8 = &mut *(*((*image).yuvPlanes)
                        .as_ptr()
                        .offset(yuvPlane as isize))
                    .offset((j_0 as usize).wrapping_mul(
                        *((*image).yuvRowBytes).as_ptr().offset(yuvPlane as isize) as usize,
                    ) as isize) as *mut u8;
                    let mut dstRow: *mut u8 = &mut *(*(aomImage.planes)
                        .as_mut_ptr()
                        .offset(yuvPlane as isize))
                    .offset((j_0 as usize).wrapping_mul(
                        *(aomImage.stride).as_mut_ptr().offset(yuvPlane as isize) as usize,
                    ) as isize) as *mut u8;
                    memcpy(
                        dstRow as *mut core::ffi::c_void,
                        srcRow as *const core::ffi::c_void,
                        bytesPerRow_0 as usize,
                    );
                    j_0 = j_0.wrapping_add(1);
                }
                yuvPlane += 1;
            }
        } else {
            let mut yuvPlane_0: i32 = 0 as i32;
            while yuvPlane_0 < yuvPlaneCount {
                aomImage.planes[yuvPlane_0 as usize] =
                    (*image).yuvPlanes[yuvPlane_0 as usize] as *mut u8;
                aomImage.stride[yuvPlane_0 as usize] =
                    (*image).yuvRowBytes[yuvPlane_0 as usize] as i32;
                yuvPlane_0 += 1;
            }
        }
    }
    let mut encodeFlags: aom_enc_frame_flags_t = 0 as aom_enc_frame_flags_t;
    if addImageFlags & AVIF_ADD_IMAGE_FLAG_FORCE_KEYFRAME as i32 as avifAddImageFlags != 0 {
        encodeFlags |= AOM_EFLAG_FORCE_KF as aom_enc_frame_flags_t;
    }
    if (*codecInternal(codec)).currentLayer > 0 as u32 {
        encodeFlags |= (AOM_EFLAG_NO_REF_GF
            | AOM_EFLAG_NO_REF_ARF
            | AOM_EFLAG_NO_REF_BWD
            | AOM_EFLAG_NO_REF_ARF2
            | AOM_EFLAG_NO_UPD_GF
            | AOM_EFLAG_NO_UPD_ARF) as aom_enc_frame_flags_t;
    }
    let mut encodeErr: aom_codec_err_t = aom_codec_encode(
        &mut (*codecInternal(codec)).encoder,
        &mut aomImage,
        0 as aom_codec_pts_t,
        1 as core::ffi::c_ulong,
        encodeFlags,
    );
    if aomImageAllocated != 0 {
        aom_img_free(&mut aomImage);
    }
    if encodeErr as u32 != AOM_CODEC_OK as i32 as u32 {
        aomDiagPrintf(
            (*codec).diag,
            b"aom_codec_encode()\0" as *const u8 as *const core::ffi::c_char,
            &mut (*codecInternal(codec)).encoder,
        );
        return AVIF_RESULT_UNKNOWN_ERROR;
    }
    let mut iter: aom_codec_iter_t = 0 as aom_codec_iter_t;
    loop {
        let mut pkt: *const aom_codec_cx_pkt_t =
            aom_codec_get_cx_data(&mut (*codecInternal(codec)).encoder, &mut iter);
        if pkt.is_null() {
            break;
        }
        if (*pkt).kind as u32 == AOM_CODEC_CX_FRAME_PKT as i32 as u32 {
            let result__: avifResult = avifCodecEncodeOutputAddSample(
                output,
                (*pkt).data.frame.buf as *const u8,
                (*pkt).data.frame.sz,
                ((*pkt).data.frame.flags & 0x1 as aom_codec_frame_flags_t) as avifBool,
            ) as avifResult;
            if result__ as u32 != AVIF_RESULT_OK as i32 as u32 {
                return result__;
            }
        }
    }
    if addImageFlags & AVIF_ADD_IMAGE_FLAG_SINGLE as i32 as avifAddImageFlags != 0
        || (*encoder).extraLayerCount > 0 as u32
            && (*encoder).extraLayerCount == (*codecInternal(codec)).currentLayer
    {
        if aomCodecEncodeFinish(codec, output) == 0 {
            return AVIF_RESULT_UNKNOWN_ERROR;
        }
        aom_codec_destroy(&mut (*codecInternal(codec)).encoder);
        (*codecInternal(codec)).encoderInitialized = AVIF_FALSE;
    }
    if (*encoder).extraLayerCount > 0 as u32 {
        (*codecInternal(codec)).currentLayer =
            ((*codecInternal(codec)).currentLayer).wrapping_add(1);
    }
    return AVIF_RESULT_OK;
}
#[cfg(feature = "codec-aom-encode")]
unsafe extern "C" fn aomCodecEncodeFinish(
    mut codec: *mut avifCodec,
    mut output: *mut avifCodecEncodeOutput,
) -> avifBool {
    if (*codecInternal(codec)).encoderInitialized == 0 {
        return AVIF_TRUE;
    }
    loop {
        if aom_codec_encode(
            &mut (*codecInternal(codec)).encoder,
            0 as *const aom_image_t,
            0 as aom_codec_pts_t,
            1 as core::ffi::c_ulong,
            0 as aom_enc_frame_flags_t,
        ) as u32
            != AOM_CODEC_OK as i32 as u32
        {
            aomDiagPrintf(
                (*codec).diag,
                b"aom_codec_encode() with img=NULL\0" as *const u8 as *const core::ffi::c_char,
                &mut (*codecInternal(codec)).encoder,
            );
            return AVIF_FALSE;
        }
        let mut gotPacket: avifBool = AVIF_FALSE;
        let mut iter: aom_codec_iter_t = 0 as aom_codec_iter_t;
        loop {
            let mut pkt: *const aom_codec_cx_pkt_t =
                aom_codec_get_cx_data(&mut (*codecInternal(codec)).encoder, &mut iter);
            if pkt.is_null() {
                break;
            }
            if (*pkt).kind as u32 == AOM_CODEC_CX_FRAME_PKT as i32 as u32 {
                gotPacket = AVIF_TRUE;
                let result: avifResult = avifCodecEncodeOutputAddSample(
                    output,
                    (*pkt).data.frame.buf as *const u8,
                    (*pkt).data.frame.sz,
                    ((*pkt).data.frame.flags & AOM_FRAME_IS_KEY as aom_codec_frame_flags_t)
                        as avifBool,
                ) as avifResult;
                if result as u32 != AVIF_RESULT_OK as i32 as u32 {
                    avifDiagnosticsPrintf(
                        (*codec).diag,
                        b"avifCodecEncodeOutputAddSample() failed: %s\0" as *const u8
                            as *const core::ffi::c_char,
                        avifResultToString(result),
                    );
                    return AVIF_FALSE;
                }
            }
        }
        if gotPacket == 0 {
            break;
        }
    }
    return AVIF_TRUE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifCodecVersionAOM")]
pub unsafe extern "C" fn avifCodecVersionAOM() -> *const core::ffi::c_char {
    return aom_codec_version_str();
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifCodecCreateAOM")]
pub unsafe extern "C" fn avifCodecCreateAOM() -> *mut avifCodec {
    let mut codec: *mut avifCodec =
        avifCalloc(1 as usize, ::core::mem::size_of::<avifCodec>() as usize) as *mut avifCodec;
    if codec.is_null() {
        return 0 as *mut avifCodec;
    }
    #[cfg(feature = "codec-aom-decode")]
    {
        (*codec).getNextImage = Some(
            aomCodecGetNextImage
                as unsafe extern "C" fn(
                    *mut avifCodec,
                    *const avifDecodeSample,
                    avifBool,
                    *mut avifBool,
                    *mut avifImage,
                ) -> avifBool,
        ) as avifCodecGetNextImageFunc;
    }
    #[cfg(feature = "codec-aom-encode")]
    {
        (*codec).encodeImage = Some(
            aomCodecEncodeImage
                as unsafe extern "C" fn(
                    *mut avifCodec,
                    *mut avifEncoder,
                    *const avifImage,
                    avifBool,
                    i32,
                    i32,
                    i32,
                    avifEncoderChanges,
                    avifBool,
                    avifAddImageFlags,
                    *mut avifCodecEncodeOutput,
                ) -> avifResult,
        ) as avifCodecEncodeImageFunc;
        (*codec).encodeFinish = Some(
            aomCodecEncodeFinish
                as unsafe extern "C" fn(*mut avifCodec, *mut avifCodecEncodeOutput) -> avifBool,
        ) as avifCodecEncodeFinishFunc;
    }
    (*codec).destroyInternal =
        Some(aomCodecDestroyInternal as unsafe extern "C" fn(*mut avifCodec) -> ())
            as avifCodecDestroyInternalFunc;
    (*codec).internal = avifCalloc(
        1 as usize,
        ::core::mem::size_of::<avifCodecInternal>() as usize,
    ) as *mut crate::types::avifCodecInternal;
    if ((*codec).internal).is_null() {
        avifFree(codec as *mut core::ffi::c_void);
        return 0 as *mut avifCodec;
    }
    return codec;
}
unsafe extern "C" fn run_static_initializers() {
    scalingModeMapSize = (::core::mem::size_of::<[aomScalingModeMapList; 7]>() as usize)
        .wrapping_div(::core::mem::size_of::<aomScalingModeMapList>() as usize)
        as i32;
}
#[used]
#[cfg_attr(target_os = "linux", link_section = ".init_array")]
#[cfg_attr(target_os = "windows", link_section = ".CRT$XCU")]
#[cfg_attr(target_os = "macos", link_section = "__DATA,__mod_init_func")]
#[cfg_attr(libavif_rs_asan, sanitize(address = "off"))]
static INIT_ARRAY: [unsafe extern "C" fn(); 1] = [run_static_initializers];
