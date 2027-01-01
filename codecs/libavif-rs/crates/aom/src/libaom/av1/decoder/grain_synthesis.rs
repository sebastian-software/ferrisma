/*
 * Copyright (c) 2016, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

/*!\file
 * \brief Describes film grain parameters and film grain synthesis
 *
 */

// Ported from upstream/aom/av1/decoder/grain_synthesis.c.
// Film-grain synthesis runs in safe Rust inside `mod core`; only the raw-plane
// entry shim `av1_add_film_grain` crosses `unsafe`.

use crate::types::*;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_grain_rng_t {
    pub random_register: u16,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_grain_scaling_lut_t {
    pub y: [i32; 256],
    pub cb: [i32; 256],
    pub cr: [i32; 256],
}
static gaussian_sequence: [i32; 2048] = [
    56, 568, -180, 172, 124, -84, 172, -64, -900, 24, 820, 224, 1248, 996, 272, -8, -916, -388,
    -732, -104, -188, 800, 112, -652, -320, -376, 140, -252, 492, -168, 44, -788, 588, -584, 500,
    -228, 12, 680, 272, -476, 972, -100, 652, 368, 432, -196, -720, -192, 1000, -332, 652, -136,
    -552, -604, -4, 192, -220, -136, 1000, -52, 372, -96, -624, 124, -24, 396, 540, -12, -104, 640,
    464, 244, -208, -84, 368, -528, -740, 248, -968, -848, 608, 376, -60, -292, -40, -156, 252,
    -292, 248, 224, -280, 400, -244, 244, -60, 76, -80, 212, 532, 340, 128, -36, 824, -352, -60,
    -264, -96, -612, 416, -704, 220, -204, 640, -160, 1220, -408, 900, 336, 20, -336, -96, -792,
    304, 48, -28, -1232, -1172, -448, 104, -292, -520, 244, 60, -948, 0, -708, 268, 108, 356, -548,
    488, -344, -136, 488, -196, -224, 656, -236, -1128, 60, 4, 140, 276, -676, -376, 168, -108,
    464, 8, 564, 64, 240, 308, -300, -400, -456, -136, 56, 120, -408, -116, 436, 504, -232, 328,
    844, -164, -84, 784, -168, 232, -224, 348, -376, 128, 568, 96, -1244, -288, 276, 848, 832,
    -360, 656, 464, -384, -332, -356, 728, -388, 160, -192, 468, 296, 224, 140, -776, -100, 280, 4,
    196, 44, -36, -648, 932, 16, 1428, 28, 528, 808, 772, 20, 268, 88, -332, -284, 124, -384, -448,
    208, -228, -1044, -328, 660, 380, -148, -300, 588, 240, 540, 28, 136, -88, -436, 256, 296,
    -1000, 1400, 0, -48, 1056, -136, 264, -528, -1108, 632, -484, -592, -344, 796, 124, -668, -768,
    388, 1296, -232, -188, -200, -288, -4, 308, 100, -168, 256, -500, 204, -508, 648, -136, 372,
    -272, -120, -1004, -552, -548, -384, 548, -296, 428, -108, -8, -912, -324, -224, -88, -112,
    -220, -100, 996, -796, 548, 360, -216, 180, 428, -200, -212, 148, 96, 148, 284, 216, -412,
    -320, 120, -300, -384, -604, -572, -332, -8, -180, -176, 696, 116, -88, 628, 76, 44, -516, 240,
    -208, -40, 100, -592, 344, -308, -452, -228, 20, 916, -1752, -136, -340, -804, 140, 40, 512,
    340, 248, 184, -492, 896, -156, 932, -628, 328, -688, -448, -616, -752, -100, 560, -1020, 180,
    -800, -64, 76, 576, 1068, 396, 660, 552, -108, -28, 320, -628, 312, -92, -92, -472, 268, 16,
    560, 516, -672, -52, 492, -100, 260, 384, 284, 292, 304, -148, 88, -152, 1012, 1064, -228, 164,
    -376, -684, 592, -392, 156, 196, -524, -64, -884, 160, -176, 636, 648, 404, -396, -436, 864,
    424, -728, 988, -604, 904, -592, 296, -224, 536, -176, -920, 436, -48, 1176, -884, 416, -776,
    -824, -884, 524, -548, -564, -68, -164, -96, 692, 364, -692, -1012, -68, 260, -480, 876, -1116,
    452, -332, -352, 892, -1088, 1220, -676, 12, -292, 244, 496, 372, -32, 280, 200, 112, -440,
    -96, 24, -644, -184, 56, -432, 224, -980, 272, -260, 144, -436, 420, 356, 364, -528, 76, 172,
    -744, -368, 404, -752, -416, 684, -688, 72, 540, 416, 92, 444, 480, -72, -1416, 164, -1172,
    -68, 24, 424, 264, 1040, 128, -912, -524, -356, 64, 876, -12, 4, -88, 532, 272, -524, 320, 276,
    -508, 940, 24, -400, -120, 756, 60, 236, -412, 100, 376, -484, 400, -100, -740, -108, -260,
    328, -268, 224, -200, -416, 184, -604, -564, -20, 296, 60, 892, -888, 60, 164, 68, -760, 216,
    -296, 904, -336, -28, 404, -356, -568, -208, -1480, -512, 296, 328, -360, -164, -1560, -776,
    1156, -428, 164, -504, -112, 120, -216, -148, -264, 308, 32, 64, -72, 72, 116, 176, -64, -272,
    460, -536, -784, -280, 348, 108, -752, -132, 524, -540, -776, 116, -296, -1196, -288, -560,
    1040, -472, 116, -848, -1116, 116, 636, 696, 284, -176, 1016, 204, -864, -648, -248, 356, 972,
    -584, -204, 264, 880, 528, -24, -184, 116, 448, -144, 828, 524, 212, -212, 52, 12, 200, 268,
    -488, -404, -880, 824, -672, -40, 908, -248, 500, 716, -576, 492, -576, 16, 720, -108, 384,
    124, 344, 280, 576, -500, 252, 104, -308, 196, -188, -8, 1268, 296, 1032, -1196, 436, 316, 372,
    -432, -200, -660, 704, -224, 596, -132, 268, 32, -452, 884, 104, -1008, 424, -1348, -280, 4,
    -1168, 368, 476, 696, 300, -8, 24, 180, -592, -196, 388, 304, 500, 724, -160, 244, -84, 272,
    -256, -420, 320, 208, -144, -156, 156, 364, 452, 28, 540, 316, 220, -644, -248, 464, 72, 360,
    32, -388, 496, -680, -48, 208, -116, -408, 60, -604, -392, 548, -840, 784, -460, 656, -544,
    -388, -264, 908, -800, -628, -612, -568, 572, -220, 164, 288, -16, -308, 308, -112, -636, -760,
    280, -668, 432, 364, 240, -196, 604, 340, 384, 196, 592, -44, -500, 432, -580, -132, 636, -76,
    392, 4, -412, 540, 508, 328, -356, -36, 16, -220, -64, -248, -60, 24, -192, 368, 1040, 92, -24,
    -1044, -32, 40, 104, 148, 192, -136, -520, 56, -816, -224, 732, 392, 356, 212, -80, -424,
    -1008, -324, 588, -1496, 576, 460, -816, -848, 56, -580, -92, -1372, -112, -496, 200, 364, 52,
    -140, 48, -48, -60, 84, 72, 40, 132, -356, -268, -104, -284, -404, 732, -520, 164, -304, -540,
    120, 328, -76, -460, 756, 388, 588, 236, -436, -72, -176, -404, -316, -148, 716, -604, 404,
    -72, -88, -888, -68, 944, 88, -220, -344, 960, 472, 460, -232, 704, 120, 832, -228, 692, -508,
    132, -476, 844, -748, -364, -44, 1116, -1104, -1056, 76, 428, 552, -692, 60, 356, 96, -384,
    -188, -612, -576, 736, 508, 892, 352, -1132, 504, -24, -352, 324, 332, -600, -312, 292, 508,
    -144, -8, 484, 48, 284, -260, -240, 256, -100, -292, -204, -44, 472, -204, 908, -188, -1000,
    -256, 92, 1164, -392, 564, 356, 652, -28, -884, 256, 484, -192, 760, -176, 376, -524, -452,
    -436, 860, -736, 212, 124, 504, -476, 468, 76, -472, 552, -692, -944, -620, 740, -240, 400,
    132, 20, 192, -196, 264, -668, -1012, -60, 296, -316, -828, 76, -156, 284, -768, -448, -832,
    148, 248, 652, 616, 1236, 288, -328, -400, -124, 588, 220, 520, -696, 1032, 768, -740, -92,
    -272, 296, 448, -464, 412, -200, 392, 440, -200, 264, -152, -260, 320, 1032, 216, 320, -8, -64,
    156, -1016, 1084, 1172, 536, 484, -432, 132, 372, -52, -256, 84, 116, -352, 48, 116, 304, -384,
    412, 924, -300, 528, 628, 180, 648, 44, -980, -220, 1320, 48, 332, 748, 524, -268, -720, 540,
    -276, 564, -344, -208, -196, 436, 896, 88, -392, 132, 80, -964, -288, 568, 56, -48, -456, 888,
    8, 552, -156, -292, 948, 288, 128, -716, -292, 1192, -152, 876, 352, -600, -260, -812, -468,
    -28, -120, -32, -44, 1284, 496, 192, 464, 312, -76, -516, -380, -456, -1012, -48, 308, -156,
    36, 492, -156, -808, 188, 1652, 68, -120, -116, 316, 160, -140, 352, 808, -416, 592, 316, -480,
    56, 528, -204, -568, 372, -232, 752, -344, 744, -4, 324, -416, -600, 768, 268, -248, -88, -132,
    -420, -432, 80, -288, 404, -316, -1216, -588, 520, -108, 92, -320, 368, -480, -216, -92, 1688,
    -300, 180, 1020, -176, 820, -68, -228, -260, 436, -904, 20, 40, -508, 440, -736, 312, 332, 204,
    760, -372, 728, 96, -20, -632, -520, -560, 336, 1076, -64, -532, 776, 584, 192, 396, -728,
    -520, 276, -188, 80, -52, -612, -252, -48, 648, 212, -688, 228, -52, -260, 428, -412, -272,
    -404, 180, 816, -796, 48, 152, 484, -88, -216, 988, 696, 188, -528, 648, -116, -180, 316, 476,
    12, -564, 96, 476, -252, -364, -376, -392, 556, -256, -576, 260, -352, 120, -16, -136, -260,
    -492, 72, 556, 660, 580, 616, 772, 436, 424, -32, -324, -1268, 416, -324, -80, 920, 160, 228,
    724, 32, -516, 64, 384, 68, -128, 136, 240, 248, -204, -68, 252, -932, -120, -480, -628, -84,
    192, 852, -404, -288, -132, 204, 100, 168, -68, -196, -868, 460, 1080, 380, -80, 244, 0, 484,
    -888, 64, 184, 352, 600, 460, 164, 604, -196, 320, -64, 588, -184, 228, 12, 372, 48, -848,
    -344, 224, 208, -200, 484, 128, -20, 272, -468, -840, 384, 256, -720, -520, -464, -580, 112,
    -120, 644, -356, -208, -608, -528, 704, 560, -424, 392, 828, 40, 84, 200, -152, 0, -144, 584,
    280, -120, 80, -556, -972, -196, -472, 724, 80, 168, -32, 88, 160, -688, 0, 160, 356, 372,
    -776, 740, -128, 676, -248, -480, 4, -364, 96, 544, 232, -1032, 956, 236, 356, 20, -40, 300,
    24, -676, -596, 132, 1120, -104, 532, -1096, 568, 648, 444, 508, 380, 188, -376, -604, 1488,
    424, 24, 756, -220, -192, 716, 120, 920, 688, 168, 44, -460, 568, 284, 1144, 1160, 600, 424,
    888, 656, -356, -320, 220, 316, -176, -724, -188, -816, -628, -348, -228, -380, 1012, -452,
    -660, 736, 928, 404, -696, -72, -268, -892, 128, 184, -344, -780, 360, 336, 400, 344, 428, 548,
    -112, 136, -228, -216, -820, -516, 340, 92, -136, 116, -300, 376, -244, 100, -316, -520, -284,
    -12, 824, 164, -548, -180, -128, 116, -924, -828, 268, -368, -580, 620, 192, 160, 0, -1676,
    1068, 424, -56, -360, 468, -156, 720, 288, -528, 556, -364, 548, -148, 504, 316, 152, -648,
    -620, -684, -24, -376, -384, -108, -920, -1032, 768, 180, -264, -508, -1268, -260, -60, 300,
    -240, 988, 724, -376, -576, -212, -736, 556, 192, 1092, -620, -880, 376, -56, -4, -216, -32,
    836, 268, 396, 1332, 864, -600, 100, 56, -412, -92, 356, 180, 884, -468, -436, 292, -388, -804,
    -704, -840, 368, -348, 140, -724, 1536, 940, 372, 112, -372, 436, -480, 1136, 296, -32, -228,
    132, -48, -220, 868, -1016, -60, -1044, -464, 328, 916, 244, 12, -736, -296, 360, 468, -376,
    -108, -92, 788, 368, -56, 544, 400, -672, -420, 728, 16, 320, 44, -284, -380, -796, 488, 132,
    204, -596, -372, 88, -152, -908, -636, -572, -624, -116, -692, -200, -56, 276, -88, 484, -324,
    948, 864, 1000, -456, -184, -276, 292, -296, 156, 676, 320, 160, 908, -84, -1236, -288, -116,
    260, -372, -644, 732, -756, -96, 84, 344, -520, 348, -688, 240, -84, 216, -1044, -136, -676,
    -396, -1500, 960, -40, 176, 168, 1516, 420, -504, -344, -364, -360, 1216, -940, -380, -212,
    252, -660, -708, 484, -444, -152, 928, -120, 1112, 476, -260, 560, -148, -344, 108, -196, 228,
    -288, 504, 560, -328, -88, 288, -1008, 460, -228, 468, -836, -196, 76, 388, 232, 412, -1168,
    -716, -644, 756, -172, -356, -504, 116, 432, 528, 48, 476, -168, -608, 448, 160, -532, -272,
    28, -676, -12, 828, 980, 456, 520, 104, -104, 256, -344, -4, -28, -368, -52, -524, -572, -556,
    -200, 768, 1124, -208, -512, 176, 232, 248, -148, -888, 604, -600, -304, 804, -156, -212, 488,
    -192, -804, -256, 368, -360, -916, -328, 228, -240, -448, -472, 856, -556, -364, 572, -12,
    -156, -368, -340, 432, 252, -752, -152, 288, 268, -580, -848, -592, 108, -76, 244, 312, -716,
    592, -80, 436, 360, 4, -248, 160, 516, 584, 732, 44, -468, -280, -292, -156, -588, 28, 308,
    912, 24, 124, 156, 180, -252, 944, -924, -772, -520, -428, -624, 300, -212, -1144, 32, -724,
    800, -1128, -212, -1288, -848, 180, -416, 440, 192, -576, -792, -76, -1080, 80, -532, -352,
    -132, 380, -820, 148, 1112, 128, 164, 456, 700, -924, 144, -668, -384, 648, -832, 508, 552,
    -52, -100, -656, 208, -568, 748, -88, 680, 232, 300, 192, -408, -1012, -152, -252, -268, 272,
    -876, -664, -648, -332, -136, 16, 12, 1152, -28, 332, -536, 320, -672, -460, -316, 532, -260,
    228, -40, 1052, -816, 180, 88, -496, -556, -672, -368, 428, 92, 356, 404, -408, 252, 196, -176,
    -556, 792, 268, 32, 372, 40, 96, -332, 328, 120, 372, -900, -40, 472, -264, -592, 952, 128,
    656, 112, 664, -232, 420, 4, -344, -464, 556, 244, -416, -32, 252, 0, -412, 188, -696, 508,
    -476, 324, -1096, 656, -312, 560, 264, -136, 304, 160, -64, -580, 248, 336, -720, 560, -348,
    -288, -276, -196, -500, 852, -544, -236, -1128, -992, -776, 116, 56, 52, 860, 884, 212, -12,
    168, 1020, 512, -552, 924, -148, 716, 188, 164, -340, -520, -184, 880, -152, -680, -208, -1156,
    -300, -528, -472, 364, 100, -744, -1056, -32, 540, 280, 144, -676, -32, -232, -280, -224, 96,
    568, -76, 172, 148, 148, 104, 32, -296, -32, 788, -80, 32, -16, 280, 288, 944, 428, -484,
];

#[forbid(unsafe_code)]
mod core {
    use super::{aom_grain_rng_t, aom_grain_scaling_lut_t, gaussian_sequence};
    use crate::aom_dsp::aom_dsp_common::clamp;
    use crate::types::{
        aom_film_grain_t, aom_image_t, AOM_CICP_MC_IDENTITY, AOM_CODEC_MEM_ERROR, AOM_IMG_FMT_I420,
        AOM_IMG_FMT_I42016, AOM_IMG_FMT_I422, AOM_IMG_FMT_I42216, AOM_IMG_FMT_I444,
        AOM_IMG_FMT_I44416,
    };

    const GAUSS_BITS: i32 = 11;
    const LUMA_SUBBLOCK_SIZE_Y: i32 = 32;
    const LUMA_SUBBLOCK_SIZE_X: i32 = 32;
    const MIN_LUMA_LEGAL_RANGE: i32 = 16;
    const MAX_LUMA_LEGAL_RANGE: i32 = 235;
    const MIN_CHROMA_LEGAL_RANGE: i32 = 16;
    const MAX_CHROMA_LEGAL_RANGE: i32 = 240;

    #[derive(Copy, Clone, Debug, PartialEq, Eq)]
    pub(super) struct FormatSpec {
        pub(super) use_high_bit_depth: bool,
        pub(super) chroma_subsamp_x: i32,
        pub(super) chroma_subsamp_y: i32,
    }

    pub(super) fn parse_image_format(fmt: u32) -> Option<FormatSpec> {
        match fmt {
            x if x == AOM_IMG_FMT_I420 as u32 => Some(FormatSpec {
                use_high_bit_depth: false,
                chroma_subsamp_x: 1,
                chroma_subsamp_y: 1,
            }),
            x if x == AOM_IMG_FMT_I42016 as u32 => Some(FormatSpec {
                use_high_bit_depth: true,
                chroma_subsamp_x: 1,
                chroma_subsamp_y: 1,
            }),
            x if x == AOM_IMG_FMT_I444 as u32 => Some(FormatSpec {
                use_high_bit_depth: false,
                chroma_subsamp_x: 0,
                chroma_subsamp_y: 0,
            }),
            x if x == AOM_IMG_FMT_I44416 as u32 => Some(FormatSpec {
                use_high_bit_depth: true,
                chroma_subsamp_x: 0,
                chroma_subsamp_y: 0,
            }),
            x if x == AOM_IMG_FMT_I422 as u32 => Some(FormatSpec {
                use_high_bit_depth: false,
                chroma_subsamp_x: 1,
                chroma_subsamp_y: 0,
            }),
            x if x == AOM_IMG_FMT_I42216 as u32 => Some(FormatSpec {
                use_high_bit_depth: true,
                chroma_subsamp_x: 1,
                chroma_subsamp_y: 0,
            }),
            _ => None,
        }
    }

    pub(super) trait GrainSample: Copy + Default {
        fn to_i32(self) -> i32;
        fn from_i32(v: i32) -> Self;
    }

    impl GrainSample for u8 {
        #[inline]
        fn to_i32(self) -> i32 {
            self as i32
        }

        #[inline]
        fn from_i32(v: i32) -> Self {
            v as u8
        }
    }

    impl GrainSample for u16 {
        #[inline]
        fn to_i32(self) -> i32 {
            self as i32
        }

        #[inline]
        fn from_i32(v: i32) -> Self {
            v as u16
        }
    }

    pub(super) fn try_alloc_zeroed<T: Copy + Default>(len: usize) -> Option<Vec<T>> {
        if crate::platform::faults::fails() {
            return None;
        }
        let mut buf = Vec::new();
        buf.try_reserve_exact(len).ok()?;
        buf.resize(len, T::default());
        Some(buf)
    }

    #[inline]
    pub(super) fn get_random_number(rng: &mut aom_grain_rng_t, bits: i32) -> i32 {
        let reg = rng.random_register as i32;
        let bit = ((reg ^ (reg >> 1) ^ (reg >> 3) ^ (reg >> 12)) & 1) as u16;
        rng.random_register = ((reg >> 1) | ((bit as i32) << 15)) as u16;
        (rng.random_register as i32 >> (16 - bits)) & ((1 << bits) - 1)
    }

    pub(super) fn init_random_generator(rng: &mut aom_grain_rng_t, luma_line: i32, seed: u16) {
        let msb = ((seed as i32 >> 8) & 255) as u16;
        let lsb = (seed as i32 & 255) as u16;
        rng.random_register = (((msb as i32) << 8) + lsb as i32) as u16;
        let luma_num = luma_line >> 5;
        rng.random_register =
            ((rng.random_register as i32) ^ (((luma_num * 37 + 178) & 255) << 8)) as u16;
        rng.random_register =
            ((rng.random_register as i32) ^ ((luma_num * 173 + 105) & 255)) as u16;
    }

    fn build_pred_positions(
        ar_coeff_lag: i32,
        has_y_points: bool,
    ) -> Option<(Vec<[i32; 3]>, Vec<[i32; 3]>)> {
        let num_pos_luma = (2 * ar_coeff_lag * (ar_coeff_lag + 1)) as usize;
        let num_pos_chroma = num_pos_luma + usize::from(has_y_points);
        let mut pred_pos_luma = try_alloc_zeroed::<[i32; 3]>(num_pos_luma)?;
        let mut pred_pos_chroma = try_alloc_zeroed::<[i32; 3]>(num_pos_chroma)?;

        let mut idx = 0usize;
        for row in -ar_coeff_lag..0 {
            for col in -ar_coeff_lag..=ar_coeff_lag {
                pred_pos_luma[idx] = [row, col, 0];
                pred_pos_chroma[idx] = [row, col, 0];
                idx += 1;
            }
        }
        for col in -ar_coeff_lag..0 {
            pred_pos_luma[idx] = [0, col, 0];
            pred_pos_chroma[idx] = [0, col, 0];
            idx += 1;
        }
        if has_y_points {
            pred_pos_chroma[idx] = [0, 0, 1];
        }
        Some((pred_pos_luma, pred_pos_chroma))
    }

    #[allow(clippy::too_many_arguments)]
    fn generate_luma_grain_block(
        params: &aom_film_grain_t,
        rng: &mut aom_grain_rng_t,
        pred_pos_luma: &[[i32; 3]],
        luma_grain_block: &mut [i32],
        luma_block_size_y: i32,
        luma_block_size_x: i32,
        luma_grain_stride: i32,
        left_pad: i32,
        top_pad: i32,
        right_pad: i32,
        bottom_pad: i32,
    ) {
        if params.num_y_points == 0 {
            let total = (luma_block_size_y * luma_grain_stride) as usize;
            luma_grain_block[..total].fill(0);
            return;
        }
        let bit_depth = params.bit_depth as i32;
        let gauss_sec_shift = 12 - bit_depth + params.grain_scale_shift;
        let rounding_offset = 1 << (params.ar_coeff_shift - 1);
        let grain_min = -(1 << (bit_depth - 1));
        let grain_max = (1 << (bit_depth - 1)) - 1;

        for i in 0..luma_block_size_y {
            for j in 0..luma_block_size_x {
                let sample = gaussian_sequence[get_random_number(rng, GAUSS_BITS) as usize];
                luma_grain_block[(i * luma_grain_stride + j) as usize] =
                    (sample + ((1 << gauss_sec_shift) >> 1)) >> gauss_sec_shift;
            }
        }

        for i in top_pad..(luma_block_size_y - bottom_pad) {
            for j in left_pad..(luma_block_size_x - right_pad) {
                let mut wsum: i32 = 0;
                for (pos, delta) in pred_pos_luma.iter().enumerate() {
                    let y = i + delta[0];
                    let x = j + delta[1];
                    wsum += params.ar_coeffs_y[pos]
                        * luma_grain_block[(y * luma_grain_stride + x) as usize];
                }
                let dst_idx = (i * luma_grain_stride + j) as usize;
                luma_grain_block[dst_idx] = clamp(
                    luma_grain_block[dst_idx] + ((wsum + rounding_offset) >> params.ar_coeff_shift),
                    grain_min,
                    grain_max,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn generate_chroma_grain_blocks(
        params: &aom_film_grain_t,
        rng: &mut aom_grain_rng_t,
        pred_pos_chroma: &[[i32; 3]],
        luma_grain_block: &[i32],
        cb_grain_block: &mut [i32],
        cr_grain_block: &mut [i32],
        luma_grain_stride: i32,
        chroma_block_size_y: i32,
        chroma_block_size_x: i32,
        chroma_grain_stride: i32,
        left_pad: i32,
        top_pad: i32,
        right_pad: i32,
        bottom_pad: i32,
        chroma_subsamp_y: i32,
        chroma_subsamp_x: i32,
    ) -> bool {
        let bit_depth = params.bit_depth as i32;
        let gauss_sec_shift = 12 - bit_depth + params.grain_scale_shift;
        let rounding_offset = 1 << (params.ar_coeff_shift - 1);
        let chroma_grain_block_size = (chroma_block_size_y * chroma_grain_stride) as usize;
        let grain_min = -(1 << (bit_depth - 1));
        let grain_max = (1 << (bit_depth - 1)) - 1;
        let do_cb = params.num_cb_points != 0 || params.chroma_scaling_from_luma != 0;
        let do_cr = params.num_cr_points != 0 || params.chroma_scaling_from_luma != 0;

        if do_cb {
            init_random_generator(rng, 7 << 5, params.random_seed);
            for i in 0..chroma_block_size_y {
                for j in 0..chroma_block_size_x {
                    let sample = gaussian_sequence[get_random_number(rng, GAUSS_BITS) as usize];
                    cb_grain_block[(i * chroma_grain_stride + j) as usize] =
                        (sample + ((1 << gauss_sec_shift) >> 1)) >> gauss_sec_shift;
                }
            }
        } else {
            cb_grain_block[..chroma_grain_block_size].fill(0);
        }

        if do_cr {
            init_random_generator(rng, 11 << 5, params.random_seed);
            for i in 0..chroma_block_size_y {
                for j in 0..chroma_block_size_x {
                    let sample = gaussian_sequence[get_random_number(rng, GAUSS_BITS) as usize];
                    cr_grain_block[(i * chroma_grain_stride + j) as usize] =
                        (sample + ((1 << gauss_sec_shift) >> 1)) >> gauss_sec_shift;
                }
            }
        } else {
            cr_grain_block[..chroma_grain_block_size].fill(0);
        }

        let ss_sum = chroma_subsamp_y + chroma_subsamp_x;
        let ss_round = (1 << ss_sum) >> 1;

        for i in top_pad..(chroma_block_size_y - bottom_pad) {
            for j in left_pad..(chroma_block_size_x - right_pad) {
                let mut wsum_cb: i32 = 0;
                let mut wsum_cr: i32 = 0;
                for (pos, delta) in pred_pos_chroma.iter().enumerate() {
                    if delta[2] == 0 {
                        let idx = ((i + delta[0]) * chroma_grain_stride + (j + delta[1])) as usize;
                        wsum_cb += params.ar_coeffs_cb[pos] * cb_grain_block[idx];
                        wsum_cr += params.ar_coeffs_cr[pos] * cr_grain_block[idx];
                    } else if delta[2] == 1 {
                        let mut av_luma: i32 = 0;
                        let luma_coord_y = ((i - top_pad) << chroma_subsamp_y) + top_pad;
                        let luma_coord_x = ((j - left_pad) << chroma_subsamp_x) + left_pad;
                        for k in luma_coord_y..(luma_coord_y + chroma_subsamp_y + 1) {
                            for l in luma_coord_x..(luma_coord_x + chroma_subsamp_x + 1) {
                                av_luma += luma_grain_block[(k * luma_grain_stride + l) as usize];
                            }
                        }
                        av_luma = (av_luma + ss_round) >> ss_sum;
                        wsum_cb += params.ar_coeffs_cb[pos] * av_luma;
                        wsum_cr += params.ar_coeffs_cr[pos] * av_luma;
                    } else {
                        return false;
                    }
                }
                let dst_idx = (i * chroma_grain_stride + j) as usize;
                if do_cb {
                    cb_grain_block[dst_idx] = clamp(
                        cb_grain_block[dst_idx]
                            + ((wsum_cb + rounding_offset) >> params.ar_coeff_shift),
                        grain_min,
                        grain_max,
                    );
                }
                if do_cr {
                    cr_grain_block[dst_idx] = clamp(
                        cr_grain_block[dst_idx]
                            + ((wsum_cr + rounding_offset) >> params.ar_coeff_shift),
                        grain_min,
                        grain_max,
                    );
                }
            }
        }
        true
    }

    pub(super) fn init_scaling_function(
        scaling_points: &[[i32; 2]],
        num_points: i32,
        scaling_lut: &mut [i32; 256],
    ) {
        if num_points <= 0 {
            return;
        }
        let n = num_points as usize;
        let first_x = scaling_points[0][0];
        let first_y = scaling_points[0][1];
        for entry in scaling_lut.iter_mut().take(first_x.max(0) as usize) {
            *entry = first_y;
        }
        for point in 0..(n - 1) {
            let x0 = scaling_points[point][0];
            let y0 = scaling_points[point][1];
            let delta_y = scaling_points[point + 1][1] - y0;
            let delta_x = scaling_points[point + 1][0] - x0;
            let delta = (delta_y * ((65536 + (delta_x >> 1)) / delta_x)) as i64;
            for x in 0..delta_x {
                scaling_lut[(x0 + x) as usize] = y0 + (((x as i64 * delta + 32768) >> 16) as i32);
            }
        }
        let last_x = scaling_points[n - 1][0].max(0) as usize;
        let last_y = scaling_points[n - 1][1];
        for entry in scaling_lut.iter_mut().skip(last_x) {
            *entry = last_y;
        }
    }

    #[inline]
    pub(super) fn scale_lut(scaling_lut: &[i32; 256], index: i32, bit_depth: i32) -> i32 {
        let shift = bit_depth - 8;
        let x = (index >> shift) as usize;
        if shift == 0 || x == 255 {
            scaling_lut[x]
        } else {
            scaling_lut[x]
                + (((scaling_lut[x + 1] - scaling_lut[x]) * (index & ((1 << shift) - 1))
                    + (1 << (bit_depth - 9)))
                    >> shift)
        }
    }

    pub(super) fn extend_even_plane<T: GrainSample>(
        plane: &mut [T],
        stride: usize,
        mut width: usize,
        height: usize,
    ) {
        if (width & 1 == 0 && height & 1 == 0) || width == 0 || height == 0 {
            return;
        }
        if width & 1 != 0 {
            for i in 0..height {
                plane[i * stride + width] = plane[i * stride + width - 1];
            }
        }
        width = (width + 1) & !1;
        if height & 1 != 0 {
            let src_start = (height - 1) * stride;
            let dst_start = height * stride;
            for j in 0..width {
                plane[dst_start + j] = plane[src_start + j];
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn copy_area(
        src: &[i32],
        src_off: usize,
        src_stride: usize,
        dst: &mut [i32],
        dst_off: usize,
        dst_stride: usize,
        width: i32,
        height: i32,
    ) {
        if width <= 0 || height <= 0 {
            return;
        }
        let w = width as usize;
        let h = height as usize;
        for row in 0..h {
            let s = src_off + row * src_stride;
            let d = dst_off + row * dst_stride;
            dst[d..(d + w)].copy_from_slice(&src[s..(s + w)]);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn ver_boundary_overlap_in_place(
        left_dst: &mut [i32],
        left_stride: usize,
        right: &[i32],
        right_off: usize,
        right_stride: usize,
        width: i32,
        height: i32,
        grain_min: i32,
        grain_max: i32,
    ) {
        if height <= 0 {
            return;
        }
        let h = height as usize;
        if width == 1 {
            for row in 0..h {
                let l = row * left_stride;
                let r = right_off + row * right_stride;
                left_dst[l] = clamp(
                    (left_dst[l] * 23 + right[r] * 22 + 16) >> 5,
                    grain_min,
                    grain_max,
                );
            }
        } else if width == 2 {
            for row in 0..h {
                let l = row * left_stride;
                let r = right_off + row * right_stride;
                left_dst[l] = clamp(
                    (27 * left_dst[l] + 17 * right[r] + 16) >> 5,
                    grain_min,
                    grain_max,
                );
                left_dst[l + 1] = clamp(
                    (17 * left_dst[l + 1] + 27 * right[r + 1] + 16) >> 5,
                    grain_min,
                    grain_max,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn hor_boundary_overlap_in_place(
        top_dst: &mut [i32],
        top_off: usize,
        top_stride: usize,
        bottom: &[i32],
        bottom_off: usize,
        bottom_stride: usize,
        width: i32,
        height: i32,
        grain_min: i32,
        grain_max: i32,
    ) {
        if width <= 0 {
            return;
        }
        let w = width as usize;
        if height == 1 {
            for col in 0..w {
                let t = top_off + col;
                let b = bottom_off + col;
                top_dst[t] = clamp(
                    (top_dst[t] * 23 + bottom[b] * 22 + 16) >> 5,
                    grain_min,
                    grain_max,
                );
            }
        } else if height == 2 {
            for col in 0..w {
                let t0 = top_off + col;
                let b0 = bottom_off + col;
                top_dst[t0] = clamp(
                    (27 * top_dst[t0] + 17 * bottom[b0] + 16) >> 5,
                    grain_min,
                    grain_max,
                );
                let t1 = t0 + top_stride;
                let b1 = b0 + bottom_stride;
                top_dst[t1] = clamp(
                    (17 * top_dst[t1] + 27 * bottom[b1] + 16) >> 5,
                    grain_min,
                    grain_max,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn add_noise_to_block<T: GrainSample>(
        params: &aom_film_grain_t,
        scaling_lut: &aom_grain_scaling_lut_t,
        luma: &mut [T],
        luma_off: usize,
        cb: &mut [T],
        cr: &mut [T],
        chroma_off: usize,
        luma_stride: usize,
        chroma_stride: usize,
        luma_grain: &[i32],
        luma_grain_off: usize,
        cb_grain: &[i32],
        cb_grain_off: usize,
        cr_grain: &[i32],
        cr_grain_off: usize,
        luma_grain_stride: usize,
        chroma_grain_stride: usize,
        half_luma_height: i32,
        half_luma_width: i32,
        bit_depth: i32,
        chroma_subsamp_y: i32,
        chroma_subsamp_x: i32,
        mc_identity: bool,
    ) {
        if half_luma_height <= 0 || half_luma_width <= 0 {
            return;
        }
        let bd_shift = bit_depth - 8;
        let max_pixel = (256 << bd_shift) - 1;
        let (cb_mult, cb_luma_mult, cb_offset, cr_mult, cr_luma_mult, cr_offset) =
            if params.chroma_scaling_from_luma != 0 {
                (0, 64, 0, 0, 64, 0)
            } else {
                (
                    params.cb_mult - 128,
                    params.cb_luma_mult - 128,
                    (params.cb_offset << bd_shift) - (1 << bit_depth),
                    params.cr_mult - 128,
                    params.cr_luma_mult - 128,
                    (params.cr_offset << bd_shift) - (1 << bit_depth),
                )
            };
        let rounding_offset = 1 << (params.scaling_shift - 1);
        let apply_y = params.num_y_points > 0;
        let apply_cb =
            (params.num_cb_points > 0 || params.chroma_scaling_from_luma != 0) && !cb.is_empty();
        let apply_cr =
            (params.num_cr_points > 0 || params.chroma_scaling_from_luma != 0) && !cr.is_empty();

        let (min_luma, max_luma, min_chroma, max_chroma) = if params.clip_to_restricted_range != 0 {
            let min_l = MIN_LUMA_LEGAL_RANGE << bd_shift;
            let max_l = MAX_LUMA_LEGAL_RANGE << bd_shift;
            if mc_identity {
                (min_l, max_l, min_l, max_l)
            } else {
                (
                    min_l,
                    max_l,
                    MIN_CHROMA_LEGAL_RANGE << bd_shift,
                    MAX_CHROMA_LEGAL_RANGE << bd_shift,
                )
            }
        } else {
            (0, max_pixel, 0, max_pixel)
        };

        if apply_cb || apply_cr {
            let ch_h = (half_luma_height << (1 - chroma_subsamp_y)) as usize;
            let ch_w = (half_luma_width << (1 - chroma_subsamp_x)) as usize;
            for i in 0..ch_h {
                let luma_row = luma_off + (i << chroma_subsamp_y) * luma_stride;
                let chroma_row = chroma_off + i * chroma_stride;
                let cb_g_row = cb_grain_off + i * chroma_grain_stride;
                let cr_g_row = cr_grain_off + i * chroma_grain_stride;
                for j in 0..ch_w {
                    let average_luma = if chroma_subsamp_x != 0 {
                        let lx = luma_row + (j << chroma_subsamp_x);
                        (luma[lx].to_i32() + luma[lx + 1].to_i32() + 1) >> 1
                    } else {
                        luma[luma_row + j].to_i32()
                    };
                    if apply_cb {
                        let orig = cb[chroma_row + j].to_i32();
                        let scaled_idx = clamp(
                            ((average_luma * cb_luma_mult + cb_mult * orig) >> 6) + cb_offset,
                            0,
                            max_pixel,
                        );
                        let noise = (scale_lut(&scaling_lut.cb, scaled_idx, bit_depth)
                            * cb_grain[cb_g_row + j]
                            + rounding_offset)
                            >> params.scaling_shift;
                        cb[chroma_row + j] =
                            T::from_i32(clamp(orig + noise, min_chroma, max_chroma));
                    }
                    if apply_cr {
                        let orig = cr[chroma_row + j].to_i32();
                        let scaled_idx = clamp(
                            ((average_luma * cr_luma_mult + cr_mult * orig) >> 6) + cr_offset,
                            0,
                            max_pixel,
                        );
                        let noise = (scale_lut(&scaling_lut.cr, scaled_idx, bit_depth)
                            * cr_grain[cr_g_row + j]
                            + rounding_offset)
                            >> params.scaling_shift;
                        cr[chroma_row + j] =
                            T::from_i32(clamp(orig + noise, min_chroma, max_chroma));
                    }
                }
            }
        }

        if apply_y {
            let y_h = (half_luma_height << 1) as usize;
            let y_w = (half_luma_width << 1) as usize;
            for i in 0..y_h {
                let luma_row = luma_off + i * luma_stride;
                let grain_row = luma_grain_off + i * luma_grain_stride;
                for j in 0..y_w {
                    let orig = luma[luma_row + j].to_i32();
                    let noise = (scale_lut(&scaling_lut.y, orig, bit_depth)
                        * luma_grain[grain_row + j]
                        + rounding_offset)
                        >> params.scaling_shift;
                    luma[luma_row + j] = T::from_i32(clamp(orig + noise, min_luma, max_luma));
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn add_film_grain_run<T: GrainSample>(
        params: &aom_film_grain_t,
        luma: &mut [T],
        cb: &mut [T],
        cr: &mut [T],
        height: i32,
        width: i32,
        luma_stride: i32,
        chroma_stride: i32,
        chroma_subsamp_y: i32,
        chroma_subsamp_x: i32,
        mc_identity: bool,
    ) -> i32 {
        let mut scaling_lut = aom_grain_scaling_lut_t {
            y: [0; 256],
            cb: [0; 256],
            cr: [0; 256],
        };
        let mut rng = aom_grain_rng_t {
            random_register: params.random_seed,
        };

        let left_pad: i32 = 3;
        let right_pad: i32 = 3;
        let top_pad: i32 = 3;
        let bottom_pad: i32 = 0;
        let ar_padding: i32 = 3;
        let chroma_subblock_size_y = LUMA_SUBBLOCK_SIZE_Y >> chroma_subsamp_y;
        let chroma_subblock_size_x = LUMA_SUBBLOCK_SIZE_X >> chroma_subsamp_x;
        let luma_block_size_y = top_pad + 2 * ar_padding + LUMA_SUBBLOCK_SIZE_Y * 2 + bottom_pad;
        let luma_block_size_x =
            left_pad + 2 * ar_padding + LUMA_SUBBLOCK_SIZE_X * 2 + 2 * ar_padding + right_pad;
        let chroma_block_size_y = top_pad
            + (2 >> chroma_subsamp_y) * ar_padding
            + chroma_subblock_size_y * 2
            + bottom_pad;
        let chroma_block_size_x = left_pad
            + (2 >> chroma_subsamp_x) * ar_padding
            + chroma_subblock_size_x * 2
            + (2 >> chroma_subsamp_x) * ar_padding
            + right_pad;
        let luma_grain_stride = luma_block_size_x;
        let chroma_grain_stride = chroma_block_size_x;
        let overlap = params.overlap_flag != 0;
        let bit_depth = params.bit_depth as i32;
        let grain_min = -(1 << (bit_depth - 1));
        let grain_max = (1 << (bit_depth - 1)) - 1;

        let Some((pred_pos_luma, pred_pos_chroma)) =
            build_pred_positions(params.ar_coeff_lag, params.num_y_points > 0)
        else {
            return AOM_CODEC_MEM_ERROR as i32;
        };
        let Some(mut y_line_buf) = try_alloc_zeroed::<i32>((luma_stride as usize) * 2) else {
            return AOM_CODEC_MEM_ERROR as i32;
        };
        let Some(mut cb_line_buf) =
            try_alloc_zeroed::<i32>((chroma_stride as usize) * ((2 >> chroma_subsamp_y) as usize))
        else {
            return AOM_CODEC_MEM_ERROR as i32;
        };
        let Some(mut cr_line_buf) =
            try_alloc_zeroed::<i32>((chroma_stride as usize) * ((2 >> chroma_subsamp_y) as usize))
        else {
            return AOM_CODEC_MEM_ERROR as i32;
        };
        let Some(mut y_col_buf) =
            try_alloc_zeroed::<i32>(((LUMA_SUBBLOCK_SIZE_Y + 2) * 2) as usize)
        else {
            return AOM_CODEC_MEM_ERROR as i32;
        };
        let chroma_col_len =
            ((chroma_subblock_size_y + (2 >> chroma_subsamp_y)) * (2 >> chroma_subsamp_x)) as usize;
        let Some(mut cb_col_buf) = try_alloc_zeroed::<i32>(chroma_col_len) else {
            return AOM_CODEC_MEM_ERROR as i32;
        };
        let Some(mut cr_col_buf) = try_alloc_zeroed::<i32>(chroma_col_len) else {
            return AOM_CODEC_MEM_ERROR as i32;
        };
        let Some(mut luma_grain_block) =
            try_alloc_zeroed::<i32>((luma_block_size_y * luma_block_size_x) as usize)
        else {
            return AOM_CODEC_MEM_ERROR as i32;
        };
        let Some(mut cb_grain_block) =
            try_alloc_zeroed::<i32>((chroma_block_size_y * chroma_block_size_x) as usize)
        else {
            return AOM_CODEC_MEM_ERROR as i32;
        };
        let Some(mut cr_grain_block) =
            try_alloc_zeroed::<i32>((chroma_block_size_y * chroma_block_size_x) as usize)
        else {
            return AOM_CODEC_MEM_ERROR as i32;
        };

        generate_luma_grain_block(
            params,
            &mut rng,
            &pred_pos_luma,
            &mut luma_grain_block,
            luma_block_size_y,
            luma_block_size_x,
            luma_grain_stride,
            left_pad,
            top_pad,
            right_pad,
            bottom_pad,
        );
        if !generate_chroma_grain_blocks(
            params,
            &mut rng,
            &pred_pos_chroma,
            &luma_grain_block,
            &mut cb_grain_block,
            &mut cr_grain_block,
            luma_grain_stride,
            chroma_block_size_y,
            chroma_block_size_x,
            chroma_grain_stride,
            left_pad,
            top_pad,
            right_pad,
            bottom_pad,
            chroma_subsamp_y,
            chroma_subsamp_x,
        ) {
            return -1;
        }

        init_scaling_function(
            &params.scaling_points_y,
            params.num_y_points,
            &mut scaling_lut.y,
        );
        if params.chroma_scaling_from_luma != 0 {
            scaling_lut.cb = scaling_lut.y;
            scaling_lut.cr = scaling_lut.y;
        } else {
            init_scaling_function(
                &params.scaling_points_cb,
                params.num_cb_points,
                &mut scaling_lut.cb,
            );
            init_scaling_function(
                &params.scaling_points_cr,
                params.num_cr_points,
                &mut scaling_lut.cr,
            );
        }

        let luma_stride_u = luma_stride as usize;
        let chroma_stride_u = chroma_stride as usize;
        let luma_grain_stride_u = luma_grain_stride as usize;
        let chroma_grain_stride_u = chroma_grain_stride as usize;
        let ch_col_stride = (2 >> chroma_subsamp_x) as usize;
        let ch_h_overlap = 2 >> chroma_subsamp_y;
        let ch_w_overlap = 2 >> chroma_subsamp_x;

        let mut y: i32 = 0;
        while y < height / 2 {
            init_random_generator(&mut rng, y * 2, params.random_seed);
            let mut x: i32 = 0;
            while x < width / 2 {
                let rand_val = get_random_number(&mut rng, 8);
                let offset_x = (rand_val >> 4) & 15;
                let offset_y = rand_val & 15;
                let luma_offset_y = left_pad + 2 * ar_padding + (offset_y << 1);
                let luma_offset_x = top_pad + 2 * ar_padding + (offset_x << 1);
                let chroma_offset_y = top_pad
                    + (2 >> chroma_subsamp_y) * ar_padding
                    + offset_y * (2 >> chroma_subsamp_y);
                let chroma_offset_x = left_pad
                    + (2 >> chroma_subsamp_x) * ar_padding
                    + offset_x * (2 >> chroma_subsamp_x);
                let luma_g_base = (luma_offset_y * luma_grain_stride + luma_offset_x) as usize;
                let chroma_g_base =
                    (chroma_offset_y * chroma_grain_stride + chroma_offset_x) as usize;

                if overlap && x != 0 {
                    let y_h = (LUMA_SUBBLOCK_SIZE_Y + 2).min(height - (y << 1));
                    let ch_h = (chroma_subblock_size_y + ch_h_overlap)
                        .min((height - (y << 1)) >> chroma_subsamp_y);
                    ver_boundary_overlap_in_place(
                        &mut y_col_buf,
                        2,
                        &luma_grain_block,
                        luma_g_base,
                        luma_grain_stride_u,
                        2,
                        y_h,
                        grain_min,
                        grain_max,
                    );
                    ver_boundary_overlap_in_place(
                        &mut cb_col_buf,
                        ch_col_stride,
                        &cb_grain_block,
                        chroma_g_base,
                        chroma_grain_stride_u,
                        ch_w_overlap,
                        ch_h,
                        grain_min,
                        grain_max,
                    );
                    ver_boundary_overlap_in_place(
                        &mut cr_col_buf,
                        ch_col_stride,
                        &cr_grain_block,
                        chroma_g_base,
                        chroma_grain_stride_u,
                        ch_w_overlap,
                        ch_h,
                        grain_min,
                        grain_max,
                    );
                    let i = i32::from(y != 0);
                    let luma_off = (((y + i) << 1) * luma_stride + (x << 1)) as usize;
                    let chroma_off = (((y + i) << (1 - chroma_subsamp_y)) * chroma_stride
                        + (x << (1 - chroma_subsamp_x)))
                        as usize;
                    let ch_col_off = (i * (2 - chroma_subsamp_y) * (2 - chroma_subsamp_x)) as usize;
                    add_noise_to_block(
                        params,
                        &scaling_lut,
                        luma,
                        luma_off,
                        cb,
                        cr,
                        chroma_off,
                        luma_stride_u,
                        chroma_stride_u,
                        &y_col_buf,
                        (i * 4) as usize,
                        &cb_col_buf,
                        ch_col_off,
                        &cr_col_buf,
                        ch_col_off,
                        2,
                        (2 - chroma_subsamp_x) as usize,
                        (LUMA_SUBBLOCK_SIZE_Y >> 1).min(height / 2 - y) - i,
                        1,
                        bit_depth,
                        chroma_subsamp_y,
                        chroma_subsamp_x,
                        mc_identity,
                    );
                }

                if overlap && y != 0 {
                    if x != 0 {
                        hor_boundary_overlap_in_place(
                            &mut y_line_buf,
                            (x << 1) as usize,
                            luma_stride_u,
                            &y_col_buf,
                            0,
                            2,
                            2,
                            2,
                            grain_min,
                            grain_max,
                        );
                        let ch_line_off = (x * ch_w_overlap) as usize;
                        hor_boundary_overlap_in_place(
                            &mut cb_line_buf,
                            ch_line_off,
                            chroma_stride_u,
                            &cb_col_buf,
                            0,
                            ch_col_stride,
                            ch_w_overlap,
                            ch_h_overlap,
                            grain_min,
                            grain_max,
                        );
                        hor_boundary_overlap_in_place(
                            &mut cr_line_buf,
                            ch_line_off,
                            chroma_stride_u,
                            &cr_col_buf,
                            0,
                            ch_col_stride,
                            ch_w_overlap,
                            ch_h_overlap,
                            grain_min,
                            grain_max,
                        );
                    }
                    let x_start_half = if x != 0 { x + 1 } else { 0 };
                    let x_skip = i32::from(x != 0);
                    let y_line_off = (x_start_half << 1) as usize;
                    let y_w =
                        (LUMA_SUBBLOCK_SIZE_X - (x_skip << 1)).min(width - (x_start_half << 1));
                    hor_boundary_overlap_in_place(
                        &mut y_line_buf,
                        y_line_off,
                        luma_stride_u,
                        &luma_grain_block,
                        luma_g_base + if x != 0 { 2 } else { 0 },
                        luma_grain_stride_u,
                        y_w,
                        2,
                        grain_min,
                        grain_max,
                    );
                    let ch_line_off = (x_start_half << (1 - chroma_subsamp_x)) as usize;
                    let ch_g_skip = (x_skip << (1 - chroma_subsamp_x)) as usize;
                    let ch_w = (chroma_subblock_size_x - (x_skip << (1 - chroma_subsamp_x)))
                        .min((width - (x_start_half << 1)) >> chroma_subsamp_x);
                    hor_boundary_overlap_in_place(
                        &mut cb_line_buf,
                        ch_line_off,
                        chroma_stride_u,
                        &cb_grain_block,
                        chroma_g_base + ch_g_skip,
                        chroma_grain_stride_u,
                        ch_w,
                        ch_h_overlap,
                        grain_min,
                        grain_max,
                    );
                    hor_boundary_overlap_in_place(
                        &mut cr_line_buf,
                        ch_line_off,
                        chroma_stride_u,
                        &cr_grain_block,
                        chroma_g_base + ch_g_skip,
                        chroma_grain_stride_u,
                        ch_w,
                        ch_h_overlap,
                        grain_min,
                        grain_max,
                    );
                    let luma_off = ((y << 1) * luma_stride + (x << 1)) as usize;
                    let chroma_off = ((y << (1 - chroma_subsamp_y)) * chroma_stride
                        + (x << (1 - chroma_subsamp_x)))
                        as usize;
                    add_noise_to_block(
                        params,
                        &scaling_lut,
                        luma,
                        luma_off,
                        cb,
                        cr,
                        chroma_off,
                        luma_stride_u,
                        chroma_stride_u,
                        &y_line_buf,
                        (x << 1) as usize,
                        &cb_line_buf,
                        (x << (1 - chroma_subsamp_x)) as usize,
                        &cr_line_buf,
                        (x << (1 - chroma_subsamp_x)) as usize,
                        luma_stride_u,
                        chroma_stride_u,
                        1,
                        (LUMA_SUBBLOCK_SIZE_X >> 1).min(width / 2 - x),
                        bit_depth,
                        chroma_subsamp_y,
                        chroma_subsamp_x,
                        mc_identity,
                    );
                }

                let i = i32::from(overlap && y != 0);
                let j = i32::from(overlap && x != 0);
                let luma_off = (((y + i) << 1) * luma_stride + ((x + j) << 1)) as usize;
                let chroma_off = (((y + i) << (1 - chroma_subsamp_y)) * chroma_stride
                    + ((x + j) << (1 - chroma_subsamp_x)))
                    as usize;
                let luma_g_off = ((luma_offset_y + (i << 1)) * luma_grain_stride
                    + luma_offset_x
                    + (j << 1)) as usize;
                let chroma_g_off = ((chroma_offset_y + (i << (1 - chroma_subsamp_y)))
                    * chroma_grain_stride
                    + chroma_offset_x
                    + (j << (1 - chroma_subsamp_x))) as usize;
                add_noise_to_block(
                    params,
                    &scaling_lut,
                    luma,
                    luma_off,
                    cb,
                    cr,
                    chroma_off,
                    luma_stride_u,
                    chroma_stride_u,
                    &luma_grain_block,
                    luma_g_off,
                    &cb_grain_block,
                    chroma_g_off,
                    &cr_grain_block,
                    chroma_g_off,
                    luma_grain_stride_u,
                    chroma_grain_stride_u,
                    (LUMA_SUBBLOCK_SIZE_Y >> 1).min(height / 2 - y) - i,
                    (LUMA_SUBBLOCK_SIZE_X >> 1).min(width / 2 - x) - j,
                    bit_depth,
                    chroma_subsamp_y,
                    chroma_subsamp_x,
                    mc_identity,
                );

                if overlap {
                    if x != 0 {
                        copy_area(
                            &y_col_buf,
                            (LUMA_SUBBLOCK_SIZE_Y << 1) as usize,
                            2,
                            &mut y_line_buf,
                            (x << 1) as usize,
                            luma_stride_u,
                            2,
                            2,
                        );
                        let ch_col_bot =
                            (chroma_subblock_size_y << (1 - chroma_subsamp_x)) as usize;
                        let ch_line_off = (x << (1 - chroma_subsamp_x)) as usize;
                        copy_area(
                            &cb_col_buf,
                            ch_col_bot,
                            ch_col_stride,
                            &mut cb_line_buf,
                            ch_line_off,
                            chroma_stride_u,
                            ch_w_overlap,
                            ch_h_overlap,
                        );
                        copy_area(
                            &cr_col_buf,
                            ch_col_bot,
                            ch_col_stride,
                            &mut cr_line_buf,
                            ch_line_off,
                            chroma_stride_u,
                            ch_w_overlap,
                            ch_h_overlap,
                        );
                    }
                    let x_start_half = if x != 0 { x + 1 } else { 0 };
                    let y_skip = if x != 0 { 2 } else { 0 };
                    let ch_skip = if x != 0 { ch_w_overlap } else { 0 };
                    let luma_bot_src = ((luma_offset_y + LUMA_SUBBLOCK_SIZE_Y) * luma_grain_stride
                        + luma_offset_x
                        + y_skip) as usize;
                    copy_area(
                        &luma_grain_block,
                        luma_bot_src,
                        luma_grain_stride_u,
                        &mut y_line_buf,
                        (x_start_half << 1) as usize,
                        luma_stride_u,
                        LUMA_SUBBLOCK_SIZE_X.min(width - (x << 1)) - y_skip,
                        2,
                    );
                    let chroma_bot_src = ((chroma_offset_y + chroma_subblock_size_y)
                        * chroma_grain_stride
                        + chroma_offset_x
                        + ch_skip) as usize;
                    let ch_line_off = (x_start_half << (1 - chroma_subsamp_x)) as usize;
                    let ch_copy_w = chroma_subblock_size_x
                        .min((width - (x << 1)) >> chroma_subsamp_x)
                        - ch_skip;
                    copy_area(
                        &cb_grain_block,
                        chroma_bot_src,
                        chroma_grain_stride_u,
                        &mut cb_line_buf,
                        ch_line_off,
                        chroma_stride_u,
                        ch_copy_w,
                        ch_h_overlap,
                    );
                    copy_area(
                        &cr_grain_block,
                        chroma_bot_src,
                        chroma_grain_stride_u,
                        &mut cr_line_buf,
                        ch_line_off,
                        chroma_stride_u,
                        ch_copy_w,
                        ch_h_overlap,
                    );
                    let y_h = (LUMA_SUBBLOCK_SIZE_Y + 2).min(height - (y << 1));
                    let ch_h = (chroma_subblock_size_y + ch_h_overlap)
                        .min((height - (y << 1)) >> chroma_subsamp_y);
                    copy_area(
                        &luma_grain_block,
                        luma_g_base + LUMA_SUBBLOCK_SIZE_X as usize,
                        luma_grain_stride_u,
                        &mut y_col_buf,
                        0,
                        2,
                        2,
                        y_h,
                    );
                    copy_area(
                        &cb_grain_block,
                        chroma_g_base + chroma_subblock_size_x as usize,
                        chroma_grain_stride_u,
                        &mut cb_col_buf,
                        0,
                        ch_col_stride,
                        ch_w_overlap,
                        ch_h,
                    );
                    copy_area(
                        &cr_grain_block,
                        chroma_g_base + chroma_subblock_size_x as usize,
                        chroma_grain_stride_u,
                        &mut cr_col_buf,
                        0,
                        ch_col_stride,
                        ch_w_overlap,
                        ch_h,
                    );
                }
                x += LUMA_SUBBLOCK_SIZE_X >> 1;
            }
            y += LUMA_SUBBLOCK_SIZE_Y >> 1;
        }
        0
    }

    enum GrainPlanes {
        LowBd {
            luma: Vec<u8>,
            cb: Vec<u8>,
            cr: Vec<u8>,
        },
        HighBd {
            luma: Vec<u16>,
            cb: Vec<u16>,
            cr: Vec<u16>,
        },
    }

    pub(super) struct GrainJob {
        spec: FormatSpec,
        d_w: usize,
        d_h: usize,
        width: usize,
        height: usize,
        ch_w: usize,
        ch_h: usize,
        mc_identity: bool,
        monochrome: bool,
        planes: GrainPlanes,
    }

    impl GrainJob {
        pub(super) fn prepare(
            params: &aom_film_grain_t,
            src: &aom_image_t,
            dst: &mut aom_image_t,
        ) -> Result<Self, i32> {
            let Some(spec) = parse_image_format(src.fmt as u32) else {
                eprint!("Film grain error: input format is not supported!");
                return Err(-1);
            };
            crate::platform::c_assert!(
                params.bit_depth == src.bit_depth,
                c"params->bit_depth == src->bit_depth",
                c"upstream/aom/av1/decoder/grain_synthesis.c",
                1433,
                c"av1_add_film_grain"
            );

            dst.fmt = src.fmt;
            dst.bit_depth = src.bit_depth;
            dst.r_w = src.r_w;
            dst.r_h = src.r_h;
            dst.d_w = src.d_w;
            dst.d_h = src.d_h;
            dst.cp = src.cp;
            dst.tc = src.tc;
            dst.mc = src.mc;
            dst.monochrome = src.monochrome;
            dst.csp = src.csp;
            dst.range = src.range;
            dst.x_chroma_shift = src.x_chroma_shift;
            dst.y_chroma_shift = src.y_chroma_shift;
            dst.temporal_id = src.temporal_id;
            dst.spatial_id = src.spatial_id;

            let d_w = src.d_w as usize;
            let d_h = src.d_h as usize;
            let width = if d_w % 2 != 0 { d_w + 1 } else { d_w };
            let height = if d_h % 2 != 0 { d_h + 1 } else { d_h };
            let ch_w = width >> spec.chroma_subsamp_x;
            let ch_h = height >> spec.chroma_subsamp_y;
            let mc_identity = src.mc as u32 == AOM_CICP_MC_IDENTITY as u32;
            let monochrome = src.monochrome != 0;

            let planes = if spec.use_high_bit_depth {
                let Some(luma) = try_alloc_zeroed::<u16>(width * height) else {
                    return Err(AOM_CODEC_MEM_ERROR as i32);
                };
                let (cb, cr) = if monochrome {
                    (Vec::new(), Vec::new())
                } else {
                    let Some(u) = try_alloc_zeroed::<u16>(ch_w * ch_h) else {
                        return Err(AOM_CODEC_MEM_ERROR as i32);
                    };
                    let Some(v) = try_alloc_zeroed::<u16>(ch_w * ch_h) else {
                        return Err(AOM_CODEC_MEM_ERROR as i32);
                    };
                    (u, v)
                };
                GrainPlanes::HighBd { luma, cb, cr }
            } else {
                let Some(luma) = try_alloc_zeroed::<u8>(width * height) else {
                    return Err(AOM_CODEC_MEM_ERROR as i32);
                };
                let (cb, cr) = if monochrome {
                    (Vec::new(), Vec::new())
                } else {
                    let Some(u) = try_alloc_zeroed::<u8>(ch_w * ch_h) else {
                        return Err(AOM_CODEC_MEM_ERROR as i32);
                    };
                    let Some(v) = try_alloc_zeroed::<u8>(ch_w * ch_h) else {
                        return Err(AOM_CODEC_MEM_ERROR as i32);
                    };
                    (u, v)
                };
                GrainPlanes::LowBd { luma, cb, cr }
            };

            Ok(Self {
                spec,
                d_w,
                d_h,
                width,
                height,
                ch_w,
                ch_h,
                mc_identity,
                monochrome,
                planes,
            })
        }

        #[inline]
        pub(super) fn plane_count(&self) -> usize {
            if self.monochrome {
                1
            } else {
                3
            }
        }

        #[inline]
        pub(super) fn src_plane_dims(&self, plane: usize) -> (usize, usize) {
            let elem_bytes = if self.spec.use_high_bit_depth { 2 } else { 1 };
            if plane == 0 {
                (self.d_h, self.d_w * elem_bytes)
            } else {
                (self.ch_h, self.ch_w * elem_bytes)
            }
        }

        #[inline]
        pub(super) fn dst_plane_dims(&self, plane: usize) -> (usize, usize) {
            let elem_bytes = if self.spec.use_high_bit_depth { 2 } else { 1 };
            if plane == 0 {
                (self.height, self.width * elem_bytes)
            } else {
                (self.ch_h, self.ch_w * elem_bytes)
            }
        }

        pub(super) fn copy_row_in(&mut self, plane: usize, row: usize, src_row: &[u8]) {
            match &mut self.planes {
                GrainPlanes::LowBd { luma, cb, cr } => {
                    let (buf, stride, len) = match plane {
                        0 => (luma.as_mut_slice(), self.width, self.d_w),
                        1 => (cb.as_mut_slice(), self.ch_w, self.ch_w),
                        _ => (cr.as_mut_slice(), self.ch_w, self.ch_w),
                    };
                    let start = row * stride;
                    buf[start..start + len].copy_from_slice(&src_row[..len]);
                }
                GrainPlanes::HighBd { luma, cb, cr } => {
                    let (buf, stride, len) = match plane {
                        0 => (luma.as_mut_slice(), self.width, self.d_w),
                        1 => (cb.as_mut_slice(), self.ch_w, self.ch_w),
                        _ => (cr.as_mut_slice(), self.ch_w, self.ch_w),
                    };
                    let start = row * stride;
                    for (dst, bytes) in buf[start..start + len]
                        .iter_mut()
                        .zip(src_row.chunks_exact(2))
                    {
                        *dst = u16::from_ne_bytes([bytes[0], bytes[1]]);
                    }
                }
            }
        }

        pub(super) fn run(&mut self, params: &aom_film_grain_t) -> i32 {
            match &mut self.planes {
                GrainPlanes::LowBd { luma, cb, cr } => {
                    extend_even_plane(luma, self.width, self.d_w, self.d_h);
                    add_film_grain_run(
                        params,
                        luma,
                        cb,
                        cr,
                        self.height as i32,
                        self.width as i32,
                        self.width as i32,
                        self.ch_w as i32,
                        self.spec.chroma_subsamp_y,
                        self.spec.chroma_subsamp_x,
                        self.mc_identity,
                    )
                }
                GrainPlanes::HighBd { luma, cb, cr } => {
                    extend_even_plane(luma, self.width, self.d_w, self.d_h);
                    add_film_grain_run(
                        params,
                        luma,
                        cb,
                        cr,
                        self.height as i32,
                        self.width as i32,
                        self.width as i32,
                        self.ch_w as i32,
                        self.spec.chroma_subsamp_y,
                        self.spec.chroma_subsamp_x,
                        self.mc_identity,
                    )
                }
            }
        }

        pub(super) fn copy_row_out(
            &self,
            plane: usize,
            row: usize,
            dst_row: &mut [::core::mem::MaybeUninit<u8>],
        ) {
            match &self.planes {
                GrainPlanes::LowBd { luma, cb, cr } => {
                    let (buf, stride) = match plane {
                        0 => (luma.as_slice(), self.width),
                        1 => (cb.as_slice(), self.ch_w),
                        _ => (cr.as_slice(), self.ch_w),
                    };
                    let start = row * stride;
                    for (dst, &src) in dst_row.iter_mut().zip(&buf[start..start + stride]) {
                        dst.write(src);
                    }
                }
                GrainPlanes::HighBd { luma, cb, cr } => {
                    let (buf, stride) = match plane {
                        0 => (luma.as_slice(), self.width),
                        1 => (cb.as_slice(), self.ch_w),
                        _ => (cr.as_slice(), self.ch_w),
                    };
                    let start = row * stride;
                    for (&src, chunk) in buf[start..start + stride]
                        .iter()
                        .zip(dst_row.chunks_exact_mut(2))
                    {
                        let b = src.to_ne_bytes();
                        chunk[0].write(b[0]);
                        chunk[1].write(b[1]);
                    }
                }
            }
        }

        pub(super) fn run_planes(
            &mut self,
            params: &aom_film_grain_t,
            mut read_row: impl FnMut(usize, usize, usize, &mut dyn FnMut(&[u8])),
            mut write_row: impl FnMut(
                usize,
                usize,
                usize,
                &mut dyn FnMut(&mut [::core::mem::MaybeUninit<u8>]),
            ),
        ) -> i32 {
            for p in 0..self.plane_count() {
                let (rows, rb) = self.src_plane_dims(p);
                if rb > 0 {
                    for r in 0..rows {
                        read_row(p, r, rb, &mut |row| self.copy_row_in(p, r, row));
                    }
                }
            }
            let ret = self.run(params);
            if ret == 0 {
                for p in 0..self.plane_count() {
                    let (rows, rb) = self.dst_plane_dims(p);
                    if rb > 0 {
                        for r in 0..rows {
                            write_row(p, r, rb, &mut |row| self.copy_row_out(p, r, row));
                        }
                    }
                }
            }
            ret
        }
    }
}

// SAFETY: caller guarantees `params`, `src`, and `dst` are valid pointers;
// `src` planes cover `d_w x d_h` initialized luma samples (and subsampled
// chroma samples when `monochrome == 0`) at `src->stride`; and `dst` planes
// have writable storage for even-rounded `width x height` luma samples (and
// subsampled chroma samples when `monochrome == 0`) at `dst->stride`.
pub unsafe extern "C-unwind" fn av1_add_film_grain(
    params: *const aom_film_grain_t,
    src: *const aom_image_t,
    dst: *mut aom_image_t,
) -> i32 {
    let (pr, sr, dr) = (&*params, &*src, &mut *dst);
    let mut job = match core::GrainJob::prepare(pr, sr, dr) {
        Ok(job) => job,
        Err(code) => return code,
    };
    job.run_planes(
        pr,
        |p, r, rb, cb| {
            cb(::core::slice::from_raw_parts(
                sr.planes[p].offset(r as isize * sr.stride[p] as isize),
                rb,
            ))
        },
        |p, r, rb, cb| {
            cb(::core::slice::from_raw_parts_mut(
                dr.planes[p]
                    .offset(r as isize * dr.stride[p] as isize)
                    .cast(),
                rb,
            ))
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::mem::MaybeUninit;

    fn sample_grain_params(bit_depth: u32, ar_lag: i32, overlap: i32) -> aom_film_grain_t {
        let mut params: aom_film_grain_t = unsafe { ::core::mem::zeroed() };
        params.apply_grain = 1;
        params.update_parameters = 1;
        params.scaling_points_y[0] = [0, 20];
        params.scaling_points_y[1] = [128, 60];
        params.scaling_points_y[2] = [255, 30];
        params.num_y_points = 3;
        params.scaling_points_cb[0] = [16, 12];
        params.scaling_points_cb[1] = [240, 28];
        params.num_cb_points = 2;
        params.scaling_points_cr[0] = [16, 10];
        params.scaling_points_cr[1] = [240, 24];
        params.num_cr_points = 2;
        params.scaling_shift = 8;
        params.ar_coeff_lag = ar_lag;
        params.ar_coeff_shift = 7;
        for (i, coeff) in params.ar_coeffs_y.iter_mut().enumerate() {
            *coeff = if i % 2 == 0 { 8 } else { -4 };
        }
        for (i, coeff) in params.ar_coeffs_cb.iter_mut().enumerate() {
            *coeff = if i % 3 == 0 { 6 } else { -3 };
        }
        for (i, coeff) in params.ar_coeffs_cr.iter_mut().enumerate() {
            *coeff = if i % 3 == 1 { 5 } else { -2 };
        }
        params.grain_scale_shift = 0;
        params.random_seed = 7391;
        params.cb_mult = 128;
        params.cb_luma_mult = 192;
        params.cb_offset = 256;
        params.cr_mult = 128;
        params.cr_luma_mult = 192;
        params.cr_offset = 256;
        params.overlap_flag = overlap;
        params.clip_to_restricted_range = 1;
        params.bit_depth = bit_depth;
        params
    }

    #[test]
    fn scaling_lut_and_interpolation_for_8_10_12_bit() {
        let points = [[16, 20], [128, 84], [240, 40]];
        let mut lut = [0i32; 256];
        core::init_scaling_function(&points, 3, &mut lut);
        assert_eq!(lut[0], 20);
        assert_eq!(lut[16], 20);
        assert_eq!(lut[128], 84);
        assert_eq!(lut[240], 40);
        assert_eq!(lut[255], 40);
        // Midpoint between 16 (20) and 128 (84) is 72 -> 52.
        assert_eq!(lut[72], 52);

        // 8-bit direct lookup
        assert_eq!(core::scale_lut(&lut, 72, 8), 52);
        // 10-bit exact grid point and fractional interpolation
        assert_eq!(core::scale_lut(&lut, 72 << 2, 10), 52);
        assert_eq!(core::scale_lut(&lut, 255 << 2, 10), lut[255]);
        let interp_10 = core::scale_lut(&lut, (16 << 2) + 2, 10);
        assert!((lut[16]..=lut[17]).contains(&interp_10));
        // 12-bit boundary and interpolation
        assert_eq!(core::scale_lut(&lut, 255 << 4, 12), lut[255]);
        let interp_12 = core::scale_lut(&lut, (16 << 4) + 8, 12);
        assert!((lut[16]..=lut[17]).contains(&interp_12));
    }

    #[test]
    fn prng_sequence_is_deterministic_and_matches_av1_lfsr() {
        let mut rng = aom_grain_rng_t { random_register: 0 };
        core::init_random_generator(&mut rng, 0, 0x1234);
        let init_reg = rng.random_register;
        assert_eq!(init_reg, 0x1234 ^ (178 << 8) ^ 105);
        let first = core::get_random_number(&mut rng, 11);
        let second = core::get_random_number(&mut rng, 8);
        assert!((0..2048).contains(&first));
        assert!((0..256).contains(&second));

        let mut rng2 = aom_grain_rng_t { random_register: 0 };
        core::init_random_generator(&mut rng2, 0, 0x1234);
        assert_eq!(core::get_random_number(&mut rng2, 11), first);
        assert_eq!(core::get_random_number(&mut rng2, 8), second);
    }

    #[test]
    fn film_grain_8bit_odd_dimensions_and_overlap_miri_clean() {
        // Exercises odd dimensions (33x35 -> 34x36), overlap blending across
        // 32x32 subblock boundaries, and uninitialized dst padding.
        let params = sample_grain_params(8, 3, 1);
        let d_w = 33usize;
        let d_h = 35usize;
        let w_even = 34usize;
        let h_even = 36usize;
        let y_stride = 48usize;
        let c_stride = 24usize;

        let mut src_y = vec![0u8; h_even * y_stride];
        let mut src_u = vec![128u8; (h_even / 2) * c_stride];
        let mut src_v = vec![128u8; (h_even / 2) * c_stride];
        for r in 0..d_h {
            for c in 0..d_w {
                src_y[r * y_stride + c] = (32 + ((r * 5 + c * 3) % 180)) as u8;
            }
        }
        for r in 0..(h_even / 2) {
            for c in 0..(w_even / 2) {
                src_u[r * c_stride + c] = (96 + ((r + c) % 64)) as u8;
                src_v[r * c_stride + c] = (140 - ((r + c) % 48)) as u8;
            }
        }

        // Leave destination planes completely uninitialized to prove the shim
        // never forms references over uninitialized memory.
        let mut dst_y: Vec<MaybeUninit<u8>> = vec![MaybeUninit::uninit(); h_even * y_stride];
        let mut dst_u: Vec<MaybeUninit<u8>> = vec![MaybeUninit::uninit(); (h_even / 2) * c_stride];
        let mut dst_v: Vec<MaybeUninit<u8>> = vec![MaybeUninit::uninit(); (h_even / 2) * c_stride];

        let mut src_img: aom_image_t = unsafe { ::core::mem::zeroed() };
        src_img.fmt = AOM_IMG_FMT_I420;
        src_img.bit_depth = 8;
        src_img.d_w = d_w as u32;
        src_img.d_h = d_h as u32;
        src_img.r_w = d_w as u32;
        src_img.r_h = d_h as u32;
        src_img.planes[0] = src_y.as_mut_ptr();
        src_img.planes[1] = src_u.as_mut_ptr();
        src_img.planes[2] = src_v.as_mut_ptr();
        src_img.stride[0] = y_stride as i32;
        src_img.stride[1] = c_stride as i32;
        src_img.stride[2] = c_stride as i32;

        let mut dst_img: aom_image_t = unsafe { ::core::mem::zeroed() };
        dst_img.planes[0] = dst_y.as_mut_ptr().cast::<u8>();
        dst_img.planes[1] = dst_u.as_mut_ptr().cast::<u8>();
        dst_img.planes[2] = dst_v.as_mut_ptr().cast::<u8>();
        dst_img.stride[0] = y_stride as i32;
        dst_img.stride[1] = c_stride as i32;
        dst_img.stride[2] = c_stride as i32;

        let ret = unsafe { av1_add_film_grain(&params, &src_img, &mut dst_img) };
        assert_eq!(ret, 0);

        let mut changed_y = 0usize;
        for r in 0..h_even {
            for c in 0..w_even {
                let v = unsafe { dst_y[r * y_stride + c].assume_init() };
                assert!(
                    (16..=235).contains(&v),
                    "restricted-range Y out of bounds: {v}"
                );
                if r < d_h && c < d_w && v != src_y[r * y_stride + c] {
                    changed_y += 1;
                }
            }
        }
        assert!(changed_y > 0, "expected film grain to perturb luma samples");
        for r in 0..(h_even / 2) {
            for c in 0..(w_even / 2) {
                let u = unsafe { dst_u[r * c_stride + c].assume_init() };
                let v = unsafe { dst_v[r * c_stride + c].assume_init() };
                assert!((16..=240).contains(&u));
                assert!((16..=240).contains(&v));
            }
        }
    }

    #[test]
    fn film_grain_10bit_and_12bit_with_ar_lag_and_chroma_from_luma() {
        for &(bit_depth, fmt, ss_x, ss_y, mc_id) in &[
            (10u32, AOM_IMG_FMT_I42016, 1usize, 1usize, false),
            (12u32, AOM_IMG_FMT_I44416, 0usize, 0usize, true),
            (10u32, AOM_IMG_FMT_I42216, 1usize, 0usize, false),
        ] {
            let mut params = sample_grain_params(bit_depth, 2, 1);
            params.chroma_scaling_from_luma = 1;
            let w = 36usize;
            let h = 36usize;
            let cw = w >> ss_x;
            let ch = h >> ss_y;
            let shift = bit_depth - 8;

            let mut src_y = vec![(120u16) << shift; w * h];
            let mut src_u = vec![(128u16) << shift; cw * ch];
            let mut src_v = vec![(128u16) << shift; cw * ch];
            let mut dst_y = vec![0u16; w * h];
            let mut dst_u = vec![0u16; cw * ch];
            let mut dst_v = vec![0u16; cw * ch];

            let mut src_img: aom_image_t = unsafe { ::core::mem::zeroed() };
            src_img.fmt = fmt;
            src_img.bit_depth = bit_depth;
            src_img.d_w = w as u32;
            src_img.d_h = h as u32;
            src_img.mc = if mc_id {
                AOM_CICP_MC_IDENTITY
            } else {
                AOM_CICP_MC_BT_709
            };
            src_img.planes[0] = src_y.as_mut_ptr().cast::<u8>();
            src_img.planes[1] = src_u.as_mut_ptr().cast::<u8>();
            src_img.planes[2] = src_v.as_mut_ptr().cast::<u8>();
            src_img.stride[0] = (w * 2) as i32;
            src_img.stride[1] = (cw * 2) as i32;
            src_img.stride[2] = (cw * 2) as i32;

            let mut dst_img: aom_image_t = unsafe { ::core::mem::zeroed() };
            dst_img.planes[0] = dst_y.as_mut_ptr().cast::<u8>();
            dst_img.planes[1] = dst_u.as_mut_ptr().cast::<u8>();
            dst_img.planes[2] = dst_v.as_mut_ptr().cast::<u8>();
            dst_img.stride[0] = (w * 2) as i32;
            dst_img.stride[1] = (cw * 2) as i32;
            dst_img.stride[2] = (cw * 2) as i32;

            let ret = unsafe { av1_add_film_grain(&params, &src_img, &mut dst_img) };
            assert_eq!(ret, 0);
            let min_l = 16u16 << shift;
            let max_l = 235u16 << shift;
            let max_c = if mc_id { max_l } else { 240u16 << shift };
            assert!(dst_y.iter().all(|&p| (min_l..=max_l).contains(&p)));
            assert!(dst_u.iter().all(|&p| (min_l..=max_c).contains(&p)));
            assert!(dst_v.iter().all(|&p| (min_l..=max_c).contains(&p)));
            assert!(dst_y.iter().any(|&p| p != src_y[0]));
        }
    }

    #[test]
    fn film_grain_monochrome_and_unsupported_format() {
        let mut params = sample_grain_params(8, 0, 0);
        params.num_cb_points = 0;
        params.num_cr_points = 0;
        params.chroma_scaling_from_luma = 0;
        params.clip_to_restricted_range = 0;

        let mut src_y = vec![100u8; 16 * 16];
        let mut dst_y = vec![0u8; 16 * 16];
        let mut src_img: aom_image_t = unsafe { ::core::mem::zeroed() };
        src_img.fmt = AOM_IMG_FMT_I420;
        src_img.bit_depth = 8;
        src_img.monochrome = 1;
        src_img.d_w = 16;
        src_img.d_h = 16;
        src_img.planes[0] = src_y.as_mut_ptr();
        src_img.stride[0] = 16;
        let mut dst_img: aom_image_t = unsafe { ::core::mem::zeroed() };
        dst_img.planes[0] = dst_y.as_mut_ptr();
        dst_img.stride[0] = 16;

        assert_eq!(
            unsafe { av1_add_film_grain(&params, &src_img, &mut dst_img) },
            0
        );
        assert!(dst_y.iter().any(|&p| p != 100));

        // Unsupported image format returns -1 cleanly.
        src_img.fmt = AOM_IMG_FMT_NONE;
        assert_eq!(
            unsafe { av1_add_film_grain(&params, &src_img, &mut dst_img) },
            -1
        );
    }
}
