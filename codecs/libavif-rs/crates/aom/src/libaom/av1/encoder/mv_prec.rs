/*
 * Copyright (c) 2019, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/encoder/mv_prec.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::av1::common::av1_rtcd::av1_nn_predict;
use crate::av1::common::tile_common::{av1_tile_set_col, av1_tile_set_row};
use crate::av1::encoder::cost::av1_prob_cost;
use crate::av1::encoder::types::*;
use crate::types::*;
use libc::{abs, memset};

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
#[inline]
unsafe extern "C-unwind" fn get_msb(n: u32) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !(n != 0 as u32) {
        crate::platform::ferrisma_assert_fail(
            b"n != 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_ports/bitops.h\0" as *const u8 as *const core::ffi::c_char,
            43 as u32,
            (::core::mem::transmute::<[u8; 8], [core::ffi::c_char; 8]>(*b"get_msb\0")).as_ptr(),
        );
    } else {
    };
    return 31 ^ n.leading_zeros() as i32;
}
static mi_size_wide: [u8; 22] = [
    1, 1, 2, 2, 2, 4, 4, 4, 8, 8, 8, 16, 16, 16, 32, 32, 1, 4, 2, 8, 4, 16,
];
static mi_size_high: [u8; 22] = [
    1, 2, 1, 2, 4, 2, 4, 8, 4, 8, 16, 8, 16, 32, 16, 32, 4, 1, 8, 2, 16, 4,
];
static block_size_wide: [u8; 22] = [
    4, 4, 8, 8, 8, 16, 16, 16, 32, 32, 32, 64, 64, 64, 128, 128, 4, 16, 8, 32, 16, 64,
];
static block_size_high: [u8; 22] = [
    4, 8, 4, 8, 16, 8, 16, 32, 16, 32, 64, 32, 64, 128, 64, 128, 16, 4, 32, 8, 64, 16,
];
static subsize_lookup: [[BLOCK_SIZE; 6]; 10] = [
    [
        BLOCK_4X4,
        BLOCK_8X8,
        BLOCK_16X16,
        BLOCK_32X32,
        BLOCK_64X64,
        BLOCK_128X128,
    ],
    [
        BLOCK_INVALID,
        BLOCK_8X4,
        BLOCK_16X8,
        BLOCK_32X16,
        BLOCK_64X32,
        BLOCK_128X64,
    ],
    [
        BLOCK_INVALID,
        BLOCK_4X8,
        BLOCK_8X16,
        BLOCK_16X32,
        BLOCK_32X64,
        BLOCK_64X128,
    ],
    [
        BLOCK_INVALID,
        BLOCK_4X4,
        BLOCK_8X8,
        BLOCK_16X16,
        BLOCK_32X32,
        BLOCK_64X64,
    ],
    [
        BLOCK_INVALID,
        BLOCK_INVALID,
        BLOCK_16X8,
        BLOCK_32X16,
        BLOCK_64X32,
        BLOCK_128X64,
    ],
    [
        BLOCK_INVALID,
        BLOCK_INVALID,
        BLOCK_16X8,
        BLOCK_32X16,
        BLOCK_64X32,
        BLOCK_128X64,
    ],
    [
        BLOCK_INVALID,
        BLOCK_INVALID,
        BLOCK_8X16,
        BLOCK_16X32,
        BLOCK_32X64,
        BLOCK_64X128,
    ],
    [
        BLOCK_INVALID,
        BLOCK_INVALID,
        BLOCK_8X16,
        BLOCK_16X32,
        BLOCK_32X64,
        BLOCK_64X128,
    ],
    [
        BLOCK_INVALID,
        BLOCK_INVALID,
        BLOCK_16X4,
        BLOCK_32X8,
        BLOCK_64X16,
        BLOCK_INVALID,
    ],
    [
        BLOCK_INVALID,
        BLOCK_INVALID,
        BLOCK_4X16,
        BLOCK_8X32,
        BLOCK_16X64,
        BLOCK_INVALID,
    ],
];
#[inline]
unsafe extern "C-unwind" fn get_prob(num: u32, den: u32) -> u8 {
    if cfg!(debug_assertions) as i32 != 0 && !(den != 0 as u32) {
        crate::platform::ferrisma_assert_fail(
            b"den != 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/prob.h\0" as *const u8 as *const core::ffi::c_char,
            101 as u32,
            (::core::mem::transmute::<[u8; 9], [core::ffi::c_char; 9]>(*b"get_prob\0")).as_ptr(),
        );
    } else {
    };
    let p: i32 = (num as u64)
        .wrapping_mul(256 as u64)
        .wrapping_add((den >> 1) as u64)
        .wrapping_div(den as u64) as i32;
    let clipped_prob: i32 = p | 255 - p >> 23 | (p == 0) as i32;
    return clipped_prob as u8;
}
#[inline]
unsafe extern "C-unwind" fn update_cdf(cdf: *mut aom_cdf_prob, val: i8, nsymbs: i32) {
    if cfg!(debug_assertions) as i32 != 0 && !(nsymbs < 17) {
        crate::platform::ferrisma_assert_fail(
            b"nsymbs < 17\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/prob.h\0" as *const u8 as *const core::ffi::c_char,
            111 as u32,
            (::core::mem::transmute::<[u8; 11], [core::ffi::c_char; 11]>(*b"update_cdf\0"))
                .as_ptr(),
        );
    } else {
    };
    let count: i32 = *cdf.offset(nsymbs as isize) as i32;
    let rate: i32 = 4 + (count >> 4) + (nsymbs > 3) as i32;
    let mut i: i32 = 0;
    loop {
        if i < val as i32 {
            let fresh0 = &raw mut *cdf.offset(i as isize);
            *fresh0 = (*fresh0 as i32 + (CDF_PROB_TOP - *cdf.offset(i as isize) as i32 >> rate))
                as aom_cdf_prob;
        } else {
            let fresh1 = &raw mut *cdf.offset(i as isize);
            *fresh1 = (*fresh1 as i32 - (*cdf.offset(i as isize) as i32 >> rate)) as aom_cdf_prob;
        }
        i += 1;
        if !(i < nsymbs - 1) {
            break;
        }
    }
    let fresh2 = &raw mut *cdf.offset(nsymbs as isize);
    *fresh2 = (*fresh2 as i32 + (count < 32) as i32) as aom_cdf_prob;
}
#[inline]
unsafe extern "C-unwind" fn is_intrabc_block(mbmi: *const MB_MODE_INFO) -> i32 {
    return (*mbmi).use_intrabc() as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_inter_block(mbmi: *const MB_MODE_INFO) -> i32 {
    return (is_intrabc_block(mbmi) != 0 || (*mbmi).ref_frame[0] as i32 > INTRA_FRAME as i32)
        as i32;
}
#[inline]
unsafe extern "C-unwind" fn has_second_ref(mbmi: *const MB_MODE_INFO) -> i32 {
    return ((*mbmi).ref_frame[1] as i32 > INTRA_FRAME as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn comp_ref0(ref_idx: i32) -> MV_REFERENCE_FRAME {
    static lut: [MV_REFERENCE_FRAME; 9] = [
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
        BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
    ];
    if cfg!(debug_assertions) as i32 != 0
        && !((::core::mem::size_of::<[MV_REFERENCE_FRAME; 9]>() as usize)
            .wrapping_div(::core::mem::size_of::<MV_REFERENCE_FRAME>() as usize)
            as i32
            == TOTAL_UNIDIR_COMP_REFS as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"NELEMENTS(lut) == TOTAL_UNIDIR_COMP_REFS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            397 as u32,
            (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(*b"comp_ref0\0")).as_ptr(),
        );
    } else {
    };
    return lut[ref_idx as usize];
}
#[inline]
unsafe extern "C-unwind" fn comp_ref1(ref_idx: i32) -> MV_REFERENCE_FRAME {
    static lut: [MV_REFERENCE_FRAME; 9] = [
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ];
    if cfg!(debug_assertions) as i32 != 0
        && !((::core::mem::size_of::<[MV_REFERENCE_FRAME; 9]>() as usize)
            .wrapping_div(::core::mem::size_of::<MV_REFERENCE_FRAME>() as usize)
            as i32
            == TOTAL_UNIDIR_COMP_REFS as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"NELEMENTS(lut) == TOTAL_UNIDIR_COMP_REFS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            413 as u32,
            (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(*b"comp_ref1\0")).as_ptr(),
        );
    } else {
    };
    return lut[ref_idx as usize];
}
#[inline]
extern "C-unwind" fn get_sqr_bsize_idx(bsize: BLOCK_SIZE) -> i32 {
    match bsize as i32 {
        0 => return 0,
        3 => return 1,
        6 => return 2,
        9 => return 3,
        12 => return 4,
        15 => return 5,
        _ => return SQR_BLOCK_SIZES,
    };
}
#[inline]
extern "C-unwind" fn get_partition_subsize(
    bsize: BLOCK_SIZE,
    partition: PARTITION_TYPE,
) -> BLOCK_SIZE {
    if partition as i32 == PARTITION_INVALID as i32 {
        return BLOCK_INVALID;
    } else {
        let sqr_bsize_idx: i32 = get_sqr_bsize_idx(bsize) as i32;
        return (if sqr_bsize_idx >= SQR_BLOCK_SIZES {
            BLOCK_INVALID as i32
        } else {
            subsize_lookup[partition as usize][sqr_bsize_idx as usize] as i32
        }) as BLOCK_SIZE;
    };
}
#[inline]
unsafe extern "C-unwind" fn frame_is_intra_only(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).current_frame.frame_type as i32 == KEY_FRAME as i32
        || (*cm).current_frame.frame_type as i32 == INTRA_ONLY_FRAME as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn get_partition(
    cm: *const AV1_COMMON,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
) -> PARTITION_TYPE {
    let mi_params: *const CommonModeInfoParams = &(*cm).mi_params;
    if mi_row >= (*mi_params).mi_rows || mi_col >= (*mi_params).mi_cols {
        return PARTITION_INVALID as i32 as PARTITION_TYPE;
    }
    let offset: i32 = mi_row * (*mi_params).mi_stride + mi_col;
    let mi: *mut *mut MB_MODE_INFO = ((*mi_params).mi_grid_base).offset(offset as isize);
    let subsize: BLOCK_SIZE = (**mi.offset(0)).bsize;
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8 as *const core::ffi::c_char,
            1786 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"get_partition\0"))
                .as_ptr(),
        );
    } else {
    };
    if subsize as i32 == bsize as i32 {
        return PARTITION_NONE as i32 as PARTITION_TYPE;
    }
    let bhigh: i32 = mi_size_high[bsize as usize] as i32;
    let bwide: i32 = mi_size_wide[bsize as usize] as i32;
    let sshigh: i32 = mi_size_high[subsize as usize] as i32;
    let sswide: i32 = mi_size_wide[subsize as usize] as i32;
    if bsize as i32 > BLOCK_8X8 as i32
        && (mi_row + bwide / 2) < (*mi_params).mi_rows
        && (mi_col + bhigh / 2) < (*mi_params).mi_cols
    {
        let mbmi_right: *const MB_MODE_INFO = *mi.offset((bwide / 2) as isize);
        let mbmi_below: *const MB_MODE_INFO =
            *mi.offset((bhigh / 2 * (*mi_params).mi_stride) as isize);
        if sswide == bwide {
            if sshigh * 4 == bhigh {
                return PARTITION_HORZ_4 as i32 as PARTITION_TYPE;
            }
            if cfg!(debug_assertions) as i32 != 0 && !(sshigh * 2 == bhigh) {
                crate::platform::ferrisma_assert_fail(
                    b"sshigh * 2 == bhigh\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                        as *const core::ffi::c_char,
                    1807 as u32,
                    (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(
                        *b"get_partition\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if (*mbmi_below).bsize as i32 == subsize as i32 {
                return PARTITION_HORZ as i32 as PARTITION_TYPE;
            } else {
                return PARTITION_HORZ_B as i32 as PARTITION_TYPE;
            }
        } else if sshigh == bhigh {
            if sswide * 4 == bwide {
                return PARTITION_VERT_4 as i32 as PARTITION_TYPE;
            }
            if cfg!(debug_assertions) as i32 != 0 && !(sswide * 2 == bwide) {
                crate::platform::ferrisma_assert_fail(
                    b"sswide * 2 == bwide\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                        as *const core::ffi::c_char,
                    1818 as u32,
                    (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(
                        *b"get_partition\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if (*mbmi_right).bsize as i32 == subsize as i32 {
                return PARTITION_VERT as i32 as PARTITION_TYPE;
            } else {
                return PARTITION_VERT_B as i32 as PARTITION_TYPE;
            }
        } else {
            if sswide * 2 != bwide || sshigh * 2 != bhigh {
                return PARTITION_SPLIT as i32 as PARTITION_TYPE;
            }
            if mi_size_wide[(*mbmi_below).bsize as usize] as i32 == bwide {
                return PARTITION_HORZ_A as i32 as PARTITION_TYPE;
            }
            if mi_size_high[(*mbmi_right).bsize as usize] as i32 == bhigh {
                return PARTITION_VERT_A as i32 as PARTITION_TYPE;
            }
            return PARTITION_SPLIT as i32 as PARTITION_TYPE;
        }
    }
    let vert_split: i32 = (sswide < bwide) as i32;
    let horz_split: i32 = (sshigh < bhigh) as i32;
    let split_idx: i32 = vert_split << 1 | horz_split;
    if cfg!(debug_assertions) as i32 != 0 && !(split_idx != 0) {
        crate::platform::ferrisma_assert_fail(
            b"split_idx != 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8 as *const core::ffi::c_char,
            1843 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"get_partition\0"))
                .as_ptr(),
        );
    } else {
    };
    static base_partitions: [PARTITION_TYPE; 4] = [
        PARTITION_INVALID as i32 as PARTITION_TYPE,
        PARTITION_HORZ as i32 as PARTITION_TYPE,
        PARTITION_VERT as i32 as PARTITION_TYPE,
        PARTITION_SPLIT as i32 as PARTITION_TYPE,
    ];
    return base_partitions[split_idx as usize];
}
#[inline]
unsafe extern "C-unwind" fn get_uni_comp_ref_idx(rf: *const MV_REFERENCE_FRAME) -> i8 {
    if *rf.offset(1) as i32 <= INTRA_FRAME as i32 {
        return -1 as i8;
    }
    if (*rf.offset(0) as i32) < BWDREF_FRAME as i32 && *rf.offset(1) as i32 >= BWDREF_FRAME as i32 {
        return -1 as i8;
    }
    let mut ref_idx: i8 = 0 as i8;
    while (ref_idx as i32) < TOTAL_UNIDIR_COMP_REFS as i32 {
        if *rf.offset(0) as i32 == comp_ref0(ref_idx as i32) as i32
            && *rf.offset(1) as i32 == comp_ref1(ref_idx as i32) as i32
        {
            return ref_idx;
        }
        ref_idx += 1;
    }
    return -1 as i8;
}
#[inline]
unsafe extern "C-unwind" fn av1_ref_frame_type(rf: *const MV_REFERENCE_FRAME) -> i8 {
    if *rf.offset(1) as i32 > INTRA_FRAME as i32 {
        let uni_comp_ref_idx: i8 = get_uni_comp_ref_idx(rf) as i8;
        if uni_comp_ref_idx as i32 >= 0 {
            if cfg!(debug_assertions) as i32 != 0
                && !((REF_FRAMES as i32
                    + FWD_REFS as i32 * BWD_REFS as i32
                    + uni_comp_ref_idx as i32)
                    < REF_FRAMES as i32
                        + (FWD_REFS as i32 * BWD_REFS as i32 + TOTAL_UNIDIR_COMP_REFS as i32))
            {
                crate::platform::ferrisma_assert_fail(
                    b"(REF_FRAMES + FWD_REFS * BWD_REFS + uni_comp_ref_idx) < MODE_CTX_REF_FRAMES\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/mvref_common.h\0" as *const u8
                        as *const core::ffi::c_char,
                    118 as u32,
                    (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                        *b"av1_ref_frame_type\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            return (REF_FRAMES as i32 + FWD_REFS as i32 * BWD_REFS as i32 + uni_comp_ref_idx as i32)
                as i8;
        } else {
            return (REF_FRAMES as i32
                + (*rf.offset(0) as i32 - LAST_FRAME as i32)
                + (*rf.offset(1) as i32 - BWDREF_FRAME as i32) * FWD_REFS as i32)
                as i8;
        }
    }
    return *rf.offset(0);
}
#[inline]
unsafe extern "C-unwind" fn av1_cost_symbol(mut p15: aom_cdf_prob) -> i32 {
    p15 = clamp(p15 as i32, 1, CDF_PROB_TOP - 1) as aom_cdf_prob;
    if cfg!(debug_assertions) as i32 != 0 && !(0 < p15 as i32 && (p15 as i32) < 1 << 15) {
        crate::platform::ferrisma_assert_fail(
            b"0 < p15 && p15 < CDF_PROB_TOP\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/cost.h\0" as *const u8 as *const core::ffi::c_char,
            37 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"av1_cost_symbol\0"))
                .as_ptr(),
        );
    } else {
    };
    let shift: i32 = CDF_PROB_BITS - 1 - get_msb(p15 as u32) as i32;
    let prob: i32 = get_prob(((p15 as i32) << shift) as u32, CDF_PROB_TOP as u32) as i32;
    if cfg!(debug_assertions) as i32 != 0 && !(prob >= 128) {
        crate::platform::ferrisma_assert_fail(
            b"prob >= 128\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/cost.h\0" as *const u8 as *const core::ffi::c_char,
            40 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"av1_cost_symbol\0"))
                .as_ptr(),
        );
    } else {
    };
    return av1_prob_cost[(prob - 128) as usize] as i32 + shift * (1 << AV1_PROB_COST_SHIFT);
}
#[inline]
extern "C-unwind" fn get_mi_ext_idx(
    mi_row: i32,
    mi_col: i32,
    mi_alloc_bsize: BLOCK_SIZE,
    mbmi_ext_stride: i32,
) -> i32 {
    let mi_ext_size_1d: i32 = mi_size_wide[mi_alloc_bsize as usize] as i32;
    let mi_ext_row: i32 = mi_row / mi_ext_size_1d;
    let mi_ext_col: i32 = mi_col / mi_ext_size_1d;
    return mi_ext_row * mbmi_ext_stride + mi_ext_col;
}
#[inline]
unsafe extern "C-unwind" fn av1_get_mv_joint(mv: *const MV) -> MV_JOINT_TYPE {
    return (((*mv).col != 0) as i32 | (((*mv).row != 0) as i32) << 1) as MV_JOINT_TYPE;
}
#[inline]
extern "C-unwind" fn av1_mv_class_base(c: MV_CLASS_TYPE) -> i32 {
    return if c as i32 != 0 {
        CLASS0_SIZE << c as i32 + 2
    } else {
        0
    };
}
#[inline]
unsafe extern "C-unwind" fn av1_log_in_base_2(n: u32) -> u8 {
    return (if n == 0 as u32 { 0 } else { get_msb(n) }) as u8;
}
#[inline]
unsafe extern "C-unwind" fn av1_get_mv_class(z: i32, offset: *mut i32) -> MV_CLASS_TYPE {
    if cfg!(debug_assertions) as i32 != 0 && !(z >= 0) {
        crate::platform::ferrisma_assert_fail(
            b"z >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodemv.h\0" as *const u8 as *const core::ffi::c_char,
            68 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"av1_get_mv_class\0"))
                .as_ptr(),
        );
    } else {
    };
    let c: MV_CLASS_TYPE = av1_log_in_base_2((z >> 3) as u32);
    if cfg!(debug_assertions) as i32 != 0 && !(c as i32 <= MV_CLASS_10 as i32) {
        crate::platform::ferrisma_assert_fail(
            b"c <= MV_CLASS_10\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodemv.h\0" as *const u8 as *const core::ffi::c_char,
            70 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"av1_get_mv_class\0"))
                .as_ptr(),
        );
    } else {
    };
    if !offset.is_null() {
        *offset = z - av1_mv_class_base(c);
    }
    return c;
}
pub const NUM_LOGITS: i32 = 1;
static av1_mv_prec_mean: [f32; 18] = [
    143.67358891063745f32,
    141.6251917346238f32,
    0.36313633945679064f32,
    0.0028162791958822085f32,
    0.000484820537626698f32,
    0.002769969388939025f32,
    0.0f32,
    0.00031274626720947577f32,
    0.00020578555375160075f32,
    0.0007075246732697733f32,
    0.000539641029909925f32,
    0.0013939401375906984f32,
    4.985394760423499f32,
    4.985394760423499f32,
    4.9992148717283085f32,
    5.143739822380163f32,
    5.518483124004564f32,
    87.63597847427077f32,
];
static av1_mv_prec_std: [f32; 18] = [
    66.86256140247244f32,
    68.04472572607503f32,
    13.23247674430399f32,
    0.0029123438396921955f32,
    0.0015331406169374737f32,
    0.0029149813096313775f32,
    1.0f32,
    0.00047501102871357813f32,
    0.00030025962993117947f32,
    0.0009861163580391207f32,
    0.0012157593528004055f32,
    0.002004954948490521f32,
    6.539447500484038f32,
    6.539447500484038f32,
    6.396589058279465f32,
    3.4870155874262516f32,
    3.8911353973740535f32,
    112.07985259573601f32,
];
static av1_mv_prec_nn_weights_layer_0: [f32; 576] = [
    -0.13008492159557145f32,
    -0.1483527373474774f32,
    0.08112076098858864f32,
    -0.9582568679627453f32,
    -0.34794757171071206f32,
    0.6465225723304947f32,
    0.0f32,
    0.06754171885839604f32,
    0.27156803620541214f32,
    0.10635231245664407f32,
    -0.031183926995968583f32,
    0.048122572260291f32,
    -0.19498534230045128f32,
    -0.2614116319273316f32,
    -0.3223762845136331f32,
    -1.2063368350609205f32,
    -0.523333556911706f32,
    1.075632260890728f32,
    0.48989726814387946f32,
    -0.34816466111070477f32,
    0.41668357610256473f32,
    -1.0973562848791671f32,
    0.04183921854389494f32,
    -0.9123815389260476f32,
    0.0f32,
    0.859965047744027f32,
    0.1962095804679813f32,
    0.2606564339077058f32,
    0.26695868715184895f32,
    0.5319308568326692f32,
    -0.23717505799723165f32,
    -0.43127224481782567f32,
    -0.3214545776203726f32,
    0.5850852241402176f32,
    -0.26705531612587813f32,
    -0.5786016766610093f32,
    0.9360519909983003f32,
    0.20771329289016555f32,
    -0.027614159544811823f32,
    -1.175022807046164f32,
    -0.07578967497693835f32,
    0.6890172485324256f32,
    0.0f32,
    -0.008008338164988263f32,
    -0.08064800010158935f32,
    -0.22606910981666667f32,
    0.4541586669210879f32,
    0.07731527661370792f32,
    -0.6744475941247964f32,
    -0.2625842448396184f32,
    1.7018613444303785f32,
    -0.08622229073162656f32,
    0.041858142814941275f32,
    -0.24575964090386415f32,
    -0.046626044730994964f32,
    0.7608713064175202f32,
    -0.23330119070907146f32,
    -0.10115510984500826f32,
    0.9722537349192069f32,
    0.11718554254290829f32,
    0.0f32,
    0.2075123446014759f32,
    0.09465167310768637f32,
    0.7609896851963016f32,
    0.4441038581385328f32,
    0.26064144727430955f32,
    -0.14678625366485035f32,
    -0.03597014452200524f32,
    0.3128680867196166f32,
    1.102496797385966f32,
    0.06642253233084111f32,
    -1.2665494483407629f32,
    0.09049412632000911f32,
    -1.1160621999565095f32,
    0.043420275255913035f32,
    -0.8811412259978966f32,
    0.21076234632287777f32,
    0.16571534463543866f32,
    0.0f32,
    -0.7324075176473275f32,
    -0.3677622514459495f32,
    0.3273532243056415f32,
    0.22922161936797775f32,
    0.8204766691058087f32,
    0.02982161033720488f32,
    0.5266419954188112f32,
    -1.0032154963302191f32,
    0.7007602969763729f32,
    0.37196355167990885f32,
    -0.7608579453228548f32,
    0.08568111584781847f32,
    0.07011061059123677f32,
    0.3233263598082507f32,
    -0.08249928295410253f32,
    0.08220165761319252f32,
    0.22148722752246794f32,
    0.0f32,
    0.6122392701743506f32,
    -0.26429838296378333f32,
    0.31958081620005463f32,
    -0.006027177397853826f32,
    -0.3088310785887994f32,
    -0.5436192046707807f32,
    -0.011080356757423306f32,
    0.12632650770008413f32,
    -0.45097913215234525f32,
    1.8008072867127298f32,
    -0.7630029654575501f32,
    -0.4054774329826579f32,
    0.40386074452544535f32,
    -0.18541426257453025f32,
    0.2444879765079863f32,
    -0.6216724756115081f32,
    0.27030299321302f32,
    0.0f32,
    -0.6835848952967989f32,
    -0.7914184320964815f32,
    -0.6761595019582928f32,
    -1.009565565604081f32,
    -0.1904242439353305f32,
    0.4463417126318631f32,
    0.6025503823452971f32,
    0.5149990860115566f32,
    1.0242970663937634f32,
    0.037947306826401385f32,
    0.07039339786212848f32,
    0.14273796789711987f32,
    0.168103961425691f32,
    1.6596066376811978f32,
    0.19321092229384657f32,
    -0.3710750388148514f32,
    -0.01717015559410288f32,
    0.0f32,
    0.3005688477942597f32,
    0.23877080653829577f32,
    0.2718594552971173f32,
    0.3885402571589898f32,
    0.32999531945669247f32,
    -0.6134460954213243f32,
    -0.13972265462799183f32,
    -0.07180089575716991f32,
    -1.014572598188105f32,
    0.0717207322809836f32,
    0.34896157745155615f32,
    -0.27127687591403f32,
    -0.5058651212773623f32,
    -1.5442435628306925f32,
    -0.6399784724734707f32,
    0.6274301429074947f32,
    -0.4645750072767051f32,
    0.0f32,
    -0.2406726815244178f32,
    -0.06321214115916597f32,
    0.312856714253404f32,
    0.16459514124116134f32,
    0.3993579604809623f32,
    -0.15232044351561913f32,
    -0.5613743948568469f32,
    0.7219801372223262f32,
    0.2936857469624009f32,
    0.7823466656034087f32,
    -0.12416947814098349f32,
    -0.36413756654028345f32,
    -0.07992098796866462f32,
    -0.7395722879842416f32,
    0.8639913543220514f32,
    -0.311931773757945f32,
    -1.7308240470400613f32,
    0.0f32,
    0.394499716712104f32,
    0.6511462819539963f32,
    -0.0722425275974144f32,
    0.13490818194661386f32,
    0.055319135836378035f32,
    0.15389577508097013f32,
    0.28958598328870605f32,
    -0.14608429470539772f32,
    0.09488817462478298f32,
    -0.17231294096622088f32,
    0.6721115415911466f32,
    -0.05664621150536103f32,
    0.03291799673669331f32,
    0.02845382711057482f32,
    -0.9953563446999164f32,
    -0.17994298220605923f32,
    0.6560824519337476f32,
    0.0f32,
    -0.30990646375917935f32,
    0.17215517202874f32,
    0.2026816225170481f32,
    0.22011958747715601f32,
    0.3562520768889686f32,
    -0.18436559057189175f32,
    0.1733377147302066f32,
    0.02818276995640877f32,
    -0.29703005574859076f32,
    -0.3310652639215064f32,
    -1.6091173258529277f32,
    0.45461585790028003f32,
    -0.5078643334592593f32,
    -0.338997374732338f32,
    0.4688619590359733f32,
    0.627099126828289f32,
    -0.5249801376494249f32,
    0.0f32,
    0.34465498218272883f32,
    0.009891680630908135f32,
    -0.27244020967349f32,
    0.05404589867626979f32,
    -0.06220329325739666f32,
    -0.13365376464759104f32,
    -0.13098573553512366f32,
    0.11434198976289106f32,
    0.6740951247574676f32,
    1.3381727185724581f32,
    -1.4865773213251936f32,
    0.05809898701966341f32,
    0.25380780261023456f32,
    1.2716367496512722f32,
    0.1768290070780598f32,
    -0.07554828135356352f32,
    0.8180570085344856f32,
    0.0f32,
    1.0788448980077463f32,
    0.0651938742459459f32,
    0.3807672030015587f32,
    0.6144792680268445f32,
    0.011660612214908059f32,
    -0.018306023765580288f32,
    0.44140813809926516f32,
    -0.13411994195502386f32,
    0.15920368955127778f32,
    -0.19382358417849888f32,
    -0.08802147969690055f32,
    -0.019731052733814477f32,
    0.1104744229169665f32,
    -0.195834419735958f32,
    -0.5005295046454347f32,
    -0.17041241868229032f32,
    -0.471942117351489f32,
    0.0f32,
    -0.3599073304761372f32,
    -0.2745532782968519f32,
    -0.8323064841106417f32,
    -0.88355885384943f32,
    -0.02826466859020679f32,
    0.06977870308805256f32,
    0.11926112095374196f32,
    1.367382707959643f32,
    -0.06119843162964051f32,
    -0.5331395268889569f32,
    -1.2155531584240624f32,
    -0.01896651779524327f32,
    0.10591845408571081f32,
    -0.010632842156504733f32,
    0.6150787968629282f32,
    -0.4191690185896091f32,
    -0.9961718918346271f32,
    0.0f32,
    0.23370364516013867f32,
    0.4156033072362998f32,
    0.1261005546633433f32,
    0.0812413884532226f32,
    -0.008894337353937203f32,
    0.07984447025056046f32,
    -0.1258098052766725f32,
    -0.40245475467767916f32,
    1.78188906675019f32,
    -1.1544387954232302f32,
    -0.41768781481273387f32,
    0.6791211165341995f32,
    -0.4175127856183446f32,
    -0.07353219159767788f32,
    -0.2888813577574072f32,
    -0.7107767892597061f32,
    -1.0450031091195449f32,
    0.0f32,
    -0.9221599545079143f32,
    -0.6747876356740621f32,
    0.30241454354872105f32,
    0.4924965303373908f32,
    -0.14042722740054084f32,
    0.27744210409350445f32,
    -0.14788270997426836f32,
    -0.9081467469237995f32,
    -0.04513115674995093f32,
    -0.5254168669125793f32,
    -0.6999012037974789f32,
    0.434661246306547f32,
    -0.7193303957246092f32,
    -0.9117952623409744f32,
    -1.5097267865916142f32,
    -0.20779888103770922f32,
    0.4935562480901218f32,
    0.0f32,
    0.18303393908923593f32,
    0.34753722677570037f32,
    0.29291001533177663f32,
    0.3832351878354224f32,
    0.3295194956120599f32,
    -0.32398033003617527f32,
    -0.31570906736433746f32,
    0.23657779050372962f32,
    0.9510794465234161f32,
    -0.5122243902568278f32,
    0.08652112725315658f32,
    0.2246634353717998f32,
    -0.9032595595582497f32,
    -0.8936484034533545f32,
    0.6012969720865752f32,
    -0.6454216646117924f32,
    -1.1753786049658332f32,
    0.0f32,
    -0.4360545677728656f32,
    -0.6586237455328507f32,
    -0.34347301697886656f32,
    -0.8909724651992144f32,
    -0.24378721818350263f32,
    0.6179733359297576f32,
    0.0661661181742234f32,
    -0.14120142044993794f32,
    -0.07732699885498932f32,
    1.0221355882357506f32,
    0.44514798994115284f32,
    -0.7371569579959046f32,
    -0.7212499572378936f32,
    0.7453626921081045f32,
    0.5478757761345768f32,
    -0.39411232789985384f32,
    0.7200542656743857f32,
    0.0f32,
    -0.11790869453118827f32,
    -0.12317030713581928f32,
    -0.4207902738133338f32,
    0.15895105878327986f32,
    0.304261777102111f32,
    0.11450744587017621f32,
    -0.11470709991317944f32,
    0.5949222371739038f32,
    0.6549518619412444f32,
    -0.24390606570422838f32,
    -0.4212796009440803f32,
    -0.6269666206320964f32,
    -0.5421193969807078f32,
    -0.12297772128652287f32,
    0.021517257619930424f32,
    0.25462855095544523f32,
    -0.22107798187348246f32,
    0.0f32,
    0.5204516300095662f32,
    0.2837402841862462f32,
    0.11310823283285916f32,
    0.8944351685018025f32,
    0.17487203235834015f32,
    -0.5271221928634433f32,
    -0.19516594503423199f32,
    0.452456617580365f32,
    1.2456272242706414f32,
    0.24166615894862817f32,
    0.09411429305204502f32,
    -0.2730072283327243f32,
    -0.8129383770918172f32,
    -0.24093254193486136f32,
    0.5696499174142177f32,
    -0.11110805836073044f32,
    -0.3968204166235694f32,
    0.0f32,
    -0.04388165369378549f32,
    -0.005631266017272595f32,
    -0.02574211858479705f32,
    0.06230399626660669f32,
    0.17677671232932785f32,
    0.5172871274400965f32,
    0.4919150085620063f32,
    -1.597656637582941f32,
    0.02415185715719143f32,
    -0.17945446376668306f32,
    -0.39340600199798886f32,
    0.25013205256886845f32,
    0.05972330340308685f32,
    0.1359911505596489f32,
    -0.02341033271820833f32,
    0.15726074644063684f32,
    0.47512625913020357f32,
    0.0f32,
    0.7327341664835779f32,
    -0.3689092312320013f32,
    0.4571824787436036f32,
    0.6215465537945456f32,
    0.0944111296842023f32,
    -0.12571956176607574f32,
    -0.2507235674395462f32,
    -0.09579602654351593f32,
    1.4463357293728496f32,
    0.749153535856049f32,
    -0.5553955120807588f32,
    -0.09622771929369946f32,
    -0.2598697420394813f32,
    -0.964691815299676f32,
    -0.8289963178173902f32,
    0.7112949291983329f32,
    -0.8667009730492162f32,
    0.0f32,
    -0.48698304169042794f32,
    -0.18786095669893707f32,
    -0.11425249263203247f32,
    -0.3693391011684809f32,
    0.09933145842585253f32,
    0.2568559685298844f32,
    0.7048512233651738f32,
    0.6056238412407038f32,
    -0.4355558119826642f32,
    0.17318931883915484f32,
    0.6481333496429564f32,
    -0.45728823054344486f32,
    -0.006325004538589701f32,
    0.45609864075494927f32,
    -0.6199385981116988f32,
    0.035105808783046165f32,
    0.1203147963894839f32,
    0.0f32,
    0.383402190836527f32,
    0.048429009055370106f32,
    0.5887186439275204f32,
    -0.20538767641607814f32,
    -0.031237879611002117f32,
    0.3140759860883231f32,
    0.24447070584999556f32,
    0.7271263905705878f32,
    0.8432799162434237f32,
    -0.11530577554199217f32,
    -0.7781023892314718f32,
    0.05359488822710336f32,
    0.5624870388700809f32,
    0.5134656523208906f32,
    0.18304041423438375f32,
    -0.04237421156328257f32,
    -0.20759809886942207f32,
    0.0f32,
    -0.06249337454975615f32,
    0.10081284533873777f32,
    0.3894374350259183f32,
    1.518217777528342f32,
    -0.9100037950171563f32,
    0.17796906121831477f32,
    -0.2892167255357892f32,
    0.6117902467884032f32,
    0.13332120964959573f32,
    -0.3487155932849374f32,
    -0.32920583745734694f32,
    0.08242631209809854f32,
    -0.24920225708110588f32,
    0.8401757259392635f32,
    0.11729108681358365f32,
    0.11222925752499184f32,
    -0.027078490721459958f32,
    0.0f32,
    0.726132375517389f32,
    0.72220359881096f32,
    0.5721582611845177f32,
    0.15139162075524315f32,
    0.6676549461551197f32,
    -0.321449586554697f32,
    -0.10141104515219895f32,
    -0.09711123988777906f32,
    0.9623356184776928f32,
    -0.7941822373167173f32,
    -0.9373923554119346f32,
    0.4573241832354059f32,
    -0.42029139056126147f32,
    0.2675223459380999f32,
    -0.5487300191551386f32,
    0.2236621891916084f32,
    0.11692039230044018f32,
    0.0f32,
    0.1758399202780961f32,
    0.676447587678781f32,
    0.5945412815881029f32,
    0.5669863357359594f32,
    0.8433565415303922f32,
    -0.30300550790708036f32,
    -0.43332881999693673f32,
    -0.4996522695731392f32,
    -0.2084930815451962f32,
    0.27765278702463786f32,
    1.0886848763946915f32,
    -0.0739433655813831f32,
    -0.4762801579229192f32,
    -0.2490825339320731f32,
    -1.8820479350439439f32,
    -0.4251592225775914f32,
    -0.3992922365484464f32,
    0.0f32,
    0.19598917760218867f32,
    0.4860238022746914f32,
    0.3364528828641281f32,
    0.3350950865226741f32,
    0.2773654548632006f32,
    -0.30547262140782566f32,
    0.028649620490728344f32,
    -0.11763407628280315f32,
    0.6237318502627169f32,
    -0.3958952632477945f32,
    0.14797171297835243f32,
    0.45821729624747465f32,
    -0.8687137170773626f32,
    0.06989667196937126f32,
    -0.5752606929478727f32,
    0.16986945686358412f32,
    0.6925071596817824f32,
    0.0f32,
    0.4991250796183003f32,
    0.03424654896322111f32,
    0.6153698611882319f32,
    0.5070872444849457f32,
    0.43615747516328135f32,
    -0.7870352838659244f32,
    -0.6424101231965247f32,
    -0.7005774876651399f32,
    0.79983115431488f32,
    0.15720357955596242f32,
    -1.408372612176309f32,
    -0.039294695217213765f32,
    0.6979415372962309f32,
    0.27403316751965656f32,
    1.2844596102619275f32,
    -0.2781534150257364f32,
    0.3248437714908865f32,
    0.0f32,
    0.4364362371752831f32,
    -0.2548580911485434f32,
    -0.19578001373349452f32,
    -0.04597194387828005f32,
    -0.010035156855533233f32,
    0.0415941475251266f32,
    0.07929549739797387f32,
    -0.060629652912508866f32,
    0.5977303008711333f32,
    -1.4404008068066554f32,
    0.8555694790197376f32,
    -0.03693438534401856f32,
    0.17761411164512408f32,
    -0.11858304304109235f32,
    -1.4241324353471327f32,
    0.1533849765389186f32,
    0.7650643783126995f32,
    0.0f32,
    -0.0639949379280401f32,
    0.4288617817939563f32,
    0.4235508646885404f32,
    0.3419843254383798f32,
    -0.015992360660098768f32,
    -0.773247697505441f32,
    -0.4908452922015917f32,
    0.9868134897291486f32,
    -0.5078689994742608f32,
    1.05632043744864f32,
    -0.38867419409275117f32,
    -0.0065547696858664194f32,
    -0.3056003173415037f32,
    -0.333762331930102f32,
    0.4459671174011671f32,
    0.08219092584580244f32,
    -0.08099158579518179f32,
    0.0f32,
    -0.1568180656346373f32,
    -0.061962372393910135f32,
    0.14065868174859464f32,
    -0.055925712798972765f32,
    0.05136117465820622f32,
    0.0907831030477633f32,
    0.19518110495319604f32,
    -0.7470794578145956f32,
    1.5945999734733545f32,
    -0.4351697502345834f32,
    -0.33253649399571805f32,
];
static av1_mv_prec_nn_bias_layer_0: [f32; 32] = [
    -0.651213833993862f32,
    -1.1243309933417809f32,
    -0.2123880023097051f32,
    0.23095477452877616f32,
    -0.6668057665893545f32,
    0.3082268148379634f32,
    -0.3344916753975844f32,
    -0.20920185606857844f32,
    0.6057933917964854f32,
    0.5031857662559803f32,
    -1.5380096313468152f32,
    -0.4457245344804041f32,
    1.82368055812373f32,
    0.7973912064077963f32,
    0.25706500555622913f32,
    0.1394695119825382f32,
    0.4508811973450553f32,
    -0.5408959545111782f32,
    1.064829233697863f32,
    0.3733268644246235f32,
    1.1173169029905483f32,
    -0.2012817466400134f32,
    -0.16628447748302294f32,
    1.3086000088940826f32,
    0.7267092979664235f32,
    -0.9097857006590555f32,
    -0.7564259343863077f32,
    -0.49844128036716173f32,
    -0.4675729246975423f32,
    -0.03626154526362181f32,
    -0.41957330902404616f32,
    -0.9658160514319954f32,
];
static av1_mv_prec_nn_weights_layer_1: [f32; 32] = [
    1.5017296484510276f32,
    1.044216918060133f32,
    -1.066541411740906f32,
    -0.7762965171172661f32,
    -0.9814396609661653f32,
    0.9334065847340715f32,
    0.7117244268817873f32,
    -0.7695942296628597f32,
    0.7892157680137047f32,
    -0.5786309358654476f32,
    -2.4444494892027264f32,
    1.1666759262637185f32,
    -0.9699580532370483f32,
    0.5849682956422552f32,
    -1.0372272986941953f32,
    -0.5005014627824439f32,
    1.1816204711740521f32,
    -1.2204867615892114f32,
    0.4510263977504913f32,
    0.35567865078585165f32,
    -0.7811389330738839f32,
    -0.6643977800301099f32,
    -0.6283287371705794f32,
    0.790873821018048f32,
    0.8861643352684585f32,
    0.6438840651522237f32,
    0.6677191546466089f32,
    0.9703715021995785f32,
    1.250893534236489f32,
    0.7733742028067933f32,
    -1.249673977776904f32,
    -1.2890127265725608f32,
];
static av1_mv_prec_nn_bias_layer_1: [f32; 1] = [-0.341771735378258f32];
static mut av1_mv_prec_dnn_config: NN_CONFIG = {
    let init = NN_CONFIG {
        num_inputs: NUM_DNN_FEATURES,
        num_outputs: NUM_LOGITS,
        num_hidden_layers: NUM_DNN_LAYERS,
        num_hidden_nodes: [MV_PREC_LAYER_SIZE_0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        weights: [
            core::ptr::addr_of!(av1_mv_prec_nn_weights_layer_0).cast::<f32>(),
            core::ptr::addr_of!(av1_mv_prec_nn_weights_layer_1).cast::<f32>(),
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
        ],
        bias: [
            core::ptr::addr_of!(av1_mv_prec_nn_bias_layer_0).cast::<f32>(),
            core::ptr::addr_of!(av1_mv_prec_nn_bias_layer_1).cast::<f32>(),
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
        ],
    };
    init
};
#[inline]
unsafe extern "C-unwind" fn av1_frame_allows_smart_mv(cpi: *const AV1_COMP) -> i32 {
    let gf_group_index: i32 = (*cpi).gf_frame_index as i32;
    let gf_update_type: i32 = (*(*cpi).ppi).gf_group.update_type[gf_group_index as usize] as i32;
    return (frame_is_intra_only(&(*cpi).common) == 0
        && !(gf_update_type == INTNL_OVERLAY_UPDATE as i32
            || gf_update_type == OVERLAY_UPDATE as i32)) as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_set_high_precision_mv(
    cpi: *mut AV1_COMP,
    allow_high_precision_mv: i32,
    cur_frame_force_integer_mv: i32,
) {
    let mv_costs: *mut MvCosts = (*cpi).td.mb.mv_costs;
    if mv_costs.is_null() {
        return;
    }
    (*cpi).common.features.allow_high_precision_mv =
        allow_high_precision_mv != 0 && cur_frame_force_integer_mv == 0;
    let copy_hp: i32 = (*cpi).common.features.allow_high_precision_mv as i32;
    (*mv_costs).nmv_cost[0] = &raw mut *(*((*mv_costs).nmv_cost_alloc).as_mut_ptr().offset(0))
        .as_mut_ptr()
        .offset(MV_MAX as isize) as *mut i32;
    (*mv_costs).nmv_cost[1] = &raw mut *(*((*mv_costs).nmv_cost_alloc).as_mut_ptr().offset(1))
        .as_mut_ptr()
        .offset(MV_MAX as isize) as *mut i32;
    (*mv_costs).nmv_cost_hp[0] = &raw mut *(*((*mv_costs).nmv_cost_hp_alloc).as_mut_ptr().offset(0))
        .as_mut_ptr()
        .offset(MV_MAX as isize) as *mut i32;
    (*mv_costs).nmv_cost_hp[1] = &raw mut *(*((*mv_costs).nmv_cost_hp_alloc).as_mut_ptr().offset(1))
        .as_mut_ptr()
        .offset(MV_MAX as isize) as *mut i32;
    (*mv_costs).mv_cost_stack = if copy_hp != 0 {
        ((*mv_costs).nmv_cost_hp).as_mut_ptr()
    } else {
        ((*mv_costs).nmv_cost).as_mut_ptr()
    };
}
#[inline]
unsafe extern "C-unwind" fn get_ref_mv_for_mv_stats(
    mbmi: *const MB_MODE_INFO,
    mbmi_ext_frame: *const MB_MODE_INFO_EXT_FRAME,
    ref_idx: i32,
) -> int_mv {
    let mut ref_mv_idx: i32 = (*mbmi).ref_mv_idx() as i32;
    if (*mbmi).mode as i32 == NEAR_NEWMV as i32 || (*mbmi).mode as i32 == NEW_NEARMV as i32 {
        if cfg!(debug_assertions) as i32 != 0 && has_second_ref(mbmi) == 0 {
            crate::platform::ferrisma_assert_fail(
                b"has_second_ref(mbmi)\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/mv_prec.c\0" as *const u8 as *const core::ffi::c_char,
                26 as u32,
                (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                    *b"get_ref_mv_for_mv_stats\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        ref_mv_idx += 1;
    }
    let ref_frames: *const MV_REFERENCE_FRAME = ((*mbmi).ref_frame).as_ptr();
    let ref_frame_type: i8 = av1_ref_frame_type(ref_frames) as i8;
    let curr_ref_mv_stack: *const CANDIDATE_MV = ((*mbmi_ext_frame).ref_mv_stack).as_ptr();
    if *ref_frames.offset(1) as i32 > INTRA_FRAME as i32 {
        if cfg!(debug_assertions) as i32 != 0 && !(ref_idx == 0 || ref_idx == 1) {
            crate::platform::ferrisma_assert_fail(
                b"ref_idx == 0 || ref_idx == 1\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/mv_prec.c\0" as *const u8 as *const core::ffi::c_char,
                35 as u32,
                (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                    *b"get_ref_mv_for_mv_stats\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        return if ref_idx != 0 {
            (*curr_ref_mv_stack.offset(ref_mv_idx as isize)).comp_mv
        } else {
            (*curr_ref_mv_stack.offset(ref_mv_idx as isize)).this_mv
        };
    }
    if cfg!(debug_assertions) as i32 != 0 && !(ref_idx == 0) {
        crate::platform::ferrisma_assert_fail(
            b"ref_idx == 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/mv_prec.c\0" as *const u8 as *const core::ffi::c_char,
            40 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"get_ref_mv_for_mv_stats\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return if ref_mv_idx < (*mbmi_ext_frame).ref_mv_count as i32 {
        (*curr_ref_mv_stack.offset(ref_mv_idx as isize)).this_mv
    } else {
        (*mbmi_ext_frame).global_mvs[ref_frame_type as usize]
    };
}
#[inline]
unsafe extern "C-unwind" fn get_symbol_cost(cdf: *const aom_cdf_prob, symbol: i32) -> i32 {
    let cur_cdf: aom_cdf_prob =
        (CDF_PROB_TOP - *cdf.offset(symbol as isize) as i32) as aom_cdf_prob;
    let prev_cdf: aom_cdf_prob = (if symbol != 0 {
        CDF_PROB_TOP - *cdf.offset((symbol - 1) as isize) as i32
    } else {
        0
    }) as aom_cdf_prob;
    let p15: aom_cdf_prob = (if cur_cdf as i32 - prev_cdf as i32 > 4 {
        cur_cdf as i32 - prev_cdf as i32
    } else {
        4
    }) as aom_cdf_prob;
    return av1_cost_symbol(p15);
}
#[inline]
unsafe extern "C-unwind" fn keep_one_comp_stat(
    mv_stats: *mut MV_STATS,
    comp_val: i32,
    comp_idx: i32,
    cpi: *const AV1_COMP,
    rates: *mut i32,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !(comp_val != 0) {
        crate::platform::ferrisma_assert_fail(
            b"comp_val != 0 && \"mv component should not have zero value!\"\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/mv_prec.c\0" as *const u8 as *const core::ffi::c_char,
            57 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"keep_one_comp_stat\0"))
                .as_ptr(),
        );
    } else {
    };
    let sign: i32 = (comp_val < 0) as i32;
    let mag: i32 = if sign != 0 { -comp_val } else { comp_val };
    let mag_minus_1: i32 = mag - 1;
    let mut offset: i32 = 0;
    let mv_class: i32 = av1_get_mv_class(mag_minus_1, &raw mut offset) as i32;
    let int_part: i32 = offset >> 3;
    let frac_part: i32 = offset >> 1 & 3;
    let high_part: i32 = offset & 1;
    let use_hp: i32 = (*cpi).common.features.allow_high_precision_mv as i32;
    let mut r_idx: i32 = 0;
    let x: *const MACROBLOCK = &(*cpi).td.mb;
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let ec_ctx: *mut FRAME_CONTEXT = (*xd).tile_ctx;
    let nmvc: *mut nmv_context = &raw mut (*ec_ctx).nmvc;
    let mvcomp_ctx: *mut nmv_component = ((*nmvc).comps).as_mut_ptr();
    let cur_mvcomp_ctx: *mut nmv_component =
        &raw mut *mvcomp_ctx.offset(comp_idx as isize) as *mut nmv_component;
    let sign_cdf: *mut aom_cdf_prob = ((*cur_mvcomp_ctx).sign_cdf).as_mut_ptr();
    let class_cdf: *mut aom_cdf_prob = ((*cur_mvcomp_ctx).classes_cdf).as_mut_ptr();
    let class0_cdf: *mut aom_cdf_prob = ((*cur_mvcomp_ctx).class0_cdf).as_mut_ptr();
    let bits_cdf: *mut [aom_cdf_prob; 3] =
        ((*cur_mvcomp_ctx).bits_cdf).as_mut_ptr() as *mut [aom_cdf_prob; 3];
    let frac_part_cdf: *mut aom_cdf_prob = if mv_class != 0 {
        ((*cur_mvcomp_ctx).fp_cdf).as_mut_ptr()
    } else {
        ((*cur_mvcomp_ctx).class0_fp_cdf[int_part as usize]).as_mut_ptr()
    };
    let high_part_cdf: *mut aom_cdf_prob = if mv_class != 0 {
        ((*cur_mvcomp_ctx).hp_cdf).as_mut_ptr()
    } else {
        ((*cur_mvcomp_ctx).class0_hp_cdf).as_mut_ptr()
    };
    let sign_rate: i32 = get_symbol_cost(sign_cdf, sign) as i32;
    let fresh3 = r_idx;
    r_idx = r_idx + 1;
    *rates.offset(fresh3 as isize) = sign_rate;
    update_cdf(sign_cdf, sign as i8, 2);
    let class_rate: i32 = get_symbol_cost(class_cdf, mv_class) as i32;
    let fresh4 = r_idx;
    r_idx = r_idx + 1;
    *rates.offset(fresh4 as isize) = class_rate;
    update_cdf(class_cdf, mv_class as i8, MV_CLASSES);
    let mut int_bit_rate: i32 = 0;
    if mv_class == MV_CLASS_0 as i32 {
        int_bit_rate = get_symbol_cost(class0_cdf, int_part);
        update_cdf(class0_cdf, int_part as i8, CLASS0_SIZE);
    } else {
        let n: i32 = mv_class + CLASS0_BITS - 1;
        let mut i: i32 = 0;
        while i < n {
            int_bit_rate += get_symbol_cost(
                (*bits_cdf.offset(i as isize)).as_mut_ptr(),
                int_part >> i & 1,
            );
            update_cdf(
                (*bits_cdf.offset(i as isize)).as_mut_ptr(),
                (int_part >> i & 1) as i8,
                2,
            );
            i += 1;
        }
    }
    let fresh5 = r_idx;
    r_idx = r_idx + 1;
    *rates.offset(fresh5 as isize) = int_bit_rate;
    let frac_part_rate: i32 = get_symbol_cost(frac_part_cdf, frac_part) as i32;
    let fresh6 = r_idx;
    r_idx = r_idx + 1;
    *rates.offset(fresh6 as isize) = frac_part_rate;
    update_cdf(frac_part_cdf, frac_part as i8, MV_FP_SIZE);
    let high_part_rate: i32 = if use_hp != 0 {
        get_symbol_cost(high_part_cdf, high_part) as i32
    } else {
        0
    };
    if use_hp != 0 {
        update_cdf(high_part_cdf, high_part as i8, 2);
    }
    let fresh7 = r_idx;
    r_idx = r_idx + 1;
    *rates.offset(fresh7 as isize) = high_part_rate;
    (*mv_stats).last_bit_zero += (high_part == 0) as i32;
    (*mv_stats).last_bit_nonzero += high_part;
    let total_rate: i32 = sign_rate + class_rate + int_bit_rate + frac_part_rate + high_part_rate;
    return total_rate;
}
#[inline]
unsafe extern "C-unwind" fn keep_one_mv_stat(
    mv_stats: *mut MV_STATS,
    ref_mv: *const MV,
    cur_mv: *const MV,
    cpi: *const AV1_COMP,
) {
    let x: *const MACROBLOCK = &(*cpi).td.mb;
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let ec_ctx: *mut FRAME_CONTEXT = (*xd).tile_ctx;
    let nmvc: *mut nmv_context = &raw mut (*ec_ctx).nmvc;
    let joint_cdf: *mut aom_cdf_prob = ((*nmvc).joints_cdf).as_mut_ptr();
    let use_hp: i32 = (*cpi).common.features.allow_high_precision_mv as i32;
    let diff: MV = {
        let init = mv {
            row: ((*cur_mv).row as i32 - (*ref_mv).row as i32) as i16,
            col: ((*cur_mv).col as i32 - (*ref_mv).col as i32) as i16,
        };
        init
    };
    let mv_joint: i32 = av1_get_mv_joint(&diff) as i32;
    let hp_diff: MV = diff;
    let hp_mv_joint: i32 = av1_get_mv_joint(&hp_diff) as i32;
    let truncated_diff: MV = {
        let init = mv {
            row: (diff.row as i32 / 2 * 2) as i16,
            col: (diff.col as i32 / 2 * 2) as i16,
        };
        init
    };
    let lp_diff: MV = if use_hp != 0 { truncated_diff } else { diff };
    let lp_mv_joint: i32 = av1_get_mv_joint(&lp_diff) as i32;
    let mv_joint_rate: i32 = get_symbol_cost(joint_cdf, mv_joint) as i32;
    let hp_mv_joint_rate: i32 = get_symbol_cost(joint_cdf, hp_mv_joint) as i32;
    let lp_mv_joint_rate: i32 = get_symbol_cost(joint_cdf, lp_mv_joint) as i32;
    update_cdf(joint_cdf, mv_joint as i8, MV_JOINTS);
    (*mv_stats).total_mv_rate += mv_joint_rate;
    (*mv_stats).hp_total_mv_rate += hp_mv_joint_rate;
    (*mv_stats).lp_total_mv_rate += lp_mv_joint_rate;
    (*mv_stats).mv_joint_count[mv_joint as usize] += 1;
    let mut comp_idx: i32 = 0;
    while comp_idx < 2 {
        let comp_val: i32 = if comp_idx != 0 {
            diff.col as i32
        } else {
            diff.row as i32
        };
        let hp_comp_val: i32 = if comp_idx != 0 {
            hp_diff.col as i32
        } else {
            hp_diff.row as i32
        };
        let lp_comp_val: i32 = if comp_idx != 0 {
            lp_diff.col as i32
        } else {
            lp_diff.row as i32
        };
        let mut rates: [i32; 5] = [0; 5];
        memset(
            rates.as_mut_ptr() as *mut core::ffi::c_void,
            0,
            (5 as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
        );
        let comp_rate: i32 = if comp_val != 0 {
            keep_one_comp_stat(mv_stats, comp_val, comp_idx, cpi, rates.as_mut_ptr()) as i32
        } else {
            0
        };
        let hp_rate: i32 = if hp_comp_val != 0 {
            rates[0] + rates[1] + rates[2] + rates[3] + rates[4]
        } else {
            0
        };
        let lp_rate: i32 = if lp_comp_val != 0 {
            rates[0] + rates[1] + rates[2] + rates[3]
        } else {
            0
        };
        (*mv_stats).total_mv_rate += comp_rate;
        (*mv_stats).hp_total_mv_rate += hp_rate;
        (*mv_stats).lp_total_mv_rate += lp_rate;
        comp_idx += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn collect_mv_stats_b(
    mv_stats: *mut MV_STATS,
    cpi: *const AV1_COMP,
    mi_row: i32,
    mi_col: i32,
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let mi_params: *const CommonModeInfoParams = &(*cm).mi_params;
    if mi_row >= (*mi_params).mi_rows || mi_col >= (*mi_params).mi_cols {
        return;
    }
    let mbmi: *const MB_MODE_INFO =
        *((*mi_params).mi_grid_base).offset((mi_row * (*mi_params).mi_stride + mi_col) as isize);
    let mbmi_ext_frame: *const MB_MODE_INFO_EXT_FRAME =
        ((*cpi).mbmi_ext_info.frame_base).offset(get_mi_ext_idx(
            mi_row,
            mi_col,
            (*cm).mi_params.mi_alloc_bsize,
            (*cpi).mbmi_ext_info.stride,
        ) as isize);
    if is_inter_block(mbmi) == 0 {
        (*mv_stats).intra_count += 1;
        return;
    }
    (*mv_stats).inter_count += 1;
    let mode: PREDICTION_MODE = (*mbmi).mode;
    let is_compound: i32 = has_second_ref(mbmi) as i32;
    if mode as i32 == NEWMV as i32 || mode as i32 == NEW_NEWMV as i32 {
        let mut ref_idx: i32 = 0;
        while ref_idx < 1 + is_compound {
            let ref_mv: MV = (get_ref_mv_for_mv_stats(mbmi, mbmi_ext_frame, ref_idx)).as_mv as MV;
            let cur_mv: MV = (*mbmi).mv[ref_idx as usize].as_mv;
            keep_one_mv_stat(mv_stats, &ref_mv, &cur_mv, cpi);
            ref_idx += 1;
        }
    } else if mode as i32 == NEAREST_NEWMV as i32
        || mode as i32 == NEAR_NEWMV as i32
        || mode as i32 == NEW_NEARESTMV as i32
        || mode as i32 == NEW_NEARMV as i32
    {
        (*mv_stats).default_mvs += 1;
        let ref_idx_0: i32 =
            (mode as i32 == NEAREST_NEWMV as i32 || mode as i32 == NEAR_NEWMV as i32) as i32;
        let ref_mv_0: MV = (get_ref_mv_for_mv_stats(mbmi, mbmi_ext_frame, ref_idx_0)).as_mv as MV;
        let cur_mv_0: MV = (*mbmi).mv[ref_idx_0 as usize].as_mv;
        keep_one_mv_stat(mv_stats, &ref_mv_0, &cur_mv_0, cpi);
    } else {
        (*mv_stats).default_mvs += 1 + is_compound;
    }
    let bsize: BLOCK_SIZE = (*mbmi).bsize;
    let num_rows: i32 = block_size_high[bsize as usize] as i32;
    let num_cols: i32 = block_size_wide[bsize as usize] as i32;
    let y_stride: i32 = (*(*cpi).source).c2rust_unnamed_3.c2rust_unnamed.y_stride;
    let px_row: i32 = 4 * mi_row;
    let px_col: i32 = 4 * mi_col;
    let buf_is_hbd: i32 = (*(*cpi).source).flags & YV12_FLAG_HIGHBITDEPTH;
    let bd: i32 = (*(*cm).seq_params).bit_depth as i32;
    if buf_is_hbd != 0 {
        let source_buf: *mut u16 = ((((*(*cpi).source).c2rust_unnamed_4.c2rust_unnamed.y_buffer
            as usize)
            << 1) as *mut u16)
            .offset((px_row * y_stride) as isize)
            .offset(px_col as isize);
        let mut row: i32 = 0;
        while row < num_rows - 1 {
            let mut col: i32 = 0;
            while col < num_cols - 1 {
                let offset: i32 = row * y_stride + col;
                let horz_diff: i32 = abs(*source_buf.offset((offset + 1) as isize) as i32
                    - *source_buf.offset(offset as isize) as i32)
                    as i32
                    >> bd - 8;
                let vert_diff: i32 = abs(*source_buf.offset((offset + y_stride) as isize) as i32
                    - *source_buf.offset(offset as isize) as i32)
                    as i32
                    >> bd - 8;
                (*mv_stats).horz_text += horz_diff;
                (*mv_stats).vert_text += vert_diff;
                (*mv_stats).diag_text += horz_diff * vert_diff;
                col += 1;
            }
            row += 1;
        }
    } else {
        let source_buf_0: *mut u8 = ((*(*cpi).source).c2rust_unnamed_4.c2rust_unnamed.y_buffer)
            .offset((px_row * y_stride) as isize)
            .offset(px_col as isize);
        let mut row_0: i32 = 0;
        while row_0 < num_rows - 1 {
            let mut col_0: i32 = 0;
            while col_0 < num_cols - 1 {
                let offset_0: i32 = row_0 * y_stride + col_0;
                let horz_diff_0: i32 = abs(*source_buf_0.offset((offset_0 + 1) as isize) as i32
                    - *source_buf_0.offset(offset_0 as isize) as i32)
                    as i32;
                let vert_diff_0: i32 = abs(*source_buf_0.offset((offset_0 + y_stride) as isize)
                    as i32
                    - *source_buf_0.offset(offset_0 as isize) as i32)
                    as i32;
                (*mv_stats).horz_text += horz_diff_0;
                (*mv_stats).vert_text += vert_diff_0;
                (*mv_stats).diag_text += horz_diff_0 * vert_diff_0;
                col_0 += 1;
            }
            row_0 += 1;
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn collect_mv_stats_sb(
    mv_stats: *mut MV_STATS,
    cpi: *const AV1_COMP,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
) {
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/mv_prec.c\0" as *const u8 as *const core::ffi::c_char,
            265 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"collect_mv_stats_sb\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let cm: *const AV1_COMMON = &(*cpi).common;
    if mi_row >= (*cm).mi_params.mi_rows || mi_col >= (*cm).mi_params.mi_cols {
        return;
    }
    let partition: PARTITION_TYPE = get_partition(cm, mi_row, mi_col, bsize) as PARTITION_TYPE;
    let subsize: BLOCK_SIZE = get_partition_subsize(bsize, partition) as BLOCK_SIZE;
    let hbs: i32 = mi_size_wide[bsize as usize] as i32 / 2;
    let qbs: i32 = mi_size_wide[bsize as usize] as i32 / 4;
    match partition as i32 {
        0 => {
            collect_mv_stats_b(mv_stats, cpi, mi_row, mi_col);
        }
        1 => {
            collect_mv_stats_b(mv_stats, cpi, mi_row, mi_col);
            collect_mv_stats_b(mv_stats, cpi, mi_row + hbs, mi_col);
        }
        2 => {
            collect_mv_stats_b(mv_stats, cpi, mi_row, mi_col);
            collect_mv_stats_b(mv_stats, cpi, mi_row, mi_col + hbs);
        }
        3 => {
            collect_mv_stats_sb(mv_stats, cpi, mi_row, mi_col, subsize);
            collect_mv_stats_sb(mv_stats, cpi, mi_row, mi_col + hbs, subsize);
            collect_mv_stats_sb(mv_stats, cpi, mi_row + hbs, mi_col, subsize);
            collect_mv_stats_sb(mv_stats, cpi, mi_row + hbs, mi_col + hbs, subsize);
        }
        4 => {
            collect_mv_stats_b(mv_stats, cpi, mi_row, mi_col);
            collect_mv_stats_b(mv_stats, cpi, mi_row, mi_col + hbs);
            collect_mv_stats_b(mv_stats, cpi, mi_row + hbs, mi_col);
        }
        5 => {
            collect_mv_stats_b(mv_stats, cpi, mi_row, mi_col);
            collect_mv_stats_b(mv_stats, cpi, mi_row + hbs, mi_col);
            collect_mv_stats_b(mv_stats, cpi, mi_row + hbs, mi_col + hbs);
        }
        6 => {
            collect_mv_stats_b(mv_stats, cpi, mi_row, mi_col);
            collect_mv_stats_b(mv_stats, cpi, mi_row + hbs, mi_col);
            collect_mv_stats_b(mv_stats, cpi, mi_row, mi_col + hbs);
        }
        7 => {
            collect_mv_stats_b(mv_stats, cpi, mi_row, mi_col);
            collect_mv_stats_b(mv_stats, cpi, mi_row, mi_col + hbs);
            collect_mv_stats_b(mv_stats, cpi, mi_row + hbs, mi_col + hbs);
        }
        8 => {
            let mut i: i32 = 0;
            while i < 4 {
                let this_mi_row: i32 = mi_row + i * qbs;
                collect_mv_stats_b(mv_stats, cpi, this_mi_row, mi_col);
                i += 1;
            }
        }
        9 => {
            let mut i_0: i32 = 0;
            while i_0 < 4 {
                let this_mi_col: i32 = mi_col + i_0 * qbs;
                collect_mv_stats_b(mv_stats, cpi, mi_row, this_mi_col);
                i_0 += 1;
            }
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/mv_prec.c\0" as *const u8
                        as *const core::ffi::c_char,
                    326 as u32,
                    (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                        *b"collect_mv_stats_sb\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn collect_mv_stats_tile(
    mv_stats: *mut MV_STATS,
    cpi: *const AV1_COMP,
    tile_info: *const TileInfo,
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let mi_row_start: i32 = (*tile_info).mi_row_start;
    let mi_row_end: i32 = (*tile_info).mi_row_end;
    let mi_col_start: i32 = (*tile_info).mi_col_start;
    let mi_col_end: i32 = (*tile_info).mi_col_end;
    let sb_size_mi: i32 = (*(*cm).seq_params).mib_size;
    let sb_size: BLOCK_SIZE = (*(*cm).seq_params).sb_size;
    let mut mi_row: i32 = mi_row_start;
    while mi_row < mi_row_end {
        let mut mi_col: i32 = mi_col_start;
        while mi_col < mi_col_end {
            collect_mv_stats_sb(mv_stats, cpi, mi_row, mi_col, sb_size);
            mi_col += sb_size_mi;
        }
        mi_row += sb_size_mi;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_collect_mv_stats")]
pub unsafe extern "C-unwind" fn av1_collect_mv_stats(cpi: *mut AV1_COMP, current_q: i32) {
    let mv_stats: *mut MV_STATS = &raw mut (*cpi).mv_stats;
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let tile_cols: i32 = (*cm).tiles.cols;
    let tile_rows: i32 = (*cm).tiles.rows;
    let mut tile_row: i32 = 0;
    while tile_row < tile_rows {
        let mut tile_info: TileInfo = TileInfo {
            mi_row_start: 0,
            mi_row_end: 0,
            mi_col_start: 0,
            mi_col_end: 0,
            tile_row: 0,
            tile_col: 0,
        };
        av1_tile_set_row(&raw mut tile_info, cm as *const AV1Common, tile_row);
        let mut tile_col: i32 = 0;
        while tile_col < tile_cols {
            let tile_idx: i32 = tile_row * tile_cols + tile_col;
            av1_tile_set_col(&raw mut tile_info, cm as *const AV1Common, tile_col);
            (*((*cpi).tile_data).offset(tile_idx as isize)).tctx = *(*cm).fc;
            (*cpi).td.mb.e_mbd.tile_ctx =
                &raw mut (*((*cpi).tile_data).offset(tile_idx as isize)).tctx;
            collect_mv_stats_tile(mv_stats, cpi, &raw mut tile_info);
            tile_col += 1;
        }
        tile_row += 1;
    }
    (*mv_stats).q = current_q;
    (*mv_stats).order = (*cpi).common.current_frame.order_hint as i32;
    (*mv_stats).valid = 1;
}
#[inline]
unsafe extern "C-unwind" fn get_smart_mv_prec(
    cpi: *mut AV1_COMP,
    mv_stats: *const MV_STATS,
    current_q: i32,
) -> i32 {
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let order_hint: i32 = (*cpi).common.current_frame.order_hint as i32;
    let order_diff: i32 = order_hint - (*mv_stats).order;
    let area: f32 = ((*cm).width * (*cm).height) as f32;
    let mut features: [f32; 18] = [
        current_q as f32,
        (*mv_stats).q as f32,
        order_diff as f32,
        (*mv_stats).inter_count as f32 / area,
        (*mv_stats).intra_count as f32 / area,
        (*mv_stats).default_mvs as f32 / area,
        (*mv_stats).mv_joint_count[0] as f32 / area,
        (*mv_stats).mv_joint_count[1] as f32 / area,
        (*mv_stats).mv_joint_count[2] as f32 / area,
        (*mv_stats).mv_joint_count[3] as f32 / area,
        (*mv_stats).last_bit_zero as f32 / area,
        (*mv_stats).last_bit_nonzero as f32 / area,
        (*mv_stats).total_mv_rate as f32 / area,
        (*mv_stats).hp_total_mv_rate as f32 / area,
        (*mv_stats).lp_total_mv_rate as f32 / area,
        (*mv_stats).horz_text as f32 / area,
        (*mv_stats).vert_text as f32 / area,
        (*mv_stats).diag_text as f32 / area,
    ];
    let mut f_idx: i32 = 0;
    while f_idx < MV_PREC_FEATURE_SIZE {
        features[f_idx as usize] = (features[f_idx as usize] - av1_mv_prec_mean[f_idx as usize])
            / av1_mv_prec_std[f_idx as usize];
        f_idx += 1;
    }
    let mut score: f32 = 0.0f32;
    av1_nn_predict.expect("non-null function pointer")(
        features.as_mut_ptr(),
        &raw const av1_mv_prec_dnn_config,
        1,
        &raw mut score,
    );
    let use_high_hp: i32 = (score >= 0.0f32) as i32;
    return use_high_hp;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_pick_and_set_high_precision_mv"
)]
pub unsafe extern "C-unwind" fn av1_pick_and_set_high_precision_mv(
    cpi: *mut AV1_COMP,
    qindex: i32,
) {
    let mut use_hp: i32 = (qindex < HIGH_PRECISION_MV_QTHRESH) as i32;
    let mv_stats: *mut MV_STATS = &raw mut (*cpi).mv_stats;
    if (*cpi).sf.hl_sf.high_precision_mv_usage as i32 == QTR_ONLY as i32 {
        use_hp = 0;
    } else if (*cpi).sf.hl_sf.high_precision_mv_usage as i32 == LAST_MV_DATA as i32
        && av1_frame_allows_smart_mv(cpi) != 0
        && (*mv_stats).valid != 0
    {
        use_hp = get_smart_mv_prec(cpi, mv_stats, qindex);
    }
    av1_set_high_precision_mv(
        cpi,
        use_hp,
        (*cpi).common.features.cur_frame_force_integer_mv as i32,
    );
}
