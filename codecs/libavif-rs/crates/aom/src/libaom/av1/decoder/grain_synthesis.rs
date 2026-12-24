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
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_malloc};
use crate::types::*;
use libc::{fprintf, memcpy, memset};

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
#[inline]
extern "C-unwind" fn clamp(value: i32, low: i32, high: i32) -> i32 {
    return if value < low {
        low
    } else if value > high {
        high
    } else {
        value
    };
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
static gauss_bits: i32 = 11;
static luma_subblock_size_y: i32 = 32;
static luma_subblock_size_x: i32 = 32;
static min_luma_legal_range: i32 = 16;
static max_luma_legal_range: i32 = 235;
static min_chroma_legal_range: i32 = 16;
static max_chroma_legal_range: i32 = 240;
unsafe extern "C-unwind" fn dealloc_arrays(
    params: *const aom_film_grain_t,
    pred_pos_luma: *mut *mut *mut i32,
    pred_pos_chroma: *mut *mut *mut i32,
    luma_grain_block: *mut *mut i32,
    cb_grain_block: *mut *mut i32,
    cr_grain_block: *mut *mut i32,
    y_line_buf: *mut *mut i32,
    cb_line_buf: *mut *mut i32,
    cr_line_buf: *mut *mut i32,
    y_col_buf: *mut *mut i32,
    cb_col_buf: *mut *mut i32,
    cr_col_buf: *mut *mut i32,
) {
    let num_pos_luma: i32 = 2 * (*params).ar_coeff_lag * ((*params).ar_coeff_lag + 1);
    let mut num_pos_chroma: i32 = num_pos_luma;
    if (*params).num_y_points > 0 {
        num_pos_chroma += 1;
    }
    if !(*pred_pos_luma).is_null() {
        let mut row: i32 = 0;
        while row < num_pos_luma {
            aom_free(*(*pred_pos_luma).offset(row as isize) as *mut core::ffi::c_void);
            row += 1;
        }
        aom_free(*pred_pos_luma as *mut core::ffi::c_void);
        *pred_pos_luma = 0 as *mut *mut i32;
    }
    if !(*pred_pos_chroma).is_null() {
        let mut row_0: i32 = 0;
        while row_0 < num_pos_chroma {
            aom_free(*(*pred_pos_chroma).offset(row_0 as isize) as *mut core::ffi::c_void);
            row_0 += 1;
        }
        aom_free(*pred_pos_chroma as *mut core::ffi::c_void);
        *pred_pos_chroma = 0 as *mut *mut i32;
    }
    aom_free(*y_line_buf as *mut core::ffi::c_void);
    *y_line_buf = 0 as *mut i32;
    aom_free(*cb_line_buf as *mut core::ffi::c_void);
    *cb_line_buf = 0 as *mut i32;
    aom_free(*cr_line_buf as *mut core::ffi::c_void);
    *cr_line_buf = 0 as *mut i32;
    aom_free(*y_col_buf as *mut core::ffi::c_void);
    *y_col_buf = 0 as *mut i32;
    aom_free(*cb_col_buf as *mut core::ffi::c_void);
    *cb_col_buf = 0 as *mut i32;
    aom_free(*cr_col_buf as *mut core::ffi::c_void);
    *cr_col_buf = 0 as *mut i32;
    aom_free(*luma_grain_block as *mut core::ffi::c_void);
    *luma_grain_block = 0 as *mut i32;
    aom_free(*cb_grain_block as *mut core::ffi::c_void);
    *cb_grain_block = 0 as *mut i32;
    aom_free(*cr_grain_block as *mut core::ffi::c_void);
    *cr_grain_block = 0 as *mut i32;
}
unsafe extern "C-unwind" fn init_arrays(
    params: *const aom_film_grain_t,
    luma_stride: i32,
    chroma_stride: i32,
    pred_pos_luma_p: *mut *mut *mut i32,
    pred_pos_chroma_p: *mut *mut *mut i32,
    luma_grain_block: *mut *mut i32,
    cb_grain_block: *mut *mut i32,
    cr_grain_block: *mut *mut i32,
    y_line_buf: *mut *mut i32,
    cb_line_buf: *mut *mut i32,
    cr_line_buf: *mut *mut i32,
    y_col_buf: *mut *mut i32,
    cb_col_buf: *mut *mut i32,
    cr_col_buf: *mut *mut i32,
    luma_grain_samples: i32,
    chroma_grain_samples: i32,
    chroma_subsamp_y: i32,
    chroma_subsamp_x: i32,
) -> bool {
    *pred_pos_luma_p = 0 as *mut *mut i32;
    *pred_pos_chroma_p = 0 as *mut *mut i32;
    *luma_grain_block = 0 as *mut i32;
    *cb_grain_block = 0 as *mut i32;
    *cr_grain_block = 0 as *mut i32;
    *y_line_buf = 0 as *mut i32;
    *cb_line_buf = 0 as *mut i32;
    *cr_line_buf = 0 as *mut i32;
    *y_col_buf = 0 as *mut i32;
    *cb_col_buf = 0 as *mut i32;
    *cr_col_buf = 0 as *mut i32;
    let chroma_subblock_size_y: i32 = luma_subblock_size_y >> chroma_subsamp_y;
    let num_pos_luma: i32 = 2 * (*params).ar_coeff_lag * ((*params).ar_coeff_lag + 1);
    let mut num_pos_chroma: i32 = num_pos_luma;
    if (*params).num_y_points > 0 {
        num_pos_chroma += 1;
    }
    let mut pred_pos_luma: *mut *mut i32 = 0 as *mut *mut i32;
    let mut pred_pos_chroma: *mut *mut i32 = 0 as *mut *mut i32;
    pred_pos_luma = aom_calloc(
        num_pos_luma as usize,
        ::core::mem::size_of::<*mut i32>() as usize,
    ) as *mut *mut i32;
    if pred_pos_luma.is_null() {
        return 0 != 0;
    }
    let mut row: i32 = 0;
    while row < num_pos_luma {
        let fresh0 = &raw mut *pred_pos_luma.offset(row as isize);
        *fresh0 = aom_malloc((::core::mem::size_of::<i32>() as usize).wrapping_mul(3 as usize))
            as *mut i32;
        if (*pred_pos_luma.offset(row as isize)).is_null() {
            dealloc_arrays(
                params,
                pred_pos_luma_p,
                pred_pos_chroma_p,
                luma_grain_block,
                cb_grain_block,
                cr_grain_block,
                y_line_buf,
                cb_line_buf,
                cr_line_buf,
                y_col_buf,
                cb_col_buf,
                cr_col_buf,
            );
            return 0 != 0;
        }
        row += 1;
    }
    pred_pos_chroma = aom_calloc(
        num_pos_chroma as usize,
        ::core::mem::size_of::<*mut i32>() as usize,
    ) as *mut *mut i32;
    if pred_pos_chroma.is_null() {
        dealloc_arrays(
            params,
            pred_pos_luma_p,
            pred_pos_chroma_p,
            luma_grain_block,
            cb_grain_block,
            cr_grain_block,
            y_line_buf,
            cb_line_buf,
            cr_line_buf,
            y_col_buf,
            cb_col_buf,
            cr_col_buf,
        );
        return 0 != 0;
    }
    let mut row_0: i32 = 0;
    while row_0 < num_pos_chroma {
        let fresh1 = &raw mut *pred_pos_chroma.offset(row_0 as isize);
        *fresh1 = aom_malloc((::core::mem::size_of::<i32>() as usize).wrapping_mul(3 as usize))
            as *mut i32;
        if (*pred_pos_chroma.offset(row_0 as isize)).is_null() {
            dealloc_arrays(
                params,
                pred_pos_luma_p,
                pred_pos_chroma_p,
                luma_grain_block,
                cb_grain_block,
                cr_grain_block,
                y_line_buf,
                cb_line_buf,
                cr_line_buf,
                y_col_buf,
                cb_col_buf,
                cr_col_buf,
            );
            return 0 != 0;
        }
        row_0 += 1;
    }
    let mut pos_ar_index: i32 = 0;
    let mut row_1: i32 = -(*params).ar_coeff_lag;
    while row_1 < 0 {
        let mut col: i32 = -(*params).ar_coeff_lag;
        while col < (*params).ar_coeff_lag + 1 {
            *(*pred_pos_luma.offset(pos_ar_index as isize)).offset(0) = row_1;
            *(*pred_pos_luma.offset(pos_ar_index as isize)).offset(1) = col;
            *(*pred_pos_luma.offset(pos_ar_index as isize)).offset(2) = 0;
            *(*pred_pos_chroma.offset(pos_ar_index as isize)).offset(0) = row_1;
            *(*pred_pos_chroma.offset(pos_ar_index as isize)).offset(1) = col;
            *(*pred_pos_chroma.offset(pos_ar_index as isize)).offset(2) = 0;
            pos_ar_index += 1;
            col += 1;
        }
        row_1 += 1;
    }
    let mut col_0: i32 = -(*params).ar_coeff_lag;
    while col_0 < 0 {
        *(*pred_pos_luma.offset(pos_ar_index as isize)).offset(0) = 0;
        *(*pred_pos_luma.offset(pos_ar_index as isize)).offset(1) = col_0;
        *(*pred_pos_luma.offset(pos_ar_index as isize)).offset(2) = 0;
        *(*pred_pos_chroma.offset(pos_ar_index as isize)).offset(0) = 0;
        *(*pred_pos_chroma.offset(pos_ar_index as isize)).offset(1) = col_0;
        *(*pred_pos_chroma.offset(pos_ar_index as isize)).offset(2) = 0;
        pos_ar_index += 1;
        col_0 += 1;
    }
    if (*params).num_y_points > 0 {
        *(*pred_pos_chroma.offset(pos_ar_index as isize)).offset(0) = 0;
        *(*pred_pos_chroma.offset(pos_ar_index as isize)).offset(1) = 0;
        *(*pred_pos_chroma.offset(pos_ar_index as isize)).offset(2) = 1;
    }
    *pred_pos_luma_p = pred_pos_luma;
    *pred_pos_chroma_p = pred_pos_chroma;
    *y_line_buf = aom_malloc(
        (::core::mem::size_of::<i32>() as usize)
            .wrapping_mul(luma_stride as usize)
            .wrapping_mul(2 as usize),
    ) as *mut i32;
    *cb_line_buf = aom_malloc(
        (::core::mem::size_of::<i32>() as usize)
            .wrapping_mul(chroma_stride as usize)
            .wrapping_mul((2 >> chroma_subsamp_y) as usize),
    ) as *mut i32;
    *cr_line_buf = aom_malloc(
        (::core::mem::size_of::<i32>() as usize)
            .wrapping_mul(chroma_stride as usize)
            .wrapping_mul((2 >> chroma_subsamp_y) as usize),
    ) as *mut i32;
    *y_col_buf = aom_malloc(
        (::core::mem::size_of::<i32>() as usize)
            .wrapping_mul((luma_subblock_size_y + 2) as usize)
            .wrapping_mul(2 as usize),
    ) as *mut i32;
    *cb_col_buf = aom_malloc(
        (::core::mem::size_of::<i32>() as usize)
            .wrapping_mul((chroma_subblock_size_y + (2 >> chroma_subsamp_y)) as usize)
            .wrapping_mul((2 >> chroma_subsamp_x) as usize),
    ) as *mut i32;
    *cr_col_buf = aom_malloc(
        (::core::mem::size_of::<i32>() as usize)
            .wrapping_mul((chroma_subblock_size_y + (2 >> chroma_subsamp_y)) as usize)
            .wrapping_mul((2 >> chroma_subsamp_x) as usize),
    ) as *mut i32;
    *luma_grain_block = aom_malloc(
        (::core::mem::size_of::<i32>() as usize).wrapping_mul(luma_grain_samples as usize),
    ) as *mut i32;
    *cb_grain_block = aom_malloc(
        (::core::mem::size_of::<i32>() as usize).wrapping_mul(chroma_grain_samples as usize),
    ) as *mut i32;
    *cr_grain_block = aom_malloc(
        (::core::mem::size_of::<i32>() as usize).wrapping_mul(chroma_grain_samples as usize),
    ) as *mut i32;
    if !(!(*pred_pos_luma_p).is_null()
        && !(*pred_pos_chroma_p).is_null()
        && !(*y_line_buf).is_null()
        && !(*cb_line_buf).is_null()
        && !(*cr_line_buf).is_null()
        && !(*y_col_buf).is_null()
        && !(*cb_col_buf).is_null()
        && !(*cr_col_buf).is_null()
        && !(*luma_grain_block).is_null()
        && !(*cb_grain_block).is_null()
        && !(*cr_grain_block).is_null())
    {
        dealloc_arrays(
            params,
            pred_pos_luma_p,
            pred_pos_chroma_p,
            luma_grain_block,
            cb_grain_block,
            cr_grain_block,
            y_line_buf,
            cb_line_buf,
            cr_line_buf,
            y_col_buf,
            cb_col_buf,
            cr_col_buf,
        );
        return 0 != 0;
    }
    return 1 != 0;
}
#[inline]
unsafe extern "C-unwind" fn get_random_number(rng: *mut aom_grain_rng_t, bits: i32) -> i32 {
    let mut bit: u16 = 0;
    bit = (((*rng).random_register as i32 >> 0
        ^ (*rng).random_register as i32 >> 1
        ^ (*rng).random_register as i32 >> 3
        ^ (*rng).random_register as i32 >> 12)
        & 1) as u16;
    (*rng).random_register = ((*rng).random_register as i32 >> 1 | (bit as i32) << 15) as u16;
    return (*rng).random_register as i32 >> 16 - bits & (1 << bits) - 1;
}
unsafe extern "C-unwind" fn init_random_generator(
    rng: *mut aom_grain_rng_t,
    luma_line: i32,
    seed: u16,
) {
    let msb: u16 = (seed as i32 >> 8 & 255) as u16;
    let lsb: u16 = (seed as i32 & 255) as u16;
    (*rng).random_register = (((msb as i32) << 8) + lsb as i32) as u16;
    let luma_num: i32 = luma_line >> 5;
    (*rng).random_register =
        ((*rng).random_register as i32 ^ (luma_num * 37 + 178 & 255) << 8) as u16;
    (*rng).random_register = ((*rng).random_register as i32 ^ luma_num * 173 + 105 & 255) as u16;
}
unsafe extern "C-unwind" fn generate_luma_grain_block(
    params: *const aom_film_grain_t,
    rng: *mut aom_grain_rng_t,
    pred_pos_luma: *mut *mut i32,
    luma_grain_block: *mut i32,
    luma_block_size_y: i32,
    luma_block_size_x: i32,
    luma_grain_stride: i32,
    left_pad: i32,
    top_pad: i32,
    right_pad: i32,
    bottom_pad: i32,
) {
    if (*params).num_y_points == 0 {
        memset(
            luma_grain_block as *mut core::ffi::c_void,
            0,
            (::core::mem::size_of::<i32>() as usize)
                .wrapping_mul(luma_block_size_y as usize)
                .wrapping_mul(luma_grain_stride as usize),
        );
        return;
    }
    let bit_depth: i32 = (*params).bit_depth as i32;
    let gauss_sec_shift: i32 = 12 - bit_depth + (*params).grain_scale_shift;
    let num_pos_luma: i32 = 2 * (*params).ar_coeff_lag * ((*params).ar_coeff_lag + 1);
    let rounding_offset: i32 = 1 << (*params).ar_coeff_shift - 1;
    let grain_min: i32 = -(1 << bit_depth - 1);
    let grain_max: i32 = (1 << bit_depth - 1) - 1;
    let mut i: i32 = 0;
    while i < luma_block_size_y {
        let mut j: i32 = 0;
        while j < luma_block_size_x {
            *luma_grain_block.offset((i * luma_grain_stride + j) as isize) = gaussian_sequence
                [get_random_number(rng, gauss_bits) as usize]
                + (1 << gauss_sec_shift >> 1)
                >> gauss_sec_shift;
            j += 1;
        }
        i += 1;
    }
    let mut i_0: i32 = top_pad;
    while i_0 < luma_block_size_y - bottom_pad {
        let mut j_0: i32 = left_pad;
        while j_0 < luma_block_size_x - right_pad {
            let mut wsum: i32 = 0;
            let mut pos: i32 = 0;
            while pos < num_pos_luma {
                wsum = wsum
                    + (*params).ar_coeffs_y[pos as usize]
                        * *luma_grain_block.offset(
                            ((i_0 + *(*pred_pos_luma.offset(pos as isize)).offset(0))
                                * luma_grain_stride
                                + j_0
                                + *(*pred_pos_luma.offset(pos as isize)).offset(1))
                                as isize,
                        );
                pos += 1;
            }
            *luma_grain_block.offset((i_0 * luma_grain_stride + j_0) as isize) = clamp(
                *luma_grain_block.offset((i_0 * luma_grain_stride + j_0) as isize)
                    + (wsum + rounding_offset >> (*params).ar_coeff_shift),
                grain_min,
                grain_max,
            );
            j_0 += 1;
        }
        i_0 += 1;
    }
}
unsafe extern "C-unwind" fn generate_chroma_grain_blocks(
    params: *const aom_film_grain_t,
    rng: *mut aom_grain_rng_t,
    pred_pos_chroma: *mut *mut i32,
    luma_grain_block: *mut i32,
    cb_grain_block: *mut i32,
    cr_grain_block: *mut i32,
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
    let bit_depth: i32 = (*params).bit_depth as i32;
    let gauss_sec_shift: i32 = 12 - bit_depth + (*params).grain_scale_shift;
    let mut num_pos_chroma: i32 = 2 * (*params).ar_coeff_lag * ((*params).ar_coeff_lag + 1);
    if (*params).num_y_points > 0 {
        num_pos_chroma += 1;
    }
    let rounding_offset: i32 = 1 << (*params).ar_coeff_shift - 1;
    let chroma_grain_block_size: i32 = chroma_block_size_y * chroma_grain_stride;
    let grain_min: i32 = -(1 << bit_depth - 1);
    let grain_max: i32 = (1 << bit_depth - 1) - 1;
    if (*params).num_cb_points != 0 || (*params).chroma_scaling_from_luma != 0 {
        init_random_generator(rng, 7 << 5, (*params).random_seed);
        let mut i: i32 = 0;
        while i < chroma_block_size_y {
            let mut j: i32 = 0;
            while j < chroma_block_size_x {
                *cb_grain_block.offset((i * chroma_grain_stride + j) as isize) = gaussian_sequence
                    [get_random_number(rng, gauss_bits) as usize]
                    + (1 << gauss_sec_shift >> 1)
                    >> gauss_sec_shift;
                j += 1;
            }
            i += 1;
        }
    } else {
        memset(
            cb_grain_block as *mut core::ffi::c_void,
            0,
            (::core::mem::size_of::<i32>() as usize).wrapping_mul(chroma_grain_block_size as usize),
        );
    }
    if (*params).num_cr_points != 0 || (*params).chroma_scaling_from_luma != 0 {
        init_random_generator(rng, 11 << 5, (*params).random_seed);
        let mut i_0: i32 = 0;
        while i_0 < chroma_block_size_y {
            let mut j_0: i32 = 0;
            while j_0 < chroma_block_size_x {
                *cr_grain_block.offset((i_0 * chroma_grain_stride + j_0) as isize) =
                    gaussian_sequence[get_random_number(rng, gauss_bits) as usize]
                        + (1 << gauss_sec_shift >> 1)
                        >> gauss_sec_shift;
                j_0 += 1;
            }
            i_0 += 1;
        }
    } else {
        memset(
            cr_grain_block as *mut core::ffi::c_void,
            0,
            (::core::mem::size_of::<i32>() as usize).wrapping_mul(chroma_grain_block_size as usize),
        );
    }
    let mut i_1: i32 = top_pad;
    while i_1 < chroma_block_size_y - bottom_pad {
        let mut j_1: i32 = left_pad;
        while j_1 < chroma_block_size_x - right_pad {
            let mut wsum_cb: i32 = 0;
            let mut wsum_cr: i32 = 0;
            let mut pos: i32 = 0;
            while pos < num_pos_chroma {
                if *(*pred_pos_chroma.offset(pos as isize)).offset(2) == 0 {
                    wsum_cb = wsum_cb
                        + (*params).ar_coeffs_cb[pos as usize]
                            * *cb_grain_block.offset(
                                ((i_1 + *(*pred_pos_chroma.offset(pos as isize)).offset(0))
                                    * chroma_grain_stride
                                    + j_1
                                    + *(*pred_pos_chroma.offset(pos as isize)).offset(1))
                                    as isize,
                            );
                    wsum_cr = wsum_cr
                        + (*params).ar_coeffs_cr[pos as usize]
                            * *cr_grain_block.offset(
                                ((i_1 + *(*pred_pos_chroma.offset(pos as isize)).offset(0))
                                    * chroma_grain_stride
                                    + j_1
                                    + *(*pred_pos_chroma.offset(pos as isize)).offset(1))
                                    as isize,
                            );
                } else if *(*pred_pos_chroma.offset(pos as isize)).offset(2) == 1 {
                    let mut av_luma: i32 = 0;
                    let luma_coord_y: i32 = (i_1 - top_pad << chroma_subsamp_y) + top_pad;
                    let luma_coord_x: i32 = (j_1 - left_pad << chroma_subsamp_x) + left_pad;
                    let mut k: i32 = luma_coord_y;
                    while k < luma_coord_y + chroma_subsamp_y + 1 {
                        let mut l: i32 = luma_coord_x;
                        while l < luma_coord_x + chroma_subsamp_x + 1 {
                            av_luma +=
                                *luma_grain_block.offset((k * luma_grain_stride + l) as isize);
                            l += 1;
                        }
                        k += 1;
                    }
                    av_luma = av_luma + (1 << chroma_subsamp_y + chroma_subsamp_x >> 1)
                        >> chroma_subsamp_y + chroma_subsamp_x;
                    wsum_cb = wsum_cb + (*params).ar_coeffs_cb[pos as usize] * av_luma;
                    wsum_cr = wsum_cr + (*params).ar_coeffs_cr[pos as usize] * av_luma;
                } else {
                    fprintf(
                        crate::platform::ferrisma_stderr(),
                        b"Grain synthesis: prediction between two chroma components is not supported!\0"
                            as *const u8 as *const core::ffi::c_char,
                    );
                    return 0 != 0;
                }
                pos += 1;
            }
            if (*params).num_cb_points != 0 || (*params).chroma_scaling_from_luma != 0 {
                *cb_grain_block.offset((i_1 * chroma_grain_stride + j_1) as isize) = clamp(
                    *cb_grain_block.offset((i_1 * chroma_grain_stride + j_1) as isize)
                        + (wsum_cb + rounding_offset >> (*params).ar_coeff_shift),
                    grain_min,
                    grain_max,
                );
            }
            if (*params).num_cr_points != 0 || (*params).chroma_scaling_from_luma != 0 {
                *cr_grain_block.offset((i_1 * chroma_grain_stride + j_1) as isize) = clamp(
                    *cr_grain_block.offset((i_1 * chroma_grain_stride + j_1) as isize)
                        + (wsum_cr + rounding_offset >> (*params).ar_coeff_shift),
                    grain_min,
                    grain_max,
                );
            }
            j_1 += 1;
        }
        i_1 += 1;
    }
    return 1 != 0;
}
unsafe extern "C-unwind" fn init_scaling_function(
    scaling_points: *const [i32; 2],
    num_points: i32,
    scaling_lut: *mut i32,
) {
    if num_points == 0 {
        return;
    }
    let mut i: i32 = 0;
    while i < (*scaling_points.offset(0))[0] {
        *scaling_lut.offset(i as isize) = (*scaling_points.offset(0))[1];
        i += 1;
    }
    let mut point: i32 = 0;
    while point < num_points - 1 {
        let delta_y: i32 = (*scaling_points.offset((point + 1) as isize))[1]
            - (*scaling_points.offset(point as isize))[1];
        let delta_x: i32 = (*scaling_points.offset((point + 1) as isize))[0]
            - (*scaling_points.offset(point as isize))[0];
        let delta: i64 = (delta_y * ((65536 + (delta_x >> 1)) / delta_x)) as i64;
        let mut x: i32 = 0;
        while x < delta_x {
            *scaling_lut.offset(((*scaling_points.offset(point as isize))[0] + x) as isize) =
                (*scaling_points.offset(point as isize))[1]
                    + (x as i64 * delta + 32768 as i64 >> 16) as i32;
            x += 1;
        }
        point += 1;
    }
    let mut i_0: i32 = (*scaling_points.offset((num_points - 1) as isize))[0];
    while i_0 < 256 {
        *scaling_lut.offset(i_0 as isize) = (*scaling_points.offset((num_points - 1) as isize))[1];
        i_0 += 1;
    }
}
unsafe extern "C-unwind" fn scale_LUT(scaling_lut: *const i32, index: i32, bit_depth: i32) -> i32 {
    let x: i32 = index >> bit_depth - 8;
    if bit_depth - 8 == 0 || x == 255 {
        return *scaling_lut.offset(x as isize);
    } else {
        return *scaling_lut.offset(x as isize)
            + ((*scaling_lut.offset((x + 1) as isize) - *scaling_lut.offset(x as isize))
                * (index & (1 << bit_depth - 8) - 1)
                + (1 << bit_depth - 9)
                >> bit_depth - 8);
    };
}
unsafe extern "C-unwind" fn add_noise_to_block(
    params: *const aom_film_grain_t,
    scaling_lut: *const aom_grain_scaling_lut_t,
    luma: *mut u8,
    cb: *mut u8,
    cr: *mut u8,
    luma_stride: i32,
    chroma_stride: i32,
    luma_grain: *mut i32,
    cb_grain: *mut i32,
    cr_grain: *mut i32,
    luma_grain_stride: i32,
    chroma_grain_stride: i32,
    half_luma_height: i32,
    half_luma_width: i32,
    bit_depth: i32,
    chroma_subsamp_y: i32,
    chroma_subsamp_x: i32,
    mc_identity: i32,
) {
    let mut cb_mult: i32 = (*params).cb_mult - 128;
    let mut cb_luma_mult: i32 = (*params).cb_luma_mult - 128;
    let mut cb_offset: i32 = (*params).cb_offset - 256;
    let mut cr_mult: i32 = (*params).cr_mult - 128;
    let mut cr_luma_mult: i32 = (*params).cr_luma_mult - 128;
    let mut cr_offset: i32 = (*params).cr_offset - 256;
    let rounding_offset: i32 = 1 << (*params).scaling_shift - 1;
    let apply_y: i32 = if (*params).num_y_points > 0 { 1 } else { 0 };
    let apply_cb: i32 = if (*params).num_cb_points > 0 || (*params).chroma_scaling_from_luma != 0 {
        1
    } else {
        0
    };
    let apply_cr: i32 = if (*params).num_cr_points > 0 || (*params).chroma_scaling_from_luma != 0 {
        1
    } else {
        0
    };
    if (*params).chroma_scaling_from_luma != 0 {
        cb_mult = 0;
        cb_luma_mult = 64;
        cb_offset = 0;
        cr_mult = 0;
        cr_luma_mult = 64;
        cr_offset = 0;
    }
    let mut min_luma: i32 = 0;
    let mut max_luma: i32 = 0;
    let mut min_chroma: i32 = 0;
    let mut max_chroma: i32 = 0;
    if (*params).clip_to_restricted_range != 0 {
        min_luma = min_luma_legal_range;
        max_luma = max_luma_legal_range;
        if mc_identity != 0 {
            min_chroma = min_luma_legal_range;
            max_chroma = max_luma_legal_range;
        } else {
            min_chroma = min_chroma_legal_range;
            max_chroma = max_chroma_legal_range;
        }
    } else {
        min_chroma = 0;
        min_luma = min_chroma;
        max_chroma = 255;
        max_luma = max_chroma;
    }
    let mut i: i32 = 0;
    while i < half_luma_height << 1 - chroma_subsamp_y {
        let mut j: i32 = 0;
        while j < half_luma_width << 1 - chroma_subsamp_x {
            let mut average_luma: i32 = 0;
            if chroma_subsamp_x != 0 {
                average_luma = *luma.offset(
                    ((i << chroma_subsamp_y) * luma_stride + (j << chroma_subsamp_x)) as isize,
                ) as i32
                    + *luma.offset(
                        ((i << chroma_subsamp_y) * luma_stride + (j << chroma_subsamp_x) + 1)
                            as isize,
                    ) as i32
                    + 1
                    >> 1;
            } else {
                average_luma =
                    *luma.offset(((i << chroma_subsamp_y) * luma_stride + j) as isize) as i32;
            }
            if apply_cb != 0 {
                *cb.offset((i * chroma_stride + j) as isize) = clamp(
                    *cb.offset((i * chroma_stride + j) as isize) as i32
                        + (scale_LUT(
                            ((*scaling_lut).cb).as_ptr(),
                            clamp(
                                (average_luma * cb_luma_mult
                                    + cb_mult
                                        * *cb.offset((i * chroma_stride + j) as isize) as i32
                                    >> 6)
                                    + cb_offset,
                                0,
                                (256 << bit_depth - 8) - 1,
                            ),
                            8,
                        ) * *cb_grain.offset((i * chroma_grain_stride + j) as isize)
                            + rounding_offset
                            >> (*params).scaling_shift),
                    min_chroma,
                    max_chroma,
                ) as u8;
            }
            if apply_cr != 0 {
                *cr.offset((i * chroma_stride + j) as isize) = clamp(
                    *cr.offset((i * chroma_stride + j) as isize) as i32
                        + (scale_LUT(
                            ((*scaling_lut).cr).as_ptr(),
                            clamp(
                                (average_luma * cr_luma_mult
                                    + cr_mult
                                        * *cr.offset((i * chroma_stride + j) as isize) as i32
                                    >> 6)
                                    + cr_offset,
                                0,
                                (256 << bit_depth - 8) - 1,
                            ),
                            8,
                        ) * *cr_grain.offset((i * chroma_grain_stride + j) as isize)
                            + rounding_offset
                            >> (*params).scaling_shift),
                    min_chroma,
                    max_chroma,
                ) as u8;
            }
            j += 1;
        }
        i += 1;
    }
    if apply_y != 0 {
        let mut i_0: i32 = 0;
        while i_0 < half_luma_height << 1 {
            let mut j_0: i32 = 0;
            while j_0 < half_luma_width << 1 {
                *luma.offset((i_0 * luma_stride + j_0) as isize) = clamp(
                    *luma.offset((i_0 * luma_stride + j_0) as isize) as i32
                        + (scale_LUT(
                            ((*scaling_lut).y).as_ptr(),
                            *luma.offset((i_0 * luma_stride + j_0) as isize) as i32,
                            8,
                        ) * *luma_grain.offset((i_0 * luma_grain_stride + j_0) as isize)
                            + rounding_offset
                            >> (*params).scaling_shift),
                    min_luma,
                    max_luma,
                ) as u8;
                j_0 += 1;
            }
            i_0 += 1;
        }
    }
}
unsafe extern "C-unwind" fn add_noise_to_block_hbd(
    params: *const aom_film_grain_t,
    scaling_lut: *const aom_grain_scaling_lut_t,
    luma: *mut u16,
    cb: *mut u16,
    cr: *mut u16,
    luma_stride: i32,
    chroma_stride: i32,
    luma_grain: *mut i32,
    cb_grain: *mut i32,
    cr_grain: *mut i32,
    luma_grain_stride: i32,
    chroma_grain_stride: i32,
    half_luma_height: i32,
    half_luma_width: i32,
    bit_depth: i32,
    chroma_subsamp_y: i32,
    chroma_subsamp_x: i32,
    mc_identity: i32,
) {
    let mut cb_mult: i32 = (*params).cb_mult - 128;
    let mut cb_luma_mult: i32 = (*params).cb_luma_mult - 128;
    let mut cb_offset: i32 = ((*params).cb_offset << bit_depth - 8) - (1 << bit_depth);
    let mut cr_mult: i32 = (*params).cr_mult - 128;
    let mut cr_luma_mult: i32 = (*params).cr_luma_mult - 128;
    let mut cr_offset: i32 = ((*params).cr_offset << bit_depth - 8) - (1 << bit_depth);
    let rounding_offset: i32 = 1 << (*params).scaling_shift - 1;
    let apply_y: i32 = if (*params).num_y_points > 0 { 1 } else { 0 };
    let apply_cb: i32 =
        if ((*params).num_cb_points > 0 || (*params).chroma_scaling_from_luma != 0) as i32 > 0 {
            1
        } else {
            0
        };
    let apply_cr: i32 =
        if ((*params).num_cr_points > 0 || (*params).chroma_scaling_from_luma != 0) as i32 > 0 {
            1
        } else {
            0
        };
    if (*params).chroma_scaling_from_luma != 0 {
        cb_mult = 0;
        cb_luma_mult = 64;
        cb_offset = 0;
        cr_mult = 0;
        cr_luma_mult = 64;
        cr_offset = 0;
    }
    let mut min_luma: i32 = 0;
    let mut max_luma: i32 = 0;
    let mut min_chroma: i32 = 0;
    let mut max_chroma: i32 = 0;
    if (*params).clip_to_restricted_range != 0 {
        min_luma = min_luma_legal_range << bit_depth - 8;
        max_luma = max_luma_legal_range << bit_depth - 8;
        if mc_identity != 0 {
            min_chroma = min_luma_legal_range << bit_depth - 8;
            max_chroma = max_luma_legal_range << bit_depth - 8;
        } else {
            min_chroma = min_chroma_legal_range << bit_depth - 8;
            max_chroma = max_chroma_legal_range << bit_depth - 8;
        }
    } else {
        min_chroma = 0;
        min_luma = min_chroma;
        max_chroma = (256 << bit_depth - 8) - 1;
        max_luma = max_chroma;
    }
    let mut i: i32 = 0;
    while i < half_luma_height << 1 - chroma_subsamp_y {
        let mut j: i32 = 0;
        while j < half_luma_width << 1 - chroma_subsamp_x {
            let mut average_luma: i32 = 0;
            if chroma_subsamp_x != 0 {
                average_luma = *luma.offset(
                    ((i << chroma_subsamp_y) * luma_stride + (j << chroma_subsamp_x)) as isize,
                ) as i32
                    + *luma.offset(
                        ((i << chroma_subsamp_y) * luma_stride + (j << chroma_subsamp_x) + 1)
                            as isize,
                    ) as i32
                    + 1
                    >> 1;
            } else {
                average_luma =
                    *luma.offset(((i << chroma_subsamp_y) * luma_stride + j) as isize) as i32;
            }
            if apply_cb != 0 {
                *cb.offset((i * chroma_stride + j) as isize) = clamp(
                    *cb.offset((i * chroma_stride + j) as isize) as i32
                        + (scale_LUT(
                            ((*scaling_lut).cb).as_ptr(),
                            clamp(
                                (average_luma * cb_luma_mult
                                    + cb_mult
                                        * *cb.offset((i * chroma_stride + j) as isize) as i32
                                    >> 6)
                                    + cb_offset,
                                0,
                                (256 << bit_depth - 8) - 1,
                            ),
                            bit_depth,
                        ) * *cb_grain.offset((i * chroma_grain_stride + j) as isize)
                            + rounding_offset
                            >> (*params).scaling_shift),
                    min_chroma,
                    max_chroma,
                ) as u16;
            }
            if apply_cr != 0 {
                *cr.offset((i * chroma_stride + j) as isize) = clamp(
                    *cr.offset((i * chroma_stride + j) as isize) as i32
                        + (scale_LUT(
                            ((*scaling_lut).cr).as_ptr(),
                            clamp(
                                (average_luma * cr_luma_mult
                                    + cr_mult
                                        * *cr.offset((i * chroma_stride + j) as isize) as i32
                                    >> 6)
                                    + cr_offset,
                                0,
                                (256 << bit_depth - 8) - 1,
                            ),
                            bit_depth,
                        ) * *cr_grain.offset((i * chroma_grain_stride + j) as isize)
                            + rounding_offset
                            >> (*params).scaling_shift),
                    min_chroma,
                    max_chroma,
                ) as u16;
            }
            j += 1;
        }
        i += 1;
    }
    if apply_y != 0 {
        let mut i_0: i32 = 0;
        while i_0 < half_luma_height << 1 {
            let mut j_0: i32 = 0;
            while j_0 < half_luma_width << 1 {
                *luma.offset((i_0 * luma_stride + j_0) as isize) = clamp(
                    *luma.offset((i_0 * luma_stride + j_0) as isize) as i32
                        + (scale_LUT(
                            ((*scaling_lut).y).as_ptr(),
                            *luma.offset((i_0 * luma_stride + j_0) as isize) as i32,
                            bit_depth,
                        ) * *luma_grain.offset((i_0 * luma_grain_stride + j_0) as isize)
                            + rounding_offset
                            >> (*params).scaling_shift),
                    min_luma,
                    max_luma,
                ) as u16;
                j_0 += 1;
            }
            i_0 += 1;
        }
    }
}
unsafe extern "C-unwind" fn copy_rect(
    mut src: *mut u8,
    src_stride: i32,
    mut dst: *mut u8,
    dst_stride: i32,
    width: i32,
    mut height: i32,
    use_high_bit_depth: i32,
) {
    let hbd_coeff: i32 = if use_high_bit_depth != 0 { 2 } else { 1 };
    while height != 0 {
        memcpy(
            dst as *mut core::ffi::c_void,
            src as *const core::ffi::c_void,
            (width as usize)
                .wrapping_mul(::core::mem::size_of::<u8>() as usize)
                .wrapping_mul(hbd_coeff as usize),
        );
        src = src.offset(src_stride as isize);
        dst = dst.offset(dst_stride as isize);
        height -= 1;
    }
}
unsafe extern "C-unwind" fn copy_area(
    mut src: *mut i32,
    src_stride: i32,
    mut dst: *mut i32,
    dst_stride: i32,
    width: i32,
    mut height: i32,
) {
    while height != 0 {
        memcpy(
            dst as *mut core::ffi::c_void,
            src as *const core::ffi::c_void,
            (width as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
        );
        src = src.offset(src_stride as isize);
        dst = dst.offset(dst_stride as isize);
        height -= 1;
    }
}
unsafe extern "C-unwind" fn extend_even(
    dst: *mut u8,
    dst_stride: i32,
    mut width: i32,
    height: i32,
    use_high_bit_depth: i32,
) {
    if width & 1 == 0 && height & 1 == 0 {
        return;
    }
    if use_high_bit_depth != 0 {
        let dst16: *mut u16 = dst as *mut u16;
        let dst16_stride: i32 = dst_stride / 2;
        if width & 1 != 0 {
            let mut i: i32 = 0;
            while i < height {
                *dst16.offset((i * dst16_stride + width) as isize) =
                    *dst16.offset((i * dst16_stride + width - 1) as isize);
                i += 1;
            }
        }
        width = width + 1 & !(1);
        if height & 1 != 0 {
            memcpy(
                &raw mut *dst16.offset((height * dst16_stride) as isize) as *mut u16
                    as *mut core::ffi::c_void,
                &raw mut *dst16.offset(((height - 1) * dst16_stride) as isize) as *mut u16
                    as *const core::ffi::c_void,
                (::core::mem::size_of::<u16>() as usize).wrapping_mul(width as usize),
            );
        }
    } else {
        if width & 1 != 0 {
            let mut i_0: i32 = 0;
            while i_0 < height {
                *dst.offset((i_0 * dst_stride + width) as isize) =
                    *dst.offset((i_0 * dst_stride + width - 1) as isize);
                i_0 += 1;
            }
        }
        width = width + 1 & !(1);
        if height & 1 != 0 {
            memcpy(
                &raw mut *dst.offset((height * dst_stride) as isize) as *mut u8
                    as *mut core::ffi::c_void,
                &raw mut *dst.offset(((height - 1) * dst_stride) as isize) as *mut u8
                    as *const core::ffi::c_void,
                (::core::mem::size_of::<u8>() as usize).wrapping_mul(width as usize),
            );
        }
    };
}
unsafe extern "C-unwind" fn ver_boundary_overlap(
    mut left_block: *mut i32,
    left_stride: i32,
    mut right_block: *mut i32,
    right_stride: i32,
    mut dst_block: *mut i32,
    dst_stride: i32,
    width: i32,
    mut height: i32,
    grain_min: i32,
    grain_max: i32,
) {
    if width == 1 {
        while height != 0 {
            *dst_block = clamp(
                *left_block * 23 + *right_block * 22 + 16 >> 5,
                grain_min,
                grain_max,
            );
            left_block = left_block.offset(left_stride as isize);
            right_block = right_block.offset(right_stride as isize);
            dst_block = dst_block.offset(dst_stride as isize);
            height -= 1;
        }
        return;
    } else if width == 2 {
        while height != 0 {
            *dst_block.offset(0) = clamp(
                27 * *left_block.offset(0) + 17 * *right_block.offset(0) + 16 >> 5,
                grain_min,
                grain_max,
            );
            *dst_block.offset(1) = clamp(
                17 * *left_block.offset(1) + 27 * *right_block.offset(1) + 16 >> 5,
                grain_min,
                grain_max,
            );
            left_block = left_block.offset(left_stride as isize);
            right_block = right_block.offset(right_stride as isize);
            dst_block = dst_block.offset(dst_stride as isize);
            height -= 1;
        }
        return;
    }
}
unsafe extern "C-unwind" fn hor_boundary_overlap(
    mut top_block: *mut i32,
    top_stride: i32,
    mut bottom_block: *mut i32,
    bottom_stride: i32,
    mut dst_block: *mut i32,
    dst_stride: i32,
    mut width: i32,
    height: i32,
    grain_min: i32,
    grain_max: i32,
) {
    if height == 1 {
        while width != 0 {
            *dst_block = clamp(
                *top_block * 23 + *bottom_block * 22 + 16 >> 5,
                grain_min,
                grain_max,
            );
            top_block = top_block.offset(1);
            bottom_block = bottom_block.offset(1);
            dst_block = dst_block.offset(1);
            width -= 1;
        }
        return;
    } else if height == 2 {
        while width != 0 {
            *dst_block.offset(0) = clamp(
                27 * *top_block.offset(0) + 17 * *bottom_block.offset(0) + 16 >> 5,
                grain_min,
                grain_max,
            );
            *dst_block.offset(dst_stride as isize) = clamp(
                17 * *top_block.offset(top_stride as isize)
                    + 27 * *bottom_block.offset(bottom_stride as isize)
                    + 16
                    >> 5,
                grain_min,
                grain_max,
            );
            top_block = top_block.offset(1);
            bottom_block = bottom_block.offset(1);
            dst_block = dst_block.offset(1);
            width -= 1;
        }
        return;
    }
}
unsafe extern "C-unwind" fn add_film_grain_run(
    params: *const aom_film_grain_t,
    luma: *mut u8,
    cb: *mut u8,
    cr: *mut u8,
    height: i32,
    width: i32,
    luma_stride: i32,
    chroma_stride: i32,
    use_high_bit_depth: i32,
    chroma_subsamp_y: i32,
    chroma_subsamp_x: i32,
    mc_identity: i32,
) -> i32 {
    let mut pred_pos_luma: *mut *mut i32 = 0 as *mut *mut i32;
    let mut pred_pos_chroma: *mut *mut i32 = 0 as *mut *mut i32;
    let mut luma_grain_block: *mut i32 = 0 as *mut i32;
    let mut cb_grain_block: *mut i32 = 0 as *mut i32;
    let mut cr_grain_block: *mut i32 = 0 as *mut i32;
    let mut y_line_buf: *mut i32 = 0 as *mut i32;
    let mut cb_line_buf: *mut i32 = 0 as *mut i32;
    let mut cr_line_buf: *mut i32 = 0 as *mut i32;
    let mut y_col_buf: *mut i32 = 0 as *mut i32;
    let mut cb_col_buf: *mut i32 = 0 as *mut i32;
    let mut cr_col_buf: *mut i32 = 0 as *mut i32;
    let mut scaling_lut: aom_grain_scaling_lut_t = aom_grain_scaling_lut_t {
        y: [0; 256],
        cb: [0; 256],
        cr: [0; 256],
    };
    memset(
        &raw mut scaling_lut as *mut aom_grain_scaling_lut_t as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<aom_grain_scaling_lut_t>() as usize,
    );
    let mut rng: aom_grain_rng_t = aom_grain_rng_t { random_register: 0 };
    rng.random_register = (*params).random_seed;
    let left_pad: i32 = 3;
    let right_pad: i32 = 3;
    let top_pad: i32 = 3;
    let bottom_pad: i32 = 0;
    let ar_padding: i32 = 3;
    let chroma_subblock_size_y: i32 = luma_subblock_size_y >> chroma_subsamp_y;
    let chroma_subblock_size_x: i32 = luma_subblock_size_x >> chroma_subsamp_x;
    let luma_block_size_y: i32 = top_pad + 2 * ar_padding + luma_subblock_size_y * 2 + bottom_pad;
    let luma_block_size_x: i32 =
        left_pad + 2 * ar_padding + luma_subblock_size_x * 2 + 2 * ar_padding + right_pad;
    let chroma_block_size_y: i32 =
        top_pad + (2 >> chroma_subsamp_y) * ar_padding + chroma_subblock_size_y * 2 + bottom_pad;
    let chroma_block_size_x: i32 = left_pad
        + (2 >> chroma_subsamp_x) * ar_padding
        + chroma_subblock_size_x * 2
        + (2 >> chroma_subsamp_x) * ar_padding
        + right_pad;
    let luma_grain_stride: i32 = luma_block_size_x;
    let chroma_grain_stride: i32 = chroma_block_size_x;
    let overlap: i32 = (*params).overlap_flag;
    let bit_depth: i32 = (*params).bit_depth as i32;
    let grain_min: i32 = -(1 << bit_depth - 1);
    let grain_max: i32 = (1 << bit_depth - 1) - 1;
    if !init_arrays(
        params,
        luma_stride,
        chroma_stride,
        &raw mut pred_pos_luma,
        &raw mut pred_pos_chroma,
        &raw mut luma_grain_block,
        &raw mut cb_grain_block,
        &raw mut cr_grain_block,
        &raw mut y_line_buf,
        &raw mut cb_line_buf,
        &raw mut cr_line_buf,
        &raw mut y_col_buf,
        &raw mut cb_col_buf,
        &raw mut cr_col_buf,
        luma_block_size_y * luma_block_size_x,
        chroma_block_size_y * chroma_block_size_x,
        chroma_subsamp_y,
        chroma_subsamp_x,
    ) {
        return -1;
    }
    generate_luma_grain_block(
        params,
        &raw mut rng,
        pred_pos_luma,
        luma_grain_block,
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
        &raw mut rng,
        pred_pos_chroma,
        luma_grain_block,
        cb_grain_block,
        cr_grain_block,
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
        ((*params).scaling_points_y).as_ptr() as *const [i32; 2],
        (*params).num_y_points,
        (scaling_lut.y).as_mut_ptr(),
    );
    if (*params).chroma_scaling_from_luma != 0 {
        memcpy(
            (scaling_lut.cb).as_mut_ptr() as *mut core::ffi::c_void,
            (scaling_lut.y).as_mut_ptr() as *const core::ffi::c_void,
            ::core::mem::size_of::<[i32; 256]>() as usize,
        );
        memcpy(
            (scaling_lut.cr).as_mut_ptr() as *mut core::ffi::c_void,
            (scaling_lut.y).as_mut_ptr() as *const core::ffi::c_void,
            ::core::mem::size_of::<[i32; 256]>() as usize,
        );
    } else {
        init_scaling_function(
            ((*params).scaling_points_cb).as_ptr() as *const [i32; 2],
            (*params).num_cb_points,
            (scaling_lut.cb).as_mut_ptr(),
        );
        init_scaling_function(
            ((*params).scaling_points_cr).as_ptr() as *const [i32; 2],
            (*params).num_cr_points,
            (scaling_lut.cr).as_mut_ptr(),
        );
    }
    let mut y: i32 = 0;
    while y < height / 2 {
        init_random_generator(&raw mut rng, y * 2, (*params).random_seed);
        let mut x: i32 = 0;
        while x < width / 2 {
            let mut offset_y: i32 = get_random_number(&raw mut rng, 8);
            let offset_x: i32 = offset_y >> 4 & 15;
            offset_y &= 15;
            let luma_offset_y: i32 = left_pad + 2 * ar_padding + (offset_y << 1);
            let luma_offset_x: i32 = top_pad + 2 * ar_padding + (offset_x << 1);
            let chroma_offset_y: i32 =
                top_pad + (2 >> chroma_subsamp_y) * ar_padding + offset_y * (2 >> chroma_subsamp_y);
            let chroma_offset_x: i32 = left_pad
                + (2 >> chroma_subsamp_x) * ar_padding
                + offset_x * (2 >> chroma_subsamp_x);
            if overlap != 0 && x != 0 {
                ver_boundary_overlap(
                    y_col_buf,
                    2,
                    luma_grain_block
                        .offset((luma_offset_y * luma_grain_stride) as isize)
                        .offset(luma_offset_x as isize),
                    luma_grain_stride,
                    y_col_buf,
                    2,
                    2,
                    if (luma_subblock_size_y + 2) < height - (y << 1) {
                        luma_subblock_size_y + 2
                    } else {
                        height - (y << 1)
                    },
                    grain_min,
                    grain_max,
                );
                ver_boundary_overlap(
                    cb_col_buf,
                    2 >> chroma_subsamp_x,
                    cb_grain_block
                        .offset((chroma_offset_y * chroma_grain_stride) as isize)
                        .offset(chroma_offset_x as isize),
                    chroma_grain_stride,
                    cb_col_buf,
                    2 >> chroma_subsamp_x,
                    2 >> chroma_subsamp_x,
                    if chroma_subblock_size_y + (2 >> chroma_subsamp_y)
                        < height - (y << 1) >> chroma_subsamp_y
                    {
                        chroma_subblock_size_y + (2 >> chroma_subsamp_y)
                    } else {
                        height - (y << 1) >> chroma_subsamp_y
                    },
                    grain_min,
                    grain_max,
                );
                ver_boundary_overlap(
                    cr_col_buf,
                    2 >> chroma_subsamp_x,
                    cr_grain_block
                        .offset((chroma_offset_y * chroma_grain_stride) as isize)
                        .offset(chroma_offset_x as isize),
                    chroma_grain_stride,
                    cr_col_buf,
                    2 >> chroma_subsamp_x,
                    2 >> chroma_subsamp_x,
                    if chroma_subblock_size_y + (2 >> chroma_subsamp_y)
                        < height - (y << 1) >> chroma_subsamp_y
                    {
                        chroma_subblock_size_y + (2 >> chroma_subsamp_y)
                    } else {
                        height - (y << 1) >> chroma_subsamp_y
                    },
                    grain_min,
                    grain_max,
                );
                let i: i32 = if y != 0 { 1 } else { 0 };
                if use_high_bit_depth != 0 {
                    add_noise_to_block_hbd(
                        params,
                        &raw mut scaling_lut,
                        (luma as *mut u16)
                            .offset(((y + i << 1) * luma_stride) as isize)
                            .offset((x << 1) as isize),
                        (cb as *mut u16)
                            .offset(((y + i << 1 - chroma_subsamp_y) * chroma_stride) as isize)
                            .offset((x << 1 - chroma_subsamp_x) as isize),
                        (cr as *mut u16)
                            .offset(((y + i << 1 - chroma_subsamp_y) * chroma_stride) as isize)
                            .offset((x << 1 - chroma_subsamp_x) as isize),
                        luma_stride,
                        chroma_stride,
                        y_col_buf.offset((i * 4) as isize),
                        cb_col_buf
                            .offset((i * (2 - chroma_subsamp_y) * (2 - chroma_subsamp_x)) as isize),
                        cr_col_buf
                            .offset((i * (2 - chroma_subsamp_y) * (2 - chroma_subsamp_x)) as isize),
                        2,
                        2 - chroma_subsamp_x,
                        (if (luma_subblock_size_y >> 1) < height / 2 - y {
                            luma_subblock_size_y >> 1
                        } else {
                            height / 2 - y
                        }) - i,
                        1,
                        bit_depth,
                        chroma_subsamp_y,
                        chroma_subsamp_x,
                        mc_identity,
                    );
                } else {
                    add_noise_to_block(
                        params,
                        &raw mut scaling_lut,
                        luma.offset(((y + i << 1) * luma_stride) as isize)
                            .offset((x << 1) as isize),
                        cb.offset(((y + i << 1 - chroma_subsamp_y) * chroma_stride) as isize)
                            .offset((x << 1 - chroma_subsamp_x) as isize),
                        cr.offset(((y + i << 1 - chroma_subsamp_y) * chroma_stride) as isize)
                            .offset((x << 1 - chroma_subsamp_x) as isize),
                        luma_stride,
                        chroma_stride,
                        y_col_buf.offset((i * 4) as isize),
                        cb_col_buf
                            .offset((i * (2 - chroma_subsamp_y) * (2 - chroma_subsamp_x)) as isize),
                        cr_col_buf
                            .offset((i * (2 - chroma_subsamp_y) * (2 - chroma_subsamp_x)) as isize),
                        2,
                        2 - chroma_subsamp_x,
                        (if (luma_subblock_size_y >> 1) < height / 2 - y {
                            luma_subblock_size_y >> 1
                        } else {
                            height / 2 - y
                        }) - i,
                        1,
                        bit_depth,
                        chroma_subsamp_y,
                        chroma_subsamp_x,
                        mc_identity,
                    );
                }
            }
            if overlap != 0 && y != 0 {
                if x != 0 {
                    hor_boundary_overlap(
                        y_line_buf.offset((x << 1) as isize),
                        luma_stride,
                        y_col_buf,
                        2,
                        y_line_buf.offset((x << 1) as isize),
                        luma_stride,
                        2,
                        2,
                        grain_min,
                        grain_max,
                    );
                    hor_boundary_overlap(
                        cb_line_buf.offset((x * (2 >> chroma_subsamp_x)) as isize),
                        chroma_stride,
                        cb_col_buf,
                        2 >> chroma_subsamp_x,
                        cb_line_buf.offset((x * (2 >> chroma_subsamp_x)) as isize),
                        chroma_stride,
                        2 >> chroma_subsamp_x,
                        2 >> chroma_subsamp_y,
                        grain_min,
                        grain_max,
                    );
                    hor_boundary_overlap(
                        cr_line_buf.offset((x * (2 >> chroma_subsamp_x)) as isize),
                        chroma_stride,
                        cr_col_buf,
                        2 >> chroma_subsamp_x,
                        cr_line_buf.offset((x * (2 >> chroma_subsamp_x)) as isize),
                        chroma_stride,
                        2 >> chroma_subsamp_x,
                        2 >> chroma_subsamp_y,
                        grain_min,
                        grain_max,
                    );
                }
                hor_boundary_overlap(
                    y_line_buf.offset(((if x != 0 { x + 1 } else { 0 }) << 1) as isize),
                    luma_stride,
                    luma_grain_block
                        .offset((luma_offset_y * luma_grain_stride) as isize)
                        .offset(luma_offset_x as isize)
                        .offset((if x != 0 { 2 } else { 0 }) as isize),
                    luma_grain_stride,
                    y_line_buf.offset(((if x != 0 { x + 1 } else { 0 }) << 1) as isize),
                    luma_stride,
                    if luma_subblock_size_x - ((if x != 0 { 1 } else { 0 }) << 1)
                        < width - ((if x != 0 { x + 1 } else { 0 }) << 1)
                    {
                        luma_subblock_size_x - ((if x != 0 { 1 } else { 0 }) << 1)
                    } else {
                        width - ((if x != 0 { x + 1 } else { 0 }) << 1)
                    },
                    2,
                    grain_min,
                    grain_max,
                );
                hor_boundary_overlap(
                    cb_line_buf.offset(
                        ((if x != 0 { x + 1 } else { 0 }) << 1 - chroma_subsamp_x) as isize,
                    ),
                    chroma_stride,
                    cb_grain_block
                        .offset((chroma_offset_y * chroma_grain_stride) as isize)
                        .offset(chroma_offset_x as isize)
                        .offset(((if x != 0 { 1 } else { 0 }) << 1 - chroma_subsamp_x) as isize),
                    chroma_grain_stride,
                    cb_line_buf.offset(
                        ((if x != 0 { x + 1 } else { 0 }) << 1 - chroma_subsamp_x) as isize,
                    ),
                    chroma_stride,
                    if chroma_subblock_size_x
                        - ((if x != 0 { 1 } else { 0 }) << 1 - chroma_subsamp_x)
                        < width - ((if x != 0 { x + 1 } else { 0 }) << 1) >> chroma_subsamp_x
                    {
                        chroma_subblock_size_x
                            - ((if x != 0 { 1 } else { 0 }) << 1 - chroma_subsamp_x)
                    } else {
                        width - ((if x != 0 { x + 1 } else { 0 }) << 1) >> chroma_subsamp_x
                    },
                    2 >> chroma_subsamp_y,
                    grain_min,
                    grain_max,
                );
                hor_boundary_overlap(
                    cr_line_buf.offset(
                        ((if x != 0 { x + 1 } else { 0 }) << 1 - chroma_subsamp_x) as isize,
                    ),
                    chroma_stride,
                    cr_grain_block
                        .offset((chroma_offset_y * chroma_grain_stride) as isize)
                        .offset(chroma_offset_x as isize)
                        .offset(((if x != 0 { 1 } else { 0 }) << 1 - chroma_subsamp_x) as isize),
                    chroma_grain_stride,
                    cr_line_buf.offset(
                        ((if x != 0 { x + 1 } else { 0 }) << 1 - chroma_subsamp_x) as isize,
                    ),
                    chroma_stride,
                    if chroma_subblock_size_x
                        - ((if x != 0 { 1 } else { 0 }) << 1 - chroma_subsamp_x)
                        < width - ((if x != 0 { x + 1 } else { 0 }) << 1) >> chroma_subsamp_x
                    {
                        chroma_subblock_size_x
                            - ((if x != 0 { 1 } else { 0 }) << 1 - chroma_subsamp_x)
                    } else {
                        width - ((if x != 0 { x + 1 } else { 0 }) << 1) >> chroma_subsamp_x
                    },
                    2 >> chroma_subsamp_y,
                    grain_min,
                    grain_max,
                );
                if use_high_bit_depth != 0 {
                    add_noise_to_block_hbd(
                        params,
                        &raw mut scaling_lut,
                        (luma as *mut u16)
                            .offset(((y << 1) * luma_stride) as isize)
                            .offset((x << 1) as isize),
                        (cb as *mut u16)
                            .offset(((y << 1 - chroma_subsamp_y) * chroma_stride) as isize)
                            .offset((x << 1 - chroma_subsamp_x) as isize),
                        (cr as *mut u16)
                            .offset(((y << 1 - chroma_subsamp_y) * chroma_stride) as isize)
                            .offset((x << 1 - chroma_subsamp_x) as isize),
                        luma_stride,
                        chroma_stride,
                        y_line_buf.offset((x << 1) as isize),
                        cb_line_buf.offset((x << 1 - chroma_subsamp_x) as isize),
                        cr_line_buf.offset((x << 1 - chroma_subsamp_x) as isize),
                        luma_stride,
                        chroma_stride,
                        1,
                        if (luma_subblock_size_x >> 1) < width / 2 - x {
                            luma_subblock_size_x >> 1
                        } else {
                            width / 2 - x
                        },
                        bit_depth,
                        chroma_subsamp_y,
                        chroma_subsamp_x,
                        mc_identity,
                    );
                } else {
                    add_noise_to_block(
                        params,
                        &raw mut scaling_lut,
                        luma.offset(((y << 1) * luma_stride) as isize)
                            .offset((x << 1) as isize),
                        cb.offset(((y << 1 - chroma_subsamp_y) * chroma_stride) as isize)
                            .offset((x << 1 - chroma_subsamp_x) as isize),
                        cr.offset(((y << 1 - chroma_subsamp_y) * chroma_stride) as isize)
                            .offset((x << 1 - chroma_subsamp_x) as isize),
                        luma_stride,
                        chroma_stride,
                        y_line_buf.offset((x << 1) as isize),
                        cb_line_buf.offset((x << 1 - chroma_subsamp_x) as isize),
                        cr_line_buf.offset((x << 1 - chroma_subsamp_x) as isize),
                        luma_stride,
                        chroma_stride,
                        1,
                        if (luma_subblock_size_x >> 1) < width / 2 - x {
                            luma_subblock_size_x >> 1
                        } else {
                            width / 2 - x
                        },
                        bit_depth,
                        chroma_subsamp_y,
                        chroma_subsamp_x,
                        mc_identity,
                    );
                }
            }
            let i_0: i32 = if overlap != 0 && y != 0 { 1 } else { 0 };
            let j: i32 = if overlap != 0 && x != 0 { 1 } else { 0 };
            if use_high_bit_depth != 0 {
                add_noise_to_block_hbd(
                    params,
                    &raw mut scaling_lut,
                    (luma as *mut u16)
                        .offset(((y + i_0 << 1) * luma_stride) as isize)
                        .offset((x + j << 1) as isize),
                    (cb as *mut u16)
                        .offset(((y + i_0 << 1 - chroma_subsamp_y) * chroma_stride) as isize)
                        .offset((x + j << 1 - chroma_subsamp_x) as isize),
                    (cr as *mut u16)
                        .offset(((y + i_0 << 1 - chroma_subsamp_y) * chroma_stride) as isize)
                        .offset((x + j << 1 - chroma_subsamp_x) as isize),
                    luma_stride,
                    chroma_stride,
                    luma_grain_block
                        .offset(((luma_offset_y + (i_0 << 1)) * luma_grain_stride) as isize)
                        .offset(luma_offset_x as isize)
                        .offset((j << 1) as isize),
                    cb_grain_block
                        .offset(
                            ((chroma_offset_y + (i_0 << 1 - chroma_subsamp_y))
                                * chroma_grain_stride) as isize,
                        )
                        .offset(chroma_offset_x as isize)
                        .offset((j << 1 - chroma_subsamp_x) as isize),
                    cr_grain_block
                        .offset(
                            ((chroma_offset_y + (i_0 << 1 - chroma_subsamp_y))
                                * chroma_grain_stride) as isize,
                        )
                        .offset(chroma_offset_x as isize)
                        .offset((j << 1 - chroma_subsamp_x) as isize),
                    luma_grain_stride,
                    chroma_grain_stride,
                    (if (luma_subblock_size_y >> 1) < height / 2 - y {
                        luma_subblock_size_y >> 1
                    } else {
                        height / 2 - y
                    }) - i_0,
                    (if (luma_subblock_size_x >> 1) < width / 2 - x {
                        luma_subblock_size_x >> 1
                    } else {
                        width / 2 - x
                    }) - j,
                    bit_depth,
                    chroma_subsamp_y,
                    chroma_subsamp_x,
                    mc_identity,
                );
            } else {
                add_noise_to_block(
                    params,
                    &raw mut scaling_lut,
                    luma.offset(((y + i_0 << 1) * luma_stride) as isize)
                        .offset((x + j << 1) as isize),
                    cb.offset(((y + i_0 << 1 - chroma_subsamp_y) * chroma_stride) as isize)
                        .offset((x + j << 1 - chroma_subsamp_x) as isize),
                    cr.offset(((y + i_0 << 1 - chroma_subsamp_y) * chroma_stride) as isize)
                        .offset((x + j << 1 - chroma_subsamp_x) as isize),
                    luma_stride,
                    chroma_stride,
                    luma_grain_block
                        .offset(((luma_offset_y + (i_0 << 1)) * luma_grain_stride) as isize)
                        .offset(luma_offset_x as isize)
                        .offset((j << 1) as isize),
                    cb_grain_block
                        .offset(
                            ((chroma_offset_y + (i_0 << 1 - chroma_subsamp_y))
                                * chroma_grain_stride) as isize,
                        )
                        .offset(chroma_offset_x as isize)
                        .offset((j << 1 - chroma_subsamp_x) as isize),
                    cr_grain_block
                        .offset(
                            ((chroma_offset_y + (i_0 << 1 - chroma_subsamp_y))
                                * chroma_grain_stride) as isize,
                        )
                        .offset(chroma_offset_x as isize)
                        .offset((j << 1 - chroma_subsamp_x) as isize),
                    luma_grain_stride,
                    chroma_grain_stride,
                    (if (luma_subblock_size_y >> 1) < height / 2 - y {
                        luma_subblock_size_y >> 1
                    } else {
                        height / 2 - y
                    }) - i_0,
                    (if (luma_subblock_size_x >> 1) < width / 2 - x {
                        luma_subblock_size_x >> 1
                    } else {
                        width / 2 - x
                    }) - j,
                    bit_depth,
                    chroma_subsamp_y,
                    chroma_subsamp_x,
                    mc_identity,
                );
            }
            if overlap != 0 {
                if x != 0 {
                    copy_area(
                        y_col_buf.offset((luma_subblock_size_y << 1) as isize),
                        2,
                        y_line_buf.offset((x << 1) as isize),
                        luma_stride,
                        2,
                        2,
                    );
                    copy_area(
                        cb_col_buf
                            .offset((chroma_subblock_size_y << 1 - chroma_subsamp_x) as isize),
                        2 >> chroma_subsamp_x,
                        cb_line_buf.offset((x << 1 - chroma_subsamp_x) as isize),
                        chroma_stride,
                        2 >> chroma_subsamp_x,
                        2 >> chroma_subsamp_y,
                    );
                    copy_area(
                        cr_col_buf
                            .offset((chroma_subblock_size_y << 1 - chroma_subsamp_x) as isize),
                        2 >> chroma_subsamp_x,
                        cr_line_buf.offset((x << 1 - chroma_subsamp_x) as isize),
                        chroma_stride,
                        2 >> chroma_subsamp_x,
                        2 >> chroma_subsamp_y,
                    );
                }
                copy_area(
                    luma_grain_block
                        .offset(
                            ((luma_offset_y + luma_subblock_size_y) * luma_grain_stride) as isize,
                        )
                        .offset(luma_offset_x as isize)
                        .offset((if x != 0 { 2 } else { 0 }) as isize),
                    luma_grain_stride,
                    y_line_buf.offset(((if x != 0 { x + 1 } else { 0 }) << 1) as isize),
                    luma_stride,
                    (if luma_subblock_size_x < width - (x << 1) {
                        luma_subblock_size_x
                    } else {
                        width - (x << 1)
                    }) - (if x != 0 { 2 } else { 0 }),
                    2,
                );
                copy_area(
                    cb_grain_block
                        .offset(
                            ((chroma_offset_y + chroma_subblock_size_y) * chroma_grain_stride)
                                as isize,
                        )
                        .offset(chroma_offset_x as isize)
                        .offset((if x != 0 { 2 >> chroma_subsamp_x } else { 0 }) as isize),
                    chroma_grain_stride,
                    cb_line_buf.offset(
                        ((if x != 0 { x + 1 } else { 0 }) << 1 - chroma_subsamp_x) as isize,
                    ),
                    chroma_stride,
                    (if chroma_subblock_size_x < width - (x << 1) >> chroma_subsamp_x {
                        chroma_subblock_size_x
                    } else {
                        width - (x << 1) >> chroma_subsamp_x
                    }) - (if x != 0 { 2 >> chroma_subsamp_x } else { 0 }),
                    2 >> chroma_subsamp_y,
                );
                copy_area(
                    cr_grain_block
                        .offset(
                            ((chroma_offset_y + chroma_subblock_size_y) * chroma_grain_stride)
                                as isize,
                        )
                        .offset(chroma_offset_x as isize)
                        .offset((if x != 0 { 2 >> chroma_subsamp_x } else { 0 }) as isize),
                    chroma_grain_stride,
                    cr_line_buf.offset(
                        ((if x != 0 { x + 1 } else { 0 }) << 1 - chroma_subsamp_x) as isize,
                    ),
                    chroma_stride,
                    (if chroma_subblock_size_x < width - (x << 1) >> chroma_subsamp_x {
                        chroma_subblock_size_x
                    } else {
                        width - (x << 1) >> chroma_subsamp_x
                    }) - (if x != 0 { 2 >> chroma_subsamp_x } else { 0 }),
                    2 >> chroma_subsamp_y,
                );
                copy_area(
                    luma_grain_block
                        .offset((luma_offset_y * luma_grain_stride) as isize)
                        .offset(luma_offset_x as isize)
                        .offset(luma_subblock_size_x as isize),
                    luma_grain_stride,
                    y_col_buf,
                    2,
                    2,
                    if (luma_subblock_size_y + 2) < height - (y << 1) {
                        luma_subblock_size_y + 2
                    } else {
                        height - (y << 1)
                    },
                );
                copy_area(
                    cb_grain_block
                        .offset((chroma_offset_y * chroma_grain_stride) as isize)
                        .offset(chroma_offset_x as isize)
                        .offset(chroma_subblock_size_x as isize),
                    chroma_grain_stride,
                    cb_col_buf,
                    2 >> chroma_subsamp_x,
                    2 >> chroma_subsamp_x,
                    if chroma_subblock_size_y + (2 >> chroma_subsamp_y)
                        < height - (y << 1) >> chroma_subsamp_y
                    {
                        chroma_subblock_size_y + (2 >> chroma_subsamp_y)
                    } else {
                        height - (y << 1) >> chroma_subsamp_y
                    },
                );
                copy_area(
                    cr_grain_block
                        .offset((chroma_offset_y * chroma_grain_stride) as isize)
                        .offset(chroma_offset_x as isize)
                        .offset(chroma_subblock_size_x as isize),
                    chroma_grain_stride,
                    cr_col_buf,
                    2 >> chroma_subsamp_x,
                    2 >> chroma_subsamp_x,
                    if chroma_subblock_size_y + (2 >> chroma_subsamp_y)
                        < height - (y << 1) >> chroma_subsamp_y
                    {
                        chroma_subblock_size_y + (2 >> chroma_subsamp_y)
                    } else {
                        height - (y << 1) >> chroma_subsamp_y
                    },
                );
            }
            x += luma_subblock_size_x >> 1;
        }
        y += luma_subblock_size_y >> 1;
    }
    dealloc_arrays(
        params,
        &raw mut pred_pos_luma,
        &raw mut pred_pos_chroma,
        &raw mut luma_grain_block,
        &raw mut cb_grain_block,
        &raw mut cr_grain_block,
        &raw mut y_line_buf,
        &raw mut cb_line_buf,
        &raw mut cr_line_buf,
        &raw mut y_col_buf,
        &raw mut cb_col_buf,
        &raw mut cr_col_buf,
    );
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_add_film_grain")]
pub unsafe extern "C-unwind" fn av1_add_film_grain(
    params: *const aom_film_grain_t,
    src: *const aom_image_t,
    dst: *mut aom_image_t,
) -> i32 {
    let mut luma: *mut u8 = 0 as *mut u8;
    let mut cb: *mut u8 = 0 as *mut u8;
    let mut cr: *mut u8 = 0 as *mut u8;
    let mut height: i32 = 0;
    let mut width: i32 = 0;
    let mut luma_stride: i32 = 0;
    let mut chroma_stride: i32 = 0;
    let mut use_high_bit_depth: i32 = 0;
    let mut chroma_subsamp_x: i32 = 0;
    let mut chroma_subsamp_y: i32 = 0;
    let mc_identity: i32 = if (*src).mc as u32 == AOM_CICP_MC_IDENTITY as i32 as u32 {
        1
    } else {
        0
    };
    match (*src).fmt as u32 {
        258 => {
            use_high_bit_depth = 0;
            chroma_subsamp_x = 1;
            chroma_subsamp_y = 1;
        }
        2306 => {
            use_high_bit_depth = 1;
            chroma_subsamp_x = 1;
            chroma_subsamp_y = 1;
        }
        262 => {
            use_high_bit_depth = 0;
            chroma_subsamp_x = 0;
            chroma_subsamp_y = 0;
        }
        2310 => {
            use_high_bit_depth = 1;
            chroma_subsamp_x = 0;
            chroma_subsamp_y = 0;
        }
        261 => {
            use_high_bit_depth = 0;
            chroma_subsamp_x = 1;
            chroma_subsamp_y = 0;
        }
        2309 => {
            use_high_bit_depth = 1;
            chroma_subsamp_x = 1;
            chroma_subsamp_y = 0;
        }
        _ => {
            fprintf(
                crate::platform::ferrisma_stderr(),
                b"Film grain error: input format is not supported!\0" as *const u8
                    as *const core::ffi::c_char,
            );
            return -1;
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && !((*params).bit_depth == (*src).bit_depth) {
        crate::platform::ferrisma_assert_fail(
            b"params->bit_depth == src->bit_depth\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/grain_synthesis.c\0" as *const u8
                as *const core::ffi::c_char,
            1433 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"av1_add_film_grain\0"))
                .as_ptr(),
        );
    } else {
    };
    (*dst).fmt = (*src).fmt;
    (*dst).bit_depth = (*src).bit_depth;
    (*dst).r_w = (*src).r_w;
    (*dst).r_h = (*src).r_h;
    (*dst).d_w = (*src).d_w;
    (*dst).d_h = (*src).d_h;
    (*dst).cp = (*src).cp;
    (*dst).tc = (*src).tc;
    (*dst).mc = (*src).mc;
    (*dst).monochrome = (*src).monochrome;
    (*dst).csp = (*src).csp;
    (*dst).range = (*src).range;
    (*dst).x_chroma_shift = (*src).x_chroma_shift;
    (*dst).y_chroma_shift = (*src).y_chroma_shift;
    (*dst).temporal_id = (*src).temporal_id;
    (*dst).spatial_id = (*src).spatial_id;
    width = (if ((*src).d_w).wrapping_rem(2 as u32) != 0 {
        ((*src).d_w).wrapping_add(1 as u32)
    } else {
        (*src).d_w
    }) as i32;
    height = (if ((*src).d_h).wrapping_rem(2 as u32) != 0 {
        ((*src).d_h).wrapping_add(1 as u32)
    } else {
        (*src).d_h
    }) as i32;
    copy_rect(
        (*src).planes[AOM_PLANE_Y as usize],
        (*src).stride[AOM_PLANE_Y as usize],
        (*dst).planes[AOM_PLANE_Y as usize],
        (*dst).stride[AOM_PLANE_Y as usize],
        (*src).d_w as i32,
        (*src).d_h as i32,
        use_high_bit_depth,
    );
    extend_even(
        (*dst).planes[AOM_PLANE_Y as usize],
        (*dst).stride[AOM_PLANE_Y as usize],
        (*src).d_w as i32,
        (*src).d_h as i32,
        use_high_bit_depth,
    );
    if (*src).monochrome == 0 {
        copy_rect(
            (*src).planes[AOM_PLANE_U as usize],
            (*src).stride[AOM_PLANE_U as usize],
            (*dst).planes[AOM_PLANE_U as usize],
            (*dst).stride[AOM_PLANE_U as usize],
            width >> chroma_subsamp_x,
            height >> chroma_subsamp_y,
            use_high_bit_depth,
        );
        copy_rect(
            (*src).planes[AOM_PLANE_V as usize],
            (*src).stride[AOM_PLANE_V as usize],
            (*dst).planes[AOM_PLANE_V as usize],
            (*dst).stride[AOM_PLANE_V as usize],
            width >> chroma_subsamp_x,
            height >> chroma_subsamp_y,
            use_high_bit_depth,
        );
    }
    luma = (*dst).planes[AOM_PLANE_Y as usize] as *mut u8;
    cb = (*dst).planes[AOM_PLANE_U as usize] as *mut u8;
    cr = (*dst).planes[AOM_PLANE_V as usize] as *mut u8;
    luma_stride = (*dst).stride[AOM_PLANE_Y as usize] >> use_high_bit_depth;
    chroma_stride = (*dst).stride[AOM_PLANE_U as usize] >> use_high_bit_depth;
    return add_film_grain_run(
        params,
        luma,
        cb,
        cr,
        height,
        width,
        luma_stride,
        chroma_stride,
        use_high_bit_depth,
        chroma_subsamp_y,
        chroma_subsamp_x,
        mc_identity,
    );
}
