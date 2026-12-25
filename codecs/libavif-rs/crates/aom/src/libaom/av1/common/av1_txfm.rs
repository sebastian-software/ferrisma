/*
 * Copyright (c) 2017, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/common/av1_txfm.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom_dsp::aom_dsp_common::clamp64;
use crate::av1::common::common_data::{tx_size_high_log2, tx_size_wide_log2};
use crate::types::*;

#[inline]
pub(crate) unsafe extern "C-unwind" fn round_shift(value: i64, bit: i32) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !(bit >= 1) {
        crate::platform::ferrisma_assert_fail(
            b"bit >= 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_txfm.h\0" as *const u8 as *const core::ffi::c_char,
            119 as u32,
            (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"round_shift\0"))
                .as_ptr(),
        );
    } else {
    };
    return (value + ((1 as i64) << bit - 1) >> bit) as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_cospi_arr_data")]
pub static av1_cospi_arr_data: [[i32; 64]; 4] = [
    [
        1024, 1024, 1023, 1021, 1019, 1016, 1013, 1009, 1004, 999, 993, 987, 980, 972, 964, 955,
        946, 936, 926, 915, 903, 891, 878, 865, 851, 837, 822, 807, 792, 775, 759, 742, 724, 706,
        688, 669, 650, 630, 610, 590, 569, 548, 526, 505, 483, 460, 438, 415, 392, 369, 345, 321,
        297, 273, 249, 224, 200, 175, 150, 125, 100, 75, 50, 25,
    ],
    [
        2048, 2047, 2046, 2042, 2038, 2033, 2026, 2018, 2009, 1998, 1987, 1974, 1960, 1945, 1928,
        1911, 1892, 1872, 1851, 1829, 1806, 1782, 1757, 1730, 1703, 1674, 1645, 1615, 1583, 1551,
        1517, 1483, 1448, 1412, 1375, 1338, 1299, 1260, 1220, 1179, 1138, 1096, 1053, 1009, 965,
        921, 876, 830, 784, 737, 690, 642, 595, 546, 498, 449, 400, 350, 301, 251, 201, 151, 100,
        50,
    ],
    [
        4096, 4095, 4091, 4085, 4076, 4065, 4052, 4036, 4017, 3996, 3973, 3948, 3920, 3889, 3857,
        3822, 3784, 3745, 3703, 3659, 3612, 3564, 3513, 3461, 3406, 3349, 3290, 3229, 3166, 3102,
        3035, 2967, 2896, 2824, 2751, 2675, 2598, 2520, 2440, 2359, 2276, 2191, 2106, 2019, 1931,
        1842, 1751, 1660, 1567, 1474, 1380, 1285, 1189, 1092, 995, 897, 799, 700, 601, 501, 401,
        301, 201, 101,
    ],
    [
        8192, 8190, 8182, 8170, 8153, 8130, 8103, 8071, 8035, 7993, 7946, 7895, 7839, 7779, 7713,
        7643, 7568, 7489, 7405, 7317, 7225, 7128, 7027, 6921, 6811, 6698, 6580, 6458, 6333, 6203,
        6070, 5933, 5793, 5649, 5501, 5351, 5197, 5040, 4880, 4717, 4551, 4383, 4212, 4038, 3862,
        3683, 3503, 3320, 3135, 2948, 2760, 2570, 2378, 2185, 1990, 1795, 1598, 1401, 1202, 1003,
        803, 603, 402, 201,
    ],
];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_sinpi_arr_data")]
pub static av1_sinpi_arr_data: [[i32; 5]; 4] = [
    [0, 330, 621, 836, 951],
    [0, 660, 1241, 1672, 1901],
    [0, 1321, 2482, 3344, 3803],
    [0, 2642, 4964, 6689, 7606],
];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_round_shift_array_c"
)]
pub unsafe extern "C-unwind" fn av1_round_shift_array_c(arr: *mut i32, size: i32, bit: i32) {
    let mut i: i32 = 0;
    if bit == 0 {
        return;
    } else if bit > 0 {
        i = 0;
        while i < size {
            *arr.offset(i as isize) = round_shift(*arr.offset(i as isize) as i64, bit);
            i += 1;
        }
    } else {
        i = 0;
        while i < size {
            *arr.offset(i as isize) = clamp64(
                ((1 as i64) << -bit) * *arr.offset(i as isize) as i64,
                i32::MIN as i64,
                i32::MAX as i64,
            ) as i32;
            i += 1;
        }
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_txfm_type_ls")]
pub static av1_txfm_type_ls: [[TXFM_TYPE; 4]; 5] = [
    [
        TXFM_TYPE_DCT4 as i32 as TXFM_TYPE,
        TXFM_TYPE_ADST4 as i32 as TXFM_TYPE,
        TXFM_TYPE_ADST4 as i32 as TXFM_TYPE,
        TXFM_TYPE_IDENTITY4 as i32 as TXFM_TYPE,
    ],
    [
        TXFM_TYPE_DCT8 as i32 as TXFM_TYPE,
        TXFM_TYPE_ADST8 as i32 as TXFM_TYPE,
        TXFM_TYPE_ADST8 as i32 as TXFM_TYPE,
        TXFM_TYPE_IDENTITY8 as i32 as TXFM_TYPE,
    ],
    [
        TXFM_TYPE_DCT16 as i32 as TXFM_TYPE,
        TXFM_TYPE_ADST16 as i32 as TXFM_TYPE,
        TXFM_TYPE_ADST16 as i32 as TXFM_TYPE,
        TXFM_TYPE_IDENTITY16 as i32 as TXFM_TYPE,
    ],
    [
        TXFM_TYPE_DCT32 as i32 as TXFM_TYPE,
        TXFM_TYPE_INVALID as i32 as TXFM_TYPE,
        TXFM_TYPE_INVALID as i32 as TXFM_TYPE,
        TXFM_TYPE_IDENTITY32 as i32 as TXFM_TYPE,
    ],
    [
        TXFM_TYPE_DCT64 as i32 as TXFM_TYPE,
        TXFM_TYPE_INVALID as i32 as TXFM_TYPE,
        TXFM_TYPE_INVALID as i32 as TXFM_TYPE,
        TXFM_TYPE_INVALID as i32 as TXFM_TYPE,
    ],
];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_txfm_stage_num_list"
)]
pub static av1_txfm_stage_num_list: [i8; 12] = [4, 6, 8, 10, 12, 7, 8, 10, 1, 1, 1, 1];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_range_check_buf")]
pub extern "C-unwind" fn av1_range_check_buf(
    stage: i32,
    input: *const i32,
    buf: *const i32,
    size: i32,
    bit: i8,
) {
}

pub(crate) static NewSqrt2: i32 = 5793;

pub(crate) static cos_bit_min: i32 = 10;

#[inline]
pub(crate) extern "C-unwind" fn cospi_arr(n: i32) -> *const i32 {
    return (av1_cospi_arr_data[(n - cos_bit_min) as usize]).as_ptr();
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn get_flip_cfg(
    tx_type: TX_TYPE,
    ud_flip: *mut i32,
    lr_flip: *mut i32,
) {
    match tx_type as i32 {
        0 | 1 | 2 | 3 => {
            *ud_flip = 0;
            *lr_flip = 0;
        }
        9 | 10 | 11 | 12 | 13 => {
            *ud_flip = 0;
            *lr_flip = 0;
        }
        4 | 8 | 14 => {
            *ud_flip = 1;
            *lr_flip = 0;
        }
        5 | 7 | 15 => {
            *ud_flip = 0;
            *lr_flip = 1;
        }
        6 => {
            *ud_flip = 1;
            *lr_flip = 1;
        }
        _ => {
            *ud_flip = 0;
            *lr_flip = 0;
            if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/av1_txfm.h\0" as *const u8
                        as *const core::ffi::c_char,
                    244 as u32,
                    (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(
                        *b"get_flip_cfg\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
    };
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn get_rect_tx_log_ratio(col: i32, row: i32) -> i32 {
    if col == row {
        return 0;
    }
    if col > row {
        if col == row * 2 {
            return 1;
        }
        if col == row * 4 {
            return 2;
        }
        if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
            crate::platform::ferrisma_assert_fail(
                b"0 && \"Unsupported transform size\"\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/av1_txfm.h\0" as *const u8 as *const core::ffi::c_char,
                259 as u32,
                (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                    *b"get_rect_tx_log_ratio\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    } else {
        if row == col * 2 {
            return -1;
        }
        if row == col * 4 {
            return -2;
        }
        if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
            crate::platform::ferrisma_assert_fail(
                b"0 && \"Unsupported transform size\"\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/av1_txfm.h\0" as *const u8 as *const core::ffi::c_char,
                263 as u32,
                (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                    *b"get_rect_tx_log_ratio\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    return 0;
}

#[inline]
pub(crate) extern "C-unwind" fn get_txh_idx(tx_size: TX_SIZE) -> i32 {
    return tx_size_high_log2[tx_size as usize] - tx_size_high_log2[0];
}

#[inline]
pub(crate) extern "C-unwind" fn get_txw_idx(tx_size: TX_SIZE) -> i32 {
    return tx_size_wide_log2[tx_size as usize] - tx_size_wide_log2[0];
}

#[inline]
pub(crate) extern "C-unwind" fn half_btf(w0: i32, in0: i32, w1: i32, in1: i32, bit: i32) -> i32 {
    let result_64: i64 = (w0 * in0) as i64 + (w1 * in1) as i64;
    let intermediate: i64 = result_64 + ((1 as i64) << bit - 1);
    return (intermediate >> bit) as i32;
}

#[inline]
pub(crate) extern "C-unwind" fn range_check_value(value: i32, bit: i8) -> i32 {
    return value;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn set_flip_cfg(tx_type: TX_TYPE, cfg: *mut TXFM_2D_FLIP_CFG) {
    get_flip_cfg(tx_type, &raw mut (*cfg).ud_flip, &raw mut (*cfg).lr_flip);
}

#[inline]
pub(crate) extern "C-unwind" fn sinpi_arr(n: i32) -> *const i32 {
    return (av1_sinpi_arr_data[(n - cos_bit_min) as usize]).as_ptr();
}
