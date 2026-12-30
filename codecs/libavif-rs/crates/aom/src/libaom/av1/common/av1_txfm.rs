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

use crate::aom_dsp::aom_dsp_common::{clamp64, AOMMAX};
use crate::av1::common::common_data::{tx_size_high_log2, tx_size_wide_log2};
use crate::platform::c_assert;
use crate::types::*;

#[inline]
pub(crate) extern "C-unwind" fn round_shift(value: i64, bit: i32) -> i32 {
    c_assert!(
        bit >= 1,
        c"bit >= 1",
        c"upstream/aom/av1/common/av1_txfm.h",
        119,
        c"round_shift"
    );
    ((value + (1_i64 << (bit - 1))) >> bit) as i32
}

#[inline(always)]
pub(crate) fn get_log_range(bd: i32, do_cols: i32) -> i32 {
    let log_range = AOMMAX(16, bd + if do_cols != 0 { 6 } else { 8 });
    // bd is limited by the bitstream to 12. This assert is to satisfy static
    // analyzers that may assume `log_range - 1` is greater than 31.
    debug_assert!(log_range <= 20);
    log_range
}

#[inline(always)]
pub(crate) fn get_log_range_out(bd: i32) -> i32 {
    let log_range_out = AOMMAX(16, bd + 6);
    // bd is limited by the bitstream to 12. This assert is to satisfy static
    // analyzers that may assume `log_range_out - 1` is greater than 31.
    debug_assert!(log_range_out <= 18);
    log_range_out
}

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

pub static av1_sinpi_arr_data: [[i32; 5]; 4] = [
    [0, 330, 621, 836, 951],
    [0, 660, 1241, 1672, 1901],
    [0, 1321, 2482, 3344, 3803],
    [0, 2642, 4964, 6689, 7606],
];

/// Safe core for `av1_round_shift_array_c`: rounds-right-shifts every element
/// when `bit > 0`, clamps left-shifted elements to `i32` when `bit < 0`, and
/// leaves the slice untouched when `bit == 0`.
pub(crate) fn round_shift_array(arr: &mut [i32], bit: i32) {
    if bit == 0 {
        return;
    }
    if bit > 0 {
        for v in arr.iter_mut() {
            *v = round_shift(i64::from(*v), bit);
        }
    } else {
        let scale = 1_i64 << -bit;
        for v in arr.iter_mut() {
            *v = clamp64(
                scale * i64::from(*v),
                i64::from(i32::MIN),
                i64::from(i32::MAX),
            ) as i32;
        }
    }
}

// SAFETY: caller guarantees that when `size > 0 && bit != 0`, `arr` points to
// `size` initialized, writable `i32` elements.
pub unsafe extern "C-unwind" fn av1_round_shift_array_c(arr: *mut i32, size: i32, bit: i32) {
    if size <= 0 || bit == 0 {
        return;
    }
    let slice = core::slice::from_raw_parts_mut(arr, size as usize);
    round_shift_array(slice, bit);
}

pub static av1_txfm_type_ls: [[TXFM_TYPE; 4]; 5] = [
    [
        TXFM_TYPE_DCT4 as TXFM_TYPE,
        TXFM_TYPE_ADST4 as TXFM_TYPE,
        TXFM_TYPE_ADST4 as TXFM_TYPE,
        TXFM_TYPE_IDENTITY4 as TXFM_TYPE,
    ],
    [
        TXFM_TYPE_DCT8 as TXFM_TYPE,
        TXFM_TYPE_ADST8 as TXFM_TYPE,
        TXFM_TYPE_ADST8 as TXFM_TYPE,
        TXFM_TYPE_IDENTITY8 as TXFM_TYPE,
    ],
    [
        TXFM_TYPE_DCT16 as TXFM_TYPE,
        TXFM_TYPE_ADST16 as TXFM_TYPE,
        TXFM_TYPE_ADST16 as TXFM_TYPE,
        TXFM_TYPE_IDENTITY16 as TXFM_TYPE,
    ],
    [
        TXFM_TYPE_DCT32 as TXFM_TYPE,
        TXFM_TYPE_INVALID as TXFM_TYPE,
        TXFM_TYPE_INVALID as TXFM_TYPE,
        TXFM_TYPE_IDENTITY32 as TXFM_TYPE,
    ],
    [
        TXFM_TYPE_DCT64 as TXFM_TYPE,
        TXFM_TYPE_INVALID as TXFM_TYPE,
        TXFM_TYPE_INVALID as TXFM_TYPE,
        TXFM_TYPE_INVALID as TXFM_TYPE,
    ],
];

pub static av1_txfm_stage_num_list: [i8; 12] = [4, 6, 8, 10, 12, 7, 8, 10, 1, 1, 1, 1];

pub extern "C-unwind" fn av1_range_check_buf(
    _stage: i32,
    _input: *const i32,
    _buf: *const i32,
    _size: i32,
    _bit: i8,
) {
}

pub(crate) static NewSqrt2: i32 = 5793;

pub(crate) static cos_bit_min: i32 = 10;

#[inline]
pub(crate) fn cospi_slice(n: i32) -> &'static [i32; 64] {
    &av1_cospi_arr_data[(n - cos_bit_min) as usize]
}

#[inline]
pub(crate) fn sinpi_slice(n: i32) -> &'static [i32; 5] {
    &av1_sinpi_arr_data[(n - cos_bit_min) as usize]
}

#[inline]
pub(crate) extern "C-unwind" fn cospi_arr(n: i32) -> *const i32 {
    cospi_slice(n).as_ptr()
}

#[inline]
pub(crate) fn flip_cfg(tx_type: TX_TYPE) -> (i32, i32) {
    match i32::from(tx_type) {
        0..=3 | 9..=13 => (0, 0),
        4 | 8 | 14 => (1, 0),
        5 | 7 | 15 => (0, 1),
        6 => (1, 1),
        _ => {
            c_assert!(
                false,
                c"0",
                c"upstream/aom/av1/common/av1_txfm.h",
                244,
                c"get_flip_cfg"
            );
            (0, 0)
        }
    }
}

// SAFETY: caller guarantees `ud_flip` and `lr_flip` are valid, writable
// pointers to `i32`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_flip_cfg(
    tx_type: TX_TYPE,
    ud_flip: *mut i32,
    lr_flip: *mut i32,
) {
    let (ud, lr) = flip_cfg(tx_type);
    *ud_flip = ud;
    *lr_flip = lr;
}

#[inline]
pub(crate) extern "C-unwind" fn get_rect_tx_log_ratio(col: i32, row: i32) -> i32 {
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
        c_assert!(
            false,
            c"0 && \"Unsupported transform size\"",
            c"upstream/aom/av1/common/av1_txfm.h",
            259,
            c"get_rect_tx_log_ratio"
        );
    } else {
        if row == col * 2 {
            return -1;
        }
        if row == col * 4 {
            return -2;
        }
        c_assert!(
            false,
            c"0 && \"Unsupported transform size\"",
            c"upstream/aom/av1/common/av1_txfm.h",
            263,
            c"get_rect_tx_log_ratio"
        );
    }
    0
}

#[inline]
pub(crate) extern "C-unwind" fn get_txh_idx(tx_size: TX_SIZE) -> i32 {
    tx_size_high_log2[tx_size as usize] - tx_size_high_log2[0]
}

#[inline]
pub(crate) extern "C-unwind" fn get_txw_idx(tx_size: TX_SIZE) -> i32 {
    tx_size_wide_log2[tx_size as usize] - tx_size_wide_log2[0]
}

#[inline]
pub(crate) extern "C-unwind" fn half_btf(w0: i32, in0: i32, w1: i32, in1: i32, bit: i32) -> i32 {
    let result_64 = i64::from(w0) * i64::from(in0) + i64::from(w1) * i64::from(in1);
    let intermediate = result_64 + (1_i64 << (bit - 1));
    (intermediate >> bit) as i32
}

#[inline]
pub(crate) extern "C-unwind" fn range_check_value(value: i32, _bit: i8) -> i32 {
    value
}

// SAFETY: caller guarantees `cfg` is a valid, writable pointer to
// `TXFM_2D_FLIP_CFG`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn set_flip_cfg(tx_type: TX_TYPE, cfg: *mut TXFM_2D_FLIP_CFG) {
    let (ud, lr) = flip_cfg(tx_type);
    (*cfg).ud_flip = ud;
    (*cfg).lr_flip = lr;
}

#[inline]
pub(crate) extern "C-unwind" fn sinpi_arr(n: i32) -> *const i32 {
    sinpi_slice(n).as_ptr()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_shift_array_positive_zero_and_negative_clamping() {
        let mut buf = [0, 1, -1, 7, -7, 8, -8, i32::MAX / 2, i32::MIN / 2];
        let orig = buf;
        round_shift_array(&mut buf, 0);
        assert_eq!(buf, orig);

        let mut pos = [0, 1, -1, 7, -7, 8, -8, 15, -16];
        round_shift_array(&mut pos, 2);
        // (v + 2) >> 2
        assert_eq!(pos, [0, 0, 0, 2, -2, 2, -2, 4, -4]);

        let mut neg = [0, 100, -100, i32::MAX / 2, i32::MIN / 2];
        round_shift_array(&mut neg, -2);
        assert_eq!(neg, [0, 400, -400, i32::MAX, i32::MIN]);
    }

    #[test]
    fn flip_cfg_covers_all_tx_types() {
        for tx_type in 0..TX_TYPES as TX_TYPE {
            let (ud, lr) = flip_cfg(tx_type);
            let expected_ud = i32::from(matches!(
                u32::from(tx_type),
                FLIPADST_DCT | FLIPADST_FLIPADST | FLIPADST_ADST | V_FLIPADST
            ));
            let expected_lr = i32::from(matches!(
                u32::from(tx_type),
                DCT_FLIPADST | FLIPADST_FLIPADST | ADST_FLIPADST | H_FLIPADST
            ));
            assert_eq!((ud, lr), (expected_ud, expected_lr), "tx_type={tx_type}");
        }
    }

    #[test]
    fn half_btf_handles_12bit_stage_extremes_without_overflow() {
        let cospi = cospi_slice(12);
        let max_val = (1_i32 << 19) - 1;
        let min_val = -(1_i32 << 19);
        assert_eq!(
            half_btf(cospi[1], max_val, cospi[1], max_val, 12),
            round_shift(2 * i64::from(cospi[1]) * i64::from(max_val), 12)
        );
        assert_eq!(
            half_btf(-cospi[1], min_val, -cospi[1], min_val, 12),
            round_shift(2 * i64::from(-cospi[1]) * i64::from(min_val), 12)
        );
    }

    #[test]
    fn rect_tx_log_ratio_valid_aspect_ratios() {
        assert_eq!(get_rect_tx_log_ratio(8, 8), 0);
        assert_eq!(get_rect_tx_log_ratio(16, 8), 1);
        assert_eq!(get_rect_tx_log_ratio(32, 8), 2);
        assert_eq!(get_rect_tx_log_ratio(8, 16), -1);
        assert_eq!(get_rect_tx_log_ratio(8, 32), -2);
    }
}
