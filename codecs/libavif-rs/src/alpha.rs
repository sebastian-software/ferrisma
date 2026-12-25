// Copyright 2020 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/alpha.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::avif::avifRGBFormatHasAlpha;
use crate::reformat_libyuv::{
    avifRGBImagePremultiplyAlphaLibYUV, avifRGBImageUnpremultiplyAlphaLibYUV,
};
use crate::types::*;
use crate::utils::round_half_up;

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifFillAlpha")]
pub unsafe extern "C" fn avifFillAlpha(params: *const avifAlphaParams) {
    if (*params).dstDepth > 8 {
        let maxChannel: u16 = (((1) << (*params).dstDepth) - 1) as u16;
        let mut dstRow: *mut u8 = (*params).dstPlane.offset((*params).dstOffsetBytes as isize);
        let mut j: u32 = 0;
        while j < (*params).height {
            let mut dstPixel: *mut u8 = dstRow;
            let mut i: u32 = 0;
            while i < (*params).width {
                *(dstPixel as *mut u16) = maxChannel;
                dstPixel = dstPixel.offset((*params).dstPixelBytes as isize);
                i = i.wrapping_add(1);
            }
            dstRow = dstRow.offset((*params).dstRowBytes as isize);
            j = j.wrapping_add(1);
        }
    } else {
        let maxChannel_0: u8 = 255;
        let mut dstRow_0: *mut u8 = (*params).dstPlane.offset((*params).dstOffsetBytes as isize);
        let mut j_0: u32 = 0;
        while j_0 < (*params).height {
            let mut dstPixel_0: *mut u8 = dstRow_0;
            let mut i_0: u32 = 0;
            while i_0 < (*params).width {
                *dstPixel_0 = maxChannel_0;
                dstPixel_0 = dstPixel_0.offset((*params).dstPixelBytes as isize);
                i_0 = i_0.wrapping_add(1);
            }
            dstRow_0 = dstRow_0.offset((*params).dstRowBytes as isize);
            j_0 = j_0.wrapping_add(1);
        }
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifReformatAlpha")]
pub unsafe extern "C" fn avifReformatAlpha(params: *const avifAlphaParams) {
    let srcMaxChannel: i32 = ((1) << (*params).srcDepth) - 1;
    let dstMaxChannel: i32 = ((1) << (*params).dstDepth) - 1;
    let srcMaxChannelF: f32 = srcMaxChannel as f32;
    let dstMaxChannelF: f32 = dstMaxChannel as f32;
    if (*params).srcDepth == (*params).dstDepth {
        if (*params).srcDepth > 8 {
            let mut srcRow: *const u8 =
                (*params).srcPlane.offset((*params).srcOffsetBytes as isize);
            let mut dstRow: *mut u8 = (*params).dstPlane.offset((*params).dstOffsetBytes as isize);
            let mut j: u32 = 0;
            while j < (*params).height {
                let mut srcPixel: *const u8 = srcRow;
                let mut dstPixel: *mut u8 = dstRow;
                let mut i: u32 = 0;
                while i < (*params).width {
                    *(dstPixel as *mut u16) = *(srcPixel as *const u16);
                    srcPixel = srcPixel.offset((*params).srcPixelBytes as isize);
                    dstPixel = dstPixel.offset((*params).dstPixelBytes as isize);
                    i = i.wrapping_add(1);
                }
                srcRow = srcRow.offset((*params).srcRowBytes as isize);
                dstRow = dstRow.offset((*params).dstRowBytes as isize);
                j = j.wrapping_add(1);
            }
        } else {
            let mut srcRow_0: *const u8 =
                (*params).srcPlane.offset((*params).srcOffsetBytes as isize);
            let mut dstRow_0: *mut u8 =
                (*params).dstPlane.offset((*params).dstOffsetBytes as isize);
            let mut j_0: u32 = 0;
            while j_0 < (*params).height {
                let mut srcPixel_0: *const u8 = srcRow_0;
                let mut dstPixel_0: *mut u8 = dstRow_0;
                let mut i_0: u32 = 0;
                while i_0 < (*params).width {
                    *dstPixel_0 = *srcPixel_0;
                    srcPixel_0 = srcPixel_0.offset((*params).srcPixelBytes as isize);
                    dstPixel_0 = dstPixel_0.offset((*params).dstPixelBytes as isize);
                    i_0 = i_0.wrapping_add(1);
                }
                srcRow_0 = srcRow_0.offset((*params).srcRowBytes as isize);
                dstRow_0 = dstRow_0.offset((*params).dstRowBytes as isize);
                j_0 = j_0.wrapping_add(1);
            }
        }
    } else if (*params).srcDepth > 8 {
        if (*params).dstDepth > 8 {
            let mut srcRow_1: *const u8 =
                (*params).srcPlane.offset((*params).srcOffsetBytes as isize);
            let mut dstRow_1: *mut u8 =
                (*params).dstPlane.offset((*params).dstOffsetBytes as isize);
            let mut j_1: u32 = 0;
            while j_1 < (*params).height {
                let mut srcPixel_1: *const u8 = srcRow_1;
                let mut dstPixel_1: *mut u8 = dstRow_1;
                let mut i_1: u32 = 0;
                while i_1 < (*params).width {
                    let srcAlpha: i32 = *(srcPixel_1 as *const u16) as i32;
                    let alphaF: f32 = srcAlpha as f32 / srcMaxChannelF;
                    let mut dstAlpha: i32 = (0.5 + alphaF * dstMaxChannelF) as i32;
                    dstAlpha = if dstAlpha < 0 {
                        0
                    } else if dstMaxChannel < dstAlpha {
                        dstMaxChannel
                    } else {
                        dstAlpha
                    };
                    *(dstPixel_1 as *mut u16) = dstAlpha as u16;
                    srcPixel_1 = srcPixel_1.offset((*params).srcPixelBytes as isize);
                    dstPixel_1 = dstPixel_1.offset((*params).dstPixelBytes as isize);
                    i_1 = i_1.wrapping_add(1);
                }
                srcRow_1 = srcRow_1.offset((*params).srcRowBytes as isize);
                dstRow_1 = dstRow_1.offset((*params).dstRowBytes as isize);
                j_1 = j_1.wrapping_add(1);
            }
        } else {
            let mut srcRow_2: *const u8 =
                (*params).srcPlane.offset((*params).srcOffsetBytes as isize);
            let mut dstRow_2: *mut u8 =
                (*params).dstPlane.offset((*params).dstOffsetBytes as isize);
            let mut j_2: u32 = 0;
            while j_2 < (*params).height {
                let mut srcPixel_2: *const u8 = srcRow_2;
                let mut dstPixel_2: *mut u8 = dstRow_2;
                let mut i_2: u32 = 0;
                while i_2 < (*params).width {
                    let srcAlpha_0: i32 = *(srcPixel_2 as *const u16) as i32;
                    let alphaF_0: f32 = srcAlpha_0 as f32 / srcMaxChannelF;
                    let mut dstAlpha_0: i32 = (0.5 + alphaF_0 * dstMaxChannelF) as i32;
                    dstAlpha_0 = if dstAlpha_0 < 0 {
                        0
                    } else if dstMaxChannel < dstAlpha_0 {
                        dstMaxChannel
                    } else {
                        dstAlpha_0
                    };
                    *dstPixel_2 = dstAlpha_0 as u8;
                    srcPixel_2 = srcPixel_2.offset((*params).srcPixelBytes as isize);
                    dstPixel_2 = dstPixel_2.offset((*params).dstPixelBytes as isize);
                    i_2 = i_2.wrapping_add(1);
                }
                srcRow_2 = srcRow_2.offset((*params).srcRowBytes as isize);
                dstRow_2 = dstRow_2.offset((*params).dstRowBytes as isize);
                j_2 = j_2.wrapping_add(1);
            }
        }
    } else {
        let mut srcRow_3: *const u8 = (*params).srcPlane.offset((*params).srcOffsetBytes as isize);
        let mut dstRow_3: *mut u8 = (*params).dstPlane.offset((*params).dstOffsetBytes as isize);
        let mut j_3: u32 = 0;
        while j_3 < (*params).height {
            let mut srcPixel_3: *const u8 = srcRow_3;
            let mut dstPixel_3: *mut u8 = dstRow_3;
            let mut i_3: u32 = 0;
            while i_3 < (*params).width {
                let srcAlpha_1: i32 = *srcPixel_3 as i32;
                let alphaF_1: f32 = srcAlpha_1 as f32 / srcMaxChannelF;
                let mut dstAlpha_1: i32 = (0.5 + alphaF_1 * dstMaxChannelF) as i32;
                dstAlpha_1 = if dstAlpha_1 < 0 {
                    0
                } else if dstMaxChannel < dstAlpha_1 {
                    dstMaxChannel
                } else {
                    dstAlpha_1
                };
                *(dstPixel_3 as *mut u16) = dstAlpha_1 as u16;
                srcPixel_3 = srcPixel_3.offset((*params).srcPixelBytes as isize);
                dstPixel_3 = dstPixel_3.offset((*params).dstPixelBytes as isize);
                i_3 = i_3.wrapping_add(1);
            }
            srcRow_3 = srcRow_3.offset((*params).srcRowBytes as isize);
            dstRow_3 = dstRow_3.offset((*params).dstRowBytes as isize);
            j_3 = j_3.wrapping_add(1);
        }
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifRGBImagePremultiplyAlpha"
)]
pub unsafe extern "C" fn avifRGBImagePremultiplyAlpha(rgb: *mut avifRGBImage) -> avifResult {
    if (*rgb).pixels.is_null() || (*rgb).rowBytes == 0 {
        return AVIF_RESULT_REFORMAT_FAILED;
    }
    if avifRGBFormatHasAlpha((*rgb).format) == 0 {
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    let libyuvResult: avifResult = avifRGBImagePremultiplyAlphaLibYUV(rgb);
    if libyuvResult != AVIF_RESULT_NOT_IMPLEMENTED {
        return libyuvResult;
    }
    let max: u32 = (((1) << (*rgb).depth) - 1) as u32;
    let maxF: f32 = max as f32;
    if (*rgb).depth > 8 {
        if (*rgb).format == AVIF_RGB_FORMAT_RGBA || (*rgb).format == AVIF_RGB_FORMAT_BGRA {
            let mut row: *mut u8 = (*rgb).pixels;
            let mut j: u32 = 0;
            while j < (*rgb).height {
                let mut pixel: *mut u16 = row as *mut u16;
                let mut i: u32 = 0;
                while i < (*rgb).width {
                    let a: u16 = *pixel.add(3);
                    if (a as u32) < max {
                        if a as i32 == 0 {
                            *pixel = 0;
                            *pixel.add(1) = 0;
                            *pixel.add(2) = 0;
                        } else {
                            *pixel = round_half_up(*pixel as f32 * a as f32 / maxF) as u16;
                            *pixel.add(1) =
                                round_half_up(*pixel.add(1) as f32 * a as f32 / maxF) as u16;
                            *pixel.add(2) =
                                round_half_up(*pixel.add(2) as f32 * a as f32 / maxF) as u16;
                        }
                    }
                    pixel = pixel.add(4);
                    i = i.wrapping_add(1);
                }
                row = row.offset((*rgb).rowBytes as isize);
                j = j.wrapping_add(1);
            }
        } else if (*rgb).format == AVIF_RGB_FORMAT_ARGB || (*rgb).format == AVIF_RGB_FORMAT_ABGR {
            let mut row_0: *mut u8 = (*rgb).pixels;
            let mut j_0: u32 = 0;
            while j_0 < (*rgb).height {
                let mut pixel_0: *mut u16 = row_0 as *mut u16;
                let mut i_0: u32 = 0;
                while i_0 < (*rgb).width {
                    let a_0: u16 = *pixel_0;
                    if (a_0 as u32) < max {
                        if a_0 as i32 == 0 {
                            *pixel_0.add(1) = 0;
                            *pixel_0.add(2) = 0;
                            *pixel_0.add(3) = 0;
                        } else {
                            *pixel_0.add(1) =
                                round_half_up(*pixel_0.add(1) as f32 * a_0 as f32 / maxF) as u16;
                            *pixel_0.add(2) =
                                round_half_up(*pixel_0.add(2) as f32 * a_0 as f32 / maxF) as u16;
                            *pixel_0.add(3) =
                                round_half_up(*pixel_0.add(3) as f32 * a_0 as f32 / maxF) as u16;
                        }
                    }
                    pixel_0 = pixel_0.add(4);
                    i_0 = i_0.wrapping_add(1);
                }
                row_0 = row_0.offset((*rgb).rowBytes as isize);
                j_0 = j_0.wrapping_add(1);
            }
        } else if (*rgb).format == AVIF_RGB_FORMAT_GRAYA {
            let mut row_1: *mut u8 = (*rgb).pixels;
            let mut j_1: u32 = 0;
            while j_1 < (*rgb).height {
                let mut pixel_1: *mut u16 = row_1 as *mut u16;
                let mut i_1: u32 = 0;
                while i_1 < (*rgb).width {
                    let a_1: u16 = *pixel_1.add(1);
                    if (a_1 as u32) < max {
                        if a_1 as i32 == 0 {
                            *pixel_1 = 0;
                        } else {
                            *pixel_1 = round_half_up(*pixel_1 as f32 * a_1 as f32 / maxF) as u16;
                        }
                    }
                    pixel_1 = pixel_1.add(2);
                    i_1 = i_1.wrapping_add(1);
                }
                row_1 = row_1.offset((*rgb).rowBytes as isize);
                j_1 = j_1.wrapping_add(1);
            }
        } else if (*rgb).format == AVIF_RGB_FORMAT_AGRAY {
            let mut row_2: *mut u8 = (*rgb).pixels;
            let mut j_2: u32 = 0;
            while j_2 < (*rgb).height {
                let mut pixel_2: *mut u16 = row_2 as *mut u16;
                let mut i_2: u32 = 0;
                while i_2 < (*rgb).width {
                    let a_2: u16 = *pixel_2;
                    if (a_2 as u32) < max {
                        if a_2 as i32 == 0 {
                            *pixel_2.add(1) = 0;
                        } else {
                            *pixel_2.add(1) =
                                round_half_up(*pixel_2.add(1) as f32 * a_2 as f32 / maxF) as u16;
                        }
                    }
                    pixel_2 = pixel_2.add(2);
                    i_2 = i_2.wrapping_add(1);
                }
                row_2 = row_2.offset((*rgb).rowBytes as isize);
                j_2 = j_2.wrapping_add(1);
            }
        } else {
            return AVIF_RESULT_NOT_IMPLEMENTED;
        }
    } else if (*rgb).format == AVIF_RGB_FORMAT_RGBA || (*rgb).format == AVIF_RGB_FORMAT_BGRA {
        let mut row_3: *mut u8 = (*rgb).pixels;
        let mut j_3: u32 = 0;
        while j_3 < (*rgb).height {
            let mut pixel_3: *mut u8 = row_3;
            let mut i_3: u32 = 0;
            while i_3 < (*rgb).width {
                let a_3: u8 = *pixel_3.add(3);
                if a_3 as u32 != max {
                    if a_3 as i32 == 0 {
                        *pixel_3 = 0;
                        *pixel_3.add(1) = 0;
                        *pixel_3.add(2) = 0;
                    } else {
                        *pixel_3 = round_half_up(*pixel_3 as f32 * a_3 as f32 / maxF) as u8;
                        *pixel_3.add(1) =
                            round_half_up(*pixel_3.add(1) as f32 * a_3 as f32 / maxF) as u8;
                        *pixel_3.add(2) =
                            round_half_up(*pixel_3.add(2) as f32 * a_3 as f32 / maxF) as u8;
                    }
                }
                pixel_3 = pixel_3.add(4);
                i_3 = i_3.wrapping_add(1);
            }
            row_3 = row_3.offset((*rgb).rowBytes as isize);
            j_3 = j_3.wrapping_add(1);
        }
    } else if (*rgb).format == AVIF_RGB_FORMAT_ARGB || (*rgb).format == AVIF_RGB_FORMAT_ABGR {
        let mut row_4: *mut u8 = (*rgb).pixels;
        let mut j_4: u32 = 0;
        while j_4 < (*rgb).height {
            let mut pixel_4: *mut u8 = row_4;
            let mut i_4: u32 = 0;
            while i_4 < (*rgb).width {
                let a_4: u8 = *pixel_4;
                if a_4 as u32 != max {
                    if a_4 as i32 == 0 {
                        *pixel_4.add(1) = 0;
                        *pixel_4.add(2) = 0;
                        *pixel_4.add(3) = 0;
                    } else {
                        *pixel_4.add(1) =
                            round_half_up(*pixel_4.add(1) as f32 * a_4 as f32 / maxF) as u8;
                        *pixel_4.add(2) =
                            round_half_up(*pixel_4.add(2) as f32 * a_4 as f32 / maxF) as u8;
                        *pixel_4.add(3) =
                            round_half_up(*pixel_4.add(3) as f32 * a_4 as f32 / maxF) as u8;
                    }
                }
                pixel_4 = pixel_4.add(4);
                i_4 = i_4.wrapping_add(1);
            }
            row_4 = row_4.offset((*rgb).rowBytes as isize);
            j_4 = j_4.wrapping_add(1);
        }
    } else if (*rgb).format == AVIF_RGB_FORMAT_GRAYA {
        let mut row_5: *mut u8 = (*rgb).pixels;
        let mut j_5: u32 = 0;
        while j_5 < (*rgb).height {
            let mut pixel_5: *mut u8 = row_5;
            let mut i_5: u32 = 0;
            while i_5 < (*rgb).width {
                let a_5: u8 = *pixel_5.add(1);
                if a_5 as u32 != max {
                    if a_5 as i32 == 0 {
                        *pixel_5 = 0;
                    } else {
                        *pixel_5 = round_half_up(*pixel_5 as f32 * a_5 as f32 / maxF) as u8;
                    }
                }
                pixel_5 = pixel_5.add(2);
                i_5 = i_5.wrapping_add(1);
            }
            row_5 = row_5.offset((*rgb).rowBytes as isize);
            j_5 = j_5.wrapping_add(1);
        }
    } else if (*rgb).format == AVIF_RGB_FORMAT_AGRAY {
        let mut row_6: *mut u8 = (*rgb).pixels;
        let mut j_6: u32 = 0;
        while j_6 < (*rgb).height {
            let mut pixel_6: *mut u8 = row_6;
            let mut i_6: u32 = 0;
            while i_6 < (*rgb).width {
                let a_6: u8 = *pixel_6;
                if a_6 as u32 != max {
                    if a_6 as i32 == 0 {
                        *pixel_6.add(1) = 0;
                    } else {
                        *pixel_6.add(1) =
                            round_half_up(*pixel_6.add(1) as f32 * a_6 as f32 / maxF) as u8;
                    }
                }
                pixel_6 = pixel_6.add(2);
                i_6 = i_6.wrapping_add(1);
            }
            row_6 = row_6.offset((*rgb).rowBytes as isize);
            j_6 = j_6.wrapping_add(1);
        }
    } else {
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    AVIF_RESULT_OK
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifRGBImageUnpremultiplyAlpha"
)]
pub unsafe extern "C" fn avifRGBImageUnpremultiplyAlpha(rgb: *mut avifRGBImage) -> avifResult {
    if (*rgb).pixels.is_null() || (*rgb).rowBytes == 0 {
        return AVIF_RESULT_REFORMAT_FAILED;
    }
    if avifRGBFormatHasAlpha((*rgb).format) == 0 {
        return AVIF_RESULT_REFORMAT_FAILED;
    }
    let libyuvResult: avifResult = avifRGBImageUnpremultiplyAlphaLibYUV(rgb);
    if libyuvResult != AVIF_RESULT_NOT_IMPLEMENTED {
        return libyuvResult;
    }
    let max: u32 = (((1) << (*rgb).depth) - 1) as u32;
    let maxF: f32 = max as f32;
    if (*rgb).depth > 8 {
        if (*rgb).format == AVIF_RGB_FORMAT_RGBA || (*rgb).format == AVIF_RGB_FORMAT_BGRA {
            let mut row: *mut u8 = (*rgb).pixels;
            let mut j: u32 = 0;
            while j < (*rgb).height {
                let mut pixel: *mut u16 = row as *mut u16;
                let mut i: u32 = 0;
                while i < (*rgb).width {
                    let a: u16 = *pixel.add(3);
                    if (a as u32) < max {
                        if a as i32 == 0 {
                            *pixel = 0;
                            *pixel.add(1) = 0;
                            *pixel.add(2) = 0;
                        } else {
                            let c1: f32 = round_half_up(*pixel as f32 * maxF / a as f32);
                            let c2: f32 = round_half_up(*pixel.add(1) as f32 * maxF / a as f32);
                            let c3: f32 = round_half_up(*pixel.add(2) as f32 * maxF / a as f32);
                            *pixel = (if c1 < maxF { c1 } else { maxF }) as u16;
                            *pixel.add(1) = (if c2 < maxF { c2 } else { maxF }) as u16;
                            *pixel.add(2) = (if c3 < maxF { c3 } else { maxF }) as u16;
                        }
                    }
                    pixel = pixel.add(4);
                    i = i.wrapping_add(1);
                }
                row = row.offset((*rgb).rowBytes as isize);
                j = j.wrapping_add(1);
            }
        } else if (*rgb).format == AVIF_RGB_FORMAT_ARGB || (*rgb).format == AVIF_RGB_FORMAT_ABGR {
            let mut row_0: *mut u8 = (*rgb).pixels;
            let mut j_0: u32 = 0;
            while j_0 < (*rgb).height {
                let mut pixel_0: *mut u16 = row_0 as *mut u16;
                let mut i_0: u32 = 0;
                while i_0 < (*rgb).width {
                    let a_0: u16 = *pixel_0;
                    if (a_0 as u32) < max {
                        if a_0 as i32 == 0 {
                            *pixel_0.add(1) = 0;
                            *pixel_0.add(2) = 0;
                            *pixel_0.add(3) = 0;
                        } else {
                            let c1_0: f32 =
                                round_half_up(*pixel_0.add(1) as f32 * maxF / a_0 as f32);
                            let c2_0: f32 =
                                round_half_up(*pixel_0.add(2) as f32 * maxF / a_0 as f32);
                            let c3_0: f32 =
                                round_half_up(*pixel_0.add(3) as f32 * maxF / a_0 as f32);
                            *pixel_0.add(1) = (if c1_0 < maxF { c1_0 } else { maxF }) as u16;
                            *pixel_0.add(2) = (if c2_0 < maxF { c2_0 } else { maxF }) as u16;
                            *pixel_0.add(3) = (if c3_0 < maxF { c3_0 } else { maxF }) as u16;
                        }
                    }
                    pixel_0 = pixel_0.add(4);
                    i_0 = i_0.wrapping_add(1);
                }
                row_0 = row_0.offset((*rgb).rowBytes as isize);
                j_0 = j_0.wrapping_add(1);
            }
        } else if (*rgb).format == AVIF_RGB_FORMAT_GRAYA {
            let mut row_1: *mut u8 = (*rgb).pixels;
            let mut j_1: u32 = 0;
            while j_1 < (*rgb).height {
                let mut pixel_1: *mut u16 = row_1 as *mut u16;
                let mut i_1: u32 = 0;
                while i_1 < (*rgb).width {
                    let a_1: u16 = *pixel_1.add(1);
                    if (a_1 as u32) < max {
                        if a_1 as i32 == 0 {
                            *pixel_1 = 0;
                        } else {
                            let c1_1: f32 = round_half_up(*pixel_1 as f32 * maxF / a_1 as f32);
                            *pixel_1 = (if c1_1 < maxF { c1_1 } else { maxF }) as u16;
                        }
                    }
                    pixel_1 = pixel_1.add(2);
                    i_1 = i_1.wrapping_add(1);
                }
                row_1 = row_1.offset((*rgb).rowBytes as isize);
                j_1 = j_1.wrapping_add(1);
            }
        } else if (*rgb).format == AVIF_RGB_FORMAT_AGRAY {
            let mut row_2: *mut u8 = (*rgb).pixels;
            let mut j_2: u32 = 0;
            while j_2 < (*rgb).height {
                let mut pixel_2: *mut u16 = row_2 as *mut u16;
                let mut i_2: u32 = 0;
                while i_2 < (*rgb).width {
                    let a_2: u16 = *pixel_2;
                    if (a_2 as u32) < max {
                        if a_2 as i32 == 0 {
                            *pixel_2.add(1) = 0;
                        } else {
                            let c1_2: f32 =
                                round_half_up(*pixel_2.add(1) as f32 * maxF / a_2 as f32);
                            *pixel_2.add(1) = (if c1_2 < maxF { c1_2 } else { maxF }) as u16;
                        }
                    }
                    pixel_2 = pixel_2.add(2);
                    i_2 = i_2.wrapping_add(1);
                }
                row_2 = row_2.offset((*rgb).rowBytes as isize);
                j_2 = j_2.wrapping_add(1);
            }
        } else {
            return AVIF_RESULT_NOT_IMPLEMENTED;
        }
    } else if (*rgb).format == AVIF_RGB_FORMAT_RGBA || (*rgb).format == AVIF_RGB_FORMAT_BGRA {
        let mut row_3: *mut u8 = (*rgb).pixels;
        let mut j_3: u32 = 0;
        while j_3 < (*rgb).height {
            let mut pixel_3: *mut u8 = row_3;
            let mut i_3: u32 = 0;
            while i_3 < (*rgb).width {
                let a_3: u8 = *pixel_3.add(3);
                if a_3 as u32 != max {
                    if a_3 as i32 == 0 {
                        *pixel_3 = 0;
                        *pixel_3.add(1) = 0;
                        *pixel_3.add(2) = 0;
                    } else {
                        let c1_3: f32 = round_half_up(*pixel_3 as f32 * maxF / a_3 as f32);
                        let c2_1: f32 = round_half_up(*pixel_3.add(1) as f32 * maxF / a_3 as f32);
                        let c3_1: f32 = round_half_up(*pixel_3.add(2) as f32 * maxF / a_3 as f32);
                        *pixel_3 = (if c1_3 < maxF { c1_3 } else { maxF }) as u8;
                        *pixel_3.add(1) = (if c2_1 < maxF { c2_1 } else { maxF }) as u8;
                        *pixel_3.add(2) = (if c3_1 < maxF { c3_1 } else { maxF }) as u8;
                    }
                }
                pixel_3 = pixel_3.add(4);
                i_3 = i_3.wrapping_add(1);
            }
            row_3 = row_3.offset((*rgb).rowBytes as isize);
            j_3 = j_3.wrapping_add(1);
        }
    } else if (*rgb).format == AVIF_RGB_FORMAT_ARGB || (*rgb).format == AVIF_RGB_FORMAT_ABGR {
        let mut row_4: *mut u8 = (*rgb).pixels;
        let mut j_4: u32 = 0;
        while j_4 < (*rgb).height {
            let mut pixel_4: *mut u8 = row_4;
            let mut i_4: u32 = 0;
            while i_4 < (*rgb).width {
                let a_4: u8 = *pixel_4;
                if a_4 as u32 != max {
                    if a_4 as i32 == 0 {
                        *pixel_4.add(1) = 0;
                        *pixel_4.add(2) = 0;
                        *pixel_4.add(3) = 0;
                    } else {
                        let c1_4: f32 = round_half_up(*pixel_4.add(1) as f32 * maxF / a_4 as f32);
                        let c2_2: f32 = round_half_up(*pixel_4.add(2) as f32 * maxF / a_4 as f32);
                        let c3_2: f32 = round_half_up(*pixel_4.add(3) as f32 * maxF / a_4 as f32);
                        *pixel_4.add(1) = (if c1_4 < maxF { c1_4 } else { maxF }) as u8;
                        *pixel_4.add(2) = (if c2_2 < maxF { c2_2 } else { maxF }) as u8;
                        *pixel_4.add(3) = (if c3_2 < maxF { c3_2 } else { maxF }) as u8;
                    }
                }
                pixel_4 = pixel_4.add(4);
                i_4 = i_4.wrapping_add(1);
            }
            row_4 = row_4.offset((*rgb).rowBytes as isize);
            j_4 = j_4.wrapping_add(1);
        }
    } else if (*rgb).format == AVIF_RGB_FORMAT_GRAYA {
        let mut row_5: *mut u8 = (*rgb).pixels;
        let mut j_5: u32 = 0;
        while j_5 < (*rgb).height {
            let mut pixel_5: *mut u8 = row_5;
            let mut i_5: u32 = 0;
            while i_5 < (*rgb).width {
                let a_5: u8 = *pixel_5.add(1);
                if a_5 as u32 != max {
                    if a_5 as i32 == 0 {
                        *pixel_5 = 0;
                    } else {
                        let c1_5: f32 = round_half_up(*pixel_5 as f32 * maxF / a_5 as f32);
                        *pixel_5 = (if c1_5 < maxF { c1_5 } else { maxF }) as u8;
                    }
                }
                pixel_5 = pixel_5.add(2);
                i_5 = i_5.wrapping_add(1);
            }
            row_5 = row_5.offset((*rgb).rowBytes as isize);
            j_5 = j_5.wrapping_add(1);
        }
    } else if (*rgb).format == AVIF_RGB_FORMAT_AGRAY {
        let mut row_6: *mut u8 = (*rgb).pixels;
        let mut j_6: u32 = 0;
        while j_6 < (*rgb).height {
            let mut pixel_6: *mut u8 = row_6;
            let mut i_6: u32 = 0;
            while i_6 < (*rgb).width {
                let a_6: u8 = *pixel_6;
                if a_6 as u32 != max {
                    if a_6 as i32 == 0 {
                        *pixel_6.add(1) = 0;
                    } else {
                        let c1_6: f32 = round_half_up(*pixel_6.add(1) as f32 * maxF / a_6 as f32);
                        *pixel_6.add(1) = (if c1_6 < maxF { c1_6 } else { maxF }) as u8;
                    }
                }
                pixel_6 = pixel_6.add(2);
                i_6 = i_6.wrapping_add(1);
            }
            row_6 = row_6.offset((*rgb).rowBytes as isize);
            j_6 = j_6.wrapping_add(1);
        }
    } else {
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    AVIF_RESULT_OK
}
