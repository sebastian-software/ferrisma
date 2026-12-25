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
pub const TWO_LAYER_ALL_INTRA_QUALITY_THRESHOLD: i32 = 10;
/// Return this codec's private state, which `avifCodec` holds behind an opaque pointer.
///
/// # Safety
///
/// `codec` must come from [`avifCodecCreateAOM`].
#[inline(always)]
unsafe fn codecInternal(codec: *mut avifCodec) -> *mut avifCodecInternal {
    (*codec).internal.cast()
}
unsafe extern "C" fn aomCodecDestroyInternal(codec: *mut avifCodec) {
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
    diag: *mut avifDiagnostics,
    func: *const core::ffi::c_char,
    ctx: *const aom_codec_ctx_t,
) {
    let error: *const core::ffi::c_char = aom_codec_error(ctx);
    let error_detail: *const core::ffi::c_char = aom_codec_error_detail(ctx);
    avifDiagnosticsPrintf(
        diag,
        c"%s failed: %s: %s".as_ptr(),
        func,
        error,
        if !error_detail.is_null() {
            error_detail
        } else {
            c"no error detail".as_ptr()
        },
    );
}
#[cfg(feature = "codec-aom-decode")]
unsafe extern "C" fn aomCodecGetNextImage(
    codec: *mut avifCodec,
    mut sample: *const avifDecodeSample,
    alpha: avifBool,
    isLimitedRangeAlpha: *mut avifBool,
    image: *mut avifImage,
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
            0,
            size_of::<aom_codec_dec_cfg_t>(),
        );
        cfg.threads = (*codec).maxThreads as u32;
        cfg.allow_lowbitdepth = 1;
        if aom_codec_dec_init_ver(
            &mut (*codecInternal(codec)).decoder,
            decoderInterface,
            &cfg,
            0,
            AOM_DECODER_ABI_VERSION,
        ) as u64
            != 0
        {
            aomDiagPrintf(
                (*codec).diag,
                c"aom_codec_dec_init()".as_ptr(),
                &(*codecInternal(codec)).decoder,
            );
            return AVIF_FALSE;
        }
        (*codecInternal(codec)).decoderInitialized = AVIF_TRUE;
        if (*codec).imageSizeLimit != 0
            && aom_codec_control(
                &mut (*codecInternal(codec)).decoder as *mut aom_codec_ctx_t,
                AOMD_SET_FRAME_SIZE_LIMIT as i32,
                (*codec).imageSizeLimit,
            ) as u32
                != 0
        {
            aomDiagPrintf(
                (*codec).diag,
                c"aom_codec_control(AOMD_SET_FRAME_SIZE_LIMIT)".as_ptr(),
                &(*codecInternal(codec)).decoder,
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
                c"aom_codec_control(AV1D_SET_OUTPUT_ALL_LAYERS)".as_ptr(),
                &(*codecInternal(codec)).decoder,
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
                c"aom_codec_control(AV1D_SET_OPERATING_POINT)".as_ptr(),
                &(*codecInternal(codec)).decoder,
            );
            return AVIF_FALSE;
        }
        (*codecInternal(codec)).iter = 0 as aom_codec_iter_t;
    }
    let mut nextFrame: *mut aom_image_t = core::ptr::null_mut();
    let mut spatialID: u8 = AVIF_SPATIAL_ID_UNSET as u8;
    loop {
        nextFrame = aom_codec_get_frame(
            &mut (*codecInternal(codec)).decoder,
            &mut (*codecInternal(codec)).iter,
        );
        if !nextFrame.is_null() {
            if (spatialID as i32 == AVIF_SPATIAL_ID_UNSET) {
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
                    c"aom_codec_decode()".as_ptr(),
                    &(*codecInternal(codec)).decoder,
                );
                return AVIF_FALSE;
            }
            spatialID = (*sample).spatialID;
            sample = core::ptr::null();
        }
    }
    if !nextFrame.is_null() {
        (*codecInternal(codec)).image = nextFrame;
    } else if alpha != 0 && !((*codecInternal(codec)).image).is_null() {
    } else {
        return AVIF_FALSE;
    }
    let isColor: avifBool = (alpha == 0) as i32;
    if isColor != 0 {
        let mut yuvFormat: avifPixelFormat = AVIF_PIXEL_FORMAT_NONE;
        match (*(*codecInternal(codec)).image).fmt {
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
        (*image).width = (*(*codecInternal(codec)).image).d_w;
        (*image).height = (*(*codecInternal(codec)).image).d_h;
        (*image).depth = (*(*codecInternal(codec)).image).bit_depth;
        (*image).yuvFormat = yuvFormat;
        (*image).yuvRange = (if (*(*codecInternal(codec)).image).range == AOM_CR_STUDIO_RANGE {
            AVIF_RANGE_LIMITED as i32
        } else {
            AVIF_RANGE_FULL as i32
        }) as avifRange;
        (*image).yuvChromaSamplePosition = (*(*codecInternal(codec)).image).csp;
        (*image).colorPrimaries = (*(*codecInternal(codec)).image).cp as avifColorPrimaries;
        (*image).transferCharacteristics =
            (*(*codecInternal(codec)).image).tc as avifTransferCharacteristics;
        (*image).matrixCoefficients = (*(*codecInternal(codec)).image).mc as avifMatrixCoefficients;
        avifImageFreePlanes(image, AVIF_PLANES_YUV);
        let yuvPlaneCount: i32 = if yuvFormat == AVIF_PIXEL_FORMAT_YUV400 {
            1
        } else {
            3
        };
        let mut yuvPlane: i32 = 0;
        while yuvPlane < yuvPlaneCount {
            (*image).yuvPlanes[yuvPlane as usize] =
                (*(*codecInternal(codec)).image).planes[yuvPlane as usize] as *mut u8;
            (*image).yuvRowBytes[yuvPlane as usize] =
                (*(*codecInternal(codec)).image).stride[yuvPlane as usize] as u32;
            yuvPlane += 1;
        }
        (*image).imageOwnsYUVPlanes = AVIF_FALSE;
    } else {
        (*image).width = (*(*codecInternal(codec)).image).d_w;
        (*image).height = (*(*codecInternal(codec)).image).d_h;
        (*image).depth = (*(*codecInternal(codec)).image).bit_depth;
        avifImageFreePlanes(image, AVIF_PLANES_A);
        (*image).alphaPlane = (*(*codecInternal(codec)).image).planes[0] as *mut u8;
        (*image).alphaRowBytes = (*(*codecInternal(codec)).image).stride[0] as u32;
        *isLimitedRangeAlpha =
            ((*(*codecInternal(codec)).image).range == AOM_CR_STUDIO_RANGE) as i32 as avifBool;
        (*image).imageOwnsAlphaPlane = AVIF_FALSE;
    }
    AVIF_TRUE
}
unsafe extern "C" fn avifImageCalcAOMFmt(
    image: *const avifImage,
    alpha: avifBool,
) -> aom_img_fmt_t {
    let mut fmt: aom_img_fmt_t = AOM_IMG_FMT_NONE;
    if alpha != 0 {
        fmt = AOM_IMG_FMT_I420;
    } else {
        match (*image).yuvFormat {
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
    if (*image).depth > 8 {
        fmt = ::core::mem::transmute::<u32, aom_img_fmt_t>(fmt | AOM_IMG_FMT_HIGHBITDEPTH);
    }
    fmt
}
unsafe extern "C" fn aomOptionParseEnum(
    str: *const core::ffi::c_char,
    enums: *const aomOptionEnumList,
    val: *mut i32,
) -> avifBool {
    let mut listptr: *const aomOptionEnumList = core::ptr::null();
    let mut rawval: core::ffi::c_long = 0;
    let mut endptr: *mut core::ffi::c_char = core::ptr::null_mut();
    rawval = strtol(str, &mut endptr, 10);
    if *str as i32 != '\0' as i32 && *endptr as i32 == '\0' as i32 {
        listptr = enums;
        while !(*listptr).name.is_null() {
            if (*listptr).val as core::ffi::c_long == rawval {
                *val = rawval as i32;
                return AVIF_TRUE;
            }
            listptr = listptr.add(1);
        }
    }
    listptr = enums;
    while !(*listptr).name.is_null() {
        if strcmp(str, (*listptr).name) == 0 {
            *val = (*listptr).val;
            return AVIF_TRUE;
        }
        listptr = listptr.add(1);
    }
    AVIF_FALSE
}
static mut endUsageEnum: [aomOptionEnumList; 5] = [
    aomOptionEnumList {
        name: c"vbr".as_ptr(),
        val: AOM_VBR as i32,
    },
    aomOptionEnumList {
        name: c"cbr".as_ptr(),
        val: AOM_CBR as i32,
    },
    aomOptionEnumList {
        name: c"cq".as_ptr(),
        val: AOM_CQ as i32,
    },
    aomOptionEnumList {
        name: c"q".as_ptr(),
        val: AOM_Q as i32,
    },
    aomOptionEnumList {
        name: core::ptr::null(),
        val: 0,
    },
];
unsafe extern "C" fn avifKeyEqualsName(
    key: *const core::ffi::c_char,
    name: *const core::ffi::c_char,
    alpha: avifBool,
) -> avifBool {
    let prefix: *const core::ffi::c_char = if alpha != 0 {
        c"alpha:".as_ptr()
    } else {
        c"color:".as_ptr()
    };
    let prefixLen: usize = 6;
    let shortPrefix: *const core::ffi::c_char = if alpha != 0 {
        c"a:".as_ptr()
    } else {
        c"c:".as_ptr()
    };
    let shortPrefixLen: usize = 2;
    (strcmp(key, name) == 0
        || strncmp(key, prefix, prefixLen) == 0 && strcmp(key.add(prefixLen), name) == 0
        || strncmp(key, shortPrefix, shortPrefixLen) == 0
            && strcmp(key.add(shortPrefixLen), name) == 0) as i32
}
static mut tuneIqEnum: [aomOptionEnumList; 2] = [
    aomOptionEnumList {
        name: c"iq".as_ptr(),
        val: AOM_TUNE_IQ as i32,
    },
    aomOptionEnumList {
        name: core::ptr::null(),
        val: 0,
    },
];
unsafe extern "C" fn avifAOMOptionsContainExplicitTuning(
    codec: *const avifCodec,
    alpha: avifBool,
    useTuneIq: *mut avifBool,
) -> avifBool {
    *useTuneIq = AVIF_FALSE;
    let mut isAnyTuneDefined: avifBool = AVIF_FALSE;
    let mut i: u32 = 0;
    while i < (*(*codec).csOptions).count {
        let entry: *const avifCodecSpecificOption =
            (*(*codec).csOptions).entries.offset(i as isize);
        if avifKeyEqualsName((*entry).key, c"tune".as_ptr(), alpha) != 0 {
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
    isAnyTuneDefined
}
unsafe extern "C" fn avifProcessAOMOptionsPreInit(
    codec: *mut avifCodec,
    alpha: avifBool,
    cfg: *mut aom_codec_enc_cfg,
) -> avifBool {
    let mut i: u32 = 0;
    while i < (*(*codec).csOptions).count {
        let entry: *const avifCodecSpecificOption =
            (*(*codec).csOptions).entries.offset(i as isize);
        let mut val: i32 = 0;
        if avifKeyEqualsName((*entry).key, c"end-usage".as_ptr(), alpha) != 0 {
            if aomOptionParseEnum(
                (*entry).value,
                core::ptr::addr_of!(endUsageEnum).cast::<aomOptionEnumList>(),
                &mut val,
            ) == 0
            {
                avifDiagnosticsPrintf(
                    (*codec).diag,
                    c"Invalid value for end-usage: %s".as_ptr(),
                    (*entry).value,
                );
                return AVIF_FALSE;
            }
            (*cfg).rc_end_usage = val as aom_rc_mode;
        }
        i = i.wrapping_add(1);
    }
    AVIF_TRUE
}
unsafe extern "C" fn avifProcessAOMOptionsPostInit(
    codec: *mut avifCodec,
    alpha: avifBool,
) -> avifBool {
    let mut i: u32 = 0;
    while i < (*(*codec).csOptions).count {
        let entry: *const avifCodecSpecificOption =
            (*(*codec).csOptions).entries.offset(i as isize);
        let otherPrefix: *const core::ffi::c_char = if alpha != 0 {
            c"color:".as_ptr()
        } else {
            c"alpha:".as_ptr()
        };
        let otherPrefixLen: usize = 6;
        let otherShortPrefix: *const core::ffi::c_char = if alpha != 0 {
            c"c:".as_ptr()
        } else {
            c"a:".as_ptr()
        };
        let otherShortPrefixLen: usize = 2;
        if !(strncmp((*entry).key, otherPrefix, otherPrefixLen) == 0
            || strncmp((*entry).key, otherShortPrefix, otherShortPrefixLen) == 0)
        {
            if (avifKeyEqualsName((*entry).key, c"end-usage".as_ptr(), alpha) == 0) {
                let prefix: *const core::ffi::c_char = if alpha != 0 {
                    c"alpha:".as_ptr()
                } else {
                    c"color:".as_ptr()
                };
                let prefixLen: usize = 6;
                let shortPrefix: *const core::ffi::c_char = if alpha != 0 {
                    c"a:".as_ptr()
                } else {
                    c"c:".as_ptr()
                };
                let shortPrefixLen: usize = 2;
                let mut key: *const core::ffi::c_char = (*entry).key;
                if strncmp(key, prefix, prefixLen) == 0 {
                    key = key.add(prefixLen);
                } else if strncmp(key, shortPrefix, shortPrefixLen) == 0 {
                    key = key.add(shortPrefixLen);
                }
                if aom_codec_set_option(&mut (*codecInternal(codec)).encoder, key, (*entry).value)
                    != AOM_CODEC_OK
                {
                    let error_detail: *const core::ffi::c_char =
                        aom_codec_error_detail(&(*codecInternal(codec)).encoder);
                    avifDiagnosticsPrintf(
                        (*codec).diag,
                        c"aom_codec_set_option(\"%s\", \"%s\") failed: %s: %s".as_ptr(),
                        key,
                        (*entry).value,
                        aom_codec_error(&(*codecInternal(codec)).encoder),
                        if !error_detail.is_null() {
                            error_detail
                        } else {
                            c"no error detail".as_ptr()
                        },
                    );
                    return AVIF_FALSE;
                }
            }
        }
        i = i.wrapping_add(1);
    }
    AVIF_TRUE
}
static mut scalingModeMap: [aomScalingModeMapList; 7] = [
    aomScalingModeMapList {
        avifMode: avifFraction { n: 1, d: 1 },
        aomMode: AOME_NORMAL,
    },
    aomScalingModeMapList {
        avifMode: avifFraction { n: 1, d: 2 },
        aomMode: AOME_ONETWO,
    },
    aomScalingModeMapList {
        avifMode: avifFraction { n: 1, d: 4 },
        aomMode: AOME_ONEFOUR,
    },
    aomScalingModeMapList {
        avifMode: avifFraction { n: 1, d: 8 },
        aomMode: AOME_ONEEIGHT,
    },
    aomScalingModeMapList {
        avifMode: avifFraction { n: 3, d: 4 },
        aomMode: AOME_THREEFOUR,
    },
    aomScalingModeMapList {
        avifMode: avifFraction { n: 3, d: 5 },
        aomMode: AOME_THREEFIVE,
    },
    aomScalingModeMapList {
        avifMode: avifFraction { n: 4, d: 5 },
        aomMode: AOME_FOURFIVE,
    },
];
static mut scalingModeMapSize: i32 = 0;
unsafe extern "C" fn avifFindAOMScalingMode(
    avifMode: *const avifFraction,
    aomMode: *mut AOM_SCALING_MODE,
) -> avifBool {
    let mut simplifiedFraction: avifFraction = *avifMode;
    avifFractionSimplify(&mut simplifiedFraction);
    let mut i: i32 = 0;
    while i < scalingModeMapSize {
        if scalingModeMap[i as usize].avifMode.n == simplifiedFraction.n
            && scalingModeMap[i as usize].avifMode.d == simplifiedFraction.d
        {
            *aomMode = scalingModeMap[i as usize].aomMode;
            return AVIF_TRUE;
        }
        i += 1;
    }
    AVIF_FALSE
}
unsafe extern "C" fn doesLevelMatch(
    width: i32,
    height: i32,
    levelWidth: i32,
    levelHeight: i32,
    levelDimMult: i32,
) -> avifBool {
    let levelLumaPels: i64 = levelWidth as i64 * levelHeight as i64;
    let lumaPels: i64 = width as i64 * height as i64;
    (lumaPels <= levelLumaPels
        && width <= levelWidth * levelDimMult
        && height <= levelHeight * levelDimMult) as i32
}
static mut tuneIqQualityToQuantizer: [i32; 101] = [
    63, 63, 63, 62, 62, 62, 61, 61, 60, 60, 59, 59, 58, 58, 57, 57, 56, 56, 55, 55, 54, 54, 53, 53,
    52, 52, 51, 51, 50, 50, 49, 49, 48, 48, 47, 46, 46, 45, 45, 44, 43, 43, 42, 42, 41, 40, 40, 39,
    39, 38, 37, 37, 36, 36, 35, 34, 33, 33, 32, 31, 30, 30, 29, 28, 27, 27, 26, 25, 24, 24, 23, 22,
    21, 21, 20, 19, 18, 18, 17, 16, 15, 15, 14, 13, 12, 12, 11, 10, 9, 9, 8, 7, 6, 6, 5, 4, 3, 3,
    2, 1, 0,
];
unsafe extern "C" fn aomQualityToQuantizer(quality: i32, isTuneIq: avifBool) -> i32 {
    let mut quantizer: i32 = 0;
    if isTuneIq != 0 {
        quantizer = tuneIqQualityToQuantizer[quality as usize];
    } else {
        quantizer = ((100 - quality) * 63 + 50) / 100;
    }
    quantizer
}
#[cfg(feature = "codec-aom-encode")]
unsafe extern "C" fn aomCodecEncodeImage(
    codec: *mut avifCodec,
    encoder: *mut avifEncoder,
    image: *const avifImage,
    alpha: avifBool,
    tileRowsLog2: i32,
    tileColsLog2: i32,
    quality: i32,
    mut encoderChanges: avifEncoderChanges,
    disableLaggedOutput: avifBool,
    addImageFlags: avifAddImageFlags,
    output: *mut avifCodecEncodeOutput,
) -> avifResult {
    if (*encoder).extraLayerCount > 0 && (*codecInternal(codec)).currentLayer == 0 {
        (*codecInternal(codec)).qualityFirstLayer = quality;
    }
    static mut aomVersion_3_14_0: i32 = (3) << 16 | (14) << 8;
    let aomVersion: i32 = aom_codec_version();
    let useAllIntraForLayered: avifBool = (aomVersion < aomVersion_3_14_0
        && (*encoder).extraLayerCount == 1
        && (*codecInternal(codec)).qualityFirstLayer <= TWO_LAYER_ALL_INTRA_QUALITY_THRESHOLD)
        as i32;
    let useAllIntra: avifBool =
        (addImageFlags & AVIF_ADD_IMAGE_FLAG_SINGLE != 0 || useAllIntraForLayered != 0) as i32;
    let mut aomUsage: u32 = AOM_USAGE_GOOD_QUALITY;
    if useAllIntra != 0 {
        aomUsage = AOM_USAGE_ALL_INTRA;
    }
    let mut aomCpuUsed: i32 = -(1);
    if (*encoder).speed != AVIF_SPEED_DEFAULT {
        aomCpuUsed = if (*encoder).speed < 0 {
            0
        } else if (9) < (*encoder).speed {
            9
        } else {
            (*encoder).speed
        };
        if aomCpuUsed >= 7 {
            if useAllIntra == 0 {
                aomUsage = AOM_USAGE_REALTIME;
            }
        }
    }
    static mut aomVersion_2_0_0: i32 = (2) << 16;
    if aomVersion <= aomVersion_2_0_0 {
        avifDiagnosticsPrintf(
            (*codec).diag,
            c"a libaom version strictly greater than 2.0.0 is required".as_ptr(),
        );
        return AVIF_RESULT_UNKNOWN_ERROR;
    }
    let mut useLibavifDefaultTuneMetric: avifBool = AVIF_FALSE;
    let mut libavifDefaultTuneMetric: aom_tune_metric = AOM_TUNE_PSNR;
    let mut useTuneIq: avifBool = 0;
    if (avifAOMOptionsContainExplicitTuning(codec, alpha, &mut useTuneIq) == 0) {
        if (*codecInternal(codec)).encoderInitialized == 0 {
            if quality == AVIF_QUALITY_LOSSLESS {
                useTuneIq = AVIF_FALSE;
            } else {
                useLibavifDefaultTuneMetric = AVIF_TRUE;
                if alpha != 0 {
                    libavifDefaultTuneMetric = AOM_TUNE_PSNR;
                } else {
                    libavifDefaultTuneMetric = AOM_TUNE_SSIM;
                    static mut aomVersion_3_13_0: i32 = (3) << 16 | (13) << 8;
                    if (*image).matrixCoefficients as i32
                        != AVIF_MATRIX_COEFFICIENTS_IDENTITY as i32
                        && (aomUsage == AOM_USAGE_ALL_INTRA && aomVersion >= aomVersion_3_13_0
                            || (*encoder).extraLayerCount > 0 && aomVersion >= aomVersion_3_14_0)
                    {
                        libavifDefaultTuneMetric = AOM_TUNE_IQ;
                    }
                }
                useTuneIq = (libavifDefaultTuneMetric == AOM_TUNE_IQ) as i32 as avifBool;
            }
        } else {
            useTuneIq = (*codecInternal(codec)).previousFrameUsedTuneIq;
        }
    }
    (*codecInternal(codec)).previousFrameUsedTuneIq = useTuneIq;
    let cfg: *mut aom_codec_enc_cfg = &mut (*codecInternal(codec)).cfg;
    let mut quantizerUpdated: avifBool = AVIF_FALSE;
    let quantizer: i32 = aomQualityToQuantizer(quality, useTuneIq);
    encoderChanges &= !(AVIF_ENCODER_CHANGE_SCALING_MODE as i32);
    if (*codecInternal(codec)).encoderInitialized == 0 {
        (*codecInternal(codec)).aomFormat = avifImageCalcAOMFmt(image, alpha);
        if (*codecInternal(codec)).aomFormat == AOM_IMG_FMT_NONE {
            return AVIF_RESULT_UNKNOWN_ERROR;
        }
        avifGetPixelFormatInfo((*image).yuvFormat, &mut (*codecInternal(codec)).formatInfo);
        let encoderInterface: *const aom_codec_iface_t = aom_codec_av1_cx();
        let err: aom_codec_err_t = aom_codec_enc_config_default(
            encoderInterface,
            cfg as *mut aom_codec_enc_cfg_t,
            aomUsage,
        );
        if err != AOM_CODEC_OK {
            avifDiagnosticsPrintf(
                (*codec).diag,
                c"aom_codec_enc_config_default() failed: %s".as_ptr(),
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
        let mut seqProfile: u8 = 0;
        if (*image).depth == 12 {
            seqProfile = 2;
        } else if alpha != 0 {
            seqProfile = 0;
        } else {
            match (*image).yuvFormat {
                1 => {
                    seqProfile = 1;
                }
                2 => {
                    seqProfile = 2;
                }
                3 => {
                    seqProfile = 0;
                }
                4 => {
                    seqProfile = 0;
                }
                0 | 5 | _ => {}
            }
        }
        (*cfg).g_profile = seqProfile as u32;
        (*cfg).g_bit_depth = (*image).depth;
        (*cfg).g_input_bit_depth = (*image).depth;
        (*cfg).g_w = (*image).width;
        (*cfg).g_h = (*image).height;
        (*cfg).g_forced_max_frame_width = (*encoder).width;
        (*cfg).g_forced_max_frame_height = (*encoder).height;
        static mut aomVersion_3_6_0: i32 = (3) << 16 | (6) << 8;
        if aomVersion == aomVersion_3_6_0 {
            if doesLevelMatch((*image).width as i32, (*image).height as i32, 8192, 4352, 2) == 0
                && (doesLevelMatch(
                    (*image).width as i32,
                    (*image).height as i32,
                    16384,
                    8704,
                    2,
                ) != 0
                    || doesLevelMatch(
                        (*image).width as i32,
                        (*image).height as i32,
                        32768,
                        17408,
                        2,
                    ) != 0)
            {
                avifDiagnosticsPrintf(
                    (*codec).diag,
                    c"Detected libaom v3.6.0 bug with large images. Upgrade to libaom v3.6.1 or later.".as_ptr(),
                );
                return AVIF_RESULT_UNKNOWN_ERROR;
            }
        }
        if addImageFlags & AVIF_ADD_IMAGE_FLAG_SINGLE != 0 {
            (*cfg).g_limit = 1;
        }
        if (useAllIntra == 0) {
            if (*encoder).keyframeInterval > 0 {
                (*cfg).kf_max_dist = (*encoder).keyframeInterval as u32;
            }
        }
        if (*encoder).extraLayerCount > 0 {
            (*cfg).g_limit = (*encoder).extraLayerCount.wrapping_add(1);
            (*cfg).g_lag_in_frames = 0;
            if aomVersion >= aomVersion_3_14_0 {
                if (*cfg).rc_end_usage == AOM_Q {
                    (*cfg).use_fixed_qp_offsets = 2;
                }
            }
        }
        if disableLaggedOutput != 0 {
            (*cfg).g_lag_in_frames = 0;
        }
        if ((*encoder).width != 0 || (*encoder).height != 0) && (*cfg).g_lag_in_frames > 1 {
            (*cfg).g_lag_in_frames = 1;
        }
        if (*encoder).maxThreads > 1 {
            (*cfg).g_threads = (if (*encoder).maxThreads < 64 {
                (*encoder).maxThreads
            } else {
                64
            }) as u32;
            static mut aomVersion_3_15_2: i32 = (3) << 16 | (15) << 8 | 2;
            if aom_codec_version() < aomVersion_3_15_2 {
                if aomUsage == AOM_USAGE_GOOD_QUALITY
                    && ((*encoder).width != 0 || (*encoder).height != 0)
                {
                    (*cfg).g_threads = 1;
                }
            }
        }
        if alpha != 0 || (*image).yuvFormat == AVIF_PIXEL_FORMAT_YUV400 {
            (*cfg).monochrome = 1;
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
        minQuantizer = if minQuantizer < 0 {
            0
        } else if (63) < minQuantizer {
            63
        } else {
            minQuantizer
        };
        maxQuantizer = if maxQuantizer < 0 {
            0
        } else if (63) < maxQuantizer {
            63
        } else {
            maxQuantizer
        };
        if (*cfg).rc_end_usage == AOM_VBR || (*cfg).rc_end_usage == AOM_CBR {
            if quantizer == AVIF_QUANTIZER_LOSSLESS {
                minQuantizer = AVIF_QUANTIZER_LOSSLESS;
                maxQuantizer = AVIF_QUANTIZER_LOSSLESS;
            } else {
                minQuantizer = if quantizer - 4 > minQuantizer {
                    quantizer - 4
                } else {
                    minQuantizer
                };
                maxQuantizer = if (quantizer + 4) < maxQuantizer {
                    quantizer + 4
                } else {
                    maxQuantizer
                };
            }
        }
        (*cfg).rc_min_quantizer = minQuantizer as u32;
        (*cfg).rc_max_quantizer = maxQuantizer as u32;
        quantizerUpdated = AVIF_TRUE;
        let mut encoderFlags: aom_codec_flags_t = 0;
        if (*image).depth > 8 {
            encoderFlags |= AOM_CODEC_USE_HIGHBITDEPTH;
        }
        if aom_codec_enc_init_ver(
            &mut (*codecInternal(codec)).encoder,
            encoderInterface,
            cfg,
            encoderFlags,
            AOM_ENCODER_ABI_VERSION,
        ) != AOM_CODEC_OK
        {
            aomDiagPrintf(
                (*codec).diag,
                c"aom_codec_enc_init()".as_ptr(),
                &(*codecInternal(codec)).encoder,
            );
            return AVIF_RESULT_UNKNOWN_ERROR;
        }
        (*codecInternal(codec)).encoderInitialized = AVIF_TRUE;
        if (*cfg).rc_end_usage == AOM_CQ || (*cfg).rc_end_usage == AOM_Q {
            aom_codec_control(
                &mut (*codecInternal(codec)).encoder as *mut aom_codec_ctx_t,
                AOME_SET_CQ_LEVEL as i32,
                quantizer,
            );
        }
        let lossless: avifBool = (quantizer == AVIF_QUANTIZER_LOSSLESS) as i32;
        if lossless != 0 {
            aom_codec_control(
                &mut (*codecInternal(codec)).encoder as *mut aom_codec_ctx_t,
                AV1E_SET_LOSSLESS as i32,
                1,
            );
        }
        if tileRowsLog2 != 0 {
            aom_codec_control(
                &mut (*codecInternal(codec)).encoder as *mut aom_codec_ctx_t,
                AV1E_SET_TILE_ROWS as i32,
                tileRowsLog2,
            );
        }
        if tileColsLog2 != 0 {
            aom_codec_control(
                &mut (*codecInternal(codec)).encoder as *mut aom_codec_ctx_t,
                AV1E_SET_TILE_COLUMNS as i32,
                tileColsLog2,
            );
        }
        if (*encoder).extraLayerCount > 0 {
            let layerCount: i32 = (*encoder).extraLayerCount.wrapping_add(1) as i32;
            if aom_codec_control(
                &mut (*codecInternal(codec)).encoder as *mut aom_codec_ctx_t,
                AOME_SET_NUMBER_SPATIAL_LAYERS as i32,
                layerCount,
            ) as u32
                != AOM_CODEC_OK
            {
                aomDiagPrintf(
                    (*codec).diag,
                    c"aom_codec_control(AOME_SET_NUMBER_SPATIAL_LAYERS)".as_ptr(),
                    &(*codecInternal(codec)).encoder,
                );
                return AVIF_RESULT_UNKNOWN_ERROR;
            }
        }
        if aomCpuUsed != -(1) {
            if aom_codec_control(
                &mut (*codecInternal(codec)).encoder as *mut aom_codec_ctx_t,
                AOME_SET_CPUUSED as i32,
                aomCpuUsed,
            ) as u32
                != AOM_CODEC_OK
            {
                aomDiagPrintf(
                    (*codec).diag,
                    c"aom_codec_control(AOME_SET_CPUUSED)".as_ptr(),
                    &(*codecInternal(codec)).encoder,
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
            if (*image).yuvChromaSamplePosition != AVIF_CHROMA_SAMPLE_POSITION_UNKNOWN {
                aom_codec_control(
                    &mut (*codecInternal(codec)).encoder as *mut aom_codec_ctx_t,
                    AV1E_SET_CHROMA_SAMPLE_POSITION as i32,
                    (*image).yuvChromaSamplePosition as i32,
                );
            }
            if (*image).yuvRange != AVIF_RANGE_LIMITED {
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
                1,
            );
        }
        if useLibavifDefaultTuneMetric != 0
            && aom_codec_control(
                &mut (*codecInternal(codec)).encoder as *mut aom_codec_ctx_t,
                AOME_SET_TUNING as i32,
                libavifDefaultTuneMetric,
            ) as u32
                != AOM_CODEC_OK
        {
            aomDiagPrintf(
                (*codec).diag,
                c"aom_codec_control(AOME_SET_TUNING)".as_ptr(),
                &(*codecInternal(codec)).encoder,
            );
            return AVIF_RESULT_UNKNOWN_ERROR;
        }
        if avifProcessAOMOptionsPostInit(codec, alpha) == 0 {
            return AVIF_RESULT_INVALID_CODEC_SPECIFIC_OPTION;
        }
        static mut aomVersion_3_15_2_0: i32 = (3) << 16 | (15) << 8 | 2;
        if aomVersion < aomVersion_3_15_2_0 && (*image).depth == 12 {
            if aom_codec_control(
                &mut (*codecInternal(codec)).encoder as *mut aom_codec_ctx_t,
                AV1E_SET_ENABLE_RESTORATION as i32,
                0,
            ) as u32
                != AOM_CODEC_OK
            {
                aomDiagPrintf(
                    (*codec).diag,
                    c"aom_codec_control(AV1E_SET_ENABLE_RESTORATION)".as_ptr(),
                    &(*codecInternal(codec)).encoder,
                );
                return AVIF_RESULT_UNKNOWN_ERROR;
            }
        }
    } else {
        let mut dimensionsChanged: avifBool = AVIF_FALSE;
        if (*cfg).g_w != (*image).width || (*cfg).g_h != (*image).height {
            (*cfg).g_w = (*image).width;
            (*cfg).g_h = (*image).height;
            dimensionsChanged = AVIF_TRUE;
        }
        if alpha != 0 {
            if encoderChanges
                & (AVIF_ENCODER_CHANGE_MIN_QUANTIZER_ALPHA as i32
                    | AVIF_ENCODER_CHANGE_MAX_QUANTIZER_ALPHA as i32)
                != 0
            {
                (*cfg).rc_min_quantizer = (if (*encoder).minQuantizerAlpha < 0 {
                    0
                } else if (63) < (*encoder).minQuantizerAlpha {
                    63
                } else {
                    (*encoder).minQuantizerAlpha
                }) as u32;
                (*cfg).rc_max_quantizer = (if (*encoder).maxQuantizerAlpha < 0 {
                    0
                } else if (63) < (*encoder).maxQuantizerAlpha {
                    63
                } else {
                    (*encoder).maxQuantizerAlpha
                }) as u32;
                quantizerUpdated = AVIF_TRUE;
            }
        } else if encoderChanges
            & (AVIF_ENCODER_CHANGE_MIN_QUANTIZER as i32 | AVIF_ENCODER_CHANGE_MAX_QUANTIZER as i32)
            != 0
        {
            (*cfg).rc_min_quantizer = (if (*encoder).minQuantizer < 0 {
                0
            } else if (63) < (*encoder).minQuantizer {
                63
            } else {
                (*encoder).minQuantizer
            }) as u32;
            (*cfg).rc_max_quantizer = (if (*encoder).maxQuantizer < 0 {
                0
            } else if (63) < (*encoder).maxQuantizer {
                63
            } else {
                (*encoder).maxQuantizer
            }) as u32;
            quantizerUpdated = AVIF_TRUE;
        }
        let qualityChangedBit: i32 = if alpha != 0 {
            AVIF_ENCODER_CHANGE_QUALITY_ALPHA as i32
        } else {
            AVIF_ENCODER_CHANGE_QUALITY as i32
        };
        if encoderChanges & qualityChangedBit != 0 {
            if (*cfg).rc_end_usage == AOM_VBR || (*cfg).rc_end_usage == AOM_CBR {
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
                    minQuantizer_0 = if minQuantizer_0 < 0 {
                        0
                    } else if (63) < minQuantizer_0 {
                        63
                    } else {
                        minQuantizer_0
                    };
                    maxQuantizer_0 = if maxQuantizer_0 < 0 {
                        0
                    } else if (63) < maxQuantizer_0 {
                        63
                    } else {
                        maxQuantizer_0
                    };
                    (*cfg).rc_min_quantizer = (if quantizer - 4 > minQuantizer_0 {
                        quantizer - 4
                    } else {
                        minQuantizer_0
                    }) as u32;
                    (*cfg).rc_max_quantizer = (if (quantizer + 4) < maxQuantizer_0 {
                        quantizer + 4
                    } else {
                        maxQuantizer_0
                    }) as u32;
                }
                quantizerUpdated = AVIF_TRUE;
            }
        }
        if quantizerUpdated != 0 || dimensionsChanged != 0 {
            let err_0: aom_codec_err_t =
                aom_codec_enc_config_set(&mut (*codecInternal(codec)).encoder, cfg);
            if err_0 != AOM_CODEC_OK {
                aomDiagPrintf(
                    (*codec).diag,
                    c"aom_codec_enc_config_set()".as_ptr(),
                    &(*codecInternal(codec)).encoder,
                );
                return AVIF_RESULT_UNKNOWN_ERROR;
            }
        }
        if encoderChanges & AVIF_ENCODER_CHANGE_TILE_ROWS_LOG2 as i32 != 0 {
            aom_codec_control(
                &mut (*codecInternal(codec)).encoder as *mut aom_codec_ctx_t,
                AV1E_SET_TILE_ROWS as i32,
                tileRowsLog2,
            );
        }
        if encoderChanges & AVIF_ENCODER_CHANGE_TILE_COLS_LOG2 as i32 != 0 {
            aom_codec_control(
                &mut (*codecInternal(codec)).encoder as *mut aom_codec_ctx_t,
                AV1E_SET_TILE_COLUMNS as i32,
                tileColsLog2,
            );
        }
        if encoderChanges & qualityChangedBit != 0 {
            if (*cfg).rc_end_usage == AOM_CQ || (*cfg).rc_end_usage == AOM_Q {
                aom_codec_control(
                    &mut (*codecInternal(codec)).encoder as *mut aom_codec_ctx_t,
                    AOME_SET_CQ_LEVEL as i32,
                    quantizer,
                );
            }
            let lossless_0: avifBool = (quantizer == AVIF_QUANTIZER_LOSSLESS) as i32;
            aom_codec_control(
                &mut (*codecInternal(codec)).encoder as *mut aom_codec_ctx_t,
                AV1E_SET_LOSSLESS as i32,
                lossless_0,
            );
        }
        if encoderChanges & AVIF_ENCODER_CHANGE_CODEC_SPECIFIC as i32 != 0 {
            if avifProcessAOMOptionsPostInit(codec, alpha) == 0 {
                return AVIF_RESULT_INVALID_CODEC_SPECIFIC_OPTION;
            }
        }
    }
    if (*codecInternal(codec)).currentLayer > (*encoder).extraLayerCount {
        avifDiagnosticsPrintf(
            (*codec).diag,
            c"Too many layers sent. Expected %u layers, but got %u layers.".as_ptr(),
            (*encoder).extraLayerCount.wrapping_add(1),
            (*codecInternal(codec)).currentLayer.wrapping_add(1),
        );
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    if (*encoder).extraLayerCount > 0 {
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
        &(*encoder).scalingMode.horizontal,
        &mut aomScalingMode.h_scaling_mode,
    ) == 0
    {
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    if avifFindAOMScalingMode(
        &(*encoder).scalingMode.vertical,
        &mut aomScalingMode.v_scaling_mode,
    ) == 0
    {
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    if aomScalingMode.h_scaling_mode != AOME_NORMAL || aomScalingMode.v_scaling_mode != AOME_NORMAL
    {
        aom_codec_control(
            &mut (*codecInternal(codec)).encoder as *mut aom_codec_ctx_t,
            AOME_SET_SCALEMODE as i32,
            &mut aomScalingMode as *mut aom_scaling_mode_t,
        );
        static mut aomVersion_3_13_3: i32 = (3) << 16 | (13) << 8 | 3;
        if aomVersion < aomVersion_3_13_3
            && (*encoder).maxThreads > 1
            && (*encoder).extraLayerCount > 0
            && (*codecInternal(codec)).currentLayer == 0
        {
            aom_codec_control(
                &mut (*codecInternal(codec)).encoder as *mut aom_codec_ctx_t,
                AV1E_SET_ENABLE_RESTORATION as i32,
                0,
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
        planes: [core::ptr::null_mut(); 3],
        stride: [0; 3],
        sz: 0,
        bps: 0,
        temporal_id: 0,
        spatial_id: 0,
        user_priv: core::ptr::null_mut(),
        img_data: core::ptr::null_mut(),
        img_data_owner: 0,
        self_allocd: 0,
        metadata: core::ptr::null_mut(),
        fb_priv: core::ptr::null_mut(),
    };
    let aomImageAllocated: avifBool = ((*image).width == 1 || (*image).height == 1) as i32;
    if aomImageAllocated != 0 {
        aom_img_alloc(
            &mut aomImage,
            (*codecInternal(codec)).aomFormat,
            (*image).width,
            (*image).height,
            16,
        );
    } else {
        memset(
            &mut aomImage as *mut aom_image_t as *mut core::ffi::c_void,
            0,
            size_of::<aom_image_t>(),
        );
        aomImage.fmt = (*codecInternal(codec)).aomFormat;
        aomImage.bit_depth = (if (*image).depth > 8 { 16 } else { 8 }) as u32;
        aomImage.w = (*image).width;
        aomImage.h = (*image).height;
        aomImage.d_w = (*image).width;
        aomImage.d_h = (*image).height;
        let mut bps: u32 = 0;
        if (*codecInternal(codec)).aomFormat == AOM_IMG_FMT_I420 {
            bps = 12;
        } else if (*codecInternal(codec)).aomFormat == AOM_IMG_FMT_I422 {
            bps = 16;
        } else if (*codecInternal(codec)).aomFormat == AOM_IMG_FMT_I444 {
            bps = 24;
        } else if (*codecInternal(codec)).aomFormat == AOM_IMG_FMT_I42016 {
            bps = 24;
        } else if (*codecInternal(codec)).aomFormat == AOM_IMG_FMT_I42216 {
            bps = 32;
        } else if (*codecInternal(codec)).aomFormat == AOM_IMG_FMT_I44416 {
            bps = 48;
        } else {
            bps = 16;
        }
        aomImage.bps = bps as i32;
        aomImage.x_chroma_shift =
            (if alpha != 0 || (*codecInternal(codec)).formatInfo.monochrome != 0 {
                1
            } else {
                (*codecInternal(codec)).formatInfo.chromaShiftX
            }) as u32;
        aomImage.y_chroma_shift =
            (if alpha != 0 || (*codecInternal(codec)).formatInfo.monochrome != 0 {
                1
            } else {
                (*codecInternal(codec)).formatInfo.chromaShiftY
            }) as u32;
    }
    if alpha != 0 {
        if aomImageAllocated != 0 {
            let bytesPerRow: u32 =
                ((if (*image).depth > 8 { 2 } else { 1 }) as u32).wrapping_mul((*image).width);
            let mut j: u32 = 0;
            while j < (*image).height {
                let srcAlphaRow: *const u8 = (*image)
                    .alphaPlane
                    .add((j as usize).wrapping_mul((*image).alphaRowBytes as usize));
                let dstAlphaRow: *mut u8 =
                    aomImage.planes[0].add((j as usize).wrapping_mul(aomImage.stride[0] as usize));
                memcpy(
                    dstAlphaRow as *mut core::ffi::c_void,
                    srcAlphaRow as *const core::ffi::c_void,
                    bytesPerRow as usize,
                );
                j = j.wrapping_add(1);
            }
        } else {
            aomImage.planes[0] = (*image).alphaPlane as *mut u8;
            aomImage.stride[0] = (*image).alphaRowBytes as i32;
        }
    } else {
        let mut yuvPlaneCount: i32 = 3;
        if (*image).yuvFormat == AVIF_PIXEL_FORMAT_YUV400 {
            yuvPlaneCount = 1;
        }
        if aomImageAllocated != 0 {
            let bytesPerPixel: u32 = (if (*image).depth > 8 { 2 } else { 1 }) as u32;
            let mut yuvPlane: i32 = 0;
            while yuvPlane < yuvPlaneCount {
                let planeWidth: u32 = avifImagePlaneWidth(image, yuvPlane);
                let planeHeight: u32 = avifImagePlaneHeight(image, yuvPlane);
                let bytesPerRow_0: u32 = bytesPerPixel.wrapping_mul(planeWidth);
                let mut j_0: u32 = 0;
                while j_0 < planeHeight {
                    let srcRow: *const u8 =
                        (*(*image).yuvPlanes.as_ptr().offset(yuvPlane as isize)).add(
                            (j_0 as usize).wrapping_mul(
                                *(*image).yuvRowBytes.as_ptr().offset(yuvPlane as isize) as usize,
                            ),
                        );
                    let dstRow: *mut u8 = (*aomImage.planes.as_mut_ptr().offset(yuvPlane as isize))
                        .add((j_0 as usize).wrapping_mul(
                            *aomImage.stride.as_mut_ptr().offset(yuvPlane as isize) as usize,
                        ));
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
            let mut yuvPlane_0: i32 = 0;
            while yuvPlane_0 < yuvPlaneCount {
                aomImage.planes[yuvPlane_0 as usize] =
                    (*image).yuvPlanes[yuvPlane_0 as usize] as *mut u8;
                aomImage.stride[yuvPlane_0 as usize] =
                    (*image).yuvRowBytes[yuvPlane_0 as usize] as i32;
                yuvPlane_0 += 1;
            }
        }
    }
    let mut encodeFlags: aom_enc_frame_flags_t = 0;
    if addImageFlags & AVIF_ADD_IMAGE_FLAG_FORCE_KEYFRAME != 0 {
        encodeFlags |= AOM_EFLAG_FORCE_KF;
    }
    if (*codecInternal(codec)).currentLayer > 0 {
        encodeFlags |= (AOM_EFLAG_NO_REF_GF
            | AOM_EFLAG_NO_REF_ARF
            | AOM_EFLAG_NO_REF_BWD
            | AOM_EFLAG_NO_REF_ARF2
            | AOM_EFLAG_NO_UPD_GF
            | AOM_EFLAG_NO_UPD_ARF);
    }
    let encodeErr: aom_codec_err_t = aom_codec_encode(
        &mut (*codecInternal(codec)).encoder,
        &aomImage,
        0,
        1,
        encodeFlags,
    );
    if aomImageAllocated != 0 {
        aom_img_free(&mut aomImage);
    }
    if encodeErr != AOM_CODEC_OK {
        aomDiagPrintf(
            (*codec).diag,
            c"aom_codec_encode()".as_ptr(),
            &(*codecInternal(codec)).encoder,
        );
        return AVIF_RESULT_UNKNOWN_ERROR;
    }
    let mut iter: aom_codec_iter_t = 0 as aom_codec_iter_t;
    loop {
        let pkt: *const aom_codec_cx_pkt_t =
            aom_codec_get_cx_data(&mut (*codecInternal(codec)).encoder, &mut iter);
        if pkt.is_null() {
            break;
        }
        if (*pkt).kind == AOM_CODEC_CX_FRAME_PKT {
            let result__: avifResult = avifCodecEncodeOutputAddSample(
                output,
                (*pkt).data.frame.buf as *const u8,
                (*pkt).data.frame.sz,
                ((*pkt).data.frame.flags & 0x1) as avifBool,
            ) as avifResult;
            if result__ != AVIF_RESULT_OK {
                return result__;
            }
        }
    }
    if addImageFlags & AVIF_ADD_IMAGE_FLAG_SINGLE != 0
        || (*encoder).extraLayerCount > 0
            && (*encoder).extraLayerCount == (*codecInternal(codec)).currentLayer
    {
        if aomCodecEncodeFinish(codec, output) == 0 {
            return AVIF_RESULT_UNKNOWN_ERROR;
        }
        aom_codec_destroy(&mut (*codecInternal(codec)).encoder);
        (*codecInternal(codec)).encoderInitialized = AVIF_FALSE;
    }
    if (*encoder).extraLayerCount > 0 {
        (*codecInternal(codec)).currentLayer = (*codecInternal(codec)).currentLayer.wrapping_add(1);
    }
    AVIF_RESULT_OK
}
#[cfg(feature = "codec-aom-encode")]
unsafe extern "C" fn aomCodecEncodeFinish(
    codec: *mut avifCodec,
    output: *mut avifCodecEncodeOutput,
) -> avifBool {
    if (*codecInternal(codec)).encoderInitialized == 0 {
        return AVIF_TRUE;
    }
    loop {
        if aom_codec_encode(
            &mut (*codecInternal(codec)).encoder,
            core::ptr::null(),
            0,
            1,
            0,
        ) != AOM_CODEC_OK
        {
            aomDiagPrintf(
                (*codec).diag,
                c"aom_codec_encode() with img=NULL".as_ptr(),
                &(*codecInternal(codec)).encoder,
            );
            return AVIF_FALSE;
        }
        let mut gotPacket: avifBool = AVIF_FALSE;
        let mut iter: aom_codec_iter_t = 0 as aom_codec_iter_t;
        loop {
            let pkt: *const aom_codec_cx_pkt_t =
                aom_codec_get_cx_data(&mut (*codecInternal(codec)).encoder, &mut iter);
            if pkt.is_null() {
                break;
            }
            if (*pkt).kind == AOM_CODEC_CX_FRAME_PKT {
                gotPacket = AVIF_TRUE;
                let result: avifResult = avifCodecEncodeOutputAddSample(
                    output,
                    (*pkt).data.frame.buf as *const u8,
                    (*pkt).data.frame.sz,
                    ((*pkt).data.frame.flags & AOM_FRAME_IS_KEY) as avifBool,
                ) as avifResult;
                if result != AVIF_RESULT_OK {
                    avifDiagnosticsPrintf(
                        (*codec).diag,
                        c"avifCodecEncodeOutputAddSample() failed: %s".as_ptr(),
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
    AVIF_TRUE
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifCodecVersionAOM")]
pub unsafe extern "C" fn avifCodecVersionAOM() -> *const core::ffi::c_char {
    aom_codec_version_str()
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifCodecCreateAOM")]
pub unsafe extern "C" fn avifCodecCreateAOM() -> *mut avifCodec {
    let codec: *mut avifCodec = avifCalloc(1, size_of::<avifCodec>()) as *mut avifCodec;
    if codec.is_null() {
        return core::ptr::null_mut();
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
    (*codec).internal =
        avifCalloc(1, size_of::<avifCodecInternal>()) as *mut crate::types::avifCodecInternal;
    if (*codec).internal.is_null() {
        avifFree(codec as *mut core::ffi::c_void);
        return core::ptr::null_mut();
    }
    codec
}
unsafe extern "C" fn run_static_initializers() {
    scalingModeMapSize = (size_of::<[aomScalingModeMapList; 7]>())
        .wrapping_div(size_of::<aomScalingModeMapList>()) as i32;
}
#[used]
#[cfg_attr(target_os = "linux", link_section = ".init_array")]
#[cfg_attr(target_os = "windows", link_section = ".CRT$XCU")]
#[cfg_attr(target_os = "macos", link_section = "__DATA,__mod_init_func")]
#[cfg_attr(libavif_rs_asan, sanitize(address = "off"))]
static INIT_ARRAY: [unsafe extern "C" fn(); 1] = [run_static_initializers];
