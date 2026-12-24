/*
 * Copyright © 2018, VideoLAN and dav1d authors
 * Copyright © 2018, Two Orioles, LLC
 * All rights reserved.
 *
 * Redistribution and use in source and binary forms, with or without
 * modification, are permitted provided that the following conditions are met:
 *
 * 1. Redistributions of source code must retain the above copyright notice, this
 *    list of conditions and the following disclaimer.
 *
 * 2. Redistributions in binary form must reproduce the above copyright notice,
 *    this list of conditions and the following disclaimer in the documentation
 *    and/or other materials provided with the distribution.
 *
 * THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND
 * ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
 * WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
 * DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE LIABLE FOR
 * ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
 * (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
 * LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
 * ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
 * (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
 * SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
 */

// OBU parsing and bit magic all originally from dav1d's obu.c and getbits.c,
// but heavily modified/reduced down to simply find the Sequence Header OBU
// and pull a few interesting pieces from it.
//
// Any other code in here is under this license:
//
// Copyright 2020 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Mechanically translated from upstream/libavif/src/obu.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.
pub type avifBool = i32;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifROData {
    pub data: *const u8,
    pub size: usize,
}
pub type avifPixelFormat = u32;
pub const AVIF_PIXEL_FORMAT_COUNT: avifPixelFormat = 5;
pub const AVIF_PIXEL_FORMAT_YUV400: avifPixelFormat = 4;
pub const AVIF_PIXEL_FORMAT_YUV420: avifPixelFormat = 3;
pub const AVIF_PIXEL_FORMAT_YUV422: avifPixelFormat = 2;
pub const AVIF_PIXEL_FORMAT_YUV444: avifPixelFormat = 1;
pub const AVIF_PIXEL_FORMAT_NONE: avifPixelFormat = 0;
pub type avifChromaSamplePosition = u32;
pub const AVIF_CHROMA_SAMPLE_POSITION_RESERVED: avifChromaSamplePosition = 3;
pub const AVIF_CHROMA_SAMPLE_POSITION_COLOCATED: avifChromaSamplePosition = 2;
pub const AVIF_CHROMA_SAMPLE_POSITION_VERTICAL: avifChromaSamplePosition = 1;
pub const AVIF_CHROMA_SAMPLE_POSITION_UNKNOWN: avifChromaSamplePosition = 0;
pub type avifRange = u32;
pub const AVIF_RANGE_FULL: avifRange = 1;
pub const AVIF_RANGE_LIMITED: avifRange = 0;
pub const AVIF_COLOR_PRIMARIES_EBU3213: avifColorPrimaries = 22;
pub const AVIF_COLOR_PRIMARIES_DCI_P3: avifColorPrimaries = 12;
pub const AVIF_COLOR_PRIMARIES_SMPTE432: avifColorPrimaries = 12;
pub const AVIF_COLOR_PRIMARIES_SMPTE431: avifColorPrimaries = 11;
pub const AVIF_COLOR_PRIMARIES_XYZ: avifColorPrimaries = 10;
pub const AVIF_COLOR_PRIMARIES_BT2100: avifColorPrimaries = 9;
pub const AVIF_COLOR_PRIMARIES_BT2020: avifColorPrimaries = 9;
pub const AVIF_COLOR_PRIMARIES_GENERIC_FILM: avifColorPrimaries = 8;
pub const AVIF_COLOR_PRIMARIES_SMPTE240: avifColorPrimaries = 7;
pub const AVIF_COLOR_PRIMARIES_BT601: avifColorPrimaries = 6;
pub const AVIF_COLOR_PRIMARIES_BT470BG: avifColorPrimaries = 5;
pub const AVIF_COLOR_PRIMARIES_BT470M: avifColorPrimaries = 4;
pub const AVIF_COLOR_PRIMARIES_UNSPECIFIED: avifColorPrimaries = 2;
pub const AVIF_COLOR_PRIMARIES_IEC61966_2_4: avifColorPrimaries = 1;
pub const AVIF_COLOR_PRIMARIES_SRGB: avifColorPrimaries = 1;
pub const AVIF_COLOR_PRIMARIES_BT709: avifColorPrimaries = 1;
pub const AVIF_COLOR_PRIMARIES_UNKNOWN: avifColorPrimaries = 0;
pub type avifColorPrimaries = u16;
pub const AVIF_TRANSFER_CHARACTERISTICS_HLG: avifTransferCharacteristics = 18;
pub const AVIF_TRANSFER_CHARACTERISTICS_SMPTE428: avifTransferCharacteristics = 17;
pub const AVIF_TRANSFER_CHARACTERISTICS_SMPTE2084: avifTransferCharacteristics = 16;
pub const AVIF_TRANSFER_CHARACTERISTICS_PQ: avifTransferCharacteristics = 16;
pub const AVIF_TRANSFER_CHARACTERISTICS_BT2020_12BIT: avifTransferCharacteristics = 15;
pub const AVIF_TRANSFER_CHARACTERISTICS_BT2020_10BIT: avifTransferCharacteristics = 14;
pub const AVIF_TRANSFER_CHARACTERISTICS_SRGB: avifTransferCharacteristics = 13;
pub const AVIF_TRANSFER_CHARACTERISTICS_BT1361: avifTransferCharacteristics = 12;
pub const AVIF_TRANSFER_CHARACTERISTICS_IEC61966: avifTransferCharacteristics = 11;
pub const AVIF_TRANSFER_CHARACTERISTICS_LOG100_SQRT10: avifTransferCharacteristics = 10;
pub const AVIF_TRANSFER_CHARACTERISTICS_LOG100: avifTransferCharacteristics = 9;
pub const AVIF_TRANSFER_CHARACTERISTICS_LINEAR: avifTransferCharacteristics = 8;
pub const AVIF_TRANSFER_CHARACTERISTICS_SMPTE240: avifTransferCharacteristics = 7;
pub const AVIF_TRANSFER_CHARACTERISTICS_BT601: avifTransferCharacteristics = 6;
pub const AVIF_TRANSFER_CHARACTERISTICS_BT470BG: avifTransferCharacteristics = 5;
pub const AVIF_TRANSFER_CHARACTERISTICS_BT470M: avifTransferCharacteristics = 4;
pub const AVIF_TRANSFER_CHARACTERISTICS_UNSPECIFIED: avifTransferCharacteristics = 2;
pub const AVIF_TRANSFER_CHARACTERISTICS_BT709: avifTransferCharacteristics = 1;
pub const AVIF_TRANSFER_CHARACTERISTICS_UNKNOWN: avifTransferCharacteristics = 0;
pub type avifTransferCharacteristics = u16;
pub const AVIF_MATRIX_COEFFICIENTS_LAST: avifMatrixCoefficients = 18;
pub const AVIF_MATRIX_COEFFICIENTS_YCGCO_RO: avifMatrixCoefficients = 17;
pub const AVIF_MATRIX_COEFFICIENTS_YCGCO_RE: avifMatrixCoefficients = 16;
pub const AVIF_MATRIX_COEFFICIENTS_ICTCP: avifMatrixCoefficients = 14;
pub const AVIF_MATRIX_COEFFICIENTS_CHROMA_DERIVED_CL: avifMatrixCoefficients = 13;
pub const AVIF_MATRIX_COEFFICIENTS_CHROMA_DERIVED_NCL: avifMatrixCoefficients = 12;
pub const AVIF_MATRIX_COEFFICIENTS_SMPTE2085: avifMatrixCoefficients = 11;
pub const AVIF_MATRIX_COEFFICIENTS_BT2020_CL: avifMatrixCoefficients = 10;
pub const AVIF_MATRIX_COEFFICIENTS_BT2020_NCL: avifMatrixCoefficients = 9;
pub const AVIF_MATRIX_COEFFICIENTS_YCGCO: avifMatrixCoefficients = 8;
pub const AVIF_MATRIX_COEFFICIENTS_SMPTE240: avifMatrixCoefficients = 7;
pub const AVIF_MATRIX_COEFFICIENTS_BT601: avifMatrixCoefficients = 6;
pub const AVIF_MATRIX_COEFFICIENTS_BT470BG: avifMatrixCoefficients = 5;
pub const AVIF_MATRIX_COEFFICIENTS_FCC: avifMatrixCoefficients = 4;
pub const AVIF_MATRIX_COEFFICIENTS_UNSPECIFIED: avifMatrixCoefficients = 2;
pub const AVIF_MATRIX_COEFFICIENTS_BT709: avifMatrixCoefficients = 1;
pub const AVIF_MATRIX_COEFFICIENTS_IDENTITY: avifMatrixCoefficients = 0;
pub type avifMatrixCoefficients = u16;
pub type avifCodecType = u32;
pub const AVIF_CODEC_TYPE_AV1: avifCodecType = 1;
pub const AVIF_CODEC_TYPE_UNKNOWN: avifCodecType = 0;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifCodecConfigurationBox {
    pub seqProfile: u8,
    pub seqLevelIdx0: u8,
    pub seqTier0: u8,
    pub highBitdepth: u8,
    pub twelveBit: u8,
    pub monochrome: u8,
    pub chromaSubsamplingX: u8,
    pub chromaSubsamplingY: u8,
    pub chromaSamplePosition: u8,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifSequenceHeader {
    pub reduced_still_picture_header: u8,
    pub maxWidth: u32,
    pub maxHeight: u32,
    pub bitDepth: u32,
    pub yuvFormat: avifPixelFormat,
    pub chromaSamplePosition: avifChromaSamplePosition,
    pub colorPrimaries: avifColorPrimaries,
    pub transferCharacteristics: avifTransferCharacteristics,
    pub matrixCoefficients: avifMatrixCoefficients,
    pub range: avifRange,
    pub av1C: avifCodecConfigurationBox,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifBits {
    pub error: i32,
    pub eof: i32,
    pub state: u64,
    pub bitsLeft: u32,
    pub ptr: *const u8,
    pub start: *const u8,
    pub end: *const u8,
}
pub const UINT32_MAX: u32 = 4294967295 as u32;
pub const AVIF_FALSE: i32 = 0 as i32;
#[inline]
unsafe extern "C" fn avifBitsReadPos(mut bits: *const avifBits) -> u32 {
    return (((*bits).ptr).offset_from((*bits).start) as isize as u32)
        .wrapping_mul(8 as u32)
        .wrapping_sub((*bits).bitsLeft);
}
unsafe extern "C" fn avifBitsInit(
    bits: *mut avifBits,
    data: *const u8,
    size: usize,
) {
    (*bits).start = data;
    (*bits).ptr = (*bits).start;
    (*bits).end = &*((*bits).start).offset(size as isize) as *const u8;
    (*bits).bitsLeft = 0 as u32;
    (*bits).state = 0 as u64;
    (*bits).error = 0 as i32;
    (*bits).eof = (size == 0 as usize) as i32;
}
unsafe extern "C" fn avifBitsRefill(bits: *mut avifBits, n: u32) {
    let mut state: u64 = 0 as u64;
    loop {
        state <<= 8 as i32;
        (*bits).bitsLeft = ((*bits).bitsLeft).wrapping_add(8 as u32);
        if (*bits).eof == 0 {
            let fresh0 = (*bits).ptr;
            (*bits).ptr = ((*bits).ptr).offset(1);
            state |= *fresh0 as u64;
        }
        if (*bits).ptr >= (*bits).end {
            (*bits).error = (*bits).eof;
            (*bits).eof = 1 as i32;
        }
        if !(n > (*bits).bitsLeft) {
            break;
        }
    }
    (*bits).state |= state << (64 as u32).wrapping_sub((*bits).bitsLeft);
}
unsafe extern "C" fn avifBitsRead(bits: *mut avifBits, n: u32) -> u32 {
    if n > (*bits).bitsLeft {
        avifBitsRefill(bits, n);
    }
    let state: u64 = (*bits).state;
    (*bits).bitsLeft = ((*bits).bitsLeft).wrapping_sub(n);
    (*bits).state <<= n;
    return (state >> (64 as u32).wrapping_sub(n)) as u32;
}
unsafe extern "C" fn avifBitsReadUleb128(mut bits: *mut avifBits) -> u32 {
    let mut val: u64 = 0 as u64;
    let mut more: u32 = 0;
    let mut i: u32 = 0 as u32;
    loop {
        let v: u32 = avifBitsRead(bits, 8 as u32) as u32;
        more = v & 0x80 as u32;
        val |= ((v & 0x7f as u32) as u64) << i;
        i = i.wrapping_add(7 as u32);
        if !(more != 0 && i < 56 as u32) {
            break;
        }
    }
    if val > UINT32_MAX as u64 || more != 0 {
        (*bits).error = 1 as i32;
        return 0 as u32;
    }
    return val as u32;
}
unsafe extern "C" fn avifBitsReadVLC(bits: *mut avifBits) -> u32 {
    let mut numBits: i32 = 0 as i32;
    while avifBitsRead(bits, 1 as u32) == 0 {
        numBits += 1;
        if numBits == 32 as i32 {
            return 0xffffffff as u32;
        }
    }
    return if numBits != 0 {
        ((1 as u32) << numBits)
            .wrapping_sub(1 as u32)
            .wrapping_add(avifBitsRead(bits, numBits as u32))
    } else {
        0 as u32
    };
}
unsafe extern "C" fn parseAV1SequenceHeaderProfile(
    mut bits: *mut avifBits,
    mut header: *mut avifSequenceHeader,
) -> avifBool {
    let mut seq_profile: u32 = avifBitsRead(bits, 3 as u32);
    if seq_profile > 2 as u32 {
        return AVIF_FALSE;
    }
    (*header).av1C.seqProfile = seq_profile as u8;
    return ((*bits).error == 0) as i32;
}
unsafe extern "C" fn parseSequenceHeaderLevelIdxAndTier(
    mut bits: *mut avifBits,
    mut header: *mut avifSequenceHeader,
) -> avifBool {
    let mut still_picture: u32 = avifBitsRead(bits, 1 as u32);
    (*header).reduced_still_picture_header = avifBitsRead(bits, 1 as u32)
        as u8;
    if (*header).reduced_still_picture_header as i32 != 0
        && still_picture == 0
    {
        return AVIF_FALSE;
    }
    if (*header).reduced_still_picture_header != 0 {
        (*header).av1C.seqLevelIdx0 = avifBitsRead(bits, 5 as u32) as u8;
        (*header).av1C.seqTier0 = 0 as u8;
    } else {
        let mut timing_info_present_flag: u32 = avifBitsRead(bits, 1 as u32);
        let mut decoder_model_info_present_flag: u32 = 0 as u32;
        let mut buffer_delay_length: u32 = 0 as u32;
        if timing_info_present_flag != 0 {
            avifBitsRead(bits, 32 as u32);
            avifBitsRead(bits, 32 as u32);
            let mut equal_picture_interval: u32 = avifBitsRead(bits, 1 as u32);
            if equal_picture_interval != 0 {
                let mut num_ticks_per_picture_minus_1: u32 = avifBitsReadVLC(bits);
                if num_ticks_per_picture_minus_1 == 0xffffffff as u32 {
                    return AVIF_FALSE;
                }
            }
            decoder_model_info_present_flag = avifBitsRead(bits, 1 as u32);
            if decoder_model_info_present_flag != 0 {
                buffer_delay_length = (avifBitsRead(bits, 5 as u32))
                    .wrapping_add(1 as u32);
                avifBitsRead(bits, 32 as u32);
                avifBitsRead(bits, 10 as u32);
            }
        }
        let mut initial_display_delay_present_flag: u32 = avifBitsRead(
            bits,
            1 as u32,
        );
        let mut operating_points_cnt: u32 = (avifBitsRead(bits, 5 as u32))
            .wrapping_add(1 as u32);
        let mut i: u32 = 0 as u32;
        while i < operating_points_cnt {
            avifBitsRead(bits, 12 as u32);
            let mut seq_level_idx: u32 = avifBitsRead(bits, 5 as u32);
            if i == 0 as u32 {
                (*header).av1C.seqLevelIdx0 = seq_level_idx as u8;
                (*header).av1C.seqTier0 = 0 as u8;
            }
            if seq_level_idx > 7 as u32 {
                let mut seq_tier: u32 = avifBitsRead(bits, 1 as u32);
                if i == 0 as u32 {
                    (*header).av1C.seqTier0 = seq_tier as u8;
                }
            }
            if decoder_model_info_present_flag != 0 {
                let mut decoder_model_present_for_this_op: u32 = avifBitsRead(
                    bits,
                    1 as u32,
                );
                if decoder_model_present_for_this_op != 0 {
                    avifBitsRead(bits, buffer_delay_length);
                    avifBitsRead(bits, buffer_delay_length);
                    avifBitsRead(bits, 1 as u32);
                }
            }
            if initial_display_delay_present_flag != 0 {
                let mut initial_display_delay_present_for_this_op: u32 = avifBitsRead(
                    bits,
                    1 as u32,
                );
                if initial_display_delay_present_for_this_op != 0 {
                    avifBitsRead(bits, 4 as u32);
                }
            }
            i = i.wrapping_add(1);
        }
    }
    return ((*bits).error == 0) as i32;
}
unsafe extern "C" fn parseSequenceHeaderFrameMaxDimensions(
    mut bits: *mut avifBits,
    mut header: *mut avifSequenceHeader,
) -> avifBool {
    let mut frame_width_bits: u32 = (avifBitsRead(bits, 4 as u32))
        .wrapping_add(1 as u32);
    let mut frame_height_bits: u32 = (avifBitsRead(bits, 4 as u32))
        .wrapping_add(1 as u32);
    (*header).maxWidth = (avifBitsRead(bits, frame_width_bits))
        .wrapping_add(1 as u32);
    (*header).maxHeight = (avifBitsRead(bits, frame_height_bits))
        .wrapping_add(1 as u32);
    let mut frame_id_numbers_present_flag: u32 = 0 as u32;
    if (*header).reduced_still_picture_header == 0 {
        frame_id_numbers_present_flag = avifBitsRead(bits, 1 as u32);
    }
    if frame_id_numbers_present_flag != 0 {
        avifBitsRead(bits, 7 as u32);
    }
    return ((*bits).error == 0) as i32;
}
unsafe extern "C" fn parseSequenceHeaderEnabledFeatures(
    mut bits: *mut avifBits,
    mut header: *mut avifSequenceHeader,
) -> avifBool {
    avifBitsRead(bits, 2 as u32);
    if (*header).reduced_still_picture_header == 0 {
        avifBitsRead(bits, 4 as u32);
        let mut enable_order_hint: u32 = avifBitsRead(bits, 1 as u32);
        if enable_order_hint != 0 {
            avifBitsRead(bits, 2 as u32);
        }
        let mut seq_force_screen_content_tools: u32 = 0 as u32;
        let mut seq_choose_screen_content_tools: u32 = avifBitsRead(
            bits,
            1 as u32,
        );
        if seq_choose_screen_content_tools != 0 {
            seq_force_screen_content_tools = 2 as u32;
        } else {
            seq_force_screen_content_tools = avifBitsRead(bits, 1 as u32);
        }
        if seq_force_screen_content_tools > 0 as u32 {
            let mut seq_choose_integer_mv: u32 = avifBitsRead(bits, 1 as u32);
            if seq_choose_integer_mv == 0 {
                avifBitsRead(bits, 1 as u32);
            }
        }
        if enable_order_hint != 0 {
            avifBitsRead(bits, 3 as u32);
        }
    }
    return ((*bits).error == 0) as i32;
}
unsafe extern "C" fn parseAV1SequenceHeaderColorConfig(
    mut bits: *mut avifBits,
    mut header: *mut avifSequenceHeader,
) -> avifBool {
    (*header).bitDepth = 8 as u32;
    (*header).chromaSamplePosition = AVIF_CHROMA_SAMPLE_POSITION_UNKNOWN;
    (*header).av1C.chromaSamplePosition = (*header).chromaSamplePosition as u8;
    let mut high_bitdepth: u32 = avifBitsRead(bits, 1 as u32);
    (*header).av1C.highBitdepth = high_bitdepth as u8;
    if (*header).av1C.seqProfile as i32 == 2 as i32
        && high_bitdepth != 0
    {
        let mut twelve_bit: u32 = avifBitsRead(bits, 1 as u32);
        (*header).bitDepth = (if twelve_bit != 0 {
            12 as i32
        } else {
            10 as i32
        }) as u32;
        (*header).av1C.twelveBit = twelve_bit as u8;
    } else {
        (*header).bitDepth = (if high_bitdepth != 0 {
            10 as i32
        } else {
            8 as i32
        }) as u32;
        (*header).av1C.twelveBit = 0 as u8;
    }
    let mut mono_chrome: u32 = 0 as u32;
    if (*header).av1C.seqProfile as i32 != 1 as i32 {
        mono_chrome = avifBitsRead(bits, 1 as u32);
    }
    (*header).av1C.monochrome = mono_chrome as u8;
    let mut color_description_present_flag: u32 = avifBitsRead(bits, 1 as u32);
    if color_description_present_flag != 0 {
        (*header).colorPrimaries = avifBitsRead(bits, 8 as u32)
            as avifColorPrimaries;
        (*header).transferCharacteristics = avifBitsRead(bits, 8 as u32)
            as avifTransferCharacteristics;
        (*header).matrixCoefficients = avifBitsRead(bits, 8 as u32)
            as avifMatrixCoefficients;
    } else {
        (*header).colorPrimaries = AVIF_COLOR_PRIMARIES_UNSPECIFIED as i32
            as avifColorPrimaries;
        (*header).transferCharacteristics = AVIF_TRANSFER_CHARACTERISTICS_UNSPECIFIED
            as i32 as avifTransferCharacteristics;
        (*header).matrixCoefficients = AVIF_MATRIX_COEFFICIENTS_UNSPECIFIED
            as i32 as avifMatrixCoefficients;
    }
    if mono_chrome != 0 {
        (*header).range = (if avifBitsRead(bits, 1 as u32) != 0 {
            AVIF_RANGE_FULL as i32
        } else {
            AVIF_RANGE_LIMITED as i32
        }) as avifRange;
        (*header).av1C.chromaSubsamplingX = 1 as u8;
        (*header).av1C.chromaSubsamplingY = 1 as u8;
        (*header).yuvFormat = AVIF_PIXEL_FORMAT_YUV400;
    } else if (*header).colorPrimaries as i32
        == AVIF_COLOR_PRIMARIES_BT709 as i32
        && (*header).transferCharacteristics as i32
            == AVIF_TRANSFER_CHARACTERISTICS_SRGB as i32
        && (*header).matrixCoefficients as i32
            == AVIF_MATRIX_COEFFICIENTS_IDENTITY as i32
    {
        (*header).range = AVIF_RANGE_FULL;
        (*header).av1C.chromaSubsamplingX = 0 as u8;
        (*header).av1C.chromaSubsamplingY = 0 as u8;
        (*header).yuvFormat = AVIF_PIXEL_FORMAT_YUV444;
    } else {
        let mut subsampling_x: u32 = 0 as u32;
        let mut subsampling_y: u32 = 0 as u32;
        (*header).range = (if avifBitsRead(bits, 1 as u32) != 0 {
            AVIF_RANGE_FULL as i32
        } else {
            AVIF_RANGE_LIMITED as i32
        }) as avifRange;
        match (*header).av1C.seqProfile as i32 {
            0 => {
                subsampling_x = 1 as u32;
                subsampling_y = 1 as u32;
                (*header).yuvFormat = AVIF_PIXEL_FORMAT_YUV420;
            }
            1 => {
                subsampling_x = 0 as u32;
                subsampling_y = 0 as u32;
                (*header).yuvFormat = AVIF_PIXEL_FORMAT_YUV444;
            }
            2 => {
                if (*header).bitDepth == 12 as u32 {
                    subsampling_x = avifBitsRead(bits, 1 as u32);
                    if subsampling_x != 0 {
                        subsampling_y = avifBitsRead(bits, 1 as u32);
                    }
                } else {
                    subsampling_x = 1 as u32;
                    subsampling_y = 0 as u32;
                }
                if subsampling_x != 0 {
                    (*header).yuvFormat = (if subsampling_y != 0 {
                        AVIF_PIXEL_FORMAT_YUV420 as i32
                    } else {
                        AVIF_PIXEL_FORMAT_YUV422 as i32
                    }) as avifPixelFormat;
                } else {
                    (*header).yuvFormat = AVIF_PIXEL_FORMAT_YUV444;
                }
            }
            _ => return AVIF_FALSE,
        }
        if subsampling_x != 0 && subsampling_y != 0 {
            (*header).chromaSamplePosition = avifBitsRead(bits, 2 as u32)
                as avifChromaSamplePosition;
            (*header).av1C.chromaSamplePosition = (*header).chromaSamplePosition
                as u8;
        }
        (*header).av1C.chromaSubsamplingX = subsampling_x as u8;
        (*header).av1C.chromaSubsamplingY = subsampling_y as u8;
    }
    return ((*bits).error == 0) as i32;
}
unsafe extern "C" fn parseAV1SequenceHeader(
    mut bits: *mut avifBits,
    mut header: *mut avifSequenceHeader,
) -> avifBool {
    if parseAV1SequenceHeaderProfile(bits, header) == 0 {
        return AVIF_FALSE;
    }
    if parseSequenceHeaderLevelIdxAndTier(bits, header) == 0 {
        return AVIF_FALSE;
    }
    if parseSequenceHeaderFrameMaxDimensions(bits, header) == 0 {
        return AVIF_FALSE;
    }
    avifBitsRead(bits, 1 as u32);
    if parseSequenceHeaderEnabledFeatures(bits, header) == 0 {
        return AVIF_FALSE;
    }
    avifBitsRead(bits, 3 as u32);
    if parseAV1SequenceHeaderColorConfig(bits, header) == 0 {
        return AVIF_FALSE;
    }
    if (*header).av1C.monochrome == 0 {
        avifBitsRead(bits, 1 as u32);
    }
    avifBitsRead(bits, 1 as u32);
    return ((*bits).error == 0) as i32;
}
unsafe extern "C" fn av1SequenceHeaderParse(
    mut header: *mut avifSequenceHeader,
    mut sample: *const avifROData,
) -> avifBool {
    let mut obus: avifROData = *sample;
    while obus.size > 0 as usize {
        let mut bits: avifBits = avifBits {
            error: 0,
            eof: 0,
            state: 0,
            bitsLeft: 0,
            ptr: 0 as *const u8,
            start: 0 as *const u8,
            end: 0 as *const u8,
        };
        avifBitsInit(&mut bits, obus.data, obus.size);
        let obu_forbidden_bit: u32 = avifBitsRead(&mut bits, 1 as u32)
            as u32;
        if obu_forbidden_bit != 0 as u32 {
            return AVIF_FALSE;
        }
        let obu_type: u32 = avifBitsRead(&mut bits, 4 as u32) as u32;
        let obu_extension_flag: u32 = avifBitsRead(&mut bits, 1 as u32)
            as u32;
        let obu_has_size_field: u32 = avifBitsRead(&mut bits, 1 as u32)
            as u32;
        avifBitsRead(&mut bits, 1 as u32);
        if obu_extension_flag != 0 {
            avifBitsRead(&mut bits, 8 as u32);
        }
        let mut obu_size: u32 = 0 as u32;
        if obu_has_size_field != 0 {
            obu_size = avifBitsReadUleb128(&mut bits);
        } else {
            obu_size = ((obus.size as i32 - 1 as i32)
                as u32)
                .wrapping_sub(obu_extension_flag);
        }
        if bits.error != 0 {
            return AVIF_FALSE;
        }
        let init_bit_pos: u32 = avifBitsReadPos(&mut bits) as u32;
        let init_byte_pos: u32 = init_bit_pos >> 3 as i32;
        if obu_size as usize > (obus.size).wrapping_sub(init_byte_pos as usize) {
            return AVIF_FALSE;
        }
        if obu_type == 1 as u32 {
            let mut seqHdrBits: avifBits = avifBits {
                error: 0,
                eof: 0,
                state: 0,
                bitsLeft: 0,
                ptr: 0 as *const u8,
                start: 0 as *const u8,
                end: 0 as *const u8,
            };
            avifBitsInit(
                &mut seqHdrBits,
                (obus.data).offset(init_byte_pos as isize),
                obu_size as usize,
            );
            return parseAV1SequenceHeader(&mut seqHdrBits, header);
        }
        obus.data = (obus.data)
            .offset((obu_size as usize).wrapping_add(init_byte_pos as usize) as isize);
        obus.size = (obus.size)
            .wrapping_sub((obu_size as usize).wrapping_add(init_byte_pos as usize));
    }
    return AVIF_FALSE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifSequenceHeaderParse")]
pub unsafe extern "C" fn avifSequenceHeaderParse(
    mut header: *mut avifSequenceHeader,
    mut sample: *const avifROData,
    mut codecType: avifCodecType,
) -> avifBool {
    match codecType as u32 {
        1 => return av1SequenceHeaderParse(header, sample),
        _ => return AVIF_FALSE,
    };
}
